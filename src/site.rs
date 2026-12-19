use crate::*;
use std::ffi::CStr;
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

fn site_preferences(plan: PlanRef<'_>, site: PlanRef<'_>) -> json::Owned {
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

unsafe fn initial_terrain(p: *mut Json) -> *mut Json {
    terrain_defaults(
        PlanRef::from_raw(p),
        PlanRef::from_raw(scene_library().data).field(c"site"),
    )
    .into_raw()
}

/// # Safety
/// Called with exclusive access to the active drawing. The returned
/// terrain remains a child of that drawing.
#[no_mangle]
pub unsafe extern "C" fn terrain_edit() -> *mut Json {
    let mut drawing = PlanEdit::from_raw(plan());
    if drawing.view().field(c"terrain").kind() != OBJECT {
        let site = PlanRef::from_raw(scene_library().data).field(c"site");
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
    terrain.as_mut_ptr()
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

#[no_mangle]
pub unsafe extern "C" fn site_shape(cmd: i32, a: V, b: V) -> *mut Json {
    let kidney: bool = cmd == SITE_KIDNEY || cmd == SITE_BED_KIDNEY || cmd == SITE_POND_KIDNEY;
    let metric: bool = units(plan()) >= MM;
    let size: f64 = if cmd == SITE_ELEVATION {
        (if (metric as i32) != 0 {
            (600.0f64 / 25.4f64)
        } else {
            96.0f64
        })
    } else {
        (if cmd == SITE_DRIVE_LINE {
            144.0f64
        } else {
            (if cmd == SITE_WALK_LINE {
                48.0f64
            } else {
                (if cmd == SITE_STEP {
                    24.0f64
                } else {
                    (if (metric as i32) != 0 {
                        (4000.0f64 / 25.4f64)
                    } else {
                        120.0f64
                    })
                })
            })
        })
    };
    let mut center: V = mul(add(a, b), 0.5f64);
    let mut r: V = v(fabs(b.x - a.x) / 2.0f64, fabs(b.y - a.y) / 2.0f64);
    if r.x < 3.0f64 || r.y < 3.0f64 || dist(a, b) * fmax(0.002f64, tool_zoom()) < 6.0f64 {
        let area: f64 = if (metric as i32) != 0 {
            ((if (kidney as i32) != 0 {
                6.0f64
            } else {
                13.6f64
            }) / 0.00064516f64)
        } else {
            (((if (kidney as i32) != 0 { 67 } else { 150 }) * 144) as f64)
        };
        let h: f64 = if (curved_shape(cmd) as i32) != 0 {
            sqrt(
                area / (if (kidney as i32) != 0 {
                    2.6f64
                } else {
                    3.141592653589793f64
                }),
            )
        } else {
            (size / 2.0f64)
        };
        r = v(h, h);
        center = a;
    }
    if !curved_shape(cmd) {
        let box_: *mut Json = node(ARRAY);
        push(box_, point(sub(center, r)));
        push(box_, point(add(center, v(r.x, -r.y))));
        push(box_, point(add(center, r)));
        push(box_, point(add(center, v(-r.x, r.y))));
        return box_;
    }
    let mut curve: [V; 9] = [
        V {
            x: -1i32 as f64,
            y: -1i32 as f64,
        },
        V {
            x: 0.1f64,
            y: -1i32 as f64,
        },
        V {
            x: 1.0f64,
            y: -0.85f64,
        },
        V {
            x: 1.0f64,
            y: 0.35f64,
        },
        V {
            x: 0.55f64,
            y: 1.0f64,
        },
        V {
            x: -0.15f64,
            y: 0.9f64,
        },
        V {
            x: -0.2f64,
            y: 0.15f64,
        },
        V {
            x: -0.75f64,
            y: 0.1f64,
        },
        V {
            x: -1i32 as f64,
            y: -0.3f64,
        },
    ];
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while (i
            < (if (kidney as i32) != 0 {
                ((size_of::<[V; 9]>() / size_of::<V>()) as i32)
            } else {
                8
            }))
        {
            {
                let dir: V = if (kidney as i32) != 0 {
                    curve[i as usize]
                } else {
                    rotate(
                        v(1.0f64, 0.0f64),
                        (3.141592653589793f64 * (i as f64)) / 4.0f64,
                    )
                };
                let q: V = add(center, v(dir.x * r.x * 1.1f64, dir.y * r.y * 1.1f64));
                push(
                    ring,
                    point(v(
                        floor(q.x * 100.0f64 + 0.5f64) / 100.0f64,
                        floor(q.y * 100.0f64 + 0.5f64) / 100.0f64,
                    )),
                );
            }
            i += 1;
        }
    }
    return ring;
}

#[no_mangle]
pub unsafe extern "C" fn site_surface(p: *mut Json, o: *mut Json) -> *mut i8 {
    let paint: *mut i8 = surface_override(p, o, c"surface".as_ptr().cast_mut());
    return if (*paint as i32) != 0 {
        paint
    } else {
        (if (*text(o, c"material".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"material".as_ptr().cast_mut())
        } else {
            c"concrete".as_ptr().cast_mut()
        })
    };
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

unsafe fn join_section(p: *mut Json, o: *mut Json) -> *mut Json {
    let list: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if (!is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
        || (flag(o, c"spline".as_ptr().cast_mut()) as i32) != 0
        || count(pts) < 2)
    {
        return o;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let other: *mut Json = at(list, i);
                let q: *mut Json = get(other, c"pts".as_ptr().cast_mut());
                if (other == o
                    || !is(
                        other,
                        c"shape".as_ptr().cast_mut(),
                        c"line".as_ptr().cast_mut(),
                    )
                    || !is(
                        other,
                        c"kind".as_ptr().cast_mut(),
                        text(o, c"kind".as_ptr().cast_mut()),
                    )
                    || (flag(other, c"spline".as_ptr().cast_mut()) as i32) != 0
                    || !(strcmp(site_surface(p, other), site_surface(p, o)) == 0)
                    || fabs(
                        num(o, c"width".as_ptr().cast_mut())
                            - num(other, c"width".as_ptr().cast_mut()),
                    ) > 0.5f64
                    || (flag(other, c"curb".as_ptr().cast_mut()) as i32)
                        != (flag(o, c"curb".as_ptr().cast_mut()) as i32)
                    || count(q) < 2
                    || count(q) + count(pts) > 4096)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut a: i32 = 0;
                    while a < 2 {
                        {
                            let mut b: i32 = 0;
                            'cycle3: while b < 2 {
                                {
                                    let end: V = xy(at(q, if a != 0 { 0 } else { (count(q) - 1) }));
                                    let start: V =
                                        xy(at(pts, if b != 0 { (count(pts) - 1) } else { 0 }));
                                    if dist(end, start) >= 1.0f64 {
                                        {
                                            b += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let joined: *mut Json = node(ARRAY);
                                    if a == 0 {
                                        {
                                            let mut j: i32 = 0;
                                            while j < count(q) {
                                                push(joined, copy(at(q, j)));
                                                j += 1;
                                            }
                                        }
                                    }
                                    {
                                        let mut j: i32 = 1;
                                        while j < count(pts) {
                                            {
                                                let k: i32 =
                                                    if a != 0 { (count(pts) - j) } else { j };
                                                push(
                                                    joined,
                                                    copy(at(
                                                        pts,
                                                        if b != 0 {
                                                            (count(pts) - k - 1)
                                                        } else {
                                                            k
                                                        },
                                                    )),
                                                );
                                            }
                                            j += 1;
                                        }
                                    }
                                    if a != 0 {
                                        {
                                            let mut j: i32 = 0;
                                            while j < count(q) {
                                                push(joined, copy(at(q, j)));
                                                j += 1;
                                            }
                                        }
                                    }
                                    put(other, c"pts".as_ptr().cast_mut(), joined);
                                    remove_at(list, count(list) - 1);
                                    return other;
                                }
                                b += 1;
                            }
                        }
                        a += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return o;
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

unsafe fn paving_override(kind: *mut i8) -> *mut i8 {
    let mut names: [*mut i8; 6] = [
        c"path".as_ptr().cast_mut(),
        c"patio".as_ptr().cast_mut(),
        c"garden-bed".as_ptr().cast_mut(),
        c"pond".as_ptr().cast_mut(),
        c"grass".as_ptr().cast_mut(),
        c"stepping".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(kind, names[i as usize]) == 0 {
                return (&raw mut (*app().site_preset.as_ptr()).material as *mut [i8; 64])
                    .offset(i as isize) as *mut i8;
            }
            i += 1;
        }
    }
    return null_mut::<i8>();
}

unsafe fn new_paving_material(cfg: *mut Json, kind: *mut i8) -> *mut i8 {
    let custom: *mut i8 = paving_override(kind);
    if !custom.is_null() && (*custom as i32) != 0 {
        return custom;
    }
    if strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0 {
        return text(cfg, c"drivewayMaterial".as_ptr().cast_mut());
    }
    if strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0 {
        return text(cfg, c"sidewalkMaterial".as_ptr().cast_mut());
    }
    return text(
        get(
            property(scene_library().data, c"site.paved".as_ptr().cast_mut()),
            kind,
        ),
        c"material".as_ptr().cast_mut(),
    );
}

unsafe fn new_fence_style(cfg: *mut Json) -> *mut i8 {
    return if (*(&raw mut (*app().site_preset.as_ptr()).style as *mut i8) as i32) != 0 {
        (&raw mut (*app().site_preset.as_ptr()).style as *mut i8)
    } else {
        text(cfg, c"fenceStyle".as_ptr().cast_mut())
    };
}

unsafe fn default_fence_height(cfg: *mut Json, style: *mut i8) -> f64 {
    let type_: *mut Json = get(
        property(scene_library().data, c"site.styles".as_ptr().cast_mut()),
        style,
    );
    let height: f64 = number(type_, c"height".as_ptr().cast_mut(), 72.0f64);
    return if (is(cfg, c"fenceStyle".as_ptr().cast_mut(), style) as i32) != 0 {
        number(cfg, c"fenceHeight".as_ptr().cast_mut(), height)
    } else {
        height
    };
}

unsafe fn new_fence_height(cfg: *mut Json) -> f64 {
    if app().site_preset.get().height > 0.0f64 {
        return app().site_preset.get().height;
    }
    return default_fence_height(cfg, new_fence_style(cfg));
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct NewFence {
    pub cfg: *mut Json,
    pub height: f64,
    pub previous: f64,
    pub style: [i8; 32],
}
unsafe extern "C" fn new_fence_changed(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut NewFence = context as *mut NewFence;
    let style: *mut i8 = text(changes, c"style".as_ptr().cast_mut());
    if (*style as i32) != 0 && !(strcmp(style, &raw mut (*d).style as *mut i8) == 0) {
        snprintf(
            &raw mut (*d).style as *mut i8,
            size_of::<[i8; 32]>(),
            c"%s".as_ptr().cast_mut(),
            style,
        );
        (*d).height = default_fence_height((*d).cfg, style);
        inspector_number_default(h, c"height", (*d).height, None);
        if get(changes, c"height".as_ptr().cast_mut()).is_null()
            || num(changes, c"height".as_ptr().cast_mut()) == (*d).previous
        {
            unset(changes, c"height".as_ptr().cast_mut());
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
        }
    }
    (*d).previous = number(changes, c"height".as_ptr().cast_mut(), (*d).height);
}

unsafe fn new_site_options(cmd: i32, reset: bool) {
    if !site_placement(cmd) {
        return;
    }
    let fence: bool = cmd == SITE_FENCE;
    let kind = paved_kind(cmd).as_ptr().cast_mut();
    let custom: *mut i8 = (if (fence as i32) != 0 {
        null_mut::<i8>()
    } else {
        paving_override(kind)
    });
    if reset {
        if fence {
            app().site_preset.update(|mut preset| {
                preset.style[0] = 0;
                preset
            });
            {
                let value = 0.0f64;
                app().site_preset.update(|mut state| {
                    state.height = value;
                    state
                });
            };
        } else if !custom.is_null() {
            (*custom) = 0 as i8;
        }
        return;
    }
    let cfg: *mut Json = site_prefs(plan());
    let draft: *mut Json = node(OBJECT);
    let style: *mut i8 = new_fence_style(cfg);
    let height: f64 = new_fence_height(cfg);
    let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0;
    let walk: bool = strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
    let width_key: *mut i8 = if (drive as i32) != 0 {
        c"drivewayWidth".as_ptr().cast_mut()
    } else {
        (if (walk as i32) != 0 {
            c"sidewalkWidth".as_ptr().cast_mut()
        } else {
            c"pathWidth".as_ptr().cast_mut()
        })
    };
    let material_key: *mut i8 = if (drive as i32) != 0 {
        c"drivewayMaterial".as_ptr().cast_mut()
    } else {
        c"sidewalkMaterial".as_ptr().cast_mut()
    };
    let mut f: [Setting; 4] = [Setting::default(); 4];
    let mut n: i32 = 0;
    if fence {
        setstr(draft, c"style".as_ptr().cast_mut(), style);
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("New fences"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: fence_styles.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("New fences"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: height,
            min: 12.0f64,
            max: 144.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("New fences"),
            path: c"_scope".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"New fences this session".as_ptr().cast_mut(),
            ..Default::default()
        };
    } else {
        if path_tool(cmd) {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("New paving"),
                path: c"width".as_ptr().cast_mut(),
                label: wide_ptr!("Width"),
                type_: POSITIVE,
                initial: num(cfg, width_key),
                min: (if (drive as i32) != 0 { 24 } else { 12 }) as f64,
                max: (if (drive as i32) != 0 { 600 } else { 240 }) as f64,
                ..Default::default()
            };
        }
        setstr(
            draft,
            c"material".as_ptr().cast_mut(),
            new_paving_material(cfg, kind),
        );
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("New paving"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: property(scene_library().data, c"site.materials".as_ptr().cast_mut()),
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("New paving"),
            path: c"_scope".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if custom.is_null() {
                c"Plan defaults".as_ptr().cast_mut()
            } else {
                (if (path_tool(cmd) as i32) != 0 {
                    c"Plan width, session material".as_ptr().cast_mut()
                } else {
                    c"New objects this session".as_ptr().cast_mut()
                })
            },
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if (fence as i32) != 0 {
            wide_ptr!("New Fence Settings")
        } else {
            wide_ptr!("New Paving Settings")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    let mut d: NewFence = NewFence {
        cfg: cfg,
        height: f[1].initial,
        previous: height,
        ..Default::default()
    };
    if fence {
        snprintf(
            &raw mut d.style as *mut i8,
            size_of::<[i8; 32]>(),
            c"%s".as_ptr().cast_mut(),
            style,
        );
        ui.on_edit = Some(new_fence_changed);
        ui.context = &raw mut d as *mut c_void;
    }
    if inspect_settings(&raw mut ui) {
        if fence {
            if !is(draft, c"style".as_ptr().cast_mut(), style) {
                snprintf(
                    &raw mut (*app().site_preset.as_ptr()).style as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(draft, c"style".as_ptr().cast_mut()),
                );
                {
                    let value = 0.0f64;
                    app().site_preset.update(|mut state| {
                        state.height = value;
                        state
                    });
                };
            }
            if !get(draft, c"height".as_ptr().cast_mut()).is_null() {
                {
                    let value = num(draft, c"height".as_ptr().cast_mut());
                    app().site_preset.update(|mut state| {
                        state.height = value;
                        state
                    });
                };
            }
        } else {
            let width: bool = !get(draft, c"width".as_ptr().cast_mut()).is_null()
                && fabs(num(cfg, width_key) - num(draft, c"width".as_ptr().cast_mut())) > 1e-06f64;
            let material: bool = !is(
                draft,
                c"material".as_ptr().cast_mut(),
                new_paving_material(cfg, kind),
            );
            if !custom.is_null() && (material as i32) != 0 {
                snprintf(
                    custom,
                    size_of::<[i8; 64]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(draft, c"material".as_ptr().cast_mut()),
                );
            }
            if (width as i32) != 0 || (custom.is_null() && (material as i32) != 0) {
                let site: *mut Json = ensure(settings(plan()), c"site".as_ptr().cast_mut(), OBJECT);
                if width {
                    setnum(site, width_key, num(draft, c"width".as_ptr().cast_mut()));
                }
                if custom.is_null() && (material as i32) != 0 {
                    setstr(
                        site,
                        material_key,
                        text(draft, c"material".as_ptr().cast_mut()),
                    );
                }
                changed(true);
            }
        }
    }
    drop(cfg);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn site_create(p: *mut Json, cmd: i32, pts: *mut Json) -> *mut Json {
    let line: bool = path_tool(cmd);
    let open: bool = ((line as i32) != 0
        || cmd == SITE_LINE
        || cmd == SITE_SPLINE
        || cmd == SITE_BREAK
        || cmd == SITE_FENCE
        || cmd == SITE_PROPERTY
        || (cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE));
    if (count(pts) < (if (open as i32) != 0 { 2 } else { 3 })) {
        return null_mut::<Json>();
    }
    let cfg: *mut Json = site_prefs(p);
    let mut o: *mut Json = null_mut::<Json>();
    let mut t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if cmd == SITE_BOUNDARY
        || cmd == SITE_LINE
        || cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || (cmd >= SITE_SPLINE && cmd <= SITE_HOLE)
    {
        if t.is_null() || (*t).kind != OBJECT {
            t = put(p, c"terrain".as_ptr().cast_mut(), initial_terrain(p));
        }
        setbool(t, c"cleared".as_ptr().cast_mut(), false);
        if cmd == SITE_BOUNDARY {
            put(t, c"perimeter".as_ptr().cast_mut(), copy(pts));
            drop(cfg);
            return t;
        }
        if cmd == SITE_BREAK {
            o = create(t, c"breaks".as_ptr().cast_mut(), null_mut::<i8>());
        } else if cmd == SITE_SPLINE || cmd == SITE_LINE || cmd == SITE_ELEVATION {
            o = create(t, c"lines".as_ptr().cast_mut(), null_mut::<i8>());
            setnum(o, c"z".as_ptr().cast_mut(), 0.0f64);
            setbool(o, c"closed".as_ptr().cast_mut(), cmd == SITE_ELEVATION);
            setbool(o, c"spline".as_ptr().cast_mut(), cmd == SITE_SPLINE);
        } else {
            o = create(t, c"modifiers".as_ptr().cast_mut(), null_mut::<i8>());
            let k: *mut i8 = if cmd == SITE_HILL {
                c"hill".as_ptr().cast_mut()
            } else {
                (if cmd == SITE_VALLEY {
                    c"valley".as_ptr().cast_mut()
                } else {
                    (if cmd == SITE_FLAT {
                        c"flat".as_ptr().cast_mut()
                    } else {
                        (if cmd == SITE_RAISED {
                            c"raised".as_ptr().cast_mut()
                        } else {
                            (if cmd == SITE_LOWERED {
                                c"lowered".as_ptr().cast_mut()
                            } else {
                                c"hole".as_ptr().cast_mut()
                            })
                        })
                    })
                })
            };
            setstr(o, c"kind".as_ptr().cast_mut(), k);
            let attr: *mut i8 = if cmd == SITE_HILL {
                c"hillHeight".as_ptr().cast_mut()
            } else {
                (if cmd == SITE_VALLEY {
                    c"valleyDepth".as_ptr().cast_mut()
                } else {
                    (if cmd == SITE_RAISED {
                        c"raisedHeight".as_ptr().cast_mut()
                    } else {
                        (if cmd == SITE_LOWERED {
                            c"loweredDepth".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    })
                })
            };
            setnum(o, c"height".as_ptr().cast_mut(), num(cfg, attr));
            if site_spline(cmd) {
                setbool(o, c"spline".as_ptr().cast_mut(), true);
            }
        }
    } else if cmd == SITE_PROPERTY {
        o = create(p, c"propertyLines".as_ptr().cast_mut(), null_mut::<i8>());
        setbool(o, c"closed".as_ptr().cast_mut(), count(pts) > 2);
        setbool(o, c"showBearings".as_ptr().cast_mut(), true);
    } else if cmd == SITE_FENCE {
        o = create(p, c"fences".as_ptr().cast_mut(), null_mut::<i8>());
        setstr(o, c"style".as_ptr().cast_mut(), new_fence_style(cfg));
        setnum(o, c"height".as_ptr().cast_mut(), new_fence_height(cfg));
        setnum(
            o,
            c"postSpacing".as_ptr().cast_mut(),
            number(cfg, c"postSpacing".as_ptr().cast_mut(), 96.0f64),
        );
    } else if cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE {
        let curb: bool = cmd >= SITE_CURB;
        let kind: *mut i8 = if (curb as i32) != 0 {
            c"curb".as_ptr().cast_mut()
        } else {
            (if cmd >= SITE_RETAIN {
                c"retaining".as_ptr().cast_mut()
            } else {
                c"wall".as_ptr().cast_mut()
            })
        };
        o = create(p, c"terrainWalls".as_ptr().cast_mut(), null_mut::<i8>());
        let type_: *mut Json = get(
            property(scene_library().data, c"site.walls".as_ptr().cast_mut()),
            kind,
        );
        setstr(o, c"kind".as_ptr().cast_mut(), kind);
        setnum(
            o,
            c"height".as_ptr().cast_mut(),
            num(
                cfg,
                if (curb as i32) != 0 {
                    c"curbHeight".as_ptr().cast_mut()
                } else {
                    c"terrainWallHeight".as_ptr().cast_mut()
                },
            ),
        );
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            num(type_, c"thickness".as_ptr().cast_mut()),
        );
        setstr(
            o,
            c"material".as_ptr().cast_mut(),
            text(type_, c"material".as_ptr().cast_mut()),
        );
        setbool(
            o,
            c"spline".as_ptr().cast_mut(),
            cmd == SITE_WALL_CURVE || cmd == SITE_RETAIN_CURVE || cmd == SITE_CURB_CURVE,
        );
    } else {
        o = create(p, c"paved".as_ptr().cast_mut(), null_mut::<i8>());
        let kind = paved_kind(cmd).as_ptr().cast_mut();
        let type_: *mut Json = get(
            property(scene_library().data, c"site.paved".as_ptr().cast_mut()),
            kind,
        );
        let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0;
        let walk: bool = strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
        setstr(o, c"kind".as_ptr().cast_mut(), kind);
        setstr(
            o,
            c"shape".as_ptr().cast_mut(),
            if (line as i32) != 0 {
                c"line".as_ptr().cast_mut()
            } else {
                c"area".as_ptr().cast_mut()
            },
        );
        setstr(
            o,
            c"material".as_ptr().cast_mut(),
            new_paving_material(cfg, kind),
        );
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            num(
                cfg,
                if (drive as i32) != 0 {
                    c"drivewayWidth".as_ptr().cast_mut()
                } else {
                    (if (walk as i32) != 0 {
                        c"sidewalkWidth".as_ptr().cast_mut()
                    } else {
                        c"pathWidth".as_ptr().cast_mut()
                    })
                },
            ),
        );
        setnum(
            o,
            c"raise".as_ptr().cast_mut(),
            num(type_, c"raise".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            if (drive as i32) != 0 || (walk as i32) != 0 || (line as i32) != 0 {
                num(
                    cfg,
                    if (drive as i32) != 0 {
                        c"drivewayThickness".as_ptr().cast_mut()
                    } else {
                        (if (walk as i32) != 0 {
                            c"sidewalkThickness".as_ptr().cast_mut()
                        } else {
                            c"pavingThickness".as_ptr().cast_mut()
                        })
                    },
                )
            } else {
                num(type_, c"thickness".as_ptr().cast_mut())
            },
        );
        setbool(
            o,
            c"curb".as_ptr().cast_mut(),
            (drive as i32) != 0 && (flag(cfg, c"drivewayCurb".as_ptr().cast_mut()) as i32) != 0,
        );
        setnum(
            o,
            c"curbHeight".as_ptr().cast_mut(),
            num(cfg, c"curbHeight".as_ptr().cast_mut()),
        );
        setbool(o, c"spline".as_ptr().cast_mut(), site_spline(cmd));
    }
    put(o, c"pts".as_ptr().cast_mut(), copy(pts));
    drop(cfg);
    if (cmd == SITE_FENCE || cmd == SITE_PROPERTY || cmd == SITE_LINE || cmd == SITE_SPLINE)
        && count(pts) >= 4
        && dist(xy(at(pts, 0)), xy(at(pts, count(pts) - 1))) < 0.5f64
    {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
        remove_at(get(o, c"pts".as_ptr().cast_mut()), count(pts) - 1);
    }
    return if cmd == DRIVE || cmd == SIDEWALK {
        join_section(p, o)
    } else {
        o
    };
}

unsafe extern "C" fn finish_site(pts: *mut Json) {
    let cmd: i32 = app().variant.get();
    let edit: *mut Json = node(OBJECT);
    let height: bool = cmd == SITE_LINE || cmd == SITE_SPLINE || cmd == SITE_ELEVATION;
    if height {
        let mut q: V = xy(at(pts, 0));
        if cmd == SITE_ELEVATION && count(pts) == 4 {
            q = mul(add(q, xy(at(pts, 2))), 0.5f64);
        }
        setnum(edit, c"z".as_ptr().cast_mut(), site_default_elevation(q));
        let mut form = PropertyForm::new(wide_str!("Elevation"));
        form.add(
            PropertyTarget::Item,
            PlanRef::from_raw(edit),
            c"z",
            wide_str!("Elevation"),
            DISTANCE,
        );
        if !form.edit_private(PlanEdit::from_raw(edit)) {
            drop(edit);
            return;
        }
    }
    let o: *mut Json = site_create(plan(), cmd, pts);
    if !o.is_null() {
        if cmd == SITE_PROPERTY {
            setbool(
                o,
                c"closed".as_ptr().cast_mut(),
                count(pts) > count(get(o, c"pts".as_ptr().cast_mut())),
            );
        }
        if cmd == SITE_BOUNDARY {
            set_tool(SELECT_TOOL);
        }
        if height {
            site_last_elevation(num(edit, c"z".as_ptr().cast_mut()));
        }
        merge_fields(o, edit);
        select_one(o);
        changed(true);
    }
    drop(edit);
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

#[no_mangle]
pub unsafe extern "C" fn site_motion(raw: V, keys: u64) {
    let ctrl: bool = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    let shift: bool = (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0;
    app().end.set(snap_position(
        raw,
        (app().sketch.get() != (null_mut::<c_void>() as *mut Json)),
        ctrl,
        keydown(83),
        shift,
    ));
    if (count(app().sketch.get()) >= 3
        && (site_closes() as i32) != 0
        && dist(xy(at(app().sketch.get(), 0)), raw) * tool_zoom() < 10.0f64)
    {
        app().end.set({
            let value = xy(at(app().sketch.get(), 0));
            app().snapped.set(value);
            value
        });
        app().snap_active.set(true);
        app().snap_kind.set(SNAP_END);
    }
}

#[no_mangle]
pub unsafe extern "C" fn site_vertex(raw: V, keys: u64) {
    site_motion(raw, keys);
    let n: i32 = count(app().sketch.get());
    let pos: V = app().end.get();
    if (n >= 3
        && (site_closes() as i32) != 0
        && dist(pos, xy(at(app().sketch.get(), 0))) * tool_zoom() < 10.0f64)
    {
        if !app().sketch_closed.get() {
            push(app().sketch.get(), copy(at(app().sketch.get(), 0)));
        }
        sketch_key(13);
        return;
    }
    if n != 0 && (dist(app().start.get(), pos) < 0.5f64 || n >= 1024) {
        return;
    }
    if n == 0 {
        select_one(null_mut::<Json>());
    }
    app().clear_typed();
    sketch_point(v(
        round(pos.x * 1000.0f64) / 1000.0f64,
        round(pos.y * 1000.0f64) / 1000.0f64,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn site_key(key: i32) -> bool {
    if !site_sketch() || app().sketch.get().is_null() {
        return false;
    }
    let n: i32 = count(app().sketch.get());
    if key == 8 || key == 46 {
        if (app().typed.get()[0]) != 0 {
            app().pop_typed();
        } else if n > 1 {
            remove_at(app().sketch.get(), n - 1);
            app().start.set(xy(at(app().sketch.get(), n - 2)));
            site_motion(app().mouse.get(), 0u64);
        } else {
            cancel_drag();
        }
    } else if key == 27 {
        if (app().typed.get()[0]) != 0 {
            app().clear_typed();
        } else if n
            >= (if (app().sketch_closed.get() as i32) != 0 {
                3
            } else {
                2
            })
        {
            sketch_key(13);
        } else {
            cancel_drag();
        }
    } else if key == 13 && (app().typed.get()[0] as i32) != 0 {
        let length = field_number(fixed_cstr(&app().typed.get()), DISTANCE, units(plan()));
        app().clear_typed();
        if let Some(len) = length.filter(|x| (0.5..100000000.0).contains(x)) {
            let u: V = if dist(app().end.get(), app().start.get()) > 0.001f64 {
                unit(sub(app().end.get(), app().start.get()))
            } else {
                v(1.0f64, 0.0f64)
            };
            let p: V = add(app().start.get(), mul(u, len));
            sketch_point(v(
                round(p.x * 1000.0f64) / 1000.0f64,
                round(p.y * 1000.0f64) / 1000.0f64,
            ));
            if !app().sketch.get().is_null() {
                app().end.set(app().start.get());
            }
        }
    } else if (key == 13
        && n < (if (app().sketch_closed.get() as i32) != 0 {
            3
        } else {
            2
        }))
    {
        cancel_drag();
    } else {
        return false;
    }
    redraw();
    status();
    return true;
}

fn preview_outline(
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

#[no_mangle]
pub unsafe extern "C" fn site_draw(a: V, b: V) -> bool {
    if !site_shape_tool(app().variant.get()) {
        return false;
    }
    let pts: *mut Json = site_shape(app().variant.get(), a, b);
    finish_site(pts);
    drop(pts);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn site_click(p: V) -> bool {
    if app().variant.get() != SITE_SET_REF {
        return false;
    }
    let t: *mut Json = terrain_edit();
    let q: V = snap_position(p, false, false, false, false);
    let drawing = PlanRef::from_raw(plan());
    let height =
        acquire_terrain(drawing).map_or_else(|| site_grade(drawing), |g| g.view().site_height(q));
    setpt(t, c"refPoint".as_ptr().cast_mut(), q);
    setnum(
        t,
        c"surfaceAt".as_ptr().cast_mut(),
        round(height * 100.0f64) / 100.0f64,
    );
    setstr(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"reference".as_ptr().cast_mut(),
    );
    set_tool(SELECT_TOOL);
    select_one(t);
    changed(true);
    return true;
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

#[no_mangle]
pub unsafe extern "C" fn site_command(cmd: i32) -> bool {
    if cmd == NEW_SITE_OPTIONS || cmd == RESET_SITE_OPTIONS {
        new_site_options(app().variant.get(), cmd == RESET_SITE_OPTIONS);
        if !visiting_specs() {
            redraw();
        }
        return true;
    }
    if cmd == SITE_DELETE {
        edit_command(SITE_CLEAR);
        return true;
    }
    if cmd == SITE_CONTOURS {
        let t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
        if t.is_null() || (item_locked(t) as i32) != 0 {
            return true;
        }
        setbool(
            t,
            c"showContours".as_ptr().cast_mut(),
            !option(t, c"showContours".as_ptr().cast_mut(), true),
        );
        changed(true);
        return true;
    }
    if cmd == SITE_DEL_REF {
        let t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
        if !get(t, c"refPoint".as_ptr().cast_mut()).is_null() {
            unset(t, c"refPoint".as_ptr().cast_mut());
            if is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            ) {
                setstr(
                    t,
                    c"elevationMode".as_ptr().cast_mut(),
                    c"auto".as_ptr().cast_mut(),
                );
            }
            changed(true);
        }
        return true;
    }
    if cmd == SITE_CUT_HOUSE {
        cut_buildings();
        return true;
    }
    if cmd == SITE_SET_REF {
        show_site();
        start_variant(SITE_POINT, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == SITE_POINT {
        show_site();
        set_tool(cmd);
        return true;
    }
    if cmd != DRIVE
        && cmd != SIDEWALK
        && cmd != SITE_POLYGON
        && cmd != SITE_BOUNDARY
        && cmd != SITE_LINE
        && cmd != SITE_HILL
        && cmd != SITE_VALLEY
        && (cmd < SITE_SPLINE || cmd > SITE_CURB_CURVE)
    {
        return false;
    }
    show_site();
    if cmd == SITE_BOUNDARY && get(plan(), c"terrain".as_ptr().cast_mut()).is_null() {
        let t: *mut Json = terrain_edit();
        set_tool(SELECT_TOOL);
        select_one(t);
        changed(true);
        return true;
    }
    if site_shape_tool(cmd) {
        start_variant(RECT_TOOL, cmd, null_mut::<Json>());
    } else {
        let open: bool = ((path_tool(cmd) as i32) != 0
            || cmd == SITE_LINE
            || cmd == SITE_SPLINE
            || cmd == SITE_BREAK
            || cmd == SITE_PROPERTY
            || (cmd >= SITE_FENCE && cmd <= SITE_CURB_CURVE));
        let mut base: i32 = (if cmd >= SITE_BOUNDARY && cmd <= SITE_VALLEY {
            cmd
        } else {
            (if (open as i32) != 0 {
                LINE_TOOL
            } else {
                RECT_TOOL
            })
        });
        if cmd == DRIVE || cmd == SIDEWALK {
            base = cmd;
        }
        start_sketch(base, cmd, !open, Some(finish_site), null_mut::<Json>());
    }
    return true;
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
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct GroundMeasure {
    pub f: *mut TerrainField,
    pub depth: f64,
    pub volume: f64,
    pub follow: bool,
    pub triangles: i32,
}
unsafe extern "C" fn ground_measure(data: *mut c_void, a: V, b: V, c: V) {
    let m: *mut GroundMeasure = data as *mut GroundMeasure;
    let area: f64 = fabs(cross(sub(b, a), sub(c, a))) * 0.5f64;
    let mean: f64 =
        (terrain_value((*m).f, a) + terrain_value((*m).f, b) + terrain_value((*m).f, c)) / 3.0f64;
    (*m).volume += area
        * ((*m).depth
            + (if ((*m).follow as i32) != 0 {
                0.0f64
            } else {
                (mean - (*(*m).f).low)
            }));
    (*m).triangles += 1;
}

unsafe fn describe_terrain(draft: *mut Json, t: *mut Json, f: *mut TerrainField) {
    let state: *mut i8 = if (flag(t, c"cleared".as_ptr().cast_mut()) as i32) != 0 {
        c"Cleared. Use Build Terrain to restore the surface."
            .as_ptr()
            .cast_mut()
    } else {
        (if f.is_null() {
            c"No surface".as_ptr().cast_mut()
        } else {
            (if (terrain_outdated(app().doc.as_ptr()) as i32) != 0 {
                c"Changed. Use Build Terrain to update the surface."
                    .as_ptr()
                    .cast_mut()
            } else {
                (if (option(t, c"autoRebuild".as_ptr().cast_mut(), true) as i32) != 0 {
                    c"Up to date".as_ptr().cast_mut()
                } else {
                    c"Up to date. Manual rebuild is on.".as_ptr().cast_mut()
                })
            })
        })
    };
    setstr(draft, c"_status".as_ptr().cast_mut(), state);
    let u: i32 = units(plan());
    let mut lo: [i8; 64] = [0; 64];
    let mut hi: [i8; 64] = [0; 64];
    let mut s: [i8; 200] = [0; 200];
    if !f.is_null() {
        plan_length(&raw mut lo as *mut i8, (*f).low, plan());
        plan_length(&raw mut hi as *mut i8, (*f).high, plan());
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            c"%s to %s".as_ptr().cast_mut(),
            &raw mut lo as *mut i8,
            &raw mut hi as *mut i8,
        );
        setstr(draft, c"_range".as_ptr().cast_mut(), &raw mut s as *mut i8);
        let mut m: GroundMeasure = GroundMeasure {
            f: f,
            depth: number(t, c"skirt".as_ptr().cast_mut(), 24.0f64),
            follow: is(
                t,
                c"skirtMode".as_ptr().cast_mut(),
                c"follow".as_ptr().cast_mut(),
            ),
            ..Default::default()
        };
        terrain_triangles(
            f,
            (*f).rings,
            Some(ground_measure),
            &raw mut m as *mut c_void,
        );
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            c"%d".as_ptr().cast_mut(),
            m.triangles,
        );
        setstr(
            draft,
            c"_triangles".as_ptr().cast_mut(),
            &raw mut s as *mut i8,
        );
        plan_length(&raw mut lo as *mut i8, (*f).dx, plan());
        setstr(draft, c"_size".as_ptr().cast_mut(), &raw mut lo as *mut i8);
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            if u >= MM {
                c"%.1f m\xc2\xb3".as_ptr().cast_mut()
            } else {
                c"%.1f cu yd".as_ptr().cast_mut()
            },
            if u >= MM {
                (m.volume * 0.0254f64 * 0.0254f64 * 0.0254f64)
            } else {
                (m.volume / 46656.0f64)
            },
        );
        setstr(draft, c"_volume".as_ptr().cast_mut(), &raw mut s as *mut i8);
        plan_length(&raw mut lo as *mut i8, (*f).datum, plan());
        setstr(draft, c"_datum".as_ptr().cast_mut(), &raw mut lo as *mut i8);
    }
    let per: *mut Json = if count(get(t, c"perimeter".as_ptr().cast_mut())) >= 3 {
        get(t, c"perimeter".as_ptr().cast_mut())
    } else {
        (if !f.is_null() {
            (*f).perimeter
        } else {
            null_mut::<Json>()
        })
    };
    if !per.is_null() {
        plan_length(&raw mut lo as *mut i8, site_path_length(per, true), plan());
        setstr(
            draft,
            c"_length".as_ptr().cast_mut(),
            &raw mut lo as *mut i8,
        );
        format_area(&raw mut lo as *mut i8, fabs(polygon_signed_area(per)), u);
        setstr(draft, c"_area".as_ptr().cast_mut(), &raw mut lo as *mut i8);
        setnum(draft, c"_edges".as_ptr().cast_mut(), count(per) as f64);
        let mut outside: i32 = 0;
        let mut groups: [*mut i8; 4] = [
            c"paved".as_ptr().cast_mut(),
            c"propertyLines".as_ptr().cast_mut(),
            c"fences".as_ptr().cast_mut(),
            c"terrainWalls".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let list: *mut Json = get(plan(), groups[k as usize]);
                    {
                        let mut i: i32 = 0;
                        while i < count(list) {
                            {
                                let a: *mut Json = get(at(list, i), c"pts".as_ptr().cast_mut());
                                {
                                    let mut j: i32 = 0;
                                    'cycle3: while j < count(a) {
                                        if !in_outline(per, xy(at(a, j)))
                                            && site_project(
                                                per,
                                                true,
                                                xy(at(a, j)),
                                                null_mut::<f64>(),
                                                null_mut::<V>(),
                                                null_mut::<i32>(),
                                            ) > 0.0001f64
                                        {
                                            outside += 1;
                                            break 'cycle3;
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            i += 1;
                        }
                    }
                }
                k += 1;
            }
        }
        setnum(draft, c"_outside".as_ptr().cast_mut(), outside as f64);
    }
    setnum(
        draft,
        c"_points".as_ptr().cast_mut(),
        count(get(t, c"points".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_lines".as_ptr().cast_mut(),
        count(get(t, c"lines".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_breaks".as_ptr().cast_mut(),
        count(get(t, c"breaks".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_mods".as_ptr().cast_mut(),
        count(get(t, c"modifiers".as_ptr().cast_mut())) as f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn terrain_settings() -> bool {
    let mut t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
    let draft: *mut Json = initial_terrain(plan());
    if !t.is_null() && (*t).kind == OBJECT {
        {
            let mut i: i32 = 0;
            while i < count(t) {
                {
                    let item: *mut Json = at(t, i);
                    if (*item).kind != ARRAY && (*item).kind != OBJECT && (*item).kind != NIL {
                        put(draft, (*item).key, copy(item));
                    }
                }
                i += 1;
            }
        }
    }
    let grade: f64 = number(
        settings(plan()),
        c"grade".as_ptr().cast_mut(),
        number(
            get(plan(), c"foundation".as_ptr().cast_mut()),
            c"grade".as_ptr().cast_mut(),
            -12i32 as f64,
        ),
    );
    setnum(draft, c"grade".as_ptr().cast_mut(), grade);
    let metric: bool = units(plan()) >= MM;
    let cleared: bool = flag(t, c"cleared".as_ptr().cast_mut());
    let held = acquire_terrain(PlanRef::from_raw(plan()));
    describe_terrain(
        draft,
        t,
        held.as_ref().map_or(null_mut(), TerrainOwner::as_ptr),
    );
    let field = held.as_ref().map(TerrainOwner::view);
    let saved = PlanRef::from_raw(t).field(c"refPoint");
    let ref_ = if !saved.is_null() {
        saved.xy()
    } else {
        field.map_or(V::default(), |f| f.reference)
    };
    let z = field.map_or(0., |g| g.datum);
    let here = field.map_or(grade, |g| g.site_height(ref_));
    let mats: *mut Json = property(scene_library().data, c"site.materials".as_ptr().cast_mut());
    let mut fields: [Setting; 54] = [Setting { page: wide_ptr!("Terrain"), path: c"grade".as_ptr().cast_mut(), label: wide_ptr!("Finished grade"), type_: DISTANCE, initial:   -12i32  as f64 , min:   -120000i32  as f64 , max: 120000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"elevationMode".as_ptr().cast_mut(), label: wide_ptr!("Elevation reference"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|reference=Reference point|contour0=Zero contour|pad=Building pad elevation".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"datum".as_ptr().cast_mut(), label: wide_ptr!("Building pad elevation"), type_: DISTANCE, initial: z, min:  -10000000.0f64 , max: 10000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"surfaceAt".as_ptr().cast_mut(), label: wide_ptr!("Reference height"), type_: DISTANCE, initial: num(draft, c"grade".as_ptr().cast_mut()), min:  -10000000.0f64 , max: 10000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"pad".as_ptr().cast_mut(), label: wide_ptr!("Flatten under building"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"padMargin".as_ptr().cast_mut(), label: wide_ptr!("Pad margin"), type_: DISTANCE, initial: 60.0f64, min: 0.0f64, max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"clipBuilding".as_ptr().cast_mut(), label: wide_ptr!("Cut around buildings"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"automaticBounds".as_ptr().cast_mut(), label: wide_ptr!("Automatic perimeter"), type_: CHECK_BOX, initial: (((count(get(t, c"perimeter".as_ptr().cast_mut())) < 3) as i32) as f64), ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"autoRebuild".as_ptr().cast_mut(), label: wide_ptr!("Auto rebuild terrain"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_status".as_ptr().cast_mut(), label: wide_ptr!("Status"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_range".as_ptr().cast_mut(), label: wide_ptr!("Elevation range"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_datum".as_ptr().cast_mut(), label: wide_ptr!("Current pad elevation"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_x".as_ptr().cast_mut(), label: wide_ptr!("Reference X"), type_: DISTANCE, initial:  ref_ .x, min:  -10000000.0f64 , max: 10000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_y".as_ptr().cast_mut(), label: wide_ptr!("Reference Y"), type_: DISTANCE, initial:  ref_ .y, min:  -10000000.0f64 , max: 10000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_outside".as_ptr().cast_mut(), label: wide_ptr!("Items outside perimeter"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_fit".as_ptr().cast_mut(), label: wide_ptr!("Fit perimeter to building"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Reference"), path: c"_rebuild".as_ptr().cast_mut(), label: wide_ptr!("Rebuild on OK"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Surface"), path: c"quality".as_ptr().cast_mut(), label: wide_ptr!("Mesh quality"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"low=Low|medium=Medium|high=High|custom=Custom".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Surface"), path: c"triangles".as_ptr().cast_mut(), label: wide_ptr!("Custom triangle target"), type_: INTEGER, initial: 32000.0f64, min: 200.0f64, max: 124000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Surface"), path: c"smoothing".as_ptr().cast_mut(), label: wide_ptr!("Surface smoothing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"linear=Linear|low=Low|medium=Medium|high=High".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Surface"), path: c"material".as_ptr().cast_mut(), label: wide_ptr!("Material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Surface"), path: c"skirtMaterial".as_ptr().cast_mut(), label: wide_ptr!("Skirt material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Surface"), path: c"skirt".as_ptr().cast_mut(), label: wide_ptr!("Skirt depth"), type_: DISTANCE, initial: 24.0f64, min: 0.0f64, max: 1000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Surface"), path: c"skirtMode".as_ptr().cast_mut(), label: wide_ptr!("Skirt bottom"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|follow=Follow terrain".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"showContours".as_ptr().cast_mut(), label: wide_ptr!("Show contours"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"contourInterval".as_ptr().cast_mut(), label: wide_ptr!("Contour interval"), type_: POSITIVE, initial:  if  (metric as i32) != 0  { (250.0f64 / 25.4f64) } else { 12.0f64 } , min: 0.1f64, max: 1000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"primaryEvery".as_ptr().cast_mut(), label: wide_ptr!("Primary every"), type_: INTEGER, initial:  (if  (metric as i32) != 0  { 4 } else { 5 }) as f64 , min: 1.0f64, max: 1000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"contourOffset".as_ptr().cast_mut(), label: wide_ptr!("Contour offset"), type_: DISTANCE, initial: 0.0f64, min:  -10000000.0f64 , max: 10000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"labelContours".as_ptr().cast_mut(), label: wide_ptr!("Label contours"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"labelSecondary".as_ptr().cast_mut(), label: wide_ptr!("Label secondary"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"highlightNegative".as_ptr().cast_mut(), label: wide_ptr!("Highlight negative"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"labelUnits".as_ptr().cast_mut(), label: wide_ptr!("Label units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Plan units|ft=Decimal feet|in=Feet and inches|m=Meters|mm=Millimeters".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Contours"), path: c"contourSmoothing".as_ptr().cast_mut(), label: wide_ptr!("Smoothing passes"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 6.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"lineColor".as_ptr().cast_mut(), label: wide_ptr!("Perimeter color"), type_: HEX_COLOR, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"lineWeight".as_ptr().cast_mut(), label: wide_ptr!("Line weight"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"linePattern".as_ptr().cast_mut(), label: wide_ptr!("Line pattern"), type_: CHOICE, initial: 2.0f64, min: 0.0f64, max: 0.0f64, options: c"solid=Solid|dashed=Dashed|dash-dot=Dash-dot".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"fill".as_ptr().cast_mut(), label: wide_ptr!("Fill terrain"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"fillColor".as_ptr().cast_mut(), label: wide_ptr!("Fill color"), type_: HEX_COLOR, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"showLabel".as_ptr().cast_mut(), label: wide_ptr!("Show label"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"labelText".as_ptr().cast_mut(), label: wide_ptr!("Label"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"description".as_ptr().cast_mut(), label: wide_ptr!("Description"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"comments".as_ptr().cast_mut(), label: wide_ptr!("Comments"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_length".as_ptr().cast_mut(), label: wide_ptr!("Perimeter"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_area".as_ptr().cast_mut(), label: wide_ptr!("Area"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_volume".as_ptr().cast_mut(), label: wide_ptr!("Volume"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_edges".as_ptr().cast_mut(), label: wide_ptr!("Perimeter edges"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_triangles".as_ptr().cast_mut(), label: wide_ptr!("Surface triangles"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Measurements"), path: c"_size".as_ptr().cast_mut(), label: wide_ptr!("Triangle size"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_points".as_ptr().cast_mut(), label: wide_ptr!("Elevation points"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_lines".as_ptr().cast_mut(), label: wide_ptr!("Lines and regions"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_breaks".as_ptr().cast_mut(), label: wide_ptr!("Terrain breaks"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_mods".as_ptr().cast_mut(), label: wide_ptr!("Modifiers and holes"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_defaultContours".as_ptr().cast_mut(), label: wide_ptr!("Reset contour spacing"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Elevation data"), path: c"_remove".as_ptr().cast_mut(), label: wide_ptr!("Remove elevation data"), type_: CHECK_BOX, ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Terrain Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 54]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if fabs(num(draft, c"grade".as_ptr().cast_mut()) - grade) > 0.0001f64 {
            let foundation: *mut Json = get(plan(), c"foundation".as_ptr().cast_mut());
            let manual: f64 = num(draft, c"grade".as_ptr().cast_mut());
            setnum(settings(plan()), c"grade".as_ptr().cast_mut(), manual);
            setbool(foundation, c"gradeAuto".as_ptr().cast_mut(), false);
            setnum(foundation, c"grade".as_ptr().cast_mut(), manual);
        }
        t = terrain_edit();
        if !is(
            t,
            c"material".as_ptr().cast_mut(),
            text(draft, c"material".as_ptr().cast_mut()),
        ) {
            unset(
                get(plan(), c"materials".as_ptr().cast_mut()),
                c"terrain:surface".as_ptr().cast_mut(),
            );
        }
        if !is(
            t,
            c"skirtMaterial".as_ptr().cast_mut(),
            text(draft, c"skirtMaterial".as_ptr().cast_mut()),
        ) {
            unset(
                get(plan(), c"materials".as_ptr().cast_mut()),
                c"terrain:skirt".as_ptr().cast_mut(),
            );
        }
        if !get(draft, c"_x".as_ptr().cast_mut()).is_null()
            || !get(draft, c"_y".as_ptr().cast_mut()).is_null()
        {
            setpt(
                t,
                c"refPoint".as_ptr().cast_mut(),
                v(
                    number(draft, c"_x".as_ptr().cast_mut(), ref_.x),
                    number(draft, c"_y".as_ptr().cast_mut(), ref_.y),
                ),
            );
            if !is(
                draft,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            ) && get(draft, c"surfaceAt".as_ptr().cast_mut()).is_null()
            {
                setnum(
                    draft,
                    c"surfaceAt".as_ptr().cast_mut(),
                    round(here * 100.0f64) / 100.0f64,
                );
            }
            setstr(
                draft,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            );
        }
        if !get(draft, c"automaticBounds".as_ptr().cast_mut()).is_null() {
            if flag(draft, c"automaticBounds".as_ptr().cast_mut()) {
                put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
            } else if count(get(t, c"perimeter".as_ptr().cast_mut())) < 3 {
                let b: Bounds = site_bounds(plan());
                let a: *mut Json = put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
                push(a, point(b.lo));
                push(a, point(v(b.hi.x, b.lo.y)));
                push(a, point(b.hi));
                push(a, point(v(b.lo.x, b.hi.y)));
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(draft) {
                {
                    let item: *mut Json = at(draft, i);
                    if (*(*item).key.offset(0isize) as i32) != 95
                        && (*item).kind != ARRAY
                        && (*item).kind != OBJECT
                        && !(strcmp((*item).key, c"automaticBounds".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"grade".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"cleared".as_ptr().cast_mut()) == 0)
                    {
                        put(t, (*item).key, copy(item));
                    }
                }
                i += 1;
            }
        }
        if flag(draft, c"_defaultContours".as_ptr().cast_mut()) {
            put(t, c"contourInterval".as_ptr().cast_mut(), node(NIL));
            put(t, c"primaryEvery".as_ptr().cast_mut(), node(NIL));
            unset(t, c"customContours".as_ptr().cast_mut());
        } else if num(t, c"contourInterval".as_ptr().cast_mut()) == 12.0f64
            && number(t, c"primaryEvery".as_ptr().cast_mut(), 5.0f64) == 5.0f64
        {
            setbool(t, c"customContours".as_ptr().cast_mut(), true);
        }
        if flag(draft, c"_remove".as_ptr().cast_mut()) {
            put(t, c"points".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"lines".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"breaks".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"modifiers".as_ptr().cast_mut(), node(ARRAY));
        }
        if flag(draft, c"_fit".as_ptr().cast_mut()) {
            fit_terrain(plan());
        }
        if (flag(draft, c"_rebuild".as_ptr().cast_mut()) as i32) != 0
            || (flag(draft, c"_fit".as_ptr().cast_mut()) as i32) != 0
        {
            terrain_rebuild(app().doc.as_ptr());
        } else if cleared {
            setbool(t, c"cleared".as_ptr().cast_mut(), true);
        }
    }
    drop(draft);
    return ok;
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
