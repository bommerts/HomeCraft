use crate::*;
static BEAM_DEPTHS: [f64; 5] = [3.5f64, 5.5f64, 7.25f64, 9.25f64, 11.25f64];
#[no_mangle]
pub unsafe extern "C" fn beam_size(o: *mut Json) -> i32 {
    let o = PlanRef::from_raw(o);

    if fabs(o.num(c"width") - o.num(c"plies") * 1.5f64) > 0.059999f64 || o.num(c"plies") < 1.0f64 {
        return 0;
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 5]>() / size_of::<f64>()) as i32)) {
            if (fabs(o.num(c"depth") - BEAM_DEPTHS[i as usize]) < 0.06f64) {
                return 4 + 2 * i;
            }
            i += 1;
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn beam_label(o: *mut Json, custom: bool, name: *mut i8) {
    let n: i32 = beam_size(o);
    let plies: i32 = clamp(round(num(o, c"plies".as_ptr().cast_mut())), 1.0f64, 8.0f64) as i32;
    let mut label: *mut i8 = text(o, c"label".as_ptr().cast_mut());
    {
        let place = &raw mut label;
        *place = (*place).offset(strspn(label, c" \t\r\n".as_ptr().cast_mut()) as isize);
        *place
    };
    if (custom as i32) != 0 && (*label as i32) != 0 {
        snprintf(name, 256usize, c"%s".as_ptr().cast_mut(), label);
        let mut len: usize = strlen(name);
        while len != 0
            && !strchr(
                c" \t\r\n".as_ptr().cast_mut(),
                *name.offset((len - 1usize) as isize) as i32,
            )
            .is_null()
        {
            (*name.offset({
                len -= 1;
                len
            } as isize)) = 0 as i8;
        }
    } else if n != 0 {
        if plies > 1 {
            snprintf(
                name,
                256usize,
                c"%d-2x%d BEAM".as_ptr().cast_mut(),
                plies,
                n,
            );
        } else {
            snprintf(name, 256usize, c"2x%d BEAM".as_ptr().cast_mut(), n);
        }
    } else {
        let mut w: [i8; 64] = [0; 64];
        let mut h: [i8; 64] = [0; 64];
        format_length(
            &raw mut w as *mut i8,
            num(o, c"width".as_ptr().cast_mut()),
            INCHES,
            8,
        );
        format_length(
            &raw mut h as *mut i8,
            num(o, c"depth".as_ptr().cast_mut()),
            INCHES,
            8,
        );
        w[strcspn(&raw mut w as *mut i8, c"\"".as_ptr().cast_mut()) as usize] = 0 as i8;
        h[strcspn(&raw mut h as *mut i8, c"\"".as_ptr().cast_mut()) as usize] = 0 as i8;
        snprintf(
            name,
            256usize,
            c"%sx%s BEAM".as_ptr().cast_mut(),
            &raw mut w as *mut i8,
            &raw mut h as *mut i8,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn beam_top(
    lib: Library,
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    o: *mut Json,
) -> f64 {
    if !get(o, c"top".as_ptr().cast_mut()).is_null()
        && (*get(o, c"top".as_ptr().cast_mut())).kind == NUMBER
    {
        return num(o, c"top".as_ptr().cast_mut());
    }
    return ceiling_at(
        lib,
        p,
        level,
        faces,
        mul(
            add(
                pt(o, c"a".as_ptr().cast_mut()),
                pt(o, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        ),
        null_mut::<f64>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn structure_kind(o: *mut Json) -> i32 {
    let name: *mut i8 = text(o, c"catalogId".as_ptr().cast_mut());
    if strncmp(name, c"col-".as_ptr().cast_mut(), 4usize) == 0 {
        return 1;
    }
    if strncmp(name, c"soffit-".as_ptr().cast_mut(), 7usize) == 0 {
        return 2;
    }
    return 0;
}

unsafe fn fit_size(o: *mut Json, ceiling: f64) {
    let mut height: f64 = num(o, c"height".as_ptr().cast_mut());
    let mut above: f64 = num(o, c"elevation".as_ptr().cast_mut());
    if structure_kind(o) == 1 {
        above = 0.0f64;
        height = fmax(12.0f64, ceiling);
    } else {
        above = fmax(0.0f64, above);
        if ceiling - above >= 1.0f64 {
            height = ceiling - above;
        } else {
            above = fmax(0.0f64, ceiling - height);
        }
    }
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        round(height * 100.0f64) / 100.0f64,
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        round(above * 100.0f64) / 100.0f64,
    );
}

unsafe fn fit_structure(p: *mut Json, level: *mut Json, f: *mut Faces, o: *mut Json) {
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let mut fit: *mut Json = get(props, c"fitted".as_ptr().cast_mut());
    let fresh: bool = flag(props, c"autoFit".as_ptr().cast_mut());
    let kind: i32 = structure_kind(o);
    if kind == 0 {
        return;
    }
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    let above: f64 = num(o, c"elevation".as_ptr().cast_mut());
    if !fresh
        && count(fit) == 2
        && (fabs(height - (*at(fit, 0)).number) > 0.01f64
            || fabs(above - (*at(fit, 1)).number) > 0.01f64)
    {
        unset(props, c"fitted".as_ptr().cast_mut());
        unset(props, c"fitCeiling".as_ptr().cast_mut());
        unset(props, c"autoFit".as_ptr().cast_mut());
        if count(props) == 0 {
            unset(o, c"props".as_ptr().cast_mut());
        }
        return;
    }
    let mut bottom: f64 = 0.0f64;
    let ceiling: f64 = ceiling_at(scene_library(), p, level, f, xy(o), &raw mut bottom);
    fit_size(o, ceiling - bottom);
    unset(props, c"autoFit".as_ptr().cast_mut());
    setbool(props, c"fitCeiling".as_ptr().cast_mut(), true);
    fit = put(props, c"fitted".as_ptr().cast_mut(), node(ARRAY));
    push_number(fit, num(o, c"height".as_ptr().cast_mut()));
    push_number(fit, num(o, c"elevation".as_ptr().cast_mut()));
}

#[no_mangle]
pub unsafe extern "C" fn normalize_structure(p: *mut Json, loading: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let beams: *mut Json = get(p, c"beams".as_ptr().cast_mut());
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = count(beams) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(beams, i);
                if loading {
                    if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                        setstr(o, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
                    }
                    setnum(
                        o,
                        c"width".as_ptr().cast_mut(),
                        clamp(
                            number(o, c"width".as_ptr().cast_mut(), 4.5f64),
                            0.5f64,
                            100000.0f64,
                        ),
                    );
                    setnum(
                        o,
                        c"depth".as_ptr().cast_mut(),
                        clamp(
                            number(o, c"depth".as_ptr().cast_mut(), 9.25f64),
                            0.5f64,
                            100000.0f64,
                        ),
                    );
                    setnum(
                        o,
                        c"plies".as_ptr().cast_mut(),
                        clamp(
                            round(number(o, c"plies".as_ptr().cast_mut(), 3.0f64)),
                            1.0f64,
                            8.0f64,
                        ),
                    );
                    if !is(
                        o,
                        c"material".as_ptr().cast_mut(),
                        c"drywall".as_ptr().cast_mut(),
                    ) {
                        setstr(
                            o,
                            c"material".as_ptr().cast_mut(),
                            c"wood".as_ptr().cast_mut(),
                        );
                    }
                    if !get(o, c"top".as_ptr().cast_mut()).is_null()
                        && (*get(o, c"top".as_ptr().cast_mut())).kind != NUMBER
                    {
                        unset(o, c"top".as_ptr().cast_mut());
                    }
                    if (*text(o, c"label".as_ptr().cast_mut()).offset(strspn(
                        text(o, c"label".as_ptr().cast_mut()),
                        c" \t\r\n".as_ptr().cast_mut(),
                    )
                        as isize))
                        == 0
                    {
                        unset(o, c"label".as_ptr().cast_mut());
                    }
                }
                if (*id(o)) == 0
                    || find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                    || get(o, c"a".as_ptr().cast_mut()).is_null()
                    || get(o, c"b".as_ptr().cast_mut()).is_null()
                    || length(vec(o)) < 1.0f64
                {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(items) {
            if structure_kind(at(items, i)) != 0 {
                any = true;
                break 'cycle2;
            }
            i += 1;
        }
    }
    if !any {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                let mut f: Faces = Faces::default();
                let mut have: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(items) {
                        {
                            let o: *mut Json = at(items, j);
                            let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                                || structure_kind(o) == 0
                                || (!flag(props, c"autoFit".as_ptr().cast_mut())
                                    && !flag(props, c"fitCeiling".as_ptr().cast_mut()))
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if !have {
                                f = detect(p, id(level));
                                have = true;
                            }
                            fit_structure(p, level, &raw mut f, o);
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
}

unsafe fn prepare_item(
    p: *mut Json,
    level: *mut Json,
    item: *mut Json,
    pos: V,
    angle: f64,
    o: *mut Json,
) -> *mut Json {
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(item));
    setxy(o, pos);
    setnum(o, c"rotation".as_ptr().cast_mut(), angle);
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        num(item, c"width".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(item, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(item, c"height".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        if (is(
            item,
            c"mount".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (num(level, c"height".as_ptr().cast_mut()) - num(item, c"height".as_ptr().cast_mut()))
        } else {
            num(item, c"elevation".as_ptr().cast_mut())
        },
    );
    if !get(item, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(item, c"defaultProps".as_ptr().cast_mut())),
        );
    }
    plant_initial(p, o, get(item, c"plant".as_ptr().cast_mut()));
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn preview_item(
    p: *mut Json,
    level: *mut Json,
    item: *mut Json,
    pos: V,
    angle: f64,
) -> *mut Json {
    if p.is_null() || level.is_null() || item.is_null() {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), id(level));
    return prepare_item(p, level, item, pos, angle, o);
}

#[no_mangle]
pub unsafe extern "C" fn new_item(
    p: *mut Json,
    level: *mut Json,
    item: *mut Json,
    pos: V,
    angle: f64,
) -> *mut Json {
    if p.is_null() || level.is_null() || item.is_null() {
        return null_mut::<Json>();
    }
    return prepare_item(
        p,
        level,
        item,
        pos,
        angle,
        create(p, c"objects".as_ptr().cast_mut(), id(level)),
    );
}

#[no_mangle]
pub unsafe extern "C" fn item_placement(it: *mut Json, pos: V, w: *mut Json, angle: *mut f64) -> V {
    let mut q: V = (if app().view.get() != PLAN_VIEW {
        pos
    } else {
        (if ((app().snap_active.get() as i32) != 0 && dist(pos, app().mouse.get()) < 0.0001f64) {
            app().snapped.get()
        } else {
            snap_position(pos, false, keydown(17), keydown(83), keydown(16))
        })
    });
    (*angle) = app().placement_angle.get();
    if !w.is_null()
        && (option(it, c"snapToWalls".as_ptr().cast_mut(), true) as i32) != 0
        && !keydown(17)
    {
        let mut side: V = perp(unit(vec(w)));
        let c: V = closest(
            pos,
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        );
        if dot(sub(pos, c), side) < 0.0f64 {
            side = mul(side, -1i32 as f64);
        }
        let d: f64 = fabs(cos(*angle)) * num(it, c"depth".as_ptr().cast_mut())
            + fabs(sin(*angle)) * num(it, c"width".as_ptr().cast_mut());
        q = add(
            c,
            mul(
                side,
                (num(w, c"thickness".as_ptr().cast_mut()) + d) * 0.5f64,
            ),
        );
        *angle += atan2(-side.x, side.y);
    }
    return q;
}

#[no_mangle]
pub unsafe extern "C" fn rotate_placement(backwards: bool) -> bool {
    if app().tool.get() != PLACE || app().item.get().is_null() {
        return false;
    }
    app().placement_angle.set(remainder(
        app().placement_angle.get()
            + (((if (backwards as i32) != 0 { (-1i32) } else { 1 }) as f64) * 3.141592653589793f64)
                / 2.0f64,
        2.0f64 * 3.141592653589793f64,
    ));
    if app().variant.get() == STRUCT_COLUMN || app().variant.get() == STRUCT_SOFFIT {
        app().structure_angles.as_array_of_cells()
            [((app().variant.get() == STRUCT_SOFFIT) as i32) as usize]
            .set(app().placement_angle.get());
    }
    redraw();
    return true;
}

unsafe fn structure_tool(cmd: i32) -> bool {
    let k: i32 = (cmd == STRUCT_SOFFIT) as i32;
    let mut item: *mut Json = app().structure_items.get()[k as usize];
    if item.is_null() {
        item = get(
            get(scene_library().data, c"items".as_ptr().cast_mut()),
            if k != 0 {
                c"soffit-box".as_ptr().cast_mut()
            } else {
                c"col-square-post".as_ptr().cast_mut()
            },
        );
    }
    if item.is_null() {
        return false;
    }
    app().item.set(item);
    start_variant(PLACE, cmd, null_mut::<Json>());
    app()
        .placement_angle
        .set(app().structure_angles.get()[k as usize]);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn beam_settings(o: *mut Json, a: V, b: V) {
    let mut t: BeamPreset = app().beam_preset.get();
    if t.plies == 0 {
        t = BeamPreset {
            width: 4.5f64,
            depth: 9.25f64,
            plies: 3,
            ..Default::default()
        };
    }
    setpt(o, c"a".as_ptr().cast_mut(), a);
    setpt(o, c"b".as_ptr().cast_mut(), b);
    setnum(o, c"plies".as_ptr().cast_mut(), t.plies as f64);
    setnum(o, c"width".as_ptr().cast_mut(), t.width);
    setnum(o, c"depth".as_ptr().cast_mut(), t.depth);
    setstr(
        o,
        c"material".as_ptr().cast_mut(),
        if (t.drywall as i32) != 0 {
            c"drywall".as_ptr().cast_mut()
        } else {
            c"wood".as_ptr().cast_mut()
        },
    );
    if t.fixed {
        setnum(o, c"top".as_ptr().cast_mut(), t.top);
    } else {
        unset(o, c"top".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn beam_stock(t: *mut Json, stock: *mut i8) {
    if (*stock.offset(0isize) as i32) == 50 && (*stock.offset(1isize) as i32) == 120 {
        let idx: i32 = (atoi(stock.offset(2isize)) - 4) / 2;
        if (idx >= 0 && idx < ((size_of::<[f64; 5]>() / size_of::<f64>()) as i32)) {
            setnum(
                t,
                c"width".as_ptr().cast_mut(),
                num(t, c"plies".as_ptr().cast_mut()) * 1.5f64,
            );
            setnum(t, c"depth".as_ptr().cast_mut(), BEAM_DEPTHS[idx as usize]);
        }
    } else {
        if beam_size(t) != 0 && num(t, c"plies".as_ptr().cast_mut()) == 1.0f64 {
            setnum(t, c"width".as_ptr().cast_mut(), 3.5f64);
        }
        setnum(t, c"plies".as_ptr().cast_mut(), 1.0f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn structure_command(cmd: i32) -> bool {
    if cmd == NEW_BEAM_OPTIONS || cmd == RESET_BEAM_OPTIONS {
        if cmd == RESET_BEAM_OPTIONS {
            app().beam_preset.set(BeamPreset::default());
        } else {
            let o: *mut Json = node(OBJECT);
            beam_settings(o, app().mouse.get(), app().mouse.get());
            beam_dialog(o, true);
            drop(o);
        }
        update_ui();
        redraw();
        return true;
    }
    if cmd == STRUCT_COLUMN || cmd == STRUCT_SOFFIT {
        return structure_tool(cmd);
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StructureEdit {
    pub initial: *mut Json,
    pub previous: *mut Json,
    pub bottom: [i8; 64],
    pub name: [i8; 256],
    pub ceiling: [i8; 64],
}
impl Default for StructureEdit {
    fn default() -> Self {
        Self {
            initial: null_mut(),
            previous: null_mut(),
            bottom: [0; 64],
            name: [0; 256],
            ceiling: [0; 64],
        }
    }
}

unsafe fn set_stock_name(o: *mut Json) {
    let size: i32 = beam_size(o);
    let mut shape: [i8; 24] = [0; 24];
    if size != 0 {
        snprintf(
            &raw mut shape as *mut i8,
            size_of::<[i8; 24]>(),
            c"2x%d".as_ptr().cast_mut(),
            size,
        );
    } else {
        strcpy(&raw mut shape as *mut i8, c"solid".as_ptr().cast_mut());
    }
    setstr(o, c"stock".as_ptr().cast_mut(), &raw mut shape as *mut i8);
}

unsafe fn resize_beam(draft: *mut Json, previous: *mut Json) {
    let stock: *mut i8 = text(draft, c"stock".as_ptr().cast_mut());
    let ply_change: bool =
        num(previous, c"plies".as_ptr().cast_mut()) != num(draft, c"plies".as_ptr().cast_mut());
    if !is(previous, c"stock".as_ptr().cast_mut(), stock) {
        if !(strcmp(stock, c"solid".as_ptr().cast_mut()) == 0)
            && beam_size(previous) == 0
            && !ply_change
        {
            setnum(
                draft,
                c"plies".as_ptr().cast_mut(),
                clamp(
                    round(num(draft, c"width".as_ptr().cast_mut()) / 1.5f64),
                    1.0f64,
                    8.0f64,
                ),
            );
        }
        beam_stock(draft, stock);
    } else if ((ply_change as i32) != 0
        && fabs(
            num(previous, c"width".as_ptr().cast_mut())
                - 1.5f64 * num(previous, c"plies".as_ptr().cast_mut()),
        ) < 0.06f64
        && fabs(
            num(previous, c"width".as_ptr().cast_mut()) - num(draft, c"width".as_ptr().cast_mut()),
        ) < 1e-07f64)
    {
        setnum(
            draft,
            c"width".as_ptr().cast_mut(),
            1.5f64 * num(draft, c"plies".as_ptr().cast_mut()),
        );
    }
    set_stock_name(draft);
    setpt(
        draft,
        c"b".as_ptr().cast_mut(),
        add(
            pt(draft, c"a".as_ptr().cast_mut()),
            rotate(
                v(num(draft, c"length".as_ptr().cast_mut()), 0.0f64),
                num(draft, c"angle".as_ptr().cast_mut()),
            ),
        ),
    );
    if flag(draft, c"atCeiling".as_ptr().cast_mut()) {
        let mid: V = mul(
            add(
                pt(draft, c"a".as_ptr().cast_mut()),
                pt(draft, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        setnum(
            draft,
            c"top".as_ptr().cast_mut(),
            ceiling_at(
                scene_library(),
                plan(),
                floor_data(),
                app().faces.as_ptr(),
                mid,
                null_mut::<f64>(),
            ),
        );
    }
}

unsafe extern "C" fn beam_edited(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut StructureEdit = context as *mut StructureEdit;
    let t: *mut Json = inspector_draft((*e).initial, changes);
    resize_beam(t, (*e).previous);
    let mut keys: [*mut i8; 5] = [
        c"stock".as_ptr().cast_mut(),
        c"plies".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"top".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            sync_inspector_field(h, (*e).initial, changes, t, keys[i as usize]);
            i += 1;
        }
    }
    enable_inspector_field(
        h,
        c"top".as_ptr().cast_mut(),
        !flag(t, c"atCeiling".as_ptr().cast_mut()),
    );
    enable_inspector_field(
        h,
        c"finish".as_ptr().cast_mut(),
        !flag(t, c"reset".as_ptr().cast_mut()),
    );
    plan_length(
        &raw mut (*e).bottom as *mut i8,
        num(t, c"top".as_ptr().cast_mut()) - num(t, c"depth".as_ptr().cast_mut()),
        plan(),
    );
    beam_label(t, false, &raw mut (*e).name as *mut i8);
    refresh_inspector_field(h, c"_bottom".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_automatic".as_ptr().cast_mut());
    drop((*e).previous);
    (*e).previous = t;
}

unsafe fn beam_dialog(o: *mut Json, preset: bool) {
    let t: *mut Json = copy(o);
    let materials: *mut Json = (if (preset as i32) != 0 {
        null_mut::<Json>()
    } else {
        finish_choices(
            c"Use standard finish".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        )
    });
    let mut key: [i8; 512] = [0; 512];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s:body".as_ptr().cast_mut(),
        id(o),
    );
    set_stock_name(t);
    setbool(
        t,
        c"atCeiling".as_ptr().cast_mut(),
        get(o, c"top".as_ptr().cast_mut()).is_null(),
    );
    setnum(
        t,
        c"top".as_ptr().cast_mut(),
        beam_top(
            scene_library(),
            plan(),
            floor_data(),
            app().faces.as_ptr(),
            o,
        ),
    );
    setnum(t, c"length".as_ptr().cast_mut(), length(vec(o)));
    setnum(t, c"angle".as_ptr().cast_mut(), atan2(vec(o).y, vec(o).x));
    setstr(
        t,
        c"finish".as_ptr().cast_mut(),
        text(
            get(plan(), c"materials".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        ),
    );
    let mut e: StructureEdit = StructureEdit {
        initial: t,
        previous: copy(t),
        ..Default::default()
    };
    let mut fields: [Setting; 16] = [
        Setting {
            page: wide_ptr!("Beam"),
            path: c"stock".as_ptr().cast_mut(),
            label: wide_ptr!("Stock"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"solid=Solid or custom size|2x4=2x4|2x6=2x6|2x8=2x8|2x10=2x10|2x12=2x12"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"plies".as_ptr().cast_mut(),
            label: wide_ptr!("Number of plies"),
            type_: INTEGER,
            initial: 3.0f64,
            min: 1.0f64,
            max: 8.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 4.5f64,
            min: 0.5f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: 9.25f64,
            min: 0.5f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"atCeiling".as_ptr().cast_mut(),
            label: wide_ptr!("Top at ceiling"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 96.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Construction"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"wood=Exposed wood|drywall=Drywall wrap"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"_bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.bottom as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Beam"),
            path: c"_automatic".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic label"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.name as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Finish and label"),
            path: c"finish".as_ptr().cast_mut(),
            label: wide_ptr!("Surface finish"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Finish and label"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Restore standard finish"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Finish and label"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label (blank for automatic)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"a.x".as_ptr().cast_mut(),
            label: wide_ptr!("Start X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"a.y".as_ptr().cast_mut(),
            label: wide_ptr!("Start Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: 120.0f64,
            min: 1.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (preset as i32) != 0 {
            wide_ptr!("New Beam Settings")
        } else {
            wide_ptr!("Beam Specification")
        },
        target: t,
        fields: &raw mut fields as *mut Setting,
        count: (if (preset as i32) != 0 {
            9
        } else {
            ((size_of::<[Setting; 16]>() / size_of::<Setting>()) as i32)
        }),
        context: &raw mut e as *mut c_void,
        on_edit: Some(beam_edited),
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if (ok as i32) != 0 && (visiting_specs() as i32) != 0 {
        if (flag(t, c"atCeiling".as_ptr().cast_mut()) as i32) != 0
            && (flag(e.previous, c"atCeiling".as_ptr().cast_mut()) as i32) != 0
            && fabs(
                num(t, c"top".as_ptr().cast_mut()) - num(e.previous, c"top".as_ptr().cast_mut()),
            ) > 0.001f64
        {
            setbool(t, c"atCeiling".as_ptr().cast_mut(), false);
        }
        resize_beam(t, e.previous);
    }
    drop(e.previous);
    if ok {
        if preset {
            app().beam_preset.set(BeamPreset {
                width: num(t, c"width".as_ptr().cast_mut()),
                depth: num(t, c"depth".as_ptr().cast_mut()),
                top: num(t, c"top".as_ptr().cast_mut()),
                plies: num(t, c"plies".as_ptr().cast_mut()) as i32,
                drywall: is(
                    t,
                    c"material".as_ptr().cast_mut(),
                    c"drywall".as_ptr().cast_mut(),
                ),
                fixed: !flag(t, c"atCeiling".as_ptr().cast_mut()),
            });
            drop(t);
            release_finish_choices(materials);
            return;
        }
        setpt(
            t,
            c"b".as_ptr().cast_mut(),
            add(
                pt(t, c"a".as_ptr().cast_mut()),
                rotate(
                    v(num(t, c"length".as_ptr().cast_mut()), 0.0f64),
                    num(t, c"angle".as_ptr().cast_mut()),
                ),
            ),
        );
        let mut keys: [*mut i8; 7] = [
            c"a".as_ptr().cast_mut(),
            c"b".as_ptr().cast_mut(),
            c"width".as_ptr().cast_mut(),
            c"depth".as_ptr().cast_mut(),
            c"plies".as_ptr().cast_mut(),
            c"label".as_ptr().cast_mut(),
            c"material".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
                if !get(t, keys[i as usize]).is_null() {
                    put(o, keys[i as usize], copy(get(t, keys[i as usize])));
                }
                i += 1;
            }
        }
        if flag(t, c"atCeiling".as_ptr().cast_mut()) {
            unset(o, c"top".as_ptr().cast_mut());
        } else {
            setnum(
                o,
                c"top".as_ptr().cast_mut(),
                num(t, c"top".as_ptr().cast_mut()),
            );
        }
        if (*trim_field(o, c"label".as_ptr().cast_mut())) == 0 {
            unset(o, c"label".as_ptr().cast_mut());
        }
        if (flag(t, c"reset".as_ptr().cast_mut()) as i32) != 0
            || (*text(t, c"finish".as_ptr().cast_mut())) == 0
        {
            unset(
                get(plan(), c"materials".as_ptr().cast_mut()),
                &raw mut key as *mut i8,
            );
        } else {
            setstr(
                ensure(plan(), c"materials".as_ptr().cast_mut(), OBJECT),
                &raw mut key as *mut i8,
                text(t, c"finish".as_ptr().cast_mut()),
            );
        }
        changed(true);
    }
    drop(t);
    release_finish_choices(materials);
}

fn manually_sized(old: PlanRef<'_>, now: PlanRef<'_>) -> bool {
    return fabs(old.num(c"height") - now.num(c"height")) > 0.01f64
        || fabs(old.num(c"elevation") - now.num(c"elevation")) > 0.01f64;
}

unsafe extern "C" fn structure_edited(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut StructureEdit = context as *mut StructureEdit;
    let t: *mut Json = inspector_draft((*e).initial, changes);
    let mut bottom: f64 = 0.0f64;
    let mut ceiling: f64 = ceiling_at(
        scene_library(),
        plan(),
        floor_data(),
        app().faces.as_ptr(),
        xy(t),
        &raw mut bottom,
    );
    ceiling -= bottom;
    plan_length(&raw mut (*e).ceiling as *mut i8, ceiling, plan());
    refresh_inspector_field(h, c"_ceiling".as_ptr().cast_mut());
    if flag(t, c"fit".as_ptr().cast_mut()) {
        if (flag((*e).previous, c"fit".as_ptr().cast_mut()) as i32) != 0
            && (manually_sized(PlanRef::from_raw((*e).previous), PlanRef::from_raw(t)) as i32) != 0
        {
            setbool(t, c"fit".as_ptr().cast_mut(), false);
        } else {
            fit_size(t, ceiling);
        }
        let mut keys: [*mut i8; 3] = [
            c"fit".as_ptr().cast_mut(),
            c"height".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                sync_inspector_field(h, (*e).initial, changes, t, keys[i as usize]);
                i += 1;
            }
        }
    }
    drop((*e).previous);
    (*e).previous = t;
}

#[no_mangle]
pub unsafe extern "C" fn structure_spec(o: *mut Json) -> bool {
    if find_id(get(plan(), c"beams".as_ptr().cast_mut()), id(o)) == o {
        beam_dialog(o, false);
        return true;
    }
    let kind: i32 = structure_kind(o);
    if kind == 0 {
        return false;
    }
    let t: *mut Json = copy(o);
    setbool(
        t,
        c"fit".as_ptr().cast_mut(),
        flag(
            get(o, c"props".as_ptr().cast_mut()),
            c"fitCeiling".as_ptr().cast_mut(),
        ),
    );
    let mut e: StructureEdit = StructureEdit {
        initial: t,
        previous: copy(t),
        ..Default::default()
    };
    let mut f: [Setting; 10] = [
        Setting {
            page: wide_ptr!("Size"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"fit".as_ptr().cast_mut(),
            label: if kind == 1 {
                wide_ptr!("Fit floor to ceiling")
            } else {
                wide_ptr!("Place under ceiling")
            },
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size"),
            path: c"_ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling here"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.ceiling as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Label"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if kind == 1 {
            wide_ptr!("Column Specification")
        } else {
            wide_ptr!("Soffit Specification")
        },
        target: t,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 10]>() / size_of::<Setting>()) as i32),
        context: &raw mut e as *mut c_void,
        on_edit: Some(structure_edited),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let mut fit: bool = flag(t, c"fit".as_ptr().cast_mut());
        if (visiting_specs() as i32) != 0
            && (flag(e.previous, c"fit".as_ptr().cast_mut()) as i32) != 0
            && (manually_sized(PlanRef::from_raw(e.previous), PlanRef::from_raw(t)) as i32) != 0
        {
            fit = false;
        }
        unset(t, c"fit".as_ptr().cast_mut());
        let props: *mut Json = ensure(t, c"props".as_ptr().cast_mut(), OBJECT);
        if !fit {
            unset(props, c"fitCeiling".as_ptr().cast_mut());
            unset(props, c"autoFit".as_ptr().cast_mut());
            unset(props, c"fitted".as_ptr().cast_mut());
        } else {
            setbool(props, c"autoFit".as_ptr().cast_mut(), true);
        }
        if count(props) != 0 {
            put(o, c"props".as_ptr().cast_mut(), copy(props));
        } else {
            unset(t, c"props".as_ptr().cast_mut());
            unset(o, c"props".as_ptr().cast_mut());
        }
        merge_fields(o, t);
        changed(true);
    }
    drop(e.previous);
    drop(t);
    return true;
}
