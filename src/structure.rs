use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::Rc;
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
    if !editor_available() || app().tool.get() != PLACE || app().item.get().is_null() {
        return false;
    }
    let editor = app();
    let turn = if backwards {
        -std::f64::consts::FRAC_PI_2
    } else {
        std::f64::consts::FRAC_PI_2
    };
    let angle = remainder(editor.placement_angle.get() + turn, std::f64::consts::TAU);
    editor.placement_angle.set(angle);
    let variant = editor.variant.get();
    if matches!(variant, STRUCT_COLUMN | STRUCT_SOFFIT) {
        editor.structure_angles.as_array_of_cells()[usize::from(variant == STRUCT_SOFFIT)]
            .set(angle);
    }
    unsafe {
        redraw();
    }
    return true;
}

/// # Safety
/// Only the editor thread may select a placement item. Stored choices
/// are identities and must still belong to the active catalog.
unsafe fn structure_tool(cmd: i32) -> bool {
    let editor = app();
    let soffit = cmd == STRUCT_SOFFIT;
    let index = usize::from(soffit);
    let items = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"items");
    let prior = items.resolve_child(editor.structure_items.get()[index]);
    let item = if prior.is_null() {
        items.field(if soffit {
            c"soffit-box"
        } else {
            c"col-square-post"
        })
    } else {
        prior
    };
    if item.is_null() {
        return false;
    }
    editor.item.set(item.as_ptr().cast_mut());
    unsafe { start_variant(PLACE, cmd, null_mut()) }
    if editor.tool.get() == PLACE && editor.variant.get() == cmd {
        editor
            .placement_angle
            .set(editor.structure_angles.get()[index]);
    }
    true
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

/// # Safety
/// Run on the editor thread with live catalog and drawing roots.
#[no_mangle]
pub unsafe extern "C" fn structure_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    match cmd {
        NEW_BEAM_OPTIONS | RESET_BEAM_OPTIONS => {
            if cmd == RESET_BEAM_OPTIONS {
                app().beam_preset.set(BeamPreset::default())
            } else {
                unsafe {
                    beam_dialog(None);
                }
            }
            unsafe {
                update_ui();
                redraw();
            }
            true
        }
        STRUCT_COLUMN | STRUCT_SOFFIT => unsafe { structure_tool(cmd) },
        _ => false,
    }
}

fn set_stock_name(mut draft: PlanEdit<'_>) {
    let name = match nominal_beam_size(draft.view()) {
        4 => c"2x4",
        6 => c"2x6",
        8 => c"2x8",
        10 => c"2x10",
        12 => c"2x12",
        _ => c"solid",
    };
    draft.set_text(c"stock", name);
}

fn position_beam(mut draft: PlanEdit<'_>) {
    let row = draft.view();
    let end = add(
        row.point(c"a"),
        rotate(v(row.num(c"length"), 0.), row.num(c"angle")),
    );
    draft.set_point(c"b", end);
}

fn resize_beam(mut draft: PlanEdit<'_>, previous: PlanRef<'_>, height: impl FnOnce(V) -> f64) {
    let current = draft.view();
    let stock = current.text(c"stock");
    let plies = current.num(c"plies");
    let ply_change = previous.num(c"plies") != plies;
    if !previous.is(c"stock", stock) {
        let selected = BeamStock::read(stock);
        if stock != c"solid" && nominal_beam_size(previous) == 0 && !ply_change {
            draft.set_number(c"plies", clamp(round(current.num(c"width") / 1.5), 1., 8.));
        }
        selected.apply(draft.reborrow());
    } else if ply_change
        && (previous.num(c"width") - 1.5 * previous.num(c"plies")).abs() < 0.06
        && (previous.num(c"width") - current.num(c"width")).abs() < 1e-7
    {
        draft.set_number(c"width", 1.5 * plies);
    }
    set_stock_name(draft.reborrow());
    position_beam(draft.reborrow());
    if draft.view().flag(c"atCeiling") {
        let mid = mul(add(draft.view().point(c"a"), draft.view().point(c"b")), 0.5);
        draft.set_number(c"top", height(mid));
    }
}

