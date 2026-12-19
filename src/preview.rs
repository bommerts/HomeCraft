use crate::*;

/// The triangle sink is independent of any visible preview. No view or
/// drawing pointer is required to extend the measured bounds.
#[derive(Default)]
struct ModelExtent {
    ground: Bounds,
    low: f64,
    high: f64,
}

impl ModelExtent {
    fn triangle(&mut self, vertices: [V3; 3]) {
        for q in vertices {
            if !(q.x + q.y + q.z).is_finite() {
                continue;
            }
            if !self.ground.valid {
                self.low = q.y;
                self.high = q.y;
            }
            self.low = fmin(self.low, q.y);
            self.high = fmax(self.high, q.y);
            grow(&mut self.ground, v(q.x, q.z));
        }
    }
}

/// # Safety
/// The synchronous scene builder supplies the private measurement record
/// for one triangle at a time. This callback never dispatches more work.
unsafe extern "C" fn measure_preview(ctx: *mut c_void, a: V3, b: V3, c: V3, _rgb: u32) {
    if let Some(extent) = unsafe { ctx.cast::<ModelExtent>().as_mut() } {
        extent.triangle([a, b, c]);
    }
}

/// # Safety
/// A non-null preview is initialized, writable and owns both roots. There
/// are no outstanding readers. Null the fields before releasing storage.
#[no_mangle]
pub unsafe extern "C" fn preview_dispose(p: *mut SpecPreview) {
    let Some(preview) = (unsafe { p.as_mut() }) else {
        return;
    };
    let plan = std::mem::take(&mut preview.plan);
    let hosts = std::mem::take(&mut preview.hosts);
    unsafe {
        drop(plan);
        if hosts != plan {
            drop(hosts);
        }
    }
}

fn initial_rotation(plan: PlanRef) -> f64 {
    let item = plan.field(c"objects").at(0);
    let wall = plan.field(c"walls").at(0);
    if !item.is_null() {
        item.num(c"rotation")
    } else if !wall.is_null() {
        let direction = wall.direction();
        atan2(direction.y, direction.x)
    } else {
        0.
    }
}

fn reset_view(view: &mut SpecPreview, rotation: f64) {
    view.pan = v(0., 0.);
    view.scale = 1.;
    view.yaw = atan(0.8) - rotation;
    view.pitch = atan2(0.55, hypot(1., 0.8));
}

/// # Safety
/// A non-null preview must be writable and its optional plan readable.
#[no_mangle]
pub unsafe extern "C" fn preview_reset(p: *mut SpecPreview) {
    if let Some(preview) = unsafe { p.as_mut() } {
        let rotation = initial_rotation(unsafe { PlanRef::from_raw(preview.plan) });
        reset_view(preview, rotation);
    }
}

