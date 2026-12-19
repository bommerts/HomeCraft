use crate::*;
use std::ffi::{CStr, CString};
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

pub(crate) fn all_camera_floors(cam: PlanRef<'_>) -> bool {
    let all = !matches!(
        cam.text(c"view").to_bytes(),
        b"camera" | b"floor-overview" | b"wall-elevation"
    );
    cam.option(c"allFloors", all)
}

/// # Safety
/// The camera is readable or null.
#[no_mangle]
pub unsafe extern "C" fn camera_all_floors(cam: *mut Json) -> bool {
    all_camera_floors(unsafe { PlanRef::from_raw(cam) })
}

/// # Safety
/// The camera and current drawing are readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn camera_on_floor(cam: *mut Json) -> bool {
    camera_on_level(unsafe { PlanRef::from_raw(cam) }, unsafe {
        PlanRef::from_raw(floor_data())
    })
}

pub(crate) fn camera_on_level(camera: PlanRef<'_>, floor: PlanRef<'_>) -> bool {
    let level = camera.text(c"levelId");
    all_camera_floors(camera) || level.is_empty() || level == floor.id()
}

/// Compute camera overrides before editing a camera that may be one of
/// the drawing's own children.
fn camera_style(defaults: PlanRef<'_>, cam: PlanRef<'_>) -> json::Owned {
    let mut style = json::Owned::empty_object();
    let mut out = style.edit();
    let ortho = cam.is(c"kind", c"orthographic");
    if cam.is(c"view", c"camera") {
        out.set_flag(c"shadows", defaults.option(c"cameraShadows", true));
    } else if cam.has(c"section") {
        let wall = cam.is(c"view", c"wall-elevation");
        let key = if wall {
            c"wallPoche"
        } else if cam.flag(c"backClipped") {
            c"backClippedPoche"
        } else {
            c"sectionPoche"
        };
        out.set_flag(c"poche", defaults.option(key, true));
        let custom = defaults.is(
            if wall {
                c"wallBackdrop"
            } else {
                c"sectionBackdrop"
            },
            c"custom",
        );
        out.set_text(c"backdrop", if custom { c"custom" } else { c"plan" });
        let color = defaults.text(if wall {
            c"wallBackdropColor"
        } else {
            c"sectionBackdropColor"
        });
        out.set_text(
            c"backdropColor",
            if color.is_empty() { c"#ffffff" } else { color },
        );
    } else {
        if ortho {
            out.set_flag(c"shadows", defaults.option(c"orthoShadows", true));
        }
        if cam.is(c"view", c"floor-overview") {
            out.set_flag(
                c"poche",
                defaults.option(
                    if ortho {
                        c"orthoFloorPoche"
                    } else {
                        c"floorPoche"
                    },
                    true,
                ),
            );
            out.set_flag(
                c"showLowerFloors",
                defaults.option(
                    if ortho {
                        c"orthoFloorLower"
                    } else {
                        c"floorLower"
                    },
                    true,
                ),
            );
        }
    }
    style
}

