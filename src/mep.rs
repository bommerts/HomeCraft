use crate::*;
use core::cmp::Ordering;
use std::ffi::{CStr, CString};
pub(crate) fn run_definition<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    library
        .field(c"mep")
        .field(c"kinds")
        .field(item.text(c"kind"))
}

fn compatible(material: PlanRef<'_>, kind: &CStr) -> bool {
    material
        .field(c"kinds")
        .children()
        .any(|system| system.as_text() == kind)
}

pub(crate) fn pipe_material_spec<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    let materials = library.field(c"mep").field(c"materials");
    let requested = materials.find_id(item.text(c"material"));
    if compatible(requested, item.text(c"kind")) {
        requested
    } else {
        materials.find_id(run_definition(library, item).text(c"defaultMaterial"))
    }
}

fn is_duct(library: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    run_definition(library, item).is(c"family", c"duct")
}

fn has_rectangular_section(item: PlanRef<'_>) -> bool {
    !item.is(c"kind", c"flex-duct") && item.is(c"shape", c"rect")
}

pub(crate) fn outside_width(library: PlanRef<'_>, item: PlanRef<'_>) -> f64 {
    let size = item.num(c"size");
    if is_duct(library, item) {
        return if has_rectangular_section(item) {
            item.number(c"ductWidth", 12.0)
        } else {
            size
        };
    }
    if !matches!(
        pipe_material_spec(library, item).id().to_bytes(),
        b"abs" | b"pvc" | b"black-iron" | b"cast-iron"
    ) {
        return size + 0.125;
    }
    const DIAMETERS: &[(f64, f64)] = &[
        (0.5, 0.84),
        (0.75, 1.05),
        (1.0, 1.315),
        (1.25, 1.66),
        (1.5, 1.9),
        (2.0, 2.375),
        (2.5, 2.875),
        (3.0, 3.5),
        (4.0, 4.5),
    ];
    DIAMETERS
        .iter()
        .find(|(nominal, _)| (nominal - size).abs() < 1e-5)
        .map_or(size * 1.15, |&(_, diameter)| diameter)
}