unsafe fn room_section(model: *mut Json, rooms: *mut Faces, index: i32) -> RoomSection {
    let l: *mut Json = at(get(model, c"levels".as_ptr().cast_mut()), app().level.get());
    let above: *mut Json = at(
        get(model, c"levels".as_ptr().cast_mut()),
        app().level.get() + 1,
    );
    let t: *mut Json = (*(*rooms).room.offset(index as isize)).tag;
    let c: *mut Json = get(t, c"ceiling".as_ptr().cast_mut());
    let kind: *mut i8 = room_kind(scene_library(), model, t);
    let type_: *mut i8 = if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
    {
        c"none".as_ptr().cast_mut()
    } else {
        text(c, c"type".as_ptr().cast_mut())
    };
    let mut d: RoomSection = RoomSection {
        valid: true,
        below: app().level.get() > 0,
        above: (above != (null_mut::<c_void>() as *mut Json)),
        base: num(l, c"elevation".as_ptr().cast_mut()),
        floor: room_floor_offset(t),
        floor_finish: number(
            get(t, c"structure".as_ptr().cast_mut()),
            c"floorFinish".as_ptr().cast_mut(),
            0.75f64,
        ),
        ceiling: ceiling_base(rooms, index, num(l, c"height".as_ptr().cast_mut())),
        finish: number(c, c"finish".as_ptr().cast_mut(), 0.5f64),
        depth: FramingStock::joist(PlanRef::from_raw(model), PlanRef::from_raw(l), true).depth(),
        platform: fmax(1.0f64, num(above, c"floorThickness".as_ptr().cast_mut())),
        ..Default::default()
    };
    snprintf(
        &raw mut d.type_ as *mut i8,
        size_of::<[i8; 24]>(),
        c"%s".as_ptr().cast_mut(),
        if (*type_ as i32) != 0 {
            type_
        } else {
            c"flat".as_ptr().cast_mut()
        },
    );
    d.slab = if (d.below as i32) != 0 {
        fmax(
            0.0f64,
            num(l, c"floorThickness".as_ptr().cast_mut()) - d.floor_finish,
        )
    } else {
        4.0f64
    };
    d.upper = num(above, c"elevation".as_ptr().cast_mut()) - d.base;
    d.peak = ceiling_peak(scene_library(), model, app().level.get(), rooms, index);
    if d.peak > 0.0f64 {
        d.ceiling = fmin(d.peak, d.ceiling);
    } else {
        d.peak = d.ceiling;
    }
    d.drop = if strcmp(type_, c"tray".as_ptr().cast_mut()) == 0 {
        number(c, c"trayRise".as_ptr().cast_mut(), 12.0f64)
    } else {
        number(c, c"beamDepth".as_ptr().cast_mut(), 6.0f64)
    };
    return d;
}

