use crate::*;
#[no_mangle]
pub unsafe extern "C" fn field(
    f: *mut Form,
    o: *mut Json,
    key: *mut i8,
    label: *mut u16,
    type_: i32,
) {
    if ((*f).n >= ((size_of::<[Field; 8]>() / size_of::<Field>()) as i32)) {
        return;
    }
    let v0: *mut Field = (&raw mut (*f).fields as *mut Field).offset({
        let place = &raw mut (*f).n;
        let old = *place;
        *place += 1;
        old
    } as isize);
    (*v0).o = o;
    (*v0).key = key;
    (*v0).label = label;
    (*v0).type_ = type_;
}

#[no_mangle]
pub unsafe extern "C" fn ask(form: *mut Form) -> bool {
    if form.is_null() || (*form).n == 0 {
        return false;
    }
    let draft: *mut Json = node(OBJECT);
    let mut fields: [Setting; 8] = [zeroed::<Setting>(); 8];
    let mut keys: [[i8; 16]; 8] = [[0; 16]; 8];
    {
        let mut i: i32 = 0;
        while i < (*form).n {
            {
                let f: *mut Field = (&raw mut (*form).fields as *mut Field).offset(i as isize);
                snprintf(
                    (&raw mut keys as *mut [i8; 16]).offset(i as isize) as *mut i8,
                    size_of::<[i8; 16]>(),
                    c"value%d".as_ptr().cast_mut(),
                    i,
                );
                (*(&raw mut fields as *mut Setting).offset(i as isize)) = Setting {
                    page: wide_ptr!("General"),
                    path: (&raw mut keys as *mut [i8; 16]).offset(i as isize) as *mut i8,
                    label: (*f).label,
                    type_: (*f).type_,
                    ..zeroed()
                };
                let v0: *mut Json = get((*f).o, (*f).key);
                if !v0.is_null() {
                    put(
                        draft,
                        (&raw mut keys as *mut [i8; 16]).offset(i as isize) as *mut i8,
                        copy(v0),
                    );
                }
                (*f).edited = false;
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: (*form).title,
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: (*form).n,
        owner: (*form).owner,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        {
            let mut i: i32 = 0;
            'cycle2: while i < (*form).n {
                {
                    let f: *mut Field = (&raw mut (*form).fields as *mut Field).offset(i as isize);
                    let value: *mut Json = get(
                        draft,
                        (&raw mut keys as *mut [i8; 16]).offset(i as isize) as *mut i8,
                    );
                    let old: *mut Json = get((*f).o, (*f).key);
                    if value.is_null()
                        || (!old.is_null()
                            && (*old).kind == (*value).kind
                            && (if (*value).kind == STRING {
                                ((strcmp(str(value), str(old)) == 0) as i32)
                            } else {
                                (((*old).number == (*value).number) as i32)
                            }) != 0)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    (*f).edited = true;
                    (*f).value = (*value).number;
                    put((*f).o, (*f).key, copy(value));
                }
                i += 1;
            }
        }
    }
    drop(draft);
    return ok;
}

unsafe fn properties(command: i32) {
    let old: bool = app.spec_edit;
    app.spec_edit = (command == SPEC && app.sel != (null_mut::<c_void>() as *mut Json));
    if command == SPEC && selection_count() > 1 {
        inspect_selection();
    } else {
        single_properties(command);
    }
    app.spec_edit = old;
}

#[no_mangle]
pub unsafe extern "C" fn single_properties(command: i32) {
    if command == SPEC && !app.sel.is_null() && app.sel == living_label() {
        let mut fields: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Label"),
                path: c"dx".as_ptr().cast_mut(),
                label: wide_ptr!("Horizontal offset"),
                type_: DISTANCE,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Label"),
                path: c"dy".as_ptr().cast_mut(),
                label: wide_ptr!("Vertical offset"),
                type_: DISTANCE,
                ..zeroed()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Living Area Label"),
            target: app.sel,
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            owner: app.main,
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            changed(true);
        }
        return;
    }
    if command == SPEC
        && !app.sel.is_null()
        && ((solar_specification(app.sel) as i32) != 0
            || (walk_specification(app.sel) as i32) != 0
            || (camera_specification(app.sel) as i32) != 0
            || (schedule_specification(app.sel) as i32) != 0
            || (dim_specification(app.sel) as i32) != 0
            || (note_spec(app.sel) as i32) != 0
            || (cad_specification(app.sel) as i32) != 0
            || (plant_specification(app.sel) as i32) != 0
            || (site_specification(app.sel) as i32) != 0
            || (mep_specification(app.sel) as i32) != 0
            || (electrical_specification(app.sel) as i32) != 0
            || (trim_specification(app.sel) as i32) != 0
            || (corner_specification(app.sel) as i32) != 0
            || (fixture_specification(app.sel) as i32) != 0
            || (cabinet_specification(app.sel) as i32) != 0
            || (custom_counter_spec(app.sel) as i32) != 0
            || (frame_specification(app.sel) as i32) != 0
            || (deck_specification(app.sel) as i32) != 0
            || (stair_specification(app.sel) as i32) != 0
            || (wall_specification(app.sel) as i32) != 0
            || (opening_specification(app.sel) as i32) != 0
            || (room_specification(app.sel, -1i32) as i32) != 0
            || (foundation_specification(app.sel) as i32) != 0
            || (roof_specification(app.sel) as i32) != 0
            || (structure_spec(app.sel) as i32) != 0)
    {
        return;
    }
    let mut f: Form = zeroed::<Form>();
    let o: *mut Json = app.sel;
    let temp: *mut Json = node(OBJECT);
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    f.title = wide_ptr!("Object Specification");
    if command == DEFAULTS {
        f.title = wide_ptr!("Default Settings");
        field(
            &raw mut f,
            s,
            c"exteriorWallThickness".as_ptr().cast_mut(),
            wide_ptr!("Exterior wall"),
            POSITIVE,
        );
        field(
            &raw mut f,
            s,
            c"interiorWallThickness".as_ptr().cast_mut(),
            wide_ptr!("Interior wall"),
            POSITIVE,
        );
        field(
            &raw mut f,
            s,
            c"ceilingHeight".as_ptr().cast_mut(),
            wide_ptr!("Ceiling height"),
            POSITIVE,
        );
        field(
            &raw mut f,
            s,
            c"floorThickness".as_ptr().cast_mut(),
            wide_ptr!("Floor structure"),
            POSITIVE,
        );
        field(
            &raw mut f,
            get(s, c"door".as_ptr().cast_mut()),
            c"width".as_ptr().cast_mut(),
            wide_ptr!("Door width"),
            POSITIVE,
        );
        field(
            &raw mut f,
            get(s, c"door".as_ptr().cast_mut()),
            c"height".as_ptr().cast_mut(),
            wide_ptr!("Door height"),
            POSITIVE,
        );
        field(
            &raw mut f,
            get(s, c"window".as_ptr().cast_mut()),
            c"width".as_ptr().cast_mut(),
            wide_ptr!("Window width"),
            POSITIVE,
        );
        field(
            &raw mut f,
            get(s, c"window".as_ptr().cast_mut()),
            c"height".as_ptr().cast_mut(),
            wide_ptr!("Window height"),
            POSITIVE,
        );
    } else if command == SAVE_CAMERA {
        f.title = wide_ptr!("Save Camera");
        setstr(
            temp,
            c"name".as_ptr().cast_mut(),
            c"Camera".as_ptr().cast_mut(),
        );
        field(
            &raw mut f,
            temp,
            c"name".as_ptr().cast_mut(),
            wide_ptr!("View name"),
            LABEL,
        );
    } else if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
        f.title = wide_ptr!("Door / Window Specification");
        field(
            &raw mut f,
            o,
            c"width".as_ptr().cast_mut(),
            wide_ptr!("Width"),
            POSITIVE,
        );
        field(
            &raw mut f,
            o,
            c"height".as_ptr().cast_mut(),
            wide_ptr!("Height"),
            POSITIVE,
        );
        field(
            &raw mut f,
            o,
            c"sill".as_ptr().cast_mut(),
            wide_ptr!("Sill height"),
            DISTANCE,
        );
        field(
            &raw mut f,
            o,
            c"offset".as_ptr().cast_mut(),
            wide_ptr!("Center from start"),
            POSITIVE,
        );
    } else if !get(o, c"a".as_ptr().cast_mut()).is_null() {
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null() {
            f.title = wide_ptr!("Wall Specification");
            field(
                &raw mut f,
                o,
                c"thickness".as_ptr().cast_mut(),
                wide_ptr!("Thickness"),
                POSITIVE,
            );
            field(
                &raw mut f,
                o,
                c"height".as_ptr().cast_mut(),
                wide_ptr!("Height"),
                POSITIVE,
            );
        }
        if !get(o, c"depth".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"width".as_ptr().cast_mut(),
                wide_ptr!("Width"),
                POSITIVE,
            );
            field(
                &raw mut f,
                o,
                c"depth".as_ptr().cast_mut(),
                wide_ptr!("Depth"),
                POSITIVE,
            );
        }
        setnum(temp, c"length".as_ptr().cast_mut(), length(vec(o)));
        field(
            &raw mut f,
            temp,
            c"length".as_ptr().cast_mut(),
            wide_ptr!("Length"),
            POSITIVE,
        );
        if !get(o, c"offset".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"offset".as_ptr().cast_mut(),
                wide_ptr!("Offset"),
                DISTANCE,
            );
        }
    } else if !get(o, c"at".as_ptr().cast_mut()).is_null() {
        let note: bool =
            (get(o, c"text".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
        f.title = if (note as i32) != 0 {
            wide_ptr!("Text Specification")
        } else {
            wide_ptr!("Room Specification")
        };
        field(
            &raw mut f,
            o,
            if (note as i32) != 0 {
                c"text".as_ptr().cast_mut()
            } else {
                c"name".as_ptr().cast_mut()
            },
            if (note as i32) != 0 {
                wide_ptr!("Text")
            } else {
                wide_ptr!("Room name")
            },
            LABEL,
        );
        if note {
            field(
                &raw mut f,
                o,
                c"size".as_ptr().cast_mut(),
                wide_ptr!("Text size"),
                POSITIVE,
            );
        }
    } else if !get(o, c"x".as_ptr().cast_mut()).is_null() {
        field(
            &raw mut f,
            o,
            c"label".as_ptr().cast_mut(),
            wide_ptr!("Label"),
            LABEL,
        );
        field(
            &raw mut f,
            o,
            c"width".as_ptr().cast_mut(),
            wide_ptr!("Width"),
            POSITIVE,
        );
        if !get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"depth".as_ptr().cast_mut(),
                wide_ptr!("Depth"),
                POSITIVE,
            );
            field(
                &raw mut f,
                o,
                c"height".as_ptr().cast_mut(),
                wide_ptr!("Height"),
                POSITIVE,
            );
            field(
                &raw mut f,
                o,
                c"elevation".as_ptr().cast_mut(),
                wide_ptr!("Above floor"),
                DISTANCE,
            );
        } else if (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
            || (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"landing".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            f.title =
                if (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0 {
                    wide_ptr!("Ramp Specification")
                } else {
                    wide_ptr!("Landing Specification")
                };
            field(
                &raw mut f,
                o,
                c"length".as_ptr().cast_mut(),
                wide_ptr!("Length"),
                POSITIVE,
            );
            setnum(
                temp,
                c"rise".as_ptr().cast_mut(),
                stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>()).rise,
            );
            field(
                &raw mut f,
                temp,
                c"rise".as_ptr().cast_mut(),
                wide_ptr!("Rise"),
                POSITIVE,
            );
        } else {
            f.title = wide_ptr!("Stair Specification");
            if is(
                o,
                c"type".as_ptr().cast_mut(),
                c"spiral".as_ptr().cast_mut(),
            ) {
                field(
                    &raw mut f,
                    o,
                    c"treadAngle".as_ptr().cast_mut(),
                    wide_ptr!("Tread angle (degrees)"),
                    REAL_VALUE,
                );
            } else {
                field(
                    &raw mut f,
                    o,
                    c"tread".as_ptr().cast_mut(),
                    wide_ptr!("Tread depth"),
                    POSITIVE,
                );
            }
            let stairs: StairLayout =
                stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
            setnum(temp, c"risers".as_ptr().cast_mut(), stairs.risers as f64);
            setnum(temp, c"rise".as_ptr().cast_mut(), stairs.rise);
            field(
                &raw mut f,
                temp,
                c"risers".as_ptr().cast_mut(),
                wide_ptr!("Risers"),
                REAL_VALUE,
            );
            field(
                &raw mut f,
                temp,
                c"rise".as_ptr().cast_mut(),
                wide_ptr!("Rise"),
                POSITIVE,
            );
            if !is(
                o,
                c"type".as_ptr().cast_mut(),
                c"straight".as_ptr().cast_mut(),
            ) {
                setstr(
                    temp,
                    c"turn".as_ptr().cast_mut(),
                    if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0
                    {
                        c"left".as_ptr().cast_mut()
                    } else {
                        c"right".as_ptr().cast_mut()
                    },
                );
                field(
                    &raw mut f,
                    temp,
                    c"turn".as_ptr().cast_mut(),
                    wide_ptr!("Turn (left or right)"),
                    LABEL,
                );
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
                    field(
                        &raw mut f,
                        o,
                        c"innerRadius".as_ptr().cast_mut(),
                        wide_ptr!("Inner radius"),
                        POSITIVE,
                    );
                } else if is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) {
                    field(
                        &raw mut f,
                        o,
                        c"gap".as_ptr().cast_mut(),
                        wide_ptr!("Gap"),
                        DISTANCE,
                    );
                } else {
                    field(
                        &raw mut f,
                        o,
                        c"split".as_ptr().cast_mut(),
                        wide_ptr!("First flight risers"),
                        REAL_VALUE,
                    );
                }
            }
        }
        setnum(
            temp,
            c"angle".as_ptr().cast_mut(),
            (num(o, c"rotation".as_ptr().cast_mut()) * 180.0f64) / 3.141592653589793f64,
        );
        field(
            &raw mut f,
            temp,
            c"angle".as_ptr().cast_mut(),
            wide_ptr!("Rotation (degrees)"),
            REAL_VALUE,
        );
        if f.n <= 6 {
            field(
                &raw mut f,
                o,
                c"x".as_ptr().cast_mut(),
                wide_ptr!("X"),
                DISTANCE,
            );
            field(
                &raw mut f,
                o,
                c"y".as_ptr().cast_mut(),
                wide_ptr!("Y"),
                DISTANCE,
            );
        }
    } else if !o.is_null() {
        field(
            &raw mut f,
            o,
            c"label".as_ptr().cast_mut(),
            wide_ptr!("Label"),
            LABEL,
        );
        if !get(o, c"r".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"r".as_ptr().cast_mut(),
                wide_ptr!("Radius"),
                POSITIVE,
            );
        }
        if !get(o, c"width".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"width".as_ptr().cast_mut(),
                wide_ptr!("Width"),
                POSITIVE,
            );
        }
        if !get(o, c"size".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"size".as_ptr().cast_mut(),
                wide_ptr!("Size"),
                POSITIVE,
            );
        }
        if !get(o, c"pitch".as_ptr().cast_mut()).is_null() {
            field(
                &raw mut f,
                o,
                c"pitch".as_ptr().cast_mut(),
                wide_ptr!("Rise per 12 inches"),
                REAL_VALUE,
            );
        }
    }
    if f.n == 0 || !ask(&raw mut f) {
        drop(temp);
        return;
    }
    let mut ok: bool = true;
    if command == SAVE_CAMERA {
        let cam: *mut Json = create(p, c"cameras".as_ptr().cast_mut(), null_mut::<i8>());
        setstr(
            cam,
            c"name".as_ptr().cast_mut(),
            text(temp, c"name".as_ptr().cast_mut()),
        );
        capture_camera(cam);
    } else if command == SPEC {
        if !get(temp, c"turn".as_ptr().cast_mut()).is_null() {
            let turn: *mut i8 = text(temp, c"turn".as_ptr().cast_mut());
            if _stricmp(turn, c"left".as_ptr().cast_mut()) != 0
                && _stricmp(turn, c"right".as_ptr().cast_mut()) != 0
            {
                ok = false;
            } else {
                setstr(
                    o,
                    c"turn".as_ptr().cast_mut(),
                    if _stricmp(turn, c"left".as_ptr().cast_mut()) != 0 {
                        c"right".as_ptr().cast_mut()
                    } else {
                        c"left".as_ptr().cast_mut()
                    },
                );
            }
        }
        {
            let mut i: i32 = 0;
            while i < f.n {
                {
                    let a: *mut Field = (&raw mut f.fields as *mut Field).offset(i as isize);
                    if (*a).o == temp
                        && ((*a).edited as i32) != 0
                        && (strcmp((*a).key, c"rise".as_ptr().cast_mut()) == 0
                            || strcmp((*a).key, c"risers".as_ptr().cast_mut()) == 0)
                    {
                        setnum(o, (*a).key, (*a).value);
                    }
                }
                i += 1;
            }
        }
        if (!get(o, c"risers".as_ptr().cast_mut()).is_null()
            && num(o, c"risers".as_ptr().cast_mut())
                != (stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>()).risers as f64))
        {
            ok = false;
        }
        if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
            ok = place_opening(p, host(p, o), o, num(o, c"offset".as_ptr().cast_mut()));
        }
        if !get(temp, c"length".as_ptr().cast_mut()).is_null() {
            let end: V = along(o, num(temp, c"length".as_ptr().cast_mut()));
            if !get(o, c"thickness".as_ptr().cast_mut()).is_null() {
                ok = move_wall(p, o, pt(o, c"a".as_ptr().cast_mut()), end);
            } else {
                setpt(o, c"b".as_ptr().cast_mut(), end);
            }
        }
        if !get(temp, c"angle".as_ptr().cast_mut()).is_null() {
            setnum(
                o,
                c"rotation".as_ptr().cast_mut(),
                (num(temp, c"angle".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64,
            );
        }
        if !get(o, c"risers".as_ptr().cast_mut()).is_null()
            && (num(o, c"risers".as_ptr().cast_mut()) < 2.0f64
                || num(o, c"risers".as_ptr().cast_mut()) > 512.0f64
                || floor(num(o, c"risers".as_ptr().cast_mut()))
                    != num(o, c"risers".as_ptr().cast_mut()))
        {
            ok = false;
        }
    }
    drop(temp);
    changed(ok);
}