#[no_mangle]
pub unsafe extern "C" fn run_info(o: *mut Json) -> *mut Json {
    // SAFETY: the run and scene catalog are readable here. The result belongs to the catalog.
    unsafe {
        run_definition(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn run_material(o: *mut Json) -> *mut Json {
    // SAFETY: the run and scene catalog are readable here. The result belongs to the catalog.
    unsafe {
        pipe_material_spec(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn run_width(o: *mut Json) -> f64 {
    // SAFETY: the run and scene catalog remain unchanged through this calculation.
    unsafe {
        outside_width(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

pub(crate) fn run_size_text(lib: PlanRef<'_>, item: PlanRef<'_>, metric: bool) -> CString {
    let size = clamp(item.num(c"size"), 0., 1_000_000.);
    if !is_duct(lib, item) {
        let ticks = round(size * 8.) as i32;
        let whole = ticks / 8;
        let n = ticks % 8;
        let divisor = if n % 4 == 0 {
            4
        } else if n % 2 == 0 {
            2
        } else {
            1
        };
        let label = if n == 0 {
            format!("{whole}\"")
        } else if whole == 0 {
            format!("{}/{}\"", n / divisor, 8 / divisor)
        } else {
            format!("{whole}-{}/{}\"", n / divisor, 8 / divisor)
        };
        return CString::new(label).unwrap();
    }
    let number = |value: f64| {
        if metric {
            let mm = round(value * 25.4);
            if mm.is_finite() {
                CString::new(format!("{mm:.0}")).unwrap()
            } else {
                six_digits(mm)
            }
        } else {
            six_digits(round(value * 100.) * 0.01)
        }
    };
    if has_rectangular_section(item) {
        let w = number(outside_width(lib, item));
        let h = number(item.number(c"ductHeight", 8.));
        bounded_label(&[&w, c"x", &h], 79)
    } else if metric {
        bounded_label(&[c"Ø", &number(size)], 79)
    } else {
        bounded_label(&[&number(size), c"\" Ø"], 79)
    }
}

pub(crate) fn run_caption(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> CString {
    let label = item.text(c"label");
    if !label.is_empty() {
        // The native limit is in bytes. Do not split a multibyte character
        // at that boundary when a custom label is valid UTF-8.
        let limit = label
            .to_str()
            .map_or(159, |text| text.floor_char_boundary(159));
        return bounded_label(&[label], limit);
    }
    let size = run_size_text(lib, item, plan_units(plan) >= MM);
    bounded_label(&[&size, c" ", run_definition(lib, item).text(c"abbr")], 159)
}

/// # Safety
/// The item and active catalog must be readable. The destination has
/// room for 80 bytes, including the terminator.
#[no_mangle]
pub unsafe extern "C" fn run_size(o: *mut Json, metric: bool, out: *mut i8) {
    if out.is_null() {
        return;
    }
    // SAFETY: produce an independent, bounded name before any writes.
    let size = unsafe {
        run_size_text(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
            metric,
        )
    };
    unsafe { std::ptr::copy_nonoverlapping(size.as_ptr(), out, size.count_bytes() + 1) };
}

/// # Safety
/// The plan, catalog and run remain readable and the destination
/// provides 160 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn run_label(o: *mut Json, out: *mut i8) {
    if out.is_null() {
        return;
    }
    // SAFETY: only the owned, capped label survives the read.
    let label = unsafe {
        run_caption(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        )
    };
    unsafe { std::ptr::copy_nonoverlapping(label.as_ptr(), out, label.count_bytes() + 1) };
}

// Keep the existing point objects. In particular, snapping metadata may
// live on a point and must survive removal of redundant intermediate rows.
fn clean_run(mut points: PlanEdit<'_>) {
    let rows = points.view();
    if rows.kind() != ARRAY {
        return;
    }
    let mut kept = Vec::new();
    for i in 0..rows.count() {
        let point = rows.at(i);
        if !point.number(c"x", f64::NAN).is_finite() || !point.number(c"y", f64::NAN).is_finite() {
            continue;
        }
        let q = point.xy();
        if let Some(&j) = kept.last() {
            let b = rows.at(j).xy();
            if dist(b, q) <= 0.05 {
                continue;
            }
            if kept.len() >= 2 {
                let u = sub(b, rows.at(kept[kept.len() - 2]).xy());
                let w = sub(q, b);
                if dot(u, w) > 0. && cross(u, w).abs() <= 1e-6 * length(u) * length(w) {
                    kept.pop();
                }
            }
        }
        kept.push(i);
    }
    points.retain_indices(kept);
}

fn clean_spec(lib: PlanRef<'_>, mut run: PlanEdit<'_>) {
    if run_definition(lib, run.view()).is_null() {
        run.set_text(c"kind", c"cold");
    }
    let kind = run_definition(lib, run.view());
    if run.view().num(c"size") <= 0. {
        run.set_number(c"size", kind.num(c"defaultSize"));
    }
    if !matches!(
        run.view().text(c"elevation").to_bytes(),
        b"custom" | b"joists" | b"ceiling"
    ) {
        run.set_text(c"elevation", kind.text(c"defaultElevation"));
    }
    if !is_duct(lib, run.view()) {
        for key in [c"shape", c"ductWidth", c"ductHeight"] {
            run.unset(key);
        }
    } else if has_rectangular_section(run.view()) {
        for (key, default) in [(c"ductWidth", 12.), (c"ductHeight", 8.)] {
            if run.view().num(key) <= 0. {
                run.set_number(key, default);
            }
        }
    } else if run.view().is(c"kind", c"flex-duct") {
        run.set_text(c"shape", c"round");
    }
    if !run.view().is(c"kind", c"drain") || run.view().num(c"slope") < 0. {
        run.unset(c"slope");
    }
    if !run
        .view()
        .is(c"material", pipe_material_spec(lib, run.view()).id())
    {
        run.unset(c"material");
    }
    for key in [c"riseStart", c"riseEnd", c"z", c"slope"] {
        if !run.view().number(key, f64::NAN).is_finite() {
            run.unset(key);
        }
    }
    for key in [c"startAt", c"endAt"] {
        if run.view().text(key).is_empty() {
            run.unset(key);
        }
    }
}

fn run_spec(lib: PlanRef<'_>, plan: PlanRef<'_>, kind: &CStr, automatic: bool) -> json::Owned {
    let mut result = lib
        .field(c"mep")
        .field(c"defaults")
        .field(kind)
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut spec = result.edit();
    if !automatic {
        spec.merge_from(plan.settings().field(c"mepDefaults").field(kind));
    }
    spec.set_text(c"kind", kind);
    clean_spec(lib, spec);
    result
}

pub(crate) fn prepare_run(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: &CStr,
    kind: &CStr,
    points: PlanRef<'_>,
    automatic: bool,
) -> Option<json::Owned> {
    if lib.field(c"mep").field(c"kinds").field(kind).is_null()
        || points.kind() != ARRAY
        || plan.field(c"levels").find_id(level).is_null()
    {
        return None;
    }
    let mut points = points.duplicate()?;
    clean_run(points.edit());
    if points.view().count() < 2 {
        return None;
    }
    let mut result = json::Owned::empty_object();
    let mut run = result.edit();
    run.set_text(c"id", &entity_name(b'm'));
    run.set_text(c"levelId", level);
    run.merge_from(run_spec(lib, plan, kind, automatic).view());
    run.replace(c"pts", points);
    if automatic {
        run.set_flag(c"auto", true);
    }
    Some(result)
}

/// # Safety
/// The drawing must be editable on this thread. The input tree and both
/// terminated names must be readable until the new run has been prepared.
/// The result borrows the drawing and expires when the run is removed.
#[no_mangle]
pub unsafe extern "C" fn new_run(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    pts: *mut Json,
    automatic: bool,
) -> *mut Json {
    if level.is_null() || kind.is_null() {
        return null_mut();
    }
    // SAFETY: all inputs are read together. They can belong to the drawing
    // itself because no borrow survives into the append below.
    let Some(run) = (unsafe {
        prepare_run(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            CStr::from_ptr(level),
            CStr::from_ptr(kind),
            PlanRef::from_raw(pts),
            automatic,
        )
    }) else {
        return null_mut();
    };
    // SAFETY: the prepared run is independent of the editable drawing.
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = append_prepared_run(&mut plan, run) else {
        return null_mut();
    };
    plan.field(c"mepRuns").at(index).as_mut_ptr()
}

pub(crate) fn move_end(mut points: PlanEdit<'_>, start: bool, q: V) {
    let rows = points.view();
    let n = rows.count();
    if rows.kind() != ARRAY || n < 2 {
        return;
    }
    let (first, next) = if start { (0, 1) } else { (n - 1, n - 2) };
    let a = rows.at(first).xy();
    let b = rows.at(next).xy();
    let horizontal = (a.y - b.y).abs() < 1e-6;
    let vertical = (a.x - b.x).abs() < 1e-6;
    points.at(first).set_xy(q);
    if n > 2 {
        if horizontal {
            points.at(next).set_number(c"y", q.y);
        } else if vertical {
            points.at(next).set_number(c"x", q.x);
        }
    } else if (horizontal || vertical) && (q.x - b.x).abs() > 1e-6 && (q.y - b.y).abs() > 1e-6 {
        let corner = if horizontal { v(q.x, b.y) } else { v(b.x, q.y) };
        points.insert_owned(1, owned_point(corner));
    }
    clean_run(points);
}

/// # Safety
/// The run must be null or exclusively editable for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn run_move_end(o: *mut Json, start: bool, q: V) {
    // SAFETY: only the child list is used during the exclusive edit.
    move_end(
        unsafe { PlanEdit::from_raw(o) }.into_field(c"pts"),
        start,
        q,
    );
}

fn clean_defaults(lib: PlanRef<'_>, mut defaults: PlanEdit<'_>, kind: &CStr) {
    let mep = lib.field(c"mep");
    let duct = mep.field(c"kinds").field(kind).is(c"family", c"duct");
    for i in (0..defaults.view().count()).rev() {
        let field = defaults.view().at(i);
        let number = field.as_number(f64::NAN);
        let positive = number.is_finite() && number > 0.;
        let valid = match field.key().map(CStr::to_bytes) {
            Some(b"size") => positive,
            Some(b"ductWidth" | b"ductHeight") => duct && positive,
            Some(b"elevation") => matches!(
                defaults.view().text(c"elevation").to_bytes(),
                b"ceiling" | b"custom" | b"joists"
            ),
            Some(b"shape") => {
                duct && (defaults.view().is(c"shape", c"round")
                    || (kind != c"flex-duct" && defaults.view().is(c"shape", c"rect")))
            }
            Some(b"slope") => kind == c"drain" && number.is_finite() && number >= 0.,
            Some(b"z") => number.is_finite(),
            Some(b"material") => compatible(
                mep.field(c"materials")
                    .find_id(defaults.view().text(c"material")),
                kind,
            ),
            _ => false,
        };
        if !valid {
            defaults.remove(i);
        }
    }
}

fn migrate_mep(lib: PlanRef<'_>, mut plan: PlanEdit<'_>) {
    let originals = lib
        .field(c"templates")
        .at(0)
        .field(c"plan")
        .field(c"layerSets");
    let first = !plan.view().flag(c"mepLayerSets");
    let upgrade = plan.view().num(c"mepLayerSetsVersion") < 3.;
    let mut sets = plan.field(c"layerSets");
    let layers = [
        c"plumbing",
        c"hvac",
        c"electrical",
        c"electrical-wiring",
        c"roof",
        c"roof-trim",
    ];
    let names = [
        c"electrical-plan",
        c"framing-plan",
        c"plumbing-plan",
        c"hvac-plan",
    ];
    for (i, name) in names.into_iter().enumerate() {
        let index = (0..sets.view().count()).find(|&index| sets.view().at(index).is(c"id", name));
        let index = match index {
            Some(index) => index,
            None if first && i >= 2 => {
                let Some(original) = originals.find_id(name).duplicate() else {
                    continue;
                };
                let index = sets.view().count();
                if !sets.append_owned(original) {
                    continue;
                }
                index
            }
            None => continue,
        };
        if !upgrade {
            continue;
        }
        let mut set = sets.at(index);
        if set.view().field(c"overrides").kind() == NIL {
            set.replace(c"overrides", json::Owned::empty_object());
        }
        let mut overrides = set.field(c"overrides");
        if overrides.view().kind() != OBJECT {
            continue;
        }
        let limit = if i < 2 { 2 } else { layers.len() };
        for (j, &layer) in layers[..limit].iter().enumerate() {
            if i != j + 2 && overrides.view().field(layer).is_null() {
                overrides.set_flag(layer, false);
            }
        }
    }
    if first {
        plan.set_flag(c"mepLayerSets", true);
    }
    if upgrade {
        plan.set_number(c"mepLayerSetsVersion", 3.);
    }
    let mut cfg = plan.field(c"settings");
    let mut defaults = cfg.field(c"mepDefaults");
    if defaults.view().kind() == OBJECT {
        let kinds = lib.field(c"mep").field(c"kinds");
        for index in (0..defaults.view().count()).rev() {
            let entry = defaults.view().at(index);
            if let Some(kind) = entry
                .key()
                .filter(|key| entry.kind() == OBJECT && !kinds.field(key).is_null())
                .map(CStr::to_owned)
            {
                clean_defaults(lib, defaults.at(index), &kind);
            } else {
                defaults.remove(index);
            }
        }
    } else if !defaults.view().is_null() {
        cfg.unset(c"mepDefaults");
    }
    let auto = plan.view().field(c"mepAuto");
    if !auto.is_null() && auto.kind() != OBJECT {
        plan.unset(c"mepAuto");
    }
}

fn normalize_runs(lib: PlanRef<'_>, plan: &mut PlanEdit<'_>) -> Vec<i32> {
    let (mut runs, levels) = plan.field_with(c"mepRuns", c"levels");
    let mut discarded = Vec::new();
    for i in (0..runs.view().count()).rev() {
        let mut run = runs.at(i);
        clean_run(run.field(c"pts"));
        let points = run.view().field(c"pts");
        if points.kind() != ARRAY
            || points.count() < 2
            || levels.find_id(run.view().text(c"levelId")).is_null()
        {
            discarded.push(i);
        } else {
            clean_spec(lib, run);
        }
    }
    discarded
}

/// # Safety
/// The caller owns the editable drawing on the scene thread. Its library
/// is separate from the drawing, and is stable during migration.
#[no_mangle]
pub unsafe extern "C" fn normalize_mep(p: *mut Json, migration: bool) {
    // SAFETY: only the independent catalog remains borrowed between edits.
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    if lib.field(c"mep").field(c"kinds").is_null() {
        return;
    }
    if migration {
        migrate_mep(lib, unsafe { PlanEdit::from_raw(p) });
    }
    // SAFETY: the drawing stays exclusive through normalization. Release
    // child borrows before changing layer and material bindings.
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let discarded = normalize_runs(lib, &mut plan);
    for i in discarded {
        clear_row_bindings(&mut plan, c"mepRuns", i);
        plan.field(c"mepRuns").remove(i);
    }
    // SAFETY: the drawing has no remaining tree borrows.
    unsafe { follow_systems(p, migration) };
}

#[no_mangle]
pub unsafe extern "C" fn run_height(p: *mut Json, o: *mut Json) -> f64 {
    run_height_for(PlanRef::from_raw(p), PlanRef::from_raw(o))
}

pub(crate) fn run_height_for(p: PlanRef<'_>, o: PlanRef<'_>) -> f64 {
    let levels = p.field(c"levels");
    for (i, level) in levels.children().enumerate() {
        if !o.is(c"levelId", level.id()) {
            continue;
        }
        if o.is(c"elevation", c"ceiling") {
            let default = p.settings().number(c"floorThickness", 12.0);
            return level.num(c"height")
                + 0.5 * levels.at(i as i32 + 1).number(c"floorThickness", default);
        }
        return if o.is(c"elevation", c"custom") {
            o.number(c"z", 48.0)
        } else {
            -0.5 * level.number(c"floorThickness", 12.0)
        };
    }
    0.0
}

/// The 3D centerline of a run: its plan points at the run height, falling
/// along a drain, with a riser at each end that has one. A point within a
/// hundredth of an inch of the one before it is left out.
fn rise_path(plan: &[V], mut y: f64, slope: f64, start: f64, end: f64) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(plan.len() + 2);
    let (Some(&first), Some(&last)) = (plan.first(), plan.last()) else {
        return out;
    };
    let mut place = |q: V, z: f64| {
        if !z.is_finite() {
            return;
        }
        let b = V3 {
            x: q.x,
            y: z,
            z: q.y,
        };
        if let Some(&prior) = out.last() {
            let delta = plus(b, times(prior, -1.0));
            if dot3(delta, delta) < 0.0001 {
                return;
            }
        }
        out.push(b);
    };
    place(first, start);
    for (i, &q) in plan.iter().enumerate() {
        if i != 0 {
            y -= dist(plan[i - 1], q) * slope;
        }
        place(q, y);
    }
    place(last, end);
    out
}

fn run_path(p: PlanRef<'_>, o: PlanRef<'_>) -> Vec<V3> {
    let pts = o.field(c"pts");
    let l = p.field(c"levels").find_id(o.text(c"levelId"));
    if l.is_null() || pts.count() < 2 {
        return Vec::new();
    }
    let base = l.num(c"elevation");
    let slope = if o.is(c"kind", c"drain") {
        fmax(0.0, o.number(c"slope", 0.0)) / 12.0
    } else {
        0.0
    };
    let plan: Vec<V> = (0..pts.count()).map(|i| pts.at(i).xy()).collect();
    rise_path(
        &plan,
        base + run_height_for(p, o),
        slope,
        base + o.number(c"riseStart", f64::NAN),
        base + o.number(c"riseEnd", f64::NAN),
    )
}

fn path_length(path: &[V3]) -> f64 {
    let mut total = 0.0;
    for leg in path.windows(2) {
        let d = plus(leg[1], times(leg[0], -1.0));
        total += sqrt(dot3(d, d));
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn run_length(p: *mut Json, o: *mut Json) -> f64 {
    // SAFETY: the caller passes live or null trees and does not edit them
    // during the call.
    run_distance(PlanRef::from_raw(p), PlanRef::from_raw(o))
}

pub(crate) fn run_distance(plan: PlanRef<'_>, run: PlanRef<'_>) -> f64 {
    path_length(&run_path(plan, run))
}

#[no_mangle]
pub unsafe extern "C" fn run_elbows(o: *mut Json) -> i32 {
    run_elbows_for(PlanRef::from_raw(o))
}

fn run_elbows_for(o: PlanRef<'_>) -> i32 {
    let mut n =
        i32::from(!o.field(c"riseStart").is_null()) + i32::from(!o.field(c"riseEnd").is_null());
    let pts = o.field(c"pts");
    for i in 1..pts.count() - 1 {
        let b = pts.at(i).xy();
        let u = unit(sub(b, pts.at(i - 1).xy()));
        let w = unit(sub(pts.at(i + 1).xy(), b));
        if dot(u, w) < cos(std::f64::consts::PI / 180.0) {
            n += 1;
        }
    }
    n
}

/// An open end of a run, which may land on another run as a tee.
#[derive(Copy, Clone)]
struct RunTip<'a> {
    i: usize,
    bit: u8,
    level: &'a CStr,
    system: &'a CStr,
    q: V,
    coordinate: f64,
}

/// The plan shape of one run, read once so the search needs no plan access.
struct RunLine<'a> {
    level: &'a CStr,
    system: &'a CStr,
    pts: Vec<V>,
    /// Whether the start and the end have no riser.
    open: [bool; 2],
    /// Tees on this run are counted for the caller.
    host: bool,
}

/// The C comparison `(x > y) - (x < y)`. A NaN is equal to every number.
fn number_order(x: f64, y: f64) -> Ordering {
    if x > y {
        Ordering::Greater
    } else if x < y {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

/// The first tip at or after `value`. The same bisection as before, so the
/// result is unchanged even when a NaN coordinate breaks the order.
fn first_tip(tips: &[RunTip<'_>], value: f64) -> usize {
    let mut lo = 0;
    let mut n = tips.len();
    while lo < n {
        let mid = lo + (n - lo) / 2;
        if tips[mid].coordinate < value {
            lo = mid + 1;
        } else {
            n = mid;
        }
    }
    lo
}

// Bit 0 marks a tee at the start and bit 1 at the end. Scan the narrower axis
// of each main segment so drawing a network does not compare every pair of runs.

/// One mask per run, and the number of tees on host runs. `None` is a run
/// that takes no part, such as one on another level.
fn tee_mask(lines: &[Option<RunLine<'_>>]) -> (Vec<u8>, i32) {
    let mut mask = vec![0u8; lines.len()];
    let mut tees = 0;
    if lines.len() < 2 {
        return (mask, tees);
    }
    let mut tips: Vec<RunTip<'_>> = Vec::with_capacity(lines.len() * 2);
    for (i, line) in lines.iter().enumerate() {
        let Some(line) = line else { continue };
        for k in 0..2 {
            if line.open[k] {
                tips.push(RunTip {
                    i,
                    bit: 1 << k,
                    level: line.level,
                    system: line.system,
                    q: line.pts[if k != 0 { line.pts.len() - 1 } else { 0 }],
                    coordinate: 0.0,
                });
            }
        }
    }
    for upright in [false, true] {
        if tips.is_empty() {
            break;
        }
        for tip in &mut tips {
            tip.coordinate = if upright { tip.q.y } else { tip.q.x };
        }
        crt_sort(&mut tips, |a, b| number_order(a.coordinate, b.coordinate));
        for (i, line) in lines.iter().enumerate() {
            let Some(line) = line else { continue };
            let start = line.pts[0];
            let end = line.pts[line.pts.len() - 1];
            for leg in line.pts.windows(2) {
                let (a, b) = (leg[0], leg[1]);
                if (fabs(a.x - b.x) > fabs(a.y - b.y)) != upright {
                    continue;
                }
                let x = if upright { a.y } else { a.x };
                let y = if upright { b.y } else { b.x };
                let mut k = first_tip(&tips, fmin(x, y) - 0.5);
                while k < tips.len() && tips[k].coordinate <= fmax(x, y) + 0.5 {
                    let t = tips[k];
                    k += 1;
                    if i == t.i
                        || (mask[t.i] & t.bit) != 0
                        || line.system != t.system
                        || line.level != t.level
                    {
                        continue;
                    }
                    if dist(t.q, start) > 0.5
                        && dist(t.q, end) > 0.5
                        && dist(t.q, closest(t.q, a, b)) <= 0.5
                    {
                        mask[t.i] |= t.bit;
                        if line.host {
                            tees += 1;
                        }
                    }
                }
            }
        }
    }
    (mask, tees)
}

/// Build a mask in drawing order. Excluded levels still occupy their
/// original indices, so the renderer and the estimate share one layout.
pub(crate) fn run_connections(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    host: PlanRef<'_>,
) -> (Vec<u8>, i32) {
    let runs = plan.field(c"mepRuns");
    if runs.count() < 2 {
        return (vec![0; runs.count() as usize], 0);
    }
    let lines: Vec<_> = runs
        .children()
        .map(|run| {
            let pts = run.field(c"pts");
            if pts.count() < 2 || level.is_some_and(|name| !run.is(c"levelId", name)) {
                return None;
            }
            Some(RunLine {
                level: run.text(c"levelId"),
                system: run_definition(lib, run).text(c"system"),
                pts: pts.children().map(PlanRef::xy).collect(),
                open: [
                    run.field(c"riseStart").is_null(),
                    run.field(c"riseEnd").is_null(),
                ],
                host: run.same_node(host),
            })
        })
        .collect();
    tee_mask(&lines)
}

/// # Safety
/// The drawing and catalog are readable. Level is null or terminated.
/// The caller releases the mask with free. It has one byte per run.
#[no_mangle]
pub unsafe extern "C" fn run_junctions(p: *mut Json, level: *mut i8) -> *mut u8 {
    // SAFETY: all tree and name borrows end before allocating native storage.
    let (mask, _) = unsafe {
        run_connections(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
            PlanRef::empty(),
        )
    };
    // SAFETY: the destination is fresh, and has one byte for each entry.
    let out = unsafe { resize(null_mut(), mask.len()) }.cast::<u8>();
    if !out.is_null() && !mask.is_empty() {
        unsafe { std::ptr::copy_nonoverlapping(mask.as_ptr(), out, mask.len()) };
    }
    out
}

/// # Safety
/// The drawing and active catalog must be readable. The run pointer is
/// compared to live entries before any of its fields are accessed.
#[no_mangle]
pub unsafe extern "C" fn run_tees(p: *mut Json, o: *mut Json) -> i32 {
    // SAFETY: the query reads the drawing and catalog without editing either.
    let (drawing, lib) = unsafe {
        (
            PlanRef::from_raw(p),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let runs = drawing.field(c"mepRuns");
    let Some(index) = runs.child_index(o) else {
        return 0;
    };
    let level = runs.at(index).text(c"levelId");
    let (mask, _) = run_connections(lib, drawing, Some(level), PlanRef::empty());
    mask.get(index as usize)
        .copied()
        .map_or(0, |bits| tee_count(bits))
}

unsafe fn rectangular_leg(s: *mut Scene, a: V3, b: V3, side: V3, w: f64, h: f64, rgb: u32) {
    let dir: V3 = normalized(plus(b, times(a, -1i32 as f64)));
    let mut x: V3 = side;
    let y: V3 = times(normal3(dir, x), h * 0.5f64);
    x = times(x, w * 0.5f64);
    let v0: V3 = plus(x, y);
    let v1: V3 = plus(x, times(y, -1i32 as f64));
    let mut shift: [V3; 4] = [v0, v1, times(v0, -1i32 as f64), times(v1, -1i32 as f64)];
    let mut lo: [V3; 4] = [V3::default(); 4];
    let mut hi: [V3; 4] = [V3::default(); 4];
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                lo[k as usize] = plus(a, shift[k as usize]);
                hi[k as usize] = plus(b, shift[k as usize]);
            }
            k += 1;
        }
    }
    model_quad(s, lo[0], lo[1], lo[2], lo[3], rgb);
    model_quad(s, hi[3], hi[2], hi[1], hi[0], rgb);
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let j: i32 = (k + 1) % 4;
                model_quad(
                    s,
                    lo[k as usize],
                    hi[k as usize],
                    hi[j as usize],
                    lo[j as usize],
                    rgb,
                );
            }
            k += 1;
        }
    }
}

/// The direction of leg `i`, which needs a point after it.
fn run_direction(path: &[V3], i: usize) -> V3 {
    normalized(plus(path[i + 1], times(path[i], -1.0)))
}

unsafe fn duct_legs(s: *mut Scene, path: &[V3], w: f64, h: f64, rgb: u32) {
    let n = path.len();
    {
        let mut i: usize = 0;
        while i + 1 < n {
            {
                let d: V3 = run_direction(path, i);
                let prior: V3 = if i != 0 {
                    run_direction(path, i - 1)
                } else {
                    d
                };
                let next: V3 = if i + 2 < n {
                    run_direction(path, i + 1)
                } else {
                    d
                };
                let vertical: bool = fabs(d.y) > 0.9999f64;
                let horizontal: V3 = (if (vertical as i32) != 0 {
                    (if fabs(prior.y) < 0.9999f64 {
                        prior
                    } else {
                        next
                    })
                } else {
                    d
                });
                let side: V3 = if fabs(horizontal.y) > 0.9999f64 {
                    V3 {
                        x: 0.0f64,
                        y: 0.0f64,
                        z: 1.0f64,
                    }
                } else {
                    normalized(normal3(
                        horizontal,
                        V3 {
                            x: 0.0f64,
                            y: 1.0f64,
                            z: 0.0f64,
                        },
                    ))
                };
                let before: f64 = if (vertical as i32) != 0 || fabs(prior.y) > 0.9999f64 {
                    (h / 2.0f64)
                } else {
                    (w / 2.0f64)
                };
                let after: f64 = if (vertical as i32) != 0 || fabs(next.y) > 0.9999f64 {
                    (h / 2.0f64)
                } else {
                    (w / 2.0f64)
                };
                let a: V3 = if i != 0 {
                    plus(path[i], times(d, -before))
                } else {
                    path[i]
                };
                let b: V3 = if i + 2 < n {
                    plus(path[i + 1], times(d, after))
                } else {
                    path[i + 1]
                };
                rectangular_leg(s, a, b, side, w, h, rgb);
            }
            i += 1;
        }
    }
}

unsafe fn run_fitting(s: *mut Scene, center: V3, r: f64, sides: i32, rgb: u32) {
    let bands: i32 = sides / 2;
    let mut ring: [[V3; 16]; 2] = [[V3::default(); 16]; 2];
    {
        let mut i: i32 = 0;
        'cycle1: while i <= bands {
            {
                let a: f64 = 3.141592653589793f64 * ((i as f64) / (bands as f64) - 0.5f64);
                let z: f64 = r * sin(a);
                let radius: f64 = r * cos(a);
                let lower: *mut V3 =
                    (&raw mut ring as *mut [V3; 16]).offset(((i + 1) % 2) as isize) as *mut V3;
                let upper: *mut V3 =
                    (&raw mut ring as *mut [V3; 16]).offset((i % 2) as isize) as *mut V3;
                {
                    let mut k: i32 = 0;
                    while k < sides {
                        {
                            let angle: f64 =
                                (2.0f64 * 3.141592653589793f64 * (k as f64)) / (sides as f64);
                            (*upper.offset(k as isize)) = plus(
                                center,
                                V3 {
                                    x: radius * cos(angle),
                                    y: z,
                                    z: radius * sin(angle),
                                },
                            );
                        }
                        k += 1;
                    }
                }
                if i == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < sides {
                        {
                            let j: i32 = (k + 1) % sides;
                            if i < bands {
                                (*s).triangle.emit(
                                    (*s).user,
                                    *lower.offset(k as isize),
                                    *upper.offset(k as isize),
                                    *upper.offset(j as isize),
                                    rgb,
                                );
                            }
                            if i > 1 {
                                (*s).triangle.emit(
                                    (*s).user,
                                    *lower.offset(k as isize),
                                    *upper.offset(j as isize),
                                    *lower.offset(j as isize),
                                    rgb,
                                );
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn round_legs(s: *mut Scene, path: &[V3], radius: f64, duct: bool, rgb: u32) {
    let n = path.len();
    let sides: i32 = if (duct as i32) != 0 {
        16
    } else {
        (if radius > 1.0f64 { 12 } else { 10 })
    };
    {
        let mut i: usize = 1;
        while i < n {
            {
                let axis: V3 = run_direction(path, i - 1);
                let a: V3 = path[i - 1];
                let b: V3 = path[i];
                let u: V3 = normalized(normal3(
                    axis,
                    if fabs(axis.y) < 0.8f64 {
                        V3 {
                            x: 0.0f64,
                            y: 1.0f64,
                            z: 0.0f64,
                        }
                    } else {
                        V3 {
                            x: 1.0f64,
                            y: 0.0f64,
                            z: 0.0f64,
                        }
                    },
                ));
                let v0: V3 = normal3(axis, u);
                let mut prev: V3 = times(u, radius);
                {
                    let mut j: i32 = 1;
                    while j <= sides {
                        {
                            let angle: f64 =
                                (2.0f64 * 3.141592653589793f64 * (j as f64)) / (sides as f64);
                            let next: V3 = plus(
                                times(u, radius * cos(angle)),
                                times(v0, radius * sin(angle)),
                            );
                            model_quad(
                                s,
                                plus(a, prev),
                                plus(a, next),
                                plus(b, next),
                                plus(b, prev),
                                rgb,
                            );
                            prev = next;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: usize = 0;
        while i < n {
            {
                let end: bool = i == 0 || i + 1 == n;
                if !duct || !end {
                    run_fitting(
                        s,
                        path[i],
                        if (duct as i32) != 0 || (end as i32) != 0 {
                            radius
                        } else {
                            (radius * 1.18f64)
                        },
                        sides,
                        rgb,
                    );
                }
            }
            i += 1;
        }
    }
}

/// # Safety
/// The scene must be writable and own its material book. The plan, run
/// and catalog remain readable during the geometry and material lookups.
#[no_mangle]
pub unsafe extern "C" fn run_model(s: *mut Scene, o: *mut Json, overlay: bool) {
    if s.is_null() || o.is_null() {
        return;
    }
    // SAFETY: these trees are distinct from the mutable output book.
    let (lookup, item) = unsafe {
        (
            SurfaceLookup::read((*s).lib, (*s).plan),
            PlanRef::from_raw(o),
        )
    };
    let path = run_path(lookup.plan, item);
    if path.len() < 2 {
        return;
    }
    let lib = lookup.loaded;
    let duct = is_duct(lib, item);
    let slot = if duct { c"duct" } else { c"pipe" };
    let base = lookup.default_for(item, slot);
    let fallback =
        parse_color(run_definition(lib, item).text(c"color").to_bytes(), true).unwrap_or(0x666666);
    let width = outside_width(lib, item);
    let rect = duct && has_rectangular_section(item);
    let height = item.number(c"ductHeight", 8.);
    // SAFETY: append only to scene-owned output. The slot and its default
    // remain live across material selection. No output borrows the path.
    let mut ink = unsafe {
        surface_finish(
            s,
            o,
            slot.as_ptr().cast_mut(),
            base.as_ptr().cast_mut(),
            fallback,
        )
    };
    if overlay {
        ink = 0x10000000 | if ink & 0x40000000 != 0 { ink } else { fallback };
    }
    if rect {
        unsafe { duct_legs(s, &path, width, height, ink) };
    } else {
        let halo = overlay && !duct;
        let radius = if halo {
            fmax(1.6, width * 0.5)
        } else {
            width * 0.5
        };
        if halo {
            unsafe { round_legs(s, &path, radius + 0.6, false, ink | 0x08000000) };
        }
        unsafe { round_legs(s, &path, radius, duct, ink) };
    }
}

/* Pipe and duct tools use the same sketch editor as open trim paths. */

pub(crate) fn run_kind(cmd: i32) -> &'static CStr {
    match cmd {
        COLD => c"cold",
        HOT => c"hot",
        DRAIN => c"drain",
        PIPE_VENT => c"vent",
        PIPE_GAS => c"gas",
        DUCT => c"supply-duct",
        DUCT_RETURN => c"return-duct",
        DUCT_FLEX => c"flex-duct",
        _ => c"",
    }
}

#[no_mangle]
pub extern "C" fn mep_tool_kind(cmd: i32) -> *mut i8 {
    run_kind(cmd).as_ptr().cast_mut()
}

fn guide_point(from: V, raw: V, diagonal: bool, grid: f64) -> V {
    let delta: V = sub(raw, from);
    if diagonal {
        let a: f64 = floor((atan2(delta.y, delta.x) * 4.0f64) / 3.141592653589793f64 + 0.5f64)
            * 3.141592653589793f64
            * 0.25f64;
        let u: V = v(round(cos(a)), round(sin(a)));
        if u.x != 0.0 && u.y != 0.0 {
            return add(
                from,
                mul(u, grid * floor((dot(delta, u) * 0.5f64) / grid + 0.5f64)),
            );
        }
    }
    if fabs(delta.x) >= fabs(delta.y) {
        return v(from.x + grid * floor(delta.x / grid + 0.5f64), from.y);
    }
    return v(from.x, from.y + grid * floor(delta.y / grid + 0.5f64));
}

#[derive(Default)]
struct Target {
    raw: V,
    q: V,
    base: V,
    vertex: V,
    aligned: V,
    segment: V,
    nearest: f64,
    align_distance: f64,
    segment_distance: f64,
    horizontal: bool,
    guided: bool,
    axis: bool,
    key: CString,
}

struct RunSnap {
    point: V,
    hit: bool,
    key: CString,
}

impl Target {
    fn point(&mut self, q: V, key: &CStr) {
        let distance = dist(q, self.raw);
        if distance < self.nearest {
            self.nearest = distance;
            self.vertex = q;
            self.key = bounded_label(&[key], 255);
        }
        if !self.guided || !self.axis {
            return;
        }
        let d = if self.horizontal {
            q.x - self.q.x
        } else {
            q.y - self.q.y
        }
        .abs();
        if d < self.align_distance {
            self.align_distance = d;
            self.aligned = if self.horizontal {
                v(q.x, self.base.y)
            } else {
                v(self.base.x, q.y)
            };
        }
    }

    fn line(&mut self, a: V, b: V) {
        let (point, distance) = if !self.guided {
            let q = closest(self.raw, a, b);
            (q, dist(q, self.raw))
        } else {
            let u = unit(sub(self.q, self.base));
            let segment = sub(b, a);
            let diff = sub(a, self.base);
            let den = cross(u, segment);
            if den.abs() < 1e-9 {
                return;
            }
            let k = cross(diff, u) / den;
            let t = cross(diff, segment) / den;
            if k < -1e-9 || k > 1. + 1e-9 || t < 0.5 {
                return;
            }
            let q = add(self.base, mul(u, t));
            (q, dist(q, self.q))
        };
        if distance < self.segment_distance {
            self.segment_distance = distance;
            self.segment = v(round(point.x * 100.) / 100., round(point.y * 100.) / 100.);
        }
    }

    fn finish(self, tol: f64) -> RunSnap {
        if self.nearest < tol {
            return RunSnap {
                point: self.vertex,
                hit: true,
                key: self.key,
            };
        }
        let (point, hit) = if self.guided && dist(self.base, self.q) < 1e-6 {
            (self.q, false)
        } else if self.segment_distance < tol {
            (self.segment, true)
        } else if self.align_distance < tol {
            (self.aligned, true)
        } else {
            (self.q, false)
        };
        RunSnap {
            point,
            hit,
            key: CString::default(),
        }
    }
}

pub(crate) struct RunDrawing<'a> {
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    prefs: PlanRef<'a>,
}

impl<'a> RunDrawing<'a> {
    pub(crate) fn new(lib: PlanRef<'a>, plan: PlanRef<'a>, prefs: PlanRef<'a>) -> Self {
        Self { lib, plan, prefs }
    }

    /// A preview always owns its points, including after a failed snap.
    pub(crate) fn dragged(
        &self,
        item: PlanRef<'_>,
        drag: ShapeDrag,
        suppress: bool,
    ) -> Option<json::Owned> {
        let mut draft = item.duplicate()?;
        if drag.handle < 100 {
            ItemTransform::resolve(self.lib, self.plan, item).apply(
                draft.edit(),
                Transform {
                    delta: sub(drag.dest, drag.start),
                    ..Default::default()
                },
            );
        } else {
            let tolerance = clamp(8. / fmax(drag.zoom, 0.01), 0.1, 48.);
            let edit = self.handle(
                item,
                drag.handle,
                drag.start,
                drag.dest,
                drag.ctrl,
                tolerance,
                suppress,
            )?;
            if !commit_handle(draft.edit(), edit.index, edit.leg, edit.dest, &edit.key) {
                return None;
            }
        }
        Some(draft)
    }

    fn grid(&self) -> f64 {
        let default = if plan_units(self.plan) >= MM {
            10. / 25.4
        } else {
            1.
        };
        clamp(self.prefs.number(c"grid", default), 0.001, 12000.)
    }

    fn snap(
        &self,
        level: &CStr,
        kind: &CStr,
        raw: V,
        tol: f64,
        except: PlanRef<'_>,
        guide: Option<(V, bool)>,
    ) -> RunSnap {
        let mut target = Target {
            raw,
            q: raw,
            nearest: tol,
            align_distance: tol,
            segment_distance: tol,
            guided: guide.is_some(),
            ..Default::default()
        };
        if let Some((from, diagonal)) = guide {
            let grid = if self.prefs.option(c"gridSnaps", true) {
                self.grid()
            } else {
                0.001
            };
            target.base = from;
            target.q = guide_point(from, raw, diagonal, grid);
            target.horizontal = (target.q.y - from.y).abs() < 1e-8;
            target.axis = target.horizontal || (target.q.x - from.x).abs() < 1e-8;
        }
        let system = self
            .lib
            .field(c"mep")
            .field(c"kinds")
            .field(kind)
            .text(c"system");
        for run in self.plan.field(c"mepRuns").children() {
            if run.same_node(except)
                || !run.is(c"levelId", level)
                || !run_definition(self.lib, run).is(c"system", system)
            {
                continue;
            }
            let mut previous = None;
            for row in run.field(c"pts").children() {
                let point = row.xy();
                target.point(point, c"");
                if let Some(prev) = previous {
                    target.line(prev, point);
                }
                previous = Some(point);
            }
        }
        for item in self
            .plan
            .field(c"objects")
            .children()
            .filter(|o| o.is(c"levelId", level))
        {
            let delta = sub(item.xy(), raw);
            let reach = tol + length(v(item.num(c"depth"), item.num(c"width"))) + 6.;
            let distance = if !target.guided || !target.axis {
                length(delta)
            } else if target.horizontal {
                delta.x.abs()
            } else {
                delta.y.abs()
            };
            if distance > reach {
                continue;
            }
            let ports = fixture_ports(self.lib, self.plan, item);
            for port in &ports {
                if port.system == system {
                    target.point(port.point, &port.id);
                }
            }
            if ports.is_empty() && !catalog_definition(self.lib, item).field(c"mep").is_null() {
                target.point(item.xy(), c"");
            }
        }
        target.finish(tol)
    }

    fn handle(
        &self,
        item: PlanRef<'_>,
        handle: i32,
        from: V,
        to: V,
        free_move: bool,
        tolerance: f64,
        suppress: bool,
    ) -> Option<HandleMove> {
        if handle < 100
            || !(from.x + from.y + to.x + to.y).is_finite()
            || run_definition(self.lib, item).is_null()
        {
            return None;
        }
        let index = (handle - 100) / 2;
        let leg = (handle & 1) != 0;
        let points = item.field(c"pts");
        let last = points.count() - 1;
        if points.kind() != ARRAY || last < 1 || index > last - i32::from(leg) {
            return None;
        }
        let grid = self.grid();
        let snap = !free_move && self.prefs.option(c"gridSnaps", true);
        let a = points.at(index).xy();
        let mut dest = to;
        let mut key = CString::default();
        if leg {
            let b = points.at(index + 1).xy();
            let normal = perp(unit(sub(b, a)));
            let mut step = dot(normal, sub(to, from));
            if snap {
                step = grid * floor(step / grid + 0.5);
            }
            if step.abs() < 0.001 {
                return None;
            }
            dest = add(a, mul(normal, step));
        } else {
            let hit = (!suppress && self.prefs.option(c"objectSnaps", true)).then(|| {
                let source = self.plan.field(c"mepRuns").find_id(item.id());
                self.snap(
                    item.text(c"levelId"),
                    item.text(c"kind"),
                    to,
                    tolerance,
                    source,
                    None,
                )
            });
            if let Some(hit) = hit.filter(|hit| hit.hit) {
                dest = hit.point;
                key = hit.key;
            } else if !free_move {
                if snap {
                    dest = mul(v(round(to.x / grid), round(to.y / grid)), grid);
                }
                for neighbor in [index - 1, index + 1] {
                    if !(0..=last).contains(&neighbor) {
                        continue;
                    }
                    let other = points.at(neighbor).xy();
                    if (dest.x - other.x).abs() < tolerance {
                        dest.x = other.x;
                    }
                    if (dest.y - other.y).abs() < tolerance {
                        dest.y = other.y;
                    }
                }
            }
        }
        Some(HandleMove {
            index,
            leg,
            dest,
            key,
        })
    }
}

struct HandleMove {
    index: i32,
    leg: bool,
    dest: V,
    key: CString,
}

impl<'a> RunDrawing<'a> {
    /// # Safety
    /// Keep the drawing, active scene and preferences readable throughout
    /// this borrow. End the borrow before editing or calling the UI.
    unsafe fn read(p: *mut Json) -> Self {
        // SAFETY: the caller pins all three roots on this thread.
        unsafe {
            Self {
                plan: PlanRef::from_raw(p),
                lib: PlanRef::from_raw(scene_library().data),
                prefs: PlanRef::from_raw(app().prefs.get()),
            }
        }
    }
}

/// # Safety
/// Call on the editor thread with a readable drawing and terminated
/// names. The point is initialized and writable and the key has 256
/// writable bytes. The optional excluded item is used only as an identity.
#[no_mangle]
pub unsafe extern "C" fn run_snap(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    q: *mut V,
    tol: f64,
    key: *mut i8,
    except: *mut Json,
) -> bool {
    if level.is_null() || kind.is_null() || q.is_null() || key.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: read all inputs before writing either output.
    let hit = unsafe {
        let drawing = RunDrawing::read(p);
        let except = drawing.plan.field(c"mepRuns").resolve_child(except);
        drawing.snap(
            CStr::from_ptr(level),
            CStr::from_ptr(kind),
            q.read(),
            tol,
            except,
            None,
        )
    };
    // SAFETY: the independent result caps the key at 255 bytes plus NUL.
    unsafe {
        std::ptr::copy_nonoverlapping(hit.key.as_ptr(), key, hit.key.count_bytes() + 1);
        q.write(hit.point);
    }
    hit.hit
}

/// # Safety
/// The item must be editable on the editor thread. It may be either
/// a live drawing item or an independent drag preview.
#[no_mangle]
pub unsafe extern "C" fn edit_run_handle(
    o: *mut Json,
    handle: i32,
    from: V,
    to: V,
    free_move: bool,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let tol = clamp(8. / fmax(tool_zoom(), 0.01), 0.1, 48.);
    // SAFETY: the query finishes before obtaining the exclusive draft.
    let Some(edit) = (unsafe {
        RunDrawing::read(plan()).handle(
            PlanRef::from_raw(o),
            handle,
            from,
            to,
            free_move,
            tol,
            keydown(83),
        )
    }) else {
        return false;
    };
    commit_handle(
        unsafe { PlanEdit::from_raw(o) },
        edit.index,
        edit.leg,
        edit.dest,
        &edit.key,
    )
}

fn commit_handle(mut run: PlanEdit<'_>, i: i32, leg: bool, dest: V, key: &CStr) -> bool {
    let rows = run.view().field(c"pts");
    let last = rows.count() - 1;
    if rows.kind() != ARRAY || last < 1 || i < 0 || i > last - i32::from(leg) {
        return false;
    }
    let Some(mut draft) = rows.duplicate() else {
        return false;
    };
    draft.edit().at(i).set_xy(dest);
    if leg {
        let moved = add(rows.at(i + 1).xy(), sub(dest, rows.at(i).xy()));
        draft.edit().at(i + 1).set_xy(moved);
    }
    clean_run(draft.edit());
    if draft.view().count() < 2 {
        return false;
    }
    run.replace(c"pts", draft);
    for (field, moved) in [(c"startAt", i == 0), (c"endAt", i + i32::from(leg) == last)] {
        if moved {
            if key.is_empty() {
                run.unset(field);
            } else {
                run.set_text(field, key);
            }
        }
    }
    true
}

fn same_spec(lib: PlanRef<'_>, run: PlanRef<'_>, spec: PlanRef<'_>) -> bool {
    let rectangular = |item| is_duct(lib, item) && has_rectangular_section(item);
    if !run.is(c"kind", spec.text(c"kind"))
        || !run.is(c"elevation", spec.text(c"elevation"))
        || pipe_material_spec(lib, run).id() != pipe_material_spec(lib, spec).id()
        || rectangular(run) != rectangular(spec)
        || (run.is(c"elevation", c"custom")
            && (run.number(c"z", 48.) - spec.number(c"z", 48.)).abs() > 0.001)
        || (run.is(c"kind", c"drain") && (run.num(c"slope") - spec.num(c"slope")).abs() > 1e-6)
    {
        return false;
    }
    if rectangular(run) {
        (outside_width(lib, run) - outside_width(lib, spec)).abs() < 0.001
            && (run.num(c"ductHeight") - spec.num(c"ductHeight")).abs() < 0.001
    } else {
        (run.num(c"size") - spec.num(c"size")).abs() < 1e-6
    }
}

fn append_run_point(mut points: PlanEdit<'_>, p: V, shift: bool, ctrl: bool, key: &CStr) {
    let n = points.view().count();
    if n > 2045 || points.view().kind() != ARRAY {
        return;
    }
    if n > 0 {
        let prev = points.view().at(n - 1);
        let a = prev.xy();
        let d = sub(p, a);
        if length(d) < 0.05 {
            return;
        }
        let (dx, dy) = (d.x.abs(), d.y.abs());
        if !ctrl && dx > 0.01 && dy > 0.01 {
            let elbow = if shift {
                ((dx - dy).abs() > 0.01).then(|| {
                    if dx > dy {
                        v(p.x - copysign(dy, d.x), a.y)
                    } else {
                        v(a.x, p.y - copysign(dx, d.y))
                    }
                })
            } else {
                let dir = if n > 1 {
                    sub(a, points.view().at(n - 2).xy())
                } else if !prev.field(c"direction").is_null() {
                    prev.field(c"direction").xy()
                } else {
                    d
                };
                Some(if dir.x.abs() >= dir.y.abs() {
                    v(p.x, a.y)
                } else {
                    v(a.x, p.y)
                })
            };
            if let Some(elbow) = elbow {
                points.append_owned(owned_point(elbow));
            }
        }
    }
    let mut tip = owned_point(p);
    if !key.is_empty() {
        tip.edit().set_text(c"attachment", key);
    }
    points.append_owned(tip);
}

fn join_points(
    existing: PlanRef<'_>,
    extension: PlanRef<'_>,
    prepend: bool,
) -> Option<json::Owned> {
    if extension.count() < 2 || existing.kind() != ARRAY || extension.kind() != ARRAY {
        return None;
    }
    let mut result = json::Owned::empty_array();
    let mut points = result.edit();
    let extra = 1..extension.count();
    if prepend {
        for i in extra.clone().rev() {
            points.append_owned(extension.at(i).duplicate()?);
        }
    }
    for row in existing.children() {
        points.append_owned(row.duplicate()?);
    }
    if !prepend {
        for i in extra {
            points.append_owned(extension.at(i).duplicate()?);
        }
    }
    clean_run(points);
    (result.view().count() >= 2).then_some(result)
}

/// # Safety
/// The active drawing and sketch belong to this editor thread. No other
/// code may edit the sketch while adding the point.
#[no_mangle]
pub unsafe extern "C" fn run_point(p: V, shift: bool, ctrl: bool) {
    if !on_editor_thread() {
        return;
    }
    let hit = if ctrl {
        RunSnap {
            point: p,
            hit: false,
            key: CString::default(),
        }
    } else {
        // SAFETY: read the drawing before borrowing the independent sketch.
        {
            let drawing = unsafe { RunDrawing::read(plan()) };
            drawing.snap(
                drawing.plan.field(c"levels").at(app().level.get()).id(),
                run_kind(app().variant.get()),
                p,
                clamp(9. / tool_zoom(), 0.5, 12.),
                PlanRef::empty(),
                None,
            )
        }
    };
    if app().sketch.get().is_null() {
        app().sketch.set(json::Owned::empty_array().into_raw());
    }
    append_run_point(
        unsafe { PlanEdit::from_raw(app().sketch.get()) },
        hit.point,
        shift,
        ctrl,
        &hit.key,
    );
    app().start.set(hit.point);
    unsafe { redraw() };
}

fn matching_end(
    lib: PlanRef<'_>,
    runs: PlanRef<'_>,
    level: &CStr,
    pos: V,
    spec: PlanRef<'_>,
    locked: impl Fn(PlanRef<'_>) -> bool,
) -> Option<(i32, bool)> {
    for i in 0..runs.count() {
        let run = runs.at(i);
        if !run.is(c"levelId", level)
            || run.flag(c"auto")
            || locked(run)
            || !same_spec(lib, run, spec)
        {
            continue;
        }
        let pts = run.field(c"pts");
        if pts.count() < 2 {
            continue;
        }
        for (start, index, rise, at) in [
            (false, pts.count() - 1, c"riseEnd", c"endAt"),
            (true, 0, c"riseStart", c"startAt"),
        ] {
            if dist(pos, pts.at(index).xy()) < 0.5
                && run.field(rise).is_null()
                && run.field(at).is_null()
            {
                return Some((i, start));
            }
        }
    }
    None
}

fn run_anchor(mut point: PlanEdit<'_>, run: PlanRef<'_>, start: bool) {
    let pts = run.field(c"pts");
    let n = pts.count();
    if n < 2 {
        return;
    }
    let anchor = pts.at(if start { 0 } else { n - 1 }).xy();
    let prev = pts.at(if start { 1 } else { n - 2 }).xy();
    point.set_xy(anchor);
    point.set_point(c"direction", sub(anchor, prev));
    point.set_text(c"continue", run.id());
    point.set_flag(c"first", start);
}

fn continued_run(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: &CStr,
    kind: &CStr,
    first: PlanRef<'_>,
    locked: impl Fn(PlanRef<'_>) -> bool,
) -> Result<Option<(i32, bool)>, ()> {
    let runs = plan.field(c"mepRuns");
    if !first.field(c"continue").is_null() {
        let index = (0..runs.count())
            .find(|&i| runs.at(i).is(c"id", first.text(c"continue")))
            .ok_or(())?;
        let run = runs.at(index);
        let pts = run.field(c"pts");
        let start = first.flag(c"first");
        if !run.is(c"levelId", level)
            || locked(run)
            || !run.is(c"kind", kind)
            || pts.count() < 2
            || dist(
                first.xy(),
                pts.at(if start { 0 } else { pts.count() - 1 }).xy(),
            ) > 0.01
        {
            return Err(());
        }
        return Ok(Some((index, start)));
    }
    if !first.text(c"attachment").is_empty() {
        return Ok(None);
    }
    let spec = run_spec(lib, plan, kind, false);
    Ok(matching_end(
        lib,
        runs,
        level,
        first.xy(),
        spec.view(),
        locked,
    ))
}

// A run is added to the drawing only after its complete, independent
// draft has been prepared. Continuing a run keeps the same object.
fn install_points_in(
    plan: &mut PlanEdit<'_>,
    lib: PlanRef<'_>,
    level: &CStr,
    kind: &CStr,
    mut pts: PlanEdit<'_>,
    continuation: Option<(i32, bool)>,
) -> Option<i32> {
    let n = pts.view().count();
    if n < 2 {
        return None;
    }
    let first = bounded_label(&[pts.view().at(0).text(c"attachment")], 255);
    let last = bounded_label(&[pts.view().at(n - 1).text(c"attachment")], 255);
    for i in 0..n {
        let mut row = pts.at(i);
        for key in [c"attachment", c"continue", c"first", c"direction"] {
            row.unset(key);
        }
    }
    if let Some((index, start)) = continuation {
        let mut run = plan.field(c"mepRuns").into_at(index);
        let joined = join_points(run.view().field(c"pts"), pts.view(), start)?;
        run.replace(c"pts", joined);
        let field = if start { c"startAt" } else { c"endAt" };
        run.unset(field);
        if !last.is_empty() {
            run.set_text(field, &last);
        }
        return Some(index);
    }
    let mut run = prepare_run(lib, plan.view(), level, kind, pts.view(), false)?;
    if !first.is_empty() {
        run.edit().set_text(c"startAt", &first);
    }
    if !last.is_empty() {
        run.edit().set_text(c"endAt", &last);
    }
    append_prepared_run(plan, run)
}

fn append_prepared_run(plan: &mut PlanEdit<'_>, run: json::Owned) -> Option<i32> {
    if plan.view().field(c"mepRuns").is_null() {
        plan.replace(c"mepRuns", json::Owned::empty_array());
    }
    let mut rows = plan.field(c"mepRuns");
    let index = rows.view().count();
    rows.append_owned(run).then_some(index)
}

/// # Safety
/// The caller has detached the editable sketch from the active drawing.
/// Layer queries here read the same editor plan without calling its UI.
unsafe fn run_install(sketch: PlanEdit<'_>, keep: bool) {
    if sketch.view().count() < 2 {
        return;
    }
    let editor = app();
    let p = plan();
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    let level = drawing
        .field(c"levels")
        .at(editor.level.get())
        .id()
        .to_owned();
    let kind = run_kind(editor.variant.get());
    let continuation = continued_run(lib, drawing, &level, kind, sketch.view().at(0), |row| {
        group_locked(lib, drawing, c"mepRuns", row)
    });
    let Ok(continuation) = continuation else {
        unsafe { cancel_drag() };
        return;
    };
    let prepend = continuation.is_some_and(|(_, start)| start);
    let last = sketch.view().at(sketch.view().count() - 1).xy();
    // SAFETY: the read used to resolve the target has ended. No callback
    // can change the plan before the index is resolved and updated.
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = install_points_in(&mut plan, lib, &level, kind, sketch, continuation) else {
        return;
    };
    let mut run = plan.field(c"mepRuns").into_at(index);
    if keep {
        let mut anchor = owned_point(last);
        run_anchor(anchor.edit(), run.view(), prepend);
        let point = anchor.view().xy();
        let mut next = json::Owned::empty_array();
        next.edit().append_owned(anchor);
        app().sketch.set(next.into_raw());
        app().start.set(point);
        app().snapped.set(point);
        app().end.set(point);
    }
    let target = run.as_mut_ptr();
    // SAFETY: only the live identity is passed on. No tree view is
    // inspected after the selection and change callbacks start.
    unsafe {
        select_one(target);
        app().clear_typed();
        changed(true);
    }
}

unsafe extern "C" fn finish_run(pts: *mut Json) {
    unsafe { run_install(PlanEdit::from_raw(pts), false) };
}

#[no_mangle]
pub extern "C" fn run_drawing() -> bool {
    editor_available()
        && app()
            .sketch_done
            .get()
            .is_some_and(|done| std::ptr::fn_addr_eq(done, finish_run as SketchDone))
        && app().view.get() == PLAN_VIEW
        && !run_kind(app().variant.get()).is_empty()
        && app().edit_mode.get() == 0
}

/// # Safety
/// The editor owns the active drawing and sketch. No UI calls may
/// replace them while computing the snap.
unsafe fn run_cursor(raw: V, shift: bool, ctrl: bool) -> RunSnap {
    let suppress = keydown(83);
    let tolerance = clamp(8. / fmax(tool_zoom(), 0.01), 0.1, 48.);
    // SAFETY: return only the result and scalar preferences. Do not keep
    // an editor borrow across the fallback snap operation.
    let (mut hit, first, show) = unsafe {
        let drawing = RunDrawing::read(plan());
        let origin = PlanRef::from_raw(app().sketch.get()).at(0);
        let tol = if drawing.prefs.option(c"objectSnaps", true) && !suppress {
            tolerance
        } else {
            0.
        };
        let guide = (!origin.is_null() && !ctrl).then(|| (origin.xy(), shift));
        let result = drawing.snap(
            drawing.plan.field(c"levels").at(app().level.get()).id(),
            run_kind(app().variant.get()),
            raw,
            tol,
            PlanRef::empty(),
            guide,
        );
        (
            result,
            origin.is_null(),
            drawing.prefs.option(c"showSnap", true),
        )
    };
    if !hit.hit && first && !ctrl {
        hit.point = unsafe { snap_position(raw, false, false, suppress, false) };
    }
    app().snapped.set(hit.point);
    app()
        .snap_active
        .set(show && (hit.hit || dist(raw, hit.point) > 0.001));
    app().snap_kind.set(SNAP_END);
    app().end.set(hit.point);
    hit
}

#[no_mangle]
pub unsafe extern "C" fn run_motion(raw: V, keys: u64) {
    if !on_editor_thread() {
        return;
    }
    let ctrl = (keys & 8) != 0 || keydown(17);
    let shift = (keys & 4) != 0 || keydown(16);
    app().drag_ctrl.set(ctrl);
    app().drag_shift.set(shift);
    unsafe { run_cursor(raw, shift, ctrl) };
}

unsafe fn build_leg(q: V, shift: bool, ctrl: bool, key: &CStr) {
    let sketch = app().sketch.get();
    if sketch.is_null() || dist(unsafe { PlanRef::from_raw(sketch) }.at(0).xy(), q) < 0.25 {
        return;
    }
    // SAFETY: clear the editor slot before acquiring sole ownership.
    app().sketch.set(null_mut());
    if let Some(mut pts) = unsafe { json::Owned::take_root(sketch) } {
        append_run_point(pts.edit(), q, shift, ctrl, key);
        unsafe { run_install(pts.edit(), true) };
    }
}

impl RunDrawing<'_> {
    fn begin_run(
        &self,
        level: i32,
        kind: &CStr,
        hit: &RunSnap,
        shift: bool,
        ctrl: bool,
    ) -> json::Owned {
        let mut points = json::Owned::empty_array();
        append_run_point(points.edit(), hit.point, shift, ctrl, &hit.key);
        if hit.key.is_empty() {
            let spec = run_spec(self.lib, self.plan, kind, false);
            let runs = self.plan.field(c"mepRuns");
            let floor = self.plan.field(c"levels").at(level).id();
            if let Some((index, start)) =
                matching_end(self.lib, runs, floor, hit.point, spec.view(), |row| {
                    group_locked(self.lib, self.plan, c"mepRuns", row)
                })
            {
                run_anchor(points.edit().at(0), runs.at(index), start);
            }
        }
        points
    }
}

fn typed_leg(a: V, end: V, len: f64, ctrl: bool, shift: bool) -> V {
    let d = sub(end, a);
    let angle = if length(d) < 1e-6 {
        0.
    } else {
        atan2(d.y, d.x)
    };
    let pi = std::f64::consts::PI;
    let angle = if ctrl {
        angle
    } else if shift {
        ((angle * 4. / pi + 0.5).floor() * pi) / 4.
    } else if d.x.abs() >= d.y.abs() {
        if d.x < 0. {
            pi
        } else {
            0.
        }
    } else {
        (pi / 2.).copysign(d.y)
    };
    sketch_position(add(a, mul(v(cos(angle), sin(angle)), len)))
}

#[test]
fn typed_runs_distinguish_axis_diagonal_and_free_directions() {
    let a = v(1.25, 3.75);
    let end = add(a, v(-4., -3.));
    let axis = typed_leg(a, end, 10., false, false);
    assert_eq!((axis.x, axis.y), (-8.75, 3.75));
    let diagonal = typed_leg(a, end, 10., false, true);
    assert_eq!((diagonal.x, diagonal.y), (-5.821, -3.321));
    let free = typed_leg(a, end, 10., true, true);
    assert_eq!((free.x, free.y), (-6.75, -2.25));
}

/// # Safety
/// The editor supplies the active drawing and owns the unfinished run.
#[no_mangle]
pub unsafe extern "C" fn run_click(raw: V, keys: u64) {
    if !on_editor_thread() {
        return;
    }
    let shift = keys & 4 != 0 || keydown(16);
    let ctrl = keys & 8 != 0 || keydown(17);
    let press = PointerDispatch::current();
    let hit = unsafe { run_cursor(raw, shift, ctrl) };
    if press != PointerDispatch::current() {
        return;
    }
    let editor = app();
    if !editor.sketch.get().is_null() {
        unsafe { build_leg(hit.point, shift, ctrl, &hit.key) };
    } else {
        let drawing = unsafe { RunDrawing::read(plan()) };
        let kind = run_kind(editor.variant.get());
        let points = drawing.begin_run(editor.level.get(), kind, &hit, shift, ctrl);
        let start = points.view().at(0).xy();
        editor.sketch.set(points.into_raw());
        editor.start.set(start);
        editor.snapped.set(start);
        editor.end.set(start);
        editor.clear_typed();
        unsafe { status() };
    }
    unsafe { redraw() };
}

#[no_mangle]
pub unsafe extern "C" fn run_key(key: i32) -> bool {
    if !run_drawing() || app().sketch.get().is_null() {
        return false;
    }
    let editor = app();
    match key {
        27 => unsafe { cancel_drag() },
        8 | 46 => {
            if editor.typed.get()[0] != 0 {
                editor.pop_typed();
            }
        }
        13 => {
            let sketch = unsafe { PlanRef::from_raw(editor.sketch.get()) };
            if editor.typed.get()[0] == 0 {
                if sketch.count() > 1 {
                    return false;
                }
                unsafe { cancel_drag() };
            } else {
                let units = plan_units(unsafe { PlanRef::from_raw(plan()) });
                let entry = field_number(fixed_cstr(&editor.typed.get()), DISTANCE, units);
                editor.clear_typed();
                if let Some(len) = entry.filter(|&x| x > 0. && x < 10_000_000.) {
                    let end = typed_leg(
                        sketch.at(0).xy(),
                        editor.end.get(),
                        len,
                        editor.drag_ctrl.get(),
                        editor.drag_shift.get(),
                    );
                    unsafe { build_leg(end, false, true, c"") };
                }
                unsafe { redraw() };
            }
        }
        _ => return false,
    }
    unsafe { status() };
    true
}

pub(crate) fn draft_run(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: &CStr,
    kind: &CStr,
    sketch: PlanRef<'_>,
    end: V,
    shift: bool,
    ctrl: bool,
) -> Option<json::Owned> {
    if sketch.kind() != ARRAY || sketch.count() == 0 || dist(sketch.at(0).xy(), end) < 0.25 {
        return None;
    }
    let mut run = run_spec(lib, drawing, kind, false);
    let mut points = sketch.duplicate()?;
    append_run_point(points.edit(), end, shift, ctrl, c"");
    run.edit().replace(c"pts", points);
    run.edit().set_text(c"levelId", level);
    Some(run)
}

/// # Safety
/// The editor's drawing, library and active sketch must be readable.
/// The caller receives an independent preview and owns its release.
#[no_mangle]
pub unsafe extern "C" fn run_preview() -> *mut Json {
    if !run_drawing() {
        return null_mut();
    }
    let editor = app();
    let (lib, drawing, sketch) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.sketch.get()),
        )
    };
    draft_run(
        lib,
        drawing,
        drawing.field(c"levels").at(editor.level.get()).id(),
        run_kind(editor.variant.get()),
        sketch,
        editor.end.get(),
        editor.drag_shift.get(),
        editor.drag_ctrl.get(),
    )
    .map_or(null_mut(), json::Owned::into_raw)
}

fn default_rise(lib: PlanRef<'_>, plan: PlanRef<'_>, run: PlanRef<'_>) -> f64 {
    let duct = is_duct(lib, run);
    match run.text(c"elevation").to_bytes() {
        b"ceiling" => {
            let floor = plan.field(c"levels").find_id(run.text(c"levelId"));
            round(floor.number(c"height", 96.) - if duct { 0. } else { 12. })
        }
        b"joists" => {
            if duct {
                0.
            } else {
                18.
            }
        }
        _ => round(run_height_for(plan, run) + 24.),
    }
}

fn reverse_run(mut run: PlanEdit<'_>) {
    run.field(c"pts").reverse_rows();
    run.swap_fields(c"startAt", c"endAt");
    run.swap_fields(c"riseStart", c"riseEnd");
}

fn measurements(
    fields: &mut InspectorFields,
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    run: PlanRef<'_>,
) {
    let page = wide_str!("Measurements");
    let pts = run.field(c"pts");
    let total = terrain::path_length(pts.count() as usize, false, |i| pts.at(i as i32).xy());
    let z = run_height_for(plan, run);
    let height = if z.abs() < 0.05 {
        "At floor level".to_owned()
    } else {
        let side = if z < 0. { "below" } else { "above" };
        format!("{} {side} floor", plan_length_text(plan, z.abs()))
    };
    let elbows = run_elbows_for(run);
    let (_, tees) = run_connections(lib, plan, Some(run.text(c"levelId")), run);
    let plural = |n| if n == 1 { "" } else { "s" };
    let fit = format!(
        "{elbows} elbow{}, {tees} tee{}",
        plural(elbows),
        plural(tees)
    );
    for (key, label, text) in [
        (
            c"_total",
            wide_str!("Length").as_slice(),
            plan_length_text(plan, run_distance(plan, run)).into_owned(),
        ),
        (
            c"_plan",
            wide_str!("Plan length"),
            plan_length_text(plan, total).into_owned(),
        ),
        (c"_height", wide_str!("Centerline"), height),
        (c"_fittings", wide_str!("Fittings"), fit),
    ] {
        fields
            .add(page, key, label, READ_FIELD)
            .options(&CString::new(text).unwrap());
    }
    if run.flag(c"auto") {
        fields
            .add(page, c"_origin", wide_str!("Origin"), READ_FIELD)
            .options(if is_duct(lib, run) {
                c"Connect Registers"
            } else {
                c"Connect Fixtures"
            });
    }
}

struct RunProperties {
    draft: json::Owned,
    fields: InspectorFields,
    title: [u16; 96],
    original_kind: CString,
    duct: bool,
}

impl RunProperties {
    fn new(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        run: PlanRef<'_>,
        defaults: bool,
        batch: bool,
    ) -> Option<Self> {
        let mut draft = run.duplicate()?;
        let kind = run_definition(lib, run);
        draft
            .edit()
            .set_text(c"material", pipe_material_spec(lib, run).id());
        let duct = is_duct(lib, run);
        let mut fields = InspectorFields::default();
        let general = wide_str!("General");
        let mep = lib.field(c"mep");
        if !defaults {
            let mut types = json::Owned::empty_array();
            for item in mep
                .field(c"kinds")
                .children()
                .filter(|k| k.is(c"family", kind.text(c"family")))
            {
                types.edit().append_owned(item.duplicate()?);
            }
            fields
                .add(
                    general,
                    c"kind",
                    if duct {
                        wide_str!("Duct type")
                    } else {
                        wide_str!("System")
                    },
                    CHOICE,
                )
                .items(types);
        }
        fields
            .add(
                general,
                c"size",
                if duct {
                    wide_str!("Round diameter")
                } else {
                    wide_str!("Nominal size")
                },
                POSITIVE,
            )
            .range(1., 0.01, 240.);
        if !duct {
            let mut materials = json::Owned::empty_array();
            for material in mep
                .field(c"materials")
                .children()
                .filter(|&m| compatible(m, run.text(c"kind")))
            {
                materials.edit().append_owned(material.duplicate()?);
            }
            fields
                .add(general, c"material", wide_str!("Material"), CHOICE)
                .items(materials);
        } else if !run.is(c"kind", c"flex-duct") {
            fields
                .add(general, c"shape", wide_str!("Duct shape"), CHOICE)
                .options(c"round=Round|rect=Rectangular");
            fields
                .add(
                    general,
                    c"ductWidth",
                    wide_str!("Rectangular width"),
                    POSITIVE,
                )
                .range(14., 2., 240.);
            fields
                .add(
                    general,
                    c"ductHeight",
                    wide_str!("Rectangular height"),
                    POSITIVE,
                )
                .range(8., 2., 240.);
        }
        if run.is(c"kind", c"drain") {
            fields
                .add(
                    general,
                    c"slope",
                    wide_str!("Fall in inches per foot"),
                    REAL_VALUE,
                )
                .range(0.25, 0., 12.);
        }
        fields
            .add(general, c"elevation", wide_str!("Route"), CHOICE)
            .options(c"joists=Floor joists|ceiling=Ceiling|custom=Custom");
        fields
            .add(general, c"z", wide_str!("Custom center height"), DISTANCE)
            .range(if duct { 84. } else { 48. }, -10000., 10000.);
        if defaults {
            fields.add(
                general,
                c"_reset",
                wide_str!("Restore original defaults"),
                CHECK_BOX,
            );
        } else {
            fields.add(general, c"label", wide_str!("Plan label"), LABEL);
            let tab = wide_str!("Connections");
            let rise = default_rise(lib, plan, run);
            for (flag, key, name, label) in [
                (
                    c"startRise",
                    c"riseStart",
                    wide_str!("Vertical leg at start").as_slice(),
                    wide_str!("Start height above floor").as_slice(),
                ),
                (
                    c"endRise",
                    c"riseEnd",
                    wide_str!("Vertical leg at end"),
                    wide_str!("End height above floor"),
                ),
            ] {
                draft.edit().set_flag(flag, !run.field(key).is_null());
                fields.add(tab, flag, name, CHECK_BOX);
                fields
                    .add(tab, key, label, DISTANCE)
                    .range(rise, -10000., 10000.);
            }
            fields.add(
                tab,
                c"_reverse",
                if run.is(c"kind", c"drain") {
                    wide_str!("Reverse flow direction")
                } else {
                    wide_str!("Reverse direction")
                },
                CHECK_BOX,
            );
            if run.flag(c"auto") {
                fields
                    .add(
                        tab,
                        c"auto",
                        wide_str!("Allow automatic rerouting"),
                        CHECK_BOX,
                    )
                    .initial(1.);
            }
            if !batch {
                measurements(&mut fields, lib, plan, run);
            }
        }
        let mut title = [0; 96];
        write_wide(&mut title, kind.text(c"title"));
        Some(Self {
            draft,
            fields,
            title,
            original_kind: run.text(c"kind").to_owned(),
            duct,
        })
    }

    fn finish(&mut self, lib: PlanRef<'_>, plan: PlanRef<'_>) {
        let mut run = self.draft.edit();
        if run.view().is(c"kind", c"drain") && self.original_kind.as_c_str() != c"drain" {
            run.default_number(c"slope", 0.25);
        }
        if is_duct(lib, run.view()) && has_rectangular_section(run.view()) {
            run.default_number(c"ductWidth", 14.);
        }
        if run.view().is(c"elevation", c"custom") {
            run.default_number(c"z", if self.duct { 84. } else { 48. });
        }
        for (enable, rise) in [(c"startRise", c"riseStart"), (c"endRise", c"riseEnd")] {
            if !run.view().flag(enable) {
                run.unset(rise);
            } else if run.view().field(rise).is_null() {
                let value = default_rise(lib, plan, run.view());
                run.set_number(rise, value);
            }
            run.unset(enable);
        }
        clean_spec(lib, run);
    }

    fn apply_defaults(mut self, lib: PlanRef<'_>, mut config: PlanEdit<'_>) {
        if config.view().field(c"mepDefaults").kind() == NIL {
            config.replace_object(c"mepDefaults");
        }
        let mut defaults = config.field(c"mepDefaults");
        if self.draft.view().flag(c"_reset") {
            defaults.unset(&self.original_kind);
            if defaults.view().count() == 0 {
                config.unset(c"mepDefaults");
            }
        } else {
            clean_defaults(lib, self.draft.edit(), &self.original_kind);
            defaults.replace(&self.original_kind, self.draft);
        }
    }

    fn apply(mut self, mut target: PlanEdit<'_>) {
        if self.draft.view().flag(c"_reverse") {
            reverse_run(self.draft.edit());
        }
        self.draft.edit().unset(c"_reverse");
        let label = self.draft.view().field(c"label");
        if label.kind() == STRING {
            let text = label.as_text().to_bytes();
            let content = |b: &u8| !b" \r\n\t".contains(b);
            if let (Some(first), Some(last)) = (
                text.iter().position(content),
                text.iter().rposition(content),
            ) {
                if first != 0 || last + 1 != text.len() {
                    let clean = CString::new(&text[first..=last]).unwrap();
                    self.draft.edit().set_text(c"label", &clean);
                }
            } else {
                self.draft.edit().unset(c"label");
            }
        }
        for i in (0..target.view().count()).rev() {
            if target
                .view()
                .at(i)
                .key()
                .is_none_or(|key| self.draft.view().field(key).is_null())
            {
                target.remove(i);
            }
        }
        target.merge_from(self.draft.view());
    }
}

/// # Safety
/// The editor owns the active document and catalog. Only the independent
/// draft is lent to the modal dialog or batch visitor.
unsafe fn edit_run_properties(mut props: RunProperties, target: Option<(*mut Json, u64)>) {
    let instance = app().doc.get().instance;
    let revision = app().doc.get().revision;
    let source = plan();
    // SAFETY: all choice lists and measurement strings belong to props.
    if !unsafe { props.fields.edit(&props.title, &mut props.draft) } {
        return;
    }
    let doc = app().doc.get();
    if doc.instance != instance || doc.revision != revision || doc.plan != source {
        return;
    }
    // SAFETY: resolve the current roots after the modal loop. No original
    // item pointer is dereferenced until its identity is found in the plan.
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut current = unsafe { PlanEdit::from_raw(source) };
    props.finish(lib, current.view());
    if let Some((identity, stamp)) = target {
        let mut runs = current.field(c"mepRuns");
        let Some(index) = runs.view().child_index(identity) else {
            return;
        };
        if runs.view().at(index).stamp(0) != stamp {
            return;
        }
        props.apply(runs.at(index));
    } else {
        props.apply_defaults(lib, current.field(c"settings"));
    }
    // SAFETY: all drawing edits end before dispatching notifications.
    unsafe { changed(true) };
}

/// # Safety
/// The active document must be editable on its owning thread. The input
/// is only compared to live rows and may have been removed.
#[no_mangle]
pub unsafe extern "C" fn mep_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    // SAFETY: capture only a private draft and its source identity.
    let (drawing, lib) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let run = drawing.field(c"mepRuns").resolve_child(o);
    let Some(props) = RunProperties::new(lib, drawing, run, false, visiting_specs()) else {
        return false;
    };
    let stamp = run.stamp(0);
    unsafe { edit_run_properties(props, Some((o, stamp))) };
    true
}

/// # Safety
/// The editor owns the current drawing. The kind is null or terminated
/// and stays readable until the draft has been created.
#[no_mangle]
pub unsafe extern "C" fn mep_defaults_for(kind: *mut i8) {
    if !on_editor_thread() || kind.is_null() {
        return;
    }
    let (kind, lib, drawing) = unsafe {
        (
            CStr::from_ptr(kind),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    if lib.field(c"mep").field(c"kinds").find_id(kind).is_null() {
        return;
    }
    let run = run_spec(lib, drawing, kind, false);
    if let Some(props) = RunProperties::new(lib, drawing, run.view(), true, visiting_specs()) {
        unsafe { edit_run_properties(props, None) };
    }
}

unsafe fn edit_defaults() {
    let name = run_kind(app().variant.get());
    let key = bounded_label(
        &[
            c"mep-defaults-",
            if name.is_empty() { c"cold" } else { name },
        ],
        63,
    );
    // SAFETY: the default-settings dialog reads this owned key synchronously.
    unsafe { default_settings(key.as_ptr().cast_mut()) };
}

/// The schedule columns that tell one kind of run from another. The texts
/// are borrowed from the plan and the catalog.
#[derive(Copy, Clone)]
struct RunGroup<'a> {
    level: &'a CStr,
    type_: &'a CStr,
    mat: &'a CStr,
    width: f64,
    height: f64,
    index: i32,
}

/// Byte order of the texts, as `strcmp`, then the sizes.
fn compare_runs(x: &RunGroup<'_>, y: &RunGroup<'_>) -> Ordering {
    x.level
        .cmp(y.level)
        .then_with(|| x.type_.cmp(y.type_))
        .then_with(|| x.mat.cmp(y.mat))
        .then_with(|| number_order(x.width, y.width))
        .then_with(|| number_order(x.height, y.height))
}

pub(crate) fn run_table(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    hvac: bool,
) -> json::Owned {
    let columns = [
        c"Floor",
        c"System",
        c"Material",
        c"Size",
        c"Runs",
        c"Total length",
        c"Elbows",
        c"Tees",
    ];
    let mut table = report_data(
        if hvac {
            c"Ducts and Fittings"
        } else {
            c"Pipes and Fittings"
        },
        columns,
        4,
    );
    let runs = plan.field(c"mepRuns");
    let mut groups = Vec::new();
    for i in 0..runs.count() {
        let run = runs.at(i);
        if level.is_some_and(|id| !run.is(c"levelId", id)) || is_duct(lib, run) != hvac {
            continue;
        }
        let rect = hvac && has_rectangular_section(run);
        groups.push(RunGroup {
            level: run.text(c"levelId"),
            type_: run_definition(lib, run).text(c"label"),
            mat: pipe_material_spec(lib, run).text(c"label"),
            width: if rect {
                outside_width(lib, run)
            } else {
                run.num(c"size")
            },
            height: if rect { run.num(c"ductHeight") } else { 0. },
            index: i,
        });
    }
    crt_sort(&mut groups, compare_runs);
    let (junctions, _) = run_connections(lib, plan, level, PlanRef::empty());
    let mut i = 0;
    while i < groups.len() {
        if table.view().field(c"rows").count() >= 8192 {
            table.edit().set_flag(c"limited", true);
            break;
        }
        let group = groups[i];
        let mut total = 0.;
        let (mut elbows, mut tees) = (0_i64, 0_i64);
        let mut j = i;
        loop {
            let index = groups[j].index;
            let run = runs.at(index);
            total += run_distance(plan, run);
            elbows += i64::from(run_elbows_for(run));
            tees += i64::from(tee_count(junctions[index as usize]));
            j += 1;
            if j == groups.len() || compare_runs(&groups[j], &group) != Ordering::Equal {
                break;
            }
        }
        let size = run_size_text(lib, runs.at(group.index), plan_units(plan) >= MM);
        let floor = plan.field(c"levels").find_id(group.level).text(c"name");
        let length = CString::new(plan_length_text(plan, total).as_bytes()).unwrap();
        let number = |n: i64| CString::new(n.to_string()).unwrap();
        let mut row = json::Owned::empty_array();
        for cell in [
            floor,
            group.type_,
            group.mat,
            &size,
            &number((j - i) as i64),
            &length,
            &number(elbows),
            &number(tees),
        ] {
            row.edit().append_owned(json::Owned::text(cell));
        }
        table.edit().field(c"rows").append_owned(row);
        i = j;
    }
    table
}

/// # Safety
/// A supplied plan and catalog must be readable, and level is a
/// terminated string or null. The caller owns the complete table.
#[no_mangle]
pub unsafe extern "C" fn mep_schedule(p: *mut Json, level: *mut i8, hvac: bool) -> *mut Json {
    // SAFETY: the table copies its cells before these borrows end.
    unsafe {
        run_table(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
            hvac,
        )
    }
    .into_raw()
}

fn automatic_runs<'a>(
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: i32,
) -> impl Iterator<Item = (i32, bool)> + 'a {
    let floor = drawing.field(c"levels").at(level).id();
    let runs = drawing.field(c"mepRuns");
    (0..runs.count()).filter_map(move |index| {
        let run = runs.at(index);
        (run.is(c"levelId", floor) && run.flag(c"auto"))
            .then(|| (index, group_locked(library, drawing, c"mepRuns", run)))
    })
}

pub(crate) fn has_auto_runs(library: PlanRef<'_>, drawing: PlanRef<'_>, level: i32) -> bool {
    automatic_runs(library, drawing, level).any(|(_, locked)| !locked)
}

fn remove_automatic(library: PlanRef<'_>, mut drawing: PlanEdit<'_>, level: i32) -> bool {
    let mut slots = Vec::new();
    let mut keep = false;
    for (index, locked) in automatic_runs(library, drawing.view(), level) {
        if locked {
            keep = true;
        } else {
            slots.push(index);
        }
    }
    if slots.is_empty() {
        return false;
    }
    app().clear_selection();
    for index in slots.into_iter().rev() {
        clear_row_bindings(&mut drawing, c"mepRuns", index);
        drawing.field(c"mepRuns").remove(index);
    }
    if !keep {
        let floor = drawing.view().field(c"levels").at(level).id().to_owned();
        drawing.field(c"mepAuto").unset(&floor);
    }
    true
}

fn toggle_system(mut drawing: PlanEdit<'_>, cmd: i32, xray: bool) -> bool {
    drawing.ensure_object(c"layers3d");
    if cmd == MEP_XRAY {
        if !xray
            || (layer_visible(drawing.view(), c"plumbing", true)
                && layer_visible(drawing.view(), c"hvac", true))
        {
            return false;
        }
        for layer in [c"plumbing", c"hvac"] {
            set_layer_visibility(drawing.reborrow(), layer, true, true);
        }
    } else {
        let layer = if cmd == DUCT_SHOW {
            c"hvac"
        } else {
            c"plumbing"
        };
        let show = !layer_visible(drawing.view(), layer, true);
        set_layer_visibility(drawing, layer, true, show);
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn can_remove_runs() -> bool {
    if !editor_available() {
        return false;
    }
    // The current plan and catalog are read only for this query on the editing thread.
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    has_auto_runs(library, drawing, app().level.get())
}

#[no_mangle]
pub unsafe extern "C" fn mep_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if !run_kind(cmd).is_empty() {
        let base = match cmd {
            DUCT_FLEX | DUCT_RETURN => DUCT,
            PIPE_GAS | PIPE_VENT => COLD,
            _ => cmd,
        };
        unsafe { begin_sketch(base, cmd, false, Some(finish_run), None) };
        return true;
    }
    if !(PIPE_CONNECT..=MEP_XRAY).contains(&cmd) {
        return false;
    }
    match cmd {
        MEP_DEFAULTS => {
            unsafe { edit_defaults() };
        }
        PIPE_CONNECT | DUCT_CONNECT => {
            unsafe { connect_dialog(cmd == DUCT_CONNECT) };
        }
        PIPE_SCHEDULE | DUCT_SCHEDULE => {
            return unsafe {
                show_catalog_schedule(if cmd == DUCT_SCHEDULE {
                    c"hvac-schedule"
                } else {
                    c"plumbing-fixture-schedule"
                })
            }
        }
        MEP_REMOVE => {
            // Finish all edits before changed can send Windows messages.
            let (library, drawing) = unsafe {
                (
                    PlanRef::from_raw(scene_library().data),
                    PlanEdit::from_raw(plan()),
                )
            };
            if remove_automatic(library, drawing, app().level.get()) {
                unsafe { changed(true) };
            }
        }
        _ => {
            if cmd == MEP_XRAY {
                app().mep_xray.set(!app().mep_xray.get());
            }
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            if toggle_system(drawing, cmd, app().mep_xray.get()) {
                unsafe { changed(true) };
            }
            if cmd == MEP_XRAY {
                app().rebuild.set(true);
                unsafe {
                    redraw();
                    update_ui();
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_library() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"mep":{"kinds":{
            "cold":{"id":"cold","label":"Cold","family":"pipe","system":"water","abbr":"CW"},
            "drain":{"id":"drain","family":"pipe","system":"waste"},
            "supply-duct":{"id":"supply-duct","family":"duct","system":"air","abbr":"SA"}
        }}}"#,
        )
        .unwrap()
    }

    #[test]
    fn clearing_runs_respects_floor_locks_bindings_and_saved_options() {
        let library = test_library();
        let mut drawing = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"g"},{"id":"up"}],
            "mepRuns":[{"id":"a","levelId":"g","auto":true},
                       {"id":"b","levelId":"g","auto":true},
                       {"id":"c","levelId":"up","auto":true},
                       {"id":"d","levelId":"g"}],
            "objectLayers":{"run:a":"custom","run:b":"fixed"},
            "layerLocks":{"fixed":true},"mepAuto":{"g":true,"up":true}
        }"#,
        )
        .unwrap();
        assert!(has_auto_runs(library.view(), drawing.view(), 0));
        assert!(remove_automatic(library.view(), drawing.edit(), 0));
        assert!(!has_auto_runs(library.view(), drawing.view(), 0));
        assert!(has_auto_runs(library.view(), drawing.view(), 1));
        assert!(!drawing.view().field(c"objectLayers").has(c"run:a"));
        assert!(drawing.view().field(c"mepAuto").flag(c"g"));
        assert!(!remove_automatic(library.view(), drawing.edit(), 0));
        drawing.edit().field(c"layerLocks").unset(c"fixed");
        assert!(remove_automatic(library.view(), drawing.edit(), 0));
        assert!(!drawing.view().field(c"mepAuto").has(c"g"));
        assert!(drawing.view().field(c"mepAuto").flag(c"up"));
        let runs = drawing.view().field(c"mepRuns");
        assert_eq!(runs.count(), 2);
        assert_eq!(runs.at(0).id(), c"c");
        assert_eq!(runs.at(1).id(), c"d");
    }

    #[test]
    fn preview_moves_the_duct_without_editing_the_sketch_or_attachments() {
        let lib = test_library();
        let none = PlanRef::empty();
        let drawing = RunDrawing::new(lib.view(), none, none);
        let points = json::Owned::from_bytes(br#"[{"x":0,"y":0}]"#).unwrap();
        let end = v(30., 0.);
        let mut run = draft_run(
            lib.view(),
            none,
            c"L",
            c"supply-duct",
            points.view(),
            end,
            false,
            false,
        )
        .unwrap();
        assert_eq!(points.view().count(), 1);
        assert_eq!(run.view().field(c"pts").count(), 2);
        run.edit().set_text(c"endAt", c"vent");
        let stamp = run.view().stamp(0);
        let drag = ShapeDrag {
            start: v(5., 0.),
            dest: v(5., 8.),
            handle: 101,
            shift: false,
            ctrl: true,
            zoom: 1.,
        };
        for handle in [0, 101, 102] {
            let preview = drawing
                .dragged(run.view(), ShapeDrag { handle, ..drag }, true)
                .unwrap();
            assert!(!preview.view().has(c"endAt"));
            assert_eq!(preview.view().field(c"pts").at(1).xy().y, 8.);
        }
        assert!(drawing
            .dragged(
                run.view(),
                ShapeDrag {
                    handle: i32::MAX,
                    ..drag
                },
                true
            )
            .is_none());
        assert_eq!(run.view().stamp(0), stamp);
        assert!(!run.view().has(c"startAt"));
    }

    #[test]
    fn snaps_obey_floor_system_and_strict_tolerance() {
        let lib = test_library();
        let plan = json::Owned::from_bytes(
            br#"{"mepRuns":[
            {"kind":"cold","levelId":"L","pts":[{"x":10,"y":0},{"x":10,"y":20}]},
            {"kind":"drain","levelId":"L","pts":[{"x":9,"y":8}]},
            {"kind":"cold","levelId":"U","pts":[{"x":9,"y":8}]}
        ]}"#,
        )
        .unwrap();
        let none = PlanRef::empty();
        let drawing = RunDrawing {
            lib: lib.view(),
            plan: plan.view(),
            prefs: none,
        };
        let snap = |tol, except, guide| drawing.snap(c"L", c"cold", v(9., 8.), tol, except, guide);
        assert!(!snap(1., none, None).hit);
        assert!(!snap(2., plan.view().field(c"mepRuns").at(0), None).hit);
        let hit = snap(2., none, None);
        assert!(hit.hit && near(dist(hit.point, v(10., 8.)), 0.) && hit.key.is_empty());
        let guided = snap(2., none, Some((v(0., 9.), false)));
        assert!(guided.hit && near(dist(guided.point, v(10., 9.)), 0.));
        let vertex = drawing.snap(c"L", c"cold", v(10., 1.), 2., none, None);
        assert!(vertex.hit && near(dist(vertex.point, v(10., 0.)), 0.));
    }

    #[test]
    fn run_labels_keep_nominal_fractions_and_bound_custom_text() {
        let lib = test_library();
        let mut item = json::Owned::from_bytes(br#"{"kind":"cold","size":1.0625}"#).unwrap();
        assert_eq!(
            run_size_text(lib.view(), item.view(), true).as_c_str(),
            c"1-1/8\""
        );
        item.edit().set_text(c"kind", c"supply-duct");
        item.edit().set_number(c"size", 6.);
        assert_eq!(
            run_size_text(lib.view(), item.view(), true).as_c_str(),
            c"Ø152"
        );
        let long = CString::new("ä".repeat(90)).unwrap();
        item.edit().set_text(c"label", &long);
        let caption = run_caption(lib.view(), PlanRef::empty(), item.view());
        assert!(caption.count_bytes() < 160 && caption.to_str().is_ok());
    }

    #[test]
    fn editing_a_run_is_transactional_and_keeps_endpoint_metadata() {
        let lib = test_library();
        let mut item = json::Owned::from_bytes(
            br#"{"kind":"cold","size":1,"startAt":"fixture",
            "pts":[{"x":1,"y":0},{"x":4,"y":0}]}"#,
        )
        .unwrap();
        let before = item.view().stamp(0);
        let mut props =
            RunProperties::new(lib.view(), PlanRef::empty(), item.view(), false, true).unwrap();
        props.draft.edit().set_text(c"label", c" \t return  \n");
        props.draft.edit().set_text(c"kind", c"drain");
        props.draft.edit().set_flag(c"_reverse", true);
        props.finish(lib.view(), PlanRef::empty());
        assert_eq!(item.view().stamp(0), before);
        props.apply(item.edit());
        assert_eq!(item.view().text(c"label"), c"return");
        assert_eq!(item.view().num(c"slope"), 0.25);
        assert!(item.view().field(c"_reverse").is_null());
        assert_eq!(item.view().text(c"endAt"), c"fixture");
        assert_eq!(item.view().field(c"pts").at(0).num(c"x"), 4.);
    }

    #[test]
    fn schedule_groups_runs_but_respects_level_and_family() {
        let lib = test_library();
        let plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L","name":"Lower"}],"mepRuns":[
            {"kind":"cold","levelId":"L","size":0.5,"pts":[{"x":10,"y":0},{"x":10,"y":20}]},
            {"kind":"cold","levelId":"L","size":0.5,"pts":[{"x":0,"y":5},{"x":10,"y":5}]},
            {"kind":"supply-duct","levelId":"L","size":6},
            {"kind":"cold","levelId":"U","size":0.5}
        ]}"#,
        )
        .unwrap();
        let table = run_table(lib.view(), plan.view(), Some(c"L"), false);
        let rows = table.view().field(c"rows");
        assert_eq!(rows.count(), 1);
        let row = rows.at(0);
        assert_eq!(row.at(0).as_text(), c"Lower");
        assert_eq!(row.at(3).as_text(), c"1/2\"");
        assert_eq!(row.at(4).as_text(), c"2");
        assert_eq!(row.at(7).as_text(), c"1");
    }

    #[test]
    fn move_end_and_reverse_keep_endpoint_data_with_each_tip() {
        let mut run = json::Owned::from_bytes(
            br#"{"startAt":"A","riseEnd":12,"pts":[
            {"x":0,"y":0},{"x":30,"y":0,"note":"kept"}]}"#,
        )
        .unwrap();
        let end = run.view().field(c"pts").at(1).as_ptr();
        move_end(run.edit().field(c"pts"), true, v(10., 20.));
        let rows = run.view().field(c"pts");
        assert_eq!(rows.count(), 3);
        assert!(near(dist(rows.at(1).xy(), v(10., 0.)), 0.));
        assert_eq!(rows.at(2).as_ptr(), end);
        reverse_run(run.edit());
        assert_eq!(run.view().field(c"pts").at(0).as_ptr(), end);
        assert_eq!(run.view().text(c"endAt"), c"A");
        assert_eq!(run.view().num(c"riseStart"), 12.);
        assert!(run.view().field(c"startAt").is_null());
        assert!(run.view().field(c"riseEnd").is_null());
    }

    #[test]
    fn discarded_handle_draft_does_not_replace_points_or_attachment() {
        let mut run = json::Owned::from_bytes(
            br#"{"startAt":"A","pts":[
            {"x":0,"y":0},{"x":30,"y":0}]}"#,
        )
        .unwrap();
        let stamp = run.view().stamp(0);
        for (i, leg) in [(0, false), (1, true), (i32::MIN, true), (i32::MAX, false)] {
            assert!(!commit_handle(run.edit(), i, leg, v(30., 0.), c"rejected"));
            assert_eq!(stamp, run.view().stamp(0));
        }
        assert!(commit_handle(run.edit(), 0, true, v(1., 2.), c""));
        assert!(run.view().field(c"startAt").is_null());
        assert_eq!(run.view().field(c"pts").at(1).num(c"x"), 31.);
    }

    #[test]
    fn cleanup_rejects_missing_coordinates_but_keeps_turnarounds() {
        let mut path = json::Owned::from_bytes(
            br#"[null,{"x":1},{"x":0,"y":1},
            {"x":0.05,"y":1},{"x":4,"y":1},{"x":10,"y":1,"note":"turn"},
            {"x":1,"y":1},false]"#,
        )
        .unwrap();
        let turn = path.view().at(5).as_ptr();
        clean_run(path.edit());
        assert_eq!(path.view().count(), 3);
        assert_eq!(path.view().at(1).as_ptr(), turn);
        assert_eq!(path.view().at(1).text(c"note"), c"turn");
    }

    #[test]
    fn extending_a_run_preserves_its_identity_and_strips_sketch_fields() {
        let lib =
            json::Owned::from_bytes(br#"{"mep":{"kinds":{"cold":{"defaultSize":1}}}}"#).unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L"}],"mepRuns":[
            {"id":"r","levelId":"L","kind":"cold","startAt":"tap","pts":[
                {"x":0,"y":0},{"x":10,"y":0}]}]}"#,
        )
        .unwrap();
        let original = plan.view().field(c"mepRuns").at(0).as_ptr();
        let mut path = json::Owned::from_bytes(
            br#"[{"continue":"r","first":true,"x":0,"y":0},
             {"x":0,"y":5,"attachment":"B"}]"#,
        )
        .unwrap();
        let find = |locked| {
            continued_run(
                lib.view(),
                plan.view(),
                c"L",
                c"cold",
                path.view().at(0),
                |_| locked,
            )
        };
        assert!(find(true).is_err());
        let target = find(false).unwrap();
        assert_eq!(target, Some((0, true)));
        assert_eq!(
            install_points_in(
                &mut plan.edit(),
                lib.view(),
                c"L",
                c"cold",
                path.edit(),
                target
            ),
            Some(0)
        );
        let run = plan.view().field(c"mepRuns").at(0);
        assert_eq!(run.as_ptr(), original);
        assert_eq!(run.text(c"startAt"), c"B");
        let points = run.field(c"pts");
        assert_eq!(points.count(), 3);
        assert!(points.at(0).field(c"attachment").is_null());
        assert_eq!(points.at(0).num(c"y"), 5.);
        assert_eq!(points.at(2).num(c"x"), 10.);
    }

    #[test]
    fn migration_filters_defaults_and_keeps_existing_layer_overrides() {
        let lib = json::Owned::from_bytes(
            br#"{"mep":{"kinds":{"cold":{},"flex-duct":{"family":"duct"}}},
            "templates":[{"plan":{"layerSets":[{"id":"plumbing-plan"},{"id":"hvac-plan"}]}}]}"#,
        )
        .unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"settings":{"mepDefaults":{"cold":{"size":1,"ductWidth":4,"bad":null},
            "flex-duct":{"shape":"rect","ductHeight":12},"bad":{}}},"layerSets":[
            {"id":"electrical-plan","overrides":{"hvac":true}}],"mepAuto":4}"#,
        )
        .unwrap();
        migrate_mep(lib.view(), plan.edit());
        let settings = plan.view().settings().field(c"mepDefaults");
        assert_eq!(settings.count(), 2);
        assert_eq!(settings.field(c"cold").count(), 1);
        assert_eq!(settings.field(c"flex-duct").count(), 1);
        assert!(plan.view().field(c"mepAuto").is_null());
        let sets = plan.view().field(c"layerSets");
        assert_eq!(sets.count(), 3);
        assert!(sets.at(0).field(c"overrides").flag(c"hvac"));
        assert!(sets.at(1).field(c"overrides").field(c"plumbing").is_null());
        assert!(sets.at(2).field(c"overrides").field(c"hvac").is_null());
        let stamp = plan.view().stamp(0);
        migrate_mep(lib.view(), plan.edit());
        assert_eq!(plan.view().stamp(0), stamp);
    }

    #[test]
    fn run_sizes_keep_native_diameters_and_reject_incompatible_materials() {
        let lib = json::Owned::from_bytes(
            br#"{"mep":{"kinds":{
            "heat":{"family":"duct"},"flex-duct":{"family":"duct"},
            "waste":{"defaultMaterial":"pvc"}},"materials":[
                {"id":"pvc","kinds":["waste"]},{"id":"other","kinds":["heat"]}]}}"#,
        )
        .unwrap();
        let runs = json::Owned::from_bytes(
            br#"[
            {"kind":"waste","material":"other","size":1.5},
            {"kind":"waste","size":6},{"kind":"heat","shape":"rect","size":10},
            {"kind":"flex-duct","shape":"rect","size":10},
            {"kind":"heat","material":"other","size":8}]"#,
        )
        .unwrap();
        let lib = lib.view();
        let runs = runs.view();
        assert_eq!(pipe_material_spec(lib, runs.at(0)).id(), c"pvc");
        assert_eq!(pipe_material_spec(lib, runs.at(4)).id(), c"other");
        for (index, width) in [1.9, 6.9, 12., 10., 8.].into_iter().enumerate() {
            assert!(near(outside_width(lib, runs.at(index as i32)), width));
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn line(
        system: &'static CStr,
        pts: &[V],
        open: [bool; 2],
        host: bool,
    ) -> Option<RunLine<'static>> {
        Some(RunLine {
            level: c"L1",
            system,
            pts: pts.to_vec(),
            open,
            host,
        })
    }

    #[test]
    fn path_keeps_the_run_height_and_measures_its_length() {
        let plan = [v(0.0, 0.0), v(120.0, 0.0), v(120.0, 60.0)];
        let flat = rise_path(&plan, 10.0, 0.0, f64::NAN, f64::NAN);
        assert_eq!(flat.len(), 3);
        assert!(flat.iter().all(|q| near(q.y, 10.0)));
        assert!(near(flat[2].x, 120.0) && near(flat[2].z, 60.0));
        assert!(near(path_length(&flat), 180.0));
        assert!(rise_path(&[], 10.0, 0.0, 0.0, 0.0).is_empty());
        let none = path_length(&[]);
        assert!(none == 0.0 && none.is_sign_positive());
    }

    #[test]
    fn path_adds_risers_and_falls_along_a_drain() {
        let plan = [v(0.0, 0.0), v(120.0, 0.0), v(120.0, 60.0)];
        let drain = rise_path(&plan, 10.0, 0.25 / 12.0, f64::NAN, 40.0);
        assert_eq!(drain.len(), 4);
        assert!(near(drain[0].y, 10.0) && near(drain[1].y, 7.5) && near(drain[2].y, 6.25));
        assert!(near(drain[3].x, 120.0) && near(drain[3].y, 40.0) && near(drain[3].z, 60.0));
        // A riser of no height and a repeated point add nothing.
        assert_eq!(rise_path(&plan, 10.0, 0.0, 10.0, f64::INFINITY).len(), 3);
        let repeated = [v(0.0, 0.0), v(0.0, 0.0), v(5.0, 0.0)];
        assert_eq!(rise_path(&repeated, 0.0, 0.0, f64::NAN, f64::NAN).len(), 2);
    }

    #[test]
    fn branch_end_on_a_main_run_is_a_tee() {
        let main = [v(0.0, 0.0), v(100.0, 0.0)];
        let branch = [v(50.0, 0.0), v(50.0, 40.0)];
        let lines = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &branch, [true, true], false),
            None,
        ];
        let (mask, tees) = tee_mask(&lines);
        assert_eq!(mask, [0, 1, 0]);
        assert_eq!(tees, 1);

        // The far end of an upright main is found on the other axis.
        let upright = [v(50.0, 40.0), v(50.0, 140.0), v(90.0, 140.0)];
        let stub = [v(10.0, 90.0), v(50.0, 90.0)];
        let lines = [
            line(c"cold", &upright, [true, true], false),
            line(c"cold", &stub, [true, true], true),
        ];
        let (mask, tees) = tee_mask(&lines);
        assert_eq!(mask, [0, 2]);
        assert_eq!(tees, 0);
    }

    #[test]
    fn other_systems_risers_and_shared_ends_are_not_tees() {
        let main = [v(0.0, 0.0), v(100.0, 0.0)];
        let branch = [v(50.0, 0.0), v(50.0, 40.0)];
        let other = [
            line(c"cold", &main, [true, true], true),
            line(c"hot", &branch, [true, true], false),
        ];
        assert_eq!(tee_mask(&other), (vec![0, 0], 0));
        let riser = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &branch, [false, true], false),
        ];
        assert_eq!(tee_mask(&riser), (vec![0, 0], 0));
        // Two runs that meet end to end form an elbow or a coupling.
        let corner = [v(100.0, 0.0), v(100.0, 40.0)];
        let joined = [
            line(c"cold", &main, [true, true], true),
            line(c"cold", &corner, [true, true], false),
        ];
        assert_eq!(tee_mask(&joined), (vec![0, 0], 0));
        let alone = [line(c"cold", &main, [true, true], true)];
        assert_eq!(tee_mask(&alone), (vec![0], 0));
    }

    #[test]
    fn first_tip_bisects_by_coordinate() {
        let tips: Vec<RunTip<'_>> = [1.0, 2.0, 2.0, 5.0]
            .into_iter()
            .map(|coordinate| RunTip {
                i: 0,
                bit: 1,
                level: c"",
                system: c"",
                q: v(0.0, 0.0),
                coordinate,
            })
            .collect();
        assert_eq!(first_tip(&tips, 0.0), 0);
        assert_eq!(first_tip(&tips, 2.0), 1);
        assert_eq!(first_tip(&tips, 2.5), 3);
        assert_eq!(first_tip(&tips, 9.0), 4);
        assert_eq!(first_tip(&[], 1.0), 0);
    }

    #[test]
    fn schedule_groups_sort_like_strcmp_then_size() {
        let group = |level, type_, mat, width, height, index| RunGroup {
            level,
            type_,
            mat,
            width,
            height,
            index,
        };
        let mut groups = vec![
            group(c"L2", c"Cold", c"PEX", 0.75, 0.0, 0),
            group(c"L1", c"Hot", c"PEX", 0.75, 0.0, 1),
            group(c"L1", c"Cold", c"PEX", 1.0, 0.0, 2),
            group(c"L1", c"Cold", c"PEX", 0.75, 0.0, 3),
            group(c"L1", c"Cold", c"Copper", 2.0, 0.0, 4),
            group(c"L1", c"Cold", c"PEX", 0.75, 0.0, 5),
            group(c"L1", c"Duct", c"Steel", 12.0, 10.0, 6),
            group(c"L1", c"Duct", c"Steel", 12.0, 8.0, 7),
        ];
        crt_sort(&mut groups, compare_runs);
        let order: Vec<i32> = groups.iter().map(|g| g.index).collect();
        assert_eq!(&order[..1], [4]);
        assert_eq!(&order[3..], [2, 7, 6, 1, 0]);
        let mut pair = [order[1], order[2]];
        pair.sort();
        assert_eq!(pair, [3, 5]);
        assert_eq!(compare_runs(&groups[1], &groups[2]), Ordering::Equal);
        // Bytes compare unsigned, and a prefix sorts first.
        let accent = group(c"\xc3\xa9", c"", c"", 0.0, 0.0, 0);
        let plain = group(c"z", c"", c"", 0.0, 0.0, 0);
        let longer = group(c"zz", c"", c"", 0.0, 0.0, 0);
        assert_eq!(compare_runs(&accent, &plain), Ordering::Greater);
        assert_eq!(compare_runs(&plain, &longer), Ordering::Less);
        let odd = group(c"z", c"", c"", f64::NAN, 0.0, 0);
        assert_eq!(compare_runs(&odd, &plain), Ordering::Equal);
    }
}