unsafe fn include_rooms(ids: *mut Json, p: *mut SpecPreview) {
    let mut rooms: Faces = detect((*p).plan, level_id());
    {
        let mut i: i32 = 0;
        'cycle1: while i < rooms.n {
            {
                let r: *mut Room = rooms.room.offset(i as isize);
                if ((*r).tag.is_null() || get(ids, id((*r).tag)).is_null())
                    && !room_selected(room_at(app().faces.as_ptr(), (*r).label))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if selection_count() == 1 {
                    (*p).room = room_section((*p).plan, &raw mut rooms, i);
                }
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        {
                            let w: *mut Json = (*rooms
                                .edge
                                .offset(((*(*r).edges.offset(j as isize)) / 2) as isize))
                            .wall;
                            setbool(ids, id(w), true);
                            include(&raw mut (*p).flat, *(*r).p.offset(j as isize));
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut rooms);
}

unsafe fn keep_id(ids: *mut Json, key: *mut i8) {
    if (*key as i32) != 0 && get(ids, key).is_null() {
        setbool(ids, key, false);
    }
}

/// A preview owns a detached model, including its list of opening hosts.
/// Ownership reaches the C representation only at an exported boundary.
pub(crate) struct PreviewDrawing {
    pub(crate) model: json::Owned,
    pub(crate) hosts: Option<json::Owned>,
}

impl PreviewDrawing {
    pub(crate) fn new(model: json::Owned, hosts: json::Owned) -> Self {
        Self {
            model,
            hosts: Some(hosts),
        }
    }

    fn native_view(&mut self, view: SpecPreview) -> SpecPreview {
        SpecPreview {
            plan: self.model.as_mut_ptr(),
            hosts: self
                .hosts
                .as_mut()
                .map_or(null_mut(), json::Owned::as_mut_ptr),
            ..view
        }
    }

    /// # Safety
    /// The library and active selection stay readable on the editor thread.
    pub(crate) unsafe fn measure(&mut self, view: &mut SpecPreview) -> bool {
        let mut record = self.native_view(*view);
        let ready = unsafe { measure_model(&mut record) };
        *view = SpecPreview {
            plan: null_mut(),
            hosts: null_mut(),
            ..record
        };
        ready
    }

    /// # Safety
    /// The destination is an exclusive initialized native preview. Its old
    /// roots are detached from these new, independently owned roots.
    pub(crate) unsafe fn publish(self, preview: *mut SpecPreview, view: SpecPreview) {
        if preview.is_null() {
            return;
        }
        unsafe {
            preview_dispose(preview);
            preview.write(SpecPreview {
                plan: self.model.into_raw(),
                hosts: self.hosts.map_or(null_mut(), json::Owned::into_raw),
                ..view
            });
        }
    }
}

/// # Safety
/// On the editor thread the caller transfers detached model and host
/// roots to an exclusive initialized preview, even if measurement fails.
/// Invalid or already-owned inputs are rejected without a transfer.
#[no_mangle]
pub unsafe extern "C" fn preview_scene(
    p: *mut SpecPreview,
    model: *mut Json,
    hosts: *mut Json,
) -> bool {
    if !editor_available() || p.is_null() || model.is_null() || model == hosts {
        return false;
    }
    let prior = unsafe { *p };
    let owned = [plan(), prior.plan, prior.hosts];
    if owned.contains(&model) || (!hosts.is_null() && owned.contains(&hosts)) {
        return false;
    }
    let Some(model) = (unsafe { json::Owned::take_root(model) }) else {
        return false;
    };
    let mut drawing = PreviewDrawing {
        model,
        hosts: unsafe { json::Owned::take_root(hosts) },
    };
    let mut view = SpecPreview::default();
    let ready = unsafe { drawing.measure(&mut view) };
    unsafe { drawing.publish(p, view) };
    ready
}

#[no_mangle]
pub unsafe extern "C" fn preview_model(p: *mut SpecPreview, model: *mut Json) -> bool {
    if model.is_null() || model == plan() {
        return false;
    }
    preview_dispose(p);
    (*p).plan = model;
    (*p).ground = {
        let value = Bounds::default();
        (*p).flat = value;
        value
    };
    (*p).hosts = node(OBJECT);
    (*p).frame = false;
    let ids: *mut Json = node(OBJECT);
    (*p).room = RoomSection::default();
    let mut terrain: bool = false;
    let mut room: bool = false;
    let mut base: bool = false;
    let mut generated: bool = false;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let group: *mut i8 = entity_group(plan(), o);
                if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
                    room = true;
                }
                if strcmp(group, c"foundation".as_ptr().cast_mut()) == 0 {
                    base = true;
                    let f: *mut Json = get(model, c"foundation".as_ptr().cast_mut());
                    generated = (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut())
                        as i32)
                        != 0
                        || (is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32)
                            != 0;
                    let level: *mut i8 = id(if (generated as i32) != 0 {
                        site_floor(model)
                    } else {
                        foundation_level(model)
                    });
                    let mut groups: [*mut Json; 3] = [
                        get(model, c"walls".as_ptr().cast_mut()),
                        get(model, c"roomTags".as_ptr().cast_mut()),
                        get(model, c"slabs".as_ptr().cast_mut()),
                    ];
                    {
                        let mut g: i32 = 0;
                        while (g < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32))
                        {
                            {
                                let mut j: i32 = 0;
                                while (j < count(groups[g as usize])) {
                                    {
                                        let part: *mut Json = at(groups[g as usize], j);
                                        if (is(part, c"levelId".as_ptr().cast_mut(), level) as i32)
                                            != 0
                                            && (g != 2
                                                || (flag(part, c"hole".as_ptr().cast_mut()) as i32)
                                                    != 0)
                                        {
                                            setbool(ids, id(part), !generated);
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            g += 1;
                        }
                    }
                }
                if strcmp(group, c"terrain".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"points".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"lines".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"breaks".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"modifiers".as_ptr().cast_mut()) == 0
                {
                    terrain = true;
                }
                if strcmp(group, c"framingMembers".as_ptr().cast_mut()) == 0 {
                    (*p).frame = true;
                }
                if (*id(o)) != 0 {
                    setbool(ids, id(o), true);
                }
                if !get(o, c"curve".as_ptr().cast_mut()).is_null() {
                    let walls: *mut Json = get(model, c"walls".as_ptr().cast_mut());
                    {
                        let mut k: i32 = 0;
                        while k < count(walls) {
                            if is(
                                get(at(walls, k), c"curve".as_ptr().cast_mut()),
                                c"id".as_ptr().cast_mut(),
                                id(get(o, c"curve".as_ptr().cast_mut())),
                            ) {
                                setbool(ids, id(at(walls, k)), true);
                            }
                            k += 1;
                        }
                    }
                }
                if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
                    keep_id(ids, text(o, c"wallId".as_ptr().cast_mut()));
                    if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
                        setbool((*p).hosts, text(o, c"wallId".as_ptr().cast_mut()), true);
                    }
                }
                keep_id(ids, text(o, c"from".as_ptr().cast_mut()));
                keep_id(ids, text(o, c"to".as_ptr().cast_mut()));
                keep_id(ids, text(o, c"planeId".as_ptr().cast_mut()));
                keep_id(ids, text(o, c"dormerId".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    let mut links: [*mut Json; 2] = [
        get(model, c"dormers".as_ptr().cast_mut()),
        get(model, c"skylights".as_ptr().cast_mut()),
    ];
    let mut refresh_roof: bool = false;
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut Json; 2]>() / size_of::<*mut Json>()) as i32)) {
            {
                let mut j: i32 = 0;
                'cycle6: while (j < count(links[k as usize])) {
                    {
                        let child: *mut Json = at(links[k as usize], j);
                        let parent: *mut i8 = text(child, c"planeId".as_ptr().cast_mut());
                        if get(ids, id(child)).is_null() && !flag(ids, parent) {
                            {
                                j += 1;
                                continue 'cycle6;
                            }
                        }
                        keep_id(ids, id(child));
                        keep_id(ids, parent);
                        refresh_roof = true;
                        if k == 0
                            && (*surface_override(model, child, c"walls".as_ptr().cast_mut())) == 0
                            && (is(child, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0
                        {
                            assign_surface(
                                model,
                                child,
                                c"walls".as_ptr().cast_mut(),
                                exterior_finish(scene_library(), plan(), app().faces.as_ptr()),
                            );
                        }
                    }
                    j += 1;
                }
            }
            k += 1;
        }
    }
    if room {
        include_rooms(ids, p);
    }
    {
        let mut i: i32 = count((*p).hosts) - 1;
        while i >= 0 {
            if flag(ids, (*at((*p).hosts, i)).key) {
                remove_at((*p).hosts, i);
            }
            i -= 1;
        }
    }
    isolate_entities(model, ids);
    drop(ids);
    if (refresh_roof as i32) != 0 && !refresh_children(model) {
        return false;
    }
    if !terrain {
        unset(model, c"terrain".as_ptr().cast_mut());
    }
    let foundation: *mut Json = get(model, c"foundation".as_ptr().cast_mut());
    if !base
        && ((is(
            foundation,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                foundation,
                c"type".as_ptr().cast_mut(),
                c"piers".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        setbool(foundation, c"built".as_ptr().cast_mut(), false);
    }
    unset(model, c"objectLayers".as_ptr().cast_mut());
    unset(model, c"activeLayerSet".as_ptr().cast_mut());
    unset(model, c"renderViews".as_ptr().cast_mut());
    unset(model, c"rendering".as_ptr().cast_mut());
    let show: *mut Json = put(model, c"layers3d".as_ptr().cast_mut(), node(OBJECT));
    if generated {
        setbool(show, c"walls".as_ptr().cast_mut(), false);
        setbool(show, c"floors".as_ptr().cast_mut(), false);
        setbool(show, c"ceilings".as_ptr().cast_mut(), false);
    }
    setbool(show, c"plumbing".as_ptr().cast_mut(), true);
    setbool(show, c"hvac".as_ptr().cast_mut(), true);
    setbool(show, c"framing".as_ptr().cast_mut(), (*p).frame);
    return measure_model(&mut *p);
}

/// # Safety
/// The record refers to a private live model and optional host map. The
/// editor's catalog, graph and selection are available for fallback bounds.
unsafe fn measure_model(view: &mut SpecPreview) -> bool {
    let mut extent = ModelExtent::default();
    let library = scene_library();
    let mut scene = Scene {
        lib: library,
        plan: view.plan,
        triangle: Triangle::new(measure_preview),
        glass: Triangle::new(measure_preview),
        user: (&raw mut extent).cast(),
        framing: view.frame,
        opening_hosts: view.hosts,
        ..Scene::default()
    };
    // SAFETY: scene_build runs both sinks synchronously and the record
    // and its target stay at fixed addresses for the whole call.
    unsafe { scene_build(&mut scene) };
    view.ground = extent.ground;
    view.low = extent.low;
    view.high = extent.high;
    if view.ground.valid {
        grow(&mut view.flat, view.ground.lo);
        grow(&mut view.flat, view.ground.hi);
    }
    let drawing = unsafe { PlanRef::from_raw(view.plan) };
    if !view.flat.valid {
        let floor = unsafe { PlanRef::from_raw(plan()) }
            .field(c"levels")
            .at(app().level.get());
        view.flat = drawing_extent(
            unsafe { PlanRef::from_raw(library.data) },
            drawing,
            Some(floor.id()),
        );
    }
    if !view.flat.valid {
        view.flat = unsafe { selection_bounds() };
    }
    if view.scale <= 0. {
        reset_view(view, initial_rotation(drawing));
    }
    view.flat.valid
}

unsafe fn paint_plan(p: *mut SpecPreview, dc: *mut c_void, r: tagRECT) {
    app().view.set(PLAN_VIEW);
    app().ghost.set({
        let value = {
            let value = false;
            app().tiled.set(value);
            value
        };
        app().above.set(value);
        value
    });
    app().tool.set(SELECT_TOOL);
    app().thin_lines.set(!(*p).weights);
    app().faces.set(detect(plan(), level_id()));
    let extent: V = sub((*p).flat.hi, (*p).flat.lo);
    app().zoom.set(clamp(
        fmin(
            (app().width.get() as f64) / fmax(4.0f64, extent.x),
            (app().height.get() as f64) / fmax(4.0f64, extent.y),
        ) * 0.75f64
            * (*p).scale,
        0.001f64,
        2000.0f64,
    ));
    app().center.set(sub(
        mul(add((*p).flat.hi, (*p).flat.lo), 0.5f64),
        mul((*p).pan, 1.0f64 / app().zoom.get()),
    ));
    let saved: i32 = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    OffsetViewportOrgEx(dc, r.left, r.top, null_mut::<tagPOINT>());
    render_plan(dc);
    RestoreDC(dc, saved);
    free_faces(app().faces.as_ptr());
}

unsafe fn band(dc: *mut c_void, x0: i32, y0: i32, x1: i32, y1: i32, color0: u32) {
    SetDCBrushColor(dc, color0);
    if y1 > y0 {
        Rectangle(dc, x0, y0, x1, y1);
    }
}

unsafe fn section_dim(
    dc: *mut c_void,
    x: i32,
    y0: i32,
    y1: i32,
    rough: bool,
    value: f64,
    p: *mut Json,
) {
    if y1 - y0 < 12 {
        return;
    }
    MoveToEx(dc, x, y0, null_mut::<tagPOINT>());
    LineTo(dc, x, y1);
    let mut a: [tagPOINT; 3] = [
        tagPOINT {
            x: x - 3,
            y: y0 + 6,
        },
        tagPOINT { x: x, y: y0 },
        tagPOINT {
            x: x + 3,
            y: y0 + 6,
        },
    ];
    let mut b: [tagPOINT; 3] = [
        tagPOINT {
            x: x - 3,
            y: y1 - 6,
        },
        tagPOINT { x: x, y: y1 },
        tagPOINT {
            x: x + 3,
            y: y1 - 6,
        },
    ];
    Polyline(dc, &raw mut a as *mut tagPOINT, 3);
    Polyline(dc, &raw mut b as *mut tagPOINT, 3);
    let mut buf: [i8; 64] = [0; 64];
    let mut caption: [u16; 64] = [0; 64];
    plan_length(&raw mut buf as *mut i8, value, p);
    write_wide(&mut caption, fixed_cstr(&buf));
    let mid: i32 = (y0 + y1) / 2;
    let mut title: tagRECT = tagRECT {
        left: if (rough as i32) != 0 {
            (x + 7)
        } else {
            (x - 130)
        },
        top: mid - 18,
        right: if (rough as i32) != 0 {
            (x + 105)
        } else {
            (x - 7)
        },
        bottom: mid,
    };
    let flags: u32 = ((4 | 32) | (if (rough as i32) != 0 { 0 } else { 2 })) as u32;
    DrawTextW(
        dc,
        if (rough as i32) != 0 {
            wide_ptr!("R")
        } else {
            wide_ptr!("F")
        },
        1,
        &raw mut title,
        flags,
    );
    OffsetRect(&raw mut title, 0, 18);
    DrawTextW(
        dc,
        &raw mut caption as *mut u16,
        -1i32,
        &raw mut title,
        flags | 32768u32,
    );
}

unsafe fn paint_room_section(p: *mut SpecPreview, dc: *mut c_void, mut r: tagRECT) -> bool {
    let mut d: RoomSection = (*p).room;
    if !d.valid {
        return false;
    }
    let saved: i32 = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let mut bg: u32 = ui_colors().field;
    let mut ink: u32 = ui_colors().text;
    let mut mark: u32 = ui_colors().accent;
    if bg == ink {
        bg = GetSysColor(5);
        ink = GetSysColor(8);
        mark = GetSysColor(13);
    }
    if (*p).monochrome {
        bg = grayscale(bg);
        ink = grayscale(ink);
        mark = ink;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, GetStockObject(18));
    SetDCBrushColor(dc, bg);
    FillRect(dc, &raw mut r, GetStockObject(18));
    let k: f64 = fmin(
        ((r.right - r.left) as f64) / 356.0f64,
        ((r.bottom - r.top) as f64) / 248.0f64,
    ) * (*p).scale;
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 356, 248, null_mut::<tagSIZE>());
    SetViewportExtEx(
        dc,
        fmax(1.0f64, round(356.0f64 * k)) as i32,
        fmax(1.0f64, round(248.0f64 * k)) as i32,
        null_mut::<tagSIZE>(),
    );
    SetViewportOrgEx(
        dc,
        round((((r.right + r.left) as f64) * 0.5f64 - 178.0f64 * k) + (*p).pan.x) as i32,
        round((((r.bottom + r.top) as f64) * 0.5f64 - 124.0f64 * k) + (*p).pan.y) as i32,
        null_mut::<tagPOINT>(),
    );
    SelectObject(dc, GetStockObject(19));
    SetDCPenColor(dc, ink);
    SetBkMode(dc, 1);
    SetTextColor(dc, ink);
    let mut lf: tagLOGFONTW = tagLOGFONTW::default();
    GetObjectW(
        if !app().font.get().is_null() {
            app().font.get()
        } else {
            GetStockObject(17)
        },
        (size_of::<tagLOGFONTW>() as i32),
        &raw mut lf as *mut c_void,
    );
    lf.lfHeight = -15i32;
    lf.lfWidth = 0;
    let font: *mut c_void = CreateFontIndirectW(&raw mut lf);
    if !font.is_null() {
        SelectObject(dc, font);
    }
    let structure: u32 = blend_color(bg, ink, 0.14f64);
    let finish: u32 = blend_color(bg, mark, 0.64f64);
    let vault: bool = strcmp(&raw mut d.type_ as *mut i8, c"vaulted".as_ptr().cast_mut()) == 0;
    let cathedral: bool = strcmp(
        &raw mut d.type_ as *mut i8,
        c"cathedral".as_ptr().cast_mut(),
    ) == 0;
    let top: f64 = fmax(
        d.peak + d.depth + 4.0f64,
        if (d.above as i32) != 0 {
            (d.upper + 12.0f64)
        } else {
            d.ceiling
        },
    );
    let bottom: f64 =
        d.floor - d.floor_finish - d.slab - ((if (d.below as i32) != 0 { 12 } else { 5 }) as f64);
    let factor: f64 = 214.0f64 / fmax(1.0f64, top - bottom);
    let floor0: i32 = round(231.0f64 - (d.floor - bottom) * factor) as i32;
    let subfloor: i32 = floor0 + (fmax(3.0f64, round(d.floor_finish * factor)) as i32);
    let plate: i32 = round(231.0f64 - (d.ceiling - bottom) * factor) as i32;
    let peak: i32 = round(231.0f64 - (d.peak - bottom) * factor) as i32;
    let ceiling: i32 = plate + (fmax(3.0f64, round(d.finish * factor)) as i32);
    let under: i32 = subfloor + (fmax(3.0f64, round(d.slab * factor)) as i32);
    band(
        dc,
        22,
        subfloor,
        234,
        under,
        if (d.below as i32) != 0 {
            structure
        } else {
            blend_color(bg, ink, 0.34f64)
        },
    );
    band(dc, 34, floor0, 222, subfloor + 1, finish);
    if d.below {
        MoveToEx(dc, 22, under + 6, null_mut::<tagPOINT>());
        LineTo(dc, 234, under + 6);
    }
    band(
        dc,
        22,
        if (vault as i32) != 0 { peak } else { plate },
        34,
        subfloor + 1,
        structure,
    );
    band(dc, 222, plate, 234, subfloor + 1, structure);
    if strcmp(&raw mut d.type_ as *mut i8, c"none".as_ptr().cast_mut()) == 0 {
        let mut message: tagRECT = tagRECT {
            left: 34,
            top: plate,
            right: 222,
            bottom: floor0,
        };
        DrawTextW(
            dc,
            wide_ptr!("No ceiling"),
            -1i32,
            &raw mut message,
            ((4 | 1) | 32) as u32,
        );
    } else if (vault as i32) != 0 || (cathedral as i32) != 0 {
        let mut slope: [tagPOINT; 6] = [
            tagPOINT {
                x: 34,
                y: if (vault as i32) != 0 { peak } else { plate },
            },
            tagPOINT {
                x: 128,
                y: if (cathedral as i32) != 0 {
                    peak
                } else {
                    ((peak + plate) / 2)
                },
            },
            tagPOINT { x: 222, y: plate },
            tagPOINT { x: 222, y: ceiling },
            tagPOINT {
                x: 128,
                y: ((if (cathedral as i32) != 0 {
                    peak
                } else {
                    ((peak + plate) / 2)
                }) + ceiling)
                    - plate,
            },
            tagPOINT {
                x: 34,
                y: ((if (vault as i32) != 0 { peak } else { plate }) + ceiling) - plate,
            },
        ];
        SetDCBrushColor(dc, finish);
        Polygon(
            dc,
            &raw mut slope as *mut tagPOINT,
            ((size_of::<[tagPOINT; 6]>() / size_of::<tagPOINT>()) as i32),
        );
    } else {
        if !d.above {
            band(
                dc,
                22,
                peak - (fmax(3.0f64, round(d.depth * factor)) as i32),
                234,
                peak,
                structure,
            );
        }
        let drop: i32 = clamp(
            round(d.drop * factor),
            4.0f64,
            fmax(4.0f64, (floor0 - ceiling - 6) as f64),
        ) as i32;
        if strcmp(&raw mut d.type_ as *mut i8, c"tray".as_ptr().cast_mut()) == 0 {
            let mid: i32 = (peak + ceiling) - plate;
            let mut tray: [tagPOINT; 6] = [
                tagPOINT {
                    x: 34,
                    y: mid + drop,
                },
                tagPOINT {
                    x: 75,
                    y: mid + drop,
                },
                tagPOINT { x: 75, y: mid },
                tagPOINT { x: 181, y: mid },
                tagPOINT {
                    x: 181,
                    y: mid + drop,
                },
                tagPOINT {
                    x: 222,
                    y: mid + drop,
                },
            ];
            band(dc, 75, peak, 182, mid + 1, finish);
            Polyline(
                dc,
                &raw mut tray as *mut tagPOINT,
                ((size_of::<[tagPOINT; 6]>() / size_of::<tagPOINT>()) as i32),
            );
        } else {
            band(dc, 34, plate, 222, ceiling + 1, finish);
            if strcmp(&raw mut d.type_ as *mut i8, c"coffered".as_ptr().cast_mut()) == 0 {
                {
                    let mut x: i32 = 81;
                    while x < 222 {
                        band(dc, x - 4, ceiling, x + 4, ceiling + drop, finish);
                        x += 47;
                    }
                }
            }
        }
    }
    if d.above {
        let y: i32 = round(231.0f64 - (d.upper - bottom) * factor) as i32;
        band(
            dc,
            38,
            y,
            234,
            y + (fmax(4.0f64, round(d.platform * factor)) as i32),
            structure,
        );
        let mut label: tagRECT = tagRECT {
            left: 38,
            top: y - 20,
            right: 234,
            bottom: y,
        };
        DrawTextW(
            dc,
            wide_ptr!("Floor above"),
            -1i32,
            &raw mut label,
            ((1 | 32) | 4) as u32,
        );
    }
    if !(strcmp(&raw mut d.type_ as *mut i8, c"none".as_ptr().cast_mut()) == 0) {
        SetDCPenColor(dc, mark);
        section_dim(
            dc,
            247,
            plate,
            subfloor,
            true,
            (d.ceiling - d.floor) + d.floor_finish,
            (*p).plan,
        );
        section_dim(
            dc,
            198,
            ceiling,
            floor0,
            false,
            d.ceiling - d.floor - d.finish,
            (*p).plan,
        );
    }
    RestoreDC(dc, saved);
    if !font.is_null() {
        DeleteObject(font);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn preview_paint(p: *mut SpecPreview, dc: *mut c_void, r: tagRECT) -> bool {
    let w: i32 = r.right - r.left;
    let h: i32 = r.bottom - r.top;
    if (*p).plan.is_null() || dc.is_null() || w < 2 || h < 2 {
        return false;
    }
    if (*p).technique == 4 {
        return paint_room_section(p, dc, r);
    }
    if !(*p).flat.valid {
        return false;
    }
    let saved = EditorSnapshot::save();
    select_one(null_mut::<Json>());
    {
        let value = (*p).plan;
        app().doc.update(|mut state| {
            state.plan = value;
            state
        });
    };
    {
        let value = null_mut::<TerrainCache>();
        app().doc.update(|mut state| {
            state.terrain_cache = value;
            state
        });
    };
    {
        let value = null_mut::<Json>();
        app().doc.update(|mut state| {
            state.schedule_cache = value;
            state
        });
    };
    app().printing.set(true);
    app().width.set(w);
    app().height.set(h);
    app().monochrome.set((*p).monochrome);
    app().lens.set(null_mut::<Json>());
    unsafe {
        exchange_render_preview(None);
    }
    app().preview_hosts.set((*p).hosts);
    app().mep_xray.set(false);
    let mut rendered: bool = false;
    if ((*p).ground.valid as i32) != 0 && (*p).technique != 3 {
        app().view.set(if ((*p).frame as i32) != 0 {
            FRAME_VIEW
        } else {
            ORBIT_VIEW
        });
        app().yaw.set((*p).yaw);
        app().pitch.set((*p).pitch);
        app().fov.set(35.0f64);
        app()
            .target
            .set(mul(add((*p).ground.lo, (*p).ground.hi), 0.5f64));
        app().eye.set(((*p).low + (*p).high) * 0.5f64);
        let radius: f64 =
            0.5f64 * hypot(dist((*p).ground.hi, (*p).ground.lo), (*p).high - (*p).low);
        app().distance.set(fmax(
            2.5f64,
            (radius * 3.55f64 * fmax(1.0f64, (h as f64) / (w as f64))) / (*p).scale,
        ));
        let mut opts = json::Owned::empty_object();
        let mut patch = opts.edit();
        patch.set_text(
            c"technique",
            match (*p).technique {
                1 => c"lines",
                2 => c"glass",
                _ => c"standard",
            },
        );
        patch.set_text(c"backgroundColor", c"#ffffff");
        patch.set_flag(c"shadows", false);
        patch.set_flag(c"reflections", false);
        // SAFETY: the snapshot suspended the original preview. Take the
        // live root back after rendering, even when a callback reset it.
        unsafe {
            exchange_render_preview(Some(opts));
        }
        rendered = draw_camera(dc, r, null_mut::<Json>());
        unsafe {
            exchange_render_preview(None);
        }
    }
    if !rendered {
        paint_plan(p, dc, r);
    }
    drop(app().doc.get().schedule_cache);
    std::mem::drop(saved);
    return true;
}