/// # Safety
/// The plan and camera are readable. The camera must be editable after
/// the defaults have been copied. It can be part of the plan.
#[no_mangle]
pub unsafe extern "C" fn camera_look(p: *mut Json, cam: *mut Json) {
    let style = unsafe {
        camera_style(
            PlanRef::from_raw(p).settings().field(c"cameraDefaults"),
            PlanRef::from_raw(cam),
        )
    };
    unsafe { PlanEdit::from_raw(cam) }.merge(style);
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

/// Follow the visible part of the selected room boundary. Indices are
/// always relative to the same ring, including the closing segment.
fn wall_section(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    q: V,
    towards: V,
    faces: FaceView<'_>,
) -> Option<(json::Owned, [V; 2])> {
    let room = faces.room_at(q);
    let tag = drawing
        .field(c"roomTags")
        .resolve_child(faces.room(room)?.tag);
    let points = faces.corners(room);
    let n = points.len();
    if n < 3 {
        return None;
    }
    let mut first = 1e12;
    let mut minimum = 1e12;
    let mut hit = None;
    let mut nearest = None;
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % n];
        let u = sub(b, a);
        let den = cross(towards, u);
        let distance = dist(q, closest(q, a, b));
        if distance < minimum {
            minimum = distance;
            nearest = Some(i);
        }
        if fabs(den) < 1e-8 || length(towards) < 12. {
            continue;
        }
        let t = cross(sub(a, q), u) / den;
        let s = cross(sub(a, q), towards) / den;
        if t > 1e-7 && t < first && (-1e-5..=1.00001).contains(&s) {
            first = t;
            hit = Some(i);
        }
    }
    let mut start = hit.or(nearest)?;
    let mut end = (start + 1) % n;
    for _ in 0..n {
        let previous = (start + n - 1) % n;
        if !same_line(points[previous], points[start], points[end]) {
            break;
        }
        start = previous;
    }
    for _ in 0..n {
        let next = (end + 1) % n;
        if !same_line(points[start], points[end], points[next]) {
            break;
        }
        end = next;
    }
    let (a, b) = (points[start], points[end]);
    if dist(a, b) < 6. {
        return None;
    }
    let axis = unit(sub(b, a));
    let normal = perp(axis);
    let mid = mul(add(a, b), 0.5);
    let side = dot(sub(q, a), normal);
    let look = if side < 0. { 1. } else { -1. };
    let depth = fmax(6., fabs(side));
    let mut thickness = drawing.settings().number(c"interiorWallThickness", 4.5);
    let mut err = 2.;
    let walls = drawing.field(c"walls");
    for edge in faces.edges() {
        let wall = walls.resolve_child(edge.wall);
        if wall.is_null() {
            continue;
        }
        let width = wall.num(c"thickness");
        let delta = fabs(dist(closest(mid, edge.a, edge.b), mid) - width / 2.);
        if delta < err {
            thickness = width;
            err = delta;
        }
    }
    let offset = mul(normal, -look * depth);
    let mut section = json::Owned::empty_object();
    let mut row = section.edit();
    row.set_point(c"a", sub(add(a, offset), mul(axis, 0.25)));
    row.set_point(c"b", add(add(b, offset), mul(axis, 0.25)));
    row.set_number(c"look", look);
    row.set_number(c"backClip", depth + thickness + 2.);
    row.set_flag(c"clipSides", true);
    let base = level.num(c"elevation");
    let height = ceiling_for_room(drawing, faces, room, level.num(c"height"));
    row.set_numbers(c"clipY", &[base - 0.5, base + height + 0.5]);
    if !tag.id().is_empty() {
        row.set_text(c"roomId", tag.id());
    }
    Some((section, [a, b]))
}

fn letter_label(mut index: usize) -> CString {
    let mut name = Vec::new();
    while index > 0 {
        index -= 1;
        name.push(b'A' + (index % 26) as u8);
        index /= 26;
    }
    name.reverse();
    CString::new(name).expect("letters have no nul")
}

fn numbered_name(base: &CStr, i: usize) -> CString {
    let suffix = CString::new(format!(" {i}")).expect("decimal index");
    bounded_label(&[base, &suffix], 255)
}

fn camera_value_used(rows: PlanRef<'_>, cam: PlanRef<'_>, key: &CStr, value: &CStr) -> bool {
    rows.children()
        .any(|other| !other.same_node(cam) && compare_names(other.text(key), value).is_eq())
}

struct CameraLabel {
    name: CString,
    label: Option<CString>,
}

impl CameraLabel {
    fn new(rows: PlanRef<'_>, cam: PlanRef<'_>, base: &CStr) -> Self {
        let section = cam.is(c"view", c"section");
        let wall = cam.is(c"view", c"wall-elevation");
        let base = bounded_label(&[base], 220);
        // A single row can occupy different numbers in the name and
        // label columns. Keep the original search limit, including the
        // new camera even when it is still a detached draft.
        let limit =
            rows.count() as usize + 1 + usize::from(!rows.children().any(|r| r.same_node(cam)));
        for i in 1..=limit {
            let (name, label) = if section {
                let label = letter_label(i);
                (bounded_label(&[c"Section ", &label], 255), Some(label))
            } else {
                let label = wall.then(|| CString::new(i.to_string()).expect("decimal index"));
                (numbered_name(&base, i), label)
            };
            if i == limit
                || (!camera_value_used(rows, cam, c"name", &name)
                    && !label
                        .as_deref()
                        .is_some_and(|value| camera_value_used(rows, cam, c"label", value)))
            {
                return Self { name, label };
            }
        }
        unreachable!("the search always includes the first name")
    }

    fn apply(self, mut cam: PlanEdit<'_>) {
        if let Some(label) = self.label {
            cam.set_text(c"label", &label);
        }
        cam.set_text(c"name", &self.name);
    }

    fn copied(rows: PlanRef<'_>, cam: PlanRef<'_>) -> Self {
        let base = match cam.text(c"view").to_bytes() {
            b"camera" => c"Camera",
            b"floor-overview" => c"Floor Overview",
            b"isometric" => c"Isometric",
            b"wall-elevation" => c"Wall Elevation",
            b"elevation" => c"Elevation",
            b"section" => c"Section",
            b"framing" => c"Framing Overview",
            _ if cam.is(c"kind", c"orthographic") => c"Orthographic Overview",
            _ => c"Overview",
        };
        let candidates = 1..=rows.count() as usize + 1;
        let name = candidates
            .clone()
            .map(|i| numbered_name(base, i))
            .find(|text| !camera_value_used(rows, cam, c"name", text))
            .expect("one more candidate than rows");
        let label = if cam.text(c"label").is_empty() {
            None
        } else {
            candidates
                .map(letter_label)
                .find(|text| !camera_value_used(rows, cam, c"label", text))
        };
        Self { name, label }
    }
}

