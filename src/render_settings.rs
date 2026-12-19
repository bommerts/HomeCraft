use crate::*;
static COMMANDS: [i32; 9] = [
    SHADED, LINE_MODE, R_PBR, CLAY, R_GLASS, R_TECH, R_WATER, R_HAND, R_DUO,
];
const MODES: [*mut i8; 9] = [
    c"standard".as_ptr().cast_mut(),
    c"lines".as_ptr().cast_mut(),
    c"pbr".as_ptr().cast_mut(),
    c"clay".as_ptr().cast_mut(),
    c"glass".as_ptr().cast_mut(),
    c"technical".as_ptr().cast_mut(),
    c"watercolor".as_ptr().cast_mut(),
    c"handdrawn".as_ptr().cast_mut(),
    c"duotone".as_ptr().cast_mut(),
];
const TAB_NAMES: [&std::ffi::CStr; 8] = [
    c"plan",
    c"overview",
    c"camera",
    c"framing",
    c"front",
    c"side",
    c"isometric",
    c"floor",
];
fn render_class(cam: PlanRef<'_>) -> *mut i8 {
    return if !cam.field(c"section").is_null() || (cam.is(c"view", c"elevation") as i32) != 0 {
        c"elevation".as_ptr().cast_mut()
    } else {
        (if (cam.is(c"view", c"camera") as i32) != 0 || (cam.is(c"view", c"walk") as i32) != 0 {
            c"camera".as_ptr().cast_mut()
        } else {
            c"overview".as_ptr().cast_mut()
        })
    };
}

unsafe fn slot_name() -> std::borrow::Cow<'static, std::ffi::CStr> {
    use std::borrow::Cow;
    let slot = view_live();
    if slot > 0 {
        return Cow::Owned(std::ffi::CString::new(format!("tab{slot}")).expect("decimal tab ID"));
    }
    let n = app().view.get() - PLAN_VIEW;
    Cow::Borrowed(if n > 0 {
        TAB_NAMES.get(n as usize).copied().unwrap_or(c"overview")
    } else {
        c"overview"
    })
}

unsafe fn mode_index(key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(key, MODES[i as usize]) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn render_mode(o: *mut Json) -> i32 {
    let i: i32 = mode_index(text(o, c"technique".as_ptr().cast_mut()));
    return (if i < 0 { SHADED } else { COMMANDS[i as usize] });
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RenderSettingsRecord33 {
    pub key: *mut i8,
    pub lo: f64,
    pub hi: f64,
}
const RANGES: [RenderSettingsRecord33; 40] = [
    RenderSettingsRecord33 {
        key: c"clouds".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"exposure".as_ptr().cast_mut(),
        lo: 0.05f64,
        hi: 8.0f64,
    },
    RenderSettingsRecord33 {
        key: c"aoIntensity".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 2.0f64,
    },
    RenderSettingsRecord33 {
        key: c"bloomStrength".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"fStop".as_ptr().cast_mut(),
        lo: 0.5f64,
        hi: 64.0f64,
    },
    RenderSettingsRecord33 {
        key: c"focusDistance".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 100000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"interiorAmbient".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"daytimeAmbient".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"nighttimeAmbient".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"shadowIntensity".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"lineWidth".as_ptr().cast_mut(),
        lo: 0.5f64,
        hi: 6.0f64,
    },
    RenderSettingsRecord33 {
        key: c"glassOpacity".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"warmBlend".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"coolBlend".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"watercolorEdges".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"watercolorGrain".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"watercolorBleed".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 3.0f64,
    },
    RenderSettingsRecord33 {
        key: c"hdThickness".as_ptr().cast_mut(),
        lo: 0.5f64,
        hi: 6.0f64,
    },
    RenderSettingsRecord33 {
        key: c"hdExtend".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 48.0f64,
    },
    RenderSettingsRecord33 {
        key: c"hdAmplitude".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 6.0f64,
    },
    RenderSettingsRecord33 {
        key: c"hdFrequency".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 6.0f64,
    },
    RenderSettingsRecord33 {
        key: c"duoDesaturation".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"duoTone".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"ptBounces".as_ptr().cast_mut(),
        lo: 1.0f64,
        hi: 20.0f64,
    },
    RenderSettingsRecord33 {
        key: c"ptTransBounces".as_ptr().cast_mut(),
        lo: 1.0f64,
        hi: 30.0f64,
    },
    RenderSettingsRecord33 {
        key: c"ptMaxSamples".as_ptr().cast_mut(),
        lo: 1.0f64,
        hi: 100000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"ptEnvironment".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 10.0f64,
    },
    RenderSettingsRecord33 {
        key: c"ptNightEnvironment".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 10.0f64,
    },
    RenderSettingsRecord33 {
        key: c"hue".as_ptr().cast_mut(),
        lo: -180i32 as f64,
        hi: 180.0f64,
    },
    RenderSettingsRecord33 {
        key: c"saturation".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 2.0f64,
    },
    RenderSettingsRecord33 {
        key: c"brightness".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 2.0f64,
    },
    RenderSettingsRecord33 {
        key: c"depthStart".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 100000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"depthEnd".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 100000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"depthOpacity".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1.0f64,
    },
    RenderSettingsRecord33 {
        key: c"sliceXPos".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1000000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"sliceYPos".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1000000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"sliceZPos".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 1000000.0f64,
    },
    RenderSettingsRecord33 {
        key: c"sunIntensity".as_ptr().cast_mut(),
        lo: 0.0f64,
        hi: 4.0f64,
    },
    RenderSettingsRecord33 {
        key: c"sunTilt".as_ptr().cast_mut(),
        lo: -90i32 as f64,
        hi: 90.0f64,
    },
    RenderSettingsRecord33 {
        key: c"moonElevation".as_ptr().cast_mut(),
        lo: 1.0f64,
        hi: 90.0f64,
    },
];
#[no_mangle]
pub extern "C" fn degrees360(value: f64) -> f64 {
    return fmod(360.0f64 + fmod(value, 360.0f64), 360.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn render_sanitize(o: *mut Json) {
    if o.is_null() || (*o).kind != OBJECT {
        return;
    }
    let defaults: *mut Json =
        property(scene_library().data, c"render.settings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(defaults) {
            {
                let d: *mut Json = at(defaults, i);
                let q: *mut Json = get(o, (*d).key);
                if q.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((*q).kind != (*d).kind
                    || ((*q).kind == NUMBER
                        && !(fpclassify(2, 1, -1i32, -2i32, 0, (*q).number as f64) <= 0))
                    || ((*d).kind == STRING
                        && (*str(d).offset(0isize) as i32) == 35
                        && !valid_color(str(q))))
                {
                    put(o, (*d).key, copy(d));
                }
            }
            i += 1;
        }
    }
    if !get(o, c"technique".as_ptr().cast_mut()).is_null()
        && mode_index(text(o, c"technique".as_ptr().cast_mut())) < 0
    {
        setstr(
            o,
            c"technique".as_ptr().cast_mut(),
            c"standard".as_ptr().cast_mut(),
        );
    }
    if !get(o, c"backgroundColor".as_ptr().cast_mut()).is_null()
        && !valid_color(text(o, c"backgroundColor".as_ptr().cast_mut()))
    {
        setstr(
            o,
            c"backgroundColor".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    if !get(o, c"toneMapping".as_ptr().cast_mut()).is_null()
        && !is(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"aces".as_ptr().cast_mut(),
        )
        && !is(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"hable".as_ptr().cast_mut(),
        )
        && !is(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"neutral".as_ptr().cast_mut(),
        )
        && !is(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"agx".as_ptr().cast_mut(),
        )
    {
        setstr(
            o,
            c"toneMapping".as_ptr().cast_mut(),
            c"aces".as_ptr().cast_mut(),
        );
    }
    if get(o, c"backdrop".as_ptr().cast_mut()).is_null()
        && !get(o, c"sky".as_ptr().cast_mut()).is_null()
    {
        setstr(
            o,
            c"backdrop".as_ptr().cast_mut(),
            if (flag(o, c"sky".as_ptr().cast_mut()) as i32) != 0 {
                c"sky".as_ptr().cast_mut()
            } else {
                c"color".as_ptr().cast_mut()
            },
        );
    }
    if !get(o, c"backdrop".as_ptr().cast_mut()).is_null() {
        if !is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) && !is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"color".as_ptr().cast_mut(),
        ) && !is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"sky".as_ptr().cast_mut(),
        ) {
            setstr(
                o,
                c"backdrop".as_ptr().cast_mut(),
                c"sky".as_ptr().cast_mut(),
            );
        }
        setbool(
            o,
            c"sky".as_ptr().cast_mut(),
            is(
                o,
                c"backdrop".as_ptr().cast_mut(),
                c"sky".as_ptr().cast_mut(),
            ),
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while (i
            < ((size_of::<[RenderSettingsRecord33; 40]>() / size_of::<RenderSettingsRecord33>())
                as i32))
        {
            {
                let q: *mut Json = get(o, RANGES[i as usize].key);
                if q.is_null() || (*q).kind != NUMBER {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut x: f64 = clamp((*q).number, RANGES[i as usize].lo, RANGES[i as usize].hi);
                if strcmp((*q).key, c"ptBounces".as_ptr().cast_mut()) == 0
                    || strcmp((*q).key, c"ptTransBounces".as_ptr().cast_mut()) == 0
                    || strcmp((*q).key, c"ptMaxSamples".as_ptr().cast_mut()) == 0
                {
                    x = round(x);
                }
                update_number(q, x);
            }
            i += 1;
        }
    }
    if !get(o, c"depthEnd".as_ptr().cast_mut()).is_null()
        && num(o, c"depthEnd".as_ptr().cast_mut()) < num(o, c"depthStart".as_ptr().cast_mut())
    {
        setnum(
            o,
            c"depthEnd".as_ptr().cast_mut(),
            num(o, c"depthStart".as_ptr().cast_mut()),
        );
    }
    if !get(o, c"sunMode".as_ptr().cast_mut()).is_null()
        && !is(
            o,
            c"sunMode".as_ptr().cast_mut(),
            c"fixed".as_ptr().cast_mut(),
        )
    {
        setstr(
            o,
            c"sunMode".as_ptr().cast_mut(),
            c"time".as_ptr().cast_mut(),
        );
    }
    if !get(o, c"sunSource".as_ptr().cast_mut()).is_null()
        && !is(
            o,
            c"sunSource".as_ptr().cast_mut(),
            c"angle".as_ptr().cast_mut(),
        )
    {
        setstr(
            o,
            c"sunSource".as_ptr().cast_mut(),
            c"generic".as_ptr().cast_mut(),
        );
    }
    if !get(o, c"sunDirection".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"sunDirection".as_ptr().cast_mut(),
            degrees360(num(o, c"sunDirection".as_ptr().cast_mut()) + 180.0f64) - 180.0f64,
        );
    }
    if !get(o, c"moonAzimuth".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"moonAzimuth".as_ptr().cast_mut(),
            (if num(o, c"moonAzimuth".as_ptr().cast_mut()) < 0.0f64 {
                (-1i32 as f64)
            } else {
                degrees360(num(o, c"moonAzimuth".as_ptr().cast_mut()))
            }),
        );
    }
    if !get(o, c"backdropRotation".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"backdropRotation".as_ptr().cast_mut(),
            degrees360(num(o, c"backdropRotation".as_ptr().cast_mut())),
        );
    }
    if !get(o, c"sliceXFrom".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"sliceXFrom".as_ptr().cast_mut(),
            ((if num(o, c"sliceXFrom".as_ptr().cast_mut()) < 0.0f64 {
                (-1i32)
            } else {
                1
            }) as f64),
        );
    }
    if !get(o, c"sliceYFrom".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"sliceYFrom".as_ptr().cast_mut(),
            ((if num(o, c"sliceYFrom".as_ptr().cast_mut()) < 0.0f64 {
                (-1i32)
            } else {
                1
            }) as f64),
        );
    }
}

