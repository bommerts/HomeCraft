use crate::*;
use std::ffi::{CStr, CString};
/// An opaque pointer in the native document. Only this module creates
/// or releases the underlying Rust cache.
#[repr(C)]
pub struct TerrainCache {
    _opaque: [u8; 0],
}

/// Keeping the perimeter separate from the computed survey preserves
/// handle identity during automatic rebuilds.
#[derive(Default)]
struct SurveyCache {
    field: Option<TerrainOwner>,
    perimeter: Option<json::Owned>,
    stamp: u64,
    last_z: Option<f64>,
    frozen: bool,
}

fn surface_stamp(plan: PlanRef<'_>) -> u64 {
    let t = plan.field(c"terrain");
    let mut stamp = plan.settings().field(c"grade").stamp(0);
    stamp = plan.property(c"foundation.grade").stamp(stamp);
    for key in [
        c"perimeter",
        c"points",
        c"lines",
        c"modifiers",
        c"breaks",
        c"smoothing",
        c"pad",
        c"padMargin",
        c"datum",
        c"elevationMode",
        c"surfaceAt",
        c"refPoint",
        c"quality",
        c"triangles",
        c"clipBuilding",
    ] {
        stamp = t.field(key).stamp(stamp);
    }
    stamp = first_site_floor(plan).field(c"id").stamp(stamp);
    for key in [
        c"walls",
        c"wallTypes",
        c"propertyLines",
        c"paved",
        c"terrainWalls",
        c"fences",
    ] {
        stamp = plan.field(key).stamp(stamp);
    }
    stamp
}

impl SurveyCache {
    fn clear(&mut self) {
        self.field = None;
        self.frozen = false;
    }

    fn refresh(&mut self, library: PlanRef<'_>, plan: PlanRef<'_>) -> Option<&TerrainOwner> {
        let t = plan.field(c"terrain");
        if t.is_null() || t.flag(c"cleared") {
            self.clear();
            return None;
        }
        let freeze = !t.option(c"autoRebuild", true);
        if freeze && self.frozen && self.field.is_some() {
            return self.field.as_ref();
        }
        let stamp = surface_stamp(plan);
        if self.field.is_none() || self.stamp != stamp {
            self.clear();
            self.field = TerrainOwner::compute(library, plan);
            self.stamp = stamp;
        }
        self.frozen = freeze;
        self.field.as_ref()
    }

    fn commit(&mut self, library: PlanRef<'_>, plan: PlanRef<'_>) {
        let t = plan.field(c"terrain");
        if t.is_null() || t.flag(c"cleared") {
            self.clear();
        } else if !t.option(c"autoRebuild", true) {
            self.refresh(library, plan);
        } else {
            self.frozen = false;
        }
    }

    fn outdated(&self, plan: PlanRef<'_>) -> bool {
        let t = plan.field(c"terrain");
        !t.is_null()
            && !t.flag(c"cleared")
            && !t.option(c"autoRebuild", true)
            && self.field.is_some()
            && self.frozen
            && self.stamp != surface_stamp(plan)
    }

    fn outline(&mut self, b: Bounds) -> &mut json::Owned {
        let ring = self.perimeter.get_or_insert_with(json::Owned::empty_array);
        let corners = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
        for (i, p) in corners.into_iter().enumerate() {
            if (i as i32) < ring.view().count() {
                ring.edit().at(i as i32).set_xy(p);
            } else {
                ring.edit().append_owned(owned_point(p));
            }
        }
        ring
    }
}

/// # Safety
/// The supplied document owns its cache and no perimeter views are in use.
#[no_mangle]
pub unsafe extern "C" fn terrain_forget(d: *mut Document) {
    let Some(doc) = (unsafe { d.as_mut() }) else {
        return;
    };
    let cache = std::mem::replace(&mut doc.terrain_cache, null_mut());
    if !cache.is_null() {
        // SAFETY: terrain_reset installed the sole boxed cache. Detach it
        // before releasing the survey and the editable automatic perimeter.
        unsafe { std::mem::drop(Box::from_raw(cache.cast::<SurveyCache>())) };
    }
}

/// # Safety
/// Supply an editable document on its owning thread. No perimeter views
/// survive a reset. Existing survey owners can continue to read their data.
#[no_mangle]
pub unsafe extern "C" fn terrain_reset(d: *mut Document) {
    if d.is_null() {
        return;
    }
    unsafe { terrain_forget(d) };
    let mut cache = Box::<SurveyCache>::default();
    let drawing = unsafe { PlanRef::from_raw((*d).plan) };
    if !drawing.field(c"terrain").option(c"autoRebuild", true) {
        cache.refresh(unsafe { PlanRef::from_raw(scene_library().data) }, drawing);
    }
    unsafe { (*d).terrain_cache = Box::into_raw(cache).cast() };
}

/// # Safety
/// The document owns a writable cache and its plan remains readable.
#[no_mangle]
pub unsafe extern "C" fn terrain_rebuild(d: *mut Document) {
    let Some(doc) = (unsafe { d.as_ref() }) else {
        return;
    };
    if let Some(cache) = unsafe { doc.terrain_cache.cast::<SurveyCache>().as_mut() } {
        cache.clear();
        let (library, plan) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(doc.plan),
            )
        };
        cache.refresh(library, plan);
    }
}

/// # Safety
/// On the document thread the cache is writable and the plan is readable.
#[no_mangle]
pub unsafe extern "C" fn terrain_commit(d: *mut Document) {
    let Some(doc) = (unsafe { d.as_ref() }) else {
        return;
    };
    if let Some(cache) = unsafe { doc.terrain_cache.cast::<SurveyCache>().as_mut() } {
        let (library, plan) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(doc.plan),
            )
        };
        cache.commit(library, plan);
    }
}

/// # Safety
/// The document, cache and plan must be readable for this call.
#[no_mangle]
pub unsafe extern "C" fn terrain_outdated(d: *mut Document) -> bool {
    let Some(doc) = (unsafe { d.as_ref() }) else {
        return false;
    };
    unsafe { doc.terrain_cache.cast::<SurveyCache>().as_ref() }
        .is_some_and(|cache| cache.outdated(unsafe { PlanRef::from_raw(doc.plan) }))
}

/// # Safety
/// Supply a readable terrain on the editor thread. The returned borrowed
/// perimeter expires when the drawing is changed or the cache is reset.
#[no_mangle]
pub unsafe extern "C" fn site_perimeter(t: *mut Json) -> *mut Json {
    if t.is_null() || !editor_available() {
        return null_mut();
    }
    let (terrain, drawing) = unsafe { (PlanRef::from_raw(t), PlanRef::from_raw(plan())) };
    let pts = terrain.field(c"perimeter");
    let cache = app().doc.get().terrain_cache.cast::<SurveyCache>();
    if cache.is_null() || !terrain.same_node(drawing.field(c"terrain")) || pts.count() >= 3 {
        return pts.as_ptr().cast_mut();
    }
    let b = site_extent(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        true,
    );
    if !b.valid {
        return null_mut();
    }
    // SAFETY: editing only the automatic outline leaves the plan unchanged.
    unsafe { &mut *cache }.outline(b).as_mut_ptr()
}

/// # Safety
/// The plan and current scene catalog remain readable. Access to the
/// active document's terrain cache is exclusive for this computation.
pub(crate) unsafe fn acquire_terrain(drawing: PlanRef<'_>) -> Option<TerrainOwner> {
    if !rendering_copy() && !editor_available() {
        return None;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if !rendering_copy() {
        let doc = app().doc.get();
        if drawing.as_ptr() == doc.plan {
            // SAFETY: the cache is separate from the plan. Refresh does
            // not call the UI or hand out a reference to the cache.
            if let Some(cache) = unsafe { doc.terrain_cache.cast::<SurveyCache>().as_mut() } {
                return cache.refresh(library, drawing)?.retain();
            }
        }
    }
    TerrainOwner::compute(library, drawing)
}

/// # Safety
/// Supply a readable drawing. The caller releases the returned reference
/// with terrain_free on the same thread.
#[no_mangle]
pub unsafe extern "C" fn terrain_field(p: *mut Json) -> *mut TerrainField {
    unsafe { acquire_terrain(PlanRef::from_raw(p)) }.map_or(null_mut(), TerrainOwner::into_raw)
}

/// # Safety
/// On the editor thread, the plan and its cache are available for reading.
#[no_mangle]
pub unsafe extern "C" fn site_default_elevation(q: V) -> f64 {
    if !editor_available() {
        return 0.;
    }
    let doc = app().doc.get();
    if let Some(z) =
        unsafe { doc.terrain_cache.cast::<SurveyCache>().as_ref() }.and_then(|cache| cache.last_z)
    {
        return z;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let z = unsafe { acquire_terrain(drawing) }.map_or(0., |owner| owner.view().value(q));
    if plan_units(drawing) >= MM {
        round(z * 2.54) / 2.54
    } else {
        round(z)
    }
}

/// # Safety
/// The editor thread owns the current cache and may update it.
#[no_mangle]
pub unsafe extern "C" fn site_last_elevation(z: f64) {
    if !editor_available() {
        return;
    }
    if let Some(cache) = unsafe { app().doc.get().terrain_cache.cast::<SurveyCache>().as_mut() } {
        cache.last_z = Some(z);
    }
}

pub(crate) fn site_preferences(plan: PlanRef<'_>, site: PlanRef<'_>) -> json::Owned {
    let mut result = site
        .field(c"defaults")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    result.edit().merge_from(plan.settings().field(c"site"));
    result
}

/// # Safety
/// Supply a readable drawing or null while the scene catalog is loaded.
/// The caller owns the resulting preference tree.
#[no_mangle]
pub unsafe extern "C" fn site_prefs(p: *mut Json) -> *mut Json {
    site_preferences(
        unsafe { PlanRef::from_raw(p) },
        unsafe { PlanRef::from_raw(scene_library().data) }.field(c"site"),
    )
    .into_raw()
}

fn terrain_defaults(plan: PlanRef<'_>, site: PlanRef<'_>) -> json::Owned {
    let cfg = site_preferences(plan, site);
    let settings = cfg.view();
    let mut result = site
        .field(c"terrain")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut terrain = result.edit();
    terrain.set_text(c"id", c"terrain");
    terrain.set_flag(c"pad", settings.option(c"pad", true));
    terrain.set_number(c"padMargin", settings.number(c"padMargin", 60.));
    terrain.set_text(c"material", settings.text(c"terrainMaterial"));
    terrain.set_text(c"skirtMaterial", settings.text(c"skirtMaterial"));
    terrain.set_number(c"skirt", settings.number(c"skirt", 24.));
    terrain.set_flag(c"showContours", true);
    terrain.set_null(c"contourInterval");
    terrain.set_null(c"primaryEvery");
    result
}

/// # Safety
/// Called with exclusive access to the active drawing. The returned
/// terrain remains a child of that drawing.
#[no_mangle]
pub unsafe extern "C" fn terrain_edit() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let (mut drawing, site) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data).field(c"site"),
        )
    };
    prepare_terrain(&mut drawing, site);
    drawing.field(c"terrain").as_mut_ptr()
}

pub(crate) fn prepare_terrain(drawing: &mut PlanEdit<'_>, site: PlanRef<'_>) {
    if drawing.view().field(c"terrain").kind() != OBJECT {
        let initial = terrain_defaults(drawing.view(), site);
        drawing.replace(c"terrain", initial);
    }
    let mut terrain = drawing.field(c"terrain");
    for key in [c"perimeter", c"points", c"lines", c"modifiers", c"breaks"] {
        if terrain.view().field(key).kind() == NIL {
            terrain.replace(key, json::Owned::empty_array())
        }
    }
    terrain.set_flag(c"cleared", false);
}

fn bound_value(item: &mut PlanEdit<'_>, key: &CStr, default: f64, lo: f64, hi: f64) {
    let value = item.view().number(key, f64::NAN);
    if !value.is_finite() || value < lo || value > hi {
        let value = if value.is_finite() { value } else { default };
        item.set_number(key, value.clamp(lo, hi));
    }
}

fn site_coord(mut point: PlanEdit<'_>) -> Option<V> {
    if point.view().kind() != OBJECT {
        return None;
    }
    for key in [c"x", c"y"] {
        bound_value(&mut point, key, 0., -10_000_000., 10_000_000.);
    }
    Some(point.view().xy())
}

// Consecutive clicks within half an inch do not form a segment.
// Keep surviving child identities, including any custom point fields.
fn clean_route(mut points: PlanEdit<'_>, closed: bool) -> i32 {
    if points.view().kind() != ARRAY {
        return 0;
    }
    let mut previous = None;
    points.retain_edits(|point| {
        let Some(p) = site_coord(point) else {
            return false;
        };
        if previous.is_some_and(|prev| dist(prev, p) <= 0.5) {
            return false;
        }
        previous = Some(p);
        true
    });
    let rows = points.view();
    let n = rows.count();
    if closed && n > 2 && dist(rows.at(0).xy(), rows.at(n - 1).xy()) <= 0.5 {
        points.remove(n - 1)
    }
    points.view().count()
}

fn bound_gates(fence: &mut PlanEdit<'_>) {
    let gates = fence.view().field(c"gates");
    if gates.is_null() {
        return;
    }
    if gates.kind() != ARRAY {
        fence.unset(c"gates");
        return;
    }
    let route = fence.view().field(c"pts");
    let total = SitePath::Saved(route).length(fence.view().flag(c"closed"));
    let mut gates = fence.field(c"gates");
    gates.retain_edits(|mut gate| {
        if gate.view().kind() != OBJECT || total < 12. {
            return false;
        }
        let upper = if gate.view().num(c"width") > total {
            (total - 12.).max(12.)
        } else {
            total
        };
        bound_value(&mut gate, c"width", 42., 12., upper);
        let half = gate.view().num(c"width") / 2.;
        bound_value(&mut gate, c"s", 0., half, total - half);
        true
    });
    if gates.view().count() == 0 {
        fence.unset(c"gates")
    }
}

fn clean_site_item(mut item: PlanEdit<'_>, group: &CStr, site: PlanRef<'_>, loading: bool) -> bool {
    if item.view().kind() != OBJECT {
        return false;
    }
    if item.view().id().is_empty() {
        let Some(&prefix) = group.to_bytes().first() else {
            return false;
        };
        item.set_text(c"id", &entity_name(prefix));
    }
    let mut closed = item.view().flag(c"closed");
    match group.to_bytes() {
        b"points" | b"lines" => {
            let point = group == c"points";
            if point && site_coord(item.field(c"p")).is_none() {
                return false;
            }
            bound_value(&mut item, c"z", 0., -10_000_000., 10_000_000.);
            if point {
                return true;
            }
        }
        b"modifiers" => {
            if !matches!(
                item.view().text(c"kind").to_bytes(),
                b"hill" | b"valley" | b"flat" | b"raised" | b"lowered" | b"hole"
            ) {
                return false;
            }
            bound_value(&mut item, c"height", 48., -1_000_000., 1_000_000.);
            if site_coord(item.field(c"c")).is_some() {
                bound_value(&mut item, c"r", 60., 0., 1_000_000.);
                return item.view().num(c"r") >= 6.;
            }
            item.unset(c"c");
            closed = true;
        }
        b"paved" => {
            if item.view().is(c"shape", c"polygon") {
                item.set_text(c"shape", c"area");
            }
            closed = item.view().is(c"shape", c"area");
            if !closed && !item.view().is(c"shape", c"line") {
                item.set_text(c"shape", c"line");
            }
            let styles = site.field(c"paved");
            if loading && styles.field(item.view().text(c"kind")).is_null() {
                item.set_text(c"kind", c"path");
            }
            if item.view().text(c"material").is_empty() {
                item.set_text(c"material", c"concrete");
            }
            bound_value(&mut item, c"width", 48., 1., 100_000.);
            bound_value(&mut item, c"thickness", 4., 0.01, 240.);
            if !item.view().field(c"raise").is_null() {
                bound_value(&mut item, c"raise", 1., -10_000., 10_000.);
            } else if loading {
                let raise = styles.field(item.view().text(c"kind")).number(c"raise", 1.);
                item.set_number(c"raise", raise);
            }
        }
        b"terrainWalls" => {
            if loading
                && site
                    .field(c"walls")
                    .field(item.view().text(c"kind"))
                    .is_null()
            {
                item.set_text(c"kind", c"wall");
            }
            if item.view().text(c"material").is_empty() {
                item.set_text(c"material", c"concrete");
            }
            bound_value(&mut item, c"height", 24., 0., 2400.);
            bound_value(&mut item, c"thickness", 8., 0.01, 240.);
            closed = false;
        }
        b"fences" => {
            if loading
                && site
                    .field(c"styles")
                    .field(item.view().text(c"style"))
                    .is_null()
            {
                item.set_text(c"style", c"privacy");
            }
            bound_value(&mut item, c"height", 72., 1., 600.);
            bound_value(&mut item, c"postSpacing", 96., 12., 1200.);
        }
        b"breaks" => closed = false,
        _ => {}
    }
    if clean_route(item.field(c"pts"), closed) < if closed { 3 } else { 2 } {
        return false;
    }
    if group == c"fences" {
        bound_gates(&mut item);
    }
    true
}