pub(crate) fn label_camera_copy(rows: PlanRef<'_>, cam: PlanEdit<'_>) {
    CameraLabel::copied(rows, cam.view()).apply_copy(cam);
}

impl CameraLabel {
    fn apply_copy(self, mut cam: PlanEdit<'_>) {
        cam.set_text(c"name", &self.name);
        if cam.view().has(c"section") {
            cam.set_flag(c"fit", false);
        }
        if let Some(label) = self.label {
            cam.set_text(c"label", &label);
        }
    }
}

/// # Safety
/// Both trees are readable until the name is chosen. The camera is
/// then editable, even if it was a child of this same drawing.
#[no_mangle]
pub unsafe extern "C" fn name_camera_copy(p: *mut Json, camera: *mut Json) {
    let copy = unsafe {
        CameraLabel::copied(
            PlanRef::from_raw(p).field(c"cameras"),
            PlanRef::from_raw(camera),
        )
    };
    copy.apply_copy(unsafe { PlanEdit::from_raw(camera) });
}

fn section_data(a: V, b: V, center: V) -> json::Owned {
    let mut section = json::Owned::empty_object();
    let mut row = section.edit();
    row.set_point(c"a", a);
    row.set_point(c"b", b);
    let side = dot(perp(unit(sub(b, a))), sub(center, a));
    row.set_number(c"look", if side < -1e-6 { -1. } else { 1. });
    section
}

pub(crate) struct CameraDraft {
    pub(crate) row: json::Owned,
    pub(crate) edge: Option<[V; 2]>,
}

impl CameraDraft {
    fn store(self, mut drawing: PlanEdit<'_>) -> Option<i32> {
        drawing.default_array(c"cameras");
        let mut list = drawing.field(c"cameras");
        let index = list.view().count();
        list.append_owned(self.row).then_some(index)
    }
}

struct CameraPlacement<'a> {
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: PlanRef<'a>,
    faces: FaceView<'a>,
}

#[derive(Clone, Copy)]
struct CameraSave {
    aspect: f64,
    ground: f64,
}

impl CameraPlacement<'_> {
    fn draft(&self, cmd: i32, a: V, b: V, save: Option<CameraSave>) -> Option<CameraDraft> {
        let preview = save.is_none();
        let wall = cmd == CAM_WALL;
        if !wall && dist(a, b) < if preview { 1. } else { 12. } {
            return None;
        }
        let defs = self.drawing.settings().field(c"cameraDefaults");
        let mut row = json::Owned::empty_object();
        let mut cam = row.edit();
        let wall_view = if wall {
            Some(wall_section(
                self.drawing,
                self.level,
                a,
                sub(b, a),
                self.faces,
            )?)
        } else {
            None
        };
        let mut edge = None;
        let mut extent = None;
        if !preview {
            cam.set_text(c"id", &entity_name(b'c'));
            if cmd == CAM_PLACE || wall {
                cam.set_text(c"levelId", self.level.id());
            }
        }
        if cmd == CAM_PLACE {
            let base = self.level.num(c"elevation");
            let mut eye = defs.number(c"eyeHeight", 60.);
            let pitch = clamp(
                defs.number(c"pitch", 0.) * std::f64::consts::PI / 180.,
                -1.45,
                1.45,
            );
            if let Some(CameraSave { ground, .. }) = save {
                eye += ground - base;
            }
            let height = base + eye;
            cam.set_text(c"view", c"camera");
            cam.set_text(c"kind", c"perspective");
            set_camera_point(&mut cam, c"position", a, height);
            set_camera_point(&mut cam, c"target", b, height + dist(a, b) * tan(pitch));
            cam.set_number(c"fov", defs.number(c"fov", 55.));
            cam.set_number(c"eyeHeight", eye);
        } else {
            let section = if let Some((section, span)) = wall_view {
                edge = Some(span);
                section
            } else {
                let model = model_extent(self.lib, self.drawing);
                extent = Some(model);
                let bounds = model.bounds;
                let mut section = if cmd == CAM_BACK_CLIP {
                    let axis = mul(perp(unit(sub(b, a))), -1.);
                    let mut half = 120.;
                    for q in [
                        bounds.hi,
                        v(bounds.lo.x, bounds.hi.y),
                        v(bounds.hi.x, bounds.lo.y),
                        bounds.lo,
                    ] {
                        half = fmax(half, fabs(dot(sub(q, a), axis)) + 24.);
                    }
                    let delta = mul(axis, round(half));
                    let mut section = section_data(sub(a, delta), add(a, delta), b);
                    section
                        .edit()
                        .set_number(c"backClip", round(dist(a, b) * 100.) / 100.);
                    section
                } else {
                    let mut section = section_data(a, b, mul(add(bounds.lo, bounds.hi), 0.5));
                    let back = defs.num(c"sectionBackClip");
                    if back > 0. {
                        section.edit().set_number(c"backClip", back);
                    }
                    section
                };
                if defs.flag(c"sectionClipSides") {
                    section.edit().set_flag(c"clipSides", true);
                }
                section
            };
            cam.set_text(c"view", if wall { c"wall-elevation" } else { c"section" });
            cam.set_text(c"kind", c"orthographic");
            cam.replace(c"section", section);
            if cmd == CAM_BACK_CLIP {
                cam.set_flag(c"backClipped", true);
            }
        }
        if let Some(CameraSave { aspect, .. }) = save {
            cam.merge(camera_style(defs, cam.view()));
            let base = if cmd == CAM_PLACE {
                c"Camera"
            } else {
                c"Wall Elevation"
            };
            CameraLabel::new(self.drawing.field(c"cameras"), cam.view(), base)
                .apply(cam.reborrow());
            if cmd != CAM_PLACE {
                fit_section_view(
                    cam,
                    extent.unwrap_or_else(|| model_extent(self.lib, self.drawing)),
                    aspect,
                );
            }
        } else {
            cam.set_flag(c"noLabel", true);
        }
        Some(CameraDraft { row, edge })
    }
}