#[no_mangle]
pub unsafe extern "C" fn translate(mut o: *mut Json, delta: V, handle: i32, dest: V) -> bool {
    if !o.is_null() && o == living_label() {
        setnum(
            o,
            c"dx".as_ptr().cast_mut(),
            num(o, c"dx".as_ptr().cast_mut()) + delta.x,
        );
        setnum(
            o,
            c"dy".as_ptr().cast_mut(),
            num(o, c"dy".as_ptr().cast_mut()) + delta.y,
        );
        return true;
    }
    if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        return camera_drag(o, handle, sub(dest, delta), dest, app.drag_shift, false);
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"wires".as_ptr().cast_mut()) == 0
    {
        return wire_bend(plan(), o, dest);
    }
    if !get(o, c"a".as_ptr().cast_mut()).is_null()
        && !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"dimensions".as_ptr().cast_mut()) == 0
    {
        return dim_drag(o, handle, delta, dest, false);
    }
    if handle >= 100 {
        return edit_ring_vertex(o, handle, dest);
    }
    if o.is_null() {
        return false;
    }
    if o == app.preview_member {
        if !selected(o) || !resolve_frame_edit() {
            return false;
        }
        o = app.sel;
    }
    let mut first: V = zeroed::<V>();
    let mut end: V = zeroed::<V>();
    if frame_endpoints(o, &raw mut first, &raw mut end) {
        if handle == 0 {
            frame_set_ends(o, add(first, delta), add(end, delta));
            return true;
        }
        let mut m: Timber = zeroed::<Timber>();
        if !read_timber(plan(), o, &raw mut m) {
            return false;
        }
        let pt0: *mut V3 = if handle == 1 {
            (&raw mut m.a)
        } else {
            (&raw mut m.b)
        };
        (*pt0).x = dest.x;
        (*pt0).z = dest.y;
        if timber_length(&raw mut m) < 1.0f64 {
            return false;
        }
        change_member_axis(&raw mut m);
        return (write_timber(plan(), &raw mut m, o) != (null_mut::<c_void>() as *mut Json));
    }
    if !get(o, c"a".as_ptr().cast_mut()).is_null() {
        let mut a: V = pt(o, c"a".as_ptr().cast_mut());
        let mut b: V = pt(o, c"b".as_ptr().cast_mut());
        if handle == 1 {
            a = dest;
        } else if handle == 2 {
            b = dest;
        } else {
            a = add(a, delta);
            b = add(b, delta);
        }
        if !get(o, c"depth".as_ptr().cast_mut()).is_null()
            && !get(o, c"up".as_ptr().cast_mut()).is_null()
            && handle != 0
        {
            if dist(a, b) < 1.0f64 {
                return false;
            }
            let n: V = perp(unit(sub(b, a)));
            setpt(
                o,
                c"up".as_ptr().cast_mut(),
                (if dot(pt(o, c"up".as_ptr().cast_mut()), perp(vec(o))) < 0.0f64 {
                    mul(n, -1i32 as f64)
                } else {
                    n
                }),
            );
        }
        if !get(o, c"n".as_ptr().cast_mut()).is_null()
            && !get(o, c"top".as_ptr().cast_mut()).is_null()
        {
            if dist(a, b) < 1.0f64 {
                return false;
            }
            let side: f64 = ((if cross(vec(o), pt(o, c"n".as_ptr().cast_mut())) < 0.0f64 {
                (-1i32)
            } else {
                1
            }) as f64);
            setpt(
                o,
                c"n".as_ptr().cast_mut(),
                mul(perp(unit(sub(b, a))), side),
            );
            setpt(o, c"a".as_ptr().cast_mut(), a);
            setpt(o, c"b".as_ptr().cast_mut(), b);
            unset(o, c"wallId".as_ptr().cast_mut());
            return true;
        }
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null() {
            return move_wall(plan(), o, a, b);
        }
        let mid: *mut Json = get(o, c"mid".as_ptr().cast_mut());
        if handle == 0 {
            {
                let mut i: i32 = 0;
                while i < count(mid) {
                    setxy(at(mid, i), add(xy(at(mid, i)), delta));
                    i += 1;
                }
            }
        }
        setpt(o, c"a".as_ptr().cast_mut(), a);
        setpt(o, c"b".as_ptr().cast_mut(), b);
        return true;
    }
    if !get(o, c"at".as_ptr().cast_mut()).is_null()
        && !get(o, c"wallId".as_ptr().cast_mut()).is_null()
    {
        unset(o, c"wallId".as_ptr().cast_mut());
        translate_body(o, delta);
        return true;
    }
    if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
        let w: *mut Json = host(plan(), o);
        if !get(o, c"s0".as_ptr().cast_mut()).is_null() && !w.is_null() {
            if flag(o, c"full".as_ptr().cast_mut()) {
                return true;
            }
            let x: f64 = clamp(
                dot(delta, unit(vec(w))),
                fmin(0.0f64, -num(o, c"s0".as_ptr().cast_mut())),
                fmax(0.0f64, length(vec(w)) - num(o, c"s1".as_ptr().cast_mut())),
            );
            setnum(
                o,
                c"s0".as_ptr().cast_mut(),
                num(o, c"s0".as_ptr().cast_mut()) + x,
            );
            setnum(
                o,
                c"s1".as_ptr().cast_mut(),
                num(o, c"s1".as_ptr().cast_mut()) + x,
            );
            return true;
        }
        if w.is_null() {
            return false;
        }
        let mut span_a: f64 = 0.0;
        let mut span_b: f64 = 0.0;
        let pos: f64 = num(o, c"offset".as_ptr().cast_mut());
        wall_stretch(plan(), w, pos, &raw mut span_a, &raw mut span_b);
        return place_opening(
            plan(),
            w,
            o,
            clamp(
                pos + dot(delta, unit(vec(w))),
                span_a + 1e-06f64,
                span_b - 1e-06f64,
            ),
        );
    }
    if (automatic_room(o) as i32) != 0 && (delta.x != 0.0 || delta.y != 0.0) {
        o = stored_room(room_index(o));
        if o.is_null() {
            return false;
        }
    }
    if !get(o, c"at".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"roomTags".as_ptr().cast_mut()), id(o)) == o
    {
        move_room_label(o, o, delta);
        return true;
    }
    if !get(o, c"baseA".as_ptr().cast_mut()).is_null()
        && !get(o, c"outline".as_ptr().cast_mut()).is_null()
    {
        mark_plane(plan(), o);
        transform_roof_children(
            o,
            Transform {
                delta: delta,
                ..zeroed()
            },
        );
    }
    translate_body(o, delta);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn selected(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            if selected_at(i) == o {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn toggle_selection(o: *mut Json) -> bool {
    app.context_selection = false;
    app.dim_extensions = false;
    if o.is_null() {
        return false;
    }
    if app.sel.is_null() {
        select_one(o);
        return true;
    }
    if o == app.sel {
        app.sel = (if app.others_count != 0 {
            (*(&raw mut app.others as *mut *mut Json).offset({
                let place = &raw mut app.others_count;
                *place -= 1;
                *place
            } as isize))
        } else {
            null_mut::<Json>()
        });
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < app.others_count {
            if (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) == o {
                (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) =
                    *(&raw mut app.others as *mut *mut Json).offset({
                        let place = &raw mut app.others_count;
                        *place -= 1;
                        *place
                    } as isize);
                return true;
            }
            i += 1;
        }
    }
    if (app.others_count == ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32)) {
        return false;
    }
    (*(&raw mut app.others as *mut *mut Json).offset({
        let place = &raw mut app.others_count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = o;
    return true;
}

unsafe fn move_selection(delta: V, turn: bool) -> bool {
    let b: Bounds = selection_bounds();
    return (b.valid as i32) != 0
        && (transform_selection(
            delta,
            if (turn as i32) != 0 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                0.0f64
            },
            mul(add(b.lo, b.hi), 0.5f64),
            false,
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn edit_command(command: i32) {
    if (command == DELETE_ITEM || command == CUT)
        && count(get(plan(), c"layerLocks".as_ptr().cast_mut())) != 0
    {
        let keep: *mut Json = protected_hosts();
        let mut blocked: bool = false;
        {
            let mut i: i32 = 0;
            'cycle1: while i < selection_count() {
                {
                    let obj: *mut Json = selected_at(i);
                    if (item_locked(obj) as i32) != 0 || (flag(keep, id(obj)) as i32) != 0 {
                        blocked = true;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        drop(keep);
        if blocked {
            status();
            return;
        }
    }
    if (command == DELETE_ITEM || command == CUT) && !resolve_frame_edit() {
        changed(false);
        return;
    }
    let mut o: *mut Json = app.sel;
    let p: *mut Json = plan();
    let mut ok: bool = true;
    'cases2: {
        match command {
            CAD_TERRAIN => {
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if selection_count() != 1
                    || !flag(o, c"closed".as_ptr().cast_mut())
                    || !is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"polyline".as_ptr().cast_mut(),
                    )
                    || count(pts) < 3
                    || count(pts) > 256
                {
                    notice(wide_ptr!(
                        "Select one closed CAD polyline with 3 to 256 corners."
                    ));
                    return;
                }
                put(terrain_edit(), c"perimeter".as_ptr().cast_mut(), copy(pts));
                break 'cases2;
            }
            CAD_WALLS => {
                if !convert_cad_walls() {
                    return;
                }
            }
            SITE_BUILD => {
                show_site();
                let t: *mut Json = terrain_edit();
                fit_terrain(p);
                terrain_rebuild(&raw mut app.doc);
                set_tool(SELECT_TOOL);
                select_one(t);
                break 'cases2;
            }
            SITE_CLEAR => {
                if get(p, c"terrain".as_ptr().cast_mut()).is_null()
                    || (item_locked(get(p, c"terrain".as_ptr().cast_mut())) as i32) != 0
                    || (flag(
                        get(p, c"terrain".as_ptr().cast_mut()),
                        c"cleared".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    return;
                }
                setbool(
                    get(p, c"terrain".as_ptr().cast_mut()),
                    c"cleared".as_ptr().cast_mut(),
                    true,
                );
            }
            SITE_SETUP => {
                if get(p, c"terrain".as_ptr().cast_mut()).is_null()
                    || (item_locked(get(p, c"terrain".as_ptr().cast_mut())) as i32) != 0
                {
                    return;
                }
                show_site();
                set_tool(SELECT_TOOL);
                select_one(get(p, c"terrain".as_ptr().cast_mut()));
                update_ui();
                redraw();
                if !terrain_settings() {
                    return;
                }
            }
            SITE_UNDO_POINT => {
                let a: *mut Json = get(
                    get(p, c"terrain".as_ptr().cast_mut()),
                    c"points".as_ptr().cast_mut(),
                );
                if count(a) == 0 {
                    return;
                }
                remove_at(a, count(a) - 1);
                break 'cases2;
            }
            SPEC | DEFAULTS | SAVE_CAMERA => {
                properties(command);
                return;
            }
            SELECT_ALL => {
                set_tool(SELECT_TOOL);
                select_region(
                    v(-100000000.0f64, -100000000.0f64),
                    v(100000000.0f64, 100000000.0f64),
                );
                return;
            }
            CUT | COPY_ITEM => {
                if !can_copy_items(command) {
                    return;
                }
                if !copy_selection(command == CUT) {
                    return;
                }
                if command == COPY_ITEM {
                    update_ui();
                    return;
                }
                erase_selection();
            }
            PASTE => {
                if !app.clipboard.is_null() {
                    if app.view != PLAN_VIEW {
                        show_view(PLAN_VIEW);
                    }
                    edit_mode(POSITION_PASTE);
                }
                return;
            }
            DELETE_ITEM => {
                if o.is_null() {
                    return;
                }
                if selected(get(p, c"foundation".as_ptr().cast_mut())) {
                    delete_foundation(true);
                    return;
                }
                erase_selection();
            }
            ROTATE_ITEM => {
                if !can_rotate_items() {
                    return;
                }
                ok = move_selection(v(0.0f64, 0.0f64), true);
            }
            MIRROR => {
                if get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
                    return;
                }
                setbool(
                    o,
                    c"mirrored".as_ptr().cast_mut(),
                    !flag(o, c"mirrored".as_ptr().cast_mut()),
                );
            }
            REVERSE_WALL | ROOM_BOUNDARY | HINGE | SWING => {
                let key: *mut i8 = if command == REVERSE_WALL {
                    c"reverseLayers".as_ptr().cast_mut()
                } else {
                    (if command == ROOM_BOUNDARY {
                        c"noRoomDef".as_ptr().cast_mut()
                    } else {
                        (if command == HINGE {
                            c"hingeAtB".as_ptr().cast_mut()
                        } else {
                            c"swingRight".as_ptr().cast_mut()
                        })
                    })
                };
                let wall: bool = command == REVERSE_WALL || command == ROOM_BOUNDARY;
                let mut edited: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < selection_count() {
                        {
                            let target: *mut Json = selected_at(i);
                            if item_locked(target) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (if (wall as i32) != 0 {
                                ((get(target, c"a".as_ptr().cast_mut()).is_null()
                                    || get(target, c"thickness".as_ptr().cast_mut()).is_null()
                                    || !get(target, c"n".as_ptr().cast_mut()).is_null())
                                    as i32)
                            } else {
                                (!is(
                                    target,
                                    c"kind".as_ptr().cast_mut(),
                                    c"door".as_ptr().cast_mut(),
                                ) as i32)
                            }) != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if command == REVERSE_WALL && !has_wall_layers(p, target) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if wall {
                                setbool(target, key, !flag(target, key));
                            } else {
                                flip_opening(target, key, true);
                            }
                            edited = true;
                        }
                        i += 1;
                    }
                }
                if !edited {
                    return;
                }
                break 'cases2;
            }
            REMOVE_LEVEL => {
                if !can_delete_level(p, floor_data()) {
                    return;
                }
                if is(
                    get(p, c"foundation".as_ptr().cast_mut()),
                    c"levelId".as_ptr().cast_mut(),
                    level_id(),
                ) {
                    delete_foundation(false);
                    return;
                }
                if native_prompt(
                    app.main,
                    wide_ptr!("Delete this floor and the items on it?"),
                    wide_ptr!("Delete Current Floor"),
                    ((4 | 48) | 256) as u32,
                ) != 6
                {
                    return;
                }
                ok = delete_level(p, app.level);
                select_one(null_mut::<Json>());
            }
            SWAP_UP | SWAP_DOWN => {
                let next: i32 = app.level + (if command == SWAP_UP { 1 } else { (-1i32) });
                if !can_exchange_levels(p, app.level, next) {
                    return;
                }
                ok = exchange_levels(p, app.level, next);
                if ok {
                    app.level = next;
                }
                select_one(null_mut::<Json>());
                break 'cases2;
            }
            AUTO_DIM => {
                select_one(null_mut::<Json>());
                ok = auto_dimensions(p, level_id(), false, null_mut::<Json>()) >= 0;
            }
            _ => {
                if command >= LAYER_SETS && command < RECENT_PLAN {
                    let set: *mut Json = at(
                        get(p, c"layerSets".as_ptr().cast_mut()),
                        command - LAYER_SETS,
                    );
                    if set.is_null() {
                        return;
                    }
                    setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(set));
                    select_one(null_mut::<Json>());
                } else if command >= WALL_TYPES && command < LAYER_SETS {
                    {
                        let mut i: i32 = 0;
                        while i < selection_count() {
                            if !get(selected_at(i), c"thickness".as_ptr().cast_mut()).is_null() {
                                {
                                    let place = &raw mut ok;
                                    *place = ((*place as i32)
                                        & (apply_wall_type(
                                            p,
                                            selected_at(i),
                                            at(
                                                get(p, c"wallTypes".as_ptr().cast_mut()),
                                                command - WALL_TYPES,
                                            ),
                                        ) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            i += 1;
                        }
                    }
                } else if command >= ROOM_TYPES && command < WALL_TYPES {
                    let types: *mut Json = room_types();
                    let type_: *mut Json = at(types, command - ROOM_TYPES);
                    if type_.is_null() {
                        drop(types);
                        return;
                    }
                    if o.is_null() || find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(o)) != o {
                        o = stored_room(if (automatic_room(o) as i32) != 0 {
                            room_index(o)
                        } else {
                            room_at(&raw mut app.faces, app.mouse)
                        });
                    }
                    if o.is_null() {
                        drop(types);
                        return;
                    }
                    assign_room_type(o, id(type_));
                    select_one(o);
                    drop(types);
                } else if command >= UNITS_MENU && command < UNITS_MENU + 5 {
                    setstr(
                        get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
                        c"units".as_ptr().cast_mut(),
                        *(&raw mut unit_names as *mut *mut i8)
                            .offset((command - UNITS_MENU) as isize),
                    );
                } else if command >= 37 && command <= 40 {
                    let step: f64 = if (keydown(16) as i32) != 0 {
                        clamp(
                            number(
                                app.prefs,
                                c"displayGrid".as_ptr().cast_mut(),
                                if units(p) >= MM {
                                    (1000.0f64 / 25.4f64)
                                } else {
                                    48.0f64
                                },
                            ),
                            0.01f64,
                            12000.0f64,
                        )
                    } else {
                        clamp(
                            number(
                                app.prefs,
                                c"grid".as_ptr().cast_mut(),
                                if units(p) >= MM {
                                    (10.0f64 / 25.4f64)
                                } else {
                                    1.0f64
                                },
                            ),
                            0.001f64,
                            12000.0f64,
                        )
                    };
                    let mut delta: V = v(
                        if command == 37 {
                            (-step)
                        } else {
                            (if command == 39 { step } else { 0.0f64 })
                        },
                        if command == 38 {
                            (-step)
                        } else {
                            (if command == 40 { step } else { 0.0f64 })
                        },
                    );
                    if o.is_null() {
                        remember_zoom();
                        app.center = add(
                            app.center,
                            mul(
                                unit(delta),
                                clamp(
                                    number(
                                        app.prefs,
                                        c"scrollDistance".as_ptr().cast_mut(),
                                        if units(p) >= MM {
                                            (300.0f64 / 25.4f64)
                                        } else {
                                            12.0f64
                                        },
                                    ),
                                    0.001f64,
                                    12000.0f64,
                                ),
                            ),
                        );
                        redraw();
                        return;
                    }
                    if selection_count() == 1 && o == get(p, c"foundation".as_ptr().cast_mut()) {
                        return;
                    }
                    if app.view != PLAN_VIEW {
                        delta = model_nudge(command, keydown(16));
                        if length(delta) < 1e-06f64 {
                            return;
                        }
                    }
                    ok = (if selection_count() > 1 {
                        (move_selection(delta, false) as i32)
                    } else {
                        (translate(o, delta, 0, v(0.0f64, 0.0f64)) as i32)
                    }) != 0;
                } else {
                    return;
                }
            }
        }
    }
    changed(ok);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SnapPiece {
    pub a: V,
    pub b: V,
    pub radius: f64,
    pub sweep: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Snap {
    pub input: V,
    pub best: V,
    pub dir: V,
    pub precision: f64,
    pub radius: f64,
    pub priority: i32,
    pub kind: i32,
    pub ray: bool,
    pub objects: bool,
    pub intersections: bool,
    pub constrained: bool,
    pub pieces: [SnapPiece; 160],
    pub n: i32,
}
unsafe fn crossing(a: V, axis: V, p: V, end: V, along0: *mut f64, q: *mut V) -> bool {
    let segment: V = sub(end, p);
    let delta: V = sub(p, a);
    let det: f64 = cross(axis, segment);
    if fabs(det) < 1e-08f64 {
        return false;
    }
    let t: f64 = cross(delta, axis) / det;
    if t < (-1e-07f64) || t > 1.0f64 + 1e-07f64 {
        return false;
    }
    (*along0) = cross(delta, segment) / det;
    (*q) = add(a, mul(axis, *along0));
    return (*along0) > 1e-06f64;
}

unsafe fn snap_to(s: *mut Snap, p: V, priority: i32, join: bool, kind: i32) {
    if (*s).priority < priority {
        return;
    }
    let delta: f64 = dist(p, (*s).input);
    if !join && (!(*s).objects || delta >= (*s).radius) {
        return;
    }
    if ((*s).ray as i32) != 0 && !join {
        let d: V = sub(p, app.start);
        if dot((*s).dir, d) <= 0.0f64 || fabs(cross((*s).dir, d)) > 1.0f64 / 16.0f64 {
            return;
        }
    }
    if (*s).priority == priority {
        if delta >= (*s).precision {
            return;
        }
        if priority == 1
            && delta > (*s).precision - 2.5f64 / tool_zoom()
            && (kind == SNAP_MID || kind == SNAP_QUAD)
            && ((*s).kind == SNAP_END || (*s).kind == SNAP_CENTER || (*s).kind == SNAP_CROSS)
        {
            return;
        }
    }
    (*s).best = p;
    (*s).kind = kind;
    (*s).priority = priority;
    (*s).precision = delta;
}

unsafe fn snap_candidate(s: *mut Snap, p: V, priority: i32, join: bool) {
    snap_to(s, p, priority, join, SNAP_END);
}

unsafe fn within_arc(p: SnapPiece, hit: V) -> bool {
    if fabs(p.sweep) >= 2.0f64 * 3.141592653589793f64 - 1e-09f64 {
        return true;
    }
    let u: V = sub(p.b, p.a);
    let w: V = sub(hit, p.a);
    let mut ang: f64 = atan2(cross(u, w), dot(u, w));
    if ang * p.sweep < 0.0f64 && fabs(ang) > 1e-09f64 {
        ang += if p.sweep > 0.0f64 {
            (2.0f64 * 3.141592653589793f64)
        } else {
            ((-2i32 as f64) * 3.141592653589793f64)
        };
    }
    return fabs(ang) <= fabs(p.sweep) + 1e-08f64;
}

unsafe fn snap_crossings(s: *mut Snap, mut p: SnapPiece, mut other: SnapPiece) {
    if p.radius == 0.0 && other.radius == 0.0 {
        let mut t: f64 = 0.0;
        let mut hit: V = zeroed::<V>();
        if ((crossing(
            p.a,
            sub(p.b, p.a),
            other.a,
            other.b,
            &raw mut t,
            &raw mut hit,
        ) as i32)
            != 0
            && t <= 1.0f64 + 1e-08f64)
        {
            snap_to(s, hit, 1, false, SNAP_CROSS);
        }
        return;
    }
    if p.radius == 0.0 {
        let tmp: SnapPiece = p;
        p = other;
        other = tmp;
    }
    let mut mid: V = zeroed::<V>();
    let mut normal: V = zeroed::<V>();
    if other.radius != 0.0 {
        let d: f64 = dist(other.a, p.a);
        if d < 1e-08f64
            || d > p.radius + other.radius + 1e-08f64
            || d < fabs(p.radius - other.radius) - 1e-08f64
        {
            return;
        }
        let u: V = mul(sub(other.a, p.a), 1.0f64 / d);
        let t: f64 = ((p.radius - other.radius) * (p.radius + other.radius) + d * d) / (2.0f64 * d);
        mid = add(p.a, mul(u, t));
        normal = mul(perp(u), sqrt(fmax(0.0f64, p.radius * p.radius - t * t)));
    } else {
        let ab: V = sub(other.b, other.a);
        let L: f64 = length(ab);
        if L < 1e-08f64 {
            return;
        }
        let u: V = mul(ab, 1.0f64 / L);
        mid = add(other.a, mul(u, dot(sub(p.a, other.a), u)));
        let d: f64 = dist(p.a, mid);
        if d > p.radius + 1e-08f64 {
            return;
        }
        normal = mul(u, sqrt(fmax(0.0f64, (p.radius - d) * (p.radius + d))));
    }
    {
        let mut k: i32 = 0;
        'cycle1: while k < 2 {
            {
                let x: V = if k != 0 {
                    sub(mid, normal)
                } else {
                    add(mid, normal)
                };
                if ((within_arc(p, x) as i32) != 0
                    && (if other.radius != 0.0 {
                        (within_arc(other, x) as i32)
                    } else {
                        ((dist(x, closest(x, other.a, other.b)) < 1e-06f64) as i32)
                    }) != 0)
                {
                    snap_to(s, x, 1, false, SNAP_CROSS);
                }
                if length(normal) < 1e-08f64 {
                    break 'cycle1;
                }
            }
            k += 1;
        }
    }
}

unsafe fn near_piece(s: *mut Snap, p: SnapPiece, limit: i32) {
    if !(*s).intersections {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < limit {
            snap_crossings(
                s,
                p,
                *(&raw mut (*s).pieces as *mut SnapPiece).offset(i as isize),
            );
            i += 1;
        }
    }
    if ((*s).n < ((size_of::<[SnapPiece; 160]>() / size_of::<SnapPiece>()) as i32)) {
        (*(&raw mut (*s).pieces as *mut SnapPiece).offset({
            let place = &raw mut (*s).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = p;
    }
}

unsafe fn snap_segment(s: *mut Snap, a: V, b: V, join: f64, drawing: bool) {
    if dist(a, b) < 1e-07f64 {
        return;
    }
    let wall: bool = join > 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let p: V = if i != 0 { b } else { a };
                if ((wall as i32) != 0 && (drawing as i32) != 0 && dist(p, app.start) < 1e-06f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let near_end: bool = ((wall as i32) != 0 && dist(p, (*s).input) <= join);
                if (near_end as i32) != 0
                    || (option(app.prefs, c"ends".as_ptr().cast_mut(), true) as i32) != 0
                {
                    snap_candidate(s, p, if (wall as i32) != 0 { 0 } else { 1 }, near_end);
                }
            }
            i += 1;
        }
    }
    let nearest: V = closest((*s).input, a, b);
    let distance: f64 = dist(nearest, (*s).input);
    if distance > fmax(join, (*s).radius) {
        return;
    }
    let meet: bool = ((wall as i32) != 0 && distance <= join);
    if (*s).objects {
        if option(app.prefs, c"midpoints".as_ptr().cast_mut(), true) {
            snap_to(s, mul(add(a, b), 0.5f64), 1, false, SNAP_MID);
        }
        if (drawing as i32) != 0
            && (option(app.prefs, c"perpendicular".as_ptr().cast_mut(), true) as i32) != 0
        {
            let ab: V = sub(b, a);
            let t: f64 = dot(sub(app.start, a), ab) / dot(ab, ab);
            let q: V = add(a, mul(ab, t));
            if t >= 0.0f64 && t <= 1.0f64 && dist(app.start, q) >= 0.5f64 {
                snap_to(s, q, 2, false, SNAP_PERP);
            }
        }
        near_piece(
            s,
            SnapPiece {
                a: a,
                b: b,
                ..zeroed()
            },
            (*s).n,
        );
    }
    if !meet && !option(app.prefs, c"nearest".as_ptr().cast_mut(), true) {
        return;
    }
    if ((*s).ray as i32) != 0
        || ((*s).constrained as i32) != 0
        || ((meet as i32) != 0 && (drawing as i32) != 0)
    {
        let mut t: f64 = 0.0;
        let mut p: V = zeroed::<V>();
        if crossing(app.start, (*s).dir, a, b, &raw mut t, &raw mut p) {
            snap_to(
                s,
                p,
                3,
                meet,
                if (wall as i32) != 0 {
                    SNAP_CROSS
                } else {
                    SNAP_NEAR
                },
            );
        }
    } else {
        snap_to(
            s,
            nearest,
            3,
            meet,
            if (wall as i32) != 0 {
                SNAP_CROSS
            } else {
                SNAP_NEAR
            },
        );
    }
}

unsafe fn snap_curve_segments(
    s: *mut Snap,
    g: CadPath,
    prior: i32,
    nearest: bool,
    perpendicular: bool,
) {
    {
        let mut j: i32 = if (g.closed as i32) != 0 { 0 } else { 1 };
        'cycle1: while j < g.n {
            {
                let x: V = *g.p.offset((((j + g.n) - 1) % g.n) as isize);
                let y: V = *g.p.offset(j as isize);
                let q: V = closest((*s).input, x, y);
                if dist((*s).input, q) > (*s).radius {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if nearest {
                    snap_to(s, q, 3, false, SNAP_NEAR);
                }
                if perpendicular {
                    let u: V = sub(y, x);
                    let t: f64 = dot(sub(app.start, x), u) / fmax(1e-10f64, dot(u, u));
                    let foot: V = add(x, mul(u, t));
                    if t >= 0.0f64 && t <= 1.0f64 && dist(foot, app.start) >= 0.5f64 {
                        snap_to(s, foot, 2, false, SNAP_PERP);
                    }
                }
                near_piece(
                    s,
                    SnapPiece {
                        a: x,
                        b: y,
                        ..zeroed()
                    },
                    prior,
                );
            }
            j += 1;
        }
    }
    free(g.p as *mut c_void);
}

unsafe fn snap_stretched(s: *mut Snap, b: *mut Json, part: *mut Json, drawing: bool) {
    let g: CadPath = cad_path(part, 192);
    if g.n == 0 {
        free(g.p as *mut c_void);
        return;
    }
    {
        let mut j: i32 = 0;
        while j < g.n {
            (*g.p.offset(j as isize)) = block_point(b, *g.p.offset(j as isize));
            j += 1;
        }
    }
    let pts: *mut Json = get(part, c"pts".as_ptr().cast_mut());
    let mut c: V = xy(at(pts, 0));
    if is(
        part,
        c"kind".as_ptr().cast_mut(),
        c"arc".as_ptr().cast_mut(),
    ) {
        if option(app.prefs, c"ends".as_ptr().cast_mut(), true) {
            snap_candidate(s, *g.p.offset(0isize), 1, false);
            snap_candidate(s, *g.p.offset((g.n - 1) as isize), 1, false);
        }
        let mut sweep: f64 = 0.0;
        let a: V = c;
        if arc_geometry(
            a,
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut c,
            &raw mut sweep,
        ) {
            if option(app.prefs, c"midpoints".as_ptr().cast_mut(), true) {
                snap_to(
                    s,
                    block_point(b, add(c, rotate(sub(a, c), sweep * 0.5f64))),
                    1,
                    false,
                    SNAP_MID,
                );
            }
            if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
                snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
            }
        }
    } else {
        if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
            snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
        }
        if option(app.prefs, c"quadrants".as_ptr().cast_mut(), true) {
            {
                let mut j: i32 = 0;
                while j < 4 {
                    {
                        let r: V = rotate(
                            v(
                                num(
                                    part,
                                    if (j % 2) != 0 {
                                        c"ry".as_ptr().cast_mut()
                                    } else {
                                        c"rx".as_ptr().cast_mut()
                                    },
                                ),
                                0.0f64,
                            ),
                            num(part, c"rot".as_ptr().cast_mut())
                                + (j as f64) * 3.141592653589793f64 * 0.5f64,
                        );
                        snap_to(s, block_point(b, add(c, r)), 1, false, SNAP_QUAD);
                    }
                    j += 1;
                }
            }
        }
    }
    snap_curve_segments(
        s,
        g,
        (*s).n,
        option(app.prefs, c"nearest".as_ptr().cast_mut(), true),
        (drawing as i32) != 0
            && (option(app.prefs, c"perpendicular".as_ptr().cast_mut(), true) as i32) != 0,
    );
}

unsafe fn snap_cad(s: *mut Snap, o: *mut Json, drawing: bool, curves: bool) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n == 0 {
        return;
    }
    let arc: bool = is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
    let circle: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    );
    let ellipse: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    );
    let spline: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"spline".as_ptr().cast_mut(),
    );
    if (((arc as i32) != 0 || (circle as i32) != 0 || (ellipse as i32) != 0 || (spline as i32) != 0)
        as i32)
        != (curves as i32)
    {
        return;
    }
    let a: V = xy(at(pts, 0));
    let b: V = xy(at(pts, n - 1));
    let nearest: bool = option(app.prefs, c"nearest".as_ptr().cast_mut(), true);
    let perpendicular: bool = (drawing as i32) != 0
        && (option(app.prefs, c"perpendicular".as_ptr().cast_mut(), true) as i32) != 0;
    if !curves {
        if n == 1 {
            snap_candidate(s, a, 1, false);
        }
        if n == 2 && (flag(o, c"infinite".as_ptr().cast_mut()) as i32) != 0 && dist(a, b) > 1e-06f64
        {
            let u: V = unit(sub(b, a));
            let p: V = add(a, mul(u, dot(sub((*s).input, a), u)));
            if nearest {
                snap_to(s, p, 3, false, SNAP_NEAR);
            }
            let foot: V = add(a, mul(u, dot(sub(app.start, a), u)));
            if (perpendicular as i32) != 0 && dist(app.start, foot) >= 0.5f64 {
                snap_to(s, foot, 2, false, SNAP_PERP);
            }
            if dist((*s).input, p) < (*s).radius
                && dist((*s).input, closest((*s).input, a, b)) >= (*s).radius
            {
                let span: V = mul(u, (*s).radius * 2.0f64);
                near_piece(
                    s,
                    SnapPiece {
                        a: sub(p, span),
                        b: add(p, span),
                        ..zeroed()
                    },
                    (*s).n,
                );
            }
        }
        {
            let mut j: i32 = if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
                0
            } else {
                1
            };
            while j < n {
                snap_segment(
                    s,
                    xy(at(pts, ((j + n) - 1) % n)),
                    xy(at(pts, j)),
                    0.0f64,
                    drawing,
                );
                j += 1;
            }
        }
        return;
    }
    let ends: bool = option(app.prefs, c"ends".as_ptr().cast_mut(), true);
    let mut c: V = a;
    let mut sw: f64 = 2.0f64 * 3.141592653589793f64;
    if arc {
        if ends {
            snap_candidate(s, a, 1, false);
            snap_candidate(s, b, 1, false);
        }
        if n != 3 || !arc_geometry(a, xy(at(pts, 1)), b, &raw mut c, &raw mut sw) {
            return;
        }
        if option(app.prefs, c"midpoints".as_ptr().cast_mut(), true) {
            snap_to(
                s,
                add(c, rotate(sub(a, c), sw * 0.5f64)),
                1,
                false,
                SNAP_MID,
            );
        }
    }
    if !spline {
        if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
            snap_to(s, c, 1, false, SNAP_CENTER);
        }
        let rx: f64 = if (arc as i32) != 0 {
            dist(a, c)
        } else {
            number(
                o,
                c"rx".as_ptr().cast_mut(),
                num(o, c"r".as_ptr().cast_mut()),
            )
        };
        let ry: f64 = number(o, c"ry".as_ptr().cast_mut(), rx);
        let d: f64 = dist((*s).input, c);
        if d > fmax(rx, ry) + (*s).radius
            || d < fmin(rx, ry) - (*s).radius
            || rx <= 0.0f64
            || ry <= 0.0f64
        {
            return;
        }
        if !arc && (option(app.prefs, c"quadrants".as_ptr().cast_mut(), true) as i32) != 0 {
            {
                let mut i: i32 = 0;
                while i < 4 {
                    snap_to(
                        s,
                        add(
                            c,
                            rotate(
                                v(if (i % 2) != 0 { ry } else { rx }, 0.0f64),
                                num(o, c"rot".as_ptr().cast_mut())
                                    + ((i as f64) * 3.141592653589793f64) / 2.0f64,
                            ),
                        ),
                        1,
                        false,
                        SNAP_QUAD,
                    );
                    i += 1;
                }
            }
        }
        if (arc as i32) != 0 || (circle as i32) != 0 {
            let piece: SnapPiece = SnapPiece {
                a: c,
                b: a,
                radius: rx,
                sweep: sw,
            };
            {
                let mut k: i32 = 0;
                'cycle3: while k < 2 {
                    {
                        if (if k != 0 {
                            (!perpendicular as i32)
                        } else {
                            (!nearest as i32)
                        }) != 0
                        {
                            {
                                k += 1;
                                continue 'cycle3;
                            }
                        }
                        let radial: V = sub(if k != 0 { app.start } else { (*s).input }, c);
                        if length(radial) < 1e-08f64 {
                            {
                                k += 1;
                                continue 'cycle3;
                            }
                        }
                        let u: V = mul(unit(radial), rx);
                        let mut q: V = add(c, u);
                        if k != 0 && !within_arc(piece, q) {
                            q = sub(c, u);
                        }
                        if (within_arc(piece, q) as i32) != 0
                            && (k == 0 || dist(q, app.start) >= 0.5f64)
                        {
                            snap_to(
                                s,
                                q,
                                if k != 0 { 2 } else { 3 },
                                false,
                                if k != 0 { SNAP_PERP } else { SNAP_NEAR },
                            );
                        }
                    }
                    k += 1;
                }
            }
            near_piece(s, piece, (*s).n);
            return;
        }
    } else if ends {
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                snap_candidate(s, xy(at(pts, i)), 1, false);
                i += 1;
            }
        }
    }
    let prior: i32 = (*s).n;
    if (ellipse as i32) != 0
        && !flag(o, c"oval".as_ptr().cast_mut())
        && ((*s).intersections as i32) != 0
    {
        {
            let mut j: i32 = 0;
            'cycle5: while j < prior {
                {
                    let p: SnapPiece = *(&raw mut (*s).pieces as *mut SnapPiece).offset(j as isize);
                    if p.radius != 0.0 {
                        {
                            j += 1;
                            continue 'cycle5;
                        }
                    }
                    let mut hits: [V; 2] = [zeroed::<V>(); 2];
                    let m: i32 = cad_line_hits(
                        o,
                        p.a,
                        p.b,
                        false,
                        &raw mut hits as *mut V,
                        ((size_of::<[V; 2]>() / size_of::<V>()) as i32),
                    );
                    {
                        let mut k: i32 = 0;
                        while k < m {
                            snap_to(
                                s,
                                *(&raw mut hits as *mut V).offset(k as isize),
                                1,
                                false,
                                SNAP_CROSS,
                            );
                            k += 1;
                        }
                    }
                }
                j += 1;
            }
        }
    }
    snap_curve_segments(s, cad_path(o, 128), prior, nearest, perpendicular);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ImportSnap {
    pub snap: *mut Snap,
    pub left: i32,
    pub centers: bool,
}
unsafe extern "C" fn snap_import(ctx: *mut c_void, e: *mut ImportElement) -> bool {
    let a: *mut ImportSnap = ctx as *mut ImportSnap;
    if (*e).kind == IMPORT_PATH && !(*e).fill && !(*e).hatch {
        {
            let mut i: i32 = 0;
            while i < (*e).n && (*a).left != 0 {
                snap_candidate((*a).snap, *(*e).points.offset(i as isize), 1, false);
                {
                    i += 1;
                    (*a).left -= 1
                };
            }
        }
    } else if (*e).kind == IMPORT_POINT {
        snap_candidate((*a).snap, (*e).anchor, 1, false);
        (*a).left -= 1;
    } else if (*e).kind == IMPORT_CIRCLE || (*e).kind == IMPORT_ARC {
        if (*a).centers {
            snap_to((*a).snap, (*e).anchor, 1, false, SNAP_CENTER);
            (*a).left -= 1;
        }
        if (*e).kind == IMPORT_ARC {
            {
                let mut i: i32 = 0;
                while i < 2 && (*a).left != 0 {
                    snap_candidate(
                        (*a).snap,
                        add(
                            (*e).anchor,
                            rotate(v((*e).radius, 0.0f64), (*e).angle + (i as f64) * (*e).sweep),
                        ),
                        1,
                        false,
                    );
                    {
                        i += 1;
                        (*a).left -= 1
                    };
                }
            }
        }
    }
    return (*a).left > 0;
}

