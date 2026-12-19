use crate::*;
use std::ffi::{CStr, CString};
static BEAM_DEPTHS: [f64; 5] = [3.5f64, 5.5f64, 7.25f64, 9.25f64, 11.25f64];
pub(crate) fn nominal_beam_size(beam: PlanRef<'_>) -> i32 {
    let plies = beam.num(c"plies");
    if plies < 1. || (beam.num(c"width") - plies * 1.5).abs() > 0.059999 {
        return 0;
    }
    let depth = beam.num(c"depth");
    BEAM_DEPTHS
        .iter()
        .position(|&d| (depth - d).abs() < 0.06)
        .map_or(0, |i| 4 + 2 * i as i32)
}

/// # Safety
/// The row is null or readable for this lookup.
#[no_mangle]
pub unsafe extern "C" fn beam_size(o: *mut Json) -> i32 {
    nominal_beam_size(unsafe { PlanRef::from_raw(o) })
}

pub(crate) fn beam_description(beam: PlanRef<'_>, custom: bool) -> CString {
    if custom {
        let whitespace = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
        let bytes = beam.text(c"label").to_bytes();
        if let Some(start) = bytes.iter().position(|&b| !whitespace(b)) {
            // Keep the same byte limit and trimming order as the file
            // and drawing interfaces, including old non-UTF-8 labels.
            let text = &bytes[start..];
            let text = &text[..text.len().min(255)];
            let length = text
                .iter()
                .rposition(|&b| !whitespace(b))
                .map_or(0, |i| i + 1);
            return CString::new(&text[..length]).unwrap_or_default();
        }
    }
    let nominal = nominal_beam_size(beam);
    let caption = if nominal != 0 {
        let plies = clamp(round(beam.num(c"plies")), 1., 8.) as i32;
        if plies > 1 {
            format!("{plies}-2x{nominal} BEAM")
        } else {
            format!("2x{nominal} BEAM")
        }
    } else {
        let inches = |key: &CStr| measurement_text(beam.num(key), INCHES, 8, -1);
        let width = inches(c"width");
        let depth = inches(c"depth");
        format!(
            "{}x{} BEAM",
            width.trim_end_matches('"'),
            depth.trim_end_matches('"')
        )
    };
    CString::new(caption).unwrap_or_default()
}

/// # Safety
/// The row must be readable. A non-null output must hold 256 bytes.
/// Complete the read before writing any bytes to the caller.
#[no_mangle]
pub unsafe extern "C" fn beam_label(o: *mut Json, custom: bool, name: *mut i8) {
    if name.is_null() {
        return;
    }
    let label = beam_description(unsafe { PlanRef::from_raw(o) }, custom);
    let len = label.count_bytes().min(255);
    // SAFETY: the caption has separate storage. Include a terminator
    // within the caller's fixed capacity.
    unsafe {
        std::ptr::copy_nonoverlapping(label.as_ptr(), name, len);
        name.add(len).write(0);
    }
}

pub(crate) fn beam_elevation(
    lookup: SurfaceLookup<'_>,
    level: PlanRef<'_>,
    faces: FaceView<'_>,
    beam: PlanRef<'_>,
) -> f64 {
    if beam.field(c"top").kind() == NUMBER {
        return beam.num(c"top");
    }
    let mid = mul(add(beam.point(c"a"), beam.point(c"b")), 0.5);
    room_heights(lookup, level, faces, mid).ceiling
}

/// # Safety
/// The scene, floor, face graph and beam are readable for this query.
#[no_mangle]
pub unsafe extern "C" fn beam_top(
    lib: Library,
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    o: *mut Json,
) -> f64 {
    unsafe {
        beam_elevation(
            SurfaceLookup::read(lib, p),
            PlanRef::from_raw(level),
            FaceView::from_raw(faces),
            PlanRef::from_raw(o),
        )
    }
}

pub(crate) fn structural_item(row: PlanRef<'_>) -> i32 {
    let name = row.text(c"catalogId").to_bytes();
    if name.starts_with(b"col-") {
        1
    } else if name.starts_with(b"soffit-") {
        2
    } else {
        0
    }
}

/// # Safety
/// The row is either null or readable for this call.
#[no_mangle]
pub unsafe extern "C" fn structure_kind(o: *mut Json) -> i32 {
    structural_item(unsafe { PlanRef::from_raw(o) })
}