pub(crate) fn preview_camera(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    faces: FaceView<'_>,
    cmd: i32,
    a: V,
    b: V,
) -> Option<CameraDraft> {
    CameraPlacement {
        lib,
        drawing,
        level,
        faces,
    }
    .draft(cmd, a, b, None)
}

/// # Safety
/// Borrow a live drawing and floor on the scene thread. A wall camera
/// additionally requires a valid detection graph, or a null pointer.
/// End these reads before installing the finished camera.
unsafe fn placed_camera(
    p: *mut Json,
    level: *mut Json,
    faces: *const Faces,
    cmd: i32,
    a: V,
    b: V,
    aspect: f64,
) -> Option<CameraDraft> {
    let ground = if cmd == CAM_PLACE && dist(a, b) >= 12. {
        unsafe { walk_base_at(p, level, a) }
    } else {
        0.
    };
    let placement = unsafe {
        CameraPlacement {
            lib: PlanRef::from_raw(scene_library().data),
            drawing: PlanRef::from_raw(p),
            level: PlanRef::from_raw(level),
            faces: FaceView::from_raw(if cmd == CAM_WALL {
                faces
            } else {
                std::ptr::null()
            }),
        }
    };
    placement.draft(cmd, a, b, Some(CameraSave { aspect, ground }))
}

/// # Safety
/// The current scene, drawing, floor and optional wall graph are
/// readable. The drawing can be edited when placement succeeds.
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
    let Some(draft) = (unsafe { placed_camera(p, level, faces, cmd, a, b, aspect) }) else {
        return null_mut();
    };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = draft.store(drawing.reborrow()) else {
        return null_mut();
    };
    drawing.field(c"cameras").at(index).as_mut_ptr()
}