fn manually_sized(old: PlanRef<'_>, now: PlanRef<'_>) -> bool {
    (old.num(c"height") - now.num(c"height")).abs() > 0.01
        || (old.num(c"elevation") - now.num(c"elevation")).abs() > 0.01
}

fn beam_fields(materials: Option<&InspectorChoices>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Beam"), c"stock", wide_str!("Stock"), CHOICE)
        .options(c"solid=Solid or custom size|2x4=2x4|2x6=2x6|2x8=2x8|2x10=2x10|2x12=2x12");
    fields
        .add(
            wide_str!("Beam"),
            c"plies",
            wide_str!("Number of plies"),
            INTEGER,
        )
        .range(3., 1., 8.);
    fields
        .add(wide_str!("Beam"), c"width", wide_str!("Width"), POSITIVE)
        .range(4.5, 0.5, 1200.);
    fields
        .add(wide_str!("Beam"), c"depth", wide_str!("Depth"), POSITIVE)
        .range(9.25, 0.5, 1200.);
    fields
        .add(
            wide_str!("Beam"),
            c"atCeiling",
            wide_str!("Top at ceiling"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Beam"),
            c"top",
            wide_str!("Top above floor"),
            DISTANCE,
        )
        .range(96., -12000., 12000.);
    fields
        .add(
            wide_str!("Beam"),
            c"material",
            wide_str!("Construction"),
            CHOICE,
        )
        .options(c"wood=Exposed wood|drywall=Drywall wrap");
    fields
        .add(
            wide_str!("Beam"),
            c"_bottom",
            wide_str!("Bottom above floor"),
            READ_FIELD,
        )
        .options(c"");
    fields
        .add(
            wide_str!("Beam"),
            c"_automatic",
            wide_str!("Automatic label"),
            READ_FIELD,
        )
        .options(c"");
    if let Some(materials) = materials {
        fields
            .add(
                wide_str!("Finish and label"),
                c"finish",
                wide_str!("Surface finish"),
                CHOICE,
            )
            .shared_items(materials);
        fields.add(
            wide_str!("Finish and label"),
            c"reset",
            wide_str!("Restore standard finish"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Finish and label"),
            c"label",
            wide_str!("Label (blank for automatic)"),
            LABEL,
        );
        fields
            .add(
                wide_str!("Position"),
                c"a.x",
                wide_str!("Start X"),
                DISTANCE,
            )
            .range(0., -1000000., 1000000.);
        fields
            .add(
                wide_str!("Position"),
                c"a.y",
                wide_str!("Start Y"),
                DISTANCE,
            )
            .range(0., -1000000., 1000000.);
        fields
            .add(
                wide_str!("Position"),
                c"length",
                wide_str!("Length"),
                POSITIVE,
            )
            .range(120., 1., 100000.);
        fields
            .add(
                wide_str!("Position"),
                c"angle",
                wide_str!("Angle (degrees)"),
                DEGREES,
            )
            .range(0., -360., 360.);
    }
    fields
}
fn structure_fields(kind: i32) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Size"), c"width", wide_str!("Width"), POSITIVE)
        .range(0., 0.1, 12000.);
    fields
        .add(wide_str!("Size"), c"depth", wide_str!("Depth"), POSITIVE)
        .range(0., 0.1, 12000.);
    fields
        .add(wide_str!("Size"), c"height", wide_str!("Height"), POSITIVE)
        .range(0., 0.1, 12000.);
    fields
        .add(
            wide_str!("Size"),
            c"elevation",
            wide_str!("Above floor"),
            DISTANCE,
        )
        .range(0., -12000., 12000.);
    fields.add(
        wide_str!("Size"),
        c"fit",
        if kind == 1 {
            wide_str!("Fit floor to ceiling")
        } else {
            wide_str!("Place under ceiling")
        },
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Size"),
            c"rotation",
            wide_str!("Rotation (degrees)"),
            DEGREES,
        )
        .range(0., -360., 360.);
    fields
        .add(wide_str!("Size"), c"x", wide_str!("X"), DISTANCE)
        .range(0., -1000000., 1000000.);
    fields
        .add(wide_str!("Size"), c"y", wide_str!("Y"), DISTANCE)
        .range(0., -1000000., 1000000.);
    fields
        .add(
            wide_str!("Size"),
            c"_ceiling",
            wide_str!("Ceiling here"),
            READ_FIELD,
        )
        .options(c"");
    fields.add(wide_str!("Label"), c"label", wide_str!("Label"), LABEL);
    fields
}

struct StructureEdit {
    drawing: Option<DrawingMark>,
    view: ViewMark,
    beam: bool,
    initial: json::Owned,
    previous: RefCell<json::Owned>,
    busy: Cell<bool>,
}
impl StructureEdit {
    fn new(initial: PlanRef<'_>, beam: bool) -> Option<Rc<Self>> {
        Some(Rc::new(Self {
            drawing: DrawingMark::capture(),
            view: ViewMark::capture(),
            beam,
            initial: initial.duplicate()?,
            previous: RefCell::new(initial.duplicate()?),
            busy: Cell::new(false),
        }))
    }
    fn current(&self) -> bool {
        self.view.current() && DrawingMark::capture() == self.drawing
    }

    /// # Safety
    /// The private draft and fields remain exclusively available until
    /// the synchronous inspector closes. Only the registration is shared.
    unsafe fn run(
        self: &Rc<Self>,
        mut fields: InspectorFields,
        title: &[u16],
        draft: &mut json::Owned,
    ) -> bool {
        let Some(registration) = InspectorContext::register(self.clone()) else {
            return false;
        };
        let ui = Inspector {
            context: registration.token(),
            on_edit: Some(structure_edited),
            ..Default::default()
        };
        let accepted = unsafe { fields.edit_using(title, draft, ui) };
        std::mem::drop(registration);
        accepted && self.current()
    }
}

/// # Safety
/// The live inspector identifies the registered edit. All ceiling and
/// measurement queries finish before any control sends a nested message.
unsafe extern "C" fn structure_edited(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<StructureEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if !state.current() || state.busy.get() {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let initial = state.initial.view();
    let Some(mut draft) = ui.draft(initial) else {
        return;
    };
    let Some((keys, text)) = (|| {
        let prior = state.previous.try_borrow().ok()?;
        let (lookup, level, faces) = unsafe {
            (
                SurfaceLookup::active(plan()),
                PlanRef::from_raw(floor_data()),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        let heights = |p| room_heights(lookup, level, faces, p);
        let (keys, value): (&[&CStr], f64) = if state.beam {
            resize_beam(draft.edit(), prior.view(), |p| heights(p).ceiling);
            (
                &[c"stock", c"plies", c"width", c"depth", c"top"],
                draft.view().num(c"top") - draft.view().num(c"depth"),
            )
        } else {
            let ceiling = heights(draft.view().xy()).clearance();
            if draft.view().flag(c"fit") {
                if prior.view().flag(c"fit") && manually_sized(prior.view(), draft.view()) {
                    draft.edit().set_flag(c"fit", false)
                } else {
                    fit_size(draft.edit(), ceiling)
                }
                (&[c"fit", c"height", c"elevation"], ceiling)
            } else {
                (&[], ceiling)
            }
        };
        let text = CString::new(plan_length_text(lookup.plan, value).as_bytes()).ok()?;
        Some((keys, text))
    })() else {
        return;
    };
    if !state.beam {
        ui.readout(c"_ceiling", &text);
    }
    for &key in keys {
        ui.sync(initial, draft.view(), key)
    }
    if state.beam {
        ui.enable(c"top", !draft.view().flag(c"atCeiling"));
        ui.enable(c"finish", !draft.view().flag(c"reset"));
        ui.readout(c"_bottom", &text);
        ui.readout(c"_automatic", &beam_description(draft.view(), false));
    }
    if ui.active() && state.current() {
        state.previous.replace(draft);
    }
}

fn beam_draft(mut beam: json::Owned, top: f64, finish: &CStr) -> json::Owned {
    let mut row = beam.edit();
    set_stock_name(row.reborrow());
    row.set_flag(c"atCeiling", !row.view().has(c"top"));
    row.set_number(c"top", top);
    let direction = row.view().direction();
    row.set_number(c"length", length(direction));
    row.set_number(c"angle", atan2(direction.y, direction.x));
    row.set_text(c"finish", finish);
    beam
}

fn commit_beam(mut plan: PlanEdit<'_>, index: i32, key: &CStr, mut draft: PlanEdit<'_>) {
    position_beam(draft.reborrow());
    let source = draft.view();
    let mut beam = plan.reborrow().into_field(c"beams").into_at(index);
    for name in [
        c"a",
        c"b",
        c"width",
        c"depth",
        c"plies",
        c"label",
        c"material",
    ] {
        beam.copy_field(source, name);
    }
    if source.flag(c"atCeiling") {
        beam.unset(c"top")
    } else {
        beam.set_number(c"top", source.num(c"top"))
    }
    let label = trimmed_name(beam.view().text(c"label"));
    if label.is_empty() {
        beam.unset(c"label")
    } else {
        beam.set_text(c"label", &label)
    }
    let finish = source.text(c"finish");
    if source.flag(c"reset") || finish.is_empty() {
        plan.field(c"materials").unset(key)
    } else {
        plan.ensure_object(c"materials").set_text(key, finish)
    }
}

/// # Safety
/// The editor owns the current plan, ceiling graph and material catalog.
/// Only an owned draft, values and checked identity cross the modal call.
unsafe fn beam_dialog(target: Option<DrawingRow>) {
    let editor = app();
    let prior = editor.beam_preset.get();
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let drawing = lookup.plan;
    let source = if let Some(row) = target {
        let Some(index) = row.locate(drawing) else {
            return;
        };
        let Some(beam) = drawing.field(c"beams").at(index).duplicate() else {
            return;
        };
        beam
    } else {
        let mut beam = json::Owned::empty_object();
        let pos = editor.mouse.get();
        apply_beam_preset(beam.edit(), prior, pos, pos);
        beam
    };
    let materials = target.map(|_| {
        let mut items = material_choices(
            lookup.library,
            unsafe { PlanRef::from_raw(editor.catalog.get()) },
            drawing,
        );
        items
            .edit()
            .append_owned(named_choice(c"", c"Use standard finish"));
        InspectorChoices::new(items)
    });
    let key = bounded_label(&[source.view().id(), c":body"], 511);
    let finishes = drawing.field(c"materials");
    let finish = finishes.text(&key).to_owned();
    let top = beam_elevation(
        lookup,
        unsafe { PlanRef::from_raw(floor_data()) },
        unsafe { FaceView::from_raw(editor.faces.as_ptr()) },
        source.view(),
    );
    let mut draft = beam_draft(source, top, &finish);
    let Some(state) = StructureEdit::new(draft.view(), true) else {
        return;
    };
    let title: &[u16] = if target.is_none() {
        wide_str!("New Beam Settings")
    } else {
        wide_str!("Beam Specification")
    };
    if !unsafe { state.run(beam_fields(materials.as_ref()), title, &mut draft) } {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if visiting_specs() {
        let previous = state.previous.borrow();
        if draft.view().flag(c"atCeiling")
            && previous.view().flag(c"atCeiling")
            && (draft.view().num(c"top") - previous.view().num(c"top")).abs() > 0.001
        {
            draft.edit().set_flag(c"atCeiling", false);
        }
        let (current, level, faces) = unsafe {
            (
                SurfaceLookup::active(plan()),
                PlanRef::from_raw(floor_data()),
                FaceView::from_raw(editor.faces.as_ptr()),
            )
        };
        resize_beam(draft.edit(), previous.view(), |p| {
            room_heights(current, level, faces, p).ceiling
        });
    }
    let Some(row) = target else {
        if editor.beam_preset.get() == prior {
            let row = draft.view();
            editor.beam_preset.set(BeamPreset {
                width: row.num(c"width"),
                depth: row.num(c"depth"),
                top: row.num(c"top"),
                plies: row.num(c"plies") as i32,
                drywall: row.is(c"material", c"drywall"),
                fixed: !row.flag(c"atCeiling"),
            });
        }
        return;
    };
    let Some(index) = row.locate(drawing) else {
        return;
    };
    if drawing.field(c"materials").text(&key) != finish.as_c_str() {
        return;
    }
    commit_beam(
        unsafe { PlanEdit::from_raw(plan()) },
        index,
        &key,
        draft.edit(),
    );
    unsafe {
        changed(true);
    }
}

fn apply_structure(mut item: PlanEdit<'_>, mut draft: json::Owned, fit: bool) {
    draft.edit().unset(c"fit");
    if draft.view().field(c"props").kind() != OBJECT {
        draft.edit().replace_object(c"props");
    }
    let mut props = draft.edit().into_field(c"props");
    if fit {
        props.set_flag(c"autoFit", true)
    } else {
        for key in [c"fitCeiling", c"autoFit", c"fitted"] {
            props.unset(key);
        }
    }
    if props.view().count() == 0 {
        draft.edit().unset(c"props");
        item.unset(c"props");
    } else {
        item.copy_field(draft.view(), c"props");
    }
    item.merge(draft);
}

/// # Safety
/// The editor must own the active plan and inspector. The candidate
/// pointer is compared only against live drawing rows, never followed.
#[no_mangle]
pub unsafe extern "C" fn structure_spec(o: *mut Json) -> bool {
    if !editor_available() || o.is_null() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if let Some(row) = DrawingRow::capture(drawing, c"beams", o) {
        unsafe {
            beam_dialog(Some(row));
        }
        return true;
    }
    let Some(row) = DrawingRow::capture(drawing, c"objects", o) else {
        return false;
    };
    let item = drawing.field(c"objects").resolve_child(o);
    let kind = structural_item(item);
    if kind == 0 {
        return false;
    }
    let Some(mut draft) = item.duplicate() else {
        return true;
    };
    draft
        .edit()
        .set_flag(c"fit", item.field(c"props").flag(c"fitCeiling"));
    let Some(state) = StructureEdit::new(draft.view(), false) else {
        return true;
    };
    let title: &[u16] = if kind == 1 {
        wide_str!("Column Specification")
    } else {
        wide_str!("Soffit Specification")
    };
    if !unsafe { state.run(structure_fields(kind), title, &mut draft) } {
        return true;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = row.locate(drawing.view()) else {
        return true;
    };
    let fit = draft.view().flag(c"fit")
        && !(visiting_specs()
            && state.initial.view().flag(c"fit")
            && manually_sized(state.initial.view(), draft.view()));
    apply_structure(drawing.field(c"objects").at(index), draft, fit);
    unsafe {
        changed(true);
    }
    true
}

#[test]
fn resize_beam_keeps_manual_dimensions_and_samples_the_new_midpoint() {
    let mut beam = json::Owned::empty_object();
    apply_beam_preset(beam.edit(), BeamPreset::default(), v(4., 7.), v(26., 7.));
    let mut draft = beam_draft(beam, 96., c"");
    let previous = draft.view().duplicate().unwrap();
    draft.edit().set_number(c"plies", 4.);
    draft.edit().set_number(c"length", 40.);
    resize_beam(draft.edit(), previous.view(), |mid| mid.x + mid.y);
    assert_eq!(draft.view().num(c"top"), 31.);
    assert_eq!(draft.view().num(c"width"), 6.);
    draft.edit().set_number(c"width", 7.25);
    draft.edit().set_flag(c"atCeiling", false);
    resize_beam(draft.edit(), previous.view(), |_| panic!("manual top"));
    assert_eq!(draft.view().num(c"width"), 7.25);
    assert!(draft.view().is(c"stock", c"solid"));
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
