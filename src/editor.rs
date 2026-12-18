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
        let old = (*f).n;
        (*f).n += 1;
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
    let mut fields: [Setting; 8] = [Setting::default(); 8];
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
                fields[i as usize] = Setting {
                    page: wide_ptr!("General"),
                    path: (&raw mut keys as *mut [i8; 16]).offset(i as isize) as *mut i8,
                    label: (*f).label,
                    type_: (*f).type_,
                    ..Default::default()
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
        ..Default::default()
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
    let old: bool = app().spec_edit.get();
    app()
        .spec_edit
        .set((command == SPEC && app().sel.get() != (null_mut::<c_void>() as *mut Json)));
    if command == SPEC && selection_count() > 1 {
        inspect_selection();
    } else {
        single_properties(command);
    }
    app().spec_edit.set(old);
}

#[no_mangle]
pub unsafe extern "C" fn single_properties(command: i32) {
    if command == SPEC && !app().sel.get().is_null() && app().sel.get() == living_label() {
        let mut fields: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Label"),
                path: c"dx".as_ptr().cast_mut(),
                label: wide_ptr!("Horizontal offset"),
                type_: DISTANCE,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Label"),
                path: c"dy".as_ptr().cast_mut(),
                label: wide_ptr!("Vertical offset"),
                type_: DISTANCE,
                ..Default::default()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Living Area Label"),
            target: app().sel.get(),
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            owner: app().main.get(),
            ..Default::default()
        };
        if inspect_settings(&raw mut ui) {
            changed(true);
        }
        return;
    }
    if command == SPEC
        && !app().sel.get().is_null()
        && ((solar_specification(app().sel.get()) as i32) != 0
            || (walk_specification(app().sel.get()) as i32) != 0
            || (camera_specification(app().sel.get()) as i32) != 0
            || (schedule_specification(app().sel.get()) as i32) != 0
            || (dim_specification(app().sel.get()) as i32) != 0
            || (note_spec(app().sel.get()) as i32) != 0
            || (cad_specification(app().sel.get()) as i32) != 0
            || (plant_specification(app().sel.get()) as i32) != 0
            || (site_specification(app().sel.get()) as i32) != 0
            || (mep_specification(app().sel.get()) as i32) != 0
            || (electrical_specification(app().sel.get()) as i32) != 0
            || (trim_specification(app().sel.get()) as i32) != 0
            || (corner_specification(app().sel.get()) as i32) != 0
            || (fixture_specification(app().sel.get()) as i32) != 0
            || (cabinet_specification(app().sel.get()) as i32) != 0
            || (custom_counter_spec(app().sel.get()) as i32) != 0
            || (frame_specification(app().sel.get()) as i32) != 0
            || (deck_specification(app().sel.get()) as i32) != 0
            || (stair_specification(app().sel.get()) as i32) != 0
            || (wall_specification(app().sel.get()) as i32) != 0
            || (opening_specification(app().sel.get()) as i32) != 0
            || (room_specification(app().sel.get(), -1i32) as i32) != 0
            || (foundation_specification(app().sel.get()) as i32) != 0
            || (roof_specification(app().sel.get()) as i32) != 0
            || (structure_spec(app().sel.get()) as i32) != 0)
    {
        return;
    }
    let mut f: Form = Form::default();
    let o: *mut Json = app().sel.get();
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
                stair_layout(p, o, None, null_mut::<c_void>()).rise,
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
            let stairs: StairLayout = stair_layout(p, o, None, null_mut::<c_void>());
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
                != (stair_layout(p, o, None, null_mut::<c_void>()).risers as f64))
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
        return camera_drag(
            o,
            handle,
            sub(dest, delta),
            dest,
            app().drag_shift.get(),
            false,
        );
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
    if o == app().preview_member.get() {
        if !selected(o) || !resolve_frame_edit() {
            return false;
        }
        o = app().sel.get();
    }
    let mut first: V = V::default();
    let mut end: V = V::default();
    if frame_endpoints(o, &raw mut first, &raw mut end) {
        if handle == 0 {
            frame_set_ends(o, add(first, delta), add(end, delta));
            return true;
        }
        let mut m: Timber = Timber::default();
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
                ..Default::default()
            },
        );
    }
    translate_body(o, delta);
    return true;
}

#[no_mangle]
pub extern "C" fn selected(o: *mut Json) -> bool {
    app().contains_item(o)
}

#[no_mangle]
pub unsafe extern "C" fn toggle_selection(o: *mut Json) -> bool {
    let editor = app();
    editor.context_selection.set(false);
    editor.dim_extensions.set(false);
    if o.is_null() {
        return false;
    }
    if editor.sel.get().is_null() {
        select_one(o);
        return true;
    }
    editor.toggle_item(o)
}

