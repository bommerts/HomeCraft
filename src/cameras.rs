use crate::*;
/* Plan coordinates are (x,z) in the model. Elevation is always y. */

pub(crate) fn camera_plan_point(camera: PlanRef<'_>, key: &std::ffi::CStr) -> V {
    let point = camera.field(key);
    v(point.num(c"x"), point.num(c"z"))
}

/// Plan Y is Z in a camera, whose own Y is its height.
pub(crate) fn set_camera_point(
    camera: &mut PlanEdit<'_>,
    name: &std::ffi::CStr,
    q: V,
    height: f64,
) {
    camera.replace_object(name);
    let mut point = camera.field(name);
    point.set_number(c"x", q.x);
    point.set_number(c"y", height);
    point.set_number(c"z", q.y);
}

/// # Safety
/// Borrow the camera and terminated field name for this lookup.
#[no_mangle]
pub unsafe extern "C" fn camera_xz(o: *mut Json, key: *mut i8) -> V {
    if key.is_null() {
        return V::default();
    }
    unsafe { camera_plan_point(PlanRef::from_raw(o), std::ffi::CStr::from_ptr(key)) }
}

/// # Safety
/// The camera must be writable. Copy the name before replacing its field.
#[no_mangle]
pub unsafe extern "C" fn camera_point(o: *mut Json, key: *mut i8, q: V, height: f64) {
    if key.is_null() {
        return;
    }
    let key = unsafe { std::ffi::CStr::from_ptr(key) }.to_owned();
    set_camera_point(&mut unsafe { PlanEdit::from_raw(o) }, &key, q, height);
}

#[no_mangle]
pub unsafe extern "C" fn camera_defaults(p: *mut Json) -> *mut Json {
    return get(settings(p), c"cameraDefaults".as_ptr().cast_mut());
}

pub(crate) fn corner_index(cam: PlanRef<'_>) -> usize {
    clamp(cam.num(c"iso"), 0.0, 3.0) as usize
}

#[no_mangle]
pub unsafe extern "C" fn isometric_corner(cam: *mut Json) -> i32 {
    corner_index(PlanRef::from_raw(cam)) as i32
}