unsafe fn snap_drawing(s: *mut Snap, drawing: bool) {
    let imports: *mut Json = get(plan(), c"cadImports".as_ptr().cast_mut());
    let mut src: ImportSnap = ImportSnap {
        snap: s,
        left: IMPORT_SNAP_LIMIT,
        centers: option(app.prefs, c"centers".as_ptr().cast_mut(), true),
    };
    let mut budget: i32 = IMPORT_DRAW_LIMIT;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(imports) {
            {
                let o: *mut Json = at(imports, i);
                if !here(o) || (app.tool == SELECT_TOOL && (selected(o) as i32) != 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !visit_import(
                    plan(),
                    o,
                    true,
                    &raw mut budget,
                    snap_import as *mut c_void,
                    &raw mut src as *mut c_void,
                ) {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let shapes: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    let blocks: *mut Json = get(plan(), c"cadBlocks".as_ptr().cast_mut());
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(shapes) {
                        {
                            let o: *mut Json = at(shapes, i);
                            if !here(o) || (app.tool == SELECT_TOOL && (selected(o) as i32) != 0) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if object_visible(
                                plan(),
                                o,
                                group_layer(c"cadShapes".as_ptr().cast_mut(), o),
                                false,
                            ) {
                                snap_cad(s, o, drawing, pass > 0);
                            }
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(blocks) {
            {
                let b: *mut Json = at(blocks, i);
                if !here(b)
                    || (app.tool == SELECT_TOOL && (selected(b) as i32) != 0)
                    || !object_visible(plan(), b, default_layer(b), false)
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
                    snap_to(s, pt(b, c"at".as_ptr().cast_mut()), 1, false, SNAP_CENTER);
                }
                let def: *mut Json = find_id(
                    get(plan(), c"cadBlockDefs".as_ptr().cast_mut()),
                    text(b, c"def".as_ptr().cast_mut()),
                );
                let shapes0: *mut Json = get(def, c"shapes".as_ptr().cast_mut());
                let texts: *mut Json = get(def, c"texts".as_ptr().cast_mut());
                {
                    let mut pass: i32 = 0;
                    while pass < 2 {
                        {
                            let mut j: i32 = 0;
                            'cycle6: while j < count(shapes0) {
                                {
                                    let part: *mut Json = at(shapes0, j);
                                    let curve: bool = (is(
                                        part,
                                        c"kind".as_ptr().cast_mut(),
                                        c"arc".as_ptr().cast_mut(),
                                    )
                                        as i32)
                                        != 0
                                        || (is(
                                            part,
                                            c"kind".as_ptr().cast_mut(),
                                            c"circle".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        || (is(
                                            part,
                                            c"kind".as_ptr().cast_mut(),
                                            c"ellipse".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        || (is(
                                            part,
                                            c"kind".as_ptr().cast_mut(),
                                            c"spline".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0;
                                    if (curve as i32) != ((pass != 0) as i32) {
                                        {
                                            j += 1;
                                            continue 'cycle6;
                                        }
                                    }
                                    if stretched_curve(b, part) {
                                        snap_stretched(s, b, part, drawing);
                                    } else {
                                        let o: *mut Json = cad_place_shape(b, part);
                                        snap_cad(s, o, drawing, pass > 0);
                                        drop(o);
                                    }
                                }
                                j += 1;
                            }
                        }
                        pass += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(texts) {
                        snap_candidate(
                            s,
                            block_point(b, pt(at(texts, j), c"at".as_ptr().cast_mut())),
                            1,
                            false,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn snap_ring(s: *mut Snap, vertices: *mut V, n: i32, drawing: bool) {
    {
        let mut j: i32 = 0;
        while j < n {
            snap_segment(
                s,
                *vertices.offset(j as isize),
                *vertices.offset(((j + 1) % n) as isize),
                0.0f64,
                drawing,
            );
            j += 1;
        }
    }
}

unsafe fn snap_features(s: *mut Snap, drawing: bool) {
    let mut sets: [*mut i8; 12] = [
        c"objects".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"framingLines".as_ptr().cast_mut(),
    ];
    let p: *mut Json = plan();
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 12]>() / size_of::<*mut i8>()) as i32)) {
            {
                let group: *mut i8 = *(&raw mut sets as *mut *mut i8).offset(k as isize);
                let arr: *mut Json = get(p, group);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(arr) {
                        {
                            let o: *mut Json = at(arr, i);
                            let wall: *mut Json =
                                if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
                                    host(p, o)
                                } else {
                                    null_mut::<Json>()
                                };
                            if !here(if !wall.is_null() { wall } else { o })
                                || (app.tool == SELECT_TOOL
                                    && ((selected(o) as i32) != 0 || (selected(wall) as i32) != 0))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !object_visible(p, o, group_layer(group, o), false) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(group, c"stairs".as_ptr().cast_mut()) == 0 {
                                let mut flight: StairLayout =
                                    stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
                                if !flight.box_.valid {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                snap_segment(
                                    s,
                                    *(&raw mut flight.bottom as *mut V).offset(0isize),
                                    *(&raw mut flight.bottom as *mut V).offset(1isize),
                                    0.0f64,
                                    drawing,
                                );
                                snap_segment(
                                    s,
                                    *(&raw mut flight.top as *mut V).offset(0isize),
                                    *(&raw mut flight.top as *mut V).offset(1isize),
                                    0.0f64,
                                    drawing,
                                );
                                if is(
                                    o,
                                    c"type".as_ptr().cast_mut(),
                                    c"landing".as_ptr().cast_mut(),
                                ) {
                                    {
                                        let mut side: i32 = 0;
                                        while side < 2 {
                                            snap_segment(
                                                s,
                                                *(&raw mut flight.bottom as *mut V)
                                                    .offset(side as isize),
                                                *(&raw mut flight.top as *mut V)
                                                    .offset(side as isize),
                                                0.0f64,
                                                drawing,
                                            );
                                            side += 1;
                                        }
                                    }
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(group, c"framingLines".as_ptr().cast_mut()) == 0
                                && (is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"reference-marker".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                if option(app.prefs, c"ends".as_ptr().cast_mut(), true) {
                                    snap_candidate(s, pt(o, c"a".as_ptr().cast_mut()), 1, false);
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(group, c"objects".as_ptr().cast_mut()) == 0
                                && !cabinet_type(o).is_null()
                            {
                                let mut outline0: Footprint = cabinet_outline(cabinet(p, o), false);
                                snap_ring(s, &raw mut outline0.pt as *mut V, outline0.n, drawing);
                                if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
                                    snap_to(s, xy(o), 1, false, SNAP_CENTER);
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                            if pts.is_null() {
                                pts = get(o, c"points".as_ptr().cast_mut());
                            }
                            let n: i32 = count(pts);
                            if n == 1 {
                                if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
                                    snap_to(s, xy(at(pts, 0)), 1, false, SNAP_CENTER);
                                }
                            } else if n > 1 {
                                {
                                    let mut j: i32 = 1;
                                    while j < n {
                                        snap_segment(
                                            s,
                                            xy(at(pts, j - 1)),
                                            xy(at(pts, j)),
                                            0.0f64,
                                            drawing,
                                        );
                                        j += 1;
                                    }
                                }
                                if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
                                    || strcmp(group, c"slabs".as_ptr().cast_mut()) == 0
                                    || strcmp(group, c"decks".as_ptr().cast_mut()) == 0
                                    || strcmp(group, c"countertops".as_ptr().cast_mut()) == 0
                                {
                                    snap_segment(
                                        s,
                                        xy(at(pts, n - 1)),
                                        xy(at(pts, 0)),
                                        0.0f64,
                                        drawing,
                                    );
                                }
                            } else if !get(o, c"a".as_ptr().cast_mut()).is_null()
                                && !get(o, c"b".as_ptr().cast_mut()).is_null()
                            {
                                snap_segment(
                                    s,
                                    pt(o, c"a".as_ptr().cast_mut()),
                                    pt(o, c"b".as_ptr().cast_mut()),
                                    0.0f64,
                                    drawing,
                                );
                            } else if !get(o, c"x".as_ptr().cast_mut()).is_null() || !wall.is_null()
                            {
                                let center: V = if !wall.is_null() {
                                    along(wall, num(o, c"offset".as_ptr().cast_mut()))
                                } else {
                                    xy(o)
                                };
                                let mut corners: [V; 4] = [zeroed::<V>(); 4];
                                if option(app.prefs, c"centers".as_ptr().cast_mut(), true) {
                                    snap_to(s, center, 1, false, SNAP_CENTER);
                                }
                                footprint(
                                    center,
                                    if !wall.is_null() {
                                        atan2(vec(wall).y, vec(wall).x)
                                    } else {
                                        num(o, c"rotation".as_ptr().cast_mut())
                                    },
                                    num(o, c"width".as_ptr().cast_mut()),
                                    if !wall.is_null() {
                                        num(wall, c"thickness".as_ptr().cast_mut())
                                    } else {
                                        num(o, c"depth".as_ptr().cast_mut())
                                    },
                                    &raw mut corners as *mut V,
                                );
                                snap_ring(s, &raw mut corners as *mut V, 4, drawing);
                            } else if !get(o, c"at".as_ptr().cast_mut()).is_null() {
                                snap_candidate(s, pt(o, c"at".as_ptr().cast_mut()), 1, false);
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

unsafe fn drawing_wall() -> bool {
    return app.tool >= EXTERIOR && app.tool <= FOUNDATION;
}

#[no_mangle]
pub unsafe extern "C" fn snap_position(
    p: V,
    drawing: bool,
    ctrl: bool,
    suspend: bool,
    shift: bool,
) -> V {
    app.snap_active = false;
    app.snap_kind = SNAP_END;
    let editing: bool = app.tool == SELECT_TOOL
        && (app.handle == 1 || app.handle == 2)
        && !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
        && !get(app.sel, c"a".as_ptr().cast_mut()).is_null();
    let wall: bool = (drawing_wall() as i32) != 0 || (editing as i32) != 0;
    if (ctrl as i32) != 0 && !wall {
        return p;
    }
    if !ctrl
        && !suspend
        && (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && (app.variant == ROOF_PLANE
            || app.variant == CEILING_PLANE
            || (app.tool == SELECT_TOOL
                && app.handle >= 100
                && !get(app.sel, c"outline".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"baseA".as_ptr().cast_mut()).is_null()))
    {
        let mut edge: V = zeroed::<V>();
        if plane_snap(p, app.variant == CEILING_PLANE, &raw mut edge) {
            app.snapped = edge;
            app.snap_active = option(app.prefs, c"showSnap".as_ptr().cast_mut(), true);
            return edge;
        }
    }
    let grid_on: bool =
        !ctrl && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0;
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
    let angled: bool = (drawing as i32) != 0
        && !ctrl
        && (option(app.prefs, c"angleSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && ((site_sketch() as i32) != 0
            || app.variant == CAD_STRETCH
            || (app.tool != ROOM
                && app.tool != RECT_TOOL
                && app.tool != PATIO
                && app.tool != DECK
                && app.tool != SITE_BOUNDARY
                && app.tool != CIRCLE_TOOL));
    let mut q: V = if (grid_on as i32) != 0 {
        mul(v(round(p.x / grid), round(p.y / grid)), grid)
    } else {
        p
    };
    if app.variant == DORMER
        || app.variant == FLOAT_DORMER
        || app.variant == SKY_LIGHT
        || app.variant == ROOF_HOLE
    {
        return q;
    }
    let d: V = sub(p, app.start);
    let mut axis: V = unit(d);
    if angled {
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
        axis = rotate(v(1.0f64, 0.0f64), round(atan2(d.y, d.x) / step) * step);
        let len: f64 = length(d);
        q = add(
            app.start,
            mul(
                axis,
                if (grid_on as i32) != 0 {
                    (round(len / grid) * grid)
                } else {
                    len
                },
            ),
        );
        if fabs(q.x - round(q.x)) < 1e-06f64 {
            q.x = round(q.x);
        }
        if fabs(q.y - round(q.y)) < 1e-06f64 {
            q.y = round(q.y);
        }
    }
    let mut s: Snap = Snap {
        input: p,
        best: q,
        dir: axis,
        radius: clamp(
            number(app.prefs, c"snapRadius".as_ptr().cast_mut(), 12.0f64),
            1.0f64,
            80.0f64,
        ) / fmax(0.002f64, tool_zoom()),
        priority: 4,
        ray: (wall as i32) != 0 && (angled as i32) != 0,
        objects: !ctrl
            && !suspend
            && (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0,
        intersections: option(app.prefs, c"intersections".as_ptr().cast_mut(), true),
        constrained: (angled as i32) != 0 && (dim_tool(app.variant) as i32) != 0,
        ..zeroed()
    };
    if app.variant >= CAM_PLACE && app.variant <= CAM_WALL {
        return q;
    }
    if !s.objects && !wall {
        return q;
    }
    if s.objects {
        {
            let mut i: i32 = 0;
            while i < count(app.cad_points) {
                {
                    let t: *mut Json = at(app.cad_points, i);
                    if here(t) {
                        snap_to(&raw mut s, xy(t), 0, false, SNAP_QUAD);
                    }
                }
                i += 1;
            }
        }
    }
    let thickness: f64 = if (editing as i32) != 0 {
        fmax(1.0f64, num(app.sel, c"thickness".as_ptr().cast_mut()))
    } else {
        (if (wall as i32) != 0 {
            fmax(1.0f64, drawing_width(app.tool, app.variant))
        } else {
            0.0f64
        })
    };
    let walls: *mut Json = if app.edit_mode == POSITION_PASTE {
        null_mut::<Json>()
    } else {
        get(plan(), c"walls".as_ptr().cast_mut())
    };
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || !object_visible(
                        plan(),
                        w,
                        group_layer(c"walls".as_ptr().cast_mut(), w),
                        false,
                    )
                    || (app.tool == SELECT_TOOL && (selected(w) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !wall
                    && ((cad_drawing() as i32) != 0
                        || (dim_tool(app.variant) as i32) != 0
                        || (note_body(app.variant) as i32) != 0
                        || app.variant == CAD_POINT)
                {
                    let u: V = mul(
                        perp(unit(vec(w))),
                        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                    );
                    {
                        let mut side: i32 = -1i32;
                        while side <= 1 {
                            {
                                let offset: V = mul(u, side as f64);
                                snap_segment(
                                    &raw mut s,
                                    add(pt(w, c"a".as_ptr().cast_mut()), offset),
                                    add(pt(w, c"b".as_ptr().cast_mut()), offset),
                                    0.0f64,
                                    drawing,
                                );
                            }
                            side += 2;
                        }
                    }
                }
                snap_segment(
                    &raw mut s,
                    pt(w, c"a".as_ptr().cast_mut()),
                    pt(w, c"b".as_ptr().cast_mut()),
                    if (wall as i32) != 0 {
                        fmax(thickness, num(w, c"thickness".as_ptr().cast_mut()))
                    } else {
                        0.0f64
                    },
                    drawing,
                );
            }
            i += 1;
        }
    }
    if (s.objects as i32) != 0 && floor_data() == site_floor(plan()) {
        let mut sets: [*mut i8; 8] = [
            c"propertyLines".as_ptr().cast_mut(),
            c"terrainWalls".as_ptr().cast_mut(),
            c"fences".as_ptr().cast_mut(),
            c"paved".as_ptr().cast_mut(),
            c"terrain.lines".as_ptr().cast_mut(),
            c"terrain.breaks".as_ptr().cast_mut(),
            c"terrain.modifiers".as_ptr().cast_mut(),
            c"terrain.points".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let list: *mut Json =
                        property(plan(), *(&raw mut sets as *mut *mut i8).offset(k as isize));
                    {
                        let mut i: i32 = 0;
                        'cycle5: while i < count(list) {
                            {
                                let o: *mut Json = at(list, i);
                                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                                if (app.tool == SELECT_TOOL && (selected(o) as i32) != 0)
                                    || !object_visible(
                                        plan(),
                                        o,
                                        if k >= 4 {
                                            c"terrain".as_ptr().cast_mut()
                                        } else {
                                            c"site".as_ptr().cast_mut()
                                        },
                                        false,
                                    )
                                {
                                    {
                                        i += 1;
                                        continue 'cycle5;
                                    }
                                }
                                {
                                    let mut j: i32 = 0;
                                    while j < count(pts) {
                                        snap_candidate(&raw mut s, xy(at(pts, j)), 0, false);
                                        j += 1;
                                    }
                                }
                                if !get(o, c"p".as_ptr().cast_mut()).is_null() {
                                    snap_candidate(
                                        &raw mut s,
                                        pt(o, c"p".as_ptr().cast_mut()),
                                        0,
                                        false,
                                    );
                                }
                            }
                            i += 1;
                        }
                    }
                }
                k += 1;
            }
        }
        let t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
        let per: *mut Json = (if !t.is_null()
            && (visible(plan(), c"terrain".as_ptr().cast_mut(), false) as i32) != 0
            && !(app.tool == SELECT_TOOL && (selected(t) as i32) != 0)
        {
            site_perimeter(t)
        } else {
            null_mut::<Json>()
        });
        {
            let mut j: i32 = 0;
            while j < count(per) {
                snap_candidate(&raw mut s, xy(at(per, j)), 0, false);
                j += 1;
            }
        }
    }
    if (s.objects as i32) != 0 && s.priority > 0 {
        snap_drawing(&raw mut s, drawing);
        snap_features(&raw mut s, drawing);
    }
    app.snap_kind = s.kind;
    app.snap_active =
        (s.priority < 4 && (option(app.prefs, c"showSnap".as_ptr().cast_mut(), true) as i32) != 0);
    app.snapped = s.best;
    return s.best;
}

unsafe fn snap(p: V, drawing: bool) -> V {
    return snap_position(p, drawing, keydown(17), keydown(83), keydown(16));
}

unsafe fn append_points(o: *mut Json, a: V, b: V, rect: bool, arc: bool) {
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    push(pts, point(a));
    if rect {
        push(pts, point(v(b.x, a.y)));
    } else if arc {
        push(
            pts,
            point(add(mul(add(a, b), 0.5f64), mul(perp(sub(b, a)), 0.25f64))),
        );
    }
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        push(pts, point(b));
    }
    if rect {
        push(pts, point(v(a.x, b.y)));
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn start_sketch(
    base: i32,
    cmd: i32,
    closed: bool,
    done: *mut c_void,
    options: *mut Json,
) {
    start_variant(base, cmd, options);
    app.sketch_closed = closed;
    app.sketch_done = done;
}

#[no_mangle]
pub unsafe extern "C" fn sketch_key(key: i32) -> bool {
    if app.sketch_done.is_null() || app.sketch.is_null() {
        return false;
    }
    if (run_key(key) as i32) != 0 || (site_key(key) as i32) != 0 {
        return true;
    }
    if key == 8 {
        remove_at(app.sketch, count(app.sketch) - 1);
        if count(app.sketch) != 0 {
            app.start = xy(at(app.sketch, count(app.sketch) - 1));
        } else {
            cancel_drag();
        }
        redraw();
        return true;
    }
    if key == 27 {
        cancel_drag();
        return true;
    }
    if key != 13 {
        return false;
    }
    if (count(app.sketch)
        < (if (app.sketch_closed as i32) != 0 {
            3
        } else {
            2
        }))
    {
        return true;
    }
    let pts: *mut Json = app.sketch;
    if (app.sketch_closed as i32) != 0 && !normalize_outline(pts) {
        notice(wide_ptr!(
            "Use a closed shape with no crossing edges. Press Backspace to remove a corner."
        ));
        return true;
    }
    app.sketch = null_mut::<Json>();
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    transmute::<*mut c_void, unsafe extern "C" fn(*mut Json)>(app.sketch_done)(pts);
    drop(pts);
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn sketch_point(p: V) {
    if app.sketch_done.is_null() {
        return;
    }
    if app.tool >= COLD && app.tool <= DUCT {
        run_point(p, keydown(16), keydown(17));
        return;
    }
    if app.sketch.is_null() {
        app.sketch = node(ARRAY);
    }
    let n: i32 = count(app.sketch);
    if (n >= 3
        && (app.sketch_closed as i32) != 0
        && dist(xy(at(app.sketch, 0)), p) * tool_zoom() <= 8.0f64)
    {
        sketch_key(13);
        return;
    }
    if n >= 1024 || (n != 0 && dist(xy(at(app.sketch, n - 1)), p) < 0.01f64) {
        return;
    }
    app.start = p;
    push(app.sketch, point(p));
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn finish_line(a: V, b: V) {
    if !app.sketch_done.is_null() {
        if !app.sketch.is_null() {
            sketch_point(b);
        } else if (app.sketch_closed as i32) != 0
            && fabs(b.x - a.x) > 0.01f64
            && fabs(b.y - a.y) > 0.01f64
            && dist(a, b) * tool_zoom() >= 4.0f64
        {
            app.sketch = node(ARRAY);
            push(app.sketch, point(a));
            push(app.sketch, point(v(b.x, a.y)));
            push(app.sketch, point(b));
            push(app.sketch, point(v(a.x, b.y)));
            sketch_key(13);
        } else {
            sketch_point(a);
            if !app.sketch_closed && dist(a, b) * tool_zoom() >= 4.0f64 {
                sketch_point(b);
                sketch_key(13);
            }
        }
        return;
    }
    let t: i32 = app.tool;
    if app.variant != 0 && (extra_draw(a, b) as i32) != 0 {
        return;
    }
    if (app.variant == 0 && t >= LINE_TOOL && t <= ARC_TOOL && (cad_draw(a, b) as i32) != 0) {
        return;
    }
    let p: *mut Json = plan();
    let mut o: *mut Json = null_mut::<Json>();
    let l: *mut i8 = level_id();
    let mut ok: bool = true;
    if t == SELECT_TOOL {
        let copying: bool = app.drag_copy;
        app.drag_copy = false;
        if dist(a, b) * tool_zoom() >= 2.0f64 {
            if app.sel.is_null() {
                select_region(a, b);
            } else if !copying && selection_count() == 1 && !solar_source(app.sel).is_null() {
                if solar_source(app.sel) == app.sel {
                    solar_move(app.sel, a, b, app.handle);
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying
                && selection_count() == 1
                && !get(app.sel, c"position".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"target".as_ptr().cast_mut()).is_null()
            {
                if camera_drag(app.sel, app.handle, a, b, app.drag_shift, false) {
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying && selection_count() == 1 && (movable_note(app.sel) as i32) != 0 {
                if move_note(app.sel, app.handle, a, b, app.drag_shift, false) {
                    changed(true);
                }
            } else if !copying && selection_count() == 1 && (cad_selected(app.sel) as i32) != 0 {
                if cad_drag_shape(app.sel, app.handle, a, b) {
                    changed(true);
                }
            } else if app.handle > GRIP_MOVE && app.handle < GRIP_END {
                if app.handle == GRIP_ROTATE && selection_count() > 1 {
                    let box_: Bounds = selection_bounds();
                    let pivot: V = mul(add(box_.lo, box_.hi), 0.5f64);
                    let angle: f64 = grip_angle(pivot, a, b, app.drag_ctrl, app.drag_shift);
                    if (box_.valid as i32) != 0 && fabs(angle) > 1e-08f64 {
                        changed(transform_selection(v(0.0f64, 0.0f64), angle, pivot, false));
                    }
                } else if app.handle == GRIP_ROTATE
                    && !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
                    && !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
                {
                    let angle: f64 = wall_grip_angle(app.sel, a, b, app.drag_ctrl, app.drag_shift);
                    let center: V = mul(
                        add(
                            pt(app.sel, c"a".as_ptr().cast_mut()),
                            pt(app.sel, c"b".as_ptr().cast_mut()),
                        ),
                        0.5f64,
                    );
                    if (fabs(angle) > 1e-08f64
                        && (transform_walls(
                            p,
                            &raw mut app.sel,
                            1,
                            Transform {
                                center: center,
                                angle: angle,
                                ..zeroed()
                            },
                            null_mut::<c_void>(),
                            null_mut::<c_void>(),
                        ) as i32)
                            != 0)
                    {
                        changed(true);
                    }
                } else if selection_count() == 1
                    && (drag_shape(app.sel, app.handle, b, app.drag_ctrl, app.drag_shift) as i32)
                        != 0
                {
                    changed(true);
                }
            } else if (copying as i32) != 0 && app.copy_mode != 0 {
                let mode: i32 = app.copy_mode;
                let placed: bool = apply_transform(sub(b, a), 0.0f64, 1);
                if (placed as i32) != 0 && mode == MULTIPLE_COPY {
                    app.copy_mode = mode;
                }
                snprintf(
                    &raw mut app.action as *mut i8,
                    size_of::<[i8; 128]>(),
                    c"%s".as_ptr().cast_mut(),
                    action_name(mode),
                );
                changed(placed);
            } else if selection_count() == 1
                && !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
                && !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"walls".as_ptr().cast_mut()), id(app.sel)) == app.sel
            {
                let x: V = pt(app.sel, c"a".as_ptr().cast_mut());
                let y: V = pt(app.sel, c"b".as_ptr().cast_mut());
                let moved: bool = ((if app.handle == 1 || app.handle == 2 {
                    (stretch_wall(
                        p,
                        app.sel,
                        if app.handle == 1 { b } else { x },
                        if app.handle == 2 { b } else { y },
                        true,
                        null_mut::<c_void>(),
                        null_mut::<c_void>(),
                    ) as i32)
                } else {
                    (transform_walls(
                        p,
                        &raw mut app.sel,
                        1,
                        Transform {
                            delta: sub(b, a),
                            ..zeroed()
                        },
                        null_mut::<c_void>(),
                        null_mut::<c_void>(),
                    ) as i32)
                }) != 0);
                if moved {
                    changed(true);
                }
            } else if selection_count() == 1
                && !get(app.sel, c"wallId".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"openings".as_ptr().cast_mut()), id(app.sel)) == app.sel
            {
                if move_opening(app.sel, b, false) {
                    changed(true);
                }
            } else if selection_count() == 1 && app.handle >= 100 && !run_info(app.sel).is_null() {
                if edit_run_handle(app.sel, app.handle, a, b, app.drag_ctrl) {
                    changed(true);
                }
            } else if selection_count() == 1
                && (is(
                    device_meta(app.sel),
                    c"mount".as_ptr().cast_mut(),
                    c"wall".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && !app.drag_ctrl
            {
                if drag_device(app.sel, b) {
                    changed(true);
                }
            } else if selection_count() == 1 && (kitchen_item(app.sel) as i32) != 0 {
                let moved: *mut Json = copy(app.sel);
                if drag_kitchen_item(moved, sub(b, a), app.drag_ctrl, app.drag_shift) {
                    setxy(app.sel, xy(moved));
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "There is not enough room here. Hold Ctrl to move freely."
                    ));
                }
                drop(moved);
            } else if selection_count() == 1
                && app.handle >= DIM_GRIP
                && app.handle <= DIM_ADD_GRIP
                && strcmp(entity_group(p, app.sel), c"dimensions".as_ptr().cast_mut()) == 0
            {
                if dim_drag(app.sel, app.handle, sub(b, a), b, false) {
                    changed(true);
                } else {
                    redraw();
                }
            } else {
                changed(
                    (if selection_count() > 1 {
                        (move_selection(sub(b, a), false) as i32)
                    } else {
                        (translate(
                            app.sel,
                            sub(b, a),
                            if app.handle == GRIP_MOVE {
                                0
                            } else {
                                app.handle
                            },
                            b,
                        ) as i32)
                    }) != 0,
                );
            }
        }
        return;
    }
    if t != STAIR && dist(a, b) < 1.0f64 {
        return;
    }
    if t == ROOM || t == PATIO || t == DECK || t == RECT_TOOL || t == SITE_BOUNDARY {
        if fabs(a.x - b.x) < 1.0f64 || fabs(a.y - b.y) < 1.0f64 {
            return;
        }
    }
    if t >= EXTERIOR && t <= ROOM {
        if t == ROOM {
            let mut q: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            {
                let mut i: i32 = 0;
                while i < 4 {
                    if draw_wall(
                        *(&raw mut q as *mut V).offset(i as isize),
                        *(&raw mut q as *mut V).offset(((i + 1) % 4) as isize),
                        EXTERIOR,
                        0,
                    )
                    .is_null()
                    {
                        ok = false;
                    }
                    i += 1;
                }
            }
        } else {
            ok = (draw_wall(a, b, t, app.variant) != (null_mut::<c_void>() as *mut Json));
        }
    } else if t == SITE_BOUNDARY {
        let pts: *mut Json = put(
            terrain_edit(),
            c"perimeter".as_ptr().cast_mut(),
            node(ARRAY),
        );
        push(pts, point(a));
        push(pts, point(v(b.x, a.y)));
        push(pts, point(b));
        push(pts, point(v(a.x, b.y)));
    } else if t == SITE_LINE || t == SITE_HILL || t == SITE_VALLEY {
        let line: bool = t == SITE_LINE;
        let draft: *mut Json = node(OBJECT);
        let mut f: Form = Form {
            title: if (line as i32) != 0 {
                wide_ptr!("Elevation Line")
            } else {
                (if t == SITE_HILL {
                    wide_ptr!("Hill")
                } else {
                    wide_ptr!("Valley")
                })
            },
            ..zeroed()
        };
        setnum(
            draft,
            c"value".as_ptr().cast_mut(),
            (if (line as i32) != 0 { 0 } else { 48 }) as f64,
        );
        field(
            &raw mut f,
            draft,
            c"value".as_ptr().cast_mut(),
            if (line as i32) != 0 {
                wide_ptr!("Elevation")
            } else {
                (if t == SITE_HILL {
                    wide_ptr!("Height")
                } else {
                    wide_ptr!("Depth")
                })
            },
            if (line as i32) != 0 {
                DISTANCE
            } else {
                POSITIVE
            },
        );
        if !ask(&raw mut f) {
            drop(draft);
            return;
        }
        let site: *mut Json = terrain_edit();
        o = create(
            site,
            if (line as i32) != 0 {
                c"lines".as_ptr().cast_mut()
            } else {
                c"modifiers".as_ptr().cast_mut()
            },
            null_mut::<i8>(),
        );
        if line {
            setnum(
                o,
                c"z".as_ptr().cast_mut(),
                num(draft, c"value".as_ptr().cast_mut()),
            );
            append_points(o, a, b, false, false);
        } else {
            setstr(
                o,
                c"kind".as_ptr().cast_mut(),
                if t == SITE_HILL {
                    c"hill".as_ptr().cast_mut()
                } else {
                    c"valley".as_ptr().cast_mut()
                },
            );
            setnum(
                o,
                c"height".as_ptr().cast_mut(),
                num(draft, c"value".as_ptr().cast_mut()),
            );
            setpt(o, c"c".as_ptr().cast_mut(), a);
            setnum(o, c"r".as_ptr().cast_mut(), dist(a, b));
        }
        drop(draft);
    } else if t == DIMENSION {
        let rows: *mut Json = drawn_dimensions(DIMENSION, a, b);
        {
            let mut j: i32 = 0;
            while j < count(rows) {
                merge_fields(create(p, c"dimensions".as_ptr().cast_mut(), l), at(rows, j));
                j += 1;
            }
        }
        drop(rows);
    } else if t == STAIR {
        let draft: *mut Json = stair_draft(
            a,
            b,
            (app.drag_ctrl as i32) != 0 || (keydown(17) as i32) != 0,
            app.press_alt,
        );
        if draft.is_null() {
            return;
        }
        merge_fields(create(p, c"stairs".as_ptr().cast_mut(), l), draft);
        drop(draft);
    } else if t == BEAM {
        if dist(a, b) < 6.0f64 {
            return;
        }
        o = create(p, c"beams".as_ptr().cast_mut(), l);
        beam_settings(o, a, b);
    } else if t >= COLD && t <= DUCT {
        let mut kinds: [*mut i8; 4] = [
            c"cold".as_ptr().cast_mut(),
            c"hot".as_ptr().cast_mut(),
            c"drain".as_ptr().cast_mut(),
            c"supply-duct".as_ptr().cast_mut(),
        ];
        let pts: *mut Json = node(ARRAY);
        push(pts, point(a));
        push(pts, point(b));
        o = new_run(
            p,
            l,
            *(&raw mut kinds as *mut *mut i8).offset((t - COLD) as isize),
            pts,
            false,
        );
        drop(pts);
    } else if t >= PATIO && t <= DECK {
        let area: bool = t == PATIO || t == DECK;
        o = create(
            p,
            if t == DECK {
                c"decks".as_ptr().cast_mut()
            } else {
                c"paved".as_ptr().cast_mut()
            },
            if t == DECK { l } else { null_mut::<i8>() },
        );
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            if t == PATIO {
                c"patio".as_ptr().cast_mut()
            } else {
                (if t == DECK {
                    c"deck".as_ptr().cast_mut()
                } else {
                    (if t == DRIVE {
                        c"driveway".as_ptr().cast_mut()
                    } else {
                        c"sidewalk".as_ptr().cast_mut()
                    })
                })
            },
        );
        if t != DECK {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                if (area as i32) != 0 {
                    c"area".as_ptr().cast_mut()
                } else {
                    c"line".as_ptr().cast_mut()
                },
            );
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                (if t == DRIVE { 144 } else { 48 }) as f64,
            );
            setnum(o, c"thickness".as_ptr().cast_mut(), 4.0f64);
            setstr(
                o,
                c"material".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
            );
        }
        append_points(o, a, b, area, false);
    } else if t == ARROW {
        o = create(p, c"annotations".as_ptr().cast_mut(), l);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut());
        setstr(o, c"head".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut());
        append_points(o, a, b, false, false);
    } else {
        return;
    }
    select_one(null_mut::<Json>());
    changed(ok);
}

#[no_mangle]
pub unsafe extern "C" fn place_at(pos: V) {
    if opening_tool() {
        if !place_candidate(opening_candidate(null_mut::<Json>(), pos, null_mut::<V>())) {
            notice(wide_ptr!(
                "Choose a clear section of an unlocked wall long enough for this opening."
            ));
        }
        return;
    }
    let p: *mut Json = plan();
    let mut o: *mut Json = null_mut::<Json>();
    let w: *mut Json = if app.tool == PLACE {
        null_mut::<Json>()
    } else {
        nearest_wall(
            pos,
            fmax(14.0f64 / fmax(0.05f64, tool_zoom()), 8.0f64),
            null_mut::<Json>(),
        )
    };
    let t: i32 = app.tool;
    let ok: bool = true;
    if t == SITE_POINT {
        let pts: *mut Json = get(
            get(p, c"terrain".as_ptr().cast_mut()),
            c"points".as_ptr().cast_mut(),
        );
        let mut nearby: *mut Json = null_mut::<Json>();
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                if dist(pt(at(pts, i), c"p".as_ptr().cast_mut()), pos) * tool_zoom() <= 8.0f64 {
                    nearby = at(pts, i);
                }
                i += 1;
            }
        }
        let draft: *mut Json = node(OBJECT);
        setnum(
            draft,
            c"z".as_ptr().cast_mut(),
            if !nearby.is_null() {
                num(nearby, c"z".as_ptr().cast_mut())
            } else {
                site_default_elevation(pos)
            },
        );
        let mut f: Form = Form {
            title: wide_ptr!("Elevation Point"),
            ..zeroed()
        };
        field(
            &raw mut f,
            draft,
            c"z".as_ptr().cast_mut(),
            wide_ptr!("Elevation"),
            DISTANCE,
        );
        if ask(&raw mut f) {
            let site: *mut Json = terrain_edit();
            if nearby.is_null() {
                nearby = create(site, c"points".as_ptr().cast_mut(), null_mut::<i8>());
                setpt(nearby, c"p".as_ptr().cast_mut(), pos);
            }
            setnum(
                nearby,
                c"z".as_ptr().cast_mut(),
                num(draft, c"z".as_ptr().cast_mut()),
            );
            site_last_elevation(num(draft, c"z".as_ptr().cast_mut()));
            changed(true);
        }
        drop(draft);
        return;
    }
    if t == BREAK_TOOL {
        if !w.is_null() && !item_locked(w) {
            changed(split_wall(p, w, pos));
        }
        return;
    }
    if t == PLACE && !app.item.is_null() {
        if electrical_place(pos) {
            return;
        }
        o = place_item(pos);
        if o.is_null() {
            return;
        }
    } else if t == PAINT_TOOL {
        paint_click(pos);
        return;
    } else if t == TEXT_TOOL {
        o = create(p, c"annotations".as_ptr().cast_mut(), level_id());
        setpt(o, c"at".as_ptr().cast_mut(), pos);
        setstr(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut());
        setstr(o, c"text".as_ptr().cast_mut(), c"Text".as_ptr().cast_mut());
        setnum(o, c"size".as_ptr().cast_mut(), 8.0f64);
        let mut f: Form = zeroed::<Form>();
        f.title = wide_ptr!("Text Specification");
        field(
            &raw mut f,
            o,
            c"text".as_ptr().cast_mut(),
            wide_ptr!("Text"),
            LABEL,
        );
        field(
            &raw mut f,
            o,
            c"size".as_ptr().cast_mut(),
            wide_ptr!("Text size"),
            POSITIVE,
        );
        if !ask(&raw mut f) {
            erase(p, o);
            return;
        }
    } else if t == WIRE {
        wire_click(pos, keydown(16));
        return;
    } else {
        return;
    }
    select_one(o);
    changed(ok);
}

#[no_mangle]
pub unsafe extern "C" fn cancel_drag() {
    clear_paint_hover();
    app.press_button = 0u32;
    app.chorded = false;
    app.chain_press = {
        let value = {
            let value = false;
            app.chain_placed = value;
            value
        };
        app.chain_next = value;
        value
    };
    app.suppress_double = {
        let value = {
            let value = false;
            app.double_wall = value;
            value
        };
        app.deselected = value;
        value
    };
    app.model_hover = false;
    app.region_drag.wall = null_mut::<Json>();
    app.alternate_camera = false;
    if solar_drag(app.drag_nav) {
        drop(app.render_preview);
        app.render_preview = null_mut::<Json>();
        app.drag_nav = 0;
    }
    if dim_tool(app.variant) {
        unset(app.tool_options, c"a".as_ptr().cast_mut());
        unset(app.tool_options, c"b".as_ptr().cast_mut());
        unset(app.tool_options, c"c".as_ptr().cast_mut());
        unset(app.tool_options, c"cursor".as_ptr().cast_mut());
        unset(app.tool_options, c"press".as_ptr().cast_mut());
        unset(app.tool_options, c"start".as_ptr().cast_mut());
    }
    if (note_sketch() as i32) != 0 || (note_body(app.variant) as i32) != 0 {
        unset(app.tool_options, c"attach".as_ptr().cast_mut());
        unset(app.tool_options, c"press".as_ptr().cast_mut());
        unset(app.tool_options, c"from".as_ptr().cast_mut());
        unset(app.tool_options, c"room".as_ptr().cast_mut());
        unset(app.tool_options, c"group".as_ptr().cast_mut());
        unset(app.tool_options, c"target".as_ptr().cast_mut());
        unset(app.tool_options, c"a".as_ptr().cast_mut());
        unset(app.tool_options, c"second".as_ptr().cast_mut());
    }
    drop(app.arc_track);
    app.arc_track = null_mut::<Json>();
    if app.variant == CAD_STRETCH {
        unset(app.tool_options, c"a".as_ptr().cast_mut());
        unset(app.tool_options, c"b".as_ptr().cast_mut());
    }
    if app.variant == ARC_TOOL {
        unset(app.tool_options, c"clicks".as_ptr().cast_mut());
    }
    app.bending = false;
    app.paste.placed = {
        let value = false;
        app.resume_tool = value;
        value
    };
    app.marquee = {
        let value = {
            let value = {
                let value = 0;
                app.copy_mode = value;
                value
            };
            app.edit_step = value;
            value
        };
        app.edit_mode = value;
        value
    };
    app.drag_copy = {
        let value = {
            let value = false;
            app.drag_shift = value;
            value
        };
        app.drag_ctrl = value;
        value
    };
    app.snap_active = false;
    drop(app.sketch);
    app.sketch = null_mut::<Json>();
    drop(app.draft_path);
    app.draft_path = null_mut::<Json>();
    app.walk_click_valid = false;
    app.drag = 0;
    app.chain = false;
    reset_wiring();
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    app.handle = 0;
    if GetCapture() == app.canvas || GetCapture() == app.gl {
        ReleaseCapture();
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn pointer_motion(raw: V, keys: u64) {
    if app.view == PLAN_VIEW && (note_body(app.variant) as i32) != 0 && app.edit_mode == 0 {
        note_motion(raw, keys);
        return;
    }
    if app.view == PLAN_VIEW && (dim_tool(app.variant) as i32) != 0 && app.edit_mode == 0 {
        app.end = dim_motion(raw, keys);
        return;
    }
    if app.edit_mode == ZOOM_REGION
        || (((opening_tool() as i32) != 0 || app.variant == WALL_REGION) && app.edit_mode == 0)
    {
        app.snap_active = false;
        app.end = raw;
        return;
    }
    app.drag_ctrl = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    app.drag_shift = (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0;
    let drawing_path: bool = app.tool == WALK_PATH && app.edit_mode == 0;
    if ((drawing_path as i32) != 0
        || (app.tool == SELECT_TOOL
            && app.handle >= 100
            && app.handle < DIM_GRIP
            && !get(app.sel, c"points".as_ptr().cast_mut()).is_null()
            && !get(app.sel, c"speed".as_ptr().cast_mut()).is_null()
            && selection_count() == 1))
    {
        let points: *mut Json = get(
            if (drawing_path as i32) != 0 {
                app.draft_path
            } else {
                app.sel
            },
            c"points".as_ptr().cast_mut(),
        );
        let index: i32 = (app.handle - 100) / 2;
        let anchor: *mut Json = (if (drawing_path as i32) != 0 {
            at(points, count(points) - 1)
        } else {
            (if (app.handle % 2) != 0 {
                null_mut::<Json>()
            } else {
                at(points, if index != 0 { (index - 1) } else { 1 })
            })
        });
        let keep: V = app.start;
        if !anchor.is_null() {
            app.start = xy(anchor);
        }
        app.end = snap_position(
            raw,
            !anchor.is_null() && !app.drag_shift,
            app.drag_ctrl,
            (drawing_path as i32) != 0 || (keydown(83) as i32) != 0,
            false,
        );
        app.start = keep;
        return;
    }
    if app.variant >= CAM_PLACE && app.variant <= CAM_WALL && app.edit_mode == 0 {
        app.end = snap_position(
            raw,
            !app.drag_shift && app.drag == 1,
            app.drag_ctrl,
            true,
            false,
        );
        return;
    }
    if app.tool == SELECT_TOOL
        && selection_count() == 1
        && !get(app.sel, c"position".as_ptr().cast_mut()).is_null()
        && !get(app.sel, c"target".as_ptr().cast_mut()).is_null()
        && app.drag != 0
        && app.marquee == 0
    {
        app.snap_active = false;
        if app.handle == 1 || app.handle == 2 {
            let s: *mut Json = get(app.sel, c"section".as_ptr().cast_mut());
            let keep: V = app.start;
            app.start = if !s.is_null() {
                pt(
                    s,
                    if app.handle == 1 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                )
            } else {
                camera_xz(
                    app.sel,
                    if app.handle == 1 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    },
                )
            };
            app.end = snap_position(
                raw,
                !app.drag_shift,
                app.drag_ctrl,
                (s != (null_mut::<c_void>() as *mut Json) || (keydown(83) as i32) != 0),
                false,
            );
            app.start = keep;
        } else if app.handle == GRIP_ROTATE {
            app.end = raw;
        } else {
            app.end = add(
                app.start,
                snap_position(sub(raw, app.start), false, app.drag_ctrl, true, false),
            );
        }
        return;
    }
    let wall: bool = app.tool == SELECT_TOOL
        && selection_count() == 1
        && !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
        && !get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(app.sel)) == app.sel;
    if app.tool == SELECT_TOOL
        && (app.handle == GRIP_NOTE_TIP || app.handle >= LEADER_GRIP || app.handle == DIM_ADD_GRIP)
    {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown(83), app.drag_shift);
    } else if (wall as i32) != 0 && (app.handle == 1 || app.handle == 2) {
        let original: V = app.start;
        app.start = pt(
            app.sel,
            if app.handle == 1 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
        );
        let target: V = snap_position(raw, true, app.drag_ctrl, keydown(83), app.drag_shift);
        app.start = original;
        app.end = wall_joint_target(app.sel, (app.handle == 2) as i32, target, app.drag_ctrl);
        if app.snap_active {
            app.snapped = app.end;
        }
    } else if (wall as i32) != 0
        && (app.handle == 0 || app.handle == GRIP_MOVE)
        && app.marquee == 0
        && !app.drag_copy
    {
        app.snap_active = false;
        app.end = add(
            app.start,
            wall_move_delta(
                app.sel,
                sub(raw, app.start),
                app.drag_ctrl,
                keydown(18),
                app.drag_shift,
            ),
        );
    } else if app.tool == SELECT_TOOL
        && app.handle == GRIP_EDGE
        && (is(
            app.sel,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (cad_selected(app.sel) as i32) != 0
    {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown(83), false);
    } else if app.tool == SELECT_TOOL && app.handle == GRIP_SITE_REFERENCE {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown(83), false);
    } else if app.tool == SELECT_TOOL
        && (app.handle == 0
            || app.handle >= DIM_LABEL_GRIP
            || (app.handle >= 100 && !run_info(app.sel).is_null())
            || (app.handle >= GRIP_MOVE && app.handle < GRIP_END))
    {
        app.end = raw;
        app.snap_active = false;
        if (app.handle == GRIP_MOVE || app.handle == 0)
            && app.marquee == 0
            && !app.sel.is_null()
            && (selection_count() > 1 || (app.drag_copy as i32) != 0)
            && !app.drag_ctrl
            && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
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
            let delta: V = sub(raw, app.start);
            app.end = add(
                app.start,
                mul(v(round(delta.x / grid), round(delta.y / grid)), grid),
            );
        }
    } else {
        app.end = snap_position(
            raw,
            app.tool != SELECT_TOOL && !(app.tool == STAIR && app.stair_kind == 7),
            app.drag_ctrl,
            keydown(83),
            app.drag_shift,
        );
    }
    if app.variant == GABLE_LINE {
        app.end = gable_target(app.start, app.end, app.drag_ctrl);
        if app.snap_active {
            app.snapped = app.end;
        }
    }
}

unsafe fn context_click() {
    let mut hit: *mut Json = pick_frame_member(app.mouse, pick(app.mouse));
    if hit.is_null() {
        hit = room_at_point(app.mouse);
    }
    let already_selected: bool = !hit.is_null() && (selected(hit) as i32) != 0;
    if !hit.is_null() {
        app.have_click = true;
        app.last_click = app.mouse;
        if !already_selected {
            select_one(hit);
            if !get(hit, c"curve".as_ptr().cast_mut()).is_null() {
                select_curve(hit);
            }
            app.context_selection = true;
        }
    }
    update_ui();
    redraw();
    if (is(
        app.prefs,
        c"contextMenus".as_ptr().cast_mut(),
        c"off".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (!hit.is_null()
            && !already_selected
            && (is(
                app.prefs,
                c"contextMenus".as_ptr().cast_mut(),
                c"twice".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        update_ui();
        return;
    }
    let menu: *mut c_void = CreatePopupMenu();
    if !hit.is_null() && !app.sel.is_null() {
        edit_context(menu);
        AppendMenuW(menu, 2048u32, 0u64, null_mut::<u16>());
        AppendMenuW(
            menu,
            (0 | (if (can_copy_items(COPY_ITEM) as i32) != 0 {
                0
            } else {
                1
            })) as u32,
            COPY_ITEM as u64,
            wide_ptr!("Copy"),
        );
        AppendMenuW(
            menu,
            (0 | (if (can_rotate_items() as i32) != 0 {
                0
            } else {
                1
            })) as u32,
            ROTATE_ITEM as u64,
            wide_ptr!("Rotate 90°"),
        );
        if is(
            app.sel,
            c"kind".as_ptr().cast_mut(),
            c"text".as_ptr().cast_mut(),
        ) {
            AppendMenuW(menu, 0u32, NOTE_ADD_LEADER as u64, wide_ptr!("Add Leader"));
        }
    } else {
        AppendMenuW(menu, 0u32, FIT as u64, wide_ptr!("Fill Window\tF6"));
        AppendMenuW(
            menu,
            0u32,
            FIT_BUILDING as u64,
            wide_ptr!("Fill Window Building Only"),
        );
        AppendMenuW(
            menu,
            (0 | (if app.zoom_count != 0 { 0 } else { 1 })) as u32,
            ZOOM_BACK as u64,
            wide_ptr!("Undo Zoom"),
        );
    }
    if room_at(&raw mut app.faces, app.mouse) >= 0 {
        AppendMenuW(
            menu,
            0u32,
            DIM_AUTO_ROOM as u64,
            wide_ptr!("Auto Room Dimensions"),
        );
        let rooms: *mut c_void = CreatePopupMenu();
        let types: *mut Json = room_types();
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(types) {
                {
                    if i >= WALL_TYPES - ROOM_TYPES {
                        break 'cycle1;
                    }
                    let mut label: [u16; 128] = [0; 128];
                    wide(
                        &raw mut label as *mut u16,
                        128,
                        text(at(types, i), c"label".as_ptr().cast_mut()),
                    );
                    AppendMenuW(
                        rooms,
                        0u32,
                        (ROOM_TYPES + i) as u64,
                        &raw mut label as *mut u16,
                    );
                }
                i += 1;
            }
        }
        drop(types);
        AppendMenuW(menu, 16u32, rooms as u64, wide_ptr!("Room Type"));
    }
    let mut p: tagPOINT = zeroed::<tagPOINT>();
    GetCursorPos(&raw mut p);
    native_popup(menu, 2u32, p.x, p.y, app.main);
    DestroyMenu(menu);
    return;
}

/* A right press stays undecided until it moves past the tool's drag threshold.
Losing it must leave any drawing that preceded the press alone. */

#[no_mangle]
pub unsafe extern "C" fn abort_pointer() {
    app.chorded = false;
    if app.drag == 0 {
        return;
    }
    if app.drag == 4 || app.drag == 2 {
        app.drag = 0;
        if GetCapture() == app.canvas || GetCapture() == app.gl {
            ReleaseCapture();
        }
    } else {
        cancel_drag();
    }
    update_ui();
    redraw();
}

unsafe fn chord_cancel() {
    let keep: bool = (app.drag == 1 && ((app.press_moved as i32) != 0 || app.press_button == 2u32))
        || app.edit_mode != 0
        || app.copy_mode != 0
        || (app.bending as i32) != 0;
    cancel_drag();
    if !keep {
        select_one(null_mut::<Json>());
    }
    app.chorded = true;
    update_ui();
    redraw();
}

/* Use the same live drawing state on mouse moves and on modifier changes.
A click-to-click tool can have a draft even when no button is down. */

unsafe fn tool_hover(pixel: V, keys: u64) {
    let t: i32 = app.tool;
    if app.edit_mode == POSITION_PASTE && app.drag == 0 {
        hover_paste(
            app.mouse,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
    } else if t == PAINT_TOOL && app.drag == 0 {
        app.snap_active = false;
        paint_motion(app.mouse, pixel);
    } else if ((note_sketch() as i32) != 0
        || (note_body(app.variant) as i32) != 0
        || app.variant == NOTE_POINT
        || app.variant == NOTE_MARK
        || app.variant == NOTE_LIST)
        && (app.drag == 0 || app.drag == DRAG_NOTE)
        && app.edit_mode == 0
        && app.view == PLAN_VIEW
    {
        note_motion(app.mouse, keys);
    } else if (dim_tool(app.variant) as i32) != 0
        && app.drag == 0
        && app.edit_mode == 0
        && app.view == PLAN_VIEW
    {
        app.end = dim_motion(app.mouse, keys);
    } else if (cad_picking() as i32) != 0 && app.drag == 0 {
        cad_edit_motion(app.mouse, keys);
    } else if (t == WALK_PATH || app.variant == WALL_REGION) && app.drag == 0 && app.edit_mode == 0
    {
        pointer_motion(app.mouse, keys);
    } else if (cad_drawing() as i32) != 0 && (app.drag == 0 || app.drag == DRAG_CAD) {
        cad_hover(app.mouse, keys);
    } else if (run_drawing() as i32) != 0 && (app.drag == 0 || app.drag == DRAG_RUN) {
        run_motion(app.mouse, keys);
    } else if (site_sketch() as i32) != 0 && (app.drag == 0 || app.drag == DRAG_SITE) {
        site_motion(app.mouse, keys);
    } else if app.drag == 0 && !app.chain {
        app.snap_active = false;
        if t != SELECT_TOOL
            && !opening_tool()
            && app.view == PLAN_VIEW
            && (option(app.prefs, c"showSnap".as_ptr().cast_mut(), true) as i32) != 0
        {
            snap(app.mouse, false);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pointer_modifiers() {
    if app.view != PLAN_VIEW
        || (app.chorded as i32) != 0
        || app.drag == 2
        || app.drag == 3
        || app.drag == 4
    {
        return;
    }
    if app.drag == 1 || (app.chain as i32) != 0 {
        pointer_motion(app.mouse, 0u64);
    } else if app.drag == 0
        && app.edit_mode != POSITION_PASTE
        && (app.tool == SELECT_TOOL || (opening_tool() as i32) != 0)
    {
        return;
    }
    tool_hover(app.last, 0u64);
    status();
    redraw();
}

unsafe fn wall_gesture() -> bool {
    return (drawing_wall() as i32) != 0
        && app.variant != WALL_REGION
        && app.variant != WALL_HATCH
        && !app.bending
        && app.sketch_done.is_null();
}

unsafe fn chain_tool() -> bool {
    return ((wall_gesture() as i32) != 0
        && !(app.variant >= CURVE_EXT && app.variant <= CURVE_PONY));
}

unsafe fn end_selection() -> bool {
    if app.sel.is_null() || app.tool == SELECT_TOOL || (app.chain as i32) != 0 {
        return false;
    }
    let wall: bool = wall_gesture();
    if !wall && !app.context_selection {
        return false;
    }
    let hit: *mut Json = pick_plan(app.mouse, wall, true);
    if !hit.is_null() && (wall as i32) != 0 {
        return false;
    }
    select_one(null_mut::<Json>());
    update_ui();
    redraw();
    app.deselected = hit.is_null();
    return hit.is_null();
}

unsafe fn start_wall_press(right: bool) {
    app.chain_press = app.chain;
    app.chain_next = (chain_tool() as i32) != 0
        && ((app.chain as i32) != 0
            || (app.press_alt as i32) != 0
            || (right as i32) != 0
            || app.variant == DRAW_RAILING);
    let raw: V = world(app.press_pixel);
    if !app.chain {
        app.chain_placed = false;
        app.start = snap_position(
            raw,
            false,
            (app.press_keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (app.press_keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        );
        app.chain_start = app.start;
        app.end = app.start;
    } else {
        pointer_motion(raw, app.press_keys);
    }
}

unsafe fn minimum_wall_length(width: f64) -> f64 {
    return fmax(
        fmax(width / 2.0f64, 1.0f64),
        4.0f64 / fmax(tool_zoom(), 0.01f64),
    );
}

unsafe fn chain_end(mut end: V, exact: bool) {
    let continuous: bool = (app.chain as i32) != 0 || (app.chain_next as i32) != 0;
    let mut a: V = app.start;
    let rooms: i32 = app.faces.n;
    let width: f64 = drawing_width(app.tool, app.variant);
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    if !app.chain_placed {
        a = trim_wall_end(end, a, width);
    }
    end = trim_wall_end(a, end, width);
    if (dist(a, end)
        < (if (exact as i32) != 0 {
            1.0f64
        } else {
            minimum_wall_length(width)
        }))
    {
        app.chain = continuous;
        app.end = app.start;
        if exact {
            notice(wide_ptr!("Wall lengths must be at least one inch."));
        }
        return;
    }
    if !app.chain_placed {
        app.chain_start = a;
    }
    if !wall_covered(a, end, drawing_kind(app.tool, app.variant) == DIVIDER) {
        select_one(null_mut::<Json>());
        finish_line(a, end);
        if chain_tool() {
            select_one(null_mut::<Json>());
        }
    } else if !app.status.is_null() {
        SetWindowTextW(
            app.status,
            wide_ptr!("Another wall already covers that length."),
        );
    }
    let loop_: bool = dist(app.chain_start, end) < 0.5f64;
    let closed: bool = (if app.variant == DRAW_RAILING {
        (loop_ as i32)
    } else {
        ((((loop_ as i32) != 0 || app.faces.n > rooms)
            && (option(app.prefs, c"stopWhenConnected".as_ptr().cast_mut(), true) as i32) != 0)
            as i32)
    }) != 0;
    app.chain = (continuous as i32) != 0 && !closed;
    app.chain_placed = app.chain;
    app.start = {
        let value = end;
        app.end = value;
        value
    };
    update_ui();
    redraw();
}

unsafe fn wall_release(pixel: V, keys: u64, right: bool) {
    let dragged: bool = dist(app.press_pixel, pixel) > (ui_px(6) as f64);
    let dbl: bool = app.double_wall;
    app.double_wall = false;
    if (app.chain_press as i32) != 0 || (app.chain as i32) != 0 {
        app.suppress_double = true;
        pointer_motion(app.mouse, keys);
        if !dragged && dist(app.start, app.end) < 0.01f64 {
            app.chain = false;
            app.chain_placed = false;
            (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        } else {
            chain_end(app.end, false);
        }
    } else if dragged {
        if chain_tool() {
            chain_end(app.end, false);
        } else if dist(app.start, app.end)
            >= minimum_wall_length(drawing_width(app.tool, app.variant))
        {
            select_one(null_mut::<Json>());
            finish_line(app.start, app.end);
        }
    } else if !right && (app.chain_next as i32) != 0 {
        app.chain = true;
        app.end = app.start;
        select_one(null_mut::<Json>());
    } else if !right {
        let w: *mut Json = pick_plan(app.mouse, true, true);
        app.have_click = true;
        app.last_click = app.mouse;
        if (dbl as i32) != 0 && !w.is_null() {
            select_one(w);
            properties(SPEC);
        } else if (keys & 8u64) != 0 {
            if !w.is_null() {
                toggle_selection(w);
            }
        } else if (keys & 4u64) != 0 {
            if !w.is_null() && !selected(w) {
                toggle_selection(w);
            }
        } else {
            select_one(w);
            if !get(w, c"curve".as_ptr().cast_mut()).is_null() {
                select_curve(w);
            }
        }
    }
    app.chain_press = {
        let value = false;
        app.chain_next = value;
        value
    };
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn screen_angle(a: V, b: V) -> f64 {
    let degrees: f64 = (atan2(a.y - b.y, b.x - a.x) * 180.0f64) / 3.141592653589793f64;
    return fmod(
        round((degrees + 360.0f64) * 1000.0f64) / 1000.0f64,
        360.0f64,
    );
}

unsafe fn release_wall_press() {
    app.drag = 0;
    app.chain_press = false;
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    if GetCapture() == app.canvas {
        ReleaseCapture();
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LocationEdit {
    pub ui: *mut Inspector,
    pub values: *mut Json,
    pub start: V,
    pub end: V,
    pub cmd: i32,
    pub mode: i32,
}
unsafe fn coordinate_mode(mode: *mut i8) -> i32 {
    return if strcmp(mode, c"absolute".as_ptr().cast_mut()) == 0 {
        1
    } else {
        (if strcmp(mode, c"relative".as_ptr().cast_mut()) == 0 {
            2
        } else {
            0
        })
    };
}

unsafe fn location_values(e: *mut LocationEdit, h: *mut c_void, edits: *mut Json) {
    let mut keys: [*mut i8; 6] = [
        c"distance".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
        c"x".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
        c"dx".as_ptr().cast_mut(),
        c"dy".as_ptr().cast_mut(),
    ];
    let mode: *mut i8 = text(edits, c"mode".as_ptr().cast_mut());
    let was: i32 = (*e).mode;
    let current: i32 = if (*mode as i32) != 0 {
        coordinate_mode(mode)
    } else {
        was
    };
    let start: V = v(
        number(edits, c"sx".as_ptr().cast_mut(), (*e).start.x),
        number(edits, c"sy".as_ptr().cast_mut(), (*e).start.y),
    );
    let mut pair: [f64; 2] = [0.0; 2];
    let mut changed0: bool = dist(start, (*e).start) > 1e-09f64;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let key: *mut i8 = *(&raw mut keys as *mut *mut i8).offset((2 * was + k) as isize);
                let prev: f64 = num((*e).values, key);
                (*(&raw mut pair as *mut f64).offset(k as isize)) = number(edits, key, prev);
                {
                    let place = &raw mut changed0;
                    *place = ((*place as i32)
                        | ((fabs((*(&raw mut pair as *mut f64).offset(k as isize)) - prev)
                            > 1e-10f64) as i32))
                        != 0;
                    *place
                };
            }
            k += 1;
        }
    }
    if changed0 {
        let mut q: V = v(
            *(&raw mut pair as *mut f64).offset(0isize),
            *(&raw mut pair as *mut f64).offset(1isize),
        );
        if was == 0 {
            q = add(
                start,
                rotate(
                    v(*(&raw mut pair as *mut f64).offset(0isize), 0.0f64),
                    ((-(*(&raw mut pair as *mut f64).offset(1isize))) * 3.141592653589793f64)
                        / 180.0f64,
                ),
            );
        }
        if was == 2 {
            q = add(start, q);
        }
        (*e).start = start;
        (*e).end = q;
    }
    let delta: V = sub((*e).end, start);
    let mut next: [f64; 6] = [
        length(delta),
        screen_angle(start, (*e).end),
        (*e).end.x,
        (*e).end.y,
        delta.x,
        delta.y,
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut keys as *mut *mut i8).offset(k as isize);
                let active: bool = k / 2 == current;
                let value: f64 = if !h.is_null() && k / 2 == was {
                    (*(&raw mut pair as *mut f64).offset((k % 2) as isize))
                } else {
                    (*(&raw mut next as *mut f64).offset(k as isize))
                };
                let update: bool = fabs(num((*e).values, key) - value) > 1e-09f64;
                setnum((*e).values, key, value);
                unset(edits, key);
                if !h.is_null() {
                    enable_inspector_field(h, key, active);
                    if (if k / 2 != was {
                        (update as i32)
                    } else {
                        ((was != current) as i32)
                    }) != 0
                    {
                        refresh_inspector_field(h, key);
                    }
                }
            }
            k += 1;
        }
    }
    (*e).mode = current;
    if !h.is_null() {
        (*(*e).ui).validation_error = null_mut::<u16>();
        if fabs((*e).end.x) > 10000000.0f64 || fabs((*e).end.y) > 10000000.0f64 {
            (*(*e).ui).validation_error =
                wide_ptr!("The end point is outside the supported drawing area.");
        } else if (*e).cmd == CAD_INPUT_LINE && length(delta) < 0.1f64 - 1e-08f64 {
            (*(*e).ui).validation_error = wide_ptr!("Enter a line at least 0.1 inch long.");
        }
    }
}

unsafe extern "C" fn location_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    location_values(context as *mut LocationEdit, h, edits);
}

#[no_mangle]
pub unsafe extern "C" fn enter_location(cmd: i32, a: *mut V, b: *mut V) -> bool {
    let line: bool = cmd == CAD_INPUT_LINE;
    let point0: bool = cmd == CAD_INPUT_POINT;
    let page: *mut u16 = if (line as i32) != 0 {
        wide_ptr!("Line")
    } else {
        (if (point0 as i32) != 0 {
            wide_ptr!("Coordinate")
        } else {
            wide_ptr!("Location")
        })
    };
    let mode: i32 = if (line as i32) != 0 {
        0
    } else {
        (if (point0 as i32) != 0 {
            1
        } else {
            coordinate_mode(text(
                app.prefs,
                c"walls.enterCoordinates".as_ptr().cast_mut(),
            ))
        })
    };
    let mut modes: [*mut i8; 3] = [
        c"polar".as_ptr().cast_mut(),
        c"absolute".as_ptr().cast_mut(),
        c"relative".as_ptr().cast_mut(),
    ];
    let o: *mut Json = node(OBJECT);
    setstr(
        o,
        c"mode".as_ptr().cast_mut(),
        *(&raw mut modes as *mut *mut i8).offset(mode as isize),
    );
    let mut e: LocationEdit = LocationEdit {
        values: o,
        start: *a,
        end: *b,
        cmd: cmd,
        mode: mode,
        ..zeroed()
    };
    location_values(&raw mut e, null_mut::<c_void>(), null_mut::<Json>());
    let mut x: [i8; 64] = [0; 64];
    let mut y: [i8; 64] = [0; 64];
    plan_length(&raw mut x as *mut i8, (*a).x, plan());
    plan_length(&raw mut y as *mut i8, (*a).y, plan());
    let mut f: [Setting; 9] = [
        Setting {
            page: page,
            path: c"mode".as_ptr().cast_mut(),
            label: wide_ptr!("Use"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"polar=Distance and angle|absolute=Absolute position|relative=From start"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"distance".as_ptr().cast_mut(),
            label: wide_ptr!("Distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle from east"),
            type_: ANGLE_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Absolute X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Absolute Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"dx".as_ptr().cast_mut(),
            label: wide_ptr!("X from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Y from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"sx".as_ptr().cast_mut(),
            label: if (point0 as i32) != 0 {
                wide_ptr!("Current X")
            } else {
                wide_ptr!("Start X")
            },
            type_: if (line as i32) != 0 {
                DISTANCE
            } else {
                READ_FIELD
            },
            initial: (*a).x,
            min: -10000000.0f64,
            max: 10000000.0f64,
            options: (if (line as i32) != 0 {
                null_mut::<i8>()
            } else {
                (&raw mut x as *mut i8)
            }),
            ..zeroed()
        },
        Setting {
            page: page,
            path: c"sy".as_ptr().cast_mut(),
            label: if (point0 as i32) != 0 {
                wide_ptr!("Current Y")
            } else {
                wide_ptr!("Start Y")
            },
            type_: if (line as i32) != 0 {
                DISTANCE
            } else {
                READ_FIELD
            },
            initial: (*a).y,
            min: -10000000.0f64,
            max: 10000000.0f64,
            options: (if (line as i32) != 0 {
                null_mut::<i8>()
            } else {
                (&raw mut y as *mut i8)
            }),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (line as i32) != 0 {
            wide_ptr!("New CAD Line")
        } else {
            (if (point0 as i32) != 0 {
                wide_ptr!("New CAD Point")
            } else {
                wide_ptr!("Enter Coordinates")
            })
        },
        target: o,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        context: &raw mut e as *mut c_void,
        on_edit: location_changed as *mut c_void,
        ..zeroed()
    };
    e.ui = &raw mut ui;
    let ok: bool = inspect_settings(&raw mut ui);
    if !line && !point0 {
        setstr(
            app.prefs,
            c"walls.enterCoordinates".as_ptr().cast_mut(),
            *(&raw mut modes as *mut *mut i8).offset(e.mode as isize),
        );
    }
    if ok {
        (*a) = e.start;
        (*b) = if e.mode == 0 {
            v(
                floor(e.end.x * 1000.0f64 + 0.5f64) / 1000.0f64,
                floor(e.end.y * 1000.0f64 + 0.5f64) / 1000.0f64,
            )
        } else {
            e.end
        };
    }
    drop(o);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn wall_coordinates() -> bool {
    if !chain_tool() || (app.drag != 1 && !app.chain) {
        return false;
    }
    let mut start: V = app.start;
    let mut b: V = app.end;
    if dist(start, b) < 0.5f64 {
        b = add(start, v(120.0f64, 0.0f64));
    }
    release_wall_press();
    if (enter_location(0, &raw mut start, &raw mut b) as i32) != 0 && dist(start, b) > 1e-06f64 {
        chain_end(b, true);
    }
    app.chain_next = false;
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn typed_length() {
    let mut len: f64 = 0.0;
    if (!read_field_number(
        &raw mut app.typed as *mut i8,
        DISTANCE,
        units(plan()),
        &raw mut len,
    ) || len <= 0.0f64)
    {
        (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        notice(wide_ptr!("Enter a positive length, such as 12'6 or 3.2m."));
        return;
    }
    let dir: V = if dist(app.end, app.start) > 0.001f64 {
        unit(sub(app.end, app.start))
    } else {
        v(1.0f64, 0.0f64)
    };
    let end: V = add(app.start, mul(dir, len));
    if chain_tool() {
        release_wall_press();
        chain_end(end, true);
        app.chain_next = false;
    } else {
        cancel_drag();
        finish_line(app.start, end);
    }
}

#[no_mangle]
pub unsafe extern "C" fn process_pointer(mut msg: u32, keys: u64, pos: i64) {
    let h: *mut c_void = if app.view == PLAN_VIEW {
        app.canvas
    } else {
        app.gl
    };
    let pixel: V = v(
        (((((pos as u64) & 65535u64) as u16) as i16) as i32) as f64,
        ((((((pos as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
    );
    if app.view != PLAN_VIEW
        && msg == 513u32
        && (solar_drag(app.mouse_nav) as i32) != 0
        && ((keys & 8u64) != 0 || (keydown(17) as i32) != 0)
    {
        place_sky_body(pixel);
        return;
    }
    if app.view != PLAN_VIEW
        && app.variant == WALL_REGION
        && (region_pointer(msg, pixel) as i32) != 0
    {
        return;
    }
    if app.view != PLAN_VIEW && (section_pointer(msg, keys, pixel) as i32) != 0 {
        return;
    }
    if msg == 522u32 {
        let mut q: tagPOINT = tagPOINT {
            x: ((((pos as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((pos as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        ScreenToClient(h, &raw mut q);
        let at0: V = v(q.x as f64, q.y as f64);
        let before: V = world(at0);
        let factor: f64 = pow(
            1.15f64,
            ((((((keys >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
        );
        if app.view == PLAN_VIEW {
            let now: u64 = GetTickCount64();
            if app.wheel_tick == 0 || now - app.wheel_tick > 600u64 {
                remember_zoom();
            }
            app.wheel_tick = now;
            app.zoom = clamp(app.zoom * factor, 0.002f64, 80.0f64);
            app.center = add(app.center, sub(before, world(at0)));
        } else if app.view == WALK_VIEW {
            move_camera(if factor > 1.0f64 { 87 } else { 83 });
        } else {
            app.distance = clamp(app.distance / factor, 6.0f64, 10000000.0f64);
            app.camera_moved = true;
        }
        redraw();
        return;
    }
    app.mouse = world(pixel);
    let t: i32 = app.tool;
    let down: bool = msg == 513u32 || msg == 515u32 || msg == 516u32 || msg == 519u32;
    let up: bool = msg == 514u32 || msg == 517u32 || msg == 520u32;
    let mut buttons: u32 = (keys as u32) & (((1 | 2) | 16) as u32);
    let button: u32 = (if msg == 516u32 || msg == 517u32 {
        2
    } else {
        (if msg == 519u32 || msg == 520u32 {
            16
        } else {
            1
        })
    }) as u32;
    if down {
        buttons |= button;
    }
    if (buttons & (buttons - 1u32)) != 0 && (app.drag != 0 || (down as i32) != 0) {
        if !app.chorded {
            chord_cancel();
        }
        return;
    }
    if app.chorded {
        if buttons == 0 || (down as i32) != 0 {
            app.chorded = false;
        }
        if !down {
            return;
        }
    }
    if app.drag != 0 && ((down as i32) != 0 || (msg == 512u32 && (buttons & app.press_button) == 0))
    {
        abort_pointer();
    }
    if down {
        if msg == 515u32 && (app.deselected as i32) != 0 {
            app.deselected = false;
            return;
        }
        if msg != 515u32 {
            app.suppress_double = false;
        }
        app.deselected = false;
        app.press_pixel = pixel;
        app.press_button = button;
        app.press_keys = keys;
        app.press_moved = false;
        app.press_alt = keydown(18);
        if msg == 516u32 && app.view == PLAN_VIEW {
            SetFocus(h);
            if cad_picking() {
                set_tool(SELECT_TOOL);
                return;
            }
            if t == WIRE
                || (run_drawing() as i32) != 0
                || (dim_tool(app.variant) as i32) != 0
                || (note_body(app.variant) as i32) != 0
                || app.variant == NOTE_LEADER
            {
                cancel_drag();
                update_ui();
                return;
            }
            if plane_pending() {
                tool_escape(false);
                return;
            }
            app.drag = 4;
            app.last = pixel;
            SetCapture(h);
            return;
        }
    } else if (up as i32) != 0 && app.drag != 0 && app.press_button != button {
        chord_cancel();
        return;
    }
    if app.drag != 0 && dist(pixel, app.press_pixel) > (ui_px(3) as f64) {
        app.press_moved = true;
    }
    if app.drag == 4 {
        let camera: bool = app.variant >= CAM_PLACE && app.variant <= CAM_WALL;
        let draws: bool =
            ((camera as i32) != 0 || (chain_tool() as i32) != 0) && app.edit_mode == 0;
        if (draws as i32) != 0
            && dist(pixel, app.press_pixel)
                > (ui_px(if (camera as i32) != 0 { 4 } else { 6 }) as f64)
        {
            if camera {
                app.alternate_camera = true;
                app.start = snap(world(app.press_pixel), false);
            } else {
                start_wall_press(true);
            }
            select_one(null_mut::<Json>());
            app.drag = 1;
            pointer_motion(app.mouse, keys);
        } else {
            if msg == 517u32 {
                app.drag = 0;
                if GetCapture() == h {
                    ReleaseCapture();
                }
                if (draws as i32) != 0 || !app.press_moved {
                    if app.edit_mode != 0 {
                        edit_mode(0);
                    } else if (cad_drawing() as i32) != 0
                        && (!app.sketch.is_null()
                            || !app.arc_track.is_null()
                            || (app.variant == CAD_STRETCH
                                && !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null()))
                    {
                        cad_finish();
                    } else if !app.sketch_done.is_null() && !app.sketch.is_null() {
                        sketch_key(13);
                    } else if t == WALK_PATH && !app.draft_path.is_null() {
                        media_command(WALK_PATH);
                    } else if (app.chain as i32) != 0
                        && (t == ROOM
                            || t == BEAM
                            || (frame_tool() as i32) != 0
                            || app.variant == MOLD_LINE
                            || app.variant == MOLD_PATH)
                    {
                        cancel_drag();
                    } else if app.chain {
                        wall_release(pixel, keys, true);
                    } else {
                        context_click();
                    }
                }
            }
            return;
        }
    }
    if msg == 512u32 {
        let diff: V = sub(pixel, app.last);
        if camera_placement(app.tool) {
            app.model_pixel = pixel;
            app.model_hover = true;
        }
        if app.drag == 2 {
            if app.view == PLAN_VIEW {
                app.center = sub(app.center, mul(diff, 1.0f64 / app.zoom));
            } else {
                nav_drag(2, diff);
            }
        } else if app.drag == 3 {
            if dist(app.start, pixel) > (ui_px(4) as f64)
                || dist(app.start, app.last) > (ui_px(4) as f64)
            {
                nav_drag(3, diff);
            }
        } else if app.drag == 1 || (app.chain as i32) != 0 {
            pointer_motion(app.mouse, keys);
        }
        app.last = pixel;
        let marker: bool = app.snap_active;
        app.corner_hover = corner_tool();
        tool_hover(pixel, keys);
        if (app.model_hover as i32) != 0
            || (app.bending as i32) != 0
            || app.drag != 0
            || (app.chain as i32) != 0
            || t == PLACE
            || t == STAIR
            || t == WIRE
            || app.variant == EL_AUTO_OUTLET
            || app.variant == WALL_REGION
            || (opening_tool() as i32) != 0
            || app.variant == FRAME_REF
            || app.edit_mode == POSITION_PASTE
            || !app.draft_path.is_null()
            || !app.sketch.is_null()
            || !app.arc_track.is_null()
            || (dim_tool(app.variant) as i32) != 0
            || (note_body(app.variant) as i32) != 0
            || app.variant == NOTE_POINT
            || app.variant == NOTE_MARK
            || app.variant == NOTE_LIST
            || app.variant == CAM_WALL
            || app.variant == CAD_INSERT_BLOCK
            || app.variant == WALK_KEY_ADD
            || (plane_pending() as i32) != 0
            || (roof_placement() as i32) != 0
            || (app.crosshairs as i32) != 0
            || (marker as i32) != 0
            || (app.snap_active as i32) != 0
            || (app.corner_hover as i32) != 0
            || (t == PAINT_TOOL && app.view == PLAN_VIEW)
        {
            redraw();
        }
        status();
        return;
    }
    if msg == 514u32 || msg == 520u32 || msg == 517u32 {
        if app.drag == 0 {
            return;
        }
        let drag: i32 = app.drag;
        if drag == 1
            && app.marquee == 0
            && app.edit_mode != ZOOM_REGION
            && ((app.press_moved as i32) != 0
                || (app.chain_press as i32) != 0
                || app.tool == SELECT_TOOL
                || t == STAIR)
        {
            pointer_motion(app.mouse, keys);
        }
        app.drag = 0;
        ReleaseCapture();
        if drag == DRAG_NOTE {
            note_release(
                app.mouse,
                keys,
                dist(app.press_pixel, pixel) > (ui_px(6) as f64),
            );
            return;
        }
        if drag == DRAG_CAD {
            cad_release(
                app.mouse,
                keys,
                dist(app.press_pixel, pixel) > (ui_px(6) as f64),
            );
            return;
        }
        if drag == DRAG_SITE {
            if !app.sketch.is_null() && dist(app.press_pixel, pixel) > (ui_px(6) as f64) {
                let n: i32 = count(app.sketch);
                site_vertex(app.mouse, keys);
                if count(app.sketch) > n && (app.variant == DRIVE || app.variant == SIDEWALK) {
                    sketch_key(13);
                }
            }
            status();
            redraw();
            return;
        }
        if drag == DRAG_RUN {
            if app.press_moved {
                run_click(app.mouse, keys);
            }
            redraw();
            return;
        }
        if drag == DRAG_CONNECTION {
            wire_release(
                app.mouse,
                ((keys | app.press_keys) & 4u64) != 0u64 || (keydown(16) as i32) != 0,
                app.handle == GRIP_CONNECT,
            );
            app.handle = 0;
            return;
        }
        if drag == 3 && (solar_drag(app.drag_nav) as i32) != 0 {
            nav_release();
            return;
        }
        if drag == 3 && msg == 514u32 && dist(pixel, app.start) > (ui_px(4) as f64) {
            nav_release();
        }
        if (drag == 3
            && msg == 514u32
            && app.view != PLAN_VIEW
            && dist(pixel, app.start) <= (ui_px(4) as f64))
        {
            if nav_click(pixel.x as i32, pixel.y as i32) {
                return;
            }
            if app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT {
                device_3d(pixel.x as i32, pixel.y as i32, false);
                return;
            }
            if camera_placement(app.tool) {
                model_place(pixel, false);
                return;
            }
            if (walker_view() as i32) != 0 && app.tool == SELECT_TOOL && app.variant == 0 {
                if !device_3d(pixel.x as i32, pixel.y as i32, true) {
                    walker_lock();
                }
                return;
            }
            if app.variant == MOLD_REPLACE {
                let mut hit: PaintHit = zeroed::<PaintHit>();
                if view_surface(pixel.x as i32, pixel.y as i32, &raw mut hit) {
                    molding_hit(hit);
                }
                return;
            }
            if app.tool == SELECT_TOOL && app.variant == 0 && !walker_view() {
                model_selection(
                    pixel.x as i32,
                    pixel.y as i32,
                    (keys & ((4 | 8) as u64)) != 0u64,
                );
                return;
            }
        }
        if drag == 1 && (app.marquee != 0 || app.edit_mode == ZOOM_REGION) {
            if app.edit_mode == ZOOM_REGION {
                let extent: V = sub(app.mouse, app.start);
                remember_zoom();
                if fabs(extent.x) * tool_zoom() < 6.0f64 || fabs(extent.y) * tool_zoom() < 6.0f64 {
                    app.zoom = clamp(app.zoom * 2.0f64, 0.002f64, 80.0f64);
                    app.center = add(app.center, sub(app.mouse, world(pixel)));
                } else {
                    app.center = mul(add(app.start, app.mouse), 0.5f64);
                    app.zoom = clamp(
                        fmin(
                            (app.width as f64) / fabs(extent.x),
                            (app.height as f64) / fabs(extent.y),
                        ),
                        0.002f64,
                        80.0f64,
                    );
                }
                edit_mode(0);
            } else if !app.press_moved {
                let mut hit: *mut Json = pick(app.start);
                if hit.is_null() {
                    hit = room_at_point(app.start);
                }
                if app.marquee == 3 {
                    select_one(hit);
                } else if !hit.is_null() && (app.marquee == 2 || !selected(hit)) {
                    toggle_selection(hit);
                }
            } else {
                marquee_select(
                    app.start,
                    app.mouse,
                    if app.marquee == 3 { 0 } else { app.marquee },
                );
            }
            app.marquee = 0;
            update_ui();
            redraw();
            return;
        }
        if drag == 1 && (wall_gesture() as i32) != 0 {
            wall_release(pixel, keys, msg == 517u32);
            return;
        }
        if drag == 1 && (opening_tool() as i32) != 0 {
            if !place_candidate(opening_candidate(
                null_mut::<Json>(),
                app.start,
                &raw mut app.end,
            )) {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ));
            }
            redraw();
            return;
        }
        if drag == 1 {
            if t == SELECT_TOOL && !app.press_moved {
                app.drag_copy = false;
                if (app.handle >= DIM_LABEL_GRIP
                    && app.handle < DIM_ROTATE_GRIP
                    && (measure_click(app.start) as i32) != 0)
                {
                    return;
                }
                redraw();
                return;
            }
            let end: V = app.end;
            if (((frame_tool() as i32) != 0
                || app.variant == MOLD_LINE
                || app.variant == MOLD_PATH)
                && dist(pixel, app.press_pixel) < (ui_px(6) as f64))
            {
                app.chain = true;
                status();
                redraw();
                return;
            }
            if app.variant == 0
                && ((t == BEAM && dist(app.start, end) < 12.0f64)
                    || (t == ROOM
                        && (fabs(app.start.x - end.x) < 12.0f64
                            || fabs(app.start.y - end.y) < 12.0f64)))
            {
                app.chain = true;
                status();
                redraw();
                return;
            }
            if app.sketch_done.is_null()
                && t != SELECT_TOOL
                && t != STAIR
                && dist(app.start, end) < 0.5f64
                && (app.variant < COUNTER_DRAW || app.variant > SPLASH_DRAW)
                && app.variant != WALL_REGION
                && app.variant != SKY_LIGHT
                && app.variant != ROOF_HOLE
                && app.variant != ROOF_PLANE
                && app.variant != CEILING_PLANE
                && app.variant != GABLE_LINE
                && !site_shape_tool(app.variant)
                && app.variant != LINE_TOOL
                && app.variant != CAD_ARROW
                && app.variant != CAD_GUIDE
                && app.variant != ARC_TOOL
                && app.variant != CAM_WALL
                && !note_body(app.variant)
                && !dim_tool(app.variant)
            {
                select_one(pick(app.mouse));
                update_ui();
            } else {
                finish_line(app.start, end);
            }
            app.alternate_camera = false;
            app.chain = false;
            app.start = {
                let value = end;
                app.end = value;
                value
            };
            (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        }
        redraw();
        return;
    }
    SetFocus(h);
    app.last = pixel;
    if ((t == BEAM && app.variant == 0)
        || (frame_tool() as i32) != 0
        || app.variant == MOLD_LINE
        || app.variant == MOLD_PATH)
        && app.view == PLAN_VIEW
        && (app.chain as i32) != 0
        && msg == 513u32
    {
        pointer_motion(app.mouse, keys);
        app.chain = false;
        (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        finish_line(app.start, app.end);
        status();
        redraw();
        return;
    }
    if t == ROOM
        && app.variant == 0
        && app.view == PLAN_VIEW
        && (app.chain as i32) != 0
        && msg == 513u32
    {
        let a: V = app.start;
        let b: V = snap(app.mouse, false);
        app.chain = false;
        if fabs(a.x - b.x) >= 12.0f64 && fabs(a.y - b.y) >= 12.0f64 {
            finish_line(a, b);
        }
        redraw();
        return;
    }
    if msg == 513u32 && app.edit_mode == 0 && app.view == PLAN_VIEW && (end_selection() as i32) != 0
    {
        return;
    }
    if msg == 513u32 && app.edit_mode != 0 {
        if edit_click(app.mouse) {
            return;
        }
        if app.edit_mode == PAN_TOOL || app.edit_mode == ZOOM_REGION {
            remember_zoom();
            app.drag = if app.edit_mode == PAN_TOOL { 2 } else { 1 };
            app.start = {
                let value = app.mouse;
                app.end = value;
                value
            };
            SetCapture(h);
            return;
        }
    }
    if t == PAINT_TOOL && msg == 513u32 {
        if app.view != PLAN_VIEW {
            paint_model_hit(pixel.x as i32, pixel.y as i32);
        } else {
            paint_click(app.mouse);
        }
        return;
    }
    if msg == 519u32 || app.view != PLAN_VIEW {
        if msg == 515u32 && !walker_view() && app.tool == SELECT_TOOL && app.variant == 0 {
            if model_selection(pixel.x as i32, pixel.y as i32, false) {
                properties(SPEC);
            }
            return;
        }
        if app.view == PLAN_VIEW {
            remember_zoom();
        }
        if app.view != PLAN_VIEW {
            nav_press(msg);
            app.start = pixel;
        }
        app.drag = if msg == 519u32 { 2 } else { 3 };
        SetCapture(h);
        return;
    }
    if note_sketch() {
        if msg == 515u32 && app.variant == NOTE_LEADER && !app.sketch.is_null() {
            note_press(app.mouse, keys);
        } else if msg == 515u32 {
            sketch_key(13);
        } else if msg == 513u32 {
            note_press(app.mouse, keys);
        }
        return;
    }
    if note_body(app.variant) {
        if (msg == 513u32
            || (msg == 515u32 && !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null()))
            && !note_click(app.mouse)
        {
            app.start = {
                let value = pt(app.tool_options, c"from".as_ptr().cast_mut());
                app.end = value;
                value
            };
            select_one(null_mut::<Json>());
            app.drag = 1;
            SetCapture(h);
            redraw();
        }
        return;
    }
    if dim_tool(app.variant) {
        if msg == 513u32 && !dim_click(app.mouse) {
            app.start = {
                let value = pt(app.tool_options, c"press".as_ptr().cast_mut());
                app.end = value;
                value
            };
            select_one(null_mut::<Json>());
            app.drag = 1;
            SetCapture(h);
            redraw();
        }
        return;
    }
    if cad_drawing() {
        if msg == 515u32 && app.variant != ARC_TOOL {
            cad_finish();
        } else if msg == 513u32 {
            cad_press(app.mouse, keys);
        }
        return;
    }
    if run_drawing() {
        if msg == 515u32 {
            cancel_drag();
            status();
        } else if msg == 513u32 {
            let first: bool = app.sketch.is_null();
            run_click(app.mouse, keys);
            if (first as i32) != 0 && !app.sketch.is_null() {
                app.drag = DRAG_RUN;
                SetCapture(h);
            }
        }
        return;
    }
    if site_sketch() {
        if msg == 515u32 {
            sketch_key(13);
        } else if msg == 513u32 {
            site_vertex(app.mouse, keys);
            if !app.sketch.is_null() {
                app.drag = DRAG_SITE;
                SetCapture(h);
            }
        }
        status();
        redraw();
        return;
    }
    if !app.sketch_done.is_null() && !app.sketch.is_null() {
        if msg == 515u32 || msg == 516u32 {
            sketch_key(13);
            return;
        }
        if msg == 513u32 {
            sketch_point(snap(app.mouse, true));
            return;
        }
    }
    if app.variant == GABLE_LINE && msg == 513u32 {
        app.drag_ctrl = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    }
    if app.variant != 0
        && msg == 513u32
        && (extra_click(
            if (plane_pending() as i32) != 0
                || app.variant == DORMER
                || app.variant == FLOAT_DORMER
                || app.variant == FRAME_REF
            {
                snap_position(
                    app.mouse,
                    false,
                    (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0,
                    keydown(83),
                    false,
                )
            } else {
                app.mouse
            },
        ) as i32)
            != 0
    {
        return;
    }
    if t == WALK_PATH {
        if msg == 513u32 {
            pointer_motion(app.mouse, keys);
            let n: i32 = count(get(app.draft_path, c"points".as_ptr().cast_mut()));
            if n == 0
                || !app.walk_click_valid
                || dist(app.mouse, app.last_walk_click) * tool_zoom() >= 8.0f64
            {
                walk_click(app.end);
                if count(get(app.draft_path, c"points".as_ptr().cast_mut())) > n {
                    app.last_walk_click = app.mouse;
                    app.walk_click_valid = true;
                }
            }
        } else if msg == 515u32 && count(get(app.draft_path, c"points".as_ptr().cast_mut())) >= 2 {
            media_command(WALK_PATH);
        }
        return;
    }
    if msg == 515u32 {
        if wall_gesture() {
            if (app.chain as i32) != 0 || (app.suppress_double as i32) != 0 {
                cancel_drag();
                return;
            }
            app.double_wall = true;
            msg = 513u32;
        } else {
            cancel_drag();
            select_one(pick_frame_member(app.mouse, pick(app.mouse)));
            if (is(
                app.sel,
                c"kind".as_ptr().cast_mut(),
                c"text".as_ptr().cast_mut(),
            ) as i32)
                != 0
                && (note_inline(app.sel) as i32) != 0
            {
                return;
            }
            if (app.sel.is_null()
                && (room_specification(null_mut::<Json>(), room_at(&raw mut app.faces, app.mouse))
                    as i32)
                    != 0)
            {
                return;
            }
            properties(SPEC);
            return;
        }
    }
    if opening_tool() {
        let c: OpeningPlacement = opening_candidate(null_mut::<Json>(), app.mouse, null_mut::<V>());
        if c.wall.is_null() {
            return;
        }
        if c.draft.is_null() || !c.fit {
            if !place_candidate(c) {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ));
            }
            return;
        }
        drop(c.draft);
        app.start = {
            let value = app.mouse;
            app.end = value;
            value
        };
        app.snap_active = false;
        app.drag = 1;
        SetCapture(h);
        redraw();
        return;
    }
    if t == WIRE {
        app.handle = 0;
        wire_click(
            app.mouse,
            (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0,
        );
        if !app.wire_press.is_null() {
            app.drag = DRAG_CONNECTION;
            SetCapture(h);
        }
        return;
    }
    if t == PLACE || t == PAINT_TOOL || t == TEXT_TOOL || t == BREAK_TOOL || t == SITE_POINT {
        place_at(app.mouse);
        return;
    }
    app.handle = 0;
    if t == SELECT_TOOL {
        let mut hit: *mut Json = pick(app.mouse);
        app.last_click = app.mouse;
        app.have_click = true;
        let mut grips: PlanGrips = plan_grips();
        let mut special: i32 = grip_hit(&raw mut grips, app.mouse);
        if special == 0 && selection_count() == 1 {
            special = dim_grip(app.sel, app.mouse);
        }
        if special == 0 && selection_count() == 1 {
            special = ring_grip(editable_ring(app.sel), app.mouse);
        }
        if special == GRIP_CONNECT {
            reset_wiring();
            app.wire_first = {
                let value = {
                    let value = app.sel;
                    app.wire = value;
                    value
                };
                app.wire_press = value;
                value
            };
            app.handle = GRIP_CONNECT;
            app.drag = DRAG_CONNECTION;
            SetCapture(h);
            redraw();
            return;
        }
        if special == GRIP_CURVE_A || special == GRIP_CURVE_B {
            let mut c: CurveChain = zeroed::<CurveChain>();
            if !curve_chain(plan(), app.sel, &raw mut c) {
                return;
            }
            let last: bool = special == GRIP_CURVE_B;
            let part: i32 = if (last as i32) != 0 { (c.count - 1) } else { 0 };
            select_one(*(&raw mut c.parts as *mut *mut Json).offset(part as isize));
            special = if (last as i32)
                != (*(&raw mut c.reverse as *mut bool).offset(part as isize) as i32)
            {
                2
            } else {
                1
            };
        }
        if special == 0 && (keys & ((4 | 8) as u64)) != 0 {
            app.marquee = if (keys & 8u64) != 0 { 2 } else { 1 };
            app.drag = 1;
            app.start = {
                let value = app.mouse;
                app.end = value;
                value
            };
            SetCapture(h);
            return;
        }
        if app.copy_mode != 0 && ((selected(hit) as i32) != 0 || special == GRIP_MOVE) {
            app.drag_copy = true;
            app.start = {
                let value = app.mouse;
                app.end = value;
                value
            };
            app.drag = 1;
            SetCapture(h);
            redraw();
            return;
        }
        let on_object: bool = !hit.is_null()
            && hit == app.sel
            && strcmp(entity_group(plan(), hit), c"objects".as_ptr().cast_mut()) == 0;
        if special == 0 && !on_object && (measure_click(app.mouse) as i32) != 0 {
            return;
        }
        app.handle = special;
        let mut grip_a: V = pt(app.sel, c"a".as_ptr().cast_mut());
        let mut grip_b: V = pt(app.sel, c"b".as_ptr().cast_mut());
        if app.handle == 0
            && !app.dim_extensions
            && selection_count() == 1
            && (!get(app.sel, c"a".as_ptr().cast_mut()).is_null()
                || (frame_endpoints(app.sel, &raw mut grip_a, &raw mut grip_b) as i32) != 0)
        {
            if (dist(app.mouse, grip_a) * tool_zoom() < ((handle_radius() + 4) as f64)) {
                app.handle = 1;
            } else if (dist(app.mouse, grip_b) * tool_zoom() < ((handle_radius() + 4) as f64)) {
                app.handle = 2;
            }
        }
        if app.handle == 0 && (!selected(hit) || selection_count() == 1) {
            hit = pick_frame_member(app.mouse, hit);
        }
        if app.handle == 0 && (selection_count() <= 1 || !selected(hit)) && !hit.is_null() {
            let corner: i32 = near_corner(&raw mut hit, app.mouse);
            if corner != 0 {
                select_one(hit);
                app.handle = corner;
            }
        }
        if app.handle == 0
            && (hit.is_null()
                || (strcmp(entity_group(plan(), hit), c"roomTags".as_ptr().cast_mut()) == 0
                    && !room_label_hit(hit, app.mouse)))
        {
            app.marquee = 3;
        } else if app.handle == 0 && (!selected(hit) || selection_count() == 1) {
            select_one(hit);
        }
        if app.handle == 0 && !get(hit, c"curve".as_ptr().cast_mut()).is_null() {
            select_curve(hit);
        }
        if app.handle == 0
            && !hit.is_null()
            && hit == get(plan(), c"foundation".as_ptr().cast_mut())
            && selection_count() == 1
        {
            update_ui();
            redraw();
            return;
        }
        if selection_count() == 1 && !get(app.sel, c"speed".as_ptr().cast_mut()).is_null() {
            let pts: *mut Json = get(app.sel, c"points".as_ptr().cast_mut());
            let mut best: f64 = f64::INFINITY;
            {
                let mut i: i32 = 0;
                while i < count(pts) {
                    {
                        let gap: f64 = dist(xy(at(pts, i)), app.mouse);
                        if gap < best {
                            best = gap;
                            app.picked_frame = i;
                        }
                    }
                    i += 1;
                }
            }
        }
        app.start = app.mouse;
        update_ui();
        redraw();
    } else if wall_gesture() {
        start_wall_press(false);
    } else if app.variant == WALL_REGION {
        app.snap_active = false;
        app.start = app.mouse;
        select_one(null_mut::<Json>());
    } else {
        if t == STAIR {
            app.drag_ctrl = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
        }
        app.start = snap_position(
            app.mouse,
            false,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        );
        select_one(null_mut::<Json>());
    }
    if !wall_gesture() {
        app.end = app.start;
    }
    app.drag = 1;
    SetCapture(h);
    redraw();
}