fn clean_terrain(mut terrain: PlanEdit<'_>, defaults: Option<PlanRef<'_>>) {
    if terrain.view().id().is_empty() {
        terrain.set_text(c"id", c"terrain");
    }
    let perimeter = terrain.view().field(c"perimeter");
    if perimeter.kind() != ARRAY
        || (perimeter.count() != 0 && clean_route(terrain.field(c"perimeter"), true) < 3)
    {
        terrain.replace(c"perimeter", json::Owned::empty_array());
    }
    if let Some(defaults) = defaults {
        let old = terrain.view();
        if old.num(c"contourInterval") == 12.
            && old.number(c"primaryEvery", 5.) == 5.
            && !old.flag(c"customContours")
        {
            terrain.set_null(c"contourInterval");
            terrain.set_null(c"primaryEvery");
        }
        if !matches!(
            terrain.view().text(c"elevationMode").to_bytes(),
            b"auto" | b"reference" | b"contour0" | b"pad"
        ) {
            let pad = terrain.view().number(c"datum", f64::NAN).is_finite();
            terrain.set_text(c"elevationMode", if pad { c"pad" } else { c"auto" });
        }
        for item in defaults.children() {
            if let Some(key) = item.key().filter(|key| terrain.view().field(key).is_null()) {
                terrain.copy_value(key, item);
            }
        }
    }
    if !terrain.view().field(c"refPoint").is_null()
        && site_coord(terrain.field(c"refPoint")).is_none()
    {
        terrain.unset(c"refPoint");
    }
    for (name, default, low, high) in [
        (c"contourInterval", 12., 0.1, 1_000_000.),
        (c"primaryEvery", 5., 1., 1000.),
    ] {
        if terrain.view().number(name, f64::NAN).is_finite() {
            bound_value(&mut terrain, name, default, low, high);
        }
    }
    for (name, default, low, high) in [
        (c"contourSmoothing", 1., 0., 6.),
        (c"triangles", 32_000., 200., 124_000.),
        (c"padMargin", 60., 0., 100_000.),
        (c"skirt", 24., 0., 1_000_000.),
    ] {
        if !terrain.view().field(name).is_null() {
            bound_value(&mut terrain, name, default, low, high);
        }
    }
}

fn normalize_site(mut plan: PlanEdit<'_>, site: PlanRef<'_>, loading: bool) {
    let terrain = plan.view().field(c"terrain");
    if terrain.kind() == OBJECT {
        let defaults = loading.then(|| terrain_defaults(plan.view(), site));
        clean_terrain(
            plan.field(c"terrain"),
            defaults.as_ref().map(json::Owned::view),
        );
    } else if !terrain.is_null() {
        plan.unset(c"terrain");
    }
    let clean = |parent: &mut PlanEdit<'_>, key: &CStr| {
        if !parent.view().field(key).is_null() {
            parent
                .require_array(key)
                .retain_edits(|row| clean_site_item(row, key, site, loading));
        }
    };
    let mut terrain = plan.field(c"terrain");
    for key in [c"points", c"lines", c"modifiers", c"breaks"] {
        clean(&mut terrain, key);
    }
    for key in [c"propertyLines", c"paved", c"fences", c"terrainWalls"] {
        clean(&mut plan, key);
    }
}

/// # Safety
/// The plan is null or exclusively editable. The current scene supplies
/// a separate read-only catalog for defaults and migration.
#[no_mangle]
pub unsafe extern "C" fn site_normalize(p: *mut Json, loading: bool) {
    let site = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"site");
    normalize_site(unsafe { PlanEdit::from_raw(p) }, site, loading);
}

pub(crate) fn site_open_path(o: PlanRef<'_>, group: &std::ffi::CStr) -> bool {
    match group.to_bytes() {
        b"paved" => o.is(c"shape", c"line"),
        b"terrainWalls" | b"breaks" => true,
        b"propertyLines" | b"lines" | b"fences" => !o.flag(c"closed"),
        _ => false,
    }
}

pub(crate) fn site_path_group(group: &std::ffi::CStr) -> bool {
    matches!(
        group.to_bytes(),
        b"paved"
            | b"fences"
            | b"terrainWalls"
            | b"propertyLines"
            | b"lines"
            | b"modifiers"
            | b"breaks"
            | b"terrain"
    )
}

/// # Safety
/// The current plan and supplied object must be readable.
#[no_mangle]
pub unsafe extern "C" fn site_is_open(o: *mut Json) -> bool {
    let object = unsafe { PlanRef::from_raw(o) };
    entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .is_some_and(|(group, _)| site_open_path(object, group))
}

/// # Safety
/// The current plan and supplied object must be readable.
#[no_mangle]
pub unsafe extern "C" fn site_is_path(o: *mut Json) -> bool {
    let object = unsafe { PlanRef::from_raw(o) };
    entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .is_some_and(|(group, _)| site_path_group(group))
}

pub(crate) fn offset_path(path: &[V], width: f64, closed: bool) -> Vec<V> {
    if path.len() < 2 {
        return Vec::new();
    }
    let mut result = Vec::with_capacity(path.len());
    let n = path.len();
    for (i, &p) in path.iter().enumerate() {
        let a = path[(i + n - 1) % n];
        let b = path[(i + 1) % n];
        let mut n1 = perp(unit(sub(p, a)));
        let mut n2 = perp(unit(sub(b, p)));
        if !closed {
            if i == 0 {
                n1 = n2;
            }
            if i == n - 1 {
                n2 = n1;
            }
        }
        let normal = add(n1, n2);
        let denom = dot(normal, n2);
        if denom < 0.125 {
            result.push(add(p, mul(n1, width)));
            result.push(add(p, mul(n2, width)));
        } else {
            result.push(add(p, mul(normal, width / denom)));
        }
    }
    result
}

/// # Safety
/// The path is readable. The caller owns the resulting point array.
#[no_mangle]
pub unsafe extern "C" fn site_offset(path: *mut Json, width: f64, closed: bool) -> *mut Json {
    let points = outline_points(unsafe { PlanRef::from_raw(path) });
    owned_ring(offset_path(&points, width, closed)).into_raw()
}

/// Widen the center line, reversing the second edge to close the polygon.
pub(crate) fn paving_points(object: PlanRef<'_>) -> Vec<V> {
    if !object.is(c"shape", c"line") {
        return path_points(object, true);
    }
    let line = path_points(object, false);
    let r = object.num(c"width") * 0.5;
    let mut ring = offset_path(&line, r, false);
    ring.extend(offset_path(&line, -r, false).into_iter().rev());
    ring
}

pub(crate) fn paving_polygon(object: PlanRef<'_>) -> json::Owned {
    if object.is(c"shape", c"line") {
        owned_ring(paving_points(object))
    } else {
        terrain_path(object, true)
    }
}

/// # Safety
/// The supplied object is readable. The caller owns the resulting ring.
#[no_mangle]
pub unsafe extern "C" fn site_polygon(o: *mut Json) -> *mut Json {
    paving_polygon(unsafe { PlanRef::from_raw(o) }).into_raw()
}

fn curved_shape(cmd: i32) -> bool {
    return cmd == SITE_ROUND
        || cmd == SITE_KIDNEY
        || cmd == SITE_BED_ROUND
        || cmd == SITE_BED_KIDNEY
        || cmd == SITE_GRASS_ROUND
        || cmd == SITE_POND_ROUND
        || cmd == SITE_POND_KIDNEY
        || cmd == SITE_STEP_ROUND;
}

#[no_mangle]
pub extern "C" fn site_shape_tool(cmd: i32) -> bool {
    return cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || cmd == SITE_ELEVATION
        || (cmd >= SITE_FLAT && cmd <= SITE_HOLE)
        || cmd == SITE_DRIVE_LINE
        || cmd == SITE_WALK_LINE
        || cmd == SITE_POLYGON
        || (cmd >= SITE_ROUND && cmd <= SITE_STEP_ROUND);
}

#[no_mangle]
pub extern "C" fn site_spline(cmd: i32) -> bool {
    return (curved_shape(cmd) as i32) != 0
        || cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || cmd == SITE_SPLINE
        || cmd == SITE_WALK_CURVE
        || cmd == SITE_DRIVE_CURVE
        || cmd == SITE_WALL_CURVE
        || cmd == SITE_RETAIN_CURVE
        || cmd == SITE_CURB_CURVE;
}

pub(crate) fn site_shape_points(cmd: i32, a: V, b: V, metric: bool, zoom: f64) -> json::Owned {
    let kidney = matches!(cmd, SITE_KIDNEY | SITE_BED_KIDNEY | SITE_POND_KIDNEY);
    let size = match cmd {
        SITE_ELEVATION if metric => 600. / 25.4,
        SITE_ELEVATION => 96.,
        SITE_DRIVE_LINE => 144.,
        SITE_WALK_LINE => 48.,
        SITE_STEP => 24.,
        _ if metric => 4000. / 25.4,
        _ => 120.,
    };
    let mut center = mul(add(a, b), 0.5);
    let mut radius = v((b.x - a.x).abs() / 2., (b.y - a.y).abs() / 2.);
    if radius.x < 3. || radius.y < 3. || dist(a, b) * zoom.max(0.002) < 6. {
        let area = match (metric, kidney) {
            (true, true) => 6. / 0.00064516,
            (true, false) => 13.6 / 0.00064516,
            (false, true) => 67. * 144.,
            (false, false) => 150. * 144.,
        };
        let h = if curved_shape(cmd) {
            (area / if kidney { 2.6 } else { std::f64::consts::PI }).sqrt()
        } else {
            size / 2.
        };
        radius = v(h, h);
        center = a;
    }
    if !curved_shape(cmd) {
        return owned_ring([
            sub(center, radius),
            add(center, v(radius.x, -radius.y)),
            add(center, radius),
            add(center, v(-radius.x, radius.y)),
        ]);
    }
    const CURVE: [(f64, f64); 9] = [
        (-1., -1.),
        (0.1, -1.),
        (1., -0.85),
        (1., 0.35),
        (0.55, 1.),
        (-0.15, 0.9),
        (-0.2, 0.15),
        (-0.75, 0.1),
        (-1., -0.3),
    ];
    let corner = |dir: V| {
        let q = add(center, v(dir.x * radius.x * 1.1, dir.y * radius.y * 1.1));
        v(
            (q.x * 100. + 0.5).floor() / 100.,
            (q.y * 100. + 0.5).floor() / 100.,
        )
    };
    if kidney {
        owned_ring(CURVE.into_iter().map(|(x, y)| corner(v(x, y))))
    } else {
        owned_ring(
            (0..8).map(|i| corner(rotate(v(1., 0.), std::f64::consts::PI * f64::from(i) / 4.))),
        )
    }
}

/// # Safety
/// The active plan supplies the display units. The caller takes
/// ownership of the returned independent point list.
#[no_mangle]
pub unsafe extern "C" fn site_shape(cmd: i32, a: V, b: V) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let metric = plan_units(unsafe { PlanRef::from_raw(plan()) }) >= MM;
    site_shape_points(cmd, a, b, metric, tool_zoom()).into_raw()
}

pub(crate) fn site_material<'a>(
    lookup: SurfaceLookup<'a>,
    owner: PlanRef<'a>,
) -> &'a std::ffi::CStr {
    let paint = lookup.override_for(owner, c"surface");
    if !paint.is_empty() {
        return paint;
    }
    let base = owner.text(c"material");
    if base.is_empty() {
        c"concrete"
    } else {
        base
    }
}

/// # Safety
/// The plan, owner and active catalog must remain readable. The result
/// borrows the supplied plan or owner, or is the static default.
#[no_mangle]
pub unsafe extern "C" fn site_surface(p: *mut Json, o: *mut Json) -> *mut i8 {
    // SAFETY: the source trees stay live through the returned borrow.
    unsafe { site_material(SurfaceLookup::active(p), PlanRef::from_raw(o)) }
        .as_ptr()
        .cast_mut()
}

pub(crate) fn site_distance(item: PlanRef<'_>) -> f64 {
    if item.flag(c"spline") {
        SitePath::Points(&path_points(item, false)).length(false)
    } else {
        SitePath::Saved(item.field(c"pts")).length(false)
    }
}

/// # Safety
/// The supplied item is readable during the measurement.
#[no_mangle]
pub unsafe extern "C" fn site_run_length(o: *mut Json) -> f64 {
    site_distance(unsafe { PlanRef::from_raw(o) })
}

#[derive(Clone, Copy)]
struct PavingJoin {
    index: i32,
    prepend: bool,
    reverse: bool,
}

fn matching_section(library: PlanRef<'_>, drawing: PlanRef<'_>, added: i32) -> Option<PavingJoin> {
    let rows = drawing.field(c"paved");
    let section = rows.at(added);
    let path = section.field(c"pts");
    if !section.is(c"shape", c"line")
        || section.flag(c"spline")
        || path.kind() != ARRAY
        || !(2..=4094).contains(&path.count())
    {
        return None;
    }
    let lookup = SurfaceLookup {
        plan: drawing,
        library,
        loaded: library,
    };
    let material = site_material(lookup, section);
    for i in 0..added {
        let other = rows.at(i);
        let old = other.field(c"pts");
        if !other.is(c"shape", c"line")
            || !other.is(c"kind", section.text(c"kind"))
            || other.flag(c"spline")
            || site_material(lookup, other) != material
            || (section.num(c"width") - other.num(c"width")).abs() > 0.5
            || other.flag(c"curb") != section.flag(c"curb")
            || old.kind() != ARRAY
            || old.count() < 2
            || old.count() > 4096 - path.count()
        {
            continue;
        }
        for prepend in [false, true] {
            let end = old.at(if prepend { 0 } else { old.count() - 1 }).xy();
            for reverse in [false, true] {
                let start = path.at(if reverse { path.count() - 1 } else { 0 }).xy();
                if dist(end, start) < 1. {
                    return Some(PavingJoin {
                        index: i,
                        prepend,
                        reverse,
                    });
                }
            }
        }
    }
    None
}

/// The new path is the last row. Keep the earlier row's ID and common
/// endpoint, moving the remaining vertices with their original attributes.
fn join_section(library: PlanRef<'_>, drawing: &mut PlanEdit<'_>, added: i32) -> i32 {
    let Some(join) = matching_section(library, drawing.view(), added) else {
        return added;
    };
    let mut rows = drawing.field(c"paved");
    let mut next = rows.at(added).field(c"pts").take_rows();
    let old = rows.at(join.index).field(c"pts").take_rows();
    if join.reverse {
        next.reverse();
    }
    let mut path = json::Owned::empty_array();
    let mut output = path.edit();
    let extra = next.into_iter().skip(1);
    if join.prepend {
        for point in extra.rev().chain(old) {
            output.append_owned(point);
        }
    } else {
        for point in old.into_iter().chain(extra) {
            output.append_owned(point);
        }
    }
    rows.at(join.index).replace(c"pts", path);
    rows.remove(added);
    join.index
}

fn paved_kind(cmd: i32) -> &'static CStr {
    if cmd == DRIVE || cmd == SITE_DRIVE_CURVE || cmd == SITE_DRIVE_LINE {
        return c"driveway";
    }
    if cmd == SIDEWALK || cmd == SITE_WALK_CURVE || cmd == SITE_WALK_LINE {
        return c"sidewalk";
    }
    if cmd == SITE_PATH {
        return c"path";
    }
    if cmd >= SITE_BED && cmd <= SITE_BED_KIDNEY {
        return c"garden-bed";
    }
    if cmd == SITE_GRASS || cmd == SITE_GRASS_ROUND {
        return c"grass";
    }
    if cmd >= SITE_POND && cmd <= SITE_POND_KIDNEY {
        return c"pond";
    }
    if cmd == SITE_STEP || cmd == SITE_STEP_ROUND {
        return c"stepping";
    }
    return c"patio";
}

fn path_tool(cmd: i32) -> bool {
    return cmd == DRIVE
        || cmd == SIDEWALK
        || cmd == SITE_DRIVE_CURVE
        || cmd == SITE_WALK_CURVE
        || cmd == SITE_PATH;
}