pub(crate) fn camera_name(cam: PlanRef<'_>) -> &'static std::ffi::CStr {
    let ortho = cam.is(c"kind", c"orthographic");
    let view = cam.text(c"view");
    if view == c"wall-elevation" {
        c"Wall Elevation"
    } else if view == c"section" && cam.flag(c"backClipped") {
        c"Back Clipped Cross Section"
    } else if !cam.field(c"section").is_null() || view == c"section" || view == c"elevation" {
        c"Cross Section/Elevation"
    } else if view == c"floor-overview" {
        if ortho {
            c"Orthographic Floor Overview"
        } else {
            c"Perspective Floor Overview"
        }
    } else if view == c"isometric" {
        const CORNERS: [&std::ffi::CStr; 4] = [
            c"Isometric - Front Left",
            c"Isometric - Front Right",
            c"Isometric - Back Right",
            c"Isometric - Back Left",
        ];
        if cam.id().is_empty() {
            CORNERS[corner_index(cam)]
        } else {
            c"Isometric Overview"
        }
    } else if view == c"framing" {
        if ortho {
            c"Orthographic Framing Overview"
        } else {
            c"Perspective Framing Overview"
        }
    } else if view == c"ortho-overview" || ortho {
        c"Orthographic Full Overview"
    } else if view == c"overview" {
        c"Perspective Full Overview"
    } else {
        c"Full Camera"
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_type_name(cam: *mut Json) -> *mut i8 {
    camera_name(PlanRef::from_raw(cam)).as_ptr().cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn camera_all_floors(cam: *mut Json) -> bool {
    let cam = PlanRef::from_raw(cam);

    let all: bool = !cam.is(c"view", c"camera")
        && !cam.is(c"view", c"floor-overview")
        && !cam.is(c"view", c"wall-elevation");
    return cam.option(c"allFloors", all);
}

#[no_mangle]
pub unsafe extern "C" fn camera_on_floor(cam: *mut Json) -> bool {
    return (camera_all_floors(cam) as i32) != 0
        || (*text(cam, c"levelId".as_ptr().cast_mut())) == 0
        || (here(cam) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn camera_look(p: *mut Json, cam: *mut Json) {
    let d: *mut Json = camera_defaults(p);
    let ortho: bool = is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) {
        setbool(
            cam,
            c"shadows".as_ptr().cast_mut(),
            option(d, c"cameraShadows".as_ptr().cast_mut(), true),
        );
    } else if !get(cam, c"section".as_ptr().cast_mut()).is_null() {
        let wall: bool = is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"wall-elevation".as_ptr().cast_mut(),
        );
        setbool(
            cam,
            c"poche".as_ptr().cast_mut(),
            option(
                d,
                if (wall as i32) != 0 {
                    c"wallPoche".as_ptr().cast_mut()
                } else {
                    (if (flag(cam, c"backClipped".as_ptr().cast_mut()) as i32) != 0 {
                        c"backClippedPoche".as_ptr().cast_mut()
                    } else {
                        c"sectionPoche".as_ptr().cast_mut()
                    })
                },
                true,
            ),
        );
        setstr(
            cam,
            c"backdrop".as_ptr().cast_mut(),
            if (is(
                d,
                if (wall as i32) != 0 {
                    c"wallBackdrop".as_ptr().cast_mut()
                } else {
                    c"sectionBackdrop".as_ptr().cast_mut()
                },
                c"custom".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"custom".as_ptr().cast_mut()
            } else {
                c"plan".as_ptr().cast_mut()
            },
        );
        let color: *mut i8 = text(
            d,
            if (wall as i32) != 0 {
                c"wallBackdropColor".as_ptr().cast_mut()
            } else {
                c"sectionBackdropColor".as_ptr().cast_mut()
            },
        );
        setstr(
            cam,
            c"backdropColor".as_ptr().cast_mut(),
            if (*color as i32) != 0 {
                color
            } else {
                c"#ffffff".as_ptr().cast_mut()
            },
        );
    } else {
        if ortho {
            setbool(
                cam,
                c"shadows".as_ptr().cast_mut(),
                option(d, c"orthoShadows".as_ptr().cast_mut(), true),
            );
        }
        if is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) {
            setbool(
                cam,
                c"poche".as_ptr().cast_mut(),
                option(
                    d,
                    if (ortho as i32) != 0 {
                        c"orthoFloorPoche".as_ptr().cast_mut()
                    } else {
                        c"floorPoche".as_ptr().cast_mut()
                    },
                    true,
                ),
            );
            setbool(
                cam,
                c"showLowerFloors".as_ptr().cast_mut(),
                option(
                    d,
                    if (ortho as i32) != 0 {
                        c"orthoFloorLower".as_ptr().cast_mut()
                    } else {
                        c"floorLower".as_ptr().cast_mut()
                    },
                    true,
                ),
            );
        }
    }
}

/// Plan bounds and vertical limits travel together, so a caller cannot
/// accidentally pair the outline of one drawing with another's heights.
#[derive(Clone, Copy)]
pub(crate) struct ModelExtent {
    pub(crate) bounds: Bounds,
    pub(crate) low: f64,
    pub(crate) high: f64,
}

pub(crate) fn model_extent(lib: PlanRef<'_>, drawing: PlanRef<'_>) -> ModelExtent {
    let mut bounds = Bounds::default();
    let mut low = site_grade(drawing) - 30.;
    let mut high = 0.;
    let levels = drawing.field(c"levels");
    for level in levels.children() {
        low = fmin(low, level.num(c"elevation") - level.num(c"floorThickness"));
        high = fmax(high, level.num(c"elevation") + level.num(c"height"));
    }
    for wall in drawing.field(c"walls").children() {
        let level = levels.find_id(wall.text(c"levelId"));
        let d = mul(perp(unit(wall.direction())), wall.num(c"thickness") * 0.5);
        for a in [wall.point(c"a"), wall.point(c"b")] {
            grow(&mut bounds, add(a, d));
            grow(&mut bounds, sub(a, d));
        }
        high = fmax(
            high,
            level.num(c"elevation") + fmax(wall.num(c"height"), wall.num(c"heightB")),
        );
    }
    for roof in drawing.field(c"roofPlanes").children() {
        for q in roof.field(c"outline").children().map(PlanRef::xy) {
            grow(&mut bounds, q);
            high = fmax(high, roof_elevation(roof, q));
        }
    }
    if !bounds.valid {
        bounds = drawing_extent(lib, drawing, None);
    }
    ModelExtent { bounds, low, high }
}

/// # Safety
/// The drawing and scene library are readable. A non-null output points to
/// one writable double. All drawing reads finish before either output.
#[no_mangle]
pub unsafe extern "C" fn model_box(p: *mut Json, lo: *mut f64, hi: *mut f64) -> Bounds {
    let result = unsafe {
        model_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    if !lo.is_null() {
        unsafe {
            lo.write(result.low);
        }
    }
    if !hi.is_null() {
        unsafe {
            hi.write(result.high);
        }
    }
    result.bounds
}

fn section_direction(section: PlanRef<'_>) -> V {
    mul(
        perp(unit(section.direction())),
        if section.num(c"look") == -1. { -1. } else { 1. },
    )
}

fn section_plane(mut camera: PlanEdit<'_>) {
    let section = camera.view().field(c"section");
    let direction = section_direction(section);
    let constant = -dot(section.point(c"a"), direction);
    camera.replace_object(c"clip");
    let mut clip = camera.field(c"clip");
    set_camera_point(&mut clip, c"normal", direction, 0.);
    clip.set_number(c"constant", constant);
}

pub(crate) fn fit_section_view(mut camera: PlanEdit<'_>, extent: ModelExtent, aspect: f64) {
    let section = camera.view().field(c"section");
    if section.is_null() {
        return;
    }
    let clip = section.field(c"clipY");
    let a = section.point(c"a");
    let u = unit(section.direction());
    let d = section_direction(section);
    let wall = camera.view().is(c"view", c"wall-elevation");
    let b = extent.bounds;
    let (mut start, mut end) = (1e10, -1e10);
    if wall || section.flag(c"clipSides") {
        start = 0.;
        end = length(section.direction());
    } else {
        for q in [b.hi, v(b.lo.x, b.hi.y), v(b.hi.x, b.lo.y), b.lo] {
            let t = dot(sub(q, a), u);
            start = fmin(start, t);
            end = fmax(end, t);
        }
    }
    let (lo, hi) = if clip.count() == 2 {
        (clip.at(0).scalar_number(), clip.at(1).scalar_number())
    } else {
        (extent.low, extent.high)
    };
    let h = fmax(24., hi - lo);
    let w = fmax(24., end - start);
    let height = fmax(h, w / fmax(aspect, 0.1)) * if wall { 1.08 } else { 1.12 };
    let y = if clip.count() == 2 {
        (lo + hi) * 0.5
    } else {
        lo - (height - h) * 0.3 + height * 0.5
    };
    let base = add(a, mul(u, (start + end) / 2.));
    set_camera_point(&mut camera, c"position", sub(base, mul(d, 24.)), y);
    set_camera_point(&mut camera, c"target", add(base, mul(d, 100.)), y);
    camera.set_number(c"fov", height);
    camera.set_flag(c"fit", true);
    section_plane(camera);
}

/// # Safety
/// The drawing, camera and current library are readable. The camera can
/// belong to the drawing and must be editable after the size calculation.
#[no_mangle]
pub unsafe extern "C" fn fit_section(p: *mut Json, cam: *mut Json, aspect: f64) {
    if !unsafe { PlanRef::from_raw(cam) }.has(c"section") {
        return;
    }
    let extent = unsafe {
        model_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    fit_section_view(unsafe { PlanEdit::from_raw(cam) }, extent, aspect);
}

/// A manual section keeps its local pan and zoom as the cut line moves.
pub(crate) fn move_section(
    mut camera: PlanEdit<'_>,
    mid: V,
    axis: V,
    width: f64,
    aspect: f64,
    extent: Option<ModelExtent>,
) {
    let mut section = camera.field(c"section");
    let old = mul(
        add(section.view().point(c"a"), section.view().point(c"b")),
        0.5,
    );
    let before = unit(section.view().direction());
    let half = mul(unit(axis), width * 0.5);
    let turn = atan2(cross(before, axis), dot(before, axis));
    section.set_point(c"a", sub(mid, half));
    section.set_point(c"b", add(mid, half));
    camera.unset(c"auto");
    if let Some(size) = extent.filter(|_| camera.view().option(c"fit", true)) {
        fit_section_view(camera, size, aspect);
        return;
    }
    for field in [c"position", c"target"] {
        let p = camera_plan_point(camera.view(), field);
        let y = camera.view().field(field).num(c"y");
        set_camera_point(&mut camera, field, add(mid, rotate(sub(p, old), turn)), y);
    }
    section_plane(camera);
}

/// # Safety
/// The active drawing and scene library are readable, the camera editable
/// once its optional size calculation finishes.
#[no_mangle]
pub unsafe extern "C" fn reshape_section(
    cam: *mut Json,
    mid: V,
    axis: V,
    width: f64,
    aspect: f64,
    preview: bool,
) {
    let extent =
        (!preview && unsafe { PlanRef::from_raw(cam) }.option(c"fit", true)).then(|| unsafe {
            model_extent(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        });
    move_section(
        unsafe { PlanEdit::from_raw(cam) },
        mid,
        axis,
        width,
        aspect,
        extent,
    );
}

fn same_line(a: V, b: V, c: V) -> bool {
    let u: V = unit(sub(b, a));
    let d: V = unit(sub(c, b));
    return dot(u, d) > 0.99995f64;
}

unsafe fn wall_section(
    p: *mut Json,
    level: *mut Json,
    q: V,
    towards: V,
    f: *mut Faces,
    edge: *mut V,
) -> *mut Json {
    let room: i32 = if !f.is_null() { room_at(f, q) } else { (-1i32) };
    if room < 0 {
        return null_mut::<Json>();
    }
    let r: Room = *(*f).room.offset(room as isize);
    let mut best: i32 = -1i32;
    let mut nearest: i32 = -1i32;
    let mut first: f64 = 1000000000000.0f64;
    let mut minimum: f64 = 1000000000000.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < r.n {
            {
                let a: V = *r.p.offset(i as isize);
                let b: V = *r.p.offset(((i + 1) % r.n) as isize);
                let u: V = sub(b, a);
                let den: f64 = cross(towards, u);
                let dist0: f64 = dist(q, closest(q, a, b));
                if dist0 < minimum {
                    minimum = dist0;
                    nearest = i;
                }
                if fabs(den) < 1e-08f64 || length(towards) < 12.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(sub(a, q), u) / den;
                let s: f64 = cross(sub(a, q), towards) / den;
                if t > 1e-07f64 && t < first && s >= (-1e-05f64) && s <= 1.00001f64 {
                    first = t;
                    best = i;
                }
            }
            i += 1;
        }
    }
    if best < 0 {
        best = nearest;
    }
    if best < 0 {
        return null_mut::<Json>();
    }
    let mut i0: i32 = best;
    let mut i1: i32 = (best + 1) % r.n;
    {
        let mut k: i32 = 0;
        while (k < r.n
            && (same_line(
                *r.p.offset((((i0 + r.n) - 1) % r.n) as isize),
                *r.p.offset(i0 as isize),
                *r.p.offset(i1 as isize),
            ) as i32)
                != 0)
        {
            i0 = ((i0 + r.n) - 1) % r.n;
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while (k < r.n
            && (same_line(
                *r.p.offset(i0 as isize),
                *r.p.offset(i1 as isize),
                *r.p.offset(((i1 + 1) % r.n) as isize),
            ) as i32)
                != 0)
        {
            i1 = (i1 + 1) % r.n;
            k += 1;
        }
    }
    let a: V = *r.p.offset(i0 as isize);
    let b: V = *r.p.offset(i1 as isize);
    let u: V = unit(sub(b, a));
    let n: V = perp(u);
    let mid: V = mul(add(a, b), 0.5f64);
    if dist(a, b) < 6.0f64 {
        return null_mut::<Json>();
    }
    if !edge.is_null() {
        (*edge.offset(0isize)) = a;
        (*edge.offset(1isize)) = b;
    }
    let look: i32 = if dot(sub(q, a), n) < 0.0f64 {
        1
    } else {
        (-1i32)
    };
    let depth: f64 = fmax(6.0f64, fabs(dot(sub(q, a), n)));
    let mut thick: f64 = number(
        settings(p),
        c"interiorWallThickness".as_ptr().cast_mut(),
        4.5f64,
    );
    let mut err: f64 = 2.0f64;
    {
        let mut i: i32 = 0;
        while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let w: f64 = num(e.wall, c"thickness".as_ptr().cast_mut());
                let delta: f64 = fabs(dist(closest(mid, e.a, e.b), mid) - w / 2.0f64);
                if delta < err {
                    thick = w;
                    err = delta;
                }
            }
            i += 1;
        }
    }
    let offset: V = mul(n, (-look as f64) * depth);
    let s: *mut Json = node(OBJECT);
    setpt(
        s,
        c"a".as_ptr().cast_mut(),
        sub(add(a, offset), mul(u, 0.25f64)),
    );
    setpt(
        s,
        c"b".as_ptr().cast_mut(),
        add(add(b, offset), mul(u, 0.25f64)),
    );
    setnum(s, c"look".as_ptr().cast_mut(), look as f64);
    setnum(s, c"backClip".as_ptr().cast_mut(), depth + thick + 2.0f64);
    setbool(s, c"clipSides".as_ptr().cast_mut(), true);
    let clip: *mut Json = put(s, c"clipY".as_ptr().cast_mut(), node(ARRAY));
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    push_number(clip, base - 0.5f64);
    push_number(
        clip,
        base + ceiling_base(f, room, num(level, c"height".as_ptr().cast_mut())) + 0.5f64,
    );
    if (*id(r.tag)) != 0 {
        setstr(s, c"roomId".as_ptr().cast_mut(), id(r.tag));
    }
    return s;
}

unsafe fn letter_label(label: *mut i8, mut index: i32) {
    let mut k: i32 = 23;
    (*label.offset(k as isize)) = 0 as i8;
    while index > 0 {
        index -= 1;
        (*label.offset({
            k -= 1;
            k
        } as isize)) = (65 + (index % 26)) as i8;
        index /= 26;
    }
    memmove(
        label as *mut c_void,
        label.offset(k as isize) as *mut c_void,
        (24u32 as usize) - (k as usize),
    );
}

unsafe fn used_camera_value(
    cams: *mut Json,
    exclude: *mut Json,
    key: *mut i8,
    value: *mut i8,
) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(cams) {
            {
                let c: *mut Json = at(cams, i);
                if c != exclude && _stricmp(text(c, key), value) == 0 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn unique_camera(p: *mut Json, cam: *mut Json, base: *mut i8) {
    let section: bool = is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"section".as_ptr().cast_mut(),
    );
    let wall: bool = is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"wall-elevation".as_ptr().cast_mut(),
    );
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let mut name: [i8; 256] = [0; 256];
    let mut label: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    {
        let mut i: i32 = 1;
        'cycle1: while i <= count(cams) + 1 {
            {
                if section {
                    letter_label(&raw mut label as *mut i8, i);
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"Section %s".as_ptr().cast_mut(),
                        &raw mut label as *mut i8,
                    );
                } else {
                    if wall {
                        snprintf(
                            &raw mut label as *mut i8,
                            size_of::<[i8; 24]>(),
                            c"%d".as_ptr().cast_mut(),
                            i,
                        );
                    }
                    format_utf8!(
                        ((&raw mut name) as *mut i8),
                        size_of::<[i8; 256]>(),
                        c"%.220s %d".as_ptr().cast_mut(),
                        base,
                        i
                    );
                }
                if !used_camera_value(
                    cams,
                    cam,
                    c"name".as_ptr().cast_mut(),
                    &raw mut name as *mut i8,
                ) && ((*(&raw mut label as *mut i8)) == 0
                    || !used_camera_value(
                        cams,
                        cam,
                        c"label".as_ptr().cast_mut(),
                        &raw mut label as *mut i8,
                    ))
                {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if (*(&raw mut label as *mut i8)) != 0 {
        setstr(cam, c"label".as_ptr().cast_mut(), &raw mut label as *mut i8);
    }
    setstr(cam, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn name_camera_copy(p: *mut Json, camera: *mut Json) {
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let base: *mut i8 = if (is(
        camera,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"Camera".as_ptr().cast_mut()
    } else {
        (if (is(
            camera,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"Floor Overview".as_ptr().cast_mut()
        } else {
            (if (is(
                camera,
                c"view".as_ptr().cast_mut(),
                c"isometric".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Isometric".as_ptr().cast_mut()
            } else {
                (if (is(
                    camera,
                    c"view".as_ptr().cast_mut(),
                    c"wall-elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Wall Elevation".as_ptr().cast_mut()
                } else {
                    (if (is(
                        camera,
                        c"view".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Elevation".as_ptr().cast_mut()
                    } else {
                        (if (is(
                            camera,
                            c"view".as_ptr().cast_mut(),
                            c"section".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"Section".as_ptr().cast_mut()
                        } else {
                            (if (is(
                                camera,
                                c"view".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"Framing Overview".as_ptr().cast_mut()
                            } else {
                                (if (is(
                                    camera,
                                    c"kind".as_ptr().cast_mut(),
                                    c"orthographic".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    c"Orthographic Overview".as_ptr().cast_mut()
                                } else {
                                    c"Overview".as_ptr().cast_mut()
                                })
                            })
                        })
                    })
                })
            })
        })
    };
    let mut name: [i8; 96] = [0; 96];
    {
        let mut i: i32 = 1;
        'cycle1: while i <= count(cams) + 1 {
            {
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%s %d".as_ptr().cast_mut(),
                    base,
                    i,
                );
                if !used_camera_value(
                    cams,
                    camera,
                    c"name".as_ptr().cast_mut(),
                    &raw mut name as *mut i8,
                ) {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    setstr(
        camera,
        c"name".as_ptr().cast_mut(),
        &raw mut name as *mut i8,
    );
    if !get(camera, c"section".as_ptr().cast_mut()).is_null() {
        setbool(camera, c"fit".as_ptr().cast_mut(), false);
        if (*text(camera, c"label".as_ptr().cast_mut())) != 0 {
            let mut label: [i8; 24] = [0; 24];
            {
                let mut i: i32 = 1;
                'cycle2: while i <= count(cams) + 1 {
                    {
                        letter_label(&raw mut label as *mut i8, i);
                        if !used_camera_value(
                            cams,
                            camera,
                            c"label".as_ptr().cast_mut(),
                            &raw mut label as *mut i8,
                        ) {
                            break 'cycle2;
                        }
                    }
                    i += 1;
                }
            }
            setstr(
                camera,
                c"label".as_ptr().cast_mut(),
                &raw mut label as *mut i8,
            );
        }
    }
}

unsafe fn section_data(a: V, b: V, center: V) -> *mut Json {
    let sec: *mut Json = node(OBJECT);
    setpt(sec, c"a".as_ptr().cast_mut(), a);
    setpt(sec, c"b".as_ptr().cast_mut(), b);
    setnum(
        sec,
        c"look".as_ptr().cast_mut(),
        ((if dot(perp(unit(sub(b, a))), sub(center, a)) < (-1e-06f64) {
            (-1i32)
        } else {
            1
        }) as f64),
    );
    return sec;
}

unsafe fn make_camera(
    p: *mut Json,
    level: *mut Json,
    cmd: i32,
    a: V,
    b: V,
    faces: *mut Faces,
    aspect: f64,
    preview: bool,
    edge: *mut V,
) -> *mut Json {
    if (cmd != CAM_WALL && dist(a, b) < ((if (preview as i32) != 0 { 1 } else { 12 }) as f64)) {
        return null_mut::<Json>();
    }
    let defs: *mut Json = camera_defaults(p);
    if cmd == CAM_PLACE {
        let cam: *mut Json = if (preview as i32) != 0 {
            node(OBJECT)
        } else {
            create(p, c"cameras".as_ptr().cast_mut(), id(level))
        };
        let mut eye: f64 = number(defs, c"eyeHeight".as_ptr().cast_mut(), 60.0f64);
        let pitch: f64 = clamp(
            (number(defs, c"pitch".as_ptr().cast_mut(), 0.0f64) * 3.141592653589793f64) / 180.0f64,
            -1.45f64,
            1.45f64,
        );
        if !preview {
            let surface0: f64 = walk_base_at(p, level, a);
            eye += surface0 - num(level, c"elevation".as_ptr().cast_mut());
        }
        let h: f64 = num(level, c"elevation".as_ptr().cast_mut()) + eye;
        setstr(
            cam,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        );
        setstr(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        );
        camera_point(cam, c"position".as_ptr().cast_mut(), a, h);
        camera_point(
            cam,
            c"target".as_ptr().cast_mut(),
            b,
            h + dist(a, b) * tan(pitch),
        );
        setnum(
            cam,
            c"fov".as_ptr().cast_mut(),
            number(defs, c"fov".as_ptr().cast_mut(), 55.0f64),
        );
        setnum(cam, c"eyeHeight".as_ptr().cast_mut(), eye);
        if preview {
            setbool(cam, c"noLabel".as_ptr().cast_mut(), true);
            return cam;
        }
        camera_look(p, cam);
        unique_camera(p, cam, c"Camera".as_ptr().cast_mut());
        return cam;
    }
    let wall: bool = cmd == CAM_WALL;
    let mut s: *mut Json = null_mut::<Json>();
    if wall {
        s = wall_section(p, level, a, sub(b, a), faces, edge);
        if s.is_null() {
            return null_mut::<Json>();
        }
    } else {
        let box_: Bounds = model_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
        .bounds;
        if cmd == CAM_BACK_CLIP {
            let axis: V = mul(perp(unit(sub(b, a))), -1i32 as f64);
            let mut half: f64 = 120.0f64;
            {
                let mut i: i32 = 0;
                while i < 4 {
                    {
                        let q: V = v(
                            if (i & 1) != 0 { box_.lo.x } else { box_.hi.x },
                            if (i & 2) != 0 { box_.lo.y } else { box_.hi.y },
                        );
                        half = fmax(half, fabs(dot(sub(q, a), axis)) + 24.0f64);
                    }
                    i += 1;
                }
            }
            s = section_data(
                sub(a, mul(axis, round(half))),
                add(a, mul(axis, round(half))),
                b,
            );
            setnum(
                s,
                c"backClip".as_ptr().cast_mut(),
                round(dist(a, b) * 100.0f64) / 100.0f64,
            );
        } else {
            s = section_data(a, b, mul(add(box_.lo, box_.hi), 0.5f64));
            if num(defs, c"sectionBackClip".as_ptr().cast_mut()) > 0.0f64 {
                setnum(
                    s,
                    c"backClip".as_ptr().cast_mut(),
                    num(defs, c"sectionBackClip".as_ptr().cast_mut()),
                );
            }
        }
        if flag(defs, c"sectionClipSides".as_ptr().cast_mut()) {
            setbool(s, c"clipSides".as_ptr().cast_mut(), true);
        }
    }
    let cam: *mut Json = (if (preview as i32) != 0 {
        node(OBJECT)
    } else {
        create(
            p,
            c"cameras".as_ptr().cast_mut(),
            (if (wall as i32) != 0 {
                id(level)
            } else {
                null_mut::<i8>()
            }),
        )
    });
    setstr(
        cam,
        c"view".as_ptr().cast_mut(),
        if (wall as i32) != 0 {
            c"wall-elevation".as_ptr().cast_mut()
        } else {
            c"section".as_ptr().cast_mut()
        },
    );
    setstr(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    put(cam, c"section".as_ptr().cast_mut(), s);
    if cmd == CAM_BACK_CLIP {
        setbool(cam, c"backClipped".as_ptr().cast_mut(), true);
    }
    if preview {
        setbool(cam, c"noLabel".as_ptr().cast_mut(), true);
        return cam;
    }
    camera_look(p, cam);
    unique_camera(p, cam, c"Wall Elevation".as_ptr().cast_mut());
    let extent = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(p),
    );
    fit_section_view(PlanEdit::from_raw(cam), extent, aspect);
    return cam;
}

#[no_mangle]
pub unsafe extern "C" fn new_camera(
    p: *mut Json,
    level: *mut Json,
    cmd: i32,
    a: V,
    b: V,
    faces: *mut Faces,
    aspect: f64,
) -> *mut Json {
    return make_camera(p, level, cmd, a, b, faces, aspect, false, null_mut::<V>());
}

#[no_mangle]
pub unsafe extern "C" fn walk_camera(walk: *mut Json, r: *mut Route, time: f64) -> *mut Json {
    if walk.is_null() || r.is_null() || (*r).controls < 2 || (*r).duration <= 0.0f64 {
        return null_mut::<Json>();
    }
    let mut eye: V3 = V3::default();
    let mut target: V3 = V3::default();
    route_seek(plan(), walk, r, time, 30, &raw mut eye, &raw mut target);
    let frame: *mut Json = node(OBJECT);
    let l: *mut Json = find_id(
        get(plan(), c"levels".as_ptr().cast_mut()),
        text(walk, c"levelId".as_ptr().cast_mut()),
    );
    setstr(
        frame,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    );
    setstr(
        frame,
        c"kind".as_ptr().cast_mut(),
        c"perspective".as_ptr().cast_mut(),
    );
    setstr(frame, c"levelId".as_ptr().cast_mut(), id(l));
    camera_point(
        frame,
        c"position".as_ptr().cast_mut(),
        v(eye.x, eye.z),
        eye.y,
    );
    camera_point(
        frame,
        c"target".as_ptr().cast_mut(),
        v(target.x, target.z),
        target.y,
    );
    setnum(
        frame,
        c"eyeHeight".as_ptr().cast_mut(),
        round((eye.y - num(l, c"elevation".as_ptr().cast_mut())) * 100.0f64) / 100.0f64,
    );
    setnum(
        frame,
        c"fov".as_ptr().cast_mut(),
        number(walk, c"fov".as_ptr().cast_mut(), 55.0f64),
    );
    return frame;
}

#[no_mangle]
pub unsafe extern "C" fn save_walk_camera(frame: *mut Json) -> bool {
    if frame.is_null()
        || !camera_usable(frame)
        || find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(frame, c"levelId".as_ptr().cast_mut()),
        )
        .is_null()
    {
        return false;
    }
    let cam: *mut Json = create(
        plan(),
        c"cameras".as_ptr().cast_mut(),
        text(frame, c"levelId".as_ptr().cast_mut()),
    );
    if cam.is_null() {
        return false;
    }
    merge_fields(cam, frame);
    unique_camera(plan(), cam, c"Camera".as_ptr().cast_mut());
    camera_look(plan(), cam);
    let mut key: [i8; 256] = [0; 256];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s".as_ptr().cast_mut(),
        id(cam),
    );
    changed(true);
    return open_camera(find_id(
        get(plan(), c"cameras".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn camera_preview(cmd: i32, a: V, b: V, edge: *mut V) -> *mut Json {
    return make_camera(
        plan(),
        floor_data(),
        cmd,
        a,
        b,
        app().faces.as_ptr(),
        1.0f64,
        true,
        edge,
    );
}

#[no_mangle]
pub extern "C" fn camera_scale() -> f64 {
    return fmax(1.2f64, 22.0f64 / (18.0f64 * fmax(0.01f64, tool_zoom())));
}

#[no_mangle]
pub unsafe extern "C" fn auto_elevation(p: *mut Json, side: i32, aspect: f64) -> *mut Json {
    const SIDES: [*mut i8; 4] = [
        c"front".as_ptr().cast_mut(),
        c"right".as_ptr().cast_mut(),
        c"back".as_ptr().cast_mut(),
        c"left".as_ptr().cast_mut(),
    ];
    const LABELS: [*mut i8; 4] = [
        c"F".as_ptr().cast_mut(),
        c"R".as_ptr().cast_mut(),
        c"B".as_ptr().cast_mut(),
        c"L".as_ptr().cast_mut(),
    ];
    const NAMES: [*mut i8; 4] = [
        c"Front Elevation".as_ptr().cast_mut(),
        c"Right Elevation".as_ptr().cast_mut(),
        c"Back Elevation".as_ptr().cast_mut(),
        c"Left Elevation".as_ptr().cast_mut(),
    ];
    if side < 0 || side >= 4 || count(get(p, c"walls".as_ptr().cast_mut())) == 0 {
        return null_mut::<Json>();
    }
    let box_: Bounds = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(p),
    )
    .bounds;
    let center: V = mul(add(box_.lo, box_.hi), 0.5f64);
    let u: V = rotate(
        v(1.0f64, 0.0f64),
        ((-side as f64) * 3.141592653589793f64) / 2.0f64,
    );
    let n: V = perp(u);
    let span: V = mul(sub(box_.hi, box_.lo), 0.5f64);
    let mid: V = add(center, mul(n, 120.0f64 + fabs(dot(n, span))));
    let half: V = mul(u, 24.0f64 + fabs(dot(u, span)));
    let mut a: V = sub(mid, half);
    let mut b: V = add(mid, half);
    a = v(round(a.x), round(a.y));
    b = v(round(b.x), round(b.y));
    let list: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let mut cam: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            if (is(
                at(list, i),
                c"auto".as_ptr().cast_mut(),
                SIDES[side as usize],
            ) as i32)
                != 0
                && (is(
                    at(list, i),
                    c"view".as_ptr().cast_mut(),
                    c"elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                cam = at(list, i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    let s: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    if !s.is_null()
        && dist(a, pt(s, c"a".as_ptr().cast_mut())) < 0.01f64
        && dist(b, pt(s, c"b".as_ptr().cast_mut())) < 0.01f64
    {
        return cam;
    }
    if cam.is_null() {
        cam = create(p, c"cameras".as_ptr().cast_mut(), null_mut::<i8>());
        setstr(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
        setstr(
            cam,
            c"view".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        );
        setstr(cam, c"name".as_ptr().cast_mut(), NAMES[side as usize]);
        setstr(cam, c"label".as_ptr().cast_mut(), LABELS[side as usize]);
        setstr(cam, c"auto".as_ptr().cast_mut(), SIDES[side as usize]);
    }
    put(
        cam,
        c"section".as_ptr().cast_mut(),
        section_data(a, b, center),
    );
    if s.is_null() {
        camera_look(p, cam);
    }
    let extent = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(p),
    );
    fit_section_view(PlanEdit::from_raw(cam), extent, aspect);
    return cam;
}

#[no_mangle]
pub unsafe extern "C" fn camera_paste(p: *mut Json, o: *mut Json, src: *mut Json) {
    render_copy_camera(p, o, src);
    unset(o, c"auto".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let from: *mut Json = find_id(levels, text(src, c"levelId".as_ptr().cast_mut()));
    let to: *mut Json = find_id(levels, text(o, c"levelId".as_ptr().cast_mut()));
    let dy: f64 = if !from.is_null() && !to.is_null() {
        (num(to, c"elevation".as_ptr().cast_mut()) - num(from, c"elevation".as_ptr().cast_mut()))
    } else {
        0.0f64
    };
    let a: *mut Json = get(o, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(o, c"target".as_ptr().cast_mut());
    let clip: *mut Json = property(o, c"section.clipY".as_ptr().cast_mut());
    setnum(
        a,
        c"y".as_ptr().cast_mut(),
        num(a, c"y".as_ptr().cast_mut()) + dy,
    );
    setnum(
        b,
        c"y".as_ptr().cast_mut(),
        num(b, c"y".as_ptr().cast_mut()) + dy,
    );
    {
        let mut i: i32 = 0;
        while i < count(clip) {
            update_number(at(clip, i), (*at(clip, i)).number + dy);
            i += 1;
        }
    }
    let notes: *mut Json = get(o, c"notes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(notes) {
            {
                let n: *mut Json = at(notes, i);
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let q: *mut Json = get(
                                n,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            if !q.is_null() {
                                setnum(
                                    q,
                                    c"y".as_ptr().cast_mut(),
                                    num(q, c"y".as_ptr().cast_mut()) + dy,
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut base: [i8; 240] = [0; 240];
    format_utf8!(
        ((&raw mut base) as *mut i8),
        size_of::<[i8; 240]>(),
        c"%.218s".as_ptr().cast_mut(),
        text(src, c"name".as_ptr().cast_mut())
    );
    let space: *mut i8 = strrchr(&raw mut base as *mut i8, 32);
    if !space.is_null()
        && (*space.offset(1isize) as i32) != 0
        && strspn(space.offset(1isize), c"0123456789".as_ptr().cast_mut())
            == strlen(space.offset(1isize))
    {
        (*space) = 0 as i8;
    }
    unique_camera(
        p,
        o,
        if (*(&raw mut base as *mut i8) as i32) != 0 {
            (&raw mut base as *mut i8)
        } else {
            c"Camera".as_ptr().cast_mut()
        },
    );
}

unsafe fn default_id(o: *mut Json, prefix: *mut i8, base: *mut i8, n: i32) {
    let mut tmp: [i8; 64] = [0; 64];
    if (*id(o)) == 0 {
        snprintf(
            &raw mut tmp as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s%d".as_ptr().cast_mut(),
            prefix,
            n,
        );
        setstr(o, c"id".as_ptr().cast_mut(), &raw mut tmp as *mut i8);
    }
    if (*text(o, c"name".as_ptr().cast_mut())) == 0 {
        snprintf(
            &raw mut tmp as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s %d".as_ptr().cast_mut(),
            base,
            n,
        );
        setstr(o, c"name".as_ptr().cast_mut(), &raw mut tmp as *mut i8);
    }
}

unsafe fn camera_number(v0: *mut Json, fallback: f64) -> f64 {
    if v0.is_null() {
        return fallback;
    }
    if (*v0).kind == NUMBER {
        return (*v0).number;
    }
    let s: *mut i8 = str(v0);
    let mut end: *mut i8 = null_mut::<i8>();
    let x: f64 = strtod(s, &raw mut end);
    if (end == s || !(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)) {
        return fallback;
    }
    return if (*end.offset(strspn(end, c" \t\n\r".as_ptr().cast_mut()) as isize) as i32) != 0 {
        fallback
    } else {
        x
    };
}

unsafe fn camera_coords(q: *mut Json, x: f64, y: f64, z: f64) {
    if q.is_null() || (*q).kind != OBJECT {
        return;
    }
    setnum(
        q,
        c"x".as_ptr().cast_mut(),
        camera_number(get(q, c"x".as_ptr().cast_mut()), x),
    );
    setnum(
        q,
        c"y".as_ptr().cast_mut(),
        camera_number(get(q, c"y".as_ptr().cast_mut()), y),
    );
    if (fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
        setnum(
            q,
            c"z".as_ptr().cast_mut(),
            camera_number(get(q, c"z".as_ptr().cast_mut()), z),
        );
    }
}

unsafe fn camera_optional(o: *mut Json, key: *mut i8) {
    let value: *mut Json = get(o, key);
    if value.is_null() || (*value).kind == NUMBER {
        return;
    }
    let v0: f64 = camera_number(value, f32::NAN as f64);
    if (fpclassify(2, 1, -1i32, -2i32, 0, v0 as f64) <= 0) {
        setnum(o, key, v0);
    } else {
        unset(o, key);
    }
}

unsafe fn clean_walk_point(q: *mut Json) {
    camera_coords(q, 0.0f64, 0.0f64, f32::NAN as f64);
    let key: *mut Json = get(q, c"key".as_ptr().cast_mut());
    if key.is_null() {
        return;
    }
    if (*key).kind == OBJECT {
        {
            let mut i: i32 = count(key) - 1;
            while i >= 0 {
                {
                    let field0: *mut Json = at(key, i);
                    let name: *mut i8 = (*field0).key;
                    let positive: bool = strcmp(name, c"pause".as_ptr().cast_mut()) == 0
                        || strcmp(name, c"speed".as_ptr().cast_mut()) == 0;
                    let value: f64 = camera_number(field0, f32::NAN as f64);
                    if (!(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0)
                        || (if (positive as i32) != 0 {
                            ((value <= 0.0f64) as i32)
                        } else {
                            ((!(strcmp(name, c"eyeHeight".as_ptr().cast_mut()) == 0)
                                && !(strcmp(name, c"pitch".as_ptr().cast_mut()) == 0)
                                && !(strcmp(name, c"angle".as_ptr().cast_mut()) == 0))
                                as i32)
                        }) != 0)
                    {
                        remove_at(key, i);
                    } else if (*field0).kind != NUMBER {
                        setnum(key, name, value);
                    }
                }
                i -= 1;
            }
        }
    }
    if (*key).kind != OBJECT || count(key) == 0 {
        unset(q, c"key".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cameras(p: *mut Json, loading: bool) {
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let paths: *mut Json = get(p, c"walkPaths".as_ptr().cast_mut());
    {
        let mut i: i32 = count(cams) - 1;
        'cycle1: while i >= 0 {
            {
                let c: *mut Json = at(cams, i);
                let l: *mut Json = find_id(levels, text(c, c"levelId".as_ptr().cast_mut()));
                if (*c).kind != OBJECT
                    || ((*text(c, c"levelId".as_ptr().cast_mut()) as i32) != 0 && l.is_null())
                {
                    remove_at(cams, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut a: *mut Json = get(c, c"position".as_ptr().cast_mut());
                let mut b: *mut Json = get(c, c"target".as_ptr().cast_mut());
                let s: *mut Json = get(c, c"section".as_ptr().cast_mut());
                let ortho: bool = is(
                    c,
                    c"kind".as_ptr().cast_mut(),
                    c"orthographic".as_ptr().cast_mut(),
                );
                if loading {
                    default_id(
                        c,
                        c"cam".as_ptr().cast_mut(),
                        c"Camera".as_ptr().cast_mut(),
                        i + 1,
                    );
                    if !ortho {
                        setstr(
                            c,
                            c"kind".as_ptr().cast_mut(),
                            c"perspective".as_ptr().cast_mut(),
                        );
                    }
                    if a.is_null() || (*a).kind != OBJECT {
                        camera_point(
                            c,
                            c"position".as_ptr().cast_mut(),
                            v(0.0f64, 0.0f64),
                            60.0f64,
                        );
                        a = get(c, c"position".as_ptr().cast_mut());
                    }
                    camera_coords(a, 0.0f64, 60.0f64, 0.0f64);
                    if b.is_null() || (*b).kind != OBJECT {
                        camera_point(
                            c,
                            c"target".as_ptr().cast_mut(),
                            add(
                                camera_xz(c, c"position".as_ptr().cast_mut()),
                                v(100.0f64, 0.0f64),
                            ),
                            num(a, c"y".as_ptr().cast_mut()),
                        );
                        b = get(c, c"target".as_ptr().cast_mut());
                    }
                    camera_coords(
                        b,
                        num(a, c"x".as_ptr().cast_mut()) + 100.0f64,
                        num(a, c"y".as_ptr().cast_mut()),
                        num(a, c"z".as_ptr().cast_mut()),
                    );
                    camera_optional(c, c"fov".as_ptr().cast_mut());
                    camera_optional(c, c"eyeHeight".as_ptr().cast_mut());
                    camera_optional(c, c"clipWithin".as_ptr().cast_mut());
                    if !s.is_null() && (*s).kind == OBJECT {
                        camera_coords(
                            get(s, c"a".as_ptr().cast_mut()),
                            0.0f64,
                            0.0f64,
                            f32::NAN as f64,
                        );
                        camera_coords(
                            get(s, c"b".as_ptr().cast_mut()),
                            0.0f64,
                            0.0f64,
                            f32::NAN as f64,
                        );
                        camera_optional(s, c"look".as_ptr().cast_mut());
                        camera_optional(s, c"backClip".as_ptr().cast_mut());
                    }
                    if num(c, c"fov".as_ptr().cast_mut()) <= 0.0f64 {
                        setnum(
                            c,
                            c"fov".as_ptr().cast_mut(),
                            (if (ortho as i32) != 0 { 480 } else { 55 }) as f64,
                        );
                    }
                    if (*text(c, c"view".as_ptr().cast_mut())) == 0 {
                        let range: f64 = hypot(
                            dist(
                                camera_xz(c, c"position".as_ptr().cast_mut()),
                                camera_xz(c, c"target".as_ptr().cast_mut()),
                            ),
                            num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut()),
                        );
                        setstr(
                            c,
                            c"view".as_ptr().cast_mut(),
                            (if (ortho as i32) != 0 {
                                (if !s.is_null() {
                                    c"section".as_ptr().cast_mut()
                                } else {
                                    c"ortho-overview".as_ptr().cast_mut()
                                })
                            } else {
                                (if !l.is_null() || range <= 1.01f64 {
                                    c"camera".as_ptr().cast_mut()
                                } else {
                                    c"overview".as_ptr().cast_mut()
                                })
                            }),
                        );
                    }
                }
                if (is(
                    c,
                    c"view".as_ptr().cast_mut(),
                    c"camera".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && !l.is_null()
                    && !get(c, c"eyeHeight".as_ptr().cast_mut()).is_null()
                {
                    let y: f64 = num(l, c"elevation".as_ptr().cast_mut())
                        + num(c, c"eyeHeight".as_ptr().cast_mut());
                    if fabs(num(a, c"y".as_ptr().cast_mut()) - y) > 1e-06f64 {
                        setnum(
                            b,
                            c"y".as_ptr().cast_mut(),
                            (y + num(b, c"y".as_ptr().cast_mut()))
                                - num(a, c"y".as_ptr().cast_mut()),
                        );
                        setnum(a, c"y".as_ptr().cast_mut(), y);
                    }
                }
                if !s.is_null() && (*s).kind == OBJECT && length(vec(s)) > 0.0001f64 {
                    if num(s, c"look".as_ptr().cast_mut()) != (-1i32 as f64) {
                        setnum(s, c"look".as_ptr().cast_mut(), 1.0f64);
                    }
                    let clip: *mut Json = get(s, c"clipY".as_ptr().cast_mut());
                    if !clip.is_null()
                        && (count(clip) != 2
                            || (*at(clip, 0)).kind != NUMBER
                            || (*at(clip, 1)).kind != NUMBER
                            || (*at(clip, 0)).number >= (*at(clip, 1)).number)
                    {
                        unset(s, c"clipY".as_ptr().cast_mut());
                    }
                    section_plane(PlanEdit::from_raw(c));
                } else if !s.is_null() {
                    unset(c, c"section".as_ptr().cast_mut());
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(paths) - 1;
        'cycle2: while i >= 0 {
            {
                let path0: *mut Json = at(paths, i);
                let points: *mut Json = get(path0, c"points".as_ptr().cast_mut());
                if (*path0).kind != OBJECT || points.is_null() || (*points).kind != ARRAY {
                    remove_at(paths, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if loading {
                    default_id(
                        path0,
                        c"wp".as_ptr().cast_mut(),
                        c"Path".as_ptr().cast_mut(),
                        i + 1,
                    );
                    if (*text(path0, c"levelId".as_ptr().cast_mut())) == 0 {
                        setstr(path0, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                    }
                    setnum(
                        path0,
                        c"eyeHeight".as_ptr().cast_mut(),
                        camera_number(get(path0, c"eyeHeight".as_ptr().cast_mut()), 60.0f64),
                    );
                    setnum(
                        path0,
                        c"speed".as_ptr().cast_mut(),
                        fmax(
                            1.0f64,
                            camera_number(get(path0, c"speed".as_ptr().cast_mut()), 36.0f64),
                        ),
                    );
                    camera_optional(path0, c"pitch".as_ptr().cast_mut());
                    camera_optional(path0, c"fov".as_ptr().cast_mut());
                    camera_optional(path0, c"focusHeight".as_ptr().cast_mut());
                    if !get(path0, c"focus".as_ptr().cast_mut()).is_null()
                        && (*get(path0, c"focus".as_ptr().cast_mut())).kind != OBJECT
                    {
                        unset(path0, c"focus".as_ptr().cast_mut());
                    }
                    camera_coords(
                        get(path0, c"focus".as_ptr().cast_mut()),
                        0.0f64,
                        0.0f64,
                        f32::NAN as f64,
                    );
                    {
                        let mut j: i32 = count(points) - 1;
                        'cycle3: while j >= 0 {
                            {
                                let q: *mut Json = at(points, j);
                                if (*q).kind == OBJECT {
                                    clean_walk_point(q);
                                }
                                if (*q).kind != OBJECT
                                    || fabs(num(q, c"x".as_ptr().cast_mut())) >= 10000000.0f64
                                    || fabs(num(q, c"y".as_ptr().cast_mut())) >= 10000000.0f64
                                {
                                    remove_at(points, j);
                                    {
                                        j -= 1;
                                        continue 'cycle3;
                                    }
                                }
                            }
                            j -= 1;
                        }
                    }
                }
                if count(points) < 2
                    || (*points).kind != ARRAY
                    || find_id(levels, text(path0, c"levelId".as_ptr().cast_mut())).is_null()
                {
                    remove_at(paths, i);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn facing_span(e: Stretch, eye: V) -> bool {
    let side: i32 = outside_span(e);
    if side == 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let n: V = mul(perp(unit(sub(e.b, e.a))), side as f64);
    return dot(n, sub(eye, e.a)) > num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn behind_wall(o: *mut Json, w: *mut Json) -> bool {
    let o = PlanRef::from_raw(o);
    let w = PlanRef::from_raw(w);

    if o.num(c"elevation") < 30.0f64 && o.num(c"height") < 80.0f64 {
        return false;
    }
    let d: V = w.direction();
    let v0: V = sub(o.xy(), w.point(c"a"));
    let square: f64 = dot(d, d);
    if square < 1e-06f64 {
        return false;
    }
    let t: f64 = dot(v0, d) / square;
    if t < (-0.05f64) || t > 1.05f64 {
        return false;
    }
    let reach: f64 =
        (w.num(c"thickness") + fmin(o.num(c"width"), o.num(c"depth"))) * 0.5f64 + 2.0f64;
    return length(sub(v0, mul(d, t))) <= reach;
}

pub(crate) fn near_clip(walk: bool, distance: f64, camera: PlanRef<'_>) -> f64 {
    let clip = camera.num(c"clipWithin");
    if clip > 0. {
        clamp(clip, 0.1, 1_000_000.)
    } else if walk {
        2.
    } else {
        fmax(1., distance * 0.08)
    }
}

/// # Safety
/// The camera must be readable or null.
#[no_mangle]
pub unsafe extern "C" fn near_plane(walk: bool, distance: f64, camera: *mut Json) -> f64 {
    near_clip(walk, distance, unsafe { PlanRef::from_raw(camera) })
}

#[no_mangle]
pub unsafe extern "C" fn camera_drag(
    o: *mut Json,
    handle: i32,
    start: V,
    dest: V,
    shift: bool,
    preview: bool,
) -> bool {
    if get(o, c"position".as_ptr().cast_mut()).is_null()
        || get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let mut a: V = camera_xz(o, c"position".as_ptr().cast_mut());
    let mut b: V = camera_xz(o, c"target".as_ptr().cast_mut());
    let mut y0: f64 = num(
        get(o, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let mut y1: f64 = num(
        get(o, c"target".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
    let delta: V = sub(dest, start);
    if !s.is_null() {
        let mut first: V = pt(s, c"a".as_ptr().cast_mut());
        let mut last: V = pt(s, c"b".as_ptr().cast_mut());
        if handle == 1 || handle == 2 {
            if !is(
                o,
                c"view".as_ptr().cast_mut(),
                c"section".as_ptr().cast_mut(),
            ) || dist(
                dest,
                pt(
                    s,
                    if handle == 1 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                ),
            ) < 12.0f64
            {
                return false;
            }
            if handle == 1 {
                first = dest;
            } else {
                last = dest;
            }
        } else if handle == 0 || handle == GRIP_MOVE {
            first = add(first, delta);
            last = add(last, delta);
        } else {
            return false;
        }
        let extent = (!preview && PlanRef::from_raw(o).option(c"fit", true)).then(|| {
            model_extent(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        });
        move_section(
            PlanEdit::from_raw(o),
            mul(add(first, last), 0.5f64),
            sub(last, first),
            dist(first, last),
            if app().height.get() != 0 {
                ((app().width.get() as f64) / (app().height.get() as f64))
            } else {
                1.5f64
            },
            extent,
        );
        return true;
    }
    if handle == GRIP_ROTATE {
        let d: V = sub(dest, a);
        if length(d) < 0.01f64 {
            return false;
        }
        let mut angle: f64 = atan2(d.y, d.x);
        if !shift {
            angle = (floor((angle * 12.0f64) / 3.141592653589793f64 + 0.5f64)
                * 3.141592653589793f64)
                / 12.0f64;
        }
        b = add(a, rotate(v(dist(a, b), 0.0f64), angle));
    } else if handle == 1 || handle == 2 {
        let range: f64 = fmax(1.0f64, dist(a, b));
        if handle == 1 {
            a = dest;
        } else {
            b = dest;
        }
        if dist(a, b) < 12.0f64 {
            return false;
        }
        y1 = y0 + ((y1 - y0) * dist(a, b)) / range;
    } else if handle == 0 || handle == GRIP_MOVE {
        a = add(a, delta);
        b = add(b, delta);
    } else {
        return false;
    }
    if !preview
        && (is(
            o,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && dist(a, camera_xz(o, c"position".as_ptr().cast_mut())) > 1e-05f64
    {
        let l: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        if !l.is_null() {
            let change: f64 = walk_base_at(plan(), l, a)
                - walk_base_at(plan(), l, camera_xz(o, c"position".as_ptr().cast_mut()));
            y0 += change;
            y1 += change;
            setnum(
                o,
                c"eyeHeight".as_ptr().cast_mut(),
                y0 - num(l, c"elevation".as_ptr().cast_mut()),
            );
        }
    }
    camera_point(o, c"position".as_ptr().cast_mut(), a, y0);
    camera_point(o, c"target".as_ptr().cast_mut(), b, y1);
    return true;
}

#[cfg(test)]
mod extent_tests {
    use super::*;

    #[test]
    fn model_height_accounts_for_both_wall_ends_and_the_floor_assembly() {
        let drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"floor","elevation":-36,"floorThickness":16,"height":96}],"walls":[{"a":{"x":-10,"y":12},"b":{"x":30,"y":12},"levelId":"floor","thickness":8,"height":96,"heightB":144}]}"#).unwrap();
        let extent = model_extent(PlanRef::empty(), drawing.view());
        assert_eq!(extent.low, fmin(site_grade(drawing.view()) - 30., -52.));
        assert_eq!(extent.high, 108.);
        assert_eq!(extent.bounds.lo.x, -10.);
        assert_eq!(extent.bounds.lo.y, 8.);
        assert_eq!(extent.bounds.hi.y, 16.);
        assert_eq!(extent.bounds.hi.x, 30.);
    }

    #[test]
    fn fitting_uses_an_independent_extent_even_for_an_embedded_camera() {
        let mut plan=json::Owned::from_bytes(br#"{"cameras":[{"view":"wall-elevation","section":{"a":{"x":0,"y":0},"b":{"x":100,"y":0},"clipY":[12,92]}}],"cadShapes":[{"pts":[{"x":0,"y":0},{"x":400,"y":200}],"kind":"line"}]}"#).unwrap();
        let size = model_extent(PlanRef::empty(), plan.view());
        assert_eq!(size.bounds.hi.x, 400.);
        let mut camera = plan.edit().into_field(c"cameras").into_at(0);
        fit_section_view(camera.reborrow(), size, 2.);
        assert_eq!(camera.view().field(c"target").num(c"y"), 52.);
        assert_eq!(camera.view().field(c"position").num(c"y"), 52.);
        assert_eq!(camera.view().num(c"fov"), 80. * 1.08);
        camera.set_flag(c"fit", false);
        move_section(
            camera.reborrow(),
            v(15., 70.),
            v(0., 1.),
            100.,
            2.,
            Some(size),
        );
        assert_eq!(camera.view().num(c"fov"), 80. * 1.08);
        assert!(dist(camera_plan_point(camera.view(), c"position"), v(39., 70.)) < 1e-9);
        assert!(dist(camera_plan_point(camera.view(), c"target"), v(-85., 70.)) < 1e-9);
        assert_eq!(camera.view().field(c"clip").num(c"constant"), 15.);
    }

    #[test]
    fn bounds_filter_floors_and_respect_the_framing_plan_floor() {
        let p=json::Owned::from_bytes(br#"{"objects":[{"levelId":"one","x":10,"y":3,"width":4,"depth":2},{"levelId":"two","x":30,"y":2,"width":8,"depth":4}],"framingMembers":[{"levelId":"two","planLevelId":"one","role":"beam","g":[-12,20,-4,-12,20,24,0,0]}]}"#).unwrap();
        let floor = |level| drawing_extent(PlanRef::empty(), p.view(), level);
        assert_eq!(floor(Some(c"one")).hi.x, 12.);
        assert_eq!(floor(Some(c"one")).lo.x, -12.);
        assert_eq!(floor(Some(c"two")).lo.x, 26.);
        assert_eq!(floor(None).hi.x, 34.);
        assert!(!floor(Some(c"missing")).valid);
    }
}