/// # Safety
/// Called on the editor thread while the current library, faces, floor
/// and walking surface are available to read. No edit overlaps the query.
pub(crate) unsafe fn place_editor_camera(
    cmd: i32,
    a: V,
    b: V,
    aspect: f64,
    alternate: bool,
) -> Option<i32> {
    let draft = unsafe {
        placed_camera(
            plan(),
            floor_data(),
            app().faces.as_ptr(),
            cmd,
            a,
            b,
            aspect,
        )
    }?;
    let style = if alternate {
        let key = if cmd == CAM_PLACE {
            c"cameraAlt"
        } else {
            c"elevationAlt"
        };
        let choice = unsafe { PlanRef::from_raw(plan()) }
            .property(c"rendering.techniques")
            .text(key);
        let selected = if choice.is_empty() {
            unsafe { PlanRef::from_raw(scene_library().data) }
                .property(c"render.techniques")
                .text(key)
        } else {
            choice
        };
        Some(selected.to_owned())
    } else {
        None
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let index = draft.store(drawing.reborrow())?;
    if let Some(style) = style {
        let id = drawing.view().field(c"cameras").at(index).id().to_owned();
        drawing
            .ensure_object(c"renderViews")
            .ensure_object(&id)
            .set_text(c"technique", &style);
    }
    Some(index)
}

fn walk_frame(walk: PlanRef<'_>, level: PlanRef<'_>, eye: V3, target: V3) -> json::Owned {
    let mut frame = json::Owned::empty_object();
    let mut cam = frame.edit();
    cam.set_text(c"view", c"camera");
    cam.set_text(c"kind", c"perspective");
    cam.set_text(c"levelId", level.id());
    set_camera_point(&mut cam, c"position", v(eye.x, eye.z), eye.y);
    set_camera_point(&mut cam, c"target", v(target.x, target.z), target.y);
    cam.set_number(
        c"eyeHeight",
        round((eye.y - level.num(c"elevation")) * 100.) / 100.,
    );
    cam.set_number(c"fov", walk.number(c"fov", 55.));
    frame
}

/// # Safety
/// Lend the walk and its evaluated route on the scene thread. The
/// caller owns the returned frame and must release it with drop.
#[no_mangle]
pub unsafe extern "C" fn walk_camera(walk: *mut Json, r: *mut Route, time: f64) -> *mut Json {
    if walk.is_null() || r.is_null() || unsafe { (*r).controls < 2 || (*r).duration <= 0. } {
        return null_mut();
    }
    let (mut eye, mut target) = (V3::default(), V3::default());
    unsafe { route_seek(plan(), walk, r, time, 30, &raw mut eye, &raw mut target) };
    let (walk, drawing) = unsafe { (PlanRef::from_raw(walk), PlanRef::from_raw(plan())) };
    let level = drawing.field(c"levels").find_id(walk.text(c"levelId"));
    walk_frame(walk, level, eye, target).into_raw()
}

fn stored_walk_frame(drawing: PlanRef<'_>, frame: PlanRef<'_>) -> Option<CameraDraft> {
    let floor = frame.text(c"levelId");
    if !usable_camera(frame) || drawing.field(c"levels").find_id(floor).is_null() {
        return None;
    }
    let mut row = json::Owned::empty_object();
    let mut cam = row.edit();
    cam.set_text(c"id", &entity_name(b'c'));
    cam.set_text(c"levelId", floor);
    cam.merge_from(frame);
    CameraLabel::new(drawing.field(c"cameras"), cam.view(), c"Camera").apply(cam.reborrow());
    cam.merge(camera_style(
        drawing.settings().field(c"cameraDefaults"),
        cam.view(),
    ));
    Some(CameraDraft { row, edge: None })
}

/// # Safety
/// The frame is readable on the editor thread until copied. The current
/// drawing is editable. No reference to either tree survives notification.
#[no_mangle]
pub unsafe extern "C" fn save_walk_camera(frame: *mut Json) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let Some(draft) =
        (unsafe { stored_walk_frame(PlanRef::from_raw(plan()), PlanRef::from_raw(frame)) })
    else {
        return false;
    };
    let id = draft.row.view().id().to_owned();
    let Some(index) = draft.store(unsafe { PlanEdit::from_raw(plan()) }) else {
        return false;
    };
    unsafe { changed(true) };
    if !mark.same_drawing() {
        return false;
    }
    let row = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .at(index);
    row.id() == id.as_c_str() && unsafe { open_camera(row.as_ptr().cast_mut()) }
}

/// # Safety
/// On the editor thread, the drawing, scene and room graph must be
/// readable. A non-null edge accepts two points for a wall preview.
/// The caller owns the returned preview.
#[no_mangle]
pub unsafe extern "C" fn camera_preview(cmd: i32, a: V, b: V, edge: *mut V) -> *mut Json {
    let preview = unsafe {
        preview_camera(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(floor_data()),
            FaceView::from_raw(app().faces.as_ptr()),
            cmd,
            a,
            b,
        )
    };
    let Some(preview) = preview else {
        return null_mut();
    };
    if let Some(span) = preview.edge {
        if !edge.is_null() {
            unsafe { edge.cast::<[V; 2]>().write(span) };
        }
    }
    preview.row.into_raw()
}

#[no_mangle]
pub extern "C" fn camera_scale() -> f64 {
    return fmax(1.2f64, 22.0f64 / (18.0f64 * fmax(0.01f64, tool_zoom())));
}