#[no_mangle]
pub extern "C" fn site_placement(cmd: i32) -> bool {
    return cmd == DRIVE
        || cmd == SIDEWALK
        || cmd == SITE_POLYGON
        || (cmd >= SITE_DRIVE_CURVE && cmd <= SITE_FENCE);
}

const SESSION_PAVING: [&CStr; 6] = [
    c"path",
    c"patio",
    c"garden-bed",
    c"pond",
    c"grass",
    c"stepping",
];

fn paving_slot(kind: &CStr) -> Option<usize> {
    SESSION_PAVING.iter().position(|&name| name == kind)
}
fn width_key(kind: &CStr) -> &'static CStr {
    match kind.to_bytes() {
        b"driveway" => c"drivewayWidth",
        b"sidewalk" => c"sidewalkWidth",
        _ => c"pathWidth",
    }
}
fn material_key(kind: &CStr) -> &'static CStr {
    if kind == c"driveway" {
        c"drivewayMaterial"
    } else {
        c"sidewalkMaterial"
    }
}
fn paving_material<'a>(
    site: PlanRef<'a>,
    values: PlanRef<'a>,
    preset: &'a AppPart0,
    kind: &CStr,
) -> &'a CStr {
    if let Some(index) = paving_slot(kind) {
        let key = fixed_cstr(&preset.material[index]);
        if !key.is_empty() {
            return key;
        }
    }
    if kind == c"driveway" || kind == c"sidewalk" {
        values.text(material_key(kind))
    } else {
        site.field(c"paved").field(kind).text(c"material")
    }
}

fn preset_fence_style<'a>(values: PlanRef<'a>, preset: &'a AppPart0) -> &'a CStr {
    let selected = fixed_cstr(&preset.style);
    if selected.is_empty() {
        values.text(c"fenceStyle")
    } else {
        selected
    }
}

fn fence_height(styles: PlanRef<'_>, values: PlanRef<'_>, style: &CStr) -> f64 {
    let height = styles.field(style).number(c"height", 72.);
    if values.is(c"fenceStyle", style) {
        values.number(c"fenceHeight", height)
    } else {
        height
    }
}

fn preset_height(site: PlanRef<'_>, values: PlanRef<'_>, preset: &AppPart0) -> f64 {
    if preset.height > 0. {
        preset.height
    } else {
        fence_height(
            site.field(c"styles"),
            values,
            preset_fence_style(values, preset),
        )
    }
}

fn reset_site_preset(mut preset: AppPart0, cmd: i32) -> AppPart0 {
    if cmd == SITE_FENCE {
        preset.style[0] = 0;
        preset.height = 0.;
    } else if let Some(index) = paving_slot(paved_kind(cmd)) {
        preset.material[index][0] = 0;
    }
    preset
}

struct FenceDefaults {
    styles: json::Owned,
    values: json::Owned,
    style: std::cell::Cell<[i8; 32]>,
    height: std::cell::Cell<f64>,
    previous: std::cell::Cell<f64>,
}

impl FenceDefaults {
    fn change(&self, mut edits: PlanEdit<'_>) -> Option<(f64, bool)> {
        let style = edits.view().text(c"style");
        let mut update = None;
        if !style.is_empty() && style != fixed_cstr(&self.style.get()) {
            self.style.set(fixed_text(style));
            let height = fence_height(self.styles.view(), self.values.view(), style);
            self.height.set(height);
            let reset =
                !edits.view().has(c"height") || edits.view().num(c"height") == self.previous.get();
            if reset {
                edits.unset(c"height");
            }
            update = Some((height, reset));
        }
        self.previous
            .set(edits.view().number(c"height", self.height.get()));
        update
    }
}

unsafe extern "C" fn new_fence_changed(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<FenceDefaults>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if let Some(Some((height, refresh))) = ui.edit(|edits| state.change(edits)) {
        inspector_number_default(h, c"height", height, None);
        if refresh {
            ui.refresh(c"height");
        }
    }
}

fn fence_fields(height: f64) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("New fences");
    fields
        .add(page, c"style", wide_str!("Style"), CHOICE)
        .options(fixed_cstr(&fence_styles));
    fields
        .add(page, c"height", wide_str!("Height"), POSITIVE)
        .range(height, 12., 144.);
    fields
        .add(page, c"_scope", wide_str!("Applies to"), READ_FIELD)
        .options(c"New fences this session");
    fields
}

fn paving_fields(site: PlanRef<'_>, values: PlanRef<'_>, cmd: i32) -> InspectorFields {
    let page = wide_str!("New paving");
    let kind = paved_kind(cmd);
    let mut fields = InspectorFields::default();
    if path_tool(cmd) {
        let (lo, hi) = if kind == c"driveway" {
            (24., 600.)
        } else {
            (12., 240.)
        };
        fields
            .add(page, c"width", wide_str!("Width"), POSITIVE)
            .range(values.num(width_key(kind)), lo, hi);
    }
    let material = fields.add(page, c"material", wide_str!("Material"), CHOICE);
    if let Some(items) = site.field(c"materials").duplicate() {
        material.items(items);
    }
    fields
        .add(page, c"_scope", wide_str!("Applies to"), READ_FIELD)
        .options(if paving_slot(kind).is_none() {
            c"Plan defaults"
        } else if path_tool(cmd) {
            c"Plan width, session material"
        } else {
            c"New objects this session"
        });
    fields
}

fn same_preset(a: AppPart0, b: AppPart0) -> bool {
    a.style == b.style && a.material == b.material && a.height.to_bits() == b.height.to_bits()
}

unsafe fn new_site_options(cmd: i32, reset: bool) {
    if !site_placement(cmd) || !on_editor_thread() {
        return;
    }
    let editor = app();
    let generation = tool_generation();
    let preset = editor.site_preset.get();
    if reset {
        editor.site_preset.set(reset_site_preset(preset, cmd));
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let (site, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data).field(c"site"),
            PlanRef::from_raw(plan()),
        )
    };
    let values = site_preferences(drawing, site);
    let mut draft = json::Owned::empty_object();
    let mut next = preset;
    if cmd == SITE_FENCE {
        let style = preset_fence_style(values.view(), &preset).to_owned();
        let height = preset_height(site, values.view(), &preset);
        draft.edit().set_text(c"style", &style);
        let data = FenceDefaults {
            styles: site
                .field(c"styles")
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object),
            values,
            style: std::cell::Cell::new(fixed_text(&style)),
            height: std::cell::Cell::new(height),
            previous: std::cell::Cell::new(height),
        };
        let Some(callback) = InspectorContext::register(std::rc::Rc::new(data)) else {
            return;
        };
        let options = Inspector {
            context: callback.token(),
            on_edit: Some(new_fence_changed),
            ..Default::default()
        };
        if !unsafe {
            fence_fields(height).edit_using(wide_str!("New Fence Settings"), &mut draft, options)
        } || !unsafe { mark.current() }
            || generation != tool_generation()
            || editor.variant.get() != cmd
            || !same_preset(preset, editor.site_preset.get())
        {
            return;
        }
        if !draft.view().is(c"style", &style) {
            next.style = fixed_text(draft.view().text(c"style"));
            next.height = 0.;
        }
        if draft.view().has(c"height") {
            next.height = draft.view().num(c"height");
        }
        editor.site_preset.set(next);
    } else {
        let kind = paved_kind(cmd);
        let material = paving_material(site, values.view(), &preset, kind).to_owned();
        let mut fields = paving_fields(site, values.view(), cmd);
        draft.edit().set_text(c"material", &material);
        if !unsafe { fields.edit(wide_str!("New Paving Settings"), &mut draft) }
            || !unsafe { mark.current() }
            || generation != tool_generation()
            || editor.variant.get() != cmd
            || !same_preset(preset, editor.site_preset.get())
        {
            return;
        }
        let width = width_key(kind);
        let edit = draft.view();
        let resized =
            edit.has(c"width") && (values.view().num(width) - edit.num(c"width")).abs() > 1e-6;
        let painted = !edit.is(c"material", &material);
        let index = paving_slot(kind);
        if let Some(index) = index.filter(|_| painted) {
            next.material[index] = fixed_text(edit.text(c"material"));
            editor.site_preset.set(next);
        }
        if resized || (painted && index.is_none()) {
            let mut settings = unsafe { PlanEdit::from_raw(plan()) }.into_field(c"settings");
            let mut site = settings.ensure_object(c"site");
            if resized {
                site.set_number(width, edit.num(c"width"));
            }
            if index.is_none() && painted {
                site.set_text(material_key(kind), edit.text(c"material"));
            }
            unsafe { changed(true) };
        }
    }
}

fn open_site_path(cmd: i32) -> bool {
    path_tool(cmd)
        || matches!(
            cmd,
            SITE_LINE | SITE_SPLINE | SITE_BREAK | SITE_FENCE | SITE_PROPERTY | SITE_WALL
                ..=SITE_CURB_CURVE
        )
}

fn site_collection(cmd: i32) -> &'static CStr {
    match cmd {
        SITE_BOUNDARY => c"terrain",
        SITE_BREAK => c"breaks",
        SITE_SPLINE | SITE_LINE | SITE_ELEVATION => c"lines",
        SITE_HILL | SITE_VALLEY | SITE_FLAT..=SITE_HOLE => c"modifiers",
        SITE_PROPERTY => c"propertyLines",
        SITE_FENCE => c"fences",
        SITE_WALL..=SITE_CURB_CURVE => c"terrainWalls",
        _ => c"paved",
    }
}

fn set_modifier(row: &mut PlanEdit<'_>, values: PlanRef<'_>, cmd: i32) {
    let (kind, height) = match cmd {
        SITE_HILL => (c"hill", c"hillHeight"),
        SITE_VALLEY => (c"valley", c"valleyDepth"),
        SITE_FLAT => (c"flat", c""),
        SITE_RAISED => (c"raised", c"raisedHeight"),
        SITE_LOWERED => (c"lowered", c"loweredDepth"),
        _ => (c"hole", c""),
    };
    row.set_text(c"kind", kind);
    row.set_number(c"height", values.num(height));
    if site_spline(cmd) {
        row.set_flag(c"spline", true);
    }
}

fn set_wall_defaults(row: &mut PlanEdit<'_>, site: PlanRef<'_>, values: PlanRef<'_>, cmd: i32) {
    let curb = cmd >= SITE_CURB;
    let kind = if curb {
        c"curb"
    } else if cmd >= SITE_RETAIN {
        c"retaining"
    } else {
        c"wall"
    };
    let definition = site.field(c"walls").field(kind);
    row.set_text(c"kind", kind);
    row.set_number(
        c"height",
        values.num(if curb {
            c"curbHeight"
        } else {
            c"terrainWallHeight"
        }),
    );
    row.set_number(c"thickness", definition.num(c"thickness"));
    row.set_text(c"material", definition.text(c"material"));
    row.set_flag(c"spline", site_spline(cmd));
}

fn set_paving(
    row: &mut PlanEdit<'_>,
    site: PlanRef<'_>,
    values: PlanRef<'_>,
    preset: &AppPart0,
    cmd: i32,
) {
    let kind = paved_kind(cmd);
    let definition = site.field(c"paved").field(kind);
    let thickness = match kind.to_bytes() {
        b"driveway" => values.num(c"drivewayThickness"),
        b"sidewalk" => values.num(c"sidewalkThickness"),
        _ if path_tool(cmd) => values.num(c"pavingThickness"),
        _ => definition.num(c"thickness"),
    };
    row.set_text(c"kind", kind);
    row.set_text(c"shape", if path_tool(cmd) { c"line" } else { c"area" });
    row.set_text(c"material", paving_material(site, values, preset, kind));
    row.set_number(c"width", values.num(width_key(kind)));
    row.set_number(c"raise", definition.num(c"raise"));
    row.set_number(c"thickness", thickness);
    row.set_flag(c"curb", kind == c"driveway" && values.flag(c"drivewayCurb"));
    row.set_number(c"curbHeight", values.num(c"curbHeight"));
    row.set_flag(c"spline", site_spline(cmd));
}

#[derive(Clone, Copy)]
enum SiteTarget {
    Terrain,
    Item(PlacedRow),
}