#[test]
fn toggling_preserves_order_and_clears_unused_slots() {
    let [a, b, c, d] = [1, 2, 3, 4].map(std::ptr::without_provenance_mut::<Json>);
    let editor = app();
    editor.sel.set(a);
    editor.others_count.set(4095);
    assert!(!editor.toggle_item(d));
    editor.others_count.set(0);
    assert!(editor.toggle_item(b));
    assert!(editor.toggle_item(c));
    assert!(editor.toggle_item(b));
    assert_eq!(selected_at(1), c);
    assert!(editor.others.as_array_of_cells()[1].get().is_null());
    assert!(editor.toggle_item(d));
    assert!(editor.toggle_item(a));
    assert_eq!(
        (selected_at(0), selected_at(1), selection_count()),
        (d, c, 2)
    );
    assert!(editor.toggle_item(d));
    assert!(editor.toggle_item(c));
    assert!(editor.sel.get().is_null() && selection_count() == 0);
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
    let mut o: *mut Json = app().sel.get();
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
                terrain_rebuild(app().doc.as_ptr());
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
                if !app().clipboard.get().is_null() {
                    if app().view.get() != PLAN_VIEW {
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
                    app().main.get(),
                    wide_ptr!("Delete this floor and the items on it?"),
                    wide_ptr!("Delete Current Floor"),
                    ((4 | 48) | 256) as u32,
                ) != 6
                {
                    return;
                }
                ok = delete_level(p, app().level.get());
                select_one(null_mut::<Json>());
            }
            SWAP_UP | SWAP_DOWN => {
                let next: i32 = app().level.get() + (if command == SWAP_UP { 1 } else { (-1i32) });
                if !can_exchange_levels(p, app().level.get(), next) {
                    return;
                }
                ok = exchange_levels(p, app().level.get(), next);
                if ok {
                    app().level.set(next);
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
                            room_at(app().faces.as_ptr(), app().mouse.get())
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
                        unit_name((command - UNITS_MENU)).as_ptr().cast_mut(),
                    );
                } else if command >= 37 && command <= 40 {
                    let step: f64 = if (keydown(16) as i32) != 0 {
                        clamp(
                            number(
                                app().prefs.get(),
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
                                app().prefs.get(),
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
                        app().center.set(add(
                            app().center.get(),
                            mul(
                                unit(delta),
                                clamp(
                                    number(
                                        app().prefs.get(),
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
                        ));
                        redraw();
                        return;
                    }
                    if selection_count() == 1 && o == get(p, c"foundation".as_ptr().cast_mut()) {
                        return;
                    }
                    if app().view.get() != PLAN_VIEW {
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
#[derive(Copy, Clone, Default)]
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
        let d: V = sub(p, app().start.get());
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

fn within_arc(p: SnapPiece, hit: V) -> bool {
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
        let mut hit: V = V::default();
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
    let mut mid: V = V::default();
    let mut normal: V = V::default();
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
            snap_crossings(s, p, (*s).pieces[i as usize]);
            i += 1;
        }
    }
    if ((*s).n < ((size_of::<[SnapPiece; 160]>() / size_of::<SnapPiece>()) as i32)) {
        (*s).pieces[{
            let old = (*s).n;
            (*s).n += 1;
            old
        } as usize] = p;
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
                if ((wall as i32) != 0
                    && (drawing as i32) != 0
                    && dist(p, app().start.get()) < 1e-06f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let near_end: bool = ((wall as i32) != 0 && dist(p, (*s).input) <= join);
                if (near_end as i32) != 0
                    || (option(app().prefs.get(), c"ends".as_ptr().cast_mut(), true) as i32) != 0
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
        if option(app().prefs.get(), c"midpoints".as_ptr().cast_mut(), true) {
            snap_to(s, mul(add(a, b), 0.5f64), 1, false, SNAP_MID);
        }
        if (drawing as i32) != 0
            && (option(
                app().prefs.get(),
                c"perpendicular".as_ptr().cast_mut(),
                true,
            ) as i32)
                != 0
        {
            let ab: V = sub(b, a);
            let t: f64 = dot(sub(app().start.get(), a), ab) / dot(ab, ab);
            let q: V = add(a, mul(ab, t));
            if t >= 0.0f64 && t <= 1.0f64 && dist(app().start.get(), q) >= 0.5f64 {
                snap_to(s, q, 2, false, SNAP_PERP);
            }
        }
        near_piece(
            s,
            SnapPiece {
                a: a,
                b: b,
                ..Default::default()
            },
            (*s).n,
        );
    }
    if !meet && !option(app().prefs.get(), c"nearest".as_ptr().cast_mut(), true) {
        return;
    }
    if ((*s).ray as i32) != 0
        || ((*s).constrained as i32) != 0
        || ((meet as i32) != 0 && (drawing as i32) != 0)
    {
        let mut t: f64 = 0.0;
        let mut p: V = V::default();
        if crossing(app().start.get(), (*s).dir, a, b, &raw mut t, &raw mut p) {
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
                    let t: f64 = dot(sub(app().start.get(), x), u) / fmax(1e-10f64, dot(u, u));
                    let foot: V = add(x, mul(u, t));
                    if t >= 0.0f64 && t <= 1.0f64 && dist(foot, app().start.get()) >= 0.5f64 {
                        snap_to(s, foot, 2, false, SNAP_PERP);
                    }
                }
                near_piece(
                    s,
                    SnapPiece {
                        a: x,
                        b: y,
                        ..Default::default()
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
        if option(app().prefs.get(), c"ends".as_ptr().cast_mut(), true) {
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
            if option(app().prefs.get(), c"midpoints".as_ptr().cast_mut(), true) {
                snap_to(
                    s,
                    block_point(b, add(c, rotate(sub(a, c), sweep * 0.5f64))),
                    1,
                    false,
                    SNAP_MID,
                );
            }
            if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
                snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
            }
        }
    } else {
        if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
            snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
        }
        if option(app().prefs.get(), c"quadrants".as_ptr().cast_mut(), true) {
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
        option(app().prefs.get(), c"nearest".as_ptr().cast_mut(), true),
        (drawing as i32) != 0
            && (option(
                app().prefs.get(),
                c"perpendicular".as_ptr().cast_mut(),
                true,
            ) as i32)
                != 0,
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
    let nearest: bool = option(app().prefs.get(), c"nearest".as_ptr().cast_mut(), true);
    let perpendicular: bool = (drawing as i32) != 0
        && (option(
            app().prefs.get(),
            c"perpendicular".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0;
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
            let foot: V = add(a, mul(u, dot(sub(app().start.get(), a), u)));
            if (perpendicular as i32) != 0 && dist(app().start.get(), foot) >= 0.5f64 {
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
                        ..Default::default()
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
    let ends: bool = option(app().prefs.get(), c"ends".as_ptr().cast_mut(), true);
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
        if option(app().prefs.get(), c"midpoints".as_ptr().cast_mut(), true) {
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
        if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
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
        if !arc && (option(app().prefs.get(), c"quadrants".as_ptr().cast_mut(), true) as i32) != 0 {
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
                        let radial: V = sub(
                            if k != 0 {
                                app().start.get()
                            } else {
                                (*s).input
                            },
                            c,
                        );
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
                            && (k == 0 || dist(q, app().start.get()) >= 0.5f64)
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
                    let p: SnapPiece = (*s).pieces[j as usize];
                    if p.radius != 0.0 {
                        {
                            j += 1;
                            continue 'cycle5;
                        }
                    }
                    let mut hits: [V; 2] = [V::default(); 2];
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
                            snap_to(s, hits[k as usize], 1, false, SNAP_CROSS);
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
        centers: option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true),
    };
    let mut budget: i32 = IMPORT_DRAW_LIMIT;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(imports) {
            {
                let o: *mut Json = at(imports, i);
                if !here(o) || (app().tool.get() == SELECT_TOOL && (selected(o) as i32) != 0) {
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
                    Some(snap_import),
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
                            if !here(o)
                                || (app().tool.get() == SELECT_TOOL && (selected(o) as i32) != 0)
                            {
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
                    || (app().tool.get() == SELECT_TOOL && (selected(b) as i32) != 0)
                    || !object_visible(plan(), b, default_layer(b), false)
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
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
                let group: *mut i8 = sets[k as usize];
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
                                || (app().tool.get() == SELECT_TOOL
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
                                    stair_layout(p, o, None, null_mut::<c_void>());
                                if !flight.box_.valid {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                snap_segment(
                                    s,
                                    flight.bottom[0],
                                    flight.bottom[1],
                                    0.0f64,
                                    drawing,
                                );
                                snap_segment(s, flight.top[0], flight.top[1], 0.0f64, drawing);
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
                                                flight.bottom[side as usize],
                                                flight.top[side as usize],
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
                                if option(app().prefs.get(), c"ends".as_ptr().cast_mut(), true) {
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
                                if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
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
                                if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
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
                                let mut corners: [V; 4] = [V::default(); 4];
                                if option(app().prefs.get(), c"centers".as_ptr().cast_mut(), true) {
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
    return app().tool.get() >= EXTERIOR && app().tool.get() <= FOUNDATION;
}

#[no_mangle]
pub unsafe extern "C" fn snap_position(
    p: V,
    drawing: bool,
    ctrl: bool,
    suspend: bool,
    shift: bool,
) -> V {
    app().snap_active.set(false);
    app().snap_kind.set(SNAP_END);
    let editing: bool = app().tool.get() == SELECT_TOOL
        && (app().handle.get() == 1 || app().handle.get() == 2)
        && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
        && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null();
    let wall: bool = (drawing_wall() as i32) != 0 || (editing as i32) != 0;
    if (ctrl as i32) != 0 && !wall {
        return p;
    }
    if !ctrl
        && !suspend
        && (option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && (app().variant.get() == ROOF_PLANE
            || app().variant.get() == CEILING_PLANE
            || (app().tool.get() == SELECT_TOOL
                && app().handle.get() >= 100
                && !get(app().sel.get(), c"outline".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"baseA".as_ptr().cast_mut()).is_null()))
    {
        let mut edge: V = V::default();
        if plane_snap(p, app().variant.get() == CEILING_PLANE, &raw mut edge) {
            app().snapped.set(edge);
            app().snap_active.set(option(
                app().prefs.get(),
                c"showSnap".as_ptr().cast_mut(),
                true,
            ));
            return edge;
        }
    }
    let grid_on: bool =
        !ctrl && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0;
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
    let angled: bool = (drawing as i32) != 0
        && !ctrl
        && (option(app().prefs.get(), c"angleSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && ((site_sketch() as i32) != 0
            || app().variant.get() == CAD_STRETCH
            || (app().tool.get() != ROOM
                && app().tool.get() != RECT_TOOL
                && app().tool.get() != PATIO
                && app().tool.get() != DECK
                && app().tool.get() != SITE_BOUNDARY
                && app().tool.get() != CIRCLE_TOOL));
    let mut q: V = if (grid_on as i32) != 0 {
        mul(v(round(p.x / grid), round(p.y / grid)), grid)
    } else {
        p
    };
    if app().variant.get() == DORMER
        || app().variant.get() == FLOAT_DORMER
        || app().variant.get() == SKY_LIGHT
        || app().variant.get() == ROOF_HOLE
    {
        return q;
    }
    let d: V = sub(p, app().start.get());
    let mut axis: V = unit(d);
    if angled {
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
        axis = rotate(v(1.0f64, 0.0f64), round(atan2(d.y, d.x) / step) * step);
        let len: f64 = length(d);
        q = add(
            app().start.get(),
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
            number(
                app().prefs.get(),
                c"snapRadius".as_ptr().cast_mut(),
                12.0f64,
            ),
            1.0f64,
            80.0f64,
        ) / fmax(0.002f64, tool_zoom()),
        priority: 4,
        ray: (wall as i32) != 0 && (angled as i32) != 0,
        objects: !ctrl
            && !suspend
            && (option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0,
        intersections: option(
            app().prefs.get(),
            c"intersections".as_ptr().cast_mut(),
            true,
        ),
        constrained: (angled as i32) != 0 && (dim_tool(app().variant.get()) as i32) != 0,
        ..zeroed()
    };
    if app().variant.get() >= CAM_PLACE && app().variant.get() <= CAM_WALL {
        return q;
    }
    if !s.objects && !wall {
        return q;
    }
    if s.objects {
        {
            let mut i: i32 = 0;
            while i < count(app().cad_points.get()) {
                {
                    let t: *mut Json = at(app().cad_points.get(), i);
                    if here(t) {
                        snap_to(&raw mut s, xy(t), 0, false, SNAP_QUAD);
                    }
                }
                i += 1;
            }
        }
    }
    let thickness: f64 = if (editing as i32) != 0 {
        fmax(
            1.0f64,
            num(app().sel.get(), c"thickness".as_ptr().cast_mut()),
        )
    } else {
        (if (wall as i32) != 0 {
            fmax(1.0f64, drawing_width(app().tool.get(), app().variant.get()))
        } else {
            0.0f64
        })
    };
    let walls: *mut Json = if app().edit_mode.get() == POSITION_PASTE {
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
                    || (app().tool.get() == SELECT_TOOL && (selected(w) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !wall
                    && ((cad_drawing() as i32) != 0
                        || (dim_tool(app().variant.get()) as i32) != 0
                        || (note_body(app().variant.get()) as i32) != 0
                        || app().variant.get() == CAD_POINT)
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
                    let list: *mut Json = property(plan(), sets[k as usize]);
                    {
                        let mut i: i32 = 0;
                        'cycle5: while i < count(list) {
                            {
                                let o: *mut Json = at(list, i);
                                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                                if (app().tool.get() == SELECT_TOOL && (selected(o) as i32) != 0)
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
            && !(app().tool.get() == SELECT_TOOL && (selected(t) as i32) != 0)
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
    app().snap_kind.set(s.kind);
    app().snap_active.set(
        (s.priority < 4
            && (option(app().prefs.get(), c"showSnap".as_ptr().cast_mut(), true) as i32) != 0),
    );
    app().snapped.set(s.best);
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
    done: Option<SketchDone>,
    options: *mut Json,
) {
    start_variant(base, cmd, options);
    app().sketch_closed.set(closed);
    app().sketch_done.set(done);
}

#[no_mangle]
pub unsafe extern "C" fn sketch_key(key: i32) -> bool {
    let Some(finish) = app().sketch_done.get() else {
        return false;
    };
    if app().sketch.get().is_null() {
        return false;
    }
    if (run_key(key) as i32) != 0 || (site_key(key) as i32) != 0 {
        return true;
    }
    if key == 8 {
        remove_at(app().sketch.get(), count(app().sketch.get()) - 1);
        if count(app().sketch.get()) != 0 {
            app()
                .start
                .set(xy(at(app().sketch.get(), count(app().sketch.get()) - 1)));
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
    if (count(app().sketch.get())
        < (if (app().sketch_closed.get() as i32) != 0 {
            3
        } else {
            2
        }))
    {
        return true;
    }
    let pts: *mut Json = app().sketch.get();
    if (app().sketch_closed.get() as i32) != 0 && !normalize_outline(pts) {
        notice(wide_ptr!(
            "Use a closed shape with no crossing edges. Press Backspace to remove a corner."
        ));
        return true;
    }
    app().sketch.set(null_mut::<Json>());
    app().clear_typed();
    finish(pts);
    drop(pts);
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn sketch_point(p: V) {
    if app().sketch_done.get().is_none() {
        return;
    }
    if app().tool.get() >= COLD && app().tool.get() <= DUCT {
        run_point(p, keydown(16), keydown(17));
        return;
    }
    if app().sketch.get().is_null() {
        app().sketch.set(node(ARRAY));
    }
    let n: i32 = count(app().sketch.get());
    if (n >= 3
        && (app().sketch_closed.get() as i32) != 0
        && dist(xy(at(app().sketch.get(), 0)), p) * tool_zoom() <= 8.0f64)
    {
        sketch_key(13);
        return;
    }
    if n >= 1024 || (n != 0 && dist(xy(at(app().sketch.get(), n - 1)), p) < 0.01f64) {
        return;
    }
    app().start.set(p);
    push(app().sketch.get(), point(p));
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn finish_line(a: V, b: V) {
    if app().sketch_done.get().is_some() {
        if !app().sketch.get().is_null() {
            sketch_point(b);
        } else if (app().sketch_closed.get() as i32) != 0
            && fabs(b.x - a.x) > 0.01f64
            && fabs(b.y - a.y) > 0.01f64
            && dist(a, b) * tool_zoom() >= 4.0f64
        {
            app().sketch.set(node(ARRAY));
            push(app().sketch.get(), point(a));
            push(app().sketch.get(), point(v(b.x, a.y)));
            push(app().sketch.get(), point(b));
            push(app().sketch.get(), point(v(a.x, b.y)));
            sketch_key(13);
        } else {
            sketch_point(a);
            if !app().sketch_closed.get() && dist(a, b) * tool_zoom() >= 4.0f64 {
                sketch_point(b);
                sketch_key(13);
            }
        }
        return;
    }
    let t: i32 = app().tool.get();
    if app().variant.get() != 0 && (extra_draw(a, b) as i32) != 0 {
        return;
    }
    if (app().variant.get() == 0 && t >= LINE_TOOL && t <= ARC_TOOL && (cad_draw(a, b) as i32) != 0)
    {
        return;
    }
    let p: *mut Json = plan();
    let mut o: *mut Json = null_mut::<Json>();
    let l: *mut i8 = level_id();
    let mut ok: bool = true;
    if t == SELECT_TOOL {
        let copying: bool = app().drag_copy.get();
        app().drag_copy.set(false);
        if dist(a, b) * tool_zoom() >= 2.0f64 {
            if app().sel.get().is_null() {
                select_region(a, b);
            } else if !copying && selection_count() == 1 && !solar_source(app().sel.get()).is_null()
            {
                if solar_source(app().sel.get()) == app().sel.get() {
                    solar_move(app().sel.get(), a, b, app().handle.get());
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying
                && selection_count() == 1
                && !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"target".as_ptr().cast_mut()).is_null()
            {
                if camera_drag(
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_shift.get(),
                    false,
                ) {
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying
                && selection_count() == 1
                && (movable_note(app().sel.get()) as i32) != 0
            {
                if move_note(
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_shift.get(),
                    false,
                ) {
                    changed(true);
                }
            } else if !copying
                && selection_count() == 1
                && (cad_selected(app().sel.get()) as i32) != 0
            {
                if cad_drag_shape(app().sel.get(), app().handle.get(), a, b) {
                    changed(true);
                }
            } else if app().handle.get() > GRIP_MOVE && app().handle.get() < GRIP_END {
                if app().handle.get() == GRIP_ROTATE && selection_count() > 1 {
                    let box_: Bounds = selection_bounds();
                    let pivot: V = mul(add(box_.lo, box_.hi), 0.5f64);
                    let angle: f64 =
                        grip_angle(pivot, a, b, app().drag_ctrl.get(), app().drag_shift.get());
                    if (box_.valid as i32) != 0 && fabs(angle) > 1e-08f64 {
                        changed(transform_selection(v(0.0f64, 0.0f64), angle, pivot, false));
                    }
                } else if app().handle.get() == GRIP_ROTATE
                    && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                    && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                {
                    let angle: f64 = wall_grip_angle(
                        app().sel.get(),
                        a,
                        b,
                        app().drag_ctrl.get(),
                        app().drag_shift.get(),
                    );
                    let center: V = mul(
                        add(
                            pt(app().sel.get(), c"a".as_ptr().cast_mut()),
                            pt(app().sel.get(), c"b".as_ptr().cast_mut()),
                        ),
                        0.5f64,
                    );
                    if (fabs(angle) > 1e-08f64
                        && (transform_walls(
                            p,
                            app().sel.as_ptr(),
                            1,
                            Transform {
                                center: center,
                                angle: angle,
                                ..Default::default()
                            },
                            None,
                            null_mut::<c_void>(),
                        ) as i32)
                            != 0)
                    {
                        changed(true);
                    }
                } else if selection_count() == 1
                    && (drag_shape(
                        app().sel.get(),
                        app().handle.get(),
                        b,
                        app().drag_ctrl.get(),
                        app().drag_shift.get(),
                    ) as i32)
                        != 0
                {
                    changed(true);
                }
            } else if (copying as i32) != 0 && app().copy_mode.get() != 0 {
                let mode: i32 = app().copy_mode.get();
                let placed: bool = apply_transform(sub(b, a), 0.0f64, 1);
                if (placed as i32) != 0 && mode == MULTIPLE_COPY {
                    app().copy_mode.set(mode);
                }
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"%s".as_ptr().cast_mut(),
                    action_name(mode),
                );
                changed(placed);
            } else if selection_count() == 1
                && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"walls".as_ptr().cast_mut()), id(app().sel.get()))
                    == app().sel.get()
            {
                let x: V = pt(app().sel.get(), c"a".as_ptr().cast_mut());
                let y: V = pt(app().sel.get(), c"b".as_ptr().cast_mut());
                let moved: bool = ((if app().handle.get() == 1 || app().handle.get() == 2 {
                    (stretch_wall(
                        p,
                        app().sel.get(),
                        if app().handle.get() == 1 { b } else { x },
                        if app().handle.get() == 2 { b } else { y },
                        true,
                        None,
                        null_mut::<c_void>(),
                    ) as i32)
                } else {
                    (transform_walls(
                        p,
                        app().sel.as_ptr(),
                        1,
                        Transform {
                            delta: sub(b, a),
                            ..Default::default()
                        },
                        None,
                        null_mut::<c_void>(),
                    ) as i32)
                }) != 0);
                if moved {
                    changed(true);
                }
            } else if selection_count() == 1
                && !get(app().sel.get(), c"wallId".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"openings".as_ptr().cast_mut()), id(app().sel.get()))
                    == app().sel.get()
            {
                if move_opening(app().sel.get(), b, false) {
                    changed(true);
                }
            } else if selection_count() == 1
                && app().handle.get() >= 100
                && !run_info(app().sel.get()).is_null()
            {
                if edit_run_handle(
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_ctrl.get(),
                ) {
                    changed(true);
                }
            } else if selection_count() == 1
                && (is(
                    device_meta(app().sel.get()),
                    c"mount".as_ptr().cast_mut(),
                    c"wall".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && !app().drag_ctrl.get()
            {
                if drag_device(app().sel.get(), b) {
                    changed(true);
                }
            } else if selection_count() == 1 && (kitchen_item(app().sel.get()) as i32) != 0 {
                let moved: *mut Json = copy(app().sel.get());
                if drag_kitchen_item(
                    moved,
                    sub(b, a),
                    app().drag_ctrl.get(),
                    app().drag_shift.get(),
                ) {
                    setxy(app().sel.get(), xy(moved));
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "There is not enough room here. Hold Ctrl to move freely."
                    ));
                }
                drop(moved);
            } else if selection_count() == 1
                && app().handle.get() >= DIM_GRIP
                && app().handle.get() <= DIM_ADD_GRIP
                && strcmp(
                    entity_group(p, app().sel.get()),
                    c"dimensions".as_ptr().cast_mut(),
                ) == 0
            {
                if dim_drag(app().sel.get(), app().handle.get(), sub(b, a), b, false) {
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
                            app().sel.get(),
                            sub(b, a),
                            if app().handle.get() == GRIP_MOVE {
                                0
                            } else {
                                app().handle.get()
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
                    if draw_wall(q[i as usize], q[((i + 1) % 4) as usize], EXTERIOR, 0).is_null() {
                        ok = false;
                    }
                    i += 1;
                }
            }
        } else {
            ok = (draw_wall(a, b, t, app().variant.get()) != (null_mut::<c_void>() as *mut Json));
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
            ..Default::default()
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
            (app().drag_ctrl.get() as i32) != 0 || (keydown(17) as i32) != 0,
            app().press_alt.get(),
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
        o = new_run(p, l, kinds[(t - COLD) as usize], pts, false);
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
    let w: *mut Json = if app().tool.get() == PLACE {
        null_mut::<Json>()
    } else {
        nearest_wall(
            pos,
            fmax(14.0f64 / fmax(0.05f64, tool_zoom()), 8.0f64),
            null_mut::<Json>(),
        )
    };
    let t: i32 = app().tool.get();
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
            ..Default::default()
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
    if t == PLACE && !app().item.get().is_null() {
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
        let mut f: Form = Form::default();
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
    app().press_button.set(0u32);
    app().chorded.set(false);
    app().chain_press.set({
        let value = {
            let value = false;
            app().chain_placed.set(value);
            value
        };
        app().chain_next.set(value);
        value
    });
    app().suppress_double.set({
        let value = {
            let value = false;
            app().double_wall.set(value);
            value
        };
        app().deselected.set(value);
        value
    });
    app().model_hover.set(false);
    {
        let value = null_mut::<Json>();
        app().region_drag.update(|mut state| {
            state.wall = value;
            state
        });
    };
    app().alternate_camera.set(false);
    if solar_drag(app().drag_nav.get()) {
        drop(app().render_preview.get());
        app().render_preview.set(null_mut::<Json>());
        app().drag_nav.set(0);
    }
    if dim_tool(app().variant.get()) {
        unset(app().tool_options.get(), c"a".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"b".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"c".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"cursor".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"press".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"start".as_ptr().cast_mut());
    }
    if (note_sketch() as i32) != 0 || (note_body(app().variant.get()) as i32) != 0 {
        unset(app().tool_options.get(), c"attach".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"press".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"from".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"room".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"group".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"target".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"a".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"second".as_ptr().cast_mut());
    }
    drop(app().arc_track.get());
    app().arc_track.set(null_mut::<Json>());
    if app().variant.get() == CAD_STRETCH {
        unset(app().tool_options.get(), c"a".as_ptr().cast_mut());
        unset(app().tool_options.get(), c"b".as_ptr().cast_mut());
    }
    if app().variant.get() == ARC_TOOL {
        unset(app().tool_options.get(), c"clicks".as_ptr().cast_mut());
    }
    app().bending.set(false);
    {
        let value = {
            let value = false;
            app().resume_tool.set(value);
            value
        };
        app().paste.update(|mut state| {
            state.placed = value;
            state
        });
    };
    app().marquee.set({
        let value = {
            let value = {
                let value = 0;
                app().copy_mode.set(value);
                value
            };
            app().edit_step.set(value);
            value
        };
        app().edit_mode.set(value);
        value
    });
    app().drag_copy.set({
        let value = {
            let value = false;
            app().drag_shift.set(value);
            value
        };
        app().drag_ctrl.set(value);
        value
    });
    app().snap_active.set(false);
    drop(app().sketch.get());
    app().sketch.set(null_mut::<Json>());
    drop(app().draft_path.get());
    app().draft_path.set(null_mut::<Json>());
    app().walk_click_valid.set(false);
    app().drag.set(0);
    app().chain.set(false);
    reset_wiring();
    app().clear_typed();
    app().handle.set(0);
    if GetCapture() == app().canvas.get() || GetCapture() == app().gl.get() {
        ReleaseCapture();
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn pointer_motion(raw: V, keys: u64) {
    if app().view.get() == PLAN_VIEW
        && (note_body(app().variant.get()) as i32) != 0
        && app().edit_mode.get() == 0
    {
        note_motion(raw, keys);
        return;
    }
    if app().view.get() == PLAN_VIEW
        && (dim_tool(app().variant.get()) as i32) != 0
        && app().edit_mode.get() == 0
    {
        app().end.set(dim_motion(raw, keys));
        return;
    }
    if app().edit_mode.get() == ZOOM_REGION
        || (((opening_tool() as i32) != 0 || app().variant.get() == WALL_REGION)
            && app().edit_mode.get() == 0)
    {
        app().snap_active.set(false);
        app().end.set(raw);
        return;
    }
    app()
        .drag_ctrl
        .set((keys & 8u64) != 0u64 || (keydown(17) as i32) != 0);
    app()
        .drag_shift
        .set((keys & 4u64) != 0u64 || (keydown(16) as i32) != 0);
    let drawing_path: bool = app().tool.get() == WALK_PATH && app().edit_mode.get() == 0;
    if ((drawing_path as i32) != 0
        || (app().tool.get() == SELECT_TOOL
            && app().handle.get() >= 100
            && app().handle.get() < DIM_GRIP
            && !get(app().sel.get(), c"points".as_ptr().cast_mut()).is_null()
            && !get(app().sel.get(), c"speed".as_ptr().cast_mut()).is_null()
            && selection_count() == 1))
    {
        let points: *mut Json = get(
            if (drawing_path as i32) != 0 {
                app().draft_path.get()
            } else {
                app().sel.get()
            },
            c"points".as_ptr().cast_mut(),
        );
        let index: i32 = (app().handle.get() - 100) / 2;
        let anchor: *mut Json = (if (drawing_path as i32) != 0 {
            at(points, count(points) - 1)
        } else {
            (if (app().handle.get() % 2) != 0 {
                null_mut::<Json>()
            } else {
                at(points, if index != 0 { (index - 1) } else { 1 })
            })
        });
        let keep: V = app().start.get();
        if !anchor.is_null() {
            app().start.set(xy(anchor));
        }
        app().end.set(snap_position(
            raw,
            !anchor.is_null() && !app().drag_shift.get(),
            app().drag_ctrl.get(),
            (drawing_path as i32) != 0 || (keydown(83) as i32) != 0,
            false,
        ));
        app().start.set(keep);
        return;
    }
    if app().variant.get() >= CAM_PLACE
        && app().variant.get() <= CAM_WALL
        && app().edit_mode.get() == 0
    {
        app().end.set(snap_position(
            raw,
            !app().drag_shift.get() && app().drag.get() == 1,
            app().drag_ctrl.get(),
            true,
            false,
        ));
        return;
    }
    if app().tool.get() == SELECT_TOOL
        && selection_count() == 1
        && !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null()
        && !get(app().sel.get(), c"target".as_ptr().cast_mut()).is_null()
        && app().drag.get() != 0
        && app().marquee.get() == 0
    {
        app().snap_active.set(false);
        if app().handle.get() == 1 || app().handle.get() == 2 {
            let s: *mut Json = get(app().sel.get(), c"section".as_ptr().cast_mut());
            let keep: V = app().start.get();
            app().start.set(if !s.is_null() {
                pt(
                    s,
                    if app().handle.get() == 1 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                )
            } else {
                camera_xz(
                    app().sel.get(),
                    if app().handle.get() == 1 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    },
                )
            });
            app().end.set(snap_position(
                raw,
                !app().drag_shift.get(),
                app().drag_ctrl.get(),
                (s != (null_mut::<c_void>() as *mut Json) || (keydown(83) as i32) != 0),
                false,
            ));
            app().start.set(keep);
        } else if app().handle.get() == GRIP_ROTATE {
            app().end.set(raw);
        } else {
            app().end.set(add(
                app().start.get(),
                snap_position(
                    sub(raw, app().start.get()),
                    false,
                    app().drag_ctrl.get(),
                    true,
                    false,
                ),
            ));
        }
        return;
    }
    let wall: bool = app().tool.get() == SELECT_TOOL
        && selection_count() == 1
        && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
        && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
        && find_id(
            get(plan(), c"walls".as_ptr().cast_mut()),
            id(app().sel.get()),
        ) == app().sel.get();
    if app().tool.get() == SELECT_TOOL
        && (app().handle.get() == GRIP_NOTE_TIP
            || app().handle.get() >= LEADER_GRIP
            || app().handle.get() == DIM_ADD_GRIP)
    {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        ));
    } else if (wall as i32) != 0 && (app().handle.get() == 1 || app().handle.get() == 2) {
        let original: V = app().start.get();
        app().start.set(pt(
            app().sel.get(),
            if app().handle.get() == 1 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
        ));
        let target: V = snap_position(
            raw,
            true,
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        );
        app().start.set(original);
        app().end.set(wall_joint_target(
            app().sel.get(),
            (app().handle.get() == 2) as i32,
            target,
            app().drag_ctrl.get(),
        ));
        if app().snap_active.get() {
            app().snapped.set(app().end.get());
        }
    } else if (wall as i32) != 0
        && (app().handle.get() == 0 || app().handle.get() == GRIP_MOVE)
        && app().marquee.get() == 0
        && !app().drag_copy.get()
    {
        app().snap_active.set(false);
        app().end.set(add(
            app().start.get(),
            wall_move_delta(
                app().sel.get(),
                sub(raw, app().start.get()),
                app().drag_ctrl.get(),
                keydown(18),
                app().drag_shift.get(),
            ),
        ));
    } else if app().tool.get() == SELECT_TOOL
        && app().handle.get() == GRIP_EDGE
        && (is(
            app().sel.get(),
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (cad_selected(app().sel.get()) as i32) != 0
    {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            false,
        ));
    } else if app().tool.get() == SELECT_TOOL && app().handle.get() == GRIP_SITE_REFERENCE {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            false,
        ));
    } else if app().tool.get() == SELECT_TOOL
        && (app().handle.get() == 0
            || app().handle.get() >= DIM_LABEL_GRIP
            || (app().handle.get() >= 100 && !run_info(app().sel.get()).is_null())
            || (app().handle.get() >= GRIP_MOVE && app().handle.get() < GRIP_END))
    {
        app().end.set(raw);
        app().snap_active.set(false);
        if (app().handle.get() == GRIP_MOVE || app().handle.get() == 0)
            && app().marquee.get() == 0
            && !app().sel.get().is_null()
            && (selection_count() > 1 || (app().drag_copy.get() as i32) != 0)
            && !app().drag_ctrl.get()
            && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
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
            let delta: V = sub(raw, app().start.get());
            app().end.set(add(
                app().start.get(),
                mul(v(round(delta.x / grid), round(delta.y / grid)), grid),
            ));
        }
    } else {
        app().end.set(snap_position(
            raw,
            app().tool.get() != SELECT_TOOL
                && !(app().tool.get() == STAIR && app().stair_kind.get() == 7),
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        ));
    }
    if app().variant.get() == GABLE_LINE {
        app().end.set(gable_target(
            app().start.get(),
            app().end.get(),
            app().drag_ctrl.get(),
        ));
        if app().snap_active.get() {
            app().snapped.set(app().end.get());
        }
    }
}

unsafe fn context_click() {
    let mut hit: *mut Json = pick_frame_member(app().mouse.get(), pick(app().mouse.get()));
    if hit.is_null() {
        hit = room_at_point(app().mouse.get());
    }
    let already_selected: bool = !hit.is_null() && (selected(hit) as i32) != 0;
    if !hit.is_null() {
        app().have_click.set(true);
        app().last_click.set(app().mouse.get());
        if !already_selected {
            select_one(hit);
            if !get(hit, c"curve".as_ptr().cast_mut()).is_null() {
                select_curve(hit);
            }
            app().context_selection.set(true);
        }
    }
    update_ui();
    redraw();
    if (is(
        app().prefs.get(),
        c"contextMenus".as_ptr().cast_mut(),
        c"off".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (!hit.is_null()
            && !already_selected
            && (is(
                app().prefs.get(),
                c"contextMenus".as_ptr().cast_mut(),
                c"twice".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        update_ui();
        return;
    }
    let menu: *mut c_void = CreatePopupMenu();
    if !hit.is_null() && !app().sel.get().is_null() {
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
            app().sel.get(),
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
            (0 | (if app().zoom_count.get() != 0 { 0 } else { 1 })) as u32,
            ZOOM_BACK as u64,
            wide_ptr!("Undo Zoom"),
        );
    }
    if room_at(app().faces.as_ptr(), app().mouse.get()) >= 0 {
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
    let mut p: tagPOINT = tagPOINT::default();
    GetCursorPos(&raw mut p);
    native_popup(menu, 2u32, p.x, p.y, app().main.get());
    DestroyMenu(menu);
    return;
}

/* A right press stays undecided until it moves past the tool's drag threshold.
Losing it must leave any drawing that preceded the press alone. */

#[no_mangle]
pub unsafe extern "C" fn abort_pointer() {
    app().chorded.set(false);
    if app().drag.get() == 0 {
        return;
    }
    if app().drag.get() == 4 || app().drag.get() == 2 {
        app().drag.set(0);
        if GetCapture() == app().canvas.get() || GetCapture() == app().gl.get() {
            ReleaseCapture();
        }
    } else {
        cancel_drag();
    }
    update_ui();
    redraw();
}

unsafe fn chord_cancel() {
    let keep: bool = (app().drag.get() == 1
        && ((app().press_moved.get() as i32) != 0 || app().press_button.get() == 2u32))
        || app().edit_mode.get() != 0
        || app().copy_mode.get() != 0
        || (app().bending.get() as i32) != 0;
    cancel_drag();
    if !keep {
        select_one(null_mut::<Json>());
    }
    app().chorded.set(true);
    update_ui();
    redraw();
}

/* Use the same live drawing state on mouse moves and on modifier changes.
A click-to-click tool can have a draft even when no button is down. */

unsafe fn tool_hover(pixel: V, keys: u64) {
    let t: i32 = app().tool.get();
    if app().edit_mode.get() == POSITION_PASTE && app().drag.get() == 0 {
        hover_paste(
            app().mouse.get(),
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
    } else if t == PAINT_TOOL && app().drag.get() == 0 {
        app().snap_active.set(false);
        paint_motion(app().mouse.get(), pixel);
    } else if ((note_sketch() as i32) != 0
        || (note_body(app().variant.get()) as i32) != 0
        || app().variant.get() == NOTE_POINT
        || app().variant.get() == NOTE_MARK
        || app().variant.get() == NOTE_LIST)
        && (app().drag.get() == 0 || app().drag.get() == DRAG_NOTE)
        && app().edit_mode.get() == 0
        && app().view.get() == PLAN_VIEW
    {
        note_motion(app().mouse.get(), keys);
    } else if (dim_tool(app().variant.get()) as i32) != 0
        && app().drag.get() == 0
        && app().edit_mode.get() == 0
        && app().view.get() == PLAN_VIEW
    {
        app().end.set(dim_motion(app().mouse.get(), keys));
    } else if (cad_picking() as i32) != 0 && app().drag.get() == 0 {
        cad_edit_motion(app().mouse.get(), keys);
    } else if (t == WALK_PATH || app().variant.get() == WALL_REGION)
        && app().drag.get() == 0
        && app().edit_mode.get() == 0
    {
        pointer_motion(app().mouse.get(), keys);
    } else if (cad_drawing() as i32) != 0 && (app().drag.get() == 0 || app().drag.get() == DRAG_CAD)
    {
        cad_hover(app().mouse.get(), keys);
    } else if (run_drawing() as i32) != 0 && (app().drag.get() == 0 || app().drag.get() == DRAG_RUN)
    {
        run_motion(app().mouse.get(), keys);
    } else if (site_sketch() as i32) != 0
        && (app().drag.get() == 0 || app().drag.get() == DRAG_SITE)
    {
        site_motion(app().mouse.get(), keys);
    } else if app().drag.get() == 0 && !app().chain.get() {
        app().snap_active.set(false);
        if t != SELECT_TOOL
            && !opening_tool()
            && app().view.get() == PLAN_VIEW
            && (option(app().prefs.get(), c"showSnap".as_ptr().cast_mut(), true) as i32) != 0
        {
            snap(app().mouse.get(), false);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pointer_modifiers() {
    if app().view.get() != PLAN_VIEW
        || (app().chorded.get() as i32) != 0
        || app().drag.get() == 2
        || app().drag.get() == 3
        || app().drag.get() == 4
    {
        return;
    }
    if app().drag.get() == 1 || (app().chain.get() as i32) != 0 {
        pointer_motion(app().mouse.get(), 0u64);
    } else if app().drag.get() == 0
        && app().edit_mode.get() != POSITION_PASTE
        && (app().tool.get() == SELECT_TOOL || (opening_tool() as i32) != 0)
    {
        return;
    }
    tool_hover(app().last.get(), 0u64);
    status();
    redraw();
}

unsafe fn wall_gesture() -> bool {
    return (drawing_wall() as i32) != 0
        && app().variant.get() != WALL_REGION
        && app().variant.get() != WALL_HATCH
        && !app().bending.get()
        && app().sketch_done.get().is_none();
}

unsafe fn chain_tool() -> bool {
    return ((wall_gesture() as i32) != 0
        && !(app().variant.get() >= CURVE_EXT && app().variant.get() <= CURVE_PONY));
}

unsafe fn end_selection() -> bool {
    if app().sel.get().is_null()
        || app().tool.get() == SELECT_TOOL
        || (app().chain.get() as i32) != 0
    {
        return false;
    }
    let wall: bool = wall_gesture();
    if !wall && !app().context_selection.get() {
        return false;
    }
    let hit: *mut Json = pick_plan(app().mouse.get(), wall, true);
    if !hit.is_null() && (wall as i32) != 0 {
        return false;
    }
    select_one(null_mut::<Json>());
    update_ui();
    redraw();
    app().deselected.set(hit.is_null());
    return hit.is_null();
}

unsafe fn start_wall_press(right: bool) {
    app().chain_press.set(app().chain.get());
    app().chain_next.set(
        (chain_tool() as i32) != 0
            && ((app().chain.get() as i32) != 0
                || (app().press_alt.get() as i32) != 0
                || (right as i32) != 0
                || app().variant.get() == DRAW_RAILING),
    );
    let raw: V = world(app().press_pixel.get());
    if !app().chain.get() {
        app().chain_placed.set(false);
        app().start.set(snap_position(
            raw,
            false,
            (app().press_keys.get() & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (app().press_keys.get() & 4u64) != 0 || (keydown(16) as i32) != 0,
        ));
        app().chain_start.set(app().start.get());
        app().end.set(app().start.get());
    } else {
        pointer_motion(raw, app().press_keys.get());
    }
}

unsafe fn minimum_wall_length(width: f64) -> f64 {
    return fmax(
        fmax(width / 2.0f64, 1.0f64),
        4.0f64 / fmax(tool_zoom(), 0.01f64),
    );
}

unsafe fn chain_end(mut end: V, exact: bool) {
    let continuous: bool = (app().chain.get() as i32) != 0 || (app().chain_next.get() as i32) != 0;
    let mut a: V = app().start.get();
    let rooms: i32 = app().faces.get().n;
    let width: f64 = drawing_width(app().tool.get(), app().variant.get());
    app().clear_typed();
    if !app().chain_placed.get() {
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
        app().chain.set(continuous);
        app().end.set(app().start.get());
        if exact {
            notice(wide_ptr!("Wall lengths must be at least one inch."));
        }
        return;
    }
    if !app().chain_placed.get() {
        app().chain_start.set(a);
    }
    if !wall_covered(
        a,
        end,
        drawing_kind(app().tool.get(), app().variant.get()) == DIVIDER,
    ) {
        select_one(null_mut::<Json>());
        finish_line(a, end);
        if chain_tool() {
            select_one(null_mut::<Json>());
        }
    } else if !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            wide_ptr!("Another wall already covers that length."),
        );
    }
    let loop_: bool = dist(app().chain_start.get(), end) < 0.5f64;
    let closed: bool = (if app().variant.get() == DRAW_RAILING {
        (loop_ as i32)
    } else {
        ((((loop_ as i32) != 0 || app().faces.get().n > rooms)
            && (option(
                app().prefs.get(),
                c"stopWhenConnected".as_ptr().cast_mut(),
                true,
            ) as i32)
                != 0) as i32)
    }) != 0;
    app().chain.set((continuous as i32) != 0 && !closed);
    app().chain_placed.set(app().chain.get());
    app().start.set({
        let value = end;
        app().end.set(value);
        value
    });
    update_ui();
    redraw();
}

unsafe fn wall_release(pixel: V, keys: u64, right: bool) {
    let dragged: bool = dist(app().press_pixel.get(), pixel) > (ui_px(6) as f64);
    let dbl: bool = app().double_wall.get();
    app().double_wall.set(false);
    if (app().chain_press.get() as i32) != 0 || (app().chain.get() as i32) != 0 {
        app().suppress_double.set(true);
        pointer_motion(app().mouse.get(), keys);
        if !dragged && dist(app().start.get(), app().end.get()) < 0.01f64 {
            app().chain.set(false);
            app().chain_placed.set(false);
            app().clear_typed();
        } else {
            chain_end(app().end.get(), false);
        }
    } else if dragged {
        if chain_tool() {
            chain_end(app().end.get(), false);
        } else if dist(app().start.get(), app().end.get())
            >= minimum_wall_length(drawing_width(app().tool.get(), app().variant.get()))
        {
            select_one(null_mut::<Json>());
            finish_line(app().start.get(), app().end.get());
        }
    } else if !right && (app().chain_next.get() as i32) != 0 {
        app().chain.set(true);
        app().end.set(app().start.get());
        select_one(null_mut::<Json>());
    } else if !right {
        let w: *mut Json = pick_plan(app().mouse.get(), true, true);
        app().have_click.set(true);
        app().last_click.set(app().mouse.get());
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
    app().chain_press.set({
        let value = false;
        app().chain_next.set(value);
        value
    });
    update_ui();
    redraw();
}

#[no_mangle]
pub extern "C" fn screen_angle(a: V, b: V) -> f64 {
    let degrees: f64 = (atan2(a.y - b.y, b.x - a.x) * 180.0f64) / 3.141592653589793f64;
    return fmod(
        round((degrees + 360.0f64) * 1000.0f64) / 1000.0f64,
        360.0f64,
    );
}

unsafe fn release_wall_press() {
    app().drag.set(0);
    app().chain_press.set(false);
    app().clear_typed();
    if GetCapture() == app().canvas.get() {
        ReleaseCapture();
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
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
                let key: *mut i8 = keys[(2 * was + k) as usize];
                let prev: f64 = num((*e).values, key);
                pair[k as usize] = number(edits, key, prev);
                {
                    let place = &raw mut changed0;
                    *place = ((*place as i32)
                        | ((fabs(pair[k as usize] - prev) > 1e-10f64) as i32))
                        != 0;
                    *place
                };
            }
            k += 1;
        }
    }
    if changed0 {
        let mut q: V = v(pair[0], pair[1]);
        if was == 0 {
            q = add(
                start,
                rotate(
                    v(pair[0], 0.0f64),
                    ((-pair[1]) * 3.141592653589793f64) / 180.0f64,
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
                let key: *mut i8 = keys[k as usize];
                let active: bool = k / 2 == current;
                let value: f64 = if !h.is_null() && k / 2 == was {
                    pair[(k % 2) as usize]
                } else {
                    next[k as usize]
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
                app().prefs.get(),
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
    setstr(o, c"mode".as_ptr().cast_mut(), modes[mode as usize]);
    let mut e: LocationEdit = LocationEdit {
        values: o,
        start: *a,
        end: *b,
        cmd: cmd,
        mode: mode,
        ..Default::default()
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
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"distance".as_ptr().cast_mut(),
            label: wide_ptr!("Distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle from east"),
            type_: ANGLE_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Absolute X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Absolute Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"dx".as_ptr().cast_mut(),
            label: wide_ptr!("X from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: page,
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Y from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
        on_edit: Some(location_changed),
        ..Default::default()
    };
    e.ui = &raw mut ui;
    let ok: bool = inspect_settings(&raw mut ui);
    if !line && !point0 {
        setstr(
            app().prefs.get(),
            c"walls.enterCoordinates".as_ptr().cast_mut(),
            modes[e.mode as usize],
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
    if !chain_tool() || (app().drag.get() != 1 && !app().chain.get()) {
        return false;
    }
    let mut start: V = app().start.get();
    let mut b: V = app().end.get();
    if dist(start, b) < 0.5f64 {
        b = add(start, v(120.0f64, 0.0f64));
    }
    release_wall_press();
    if (enter_location(0, &raw mut start, &raw mut b) as i32) != 0 && dist(start, b) > 1e-06f64 {
        chain_end(b, true);
    }
    app().chain_next.set(false);
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn typed_length() {
    let mut len: f64 = 0.0;
    if (!read_field_number(
        app().typed.as_ptr().cast::<i8>(),
        DISTANCE,
        units(plan()),
        &raw mut len,
    ) || len <= 0.0f64)
    {
        app().clear_typed();
        notice(wide_ptr!("Enter a positive length, such as 12'6 or 3.2m."));
        return;
    }
    let dir: V = if dist(app().end.get(), app().start.get()) > 0.001f64 {
        unit(sub(app().end.get(), app().start.get()))
    } else {
        v(1.0f64, 0.0f64)
    };
    let end: V = add(app().start.get(), mul(dir, len));
    if chain_tool() {
        release_wall_press();
        chain_end(end, true);
        app().chain_next.set(false);
    } else {
        cancel_drag();
        finish_line(app().start.get(), end);
    }
}

#[no_mangle]
pub unsafe extern "C" fn process_pointer(mut msg: u32, keys: u64, pos: i64) {
    let h: *mut c_void = if app().view.get() == PLAN_VIEW {
        app().canvas.get()
    } else {
        app().gl.get()
    };
    let pixel: V = v(
        (((((pos as u64) & 65535u64) as u16) as i16) as i32) as f64,
        ((((((pos as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
    );
    if app().view.get() != PLAN_VIEW
        && msg == 513u32
        && (solar_drag(app().mouse_nav.get()) as i32) != 0
        && ((keys & 8u64) != 0 || (keydown(17) as i32) != 0)
    {
        place_sky_body(pixel);
        return;
    }
    if app().view.get() != PLAN_VIEW
        && app().variant.get() == WALL_REGION
        && (region_pointer(msg, pixel) as i32) != 0
    {
        return;
    }
    if app().view.get() != PLAN_VIEW && (section_pointer(msg, keys, pixel) as i32) != 0 {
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
        if app().view.get() == PLAN_VIEW {
            let now: u64 = GetTickCount64();
            if app().wheel_tick.get() == 0 || now - app().wheel_tick.get() > 600u64 {
                remember_zoom();
            }
            app().wheel_tick.set(now);
            app()
                .zoom
                .set(clamp(app().zoom.get() * factor, 0.002f64, 80.0f64));
            app()
                .center
                .set(add(app().center.get(), sub(before, world(at0))));
        } else if app().view.get() == WALK_VIEW {
            move_camera(if factor > 1.0f64 { 87 } else { 83 });
        } else {
            app()
                .distance
                .set(clamp(app().distance.get() / factor, 6.0f64, 10000000.0f64));
            app().camera_moved.set(true);
        }
        redraw();
        return;
    }
    app().mouse.set(world(pixel));
    let t: i32 = app().tool.get();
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
    if (buttons & (buttons - 1u32)) != 0 && (app().drag.get() != 0 || (down as i32) != 0) {
        if !app().chorded.get() {
            chord_cancel();
        }
        return;
    }
    if app().chorded.get() {
        if buttons == 0 || (down as i32) != 0 {
            app().chorded.set(false);
        }
        if !down {
            return;
        }
    }
    if app().drag.get() != 0
        && ((down as i32) != 0 || (msg == 512u32 && (buttons & app().press_button.get()) == 0))
    {
        abort_pointer();
    }
    if down {
        if msg == 515u32 && (app().deselected.get() as i32) != 0 {
            app().deselected.set(false);
            return;
        }
        if msg != 515u32 {
            app().suppress_double.set(false);
        }
        app().deselected.set(false);
        app().press_pixel.set(pixel);
        app().press_button.set(button);
        app().press_keys.set(keys);
        app().press_moved.set(false);
        app().press_alt.set(keydown(18));
        if msg == 516u32 && app().view.get() == PLAN_VIEW {
            SetFocus(h);
            if cad_picking() {
                set_tool(SELECT_TOOL);
                return;
            }
            if t == WIRE
                || (run_drawing() as i32) != 0
                || (dim_tool(app().variant.get()) as i32) != 0
                || (note_body(app().variant.get()) as i32) != 0
                || app().variant.get() == NOTE_LEADER
            {
                cancel_drag();
                update_ui();
                return;
            }
            if plane_pending() {
                tool_escape(false);
                return;
            }
            app().drag.set(4);
            app().last.set(pixel);
            SetCapture(h);
            return;
        }
    } else if (up as i32) != 0 && app().drag.get() != 0 && app().press_button.get() != button {
        chord_cancel();
        return;
    }
    if app().drag.get() != 0 && dist(pixel, app().press_pixel.get()) > (ui_px(3) as f64) {
        app().press_moved.set(true);
    }
    if app().drag.get() == 4 {
        let camera: bool = app().variant.get() >= CAM_PLACE && app().variant.get() <= CAM_WALL;
        let draws: bool =
            ((camera as i32) != 0 || (chain_tool() as i32) != 0) && app().edit_mode.get() == 0;
        if (draws as i32) != 0
            && dist(pixel, app().press_pixel.get())
                > (ui_px(if (camera as i32) != 0 { 4 } else { 6 }) as f64)
        {
            if camera {
                app().alternate_camera.set(true);
                app().start.set(snap(world(app().press_pixel.get()), false));
            } else {
                start_wall_press(true);
            }
            select_one(null_mut::<Json>());
            app().drag.set(1);
            pointer_motion(app().mouse.get(), keys);
        } else {
            if msg == 517u32 {
                app().drag.set(0);
                if GetCapture() == h {
                    ReleaseCapture();
                }
                if (draws as i32) != 0 || !app().press_moved.get() {
                    if app().edit_mode.get() != 0 {
                        edit_mode(0);
                    } else if (cad_drawing() as i32) != 0
                        && (!app().sketch.get().is_null()
                            || !app().arc_track.get().is_null()
                            || (app().variant.get() == CAD_STRETCH
                                && !get(app().tool_options.get(), c"a".as_ptr().cast_mut())
                                    .is_null()))
                    {
                        cad_finish();
                    } else if app().sketch_done.get().is_some() && !app().sketch.get().is_null() {
                        sketch_key(13);
                    } else if t == WALK_PATH && !app().draft_path.get().is_null() {
                        media_command(WALK_PATH);
                    } else if (app().chain.get() as i32) != 0
                        && (t == ROOM
                            || t == BEAM
                            || (frame_tool() as i32) != 0
                            || app().variant.get() == MOLD_LINE
                            || app().variant.get() == MOLD_PATH)
                    {
                        cancel_drag();
                    } else if app().chain.get() {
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
        let diff: V = sub(pixel, app().last.get());
        if camera_placement(app().tool.get()) {
            app().model_pixel.set(pixel);
            app().model_hover.set(true);
        }
        if app().drag.get() == 2 {
            if app().view.get() == PLAN_VIEW {
                app().center.set(sub(
                    app().center.get(),
                    mul(diff, 1.0f64 / app().zoom.get()),
                ));
            } else {
                nav_drag(2, diff);
            }
        } else if app().drag.get() == 3 {
            if dist(app().start.get(), pixel) > (ui_px(4) as f64)
                || dist(app().start.get(), app().last.get()) > (ui_px(4) as f64)
            {
                nav_drag(3, diff);
            }
        } else if app().drag.get() == 1 || (app().chain.get() as i32) != 0 {
            pointer_motion(app().mouse.get(), keys);
        }
        app().last.set(pixel);
        let marker: bool = app().snap_active.get();
        app().corner_hover.set(corner_tool());
        tool_hover(pixel, keys);
        if (app().model_hover.get() as i32) != 0
            || (app().bending.get() as i32) != 0
            || app().drag.get() != 0
            || (app().chain.get() as i32) != 0
            || t == PLACE
            || t == STAIR
            || t == WIRE
            || app().variant.get() == EL_AUTO_OUTLET
            || app().variant.get() == WALL_REGION
            || (opening_tool() as i32) != 0
            || app().variant.get() == FRAME_REF
            || app().edit_mode.get() == POSITION_PASTE
            || !app().draft_path.get().is_null()
            || !app().sketch.get().is_null()
            || !app().arc_track.get().is_null()
            || (dim_tool(app().variant.get()) as i32) != 0
            || (note_body(app().variant.get()) as i32) != 0
            || app().variant.get() == NOTE_POINT
            || app().variant.get() == NOTE_MARK
            || app().variant.get() == NOTE_LIST
            || app().variant.get() == CAM_WALL
            || app().variant.get() == CAD_INSERT_BLOCK
            || app().variant.get() == WALK_KEY_ADD
            || (plane_pending() as i32) != 0
            || (roof_placement() as i32) != 0
            || (app().crosshairs.get() as i32) != 0
            || (marker as i32) != 0
            || (app().snap_active.get() as i32) != 0
            || (app().corner_hover.get() as i32) != 0
            || (t == PAINT_TOOL && app().view.get() == PLAN_VIEW)
        {
            redraw();
        }
        status();
        return;
    }
    if msg == 514u32 || msg == 520u32 || msg == 517u32 {
        if app().drag.get() == 0 {
            return;
        }
        let drag: i32 = app().drag.get();
        if drag == 1
            && app().marquee.get() == 0
            && app().edit_mode.get() != ZOOM_REGION
            && ((app().press_moved.get() as i32) != 0
                || (app().chain_press.get() as i32) != 0
                || app().tool.get() == SELECT_TOOL
                || t == STAIR)
        {
            pointer_motion(app().mouse.get(), keys);
        }
        app().drag.set(0);
        ReleaseCapture();
        if drag == DRAG_NOTE {
            note_release(
                app().mouse.get(),
                keys,
                dist(app().press_pixel.get(), pixel) > (ui_px(6) as f64),
            );
            return;
        }
        if drag == DRAG_CAD {
            cad_release(
                app().mouse.get(),
                keys,
                dist(app().press_pixel.get(), pixel) > (ui_px(6) as f64),
            );
            return;
        }
        if drag == DRAG_SITE {
            if !app().sketch.get().is_null()
                && dist(app().press_pixel.get(), pixel) > (ui_px(6) as f64)
            {
                let n: i32 = count(app().sketch.get());
                site_vertex(app().mouse.get(), keys);
                if count(app().sketch.get()) > n
                    && (app().variant.get() == DRIVE || app().variant.get() == SIDEWALK)
                {
                    sketch_key(13);
                }
            }
            status();
            redraw();
            return;
        }
        if drag == DRAG_RUN {
            if app().press_moved.get() {
                run_click(app().mouse.get(), keys);
            }
            redraw();
            return;
        }
        if drag == DRAG_CONNECTION {
            wire_release(
                app().mouse.get(),
                ((keys | app().press_keys.get()) & 4u64) != 0u64 || (keydown(16) as i32) != 0,
                app().handle.get() == GRIP_CONNECT,
            );
            app().handle.set(0);
            return;
        }
        if drag == 3 && (solar_drag(app().drag_nav.get()) as i32) != 0 {
            nav_release();
            return;
        }
        if drag == 3 && msg == 514u32 && dist(pixel, app().start.get()) > (ui_px(4) as f64) {
            nav_release();
        }
        if (drag == 3
            && msg == 514u32
            && app().view.get() != PLAN_VIEW
            && dist(pixel, app().start.get()) <= (ui_px(4) as f64))
        {
            if nav_click(pixel.x as i32, pixel.y as i32) {
                return;
            }
            if app().variant.get() >= EL_OUTLET && app().variant.get() <= EL_ADD_LIGHT {
                device_3d(pixel.x as i32, pixel.y as i32, false);
                return;
            }
            if camera_placement(app().tool.get()) {
                model_place(pixel, false);
                return;
            }
            if (walker_view() as i32) != 0
                && app().tool.get() == SELECT_TOOL
                && app().variant.get() == 0
            {
                if !device_3d(pixel.x as i32, pixel.y as i32, true) {
                    walker_lock();
                }
                return;
            }
            if app().variant.get() == MOLD_REPLACE {
                let mut hit: PaintHit = zeroed::<PaintHit>();
                if view_surface(pixel.x as i32, pixel.y as i32, &raw mut hit) {
                    molding_hit(hit);
                }
                return;
            }
            if app().tool.get() == SELECT_TOOL && app().variant.get() == 0 && !walker_view() {
                model_selection(
                    pixel.x as i32,
                    pixel.y as i32,
                    (keys & ((4 | 8) as u64)) != 0u64,
                );
                return;
            }
        }
        if drag == 1 && (app().marquee.get() != 0 || app().edit_mode.get() == ZOOM_REGION) {
            if app().edit_mode.get() == ZOOM_REGION {
                let extent: V = sub(app().mouse.get(), app().start.get());
                remember_zoom();
                if fabs(extent.x) * tool_zoom() < 6.0f64 || fabs(extent.y) * tool_zoom() < 6.0f64 {
                    app()
                        .zoom
                        .set(clamp(app().zoom.get() * 2.0f64, 0.002f64, 80.0f64));
                    app().center.set(add(
                        app().center.get(),
                        sub(app().mouse.get(), world(pixel)),
                    ));
                } else {
                    app()
                        .center
                        .set(mul(add(app().start.get(), app().mouse.get()), 0.5f64));
                    app().zoom.set(clamp(
                        fmin(
                            (app().width.get() as f64) / fabs(extent.x),
                            (app().height.get() as f64) / fabs(extent.y),
                        ),
                        0.002f64,
                        80.0f64,
                    ));
                }
                edit_mode(0);
            } else if !app().press_moved.get() {
                let mut hit: *mut Json = pick(app().start.get());
                if hit.is_null() {
                    hit = room_at_point(app().start.get());
                }
                if app().marquee.get() == 3 {
                    select_one(hit);
                } else if !hit.is_null() && (app().marquee.get() == 2 || !selected(hit)) {
                    toggle_selection(hit);
                }
            } else {
                marquee_select(
                    app().start.get(),
                    app().mouse.get(),
                    if app().marquee.get() == 3 {
                        0
                    } else {
                        app().marquee.get()
                    },
                );
            }
            app().marquee.set(0);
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
                app().start.get(),
                app().end.as_ptr(),
            )) {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ));
            }
            redraw();
            return;
        }
        if drag == 1 {
            if t == SELECT_TOOL && !app().press_moved.get() {
                app().drag_copy.set(false);
                if (app().handle.get() >= DIM_LABEL_GRIP
                    && app().handle.get() < DIM_ROTATE_GRIP
                    && (measure_click(app().start.get()) as i32) != 0)
                {
                    return;
                }
                redraw();
                return;
            }
            let end: V = app().end.get();
            if (((frame_tool() as i32) != 0
                || app().variant.get() == MOLD_LINE
                || app().variant.get() == MOLD_PATH)
                && dist(pixel, app().press_pixel.get()) < (ui_px(6) as f64))
            {
                app().chain.set(true);
                status();
                redraw();
                return;
            }
            if app().variant.get() == 0
                && ((t == BEAM && dist(app().start.get(), end) < 12.0f64)
                    || (t == ROOM
                        && (fabs(app().start.get().x - end.x) < 12.0f64
                            || fabs(app().start.get().y - end.y) < 12.0f64)))
            {
                app().chain.set(true);
                status();
                redraw();
                return;
            }
            if app().sketch_done.get().is_none()
                && t != SELECT_TOOL
                && t != STAIR
                && dist(app().start.get(), end) < 0.5f64
                && (app().variant.get() < COUNTER_DRAW || app().variant.get() > SPLASH_DRAW)
                && app().variant.get() != WALL_REGION
                && app().variant.get() != SKY_LIGHT
                && app().variant.get() != ROOF_HOLE
                && app().variant.get() != ROOF_PLANE
                && app().variant.get() != CEILING_PLANE
                && app().variant.get() != GABLE_LINE
                && !site_shape_tool(app().variant.get())
                && app().variant.get() != LINE_TOOL
                && app().variant.get() != CAD_ARROW
                && app().variant.get() != CAD_GUIDE
                && app().variant.get() != ARC_TOOL
                && app().variant.get() != CAM_WALL
                && !note_body(app().variant.get())
                && !dim_tool(app().variant.get())
            {
                select_one(pick(app().mouse.get()));
                update_ui();
            } else {
                finish_line(app().start.get(), end);
            }
            app().alternate_camera.set(false);
            app().chain.set(false);
            app().start.set({
                let value = end;
                app().end.set(value);
                value
            });
            app().clear_typed();
        }
        redraw();
        return;
    }
    SetFocus(h);
    app().last.set(pixel);
    if ((t == BEAM && app().variant.get() == 0)
        || (frame_tool() as i32) != 0
        || app().variant.get() == MOLD_LINE
        || app().variant.get() == MOLD_PATH)
        && app().view.get() == PLAN_VIEW
        && (app().chain.get() as i32) != 0
        && msg == 513u32
    {
        pointer_motion(app().mouse.get(), keys);
        app().chain.set(false);
        app().clear_typed();
        finish_line(app().start.get(), app().end.get());
        status();
        redraw();
        return;
    }
    if t == ROOM
        && app().variant.get() == 0
        && app().view.get() == PLAN_VIEW
        && (app().chain.get() as i32) != 0
        && msg == 513u32
    {
        let a: V = app().start.get();
        let b: V = snap(app().mouse.get(), false);
        app().chain.set(false);
        if fabs(a.x - b.x) >= 12.0f64 && fabs(a.y - b.y) >= 12.0f64 {
            finish_line(a, b);
        }
        redraw();
        return;
    }
    if msg == 513u32
        && app().edit_mode.get() == 0
        && app().view.get() == PLAN_VIEW
        && (end_selection() as i32) != 0
    {
        return;
    }
    if msg == 513u32 && app().edit_mode.get() != 0 {
        if edit_click(app().mouse.get()) {
            return;
        }
        if app().edit_mode.get() == PAN_TOOL || app().edit_mode.get() == ZOOM_REGION {
            remember_zoom();
            app().drag.set(if app().edit_mode.get() == PAN_TOOL {
                2
            } else {
                1
            });
            app().start.set({
                let value = app().mouse.get();
                app().end.set(value);
                value
            });
            SetCapture(h);
            return;
        }
    }
    if t == PAINT_TOOL && msg == 513u32 {
        if app().view.get() != PLAN_VIEW {
            paint_model_hit(pixel.x as i32, pixel.y as i32);
        } else {
            paint_click(app().mouse.get());
        }
        return;
    }
    if msg == 519u32 || app().view.get() != PLAN_VIEW {
        if msg == 515u32
            && !walker_view()
            && app().tool.get() == SELECT_TOOL
            && app().variant.get() == 0
        {
            if model_selection(pixel.x as i32, pixel.y as i32, false) {
                properties(SPEC);
            }
            return;
        }
        if app().view.get() == PLAN_VIEW {
            remember_zoom();
        }
        if app().view.get() != PLAN_VIEW {
            nav_press(msg);
            app().start.set(pixel);
        }
        app().drag.set(if msg == 519u32 { 2 } else { 3 });
        SetCapture(h);
        return;
    }
    if note_sketch() {
        if msg == 515u32 && app().variant.get() == NOTE_LEADER && !app().sketch.get().is_null() {
            note_press(app().mouse.get(), keys);
        } else if msg == 515u32 {
            sketch_key(13);
        } else if msg == 513u32 {
            note_press(app().mouse.get(), keys);
        }
        return;
    }
    if note_body(app().variant.get()) {
        if (msg == 513u32
            || (msg == 515u32
                && !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()))
            && !note_click(app().mouse.get())
        {
            app().start.set({
                let value = pt(app().tool_options.get(), c"from".as_ptr().cast_mut());
                app().end.set(value);
                value
            });
            select_one(null_mut::<Json>());
            app().drag.set(1);
            SetCapture(h);
            redraw();
        }
        return;
    }
    if dim_tool(app().variant.get()) {
        if msg == 513u32 && !dim_click(app().mouse.get()) {
            app().start.set({
                let value = pt(app().tool_options.get(), c"press".as_ptr().cast_mut());
                app().end.set(value);
                value
            });
            select_one(null_mut::<Json>());
            app().drag.set(1);
            SetCapture(h);
            redraw();
        }
        return;
    }
    if cad_drawing() {
        if msg == 515u32 && app().variant.get() != ARC_TOOL {
            cad_finish();
        } else if msg == 513u32 {
            cad_press(app().mouse.get(), keys);
        }
        return;
    }
    if run_drawing() {
        if msg == 515u32 {
            cancel_drag();
            status();
        } else if msg == 513u32 {
            let first: bool = app().sketch.get().is_null();
            run_click(app().mouse.get(), keys);
            if (first as i32) != 0 && !app().sketch.get().is_null() {
                app().drag.set(DRAG_RUN);
                SetCapture(h);
            }
        }
        return;
    }
    if site_sketch() {
        if msg == 515u32 {
            sketch_key(13);
        } else if msg == 513u32 {
            site_vertex(app().mouse.get(), keys);
            if !app().sketch.get().is_null() {
                app().drag.set(DRAG_SITE);
                SetCapture(h);
            }
        }
        status();
        redraw();
        return;
    }
    if app().sketch_done.get().is_some() && !app().sketch.get().is_null() {
        if msg == 515u32 || msg == 516u32 {
            sketch_key(13);
            return;
        }
        if msg == 513u32 {
            sketch_point(snap(app().mouse.get(), true));
            return;
        }
    }
    if app().variant.get() == GABLE_LINE && msg == 513u32 {
        app()
            .drag_ctrl
            .set((keys & 8u64) != 0u64 || (keydown(17) as i32) != 0);
    }
    if app().variant.get() != 0
        && msg == 513u32
        && (extra_click(
            if (plane_pending() as i32) != 0
                || app().variant.get() == DORMER
                || app().variant.get() == FLOAT_DORMER
                || app().variant.get() == FRAME_REF
            {
                snap_position(
                    app().mouse.get(),
                    false,
                    (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0,
                    keydown(83),
                    false,
                )
            } else {
                app().mouse.get()
            },
        ) as i32)
            != 0
    {
        return;
    }
    if t == WALK_PATH {
        if msg == 513u32 {
            pointer_motion(app().mouse.get(), keys);
            let n: i32 = count(get(app().draft_path.get(), c"points".as_ptr().cast_mut()));
            if n == 0
                || !app().walk_click_valid.get()
                || dist(app().mouse.get(), app().last_walk_click.get()) * tool_zoom() >= 8.0f64
            {
                walk_click(app().end.get());
                if count(get(app().draft_path.get(), c"points".as_ptr().cast_mut())) > n {
                    app().last_walk_click.set(app().mouse.get());
                    app().walk_click_valid.set(true);
                }
            }
        } else if msg == 515u32
            && count(get(app().draft_path.get(), c"points".as_ptr().cast_mut())) >= 2
        {
            media_command(WALK_PATH);
        }
        return;
    }
    if msg == 515u32 {
        if wall_gesture() {
            if (app().chain.get() as i32) != 0 || (app().suppress_double.get() as i32) != 0 {
                cancel_drag();
                return;
            }
            app().double_wall.set(true);
            msg = 513u32;
        } else {
            cancel_drag();
            select_one(pick_frame_member(
                app().mouse.get(),
                pick(app().mouse.get()),
            ));
            if (is(
                app().sel.get(),
                c"kind".as_ptr().cast_mut(),
                c"text".as_ptr().cast_mut(),
            ) as i32)
                != 0
                && (note_inline(app().sel.get()) as i32) != 0
            {
                return;
            }
            if (app().sel.get().is_null()
                && (room_specification(
                    null_mut::<Json>(),
                    room_at(app().faces.as_ptr(), app().mouse.get()),
                ) as i32)
                    != 0)
            {
                return;
            }
            properties(SPEC);
            return;
        }
    }
    if opening_tool() {
        let c: OpeningPlacement =
            opening_candidate(null_mut::<Json>(), app().mouse.get(), null_mut::<V>());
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
        app().start.set({
            let value = app().mouse.get();
            app().end.set(value);
            value
        });
        app().snap_active.set(false);
        app().drag.set(1);
        SetCapture(h);
        redraw();
        return;
    }
    if t == WIRE {
        app().handle.set(0);
        wire_click(
            app().mouse.get(),
            (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0,
        );
        if !app().wire_press.get().is_null() {
            app().drag.set(DRAG_CONNECTION);
            SetCapture(h);
        }
        return;
    }
    if t == PLACE || t == PAINT_TOOL || t == TEXT_TOOL || t == BREAK_TOOL || t == SITE_POINT {
        place_at(app().mouse.get());
        return;
    }
    app().handle.set(0);
    if t == SELECT_TOOL {
        let mut hit: *mut Json = pick(app().mouse.get());
        app().last_click.set(app().mouse.get());
        app().have_click.set(true);
        let mut grips: PlanGrips = plan_grips();
        let mut special: i32 = grip_hit(&raw mut grips, app().mouse.get());
        if special == 0 && selection_count() == 1 {
            special = dim_grip(app().sel.get(), app().mouse.get());
        }
        if special == 0 && selection_count() == 1 {
            special = ring_grip(editable_ring(app().sel.get()), app().mouse.get());
        }
        if special == GRIP_CONNECT {
            reset_wiring();
            app().wire_first.set({
                let value = {
                    let value = app().sel.get();
                    app().wire.set(value);
                    value
                };
                app().wire_press.set(value);
                value
            });
            app().handle.set(GRIP_CONNECT);
            app().drag.set(DRAG_CONNECTION);
            SetCapture(h);
            redraw();
            return;
        }
        if special == GRIP_CURVE_A || special == GRIP_CURVE_B {
            let mut c: CurveChain = CurveChain::default();
            if !curve_chain(plan(), app().sel.get(), &raw mut c) {
                return;
            }
            let last: bool = special == GRIP_CURVE_B;
            let part: i32 = if (last as i32) != 0 { (c.count - 1) } else { 0 };
            select_one(c.parts[part as usize]);
            special = if (last as i32) != (c.reverse[part as usize] as i32) {
                2
            } else {
                1
            };
        }
        if special == 0 && (keys & ((4 | 8) as u64)) != 0 {
            app().marquee.set(if (keys & 8u64) != 0 { 2 } else { 1 });
            app().drag.set(1);
            app().start.set({
                let value = app().mouse.get();
                app().end.set(value);
                value
            });
            SetCapture(h);
            return;
        }
        if app().copy_mode.get() != 0 && ((selected(hit) as i32) != 0 || special == GRIP_MOVE) {
            app().drag_copy.set(true);
            app().start.set({
                let value = app().mouse.get();
                app().end.set(value);
                value
            });
            app().drag.set(1);
            SetCapture(h);
            redraw();
            return;
        }
        let on_object: bool = !hit.is_null()
            && hit == app().sel.get()
            && strcmp(entity_group(plan(), hit), c"objects".as_ptr().cast_mut()) == 0;
        if special == 0 && !on_object && (measure_click(app().mouse.get()) as i32) != 0 {
            return;
        }
        app().handle.set(special);
        let mut grip_a: V = pt(app().sel.get(), c"a".as_ptr().cast_mut());
        let mut grip_b: V = pt(app().sel.get(), c"b".as_ptr().cast_mut());
        if app().handle.get() == 0
            && !app().dim_extensions.get()
            && selection_count() == 1
            && (!get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                || (frame_endpoints(app().sel.get(), &raw mut grip_a, &raw mut grip_b) as i32) != 0)
        {
            if (dist(app().mouse.get(), grip_a) * tool_zoom() < ((handle_radius() + 4) as f64)) {
                app().handle.set(1);
            } else if (dist(app().mouse.get(), grip_b) * tool_zoom()
                < ((handle_radius() + 4) as f64))
            {
                app().handle.set(2);
            }
        }
        if app().handle.get() == 0 && (!selected(hit) || selection_count() == 1) {
            hit = pick_frame_member(app().mouse.get(), hit);
        }
        if app().handle.get() == 0 && (selection_count() <= 1 || !selected(hit)) && !hit.is_null() {
            let corner: i32 = near_corner(&raw mut hit, app().mouse.get());
            if corner != 0 {
                select_one(hit);
                app().handle.set(corner);
            }
        }
        if app().handle.get() == 0
            && (hit.is_null()
                || (strcmp(entity_group(plan(), hit), c"roomTags".as_ptr().cast_mut()) == 0
                    && !room_label_hit(hit, app().mouse.get())))
        {
            app().marquee.set(3);
        } else if app().handle.get() == 0 && (!selected(hit) || selection_count() == 1) {
            select_one(hit);
        }
        if app().handle.get() == 0 && !get(hit, c"curve".as_ptr().cast_mut()).is_null() {
            select_curve(hit);
        }
        if app().handle.get() == 0
            && !hit.is_null()
            && hit == get(plan(), c"foundation".as_ptr().cast_mut())
            && selection_count() == 1
        {
            update_ui();
            redraw();
            return;
        }
        if selection_count() == 1 && !get(app().sel.get(), c"speed".as_ptr().cast_mut()).is_null() {
            let pts: *mut Json = get(app().sel.get(), c"points".as_ptr().cast_mut());
            let mut best: f64 = f64::INFINITY;
            {
                let mut i: i32 = 0;
                while i < count(pts) {
                    {
                        let gap: f64 = dist(xy(at(pts, i)), app().mouse.get());
                        if gap < best {
                            best = gap;
                            app().picked_frame.set(i);
                        }
                    }
                    i += 1;
                }
            }
        }
        app().start.set(app().mouse.get());
        update_ui();
        redraw();
    } else if wall_gesture() {
        start_wall_press(false);
    } else if app().variant.get() == WALL_REGION {
        app().snap_active.set(false);
        app().start.set(app().mouse.get());
        select_one(null_mut::<Json>());
    } else {
        if t == STAIR {
            app()
                .drag_ctrl
                .set((keys & 8u64) != 0u64 || (keydown(17) as i32) != 0);
        }
        app().start.set(snap_position(
            app().mouse.get(),
            false,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        ));
        select_one(null_mut::<Json>());
    }
    if !wall_gesture() {
        app().end.set(app().start.get());
    }
    app().drag.set(1);
    SetCapture(h);
    redraw();
}