fn fit_size(mut row: PlanEdit<'_>, ceiling: f64) {
    let mut height = row.view().num(c"height");
    let mut above = row.view().num(c"elevation");
    if structural_item(row.view()) == 1 {
        above = 0.0;
        height = fmax(12.0, ceiling);
    } else {
        above = fmax(0.0, above);
        if ceiling - above >= 1.0 {
            height = ceiling - above;
        } else {
            above = fmax(0.0, ceiling - height);
        }
    }
    row.set_number(c"height", round(height * 100.0) / 100.0);
    row.set_number(c"elevation", round(above * 100.0) / 100.0);
}

fn clean_beam(mut row: PlanEdit<'_>, levels: PlanRef<'_>, fallback: &CStr) {
    if levels.find_id(row.view().text(c"levelId")).is_null() {
        row.set_text(c"levelId", fallback);
    }
    for (key, default) in [(c"width", 4.5), (c"depth", 9.25)] {
        row.set_number(key, clamp(row.view().number(key, default), 0.5, 100000.0));
    }
    row.set_number(
        c"plies",
        clamp(round(row.view().number(c"plies", 3.0)), 1.0, 8.0),
    );
    if !row.view().is(c"material", c"drywall") {
        row.set_text(c"material", c"wood");
    }
    if row.view().field(c"top").kind() != NUMBER {
        row.unset(c"top");
    }
    if row
        .view()
        .text(c"label")
        .to_bytes()
        .iter()
        .all(|c| matches!(c, b' ' | b'\t' | b'\r' | b'\n'))
    {
        row.unset(c"label");
    }
}

pub(crate) fn repair_structure(lib: PlanRef<'_>, mut plan: PlanEdit<'_>, loading: bool) {
    let fallback = loading.then(|| first_site_floor(plan.view()).id().to_owned());
    for index in (0..plan.view().field(c"beams").count()).rev() {
        let (mut beams, levels) = plan.field_with(c"beams", c"levels");
        if let Some(fallback) = &fallback {
            clean_beam(beams.at(index), levels, fallback);
        }
        let row = beams.view().at(index);
        if row.id().is_empty()
            || levels.find_id(row.text(c"levelId")).is_null()
            || !row.has(c"a")
            || !row.has(c"b")
            || length(row.direction()) < 1.0
        {
            clear_row_bindings(&mut plan, c"beams", index);
            plan.field(c"beams").remove(index);
        }
    }

    let items = plan.view().field(c"objects");
    if !items.children().any(|row| structural_item(row) != 0) {
        return;
    }
    let count = items.count();
    for floor in 0..plan.view().field(c"levels").count() {
        // A size edit never changes the walls that define these faces.
        let mut graph = None;
        for index in 0..count {
            let drawing = plan.view();
            let level = drawing.field(c"levels").at(floor);
            let item = drawing.field(c"objects").at(index);
            let props = item.field(c"props");
            let fresh = props.flag(c"autoFit");
            if !item.is(c"levelId", level.id())
                || structural_item(item) == 0
                || (!fresh && !props.flag(c"fitCeiling"))
            {
                continue;
            }
            let previous = props.field(c"fitted");
            if !fresh
                && previous.count() == 2
                && ((item.num(c"height") - previous.at(0).scalar_number()).abs() > 0.01
                    || (item.num(c"elevation") - previous.at(1).scalar_number()).abs() > 0.01)
            {
                let mut row = plan.field(c"objects").into_at(index);
                let mut props = row.field(c"props");
                for key in [c"fitted", c"fitCeiling", c"autoFit"] {
                    props.unset(key);
                }
                if props.view().count() == 0 {
                    row.unset(c"props");
                }
                continue;
            }
            let faces = graph.get_or_insert_with(|| DetectedFaces::new(drawing, level.id()));
            let lookup = SurfaceLookup {
                library: lib,
                loaded: lib,
                plan: drawing,
            };
            let clearance =
                room_heights(lookup, level, FaceView::detected(faces), item.xy()).clearance();
            let mut row = plan.field(c"objects").into_at(index);
            fit_size(row.reborrow(), clearance);
            let values = [row.view().num(c"height"), row.view().num(c"elevation")];
            let mut props = row.field(c"props");
            props.unset(c"autoFit");
            props.set_flag(c"fitCeiling", true);
            props.set_numbers(c"fitted", &values);
        }
    }
}

/// # Safety
/// The drawing is exclusively editable and distinct from the live scene library.
#[no_mangle]
pub unsafe extern "C" fn normalize_structure(p: *mut Json, loading: bool) {
    // SAFETY: no native callbacks run during this repair.
    unsafe {
        repair_structure(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            loading,
        )
    }
}

