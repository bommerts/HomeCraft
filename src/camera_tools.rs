use crate::*;
fn view_aspect() -> f64 {
    return if app().width.get() != 0 && app().height.get() != 0 {
        ((app().width.get() as f64) / (app().height.get() as f64))
    } else {
        1.5f64
    };
}

#[no_mangle]
pub unsafe extern "C" fn camera_default_page(page: *mut u16) {
    let mut fields: [Setting; 23] = [
        Setting {
            page: wide_ptr!("Camera"),
            path: c"bumpWalls".as_ptr().cast_mut(),
            label: wide_ptr!("Stop at walls"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Camera"),
            path: c"alwaysShowActive".as_ptr().cast_mut(),
            label: wide_ptr!("Show active view in plan"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Camera"),
            path: c"eyeHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Eye height"),
            type_: DISTANCE,
            initial: 60.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Camera"),
            path: c"fov".as_ptr().cast_mut(),
            label: wide_ptr!("Field of view (degrees)"),
            type_: REAL_VALUE,
            initial: 55.0f64,
            min: 5.0f64,
            max: 150.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Camera"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -80i32 as f64,
            max: 80.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Camera"),
            path: c"cameraShadows".as_ptr().cast_mut(),
            label: wide_ptr!("Show shadows"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"floorFov".as_ptr().cast_mut(),
            label: wide_ptr!("Floor view angle (degrees)"),
            type_: REAL_VALUE,
            initial: 50.0f64,
            min: 5.0f64,
            max: 150.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"floorLower".as_ptr().cast_mut(),
            label: wide_ptr!("Show lower floors"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"floorPoche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill cut surfaces"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"orthoShadows".as_ptr().cast_mut(),
            label: wide_ptr!("Orthographic shadows"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"orthoFloorLower".as_ptr().cast_mut(),
            label: wide_ptr!("Lower floors in ortho"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Overviews"),
            path: c"orthoFloorPoche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill cuts in ortho"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"sectionPoche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill cut surfaces"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"sectionBackClip".as_ptr().cast_mut(),
            label: wide_ptr!("Back clip (0 for none)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"sectionClipSides".as_ptr().cast_mut(),
            label: wide_ptr!("Clip at line ends"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"sectionBackdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Backdrop"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"plan=Paper|custom=Custom color".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"sectionBackdropColor".as_ptr().cast_mut(),
            label: wide_ptr!("Custom color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ffffff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sections"),
            path: c"backClippedPoche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill back-clipped cuts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall elevations"),
            path: c"wallPoche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill cut surfaces"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall elevations"),
            path: c"wallBackdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Backdrop"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"plan=Paper|custom=Custom color".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall elevations"),
            path: c"wallBackdropColor".as_ptr().cast_mut(),
            label: wide_ptr!("Custom color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ffffff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walkthrough"),
            path: c"pathEyeHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Eye height"),
            type_: DISTANCE,
            initial: 60.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Walkthrough"),
            path: c"pathSpeed".as_ptr().cast_mut(),
            label: wide_ptr!("Speed (inches per second)"),
            type_: REAL_VALUE,
            initial: 36.0f64,
            min: 1.0f64,
            max: 2400.0f64,
            ..Default::default()
        },
    ];
    let d: *mut Json = camera_defaults(plan());
    let draft: *mut Json = if !d.is_null() { copy(d) } else { node(OBJECT) };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Camera and View Defaults"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 23]>() / size_of::<Setting>()) as i32),
        owner: null_mut::<c_void>(),
        initial_page: page,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(
            settings(plan()),
            c"cameraDefaults".as_ptr().cast_mut(),
            draft,
        );
        changed(true);
    } else {
        drop(draft);
    }
}

unsafe fn camera_values(c: *mut Json, e: *mut Json) {
    let s: *mut Json = get(c, c"section".as_ptr().cast_mut());
    let clip: *mut Json = get(s, c"clipY".as_ptr().cast_mut());
    let a: V = camera_xz(c, c"position".as_ptr().cast_mut());
    let b: V = camera_xz(c, c"target".as_ptr().cast_mut());
    let mut d: V = sub(b, a);
    let y: f64 = num(
        get(c, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let rise: f64 = num(
        get(c, c"target".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    ) - y;
    let l: *mut Json = find_id(
        get(plan(), c"levels".as_ptr().cast_mut()),
        text(c, c"levelId".as_ptr().cast_mut()),
    );
    setnum(
        e,
        c"eyeHeight".as_ptr().cast_mut(),
        y - num(l, c"elevation".as_ptr().cast_mut()),
    );
    setnum(e, c"_distance".as_ptr().cast_mut(), length(d));
    setnum(e, c"_pitch".as_ptr().cast_mut(), atan2(rise, length(d)));
    if !s.is_null() {
        d = mul(
            perp(vec(s)),
            (if num(s, c"look".as_ptr().cast_mut()) == (-1i32 as f64) {
                (-1i32)
            } else {
                1
            }) as f64,
        );
    }
    setnum(e, c"_angle".as_ptr().cast_mut(), atan2(-d.y, d.x));
    setnum(e, c"_width".as_ptr().cast_mut(), length(vec(s)));
    let mid: V = mul(
        add(
            pt(s, c"a".as_ptr().cast_mut()),
            pt(s, c"b".as_ptr().cast_mut()),
        ),
        0.5f64,
    );
    setnum(e, c"_centerX".as_ptr().cast_mut(), mid.x);
    setnum(e, c"_centerY".as_ptr().cast_mut(), mid.y);
    setbool(e, c"_clipY".as_ptr().cast_mut(), count(clip) == 2);
    setnum(
        e,
        c"_minY".as_ptr().cast_mut(),
        if count(clip) == 2 {
            (*at(clip, 0)).number
        } else {
            0.0f64
        },
    );
    setnum(
        e,
        c"_maxY".as_ptr().cast_mut(),
        if count(clip) == 2 {
            (*at(clip, 1)).number
        } else {
            96.0f64
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn camera_edit_fields(cam: *mut Json, edits: *mut Json) -> bool {
    let mut s: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    if (*text(edits, c"name".as_ptr().cast_mut())) == 0
        || num(edits, c"fov".as_ptr().cast_mut()) <= 0.0f64
    {
        return false;
    }
    if !s.is_null()
        && (flag(edits, c"_clipY".as_ptr().cast_mut()) as i32) != 0
        && num(edits, c"_minY".as_ptr().cast_mut()) >= num(edits, c"_maxY".as_ptr().cast_mut())
    {
        return false;
    }
    let old: V = camera_xz(cam, c"position".as_ptr().cast_mut());
    let old_height: f64 = num(
        get(cam, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let old_fov: f64 = num(cam, c"fov".as_ptr().cast_mut());
    let was_fit: bool = option(cam, c"fit".as_ptr().cast_mut(), true);
    let defaults: *mut Json = node(OBJECT);
    camera_values(cam, defaults);
    let rotate0: bool = fabs(
        num(edits, c"_angle".as_ptr().cast_mut()) - num(defaults, c"_angle".as_ptr().cast_mut()),
    ) > 1e-06f64;
    let h: f64 = num(edits, c"_angle".as_ptr().cast_mut());
    let d: V = v(cos(h), -sin(h));
    {
        let mut i: i32 = 0;
        while i < count(edits) {
            {
                let field0: *mut Json = at(edits, i);
                if (*(*field0).key.offset(0isize) as i32) != 95
                    && (!(strcmp((*field0).key, c"eyeHeight".as_ptr().cast_mut()) == 0)
                        || (is(
                            cam,
                            c"view".as_ptr().cast_mut(),
                            c"camera".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    put(cam, (*field0).key, copy(field0));
                }
            }
            i += 1;
        }
    }
    s = get(cam, c"section".as_ptr().cast_mut());
    if !get(cam, c"allFloors".as_ptr().cast_mut()).is_null()
        && !flag(cam, c"allFloors".as_ptr().cast_mut())
        && (*text(cam, c"levelId".as_ptr().cast_mut())) == 0
    {
        setstr(cam, c"levelId".as_ptr().cast_mut(), level_id());
    }
    if !s.is_null() {
        let current: V = mul(
            add(
                pt(s, c"a".as_ptr().cast_mut()),
                pt(s, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        let mid: V = v(
            number(edits, c"_centerX".as_ptr().cast_mut(), current.x),
            number(edits, c"_centerY".as_ptr().cast_mut(), current.y),
        );
        let width: f64 = number(edits, c"_width".as_ptr().cast_mut(), length(vec(s)));
        if (was_fit as i32) != 0 && fabs(num(cam, c"fov".as_ptr().cast_mut()) - old_fov) > 0.0001f64
        {
            setbool(cam, c"fit".as_ptr().cast_mut(), false);
        }
        if flag(edits, c"_clipY".as_ptr().cast_mut()) {
            let clip: *mut Json = put(s, c"clipY".as_ptr().cast_mut(), node(ARRAY));
            push_number(clip, num(edits, c"_minY".as_ptr().cast_mut()));
            push_number(clip, num(edits, c"_maxY".as_ptr().cast_mut()));
        } else {
            unset(s, c"clipY".as_ptr().cast_mut());
        }
        if (rotate0 as i32) != 0
            || fabs(length(vec(s)) - width) > 0.0001f64
            || dist(current, mid) > 0.0001f64
        {
            let extent = PlanRef::from_raw(cam).option(c"fit", true).then(|| {
                model_extent(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(plan()),
                )
            });
            let axis = mul(
                perp(d),
                if num(s, c"look".as_ptr().cast_mut()) == -1. {
                    1.
                } else {
                    -1.
                },
            );
            move_section(
                PlanEdit::from_raw(cam),
                mid,
                axis,
                fmax(1., width),
                view_aspect(),
                extent,
            );
        } else if option(cam, c"fit".as_ptr().cast_mut(), true) {
            let extent = model_extent(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            );
            fit_section_view(PlanEdit::from_raw(cam), extent, view_aspect());
        }
    } else {
        let l: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(cam, c"levelId".as_ptr().cast_mut()),
        );
        let y: f64 =
            num(l, c"elevation".as_ptr().cast_mut()) + num(edits, c"eyeHeight".as_ptr().cast_mut());
        let run: f64 = fmax(0.0001f64, num(edits, c"_distance".as_ptr().cast_mut()));
        let q: V = camera_xz(cam, c"position".as_ptr().cast_mut());
        camera_point(cam, c"position".as_ptr().cast_mut(), q, y);
        if dist(old, q) > 1e-05f64
            || fabs(
                num(edits, c"_pitch".as_ptr().cast_mut())
                    - num(defaults, c"_pitch".as_ptr().cast_mut()),
            ) > 1e-06f64
            || (rotate0 as i32) != 0
            || fabs(run - num(defaults, c"_distance".as_ptr().cast_mut())) > 0.0001f64
        {
            camera_point(
                cam,
                c"target".as_ptr().cast_mut(),
                add(q, mul(d, run)),
                y + tan(clamp(
                    num(edits, c"_pitch".as_ptr().cast_mut()),
                    -1.57079f64,
                    1.57079f64,
                )) * run,
            );
        } else {
            setnum(
                get(cam, c"target".as_ptr().cast_mut()),
                c"y".as_ptr().cast_mut(),
                (num(
                    get(cam, c"target".as_ptr().cast_mut()),
                    c"y".as_ptr().cast_mut(),
                ) + y)
                    - old_height,
            );
        }
    }
    drop(defaults);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CameraForm {
    pub initial: *mut Json,
    pub ui: *mut Inspector,
    pub height: f64,
    pub fit: bool,
}
unsafe extern "C" fn camera_controls(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let form: *mut CameraForm = context as *mut CameraForm;
    let draft: *mut Json = inspector_draft((*form).initial, changes);
    (*(*form).ui).validation_error = null_mut::<u16>();
    enable_inspector_field(
        h,
        c"backdropColor".as_ptr().cast_mut(),
        is(
            draft,
            c"backdrop".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        ),
    );
    enable_inspector_field(
        h,
        c"label".as_ptr().cast_mut(),
        !flag(draft, c"noLabel".as_ptr().cast_mut()),
    );
    if (*trim_field(draft, c"name".as_ptr().cast_mut())) == 0 {
        (*(*form).ui).validation_error = wide_ptr!("Enter a view name.");
    }
    if !get(draft, c"section".as_ptr().cast_mut()).is_null() {
        let clip: bool = flag(draft, c"_clipY".as_ptr().cast_mut());
        enable_inspector_field(h, c"_minY".as_ptr().cast_mut(), clip);
        enable_inspector_field(h, c"_maxY".as_ptr().cast_mut(), clip);
        if (clip as i32) != 0
            && num(draft, c"_minY".as_ptr().cast_mut()) >= num(draft, c"_maxY".as_ptr().cast_mut())
        {
            (*(*form).ui).validation_error = wide_ptr!("Enter a top elevation above the bottom.");
        }
        if fabs(num(draft, c"fov".as_ptr().cast_mut()) - (*form).height) > 1e-06f64 {
            setbool(draft, c"fit".as_ptr().cast_mut(), false);
            sync_inspector_field(
                h,
                (*form).initial,
                changes,
                draft,
                c"fit".as_ptr().cast_mut(),
            );
        } else if !(*form).fit && (flag(draft, c"fit".as_ptr().cast_mut()) as i32) != 0 {
            setnum(
                draft,
                c"fov".as_ptr().cast_mut(),
                num((*form).initial, c"fov".as_ptr().cast_mut()),
            );
            sync_inspector_field(
                h,
                (*form).initial,
                changes,
                draft,
                c"fov".as_ptr().cast_mut(),
            );
        }
        (*form).height = num(draft, c"fov".as_ptr().cast_mut());
        (*form).fit = option(draft, c"fit".as_ptr().cast_mut(), true);
    }
    drop(draft);
}

unsafe fn camera_dialog(c: *mut Json) -> bool {
    let draft: *mut Json = copy(c);
    let s: *mut Json = get(c, c"section".as_ptr().cast_mut());
    let ortho: bool = is(
        c,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    let walk: bool = is(
        c,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    );
    if (*text(c, c"name".as_ptr().cast_mut())) == 0 {
        setstr(
            draft,
            c"name".as_ptr().cast_mut(),
            if !s.is_null() {
                c"Section".as_ptr().cast_mut()
            } else {
                (if (walk as i32) != 0 {
                    c"Camera".as_ptr().cast_mut()
                } else {
                    c"Overview".as_ptr().cast_mut()
                })
            },
        );
    }
    unset(draft, c"notes".as_ptr().cast_mut());
    camera_values(c, draft);
    let look: *mut Json = copy(draft);
    render_specification(c, look, null_mut::<Json>());
    let mut f: [Setting; 40] = [Setting::default(); 40];
    let mut n: i32 = 0;
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"name".as_ptr().cast_mut(),
        label: wide_ptr!("Name"),
        type_: LABEL,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Plan label"),
        type_: LABEL,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"noLabel".as_ptr().cast_mut(),
        label: wide_ptr!("Hide label in plan"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    if !s.is_null() || (walk as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("View"),
            path: c"allFloors".as_ptr().cast_mut(),
            label: wide_ptr!("Marker on all floors"),
            type_: CHECK_BOX,
            initial: all_camera_floors(PlanRef::from_raw(c)) as i32 as f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"shadows".as_ptr().cast_mut(),
        label: wide_ptr!("Show shadows"),
        type_: CHECK_BOX,
        initial: (s.is_null() as i32) as f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"sunlight".as_ptr().cast_mut(),
        label: wide_ptr!("Sunlight"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"hideFacing".as_ptr().cast_mut(),
        label: wide_ptr!("Hide facing exterior walls"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"backdrop".as_ptr().cast_mut(),
        label: wide_ptr!("Background"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: if !s.is_null() {
            c"plan=Paper|custom=Custom color".as_ptr().cast_mut()
        } else {
            c"sky=Sky|plan=Paper|custom=Custom color"
                .as_ptr()
                .cast_mut()
        },
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("View"),
        path: c"backdropColor".as_ptr().cast_mut(),
        label: wide_ptr!("Custom color"),
        type_: HEX_COLOR,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"#ffffff".as_ptr().cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Position"),
        path: c"_angle".as_ptr().cast_mut(),
        label: wide_ptr!("Camera angle"),
        type_: DEGREES,
        initial: 0.0f64,
        min: -360i32 as f64,
        max: 360.0f64,
        ..Default::default()
    };
    if !s.is_null() {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_centerX".as_ptr().cast_mut(),
            label: wide_ptr!("Cut midpoint X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_centerY".as_ptr().cast_mut(),
            label: wide_ptr!("Cut midpoint Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
    }
    if s.is_null() {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"position.x".as_ptr().cast_mut(),
            label: wide_ptr!("Camera X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"position.z".as_ptr().cast_mut(),
            label: wide_ptr!("Camera Y in plan"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"eyeHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Height above floor"),
            type_: DISTANCE,
            initial: 60.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_distance".as_ptr().cast_mut(),
            label: wide_ptr!("Look distance in plan"),
            type_: POSITIVE,
            initial: 100.0f64,
            min: 1e-05f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"_pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -89.999f64,
            max: 89.999f64,
            ..Default::default()
        };
        if !ortho {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Position"),
                path: c"clipWithin".as_ptr().cast_mut(),
                label: wide_ptr!("Near clip distance"),
                type_: DISTANCE,
                initial: 2.0f64,
                min: 0.1f64,
                max: 12000.0f64,
                ..Default::default()
            };
        }
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = if (ortho as i32) != 0 {
        Setting {
            page: wide_ptr!("Position"),
            path: c"fov".as_ptr().cast_mut(),
            label: wide_ptr!("View height"),
            type_: POSITIVE,
            initial: 480.0f64,
            min: 1.0f64,
            max: 10000000.0f64,
            ..Default::default()
        }
    } else {
        Setting {
            page: wide_ptr!("Position"),
            path: c"fov".as_ptr().cast_mut(),
            label: wide_ptr!("Field of view (degrees)"),
            type_: REAL_VALUE,
            initial: 55.0f64,
            min: 5.0f64,
            max: 150.0f64,
            ..Default::default()
        }
    };
    if is(
        c,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"showLowerFloors".as_ptr().cast_mut(),
            label: wide_ptr!("Show lower floors"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    if !s.is_null()
        || (is(
            c,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Position"),
            path: c"poche".as_ptr().cast_mut(),
            label: wide_ptr!("Fill cut surfaces"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    if !s.is_null() {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"fit".as_ptr().cast_mut(),
            label: wide_ptr!("Fit model to window"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"section.backClip".as_ptr().cast_mut(),
            label: wide_ptr!("Back clip (0 for none)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"section.clipSides".as_ptr().cast_mut(),
            label: wide_ptr!("Clip at line ends"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"_width".as_ptr().cast_mut(),
            label: wide_ptr!("Cut line length"),
            type_: POSITIVE,
            initial: 240.0f64,
            min: 1.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"_clipY".as_ptr().cast_mut(),
            label: wide_ptr!("Limit elevation"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"_minY".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Clipping"),
            path: c"_maxY".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: 96.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Navigation"),
        path: c"moveStep".as_ptr().cast_mut(),
        label: wide_ptr!("Move step (0 for automatic)"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 5000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Navigation"),
        path: c"rotateStep".as_ptr().cast_mut(),
        label: wide_ptr!("Rotation step (degrees)"),
        type_: REAL_VALUE,
        initial: 5.0f64,
        min: 0.01f64,
        max: 180.0f64,
        ..Default::default()
    };
    let mut title: [u16; 128] = [0; 128];
    let mut camera_name: [u16; 96] = [0; 96];
    wide_source(&mut camera_name, camera_type_name(c));
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls Specification"),
        &raw mut camera_name as *mut u16,
    );
    let changes: *mut Json = node(OBJECT);
    let mut form: CameraForm = CameraForm {
        initial: look,
        height: num(look, c"fov".as_ptr().cast_mut()),
        fit: option(look, c"fit".as_ptr().cast_mut(), true),
        ..Default::default()
    };
    let mut ui: Inspector = Inspector { title:   &raw mut title  as *mut u16 , target: changes, fields:   &raw mut f  as *mut Setting , count: n, defaults: look, context:   &raw mut form  as *mut c_void , on_edit:  Some(camera_controls), help: wide_ptr!("Set the view direction and camera height under Position. The camera angle runs counterclockwise from the plan's X axis. Backdrop sets what appears behind the model. For elevations and sections, clipping controls which parts of the model are visible."), ..Default::default() };
    form.ui = &raw mut ui;
    let mut ok: bool = false;
    'cycle1: while inspect_settings(&raw mut ui) {
        merge_fields(draft, changes);
        trim_field(draft, c"name".as_ptr().cast_mut());
        if camera_edit_fields(c, draft) {
            render_specification(c, draft, changes);
            ok = true;
            break 'cycle1;
        }
        notice(wide_ptr!(
            "Enter a view name and make sure the top elevation is above the bottom."
        ));
    }
    drop(changes);
    drop(look);
    drop(draft);
    return ok;
}

/// # Safety
/// The edited camera is part of the active drawing. Reacquire it after
/// the change notification, which can replace the current view.
unsafe fn store_view(key: std::ffi::CString) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let original = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .find_id(&key)
        .as_ptr();
    app().camera_moved.set(false);
    unsafe {
        changed(true);
    }
    if !mark.same_drawing() || !view.current() || app().view.get() <= PLAN_VIEW {
        return;
    }
    let saved = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .find_id(&key);
    if saved.as_ptr() != original {
        return;
    }
    let Some(lens) = saved.duplicate() else {
        return;
    };
    unsafe {
        use_lens(lens);
        update_ui();
        redraw();
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_specification(o: *mut Json) -> bool {
    if get(o, c"position".as_ptr().cast_mut()).is_null()
        || get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if camera_dialog(o) {
        if o == current_camera() && app().view.get() > PLAN_VIEW {
            store_view(PlanRef::from_raw(o).id().to_owned());
        } else {
            changed(true);
        }
    }
    return true;
}

/// # Safety
/// The camera belongs to the live editor drawing. Publishing a change
/// may switch documents, remove the camera or move the selection.
unsafe fn publish_camera(index: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let camera = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .at(index);
    if camera.is_null() {
        return;
    }
    let key = camera.id().to_owned();
    let identity = camera.as_ptr().cast_mut();
    unsafe {
        select_one(identity);
        changed(true);
    }
    if !mark.same_drawing() || app().sel.get() != identity {
        return;
    }
    let selected = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .resolve_child(identity);
    if !selected.is_null() && selected.id() == key.as_c_str() {
        unsafe {
            open_camera(selected.as_ptr().cast_mut());
        }
    }
}

/// # Safety
/// Run on the editor thread with a live, editable drawing and room graph.
#[no_mangle]
pub unsafe extern "C" fn camera_draw(a: V, b: V) -> bool {
    if !editor_available() {
        return false;
    }
    let cmd = app().variant.get();
    if !(CAM_PLACE..=CAM_WALL).contains(&cmd) {
        return false;
    }
    if let Some(index) =
        unsafe { place_editor_camera(cmd, a, b, view_aspect(), app().alternate_camera.get()) }
    {
        unsafe { publish_camera(index) };
    } else if cmd == CAM_WALL {
        unsafe {
            notice(wide_ptr!(
                "Start inside a room and drag toward the wall to show."
            ));
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn orbital_path(p: *mut Json, cam: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut l: *mut Json = find_id(levels, text(cam, c"levelId".as_ptr().cast_mut()));
    if l.is_null() {
        l = site_floor(p);
    }
    if l.is_null()
        || !is(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        )
    {
        return null_mut::<Json>();
    }
    let center: V = camera_xz(cam, c"target".as_ptr().cast_mut());
    let delta: V = sub(camera_xz(cam, c"position".as_ptr().cast_mut()), center);
    let radius: f64 = fmax(length(delta), 24.0f64);
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let start: f64 = atan2(delta.y, delta.x);
    let path0: *mut Json = create(p, c"walkPaths".as_ptr().cast_mut(), id(l));
    let points: *mut Json = put(path0, c"points".as_ptr().cast_mut(), node(ARRAY));
    let mut name: [i8; 80] = [0; 80];
    let paths: *mut Json = get(p, c"walkPaths".as_ptr().cast_mut());
    {
        let mut n: i32 = 1;
        'cycle1: while n <= count(paths) {
            {
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 80]>(),
                    c"Orbital Path %d".as_ptr().cast_mut(),
                    n,
                );
                let mut used: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(paths) {
                        if is(
                            at(paths, i),
                            c"name".as_ptr().cast_mut(),
                            &raw mut name as *mut i8,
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
            n += 1;
        }
    }
    setstr(path0, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    {
        let mut i: i32 = 0;
        while i < 24 {
            {
                let q: V = add(
                    center,
                    rotate(
                        v(radius, 0.0f64),
                        start + ((i as f64) * 3.141592653589793f64) / 12.0f64,
                    ),
                );
                push(
                    points,
                    point(v(
                        round(q.x * 100.0f64) / 100.0f64,
                        round(q.y * 100.0f64) / 100.0f64,
                    )),
                );
            }
            i += 1;
        }
    }
    let speed: f64 = fmax(
        number(
            camera_defaults(p),
            c"pathSpeed".as_ptr().cast_mut(),
            36.0f64,
        ),
        (2.0f64 * 3.141592653589793f64 * radius) / 30.0f64,
    );
    setnum(
        path0,
        c"eyeHeight".as_ptr().cast_mut(),
        floor(
            (num(
                get(cam, c"position".as_ptr().cast_mut()),
                c"y".as_ptr().cast_mut(),
            ) - base)
                * 100.0f64
                + 0.5f64,
        ) / 100.0f64,
    );
    setnum(
        path0,
        c"speed".as_ptr().cast_mut(),
        floor(speed * 100.0f64 + 0.5f64) / 100.0f64,
    );
    setnum(
        path0,
        c"fov".as_ptr().cast_mut(),
        number(cam, c"fov".as_ptr().cast_mut(), 55.0f64),
    );
    setbool(path0, c"closed".as_ptr().cast_mut(), true);
    setpt(path0, c"focus".as_ptr().cast_mut(), center);
    setnum(
        path0,
        c"focusHeight".as_ptr().cast_mut(),
        floor(
            (num(
                get(cam, c"target".as_ptr().cast_mut()),
                c"y".as_ptr().cast_mut(),
            ) - base)
                * 100.0f64
                + 0.5f64,
        ) / 100.0f64,
    );
    return path0;
}

/// # Safety
/// Save the current editor view on its owner thread. The name form owns
/// its camera until it closes and the original tab is validated again.
unsafe fn save_view(new_view: bool) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
        if !mark.current() {
            return;
        }
    }
    let view = ViewMark::capture();
    if !new_view {
        let saved = unsafe { current_camera() };
        if !saved.is_null() {
            let pose = unsafe { CapturedView::for_target(saved) };
            let camera = unsafe { PlanEdit::from_raw(saved) };
            let key = camera.view().id().to_owned();
            pose.write_to(camera);
            unsafe {
                store_view(key);
            }
            return;
        }
    }
    let mut draft = unsafe { captured_camera() };
    label_camera_copy(
        unsafe { PlanRef::from_raw(plan()) }.field(c"cameras"),
        draft.edit(),
    );
    let mut f = PropertyForm::new(wide_str!("Save Camera"));
    f.add(
        PropertyTarget::Item,
        draft.view(),
        c"name",
        wide_str!("View name"),
        LABEL,
    );
    if !unsafe { f.edit_private(draft.edit()) } || !mark.current() || !view.current() {
        return;
    }
    let name = trimmed_name(draft.view().text(c"name"));
    if name.is_empty() {
        return;
    }
    draft.edit().set_text(c"name", &name);
    let key = {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let mut camera = drawing.append_entity(c"cameras", None);
        if camera.view().is_null() {
            return;
        }
        camera.merge(draft);
        camera.view().id().to_owned()
    };
    unsafe {
        copy_active_camera_look(&key);
        store_view(key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn fit_active() {
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
        setbool(app().lens.get(), c"fit".as_ptr().cast_mut(), true);
        apply_camera(app().lens.get());
    } else if !current_camera().is_null() {
        apply_camera(current_camera());
    } else if app().view.get() == WALK_VIEW {
        frame_view();
    } else {
        fit_overview();
        nav_reset();
    }
    app().rebuild.set(true);
    redraw();
}

unsafe fn pick_camera() -> *mut Json {
    let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    if count(cams) == 0 {
        notice(wide_ptr!(
            "Place a camera on the plan or save a 3D view first."
        ));
        return null_mut::<Json>();
    }
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(cams) {
            list_row(
                rows,
                text(at(cams, i), c"name".as_ptr().cast_mut()),
                camera_type_name(at(cams, i)),
            );
            i += 1;
        }
    }
    let k: i32 = ChoicePrompt::read(
        wide_str!("Saved Cameras"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Open View"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    return at(cams, k);
}

unsafe fn orbit_selection() -> *mut Json {
    return (if selection_count() == 1
        && (is(
            app().sel.get(),
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            id(app().sel.get()),
        ) == app().sel.get()
    {
        app().sel.get()
    } else {
        null_mut::<Json>()
    });
}

unsafe fn orbit_view() -> bool {
    return app().view.get() > PLAN_VIEW
        && !orthographic_view()
        && !walker_view()
        && !walk_playing()
        && !vr_active();
}

unsafe fn create_orbit() {
    let selected = unsafe { orbit_selection() };
    let path0 = if selected.is_null() {
        if !unsafe { orbit_view() } {
            return;
        }
        let mut camera = unsafe { captured_camera() };
        unsafe { orbital_path(plan(), camera.as_mut_ptr()) }
    } else {
        unsafe { orbital_path(plan(), selected) }
    };
    if path0.is_null() {
        return;
    }
    show_view(PLAN_VIEW);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if i != app().level.get()
                && (is(path0, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
            {
                change_floor(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    set_tool(SELECT_TOOL);
    select_one(path0);
    changed(true);
}

unsafe fn enable_camera(menu: *mut c_void, cmd: i32, enabled: bool) {
    EnableMenuItem(
        menu,
        cmd as u32,
        (0 | (if (enabled as i32) != 0 { 0 } else { 1 })) as u32,
    );
    if cmd == CAM_EDIT
        || cmd == CAM_SAVE
        || cmd == CAM_RESET
        || cmd == NAV_HIDE
        || cmd == NAV_SPIN
        || (cmd >= NAV_ORBIT && cmd <= NAV_FOCUS)
    {
        SendMessageW(
            app().camera_bar.get(),
            (1024 + 1) as u32,
            cmd as u64,
            enabled as i64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_checks(menu: *mut c_void) {
    let active: bool = app().view.get() > PLAN_VIEW && !walk_playing() && !vr_active();
    let saved: bool = (active as i32) != 0 && !current_camera().is_null();
    let nav: bool = (active as i32) != 0 && !walker_view();
    let perspective: bool = (nav as i32) != 0 && !orthographic_view();
    let orbit: bool = (nav as i32) != 0
        && get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
        && app().view.get() != FRONT_VIEW
        && app().view.get() != SIDE_VIEW;
    let iso: bool = (active as i32) != 0
        && (is(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            c"isometric".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let floor0: bool = (active as i32) != 0
        && (is(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (!saved || !item_locked(current_camera()));
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_ISO_PREV as u64,
        iso as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_ISO_NEXT as u64,
        iso as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_LOWER as u64,
        floor0 as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 2) as u32,
        CAM_LOWER as u64,
        option(
            app().lens.get(),
            c"showLowerFloors".as_ptr().cast_mut(),
            true,
        ) as i64,
    );
    enable_camera(menu, CAM_RESET, saved);
    enable_camera(menu, CAM_POSITION, saved);
    enable_camera(menu, CAM_SAVE, active);
    enable_camera(menu, CAM_EDIT, active);
    enable_camera(
        menu,
        EXIT_CAMERA,
        app().view.get() > PLAN_VIEW && !vr_active(),
    );
    enable_camera(
        menu,
        CAM_PATH,
        !orbit_selection().is_null() || (orbit_view() as i32) != 0,
    );
    let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    let selected_path: *mut Json = if !get(app().sel.get(), c"points".as_ptr().cast_mut()).is_null()
    {
        find_id(paths, id(app().sel.get()))
    } else {
        null_mut::<Json>()
    };
    let path0: *mut Json = if !selected_path.is_null() {
        selected_path
    } else {
        walk_panel_path()
    };
    let editable: bool = count(paths) > 0 && (path0.is_null() || !item_locked(path0));
    let picked: bool = !app().sel.get().is_null()
        && selected_path == app().sel.get()
        && app().picked_frame.get() >= 0;
    enable_camera(menu, WALK_FILE, count(paths) > 0);
    enable_camera(menu, WALK_KEY_ADD, editable);
    enable_camera(
        menu,
        WALK_KEY_DELETE,
        (editable as i32) != 0
            && (!picked
                || count(get(
                    at(
                        get(path0, c"points".as_ptr().cast_mut()),
                        app().picked_frame.get(),
                    ),
                    c"key".as_ptr().cast_mut(),
                )) > 0),
    );
    enable_camera(menu, NAV_HIDE, perspective);
    {
        let mut cmd: i32 = NAV_ORBIT;
        while cmd <= NAV_SPIN {
            {
                let mut enabled: bool = perspective;
                if cmd == NAV_PAN
                    || cmd == NAV_CENTER
                    || cmd == NAV_FOCUS
                    || cmd == NAV_SELECTION
                    || cmd == KEY_PAN
                {
                    enabled = nav;
                } else if cmd == NAV_ORBIT
                    || cmd == KEY_ORBIT
                    || cmd == NAV_SPIN
                    || (cmd >= NAV_IN && cmd <= NAV_ORBIT_RIGHT)
                {
                    enabled = orbit;
                }
                enable_camera(menu, cmd, enabled);
                if cmd <= KEY_TILT {
                    let on: bool = (enabled as i32) != 0
                        && (cmd == app().key_nav.get()
                            || cmd
                                == (if app().click_nav.get() != 0 {
                                    app().click_nav.get()
                                } else {
                                    app().mouse_nav.get()
                                }));
                    CheckMenuItem(
                        menu,
                        cmd as u32,
                        (if (on as i32) != 0 { 8 } else { 0 }) as u32,
                    );
                    SendMessageW(
                        app().camera_bar.get(),
                        (1024 + 2) as u32,
                        cmd as u64,
                        on as i64,
                    );
                }
            }
            cmd += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_command(cmd: i32) -> bool {
    if cmd >= CAM_PLACE && cmd <= CAM_WALL {
        start_variant(LINE_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == FRONT_VIEW || cmd == SIDE_VIEW || cmd == CAM_LEFT || cmd == CAM_BACK || cmd == CAM_ALL
    {
        let k: i32 = if cmd == CAM_LEFT {
            3
        } else {
            (if cmd == CAM_BACK {
                2
            } else {
                (if cmd == SIDE_VIEW { 1 } else { 0 })
            })
        };
        if count(get(plan(), c"walls".as_ptr().cast_mut())) == 0 {
            if cmd == FRONT_VIEW || cmd == SIDE_VIEW {
                return false;
            }
            notice(wide_ptr!("Draw walls before creating exterior elevations."));
            return true;
        }
        let lib = PlanRef::from_raw(scene_library().data);
        let mut drawing = PlanEdit::from_raw(plan());
        let aspect = view_aspect();
        if let Some(index) = elevation(lib, drawing.reborrow(), k, aspect) {
            if cmd == CAM_ALL {
                for side in 1..=3 {
                    elevation(lib, drawing.reborrow(), side, aspect);
                }
            }
            publish_camera(index);
        }
        return true;
    }
    'cases2: {
        match cmd {
            ISO_VIEW | CAM_ISO_PREV | CAM_ISO_NEXT => {
                if cmd == ISO_VIEW
                    || (app().view.get() == ISO_VIEW
                        && (is(
                            app().lens.get(),
                            c"view".as_ptr().cast_mut(),
                            c"isometric".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        && !walk_playing()
                        && !vr_active())
                {
                    view_isometric(if cmd == CAM_ISO_PREV { (-1i32) } else { 1 });
                }
            }
            CAM_LOWER => {
                if app().view.get() != FLOOR_VIEW
                    || !is(
                        app().lens.get(),
                        c"view".as_ptr().cast_mut(),
                        c"floor-overview".as_ptr().cast_mut(),
                    )
                    || (walk_playing() as i32) != 0
                    || (vr_active() as i32) != 0
                {
                    break 'cases2;
                }
                let c: *mut Json = current_camera();
                if !c.is_null() && (item_locked(c) as i32) != 0 {
                    break 'cases2;
                }
                let lower: bool = !option(
                    app().lens.get(),
                    c"showLowerFloors".as_ptr().cast_mut(),
                    true,
                );
                setbool(
                    app().lens.get(),
                    c"showLowerFloors".as_ptr().cast_mut(),
                    lower,
                );
                app().rebuild.set(true);
                if !c.is_null() {
                    if lower {
                        unset(c, c"showLowerFloors".as_ptr().cast_mut());
                    } else {
                        setbool(c, c"showLowerFloors".as_ptr().cast_mut(), false);
                    }
                    changed(true);
                } else {
                    update_ui();
                    redraw();
                }
                break 'cases2;
            }
            CAM_DEFAULTS => {
                camera_default_page(null_mut::<u16>());
            }
            CAM_PATH => {
                create_orbit();
            }
            CAM_OPEN => {
                let c: *mut Json =
                    if !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null() {
                        app().sel.get()
                    } else {
                        pick_camera()
                    };
                if !c.is_null() && !open_camera(c) {
                    notice(wide_ptr!("The camera has no valid viewing direction."));
                }
                break 'cases2;
            }
            CAM_ORTHO | CAM_ORTHO_FLOOR => {
                open_overview(
                    if cmd == CAM_ORTHO {
                        ISO_VIEW
                    } else {
                        FLOOR_VIEW
                    },
                    true,
                );
            }
            CAM_RESET | CAM_POSITION => {
                let c: *mut Json = current_camera();
                if c.is_null() {
                    notice(wide_ptr!("Open a saved camera first."));
                } else {
                    let draft: *mut Json = copy(c);
                    if cmd == CAM_POSITION {
                        let mut fields: [*mut i8; 7] = [
                            c"shadows".as_ptr().cast_mut(),
                            c"backdrop".as_ptr().cast_mut(),
                            c"backdropColor".as_ptr().cast_mut(),
                            c"hideFacing".as_ptr().cast_mut(),
                            c"sunlight".as_ptr().cast_mut(),
                            c"poche".as_ptr().cast_mut(),
                            c"showLowerFloors".as_ptr().cast_mut(),
                        ];
                        {
                            let mut i: i32 = 0;
                            while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32))
                            {
                                {
                                    let value: *mut Json =
                                        get(app().lens.get(), fields[i as usize]);
                                    if !value.is_null() {
                                        put(draft, fields[i as usize], copy(value));
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                    let level: i32 = app().level.get();
                    if apply_camera(draft) {
                        if app().level.get() != level {
                            select_one(null_mut::<Json>());
                            refresh();
                        }
                        update_ui();
                        redraw();
                    }
                    drop(draft);
                }
                break 'cases2;
            }
            CAM_EDIT => {
                if app().view.get() == PLAN_VIEW {
                    if !camera_specification(app().sel.get()) {
                        notice(wide_ptr!("Open a 3D view or select a camera first."));
                    }
                    break 'cases2;
                }
                if !current_camera().is_null() {
                    camera_specification(current_camera());
                    break 'cases2;
                }
                let mark = DrawingMark::capture();
                let view = ViewMark::capture();
                let mut draft = unsafe { PlanRef::from_raw(app().lens.get()) }
                    .duplicate()
                    .unwrap_or_else(json::Owned::empty_object);
                unsafe { CapturedView::capture() }.write_to(draft.edit());
                if unsafe { camera_dialog(draft.as_mut_ptr()) }
                    && mark == DrawingMark::capture()
                    && view.current()
                    && unsafe { use_lens(draft) }
                {
                    app().camera_moved.set(true);
                    update_ui();
                    redraw();
                }
                break 'cases2;
            }
            CAM_SAVE | SAVE_CAMERA => {
                save_view(cmd == SAVE_CAMERA);
            }
            CAM_BAR => {
                setbool(
                    app().prefs.get(),
                    c"cameraBar".as_ptr().cast_mut(),
                    !option(app().prefs.get(), c"cameraBar".as_ptr().cast_mut(), true),
                );
                preferences_save();
                update_ui();
                arrange_windows();
                redraw();
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}
