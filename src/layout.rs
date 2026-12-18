use crate::*;
#[no_mangle]
pub static mut paper: [PaperSize; 10] = unsafe {
    [
        PaperSize {
            id: c"letter".as_ptr().cast_mut(),
            w: 8.5f64,
            h: 11.0f64,
        },
        PaperSize {
            id: c"legal".as_ptr().cast_mut(),
            w: 8.5f64,
            h: 14.0f64,
        },
        PaperSize {
            id: c"tabloid".as_ptr().cast_mut(),
            w: 11.0f64,
            h: 17.0f64,
        },
        PaperSize {
            id: c"arch-c".as_ptr().cast_mut(),
            w: 18.0f64,
            h: 24.0f64,
        },
        PaperSize {
            id: c"arch-d".as_ptr().cast_mut(),
            w: 24.0f64,
            h: 36.0f64,
        },
        PaperSize {
            id: c"arch-e".as_ptr().cast_mut(),
            w: 36.0f64,
            h: 48.0f64,
        },
        PaperSize {
            id: c"a4".as_ptr().cast_mut(),
            w: (210.0f64 / 25.4f64),
            h: (297.0f64 / 25.4f64),
        },
        PaperSize {
            id: c"a3".as_ptr().cast_mut(),
            w: (297.0f64 / 25.4f64),
            h: (420.0f64 / 25.4f64),
        },
        PaperSize {
            id: c"a2".as_ptr().cast_mut(),
            w: (420.0f64 / 25.4f64),
            h: (594.0f64 / 25.4f64),
        },
        PaperSize {
            id: c"a1".as_ptr().cast_mut(),
            w: (594.0f64 / 25.4f64),
            h: (841.0f64 / 25.4f64),
        },
    ]
};
#[no_mangle]
pub static mut scales: [DrawingScale; 13] = unsafe {
    [
        DrawingScale {
            name: c"1/16".as_ptr().cast_mut(),
            divisor: 192.0f64,
        },
        DrawingScale {
            name: c"3/32".as_ptr().cast_mut(),
            divisor: 128.0f64,
        },
        DrawingScale {
            name: c"1/8".as_ptr().cast_mut(),
            divisor: 96.0f64,
        },
        DrawingScale {
            name: c"3/16".as_ptr().cast_mut(),
            divisor: 64.0f64,
        },
        DrawingScale {
            name: c"1/4".as_ptr().cast_mut(),
            divisor: 48.0f64,
        },
        DrawingScale {
            name: c"3/8".as_ptr().cast_mut(),
            divisor: 32.0f64,
        },
        DrawingScale {
            name: c"1/2".as_ptr().cast_mut(),
            divisor: 24.0f64,
        },
        DrawingScale {
            name: c"3/4".as_ptr().cast_mut(),
            divisor: 16.0f64,
        },
        DrawingScale {
            name: c"1".as_ptr().cast_mut(),
            divisor: 12.0f64,
        },
        DrawingScale {
            name: c"1:200".as_ptr().cast_mut(),
            divisor: 200.0f64,
        },
        DrawingScale {
            name: c"1:100".as_ptr().cast_mut(),
            divisor: 100.0f64,
        },
        DrawingScale {
            name: c"1:50".as_ptr().cast_mut(),
            divisor: 50.0f64,
        },
        DrawingScale {
            name: c"1:20".as_ptr().cast_mut(),
            divisor: 20.0f64,
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn scale_index(o: *mut Json) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DrawingScale; 13]>() / size_of::<DrawingScale>()) as i32)) {
            if is(
                o,
                c"scale".as_ptr().cast_mut(),
                (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).name,
            ) {
                return i;
            }
            i += 1;
        }
    }
    return 4;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_frame(layout: *mut Json, sheet: *mut Json) -> PaperFrame {
    let d: *mut Json = get(layout, c"defaults".as_ptr().cast_mut());
    let mut k: i32 = 4;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[PaperSize; 10]>() / size_of::<PaperSize>()) as i32)) {
            if is(
                sheet,
                c"paper".as_ptr().cast_mut(),
                (*((&raw mut paper) as *mut PaperSize).offset(i as isize)).id,
            ) {
                k = i;
            }
            i += 1;
        }
    }
    let portrait: bool = is(
        sheet,
        c"orientation".as_ptr().cast_mut(),
        c"portrait".as_ptr().cast_mut(),
    );
    let w: f64 = (if ((portrait as i32) != 0) {
        (*((&raw mut paper) as *mut PaperSize).offset(k as isize)).w
    } else {
        (*((&raw mut paper) as *mut PaperSize).offset(k as isize)).h
    });
    let h: f64 = (if ((portrait as i32) != 0) {
        (*((&raw mut paper) as *mut PaperSize).offset(k as isize)).h
    } else {
        (*((&raw mut paper) as *mut PaperSize).offset(k as isize)).w
    });
    let mut b: PaperFrame = PaperFrame {
        w: w,
        h: h,
        m: clamp(
            number(d, c"margin".as_ptr().cast_mut(), 0.5f64),
            0.1f64,
            (fmin(w, h) / 6.0f64),
        ),
        right: 0.0f64,
        bottom: 0.0f64,
        pad: (if (fmax(w, h) >= 20.0f64) {
            0.3f64
        } else {
            0.2f64
        }),
    };
    if !is(d, c"strip".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) {
        if (((is(
            d,
            c"strip".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0)
            || ((!is(
                d,
                c"strip".as_ptr().cast_mut(),
                c"bottom".as_ptr().cast_mut(),
            ) && (w >= h))
                && (w >= 16.5f64)))
        {
            (b).right = clamp((w * 0.09f64), 2.25f64, 3.5f64);
        } else {
            (b).bottom = clamp((h * 0.115f64), 0.95f64, 1.6f64);
        }
    }
    return b;
}

unsafe fn floor_box(box_: Bounds) -> V {
    return v(
        fmax(12.0f64, (((box_).hi).x - ((box_).lo).x)),
        fmax(12.0f64, (((box_).hi).y - ((box_).lo).y)),
    );
}

unsafe fn floor_space(b: PaperFrame, title: bool) -> V {
    let x: f64 = ((b).m + (b).pad);
    return v(
        (((b).w - (2.0f64 * x)) - (b).right),
        fmax(
            1.0f64,
            ((((b).h - (2.0f64 * x)) - (b).bottom)
                - (if ((title as i32) != 0) {
                    0.7f64
                } else {
                    0.0f64
                })),
        ),
    );
}

unsafe fn place_plan(layout: *mut Json, s: *mut Json, o: *mut Json, mut scale: i32) {
    let b: PaperFrame = sheet_frame(layout, s);
    let title: bool = flag(o, c"showTitle".as_ptr().cast_mut());
    let room: V = floor_space(b, title);
    let box_: Bounds = sheet_plan_extent(o);
    let center: V = mul(add((box_).lo, (box_).hi), 0.5f64);
    let ext: V = floor_box(box_);
    setnum(o, c"cx".as_ptr().cast_mut(), (center).x);
    setnum(o, c"cy".as_ptr().cast_mut(), (center).y);
    if (scale < 0) {
        let metric: bool = (units(plan()) >= MM);
        scale = (if ((metric as i32) != 0) { 9 } else { 0 });
        {
            let mut i: i32 = scale;
            while (i <= (if ((metric as i32) != 0) { 11 } else { 4 })) {
                if (((((ext).x
                    / (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor)
                    + 0.6f64)
                    <= ((room).x + 1e-09f64))
                    && ((((ext).y
                        / (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor)
                        + 0.6f64)
                        <= ((room).y + 1e-09f64)))
                {
                    scale = i;
                }
                i += 1;
            }
        }
    }
    setstr(
        o,
        c"scale".as_ptr().cast_mut(),
        (*((&raw mut scales) as *mut DrawingScale).offset(scale as isize)).name,
    );
    let size: V = (if ((title as i32) != 0) {
        v(
            fmin(
                (room).x,
                (((ext).x
                    / (*((&raw mut scales) as *mut DrawingScale).offset(scale as isize)).divisor)
                    + 0.6f64),
            ),
            fmin(
                (room).y,
                (((ext).y
                    / (*((&raw mut scales) as *mut DrawingScale).offset(scale as isize)).divisor)
                    + 0.6f64),
            ),
        )
    } else {
        room
    });
    setxy(
        o,
        add(
            v(((b).m + (b).pad), ((b).m + (b).pad)),
            mul(sub(room, size), 0.5f64),
        ),
    );
    setnum(o, c"w".as_ptr().cast_mut(), (size).x);
    setnum(o, c"h".as_ptr().cast_mut(), (size).y);
}

#[no_mangle]
pub unsafe extern "C" fn fit_item(layout: *mut Json, s: *mut Json, o: *mut Json) {
    place_plan(layout, s, o, (-1i32));
}

unsafe fn floor_view(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    l: *mut Json,
    set: *mut i8,
    scale: i32,
) {
    setstr(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut());
    setstr(o, c"levelId".as_ptr().cast_mut(), id(l));
    setstr(
        o,
        c"layerSetId".as_ptr().cast_mut(),
        (if !(find_id(get(plan(), c"layerSets".as_ptr().cast_mut()), set)).is_null() {
            set
        } else {
            text(plan(), c"activeLayerSet".as_ptr().cast_mut())
        }),
    );
    let mut title: [i8; 256] = [0; 256];
    plan_title(l, ((&raw mut title) as *mut i8));
    setstr(
        o,
        c"title".as_ptr().cast_mut(),
        ((&raw mut title) as *mut i8),
    );
    setbool(o, c"showTitle".as_ptr().cast_mut(), true);
    place_plan(layout, s, o, scale);
}

#[no_mangle]
pub unsafe extern "C" fn add_plan(layout: *mut Json, s: *mut Json) -> *mut Json {
    let o: *mut Json = create(
        (if ((is(
            s,
            c"id".as_ptr().cast_mut(),
            c"__master__".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        {
            layout
        } else {
            s
        }),
        (if ((is(
            s,
            c"id".as_ptr().cast_mut(),
            c"__master__".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        {
            c"master".as_ptr().cast_mut()
        } else {
            c"items".as_ptr().cast_mut()
        }),
        level_id(),
    );
    floor_view(
        layout,
        s,
        o,
        floor_data(),
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
        (-1i32),
    );
    return o;
}

unsafe fn sheet_number(out: *mut i8, number: *mut i8, page: i32) {
    let mut p: *mut i8 = space_after(number);
    let mut letters: usize = strspn(
        p,
        c"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
            .as_ptr()
            .cast_mut(),
    );
    let mut next: *mut i8 = space_after((p).offset((letters as isize)));
    if (((*next) as i32) == 45) {
        next = space_after((next).offset((1isize)));
    }
    if ((letters == 0) || (isdigit((((*next) as u8) as i32)) == 0)) {
        p = c"A".as_ptr().cast_mut();
        letters = (1usize);
    }
    let n: i32 = (fmin((letters as f64), 24.0f64) as i32);
    {
        let mut i: i32 = 0;
        while (i < n) {
            (*(out).offset(i as isize)) =
                (toupper((((*(p).offset(i as isize)) as u8) as i32)) as i8);
            i += 1;
        }
    }
    snprintf(
        (out).offset((n as isize)),
        ((40 - n) as usize),
        c"-%d".as_ptr().cast_mut(),
        page,
    );
}

#[no_mangle]
pub unsafe extern "C" fn renumber(sheets: *mut Json) {
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(sheets)) {
            {
                let s: *mut Json = at(sheets, i);
                if flag(s, c"customNumber".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut n: [i8; 40] = [0; 40];
                sheet_number(
                    ((&raw mut n) as *mut i8),
                    text(s, c"number".as_ptr().cast_mut()),
                    (i + 1),
                );
                setstr(s, c"number".as_ptr().cast_mut(), ((&raw mut n) as *mut i8));
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn new_sheet(layout: *mut Json, with_plan: bool) -> *mut Json {
    let d: *mut Json = get(layout, c"defaults".as_ptr().cast_mut());
    let s: *mut Json = create(layout, c"sheets".as_ptr().cast_mut(), null_mut::<i8>());
    setstr(
        s,
        c"paper".as_ptr().cast_mut(),
        (if (((*text(d, c"paper".as_ptr().cast_mut())) as i32) != 0) {
            text(d, c"paper".as_ptr().cast_mut())
        } else {
            c"arch-d".as_ptr().cast_mut()
        }),
    );
    setstr(
        s,
        c"orientation".as_ptr().cast_mut(),
        (if ((is(
            d,
            c"orientation".as_ptr().cast_mut(),
            c"portrait".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        {
            c"portrait".as_ptr().cast_mut()
        } else {
            c"landscape".as_ptr().cast_mut()
        }),
    );
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        (if ((with_plan as i32) != 0) {
            text(floor_data(), c"name".as_ptr().cast_mut())
        } else {
            c"Sheet".as_ptr().cast_mut()
        }),
    );
    put(s, c"items".as_ptr().cast_mut(), node(ARRAY));
    renumber(get(layout, c"sheets".as_ptr().cast_mut()));
    if with_plan {
        add_plan(layout, s);
    }
    return s;
}

unsafe fn valid_paper(sheet: *mut Json) -> bool {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[PaperSize; 10]>() / size_of::<PaperSize>()) as i32)) {
            if is(
                sheet,
                c"paper".as_ptr().cast_mut(),
                (*((&raw mut paper) as *mut PaperSize).offset(i as isize)).id,
            ) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn new_key(o: *mut Json) {
    let holder: *mut Json = node(OBJECT);
    setstr(
        o,
        c"id".as_ptr().cast_mut(),
        id(create(
            holder,
            c"items".as_ptr().cast_mut(),
            null_mut::<i8>(),
        )),
    );
    drop(holder);
}

unsafe fn container(o: *mut Json, field: *mut i8, kind: i32) -> *mut Json {
    let mut r: *mut Json = get(o, field);
    if ((r).is_null() || ((*r).kind != kind)) {
        r = put(o, field, node(kind));
    }
    return r;
}

unsafe fn standard_number(mut s: *mut i8) -> bool {
    while (isspace((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    if (isalpha((((*s) as u8) as i32)) == 0) {
        return false;
    }
    while (isalpha((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    while (isspace((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    if (((*{
        let place = (&raw mut s);
        let old = *place;
        *place = (*place).add(1);
        old
    }) as i32)
        != 45)
    {
        return false;
    }
    while (isspace((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    if (isdigit((((*s) as u8) as i32)) == 0) {
        return false;
    }
    while (isdigit((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    while (isspace((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    return ((*s) == 0);
}

unsafe fn paper_defaults(s: *mut Json, d: *mut Json) {
    if !valid_paper(s) {
        setstr(
            s,
            c"paper".as_ptr().cast_mut(),
            (if ((valid_paper(d) as i32) != 0) {
                text(d, c"paper".as_ptr().cast_mut())
            } else {
                c"arch-d".as_ptr().cast_mut()
            }),
        );
    }
    if (!is(
        s,
        c"orientation".as_ptr().cast_mut(),
        c"portrait".as_ptr().cast_mut(),
    ) && !is(
        s,
        c"orientation".as_ptr().cast_mut(),
        c"landscape".as_ptr().cast_mut(),
    )) {
        setstr(
            s,
            c"orientation".as_ptr().cast_mut(),
            (if ((is(
                d,
                c"orientation".as_ptr().cast_mut(),
                c"portrait".as_ptr().cast_mut(),
            ) as i32)
                != 0)
            {
                c"portrait".as_ptr().cast_mut()
            } else {
                c"landscape".as_ptr().cast_mut()
            }),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn two_point_item(o: *mut Json) -> bool {
    return (((is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0)
        || ((is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32) != 0));
}

unsafe fn known_item(o: *mut Json) -> bool {
    static mut kinds: [*mut i8; 13] = unsafe {
        [
            c"plan".as_ptr().cast_mut(),
            c"view3d".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
            c"schedule".as_ptr().cast_mut(),
            c"text".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
            c"line".as_ptr().cast_mut(),
            c"rect".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
            c"cloud".as_ptr().cast_mut(),
            c"dim".as_ptr().cast_mut(),
            c"callout".as_ptr().cast_mut(),
            c"table".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                o,
                c"kind".as_ptr().cast_mut(),
                (*((&raw mut kinds) as *mut *mut i8).offset(i as isize)),
            ) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn clean_items(p: *mut Json, a: *mut Json, ids: *mut Json, used: *mut Json, loading: bool) {
    {
        let mut i: i32 = (count(a) - 1);
        'cycle1: while (i >= 0) {
            {
                let o: *mut Json = at(a, i);
                if (((*o).kind != OBJECT) || !known_item(o)) {
                    remove_at(a, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (((*id(o)) == 0) || !(get(ids, id(o))).is_null()) {
                    new_key(o);
                }
                setbool(ids, id(o), true);
                if ((((*text(o, c"imageId".as_ptr().cast_mut())) as i32) != 0)
                    && (((is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut())
                        as i32)
                        != 0)
                        || ((is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"view3d".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)))
                {
                    setbool(used, text(o, c"imageId".as_ptr().cast_mut()), true);
                }
                let line: bool = two_point_item(o);
                setnum(
                    o,
                    c"x".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"x".as_ptr().cast_mut(), 1.0f64),
                        ((-5000i32) as f64),
                        5000.0f64,
                    ),
                );
                setnum(
                    o,
                    c"y".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"y".as_ptr().cast_mut(), 1.0f64),
                        ((-5000i32) as f64),
                        5000.0f64,
                    ),
                );
                setnum(
                    o,
                    c"w".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"w".as_ptr().cast_mut(), 4.0f64),
                        (if ((line as i32) != 0) {
                            ((-5000i32) as f64)
                        } else {
                            0.05f64
                        }),
                        5000.0f64,
                    ),
                );
                setnum(
                    o,
                    c"h".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"h".as_ptr().cast_mut(), 3.0f64),
                        (if ((line as i32) != 0) {
                            ((-5000i32) as f64)
                        } else {
                            0.05f64
                        }),
                        5000.0f64,
                    ),
                );
                if !loading {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
                    if ((*text(o, c"levelId".as_ptr().cast_mut())) == 0) {
                        setstr(
                            o,
                            c"levelId".as_ptr().cast_mut(),
                            id(at(get(p, c"levels".as_ptr().cast_mut()), 0)),
                        );
                    }
                    if ((get(o, c"layerSetId".as_ptr().cast_mut())).is_null()
                        && (((*text(p, c"activeLayerSet".as_ptr().cast_mut())) as i32) != 0))
                    {
                        setstr(
                            o,
                            c"layerSetId".as_ptr().cast_mut(),
                            text(p, c"activeLayerSet".as_ptr().cast_mut()),
                        );
                    }
                }
                if (((is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0)
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                {
                    setstr(
                        o,
                        c"scale".as_ptr().cast_mut(),
                        (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(o) as isize))
                            .name,
                    );
                }
                if (((((((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    && !is(o, c"side".as_ptr().cast_mut(), c"front".as_ptr().cast_mut()))
                    && !is(o, c"side".as_ptr().cast_mut(), c"back".as_ptr().cast_mut()))
                    && !is(o, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()))
                    && !is(o, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()))
                    && ((*text(o, c"cameraId".as_ptr().cast_mut())) == 0))
                {
                    setstr(o, c"side".as_ptr().cast_mut(), c"front".as_ptr().cast_mut());
                }
                if (((((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"view3d".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    && ((*text(o, c"cameraId".as_ptr().cast_mut())) == 0))
                    && (get(o, c"pose".as_ptr().cast_mut())).is_null())
                    && ((*text(o, c"imageId".as_ptr().cast_mut())) == 0))
                {
                    put(o, c"pose".as_ptr().cast_mut(), overview_pose(p, false));
                }
                if ((((((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"callout".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    && !is(
                        o,
                        c"shape".as_ptr().cast_mut(),
                        c"split".as_ptr().cast_mut(),
                    ))
                    && !is(o, c"shape".as_ptr().cast_mut(), c"box".as_ptr().cast_mut()))
                    && !is(
                        o,
                        c"shape".as_ptr().cast_mut(),
                        c"hexagon".as_ptr().cast_mut(),
                    ))
                    && !is(
                        o,
                        c"shape".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    ))
                {
                    setstr(
                        o,
                        c"shape".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    );
                }
                if (((is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut()) as i32)
                    != 0)
                    && !is(
                        o,
                        c"table".as_ptr().cast_mut(),
                        c"revisions".as_ptr().cast_mut(),
                    ))
                {
                    setstr(
                        o,
                        c"table".as_ptr().cast_mut(),
                        c"pages".as_ptr().cast_mut(),
                    );
                }
                if ((((((is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32)
                    != 0)
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"schedule".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut())
                        as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32)
                        != 0))
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"callout".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                {
                    setnum(
                        o,
                        c"fontSize".as_ptr().cast_mut(),
                        clamp(
                            number(
                                o,
                                c"fontSize".as_ptr().cast_mut(),
                                ((if (((is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"text".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                                    || ((is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"callout".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0))
                                {
                                    10
                                } else {
                                    8
                                }) as f64),
                            ),
                            2.0f64,
                            144.0f64,
                        ),
                    );
                }
                if ((((((is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
                    as i32)
                    != 0)
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) as i32)
                        != 0))
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"callout".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                {
                    setnum(
                        o,
                        c"weight".as_ptr().cast_mut(),
                        clamp(
                            number(o, c"weight".as_ptr().cast_mut(), 0.35f64),
                            0.05f64,
                            4.0f64,
                        ),
                    );
                    if ((*text(o, c"color".as_ptr().cast_mut())) == 0) {
                        setstr(
                            o,
                            c"color".as_ptr().cast_mut(),
                            c"#000000".as_ptr().cast_mut(),
                        );
                    }
                }
                if (((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"schedule".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    && ((*text(o, c"scheduleId".as_ptr().cast_mut())) == 0))
                {
                    setstr(
                        o,
                        c"scheduleId".as_ptr().cast_mut(),
                        c"room-schedule".as_ptr().cast_mut(),
                    );
                }
                if (((is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32) != 0)
                    && (get(o, c"offset".as_ptr().cast_mut())).is_null())
                {
                    setnum(o, c"offset".as_ptr().cast_mut(), 0.375f64);
                }
                if ((((((is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut())
                    as i32)
                    != 0)
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"schedule".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32)
                        != 0))
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"view3d".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    || ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                {
                    if (get(o, c"showTitle".as_ptr().cast_mut())).is_null() {
                        setbool(o, c"showTitle".as_ptr().cast_mut(), true);
                    }
                }
            }
            i -= 1;
        }
    }
}

unsafe fn clean_layout(p: *mut Json, layout: *mut Json, images: *mut Json, loading: bool) {
    let d: *mut Json = container(layout, c"defaults".as_ptr().cast_mut(), OBJECT);
    let a: *mut Json = container(layout, c"sheets".as_ptr().cast_mut(), ARRAY);
    let master: *mut Json = container(layout, c"master".as_ptr().cast_mut(), ARRAY);
    let revs: *mut Json = container(layout, c"revisions".as_ptr().cast_mut(), ARRAY);
    container(layout, c"titleBlock".as_ptr().cast_mut(), OBJECT);
    paper_defaults(d, null_mut::<Json>());
    if (((!is(d, c"strip".as_ptr().cast_mut(), c"none".as_ptr().cast_mut())
        && !is(
            d,
            c"strip".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ))
        && !is(
            d,
            c"strip".as_ptr().cast_mut(),
            c"bottom".as_ptr().cast_mut(),
        ))
        && !is(d, c"strip".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut()))
    {
        setstr(d, c"strip".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut());
    }
    setnum(
        d,
        c"margin".as_ptr().cast_mut(),
        clamp(
            number(d, c"margin".as_ptr().cast_mut(), 0.5f64),
            0.1f64,
            2.0f64,
        ),
    );
    let ids: *mut Json = node(OBJECT);
    let used: *mut Json = node(OBJECT);
    setbool(ids, c"__master__".as_ptr().cast_mut(), true);
    clean_items(p, master, ids, used, loading);
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(a)) {
            let s: *mut Json = at(a, i);
            if ((*s).kind != OBJECT) {
                remove_at(a, i);
                {
                    continue 'cycle1;
                }
            }
            if (((*id(s)) == 0) || !(get(ids, id(s))).is_null()) {
                new_key(s);
            }
            setbool(ids, id(s), true);
            if ((*text(s, c"name".as_ptr().cast_mut())) == 0) {
                setstr(s, c"name".as_ptr().cast_mut(), c"Sheet".as_ptr().cast_mut());
            }
            if (((((loading as i32) != 0)
                && (get(s, c"customNumber".as_ptr().cast_mut())).is_null())
                && (((*text(s, c"number".as_ptr().cast_mut())) as i32) != 0))
                && !standard_number(text(s, c"number".as_ptr().cast_mut())))
            {
                setbool(s, c"customNumber".as_ptr().cast_mut(), true);
            }
            if ((*text(s, c"number".as_ptr().cast_mut())) == 0) {
                unset(s, c"customNumber".as_ptr().cast_mut());
            }
            paper_defaults(s, d);
            clean_items(
                p,
                container(s, c"items".as_ptr().cast_mut(), ARRAY),
                ids,
                used,
                loading,
            );
            i += 1;
        }
    }
    renumber(a);
    {
        let mut i: i32 = (count(revs) - 1);
        'cycle2: while (i >= 0) {
            {
                let r: *mut Json = at(revs, i);
                if (((*r).kind != OBJECT)
                    || ((((*text(r, c"sheetId".as_ptr().cast_mut())) as i32) != 0)
                        && (find_id(a, text(r, c"sheetId".as_ptr().cast_mut()))).is_null()))
                {
                    remove_at(revs, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if (((*id(r)) == 0) || !(get(ids, id(r))).is_null()) {
                    new_key(r);
                }
                setbool(ids, id(r), true);
            }
            i -= 1;
        }
    }
    if (!(images).is_null() && ((*images).kind == OBJECT)) {
        {
            let mut i: i32 = (count(images) - 1);
            while (i >= 0) {
                {
                    let entry: *mut Json = at(images, i);
                    if (!flag(used, (*entry).key) || ((*entry).kind != STRING)) {
                        remove_at(images, i);
                    }
                }
                i -= 1;
            }
        }
    }
    drop(used);
    drop(ids);
}

#[no_mangle]
pub unsafe extern "C" fn normalize_layout(p: *mut Json, loading: bool) {
    if loading {
        print_layers(p);
    }
    let layout: *mut Json = get(p, c"layout".as_ptr().cast_mut());
    if ((layout).is_null() || ((*layout).kind != OBJECT)) {
        return;
    }
    clean_layout(
        p,
        layout,
        get(p, c"layoutImages".as_ptr().cast_mut()),
        loading,
    );
}

#[no_mangle]
pub unsafe extern "C" fn layout_draft(p: *mut Json) -> *mut Json {
    let original: *mut Json = get(p, c"layout".as_ptr().cast_mut());
    if (!(original).is_null() && ((*original).kind != OBJECT)) {
        return null_mut::<Json>();
    }
    let layout: *mut Json = (if !(original).is_null() {
        copy(original)
    } else {
        node(OBJECT)
    });
    clean_layout(p, layout, null_mut::<Json>(), true);
    return layout;
}

#[no_mangle]
pub unsafe extern "C" fn apply_layout(p: *mut Json, layout: *mut Json) -> bool {
    if (((layout).is_null() || ((*layout).kind != OBJECT))
        || (count(get(layout, c"sheets".as_ptr().cast_mut())) > 128))
    {
        return false;
    }
    let mut images: *mut Json = get(p, c"layoutImages".as_ptr().cast_mut());
    let extra: *mut Json = get(layout, c"_pictures".as_ptr().cast_mut());
    if (count(extra) != 0) {
        images = container(p, c"layoutImages".as_ptr().cast_mut(), OBJECT);
        {
            let mut i: i32 = 0;
            while (i < count(extra)) {
                {
                    let v0: *mut Json = at(extra, i);
                    setstr(images, (*v0).key, str(v0));
                }
                i += 1;
            }
        }
    }
    if flag(layout, c"_printLayers".as_ptr().cast_mut()) {
        print_layers(p);
    }
    unset(layout, c"_printLayers".as_ptr().cast_mut());
    unset(layout, c"_pictures".as_ptr().cast_mut());
    put(p, c"layout".as_ptr().cast_mut(), layout);
    normalize_layout(p, false);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_items(layout: *mut Json, s: *mut Json) -> *mut Json {
    return (if ((is(
        s,
        c"id".as_ptr().cast_mut(),
        c"__master__".as_ptr().cast_mut(),
    ) as i32)
        != 0)
    {
        get(layout, c"master".as_ptr().cast_mut())
    } else {
        get(s, c"items".as_ptr().cast_mut())
    });
}

#[no_mangle]
pub unsafe extern "C" fn layout_page_zero(layout: *mut Json) -> *mut Json {
    let s: *mut Json = node(OBJECT);
    setstr(
        s,
        c"id".as_ptr().cast_mut(),
        c"__master__".as_ptr().cast_mut(),
    );
    setstr(s, c"number".as_ptr().cast_mut(), c"0".as_ptr().cast_mut());
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        c"Page Template".as_ptr().cast_mut(),
    );
    setbool(s, c"noMaster".as_ptr().cast_mut(), true);
    paper_defaults(s, get(layout, c"defaults".as_ptr().cast_mut()));
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn exchange_sheet(layout: *mut Json, index: i32, dest: i32) -> bool {
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let move_: *mut Json = at(a, index);
    if (((move_).is_null() || (at(a, dest)).is_null()) || (dest == index)) {
        return false;
    }
    if (index < dest) {
        memmove(
            (((*a).child).offset((index as isize)) as *mut c_void),
            ((((*a).child).offset((index as isize))).offset((1isize)) as *mut c_void),
            (((dest - index) as usize) * size_of::<*mut Json>()),
        );
    } else {
        memmove(
            ((((*a).child).offset((dest as isize))).offset((1isize)) as *mut c_void),
            (((*a).child).offset((dest as isize)) as *mut c_void),
            (((index - dest) as usize) * size_of::<*mut Json>()),
        );
    }
    (*((*a).child).offset(dest as isize)) = move_;
    renumber(a);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn insert_sheet(
    layout: *mut Json,
    at0: i32,
    source: *mut Json,
    duplicate: bool,
) -> *mut Json {
    let a: *mut Json = ensure(layout, c"sheets".as_ptr().cast_mut(), ARRAY);
    if (((((a).is_null() || (count(a) >= 128)) || (at0 < 0)) || (at0 > count(a)))
        || (((duplicate as i32) != 0) && (source).is_null()))
    {
        return null_mut::<Json>();
    }
    let s: *mut Json = new_sheet(layout, false);
    if !(source).is_null() {
        setstr(
            s,
            c"paper".as_ptr().cast_mut(),
            text(source, c"paper".as_ptr().cast_mut()),
        );
        setstr(
            s,
            c"orientation".as_ptr().cast_mut(),
            text(source, c"orientation".as_ptr().cast_mut()),
        );
        setstr(
            s,
            c"number".as_ptr().cast_mut(),
            text(source, c"number".as_ptr().cast_mut()),
        );
    }
    if duplicate {
        let mut name: [i8; 1024] = [0; 1024];
        format_utf8!(
            ((&raw mut name) as *mut i8),
            size_of::<[i8; 1024]>(),
            c"%.1000s (copy)".as_ptr().cast_mut(),
            text(source, c"name".as_ptr().cast_mut())
        );
        setstr(s, c"name".as_ptr().cast_mut(), ((&raw mut name) as *mut i8));
        if !(get(source, c"description".as_ptr().cast_mut())).is_null() {
            setstr(
                s,
                c"description".as_ptr().cast_mut(),
                text(source, c"description".as_ptr().cast_mut()),
            );
        }
        if !(get(source, c"inTable".as_ptr().cast_mut())).is_null() {
            setbool(
                s,
                c"inTable".as_ptr().cast_mut(),
                flag(source, c"inTable".as_ptr().cast_mut()),
            );
        }
        if flag(source, c"noMaster".as_ptr().cast_mut()) {
            setbool(s, c"noMaster".as_ptr().cast_mut(), true);
        }
        let items: *mut Json = put(
            s,
            c"items".as_ptr().cast_mut(),
            copy(sheet_items(layout, source)),
        );
        {
            let mut i: i32 = 0;
            while (i < count(items)) {
                new_key(at(items, i));
                i += 1;
            }
        }
    }
    if (at0 != (count(a) - 1)) {
        exchange_sheet(layout, (count(a) - 1), at0);
    } else {
        renumber(a);
    }
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn delete_sheet(layout: *mut Json, index: i32) -> bool {
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let s: *mut Json = at(a, index);
    let revs: *mut Json = get(layout, c"revisions".as_ptr().cast_mut());
    if (s).is_null() {
        return false;
    }
    {
        let mut k: i32 = (count(revs) - 1);
        while (k >= 0) {
            if is(at(revs, k), c"sheetId".as_ptr().cast_mut(), id(s)) {
                remove_at(revs, k);
            }
            k -= 1;
        }
    }
    remove_at(a, index);
    renumber(a);
    return true;
}

unsafe fn space_after(mut s: *mut i8) -> *mut i8 {
    while (isspace((((*s) as u8) as i32)) != 0) {
        s = (s).add(1);
    }
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn page_range(mut s: *mut i8, pages: i32, out: *mut i32) -> i32 {
    if ((((s).is_null() || (pages < 1)) || (pages > 128)) || (out).is_null()) {
        return 0;
    }
    let mut seen: [bool; 128] = [false; 128];
    let mut n: i32 = 0;
    'cycle1: loop {
        s = space_after(s);
        if ((*s) == 0) {
            return n;
        }
        if ((((*s) as i32) == 44) || (((*s) as i32) == 59)) {
            s = (s).add(1);
            {
                continue 'cycle1;
            }
        }
        if (isdigit((((*s) as u8) as i32)) == 0) {
            return 0;
        }
        let mut end: *mut i8 = null_mut::<i8>();
        let mut a: i32 = strtol(s, (&raw mut end), 10);
        let mut b: i32 = a;
        s = space_after(end);
        if (((((*s) as i32) == 45) || (_strnicmp(s, c"to".as_ptr().cast_mut(), (2usize)) == 0))
            || (strncmp(s, c"\xe2\x80\x93".as_ptr().cast_mut(), (3usize)) == 0))
        {
            s = space_after((s).offset(
                ((if (((*s) as i32) == 45) {
                    1
                } else {
                    (if ((((*s) as i32) == 116) || (((*s) as i32) == 84)) {
                        2
                    } else {
                        3
                    })
                }) as isize),
            ));
            if (isdigit((((*s) as u8) as i32)) == 0) {
                return 0;
            }
            b = strtol(s, (&raw mut end), 10);
            s = space_after(end);
        }
        if (((((*s) as i32) != 0) && (((*s) as i32) != 44)) && (((*s) as i32) != 59)) {
            return 0;
        }
        if (a > b) {
            let t: i32 = a;
            a = b;
            b = t;
        }
        if (a < 1) {
            a = 1;
        }
        if (b > pages) {
            b = pages;
        }
        {
            let mut k: i32 = a;
            while (k <= b) {
                if !(*((&raw mut seen) as *mut bool).offset((k - 1) as isize)) {
                    (*((&raw mut seen) as *mut bool).offset((k - 1) as isize)) = true;
                    (*(out).offset({
                        let place = (&raw mut n);
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (k - 1);
                }
                k += 1;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn output_pages(
    sheets: *mut Json,
    page: i32,
    choice: *mut Json,
    out: *mut i32,
) -> i32 {
    if ((out).is_null() || (count(sheets) > 128)) {
        return 0;
    }
    if is(
        choice,
        c"mode".as_ptr().cast_mut(),
        c"page".as_ptr().cast_mut(),
    ) {
        if (at(sheets, page)).is_null() {
            return 0;
        }
        (*(out).offset(0isize)) = page;
        return 1;
    }
    if (((is(
        choice,
        c"mode".as_ptr().cast_mut(),
        c"range".as_ptr().cast_mut(),
    ) as i32)
        != 0)
        || ((get(choice, c"mode".as_ptr().cast_mut())).is_null()
            && (((*text(choice, c"range".as_ptr().cast_mut())) as i32) != 0)))
    {
        return page_range(
            text(choice, c"range".as_ptr().cast_mut()),
            count(sheets),
            out,
        );
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < count(sheets)) {
            if (count(get(at(sheets, i), c"items".as_ptr().cast_mut())) != 0) {
                (*(out).offset({
                    let place = (&raw mut n);
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = i;
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn item_layer(o: *mut Json) -> *mut i8 {
    let k: *mut i8 = text(o, c"kind".as_ptr().cast_mut());
    if (((strcmp(k, c"plan".as_ptr().cast_mut()) == 0)
        || (strcmp(k, c"view3d".as_ptr().cast_mut()) == 0))
        || (strcmp(k, c"elevation".as_ptr().cast_mut()) == 0))
    {
        return c"views".as_ptr().cast_mut();
    }
    if ((strcmp(k, c"schedule".as_ptr().cast_mut()) == 0)
        || (strcmp(k, c"table".as_ptr().cast_mut()) == 0))
    {
        return c"schedules".as_ptr().cast_mut();
    }
    if ((strcmp(k, c"text".as_ptr().cast_mut()) == 0)
        || (strcmp(k, c"callout".as_ptr().cast_mut()) == 0))
    {
        return c"text".as_ptr().cast_mut();
    }
    if (strcmp(k, c"dim".as_ptr().cast_mut()) == 0) {
        return c"dims".as_ptr().cast_mut();
    }
    return (if (strcmp(k, c"image".as_ptr().cast_mut()) == 0) {
        c"pictures".as_ptr().cast_mut()
    } else {
        c"cad".as_ptr().cast_mut()
    });
}

#[no_mangle]
pub unsafe extern "C" fn sheet_hidden(layout: *mut Json, o: *mut Json) -> bool {
    let layer: *mut i8 = item_layer(o);
    let a: *mut Json = get(layout, c"hidden".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while (i < count(a)) {
            if (strcmp(str(at(a, i)), layer) == 0) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_item_name(o: *mut Json) -> *mut i8 {
    static mut labels: [[*mut i8; 2]; 13] = unsafe {
        [
            [
                c"plan".as_ptr().cast_mut(),
                c"Plan View".as_ptr().cast_mut(),
            ],
            [
                c"view3d".as_ptr().cast_mut(),
                c"3D View".as_ptr().cast_mut(),
            ],
            [
                c"elevation".as_ptr().cast_mut(),
                c"Elevation View".as_ptr().cast_mut(),
            ],
            [
                c"schedule".as_ptr().cast_mut(),
                c"Schedule".as_ptr().cast_mut(),
            ],
            [c"text".as_ptr().cast_mut(), c"Text".as_ptr().cast_mut()],
            [c"image".as_ptr().cast_mut(), c"Picture".as_ptr().cast_mut()],
            [c"line".as_ptr().cast_mut(), c"Line".as_ptr().cast_mut()],
            [c"rect".as_ptr().cast_mut(), c"Box".as_ptr().cast_mut()],
            [c"circle".as_ptr().cast_mut(), c"Circle".as_ptr().cast_mut()],
            [
                c"cloud".as_ptr().cast_mut(),
                c"Revision Cloud".as_ptr().cast_mut(),
            ],
            [c"dim".as_ptr().cast_mut(), c"Dimension".as_ptr().cast_mut()],
            [
                c"callout".as_ptr().cast_mut(),
                c"Callout".as_ptr().cast_mut(),
            ],
            [
                c"table".as_ptr().cast_mut(),
                c"Layout Table".as_ptr().cast_mut(),
            ],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 13]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if is(
                o,
                c"kind".as_ptr().cast_mut(),
                (*(((&raw mut labels) as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize)),
            ) {
                return (*(((&raw mut labels) as *mut [*mut i8; 2]).offset(i as isize)
                    as *mut *mut i8)
                    .offset(1isize));
            }
            i += 1;
        }
    }
    return text(o, c"kind".as_ptr().cast_mut());
}

unsafe fn create_item(layout: *mut Json, s: *mut Json, kind: *mut i8) -> *mut Json {
    if ((s).is_null() || (count(sheet_items(layout, s)) >= 2048)) {
        return null_mut::<Json>();
    }
    let master: bool = is(
        s,
        c"id".as_ptr().cast_mut(),
        c"__master__".as_ptr().cast_mut(),
    );
    let o: *mut Json = create(
        (if ((master as i32) != 0) { layout } else { s }),
        (if ((master as i32) != 0) {
            c"master".as_ptr().cast_mut()
        } else {
            c"items".as_ptr().cast_mut()
        }),
        null_mut::<i8>(),
    );
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_point(pos: V, snap: bool) -> V {
    return (if ((snap as i32) != 0) {
        v(
            (round(((pos).x / 0.0625f64)) * 0.0625f64),
            (round(((pos).y / 0.0625f64)) * 0.0625f64),
        )
    } else {
        pos
    });
}

unsafe fn span(o: *mut Json) -> V {
    return v(
        num(o, c"w".as_ptr().cast_mut()),
        num(o, c"h".as_ptr().cast_mut()),
    );
}

unsafe fn set_span(o: *mut Json, d: V) {
    setnum(o, c"w".as_ptr().cast_mut(), (d).x);
    setnum(o, c"h".as_ptr().cast_mut(), (d).y);
}

unsafe fn set_box(o: *mut Json, a: V, b: V) {
    setxy(o, v(fmin((a).x, (b).x), fmin((a).y, (b).y)));
    set_span(
        o,
        v(
            fmax(0.05f64, fabs(((b).x - (a).x))),
            fmax(0.05f64, fabs(((b).y - (a).y))),
        ),
    );
}

unsafe fn dimension_shift(o: *mut Json) -> V {
    return mul(
        perp(unit(span(o))),
        (-number(o, c"offset".as_ptr().cast_mut(), 0.375f64)),
    );
}

#[no_mangle]
pub unsafe extern "C" fn sheet_bounds(layout: *mut Json, s: *mut Json, o: *mut Json) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    if (o).is_null() {
        return b;
    }
    let pos: V = xy(o);
    let mut size: V = span(o);
    if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
        (size).y = sheet_text(null_mut::<c_void>(), layout, s, o);
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    ) {
        size = schedule_dimensions(schedule_content(plan(), o), o, true);
    }
    if is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut()) {
        let t: *mut Json = layout_table(layout, s, o);
        size = schedule_dimensions(t, o, true);
        drop(t);
    }
    include((&raw mut b), pos);
    include((&raw mut b), add(pos, size));
    if is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) {
        let shift: V = dimension_shift(o);
        include((&raw mut b), add(pos, shift));
        include((&raw mut b), add(add(pos, size), shift));
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_hit(layout: *mut Json, s: *mut Json, pos: V, tolerance: f64) -> i32 {
    let items: *mut Json = sheet_items(layout, s);
    {
        let mut i: i32 = (count(items) - 1);
        'cycle1: while (i >= 0) {
            {
                let o: *mut Json = at(items, i);
                if sheet_hidden(layout, o) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut hit: f64 = tolerance;
                let b: Bounds = sheet_bounds(layout, s, o);
                if (((((pos).x < (((b).lo).x - tolerance))
                    || ((pos).x > (((b).hi).x + tolerance)))
                    || ((pos).y < (((b).lo).y - tolerance)))
                    || ((pos).y > (((b).hi).y + tolerance)))
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if two_point_item(o) {
                    let mut a: V = xy(o);
                    let mut z: V = add(a, span(o));
                    if is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) {
                        let shift: V = dimension_shift(o);
                        if ((dist(pos, closest(pos, a, add(a, shift))) <= tolerance)
                            || (dist(pos, closest(pos, z, add(z, shift))) <= tolerance))
                        {
                            return i;
                        }
                        a = add(a, shift);
                        z = add(z, shift);
                        hit = fmax(
                            tolerance,
                            (num(o, c"fontSize".as_ptr().cast_mut()) / 72.0f64),
                        );
                    }
                    if (dist(pos, closest(pos, a, z)) <= hit) {
                        return i;
                    }
                } else if ((((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"circle".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) as i32)
                        != 0))
                    || ((is(o, c"kind".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32)
                        != 0))
                {
                    let solid: bool = (((*text(o, c"fill".as_ptr().cast_mut())) as i32) != 0);
                    if is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    ) {
                        let center: V = mul(add((b).lo, (b).hi), 0.5f64);
                        let radius: V = sub((b).hi, center);
                        let d: V = sub(pos, center);
                        let r: f64 = hypot(
                            ((d).x / fmax(0.001f64, (radius).x)),
                            ((d).y / fmax(0.001f64, (radius).y)),
                        );
                        if ((((solid as i32) != 0) && (r < 1.0f64))
                            || ((fabs((r - 1.0f64)) * fmin((radius).x, (radius).y)) <= tolerance))
                        {
                            return i;
                        }
                    } else if (((solid as i32) != 0)
                        || (fmin(
                            fmin(((pos).x - ((b).lo).x), (((b).hi).x - (pos).x)),
                            fmin(((pos).y - ((b).lo).y), (((b).hi).y - (pos).y)),
                        ) <= tolerance))
                    {
                        return i;
                    }
                } else {
                    return i;
                }
            }
            i -= 1;
        }
    }
    return (-1i32);
}

#[no_mangle]
pub unsafe extern "C" fn draw_sheet_item(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    from: V,
    to: V,
) -> *mut Json {
    static mut kinds: [*mut i8; 10] = unsafe {
        [
            c"text".as_ptr().cast_mut(),
            c"callout".as_ptr().cast_mut(),
            c"dim".as_ptr().cast_mut(),
            c"line".as_ptr().cast_mut(),
            c"line".as_ptr().cast_mut(),
            c"rect".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
            c"cloud".as_ptr().cast_mut(),
            c"table".as_ptr().cast_mut(),
            c"table".as_ptr().cast_mut(),
        ]
    };
    if ((cmd < LY_TEXT) || (cmd > LY_REVISIONS)) {
        return null_mut::<Json>();
    }
    let o: *mut Json = create_item(
        layout,
        s,
        (*((&raw mut kinds) as *mut *mut i8).offset((cmd - LY_TEXT) as isize)),
    );
    if (o).is_null() {
        return null_mut::<Json>();
    }
    setxy(o, from);
    let tiny: bool = (dist(from, to) < 0.1f64);
    if (cmd == LY_TEXT) {
        set_span(o, v(3.0f64, 0.5f64));
        setstr(o, c"text".as_ptr().cast_mut(), c"Text".as_ptr().cast_mut());
        setnum(o, c"fontSize".as_ptr().cast_mut(), 12.0f64);
        setstr(o, c"align".as_ptr().cast_mut(), c"left".as_ptr().cast_mut());
    } else if (cmd == LY_CALLOUT) {
        set_span(o, v(0.625f64, 0.625f64));
        setstr(
            o,
            c"shape".as_ptr().cast_mut(),
            c"split".as_ptr().cast_mut(),
        );
        setstr(o, c"text".as_ptr().cast_mut(), c"1".as_ptr().cast_mut());
        setstr(
            o,
            c"sub".as_ptr().cast_mut(),
            text(s, c"number".as_ptr().cast_mut()),
        );
        setnum(o, c"fontSize".as_ptr().cast_mut(), 10.0f64);
        setnum(o, c"weight".as_ptr().cast_mut(), 0.35f64);
        setxy(o, sub(from, mul(span(o), 0.5f64)));
    } else if ((cmd == LY_PAGES) || (cmd == LY_REVISIONS)) {
        setstr(
            o,
            c"table".as_ptr().cast_mut(),
            (if (cmd == LY_PAGES) {
                c"pages".as_ptr().cast_mut()
            } else {
                c"revisions".as_ptr().cast_mut()
            }),
        );
        setnum(o, c"fontSize".as_ptr().cast_mut(), 9.0f64);
        setbool(o, c"showTitle".as_ptr().cast_mut(), true);
        setnum(o, c"w".as_ptr().cast_mut(), 6.0f64);
        let t: *mut Json = layout_table(layout, s, o);
        setnum(
            o,
            c"h".as_ptr().cast_mut(),
            (schedule_dimensions(t, o, true)).y,
        );
        drop(t);
    } else {
        if two_point_item(o) {
            set_span(
                o,
                (if ((tiny as i32) != 0) {
                    v(2.0f64, 0.0f64)
                } else {
                    sub(to, from)
                }),
            );
        } else {
            set_box(
                o,
                from,
                (if ((tiny as i32) != 0) {
                    add(
                        from,
                        (if (cmd == LY_CIRCLE) {
                            v(1.0f64, 1.0f64)
                        } else {
                            v(2.0f64, 1.25f64)
                        }),
                    )
                } else {
                    to
                }),
            );
        }
        if (cmd == LY_DIM) {
            setnum(o, c"offset".as_ptr().cast_mut(), 0.375f64);
            setnum(o, c"fontSize".as_ptr().cast_mut(), 9.0f64);
            setstr(
                o,
                c"measure".as_ptr().cast_mut(),
                c"auto".as_ptr().cast_mut(),
            );
        } else {
            setnum(o, c"weight".as_ptr().cast_mut(), 0.35f64);
            setstr(
                o,
                c"color".as_ptr().cast_mut(),
                (if (cmd == LY_CLOUD) {
                    c"#c62828".as_ptr().cast_mut()
                } else {
                    c"#000000".as_ptr().cast_mut()
                }),
            );
            if (cmd == LY_ARROW) {
                setbool(o, c"arrowEnd".as_ptr().cast_mut(), true);
            }
        }
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn resize_sheet_item(
    o: *mut Json,
    original: *mut Json,
    handle: i32,
    mut to: V,
    aspect: bool,
) {
    let pos: V = xy(original);
    let size: V = span(original);
    let end: V = add(pos, size);
    if two_point_item(original) {
        if ((handle == 2)
            && ((is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32) != 0))
        {
            setnum(
                o,
                c"offset".as_ptr().cast_mut(),
                (-dot(sub(to, pos), perp(unit(size)))),
            );
        } else if (handle == 0) {
            setxy(o, to);
            set_span(o, sub(end, to));
        } else {
            set_span(o, sub(to, pos));
        }
        return;
    }
    let west: bool = (((handle == 0) || (handle == 3)) || (handle == 7));
    let north: bool = (((handle == 0) || (handle == 1)) || (handle == 4));
    let x: bool = ((handle != 4) && (handle != 6));
    let y: bool = ((handle != 5) && (handle != 7));
    if is(
        original,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    ) {
        let table: *mut Json = schedule_content(plan(), original);
        let before: V = schedule_dimensions(table, original, true);
        let columns: i32 = schedule_columns(table, original);
        if (handle == 6) {
            let wrap: f64 = fmax(0.75f64, ((to).y - (pos).y));
            if (wrap
                >= (number(
                    original,
                    c"wrap".as_ptr().cast_mut(),
                    ((before).y - 0.06f64),
                ) + 0.01f64))
            {
                unset(o, c"wrap".as_ptr().cast_mut());
            } else {
                setnum(o, c"wrap".as_ptr().cast_mut(), wrap);
            }
        } else if x {
            let total: f64 = (if ((west as i32) != 0) {
                (((pos).x + (before).x) - (to).x)
            } else {
                ((to).x - (pos).x)
            });
            setnum(
                o,
                c"w".as_ptr().cast_mut(),
                fmax(
                    0.5f64,
                    ((total - (0.25f64 * ((columns - 1) as f64))) / (columns as f64)),
                ),
            );
            if west {
                setnum(
                    o,
                    c"x".as_ptr().cast_mut(),
                    (((pos).x + (before).x) - (schedule_dimensions(table, o, true)).x),
                );
            }
        }
        setnum(
            o,
            c"h".as_ptr().cast_mut(),
            (schedule_dimensions(table, o, true)).y,
        );
        return;
    }
    if (((is(
        original,
        c"kind".as_ptr().cast_mut(),
        c"text".as_ptr().cast_mut(),
    ) as i32)
        != 0)
        || ((is(
            original,
            c"kind".as_ptr().cast_mut(),
            c"table".as_ptr().cast_mut(),
        ) as i32)
            != 0))
    {
        if x {
            let width: f64 = fmax(
                0.25f64,
                (if ((west as i32) != 0) {
                    ((end).x - (to).x)
                } else {
                    ((to).x - (pos).x)
                }),
            );
            setnum(o, c"w".as_ptr().cast_mut(), width);
            if west {
                setnum(o, c"x".as_ptr().cast_mut(), ((end).x - width));
            }
        }
        return;
    }
    let fixed: V = v(
        (if ((west as i32) != 0) {
            (end).x
        } else {
            (pos).x
        }),
        (if ((north as i32) != 0) {
            (end).y
        } else {
            (pos).y
        }),
    );
    if !x {
        (to).x = (end).x;
    }
    if !y {
        (to).y = (end).y;
    }
    if ((((((x as i32) != 0) && ((y as i32) != 0)) && ((aspect as i32) != 0))
        && ((size).x > 0.0f64))
        && ((size).y > 0.0f64))
    {
        let ratio: f64 = ((size).x / (size).y);
        if (fabs(((to).x - (fixed).x)) > (fabs(((to).y - (fixed).y)) * ratio)) {
            (to).y =
                ((fixed).y + copysign((fabs(((to).x - (fixed).x)) / ratio), ((to).y - (fixed).y)));
        } else {
            (to).x =
                ((fixed).x + copysign((fabs(((to).y - (fixed).y)) * ratio), ((to).x - (fixed).x)));
        }
    }
    set_box(o, fixed, to);
    if (((is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0)
        || ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ) as i32)
            != 0))
    {
        let center: V = add(xy(o), mul(span(o), 0.5f64));
        let shift: V = mul(
            sub(center, add(pos, mul(size, 0.5f64))),
            (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(original) as isize))
                .divisor,
        );
        setnum(
            o,
            c"cx".as_ptr().cast_mut(),
            (num(original, c"cx".as_ptr().cast_mut()) + (shift).x),
        );
        setnum(
            o,
            c"cy".as_ptr().cast_mut(),
            (num(original, c"cy".as_ptr().cast_mut())
                + (if ((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                {
                    (-(shift).y)
                } else {
                    (shift).y
                })),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn sheet_dimension(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    out: *mut i8,
) {
    let mut divisor: f64 = 1.0f64;
    let len: f64 = length(span(o));
    let measure: *mut i8 = text(o, c"measure".as_ptr().cast_mut());
    if (((*measure) == 0) || (strcmp(measure, c"auto".as_ptr().cast_mut()) == 0)) {
        let pos: V = add(xy(o), mul(span(o), 0.5f64));
        let mut best: f64 = 1.000001f64;
        let items: *mut Json = sheet_items(layout, s);
        {
            let mut i: i32 = (count(items) - 1);
            'cycle1: while (i >= 0) {
                {
                    let a: *mut Json = at(items, i);
                    if (!is(a, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut())
                        && !is(
                            a,
                            c"kind".as_ptr().cast_mut(),
                            c"elevation".as_ptr().cast_mut(),
                        ))
                    {
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    let p: V = xy(a);
                    let end: V = add(p, span(a));
                    let d: f64 = dist(
                        pos,
                        v(
                            clamp((pos).x, (p).x, (end).x),
                            clamp((pos).y, (p).y, (end).y),
                        ),
                    );
                    if (d < best) {
                        best = d;
                        divisor = (*((&raw mut scales) as *mut DrawingScale)
                            .offset(scale_index(a) as isize))
                        .divisor;
                    }
                    if (d == 0.0) {
                        break 'cycle1;
                    }
                }
                i -= 1;
            }
        }
    } else if !(strcmp(measure, c"page".as_ptr().cast_mut()) == 0) {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[DrawingScale; 13]>() / size_of::<DrawingScale>()) as i32)) {
                if (strcmp(
                    (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).name,
                    measure,
                ) == 0)
                {
                    divisor =
                        (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor;
                }
                i += 1;
            }
        }
    }
    if (divisor == 1.0f64) {
        format_length(out, len, INCHES, 16);
    } else {
        plan_length(out, (len * divisor), plan());
    }
}

#[no_mangle]
pub unsafe extern "C" fn layout_table(layout: *mut Json, s: *mut Json, o: *mut Json) -> *mut Json {
    let rev: bool = is(
        o,
        c"table".as_ptr().cast_mut(),
        c"revisions".as_ptr().cast_mut(),
    );
    let mut page_keys: [*mut i8; 3] = [
        c"number".as_ptr().cast_mut(),
        c"name".as_ptr().cast_mut(),
        c"description".as_ptr().cast_mut(),
    ];
    let mut rev_keys: [*mut i8; 4] = [
        c"number".as_ptr().cast_mut(),
        c"date".as_ptr().cast_mut(),
        c"description".as_ptr().cast_mut(),
        c"by".as_ptr().cast_mut(),
    ];
    let mut page_labels: [*mut i8; 3] = [
        c"Page".as_ptr().cast_mut(),
        c"Title".as_ptr().cast_mut(),
        c"Description".as_ptr().cast_mut(),
    ];
    let mut rev_labels: [*mut i8; 4] = [
        c"Rev.".as_ptr().cast_mut(),
        c"Date".as_ptr().cast_mut(),
        c"Description".as_ptr().cast_mut(),
        c"By".as_ptr().cast_mut(),
    ];
    let n: i32 = (if ((rev as i32) != 0) {
        ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)
    } else {
        ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)
    });
    let t: *mut Json = node(OBJECT);
    let cols: *mut Json = put(t, c"columns".as_ptr().cast_mut(), node(ARRAY));
    let rows: *mut Json = put(t, c"rows".as_ptr().cast_mut(), node(ARRAY));
    setstr(
        t,
        c"title".as_ptr().cast_mut(),
        (if ((rev as i32) != 0) {
            c"Revisions".as_ptr().cast_mut()
        } else {
            c"Index of Sheets".as_ptr().cast_mut()
        }),
    );
    {
        let mut i: i32 = 0;
        while (i < n) {
            {
                let c: *mut Json = push(cols, node(OBJECT));
                setstr(
                    c,
                    c"label".as_ptr().cast_mut(),
                    (if ((rev as i32) != 0) {
                        (*((&raw mut rev_labels) as *mut *mut i8).offset(i as isize))
                    } else {
                        (*((&raw mut page_labels) as *mut *mut i8).offset(i as isize))
                    }),
                );
                setstr(
                    c,
                    c"key".as_ptr().cast_mut(),
                    (if ((rev as i32) != 0) {
                        (*((&raw mut rev_keys) as *mut *mut i8).offset(i as isize))
                    } else {
                        (*((&raw mut page_keys) as *mut *mut i8).offset(i as isize))
                    }),
                );
                setstr(
                    c,
                    c"align".as_ptr().cast_mut(),
                    (if ((i == 0) || (((rev as i32) != 0) && (i == 3))) {
                        c"center".as_ptr().cast_mut()
                    } else {
                        c"left".as_ptr().cast_mut()
                    }),
                );
            }
            i += 1;
        }
    }
    let a: *mut Json = get(
        layout,
        (if ((rev as i32) != 0) {
            c"revisions".as_ptr().cast_mut()
        } else {
            c"sheets".as_ptr().cast_mut()
        }),
    );
    {
        let mut i: i32 = 0;
        'cycle2: while (i < count(a)) {
            {
                let r: *mut Json = at(a, i);
                if ((if ((rev as i32) != 0) {
                    (((((*text(r, c"sheetId".as_ptr().cast_mut())) as i32) != 0)
                        && !is(r, c"sheetId".as_ptr().cast_mut(), id(s)))
                        as i32)
                } else {
                    (!option(r, c"inTable".as_ptr().cast_mut(), true) as i32)
                }) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let line: *mut Json = push(rows, node(ARRAY));
                {
                    let mut j: i32 = 0;
                    while (j < n) {
                        push(
                            line,
                            string_value(text(
                                r,
                                (if ((rev as i32) != 0) {
                                    (*((&raw mut rev_keys) as *mut *mut i8).offset(j as isize))
                                } else {
                                    (*((&raw mut page_keys) as *mut *mut i8).offset(j as isize))
                                }),
                            )),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return t;
}

#[no_mangle]
pub unsafe extern "C" fn drawing_setup(p: *mut Json) -> *mut Json {
    let stored: *mut Json = get(p, c"drawingSheet".as_ptr().cast_mut());
    let a: *mut Json = (if (!(stored).is_null() && ((*stored).kind == OBJECT)) {
        copy(stored)
    } else {
        node(OBJECT)
    });
    let metric: bool = (units(p) >= MM);
    if !valid_paper(a) {
        setstr(
            a,
            c"paper".as_ptr().cast_mut(),
            (if ((metric as i32) != 0) {
                c"a3".as_ptr().cast_mut()
            } else {
                c"tabloid".as_ptr().cast_mut()
            }),
        );
    }
    if !is(
        a,
        c"orientation".as_ptr().cast_mut(),
        c"portrait".as_ptr().cast_mut(),
    ) {
        setstr(
            a,
            c"orientation".as_ptr().cast_mut(),
            c"landscape".as_ptr().cast_mut(),
        );
    }
    if !is(
        a,
        c"scale".as_ptr().cast_mut(),
        (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(a) as isize)).name,
    ) {
        setstr(
            a,
            c"scale".as_ptr().cast_mut(),
            (if ((metric as i32) != 0) {
                c"1:50".as_ptr().cast_mut()
            } else {
                c"1/4".as_ptr().cast_mut()
            }),
        );
    }
    if (get(a, c"titleBlock".as_ptr().cast_mut())).is_null() {
        setbool(a, c"titleBlock".as_ptr().cast_mut(), true);
    }
    return a;
}

unsafe fn outline_center(p: *mut Json, level: *mut i8) -> V {
    let a: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut pass: i32 = 0;
        while ((pass < 2) && !(b).valid) {
            {
                let mut i: i32 = 0;
                'cycle2: while (i < count(a)) {
                    {
                        let w: *mut Json = at(a, i);
                        if ((pass == 0) && !is(w, c"levelId".as_ptr().cast_mut(), level)) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        include((&raw mut b), pt(w, c"a".as_ptr().cast_mut()));
                        include((&raw mut b), pt(w, c"b".as_ptr().cast_mut()));
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    return (if (((b).valid as i32) != 0) {
        mul(add((b).lo, (b).hi), 0.5f64)
    } else {
        v(0.0f64, 0.0f64)
    });
}

unsafe fn print_defaults(p: *mut Json, setup: *mut Json) -> *mut Json {
    let layout: *mut Json = node(OBJECT);
    let d: *mut Json = put(layout, c"defaults".as_ptr().cast_mut(), node(OBJECT));
    let base: *mut Json = get(p, c"layout".as_ptr().cast_mut());
    merge_fields(d, get(base, c"defaults".as_ptr().cast_mut()));
    setstr(
        d,
        c"paper".as_ptr().cast_mut(),
        text(setup, c"paper".as_ptr().cast_mut()),
    );
    setstr(
        d,
        c"orientation".as_ptr().cast_mut(),
        text(setup, c"orientation".as_ptr().cast_mut()),
    );
    if !flag(setup, c"titleBlock".as_ptr().cast_mut()) {
        setstr(d, c"strip".as_ptr().cast_mut(), c"none".as_ptr().cast_mut());
        setbool(d, c"border".as_ptr().cast_mut(), false);
    } else {
        if !(get(base, c"titleBlock".as_ptr().cast_mut())).is_null() {
            put(
                layout,
                c"titleBlock".as_ptr().cast_mut(),
                copy(get(base, c"titleBlock".as_ptr().cast_mut())),
            );
        }
        if !(get(base, c"master".as_ptr().cast_mut())).is_null() {
            put(
                layout,
                c"master".as_ptr().cast_mut(),
                copy(get(base, c"master".as_ptr().cast_mut())),
            );
        }
    }
    return layout;
}

#[no_mangle]
pub unsafe extern "C" fn drawing_outline(
    p: *mut Json,
    level: *mut i8,
    outside: *mut Bounds,
    printable: *mut Bounds,
    label: *mut i8,
) -> bool {
    if (find_id(get(p, c"levels".as_ptr().cast_mut()), level)).is_null() {
        return false;
    }
    let setup: *mut Json = drawing_setup(p);
    let layout: *mut Json = print_defaults(p, setup);
    let b: PaperFrame = sheet_frame(layout, setup);
    let scale: f64 =
        (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(setup) as isize)).divisor;
    let center: V = outline_center(p, level);
    let half: V = mul(v((b).w, (b).h), (0.5f64 * scale));
    (*outside) = Bounds {
        lo: sub(center, half),
        hi: add(center, half),
        valid: true,
    };
    let margin: f64 = ((b).m + (b).pad);
    (*printable) = Bounds {
        lo: add((*outside).lo, mul(v(margin, margin), scale)),
        hi: sub(
            (*outside).hi,
            mul(v((margin + (b).right), (margin + (b).bottom)), scale),
        ),
        valid: true,
    };
    snprintf(
        label,
        (128usize),
        c"Drawing sheet  %s  %s  %s%s".as_ptr().cast_mut(),
        text(setup, c"paper".as_ptr().cast_mut()),
        text(setup, c"orientation".as_ptr().cast_mut()),
        text(setup, c"scale".as_ptr().cast_mut()),
        (if (scale_index(setup) < 9) {
            c"\" = 1'-0\"".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        }),
    );
    drop(setup);
    drop(layout);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn quick_page(p: *mut Json, setup: *mut Json, fit: bool) -> *mut Json {
    let layout: *mut Json = print_defaults(p, setup);
    let s: *mut Json = new_sheet(layout, false);
    let mut level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(setup, c"levelId".as_ptr().cast_mut()),
    );
    if (level).is_null() {
        level = floor_data();
    }
    let o: *mut Json = create(s, c"items".as_ptr().cast_mut(), id(level));
    setstr(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut());
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        text(level, c"name".as_ptr().cast_mut()),
    );
    setstr(
        o,
        c"title".as_ptr().cast_mut(),
        text(s, c"name".as_ptr().cast_mut()),
    );
    setstr(
        o,
        c"layerSetId".as_ptr().cast_mut(),
        (if (((*text(setup, c"layerSetId".as_ptr().cast_mut())) as i32) != 0) {
            text(setup, c"layerSetId".as_ptr().cast_mut())
        } else {
            text(p, c"activeLayerSet".as_ptr().cast_mut())
        }),
    );
    setbool(o, c"showTitle".as_ptr().cast_mut(), false);
    setbool(
        o,
        c"mono".as_ptr().cast_mut(),
        flag(setup, c"mono".as_ptr().cast_mut()),
    );
    fit_item(layout, s, o);
    if !fit {
        let b: PaperFrame = sheet_frame(layout, s);
        let center: V = outline_center(p, id(level));
        let scale: f64 =
            (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(setup) as isize)).divisor;
        setstr(
            o,
            c"scale".as_ptr().cast_mut(),
            (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(setup) as isize)).name,
        );
        setnum(
            o,
            c"cx".as_ptr().cast_mut(),
            ((center).x - (((b).right * scale) * 0.5f64)),
        );
        setnum(
            o,
            c"cy".as_ptr().cast_mut(),
            ((center).y - (((b).bottom * scale) * 0.5f64)),
        );
    }
    return layout;
}

#[no_mangle]
pub unsafe extern "C" fn scale_fits(p: *mut Json, setup: *mut Json) -> bool {
    let layout: *mut Json = print_defaults(p, setup);
    let space: V = floor_space(sheet_frame(layout, setup), true);
    let size: V = floor_box(sheet_plan_extent(setup));
    drop(layout);
    let scale: f64 =
        (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(setup) as isize)).divisor;
    return ((((size).x / scale) <= ((space).x - 0.6f64))
        && (((size).y / scale) <= ((space).y - 0.6f64)));
}

#[no_mangle]
pub unsafe extern "C" fn quick_sheets(p: *mut Json, setup: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut order: [*mut Json; 128] = [null_mut::<Json>(); 128];
    let mut first: *mut Json = null_mut::<Json>();
    let mut n: i32 = 0;
    if is(
        setup,
        c"levelId".as_ptr().cast_mut(),
        c"*".as_ptr().cast_mut(),
    ) {
        {
            let mut pass: i32 = 0;
            while (pass < 2) {
                {
                    {
                        let mut i: i32 = 0;
                        'cycle2: while (i < count(levels)) {
                            {
                                let l: *mut Json = at(levels, i);
                                if ((is(
                                    l,
                                    c"kind".as_ptr().cast_mut(),
                                    c"floor".as_ptr().cast_mut(),
                                ) as i32)
                                    != ((pass == 0) as i32))
                                {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                if (first).is_null() {
                                    first = l;
                                }
                                {
                                    let mut j: i32 = 0;
                                    'cycle3: while (j < count(walls)) {
                                        if is(at(walls, j), c"levelId".as_ptr().cast_mut(), id(l)) {
                                            if (n >= 128) {
                                                return null_mut::<Json>();
                                            }
                                            (*((&raw mut order) as *mut *mut Json).offset({
                                                let place = (&raw mut n);
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = l;
                                            break 'cycle3;
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            i += 1;
                        }
                    }
                }
                pass += 1;
            }
        }
        if ((n == 0) && !(first).is_null()) {
            (*((&raw mut order) as *mut *mut Json).offset({
                let place = (&raw mut n);
                let old = *place;
                *place += 1;
                old
            } as isize)) = first;
        }
    } else {
        let mut l: *mut Json = find_id(levels, text(setup, c"levelId".as_ptr().cast_mut()));
        if ((l).is_null() && ((*text(setup, c"levelId".as_ptr().cast_mut())) == 0)) {
            l = floor_data();
        }
        if !(l).is_null() {
            (*((&raw mut order) as *mut *mut Json).offset({
                let place = (&raw mut n);
                let old = *place;
                *place += 1;
                old
            } as isize)) = l;
        }
    }
    if (n == 0) {
        return null_mut::<Json>();
    }
    let layout: *mut Json = print_defaults(p, setup);
    let scale: i32 = (if ((is(
        setup,
        c"scale".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    ) as i32)
        != 0)
    {
        (-1i32)
    } else {
        scale_index(setup)
    });
    {
        let mut i: i32 = 0;
        while (i < n) {
            {
                let l: *mut Json = (*((&raw mut order) as *mut *mut Json).offset(i as isize));
                let s: *mut Json = new_sheet(layout, false);
                let o: *mut Json = create(s, c"items".as_ptr().cast_mut(), id(l));
                floor_view(
                    layout,
                    s,
                    o,
                    l,
                    text(setup, c"layerSetId".as_ptr().cast_mut()),
                    scale,
                );
                setstr(
                    s,
                    c"name".as_ptr().cast_mut(),
                    text(o, c"title".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    return layout;
}

unsafe fn image_storage(layout: *mut Json, key: *mut i8) -> *mut Json {
    let value: *mut Json = get(get(layout, c"_pictures".as_ptr().cast_mut()), key);
    return (if !(value).is_null() {
        value
    } else {
        get(get(plan(), c"layoutImages".as_ptr().cast_mut()), key)
    });
}

/* Store each distinct image once, even if the same image has been copied
from another page or an undo restored it with a different key. */

unsafe fn store_picture(
    added: *mut Json,
    name: *mut i8,
    data: *mut i8,
    replacing: *mut i8,
) -> *mut i8 {
    let store: *mut Json = get(plan(), c"layoutImages".as_ptr().cast_mut());
    if (((added).is_null() || ((*added).kind != OBJECT)) || ((*data) == 0)) {
        return null_mut::<i8>();
    }
    let mut total: usize = strlen(data);
    let mut entries: i32 = 0;
    {
        let mut pass: i32 = 0;
        while (pass < 2) {
            {
                let a: *mut Json = (if (pass != 0) { added } else { store });
                {
                    let mut i: i32 = 0;
                    'cycle2: while (i < count(a)) {
                        {
                            let r: *mut Json = at(a, i);
                            if (!((*r).key).is_null() && (strcmp(data, str(r)) == 0)) {
                                return (*r).key;
                            }
                            if ((!(replacing).is_null() && !((*r).key).is_null())
                                && (strcmp((*r).key, replacing) == 0))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            total += strlen(str(r));
                            entries += 1;
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    if ((total > (((12u32 * 1024u32) * 1024u32) as usize)) || (entries >= 256)) {
        return null_mut::<i8>();
    }
    let mut code: [i8; 128] = [0; 128];
    let mut key: *mut i8 = name;
    {
        let mut n: i32 = 1;
        while (!(get(store, key)).is_null() || !(get(added, key)).is_null()) {
            {
                format_utf8!(
                    ((&raw mut code) as *mut i8),
                    size_of::<[i8; 128]>(),
                    c"pic-%.90s-%d".as_ptr().cast_mut(),
                    name,
                    n
                );
                key = ((&raw mut code) as *mut i8);
            }
            n += 1;
        }
    }
    return (*put(added, key, string_value(data))).key;
}

#[no_mangle]
pub unsafe extern "C" fn copy_sheet_pictures(layout: *mut Json, items: *mut Json) -> *mut Json {
    let pictures: *mut Json = node(OBJECT);
    let mut bytes: usize = (0usize);
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(items)) {
            {
                let item: *mut Json = at(items, i);
                let key: *mut i8 = text(item, c"imageId".as_ptr().cast_mut());
                if ((((*key) == 0) || !(get(pictures, key)).is_null())
                    || (!is(
                        item,
                        c"kind".as_ptr().cast_mut(),
                        c"image".as_ptr().cast_mut(),
                    ) && !is(
                        item,
                        c"kind".as_ptr().cast_mut(),
                        c"view3d".as_ptr().cast_mut(),
                    )))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let data: *mut Json = image_storage(layout, key);
                bytes += strlen(str(data));
                if ((((*str(data)) == 0) || (bytes > (((12u32 * 1024u32) * 1024u32) as usize)))
                    || (count(pictures) >= 256))
                {
                    drop(pictures);
                    return null_mut::<Json>();
                }
                put(pictures, key, copy(data));
            }
            i += 1;
        }
    }
    return pictures;
}

#[no_mangle]
pub unsafe extern "C" fn paste_sheet_pictures(
    layout: *mut Json,
    items: *mut Json,
    pictures: *mut Json,
) -> bool {
    if (count(pictures) == 0) {
        return true;
    }
    let extra: *mut Json = get(layout, c"_pictures".as_ptr().cast_mut());
    let added: *mut Json = (if !(extra).is_null() {
        copy(extra)
    } else {
        node(OBJECT)
    });
    let keys: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while (i < count(pictures)) {
            {
                let data: *mut Json = at(pictures, i);
                let key: *mut i8 = store_picture(added, (*data).key, str(data), null_mut::<i8>());
                if (key).is_null() {
                    drop(added);
                    drop(keys);
                    return false;
                }
                setstr(keys, (*data).key, key);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < count(items)) {
            {
                let o: *mut Json = at(items, i);
                let key: *mut i8 = text(keys, text(o, c"imageId".as_ptr().cast_mut()));
                if ((*key) != 0) {
                    setstr(o, c"imageId".as_ptr().cast_mut(), key);
                }
            }
            i += 1;
        }
    }
    drop(keys);
    if (count(added) != 0) {
        put(layout, c"_pictures".as_ptr().cast_mut(), added);
    } else {
        drop(added);
    }
    return true;
}

unsafe fn unused_picture(layout: *mut Json, o: *mut Json) -> *mut i8 {
    let key: *mut i8 = text(o, c"imageId".as_ptr().cast_mut());
    if ((*key) == 0) {
        return null_mut::<i8>();
    }
    let sheets: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    {
        let mut j: i32 = (-1i32);
        while (j < count(sheets)) {
            {
                let items: *mut Json = (if (j < 0) {
                    get(layout, c"master".as_ptr().cast_mut())
                } else {
                    get(at(sheets, j), c"items".as_ptr().cast_mut())
                });
                {
                    let mut i: i32 = 0;
                    while (i < count(items)) {
                        {
                            let item: *mut Json = at(items, i);
                            if ((item != o)
                                && ((is(item, c"imageId".as_ptr().cast_mut(), key) as i32) != 0))
                            {
                                return null_mut::<i8>();
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    return key;
}

#[no_mangle]
pub unsafe extern "C" fn replace_layout_picture(
    layout: *mut Json,
    o: *mut Json,
    path: *mut u16,
) -> bool {
    if !is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) {
        return false;
    }
    let image: *mut Json = node(OBJECT);
    if !import_picture(path, image, 2048, null_mut::<u32>()) {
        drop(image);
        return false;
    }
    let mut code: [i8; 128] = [0; 128];
    format_utf8!(
        ((&raw mut code) as *mut i8),
        size_of::<[i8; 128]>(),
        c"pic-%.100s-1".as_ptr().cast_mut(),
        id(o)
    );
    let added: *mut Json = ensure(layout, c"_pictures".as_ptr().cast_mut(), OBJECT);
    let previous: *mut i8 = unused_picture(layout, o);
    let key: *mut i8 = store_picture(
        added,
        ((&raw mut code) as *mut i8),
        text(image, c"dataUrl".as_ptr().cast_mut()),
        previous,
    );
    if ((!(key).is_null() && !(previous).is_null()) && !(strcmp(previous, key) == 0)) {
        unset(added, previous);
    }
    if (!(added).is_null() && (count(added) == 0)) {
        unset(layout, c"_pictures".as_ptr().cast_mut());
    }
    if (key).is_null() {
        drop(image);
        return false;
    }
    setstr(o, c"imageId".as_ptr().cast_mut(), key);
    let w: f64 = num(image, c"width".as_ptr().cast_mut());
    let h: f64 = num(image, c"height".as_ptr().cast_mut());
    let k: f64 = (if !(get(o, c"w".as_ptr().cast_mut())).is_null() {
        (num(o, c"w".as_ptr().cast_mut()) / w)
    } else {
        (4.0f64 / fmax(w, h))
    });
    set_span(o, v((w * k), clamp((h * k), 0.05f64, 5000.0f64)));
    setstr(
        o,
        c"title".as_ptr().cast_mut(),
        text(image, c"name".as_ptr().cast_mut()),
    );
    drop(image);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn layout_picture(
    layout: *mut Json,
    s: *mut Json,
    path: *mut u16,
    at0: V,
) -> bool {
    let o: *mut Json = create_item(layout, s, c"image".as_ptr().cast_mut());
    if (o).is_null() {
        return false;
    }
    if !replace_layout_picture(layout, o, path) {
        let items: *mut Json = sheet_items(layout, s);
        remove_at(items, (count(items) - 1));
        return false;
    }
    setxy(o, at0);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn elevation_title(side: *mut i8) -> *mut i8 {
    return (if (strcmp(side, c"back".as_ptr().cast_mut()) == 0) {
        c"Rear Elevation".as_ptr().cast_mut()
    } else {
        (if (strcmp(side, c"left".as_ptr().cast_mut()) == 0) {
            c"Left Elevation".as_ptr().cast_mut()
        } else {
            (if (strcmp(side, c"right".as_ptr().cast_mut()) == 0) {
                c"Right Elevation".as_ptr().cast_mut()
            } else {
                c"Front Elevation".as_ptr().cast_mut()
            })
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn plan_title(l: *mut Json, buf: *mut i8) {
    static mut ord: [*mut i8; 10] = unsafe {
        [
            c"First".as_ptr().cast_mut(),
            c"Second".as_ptr().cast_mut(),
            c"Third".as_ptr().cast_mut(),
            c"Fourth".as_ptr().cast_mut(),
            c"Fifth".as_ptr().cast_mut(),
            c"Sixth".as_ptr().cast_mut(),
            c"Seventh".as_ptr().cast_mut(),
            c"Eighth".as_ptr().cast_mut(),
            c"Ninth".as_ptr().cast_mut(),
            c"Tenth".as_ptr().cast_mut(),
        ]
    };
    let name: *mut i8 = space_after(text(l, c"name".as_ptr().cast_mut()));
    if ((_strnicmp(name, c"floor".as_ptr().cast_mut(), (5usize)) == 0)
        || (_strnicmp(name, c"level".as_ptr().cast_mut(), (5usize)) == 0))
    {
        let p: *mut i8 = space_after((name).offset((5isize)));
        if (isdigit((((*p) as u8) as i32)) != 0) {
            let mut end: *mut i8 = null_mut::<i8>();
            let n: i32 = strtol(p, (&raw mut end), 10);
            if ((*space_after(end)) == 0) {
                if ((n >= 1) && (n <= ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)))
                {
                    snprintf(
                        buf,
                        (256usize),
                        c"%s Floor Plan".as_ptr().cast_mut(),
                        (*((&raw mut ord) as *mut *mut i8).offset((n - 1) as isize)),
                    );
                } else {
                    snprintf(buf, (256usize), c"Floor %ld Plan".as_ptr().cast_mut(), n);
                }
                return;
            }
        }
    }
    let mut n: usize = strlen(name);
    while ((n != 0) && (isspace((((*(name).offset((n - (1usize)) as isize)) as u8) as i32)) != 0)) {
        n -= 1;
    }
    if (n > (240usize)) {
        n = (240usize);
        while ((n != 0) && ((((*(name).offset(n as isize)) as i32) & 192) == 128)) {
            n -= 1;
        }
    }
    if (n == 0) {
        strcpy(buf, c"Floor Plan".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: usize = (0usize);
        while (i < n) {
            {
                let c: u8 = ((*(name).offset(i as isize)) as u8);
                (*(buf).offset(i as isize)) = ((if ((i != 0)
                    && ((isalnum((((*(name).offset((i - (1usize)) as isize)) as u8) as i32)) != 0)
                        || (((*(name).offset((i - (1usize)) as isize)) as i32) == 95)))
                {
                    tolower((c as i32))
                } else {
                    toupper((c as i32))
                }) as i8);
            }
            i += 1;
        }
    }
    (*(buf).offset(n as isize)) = (0 as i8);
    if ((n < (4usize))
        || (_stricmp(
            ((buf).offset((n as isize))).offset(-(4isize)),
            c"plan".as_ptr().cast_mut(),
        ) != 0))
    {
        strcat(buf, c" Plan".as_ptr().cast_mut());
    }
}

unsafe fn content_area(layout: *mut Json, s: *mut Json) -> Bounds {
    let b: PaperFrame = sheet_frame(layout, s);
    let start: f64 = ((b).m + (b).pad);
    return Bounds {
        lo: v(start, start),
        hi: v(
            (((b).w - start) - (b).right),
            (((b).h - start) - (b).bottom),
        ),
        valid: true,
    };
}

unsafe fn fit_elevation(o: *mut Json, box0: Bounds, size: V) {
    let c: V = (if (((box0).valid as i32) != 0) {
        mul(add((box0).lo, (box0).hi), 0.5f64)
    } else {
        v(0.0f64, 96.0f64)
    });
    let extent: V = (if (((box0).valid as i32) != 0) {
        sub((box0).hi, (box0).lo)
    } else {
        v(480.0f64, 240.0f64)
    });
    let metric: bool = (units(plan()) >= MM);
    let mut best: i32 = (if ((metric as i32) != 0) { 9 } else { 0 });
    {
        let mut i: i32 = best;
        while (i <= (if ((metric as i32) != 0) { 11 } else { 4 })) {
            if (((extent).x
                <= (((size).x - 0.5f64)
                    * (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor))
                && ((extent).y
                    <= (((size).y - 0.5f64)
                        * (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor)))
            {
                best = i;
            }
            i += 1;
        }
    }
    setstr(
        o,
        c"scale".as_ptr().cast_mut(),
        (*((&raw mut scales) as *mut DrawingScale).offset(best as isize)).name,
    );
    setnum(o, c"cx".as_ptr().cast_mut(), (c).x);
    setnum(o, c"cy".as_ptr().cast_mut(), (c).y);
}

#[no_mangle]
pub unsafe extern "C" fn number_all(a: *mut Json) {
    let mut prefix: [i8; 40] = [0; 40];
    sheet_number(
        ((&raw mut prefix) as *mut i8),
        text(at(a, 0), c"number".as_ptr().cast_mut()),
        1,
    );
    {
        let mut i: i32 = 0;
        while (i < count(a)) {
            {
                unset(at(a, i), c"customNumber".as_ptr().cast_mut());
                setstr(
                    at(a, i),
                    c"number".as_ptr().cast_mut(),
                    ((&raw mut prefix) as *mut i8),
                );
            }
            i += 1;
        }
    }
    renumber(a);
}

#[no_mangle]
pub unsafe extern "C" fn refit_box(o: *mut Json) {
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    ) {
        fit_elevation(o, plot_extent(o), span(o));
        return;
    }
    if !is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
        return;
    }
    let b: Bounds = sheet_plan_extent(o);
    let c: V = (if (((b).valid as i32) != 0) {
        mul(add((b).lo, (b).hi), 0.5f64)
    } else {
        v(0.0f64, 0.0f64)
    });
    let size: V = (if (((b).valid as i32) != 0) {
        sub((b).hi, (b).lo)
    } else {
        v(600.0f64, 420.0f64)
    });
    let metric: bool = (scale_index(o) >= 9);
    let mut best: i32 = (if ((metric as i32) != 0) { 9 } else { 0 });
    {
        let mut i: i32 = best;
        while (i <= (if ((metric as i32) != 0) { 12 } else { 8 })) {
            if ((fmax(12.0f64, (size).x)
                <= ((num(o, c"w".as_ptr().cast_mut()) - 0.4f64)
                    * (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor))
                && (fmax(12.0f64, (size).y)
                    <= ((num(o, c"h".as_ptr().cast_mut()) - 0.4f64)
                        * (*((&raw mut scales) as *mut DrawingScale).offset(i as isize)).divisor)))
            {
                best = i;
            }
            i += 1;
        }
    }
    setstr(
        o,
        c"scale".as_ptr().cast_mut(),
        (*((&raw mut scales) as *mut DrawingScale).offset(best as isize)).name,
    );
    setnum(o, c"cx".as_ptr().cast_mut(), (c).x);
    setnum(o, c"cy".as_ptr().cast_mut(), (c).y);
}

unsafe fn label_space(o: *mut Json) -> f64 {
    return (if (((flag(o, c"showTitle".as_ptr().cast_mut()) as i32) != 0)
        && ((((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"view3d".as_ptr().cast_mut(),
        ) as i32)
            != 0)
            || ((is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0))
            || ((is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"elevation".as_ptr().cast_mut(),
            ) as i32)
                != 0)))
    {
        0.4f64
    } else {
        0.0f64
    });
}

#[no_mangle]
pub unsafe extern "C" fn adjust_paper(layout: *mut Json, s: *mut Json) {
    let area: Bounds = content_area(layout, s);
    let size: V = sub((area).hi, (area).lo);
    let items: *mut Json = sheet_items(layout, s);
    {
        let mut i: i32 = 0;
        while (i < count(items)) {
            {
                let o: *mut Json = at(items, i);
                let mut dim: V = span(o);
                let h: f64 = ((size).y - label_space(o));
                if (!two_point_item(o) && (((dim).x > (size).x) || ((dim).y > h))) {
                    if (((is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) as i32)
                        != 0)
                        || ((is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"view3d".as_ptr().cast_mut(),
                        ) as i32)
                            != 0))
                    {
                        dim = mul(
                            dim,
                            fmin(
                                ((size).x / fmax((dim).x, 0.05f64)),
                                (h / fmax((dim).y, 0.05f64)),
                            ),
                        );
                    } else {
                        (dim).x = fmin((size).x, (dim).x);
                        if ((!is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut())
                            && !is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut()))
                            && !is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"schedule".as_ptr().cast_mut(),
                            ))
                        {
                            (dim).y = fmin(h, (dim).y);
                        }
                    }
                    set_span(o, dim);
                    refit_box(o);
                }
                let b: Bounds = sheet_bounds(layout, s, o);
                let extent: V = sub((b).hi, (b).lo);
                let corner: V = v(
                    clamp(
                        ((b).lo).x,
                        ((area).lo).x,
                        fmax(((area).lo).x, (((area).hi).x - (extent).x)),
                    ),
                    clamp(
                        ((b).lo).y,
                        ((area).lo).y,
                        fmax(
                            ((area).lo).y,
                            ((((area).hi).y - (extent).y) - label_space(o)),
                        ),
                    ),
                );
                setxy(o, add(xy(o), sub(corner, (b).lo)));
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn by_left(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = ((*(a as *mut Bounds)).lo).x;
    let y: f64 = ((*(b as *mut Bounds)).lo).x;
    return (((x > y) as i32) - ((x < y) as i32));
}

/* Test the top and bottom edges of placed items. Sweeping rectangles in
left-to-right order avoids a scan of every point on large drawing sheets. */

#[no_mangle]
pub unsafe extern "C" fn sheet_space(
    layout: *mut Json,
    s: *mut Json,
    skip: *mut Json,
    size: V,
    gap: f64,
    pos: *mut V,
) -> bool {
    let items: *mut Json = sheet_items(layout, s);
    let area: Bounds = content_area(layout, s);
    if (((size).x > ((((area).hi).x - ((area).lo).x) + 1e-06f64))
        || ((size).y > ((((area).hi).y - ((area).lo).y) + 1e-06f64)))
    {
        return false;
    }
    let taken: *mut Bounds = (resize(
        null_mut::<c_void>(),
        (((count(items) as usize) + (1usize)) * size_of::<Bounds>()),
    ) as *mut Bounds);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(items)) {
            {
                let it: *mut Json = at(items, i);
                if ((it == skip) || ((sheet_hidden(layout, it) as i32) != 0)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*(taken).offset(n as isize)) = sheet_bounds(layout, s, it);
                ((*(taken).offset(n as isize)).hi).y += label_space(it);
                n += 1;
            }
            i += 1;
        }
    }
    qsort(
        (taken as *mut c_void),
        (n as usize),
        size_of::<Bounds>(),
        (by_left as *mut c_void),
    );
    let mut found: bool = false;
    {
        let mut j: i32 = (-1i32);
        'cycle2: while (j < n) {
            {
                let mut p: V = v(
                    ((area).lo).x,
                    (if (j < 0) {
                        ((area).lo).y
                    } else {
                        (((*(taken).offset(j as isize)).hi).y + gap)
                    }),
                );
                if ((((p).y + (size).y) > (((area).hi).y + 1e-06f64)) || ((p).y < ((area).lo).y)) {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle3: while (k < n) {
                        {
                            let r: Bounds = (*(taken).offset(k as isize));
                            if (((r).lo).x >= ((((p).x + (size).x) + gap) - 1e-06f64)) {
                                break 'cycle3;
                            }
                            if (((((r).hi).x > (((p).x - gap) + 1e-06f64))
                                && (((r).lo).y < ((((p).y + (size).y) + gap) - 1e-06f64)))
                                && (((r).hi).y > (((p).y - gap) + 1e-06f64)))
                            {
                                (p).x = (((r).hi).x + gap);
                            }
                        }
                        k += 1;
                    }
                }
                if (((p).x + (size).x) > (((area).hi).x + 1e-06f64)) {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let first: bool = (!found
                    || (((p).x < ((*pos).x - 1e-06f64))
                        || ((fabs(((p).x - (*pos).x)) <= 1e-06f64) && ((p).y < (*pos).y))));
                if first {
                    (*pos) = p;
                    found = true;
                }
                if ((((found as i32) != 0) && ((*pos).x <= (((area).lo).x + 1e-06f64)))
                    && ((*pos).y <= (((area).lo).y + 1e-06f64)))
                {
                    break 'cycle2;
                }
            }
            j += 1;
        }
    }
    free((taken as *mut c_void));
    return found;
}

#[no_mangle]
pub unsafe extern "C" fn free_position(layout: *mut Json, s: *mut Json, o: *mut Json) {
    if ((o).is_null() || (count(sheet_items(layout, s)) < 2)) {
        return;
    }
    let mut factors: [f64; 4] = [1.0f64, 0.75f64, 0.55f64, 0.4f64];
    {
        let mut pass: i32 = 0;
        while (pass
            < (if (((is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"view3d".as_ptr().cast_mut(),
            ) as i32)
                != 0)
                || ((is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) as i32) != 0))
            {
                4
            } else {
                1
            }))
        {
            {
                let dim: V = mul(
                    span(o),
                    (*((&raw mut factors) as *mut f64).offset(pass as isize)),
                );
                let size: V = add(dim, v(0.0f64, label_space(o)));
                let mut p: V = zeroed::<V>();
                if sheet_space(layout, s, o, size, 0.12f64, (&raw mut p)) {
                    setxy(o, p);
                    set_span(o, dim);
                    return;
                }
            }
            pass += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sheet_grips(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    out: *mut V,
) -> i32 {
    if ((o).is_null() || ((sheet_hidden(layout, o) as i32) != 0)) {
        return 0;
    }
    if two_point_item(o) {
        (*(out).offset(0isize)) = xy(o);
        (*(out).offset(1isize)) = add((*(out).offset(0isize)), span(o));
        (*(out).offset(2isize)) = add(
            mul(
                add((*(out).offset(0isize)), (*(out).offset(1isize))),
                0.5f64,
            ),
            dimension_shift(o),
        );
        return (if ((is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32) != 0) {
            3
        } else {
            2
        });
    }
    let b: Bounds = sheet_bounds(layout, s, o);
    (*(out).offset(0isize)) = (b).lo;
    (*(out).offset(1isize)) = v(((b).hi).x, ((b).lo).y);
    (*(out).offset(2isize)) = (b).hi;
    (*(out).offset(3isize)) = v(((b).lo).x, ((b).hi).y);
    {
        let mut i: i32 = 0;
        while (i < 4) {
            (*(out).offset((4 + i) as isize)) = mul(
                add(
                    (*(out).offset(i as isize)),
                    (*(out).offset(((i + 1) % 4) as isize)),
                ),
                0.5f64,
            );
            i += 1;
        }
    }
    return 8;
}

/* Store a compact fallback with the link. The camera still owns its
notes, image assets and render settings. */

#[no_mangle]
pub unsafe extern "C" fn link_sheet_camera(o: *mut Json, source: *mut Json) {
    static mut keys: [*mut i8; 9] = unsafe {
        [
            c"kind".as_ptr().cast_mut(),
            c"view".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
            c"target".as_ptr().cast_mut(),
            c"fov".as_ptr().cast_mut(),
            c"clip".as_ptr().cast_mut(),
            c"section".as_ptr().cast_mut(),
            c"levelId".as_ptr().cast_mut(),
            c"showCeilings".as_ptr().cast_mut(),
        ]
    };
    setstr(o, c"cameraId".as_ptr().cast_mut(), id(source));
    if ((get(source, c"position".as_ptr().cast_mut())).is_null()
        || (get(source, c"target".as_ptr().cast_mut())).is_null())
    {
        return;
    }
    let pose: *mut Json = put(o, c"pose".as_ptr().cast_mut(), node(OBJECT));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let value: *mut Json = get(
                    source,
                    (*((&raw mut keys) as *mut *mut i8).offset(i as isize)),
                );
                if !(value).is_null() {
                    put(
                        pose,
                        (*((&raw mut keys) as *mut *mut i8).offset(i as isize)),
                        copy(value),
                    );
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sheet_view(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    source: *mut Json,
    side: *mut i8,
) -> *mut Json {
    let o: *mut Json = create_item(
        layout,
        s,
        (if (cmd == LY_PLAN) {
            c"plan".as_ptr().cast_mut()
        } else {
            (if (cmd == LY_ELEVATION) {
                c"elevation".as_ptr().cast_mut()
            } else {
                c"view3d".as_ptr().cast_mut()
            })
        }),
    );
    if (o).is_null() {
        return null_mut::<Json>();
    }
    setbool(o, c"showTitle".as_ptr().cast_mut(), true);
    let area: Bounds = content_area(layout, s);
    let mut size: V = sub((area).hi, (area).lo);
    (size).y -= 0.4f64;
    setxy(o, (area).lo);
    set_span(o, size);
    if (cmd == LY_PLAN) {
        let l: *mut Json = (if !(source).is_null() {
            source
        } else {
            floor_data()
        });
        floor_view(
            layout,
            s,
            o,
            l,
            text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
            (-1i32),
        );
    } else if (cmd == LY_ELEVATION) {
        if !(source).is_null() {
            link_sheet_camera(o, source);
            setstr(
                o,
                c"title".as_ptr().cast_mut(),
                text(source, c"name".as_ptr().cast_mut()),
            );
        } else {
            setstr(
                o,
                c"side".as_ptr().cast_mut(),
                (if !(side).is_null() {
                    side
                } else {
                    c"front".as_ptr().cast_mut()
                }),
            );
            setstr(
                o,
                c"title".as_ptr().cast_mut(),
                elevation_title(text(o, c"side".as_ptr().cast_mut())),
            );
        }
        fit_elevation(o, plot_extent(o), size);
    } else {
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        );
        setbool(o, c"border".as_ptr().cast_mut(), true);
        setstr(
            o,
            c"title".as_ptr().cast_mut(),
            (if !(source).is_null() {
                text(source, c"name".as_ptr().cast_mut())
            } else {
                c"3D View".as_ptr().cast_mut()
            }),
        );
        if (!(source).is_null() && (((*id(source)) as i32) != 0)) {
            link_sheet_camera(o, source);
        } else if !(source).is_null() {
            put(o, c"pose".as_ptr().cast_mut(), copy(source));
        } else {
            capture_camera(put(o, c"pose".as_ptr().cast_mut(), node(OBJECT)));
        }
        let mut ratio: f64 = (((app).width as f64) / fmax(1.0f64, ((app).height as f64)));
        if ((ratio < 0.5f64) || (ratio > 3.0f64)) {
            ratio = 1.5f64;
        }
        let dim: V = v(
            fmin((size).x, ((size).y * ratio)),
            fmin((size).y, ((size).x / ratio)),
        );
        setxy(o, add((area).lo, mul(sub(size, dim), 0.5f64)));
        set_span(o, dim);
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn sheet_placement(
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    center: V,
    snap: bool,
) -> V {
    let area: Bounds = content_area(layout, s);
    let dim: V = span(o);
    let pos: V = sheet_point(sub(center, mul(dim, 0.5f64)), snap);
    let mut last: V = sub((area).hi, dim);
    (last).y -= label_space(o);
    return v(
        clamp((pos).x, ((area).lo).x, fmax(((area).lo).x, (last).x)),
        clamp((pos).y, ((area).lo).y, fmax(((area).lo).y, (last).y)),
    );
}

unsafe fn static_picture(layout: *mut Json, o: *mut Json, camera: *mut Json) -> bool {
    let dim: V = span(o);
    let factor: f64 = fmin(160.0f64, (3000.0f64 / fmax((dim).x, (dim).y)));
    let w: i32 = (fmax(1.0f64, round(((dim).x * factor))) as i32);
    let h: i32 = (fmax(1.0f64, round(((dim).y * factor))) as i32);
    let image: *mut Json = node(OBJECT);
    if !camera_picture(image, camera, w, h) {
        drop(image);
        return false;
    }
    let mut code: [i8; 128] = [0; 128];
    format_utf8!(
        ((&raw mut code) as *mut i8),
        size_of::<[i8; 128]>(),
        c"pic-%.100s-1".as_ptr().cast_mut(),
        id(o)
    );
    let added: *mut Json = ensure(layout, c"_pictures".as_ptr().cast_mut(), OBJECT);
    let key: *mut i8 = store_picture(
        added,
        ((&raw mut code) as *mut i8),
        text(image, c"dataUrl".as_ptr().cast_mut()),
        null_mut::<i8>(),
    );
    drop(image);
    if (!(added).is_null() && (count(added) == 0)) {
        unset(layout, c"_pictures".as_ptr().cast_mut());
    }
    if (key).is_null() {
        return false;
    }
    setstr(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut());
    setstr(o, c"imageId".as_ptr().cast_mut(), key);
    unset(o, c"style".as_ptr().cast_mut());
    unset(o, c"pose".as_ptr().cast_mut());
    unset(o, c"cameraId".as_ptr().cast_mut());
    unset(o, c"showTitle".as_ptr().cast_mut());
    return true;
}

/* Send creates a drawing on the chosen page. A fixed camera picture is
embedded once. A live camera keeps a compact link with a fallback pose. */

#[no_mangle]
pub unsafe extern "C" fn send_sheet_view(
    layout: *mut Json,
    s: *mut Json,
    cmd: i32,
    mut source: *mut Json,
    options: *mut Json,
) -> *mut Json {
    let scale: i32 = (if (((is(
        options,
        c"scale".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    ) as i32)
        != 0)
        || (get(options, c"scale".as_ptr().cast_mut())).is_null())
    {
        (-1i32)
    } else {
        scale_index(options)
    });
    let view: *mut i8 = text(options, c"view".as_ptr().cast_mut());
    if (cmd == LY_PLAN) {
        if (source).is_null() {
            return null_mut::<Json>();
        }
        let o: *mut Json = create_item(layout, s, c"plan".as_ptr().cast_mut());
        if !(o).is_null() {
            floor_view(
                layout,
                s,
                o,
                source,
                text(options, c"layerSetId".as_ptr().cast_mut()),
                scale,
            );
        }
        return o;
    }
    if (cmd == LY_ELEVATION) {
        let o: *mut Json = sheet_view(
            layout,
            s,
            cmd,
            source,
            (if !(source).is_null() {
                null_mut::<i8>()
            } else {
                view
            }),
        );
        if (o).is_null() {
            return null_mut::<Json>();
        }
        if (scale >= 0) {
            setstr(
                o,
                c"scale".as_ptr().cast_mut(),
                (*((&raw mut scales) as *mut DrawingScale).offset(scale as isize)).name,
            );
        }
        let dim: V = span(o);
        let mut size: V = dim;
        if !(source).is_null() {
            let h: f64 = clamp(
                number(source, c"fov".as_ptr().cast_mut(), 240.0f64),
                24.0f64,
                100000.0f64,
            );
            let t: V = camera_xz(source, c"target".as_ptr().cast_mut());
            let forward: V = sub(t, camera_xz(source, c"position".as_ptr().cast_mut()));
            if (length(forward) > 1e-06f64) {
                setnum(o, c"cx".as_ptr().cast_mut(), dot(perp(unit(forward)), t));
                setnum(
                    o,
                    c"cy".as_ptr().cast_mut(),
                    num(
                        get(source, c"target".as_ptr().cast_mut()),
                        c"y".as_ptr().cast_mut(),
                    ),
                );
            }
            size = mul(
                v((h * 1.6f64), h),
                (1.0f64
                    / (*((&raw mut scales) as *mut DrawingScale).offset(scale_index(o) as isize))
                        .divisor),
            );
        } else {
            let box_: Bounds = plot_extent(o);
            if (box_).valid {
                size = add(
                    mul(
                        sub((box_).hi, (box_).lo),
                        (1.0f64
                            / (*((&raw mut scales) as *mut DrawingScale)
                                .offset(scale_index(o) as isize))
                            .divisor),
                    ),
                    v(0.6f64, 0.6f64),
                );
            }
        }
        size = v(fmin((dim).x, (size).x), fmin((dim).y, (size).y));
        setxy(o, add(xy(o), mul(sub(dim, size), 0.5f64)));
        set_span(o, size);
        return o;
    }
    if (cmd != LY_3D) {
        return null_mut::<Json>();
    }
    let mut automatic: *mut Json = null_mut::<Json>();
    if ((source).is_null()
        && ((strcmp(view, c"front".as_ptr().cast_mut()) == 0)
            || (strcmp(view, c"rear".as_ptr().cast_mut()) == 0)))
    {
        let rear: bool = (strcmp(view, c"rear".as_ptr().cast_mut()) == 0);
        automatic = {
            let value = overview_pose(plan(), rear);
            source = value;
            value
        };
        setstr(
            source,
            c"name".as_ptr().cast_mut(),
            (if ((rear as i32) != 0) {
                c"Rear Perspective".as_ptr().cast_mut()
            } else {
                c"Front Perspective".as_ptr().cast_mut()
            }),
        );
    }
    let mut o: *mut Json = sheet_view(layout, s, LY_3D, source, null_mut::<i8>());
    if !(o).is_null() {
        let dim: V = span(o);
        let size: V = mul(
            dim,
            fmin(1.0f64, fmax((4.0f64 / fmax((dim).x, 0.05f64)), 0.55f64)),
        );
        setxy(o, add(xy(o), mul(sub(dim, size), 0.5f64)));
        set_span(o, size);
        if is(
            options,
            c"style".as_ptr().cast_mut(),
            c"picture".as_ptr().cast_mut(),
        ) {
            if !static_picture(
                layout,
                o,
                (if !(source).is_null() {
                    source
                } else {
                    get(o, c"pose".as_ptr().cast_mut())
                }),
            ) {
                let items: *mut Json = sheet_items(layout, s);
                remove_at(items, (count(items) - 1));
                o = null_mut::<Json>();
            }
        } else if is(
            options,
            c"style".as_ptr().cast_mut(),
            c"lines".as_ptr().cast_mut(),
        ) {
            setstr(
                o,
                c"style".as_ptr().cast_mut(),
                c"lines".as_ptr().cast_mut(),
            );
        } else if is(
            options,
            c"style".as_ptr().cast_mut(),
            c"always".as_ptr().cast_mut(),
        ) {
            setbool(o, c"always".as_ptr().cast_mut(), true);
        }
    }
    drop(automatic);
    return o;
}

unsafe fn level_plan_kind(l: *mut Json) -> i32 {
    let mut a: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(a)) {
            {
                let o: *mut Json = at(a, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"foundation".as_ptr().cast_mut(),
                ) {
                    return 1;
                }
                found = true;
            }
            i += 1;
        }
    }
    if found {
        return 2;
    }
    let mut groups: [*mut i8; 9] = [
        c"objects".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"piers".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                a = get(
                    plan(),
                    (*((&raw mut groups) as *mut *mut i8).offset(i as isize)),
                );
                {
                    let mut j: i32 = 0;
                    while (j < count(a)) {
                        if is(at(a, j), c"levelId".as_ptr().cast_mut(), id(l)) {
                            return 1;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return 0;
}

unsafe fn room_for_sheet(layout: *mut Json) -> bool {
    return (count(get(layout, c"sheets".as_ptr().cast_mut())) < 128);
}

unsafe fn default_plan_page(
    layout: *mut Json,
    l: *mut Json,
    name: *mut i8,
    layer: *mut i8,
) -> bool {
    if !room_for_sheet(layout) {
        return false;
    }
    let s: *mut Json = new_sheet(layout, false);
    let o: *mut Json = create_item(layout, s, c"plan".as_ptr().cast_mut());
    if (o).is_null() {
        return false;
    }
    floor_view(layout, s, o, l, layer, (-1i32));
    if !(name).is_null() {
        setstr(o, c"title".as_ptr().cast_mut(), name);
    }
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        text(o, c"title".as_ptr().cast_mut()),
    );
    return true;
}

unsafe fn default_elevations(layout: *mut Json) -> bool {
    if !room_for_sheet(layout) {
        return false;
    }
    let s: *mut Json = new_sheet(layout, false);
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        c"Exterior Elevations".as_ptr().cast_mut(),
    );
    return sheet_elevations(layout, s, (-1i32));
}

#[no_mangle]
pub unsafe extern "C" fn sheet_elevations(
    layout: *mut Json,
    s: *mut Json,
    scale_index0: i32,
) -> bool {
    let items: *mut Json = sheet_items(layout, s);
    let before: i32 = count(items);
    if ((((s).is_null() || (items).is_null()) || (before > (2048 - 4)))
        || (scale_index0 >= ((size_of::<[DrawingScale; 13]>() / size_of::<DrawingScale>()) as i32)))
    {
        return false;
    }
    let area: Bounds = content_area(layout, s);
    let mut boxes: [Bounds; 4] = [zeroed::<Bounds>(); 4];
    let size: V = mul(sub(sub((area).hi, (area).lo), v(0.5f64, 1.3f64)), 0.5f64);
    let mut sides: [*mut i8; 4] = [
        c"front".as_ptr().cast_mut(),
        c"back".as_ptr().cast_mut(),
        c"left".as_ptr().cast_mut(),
        c"right".as_ptr().cast_mut(),
    ];
    let mut wh: f64 = 0.0f64;
    let mut ht: f64 = 0.0f64;
    let mut views: [*mut Json; 4] = [null_mut::<Json>(); 4];
    {
        let mut i: i32 = 0;
        while (i < 4) {
            {
                (*((&raw mut views) as *mut *mut Json).offset(i as isize)) = sheet_view(
                    layout,
                    s,
                    LY_ELEVATION,
                    null_mut::<Json>(),
                    (*((&raw mut sides) as *mut *mut i8).offset(i as isize)),
                );
                (*((&raw mut boxes) as *mut Bounds).offset(i as isize)) =
                    plot_extent((*((&raw mut views) as *mut *mut Json).offset(i as isize)));
                if !(*((&raw mut boxes) as *mut Bounds).offset(i as isize)).valid {
                    while (count(items) > before) {
                        remove_at(items, (count(items) - 1));
                    }
                    return false;
                }
                let ext: V = sub(
                    (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).hi,
                    (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).lo,
                );
                wh = fmax(wh, (ext).x);
                ht = fmax(ht, (ext).y);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < 4) {
            {
                let c: V = mul(
                    add(
                        (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).lo,
                        (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).hi,
                    ),
                    0.5f64,
                );
                let half: V = v((wh * 0.5f64), (ht * 0.5f64));
                fit_elevation(
                    (*((&raw mut views) as *mut *mut Json).offset(i as isize)),
                    Bounds {
                        lo: sub(c, half),
                        hi: add(c, half),
                        valid: true,
                    },
                    size,
                );
                if (scale_index0 >= 0) {
                    setstr(
                        (*((&raw mut views) as *mut *mut Json).offset(i as isize)),
                        c"scale".as_ptr().cast_mut(),
                        (*((&raw mut scales) as *mut DrawingScale).offset(scale_index0 as isize))
                            .name,
                    );
                }
                let scale: f64 =
                    (*((&raw mut scales) as *mut DrawingScale)
                        .offset(scale_index(
                            (*((&raw mut views) as *mut *mut Json).offset(i as isize)),
                        ) as isize))
                    .divisor;
                let mut ext: V = add(
                    mul(
                        sub(
                            (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).hi,
                            (*((&raw mut boxes) as *mut Bounds).offset(i as isize)).lo,
                        ),
                        (1.0f64 / scale),
                    ),
                    v(0.5f64, 0.5f64),
                );
                (ext).x = fmin((ext).x, (size).x);
                (ext).y = fmin((ext).y, (size).y);
                let pos: V = add(
                    (area).lo,
                    v(
                        ((((i % 2) as f64) * ((size).x + 0.5f64))
                            + (((size).x - (ext).x) * 0.5f64)),
                        (((((i / 2) as f64) * ((size).y + 0.9f64)) + (size).y) - (ext).y),
                    ),
                );
                setxy(
                    (*((&raw mut views) as *mut *mut Json).offset(i as isize)),
                    pos,
                );
                set_span(
                    (*((&raw mut views) as *mut *mut Json).offset(i as isize)),
                    ext,
                );
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn overview_pose(p: *mut Json, rear: bool) -> *mut Json {
    let b: Bounds = bounds(p, null_mut::<i8>());
    let center: V = mul(add((b).lo, (b).hi), 0.5f64);
    let d: f64 = fmax(300.0f64, (dist((b).lo, (b).hi) * 1.1f64));
    let cam: *mut Json = node(OBJECT);
    setstr(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"perspective".as_ptr().cast_mut(),
    );
    setstr(
        cam,
        c"view".as_ptr().cast_mut(),
        c"overview".as_ptr().cast_mut(),
    );
    setnum(cam, c"fov".as_ptr().cast_mut(), 49.0f64);
    camera_point(
        cam,
        c"position".as_ptr().cast_mut(),
        add(
            center,
            mul(
                v((-0.5f64), 0.86f64),
                (if ((rear as i32) != 0) { (-d) } else { d }),
            ),
        ),
        (72.0f64 + (0.5f64 * d)),
    );
    camera_point(cam, c"target".as_ptr().cast_mut(), center, 72.0f64);
    return cam;
}

unsafe fn default_3d(layout: *mut Json) -> bool {
    if !room_for_sheet(layout) {
        return false;
    }
    let s: *mut Json = new_sheet(layout, false);
    let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    let mut saved: [*mut Json; 4] = [null_mut::<Json>(); 4];
    setstr(
        s,
        c"name".as_ptr().cast_mut(),
        c"3D Views".as_ptr().cast_mut(),
    );
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < count(cams)) {
            if (((is(
                at(cams, i),
                c"kind".as_ptr().cast_mut(),
                c"perspective".as_ptr().cast_mut(),
            ) as i32)
                != 0)
                && (n < 4))
            {
                (*((&raw mut saved) as *mut *mut Json).offset({
                    let place = (&raw mut n);
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = at(cams, i);
            }
            i += 1;
        }
    }
    if (n == 0) {
        n = 2;
    }
    let cols: i32 = (if (n == 1) { 1 } else { 2 });
    let rows: i32 = (((n + cols) - 1) / cols);
    let area: Bounds = content_area(layout, s);
    let avail: V = sub((area).hi, (area).lo);
    let max_w: f64 = (((avail).x - (0.5f64 * ((cols - 1) as f64))) / (cols as f64));
    let max_h: f64 = ((((avail).y - (0.5f64 * ((rows - 1) as f64))) / (rows as f64)) - 0.4f64);
    let cell: V = v(fmin(max_w, (max_h * 1.5f64)), fmin(max_h, (max_w / 1.5f64)));
    let offset: V = mul(
        sub(
            avail,
            v(
                (((cell).x * (cols as f64)) + (0.5f64 * ((cols - 1) as f64))),
                ((((cell).y + 0.4f64) * (rows as f64)) + (0.5f64 * ((rows - 1) as f64))),
            ),
        ),
        0.5f64,
    );
    {
        let mut i: i32 = 0;
        while (i < n) {
            {
                let cam: *mut Json =
                    (if !(*((&raw mut saved) as *mut *mut Json).offset(i as isize)).is_null() {
                        (*((&raw mut saved) as *mut *mut Json).offset(i as isize))
                    } else {
                        overview_pose(plan(), (i == 1))
                    });
                let o: *mut Json = sheet_view(layout, s, LY_3D, cam, null_mut::<i8>());
                if (*((&raw mut saved) as *mut *mut Json).offset(i as isize)).is_null() {
                    drop(cam);
                    setstr(
                        o,
                        c"title".as_ptr().cast_mut(),
                        (if (i == 0) {
                            c"Front Perspective".as_ptr().cast_mut()
                        } else {
                            c"Rear Perspective".as_ptr().cast_mut()
                        }),
                    );
                }
                setxy(
                    o,
                    add(
                        add((area).lo, offset),
                        v(
                            (((i % cols) as f64) * ((cell).x + 0.5f64)),
                            (((i / cols) as f64) * ((cell).y + 0.9f64)),
                        ),
                    ),
                );
                set_span(o, cell);
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn build_pages(layout: *mut Json) -> bool {
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let roofs: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut has_floor: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(levels)) {
            {
                let l: *mut Json = at(levels, i);
                if (level_plan_kind(l) != 1) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !default_plan_page(
                    layout,
                    l,
                    null_mut::<i8>(),
                    c"floor-plan".as_ptr().cast_mut(),
                ) {
                    return false;
                }
                has_floor = true;
            }
            i += 1;
        }
    }
    if ((!has_floor && (count(get(p, c"walls".as_ptr().cast_mut())) == 0))
        && !default_plan_page(
            layout,
            floor_data(),
            null_mut::<i8>(),
            c"floor-plan".as_ptr().cast_mut(),
        ))
    {
        return false;
    }
    if ((count(get(p, c"walls".as_ptr().cast_mut())) != 0) && !default_elevations(layout)) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while (i < count(levels)) {
            {
                let l: *mut Json = at(levels, i);
                if ((level_plan_kind(l) == 2)
                    && !default_plan_page(
                        layout,
                        l,
                        c"Foundation Plan".as_ptr().cast_mut(),
                        c"foundation-plan".as_ptr().cast_mut(),
                    ))
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    let mut top: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while (i < count(levels)) {
            {
                let mut k: i32 = 0;
                while (k < count(roofs)) {
                    if is(
                        at(roofs, k),
                        c"levelId".as_ptr().cast_mut(),
                        id(at(levels, i)),
                    ) {
                        top = at(levels, i);
                    }
                    k += 1;
                }
            }
            i += 1;
        }
    }
    if (!(top).is_null()
        && !default_plan_page(
            layout,
            top,
            c"Roof Plan".as_ptr().cast_mut(),
            c"roof-plan".as_ptr().cast_mut(),
        ))
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while (i < count(levels)) {
            {
                let l: *mut Json = at(levels, i);
                {
                    let mut j: i32 = 0;
                    'cycle6: while (j < count(objects)) {
                        {
                            let o: *mut Json = at(objects, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            let cat: *mut i8 =
                                text(definition((app).lib, o), c"category".as_ptr().cast_mut());
                            if ((_strnicmp(cat, c"Electrical".as_ptr().cast_mut(), (10usize)) != 0)
                                && (_strnicmp(cat, c"Lighting".as_ptr().cast_mut(), (8usize)) != 0))
                            {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            let mut title: [i8; 512] = [0; 512];
                            format_utf8!(
                                ((&raw mut title) as *mut i8),
                                size_of::<[i8; 512]>(),
                                c"%.460s Electrical Plan".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut())
                            );
                            if !default_plan_page(
                                layout,
                                l,
                                ((&raw mut title) as *mut i8),
                                c"electrical-plan".as_ptr().cast_mut(),
                            ) {
                                return false;
                            }
                            break 'cycle6;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !default_3d(layout) {
        return false;
    }
    let defs: *mut Json = get(((app).lib).data, c"schedules".as_ptr().cast_mut());
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let mut page: i32 = (-1i32);
    {
        let mut i: i32 = 0;
        'cycle7: while (i < count(defs)) {
            {
                let key: *mut i8 = id(at(defs, i));
                if (((strcmp(key, c"framing".as_ptr().cast_mut()) == 0)
                    || (strcmp(key, c"wall-schedule".as_ptr().cast_mut()) == 0))
                    || (strcmp(key, c"room-schedule".as_ptr().cast_mut()) == 0))
                {
                    {
                        i += 1;
                        continue 'cycle7;
                    }
                }
                let finish0: bool = (strcmp(key, c"room-finish-schedule".as_ptr().cast_mut()) == 0);
                if !finish0 {
                    let data: *mut Json = schedule_data(p, key, null_mut::<bool>());
                    let empty: bool = (count(data) == 0);
                    drop(data);
                    if empty {
                        {
                            i += 1;
                            continue 'cycle7;
                        }
                    }
                }
                if !schedule_on_sheets(layout, page, key, !finish0) {
                    return false;
                }
                page = (count(a) - 1);
                setstr(
                    at(a, page),
                    c"name".as_ptr().cast_mut(),
                    c"Schedules".as_ptr().cast_mut(),
                );
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn default_pages(layout: *mut Json, replace: bool) -> bool {
    let temp: *mut Json = copy(layout);
    if replace {
        put(temp, c"sheets".as_ptr().cast_mut(), node(ARRAY));
        put(temp, c"revisions".as_ptr().cast_mut(), node(ARRAY));
    }
    let ok: bool = build_pages(temp);
    if ok {
        put(
            layout,
            c"sheets".as_ptr().cast_mut(),
            copy(get(temp, c"sheets".as_ptr().cast_mut())),
        );
        if replace {
            put(layout, c"revisions".as_ptr().cast_mut(), node(ARRAY));
        }
        setbool(layout, c"_printLayers".as_ptr().cast_mut(), true);
    }
    drop(temp);
    return ok;
}

unsafe fn print_layers(p: *mut Json) {
    let a: *mut Json = ensure(p, c"layerSets".as_ptr().cast_mut(), ARRAY);
    let d: *mut Json = get(
        find_id(
            get(((app).lib).data, c"templates".as_ptr().cast_mut()),
            c"blank".as_ptr().cast_mut(),
        ),
        c"plan".as_ptr().cast_mut(),
    );
    let sets: *mut Json = get(d, c"layerSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while (i < count(sets)) {
            {
                let l: *mut Json = at(sets, i);
                if (((((is(
                    l,
                    c"id".as_ptr().cast_mut(),
                    c"floor-plan".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                    || ((is(
                        l,
                        c"id".as_ptr().cast_mut(),
                        c"foundation-plan".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    || ((is(
                        l,
                        c"id".as_ptr().cast_mut(),
                        c"roof-plan".as_ptr().cast_mut(),
                    ) as i32)
                        != 0))
                    && (find_id(a, id(l))).is_null())
                {
                    push(a, copy(l));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < count(a)) {
            {
                let l: *mut Json = at(a, i);
                let over: *mut Json = get(l, c"overrides".as_ptr().cast_mut());
                if ((!(over).is_null() && (get(over, c"roof".as_ptr().cast_mut())).is_null())
                    && ((((is(
                        l,
                        c"id".as_ptr().cast_mut(),
                        c"electrical-plan".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
                        || ((is(
                            l,
                            c"id".as_ptr().cast_mut(),
                            c"plumbing-plan".as_ptr().cast_mut(),
                        ) as i32)
                            != 0))
                        || ((is(
                            l,
                            c"id".as_ptr().cast_mut(),
                            c"hvac-plan".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)))
                {
                    setbool(over, c"roof".as_ptr().cast_mut(), false);
                    setbool(over, c"roof-trim".as_ptr().cast_mut(), false);
                }
            }
            i += 1;
        }
    }
}