/// Build a detached catalog object before modifying a drawing. This lets
/// previews use the same dimensions and defaults as committed rows.
pub(crate) fn catalog_object(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    item: PlanRef<'_>,
    pos: V,
    angle: f64,
    preview: bool,
) -> Option<json::Owned> {
    if drawing.is_null() || level.is_null() || item.is_null() {
        return None;
    }
    let mut draft = json::Owned::empty_object();
    let mut row = draft.edit();
    if !preview {
        row.set_text(c"id", &entity_name(b'o'));
    }
    row.set_text(c"levelId", level.id());
    row.set_text(c"catalogId", item.id());
    row.set_xy(pos);
    row.set_number(c"rotation", angle);
    for key in [c"width", c"depth", c"height"] {
        row.set_number(key, item.num(key));
    }
    let elevation = if item.is(c"mount", c"ceiling") {
        level.num(c"height") - item.num(c"height")
    } else {
        item.num(c"elevation")
    };
    row.set_number(c"elevation", elevation);
    if let Some(props) = item.field(c"defaultProps").duplicate() {
        row.replace(c"props", props);
    }
    PlantDefaults::read(drawing).apply(row, item.field(c"plant"));
    Some(draft)
}

pub(crate) fn add_object(mut drawing: PlanEdit<'_>, draft: json::Owned) -> Option<i32> {
    drawing.default_array(c"objects");
    let mut rows = drawing.field(c"objects");
    let index = rows.view().count();
    rows.append_owned(draft).then_some(index)
}