impl SiteTarget {
    fn edit(self, drawing: PlanEdit<'_>) -> PlanEdit<'_> {
        match self {
            Self::Terrain => drawing.into_field(c"terrain"),
            Self::Item(row) => row.edit(drawing),
        }
    }
}

fn add_site_item(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    preset: &AppPart0,
    cmd: i32,
    points: json::Owned,
) -> Option<SiteTarget> {
    let n = points.view().count();
    if n < sketch_minimum(!open_site_path(cmd)) {
        return None;
    }
    let site = library.field(c"site");
    let settings = site_preferences(drawing.view(), site);
    let values = settings.view();
    let group = site_collection(cmd);
    let mut parent = if cmd == SITE_BOUNDARY || terrain_group(group) {
        if drawing.view().field(c"terrain").kind() != OBJECT {
            let initial = terrain_defaults(drawing.view(), site);
            drawing.replace(c"terrain", initial);
        }
        let mut terrain = drawing.field(c"terrain");
        terrain.set_flag(c"cleared", false);
        if cmd == SITE_BOUNDARY {
            terrain.replace(c"perimeter", points);
            return Some(SiteTarget::Terrain);
        }
        terrain
    } else {
        drawing.reborrow()
    };
    let index = parent.view().field(group).count();
    let mut row = parent.append_entity(group, None);
    if row.view().is_null() {
        return None;
    }
    match group.to_bytes() {
        b"breaks" => {}
        b"lines" => {
            row.set_number(c"z", 0.);
            row.set_flag(c"closed", cmd == SITE_ELEVATION);
            row.set_flag(c"spline", cmd == SITE_SPLINE);
        }
        b"modifiers" => set_modifier(&mut row, values, cmd),
        b"propertyLines" => {
            row.set_flag(c"closed", n > 2);
            row.set_flag(c"showBearings", true);
        }
        b"fences" => {
            row.set_text(c"style", preset_fence_style(values, preset));
            row.set_number(c"height", preset_height(site, values, preset));
            row.set_number(c"postSpacing", values.number(c"postSpacing", 96.));
        }
        b"terrainWalls" => set_wall_defaults(&mut row, site, values, cmd),
        _ => set_paving(&mut row, site, values, preset, cmd),
    }
    let closed = matches!(cmd, SITE_FENCE | SITE_PROPERTY | SITE_LINE | SITE_SPLINE)
        && n >= 4
        && dist(points.view().at(0).xy(), points.view().at(n - 1).xy()) < 0.5;
    row.replace(c"pts", points);
    if closed {
        row.set_flag(c"closed", true);
        row.field(c"pts").remove(n - 1);
    }
    let index = if matches!(cmd, DRIVE | SIDEWALK) {
        join_section(library, &mut drawing, index)
    } else {
        index
    };
    Some(SiteTarget::Item(PlacedRow { group, index }))
}

/// # Safety
/// The host lends an editable plan and readable path on the editor thread.
/// Copy the path first as the input may belong to the plan. The returned
/// address remains valid only until the next edit to that plan.
#[no_mangle]
pub unsafe extern "C" fn site_create(p: *mut Json, cmd: i32, pts: *mut Json) -> *mut Json {
    if !editor_available() || p.is_null() {
        return null_mut();
    }
    let Some(points) = unsafe { PlanRef::from_raw(pts) }.duplicate() else {
        return null_mut();
    };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(target) = add_site_item(
        library,
        drawing.reborrow(),
        &app().site_preset.get(),
        cmd,
        points,
    ) else {
        return null_mut();
    };
    target.edit(drawing).as_mut_ptr()
}

/// Sketch points belong to the editor for this call. Take an independent
/// copy before opening any dialog or changing tools.
unsafe extern "C" fn finish_site(pts: *mut Json) {
    if !editor_available() {
        return;
    }
    if let Some(points) = unsafe { PlanRef::from_raw(pts) }.duplicate() {
        unsafe { install_site_path(points) };
    }
}

fn elevation_sample(points: PlanRef<'_>, cmd: i32) -> V {
    let start = points.at(0).xy();
    if cmd == SITE_ELEVATION && points.count() == 4 {
        mul(add(start, points.at(2).xy()), 0.5)
    } else {
        start
    }
}

unsafe fn choose_elevation(position: V) -> Option<f64> {
    let dispatch = PointerDispatch::current();
    let mark = unsafe { PropertyMark::capture() }?;
    let mut draft = json::Owned::empty_object();
    draft
        .edit()
        .set_number(c"z", unsafe { site_default_elevation(position) });
    let mut form = PropertyForm::new(wide_str!("Elevation"));
    form.add(
        PropertyTarget::Item,
        draft.view(),
        c"z",
        wide_str!("Elevation"),
        DISTANCE,
    );
    if !unsafe { form.edit_private(draft.edit()) }
        || dispatch != PointerDispatch::current()
        || !unsafe { mark.current() }
    {
        return None;
    }
    Some(draft.view().num(c"z"))
}

unsafe fn return_to_site_selection() -> bool {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    unsafe { switch_tool(SELECT_TOOL) && mark.current() }
}

/// The sketch and dialog data are private. Acquire the drawing for writing
/// only after any tool or elevation callback has finished.
unsafe fn install_site_path(points: json::Owned) {
    let cmd = app().variant.get();
    let count = points.view().count();
    if count < sketch_minimum(!open_site_path(cmd)) {
        return;
    }
    let elevation = if matches!(cmd, SITE_LINE | SITE_SPLINE | SITE_ELEVATION) {
        let Some(z) = (unsafe { choose_elevation(elevation_sample(points.view(), cmd)) }) else {
            return;
        };
        Some(z)
    } else {
        None
    };
    if cmd == SITE_BOUNDARY && !unsafe { return_to_site_selection() } {
        return;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(target) = add_site_item(
        library,
        drawing.reborrow(),
        &app().site_preset.get(),
        cmd,
        points,
    ) else {
        return;
    };
    let mut row = target.edit(drawing);
    if cmd == SITE_PROPERTY {
        let closed = count > row.view().field(c"pts").count();
        row.set_flag(c"closed", closed);
    }
    if let Some(z) = elevation {
        row.set_number(c"z", z);
        unsafe { site_last_elevation(z) };
    }
    unsafe {
        select_one(row.as_mut_ptr());
        changed(true);
    }
}

#[no_mangle]
pub extern "C" fn site_sketch() -> bool {
    if !editor_available() {
        return false;
    }
    return app().view.get() == PLAN_VIEW
        && app()
            .sketch_done
            .get()
            .is_some_and(|done| std::ptr::fn_addr_eq(done, finish_site as SketchDone))
        && app().edit_mode.get() == 0;
}

#[no_mangle]
pub extern "C" fn site_closes() -> bool {
    if !editor_available() {
        return false;
    }
    return (app().sketch_closed.get() as i32) != 0
        || app().variant.get() == SITE_PROPERTY
        || app().variant.get() == SITE_FENCE
        || app().variant.get() == SITE_LINE
        || app().variant.get() == SITE_SPLINE;
}

fn site_close_to_start(points: PlanRef<'_>, position: V, closable: bool, zoom: f64) -> bool {
    closable && points.count() >= 3 && dist(points.at(0).xy(), position) * zoom < 10.
}

/// # Safety
/// The editor thread owns the active sketch and snapping geometry.
#[no_mangle]
pub unsafe extern "C" fn site_motion(raw: V, keys: u64) {
    if !editor_available() {
        return;
    }
    let ctrl = keys & 8 != 0 || keydown(17);
    let shift = keys & 4 != 0 || keydown(16);
    let editor = app();
    let input = PointerDispatch::current();
    let position = unsafe {
        snap_position(
            raw,
            !editor.sketch.get().is_null(),
            ctrl,
            keydown(83),
            shift,
        )
    };
    if input != PointerDispatch::current() {
        return;
    }
    let points = unsafe { PlanRef::from_raw(editor.sketch.get()) };
    if site_close_to_start(points, raw, site_closes(), tool_zoom()) {
        let first = points.at(0).xy();
        editor.end.set(first);
        editor.snapped.set(first);
        editor.snap_active.set(true);
        editor.snap_kind.set(SNAP_END);
    } else {
        editor.end.set(position);
    }
}

/// # Safety
/// Use the current site tool on the editing thread. Finishing a sketch can
/// open dialogs or start a new tool, so retain no point views across it.
#[no_mangle]
pub unsafe extern "C" fn site_vertex(raw: V, keys: u64) {
    if !editor_available() {
        return;
    }
    let input = PointerDispatch::current();
    unsafe { site_motion(raw, keys) };
    if input != PointerDispatch::current() {
        return;
    }
    let editor = app();
    let points = unsafe { PlanRef::from_raw(editor.sketch.get()) };
    let n = points.count();
    let pos = editor.end.get();
    if site_close_to_start(points, pos, site_closes(), tool_zoom()) {
        if !editor.sketch_closed.get() {
            if let Some(first) = points.at(0).duplicate() {
                unsafe { PlanEdit::from_raw(editor.sketch.get()) }.append_owned(first);
            }
        }
        unsafe { sketch_key(13) };
        return;
    }
    if n != 0 && (dist(editor.start.get(), pos) < 0.5 || n >= 1024) {
        return;
    }
    if n == 0 {
        editor.clear_selection();
    }
    editor.clear_typed();
    unsafe { sketch_point(sketch_position(pos)) };
}

/// # Safety
/// Run on the editing thread with the current site's point list.
#[no_mangle]
pub unsafe extern "C" fn site_key(key: i32) -> bool {
    if !site_sketch() || app().sketch.get().is_null() {
        return false;
    }
    let editor = app();
    let n = unsafe { PlanRef::from_raw(editor.sketch.get()) }.count();
    let enough = n >= sketch_minimum(editor.sketch_closed.get());
    let typed = editor.typed.get()[0] != 0;
    match key {
        8 | 46 if typed => {
            editor.pop_typed();
        }
        8 | 46 if n > 1 => {
            if let Some(last) = previous_corner(unsafe { PlanEdit::from_raw(editor.sketch.get()) })
            {
                editor.start.set(last);
                unsafe { site_motion(editor.mouse.get(), 0) };
            }
        }
        27 if typed => editor.clear_typed(),
        27 if enough => {
            unsafe { sketch_key(13) };
        }
        13 if typed => {
            let units = plan_units(unsafe { PlanRef::from_raw(plan()) });
            let length = field_number(fixed_cstr(&editor.typed.get()), DISTANCE, units);
            editor.clear_typed();
            if let Some(len) = length.filter(|x| (0.5..100_000_000.).contains(x)) {
                let (a, b) = (editor.start.get(), editor.end.get());
                let u = if dist(b, a) > 0.001 {
                    unit(sub(b, a))
                } else {
                    v(1., 0.)
                };
                let input = PointerDispatch::current();
                unsafe { sketch_point(sketch_position(add(a, mul(u, len)))) };
                if input == PointerDispatch::current() {
                    editor.end.set(editor.start.get());
                }
            }
        }
        8 | 46 | 27 => unsafe { cancel_drag() },
        13 if !enough => unsafe { cancel_drag() },
        _ => return false,
    }
    unsafe {
        redraw();
        status();
    }
    true
}

pub(crate) fn preview_outline(
    plan: PlanRef<'_>,
    library: PlanRef<'_>,
    pts: PlanRef<'_>,
    cmd: i32,
) -> json::Owned {
    let mut shape = json::Owned::empty_object();
    let mut object = shape.edit();
    object.copy_value(c"pts", pts);
    object.set_flag(c"spline", site_spline(cmd));
    if path_tool(cmd) {
        let cfg = site_preferences(plan, library.field(c"site"));
        let key = match paved_kind(cmd).to_bytes() {
            b"driveway" => c"drivewayWidth",
            b"sidewalk" => c"sidewalkWidth",
            _ => c"pathWidth",
        };
        object.set_number(c"width", cfg.view().num(key));
        object.set_text(c"shape", c"line");
        paving_polygon(object.view())
    } else {
        terrain_path(object.view(), site_shape_tool(cmd))
    }
}

/// # Safety
/// Called on the editor thread with a readable list of points. The
/// returned preview belongs to the caller.
#[no_mangle]
pub unsafe extern "C" fn site_preview(pts: *mut Json) -> *mut Json {
    let (drawing, library, points) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(pts),
        )
    };
    preview_outline(drawing, library, points, app().variant.get()).into_raw()
}

/// # Safety
/// Run with an active plan and live desktop on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn site_draw(a: V, b: V) -> bool {
    if !editor_available() {
        return false;
    }
    let cmd = app().variant.get();
    if !site_shape_tool(cmd) {
        return false;
    }
    let metric = plan_units(unsafe { PlanRef::from_raw(plan()) }) >= MM;
    let points = site_shape_points(cmd, a, b, metric, tool_zoom());
    unsafe { install_site_path(points) };
    true
}

/// # Safety
/// The snap and tool callbacks use the live editor on its owning thread.
/// Neither may leave a borrow into the original plan in use.
#[no_mangle]
pub unsafe extern "C" fn site_click(p: V) -> bool {
    if !editor_available() || app().variant.get() != SITE_SET_REF {
        return false;
    }
    let input = PointerDispatch::current();
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return true;
    };
    let q = unsafe { snap_position(p, false, false, false, false) };
    if input != PointerDispatch::current()
        || !unsafe { mark.current() }
        || !unsafe { switch_tool(SELECT_TOOL) && mark.current() }
    {
        return true;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let site = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"site");
    prepare_terrain(&mut drawing, site);
    let height = unsafe { acquire_terrain(drawing.view()) }
        .map_or_else(|| site_grade(drawing.view()), |g| g.view().site_height(q));
    let mut terrain = drawing.field(c"terrain");
    terrain.set_point(c"refPoint", q);
    terrain.set_number(c"surfaceAt", round(height * 100.) / 100.);
    terrain.set_text(c"elevationMode", c"reference");
    unsafe {
        select_one(terrain.as_mut_ptr());
        changed(true);
    }
    true
}

fn cut_footprints(mut terrain: PlanEdit<'_>, footprints: Vec<Vec<V>>) -> bool {
    let mut modifiers = terrain.require_array(c"modifiers");
    let mut any = false;
    for ring in footprints {
        let exists = modifiers.view().children().any(|item| {
            let points = item.field(c"pts");
            item.is(c"kind", c"hole")
                && points.count() as usize == ring.len()
                && points
                    .children()
                    .zip(&ring)
                    .all(|(saved, &point)| dist(saved.xy(), point) <= 0.001)
        });
        if exists {
            continue;
        }
        let mut cut = modifiers.append_object();
        cut.set_text(c"id", &entity_name(b'm'));
        cut.set_text(c"kind", c"hole");
        cut.set_number(c"height", 0.);
        cut.replace(c"pts", owned_ring(ring));
        any = true;
    }
    any
}