unsafe fn known_options(o: *mut Json, defaults: bool) {
    let schema: *mut Json = property(scene_library().data, c"render.settings".as_ptr().cast_mut());
    if count(schema) != 0 {
        {
            let mut i: i32 = count(o) - 1;
            'cycle1: while i >= 0 {
                {
                    let key: *mut i8 = (*at(o, i)).key;
                    if (defaults as i32) != 0 && strcmp(key, c"techniques".as_ptr().cast_mut()) == 0
                    {
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    if get(schema, key).is_null()
                        || (!defaults && strcmp(key, c"nightLights".as_ptr().cast_mut()) == 0)
                    {
                        remove_at(o, i);
                    }
                }
                i -= 1;
            }
        }
    }
    let techniques: *mut Json = get(o, c"techniques".as_ptr().cast_mut());
    if !techniques.is_null() && (*techniques).kind != OBJECT {
        unset(o, c"techniques".as_ptr().cast_mut());
    } else if !techniques.is_null() {
        let types: *mut Json = property(
            scene_library().data,
            c"render.techniques".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = count(techniques) - 1;
            while i >= 0 {
                {
                    let t: *mut Json = at(techniques, i);
                    if mode_index(str(t)) < 0
                        || (count(types) != 0 && get(types, (*t).key).is_null())
                    {
                        remove_at(techniques, i);
                    }
                }
                i -= 1;
            }
        }
    }
    render_sanitize(o);
}