/// # Safety
/// Inputs must be readable or null. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn preview_item(
    p: *mut Json,
    level: *mut Json,
    item: *mut Json,
    pos: V,
    angle: f64,
) -> *mut Json {
    catalog_object(
        unsafe { PlanRef::from_raw(p) },
        unsafe { PlanRef::from_raw(level) },
        unsafe { PlanRef::from_raw(item) },
        pos,
        angle,
        true,
    )
    .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The inputs must remain readable until the draft is complete. The
/// drawing then accepts the edit and owns the returned row.
#[no_mangle]
pub unsafe extern "C" fn new_item(
    p: *mut Json,
    level: *mut Json,
    item: *mut Json,
    pos: V,
    angle: f64,
) -> *mut Json {
    let Some(draft) = catalog_object(
        unsafe { PlanRef::from_raw(p) },
        unsafe { PlanRef::from_raw(level) },
        unsafe { PlanRef::from_raw(item) },
        pos,
        angle,
        false,
    ) else {
        return null_mut();
    };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = add_object(drawing.reborrow(), draft) else {
        return null_mut();
    };
    drawing.field(c"objects").at(index).as_mut_ptr()
}

fn wall_placement(
    item: PlanRef<'_>,
    pos: V,
    snapped: V,
    wall: PlanRef<'_>,
    mut angle: f64,
    free: bool,
) -> (V, f64) {
    if wall.is_null() || free || !item.option(c"snapToWalls", true) {
        return (snapped, angle);
    }
    let mut side = perp(unit(wall.direction()));
    let center = closest(pos, wall.point(c"a"), wall.point(c"b"));
    if dot(sub(pos, center), side) < 0.0 {
        side = mul(side, -1.0);
    }
    let depth = cos(angle).abs() * item.num(c"depth") + sin(angle).abs() * item.num(c"width");
    let q = add(center, mul(side, (wall.num(c"thickness") + depth) * 0.5));
    angle += atan2(-side.x, side.y);
    (q, angle)
}

/// # Safety
/// The caller pins the active drawing and library while reading the current snap.
pub(crate) unsafe fn placement_at(item: PlanRef<'_>, pos: V, wall: PlanRef<'_>) -> (V, f64) {
    let snapped = if app().view.get() != PLAN_VIEW {
        pos
    } else if app().snap_active.get() && dist(pos, app().mouse.get()) < 0.0001 {
        app().snapped.get()
    } else {
        // SAFETY: the editor owns the snap data for this entire calculation.
        unsafe { snap_position(pos, false, keydown(17), keydown(83), keydown(16)) }
    };
    wall_placement(
        item,
        pos,
        snapped,
        wall,
        app().placement_angle.get(),
        keydown(17),
    )
}

/// # Safety
/// The native editor keeps the item, wall and active drawing readable while
/// snapping. A non-null angle output must be writable after the lookup.
#[no_mangle]
pub unsafe extern "C" fn item_placement(it: *mut Json, pos: V, w: *mut Json, angle: *mut f64) -> V {
    let (location, rotation) =
        unsafe { placement_at(PlanRef::from_raw(it), pos, PlanRef::from_raw(w)) };
    if !angle.is_null() {
        // SAFETY: this writes one double to the caller's output.
        unsafe { angle.write(rotation) };
    }
    location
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

pub(crate) fn apply_beam_preset(mut beam: PlanEdit<'_>, preset: BeamPreset, a: V, b: V) {
    let preset = if preset.plies == 0 {
        BeamPreset {
            width: 4.5,
            depth: 9.25,
            plies: 3,
            ..Default::default()
        }
    } else {
        preset
    };
    beam.set_point(c"a", a);
    beam.set_point(c"b", b);
    beam.set_number(c"plies", f64::from(preset.plies));
    beam.set_number(c"width", preset.width);
    beam.set_number(c"depth", preset.depth);
    beam.set_text(
        c"material",
        if preset.drywall { c"drywall" } else { c"wood" },
    );
    if preset.fixed {
        beam.set_number(c"top", preset.top)
    } else {
        beam.unset(c"top");
    }
}

/// # Safety
/// The active editor owns the preset and lends an editable row.
#[no_mangle]
pub unsafe extern "C" fn beam_settings(o: *mut Json, a: V, b: V) {
    if !editor_available() {
        return;
    }
    apply_beam_preset(
        unsafe { PlanEdit::from_raw(o) },
        app().beam_preset.get(),
        a,
        b,
    );
}

#[derive(Clone, Copy)]
enum BeamStock {
    Board(f64),
    Solid,
    Unknown,
}
impl BeamStock {
    fn read(name: &CStr) -> Self {
        let Some(digits) = name.to_bytes().strip_prefix(b"2x") else {
            return Self::Solid;
        };
        // The old stock list interprets a decimal prefix as a nominal
        // dimension. Ignore out-of-range and overflowing dimensions.
        let digits = digits.trim_ascii_start();
        let digits = digits.strip_prefix(b"+").unwrap_or(digits);
        let number = digits
            .iter()
            .copied()
            .take_while(u8::is_ascii_digit)
            .try_fold(0i32, |n, b| {
                n.checked_mul(10)?.checked_add(i32::from(b - b'0'))
            });
        number
            .and_then(|n| usize::try_from((n - 4) / 2).ok())
            .and_then(|index| BEAM_DEPTHS.get(index))
            .map_or(Self::Unknown, |&d| Self::Board(d))
    }

    fn apply(self, mut beam: PlanEdit<'_>) {
        match self {
            Self::Board(depth) => {
                beam.set_number(c"width", beam.view().num(c"plies") * 1.5);
                beam.set_number(c"depth", depth);
            }
            Self::Solid => {
                if nominal_beam_size(beam.view()) != 0 && beam.view().num(c"plies") == 1. {
                    beam.set_number(c"width", 3.5);
                }
                beam.set_number(c"plies", 1.);
            }
            Self::Unknown => {}
        }
    }
}

/// # Safety
/// The beam must be writable. A non-null name must be terminated. It
/// may be a field of the beam itself, so resolve it before the edit.
#[no_mangle]
pub unsafe extern "C" fn beam_stock(t: *mut Json, stock: *mut i8) {
    if stock.is_null() {
        return;
    }
    let choice = BeamStock::read(unsafe { CStr::from_ptr(stock) });
    choice.apply(unsafe { PlanEdit::from_raw(t) });
}

#[test]
fn beam_labels_and_sizes_respect_the_legacy_limits() {
    let mut beam = json::Owned::empty_object();
    apply_beam_preset(beam.edit(), BeamPreset::default(), v(10., 5.), v(22., 35.));
    assert_eq!(
        beam_description(beam.view(), true).as_c_str(),
        c"3-2x10 BEAM"
    );
    beam.edit().set_text(c"label", c"  \tlabel  \r\n");
    assert_eq!(beam_description(beam.view(), true).as_c_str(), c"label");
    beam.edit()
        .set_text(c"label", &CString::new(vec![b'X'; 300]).unwrap());
    assert_eq!(beam_description(beam.view(), true).count_bytes(), 255);
    let before = beam.view().stamp(0);
    for key in [c"2x", c"2x-2", c"2x99999999999999999999999", c"2x14"] {
        BeamStock::read(key).apply(beam.edit());
        assert_eq!(beam.view().stamp(0), before);
    }
    BeamStock::read(c"2x8").apply(beam.edit());
    assert_eq!(nominal_beam_size(beam.view()), 8);
    assert_eq!(
        beam_description(beam.view(), false).as_c_str(),
        c"3-2x8 BEAM"
    );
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
            room_heights(
                SurfaceLookup::active(plan()),
                PlanRef::from_raw(floor_data()),
                FaceView::from_raw(app().faces.as_ptr()),
                mid,
            )
            .ceiling,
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
    let ceiling = room_heights(
        SurfaceLookup::active(plan()),
        PlanRef::from_raw(floor_data()),
        FaceView::from_raw(app().faces.as_ptr()),
        PlanRef::from_raw(t).xy(),
    )
    .clearance();
    plan_length(&raw mut (*e).ceiling as *mut i8, ceiling, plan());
    refresh_inspector_field(h, c"_ceiling".as_ptr().cast_mut());
    if flag(t, c"fit".as_ptr().cast_mut()) {
        if (flag((*e).previous, c"fit".as_ptr().cast_mut()) as i32) != 0
            && (manually_sized(PlanRef::from_raw((*e).previous), PlanRef::from_raw(t)) as i32) != 0
        {
            setbool(t, c"fit".as_ptr().cast_mut(), false);
        } else {
            fit_size(PlanEdit::from_raw(t), ceiling);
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
    let kind = structural_item(PlanRef::from_raw(o));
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

#[cfg(test)]
mod placement_tests {
    use super::*;

    #[test]
    fn a_preview_is_detached_and_has_the_catalog_defaults() {
        let mut plan=json::Owned::from_bytes(br#"{"plantGrowthYears":0,"plantRender":"image","levels":[{"id":"one","height":97}],"objects":[]}"#).unwrap();
        let plant=json::Owned::from_bytes(br#"{"id":"oak","defaultProps":{"price":42},"plant":{"years":15,"start":{"spread":19,"height":34},"spread":100,"height":400}}"#).unwrap();
        let preview = catalog_object(
            plan.view(),
            plan.view().field(c"levels").at(0),
            plant.view(),
            v(2., 5.),
            0.,
            true,
        )
        .unwrap();
        assert_eq!(plan.view().field(c"objects").count(), 0);
        assert!(!preview.view().has(c"id"));
        assert_eq!(preview.view().num(c"width"), 19.);
        assert_eq!(preview.view().num(c"height"), 34.);
        assert_eq!(preview.view().field(c"props").num(c"price"), 42.);
        assert!(preview.view().field(c"props").is(c"render", c"image"));
        let mut item = catalog_object(
            plan.view(),
            plan.view().field(c"levels").at(0),
            plant.view(),
            v(2., 5.),
            0.,
            false,
        )
        .unwrap();
        assert!(!item.view().id().is_empty());
        item.edit().unset(c"id");
        assert_eq!(item.view().stamp(0), preview.view().stamp(0));
        assert_eq!(add_object(plan.edit(), item), Some(0));
        assert_eq!(
            plan.view().field(c"objects").at(0).stamp(0),
            preview.view().stamp(0)
        );
        assert_eq!(plant.view().field(c"defaultProps").count(), 1);
    }

    #[test]
    fn repair_releases_manual_fits_and_removes_only_invalid_beams() {
        let mut plan=json::Owned::from_bytes(br#"{"levels":[{"id":"down","height":96}],"beams":[{"id":"b","a":{"x":0},"b":{"x":10},"label":"  ","top":"?"},{"id":"bad","a":{},"b":{}}],"objects":[{"catalogId":"col-test","levelId":"down","height":88,"props":{"fitCeiling":true,"fitted":[90,0]}}]}"#).unwrap();
        repair_structure(PlanRef::empty(), plan.edit(), true);
        let beams = plan.view().field(c"beams");
        assert_eq!(beams.count(), 1);
        let beam = beams.at(0);
        assert!(beam.is(c"levelId", c"down") && beam.is(c"material", c"wood"));
        assert!(!beam.has(c"label") && !beam.has(c"top"));
        assert_eq!(beam.num(c"depth"), 9.25);
        let item = plan.view().field(c"objects").at(0);
        assert!(!item.has(c"props"));
        assert_eq!(item.num(c"height"), 88.);
    }

    #[test]
    fn wall_placement_uses_the_correct_side_and_projected_depth() {
        let wall = json::Owned::from_bytes(br#"{"a":{"x":0},"b":{"x":20},"thickness":6}"#).unwrap();
        let item = json::Owned::from_bytes(br#"{"width":20,"depth":10}"#).unwrap();
        let (q, angle) = wall_placement(item.view(), v(4., 2.), v(3., 3.), wall.view(), 0., false);
        assert_eq!((q.x, q.y, angle), (4., 8., 0.));
        let (q, _) = wall_placement(
            item.view(),
            v(23., -2.),
            v(3., 3.),
            wall.view(),
            std::f64::consts::FRAC_PI_2,
            false,
        );
        assert!(dist(q, v(20., -13.)) < 1e-8);
        let (q, _) = wall_placement(item.view(), v(4., 2.), v(3., 3.), wall.view(), 0., true);
        assert_eq!((q.x, q.y), (3., 3.));
    }
}