pub(crate) fn elevation(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    side: i32,
    aspect: f64,
) -> Option<i32> {
    let sides = [
        (c"front", c"F", c"Front Elevation"),
        (c"right", c"R", c"Right Elevation"),
        (c"back", c"B", c"Back Elevation"),
        (c"left", c"L", c"Left Elevation"),
    ];
    let &(direction, label, name) = sides.get(usize::try_from(side).ok()?)?;
    if drawing.view().field(c"walls").count() == 0 {
        return None;
    }
    let extent = model_extent(lib, drawing.view());
    let bounds = extent.bounds;
    let center = mul(add(bounds.lo, bounds.hi), 0.5);
    let u = rotate(v(1., 0.), -(side as f64) * std::f64::consts::PI / 2.);
    let n = perp(u);
    let span = mul(sub(bounds.hi, bounds.lo), 0.5);
    let mid = add(center, mul(n, 120. + fabs(dot(n, span))));
    let half = mul(u, 24. + fabs(dot(u, span)));
    let rounded = |p: V| v(round(p.x), round(p.y));
    let (a, b) = (rounded(sub(mid, half)), rounded(add(mid, half)));
    let list = drawing.view().field(c"cameras");
    let existing = (0..list.count()).find(|&i| {
        let row = list.at(i);
        row.is(c"auto", direction) && row.is(c"view", c"elevation")
    });
    let index = existing.unwrap_or_else(|| list.count());
    let previous = list.at(index).field(c"section");
    if !previous.is_null()
        && dist(a, previous.point(c"a")) < 0.01
        && dist(b, previous.point(c"b")) < 0.01
    {
        return Some(index);
    }
    let style = previous.is_null();
    if existing.is_none() {
        let mut cam = drawing.append_entity(c"cameras", None);
        if cam.view().is_null() {
            return None;
        }
        cam.set_text(c"kind", c"orthographic");
        cam.set_text(c"view", c"elevation");
        cam.set_text(c"name", name);
        cam.set_text(c"label", label);
        cam.set_text(c"auto", direction);
    }
    drawing
        .field(c"cameras")
        .at(index)
        .replace(c"section", section_data(a, b, center));
    if style {
        let view = drawing.view();
        let settings = camera_style(
            view.settings().field(c"cameraDefaults"),
            view.field(c"cameras").at(index),
        );
        drawing.field(c"cameras").at(index).merge(settings);
    }
    fit_section_view(drawing.field(c"cameras").at(index), extent, aspect);
    Some(index)
}

/// # Safety
/// The caller lends the current scene library and an editable drawing.
/// The result remains a child of the drawing.
#[no_mangle]
pub unsafe extern "C" fn auto_elevation(p: *mut Json, side: i32, aspect: f64) -> *mut Json {
    let (lib, mut drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
        )
    };
    let Some(index) = elevation(lib, drawing.reborrow(), side, aspect) else {
        return null_mut();
    };
    drawing.field(c"cameras").at(index).as_mut_ptr()
}

struct CameraPaste {
    dy: f64,
    label: CameraLabel,
}

impl CameraPaste {
    fn read(drawing: PlanRef<'_>, cam: PlanRef<'_>, src: PlanRef<'_>) -> Self {
        let levels = drawing.field(c"levels");
        let from = levels.find_id(src.text(c"levelId"));
        let to = levels.find_id(cam.text(c"levelId"));
        let dy = if from.is_null() || to.is_null() {
            0.
        } else {
            to.num(c"elevation") - from.num(c"elevation")
        };
        let mut base = bounded_label(&[src.text(c"name")], 218);
        let bytes = base.as_bytes();
        if let Some(pos) = bytes.iter().rposition(|&c| c == b' ') {
            let suffix = &bytes[pos + 1..];
            if !suffix.is_empty() && suffix.iter().all(u8::is_ascii_digit) {
                base = CString::new(&bytes[..pos]).expect("part of a C string");
            }
        }
        let name = if base.is_empty() {
            c"Camera"
        } else {
            base.as_c_str()
        };
        Self {
            dy,
            label: CameraLabel::new(drawing.field(c"cameras"), cam, name),
        }
    }

    fn apply(self, mut cam: PlanEdit<'_>) {
        cam.unset(c"auto");
        let raise = |mut point: PlanEdit<'_>| {
            if !point.view().is_null() {
                point.set_number(c"y", point.view().num(c"y") + self.dy);
            }
        };
        raise(cam.field(c"position"));
        raise(cam.field(c"target"));
        let mut clip = cam.field(c"section").into_field(c"clipY");
        for i in 0..clip.view().count() {
            let mut value = clip.at(i);
            value.update_scalar(value.view().scalar_number() + self.dy);
        }
        let mut notes = cam.field(c"notes");
        for i in 0..notes.view().count() {
            let mut note = notes.at(i);
            raise(note.field(c"a"));
            raise(note.field(c"b"));
        }
        self.label.apply(cam);
    }
}