unsafe fn cut_buildings() {
    // Complete detection before editing terrain or opening a modal notice.
    let loops = unsafe {
        building_footprints(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    if loops.is_empty() {
        notice(wide_ptr!(
            "No closed building footprint was found on the site floor."
        ));
        return;
    }
    let any = cut_footprints(unsafe { PlanEdit::from_raw(terrain_edit()) }, loops);
    if any {
        changed(true);
    }
}

fn cad_boundary(drawing: PlanRef<'_>, editor: &App) -> Option<json::Owned> {
    if editor.selection_len() != 1 {
        return None;
    }
    let shape = drawing.field(c"cadShapes").resolve_child(editor.sel.get());
    let points = shape.field(c"pts");
    if !shape.is(c"kind", c"polyline")
        || !shape.flag(c"closed")
        || points.kind() != ARRAY
        || !(3..=256).contains(&points.count())
    {
        return None;
    }
    points.duplicate()
}

fn terrain_unlocked(library: PlanRef<'_>, drawing: PlanRef<'_>) -> bool {
    let terrain = drawing.field(c"terrain");
    terrain.kind() == OBJECT && !group_locked(library, drawing, c"terrain", terrain)
}

fn clear_terrain(library: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> bool {
    if !terrain_unlocked(library, drawing.view())
        || drawing.view().field(c"terrain").flag(c"cleared")
    {
        return false;
    }
    drawing.field(c"terrain").set_flag(c"cleared", true);
    true
}

fn remove_last_survey_point(drawing: PlanEdit<'_>) -> bool {
    let mut points = drawing.into_field(c"terrain").into_field(c"points");
    let last = points.view().count() - 1;
    if last < 0 || points.view().kind() != ARRAY {
        return false;
    }
    points.remove(last);
    true
}

/// Navigate first, then obtain the destination again. Even if the active
/// floor changes as requested, a callback may have removed the terrain.
unsafe fn activate_terrain(build: bool) -> bool {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    if !build && !terrain_unlocked(library, drawing) {
        return false;
    }
    let original = drawing.field(c"terrain").as_ptr();
    let stamp = drawing.stamp(0);
    if !unsafe { navigate_site() && return_to_site_selection() } {
        return false;
    }
    let (library, mut drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    if drawing.view().field(c"terrain").as_ptr() != original || drawing.view().stamp(0) != stamp {
        return false;
    }
    if build {
        prepare_terrain(&mut drawing, library.field(c"site"));
        fit_boundary(library, drawing.reborrow());
        unsafe { terrain_rebuild(app().doc.as_ptr()) };
    } else if !terrain_unlocked(library, drawing.view()) {
        return false;
    }
    unsafe { select_one(drawing.field(c"terrain").as_mut_ptr()) };
    if build {
        return true;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    let generation = tool_generation();
    unsafe { update_ui() };
    if generation != tool_generation() || !unsafe { mark.current() } {
        return false;
    }
    unsafe { redraw() };
    generation == tool_generation() && unsafe { mark.current() && terrain_settings() }
}

/// # Safety
/// Run on the editing thread with a valid drawing, scene catalog and
/// selection. No caller may keep a pointer across a tool or UI change.
pub(crate) unsafe fn edit_terrain(command: i32) -> bool {
    match command {
        SITE_SETUP | SITE_BUILD => unsafe { activate_terrain(command == SITE_BUILD) },
        SITE_CLEAR => unsafe {
            clear_terrain(
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(plan()),
            )
        },
        SITE_UNDO_POINT => remove_last_survey_point(unsafe { PlanEdit::from_raw(plan()) }),
        CAD_TERRAIN => {
            let Some(points) = cad_boundary(unsafe { PlanRef::from_raw(plan()) }, &app()) else {
                unsafe {
                    notice(wide_ptr!(
                        "Select one closed CAD polyline with 3 to 256 corners."
                    ))
                };
                return false;
            };
            let site = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"site");
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            prepare_terrain(&mut drawing, site);
            drawing.field(c"terrain").replace(c"perimeter", points);
            true
        }
        _ => false,
    }
}

fn toggle_contours(library: PlanRef<'_>, drawing: PlanEdit<'_>) -> bool {
    let current = drawing.view().field(c"terrain");
    if current.is_null() || group_locked(library, drawing.view(), c"terrain", current) {
        return false;
    }
    let visible = !current.option(c"showContours", true);
    drawing
        .into_field(c"terrain")
        .set_flag(c"showContours", visible);
    true
}

fn delete_site_reference(mut terrain: PlanEdit<'_>) -> bool {
    if terrain.view().field(c"refPoint").is_null() {
        return false;
    }
    terrain.unset(c"refPoint");
    if terrain.view().is(c"elevationMode", c"reference") {
        terrain.set_text(c"elevationMode", c"auto");
    }
    true
}

/// # Safety
/// Requires the active document and desktop on the editor thread. Host
/// commands can replace either, so resolve editable rows after navigation.
#[no_mangle]
pub unsafe extern "C" fn site_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    match cmd {
        NEW_SITE_OPTIONS | RESET_SITE_OPTIONS => {
            unsafe { new_site_options(app().variant.get(), cmd == RESET_SITE_OPTIONS) };
            if editor_available() && !visiting_specs() {
                unsafe { redraw() };
            }
        }
        SITE_DELETE => unsafe { edit_command(SITE_CLEAR) },
        SITE_CONTOURS | SITE_DEL_REF => {
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            let modified = if cmd == SITE_CONTOURS {
                toggle_contours(unsafe { PlanRef::from_raw(scene_library().data) }, drawing)
            } else {
                delete_site_reference(drawing.into_field(c"terrain"))
            };
            if modified {
                unsafe { changed(true) };
            }
        }
        SITE_CUT_HOUSE => unsafe { cut_buildings() },
        SITE_SET_REF
        | SITE_POINT
        | DRIVE
        | SIDEWALK
        | SITE_POLYGON
        | SITE_BOUNDARY
        | SITE_LINE
        | SITE_HILL
        | SITE_VALLEY
        | SITE_SPLINE..=SITE_CURB_CURVE => {
            if !unsafe { navigate_site() } {
                return true;
            }
            if cmd == SITE_SET_REF {
                unsafe { begin_variant(SITE_POINT, cmd, None) };
            } else if cmd == SITE_POINT {
                unsafe { set_tool(cmd) };
            } else if cmd == SITE_BOUNDARY
                && unsafe { PlanRef::from_raw(plan()) }
                    .field(c"terrain")
                    .is_null()
            {
                if !unsafe { return_to_site_selection() } {
                    return true;
                }
                let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
                let site = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"site");
                prepare_terrain(&mut drawing, site);
                unsafe {
                    select_one(drawing.field(c"terrain").as_mut_ptr());
                    changed(true);
                }
            } else if site_shape_tool(cmd) {
                unsafe { begin_variant(RECT_TOOL, cmd, None) };
            } else {
                let open = open_site_path(cmd);
                let base = match cmd {
                    DRIVE | SIDEWALK | SITE_BOUNDARY..=SITE_VALLEY => cmd,
                    _ if open => LINE_TOOL,
                    _ => RECT_TOOL,
                };
                unsafe { begin_sketch(base, cmd, !open, Some(finish_site), None) };
            }
        }
        _ => return false,
    }
    true
}

#[no_mangle]
pub static fence_styles: [i8; 133] = [
    112i8, 105, 99, 107, 101, 116, 61, 80, 105, 99, 107, 101, 116, 124, 112, 114, 105, 118, 97, 99,
    121, 61, 80, 114, 105, 118, 97, 99, 121, 32, 98, 111, 97, 114, 100, 124, 115, 112, 108, 105,
    116, 45, 114, 97, 105, 108, 61, 83, 112, 108, 105, 116, 32, 114, 97, 105, 108, 124, 99, 104,
    97, 105, 110, 45, 108, 105, 110, 107, 61, 67, 104, 97, 105, 110, 32, 108, 105, 110, 107, 124,
    119, 114, 111, 117, 103, 104, 116, 45, 105, 114, 111, 110, 61, 87, 114, 111, 117, 103, 104,
    116, 32, 105, 114, 111, 110, 124, 104, 111, 114, 105, 122, 111, 110, 116, 97, 108, 61, 72, 111,
    114, 105, 122, 111, 110, 116, 97, 108, 32, 115, 108, 97, 116, 0,
];
fn describe_terrain(
    mut draft: PlanEdit<'_>,
    plan: PlanRef<'_>,
    field: Option<TerrainView<'_>>,
    outdated: bool,
) {
    let terrain = plan.field(c"terrain");
    let status = if terrain.flag(c"cleared") {
        c"Cleared. Use Build Terrain to restore the surface."
    } else if field.is_none() {
        c"No surface"
    } else if outdated {
        c"Changed. Use Build Terrain to update the surface."
    } else if terrain.option(c"autoRebuild", true) {
        c"Up to date"
    } else {
        c"Up to date. Manual rebuild is on."
    };
    draft.set_text(c"_status", status);
    let metric = plan_units(plan) >= MM;
    // The labels include only formatted numbers, units and fixed punctuation.
    let mut label = |name: &CStr, value: &str| {
        draft.set_text(
            name,
            &CString::new(value).expect("measurement contains no NUL"),
        );
    };
    if let Some(field) = field {
        let length = |x| plan_length_text(plan, x);
        label(
            c"_range",
            &format!("{} to {}", length(field.low), length(field.high)),
        );
        let depth = terrain.number(c"skirt", 24.);
        let follow = terrain.is(c"skirtMode", c"follow");
        let (mut volume, mut count) = (0., 0);
        surface_triangles(Some(field.grid), field.rings, |a, b, c| {
            let area = fabs(cross(sub(b, a), sub(c, a))) * 0.5;
            let mean = (field.value(a) + field.value(b) + field.value(c)) / 3.;
            volume += area * (depth + if follow { 0. } else { mean - field.low });
            count += 1;
        });
        label(c"_triangles", &count.to_string());
        label(c"_size", &length(field.grid.dx));
        let volume = if metric {
            format!("{:.1} m\u{b3}", volume * 0.0254 * 0.0254 * 0.0254)
        } else {
            format!("{:.1} cu yd", volume / 46656.)
        };
        label(c"_volume", &volume);
        label(c"_datum", &length(field.datum));
    }
    let perimeter = terrain.field(c"perimeter");
    let ring = if perimeter.count() >= 3 {
        Some(perimeter)
    } else {
        field.map(|g| g.perimeter)
    };
    if let Some(ring) = ring {
        let path = SitePath::Saved(ring);
        label(c"_length", &plan_length_text(plan, path.length(true)));
        label(c"_area", &area_text(fabs(ring_signed_area(ring)), metric));
        draft.set_number(c"_edges", ring.count() as f64);
        let mut outside = 0usize;
        for group in [c"paved", c"propertyLines", c"fences", c"terrainWalls"] {
            for item in plan.field(group).children() {
                if item.field(c"pts").children().map(PlanRef::xy).any(|p| {
                    !inside_ring(ring, p) && path.project(true, p, false).distance > 0.0001
                }) {
                    outside += 1;
                }
            }
        }
        draft.set_number(c"_outside", outside as f64);
    }
    for (label, key) in [
        (c"_points", c"points"),
        (c"_lines", c"lines"),
        (c"_breaks", c"breaks"),
        (c"_mods", c"modifiers"),
    ] {
        draft.set_number(label, terrain.field(key).count() as f64);
    }
}

/// Only owned labels and settings enter the dialog. Saved positions and
/// measurements are values, independent of the drawing and survey cache.
struct TerrainForm {
    draft: json::Owned,
    fields: InspectorFields,
    grade: f64,
    reference: V,
    elevation: f64,
    stamp: u64,
    cleared: bool,
}

impl TerrainForm {
    fn new(
        library: PlanRef<'_>,
        plan: PlanRef<'_>,
        field: Option<TerrainView<'_>>,
        outdated: bool,
    ) -> Self {
        let site = library.field(c"site");
        let terrain = plan.field(c"terrain");
        let mut draft = terrain_defaults(plan, site);
        if terrain.kind() == OBJECT {
            for value in terrain.children() {
                if !matches!(value.kind(), ARRAY | OBJECT | NIL) {
                    if let Some(key) = value.key() {
                        draft.edit().copy_value(key, value);
                    }
                }
            }
        }
        let grade = plan
            .settings()
            .number(c"grade", plan.field(c"foundation").number(c"grade", -12.));
        draft.edit().set_number(c"grade", grade);
        describe_terrain(draft.edit(), plan, field, outdated);
        let saved = terrain.field(c"refPoint");
        let reference = if saved.is_null() {
            field.map_or(V::default(), |g| g.reference)
        } else {
            saved.xy()
        };
        let elevation = field.map_or(grade, |g| g.site_height(reference));
        let z = field.map_or(0., |g| g.datum);
        let metric = plan_units(plan) >= MM;
        let automatic = terrain.field(c"perimeter").count() < 3;
        let mats = site.field(c"materials");
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("Terrain"),
                c"grade",
                wide_str!("Finished grade"),
                DISTANCE,
            )
            .range(-12., -120000., 120000.);
        fields.add(wide_str!("Terrain"),c"elevationMode",wide_str!("Elevation reference"),CHOICE).options(c"auto=Automatic|reference=Reference point|contour0=Zero contour|pad=Building pad elevation");
        fields
            .add(
                wide_str!("Terrain"),
                c"datum",
                wide_str!("Building pad elevation"),
                DISTANCE,
            )
            .range(z, -10000000., 10000000.);
        fields
            .add(
                wide_str!("Terrain"),
                c"surfaceAt",
                wide_str!("Reference height"),
                DISTANCE,
            )
            .range(grade, -10000000., 10000000.);
        fields
            .add(
                wide_str!("Terrain"),
                c"pad",
                wide_str!("Flatten under building"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Terrain"),
                c"padMargin",
                wide_str!("Pad margin"),
                DISTANCE,
            )
            .range(60., 0., 100000.);
        fields
            .add(
                wide_str!("Terrain"),
                c"clipBuilding",
                wide_str!("Cut around buildings"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Terrain"),
                c"automaticBounds",
                wide_str!("Automatic perimeter"),
                CHECK_BOX,
            )
            .initial(f64::from(automatic));
        fields
            .add(
                wide_str!("Terrain"),
                c"autoRebuild",
                wide_str!("Auto rebuild terrain"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Reference"),
            c"_status",
            wide_str!("Status"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Reference"),
            c"_range",
            wide_str!("Elevation range"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Reference"),
            c"_datum",
            wide_str!("Current pad elevation"),
            READ_FIELD,
        );
        fields
            .add(
                wide_str!("Reference"),
                c"_x",
                wide_str!("Reference X"),
                DISTANCE,
            )
            .range(reference.x, -10000000., 10000000.);
        fields
            .add(
                wide_str!("Reference"),
                c"_y",
                wide_str!("Reference Y"),
                DISTANCE,
            )
            .range(reference.y, -10000000., 10000000.);
        fields.add(
            wide_str!("Reference"),
            c"_outside",
            wide_str!("Items outside perimeter"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Reference"),
            c"_fit",
            wide_str!("Fit perimeter to building"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Reference"),
            c"_rebuild",
            wide_str!("Rebuild on OK"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Surface"),
                c"quality",
                wide_str!("Mesh quality"),
                CHOICE,
            )
            .options(c"low=Low|medium=Medium|high=High|custom=Custom");
        fields
            .add(
                wide_str!("Surface"),
                c"triangles",
                wide_str!("Custom triangle target"),
                INTEGER,
            )
            .range(32000., 200., 124000.);
        fields
            .add(
                wide_str!("Surface"),
                c"smoothing",
                wide_str!("Surface smoothing"),
                CHOICE,
            )
            .options(c"linear=Linear|low=Low|medium=Medium|high=High");
        let choice = fields.add(
            wide_str!("Surface"),
            c"material",
            wide_str!("Material"),
            CHOICE,
        );
        if let Some(items) = mats.duplicate() {
            choice.items(items);
        }
        let choice = fields.add(
            wide_str!("Surface"),
            c"skirtMaterial",
            wide_str!("Skirt material"),
            CHOICE,
        );
        if let Some(items) = mats.duplicate() {
            choice.items(items);
        }
        fields
            .add(
                wide_str!("Surface"),
                c"skirt",
                wide_str!("Skirt depth"),
                DISTANCE,
            )
            .range(24., 0., 1000000.);
        fields
            .add(
                wide_str!("Surface"),
                c"skirtMode",
                wide_str!("Skirt bottom"),
                CHOICE,
            )
            .options(c"flat=Flat|follow=Follow terrain");
        fields
            .add(
                wide_str!("Contours"),
                c"showContours",
                wide_str!("Show contours"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Contours"),
                c"contourInterval",
                wide_str!("Contour interval"),
                POSITIVE,
            )
            .range(if metric { 250. / 25.4 } else { 12. }, 0.1f64, 1000000.);
        fields
            .add(
                wide_str!("Contours"),
                c"primaryEvery",
                wide_str!("Primary every"),
                INTEGER,
            )
            .range(if metric { 4. } else { 5. }, 1., 1000.);
        fields
            .add(
                wide_str!("Contours"),
                c"contourOffset",
                wide_str!("Contour offset"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields
            .add(
                wide_str!("Contours"),
                c"labelContours",
                wide_str!("Label contours"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Contours"),
            c"labelSecondary",
            wide_str!("Label secondary"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Contours"),
            c"highlightNegative",
            wide_str!("Highlight negative"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Contours"),
                c"labelUnits",
                wide_str!("Label units"),
                CHOICE,
            )
            .options(c"auto=Plan units|ft=Decimal feet|in=Feet and inches|m=Meters|mm=Millimeters");
        fields
            .add(
                wide_str!("Contours"),
                c"contourSmoothing",
                wide_str!("Smoothing passes"),
                INTEGER,
            )
            .range(1., 0., 6.);
        fields.add(
            wide_str!("Plan"),
            c"lineColor",
            wide_str!("Perimeter color"),
            HEX_COLOR,
        );
        fields
            .add(
                wide_str!("Plan"),
                c"lineWeight",
                wide_str!("Line weight"),
                INTEGER,
            )
            .range(2., 1., 12.);
        fields
            .add(
                wide_str!("Plan"),
                c"linePattern",
                wide_str!("Line pattern"),
                CHOICE,
            )
            .initial(2.)
            .options(c"solid=Solid|dashed=Dashed|dash-dot=Dash-dot");
        fields
            .add(
                wide_str!("Plan"),
                c"fill",
                wide_str!("Fill terrain"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Plan"),
            c"fillColor",
            wide_str!("Fill color"),
            HEX_COLOR,
        );
        fields.add(
            wide_str!("Plan"),
            c"showLabel",
            wide_str!("Show label"),
            CHECK_BOX,
        );
        fields.add(wide_str!("Plan"), c"labelText", wide_str!("Label"), LABEL);
        fields.add(
            wide_str!("Plan"),
            c"description",
            wide_str!("Description"),
            LABEL,
        );
        fields.add(wide_str!("Plan"), c"comments", wide_str!("Comments"), LABEL);
        fields.add(
            wide_str!("Measurements"),
            c"_length",
            wide_str!("Perimeter"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Measurements"),
            c"_area",
            wide_str!("Area"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Measurements"),
            c"_volume",
            wide_str!("Volume"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Measurements"),
            c"_edges",
            wide_str!("Perimeter edges"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Measurements"),
            c"_triangles",
            wide_str!("Surface triangles"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Measurements"),
            c"_size",
            wide_str!("Triangle size"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_points",
            wide_str!("Elevation points"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_lines",
            wide_str!("Lines and regions"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_breaks",
            wide_str!("Terrain breaks"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_mods",
            wide_str!("Modifiers and holes"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_defaultContours",
            wide_str!("Reset contour spacing"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Elevation data"),
            c"_remove",
            wide_str!("Remove elevation data"),
            CHECK_BOX,
        );
        Self {
            draft,
            fields,
            grade,
            reference,
            elevation,
            stamp: plan.stamp(0),
            cleared: terrain.flag(c"cleared"),
        }
    }

    fn apply(mut self, library: PlanRef<'_>, mut plan: PlanEdit<'_>) -> Option<bool> {
        if self.stamp != plan.view().stamp(0) {
            return None;
        }
        let manual = self.draft.view().num(c"grade");
        if fabs(manual - self.grade) > 0.0001 {
            plan.field(c"settings").set_number(c"grade", manual);
            let mut foundation = plan.field(c"foundation");
            foundation.set_flag(c"gradeAuto", false);
            foundation.set_number(c"grade", manual);
        }
        prepare_terrain(&mut plan, library.field(c"site"));
        for (key, slot) in [
            (c"material", c"terrain:surface"),
            (c"skirtMaterial", c"terrain:skirt"),
        ] {
            if !plan
                .view()
                .field(c"terrain")
                .is(key, self.draft.view().text(key))
            {
                plan.field(c"materials").unset(slot);
            }
        }
        let draft = self.draft.view();
        if !draft.field(c"_x").is_null() || !draft.field(c"_y").is_null() {
            let point = v(
                draft.number(c"_x", self.reference.x),
                draft.number(c"_y", self.reference.y),
            );
            plan.field(c"terrain").set_point(c"refPoint", point);
            if !draft.is(c"elevationMode", c"reference") && draft.field(c"surfaceAt").is_null() {
                self.draft
                    .edit()
                    .set_number(c"surfaceAt", round(self.elevation * 100.) / 100.);
            }
            self.draft.edit().set_text(c"elevationMode", c"reference");
        }
        let draft = self.draft.view();
        if !draft.field(c"automaticBounds").is_null() {
            if draft.flag(c"automaticBounds") {
                plan.field(c"terrain")
                    .replace(c"perimeter", json::Owned::empty_array());
            } else if plan.view().field(c"terrain").field(c"perimeter").count() < 3 {
                let bounds = site_extent(library, plan.view(), false);
                plan.field(c"terrain")
                    .replace(c"perimeter", box_ring(bounds));
            }
        }
        let mut terrain = plan.field(c"terrain");
        for item in draft.children() {
            let Some(key) = item.key() else { continue };
            if !key.to_bytes().starts_with(b"_")
                && !matches!(item.kind(), ARRAY | OBJECT)
                && !matches!(key.to_bytes(), b"automaticBounds" | b"grade" | b"cleared")
            {
                terrain.copy_value(key, item);
            }
        }
        if draft.flag(c"_defaultContours") {
            terrain.set_null(c"contourInterval");
            terrain.set_null(c"primaryEvery");
            terrain.unset(c"customContours");
        } else if terrain.view().num(c"contourInterval") == 12.
            && terrain.view().number(c"primaryEvery", 5.) == 5.
        {
            terrain.set_flag(c"customContours", true);
        }
        if draft.flag(c"_remove") {
            for group in [c"points", c"lines", c"breaks", c"modifiers"] {
                terrain.replace(group, json::Owned::empty_array());
            }
        }
        let fit = draft.flag(c"_fit");
        let rebuild = fit || draft.flag(c"_rebuild");
        if !rebuild && self.cleared {
            terrain.set_flag(c"cleared", true);
        }
        if fit {
            fit_boundary(library, plan);
        }
        Some(rebuild)
    }
}

/// # Safety
/// Run on the editor thread with an editable plan. Dialog callbacks may
/// change or replace the drawing, so no borrowed rows cross the modal call.
#[no_mangle]
pub unsafe extern "C" fn terrain_settings() -> bool {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    let mut form = {
        let (drawing, library) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        };
        let field = unsafe { acquire_terrain(drawing) };
        let outdated = unsafe { terrain_outdated(app().doc.as_ptr()) };
        TerrainForm::new(
            library,
            drawing,
            field.as_ref().map(TerrainOwner::view),
            outdated,
        )
    };
    if !unsafe {
        form.fields
            .edit(wide_str!("Terrain Specification"), &mut form.draft)
    } || !unsafe { mark.current() }
    {
        return false;
    }
    // SAFETY: the modal call has ended. Reacquire after validating the
    // document identity and revision. apply also checks uncommitted edits.
    let (drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let Some(rebuild) = form.apply(library, drawing) else {
        return false;
    };
    if rebuild {
        unsafe { terrain_rebuild(app().doc.as_ptr()) };
    }
    true
}

pub(crate) fn gate_point(fence: PlanRef<'_>, index: i32) -> V {
    let distance = fence.field(c"gates").at(index).num(c"s");
    SitePath::Saved(fence.field(c"pts"))
        .at(fence.flag(c"closed"), distance)
        .0
}

pub(crate) fn nearest_gate(fence: PlanRef<'_>, q: V, mut best: f64) -> Option<i32> {
    let mut hit = None;
    for i in 0..fence.field(c"gates").count() {
        let distance = dist(q, gate_point(fence, i));
        if distance <= best {
            best = distance;
            hit = Some(i);
        }
    }
    hit
}

pub(crate) fn relocate_gate(mut item: PlanEdit<'_>, start: V, end: V, radius: f64) -> Option<i32> {
    let fence = item.view();
    let index = nearest_gate(fence, start, radius)?;
    let gates = fence.field(c"gates");
    let route = SitePath::Saved(fence.field(c"pts"));
    let closed = fence.flag(c"closed");
    let gate = gates.at(index);
    let initial = gate.num(c"s");
    let r = gate.num(c"width") * 0.5;
    let mut lo = r;
    let mut hi = route.length(closed) - r;
    let station = route.project(closed, end, true).along;
    for (i, other) in gates.children().enumerate() {
        if i == index as usize {
            continue;
        }
        let x = other.num(c"s");
        let gap = r + other.num(c"width") * 0.5;
        if x < initial {
            lo = fmax(lo, x + gap);
        } else {
            hi = fmin(hi, x - gap);
        }
    }
    if hi < lo {
        return None;
    }
    item.field(c"gates")
        .at(index)
        .set_number(c"s", clamp(round(station), lo, hi));
    Some(index)
}

pub(crate) fn gate_radius(prefs: PlanRef<'_>, zoom: f64) -> f64 {
    let pixels = grip_radius(prefs);
    (f64::from(pixels) + 3.5) / fmax(0.002, zoom)
}

/// # Safety
/// The supplied fence is readable during the lookup.
#[no_mangle]
pub unsafe extern "C" fn gate_position(fence: *mut Json, i: i32) -> V {
    gate_point(unsafe { PlanRef::from_raw(fence) }, i)
}

/// # Safety
/// A readable fence and live editor preferences on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn gate_hit(fence: *mut Json, q: V) -> i32 {
    let radius = gate_radius(unsafe { PlanRef::from_raw(app().prefs.get()) }, tool_zoom());
    nearest_gate(unsafe { PlanRef::from_raw(fence) }, q, radius).unwrap_or(-1)
}

/// # Safety
/// An editable fence and live editor preferences on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn drag_gate(fence: *mut Json, start: V, end: V) -> bool {
    let radius = gate_radius(unsafe { PlanRef::from_raw(app().prefs.get()) }, tool_zoom());
    relocate_gate(unsafe { PlanEdit::from_raw(fence) }, start, end, radius).is_some()
}

const FENCE_GATE_LIMIT: i32 = 250;
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct GateSpan {
    pub lo: f64,
    pub hi: f64,
}
fn longest_gate_run(pts: PlanRef<'_>, closed: bool, gates: PlanRef<'_>) -> GateSpan {
    let mut best = GateSpan::default();
    if gates.count() >= FENCE_GATE_LIMIT {
        return best;
    }
    let mut used: Vec<_> = gates
        .children()
        .map(|g| {
            let s = g.num(c"s");
            let half = 0.5 * g.num(c"width");
            GateSpan {
                lo: s - half,
                hi: s + half,
            }
        })
        .collect();
    crt_sort(&mut used, |a, b| compare_measure(a.lo, b.lo));
    let n = pts.count();
    let mut index = 0;
    let mut start = 0.;
    for i in 1..n + i32::from(closed && n >= 3) {
        let end = start + dist(pts.at(i - 1).xy(), pts.at(i % n).xy());
        while index < used.len() && used[index].hi <= start {
            index += 1;
        }
        let mut lo = start;
        for gate in used[index..].iter().take_while(|g| g.lo < end) {
            if gate.lo - lo > best.hi - best.lo {
                best = GateSpan { lo, hi: gate.lo };
            }
            lo = lo.max(gate.hi);
        }
        if end - lo > best.hi - best.lo {
            best = GateSpan { lo, hi: end };
        }
        start = end;
    }
    best
}

// Search the open parts of each straight run. A gate cannot occupy a corner.

unsafe fn free_run(pts: *mut Json, closed: bool, gates: *mut Json) -> GateSpan {
    longest_gate_run(PlanRef::from_raw(pts), closed, PlanRef::from_raw(gates))
}

unsafe fn next_gate(span: GateSpan) -> *mut Json {
    let available: f64 = span.hi - span.lo;
    if available < 12.0f64 {
        return null_mut::<Json>();
    }
    let gate: *mut Json = node(OBJECT);
    let width: f64 = clamp(available - 12.0f64, 12.0f64, 42.0f64);
    setnum(
        gate,
        c"s".as_ptr().cast_mut(),
        clamp(
            round((span.hi + span.lo) * 0.5f64),
            span.lo + 0.5f64 * width,
            span.hi - 0.5f64 * width,
        ),
    );
    setnum(gate, c"width".as_ptr().cast_mut(), width);
    return gate;
}

fn valid_gates(fence: PlanRef<'_>) -> bool {
    let total = SitePath::Saved(fence.field(c"pts")).length(fence.flag(c"closed"));
    let gates = fence.field(c"gates");
    for (i, gate) in gates.children().enumerate() {
        let s = gate.num(c"s");
        let r = gate.num(c"width") * 0.5;
        if r < 6. || s < r - 1e-6 || s + r > total + 1e-6 {
            return false;
        }
        if gates
            .children()
            .take(i)
            .any(|other| (other.num(c"s") - s).abs() < r + other.num(c"width") * 0.5 - 1e-6)
        {
            return false;
        }
    }
    true
}

unsafe fn fence_style(o: *mut Json) -> *mut Json {
    return get(
        property(scene_library().data, c"site.styles".as_ptr().cast_mut()),
        text(o, c"style".as_ptr().cast_mut()),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FenceEdit {
    pub draft: *mut Json,
    pub style: *mut Json,
    pub names: *mut Json,
    pub current: i32,
    pub length0: [i8; 64],
    pub posts: [i8; 64],
    pub gates: [i8; 64],
}
impl Default for FenceEdit {
    fn default() -> Self {
        Self {
            draft: null_mut(),
            style: null_mut(),
            names: null_mut(),
            current: 0,
            length0: [0; 64],
            posts: [0; 64],
            gates: [0; 64],
        }
    }
}

unsafe fn gate_selection(
    e: *mut FenceEdit,
    h: *mut c_void,
    changes: *mut Json,
    gates: *mut Json,
    index: i32,
) {
    (*e).current = if (if index > 0 { index } else { 0 }) < count(gates) - 1 {
        (if index > 0 { index } else { 0 })
    } else {
        (count(gates) - 1)
    };
    let gate: *mut Json = at(gates, (*e).current);
    let mut key: [i8; 32] = [0; 32];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 32]>(),
        c"%d".as_ptr().cast_mut(),
        (*e).current + 1,
    );
    setstr(
        changes,
        c"_gate".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    setnum(
        changes,
        c"_center".as_ptr().cast_mut(),
        num(gate, c"s".as_ptr().cast_mut()),
    );
    setnum(
        changes,
        c"_width".as_ptr().cast_mut(),
        number(gate, c"width".as_ptr().cast_mut(), 42.0f64),
    );
    if (*(*e).names).n != count(gates)
        || gate.is_null()
        || (is(
            at((*e).names, 0),
            c"id".as_ptr().cast_mut(),
            c"0".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        while count((*e).names) != 0 {
            remove_at((*e).names, count((*e).names) - 1);
        }
        if gate.is_null() {
            setstr(
                list_row(
                    (*e).names,
                    c"No gates".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                c"0".as_ptr().cast_mut(),
            );
        }
        {
            let mut i: i32 = 0;
            while i < count(gates) {
                {
                    let mut label: [i8; 40] = [0; 40];
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 32]>(),
                        c"%d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 40]>(),
                        c"Gate %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    setstr(
                        list_row((*e).names, &raw mut label as *mut i8, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    );
                }
                i += 1;
            }
        }
    }
    if !h.is_null() {
        refresh_inspector_field(h, c"_gate".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_center".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_width".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn fence_edited(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut FenceEdit = context as *mut FenceEdit;
    let draft: *mut Json = (*e).draft;
    let style: *mut Json = fence_style(changes);
    if !style.is_null() && style != (*e).style {
        if number(
            changes,
            c"height".as_ptr().cast_mut(),
            num(draft, c"height".as_ptr().cast_mut()),
        ) == num((*e).style, c"height".as_ptr().cast_mut())
        {
            setnum(
                changes,
                c"height".as_ptr().cast_mut(),
                num(style, c"height".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
        }
        (*e).style = style;
    }
    let closed: bool = option(
        changes,
        c"closed".as_ptr().cast_mut(),
        flag(draft, c"closed".as_ptr().cast_mut()),
    );
    let mut gates: *mut Json = get(changes, c"gates".as_ptr().cast_mut());
    if gates.is_null() {
        gates = put(
            changes,
            c"gates".as_ptr().cast_mut(),
            copy(get(draft, c"gates".as_ptr().cast_mut())),
        );
    }
    if gates.is_null() {
        gates = put(changes, c"gates".as_ptr().cast_mut(), node(ARRAY));
    }
    let gate: *mut Json = at(gates, (*e).current);
    if !gate.is_null() {
        if !get(changes, c"_center".as_ptr().cast_mut()).is_null() {
            setnum(
                gate,
                c"s".as_ptr().cast_mut(),
                num(changes, c"_center".as_ptr().cast_mut()),
            );
        }
        if !get(changes, c"_width".as_ptr().cast_mut()).is_null() {
            setnum(
                gate,
                c"width".as_ptr().cast_mut(),
                num(changes, c"_width".as_ptr().cast_mut()),
            );
        }
    }
    let mut selected: i32 = if !get(changes, c"_gate".as_ptr().cast_mut()).is_null() {
        (atoi(text(changes, c"_gate".as_ptr().cast_mut())) - 1)
    } else {
        (*e).current
    };
    if (flag(changes, c"_addGate".as_ptr().cast_mut()) as i32) != 0
        || (flag(changes, c"_newGate".as_ptr().cast_mut()) as i32) != 0
    {
        let item: *mut Json = next_gate(free_run(
            get(draft, c"pts".as_ptr().cast_mut()),
            closed,
            gates,
        ));
        if !item.is_null() {
            push(gates, item);
            selected = count(gates) - 1;
        }
    }
    let removed: bool =
        !gate.is_null() && (flag(changes, c"_removeGate".as_ptr().cast_mut()) as i32) != 0;
    if removed {
        remove_at(gates, (*e).current);
    }
    if (removed as i32) != 0 || selected != (*e).current {
        gate_selection(e, h, changes, gates, selected);
    }
    let preview: *mut Json = copy(draft);
    put(preview, c"gates".as_ptr().cast_mut(), copy(gates));
    setnum(
        preview,
        c"postSpacing".as_ptr().cast_mut(),
        number(
            changes,
            c"postSpacing".as_ptr().cast_mut(),
            number(draft, c"postSpacing".as_ptr().cast_mut(), 96.0f64),
        ),
    );
    setbool(preview, c"closed".as_ptr().cast_mut(), closed);
    let mut layout: FenceLayout = fence_layout(preview);
    plan_length(&raw mut (*e).length0 as *mut i8, layout.length, plan());
    if layout.limited {
        strcpy(
            &raw mut (*e).posts as *mut i8,
            c"Too many posts".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*e).posts as *mut i8,
            size_of::<[i8; 64]>(),
            c"%d".as_ptr().cast_mut(),
            layout.n,
        );
    }
    if !valid_gates(PlanRef::from_raw(preview)) {
        strcpy(
            &raw mut (*e).gates as *mut i8,
            c"Check gate positions".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*e).gates as *mut i8,
            size_of::<[i8; 64]>(),
            c"%d".as_ptr().cast_mut(),
            count(gates),
        );
    }
    free_fence(&raw mut layout);
    drop(preview);
    refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_posts".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_count".as_ptr().cast_mut());
    let span: GateSpan = free_run(get(draft, c"pts".as_ptr().cast_mut()), closed, gates);
    enable_inspector_field(
        h,
        c"_newGate".as_ptr().cast_mut(),
        span.hi - span.lo >= 12.0f64,
    );
    enable_inspector_field(
        h,
        c"_addGate".as_ptr().cast_mut(),
        span.hi - span.lo >= 12.0f64,
    );
    let mut keys: [*mut i8; 4] = [
        c"_gate".as_ptr().cast_mut(),
        c"_center".as_ptr().cast_mut(),
        c"_width".as_ptr().cast_mut(),
        c"_removeGate".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            enable_inspector_field(h, keys[i as usize], count(gates) > 0);
            i += 1;
        }
    }
}

unsafe fn fence_properties(draft: *mut Json, common: *mut Setting, mut n: i32) -> bool {
    let gates: *mut Json = ensure(draft, c"gates".as_ptr().cast_mut(), ARRAY);
    let style: *mut Json = fence_style(draft);
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct GateEntry {
        pub key: [[i8; 32]; 3],
        pub label: [[u16; 48]; 3],
    }
    let existing: i32 = count(gates);
    let added: *mut Json = next_gate(free_run(
        get(draft, c"pts".as_ptr().cast_mut()),
        flag(draft, c"closed".as_ptr().cast_mut()),
        gates,
    ));
    let ng: i32 = (existing + ((added != (null_mut::<c_void>() as *mut Json)) as i32));
    let entry: *mut GateEntry = ((if ng != 0 {
        resize(
            null_mut::<c_void>(),
            ((ng as usize) * size_of::<GateEntry>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut GateEntry);
    let f: *mut Setting = (resize(
        null_mut::<c_void>(),
        (((n as usize) + ((3 * ng) as usize)) * size_of::<Setting>()),
    ) as *mut Setting);
    memcpy(
        f as *mut c_void,
        common as *mut c_void,
        ((n as usize) * size_of::<Setting>()),
    );
    let mut names: [*mut u16; 3] = [
        wide_ptr!("Include gate"),
        wide_ptr!("Center from start"),
        wide_ptr!("Gate width"),
    ];
    {
        let mut i: i32 = 0;
        while i < ng {
            {
                let g: *mut GateEntry = entry.offset(i as isize);
                let gate: *mut Json = if i == existing { added } else { at(gates, i) };
                {
                    let mut k: i32 = 0;
                    while k < 3 {
                        {
                            snprintf(
                                (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize) as *mut i8,
                                size_of::<[i8; 32]>(),
                                c"gate%d_%d".as_ptr().cast_mut(),
                                i,
                                k,
                            );
                            swprintf(
                                (&raw mut (*g).label as *mut [u16; 48]).offset(k as isize)
                                    as *mut u16,
                                (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                                wide_ptr!("%d. %ls"),
                                i + 1,
                                names[k as usize],
                            );
                            if k == 0 {
                                setbool(
                                    draft,
                                    (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                        as *mut i8,
                                    i < existing,
                                );
                            } else {
                                setnum(
                                    draft,
                                    (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                        as *mut i8,
                                    num(
                                        gate,
                                        if k == 1 {
                                            c"s".as_ptr().cast_mut()
                                        } else {
                                            c"width".as_ptr().cast_mut()
                                        },
                                    ),
                                );
                            }
                            (*f.offset({
                                let old = n;
                                n += 1;
                                old
                            } as isize)) = Setting {
                                page: wide_ptr!("Gates"),
                                path: (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                    as *mut i8,
                                label: (&raw mut (*g).label as *mut [u16; 48]).offset(k as isize)
                                    as *mut u16,
                                type_: if k == 0 {
                                    CHECK_BOX
                                } else {
                                    (if k == 1 { DISTANCE } else { POSITIVE })
                                },
                                initial: 0.0f64,
                                min: (if k == 2 { 12 } else { 0 }) as f64,
                                max: if k == 2 { 240.0f64 } else { 10000000.0f64 },
                                ..Default::default()
                            };
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fence Specification"),
        target: draft,
        fields: f,
        count: n,
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if style != fence_style(draft)
            && num(draft, c"height".as_ptr().cast_mut())
                == num(style, c"height".as_ptr().cast_mut())
        {
            setnum(
                draft,
                c"height".as_ptr().cast_mut(),
                num(fence_style(draft), c"height".as_ptr().cast_mut()),
            );
        }
        {
            let mut i: i32 = ng - 1;
            'cycle3: while i >= 0 {
                {
                    let g: *mut GateEntry = entry.offset(i as isize);
                    if !flag(
                        draft,
                        (&raw mut (*g).key as *mut [i8; 32]).offset(0isize) as *mut i8,
                    ) {
                        if i < existing {
                            remove_at(gates, i);
                        }
                        {
                            i -= 1;
                            continue 'cycle3;
                        }
                    }
                    let gate: *mut Json = if i == existing {
                        push(gates, node(OBJECT))
                    } else {
                        at(gates, i)
                    };
                    setnum(
                        gate,
                        c"s".as_ptr().cast_mut(),
                        num(
                            draft,
                            (&raw mut (*g).key as *mut [i8; 32]).offset(1isize) as *mut i8,
                        ),
                    );
                    setnum(
                        gate,
                        c"width".as_ptr().cast_mut(),
                        num(
                            draft,
                            (&raw mut (*g).key as *mut [i8; 32]).offset(2isize) as *mut i8,
                        ),
                    );
                }
                i -= 1;
            }
        }
    }
    drop(added);
    free(entry as *mut c_void);
    free(f as *mut c_void);
    return ok;
}

unsafe fn edit_fence(o: *mut Json) {
    if count(get(o, c"gates".as_ptr().cast_mut())) > FENCE_GATE_LIMIT {
        notice(wide_ptr!("This fence has too many gates for the editor."));
        return;
    }
    let draft: *mut Json = copy(o);
    let mut e: FenceEdit = FenceEdit {
        draft: draft,
        names: node(ARRAY),
        ..Default::default()
    };
    let mut f: [Setting; 16] = {
        let mut values = [Setting::default(); 16];
        values[0] = Setting {
            page: wide_ptr!("Fence"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: fence_styles.as_ptr().cast_mut(),
            ..Default::default()
        };
        values[1] = Setting {
            page: wide_ptr!("Fence"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 72.0f64,
            min: 1.0f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[2] = Setting {
            page: wide_ptr!("Fence"),
            path: c"postSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Maximum post spacing"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..Default::default()
        };
        values
    };
    let mut n: i32 = 3;
    if count(get(draft, c"pts".as_ptr().cast_mut())) >= 3 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Fence"),
            path: c"closed".as_ptr().cast_mut(),
            label: wide_ptr!("Closed fence"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    let common: i32 = n;
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Fence"),
        path: c"_length".as_ptr().cast_mut(),
        label: wide_ptr!("Length"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.length0 as *mut i8,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Fence"),
        path: c"_posts".as_ptr().cast_mut(),
        label: wide_ptr!("Posts"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.posts as *mut i8,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Fence"),
        path: c"_count".as_ptr().cast_mut(),
        label: wide_ptr!("Gates"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.gates as *mut i8,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Fence"),
        path: c"_addGate".as_ptr().cast_mut(),
        label: wide_ptr!("Longest open run"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Add Gate".as_ptr().cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_gate".as_ptr().cast_mut(),
        label: wide_ptr!("Gate"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: e.names,
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_center".as_ptr().cast_mut(),
        label: wide_ptr!("Center from start"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_width".as_ptr().cast_mut(),
        label: wide_ptr!("Gate width"),
        type_: POSITIVE,
        initial: 42.0f64,
        min: 12.0f64,
        max: 240.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_newGate".as_ptr().cast_mut(),
        label: wide_ptr!("Longest open run"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Add Gate".as_ptr().cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_removeGate".as_ptr().cast_mut(),
        label: wide_ptr!("Selected gate"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Remove Gate".as_ptr().cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Gates"),
        path: c"_count".as_ptr().cast_mut(),
        label: wide_ptr!("Gates"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.gates as *mut i8,
        ..Default::default()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fence Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        context: &raw mut e as *mut c_void,
        on_edit: Some(fence_edited),
        ..Default::default()
    };
    'cycle1: loop {
        e.style = fence_style(draft);
        if !visiting_specs() {
            gate_selection(
                &raw mut e,
                null_mut::<c_void>(),
                draft,
                get(draft, c"gates".as_ptr().cast_mut()),
                e.current,
            );
        }
        if (if (visiting_specs() as i32) != 0 {
            (fence_properties(draft, &raw mut f as *mut Setting, common) as i32)
        } else {
            (inspect_settings(&raw mut ui) as i32)
        }) == 0
        {
            break 'cycle1;
        }
        if !valid_gates(PlanRef::from_raw(draft)) {
            notice(wide_ptr!(
                "Keep each gate on the fence and leave space between gates."
            ));
            if visiting_specs() {
                break 'cycle1;
            }
            ui.initial_page = wide_ptr!("Gates");
            {
                continue 'cycle1;
            }
        }
        if count(get(draft, c"gates".as_ptr().cast_mut())) != 0 {
            put(
                o,
                c"gates".as_ptr().cast_mut(),
                copy(get(draft, c"gates".as_ptr().cast_mut())),
            );
        } else {
            unset(o, c"gates".as_ptr().cast_mut());
        }
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            text(draft, c"style".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"height".as_ptr().cast_mut(),
            num(draft, c"height".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"postSpacing".as_ptr().cast_mut(),
            num(draft, c"postSpacing".as_ptr().cast_mut()),
        );
        setbool(
            o,
            c"closed".as_ptr().cast_mut(),
            flag(draft, c"closed".as_ptr().cast_mut()),
        );
        changed(true);
        break 'cycle1;
    }
    drop(e.names);
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SiteFeature {
    pub item: *mut Json,
    pub cfg: *mut Json,
    pub vertical: *mut Setting,
    pub wall: bool,
    pub line: bool,
    pub kind: [i8; 64],
    pub area: [i8; 64],
    pub length0: [i8; 64],
    pub grade: [i8; 128],
    pub last: f64,
}
unsafe fn feature_level(e: *mut SiteFeature, kind: *mut i8) -> f64 {
    if (*e).wall {
        return num(
            (*e).cfg,
            if strcmp(kind, c"curb".as_ptr().cast_mut()) == 0 {
                c"curbHeight".as_ptr().cast_mut()
            } else {
                c"terrainWallHeight".as_ptr().cast_mut()
            },
        );
    }
    let def: *mut Json = get(
        property(scene_library().data, c"site.paved".as_ptr().cast_mut()),
        kind,
    );
    return fabs(num(def, c"raise".as_ptr().cast_mut()));
}

unsafe extern "C" fn site_feature_changed(
    h: *mut c_void,
    changes: *mut Json,
    context: *mut c_void,
) {
    let e: *mut SiteFeature = context as *mut SiteFeature;
    let kind: *mut i8 = if !get(changes, c"kind".as_ptr().cast_mut()).is_null() {
        text(changes, c"kind".as_ptr().cast_mut())
    } else {
        text((*e).item, c"kind".as_ptr().cast_mut())
    };
    let pond: bool = strcmp(kind, c"pond".as_ptr().cast_mut()) == 0;
    let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
    let key: *mut i8 = (*(*e).vertical).path;
    if !(strcmp(kind, &raw mut (*e).kind as *mut i8) == 0) {
        snprintf(
            &raw mut (*e).kind as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s".as_ptr().cast_mut(),
            kind,
        );
        let level: f64 = feature_level(e, kind);
        if get(changes, key).is_null() || num(changes, key) == (*e).last {
            setnum(changes, key, level);
            refresh_inspector_field(h, key);
        }
    }
    (*e).last = number(changes, key, (*e).last);
    (*(*e).vertical).min = (if (pond as i32) != 0 { 6 } else { 0 }) as f64;
    let curb: bool = option(
        changes,
        c"curb".as_ptr().cast_mut(),
        flag((*e).item, c"curb".as_ptr().cast_mut()),
    );
    enable_inspector_field(h, c"curb".as_ptr().cast_mut(), drive);
    enable_inspector_field(
        h,
        c"curbHeight".as_ptr().cast_mut(),
        (drive as i32) != 0 && (curb as i32) != 0,
    );
    let feature: *mut Json = copy((*e).item);
    merge_fields(feature, changes);
    if ((*e).line as i32) != 0 || ((*e).wall as i32) != 0 {
        plan_length(
            &raw mut (*e).length0 as *mut i8,
            site_run_length(feature),
            plan(),
        );
        refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    }
    if !(*e).wall {
        let ring: *mut Json = site_polygon(feature);
        format_area(
            &raw mut (*e).area as *mut i8,
            fabs(polygon_signed_area(ring)),
            units(plan()),
        );
        refresh_inspector_field(h, c"_area".as_ptr().cast_mut());
        drop(ring);
    }
    strcpy(
        &raw mut (*e).grade as *mut i8,
        if ((*e).wall as i32) != 0 {
            (if strcmp(kind, c"retaining".as_ptr().cast_mut()) == 0 {
                c"Height above the high side".as_ptr().cast_mut()
            } else {
                c"Height above terrain".as_ptr().cast_mut()
            })
        } else {
            (if (pond as i32) != 0 {
                c"Depth below water".as_ptr().cast_mut()
            } else {
                (if (drive as i32) != 0 && ((*e).line as i32) != 0 {
                    c"Level across its width".as_ptr().cast_mut()
                } else {
                    c"Height above terrain".as_ptr().cast_mut()
                })
            })
        },
    );
    refresh_inspector_field(h, c"_grade".as_ptr().cast_mut());
    drop(feature);
}

unsafe fn site_feature_editor(o: *mut Json, wall: bool) {
    let defs: *mut Json = property(scene_library().data, c"site.paved".as_ptr().cast_mut());
    let def: *mut Json = get(defs, text(o, c"kind".as_ptr().cast_mut()));
    let feature: bool = flag(def, c"feature".as_ptr().cast_mut());
    let line: bool =
        !wall && (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0;
    let options: *mut Json = node(ARRAY);
    let materials: *mut Json = copy(property(
        scene_library().data,
        c"site.materials".as_ptr().cast_mut(),
    ));
    if !wall {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(defs) {
                {
                    let type_: *mut Json = at(defs, i);
                    if (if (feature as i32) != 0 {
                        (!flag(type_, c"feature".as_ptr().cast_mut()) as i32)
                    } else {
                        (if (line as i32) != 0 {
                            (flag(type_, c"feature".as_ptr().cast_mut()) as i32)
                        } else {
                            ((strcmp((*type_).key, c"path".as_ptr().cast_mut()) == 0) as i32)
                        })
                    }) != 0
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setstr(
                        list_row(
                            options,
                            text(type_, c"label".as_ptr().cast_mut()),
                            null_mut::<i8>(),
                        ),
                        c"id".as_ptr().cast_mut(),
                        (*type_).key,
                    );
                }
                i += 1;
            }
        }
    }
    let mat: *mut i8 = site_surface(plan(), o);
    if find_id(materials, mat).is_null() {
        let m: *mut Json = material_def(scene_library(), plan(), mat);
        setstr(
            list_row(
                materials,
                if (*text(m, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(m, c"name".as_ptr().cast_mut())
                } else {
                    mat
                },
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            mat,
        );
    }
    let initial: *mut Json = copy(o);
    let draft: *mut Json = node(OBJECT);
    let cfg: *mut Json = site_prefs(plan());
    setstr(initial, c"material".as_ptr().cast_mut(), mat);
    let pond: bool = is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut());
    let mut level: f64 = if (wall as i32) != 0 {
        num(o, c"height".as_ptr().cast_mut())
    } else {
        number(
            o,
            c"raise".as_ptr().cast_mut(),
            num(def, c"raise".as_ptr().cast_mut()),
        )
    };
    if pond {
        level = fabs(level);
    }
    if !wall {
        setnum(initial, c"_height".as_ptr().cast_mut(), level);
    }
    let mut f: [Setting; 13] = [Setting::default(); 13];
    let mut n: i32 = 0;
    if wall {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"wall=Wall|curb=Curb|retaining=Retaining wall"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
    } else {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: options,
        };
    }
    let mut edit: SiteFeature = SiteFeature {
        item: o,
        cfg: cfg,
        vertical: (&raw mut f as *mut Setting).offset(n as isize),
        wall: wall,
        line: line,
        last: level,
        ..zeroed()
    };
    snprintf(
        &raw mut edit.kind as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s".as_ptr().cast_mut(),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: if (wall as i32) != 0 {
            c"height".as_ptr().cast_mut()
        } else {
            c"_height".as_ptr().cast_mut()
        },
        label: if (wall as i32) != 0 {
            wide_ptr!("Height")
        } else {
            wide_ptr!("Height or pond depth")
        },
        type_: DISTANCE,
        initial: level,
        min: (if (pond as i32) != 0 { 6 } else { 0 }) as f64,
        max: (if (wall as i32) != 0 { 2400 } else { 120 }) as f64,
        ..Default::default()
    };
    if line {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 6.0f64,
            max: 1200.0f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"thickness".as_ptr().cast_mut(),
        label: wide_ptr!("Thickness"),
        type_: POSITIVE,
        initial: 4.0f64,
        min: if (wall as i32) != 0 { 2.0f64 } else { 0.5f64 },
        max: (if (wall as i32) != 0 { 48 } else { 24 }) as f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"material".as_ptr().cast_mut(),
        label: wide_ptr!("Material"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: materials,
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"spline".as_ptr().cast_mut(),
        label: if (line as i32) != 0 {
            wide_ptr!("Smooth centerline")
        } else {
            (if (wall as i32) != 0 {
                wide_ptr!("Smooth curve")
            } else {
                wide_ptr!("Smooth outline")
            })
        },
        type_: CHECK_BOX,
        ..Default::default()
    };
    if !wall {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..Default::default()
        };
    }
    if line {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"curb".as_ptr().cast_mut(),
            label: wide_ptr!("Curbs"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"curbHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Curb height"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 1.0f64,
            max: 24.0f64,
            ..Default::default()
        };
    }
    if !wall {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Measurements"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.area as *mut i8,
            ..Default::default()
        };
    }
    if (wall as i32) != 0 || (line as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Measurements"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.length0 as *mut i8,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Measurements"),
        path: c"_grade".as_ptr().cast_mut(),
        label: wide_ptr!("Elevation"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut edit.grade as *mut i8,
        ..Default::default()
    };
    let mut ui: Inspector = Inspector {
        title: if (wall as i32) != 0 {
            wide_ptr!("Terrain Wall Specification")
        } else {
            wide_ptr!("Terrain Feature Specification")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        defaults: initial,
        context: &raw mut edit as *mut c_void,
        on_edit: Some(site_feature_changed),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let kind: *mut i8 = if !get(draft, c"kind".as_ptr().cast_mut()).is_null() {
            text(draft, c"kind".as_ptr().cast_mut())
        } else {
            text(o, c"kind".as_ptr().cast_mut())
        };
        if !is(o, c"kind".as_ptr().cast_mut(), kind)
            && get(
                draft,
                if (wall as i32) != 0 {
                    c"height".as_ptr().cast_mut()
                } else {
                    c"_height".as_ptr().cast_mut()
                },
            )
            .is_null()
        {
            setnum(
                draft,
                if (wall as i32) != 0 {
                    c"height".as_ptr().cast_mut()
                } else {
                    c"_height".as_ptr().cast_mut()
                },
                feature_level(&raw mut edit, kind),
            );
        }
        if !wall && !get(draft, c"_height".as_ptr().cast_mut()).is_null() {
            let x: f64 = num(draft, c"_height".as_ptr().cast_mut());
            setnum(
                draft,
                c"raise".as_ptr().cast_mut(),
                if strcmp(kind, c"pond".as_ptr().cast_mut()) == 0 {
                    (-fabs(x))
                } else {
                    x
                },
            );
            unset(draft, c"_height".as_ptr().cast_mut());
        }
        if !get(draft, c"material".as_ptr().cast_mut()).is_null()
            && !is(draft, c"material".as_ptr().cast_mut(), mat)
        {
            let mut key: [i8; 768] = [0; 768];
            let written: i32 = snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 768]>(),
                c"%s:surface".as_ptr().cast_mut(),
                id(o),
            );
            if (written > 0 && written < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                unset(
                    get(plan(), c"materials".as_ptr().cast_mut()),
                    &raw mut key as *mut i8,
                );
            }
        }
        merge_fields(o, draft);
        if (line as i32) != 0
            && (is(o, c"kind".as_ptr().cast_mut(), c"path".as_ptr().cast_mut()) as i32) != 0
        {
            unset(o, c"curb".as_ptr().cast_mut());
        }
        changed(true);
    }
    drop(options);
    drop(materials);
    drop(initial);
    drop(draft);
    drop(cfg);
}

#[no_mangle]
pub unsafe extern "C" fn site_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let group: *mut i8 = entity_group(plan(), o);
    if strcmp(group, c"terrain".as_ptr().cast_mut()) == 0 {
        if terrain_settings() {
            changed(true);
        }
        return true;
    }
    if strcmp(group, c"fences".as_ptr().cast_mut()) == 0 {
        edit_fence(o);
        return true;
    }
    if strcmp(group, c"paved".as_ptr().cast_mut()) == 0
        || strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0
    {
        site_feature_editor(o, strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0);
        return true;
    }
    let mut f: [Setting; 12] = [Setting::default(); 12];
    let mut n: i32 = 0;
    let mut title: *mut u16 = wide_ptr!("Site Specification");
    if strcmp(group, c"propertyLines".as_ptr().cast_mut()) == 0 {
        if !visiting_specs() && count(get(o, c"pts".as_ptr().cast_mut())) <= 1024 {
            survey_parcel(o);
            return true;
        }
        title = wide_ptr!("Property Line Specification");
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Property"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..Default::default()
        };
        if count(get(o, c"pts".as_ptr().cast_mut())) >= 3 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Property"),
                path: c"closed".as_ptr().cast_mut(),
                label: wide_ptr!("Closed parcel"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..Default::default()
            };
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Property"),
            path: c"showBearings".as_ptr().cast_mut(),
            label: wide_ptr!("Show bearings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Property"),
            path: c"setback".as_ptr().cast_mut(),
            label: wide_ptr!("Setback"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 2400.0f64,
            ..Default::default()
        };
    } else if strcmp(group, c"points".as_ptr().cast_mut()) == 0
        || strcmp(group, c"lines".as_ptr().cast_mut()) == 0
    {
        title = wide_ptr!("Elevation Specification");
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Elevation"),
            path: c"z".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        if strcmp(group, c"lines".as_ptr().cast_mut()) == 0 {
            if count(get(o, c"pts".as_ptr().cast_mut())) >= 3 {
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: wide_ptr!("Elevation"),
                    path: c"closed".as_ptr().cast_mut(),
                    label: wide_ptr!("Level region"),
                    type_: CHECK_BOX,
                    ..Default::default()
                };
            }
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Elevation"),
                path: c"spline".as_ptr().cast_mut(),
                label: wide_ptr!("Smooth curve"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        } else {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Elevation"),
                path: c"p.x".as_ptr().cast_mut(),
                label: wide_ptr!("X"),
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
                page: wide_ptr!("Elevation"),
                path: c"p.y".as_ptr().cast_mut(),
                label: wide_ptr!("Y"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: -10000000.0f64,
                max: 10000000.0f64,
                ..Default::default()
            };
        }
    } else if strcmp(group, c"modifiers".as_ptr().cast_mut()) == 0 {
        title = wide_ptr!("Terrain Region Specification");
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Region"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"hill=Hill|valley=Valley|flat=Flat|raised=Raised|lowered=Lowered|hole=Hole"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Region"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height or depth"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        };
        if !get(o, c"c".as_ptr().cast_mut()).is_null() {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Region"),
                path: c"r".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: POSITIVE,
                initial: 12.0f64,
                min: 0.1f64,
                max: 1000000.0f64,
                ..Default::default()
            };
        } else {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Region"),
                path: c"spline".as_ptr().cast_mut(),
                label: wide_ptr!("Smooth curve"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Region"),
            path: c"autoLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Use average when flat"),
            type_: CHECK_BOX,
            initial: ((get(o, c"elevation".as_ptr().cast_mut()).is_null()
                || (*get(o, c"elevation".as_ptr().cast_mut())).kind == NIL)
                as i32) as f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Region"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Flat elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
    } else if strcmp(group, c"breaks".as_ptr().cast_mut()) == 0 {
        title = wide_ptr!("Terrain Break Specification");
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Break"),
            path: c"spline".as_ptr().cast_mut(),
            label: wide_ptr!("Smooth curve"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    } else {
        return false;
    }
    let mut ui: Inspector = Inspector {
        title: title,
        target: o,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if !get(o, c"autoLevel".as_ptr().cast_mut()).is_null() {
            if flag(o, c"autoLevel".as_ptr().cast_mut()) {
                unset(o, c"elevation".as_ptr().cast_mut());
            } else if !(fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                number(o, c"elevation".as_ptr().cast_mut(), f32::NAN as f64) as f64,
            ) <= 0)
            {
                setnum(o, c"elevation".as_ptr().cast_mut(), 0.0f64);
            }
            unset(o, c"autoLevel".as_ptr().cast_mut());
        }
        changed(true);
    }
    return true;
}

#[cfg(test)]
mod site_tests {
    use super::*;

    #[test]
    fn paving_join_preserves_the_shared_point_and_moved_vertices() {
        let mut plan=json::Owned::from_bytes(br#"{"paved":[
            {"id":"keep","shape":"line","kind":"sidewalk","pts":[{"x":10,"z":9},{"x":20}]},
            {"id":"new","shape":"line","kind":"sidewalk","pts":[{"x":1,"note":"first"},{"x":5,"z":3},{"x":10.1,"z":7}]}
        ]}"#).unwrap();
        assert_eq!(join_section(PlanRef::empty(), &mut plan.edit(), 1), 0);
        let rows = plan.view().field(c"paved");
        assert_eq!(rows.count(), 1);
        assert!(rows.at(0).is(c"id", c"keep"));
        let path = rows.at(0).field(c"pts");
        assert_eq!(path.count(), 4);
        assert!(path.at(0).is(c"note", c"first"));
        assert_eq!(path.at(1).num(c"z"), 3.);
        assert_eq!(path.at(2).num(c"z"), 9.);
        assert_eq!(path.at(3).num(c"x"), 20.);
    }

    #[test]
    fn paving_join_checks_the_total_before_taking_either_path() {
        let mut plan = json::Owned::from_bytes(
            br#"{"paved":[
            {"shape":"line","pts":[{"x":-1},{"x":0}]},
            {"shape":"line","pts":[{"x":0},{"x":1}]}
        ]}"#,
        )
        .unwrap();
        let append = owned_ring((0..4093).map(|_| v(0., 0.)));
        plan.edit()
            .field(c"paved")
            .at(0)
            .field(c"pts")
            .append_rows(append);
        let before = plan.view().duplicate().unwrap();
        assert_eq!(join_section(PlanRef::empty(), &mut plan.edit(), 1), 1);
        assert!(before.view().same_value(plan.view()));
        plan.edit().field(c"paved").at(0).field(c"pts").remove(4094);
        assert_eq!(join_section(PlanRef::empty(), &mut plan.edit(), 1), 0);
        assert_eq!(
            plan.view().field(c"paved").at(0).field(c"pts").count(),
            4095
        );
    }

    #[test]
    fn terrain_form_keeps_cleared_state_and_does_not_save_measurements() {
        let mut drawing=json::Owned::from_bytes(br#"{
            "foundation":{"gradeAuto":true},"settings":{"grade":-8},
            "materials":{"terrain:surface":"old","terrain:skirt":"keep"},
            "terrain":{"cleared":true,"material":"soil","skirtMaterial":"stone",
                "perimeter":[{"x":0,"y":0},{"x":144,"y":0},{"x":0,"y":144}]},
            "fences":[{"pts":[{"x":0,"y":0},{"x":1,"y":0}]},{"pts":[{"x":200,"y":1},{"x":-10,"y":0}]}]
        }"#).unwrap();
        let mut form = TerrainForm::new(PlanRef::empty(), drawing.view(), None, false);
        assert_eq!(form.draft.view().num(c"_outside"), 1.);
        assert_eq!(form.draft.view().num(c"_edges"), 3.);
        assert!(form
            .draft
            .view()
            .text(c"_status")
            .to_bytes()
            .starts_with(b"Cleared"));
        form.draft.edit().set_number(c"grade", 6.);
        form.draft.edit().set_text(c"material", c"grass");
        assert_eq!(form.apply(PlanRef::empty(), drawing.edit()), Some(false));
        let plan = drawing.view();
        assert_eq!(plan.settings().num(c"grade"), 6.);
        assert!(!plan.field(c"foundation").flag(c"gradeAuto"));
        let terrain = plan.field(c"terrain");
        assert!(terrain.flag(c"cleared"));
        assert!(terrain.field(c"_status").is_null());
        assert!(terrain.field(c"_outside").is_null());
        assert!(plan.field(c"materials").field(c"terrain:surface").is_null());
        assert!(plan.field(c"materials").is(c"terrain:skirt", c"keep"));
    }

    #[test]
    fn terrain_form_rejects_an_edit_without_an_undo_checkpoint() {
        let mut drawing = json::Owned::from_bytes(br#"{"terrain":{"points":[{"z":7}]}}"#).unwrap();
        let mut form = TerrainForm::new(PlanRef::empty(), drawing.view(), None, false);
        form.draft.edit().set_flag(c"_remove", true);
        drawing
            .edit()
            .field(c"terrain")
            .field(c"points")
            .at(0)
            .set_number(c"z", 8.);
        let changed = drawing.view().stamp(0);
        assert_eq!(form.apply(PlanRef::empty(), drawing.edit()), None);
        assert_eq!(drawing.view().stamp(0), changed);
    }

    #[test]
    fn readers_keep_their_survey_across_freeze_rebuild_and_close() {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "terrain":{"autoRebuild":false,"quality":"low",
            "perimeter":[{"x":0,"y":0},{"x":100,"y":0},{"x":100,"y":100},{"x":0,"y":100}]},
            "settings":{"grade":-12}
        }"#,
        )
        .unwrap();
        let mut cache = SurveyCache::default();
        let first = cache
            .refresh(PlanRef::empty(), plan.view())
            .unwrap()
            .retain()
            .unwrap();
        plan.edit().field(c"settings").set_number(c"grade", -3.);
        assert!(cache.outdated(plan.view()));
        let keep = cache.refresh(PlanRef::empty(), plan.view()).unwrap();
        assert_eq!(keep.as_ptr(), first.as_ptr());
        cache.clear();
        let changed = cache
            .refresh(PlanRef::empty(), plan.view())
            .unwrap()
            .retain()
            .unwrap();
        assert!(!cache.outdated(plan.view()));
        std::mem::drop((cache, plan));
        assert_eq!(first.view().grade, -12.);
        assert_eq!(changed.view().grade, -3.);
        assert_ne!(changed.as_ptr(), first.as_ptr());
        assert_eq!(first.view().perimeter.count(), 4);
        assert!(first.view().inside(v(50., 50.)));
    }

    #[test]
    fn automatic_perimeter_moves_without_replacing_grip_nodes() {
        let mut cache = SurveyCache::default();
        let mut bounds = Bounds {
            valid: true,
            lo: v(-10., -20.),
            hi: v(10., 20.),
        };
        let corner = cache.outline(bounds).view().at(0).as_ptr();
        cache.clear();
        bounds.lo = v(-40., -60.);
        let changed = cache.outline(bounds).view();
        assert_eq!(changed.count(), 4);
        assert_eq!(changed.at(0).as_ptr(), corner);
        assert_eq!(dist(changed.at(0).xy(), bounds.lo), 0.);
    }

    #[test]
    fn moving_a_gate_stops_before_the_next_gate_and_at_path_ends() {
        let mut fence = json::Owned::from_bytes(
            br#"{
            "pts":[{"x":0,"y":0},{"x":120,"y":0}],
            "gates":[{"s":20,"width":20},{"s":80,"width":40}]
        }"#,
        )
        .unwrap();
        assert!(valid_gates(fence.view()));
        assert_eq!(
            relocate_gate(fence.edit(), v(20., 2.), v(180., 8.), 3.),
            Some(0)
        );
        assert_eq!(gate_point(fence.view(), 0).x, 50.);
        assert_eq!(
            relocate_gate(fence.edit(), v(80., 0.), v(200., 0.), 1.),
            Some(1)
        );
        assert_eq!(gate_point(fence.view(), 1).x, 100.);
        assert_eq!(
            relocate_gate(fence.edit(), v(50., 0.), v(-20., -5.), 1.),
            Some(0)
        );
        assert_eq!(gate_point(fence.view(), 0).x, 10.);
        assert!(valid_gates(fence.view()));
        let stamp = fence.view().stamp(0);
        assert_eq!(
            relocate_gate(fence.edit(), v(40., 0.), v(51., 0.), 1.),
            None
        );
        assert_eq!(fence.view().stamp(0), stamp);
    }

    #[test]
    fn narrow_return_corners_and_empty_paths_have_checked_offsets() {
        assert!(offset_path(&[], 4., true).is_empty());
        assert!(offset_path(&[v(0., 0.)], 4., false).is_empty());
        let q = offset_path(&[v(0., 0.), v(20., 0.), v(0., 0.)], 4., false);
        assert_eq!(q.len(), 4);
        assert_eq!(q[1].x, 20.);
        assert_eq!(q[1].y, -q[2].y);
        let p = json::Owned::from_bytes(br#"{"shape":"line","width":8,"pts":[{"x":0},{"x":20}]}"#)
            .unwrap();
        assert_eq!(outline_area(&paving_points(p.view())).abs(), 160.);
    }

    #[test]
    fn closed_routes_keep_original_points_and_bound_coordinates() {
        let mut route = json::Owned::from_bytes(
            br#"[null,{"x":0,"y":0,"id":"A"},
            {"x":0.5,"y":0},{"x":5e10,"y":-4e10,"note":"original"},
            false,{"x":0.01}]"#,
        )
        .unwrap();
        let vertex = route.view().at(3).as_ptr();
        assert_eq!(clean_route(route.edit(), true), 2);
        assert_eq!(route.view().at(0).id(), c"A");
        let second = route.view().at(1);
        assert_eq!(second.as_ptr(), vertex);
        assert_eq!(second.text(c"note"), c"original");
        assert_eq!(second.num(c"x"), 10_000_000.);
        assert_eq!(second.num(c"y"), -10_000_000.);
        assert_eq!(clean_route(route.edit(), true), 2);
    }

    #[test]
    fn terrain_migration_distinguishes_absent_and_default_contours() {
        let site = json::Owned::empty_object();
        let mut plan = json::Owned::empty_object();
        normalize_site(plan.edit(), site.view(), true);
        assert!(plan.view().field(c"terrain").is_null());
        plan.edit().replace(
            c"terrain",
            json::Owned::from_bytes(
                br#"{
            "datum":0,"contourInterval":12,"primaryEvery":5,
            "refPoint":true,"points":[{},{"p":{},"id":"kept"}]} "#,
            )
            .unwrap(),
        );
        normalize_site(plan.edit(), site.view(), true);
        let terrain = plan.view().field(c"terrain");
        assert!(terrain.is(c"elevationMode", c"pad"));
        for key in [c"primaryEvery", c"contourInterval"] {
            assert!(!terrain.field(key).is_null());
            assert_eq!(terrain.field(key).kind(), NIL);
        }
        assert!(terrain.field(c"refPoint").is_null());
        assert_eq!(terrain.field(c"points").count(), 1);
        assert_eq!(terrain.field(c"points").at(0).id(), c"kept");
        let stamp = terrain.stamp(0);
        normalize_site(plan.edit(), site.view(), true);
        assert_eq!(plan.view().field(c"terrain").stamp(0), stamp);
    }
}