#[no_mangle]
pub unsafe extern "C" fn normalize_render(p: *mut Json, loading: bool) {
    let mut r: *mut Json = get(p, c"rendering".as_ptr().cast_mut());
    let views: *mut Json = get(p, c"renderViews".as_ptr().cast_mut());
    let cameras: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let assets: *mut Json = get(p, c"renderBackdrops".as_ptr().cast_mut());
    if !r.is_null() && (*r).kind != OBJECT {
        unset(p, c"rendering".as_ptr().cast_mut());
        r = null_mut::<Json>();
    }
    if loading {
        known_options(r, true);
        if !get(r, c"technique".as_ptr().cast_mut()).is_null()
            && get(r, c"techniques".as_ptr().cast_mut()).is_null()
        {
            let t: *mut Json = ensure(r, c"techniques".as_ptr().cast_mut(), OBJECT);
            setstr(
                t,
                c"camera".as_ptr().cast_mut(),
                text(r, c"technique".as_ptr().cast_mut()),
            );
            setstr(
                t,
                c"overview".as_ptr().cast_mut(),
                text(r, c"technique".as_ptr().cast_mut()),
            );
            setstr(
                t,
                c"elevation".as_ptr().cast_mut(),
                text(r, c"technique".as_ptr().cast_mut()),
            );
        }
        if !assets.is_null() && (*assets).kind != ARRAY {
            unset(p, c"renderBackdrops".as_ptr().cast_mut());
        } else {
            {
                let mut i: i32 = count(assets) - 1;
                while i >= 0 {
                    {
                        let b: *mut Json = at(assets, i);
                        if (*id(b)) == 0 || (*text(b, c"src".as_ptr().cast_mut())) == 0 {
                            remove_at(assets, i);
                        }
                    }
                    i -= 1;
                }
            }
        }
    }
    if !views.is_null() && (*views).kind != OBJECT {
        unset(p, c"renderViews".as_ptr().cast_mut());
    } else {
        {
            let mut i: i32 = count(views) - 1;
            while i >= 0 {
                {
                    let v0: *mut Json = at(views, i);
                    if (*v0).kind != OBJECT || find_id(cameras, (*v0).key).is_null() {
                        remove_at(views, i);
                    } else if loading {
                        known_options(v0, false);
                    }
                }
                i -= 1;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_reset() {
    preview_stop();
    clear_backdrop();
    effects_reset();
    drop(app().render_tabs.take());
    drop(app().render_preview.take());
}

unsafe fn stored_view(p: *mut Json, cam: *mut Json) -> *mut Json {
    if (*id(cam)) != 0 {
        return get(get(p, c"renderViews".as_ptr().cast_mut()), id(cam));
    }
    return if p == plan() && cam == app().lens.get() {
        get(app().render_tabs.get(), slot_name().as_ptr().cast_mut())
    } else {
        null_mut::<Json>()
    };
}

// The specification shows the effective view. Only an explicit edit replaces
// an override. Editing a name or position must leave lighting untouched.

#[no_mangle]
pub unsafe extern "C" fn render_specification(
    camera: *mut Json,
    draft: *mut Json,
    changes: *mut Json,
) {
    let lens: *mut Json = if (*id(camera) as i32) != 0 {
        camera
    } else {
        app().lens.get()
    };
    let view: *mut Json = stored_view(plan(), lens);
    let options: *mut Json = if !changes.is_null() {
        null_mut::<Json>()
    } else {
        render_options(plan(), lens)
    };
    let mut keys: [*mut i8; 3] = [
        c"shadows".as_ptr().cast_mut(),
        c"sunlight".as_ptr().cast_mut(),
        c"hideFacing".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let field0: *mut i8 = keys[i as usize];
                let key: *mut i8 = if i == 2 {
                    c"hideFacingWalls".as_ptr().cast_mut()
                } else {
                    field0
                };
                if changes.is_null() {
                    setbool(draft, field0, flag(options, key));
                } else if !get(changes, field0).is_null() {
                    unset(view, key);
                }
            }
            i += 1;
        }
    }
    drop(options);
}

#[no_mangle]
pub unsafe extern "C" fn render_copy_camera(p: *mut Json, dest: *mut Json, source: *mut Json) {
    let src: *mut Json = stored_view(p, source);
    if (*id(dest) as i32) != 0 && count(src) != 0 {
        put(
            ensure(p, c"renderViews".as_ptr().cast_mut(), OBJECT),
            id(dest),
            copy(src),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_options(p: *mut Json, camera: *mut Json) -> *mut Json {
    let defaults: *mut Json =
        property(scene_library().data, c"render.settings".as_ptr().cast_mut());
    let o: *mut Json = if !defaults.is_null() {
        copy(defaults)
    } else {
        node(OBJECT)
    };
    let r: *mut Json = get(p, c"rendering".as_ptr().cast_mut());
    merge_fields(o, r);
    let t: *mut i8 = text(
        get(r, c"techniques".as_ptr().cast_mut()),
        render_class(PlanRef::from_raw(camera)),
    );
    if mode_index(t) >= 0 {
        setstr(o, c"technique".as_ptr().cast_mut(), t);
    } else if !get(r, c"techniques".as_ptr().cast_mut()).is_null() {
        setstr(
            o,
            c"technique".as_ptr().cast_mut(),
            c"standard".as_ptr().cast_mut(),
        );
    }
    if !get(camera, c"shadows".as_ptr().cast_mut()).is_null()
        || !get(camera, c"section".as_ptr().cast_mut()).is_null()
    {
        setbool(
            o,
            c"shadows".as_ptr().cast_mut(),
            flag(camera, c"shadows".as_ptr().cast_mut()),
        );
    }
    if !get(camera, c"sunlight".as_ptr().cast_mut()).is_null() {
        setbool(
            o,
            c"sunlight".as_ptr().cast_mut(),
            flag(camera, c"sunlight".as_ptr().cast_mut()),
        );
    }
    if !get(camera, c"hideFacing".as_ptr().cast_mut()).is_null() {
        setbool(
            o,
            c"hideFacingWalls".as_ptr().cast_mut(),
            flag(camera, c"hideFacing".as_ptr().cast_mut()),
        );
    }
    merge_fields(o, stored_view(p, camera));
    if p == plan() && camera == app().lens.get() {
        merge_fields(o, app().render_preview.get());
    }
    setbool(
        o,
        c"nightLights".as_ptr().cast_mut(),
        option(r, c"nightLights".as_ptr().cast_mut(), true),
    );
    if (is(
        o,
        c"sunSource".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && find_id(
            get(p, c"sunAngles".as_ptr().cast_mut()),
            text(o, c"sunAngleId".as_ptr().cast_mut()),
        )
        .is_null()
    {
        setstr(
            o,
            c"sunSource".as_ptr().cast_mut(),
            c"generic".as_ptr().cast_mut(),
        );
    }
    render_sanitize(o);
    if (is(
        camera,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (is(
            o,
            c"technique".as_ptr().cast_mut(),
            c"pbr".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            o,
            c"technique".as_ptr().cast_mut(),
            c"standard".as_ptr().cast_mut(),
        );
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn render_change(patch: *mut Json) {
    if count(patch) == 0 {
        return;
    }
    let p: *mut Json = plan();
    let saved: *mut Json = current_camera();
    let mut target: *mut Json = null_mut::<Json>();
    known_options(patch, true);
    let mut edit: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(patch) {
            {
                let v0: *mut Json = at(patch, i);
                if strcmp((*v0).key, c"nightLights".as_ptr().cast_mut()) == 0
                    || strcmp((*v0).key, c"techniques".as_ptr().cast_mut()) == 0
                {
                    let r: *mut Json = ensure(p, c"rendering".as_ptr().cast_mut(), OBJECT);
                    if strcmp((*v0).key, c"techniques".as_ptr().cast_mut()) == 0 {
                        merge_fields(ensure(r, c"techniques".as_ptr().cast_mut(), OBJECT), v0);
                    } else {
                        put(r, (*v0).key, copy(v0));
                    }
                    edit = true;
                } else {
                    if target.is_null() {
                        if !saved.is_null() {
                            target = ensure(
                                ensure(p, c"renderViews".as_ptr().cast_mut(), OBJECT),
                                id(saved),
                                OBJECT,
                            );
                        } else {
                            if app().render_tabs.get().is_null() {
                                app().render_tabs.set(node(OBJECT));
                            }
                            target = ensure(
                                app().render_tabs.get(),
                                slot_name().as_ptr().cast_mut(),
                                OBJECT,
                            );
                        }
                    }
                    put(target, (*v0).key, copy(v0));
                    if !saved.is_null() {
                        edit = true;
                    }
                }
            }
            i += 1;
        }
    }
    app().rebuild.set(true);
    if edit {
        changed(true);
    } else {
        update_ui();
        redraw();
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Sunlight {
    pub(crate) direction: V3,
    pub(crate) tint: V3,
    pub(crate) state: i32,
    disable_shadows: bool,
}

impl Sunlight {
    pub(crate) fn apply(self, mut options: PlanEdit<'_>) {
        if self.disable_shadows {
            options.set_flag(c"shadows", false);
        }
    }
}

/// A study overrides both the position and the named source. Scene
/// workers use the location captured with their own render settings.
pub(crate) fn sunlight(
    drawing: PlanRef<'_>,
    options: PlanRef<'_>,
    forward: V3,
    preview: PlanRef<'_>,
) -> Sunlight {
    let location = options.field(c"_location");
    let site = if location.is_null() {
        drawing.settings()
    } else {
        location
    };
    let angle = if preview.is_null() && options.is(c"sunSource", c"angle") {
        drawing
            .field(c"sunAngles")
            .find_id(options.text(c"sunAngleId"))
    } else {
        PlanRef::empty()
    };
    let north = site.num(c"northAngle");
    let direction = if !angle.is_null() || !preview.is_null() {
        sun_vector(
            solar_position(site, if angle.is_null() { preview } else { angle }),
            north,
        )
    } else if options.flag(c"sunFollowsCamera") {
        let (x, z) = (-forward.x, -forward.z);
        let a = if hypot(x, z) > 0.0001 {
            atan2(x, z) + 0.5
        } else {
            0.5
        };
        V3 {
            x: sin(a) * cos(0.7),
            y: sin(0.7),
            z: cos(a) * cos(0.7),
        }
    } else if options.is(c"sunMode", c"fixed") {
        let t = options.num(c"sunTilt") * std::f64::consts::PI / 180.;
        let d = options.num(c"sunDirection") * std::f64::consts::PI / 180.;
        V3 {
            x: -cos(t) * cos(d),
            y: -sin(t),
            z: cos(t) * sin(d),
        }
    } else {
        sun_vector(solar_position(site, site.field(c"sun")), north)
    };
    let (color, intensity) = if angle.is_null() {
        (
            options.text(c"sunColor"),
            options.number(c"sunIntensity", 1.),
        )
    } else {
        (angle.text(c"color"), angle.number(c"intensity", 1.))
    };
    let rgb = parse_color(color.to_bytes(), true).unwrap_or(0xffffff);
    let tint = times(
        V3 {
            x: f64::from(rgb >> 16),
            y: f64::from((rgb >> 8) & 255),
            z: f64::from(rgb & 255),
        },
        intensity / 255.,
    );
    let state = if preview.is_null() && !options.option(c"sunlight", true) {
        -1
    } else {
        i32::from(direction.y > 0.)
    };
    Sunlight {
        direction,
        tint,
        state,
        disable_shadows: !angle.is_null() && !angle.option(c"castsShadows", true),
    }
}

/// # Safety
/// Both trees must be live or null. The options may be edited once the
/// calculation releases its input views.
pub(crate) unsafe fn scene_sun(options: *mut Json, p: *mut Json, forward: V3) -> Sunlight {
    let drawing = unsafe { PlanRef::from_raw(p) };
    let settings = unsafe { PlanRef::from_raw(options) };
    let light = if !rendering_copy() && p == plan() && !settings.has(c"_location") {
        study_sun(drawing, settings, forward)
    } else {
        sunlight(drawing, settings, forward, PlanRef::empty())
    };
    light.apply(unsafe { PlanEdit::from_raw(options) });
    light
}

/// # Safety
/// See scene_sun. Non-null output pointers must address writable V3 records.
#[no_mangle]
pub unsafe extern "C" fn render_sun(
    o: *mut Json,
    p: *mut Json,
    forward: V3,
    dir: *mut V3,
    tint: *mut V3,
) -> i32 {
    let light = unsafe { scene_sun(o, p, forward) };
    if !dir.is_null() {
        unsafe { dir.write(light.direction) }
    }
    if !tint.is_null() {
        unsafe { tint.write(light.tint) }
    }
    light.state
}

#[no_mangle]
pub unsafe extern "C" fn save_picture(
    path: *mut u16,
    pixels: *mut u8,
    w: i32,
    h: i32,
    options: *mut Json,
) -> bool {
    if (path.is_null()
        || (*path) == 0
        || pixels.is_null()
        || w < 1
        || h < 1
        || w > 16384
        || h > 16384
        || (w as usize) * (h as usize) > 64000000usize)
    {
        return false;
    }
    let mut out: FileOutput = FileOutput::default();
    let f: *mut c_void = begin_output(&raw mut out, path);
    return !f.is_null()
        && (end_output(&raw mut out, encode_pixels(f, pixels, w, h, options)) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn render_image(path: *mut u16, w: i32, h: i32) -> bool {
    return capture_picture(path, w, h, null_mut::<Json>());
}

const BACKDROP_FILTER:&str="Backdrop images\0*.png;*.jpg;*.jpeg;*.webp;*.hdr;*.tif;*.tiff;*.gif;*.bmp\0Radiance panoramas\0*.hdr\0All files\0*.*\0";
const BACKDROP_LIMIT: i32 = 64;
const BACKDROP_BYTES: usize = 16 * 1024 * 1024;

fn read_backdrop(path: &DrawingPath) -> Option<json::Owned> {
    if path.has_extension(".hdr") {
        panorama_from_file(path)
    } else {
        Some(picture_from_file(path, 2048, false)?.0)
    }
}

struct BackdropChoice {
    id: std::ffi::CString,
    spherical: bool,
}

impl BackdropChoice {
    fn from_asset(asset: PlanRef<'_>) -> Self {
        Self {
            id: asset.id().to_owned(),
            spherical: asset.flag(c"spherical"),
        }
    }
    fn apply(&self, mut settings: PlanEdit<'_>) {
        settings.set_text(c"backdrop", c"image");
        settings.set_text(c"backdropImage", &self.id);
        settings.set_flag(c"backdropSpherical", self.spherical);
    }
}

fn add_backdrop(mut drawing: PlanEdit<'_>, image: PlanRef<'_>) -> Option<BackdropChoice> {
    let data = image.text(c"dataUrl");
    let assets = drawing.view().field(c"renderBackdrops");
    if data.is_empty() || (!assets.is_null() && assets.kind() != ARRAY) {
        return None;
    }
    let mut bytes = data.count_bytes();
    for asset in assets.children() {
        let src = asset.text(c"src");
        if data == src {
            return Some(BackdropChoice::from_asset(asset));
        }
        bytes = bytes.checked_add(src.count_bytes())?;
    }
    if assets.count() >= BACKDROP_LIMIT || bytes > BACKDROP_BYTES {
        return None;
    }
    let title = image.text(c"name").to_bytes();
    let title = &title[..title.len().min(1023)];
    let end = title
        .iter()
        .rposition(|&b| b == b'.')
        .filter(|&i| i > 0)
        .unwrap_or(title.len());
    let title = std::ffi::CString::new(&title[..end]).ok()?;
    let hdr = image.flag(c"hdr");
    let sphere = hdr || (image.num(c"width") / image.num(c"height") - 2.).abs() < 0.05;
    let mut asset = drawing.append_entity(c"renderBackdrops", None);
    if asset.view().is_null() {
        return None;
    }
    asset.set_text(c"name", &title);
    asset.set_text(c"src", data);
    asset.set_flag(c"spherical", sphere);
    if hdr {
        asset.set_flag(c"hdr", true);
    }
    Some(BackdropChoice::from_asset(asset.view()))
}

/// # Safety
/// The caller lends a terminated path and live writable drawing and
/// settings objects. Settings may be a child of the supplied drawing.
#[no_mangle]
pub unsafe extern "C" fn render_import(p: *mut Json, path: *mut u16, o: *mut Json) -> bool {
    if p.is_null() || o.is_null() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let Some(image) = read_backdrop(&path) else {
        return false;
    };
    // Finish the parent edit and copy the asset ID before borrowing the
    // settings object. Appending a row never replaces an existing child.
    let Some(choice) = add_backdrop(unsafe { PlanEdit::from_raw(p) }, image.view()) else {
        return false;
    };
    choice.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

fn clear_image_use(mut settings: PlanEdit<'_>, key: &std::ffi::CStr) {
    if !settings.view().is(c"backdropImage", key) {
        return;
    }
    settings.set_text(c"backdropImage", c"");
    if settings.view().is(c"backdrop", c"image") {
        settings.set_text(c"backdrop", c"sky");
        settings.set_flag(c"sky", true);
    }
}

fn clear_view_images(mut views: PlanEdit<'_>, key: &std::ffi::CStr) {
    for index in 0..views.view().count() {
        clear_image_use(views.at(index), key);
    }
}

fn discard_backdrop(mut drawing: PlanEdit<'_>, key: &std::ffi::CStr) -> bool {
    let assets = drawing.view().field(c"renderBackdrops");
    let Some(index) = assets.id_index(key) else {
        return false;
    };
    clear_image_use(drawing.field(c"rendering"), key);
    clear_view_images(drawing.field(c"renderViews"), key);
    drawing.field(c"renderBackdrops").remove(index);
    true
}

/// # Safety
/// Supply a live drawing and terminated asset key. For the active drawing
/// call on its editor thread with exclusive access to the render settings.
#[no_mangle]
pub unsafe extern "C" fn remove_backdrop(p: *mut Json, key: *mut i8) -> bool {
    if key.is_null() || p.is_null() {
        return false;
    }
    // The key can belong to the deleted asset or a field that is cleared.
    let name = unsafe { std::ffi::CStr::from_ptr(key) }.to_owned();
    if !discard_backdrop(unsafe { PlanEdit::from_raw(p) }, &name) {
        return false;
    }
    if on_editor_thread() && p == plan() {
        clear_view_images(
            unsafe { PlanEdit::from_raw(app().render_tabs.get()) },
            &name,
        );
        clear_backdrop();
    }
    true
}

/// # Safety
/// Initiated from the main editor on its window thread. Dialog callbacks
/// and Windows codecs can both dispatch nested messages.
unsafe fn choose_backdrop() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let Some(path) = (unsafe { choose_file(&[], false, "", BACKDROP_FILTER) }) else {
        return;
    };
    if !mark.current() || !view.current() {
        return;
    }
    let image = {
        let _busy = EditorGuard::enter();
        read_backdrop(&path)
    };
    if !mark.current() || !view.current() {
        return;
    }
    let Some(choice) = image.as_ref().and_then(|image| {
        // SAFETY: the checked document is current and the image is an
        // independent tree. This edit makes no calls into window code.
        add_backdrop(unsafe { PlanEdit::from_raw(plan()) }, image.view())
    }) else {
        unsafe {
            notice(wide_ptr!("Could not import the backdrop. Check the image and the 16 MB total backdrop limit."));
        }
        return;
    };
    let mut patch = json::Owned::empty_object();
    choice.apply(patch.edit());
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
    }
    if mark.current() {
        unsafe {
            render_change(patch.as_mut_ptr());
        }
        if mark.same_drawing() {
            unsafe {
                changed(true);
            }
        }
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    fn example() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"name":"Ridge.high.png","width":20,"height":10,"dataUrl":"image-data"}"#,
        )
        .unwrap()
    }

    #[test]
    fn backdrops_reuse_data_and_clear_only_the_views_using_it() {
        let mut drawing = json::Owned::empty_object();
        let image = example();
        let choice = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert!(choice.spherical);
        let second = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert_eq!(choice.id, second.id);
        let assets = drawing.view().field(c"renderBackdrops");
        assert_eq!(assets.count(), 1);
        assert_eq!(assets.at(0).text(c"name"), c"Ridge.high");
        choice.apply(drawing.edit().ensure_object(c"rendering"));
        choice.apply(
            drawing
                .edit()
                .ensure_object(c"renderViews")
                .ensure_object(c"camera"),
        );
        drawing
            .edit()
            .field(c"renderViews")
            .ensure_object(c"other")
            .set_text(c"backdropImage", c"lake");
        assert!(discard_backdrop(drawing.edit(), &choice.id));
        assert!(!discard_backdrop(drawing.edit(), &choice.id));
        assert!(drawing.view().field(c"rendering").flag(c"sky"));
        let views = drawing.view().field(c"renderViews");
        assert!(views.field(c"camera").is(c"backdrop", c"sky"));
        assert!(views.field(c"other").is(c"backdropImage", c"lake"));
    }

    #[test]
    fn full_backdrop_lists_can_reuse_an_image_but_cannot_grow() {
        let mut drawing = json::Owned::empty_object();
        let mut image = example();
        image.edit().set_flag(c"hdr", true);
        image.edit().set_number(c"width", 15.);
        let choice = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert!(choice.spherical);
        for _ in 1..BACKDROP_LIMIT {
            drawing.edit().append_entity(c"renderBackdrops", None);
        }
        assert!(add_backdrop(drawing.edit(), image.view()).is_some());
        image.edit().set_text(c"dataUrl", c"new-image");
        let before = drawing.view().stamp(0);
        assert!(add_backdrop(drawing.edit(), image.view()).is_none());
        assert_eq!(before, drawing.view().stamp(0));
        let mut malformed = json::Owned::from_bytes(br#"{"renderBackdrops":false}"#).unwrap();
        let before = malformed.view().stamp(0);
        assert!(add_backdrop(malformed.edit(), image.view()).is_none());
        assert_eq!(before, malformed.view().stamp(0));
    }
}

unsafe fn prepare_render_edit(patch: *mut Json, defaults: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"_reverseY".as_ptr().cast_mut()
                } else {
                    c"_reverseX".as_ptr().cast_mut()
                };
                if !get(patch, key).is_null() {
                    setnum(
                        patch,
                        if i != 0 {
                            c"sliceYFrom".as_ptr().cast_mut()
                        } else {
                            c"sliceXFrom".as_ptr().cast_mut()
                        },
                        (if (flag(patch, key) as i32) != 0 {
                            (-1i32)
                        } else {
                            1
                        }) as f64,
                    );
                    unset(patch, key);
                }
            }
            i += 1;
        }
    }
    if (is(
        patch,
        c"sunSource".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (*text(patch, c"sunAngleId".as_ptr().cast_mut())) == 0
    {
        setstr(
            patch,
            c"sunAngleId".as_ptr().cast_mut(),
            text(defaults, c"sunAngleId".as_ptr().cast_mut()),
        );
    }
    if (is(
        patch,
        c"backdrop".as_ptr().cast_mut(),
        c"image".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (*text(patch, c"backdropImage".as_ptr().cast_mut())) == 0
        && (*text(defaults, c"backdropImage".as_ptr().cast_mut())) == 0
    {
        let asset: *mut Json = at(get(plan(), c"renderBackdrops".as_ptr().cast_mut()), 0);
        if !asset.is_null() {
            setstr(patch, c"backdropImage".as_ptr().cast_mut(), id(asset));
        }
    }
    if (*text(patch, c"backdropImage".as_ptr().cast_mut())) != 0 {
        let image: *mut Json = find_id(
            get(plan(), c"renderBackdrops".as_ptr().cast_mut()),
            text(patch, c"backdropImage".as_ptr().cast_mut()),
        );
        if get(patch, c"backdrop".as_ptr().cast_mut()).is_null() {
            setstr(
                patch,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
        }
        if get(patch, c"backdropSpherical".as_ptr().cast_mut()).is_null() {
            setbool(
                patch,
                c"backdropSpherical".as_ptr().cast_mut(),
                flag(image, c"spherical".as_ptr().cast_mut()),
            );
        }
    }
    if flag(patch, c"_timeColor".as_ptr().cast_mut()) {
        setstr(
            patch,
            c"backgroundColor".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    unset(patch, c"_timeColor".as_ptr().cast_mut());
    render_sanitize(patch);
}

const panel_fields: &[[*mut i8; 15]; 10] = &[
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"interiorAmbient".as_ptr().cast_mut();
        values[2] = c"daytimeAmbient".as_ptr().cast_mut();
        values[3] = c"nighttimeAmbient".as_ptr().cast_mut();
        values[4] = c"handDrawnOnTop".as_ptr().cast_mut();
        values[5] = c"exposure".as_ptr().cast_mut();
        values[6] = c"toneMapping".as_ptr().cast_mut();
        values[7] = c"ao".as_ptr().cast_mut();
        values[8] = c"aoIntensity".as_ptr().cast_mut();
        values[9] = c"bloom".as_ptr().cast_mut();
        values[10] = c"bloomStrength".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"shadowIntensity".as_ptr().cast_mut();
        values[2] = c"shadingContrast".as_ptr().cast_mut();
        values[3] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"autoExposure".as_ptr().cast_mut();
        values[1] = c"exposure".as_ptr().cast_mut();
        values[2] = c"toneMapping".as_ptr().cast_mut();
        values[3] = c"ptBounces".as_ptr().cast_mut();
        values[4] = c"ptTransBounces".as_ptr().cast_mut();
        values[5] = c"ptMaxSamples".as_ptr().cast_mut();
        values[6] = c"ptDenoise".as_ptr().cast_mut();
        values[7] = c"ptEnvironment".as_ptr().cast_mut();
        values[8] = c"ptNightEnvironment".as_ptr().cast_mut();
        values[9] = c"ptOnlyBackdrop".as_ptr().cast_mut();
        values[10] = c"hue".as_ptr().cast_mut();
        values[11] = c"saturation".as_ptr().cast_mut();
        values[12] = c"brightness".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"clayColor".as_ptr().cast_mut();
        values[1] = c"clayUseMaterial".as_ptr().cast_mut();
        values[2] = c"opaqueGlass".as_ptr().cast_mut();
        values[3] = c"aoIntensity".as_ptr().cast_mut();
        values[4] = c"exposure".as_ptr().cast_mut();
        values[5] = c"toneMapping".as_ptr().cast_mut();
        values[6] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"glassColor".as_ptr().cast_mut();
        values[1] = c"glassOpacity".as_ptr().cast_mut();
        values[2] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"warmColor".as_ptr().cast_mut();
        values[2] = c"coolColor".as_ptr().cast_mut();
        values[3] = c"warmBlend".as_ptr().cast_mut();
        values[4] = c"coolBlend".as_ptr().cast_mut();
        values[5] = c"shadowIntensity".as_ptr().cast_mut();
        values[6] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"watercolorBleed".as_ptr().cast_mut();
        values[2] = c"watercolorGrain".as_ptr().cast_mut();
        values[3] = c"watercolorEdges".as_ptr().cast_mut();
        values[4] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"hdColor".as_ptr().cast_mut();
        values[2] = c"hdThickness".as_ptr().cast_mut();
        values[3] = c"hdExtend".as_ptr().cast_mut();
        values[4] = c"hdAmplitude".as_ptr().cast_mut();
        values[5] = c"hdFrequency".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"duoLight".as_ptr().cast_mut();
        values[2] = c"duoDark".as_ptr().cast_mut();
        values[3] = c"duoDesaturation".as_ptr().cast_mut();
        values[4] = c"duoTone".as_ptr().cast_mut();
        values[5] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"sunIntensity".as_ptr().cast_mut();
        values[1] = c"sunColor".as_ptr().cast_mut();
        values[2] = c"sunFollowsCamera".as_ptr().cast_mut();
        values[3] = c"sunMode".as_ptr().cast_mut();
        values[4] = c"sunTilt".as_ptr().cast_mut();
        values[5] = c"sunDirection".as_ptr().cast_mut();
        values
    },
];
unsafe fn copy_panel(h: *mut c_void, dest: *mut Json, source: *mut Json, panel: i32) {
    let Some(keys) = panel_fields.get(panel as usize) else {
        return;
    };
    for &key in keys {
        if key.is_null() {
            break;
        }
        let value = get(source, key);
        if !value.is_null() {
            put(dest, key, copy(value));
            if !h.is_null() {
                refresh_inspector_field(h, key);
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RenderEdit {
    pub defaults: *mut Json,
    pub last: *mut Json,
}
unsafe fn adjust_render_fields(h: *mut c_void, changes: *mut Json, edit: *mut RenderEdit) {
    let last: *mut Json = (*edit).last;
    if (flag(changes, c"_resetStyle".as_ptr().cast_mut()) as i32) != 0
        || (flag(changes, c"_resetSun".as_ptr().cast_mut()) as i32) != 0
    {
        let base: *mut Json = copy(property(
            scene_library().data,
            c"render.settings".as_ptr().cast_mut(),
        ));
        merge_fields(base, get(plan(), c"rendering".as_ptr().cast_mut()));
        let mode: *mut i8 = text(
            if !get(changes, c"technique".as_ptr().cast_mut()).is_null() {
                changes
            } else {
                last
            },
            c"technique".as_ptr().cast_mut(),
        );
        let panel: i32 = (if (flag(changes, c"_resetSun".as_ptr().cast_mut()) as i32) != 0 {
            ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)
        } else {
            mode_index(mode)
        });
        copy_panel(h, changes, base, panel);
        drop(base);
        SetDlgItemTextW(
            h,
            13,
            wide_ptr!("Restored plan defaults. Choose OK to keep these changes."),
        );
    } else {
        if !get(changes, c"exposure".as_ptr().cast_mut()).is_null()
            && num(changes, c"exposure".as_ptr().cast_mut())
                != num(last, c"exposure".as_ptr().cast_mut())
        {
            setbool(changes, c"autoExposure".as_ptr().cast_mut(), false);
            refresh_inspector_field(h, c"autoExposure".as_ptr().cast_mut());
        }
        if (!get(changes, c"sunTilt".as_ptr().cast_mut()).is_null()
            && num(changes, c"sunTilt".as_ptr().cast_mut())
                != num(last, c"sunTilt".as_ptr().cast_mut()))
            || (!get(changes, c"sunDirection".as_ptr().cast_mut()).is_null()
                && num(changes, c"sunDirection".as_ptr().cast_mut())
                    != num(last, c"sunDirection".as_ptr().cast_mut()))
        {
            setstr(
                changes,
                c"sunMode".as_ptr().cast_mut(),
                c"fixed".as_ptr().cast_mut(),
            );
            setstr(
                changes,
                c"sunSource".as_ptr().cast_mut(),
                c"generic".as_ptr().cast_mut(),
            );
            setbool(changes, c"sunFollowsCamera".as_ptr().cast_mut(), false);
            refresh_inspector_field(h, c"sunMode".as_ptr().cast_mut());
            refresh_inspector_field(h, c"sunSource".as_ptr().cast_mut());
            refresh_inspector_field(h, c"sunFollowsCamera".as_ptr().cast_mut());
        }
        if !get(changes, c"sunAngleId".as_ptr().cast_mut()).is_null()
            && !is(
                last,
                c"sunAngleId".as_ptr().cast_mut(),
                text(changes, c"sunAngleId".as_ptr().cast_mut()),
            )
        {
            setstr(
                changes,
                c"sunSource".as_ptr().cast_mut(),
                c"angle".as_ptr().cast_mut(),
            );
            refresh_inspector_field(h, c"sunSource".as_ptr().cast_mut());
        }
        if !get(changes, c"backdropImage".as_ptr().cast_mut()).is_null()
            && !is(
                last,
                c"backdropImage".as_ptr().cast_mut(),
                text(changes, c"backdropImage".as_ptr().cast_mut()),
            )
        {
            let asset: *mut Json = find_id(
                get(plan(), c"renderBackdrops".as_ptr().cast_mut()),
                text(changes, c"backdropImage".as_ptr().cast_mut()),
            );
            setstr(
                changes,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
            setbool(
                changes,
                c"backdropSpherical".as_ptr().cast_mut(),
                flag(asset, c"spherical".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"backdrop".as_ptr().cast_mut());
            refresh_inspector_field(h, c"backdropSpherical".as_ptr().cast_mut());
        }
    }
    merge_fields(last, changes);
}

unsafe extern "C" fn preview_render_edit(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let edit: *mut RenderEdit = context as *mut RenderEdit;
    adjust_render_fields(h, changes, edit);
    let patch: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let field0: *mut Json = at(changes, i);
                assign_property(patch, (*field0).key, copy(field0));
            }
            i += 1;
        }
    }
    prepare_render_edit(patch, (*edit).defaults);
    if json_stamp(0u64, app().render_preview.get()) == json_stamp(0u64, patch) {
        drop(patch);
        return;
    }
    drop(app().render_preview.get());
    app().render_preview.set(patch);
    app().rebuild.set(true);
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn inspect_render(ui: *mut Inspector) -> bool {
    let before: *mut Json = app().render_preview.get();
    app().render_preview.set(null_mut::<Json>());
    let mut edit: RenderEdit = RenderEdit {
        defaults: (*ui).defaults,
        last: copy((*ui).defaults),
    };
    (*ui).on_edit = Some(preview_render_edit);
    (*ui).context = &raw mut edit as *mut c_void;
    let ok: bool = inspect_settings(ui);
    drop(edit.last);
    (*ui).on_edit = None;
    (*ui).context = null_mut::<c_void>();
    drop(app().render_preview.get());
    app().render_preview.set(before);
    app().rebuild.set(true);
    redraw();
    if ok {
        prepare_render_edit((*ui).target, (*ui).defaults);
    }
    return ok;
}

unsafe fn render_dialog(cmd: i32) {
    let r: *mut Json = render_options(plan(), app().lens.get());
    let patch: *mut Json = node(OBJECT);
    let choices: *mut Json = property(scene_library().data, c"render.modes".as_ptr().cast_mut());
    let images: *mut Json = get(plan(), c"renderBackdrops".as_ptr().cast_mut());
    let defs: *mut Json = copy(property(
        scene_library().data,
        c"render.techniques".as_ptr().cast_mut(),
    ));
    merge_fields(defs, get(r, c"techniques".as_ptr().cast_mut()));
    put(r, c"techniques".as_ptr().cast_mut(), defs);
    setbool(
        r,
        c"_reverseX".as_ptr().cast_mut(),
        num(r, c"sliceXFrom".as_ptr().cast_mut()) < 0.0f64,
    );
    setbool(
        r,
        c"_reverseY".as_ptr().cast_mut(),
        num(r, c"sliceYFrom".as_ptr().cast_mut()) < 0.0f64,
    );
    let mut fields: [Setting; 82] = [
        Setting {
            page: wide_ptr!("Technique"),
            path: c"technique".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"shadows".as_ptr().cast_mut(),
            label: wide_ptr!("Cast shadows"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"reflections".as_ptr().cast_mut(),
            label: wide_ptr!("Reflections"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"opaqueGlass".as_ptr().cast_mut(),
            label: wide_ptr!("Opaque glass"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"hideFacingWalls".as_ptr().cast_mut(),
            label: wide_ptr!("Hide facing walls"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"shadingContrast".as_ptr().cast_mut(),
            label: wide_ptr!("Shading contrast"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"lineWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Line width (pixels)"),
            type_: REAL_VALUE,
            initial: 1.25f64,
            min: 0.5f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"handDrawnOnTop".as_ptr().cast_mut(),
            label: wide_ptr!("Overlay hand drawn edges"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"_resetStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Selected style"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Reset to Defaults".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"exposure".as_ptr().cast_mut(),
            label: wide_ptr!("Exposure"),
            type_: REAL_VALUE,
            initial: 1.05f64,
            min: 0.05f64,
            max: 8.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"autoExposure".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic exposure"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"toneMapping".as_ptr().cast_mut(),
            label: wide_ptr!("Tone mapping"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"aces=ACES|agx=AgX|hable=Hable|neutral=Neutral"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"interiorAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Interior ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"daytimeAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Daylight ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"nighttimeAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Night ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"shadowIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow strength"),
            type_: REAL_VALUE,
            initial: 0.55f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"ao".as_ptr().cast_mut(),
            label: wide_ptr!("Ambient occlusion"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"aoIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Occlusion strength"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"bloom".as_ptr().cast_mut(),
            label: wide_ptr!("Bloom"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"bloomStrength".as_ptr().cast_mut(),
            label: wide_ptr!("Bloom strength"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"hue".as_ptr().cast_mut(),
            label: wide_ptr!("Hue (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -180i32 as f64,
            max: 180.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"saturation".as_ptr().cast_mut(),
            label: wide_ptr!("Saturation"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"brightness".as_ptr().cast_mut(),
            label: wide_ptr!("Brightness"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Background"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"sky=Generated sky|color=Solid color|image=Imported picture"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backgroundColor".as_ptr().cast_mut(),
            label: wide_ptr!("Solid color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropImage".as_ptr().cast_mut(),
            label: wide_ptr!("Picture"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: images,
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropSpherical".as_ptr().cast_mut(),
            label: wide_ptr!("Wrap around the camera"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropRotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"clouds".as_ptr().cast_mut(),
            label: wide_ptr!("Cloud cover"),
            type_: REAL_VALUE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"_timeColor".as_ptr().cast_mut(),
            label: wide_ptr!("Match solid color to time of day"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"_remove".as_ptr().cast_mut(),
            label: wide_ptr!("Remove chosen picture from plan"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"dof".as_ptr().cast_mut(),
            label: wide_ptr!("Depth of field"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"fStop".as_ptr().cast_mut(),
            label: wide_ptr!("Lens f-stop"),
            type_: REAL_VALUE,
            initial: 4.0f64,
            min: 0.5f64,
            max: 64.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"focusDistance".as_ptr().cast_mut(),
            label: wide_ptr!("Focus distance (0 for auto)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthCue".as_ptr().cast_mut(),
            label: wide_ptr!("Fade distant objects"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End distance"),
            type_: DISTANCE,
            initial: 480.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Fade strength"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthColor".as_ptr().cast_mut(),
            label: wide_ptr!("Fade color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceX".as_ptr().cast_mut(),
            label: wide_ptr!("Cut from the left"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceXPos".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"_reverseX".as_ptr().cast_mut(),
            label: wide_ptr!("Measure from right"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceY".as_ptr().cast_mut(),
            label: wide_ptr!("Cut from the back"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceYPos".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"_reverseY".as_ptr().cast_mut(),
            label: wide_ptr!("Measure from front"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceZ".as_ptr().cast_mut(),
            label: wide_ptr!("Cut down from top"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceZPos".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"glassColor".as_ptr().cast_mut(),
            label: wide_ptr!("Glass house color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"glassOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Glass house opacity"),
            type_: REAL_VALUE,
            initial: 0.22f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"clayColor".as_ptr().cast_mut(),
            label: wide_ptr!("Clay color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"clayUseMaterial".as_ptr().cast_mut(),
            label: wide_ptr!("Tint clay with materials"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"warmColor".as_ptr().cast_mut(),
            label: wide_ptr!("Warm color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"warmBlend".as_ptr().cast_mut(),
            label: wide_ptr!("Warm blend"),
            type_: REAL_VALUE,
            initial: 0.3f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"coolColor".as_ptr().cast_mut(),
            label: wide_ptr!("Cool color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"coolBlend".as_ptr().cast_mut(),
            label: wide_ptr!("Cool blend"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorEdges".as_ptr().cast_mut(),
            label: wide_ptr!("Watercolor edges"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorGrain".as_ptr().cast_mut(),
            label: wide_ptr!("Paper grain"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorBleed".as_ptr().cast_mut(),
            label: wide_ptr!("Color bleed"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdColor".as_ptr().cast_mut(),
            label: wide_ptr!("Ink color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness (pixels)"),
            type_: REAL_VALUE,
            initial: 1.5f64,
            min: 0.5f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdExtend".as_ptr().cast_mut(),
            label: wide_ptr!("Overrun (pixels)"),
            type_: REAL_VALUE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdAmplitude".as_ptr().cast_mut(),
            label: wide_ptr!("Wobble amplitude"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdFrequency".as_ptr().cast_mut(),
            label: wide_ptr!("Wobble frequency"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoLight".as_ptr().cast_mut(),
            label: wide_ptr!("Light color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoDark".as_ptr().cast_mut(),
            label: wide_ptr!("Dark color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoDesaturation".as_ptr().cast_mut(),
            label: wide_ptr!("Desaturation"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoTone".as_ptr().cast_mut(),
            label: wide_ptr!("Tone balance"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptBounces".as_ptr().cast_mut(),
            label: wide_ptr!("Diffuse bounces"),
            type_: INTEGER,
            initial: 6.0f64,
            min: 1.0f64,
            max: 20.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptTransBounces".as_ptr().cast_mut(),
            label: wide_ptr!("Transmission bounces"),
            type_: INTEGER,
            initial: 8.0f64,
            min: 1.0f64,
            max: 30.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptMaxSamples".as_ptr().cast_mut(),
            label: wide_ptr!("Sample limit"),
            type_: INTEGER,
            initial: 500.0f64,
            min: 1.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptEnvironment".as_ptr().cast_mut(),
            label: wide_ptr!("Day environment"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptNightEnvironment".as_ptr().cast_mut(),
            label: wide_ptr!("Night environment"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptOnlyBackdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Use backdrop for environment"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptDenoise".as_ptr().cast_mut(),
            label: wide_ptr!("Denoise ray traced images"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.camera".as_ptr().cast_mut(),
            label: wide_ptr!("Camera"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.overview".as_ptr().cast_mut(),
            label: wide_ptr!("Overview"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.cameraAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate camera"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.overviewAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate overview"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.elevationAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate elevation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"_defaults".as_ptr().cast_mut(),
            label: wide_ptr!("Use all settings as plan defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"_styleDefault".as_ptr().cast_mut(),
            label: wide_ptr!("Use current style settings as defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Rendering Technique Options"),
        target: patch,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 82]>() / size_of::<Setting>()) as i32),
        initial_page: if cmd == R_DEPTH {
            wide_ptr!("Depth Cue")
        } else {
            (if cmd == R_SLICE {
                wide_ptr!("Cross Section")
            } else {
                (if cmd == R_BACKDROP {
                    wide_ptr!("Backdrop")
                } else {
                    wide_ptr!("Technique")
                })
            })
        },
        defaults: r,
        ..Default::default()
    };
    if inspect_render(&raw mut ui) {
        let mut edited: bool = false;
        let asset: *mut Json = find_id(
            images,
            text(
                if !get(patch, c"backdropImage".as_ptr().cast_mut()).is_null() {
                    patch
                } else {
                    r
                },
                c"backdropImage".as_ptr().cast_mut(),
            ),
        );
        if (flag(patch, c"_remove".as_ptr().cast_mut()) as i32) != 0 && !asset.is_null() {
            let key = PlanRef::from_raw(asset).id().to_owned();
            clear_image_use(PlanEdit::from_raw(r), &key);
            clear_image_use(PlanEdit::from_raw(patch), &key);
            edited = remove_backdrop(plan(), key.as_ptr().cast_mut());
            setstr(
                patch,
                c"backdropImage".as_ptr().cast_mut(),
                c"".as_ptr().cast_mut(),
            );
            if is(
                patch,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            ) {
                setstr(
                    patch,
                    c"backdrop".as_ptr().cast_mut(),
                    c"sky".as_ptr().cast_mut(),
                );
            }
        } else if !asset.is_null()
            && !get(patch, c"backdropSpherical".as_ptr().cast_mut()).is_null()
            && (flag(patch, c"backdropSpherical".as_ptr().cast_mut()) as i32)
                != (flag(asset, c"spherical".as_ptr().cast_mut()) as i32)
        {
            setbool(
                asset,
                c"spherical".as_ptr().cast_mut(),
                flag(patch, c"backdropSpherical".as_ptr().cast_mut()),
            );
            edited = true;
        }
        unset(patch, c"_remove".as_ptr().cast_mut());
        if (flag(patch, c"_styleDefault".as_ptr().cast_mut()) as i32) != 0
            && !flag(patch, c"_defaults".as_ptr().cast_mut())
        {
            let look: *mut Json = copy(r);
            merge_fields(look, patch);
            copy_panel(
                null_mut::<c_void>(),
                ensure(plan(), c"rendering".as_ptr().cast_mut(), OBJECT),
                look,
                mode_index(text(look, c"technique".as_ptr().cast_mut())),
            );
            drop(look);
            edited = true;
        }
        unset(patch, c"_styleDefault".as_ptr().cast_mut());
        if flag(patch, c"_defaults".as_ptr().cast_mut()) {
            unset(patch, c"_defaults".as_ptr().cast_mut());
            unset(r, c"_reverseX".as_ptr().cast_mut());
            unset(r, c"_reverseY".as_ptr().cast_mut());
            merge_fields(r, patch);
            render_sanitize(r);
            merge_fields(ensure(plan(), c"rendering".as_ptr().cast_mut(), OBJECT), r);
            edited = true;
        }
        if edited {
            changed(true);
        }
        render_change(patch);
    }
    drop(patch);
    drop(r);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RenderSettingsRecord653 {
    pub cmd: i32,
    pub field: *mut i8,
}
const TOGGLES: [RenderSettingsRecord653; 8] = [
    RenderSettingsRecord653 {
        cmd: R_REFLECT,
        field: c"reflections".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: R_DENOISE,
        field: c"ptDenoise".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: R_EDGES,
        field: c"handDrawnOnTop".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: R_AO,
        field: c"ao".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: R_BLOOM,
        field: c"bloom".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: R_SKY,
        field: c"sky".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: SUN_ON,
        field: c"sunlight".as_ptr().cast_mut(),
    },
    RenderSettingsRecord653 {
        cmd: SUN_NIGHT,
        field: c"nightLights".as_ptr().cast_mut(),
    },
];
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Sliders {
    pub size: [f64; 3],
    pub options: *mut Json,
    pub reverse: [bool; 2],
    pub manual: [bool; 2],
    pub loading: bool,
}
const PLANES: [*mut i8; 3] = [
    c"sliceX".as_ptr().cast_mut(),
    c"sliceY".as_ptr().cast_mut(),
    c"sliceZ".as_ptr().cast_mut(),
];
const AMOUNTS: [*mut i8; 3] = [
    c"sliceXPos".as_ptr().cast_mut(),
    c"sliceYPos".as_ptr().cast_mut(),
    c"sliceZPos".as_ptr().cast_mut(),
];
const SIDES: [*mut i8; 2] = [
    c"sliceXFrom".as_ptr().cast_mut(),
    c"sliceYFrom".as_ptr().cast_mut(),
];
unsafe fn slice_preview(h: *mut c_void, s: *mut Sliders, i: i32, slide: bool) {
    if slide {
        CheckDlgButton(h, 10 + i, 1u32);
    }
    let on: bool = IsDlgButtonChecked(h, 10 + i) == 1u32;
    if (i < 2
        && (on as i32) != 0
        && !(*s).loading
        && !flag(app().render_preview.get(), PLANES[i as usize])
        && !(*s).manual[i as usize])
    {
        CheckDlgButton(
            h,
            40 + i,
            (if ((*s).reverse[i as usize] as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
    }
    let reverse: bool = i < 2 && IsDlgButtonChecked(h, 40 + i) == 1u32;
    let pos: f64 = if (slide as i32) != 0 {
        (((SendDlgItemMessageW(h, 20 + i, 1024u32, 0u64, 0i64) as f64) * (*s).size[i as usize])
            / 2000.0f64)
    } else {
        num(app().render_preview.get(), AMOUNTS[i as usize])
    };
    if !slide {
        SendDlgItemMessageW(
            h,
            20 + i,
            (1024 + 5) as u32,
            1u64,
            round(2000.0f64 * clamp(pos / (*s).size[i as usize], 0.0f64, 1.0f64)) as i64,
        );
    }
    if i < 2 {
        SetDlgItemTextW(
            h,
            10 + i,
            if i != 0 {
                (if (reverse as i32) != 0 {
                    wide_ptr!("From front")
                } else {
                    wide_ptr!("From back")
                })
            } else {
                (if (reverse as i32) != 0 {
                    wide_ptr!("From right")
                } else {
                    wide_ptr!("From left")
                })
            },
        );
    }
    if (slide as i32) != 0 || SendDlgItemMessageW(h, 30 + i, 184u32, 0u64, 0i64) == 0 {
        let mut buf: [i8; 64] = [0; 64];
        let mut label: [u16; 64] = [0; 64];
        plan_length(&raw mut buf as *mut i8, pos, plan());
        write_wide(&mut label, fixed_cstr(&buf));
        SetDlgItemTextW(h, 30 + i, &raw mut label as *mut u16);
        SendDlgItemMessageW(h, 30 + i, 185u32, 0u64, 0i64);
        SetDlgItemTextW(h, 52, wide_ptr!(""));
    }
    setbool(app().render_preview.get(), PLANES[i as usize], on);
    setnum(app().render_preview.get(), AMOUNTS[i as usize], pos);
    if i < 2 {
        setnum(
            app().render_preview.get(),
            SIDES[i as usize],
            (if (reverse as i32) != 0 { (-1i32) } else { 1 }) as f64,
        );
    }
    app().rebuild.set(true);
    redraw();
}

unsafe fn slice_text(h: *mut c_void, s: *mut Sliders, slot: i32) -> bool {
    if SendDlgItemMessageW(h, 30 + slot, 184u32, 0u64, 0i64) == 0 {
        return true;
    }
    let mut text0: [u16; 128] = [0; 128];
    let mut buf: [i8; 512] = [0; 512];
    let mut pos: f64 = 0.0;
    GetDlgItemTextW(
        h,
        30 + slot,
        &raw mut text0 as *mut u16,
        ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
    );
    if (WideCharToMultiByte(
        65001u32,
        128u32,
        &raw mut text0 as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        ((size_of::<[i8; 512]>() / size_of::<i8>()) as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0
        || !read_length(&raw mut buf as *mut i8, units(plan()), &raw mut pos)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, pos as f64) <= 0)
        || pos < 0.0f64
        || pos > 1000000.0f64)
    {
        SetDlgItemTextW(h, 52, wide_ptr!("Enter a valid distance of zero or more."));
        return false;
    }
    setnum(app().render_preview.get(), AMOUNTS[slot as usize], pos);
    SendDlgItemMessageW(h, 30 + slot, 185u32, 0u64, 0i64);
    CheckDlgButton(h, 10 + slot, 1u32);
    slice_preview(h, s, slot, false);
    return true;
}

unsafe extern "C" fn slider_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut Sliders = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Sliders);
    if msg == 272u32 {
        s = lp as *mut Sliders;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*s).loading = true;
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    SendDlgItemMessageW(
                        h,
                        20 + i,
                        (1024 + 6) as u32,
                        1u64,
                        (((((((0u64 & 65535u64) as u16) as u32)
                            | ((((2000u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    );
                    SendDlgItemMessageW(h, 20 + i, (1024 + 20) as u32, 200u64, 0i64);
                    SendDlgItemMessageW(h, 30 + i, 197u32, 127u64, 0i64);
                    setnum(
                        app().render_preview.get(),
                        AMOUNTS[i as usize],
                        num((*s).options, AMOUNTS[i as usize]),
                    );
                    let active: bool = flag((*s).options, PLANES[i as usize]);
                    CheckDlgButton(h, 10 + i, (if (active as i32) != 0 { 1 } else { 0 }) as u32);
                    if i < 2 {
                        let reverse: bool = ((if (active as i32) != 0 {
                            ((num((*s).options, SIDES[i as usize]) < 0.0f64) as i32)
                        } else {
                            ((*s).reverse[i as usize] as i32)
                        }) != 0);
                        CheckDlgButton(
                            h,
                            40 + i,
                            (if (reverse as i32) != 0 { 1 } else { 0 }) as u32,
                        );
                    }
                    slice_preview(h, s, i, false);
                }
                i += 1;
            }
        }
        (*s).loading = false;
        let mut parent: tagRECT = tagRECT::default();
        let mut r: tagRECT = tagRECT::default();
        if GetWindowRect(app().main.get(), &raw mut parent) != 0
            && GetWindowRect(h, &raw mut r) != 0
        {
            SetWindowPos(
                h,
                null_mut::<c_void>(),
                fmax(
                    parent.left as f64,
                    (((parent.right - r.right) + r.left) - 20) as f64,
                ) as i32,
                parent.top + 100,
                0,
                0,
                (4 | 1) as u32,
            );
        }
        return 1i64;
    }
    if s.is_null() {
        return 0i64;
    }
    if msg == 276u32 && lp != 0 {
        let i: i32 = GetDlgCtrlID(lp as *mut c_void) - 20;
        if i >= 0 && i < 3 {
            slice_preview(h, s, i, true);
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 51 || cmd == 2 {
        if cmd != 2 {
            {
                let mut i: i32 = 0;
                while i < 3 {
                    if !slice_text(h, s, i) {
                        SetFocus(GetDlgItem(h, 30 + i));
                        SendDlgItemMessageW(h, 30 + i, 177u32, 0u64, -1i32 as i64);
                        return 1i64;
                    }
                    i += 1;
                }
            }
        }
        EndDialog(h, cmd as i64);
    } else if cmd == 50 {
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    setnum(app().render_preview.get(), AMOUNTS[i as usize], 0.0f64);
                    SendDlgItemMessageW(h, 30 + i, 185u32, 0u64, 0i64);
                    CheckDlgButton(h, 10 + i, 0u32);
                    if i < 2 {
                        (*s).manual[i as usize] = false;
                        CheckDlgButton(
                            h,
                            40 + i,
                            (if ((*s).reverse[i as usize] as i32) != 0 {
                                1
                            } else {
                                0
                            }) as u32,
                        );
                    }
                    slice_preview(h, s, i, false);
                }
                i += 1;
            }
        }
    } else if cmd >= 10 && cmd <= 12 {
        if cmd < 12 && IsDlgButtonChecked(h, cmd) != 1u32 {
            (*s).manual[(cmd - 10) as usize] = false;
        }
        slice_preview(h, s, cmd - 10, false);
    } else if cmd == 40 || cmd == 41 {
        (*s).manual[(cmd - 40) as usize] = true;
        slice_preview(h, s, cmd - 40, false);
    } else if (cmd >= 30 && cmd <= 32 && ((((wp >> 16) & 65535u64) as u16) as i32) == 512) {
        slice_text(h, s, cmd - 30);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn slide_view() {
    let ModelExtent {
        bounds: b,
        low: lo,
        high: hi,
    } = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
    );
    let mut s: Sliders = Sliders {
        size: [
            fmax(1.0f64, b.hi.x - b.lo.x),
            fmax(1.0f64, b.hi.y - b.lo.y),
            fmax(1.0f64, hi - lo),
        ],
        options: render_options(plan(), app().lens.get()),
        ..Default::default()
    };
    let lens: *mut Json = node(OBJECT);
    capture_camera(lens);
    let eye: *mut Json = get(lens, c"position".as_ptr().cast_mut());
    s.reverse[0] =
        (b.valid as i32) != 0 && num(eye, c"x".as_ptr().cast_mut()) > (b.hi.x + b.lo.x) * 0.5f64;
    s.reverse[1] =
        (b.valid as i32) != 0 && num(eye, c"z".as_ptr().cast_mut()) > (b.hi.y + b.lo.y) * 0.5f64;
    drop(lens);
    drop(app().render_preview.get());
    app().render_preview.set(node(OBJECT));
    let answer: i64 = native_dialog(
        app().instance.get(),
        (209u16 as u64) as *mut u16,
        app().main.get(),
        slider_proc,
        &raw mut s as i64,
    );
    let patch: *mut Json = app().render_preview.get();
    app().render_preview.set(null_mut::<Json>());
    if answer == 1i64 || answer == 51i64 {
        render_change(patch);
    }
    drop(patch);
    drop(s.options);
    app().rebuild.set(true);
    redraw();
    if answer == 51i64 {
        render_dialog(R_SLICE);
    }
}

#[no_mangle]
pub unsafe extern "C" fn picture_size(o: *mut Json, width: i32, height: i32) -> bool {
    let mut w: f64 = width as f64;
    let mut h: f64 = height as f64;
    if o.is_null() || width < 1 || height < 1 {
        return false;
    }
    if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"square".as_ptr().cast_mut(),
    ) {
        w = {
            let value = 2048.0f64;
            h = value;
            value
        };
    } else if (is(o, c"size".as_ptr().cast_mut(), c"view4".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"size".as_ptr().cast_mut(),
            c"double".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let factor: f64 =
            (if (is(o, c"size".as_ptr().cast_mut(), c"view4".as_ptr().cast_mut()) as i32) != 0 {
                4
            } else {
                2
            }) as f64;
        w *= factor;
        h *= factor;
    } else if is(o, c"size".as_ptr().cast_mut(), c"hd".as_ptr().cast_mut()) {
        w = 1920.0f64;
        h = 1080.0f64;
    } else if is(o, c"size".as_ptr().cast_mut(), c"qhd".as_ptr().cast_mut()) {
        w = 2560.0f64;
        h = 1440.0f64;
    } else if is(o, c"size".as_ptr().cast_mut(), c"4k".as_ptr().cast_mut()) {
        w = 3840.0f64;
        h = 2160.0f64;
    } else if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"pixels".as_ptr().cast_mut(),
    ) {
        w = num(o, c"w".as_ptr().cast_mut());
        h = num(o, c"h".as_ptr().cast_mut());
    } else if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"inches".as_ptr().cast_mut(),
    ) {
        let dpi: f64 = number(o, c"dpi".as_ptr().cast_mut(), 300.0f64);
        if dpi < 36.0f64 || dpi > 1200.0f64 {
            return false;
        }
        w = round(num(o, c"inW".as_ptr().cast_mut()) * dpi);
        h = round(num(o, c"inH".as_ptr().cast_mut()) * dpi);
    } else if !is(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut()) {
        return false;
    }
    if !(w >= 16.0f64 && h >= 16.0f64 && w <= 8192.0f64 && h <= 8192.0f64)
        || w != round(w)
        || h != round(h)
        || w * h > 16777216.0f64
    {
        return false;
    }
    setnum(o, c"width".as_ptr().cast_mut(), w);
    setnum(o, c"height".as_ptr().cast_mut(), h);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PictureForm {
    pub aspect: f64,
    pub previous: [f64; 4],
    pub options: *mut Json,
    pub samples: i32,
}
unsafe extern "C" fn picture_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let form: *mut PictureForm = context as *mut PictureForm;
    let o: *mut Json = (*form).options;
    let mut page: [u16; 64] = [0; 64];
    GetDlgItemTextW(
        h,
        12,
        &raw mut page as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
    );
    let size: *mut i8 = text(
        if !get(edits, c"size".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            o
        },
        c"size".as_ptr().cast_mut(),
    );
    let view: bool = strcmp(size, c"view".as_ptr().cast_mut()) == 0;
    let pixels: bool = strcmp(size, c"pixels".as_ptr().cast_mut()) == 0;
    let inches: bool = strcmp(size, c"inches".as_ptr().cast_mut()) == 0;
    if wcscmp(&raw mut page as *mut u16, wide_ptr!("Physically Based")) == 0 {
        let use_: bool = (view as i32) != 0 && (*form).samples > 0;
        EnableWindow(GetDlgItem(h, 300), use_ as i32);
        let retrace: bool = !use_
            || !option(
                edits,
                c"current".as_ptr().cast_mut(),
                flag(o, c"current".as_ptr().cast_mut()),
            );
        EnableWindow(GetDlgItem(h, 301), retrace as i32);
        EnableWindow(GetDlgItem(h, 302), retrace as i32);
        return;
    }
    if wcscmp(&raw mut page as *mut u16, wide_ptr!("Picture")) != 0 {
        return;
    }
    EnableWindow(
        GetDlgItem(h, 301),
        !is(
            if !get(edits, c"format".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                o
            },
            c"format".as_ptr().cast_mut(),
            c"png".as_ptr().cast_mut(),
        ) as i32,
    );
    {
        let mut i: i32 = 3;
        while i < 8 {
            EnableWindow(
                GetDlgItem(h, 300 + i),
                (if i < 5 {
                    (pixels as i32)
                } else {
                    (inches as i32)
                }),
            );
            i += 1;
        }
    }
    EnableWindow(
        GetDlgItem(h, 308),
        ((pixels as i32) != 0 || (inches as i32) != 0) as i32,
    );
    let mut keys: [*mut i8; 4] = [
        c"w".as_ptr().cast_mut(),
        c"h".as_ptr().cast_mut(),
        c"inW".as_ptr().cast_mut(),
        c"inH".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle2: while i < 4 {
            {
                let v0: f64 = number(edits, keys[i as usize], num(o, keys[i as usize]));
                if v0 == (*form).previous[i as usize] {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*form).previous[i as usize] = v0;
                if (!option(
                    edits,
                    c"lock".as_ptr().cast_mut(),
                    flag(o, c"lock".as_ptr().cast_mut()),
                ) || (if i < 2 {
                    (pixels as i32)
                } else {
                    (inches as i32)
                }) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let j: i32 = i ^ 1;
                let mut next: f64 = if (i % 2) != 0 {
                    (v0 * (*form).aspect)
                } else {
                    (v0 / (*form).aspect)
                };
                next = if i < 2 {
                    clamp(round(next), 16.0f64, 8192.0f64)
                } else {
                    clamp(round(next * 100.0f64) / 100.0f64, 0.5f64, 200.0f64)
                };
                (*form).previous[j as usize] = next;
                setnum(edits, keys[j as usize], next);
                let mut value: [u16; 48] = [0; 48];
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.10g"),
                    next,
                );
                SetDlgItemTextW(h, 303 + j, &raw mut value as *mut u16);
                SendDlgItemMessageW(h, 303 + j, 185u32, 0u64, 0i64);
            }
            i += 1;
        }
    }
    let draft: *mut Json = copy(o);
    merge_fields(draft, edits);
    let mut summary: [u16; 96] = [0; 96];
    if picture_size(draft, app().width.get(), app().height.get()) {
        swprintf(
            &raw mut summary as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Output size   %.0f x %.0f pixels"),
            num(draft, c"width".as_ptr().cast_mut()),
            num(draft, c"height".as_ptr().cast_mut()),
        );
    } else {
        wcscpy(
            &raw mut summary as *mut u16,
            wide_ptr!("Use 16 to 8192 pixels per side and up to 16 megapixels."),
        );
    }
    SetDlgItemTextW(h, 13, &raw mut summary as *mut u16);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn picture_options(o: *mut Json, traced: bool) -> bool {
    if app().width.get() < 1 || app().height.get() < 1 {
        return false;
    }
    let aspect: f64 = (app().width.get() as f64) / (app().height.get() as f64);
    let options: *mut Json = render_options(plan(), app().lens.get());
    let live_samples: i32 = if (traced as i32) != 0 {
        trace_samples()
    } else {
        0
    };
    setstr(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut());
    setstr(o, c"format".as_ptr().cast_mut(), c"png".as_ptr().cast_mut());
    setnum(o, c"quality".as_ptr().cast_mut(), 92.0f64);
    setnum(o, c"dpi".as_ptr().cast_mut(), 300.0f64);
    setbool(o, c"lock".as_ptr().cast_mut(), true);
    setnum(
        o,
        c"w".as_ptr().cast_mut(),
        clamp((app().width.get() as f64) * 2.0f64, 16.0f64, 8192.0f64),
    );
    setnum(
        o,
        c"h".as_ptr().cast_mut(),
        clamp((app().height.get() as f64) * 2.0f64, 16.0f64, 8192.0f64),
    );
    setnum(o, c"inW".as_ptr().cast_mut(), 10.0f64);
    setnum(
        o,
        c"inH".as_ptr().cast_mut(),
        clamp(round(1000.0f64 / aspect) / 100.0f64, 0.5f64, 200.0f64),
    );
    setnum(
        o,
        c"samples".as_ptr().cast_mut(),
        fmax(64.0f64, num(options, c"ptMaxSamples".as_ptr().cast_mut())),
    );
    setnum(
        o,
        c"bounces".as_ptr().cast_mut(),
        num(options, c"ptBounces".as_ptr().cast_mut()),
    );
    setbool(o, c"current".as_ptr().cast_mut(), live_samples > 0);
    drop(options);
    let mut current: [u16; 100] = [0; 100];
    swprintf(
        &raw mut current as *mut u16,
        (((size_of::<[u16; 100]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Use current preview (%d samples)"),
        live_samples,
    );
    let mut fields: [Setting; 12] = [Setting { page: wide_ptr!("Picture"), path: c"format".as_ptr().cast_mut(), label: wide_ptr!("File format"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"png=PNG|jpg=JPEG|webp=WebP".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"quality".as_ptr().cast_mut(), label: wide_ptr!("Quality (%)"), type_: INTEGER, initial: 92.0f64, min: 10.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Image size"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"view=Current view|double=Double view size|view4=Current view 4x|square=Square 2048 x 2048|hd=HD 1920 x 1080|qhd=QHD 2560 x 1440|4k=4K UHD 3840 x 2160|pixels=Custom pixels|inches=Custom inches".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"w".as_ptr().cast_mut(), label: wide_ptr!("Width (pixels)"), type_: INTEGER, initial: 1280.0f64, min: 16.0f64, max: 8192.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"h".as_ptr().cast_mut(), label: wide_ptr!("Height (pixels)"), type_: INTEGER, initial: 720.0f64, min: 16.0f64, max: 8192.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"inW".as_ptr().cast_mut(), label: wide_ptr!("Width (inches)"), type_: REAL_VALUE, initial: 10.0f64, min: 0.5f64, max: 200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"inH".as_ptr().cast_mut(), label: wide_ptr!("Height (inches)"), type_: REAL_VALUE, initial: 7.0f64, min: 0.5f64, max: 200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"dpi".as_ptr().cast_mut(), label: wide_ptr!("Resolution (DPI)"), type_: INTEGER, initial: 300.0f64, min: 36.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"lock".as_ptr().cast_mut(), label: wide_ptr!("Lock aspect ratio"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"current".as_ptr().cast_mut(), label:   &raw mut current  as *mut u16 , type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"samples".as_ptr().cast_mut(), label: wide_ptr!("Ray tracing samples"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"bounces".as_ptr().cast_mut(), label: wide_ptr!("Light bounces"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 20.0f64, ..Default::default() }];
    let mut form: PictureForm = PictureForm {
        aspect: aspect,
        previous: [
            num(o, c"w".as_ptr().cast_mut()),
            num(o, c"h".as_ptr().cast_mut()),
            num(o, c"inW".as_ptr().cast_mut()),
            num(o, c"inH".as_ptr().cast_mut()),
        ],
        options: o,
        samples: live_samples,
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export Picture"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: (if (traced as i32) != 0 {
            ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)
        } else {
            9
        }),
        context: &raw mut form as *mut c_void,
        on_edit: Some(picture_edit),
        ..Default::default()
    };
    while inspect_settings(&raw mut ui) {
        if picture_size(o, app().width.get(), app().height.get()) {
            return true;
        }
        notice(wide_ptr!(
            "Choose a size from 16 to 8192 pixels per side and up to 16 megapixels."
        ));
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn export_picture(path: *mut u16, o: *mut Json, traced: bool) -> bool {
    if !picture_size(o, app().width.get(), app().height.get()) {
        return false;
    }
    if !traced {
        return capture_picture(
            path,
            num(o, c"width".as_ptr().cast_mut()) as i32,
            num(o, c"height".as_ptr().cast_mut()) as i32,
            o,
        );
    }
    if (is(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut()) as i32) != 0
        && (flag(o, c"current".as_ptr().cast_mut()) as i32) != 0
    {
        return save_live_preview(path, o);
    }
    return render_media(path, R_EXPORT, o, null_mut::<Json>());
}

unsafe fn export_dialog() {
    if app().view.get() == PLAN_VIEW {
        show_view(ORBIT_VIEW);
    }
    if app().view.get() == PLAN_VIEW {
        return;
    }
    let settings0: *mut Json = render_options(plan(), app().lens.get());
    let o: *mut Json = node(OBJECT);
    let traced: bool = render_mode(settings0) == R_PBR
        && !orthographic_view()
        && !study_running()
        && !walk_playing()
        && !app().mep_xray.get()
        && !recording_active();
    drop(settings0);
    if picture_options(o, traced) {
        let title = PlanRef::from_raw(app().lens.get()).text(c"name");
        let title = if title.is_empty() { c"3D View" } else { title };
        let request = PictureRequest::new(
            &DrawingPath::current(&app()),
            PlanRef::from_raw(o),
            Some(title),
            c"",
        );
        if let Some(path) = request.and_then(|request| request.choose()) {
            if !export_picture(path.as_ptr(), o, traced) {
                notice(wide_ptr!(
                    "Could not save the picture. Check the file location and image size."
                ));
            }
        }
    }
    drop(o);
}

#[no_mangle]
pub unsafe extern "C" fn render_checks(menu: *mut c_void) {
    let o: *mut Json = render_options(plan(), app().lens.get());
    let mode: i32 = render_mode(o);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 9]>() / size_of::<i32>()) as i32)) {
            {
                let cmd: i32 = COMMANDS[i as usize];
                CheckMenuItem(menu, cmd as u32, (if mode == cmd { 8 } else { 0 }) as u32);
                SendMessageW(
                    app().render_bar.get(),
                    (1024 + 2) as u32,
                    cmd as u64,
                    ((mode == cmd) as i32) as i64,
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[RenderSettingsRecord653; 8]>() / size_of::<RenderSettingsRecord653>())
                as i32))
        {
            {
                let cmd: i32 = TOGGLES[i as usize].cmd;
                let on: bool = flag(o, TOGGLES[i as usize].field);
                CheckMenuItem(
                    menu,
                    cmd as u32,
                    (if (on as i32) != 0 { 8 } else { 0 }) as u32,
                );
                SendMessageW(
                    app().render_bar.get(),
                    (1024 + 2) as u32,
                    cmd as u64,
                    on as i64,
                );
            }
            i += 1;
        }
    }
    let mut drags: [i32; 3] = [SUN_MOVE, MOON_MOVE, R_ROTATE];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 3]>() / size_of::<i32>()) as i32)) {
            CheckMenuItem(
                menu,
                drags[i as usize] as u32,
                (if app().view.get() > PLAN_VIEW && app().mouse_nav.get() == drags[i as usize] {
                    8
                } else {
                    0
                }) as u32,
            );
            i += 1;
        }
    }
    let can_trace: bool = !orthographic_view();
    CheckMenuItem(
        menu,
        R_TRACE as u32,
        (if mode == R_PBR { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        menu,
        R_DEPTH as u32,
        (if (flag(o, c"depthCue".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    EnableMenuItem(
        menu,
        R_TRACE as u32,
        (0 | (if (can_trace as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        menu,
        R_PBR as u32,
        (0 | (if (can_trace as i32) != 0 { 0 } else { 1 })) as u32,
    );
    SendMessageW(
        app().render_bar.get(),
        (1024 + 1) as u32,
        R_PBR as u64,
        can_trace as i64,
    );
    EnableMenuItem(
        menu,
        R_DENOISE as u32,
        (0 | (if mode == R_PBR { 0 } else { 1 })) as u32,
    );
    CheckMenuItem(
        menu,
        R_SLICE as u32,
        (if (flag(o, c"sliceX".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"sliceY".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"sliceZ".as_ptr().cast_mut()) as i32) != 0
        {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        menu,
        R_BAR as u32,
        (if (flag(app().prefs.get(), c"renderingBar".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        menu,
        SUN_STUDY as u32,
        (if (study_running() as i32) != 0 { 8 } else { 0 }) as u32,
    );
    SendMessageW(
        app().render_bar.get(),
        (1024 + 2) as u32,
        SUN_STUDY as u64,
        study_running() as i64,
    );
    CheckMenuItem(
        menu,
        NAV_SHADOW as u32,
        (if (flag(o, c"shadows".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        menu,
        NAV_HIDE as u32,
        (if (flag(o, c"hideFacingWalls".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 2) as u32,
        NAV_HIDE as u64,
        flag(o, c"hideFacingWalls".as_ptr().cast_mut()) as i64,
    );
    drop(o);
}

#[no_mangle]
pub unsafe extern "C" fn render_command(cmd: i32) -> bool {
    if cmd == R_EXPORT {
        export_dialog();
        return true;
    }
    if cmd == R_BAR {
        setbool(
            app().prefs.get(),
            c"renderingBar".as_ptr().cast_mut(),
            !flag(app().prefs.get(), c"renderingBar".as_ptr().cast_mut()),
        );
        preferences_save();
        arrange_windows();
        update_ui();
        return true;
    }
    if cmd == R_ROTATE
        || (!(cmd >= R_PBR && cmd <= R_BAR)
            && cmd != SHADED
            && cmd != CLAY
            && cmd != LINE_MODE
            && cmd != SUN_ON
            && cmd != SUN_NIGHT)
    {
        return false;
    }
    if cmd == R_IMPORT {
        unsafe {
            choose_backdrop();
        }
        return true;
    }
    if app().view.get() == PLAN_VIEW && cmd != SUN_NIGHT {
        show_view(ORBIT_VIEW);
    }
    if cmd == R_SLICE {
        slide_view();
        return true;
    }
    if (cmd == R_PBR || cmd == R_TRACE) && (orthographic_view() as i32) != 0 {
        notice(wide_ptr!("Choose a perspective view for ray tracing."));
        return true;
    }
    if cmd == R_DEPTH || cmd == R_BACKDROP || cmd == R_OPTIONS {
        render_dialog(cmd);
        return true;
    }
    let o: *mut Json = render_options(plan(), app().lens.get());
    let patch: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 9]>() / size_of::<i32>()) as i32)) {
            if COMMANDS[i as usize] == cmd {
                setstr(patch, c"technique".as_ptr().cast_mut(), MODES[i as usize]);
            }
            i += 1;
        }
    }
    if cmd == R_TRACE {
        setstr(
            patch,
            c"technique".as_ptr().cast_mut(),
            if render_mode(o) == R_PBR {
                c"standard".as_ptr().cast_mut()
            } else {
                c"pbr".as_ptr().cast_mut()
            },
        );
    }
    if cmd == R_NEXT || cmd == R_PREV {
        let mut i: i32 = mode_index(text(o, c"technique".as_ptr().cast_mut()));
        loop {
            {
                i = ((i
                    + ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)
                    + (if cmd == R_NEXT { 1 } else { (-1i32) }))
                    % ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32));
            }
            if !((orthographic_view() as i32) != 0 && COMMANDS[i as usize] == R_PBR) {
                break;
            }
        }
        setstr(patch, c"technique".as_ptr().cast_mut(), MODES[i as usize]);
    }
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[RenderSettingsRecord653; 8]>() / size_of::<RenderSettingsRecord653>())
                as i32))
        {
            if cmd == TOGGLES[i as usize].cmd {
                let key: *mut i8 = TOGGLES[i as usize].field;
                setbool(patch, key, !flag(o, key));
                if cmd == R_SKY {
                    setstr(
                        patch,
                        c"backdrop".as_ptr().cast_mut(),
                        if (flag(o, key) as i32) != 0 {
                            c"color".as_ptr().cast_mut()
                        } else {
                            c"sky".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    render_change(patch);
    drop(o);
    drop(patch);
    return true;
}