/// # Safety
/// The source camera is readable and the destination and render settings
/// are independently editable. Both cameras may be drawing children.
#[no_mangle]
pub unsafe extern "C" fn camera_paste(p: *mut Json, o: *mut Json, src: *mut Json) {
    let paste = unsafe {
        CameraPaste::read(
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            PlanRef::from_raw(src),
        )
    };
    unsafe { render_copy_camera(p, o, src) };
    paste.apply(unsafe { PlanEdit::from_raw(o) });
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

/// Geometry is calculated from a read-only snapshot. For a real move the
/// scene is sampled while the old camera is still in place. A preview
/// never needs access to either the scene or the live editor.
pub(crate) enum CameraMove {
    Section {
        first: V,
        last: V,
        fit: bool,
    },
    Lens {
        a: V,
        b: V,
        y0: f64,
        y1: f64,
        follow: bool,
    },
}

impl CameraMove {
    pub(crate) fn between(
        cam: PlanRef<'_>,
        handle: i32,
        start: V,
        dest: V,
        shift: bool,
    ) -> Option<Self> {
        if !cam.has(c"position") || !cam.has(c"target") {
            return None;
        }
        let delta = sub(dest, start);
        let section = cam.field(c"section");
        if !section.is_null() {
            let mut first = section.point(c"a");
            let mut last = section.point(c"b");
            match handle {
                1 | 2 => {
                    let fixed = if handle == 1 { last } else { first };
                    if !cam.is(c"view", c"section") || dist(dest, fixed) < 12. {
                        return None;
                    }
                    if handle == 1 {
                        first = dest;
                    } else {
                        last = dest;
                    }
                }
                0 | GRIP_MOVE => {
                    first = add(first, delta);
                    last = add(last, delta);
                }
                _ => return None,
            }
            return Some(Self::Section {
                first,
                last,
                fit: cam.option(c"fit", true),
            });
        }
        let old = camera_plan_point(cam, c"position");
        let mut a = old;
        let mut b = camera_plan_point(cam, c"target");
        let y0 = cam.field(c"position").num(c"y");
        let mut y1 = cam.field(c"target").num(c"y");
        match handle {
            GRIP_ROTATE => {
                let d = sub(dest, a);
                if length(d) < 0.01 {
                    return None;
                }
                let mut angle = atan2(d.y, d.x);
                if !shift {
                    let pi = std::f64::consts::PI;
                    angle = floor(angle * 12. / pi + 0.5) * pi / 12.;
                }
                b = add(a, rotate(v(dist(a, b), 0.), angle));
            }
            1 | 2 => {
                let range = fmax(1., dist(a, b));
                if handle == 1 {
                    a = dest;
                } else {
                    b = dest;
                }
                if dist(a, b) < 12. {
                    return None;
                }
                y1 = y0 + (y1 - y0) * dist(a, b) / range;
            }
            0 | GRIP_MOVE => {
                a = add(a, delta);
                b = add(b, delta);
            }
            _ => return None,
        }
        Some(Self::Lens {
            a,
            b,
            y0,
            y1,
            follow: cam.is(c"view", c"camera") && dist(a, old) > 1e-5,
        })
    }

    pub(crate) fn preview(self, mut cam: PlanEdit<'_>) {
        match self {
            Self::Section { first, last, .. } => move_section(
                cam,
                mul(add(first, last), 0.5),
                sub(last, first),
                dist(first, last),
                1.,
                None,
            ),
            Self::Lens { a, b, y0, y1, .. } => {
                set_camera_point(&mut cam, c"position", a, y0);
                set_camera_point(&mut cam, c"target", b, y1);
            }
        }
    }

    /// # Safety
    /// The current drawing, library and walking cache are live on the
    /// editor thread. Lend a readable camera that becomes editable only
    /// after gathering the scene information.
    pub(crate) unsafe fn commit(self, cam: *mut Json) {
        match self {
            Self::Section {
                first,
                last,
                fit: true,
            } => {
                let extent = unsafe {
                    model_extent(
                        PlanRef::from_raw(scene_library().data),
                        PlanRef::from_raw(plan()),
                    )
                };
                let aspect = if app().height.get() != 0 {
                    f64::from(app().width.get()) / f64::from(app().height.get())
                } else {
                    1.5
                };
                move_section(
                    unsafe { PlanEdit::from_raw(cam) },
                    mul(add(first, last), 0.5),
                    sub(last, first),
                    dist(first, last),
                    aspect,
                    Some(extent),
                );
            }
            Self::Lens {
                a,
                b,
                y0,
                y1,
                follow: true,
            } => {
                let (row, drawing) = unsafe { (PlanRef::from_raw(cam), PlanRef::from_raw(plan())) };
                let level = drawing.field(c"levels").find_id(row.text(c"levelId"));
                if level.is_null() {
                    self.preview(unsafe { PlanEdit::from_raw(cam) });
                    return;
                }
                let old = camera_plan_point(row, c"position");
                let base = level.num(c"elevation");
                let floor = level.as_ptr().cast_mut();
                let change =
                    unsafe { walk_base_at(plan(), floor, a) - walk_base_at(plan(), floor, old) };
                let mut cam = unsafe { PlanEdit::from_raw(cam) };
                cam.set_number(c"eyeHeight", y0 + change - base);
                set_camera_point(&mut cam, c"position", a, y0 + change);
                set_camera_point(&mut cam, c"target", b, y1 + change);
            }
            _ => self.preview(unsafe { PlanEdit::from_raw(cam) }),
        }
    }
}

/// # Safety
/// Lend an editable camera. Committing its position requires a live
/// drawing, scene library and walking cache on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn camera_drag(
    o: *mut Json,
    handle: i32,
    start: V,
    dest: V,
    shift: bool,
    preview: bool,
) -> bool {
    let Some(change) =
        CameraMove::between(unsafe { PlanRef::from_raw(o) }, handle, start, dest, shift)
    else {
        return false;
    };
    if preview {
        change.preview(unsafe { PlanEdit::from_raw(o) });
    } else {
        unsafe { change.commit(o) };
    }
    true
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

    #[test]
    fn side_clipping_applies_to_both_kinds_of_section() {
        let drawing = json::Owned::from_bytes(
            br#"{"settings":{"cameraDefaults":{"sectionClipSides":true,"sectionBackClip":13}}}"#,
        )
        .unwrap();
        let faces = DetectedFaces::new(drawing.view(), c"");
        let request = CameraPlacement {
            lib: PlanRef::empty(),
            drawing: drawing.view(),
            level: PlanRef::empty(),
            faces: FaceView::detected(&faces),
        };
        for (cmd, depth) in [(CAM_SECTION, 13.), (CAM_BACK_CLIP, 50.)] {
            for save in [
                None,
                Some(CameraSave {
                    aspect: 1.5,
                    ground: 0.,
                }),
            ] {
                let draft = request.draft(cmd, v(1., 2.), v(31., 42.), save).unwrap();
                let section = draft.row.view().field(c"section");
                assert!(section.flag(c"clipSides"));
                assert_eq!(section.num(c"backClip"), depth);
                assert_eq!(draft.row.view().has(c"position"), save.is_some());
                assert_eq!(draft.row.view().flag(c"noLabel"), save.is_none());
            }
        }
        assert!(request
            .draft(CAM_WALL, v(0., 0.), v(50., 50.), None)
            .is_none());
        assert!(!drawing.view().has(c"cameras"));
    }

    #[test]
    fn repeated_section_names_check_both_the_name_and_the_drawing_label() {
        let mut drawing = json::Owned::empty_object();
        for i in 1..=26 {
            let mut plan = drawing.edit();
            let mut row = plan.append_entity(c"cameras", None);
            row.set_text(c"label", &letter_label(i));
        }
        drawing
            .edit()
            .append_entity(c"cameras", None)
            .set_text(c"name", c"section aa");
        let draft = json::Owned::from_bytes(br#"{"view":"section"}"#).unwrap();
        let label = CameraLabel::new(drawing.view().field(c"cameras"), draft.view(), c"");
        assert_eq!(label.name.as_c_str(), c"Section AB");
        assert_eq!(label.label.as_deref(), Some(c"AB"));
    }

    #[test]
    fn invalid_or_too_short_camera_drags_leave_the_source_alone() {
        let cam=json::Owned::from_bytes(br#"{"view":"camera","position":{"x":10,"y":8,"z":14},"target":{"x":60,"y":18,"z":14}}"#).unwrap();
        let old = cam.view().stamp(0);
        for handle in [2, GRIP_ROTATE, i32::MAX, i32::MIN] {
            assert!(
                CameraMove::between(cam.view(), handle, v(60., 14.), v(10., 14.), false).is_none()
            );
        }
        let change = CameraMove::between(cam.view(), 2, v(60., 14.), v(110., 14.), false).unwrap();
        let mut preview = cam.view().duplicate().unwrap();
        change.preview(preview.edit());
        assert_eq!(preview.view().field(c"target").num(c"y"), 28.);
        assert_eq!(cam.view().stamp(0), old);
    }

    #[test]
    fn pasted_camera_moves_both_clip_limits_and_note_endpoints_between_floors() {
        let drawing = json::Owned::from_bytes(
            br#"{"levels":[{"id":"a","elevation":-30},{"id":"b","elevation":60}]}"#,
        )
        .unwrap();
        let source = json::Owned::from_bytes(br#"{"levelId":"a","name":"Study 23"}"#).unwrap();
        let mut target=json::Owned::from_bytes(br#"{"levelId":"b","auto":"front","section":{"clipY":[-20,50]},"notes":[{"a":{"y":0},"b":{"y":8}}]}"#).unwrap();
        let paste = CameraPaste::read(drawing.view(), target.view(), source.view());
        paste.apply(target.edit());
        let target = target.view();
        assert!(!target.has(c"auto"));
        assert_eq!(target.text(c"name"), c"Study 1");
        assert_eq!(target.property(c"section.clipY").at(0).scalar_number(), 70.);
        assert_eq!(
            target.property(c"section.clipY").at(1).scalar_number(),
            140.
        );
        assert_eq!(target.field(c"notes").at(0).field(c"a").num(c"y"), 90.);
        assert_eq!(target.field(c"notes").at(0).field(c"b").num(c"y"), 98.);
    }
}
