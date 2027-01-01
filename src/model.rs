use crate::*;
use std::{
    cell::Cell,
    ffi::{CStr, CString},
    ptr::NonNull,
    sync::atomic::{AtomicU32, Ordering},
};

/// Every plan array that holds entities, in search order.
static COLLECTIONS: [&CStr; 40] = [
    c"levels",
    c"walls",
    c"openings",
    c"roomTags",
    c"objects",
    c"cadShapes",
    c"dimensions",
    c"annotations",
    c"stairs",
    c"roofPlanes",
    c"cameras",
    c"paved",
    c"decks",
    c"wires",
    c"beams",
    c"mepRuns",
    c"walkPaths",
    c"slabs",
    c"piers",
    c"ceilingPlanes",
    c"framingLines",
    c"framingMembers",
    c"moldingPolylines",
    c"cornerTrims",
    c"propertyLines",
    c"fences",
    c"terrainWalls",
    c"wallRegions",
    c"gableLines",
    c"dormers",
    c"skylights",
    c"countertops",
    c"backsplashes",
    c"cadBlocks",
    c"cadBlockDefs",
    c"sunAngles",
    c"planSchedules",
    c"cadImports",
    c"layerSets",
    c"textures",
];

/// Maximum size of a finish key in bytes, including its NUL terminator.
const KEY_BYTES: usize = 768;

/// View a C string without copying it. A null pointer reads as empty.
///
/// # Safety
/// `s` must be null or a valid string that stays alive and unchanged while the
/// returned slice is in use.
unsafe fn c_bytes<'a>(s: *const i8) -> &'a [u8] {
    if s.is_null() {
        &[]
    } else {
        CStr::from_ptr(s).to_bytes()
    }
}

/// Build a temporary C string. Callers never pass embedded NULs.
fn c_text(text: impl Into<Vec<u8>>) -> CString {
    CString::new(text).unwrap_or_default()
}

/// Fill a fixed text field, cutting long text to leave room for the final NUL.
fn fixed_text<const N: usize>(text: &[u8]) -> [i8; N] {
    let mut out = [0; N];
    for (slot, &byte) in out.iter_mut().take(N.saturating_sub(1)).zip(text) {
        *slot = byte as i8;
    }
    out
}

/// Join a finish key, rejecting empty keys and those that exceed the limit.
fn binding_key(parts: &[&[u8]]) -> Option<CString> {
    let key = parts.concat();
    (!key.is_empty() && key.len() < KEY_BYTES).then(|| c_text(key))
}

/// Copy a finished scratch list into a CRT block that the caller frees.
fn own_slice<T: Copy>(items: &[T]) -> *mut T {
    const { assert!(align_of::<T>() <= 16) };
    // SAFETY: `resize` returns a fresh block of at least this many bytes or
    // ends the process. CRT blocks are aligned to 16 bytes.
    unsafe {
        let out = resize(null_mut(), size_of_val(items)).cast::<T>();
        std::ptr::copy_nonoverlapping(items.as_ptr(), out, items.len());
        out
    }
}

pub(crate) fn keep_entities(mut plan: PlanEdit<'_>, ids: PlanRef<'_>) {
    for &group in &COLLECTIONS {
        if [c"levels", c"cadBlockDefs", c"layerSets", c"textures"].contains(&group) {
            continue;
        }
        plan.field(group).retain_rows(|o| {
            !ids.field(o.id()).is_null()
                || (group == c"openings" && ids.flag(o.text(c"wallId")))
                || (group == c"roofPlanes" && !ids.field(o.text(c"dormerId")).is_null())
        });
    }
}

/// # Safety
/// Supply an editable plan and a separate, readable ID map.
#[no_mangle]
pub unsafe extern "C" fn isolate_entities(p: *mut Json, ids: *mut Json) {
    unsafe { keep_entities(PlanEdit::from_raw(p), PlanRef::from_raw(ids)) };
}

#[no_mangle]
pub unsafe extern "C" fn settings(p: *mut Json) -> *mut Json {
    return get(p, c"settings".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn host(p: *mut Json, o: *mut Json) -> *mut Json {
    return find_id(
        get(p, c"walls".as_ptr().cast_mut()),
        text(o, c"wallId".as_ptr().cast_mut()),
    );
}

fn valid_point(point: PlanRef<'_>) -> bool {
    point.kind() == OBJECT
        && [c"x", c"y"]
            .iter()
            .all(|key| point.number(key, f64::INFINITY).abs() < 1e7)
}

pub(crate) fn stack_levels(levels: &mut PlanEdit<'_>) {
    let count = levels.view().count();
    if count == 0 {
        return;
    }
    let base = (0..count)
        .find(|&i| !levels.view().at(i).is(c"kind", c"basement"))
        .unwrap_or(count - 1);
    let mut floor = levels.at(base);
    if !floor.view().is(c"kind", c"floor") {
        floor.set_text(c"kind", c"floor");
    }
    floor.set_number(c"elevation", 0.0);
    for i in base + 1..count {
        let prev = levels.view().at(i - 1);
        let elevation = prev.num(c"elevation")
            + prev.num(c"height")
            + levels.view().at(i).num(c"floorThickness");
        levels.at(i).set_number(c"elevation", elevation);
    }
    for i in (0..base).rev() {
        let above = levels.view().at(i + 1);
        let elevation = above.num(c"elevation")
            - above.num(c"floorThickness")
            - levels.view().at(i).num(c"height");
        levels.at(i).set_number(c"elevation", elevation);
    }
}

#[no_mangle]
pub unsafe extern "C" fn restack(p: *mut Json) {
    // SAFETY: the editor grants exclusive access to this plan for the call.
    stack_levels(&mut unsafe { PlanEdit::from_raw(p) }.field(c"levels"));
}

pub(crate) fn entity_name(initial: u8) -> CString {
    static SERIAL: AtomicU32 = AtomicU32::new(1);
    let prefix = char::from(initial);
    // SAFETY: the CRT accepts a null time output and clock has no arguments.
    let (seconds, ticks) = unsafe { (time(null_mut()) as u64, clock() as u32) };
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    c_text(format!("{prefix}{seconds:x}-{ticks:x}-{serial:x}"))
}

/// # Safety
/// The object must be editable and collection must be null or have a readable first byte.
#[no_mangle]
pub unsafe extern "C" fn assign_entity_id(obj: *mut Json, collection: *mut i8) {
    if collection.is_null() {
        return;
    }
    // SAFETY: copy before changing the object, which could own the name.
    let name = entity_name(unsafe { *collection } as u8);
    unsafe { PlanEdit::from_raw(obj) }.set_text(c"id", &name);
}

impl<'a> PlanEdit<'a> {
    /// Add a named item and keep the returned edit tied to this drawing.
    /// A malformed collection is left in place.
    pub(crate) fn append_entity(
        &mut self,
        collection: &CStr,
        level: Option<&CStr>,
    ) -> PlanEdit<'_> {
        self.reborrow().into_new_entity(collection, level)
    }

    /// Consume the root edit when the caller will only need the new row.
    pub(crate) fn into_new_entity(
        mut self,
        collection: &CStr,
        level: Option<&CStr>,
    ) -> PlanEdit<'a> {
        let Some(&initial) = collection.to_bytes().first() else {
            return PlanEdit::missing();
        };
        self.default_array(collection);
        let mut rows = self.into_field(collection);
        let index = rows.view().count();
        if !rows.append_owned(json::Owned::empty_object()) {
            return PlanEdit::missing();
        }
        let mut row = rows.into_at(index);
        row.set_text(c"id", &entity_name(initial));
        if let Some(level) = level {
            row.set_text(c"levelId", level);
        }
        row
    }
}

/// # Safety
/// Lend a writable drawing and terminated strings. They can belong to
/// the drawing, so finish reading them before growing the collection.
/// The returned row remains owned by the drawing.
#[no_mangle]
pub unsafe extern "C" fn create(p: *mut Json, collection: *mut i8, level: *mut i8) -> *mut Json {
    if p.is_null() || collection.is_null() {
        return null_mut();
    }
    let name = unsafe { CStr::from_ptr(collection) }.to_owned();
    let floor = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) }.to_owned());
    unsafe { PlanEdit::from_raw(p) }
        .append_entity(&name, floor.as_deref())
        .as_mut_ptr()
}

fn normalize_schedules(plan: &mut PlanEdit<'_>) {
    let rows = plan.view().field(c"planSchedules");
    if rows.is_null() {
        return;
    }
    if rows.kind() != ARRAY {
        plan.unset(c"planSchedules");
        return;
    }
    let (mut rows, levels) = plan.field_with(c"planSchedules", c"levels");
    for i in (0..rows.view().count()).rev() {
        let row = rows.view().at(i);
        if row.id().is_empty()
            || row.text(c"scheduleId").is_empty()
            || !valid_point(row.field(c"at"))
            || levels.find_id(row.text(c"levelId")).is_null()
        {
            rows.remove(i);
        } else if row.num(c"size") <= 0.0 {
            rows.at(i).set_number(c"size", 6.0);
        }
    }
}

// These labels follow the footprint of a floor, independently of room names.
fn normalize_living_labels(plan: &mut PlanEdit<'_>) {
    if plan.view().field(c"livingAreaLabels").kind() != OBJECT {
        plan.replace_object(c"livingAreaLabels");
    }
    let (mut labels, levels) = plan.field_with(c"livingAreaLabels", c"levels");
    for i in (0..labels.view().count()).rev() {
        let label = labels.view().at(i);
        if label.kind() != OBJECT || label.key().is_none_or(|id| levels.find_id(id).is_null()) {
            labels.remove(i);
        }
    }
    for level in levels.children() {
        labels.default_object(level.id());
    }
}

pub(crate) fn covers_opening(line: PlanRef<'_>, opening: &CStr) -> bool {
    !opening.is_empty()
        && (line.is(c"openingId", opening)
            || line
                .field(c"otherOpeningIds")
                .children()
                .any(|link| link.as_text() == opening))
}

#[no_mangle]
pub unsafe extern "C" fn gable_covers(line: *mut Json, opening: *mut i8) -> bool {
    if opening.is_null() {
        return false;
    }
    covers_opening(PlanRef::from_raw(line), CStr::from_ptr(opening))
}

/// Promote the first surviving opening for a shared gable. A paste passes
/// an old-to-new ID map, while normal edits pass the live openings list.
pub(crate) fn relink_gable_openings(mut line: PlanEdit<'_>, openings: PlanRef<'_>) -> bool {
    let more = line.view().field(c"otherOpeningIds");
    if more.is_null() && !line.view().has(c"openingId") {
        return true;
    }
    let paste = openings.kind() == OBJECT;
    let old = line.view().text(c"openingId");
    if more.is_null() && !paste {
        return !openings.find_id(old).is_null();
    }
    let resolve = |key: &CStr| {
        if paste {
            openings.text(key)
        } else {
            openings.find_id(key).id()
        }
    };
    let mut first = resolve(old);
    let mut links = json::Owned::empty_array();
    for key in more.children() {
        let next = resolve(key.as_text());
        if next.is_empty() || first == next {
            continue;
        }
        if first.is_empty() {
            first = next;
        } else {
            links.edit().append_owned(json::Owned::text(next));
        }
    }
    if first.is_empty() {
        line.unset(c"openingId");
    } else {
        line.set_text(c"openingId", first);
    }
    if links.view().count() > 0 {
        line.replace(c"otherOpeningIds", links);
    } else {
        line.unset(c"otherOpeningIds");
    }
    !first.is_empty()
}

/// # Safety
/// The line is exclusively writable and the separate list or ID map
/// is readable until relinking finishes.
#[no_mangle]
pub unsafe extern "C" fn relink_gable(line: *mut Json, openings: *mut Json) -> bool {
    unsafe { relink_gable_openings(PlanEdit::from_raw(line), PlanRef::from_raw(openings)) }
}

fn prune_roof_links(mut drawing: PlanEdit<'_>) {
    for group in [c"gableLines", c"dormers", c"skylights", c"roofPlanes"] {
        for i in (0..drawing.view().field(group).count()).rev() {
            let row = drawing.view().field(group).at(i);
            let missing_level = drawing
                .view()
                .field(c"levels")
                .find_id(row.text(c"levelId"))
                .is_null();
            let short_outline = group == c"roofPlanes" && row.field(c"outline").count() < 3;
            let mut remove = missing_level || short_outline;
            if !remove && group == c"gableLines" {
                let (mut lines, openings) = drawing.field_with(group, c"openings");
                remove = !relink_gable_openings(lines.at(i), openings);
            }
            if remove {
                erase_row(PlanRef::empty(), &mut drawing, group, i);
            }
        }
    }
}

#[test]
fn a_shared_gable_promotes_live_openings_and_releases_an_orphaned_line() {
    let mut plan = json::Owned::from_bytes(br#"{
      "levels":[{"id":"L"}],"openings":[{"id":"a"},{"id":"b"}],
      "gableLines":[{"levelId":"L","id":"one","openingId":"missing","otherOpeningIds":["gone","a","a","b"]},
                    {"levelId":"L","id":"two","openingId":"gone"}],
      "materials":{"two:face":"paint"}
    }"#).unwrap();
    prune_roof_links(plan.edit());
    let lines = plan.view().field(c"gableLines");
    assert_eq!(lines.count(), 1);
    assert!(lines.at(0).is(c"openingId", c"a"));
    assert_eq!(lines.at(0).field(c"otherOpeningIds").count(), 1);
    assert!(!plan.view().field(c"materials").has(c"two:face"));
    let map = json::Owned::from_bytes(br#"{"b":"copy"}"#).unwrap();
    assert!(relink_gable_openings(
        plan.edit().field(c"gableLines").at(0),
        map.view()
    ));
    let line = plan.view().field(c"gableLines").at(0);
    assert!(line.is(c"openingId", c"copy"));
    assert!(!line.has(c"otherOpeningIds"));
}

fn prepare_settings(plan: &mut PlanEdit<'_>, auto_roof: bool) -> bool {
    for name in COLLECTIONS {
        plan.default_array(name);
        let list = plan.view().field(name);
        if list.kind() != ARRAY || list.children().any(|item| item.kind() != OBJECT) {
            return false;
        }
    }
    for key in [c"settings", c"materials", c"layers3d"] {
        plan.default_object(key);
    }
    let mut s = plan.field(c"settings");
    if s.view().kind() != OBJECT {
        return false;
    }
    if s.view().field(c"autoRoof").is_null() {
        s.set_flag(c"autoRoof", auto_roof);
    }
    for (key, value) in [
        (c"roofPitch", 6.0),
        (c"roofThickness", 8.75),
        (c"eaveOverhang", 18.0),
        (c"gableOverhang", 12.0),
        (c"rafterDepth", 7.25),
        (c"fasciaHeight", 7.25),
    ] {
        s.default_number(key, value);
    }
    for (key, value) in [
        (c"roofFraming", c"rafters"),
        (c"roofMaterial", c"roof-shingle-charcoal"),
        (c"soffit", c"boxed"),
    ] {
        if s.view().field(key).is_null() {
            s.set_text(key, value);
        }
    }
    if s.view().field(c"gutters").is_null() {
        s.set_flag(c"gutters", true);
    }
    for (key, value) in [
        (c"exteriorWallThickness", 6.0),
        (c"interiorWallThickness", 4.5),
        (c"ceilingHeight", 96.0),
        (c"floorThickness", 12.0),
    ] {
        s.default_number(key, value);
    }
    let mut labels = s.field(c"roomLabels");
    if !labels.view().is_null() {
        if labels.view().num(c"rev") < 2.0 {
            labels.unset(c"unspecified");
        }
        labels.set_number(c"rev", 2.0);
    }
    s.default_number(c"northAngle", 0.0);
    s.default_number(c"latitude", 39.1);
    s.default_number(c"longitude", -94.6);
    s.default_object(c"door");
    s.default_object(c"window");
    true
}

fn prepare_floors(plan: &mut PlanEdit<'_>) -> bool {
    let mut s = plan.field(c"settings");
    let mut door = s.field(c"door");
    door.default_number(c"width", 36.0);
    door.default_number(c"height", 80.0);
    let mut window = s.field(c"window");
    window.default_number(c"width", 36.0);
    window.default_number(c"height", 48.0);
    window.default_number(c"sill", 32.0);
    let ceiling = s.view().num(c"ceilingHeight");
    let thickness = s.view().num(c"floorThickness");
    let mut levels = plan.field(c"levels");
    if levels.view().count() == 0 {
        levels.append_object();
    }
    if !(1..=256).contains(&levels.view().count()) {
        return false;
    }
    for i in 0..levels.view().count() {
        if levels.view().at(i).id().is_empty() {
            levels.at(i).set_text(c"id", &c_text(format!("L{}", i + 1)));
        }
        let id = levels.view().at(i).id();
        if levels
            .view()
            .children()
            .take(i as usize)
            .any(|prev| prev.id() == id)
        {
            return false;
        }
        let mut floor = levels.at(i);
        if floor.view().text(c"name").is_empty() {
            floor.set_text(c"name", &c_text(format!("Floor {}", i + 1)));
        }
        floor.default_number(c"height", ceiling);
        floor.default_number(c"floorThickness", thickness);
        if !floor.view().is(c"kind", c"basement") {
            floor.set_text(c"kind", c"floor");
        }
        let height = floor.view().num(c"height");
        if height <= 0.0
            || height > 100000.0
            || floor.view().num(c"floorThickness").abs() > 100000.0
        {
            return false;
        }
    }
    stack_levels(&mut levels);
    true
}

fn prepare_entities(plan: &mut PlanEdit<'_>) -> bool {
    let levels = plan.view().field(c"levels");
    let first = levels
        .children()
        .find(|l| l.is(c"kind", c"floor"))
        .unwrap_or(levels.at(0))
        .id()
        .to_owned();
    let (mut walls, settings) = plan.field_with(c"walls", c"settings");
    for i in 0..walls.view().count() {
        let mut wall = walls.at(i);
        if !valid_point(wall.view().field(c"a"))
            || !valid_point(wall.view().field(c"b"))
            || wall.view().id().is_empty()
        {
            return false;
        }
        wall.default_number(c"height", settings.num(c"ceilingHeight"));
        wall.default_number(c"thickness", settings.num(c"exteriorWallThickness"));
        if !(0.0..=100000.0).contains(&wall.view().num(c"height"))
            || wall.view().num(c"thickness").abs() > 100000.0
        {
            return false;
        }
    }
    for name in [c"walls", c"roomTags", c"objects"] {
        let mut list = plan.field(name);
        for i in 0..list.view().count() {
            let mut item = list.at(i);
            if item.view().text(c"levelId").is_empty() {
                item.set_text(c"levelId", &first);
            }
        }
    }
    let mut openings = plan.field(c"openings");
    for i in 0..openings.view().count() {
        let mut opening = openings.at(i);
        opening.default_number(c"sill", 0.0);
        opening.default_number(c"width", 36.0);
        opening.default_number(c"height", 80.0);
        if opening.view().text(c"kind").is_empty() {
            opening.set_text(c"kind", c"door");
        }
    }
    let active = plan.view().text(c"activeLayerSet").to_owned();
    let mut sets = plan.field(c"layerSets");
    if sets.view().count() == 0 {
        let mut set = sets.append_object();
        set.set_text(c"id", c"working");
        set.set_text(c"name", c"Working Plan");
    }
    if sets.view().find_id(&active).is_null() {
        let id = sets.view().at(0).id().to_owned();
        plan.set_text(c"activeLayerSet", &id);
    }
    let mut sets = plan.field(c"layerSets");
    for i in 0..sets.view().count() {
        sets.at(i).default_object(c"overrides");
    }
    let mut planes = plan.field(c"roofPlanes");
    for i in 0..planes.view().count() {
        let mut plane = planes.at(i);
        if !valid_point(plane.view().field(c"baseB")) && valid_point(plane.view().field(c"baseA")) {
            let point = sub(
                plane.view().point(c"baseA"),
                perp(plane.view().point(c"up")),
            );
            if plane.view().field(c"baseB").kind() != OBJECT {
                plane.replace_object(c"baseB");
            }
            let mut base = plane.field(c"baseB");
            base.set_number(c"x", point.x);
            base.set_number(c"y", point.y);
        }
        plane.default_number(c"thickness", 9.0);
        if plane.view().text(c"levelId").is_empty() {
            plane.set_text(c"levelId", &first);
        }
    }
    true
}

unsafe fn migrate(p: *mut Json) -> bool {
    let mut plan = PlanEdit::from_raw(p);
    let version = plan.view().num(c"version");
    if !matches!(version, 1.0 | 2.0) || plan.view().field(c"walls").is_null() {
        return false;
    }
    let old = version == 1.0;
    let auto_roof = !old && plan.view().field(c"roofPlanes").is_null();
    normalize_schedules(&mut plan);
    plan.set_number(c"version", 2.0);
    if plan.view().text(c"ifcProjectId").is_empty() {
        assign_project_id(p);
    }
    if !prepare_settings(&mut PlanEdit::from_raw(p), auto_roof) {
        return false;
    }
    normalize_plan_units(p);
    let mut plan = PlanEdit::from_raw(p);
    if !prepare_floors(&mut plan) || !prepare_entities(&mut plan) {
        return false;
    }
    remove_duplicate_walls(plan);
    let s = settings(p);
    repair_wall_types(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
        old,
    );
    construction::clean(PlanEdit::from_raw(p));
    normalize_openings(p, true);
    prune_roof_links(PlanEdit::from_raw(p));
    normalize_decks(p, true);
    normalize_room_tags(p);
    normalize_foundation(p, old);
    if !sync_foundation(p, false) {
        return false;
    }
    if PlanRef::from_raw(s).flag(c"autoRoof")
        && !rebuild_planes(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            c"keep",
        )
        .built
    {
        PlanEdit::from_raw(s).set_flag(c"autoRoof", false);
    }
    if !refresh_roof_openings(PlanEdit::from_raw(p)) {
        return false;
    }
    repair_structure(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
    );
    normalize_flights(&mut PlanEdit::from_raw(p), true);
    normalize_frames(p, true);
    normalize_materials(p);
    repair_cabinets(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
    );
    normalize_fixtures(p, true);
    repair_plants(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
    );
    normalize_cad(p);
    normalize_imports(p, true);
    repair_trim(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
    );
    repair_electrical(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
    );
    normalize_mep(p, true);
    normalize_layout(p, true);
    repair_dimensions(PlanRef::empty(), &mut PlanEdit::from_raw(p), true);
    repair_cameras(PlanEdit::from_raw(p), true);
    repair_solar(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
    );
    repair_render_settings(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
        true,
    );
    site_normalize(p, true);
    normalize_living_labels(&mut PlanEdit::from_raw(p));
    view_labels::normalize_view_labels(PlanEdit::from_raw(p));
    settle_regions(PlanEdit::from_raw(p));
    prune_layers(PlanEdit::from_raw(p));
    return true;
}

pub(crate) fn entity_group_name(group: &CStr) -> Option<&'static CStr> {
    COLLECTIONS.iter().copied().find(|name| *name == group)
}

pub(crate) fn is_entity_collection(group: &CStr) -> bool {
    entity_group_name(group).is_some()
}

/// # Safety
/// The group is null or a terminated string.
#[no_mangle]
pub unsafe extern "C" fn entity_collection(group: *mut i8) -> bool {
    !group.is_null() && is_entity_collection(unsafe { CStr::from_ptr(group) })
}

#[no_mangle]
pub unsafe extern "C" fn entity_group(p: *mut Json, item: *mut Json) -> *mut i8 {
    let mut position: i32 = 0;
    return entity_position(p, item, &raw mut position);
}

/// Locate an item by identity without borrowing any storage from the
/// editor. The group names are static and the index is relative to its list.
pub(crate) fn entity_location(
    plan: PlanRef<'_>,
    item: PlanRef<'_>,
) -> Option<(&'static CStr, i32)> {
    stored_location(plan, item.as_ptr().cast_mut())
}

/// All locations that can be selected in a drawing. A foundation or
/// terrain root is its own owner and uses the legacy slot number -1.
#[derive(Clone, Copy)]
struct StoredGroup<'a> {
    name: &'static CStr,
    rows: PlanRef<'a>,
    single: bool,
}

fn stored_groups<'a>(plan: PlanRef<'a>) -> impl Iterator<Item = StoredGroup<'a>> {
    let single = |name, rows| StoredGroup {
        name,
        rows,
        single: true,
    };
    let lists = |root: PlanRef<'a>, names: &'static [&'static CStr]| {
        names.iter().map(move |&name| StoredGroup {
            name,
            rows: root.field(name),
            single: false,
        })
    };
    let foundation = plan.field(c"foundation");
    let terrain = plan.field(c"terrain");
    foundation
        .flag(c"built")
        .then_some(single(c"foundation", foundation))
        .into_iter()
        .chain(lists(plan, &COLLECTIONS))
        .chain(std::iter::once(single(c"terrain", terrain)))
        .chain(lists(plan, &[c"livingAreaLabels", c"sunShadows"]))
        .chain(lists(
            terrain,
            &[c"points", c"lines", c"modifiers", c"breaks"],
        ))
}

/// Look up a possibly retired identity without dereferencing it.
pub(crate) fn stored_location(
    plan: PlanRef<'_>,
    candidate: *mut Json,
) -> Option<(&'static CStr, i32)> {
    stored_entity(plan, candidate).map(|(group, index, _)| (group, index))
}

pub(crate) fn stored_entity(
    plan: PlanRef<'_>,
    candidate: *mut Json,
) -> Option<(&'static CStr, i32, PlanRef<'_>)> {
    if candidate.is_null() {
        return None;
    }
    stored_groups(plan).find_map(|g| {
        if g.single {
            return (g.rows.as_ptr() == candidate).then_some((g.name, -1, g.rows));
        }
        let index = g.rows.child_index(candidate)?;
        Some((g.name, index, g.rows.at(index)))
    })
}

/// Stop as soon as all the requested addresses have been matched.
/// A large selection should traverse each collection at most once.
pub(crate) fn visit_stored_rows<'a>(
    plan: PlanRef<'a>,
    mut done: impl FnMut(&'static CStr, i32, PlanRef<'a>) -> bool,
) {
    for group in stored_groups(plan) {
        if group.single {
            if !group.rows.is_null() && done(group.name, -1, group.rows) {
                break;
            }
        } else {
            for (index, row) in (0..).zip(group.rows.children()) {
                if done(group.name, index, row) {
                    return;
                }
            }
        }
    }
}

/// # Safety
/// Inputs are null or readable nodes. A non-null index must be writable.
#[no_mangle]
pub unsafe extern "C" fn entity_position(
    p: *mut Json,
    item: *mut Json,
    index: *mut i32,
) -> *mut i8 {
    let found = stored_location(unsafe { PlanRef::from_raw(p) }, item);
    let (group, slot) = found.unwrap_or_else(|| {
        // SAFETY: transient room labels are owned by the active editor, not
        // stored in the drawing. Check their identities only on this thread.
        if !item.is_null() && on_editor_thread() && unsafe { automatic_room(item) } {
            (c"roomTags", -1)
        } else {
            (c"", -1)
        }
    });
    if !index.is_null() {
        unsafe { index.write(slot) };
    }
    group.as_ptr().cast_mut()
}

pub(crate) fn type_for_group(group: &CStr) -> &CStr {
    static NAMES: [(&CStr, &CStr); 43] = [
        (c"walls", c"wall"),
        (c"livingAreaLabels", c"living-area"),
        (c"openings", c"opening"),
        (c"roomTags", c"room"),
        (c"objects", c"object"),
        (c"cadShapes", c"cad"),
        (c"cadBlocks", c"cad-block"),
        (c"cadImports", c"cad-import"),
        (c"dimensions", c"dimension"),
        (c"planSchedules", c"plan-schedule"),
        (c"annotations", c"annotation"),
        (c"stairs", c"stair"),
        (c"roofPlanes", c"roofPlane"),
        (c"skylights", c"skylight"),
        (c"dormers", c"dormer"),
        (c"gableLines", c"gableLine"),
        (c"cameras", c"camera"),
        (c"decks", c"deck"),
        (c"countertops", c"countertop"),
        (c"backsplashes", c"backsplash"),
        (c"wires", c"wire"),
        (c"beams", c"beam"),
        (c"mepRuns", c"run"),
        (c"walkPaths", c"walkpath"),
        (c"wallRegions", c"wall-region"),
        (c"framingLines", c"framing-line"),
        (c"framingMembers", c"framing-member"),
        (c"moldingPolylines", c"molding-polyline"),
        (c"cornerTrims", c"corner-trim"),
        (c"propertyLines", c"property-line"),
        (c"terrainWalls", c"terrain-wall"),
        (c"fences", c"fence"),
        (c"points", c"elev-point"),
        (c"lines", c"elev-line"),
        (c"modifiers", c"terrain-mod"),
        (c"breaks", c"terrain-break"),
        (c"sunAngles", c"sunangle"),
        (c"sunShadows", c"sunshadow"),
        (c"slabs", c"slab"),
        (c"piers", c"pier"),
        (c"ceilingPlanes", c"ceilingPlane"),
        (c"siteFeatures", c"siteFeature"),
        (c"moldings", c"molding"),
    ];
    NAMES
        .iter()
        .find(|(name, _)| *name == group)
        .map_or(group, |(_, kind)| kind)
}

pub(crate) fn kind_for_object<'a>(group: &'a CStr, object: PlanRef<'a>) -> &'a CStr {
    if group == c"annotations" {
        let kind = object.text(c"kind");
        match kind.to_bytes() {
            b"north" => return c"north-arrow",
            b"cloud" => return c"revision-cloud",
            b"" => {}
            _ => return kind,
        }
    }
    type_for_group(group)
}

/// # Safety
/// A non-null group must be terminated. The result can borrow that name.
#[no_mangle]
pub unsafe extern "C" fn entity_type(group: *mut i8) -> *mut i8 {
    if group.is_null() {
        return null_mut();
    }
    type_for_group(unsafe { CStr::from_ptr(group) })
        .as_ptr()
        .cast_mut()
}

/// # Safety
/// The returned name may borrow the supplied group or annotation. Supply
/// a terminated group and a null or readable object.
#[no_mangle]
pub unsafe extern "C" fn entity_kind(group: *mut i8, o: *mut Json) -> *mut i8 {
    if group.is_null() {
        return null_mut();
    }
    kind_for_object(unsafe { CStr::from_ptr(group) }, unsafe {
        PlanRef::from_raw(o)
    })
    .as_ptr()
    .cast_mut()
}

/* Layer references are typed. A wall and a fixture imported with the same
identifier can still have separate layers. The identifier may contain ':'. */

/// Split on the first separator. Identifiers of imported objects and
/// automatic rooms can themselves contain colons.
fn layer_parts(key: &CStr) -> Option<(&[u8], &CStr)> {
    let bytes = key.to_bytes_with_nul();
    let split = bytes.iter().position(|&b| b == b':')?;
    Some((
        &bytes[..split],
        CStr::from_bytes_with_nul(&bytes[split + 1..]).ok()?,
    ))
}

fn layer_matches(key: &CStr, group: &CStr, item: PlanRef<'_>, fallback: Option<&CStr>) -> bool {
    let Some((prefix, owner)) = layer_parts(key) else {
        return false;
    };
    if group.is_empty() || owner.is_empty() {
        return false;
    }
    let id = if item.id().is_empty() {
        item.key().unwrap_or(c"")
    } else {
        item.id()
    };
    if id != owner {
        return false;
    }
    if group == c"roomTags" && prefix == b"room-label" {
        return fallback
            .is_none_or(|name| matches!(name.to_bytes(), b"room-labels" | b"room-dims"));
    }
    prefix == kind_for_object(group, item).to_bytes()
        || prefix == group.to_bytes()
        || matches!(
            (group.to_bytes(), prefix),
            (b"mepRuns", b"mepRun") | (b"walkPaths", b"walkPath") | (b"annotations", b"annotation")
        )
}

pub(crate) fn assigned_layer<'a>(
    plan: PlanRef<'a>,
    group: &CStr,
    item: PlanRef<'_>,
    fallback: Option<&CStr>,
) -> Option<&'a CStr> {
    if item.is_null() {
        return None;
    }
    plan.field(c"objectLayers").children().find_map(|entry| {
        let value = entry.as_text();
        (!value.is_empty() && layer_matches(entry.key()?, group, item, fallback)).then_some(value)
    })
}

// Resolve the indices while the drawing and owner are both readable.
// Deletion can release the source of a borrowed label or material key.
fn bound_layers(plan: PlanRef<'_>, item: PlanRef<'_>, group: &CStr) -> Vec<i32> {
    let layers = plan.field(c"objectLayers");
    (0..layers.count())
        .rev()
        .filter(|&i| {
            layers
                .at(i)
                .key()
                .is_some_and(|key| layer_matches(key, group, item, None))
        })
        .collect()
}

fn bound_materials(plan: PlanRef<'_>, item: PlanRef<'_>) -> Vec<i32> {
    let id = item.id().to_bytes();
    if id.is_empty() {
        return Vec::new();
    }
    let materials = plan.field(c"materials");
    (0..materials.count())
        .rev()
        .filter(|&i| {
            materials.at(i).key().is_some_and(|key| {
                let bytes = key.to_bytes();
                slot_of(bytes, id).is_some() || bytes.splitn(2, |&b| b == b'@').nth(1) == Some(id)
            })
        })
        .collect()
}

fn remove_bindings(plan: &mut PlanEdit<'_>, layers: Vec<i32>, materials: Vec<i32>) {
    let mut overrides = plan.field(c"objectLayers");
    for i in layers {
        overrides.remove(i);
    }
    if !overrides.view().is_null() && overrides.view().count() == 0 {
        plan.unset(c"objectLayers");
    }
    let mut finishes = plan.field(c"materials");
    for i in materials {
        finishes.remove(i);
    }
}

pub(crate) fn clear_row_layer(plan: &mut PlanEdit<'_>, collection: &CStr, index: i32) {
    let drawing = plan.view();
    let rows = bound_layers(drawing, drawing.field(collection).at(index), collection);
    remove_bindings(plan, rows, Vec::new());
}

/// Clear the layer and paint overrides for a stored collection row.
/// Native transient labels go through clear_entity_bindings instead.
pub(crate) fn clear_row_bindings(plan: &mut PlanEdit<'_>, collection: &CStr, index: i32) {
    let drawing = plan.view();
    let item = drawing.field(collection).at(index);
    if item.is_null() {
        return;
    }
    let layers = bound_layers(drawing, item, collection);
    let materials = bound_materials(drawing, item);
    remove_bindings(plan, layers, materials);
}

/// # Safety
/// The plan is editable on the current thread. The item is null or
/// readable during the lookup, including any transient editor label.
#[no_mangle]
pub unsafe extern "C" fn clear_layer(p: *mut Json, o: *mut Json) {
    // SAFETY: all reads end before removing any referenced storage.
    let rows = unsafe {
        bound_layers(
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            CStr::from_ptr(entity_group(p, o)),
        )
    };
    remove_bindings(&mut unsafe { PlanEdit::from_raw(p) }, rows, Vec::new());
}

fn layer_key(group: &CStr, item: PlanRef<'_>) -> Option<CString> {
    let kind = kind_for_object(group, item);
    let identifier = match group.to_bytes() {
        b"livingAreaLabels" | b"sunShadows" | b"terrain" => item.key()?,
        _ => item.id(),
    };
    if kind.is_empty() || identifier.is_empty() {
        return None;
    }
    Some(c_text(
        [kind.to_bytes(), b":", identifier.to_bytes()].concat(),
    ))
}

fn write_layer(plan: &mut PlanEdit<'_>, rows: Vec<i32>, key: &CStr, value: Option<&CStr>) {
    remove_bindings(plan, rows, Vec::new());
    if let Some(name) = value.filter(|name| !name.is_empty()) {
        plan.ensure_object(c"objectLayers").set_text(key, name);
    }
}

pub(crate) fn layer_row<'a>(drawing: PlanRef<'a>, group: &CStr, index: i32) -> PlanRef<'a> {
    if index == -1 && matches!(group.to_bytes(), b"foundation" | b"terrain") {
        drawing.field(group)
    } else if terrain_group(group) {
        drawing.field(c"terrain").field(group).at(index)
    } else {
        drawing.field(group).at(index)
    }
}

pub(crate) fn clear_room_layer(drawing: &mut PlanEdit<'_>, temporary: PlanRef<'_>) {
    if layer_key(c"roomTags", temporary).is_some() {
        let rows = bound_layers(drawing.view(), temporary, c"roomTags");
        remove_bindings(drawing, rows, Vec::new());
    }
}

/// Set the override for a checked row without retaining the item while the
/// drawing's layer map grows or releases the previous binding.
pub(crate) fn set_row_layer(
    plan: &mut PlanEdit<'_>,
    group: &CStr,
    index: i32,
    value: Option<&CStr>,
) {
    let drawing = plan.view();
    let item = layer_row(drawing, group, index);
    let Some(key) = layer_key(group, item) else {
        return;
    };
    let rows = bound_layers(drawing, item, group);
    write_layer(plan, rows, &key, value);
}

/// # Safety
/// The plan must be editable. The item and optional terminated layer
/// name must remain readable through the initial lookup.
#[no_mangle]
pub unsafe extern "C" fn set_object_layer(p: *mut Json, o: *mut Json, layer: *mut i8) {
    if o.is_null() {
        return;
    }
    // SAFETY: copy the name before removing its possible source.
    let group = unsafe { CStr::from_ptr(entity_group(p, o)) };
    let item = unsafe { PlanRef::from_raw(o) };
    let Some(key) = layer_key(group, item) else {
        return;
    };
    let value = if layer.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(layer) }.to_owned())
    };
    let rows = bound_layers(unsafe { PlanRef::from_raw(p) }, item, group);
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    write_layer(&mut plan, rows, &key, value.as_deref());
}

/// # Safety
/// The plan and item are readable, and fallback is null or terminated.
/// The result borrows a string in the plan or the original fallback.
#[no_mangle]
pub unsafe extern "C" fn object_layer(p: *mut Json, o: *mut Json, fallback: *mut i8) -> *mut i8 {
    // SAFETY: no tree edits or UI callbacks occur during lookup.
    let drawing = unsafe { PlanRef::from_raw(p) };
    if o.is_null() || drawing.field(c"objectLayers").count() == 0 {
        return fallback;
    }
    let group = unsafe { CStr::from_ptr(entity_group(p, o)) };
    let name = (!fallback.is_null()).then(|| unsafe { CStr::from_ptr(fallback) });
    assigned_layer(drawing, group, unsafe { PlanRef::from_raw(o) }, name)
        .map_or(fallback, |s| s.as_ptr().cast_mut())
}

fn live_layer(plan: PlanRef<'_>, entry: PlanRef<'_>) -> bool {
    let Some((kind, id)) = entry.key().and_then(layer_parts) else {
        return false;
    };
    let layer = entry.as_text();
    if layer.is_empty() || id.is_empty() {
        return false;
    }
    if let Some(suffix) = layer.to_bytes_with_nul().strip_prefix(b"user:") {
        let Ok(name) = CStr::from_bytes_with_nul(suffix) else {
            return false;
        };
        if plan.field(c"userLayers").find_id(name).is_null() {
            return false;
        }
    }
    let collection = match kind {
        b"room" | b"room-label" if id.to_bytes().starts_with(b"auto:") => return true,
        b"room" | b"room-label" => c"roomTags",
        b"wall" => c"walls",
        b"opening" => c"openings",
        b"object" => c"objects",
        b"living-area" => c"levels",
        b"sunshadow" => return !plan.field(c"sunShadows").field(id).is_null(),
        b"sunangle" => c"sunAngles",
        b"terrain" => return !plan.field(c"terrain").is_null(),
        b"foundation" => return plan.field(c"foundation").flag(c"built"),
        _ => return true,
    };
    !plan.field(collection).find_id(id).is_null()
}

fn prune_layers(mut plan: PlanEdit<'_>) {
    let users = plan.view().field(c"userLayers");
    if !users.is_null() && (users.kind() != ARRAY || users.count() == 0) {
        plan.unset(c"userLayers");
    }
    let layers = plan.view().field(c"objectLayers");
    if layers.is_null() {
        return;
    }
    if layers.kind() != OBJECT {
        plan.unset(c"objectLayers");
        return;
    }
    let remove = (0..layers.count())
        .rev()
        .filter(|&i| !live_layer(plan.view(), layers.at(i)))
        .collect();
    remove_bindings(&mut plan, remove, Vec::new());
}

#[no_mangle]
pub unsafe extern "C" fn object_visible(
    p: *mut Json,
    o: *mut Json,
    fallback: *mut i8,
    three: bool,
) -> bool {
    return visible(p, object_layer(p, o, fallback), three);
}

pub(crate) fn set_layer_visibility(drawing: PlanEdit<'_>, key: &CStr, three: bool, visible: bool) {
    if three {
        drawing.into_field(c"layers3d").set_flag(key, visible);
    } else if let Some(index) = drawing
        .view()
        .field(c"layerSets")
        .id_index(drawing.view().text(c"activeLayerSet"))
    {
        drawing
            .into_field(c"layerSets")
            .into_at(index)
            .into_field(c"overrides")
            .set_flag(key, visible);
    }
}

pub(crate) fn view_layers(plan: PlanRef<'_>, three: bool) -> PlanRef<'_> {
    if three {
        plan.field(c"layers3d")
    } else {
        plan.field(c"layerSets")
            .find_id(plan.text(c"activeLayerSet"))
            .field(c"overrides")
    }
}

/// # Safety
/// The plan is readable. It owns the returned layer settings.
#[no_mangle]
pub unsafe extern "C" fn visibility(p: *mut Json, three: bool) -> *mut Json {
    view_layers(unsafe { PlanRef::from_raw(p) }, three)
        .as_ptr()
        .cast_mut()
}

pub(crate) fn layer_visible(plan: PlanRef<'_>, layer: &CStr, three: bool) -> bool {
    if layer.is_empty() {
        return true;
    }
    let overrides = view_layers(plan, three);
    if !overrides.field(layer).is_null() {
        return overrides.flag(layer);
    }
    match layer.to_bytes() {
        b"plumbing" | b"hvac" | b"room-labels-3d" if three => false,
        b"opening-headers" if !three => false,
        b"framing" | b"framing-labels" => false,
        _ => {
            let Some(key) = layer.to_bytes_with_nul().strip_prefix(b"user:") else {
                return true;
            };
            let id = CStr::from_bytes_with_nul(key).expect("terminated suffix of layer name");
            plan.field(c"userLayers")
                .find_id(id)
                .option(if three { c"visible3d" } else { c"visible" }, true)
        }
    }
}

pub(crate) fn item_visible(
    plan: PlanRef<'_>,
    group: &CStr,
    item: PlanRef<'_>,
    fallback: &CStr,
    three: bool,
) -> bool {
    let name = assigned_layer(plan, group, item, Some(fallback)).unwrap_or(fallback);
    layer_visible(plan, name, three)
}

/// # Safety
/// The plan is readable and the optional layer name is terminated.
#[no_mangle]
pub unsafe extern "C" fn visible(p: *mut Json, layer: *mut i8, three: bool) -> bool {
    layer.is_null() || unsafe { layer_visible(PlanRef::from_raw(p), CStr::from_ptr(layer), three) }
}

/// Native history slots point to opaque, shared fields. Preserve the
/// existing contiguous header and payload, including the undo byte charge.
#[repr(C)]
pub struct HistoryField {
    len: usize,
    refs: Cell<i32>,
    data: *mut i8,
    drawing_stamp: u64,
}

/// One owned reference in a document's array of HistoryField pointers.
/// NonNull keeps the handle on the owning thread. Only the count changes
/// after publication, so reading an older step while capturing a new one
/// leaves every live text slice valid.
#[repr(transparent)]
#[derive(Debug, PartialEq, Eq, Hash)]
struct RetainedField(NonNull<HistoryField>);

impl RetainedField {
    fn new(text: &[u8], drawing_stamp: u64) -> Self {
        // A field is a slice of an encoded plan, bounded by PLAN_BYTES.
        let bytes = size_of::<HistoryField>()
            .checked_add(text.len())
            .expect("field size");
        // SAFETY: resize returns aligned CRT storage or aborts. The header
        // and text fit in the new block, separate from the source slice.
        unsafe {
            let field = resize(null_mut(), bytes).cast::<HistoryField>();
            let data = field.add(1).cast::<u8>();
            std::ptr::copy_nonoverlapping(text.as_ptr(), data, text.len());
            field.write(HistoryField {
                len: text.len(),
                refs: Cell::new(1),
                data: data.cast(),
                drawing_stamp,
            });
            Self(NonNull::new_unchecked(field))
        }
    }

    fn header(&self) -> &HistoryField {
        // SAFETY: this handle holds one live reference until Drop.
        unsafe { self.0.as_ref() }
    }

    fn text(&self) -> &[u8] {
        let field = self.header();
        // SAFETY: the payload is initialized with the header, is immutable,
        // and cannot be released while this handle is borrowed.
        unsafe { std::slice::from_raw_parts(field.data.cast(), field.len) }
    }

    fn bytes(&self) -> usize {
        size_of::<HistoryField>() + self.header().len
    }

    fn references(&self) -> i32 {
        self.header().refs.get()
    }
}

impl Clone for RetainedField {
    fn clone(&self) -> Self {
        // The 101 slots and the in-progress capture bound normal sharing.
        // Never let an overflowing count create an untracked reference.
        let count = self
            .references()
            .checked_add(1)
            .expect("history field count");
        self.header().refs.set(count);
        Self(self.0)
    }
}

impl Drop for RetainedField {
    fn drop(&mut self) {
        let count = self.references();
        if count == 1 {
            // SAFETY: this is the last owned handle. Header and payload
            // share the one CRT allocation created in new.
            unsafe { free(self.0.as_ptr().cast()) };
        } else {
            self.header().refs.set(count - 1);
        }
    }
}

const HISTORY_SLOTS: usize = 101;
const MAX_UNDOS: i32 = HISTORY_SLOTS as i32 - 1;
const HISTORY_BYTES: usize = 64 * 1024 * 1024;
const PLAN_BYTES: usize = 32 * 1024 * 1024;

const NO_FIELDS: HistoryFields = HistoryFields {
    fields: null_mut(),
    n: 0,
};
const EMPTY_STEP: Snapshot = Snapshot {
    json: null_mut(),
    revision: 0,
    label: [0; 128],
    time_label: [0; 12],
    data: NO_FIELDS,
};

/// A plan encoded once, along with where each top-level field starts.
struct EncodedPlan {
    text: json::Encoded,
    starts: Vec<usize>,
}

impl EncodedPlan {
    fn new(p: PlanRef<'_>) -> Option<Self> {
        let (text, starts) = p.encode_members()?;
        Some(Self { text, starts })
    }

    /// The `"key":value` text of each field, without its separator.
    fn fields(&self) -> impl Iterator<Item = &[u8]> {
        split_fields(self.text.as_bytes(), &self.starts)
    }
}

/// Each offset is one past the separator that ends the field before it.
fn split_fields<'a>(text: &'a [u8], starts: &'a [usize]) -> impl Iterator<Item = &'a [u8]> {
    starts.windows(2).map(move |w| &text[w[0]..w[1] - 1])
}

/// Size of an object made from fields of these lengths, or `None` over the
/// limit for one plan.
fn object_size(fields: impl Iterator<Item = usize>) -> Option<usize> {
    let mut size = 2usize;
    for (i, len) in fields.enumerate() {
        size = size.checked_add(len)?.checked_add(usize::from(i > 0))?;
        if size > PLAN_BYTES {
            return None;
        }
    }
    Some(size)
}

/// The positions worth checking for an unchanged field. Edits rarely add or
/// remove more than two fields before it.
fn nearby(index: usize, len: usize) -> impl Iterator<Item = usize> {
    [0, 1, -1, 2, -2]
        .into_iter()
        .filter_map(move |offset| index.checked_add_signed(offset))
        .filter(move |&k| k < len)
}

/// A sheet edit changes the document revision, but it leaves the drawing
/// intact. Hash each retained model field once, then combine those stamps
/// to identify the same model across sheet edits, undo, and redo.
fn combine_stamps(stamps: impl Iterator<Item = u64>) -> u64 {
    stamps
        .filter(|&stamp| stamp != 0)
        .fold(14695981039346656037, |hash, stamp| {
            (hash ^ stamp).wrapping_mul(1099511628211)
        })
}

/// Fields that change how the plan is shown. They are saved but not undone.
fn display_field(key: &[u8]) -> bool {
    matches!(
        key,
        b"layerSets"
            | b"activeLayerSet"
            | b"layers3d"
            | b"layerLocks"
            | b"framingOverview"
            | b"rendering"
            | b"renderBackdrops"
            | b"renderViews"
    )
}

/// Fields that only affect sheets and overlays, so they carry no drawing stamp.
fn sheet_field(key: &[u8]) -> bool {
    matches!(
        key,
        b"layout" | b"layoutImages" | b"drawingSheet" | b"renovation" | b"renovationBase"
    )
}

/// The step that `delta` leads to, if the history holds it.
fn travel_target(current: i32, last: i32, delta: i32) -> Option<usize> {
    if !(0..=MAX_UNDOS).contains(&last) || !(0..=last).contains(&current) {
        return None;
    }
    let next = current.checked_add(delta)?;
    (0..=last)
        .contains(&next)
        .then(|| usize::try_from(next).ok())?
}

/// Bytes for disk writes own their storage. A dialog or an undo operation
/// can release the history slot before Windows finishes with the file.
pub(crate) struct CommittedDrawing {
    pub(crate) text: CString,
    pub(crate) position: HistoryPosition,
}

impl Document {
    pub(crate) fn current_step(&self) -> Option<&Snapshot> {
        self.history.get(travel_target(self.current, self.last, 0)?)
    }

    pub(crate) fn unsaved(&self) -> bool {
        self.current_step()
            .is_some_and(|step| step.revision != self.saved)
    }

    /// # Safety
    /// The active document must own the current step's encoded text for
    /// this read. A copied Document does not extend that allocation's life.
    unsafe fn committed_text(&self) -> Option<&CStr> {
        let text = self.current_step()?.json;
        if text.is_null() {
            return None;
        }
        // SAFETY: capture_fields and travel store a terminated encoding.
        let bytes = unsafe { CStr::from_ptr(text) };
        (bytes.count_bytes() <= PLAN_BYTES).then_some(bytes)
    }

    /// # Safety
    /// Read the live history before the next call that can edit the document.
    pub(crate) unsafe fn committed_drawing(&self) -> Option<CommittedDrawing> {
        Some(CommittedDrawing {
            position: HistoryPosition::read(self)?,
            text: unsafe { self.committed_text() }?.to_owned(),
        })
    }

    /// # Safety
    /// The current history allocation must remain readable for this query.
    pub(crate) unsafe fn committed_size(&self) -> usize {
        unsafe { self.committed_text() }.map_or(0, CStr::count_bytes)
    }
}

/// Keep only the identity and positions of the history shown by Windows.
/// Trimming can shift positions without increasing the document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HistoryPosition {
    instance: u32,
    revision: u64,
    pub(crate) selected_revision: u64,
    pub(crate) current: i32,
    pub(crate) last: i32,
    pub(crate) limit: i32,
}

impl HistoryPosition {
    pub(crate) fn read(doc: &Document) -> Option<Self> {
        Some(Self {
            instance: doc.instance,
            revision: doc.revision,
            selected_revision: doc.current_step()?.revision,
            current: doc.current,
            last: doc.last,
            limit: doc.max_undos,
        })
    }

    pub(crate) fn active(self) -> bool {
        on_editor_thread() && Self::read(&app().doc.get()) == Some(self)
    }

    pub(crate) fn delta_to(self, position: i32) -> Option<i32> {
        (0..=self.last).contains(&position).then_some(())?;
        let delta = position.checked_sub(self.current)?;
        (delta != 0).then_some(delta)
    }
}

pub(crate) struct HistoryEntry {
    pub(crate) index: i32,
    pub(crate) label: CString,
}

pub(crate) struct HistoryList {
    pub(crate) position: HistoryPosition,
    pub(crate) entries: Vec<HistoryEntry>,
}

impl HistoryList {
    pub(crate) fn capture() -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        Self::read(&app().doc.get())
    }

    fn read(doc: &Document) -> Option<Self> {
        let position = HistoryPosition::read(doc)?;
        let entries = doc
            .history
            .get(..=position.last as usize)?
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let index = index as i32;
                let mut label = Vec::with_capacity(176);
                if index == position.current {
                    label.extend_from_slice(b"Current: ");
                }
                label.extend_from_slice(format!("{index}. ").as_bytes());
                label.extend_from_slice(fixed_cstr(&step.time_label).to_bytes());
                label.extend_from_slice(b"  ");
                label.extend_from_slice(fixed_cstr(&step.label).to_bytes());
                if step.revision == doc.saved {
                    label.extend_from_slice(b" (saved)")
                }
                HistoryEntry {
                    index,
                    label: c_text(label),
                }
            })
            .collect();
        Some(Self { position, entries })
    }
}

fn step_label(label: &[u8]) -> [i8; 128] {
    fixed_text(if label.is_empty() {
        b"Edit plan"
    } else {
        label
    })
}

fn time_label(hour: i32, minute: i32, second: i32) -> [i8; 12] {
    fixed_text(format!("{hour:02}:{minute:02}:{second:02}").as_bytes())
}

/// The local time of day, or blank when Windows cannot convert it.
fn current_time_label() -> [i8; 12] {
    // SAFETY: `localtime` returns null or a per-thread value, which is read
    // before this thread can call it again.
    unsafe {
        let mut now: i64 = time(null_mut());
        localtime(&raw mut now)
            .as_ref()
            .map_or([0; 12], |t| time_label(t.tm_hour, t.tm_min, t.tm_sec))
    }
}

/// # Safety
/// The list must be empty or a live list published by FieldCapture.
/// The native document must keep ownership throughout the borrow.
unsafe fn field_list(list: &HistoryFields) -> &[RetainedField] {
    if list.n <= 0 || list.fields.is_null() {
        return &[];
    }
    // SAFETY: finish stores exactly this many pointer-sized owned handles.
    unsafe { std::slice::from_raw_parts(list.fields.cast(), list.n as usize) }
}

/// A partial capture owns all its references. Discarding one also rolls
/// back its increments without touching the document's byte accounting.
struct FieldCapture<'a> {
    old: &'a [RetainedField],
    new: Vec<RetainedField>,
}

impl<'a> FieldCapture<'a> {
    fn new(old: &'a [RetainedField]) -> Self {
        Self {
            old,
            new: Vec::with_capacity(old.len() + 1),
        }
    }

    /// Only charge for a field's allocation when no older step holds it.
    fn retain(&mut self, text: &[u8], stamp: impl FnOnce() -> u64) -> usize {
        let shared = nearby(self.new.len(), self.old.len())
            .map(|k| &self.old[k])
            .find(|f| f.text() == text);
        if let Some(f) = shared {
            self.new.push(f.clone());
            return size_of::<RetainedField>();
        }
        let field = RetainedField::new(text, stamp());
        let bytes = field.bytes();
        self.new.push(field);
        size_of::<RetainedField>() + bytes
    }

    fn finish(self) -> HistoryFields {
        if self.new.is_empty() {
            return NO_FIELDS;
        }
        // A plan has at most one slot for each of its top-level members.
        let n = i32::try_from(self.new.len()).expect("history member count");
        HistoryFields {
            fields: Box::into_raw(self.new.into_boxed_slice()).cast(),
            n,
        }
    }
}

unsafe fn drawing_fields(d: *mut Document, display: bool) -> u64 {
    let Some(doc) = d.as_ref() else { return 0 };
    let Some(step) = doc.current_step() else {
        return 0;
    };
    let model = field_list(&step.data);
    let view = if display {
        field_list(&doc.display)
    } else {
        &[]
    };
    combine_stamps(model.iter().chain(view).map(|f| f.header().drawing_stamp))
}

#[no_mangle]
pub unsafe extern "C" fn drawing_revision(d: *mut Document) -> u64 {
    drawing_fields(d, true)
}

/* The inventory deliberately measures every layer. A checkbox change
alone should not regenerate and measure all floors of the building. */

#[no_mangle]
pub unsafe extern "C" fn layer_style_revision(d: *mut Document) -> u64 {
    drawing_fields(d, false)
}

/// # Safety
/// Read the current document while its history still owns its field list.
pub(crate) unsafe fn previous_walls(doc: &Document) -> Option<json::Owned> {
    let step = doc.current_step()?;
    // SAFETY: the only data escaping the borrow is a newly decoded array.
    unsafe { field_list(&step.data) }
        .iter()
        .find_map(|f| {
            f.text()
                .strip_prefix(b"\"walls\":")
                .filter(|value| !value.is_empty())
        })
        .and_then(json::Owned::from_bytes)
}

/// # Safety
/// The document must be null or readable with a live undo history.
/// The caller owns the returned array.
#[no_mangle]
pub unsafe extern "C" fn saved_walls(d: *mut Document) -> *mut Json {
    unsafe { d.as_ref() }
        .and_then(|doc| unsafe { previous_walls(doc) })
        .map_or(null_mut(), json::Owned::into_raw)
}

/// Release one reference to each field and leave the list empty.
///
/// # Safety
/// The list must own its references, and `bytes` must include their storage.
unsafe fn free_fields(bytes: &mut usize, list: &mut HistoryFields) {
    let list = std::mem::replace(list, NO_FIELDS);
    if list.fields.is_null() {
        return;
    }
    let ptr =
        std::ptr::slice_from_raw_parts_mut(list.fields.cast::<RetainedField>(), list.n as usize);
    // SAFETY: finish transferred a boxed slice, and replacing the list
    // above detached its sole owner. Each element releases one reference.
    let fields = unsafe { Box::from_raw(ptr) };
    *bytes -= size_of_val(fields.as_ref());
    for field in Vec::from(fields) {
        if field.references() == 1 {
            *bytes -= field.bytes();
        }
    }
}

/// Release a step and leave its slot empty.
///
/// # Safety
/// As `free_fields`, and the step must own its text.
unsafe fn free_step(bytes: &mut usize, step: &mut Snapshot) {
    let mut step = std::mem::replace(step, EMPTY_STEP);
    free_fields(bytes, &mut step.data);
    free(step.json.cast());
}

/// Split an encoded plan into an undo step and the display fields beside it.
/// The caller owns both results.
///
/// # Safety
/// `plan` must be the encoded form of `doc.plan`.
unsafe fn capture_fields(doc: &mut Document, plan: EncodedPlan) -> (Snapshot, HistoryFields) {
    // SAFETY: the caller supplies the current tree and live lists.
    // No document storage changes while we borrow the previous step.
    let (drawing, previous, display) = unsafe {
        (
            PlanRef::from_raw(doc.plan),
            field_list(&doc.history[doc.current as usize].data),
            field_list(&doc.display),
        )
    };
    let (model, view, charge) = collect_fields(drawing, &plan, previous, display);
    doc.bytes += charge;
    let step = Snapshot {
        data: model.finish(),
        json: plan.text.into_raw(),
        ..EMPTY_STEP
    };
    (step, view.finish())
}

fn collect_fields<'a>(
    drawing: PlanRef<'_>,
    plan: &EncodedPlan,
    previous: &'a [RetainedField],
    display: &'a [RetainedField],
) -> (FieldCapture<'a>, FieldCapture<'a>, usize) {
    let mut model = FieldCapture::new(previous);
    let mut view = FieldCapture::new(display);
    let mut charge = 0;
    for (field, text) in drawing.children().zip(plan.fields()) {
        let key = field.key().unwrap_or(c"").to_bytes();
        let list = if display_field(key) {
            &mut view
        } else {
            &mut model
        };
        charge += list.retain(text, || if sheet_field(key) { 0 } else { field.stamp(0) });
    }
    (model, view, charge)
}

/// Join retained fields into one plan, unless it would exceed the size limit.
fn assemble_fields(model: &[RetainedField], display: &[RetainedField]) -> Option<json::Encoded> {
    let fields = || model.iter().chain(display).map(RetainedField::text);
    let len = object_size(fields().map(<[u8]>::len))?;
    json::Encoded::join_fields(len, fields())
}

#[no_mangle]
pub unsafe extern "C" fn release_doc(d: *mut Document) {
    if d.is_null() {
        return;
    }
    terrain_forget(d);
    drop((*d).schedule_cache);
    drop((*d).plan);
    let doc = &mut *d;
    // Every unused slot is empty. Release owned slots even if native
    // navigation left the cursor or the last index out of range.
    for step in &mut doc.history {
        if !step.json.is_null() || !step.data.fields.is_null() {
            free_step(&mut doc.bytes, step);
        }
    }
    free_fields(&mut doc.bytes, &mut doc.display);
    // Zero is the empty document. Clear it in place: it is too big to move.
    std::ptr::write_bytes(d, 0, 1);
}

fn room_stamp(plan: PlanRef<'_>) -> u64 {
    let tags = plan.field(c"roomTags");
    if tags.count() == 0 {
        return 0;
    }
    tags.children()
        .fold(plan.field(c"walls").stamp(0), |stamp, tag| {
            [c"id", c"levelId", c"at"]
                .iter()
                .fold(stamp, |stamp, key| tag.field(key).stamp(stamp))
        })
}

unsafe fn center_room_tags(p: *mut Json) {
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(tags) == 0 {
        return;
    }
    for i in 0..count(levels) {
        let level: *mut i8 = id(at(levels, i));
        if !(0..count(tags)).any(|k| is(at(tags, k), c"levelId".as_ptr().cast_mut(), level)) {
            continue;
        }
        let mut rooms: Faces = detect(p, level);
        for j in 0..rooms.n {
            let Room { label, tag, .. } = *rooms.room.add(j as usize);
            if tag.is_null() {
                continue;
            }
            let pos: V = v(
                (label.x * 100.0).round() / 100.0,
                (label.y * 100.0).round() / 100.0,
            );
            if dist(pt(tag, c"at".as_ptr().cast_mut()), pos) > 1e-05f64
                && room_at(&raw mut rooms, pos) == j
            {
                setpt(tag, c"at".as_ptr().cast_mut(), pos);
            }
        }
        free_faces(&raw mut rooms);
    }
}

/// Settings that shape the roof, other than the automatic roof switch.
fn roof_setting(key: &[u8]) -> bool {
    key.starts_with(b"roof")
        || matches!(
            key,
            b"eaveOverhang" | b"gableOverhang" | b"rafterDepth" | b"fasciaHeight"
        )
}

fn roof_stamp(p: PlanRef<'_>) -> u64 {
    // An automatic roof also depends on the rooms and walls below it.
    const SETS: [&CStr; 8] = [
        c"roofPlanes",
        c"dormers",
        c"skylights",
        c"levels",
        c"gableLines",
        c"walls",
        c"roomTags",
        c"roomTypeEdits",
    ];
    let settings = p.settings();
    let sets = &SETS[..if settings.flag(c"autoRoof") {
        SETS.len()
    } else {
        3
    }];
    let stamp = sets
        .iter()
        .fold(settings.field(c"autoRoof").stamp(0), |stamp, set| {
            p.field(set).stamp(stamp)
        });
    settings
        .children()
        .filter(|field| field.key().is_some_and(|key| roof_setting(key.to_bytes())))
        .fold(stamp, |stamp, field| field.stamp(stamp))
}

/// Give the document a plan, which it then owns, and refresh what depends on it.
///
/// # Safety
/// The caller must already have dropped or handed over the previous plan. The
/// terrain code reads the document through `d`, so hold no reference to it.
unsafe fn install_plan(d: *mut Document, drawing: json::Owned) {
    let p = drawing.into_raw();
    // SAFETY: the old root has been released and the document is exclusively
    // writable. Terrain sees the new owner before reading the drawing.
    unsafe {
        (*d).plan = p;
        terrain_reset(d);
        let plan = PlanRef::from_raw(p);
        (*d).room_stamp = room_stamp(plan);
        (*d).roof_stamp = roof_stamp(plan);
        (*d).shadow_stamp = shadow_stamp(plan);
    }
}

#[no_mangle]
pub unsafe extern "C" fn load_doc(d: *mut Document, p: *mut Json) -> bool {
    // SAFETY: the native call consumes a detached drawing on either outcome.
    let Some(drawing) = (unsafe { json::Owned::take_root(p) }) else {
        return false;
    };
    unsafe { load_drawing(d, drawing) }
}

/// # Safety
/// The editor services used by migration must be live. The destination
/// must be null or a uniquely writable, initialized document.
pub(crate) unsafe fn load_drawing(d: *mut Document, mut drawing: json::Owned) -> bool {
    static NEXT_INSTANCE: AtomicU32 = AtomicU32::new(1);
    if d.is_null() || !migrate(drawing.as_mut_ptr()) {
        return false;
    }
    center_room_tags(drawing.as_mut_ptr());
    let Some(plan) = EncodedPlan::new(drawing.view()) else {
        return false;
    };
    release_doc(d);
    (*d).instance = NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed);
    install_plan(d, drawing);
    let doc = &mut *d;
    let (mut initial, display) = capture_fields(doc, plan);
    initial.label = fixed_text(b"Initial plan");
    doc.display = display;
    doc.history[0] = initial;
    doc.max_undos = 50;
    true
}

/// A scratch document used to migrate and preview a detached drawing.
/// Keep a stable address for terrain caches and own its complete undo history.
pub(crate) struct PreviewDocument(Box<Document>);

impl PreviewDocument {
    /// # Safety
    /// The editor thread must have a live catalog and preferences for
    /// migration. The input is detached, with no other owners or readers.
    pub(crate) unsafe fn load(drawing: json::Owned) -> Option<Self> {
        let mut storage = Box::<Document>::new_uninit();
        // SAFETY: the empty document is the all-zero ABI record. Initialize
        // it in place to keep the history array off the window callback stack.
        let mut doc = unsafe {
            storage.as_mut_ptr().write_bytes(0, 1);
            Self(storage.assume_init())
        };
        // SAFETY: migration is available and the destination is private.
        unsafe { load_drawing(doc.0.as_mut(), drawing) }.then_some(doc)
    }

    pub(crate) fn drawing(&self) -> PlanRef<'_> {
        // SAFETY: no mutable access is exposed, and this owner outlives the view.
        unsafe { PlanRef::from_raw(self.0.plan) }
    }
}

impl Drop for PreviewDocument {
    fn drop(&mut self) {
        // SAFETY: both an empty and an initialized document can be released.
        unsafe { release_doc(self.0.as_mut()) };
    }
}

#[no_mangle]
pub unsafe extern "C" fn travel(d: *mut Document, delta: i32) -> bool {
    // SAFETY: the editor lends exclusive access to its document for travel.
    let Some(doc) = (unsafe { d.as_mut() }) else {
        return false;
    };
    let Some(next) = travel_target(doc.current, doc.last, delta) else {
        return false;
    };
    // Parse before changing anything, so a failure leaves the document intact.
    let drawing = if delta == 0 {
        let text = doc.history[next].json;
        if text.is_null() {
            return false;
        }
        // SAFETY: only the current step owns a complete terminated text.
        let saved = unsafe { CStr::from_ptr(text) };
        let Some(drawing) = json::Owned::from_bytes(saved.to_bytes()) else {
            return false;
        };
        drawing
    } else {
        // SAFETY: both lists belong to this document until parsing finishes.
        let Some(plan) = (unsafe {
            assemble_fields(
                field_list(&doc.history[next].data),
                field_list(&doc.display),
            )
        }) else {
            return false;
        };
        let Some(drawing) = json::Owned::from_bytes(plan.as_bytes()) else {
            return false;
        };
        // Only the current step keeps its whole text.
        let before = &mut doc.history[doc.current as usize].json;
        // SAFETY: take the previous step's sole CRT allocation.
        unsafe { free(std::mem::replace(before, null_mut()).cast()) };
        doc.history[next].json = plan.into_raw();
        drawing
    };
    // SAFETY: detach both owned trees first. No borrowed fields or
    // references to the document survive the change of root.
    unsafe {
        drop(std::mem::replace(&mut doc.schedule_cache, null_mut()));
        drop(std::mem::replace(&mut doc.plan, null_mut()));
        install_plan(d, drawing);
        (*d).current = next as i32;
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn dirty(d: *mut Document) -> bool {
    // SAFETY: a non-null document is readable for this query.
    let Some(doc) = (unsafe { d.as_ref() }) else {
        return false;
    };
    doc.unsaved()
}

#[no_mangle]
pub unsafe extern "C" fn mark_saved(d: *mut Document) {
    // SAFETY: a non-null document is writable for this call.
    let Some(doc) = (unsafe { d.as_mut() }) else {
        return;
    };
    if let Some(step) = doc.current_step() {
        doc.saved = step.revision;
    }
}

unsafe fn discard_oldest(doc: &mut Document) {
    free_step(&mut doc.bytes, &mut doc.history[0]);
    // The slot just emptied moves to the end.
    doc.history[..=doc.last as usize].rotate_left(1);
    doc.last -= 1;
    doc.current -= 1;
}

unsafe fn discard_newest(doc: &mut Document) {
    free_step(&mut doc.bytes, &mut doc.history[doc.last as usize]);
    doc.last -= 1;
}

/// Drop old steps, then redo steps, until the history fits both limits. The
/// current step always stays.
unsafe fn trim_history(doc: &mut Document) {
    while doc.last > 0 && (doc.last > doc.max_undos || doc.bytes > HISTORY_BYTES) {
        if doc.current > 0 {
            discard_oldest(doc);
        } else {
            discard_newest(doc);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn history_limit(d: *mut Document, steps: i32) {
    let Some(doc) = (unsafe { d.as_mut() }) else {
        return;
    };
    if doc.current_step().is_none() {
        return;
    }
    doc.max_undos = steps.clamp(0, MAX_UNDOS);
    trim_history(doc);
}

unsafe fn save_step(d: *mut Document, label: [i8; 128]) -> bool {
    let Some(doc) = d.as_mut() else { return false };
    if doc.current_step().is_none() {
        return false;
    }
    let Some(plan) = EncodedPlan::new(PlanRef::from_raw(doc.plan)) else {
        travel(d, 0);
        return false;
    };
    let (mut step, mut display) = capture_fields(doc, plan);
    let current = doc.current as usize;
    // Unchanged fields are shared, so equal pointers mean equal steps.
    let edit = field_list(&step.data) != field_list(&doc.history[current].data);
    let view = field_list(&display) != field_list(&doc.display);
    if !edit && !view {
        free_step(&mut doc.bytes, &mut step);
        free_fields(&mut doc.bytes, &mut display);
        return true;
    }
    free_fields(&mut doc.bytes, &mut doc.display);
    doc.display = display;
    if view {
        // Every step is saved with the new display settings.
        for saved in &mut doc.history[..=doc.last as usize] {
            doc.revision = doc.revision.wrapping_add(1);
            saved.revision = doc.revision;
        }
    }
    let json = &mut doc.history[current].json;
    free(std::mem::replace(json, null_mut()).cast());
    if edit {
        while doc.last > doc.current {
            discard_newest(doc);
        }
        if doc.current == MAX_UNDOS {
            discard_oldest(doc);
        }
        doc.revision = doc.revision.wrapping_add(1);
        step.revision = doc.revision;
        step.label = label;
        step.time_label = current_time_label();
        doc.current += 1;
        doc.last = doc.current;
        doc.history[doc.current as usize] = step;
    } else {
        free_fields(&mut doc.bytes, &mut step.data);
        doc.history[current].json = step.json;
    }
    trim_history(doc);
    true
}

/// # Safety
/// The document must be editable or null. A non-null label must be
/// readable and terminated on entry, even when it belongs to a history row.
#[no_mangle]
pub unsafe extern "C" fn commit_action(d: *mut Document, label: *mut i8) -> bool {
    let label = step_label(unsafe { c_bytes(label) });
    unsafe { commit_step(d, label, true) }
}

/// # Safety
/// The caller owns an initialized document and its drawing for this edit.
/// The label must belong to independent storage.
pub(crate) unsafe fn commit_labeled(d: *mut Document, label: &CStr) -> bool {
    unsafe { commit_with_roof(d, label, true) }
}

/// Keep an explicitly reviewed roof unchanged for this edit only. The
/// automatic setting and normal rebuilding on future edits are preserved.
pub(crate) unsafe fn commit_with_roof(d: *mut Document, label: &CStr, update: bool) -> bool {
    unsafe { commit_step(d, step_label(label.to_bytes()), update) }
}

/// # Safety
/// The document and its drawing must be exclusively editable or null.
unsafe fn commit_step(d: *mut Document, label: [i8; 128], update: bool) -> bool {
    if d.as_ref().and_then(Document::current_step).is_none() {
        return false;
    }
    (*d).edit_error = null_mut::<u16>();
    drop((*d).schedule_cache);
    (*d).schedule_cache = null_mut::<Json>();
    restack((*d).plan);
    remove_duplicate_walls(PlanEdit::from_raw((*d).plan));
    repair_wall_types(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
        false,
        false,
    );
    construction::clean(PlanEdit::from_raw((*d).plan));
    normalize_openings((*d).plan, false);
    prune_roof_links(PlanEdit::from_raw((*d).plan));
    normalize_decks((*d).plan, false);
    if room_stamp(PlanRef::from_raw((*d).plan)) != (*d).room_stamp {
        center_room_tags((*d).plan);
        (*d).room_stamp = room_stamp(PlanRef::from_raw((*d).plan));
    }
    normalize_room_tags((*d).plan);
    repair_cabinets(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
    );
    normalize_fixtures((*d).plan, false);
    repair_plants(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
    );
    normalize_cad((*d).plan);
    normalize_imports((*d).plan, false);
    repair_trim(PlanRef::empty(), PlanEdit::from_raw((*d).plan), false);
    repair_electrical(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
        false,
    );
    normalize_mep((*d).plan, false);
    if !sync_foundation((*d).plan, false) {
        (*d).edit_error = wide_ptr!("The foundation could not be rebuilt. Check the first-floor walls. The previous plan was restored.");
    } else if update
        && roof_stamp(PlanRef::from_raw((*d).plan)) != (*d).roof_stamp
        && !roof_update((*d).plan)
    {
        (*d).edit_error = wide_ptr!("The roof could not be rebuilt. Check the roof outlines and openings. The previous plan was restored.");
    }
    if !(*d).edit_error.is_null() {
        travel(d, 0);
        return false;
    }
    (*d).roof_stamp = roof_stamp(PlanRef::from_raw((*d).plan));
    repair_structure(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
        false,
    );
    normalize_flights(&mut PlanEdit::from_raw((*d).plan), false);
    normalize_frames((*d).plan, false);
    normalize_schedules(&mut PlanEdit::from_raw((*d).plan));
    normalize_layout((*d).plan, false);
    let catalog = if editor_available() || rendering_copy() {
        scene_library().data
    } else {
        null_mut()
    };
    repair_dimensions(
        PlanRef::from_raw(catalog),
        &mut PlanEdit::from_raw((*d).plan),
        false,
    );
    repair_cameras(PlanEdit::from_raw((*d).plan), false);
    repair_solar(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
        false,
    );
    repair_render_settings(
        PlanRef::from_raw(catalog),
        PlanEdit::from_raw((*d).plan),
        false,
    );
    site_normalize((*d).plan, false);
    terrain_commit(d);
    normalize_living_labels(&mut PlanEdit::from_raw((*d).plan));
    settle_regions(PlanEdit::from_raw((*d).plan));
    if !adopt_catalog(
        PlanEdit::from_raw((*d).plan),
        PlanRef::from_raw(app().catalog.get()),
    ) {
        (*d).edit_error = wide_ptr!(
            "The plan could not include the selected materials. The previous plan was restored."
        );
        travel(d, 0);
        return false;
    }
    prune_layers(PlanEdit::from_raw((*d).plan));
    update_shadows(d);
    if save_step(d, label) {
        return true;
    }
    (*d).edit_error =
        wide_ptr!("The edit exceeds the plan size limit. The previous plan was restored.");
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn commit(d: *mut Document) -> bool {
    unsafe { commit_labeled(d, c"Edit plan") }
}

unsafe fn remove_from(a: *mut Json, obj: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if at(a, i) == obj {
                remove_at(a, i);
                return;
            }
            i += 1;
        }
    }
}

/// The slot of a finish key such as `wall-id:left@room-id`, or None when the
/// key belongs to another object or to a numbered part of this one.
fn slot_of<'a>(key: &'a [u8], owner: &[u8]) -> Option<&'a [u8]> {
    if owner.is_empty() {
        return None;
    }
    let slot = key.strip_prefix(owner)?.strip_prefix(b":")?;
    // A room identifier after '@' may contain ':'.
    let name = slot.split(|&b| b == b'@').next()?;
    (!name.contains(&b':')).then_some(slot)
}

pub(crate) fn painted_wall(drawing: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    drawing.field(c"materials").children().any(|binding| {
        binding
            .key()
            .and_then(|key| slot_of(key.to_bytes(), wall.id().to_bytes()))
            .is_some()
    }) || drawing
        .field(c"wallRegions")
        .children()
        .any(|region| region.is(c"wallId", wall.id()))
}

/// # Safety
/// Both nodes are null or readable for this lookup.
#[no_mangle]
pub unsafe extern "C" fn has_paint(p: *mut Json, w: *mut Json) -> bool {
    unsafe { painted_wall(PlanRef::from_raw(p), PlanRef::from_raw(w)) }
}

/// Copy only this object's slots, including room-specific overrides.
/// Keys and values may be stored in the same map that receives the copy.
pub(crate) fn copy_paint(mut materials: PlanEdit<'_>, from: &CStr, to: &CStr) {
    for i in (0..materials.view().count()).rev() {
        let entry = materials.view().at(i);
        let Some(slot) = entry
            .key()
            .and_then(|key| slot_of(key.to_bytes(), from.to_bytes()))
        else {
            continue;
        };
        if let Some(key) = binding_key(&[to.to_bytes(), b":", slot]) {
            let value = entry.as_text().to_owned();
            materials.set_text(&key, &value);
        }
    }
}

/// # Safety
/// The drawing is editable and both source and target are readable
/// through the initial lookup. Either can belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn copy_finishes(p: *mut Json, o: *mut Json, to: *mut Json) {
    let old = unsafe { PlanRef::from_raw(o) }.id().to_owned();
    let new = unsafe { PlanRef::from_raw(to) }.id().to_owned();
    copy_paint(
        unsafe { PlanEdit::from_raw(p) }.field(c"materials"),
        &old,
        &new,
    );
}

// Only reconcile the reviewed groups. Keep the identities of surviving
// rows, including those held by other views, and use normal deletion cleanup.
pub(crate) fn apply_reviewed_rows(
    lib: PlanRef<'_>,
    drawing: &mut PlanEdit<'_>,
    group: &CStr,
    mut rows: json::Owned,
) {
    for i in (0..drawing.view().field(group).count()).rev() {
        let old = drawing.view().field(group).at(i);
        if rows.view().find_id(old.id()).is_null() {
            erase_row(lib, drawing, group, i);
        }
    }
    let mut target = drawing.ensure_array(group);
    for row in rows.edit().take_rows() {
        if let Some(index) = target.view().id_index(row.view().id()) {
            if !target.view().at(index).same_value(row.view()) {
                target.at(index).replace_contents(row);
            }
        } else {
            target.append_owned(row);
        }
    }
}

/// Copy the row into a new entity. Keep the original order of its
/// properties, but assign a new identity and a separate layer binding.
pub(crate) fn copy_entity(plan: &mut PlanEdit<'_>, group: &CStr, index: i32) -> Option<i32> {
    let rows = plan.view().field(group);
    let source = rows.at(index);
    if source.kind() != OBJECT {
        return None;
    }
    let layer = assigned_layer(plan.view(), group, source, None).map(CStr::to_owned);
    let next = rows.count();
    let mut fields = source.duplicate()?;
    fields.edit().unset(c"id");
    let mut dest = plan.append_entity(group, None);
    if dest.view().is_null() {
        return None;
    }
    dest.merge(fields);
    if let Some(layer) = layer {
        set_row_layer(plan, group, next, Some(&layer));
    }
    Some(next)
}

fn split_regions(plan: &mut PlanEdit<'_>, left: &CStr, right: &CStr, cut: f64, length: f64) {
    // Descending order keeps the starting range fixed as new regions appear.
    for i in (0..plan.view().field(c"wallRegions").count()).rev() {
        let row = plan.view().field(c"wallRegions").at(i);
        if !row.is(c"wallId", left) {
            continue;
        }
        let from = if row.flag(c"full") && !row.has(c"from") {
            0.
        } else {
            row.num(c"s0")
        };
        let to = if row.flag(c"full") && !row.has(c"to") {
            length
        } else {
            row.num(c"s1")
        };
        if to <= cut {
            continue;
        }
        let next = if from < cut {
            let old = row.id().to_owned();
            let Some(j) = copy_entity(plan, c"wallRegions", i) else {
                continue;
            };
            let mut regions = plan.field(c"wallRegions");
            let mut first = regions.at(i);
            first.set_number(c"s1", cut);
            first.unset(c"to");
            let mut second = regions.at(j);
            second.unset(c"from");
            let new = second.view().id().to_owned();
            copy_paint(plan.field(c"materials"), &old, &new);
            j
        } else {
            i
        };
        let mut regions = plan.field(c"wallRegions");
        let mut row = regions.at(next);
        row.set_number(c"s0", fmax(0., from - cut));
        row.set_number(c"s1", to - cut);
        row.set_text(c"wallId", right);
    }
}

fn room_on_side(
    faces: &DetectedFaces,
    tags: PlanRef,
    wall: PlanRef,
    left: bool,
    room: &[u8],
) -> bool {
    faces
        .edges()
        .iter()
        .filter(|edge| edge.wall == wall.as_ptr().cast_mut())
        .any(|edge| {
            let n = if left { edge.left } else { edge.right };
            adjacent_tag(faces, tags, n).is_some_and(|tag| tag.to_bytes() == room)
        })
}

/// A room override becomes the ordinary side finish if just one room
/// remains. Keep per-room overrides when several rooms still share it.
fn split_side_finishes(plan: &mut PlanEdit<'_>, faces: &DetectedFaces, index: i32) {
    let drawing = plan.view();
    let wall = drawing.field(c"walls").at(index);
    let owner = wall.id().to_owned();
    let identity = wall.as_ptr().cast_mut();
    for i in (0..drawing.field(c"materials").count()).rev() {
        let drawing = plan.view();
        let entry = drawing.field(c"materials").at(i);
        let Some(slot) = entry
            .key()
            .and_then(|k| slot_of(k.to_bytes(), owner.to_bytes()))
        else {
            continue;
        };
        let (left, room) = if let Some(name) = slot.strip_prefix(b"left@") {
            (true, name)
        } else if let Some(name) = slot.strip_prefix(b"right@") {
            (false, name)
        } else {
            continue;
        };
        let present = room_on_side(
            faces,
            drawing.field(c"roomTags"),
            drawing.field(c"walls").at(index),
            left,
            room,
        );
        if present && several_rooms(faces.edges(), identity, left) {
            continue;
        }
        let value = entry.as_text().to_owned();
        let mut materials = plan.field(c"materials");
        if present {
            let side: &[u8] = if left { b"left" } else { b"right" };
            let mut key = [owner.to_bytes(), b":", side].concat();
            key.truncate(KEY_BYTES - 1);
            materials.set_text(&c_text(key), &value);
        }
        materials.remove(i);
    }
}

fn split_finishes(plan: &mut PlanEdit<'_>, first: i32, second: i32, cut: f64, length: f64) {
    let drawing = plan.view();
    let left = drawing.field(c"walls").at(first);
    if !painted_wall(drawing, left) {
        return;
    }
    let level = left.text(c"levelId").to_owned();
    let a = left.id().to_owned();
    let b = drawing.field(c"walls").at(second).id().to_owned();
    copy_paint(plan.field(c"materials"), &a, &b);
    split_regions(plan, &a, &b, cut, length);
    let faces = DetectedFaces::new(plan.view(), &level);
    if !faces.limited() {
        for index in [first, second] {
            split_side_finishes(plan, &faces, index);
        }
    }
}

/// The finish slot on the other side of a wall, keeping any room suffix.
fn opposite_slot(slot: &[u8]) -> Option<[&[u8]; 2]> {
    let side: &[u8] = if slot.starts_with(b"left") {
        b"right"
    } else if slot.starts_with(b"right") {
        b"left"
    } else if slot == b"lower-left" {
        b"lower-right"
    } else if slot == b"lower-right" {
        b"lower-left"
    } else {
        return None;
    };
    let suffix = slot
        .iter()
        .position(|&b| b == b'@')
        .map_or(&b""[..], |i| &slot[i..]);
    Some([side, suffix])
}

/// Stage both directions before writing, so a left finish never overwrites
/// the right finish that is about to move into its place.
fn turn_finish_keys(mut materials: PlanEdit, owner: &CStr) {
    let mut writes = json::Owned::empty_object();
    for i in (0..materials.view().count()).rev() {
        let entry = materials.view().at(i);
        let Some([side, suffix]) = entry
            .key()
            .and_then(|k| slot_of(k.to_bytes(), owner.to_bytes()))
            .and_then(opposite_slot)
        else {
            continue;
        };
        let Some(key) = binding_key(&[owner.to_bytes(), b":", side, suffix]) else {
            continue;
        };
        writes.edit().set_text(&key, entry.as_text());
        materials.remove(i);
    }
    materials.merge(writes);
}

pub(crate) fn reflect_wall_finishes(mut plan: PlanEdit, owner: &CStr) {
    turn_finish_keys(plan.field(c"materials"), owner);
    let mut regions = plan.field(c"wallRegions");
    for i in 0..regions.view().count() {
        let mut region = regions.at(i);
        if region.view().is(c"wallId", owner) {
            let side = if region.view().is(c"side", c"left") {
                c"right"
            } else {
                c"left"
            };
            region.set_text(c"side", side);
        }
    }
}

/// # Safety
/// The plan is editable and the source is readable through the identity
/// lookup. A reflected draft can have the same ID as a live wall.
#[no_mangle]
pub unsafe extern "C" fn reflect_finishes(p: *mut Json, w: *mut Json) {
    if w.is_null() {
        return;
    }
    let owner = unsafe { PlanRef::from_raw(w) }.id().to_owned();
    reflect_wall_finishes(unsafe { PlanEdit::from_raw(p) }, &owner);
}

/// # Safety
/// The live plan is exclusively editable. The item may be a child of
/// that drawing or a separate readable transient editor object.
#[no_mangle]
pub unsafe extern "C" fn clear_entity_bindings(p: *mut Json, item: *mut Json) {
    // SAFETY: compute both lists before any borrowed keys are released.
    let (drawing, object, group) = unsafe {
        (
            PlanRef::from_raw(p),
            PlanRef::from_raw(item),
            CStr::from_ptr(entity_group(p, item)),
        )
    };
    let layers = bound_layers(drawing, object, group);
    let materials = bound_materials(drawing, object);
    remove_bindings(&mut unsafe { PlanEdit::from_raw(p) }, layers, materials);
}

pub(crate) fn terrain_group(group: &CStr) -> bool {
    matches!(
        group.to_bytes(),
        b"points" | b"lines" | b"modifiers" | b"breaks"
    )
}

fn clear_appearance(plan: &mut PlanEdit<'_>, group: &CStr, index: i32) {
    let drawing = plan.view();
    let row = if index < 0 {
        drawing.field(group)
    } else if terrain_group(group) {
        drawing.field(c"terrain").field(group).at(index)
    } else {
        drawing.field(group).at(index)
    };
    if row.is_null() {
        return;
    }
    let layers = bound_layers(drawing, row, group);
    let materials = bound_materials(drawing, row);
    remove_bindings(plan, layers, materials);
}

/// A cabinet may own inserted fixtures. Compute the complete set first
/// so that a child earlier in the array cannot invalidate its parent's
/// index. Visiting each slot at most once also bounds malformed cycles.
fn object_family(lib: PlanRef<'_>, items: PlanRef<'_>, index: i32) -> Vec<i32> {
    let root = items.at(index);
    let mut family = vec![index];
    if !root.has(c"catalogId") || cabinet_spec(lib, root).is_null() {
        return family;
    }
    let mut seen = vec![false; items.count() as usize];
    let Some(first) = seen.get_mut(index as usize) else {
        return Vec::new();
    };
    *first = true;
    let mut next = 0;
    while let Some(&i) = family.get(next) {
        next += 1;
        let parent = items.at(i);
        if cabinet_spec(lib, parent).is_null() {
            continue;
        }
        for (j, child) in items.children().enumerate() {
            if !seen[j] && carries_fixture(lib, parent, child) {
                seen[j] = true;
                family.push(j as i32);
            }
        }
    }
    family.sort_unstable();
    family
}

fn erase_object(lib: PlanRef<'_>, plan: &mut PlanEdit<'_>, index: i32) {
    let drawing = plan.view();
    let items = drawing.field(c"objects");
    let family = object_family(lib, items, index);
    let ids: std::collections::HashSet<_> = family
        .iter()
        .map(|&i| items.at(i))
        .filter(|item| item.has(c"catalogId"))
        .map(PlanRef::id)
        .collect();
    let wires = drawing.field(c"wires");
    let removed: Vec<_> = (0..wires.count())
        .rev()
        .filter(|&i| {
            let wire = wires.at(i);
            ids.contains(wire.text(c"from")) || ids.contains(wire.text(c"to"))
        })
        .collect();
    for i in removed {
        clear_row_layer(plan, c"wires", i);
        plan.field(c"wires").remove(i);
    }
    for &i in family.iter().rev() {
        clear_row_bindings(plan, c"objects", i);
        plan.field(c"objects").remove(i);
    }
}

/// Erase a checked entity without retaining borrowed labels or material
/// keys across a removal. Level, texture and layer set deletion are separate
/// operations with their own checks.
pub(crate) fn erase_row(
    lib: PlanRef<'_>,
    plan: &mut PlanEdit<'_>,
    group: &CStr,
    index: i32,
) -> bool {
    if group == c"objects" {
        if plan.view().field(group).at(index).is_null() {
            return false;
        }
        erase_object(lib, plan, index);
        return true;
    }
    if terrain_group(group) {
        if plan
            .view()
            .field(c"terrain")
            .field(group)
            .at(index)
            .is_null()
        {
            return false;
        }
        clear_appearance(plan, group, index);
        plan.field(c"terrain").field(group).remove(index);
        return true;
    }
    if !COLLECTIONS[1..COLLECTIONS.len() - 2].contains(&group) {
        clear_appearance(plan, group, index);
        return false;
    }
    let items = plan.view().field(group);
    let target = items.at(index);
    if target.is_null() {
        return false;
    }
    if group == c"gableLines" {
        remove_entry_slopes(lib, plan, index);
    } else if group == c"walls" && items.find_id(target.id()).same_node(target) {
        let wall = target.id().to_owned();
        for children in [c"wallRegions", c"openings"] {
            for i in (0..plan.view().field(children).count()).rev() {
                if plan.view().field(children).at(i).is(c"wallId", &wall) {
                    clear_row_bindings(plan, children, i);
                    plan.field(children).remove(i);
                }
            }
        }
    }
    clear_row_bindings(plan, group, index);
    plan.field(group).remove(index);
    true
}

/// # Safety
/// The caller owns the editable drawing and keeps the scene library
/// readable. The candidate is used for identity only. Rows already removed
/// with their parent require no further access.
#[no_mangle]
pub unsafe extern "C" fn erase(p: *mut Json, item: *mut Json) {
    if p.is_null() || item.is_null() {
        return;
    }
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    if let Some((group, index)) = stored_location(plan.view(), item) {
        let lib = if group == c"objects" {
            // SAFETY: the catalog is separate from the editable document.
            unsafe { PlanRef::from_raw(scene_library().data) }
        } else {
            PlanRef::empty()
        };
        erase_row(lib, &mut plan, group, index);
    } else if on_editor_thread() && !rendering_copy() {
        // Transient room labels have their own editor-owned collection.
        // Only read a candidate after matching it to a live child.
        let labels = unsafe { PlanRef::from_raw(app().room_refs.get()) };
        let label = labels.field(c"roomTags").resolve_child(item);
        if !label.is_null() {
            let layers = bound_layers(plan.view(), label, c"roomTags");
            let materials = bound_materials(plan.view(), label);
            remove_bindings(&mut plan, layers, materials);
        }
    }
}

/// Split only a current row in the drawing. Adding the second wall may
/// grow the array. Reopen each half by slot whenever it needs editing.
pub(crate) fn cut_wall(plan: &mut PlanEdit<'_>, index: i32, pos: V) -> bool {
    let drawing = plan.view();
    let wall = drawing.field(c"walls").at(index);
    if wall.kind() != OBJECT {
        return false;
    }
    let a = wall.point(c"a");
    let b = wall.point(c"b");
    let pos = closest(pos, a, b);
    let cut = dist(a, pos);
    let tail = dist(b, pos);
    if cut < 1. || tail < 1. || !cut.is_finite() || !tail.is_finite() {
        return false;
    }
    if drawing.field(c"openings").children().any(|o| {
        o.is(c"wallId", wall.id()) && (o.num(c"offset") - cut).abs() < o.num(c"width") / 2. + 1.
    }) {
        return false;
    }
    let old = wall.id().to_owned();
    let top = wall.has(c"heightB").then(|| wall_height_at(wall, cut));
    let Some(next) = copy_entity(plan, c"walls", index) else {
        return false;
    };
    let mut walls = plan.field(c"walls");
    let mut right = walls.at(next);
    right.unset(c"ifcGuid");
    let new = right.view().id().to_owned();
    if let Some(top) = top {
        walls.at(index).set_number(c"heightB", top);
        walls.at(next).set_number(c"height", top);
    }
    walls.at(index).set_point(c"b", pos);
    walls.at(next).set_point(c"a", pos);
    split_finishes(plan, index, next, cut, dist(a, b));
    split_wall_anchors(plan, index, next, cut);
    transfer_wall_frame(plan, index, next, true);
    let mut trim = plan.field(c"cornerTrims");
    for i in 0..trim.view().count() {
        let mut row = trim.at(i);
        if row.view().is(c"wallId", &old) && row.view().is(c"end", c"b") {
            row.set_text(c"wallId", &new);
        }
    }
    let mut openings = plan.field(c"openings");
    for i in 0..openings.view().count() {
        let mut row = openings.at(i);
        let offset = row.view().num(c"offset");
        if row.view().is(c"wallId", &old) && offset > cut {
            row.set_text(c"wallId", &new);
            row.set_number(c"offset", offset - cut);
        }
    }
    true
}

/// # Safety
/// The caller lends the plan exclusively. The candidate is only an
/// identity and is never dereferenced before membership is checked.
#[no_mangle]
pub unsafe extern "C" fn split_wall(p: *mut Json, w: *mut Json, pos: V) -> bool {
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = plan.view().field(c"walls").child_index(w) else {
        return false;
    };
    cut_wall(&mut plan, index, pos)
}

fn switch_flag(row: &mut PlanEdit, key: &CStr) {
    if row.view().flag(key) {
        row.unset(key)
    } else {
        row.set_flag(key, true)
    }
}

/// Reversing a compound opening changes the order of its parts. Older
/// material keys accept a decimal index with a leading sign or spaces.
/// The part and the colon after it must both be present.
fn reversed_part_key(key: &CStr, id: &CStr, count: i32) -> Option<CString> {
    let part = key
        .to_bytes()
        .strip_prefix(id.to_bytes())?
        .strip_prefix(b":c")?;
    let (index, suffix) = part.split_at(part.iter().position(|&c| c == b':')?);
    let index = std::str::from_utf8(index)
        .ok()?
        .trim_start_matches(|ch: char| ch.is_ascii_whitespace() || ch == '\x0b')
        .parse::<i32>()
        .ok()?;
    if !(0..count).contains(&index) {
        return None;
    }
    let next = format!(":c{}", count - 1 - index);
    binding_key(&[id.to_bytes(), next.as_bytes(), suffix])
}

struct ReversedParts {
    id: CString,
    count: i32,
}

impl ReversedParts {
    fn apply(&self, mut materials: PlanEdit) {
        let mut writes = json::Owned::empty_object();
        for i in (0..materials.view().count()).rev() {
            let entry = materials.view().at(i);
            let Some(key) = entry
                .key()
                .and_then(|key| reversed_part_key(key, &self.id, self.count))
            else {
                continue;
            };
            writes.edit().set_text(&key, entry.as_text());
            materials.remove(i);
        }
        materials.merge(writes);
    }
}

fn mirror_opening(mut opening: PlanEdit) -> Option<ReversedParts> {
    if opening.view().kind() != OBJECT {
        return None;
    }
    switch_flag(&mut opening, c"hingeAtB");
    switch_flag(&mut opening, c"swingRight");
    let width = opening.view().num(c"width");
    let mut parts = opening.field(c"mulled").into_field(c"components");
    let count = parts.view().count();
    if count == 0 || parts.view().kind() != ARRAY {
        return None;
    }
    for i in 0..count {
        let mut part = parts.at(i);
        let x = width - part.view().num(c"x") - part.view().num(c"width");
        part.set_number(c"x", x);
        switch_flag(&mut part, c"hingeAtB");
        switch_flag(&mut part, c"swingRight");
    }
    parts.reverse_rows();
    Some(ReversedParts {
        id: opening.view().id().to_owned(),
        count,
    })
}

pub(crate) fn turn_opening_row(plan: &mut PlanEdit<'_>, index: i32) {
    if let Some(parts) = mirror_opening(plan.field(c"openings").into_at(index)) {
        parts.apply(plan.field(c"materials"));
    }
}

/// # Safety
/// The opening and plan are editable in sequence. The opening can be
/// a private draft or a child of the plan. No opening borrow survives
/// into the material update.
#[no_mangle]
pub unsafe extern "C" fn turn_opening(p: *mut Json, o: *mut Json) {
    if let Some(parts) = mirror_opening(unsafe { PlanEdit::from_raw(o) }) {
        parts.apply(unsafe { PlanEdit::from_raw(p) }.into_field(c"materials"));
    }
}

/// The original geometry and identities stay independent of the drawing
/// while a run is extended, reversed or absorbed by another wall.
struct WallChange {
    from: i32,
    to: i32,
    old: CString,
    new: CString,
    a: V,
    b: V,
    origin: V,
    axis: V,
    reversed: bool,
}
impl WallChange {
    fn read(drawing: PlanRef, from: i32, to: i32, origin: V, axis: V) -> Option<Self> {
        let walls = drawing.field(c"walls");
        let first = walls.at(from);
        let last = walls.at(to);
        if first.kind() != OBJECT || last.kind() != OBJECT {
            return None;
        }
        Some(Self {
            from,
            to,
            old: first.id().to_owned(),
            new: last.id().to_owned(),
            a: first.point(c"a"),
            b: first.point(c"b"),
            origin,
            axis,
            reversed: dot(first.direction(), axis) < 0.,
        })
    }

    fn move_references(&self, plan: &mut PlanEdit<'_>) {
        transfer_wall_frame(plan, self.from, self.to, false);
        transfer_wall_anchors(plan, self.from, self.to, self.origin, self.axis);
        let dir = unit(sub(self.b, self.a));
        for i in 0..plan.view().field(c"openings").count() {
            let mut row = plan.field(c"openings").into_at(i);
            if !row.view().is(c"wallId", &self.old) {
                continue;
            }
            let p = add(self.a, mul(dir, row.view().num(c"offset")));
            row.set_number(c"offset", dot(sub(p, self.origin), self.axis));
            if self.reversed {
                turn_opening_row(plan, i);
            }
            if self.from != self.to {
                plan.field(c"openings").at(i).set_text(c"wallId", &self.new);
            }
        }
        let mut trims = plan.field(c"cornerTrims");
        for i in 0..trims.view().count() {
            let mut trim = trims.at(i);
            if !trim.view().is(c"wallId", &self.old) {
                continue;
            }
            if self.reversed {
                for (key, a, b) in [(c"end", c"a", c"b"), (c"side", c"left", c"right")] {
                    if trim.view().has(key) {
                        let next = if trim.view().is(key, a) { b } else { a };
                        trim.set_text(key, next);
                    }
                }
            }
            if self.from != self.to {
                trim.set_text(c"wallId", &self.new);
            }
        }
        if self.from != self.to {
            retarget_roofs(plan.field(c"roofPlanes"), &self.old, &self.new);
        }
    }

    /// On a join a full-height face stops at the old joint. On a slide
    /// only explicit stops stay fixed in space.
    fn shift_regions(&self, mut regions: PlanEdit, new_length: f64, joining: bool) {
        let len = length(sub(self.b, self.a));
        let start = if self.reversed { self.b } else { self.a };
        let base = dot(sub(start, self.origin), self.axis);
        for i in 0..regions.view().count() {
            let mut region = regions.at(i);
            let row = region.view();
            if !row.is(c"wallId", &self.old) {
                continue;
            }
            let full = row.flag(c"full");
            let mut low = if full && !row.has(c"from") {
                0.
            } else {
                row.num(c"s0")
            };
            let mut high = if full && !row.has(c"to") {
                len
            } else {
                row.num(c"s1")
            };
            if self.reversed {
                (low, high) = (len - high, len - low);
                let side = if row.is(c"side", c"right") {
                    c"left"
                } else {
                    c"right"
                };
                // Reinsert stops in the same order as a native wall turn.
                let first = row.field(c"from").duplicate();
                let last = row.field(c"to").duplicate();
                region.set_text(c"side", side);
                region.unset(c"from");
                region.unset(c"to");
                if let Some(first) = first {
                    region.replace(c"to", first);
                }
                if let Some(last) = last {
                    region.replace(c"from", last);
                }
            }
            if joining && full {
                if base > 0.01 {
                    region.ensure_object(c"from");
                }
                if base + len < new_length - 0.01 {
                    region.ensure_object(c"to");
                }
            }
            if !full || region.view().has(c"from") {
                region.set_number(c"s0", low + base);
            }
            if !full || region.view().has(c"to") {
                region.set_number(c"s1", high + base);
            }
            if self.from != self.to {
                region.set_text(c"wallId", &self.new);
            }
        }
    }
}

fn retarget_roofs(mut planes: PlanEdit<'_>, from: &CStr, to: &CStr) {
    for i in 0..planes.view().count() {
        let mut plane = planes.at(i);
        if plane.view().is(c"returnOf", from) {
            plane.set_text(c"returnOf", to);
        }
        let mut clips = plane.field(c"clipWalls");
        let mut seen = false;
        // Keep the last reference in its original relative position.
        for j in (0..clips.view().count()).rev() {
            let id = clips.view().at(j).as_text();
            if id == from || id == to {
                if seen {
                    clips.remove(j);
                } else if id == from {
                    clips.exchange(j, json::Owned::text(to));
                }
                seen = true;
            }
        }
    }
}

pub(crate) fn slide_wall_rows(plan: &mut PlanEdit<'_>, index: i32, start: V, end: V) {
    let axis = unit(sub(end, start));
    let Some(change) = WallChange::read(plan.view(), index, index, start, axis) else {
        return;
    };
    transfer_wall_anchors(plan, index, index, start, axis);
    change.shift_regions(plan.field(c"wallRegions"), dist(start, end), false);
}

/// # Safety
/// The plan is editable. Only the address of the candidate is used
/// to locate a current wall.
#[no_mangle]
pub unsafe extern "C" fn slide_wall_references(p: *mut Json, w: *mut Json, start: V, end: V) {
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    if let Some(index) = plan.view().field(c"walls").child_index(w) {
        slide_wall_rows(&mut plan, index, start, end);
    }
}

fn wall_end_height(w: PlanRef<'_>, end: bool) -> f64 {
    let height = w.num(c"height");
    if end {
        w.number(c"heightB", height)
    } else {
        height
    }
}

pub(crate) fn same_data(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    if a.same_node(b) {
        return true;
    }
    if a.is_null() || b.is_null() || a.kind() != b.kind() || a.count() != b.count() {
        return false;
    }
    match a.kind() {
        STRING => a.as_text() == b.as_text(),
        NUMBER | J_BOOL => a.scalar_number() == b.scalar_number(),
        OBJECT => a.children().all(|field| {
            field
                .key()
                .is_some_and(|key| same_data(field, b.field(key)))
        }),
        _ => a.children().zip(b.children()).all(|(x, y)| same_data(x, y)),
    }
}

fn reverse_wall_row(plan: &mut PlanEdit<'_>, index: i32) {
    let row = plan.view().field(c"walls").at(index);
    let a = row.point(c"a");
    let b = row.point(c"b");
    let Some(change) = WallChange::read(plan.view(), index, index, b, unit(sub(a, b))) else {
        return;
    };
    change.move_references(plan);
    turn_finish_keys(plan.field(c"materials"), &change.old);
    change.shift_regions(plan.field(c"wallRegions"), dist(a, b), false);
    let mut wall = plan.field(c"walls").into_at(index);
    if wall.view().has(c"heightB") {
        let h = wall.view().num(c"height");
        wall.set_number(c"height", wall.view().num(c"heightB"));
        wall.set_number(c"heightB", h);
    }
    if wall.view().has(c"typeId") {
        switch_flag(&mut wall, c"reverseLayers");
    }
    if wall.view().has(c"extSide") {
        let side = if wall.view().is(c"extSide", c"left") {
            c"right"
        } else {
            c"left"
        };
        wall.set_text(c"extSide", side);
    }
    match wall.view().text(c"lock").to_bytes() {
        b"end" => wall.unset(c"lock"),
        b"center" => {}
        _ => wall.set_text(c"lock", c"end"),
    }
    wall.set_point(c"a", b);
    wall.set_point(c"b", a);
}

/// # Safety
/// The plan is editable. The wall address is only a candidate identity.
#[no_mangle]
pub unsafe extern "C" fn reverse_wall(p: *mut Json, w: *mut Json) {
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    if let Some(index) = plan.view().field(c"walls").child_index(w) {
        reverse_wall_row(&mut plan, index);
    }
}

/* Coincident walls in imported plans and copies pasted in place must share
one host. The midpoint index works for either endpoint order. */

/// Wall numbers grouped by the rounded sum of their endpoints.
struct WallGrid {
    heads: Vec<Option<usize>>,
    next: Vec<Option<usize>>,
}

impl WallGrid {
    fn new(walls: usize) -> Self {
        Self {
            heads: vec![None; (walls * 2).next_power_of_two().max(16)],
            next: vec![None; walls],
        }
    }

    fn cell(a: V, b: V) -> (i32, i32) {
        let whole = |x: f64| clamp(x, -100000000.0, 100000000.0).floor() as i32;
        (whole(a.x + b.x), whole(a.y + b.y))
    }

    fn bucket(&self, (x, y): (i32, i32)) -> usize {
        let hash = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663);
        hash as usize & (self.heads.len() - 1)
    }

    fn insert(&mut self, wall: usize, cell: (i32, i32)) {
        let bucket = self.bucket(cell);
        self.next[wall] = self.heads[bucket].replace(wall);
    }

    /// Walls in this cell and the eight around it, newest first in each. Cells
    /// can share a bucket, so the caller must compare the walls themselves.
    fn nearby(&self, (x, y): (i32, i32)) -> impl Iterator<Item = usize> + '_ {
        (-1..=1)
            .flat_map(move |dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
            .flat_map(move |cell| {
                std::iter::successors(self.heads[self.bucket(cell)], |&wall| self.next[wall])
            })
    }
}

/// Whether two runs share both endpoints, in either order.
fn same_run(a: V, b: V, c: V, d: V) -> bool {
    (dist(a, c) < 0.5 && dist(b, d) < 0.5) || (dist(a, d) < 0.5 && dist(b, c) < 0.5)
}

fn remove_duplicate_walls(mut plan: PlanEdit) {
    let n = plan.view().field(c"walls").count();
    if n < 2 {
        return;
    }
    let mut grid = WallGrid::new(n as usize);
    let mut keep = vec![true; n as usize];
    // Do all transfers before compaction so every index stays stable.
    for i in 0..n {
        let walls = plan.view().field(c"walls");
        let row = walls.at(i);
        let a = row.point(c"a");
        let b = row.point(c"b");
        let cell = WallGrid::cell(a, b);
        let same = grid.nearby(cell).map(|index| index as i32).find(|&j| {
            let other = walls.at(j);
            other.is(c"levelId", row.text(c"levelId"))
                && same_run(a, b, other.point(c"a"), other.point(c"b"))
        });
        let Some(same) = same else {
            grid.insert(i as usize, cell);
            continue;
        };
        keep[i as usize] = false;
        if row.id() != walls.at(same).id() {
            absorb_duplicate(&mut plan, i, same);
        }
    }
    if keep.contains(&false) {
        plan.field(c"walls").retain_slots(&keep);
    }
}

fn absorb_duplicate(plan: &mut PlanEdit<'_>, from: i32, to: i32) {
    let dest = plan.view().field(c"walls").at(to);
    let dir = dest.direction();
    let Some(change) = WallChange::read(plan.view(), from, to, dest.point(c"a"), unit(dir)) else {
        return;
    };
    if change.reversed {
        turn_finish_keys(plan.field(c"materials"), &change.old);
    }
    change.shift_regions(plan.field(c"wallRegions"), length(dir), false);
    change.move_references(plan);
    let drawing = plan.view();
    let walls = drawing.field(c"walls");
    if assigned_layer(drawing, c"walls", walls.at(to), None).is_none() {
        if let Some(layer) =
            assigned_layer(drawing, c"walls", walls.at(from), None).map(CStr::to_owned)
        {
            set_row_layer(plan, c"walls", to, Some(&layer));
        }
    }
    clear_row_layer(plan, c"walls", from);
    let mut materials = plan.field(c"materials");
    for j in (0..materials.view().count()).rev() {
        let row = materials.view().at(j);
        let Some(slot) = row
            .key()
            .and_then(|key| slot_of(key.to_bytes(), change.old.to_bytes()))
        else {
            continue;
        };
        if let Some(key) = binding_key(&[change.new.to_bytes(), b":", slot]) {
            if !materials.view().has(&key) {
                let value = row.as_text().to_owned();
                materials.set_text(&key, &value);
            }
        }
        materials.remove(j);
    }
}

/// Fields that must match before two walls can join. The others are measured,
/// turned or compared separately.
fn merge_field(key: &[u8]) -> bool {
    !matches!(
        key,
        b"id"
            | b"a"
            | b"b"
            | b"height"
            | b"heightB"
            | b"kind"
            | b"lock"
            | b"ifcGuid"
            | b"extSide"
            | b"reverseLayers"
            | b"typeAuto"
            | b"thickness"
            | b"typeId"
    )
}

fn wall_compatible(drawing: PlanRef, a: PlanRef, b: PlanRef) -> bool {
    fn kind(row: PlanRef<'_>) -> &CStr {
        let name = row.text(c"kind");
        if name.is_empty() {
            c"wall"
        } else {
            name
        }
    }
    let inverted = |row: PlanRef| {
        row.has(c"extSide") && row.flag(c"reverseLayers") != row.is(c"extSide", c"right")
    };
    if kind(a) != kind(b)
        || [a, b]
            .iter()
            .any(|row| row.has(c"curve") || row.flag(c"foundationAuto"))
    {
        return false;
    }
    let auto = a.is(c"typeAuto", c"position") && b.is(c"typeAuto", c"position");
    if !auto
        && ((a.num(c"thickness") - b.num(c"thickness")).abs() > 0.01
            || !a.is(c"typeId", b.text(c"typeId")))
    {
        return false;
    }
    if inverted(a) != inverted(b)
        || (!a.has(c"extSide")
            && !b.has(c"extSide")
            && a.flag(c"reverseLayers") != b.flag(c"reverseLayers"))
    {
        return false;
    }
    if assigned_layer(drawing, c"walls", a, None) != assigned_layer(drawing, c"walls", b, None) {
        return false;
    }
    a.children().all(|entry| {
        entry
            .key()
            .is_some_and(|key| !merge_field(key.to_bytes()) || same_data(entry, b.field(key)))
    }) && b.children().all(|entry| {
        entry
            .key()
            .is_some_and(|key| !merge_field(key.to_bytes()) || a.has(key))
    })
}

fn wall_paint_slot(slot: &[u8]) -> bool {
    matches!(slot, b"left" | b"right") || slot.starts_with(b"left@") || slot.starts_with(b"right@")
}

/// A join can combine distinct finishes facing distinct rooms. A
/// conflict within one room requires the original break. Compute both
/// sides completely before replacing any material in the drawing.
enum JoinedPaint {
    Unchanged,
    Replace(json::Owned),
}

fn adjacent_tag<'a>(faces: &DetectedFaces, tags: PlanRef<'a>, index: i32) -> Option<&'a CStr> {
    if index < 0 {
        return Some(c"outside");
    }
    Some(
        tags.resolve_child(faces.rooms().get(index as usize)?.tag)
            .id(),
    )
}

fn joined_side<'a>(
    surfaces: SurfaceLookup<'a>,
    faces: &DetectedFaces,
    walls: [PlanRef<'a>; 2],
    left: bool,
    turn: bool,
    mut result: PlanEdit,
) -> Option<()> {
    let name = if left { c"left" } else { c"right" };
    let mut rooms: Vec<(&'a CStr, &'a CStr)> = Vec::new();
    let mut record = |room: &'a CStr, value: &'a CStr| {
        if let Some((_, existing)) = rooms.iter().find(|(key, _)| *key == room) {
            (*existing == value).then_some(())
        } else {
            rooms.push((room, value));
            Some(())
        }
    };
    let tags = surfaces.plan.field(c"roomTags");
    for (k, wall) in walls.iter().copied().enumerate() {
        let on_left = left != (k == 1 && turn);
        let slot = if on_left { c"left" } else { c"right" };
        let mut found = false;
        for edge in faces
            .edges()
            .iter()
            .filter(|edge| edge.wall == wall.as_ptr().cast_mut())
        {
            let room = adjacent_tag(faces, tags, if on_left { edge.left } else { edge.right })?;
            if room.count_bytes() > 118 {
                return None;
            }
            let key = binding_key(&[slot.to_bytes(), b"@", room.to_bytes()])?;
            record(room, surfaces.override_for(wall, &key))?;
            found = true;
        }
        if !found {
            record(c"outside", surfaces.override_for(wall, slot))?;
        }
    }
    let owner = walls[0].id().to_bytes();
    let mut base = rooms.first()?.1;
    if rooms.iter().any(|(_, value)| *value != base) {
        base = rooms
            .iter()
            .find(|(key, _)| key.is_empty())
            .map_or(c"", |(_, value)| *value);
    }
    if !base.is_empty() {
        let key = binding_key(&[owner, b":", name.to_bytes()])?;
        result.set_text(&key, base);
    }
    for (room, value) in rooms {
        if value == base {
            continue;
        }
        if room.is_empty() || value.is_empty() {
            return None;
        }
        let key = binding_key(&[owner, b":", name.to_bytes(), b"@", room.to_bytes()])?;
        result.set_text(&key, value);
    }
    Some(())
}

impl JoinedPaint {
    fn read<'a>(drawing: PlanRef<'a>, a: PlanRef<'a>, b: PlanRef<'a>, turn: bool) -> Option<Self> {
        // Wall slots use drawing overrides only. They do not use the
        // catalog fallback for legacy duct components.
        let surfaces = SurfaceLookup {
            plan: drawing,
            library: PlanRef::empty(),
            loaded: PlanRef::empty(),
        };
        let mut painted = false;
        for entry in drawing.field(c"materials").children() {
            let Some(key) = entry.key() else {
                continue;
            };
            let (slot, other) = if let Some(slot) = slot_of(key.to_bytes(), a.id().to_bytes()) {
                (slot, b)
            } else if let Some(slot) = slot_of(key.to_bytes(), b.id().to_bytes()) {
                (slot, a)
            } else {
                continue;
            };
            if wall_paint_slot(slot) {
                painted = true;
                continue;
            }
            let original = c_text(slot.to_vec());
            let slot = match (turn, slot) {
                (true, b"lower-left") => c"lower-right",
                (true, b"lower-right") => c"lower-left",
                _ => original.as_c_str(),
            };
            if entry.as_text() != surfaces.override_for(other, slot) {
                return None;
            }
        }
        if !painted {
            return Some(Self::Unchanged);
        }
        let faces = DetectedFaces::new(drawing, a.text(c"levelId"));
        if faces.limited() {
            return None;
        }
        let mut result = json::Owned::empty_object();
        for left in [true, false] {
            joined_side(surfaces, &faces, [a, b], left, turn, result.edit())?;
        }
        Some(Self::Replace(result))
    }
    fn apply(self, mut materials: PlanEdit, owner: &CStr) {
        if let Self::Replace(writes) = self {
            materials.retain_fields(|key| {
                !slot_of(key.to_bytes(), owner.to_bytes()).is_some_and(wall_paint_slot)
            });
            materials.merge(writes);
        }
    }
}

/// Keep an anchor at its original wall position when the former
/// endpoint becomes an interior point of the joined run.
fn joint_dimensions(plan: &mut PlanEdit<'_>, i: i32, j: i32, joint: V) {
    let (mut dimensions, walls) = plan.field_with(c"dimensions", c"walls");
    let pair = [walls.at(i), walls.at(j)];
    for index in 0..dimensions.view().count() {
        let mut dim = dimensions.at(index);
        for k in 0..dim.view().field(c"anchors").count() {
            let anchor = dim.view().field(c"anchors").at(k);
            if !anchor.is(c"k", c"wend") {
                continue;
            }
            let Some(wall) = pair.iter().find(|w| anchor.is(c"w", w.id())) else {
                continue;
            };
            if dist(wall.point(anchor.text(c"end")), joint) >= 0.5 {
                continue;
            }
            let mut old = dimension_point(dim.view(), k);
            if anchor.has(c"off") {
                old = sub(old, anchor.point(c"off"));
            }
            let offset = dot(sub(old, wall.point(c"a")), unit(wall.direction()));
            let mut target = dim.field(c"anchors").into_at(k);
            target.set_text(c"k", c"wpt");
            target.set_number(c"s", offset);
            target.unset(c"end");
        }
    }
}

fn joint_trims(plan: &mut PlanEdit<'_>, i: i32, j: i32, joint: V) {
    let (mut trims, walls) = plan.field_with(c"cornerTrims", c"walls");
    let pair = [walls.at(i), walls.at(j)];
    for index in 0..trims.view().count() {
        let mut trim = trims.at(index);
        let row = trim.view();
        let Some(wall) = pair.iter().find(|w| row.is(c"wallId", w.id())) else {
            continue;
        };
        if !row.has(c"end") || dist(wall.point(row.text(c"end")), joint) >= 0.5 {
            continue;
        }
        let pos = sub(row.point(c"at"), joint);
        trim.unset(c"end");
        for stem in walls.children() {
            if pair.iter().any(|w| w.same_node(stem)) || !stem.is(c"levelId", wall.text(c"levelId"))
            {
                continue;
            }
            let start = dist(stem.point(c"a"), joint) < 0.5;
            if !start && dist(stem.point(c"b"), joint) >= 0.5 {
                continue;
            }
            let end = sub(stem.point(if start { c"b" } else { c"a" }), joint);
            let axis = pair[0].direction();
            if cross(axis, end) * cross(axis, pos) <= 0. {
                continue;
            }
            trim.set_text(c"wallId", stem.id());
            trim.set_text(c"end", if start { c"a" } else { c"b" });
            trim.set_text(
                c"side",
                if cross(stem.direction(), pos) > 0. {
                    c"left"
                } else {
                    c"right"
                },
            );
            break;
        }
    }
}

fn clear_joint(walls: PlanRef<'_>, a: PlanRef<'_>, b: PlanRef<'_>, p: V, dir: V) -> bool {
    let mut side = 0;
    for o in walls.children() {
        if o.same_node(a) || o.same_node(b) || !o.is(c"levelId", a.text(c"levelId")) {
            continue;
        }
        let x = o.point(c"a");
        let y = o.point(c"b");
        let start = dist(p, x) < 0.5;
        if !start && dist(p, y) >= 0.5 {
            if dist(p, closest(p, x, y)) < 0.5 {
                return false;
            }
            continue;
        }
        let n = cross(dir, sub(if start { y } else { x }, p));
        let next = if n > 0.0 { 1 } else { -1 };
        if fabs(n) < 0.5 || (side != 0 && next != side) {
            return false;
        }
        side = next;
    }
    true
}

/// Calculate the join while both rows still belong to the same drawing.
/// No trim, material or dimension changes are made on a failed check.
struct WallJoin {
    keep: WallChange,
    other: WallChange,
    joint: V,
    end: V,
    height: f64,
    finish: Option<f64>,
    other_auto: Option<CString>,
    guid: Option<CString>,
    paint: JoinedPaint,
}

impl WallJoin {
    fn read(drawing: PlanRef, i: i32, j: i32) -> Option<Self> {
        let walls = drawing.field(c"walls");
        let keep = walls.at(i);
        let other = walls.at(j);
        if i == j
            || keep.kind() != OBJECT
            || other.kind() != OBJECT
            || !keep.is(c"levelId", other.text(c"levelId"))
        {
            return None;
        }
        let ka = keep.point(c"a");
        let kb = keep.point(c"b");
        let oa = other.point(c"a");
        let ob = other.point(c"b");
        let head = dist(ka, oa) < 0.5 || dist(ka, ob) < 0.5;
        let joint = if head { ka } else { kb };
        let from_a = dist(joint, oa) < 0.5;
        if !from_a && dist(joint, ob) >= 0.5 {
            return None;
        }
        let far = if from_a { ob } else { oa };
        let out = unit(sub(joint, if head { kb } else { ka }));
        let l1 = dist(ka, kb);
        let l2 = dist(oa, ob);
        if !(l1 + l2).is_finite()
            || l1 < 1.
            || l2 < 1.
            || dot(out, unit(sub(far, joint))) < 1. - 1e-6
            || cross(out, sub(far, joint)).abs() > 0.25
        {
            return None;
        }
        let left = wall_end_height(keep, head);
        let right = wall_end_height(other, from_a);
        let mid = wall_end_height(keep, !head);
        if (mid - wall_end_height(other, !from_a)).abs() > 0.01
            || (left + (right - left) * l1 / (l1 + l2) - mid).abs() > 0.01
        {
            return None;
        }
        let start = if head { far } else { ka };
        let end = if head { kb } else { far };
        let axis = unit(sub(end, start));
        if !wall_compatible(drawing, keep, other) || !clear_joint(walls, keep, other, joint, out) {
            return None;
        }
        let first = WallChange::read(drawing, i, i, start, axis)?;
        let second = WallChange::read(drawing, j, i, start, axis)?;
        let paint = JoinedPaint::read(drawing, keep, other, second.reversed)?;
        Some(Self {
            keep: first,
            other: second,
            joint,
            end,
            height: if head { right } else { left },
            finish: ((right - left).abs() > 0.01).then_some(if head { left } else { right }),
            other_auto: other
                .has(c"typeAuto")
                .then(|| other.text(c"typeAuto").to_owned()),
            guid: (!keep.has(c"ifcGuid") && other.has(c"ifcGuid"))
                .then(|| other.text(c"ifcGuid").to_owned()),
            paint,
        })
    }

    fn apply(self, plan: &mut PlanEdit<'_>) {
        let i = self.keep.from;
        let j = self.other.from;
        self.paint.apply(plan.field(c"materials"), &self.keep.old);
        joint_dimensions(plan, i, j, self.joint);
        joint_trims(plan, i, j, self.joint);
        let length = dist(self.keep.origin, self.end);
        for change in [&self.keep, &self.other] {
            change.shift_regions(plan.field(c"wallRegions"), length, true);
        }
        self.keep.move_references(plan);
        self.other.move_references(plan);
        let mut row = plan.field(c"walls").into_at(i);
        row.set_point(c"a", self.keep.origin);
        row.set_point(c"b", self.end);
        row.set_number(c"height", self.height);
        if let Some(finish) = self.finish {
            row.set_number(c"heightB", finish);
        } else {
            row.unset(c"heightB");
        }
        match self.other_auto.as_deref() {
            None => row.unset(c"typeAuto"),
            Some(next) if row.view().is(c"typeAuto", c"position") && next != c"position" => {
                row.set_text(c"typeAuto", next)
            }
            _ => {}
        }
        if let Some(guid) = self.guid {
            row.set_text(c"ifcGuid", &guid);
        }
        clear_row_bindings(plan, c"walls", j);
        plan.field(c"walls").remove(j);
    }
}

/// Return the surviving slot, accounting for removal of an earlier row.
pub(crate) fn join_wall_rows(plan: &mut PlanEdit<'_>, keep: i32, other: i32) -> Option<i32> {
    WallJoin::read(plan.view(), keep, other)?.apply(plan);
    Some(keep - i32::from(other < keep))
}

/// # Safety
/// Lend the drawing exclusively. Candidate pointers are lookup keys only,
/// including when either wall has already disappeared.
#[no_mangle]
pub unsafe extern "C" fn join_wall(p: *mut Json, keep: *mut Json, other: *mut Json) -> bool {
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let rows = plan.view().field(c"walls");
    let (Some(i), Some(j)) = (rows.child_index(keep), rows.child_index(other)) else {
        return false;
    };
    join_wall_rows(&mut plan, i, j).is_some()
}

/// An insertion can join at either endpoint. Track the first resulting
/// stretch as well as the current one as earlier slots disappear.
fn join_end(
    plan: &mut PlanEdit<'_>,
    index: i32,
    point: V,
    keep_new: bool,
    first: &mut Option<i32>,
) -> (i32, bool) {
    let n = plan.view().field(c"walls").count();
    for other in 0..n {
        let walls = plan.view().field(c"walls");
        let row = walls.at(other);
        if other == index
            || !walls.at(index).is(c"levelId", row.text(c"levelId"))
            || (dist(row.point(c"a"), point) >= 0.5 && dist(row.point(c"b"), point) >= 0.5)
        {
            continue;
        }
        let (keep, remove) = if keep_new {
            (index, other)
        } else {
            (other, index)
        };
        if let Some(survivor) = join_wall_rows(plan, keep, remove) {
            if let Some(previous) = first {
                if *previous == remove {
                    *previous = survivor;
                } else if *previous > remove {
                    *previous -= 1;
                }
            }
            return (survivor, true);
        }
    }
    (index, false)
}

/// # Safety
/// Same drawing and string requirements as wall_insert, without attributes.
#[no_mangle]
pub unsafe extern "C" fn wall_add(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
) -> *mut Json {
    unsafe { wall_insert(p, level, a, b, thickness, kind, null_mut(), true) }
}

/// A point along a new wall where an existing wall starts, ends or meets it.
#[derive(Copy, Clone, Default)]
struct WallCut {
    pos: f64,
    change: i32,
    side: i32,
}

impl WallCut {
    fn new(pos: f64, change: i32) -> Self {
        Self {
            pos,
            change,
            side: 0,
        }
    }
}

/// The stretches between cuts that no existing wall covers. A wall that only
/// touches one side does not break the run unless another meets it opposite.
fn open_stretches(mut cuts: Vec<WallCut>) -> Vec<FreeWallInterval> {
    cuts.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let kept: Vec<WallCut> = cuts
        .iter()
        .enumerate()
        .filter(|&(i, cut)| {
            cut.side == 0
                || cuts[i + 1..]
                    .iter()
                    .take_while(|next| next.pos - cut.pos < 0.05)
                    .any(|next| next.side == -cut.side)
        })
        .map(|(_, &cut)| cut)
        .collect();
    let mut depth = 0;
    let mut spans = Vec::new();
    for pair in kept.windows(2) {
        depth += pair[0].change;
        if depth == 0 && pair[1].pos - pair[0].pos >= 1.0 - 1e-07 {
            spans.push(FreeWallInterval {
                start: pair[0].pos,
                end: pair[1].pos,
            });
        }
    }
    spans
}

fn replace_dividers(plan: &mut PlanEdit<'_>, level: &CStr, a: V, b: V, axis: V) {
    let divider = |row: PlanRef| row.is(c"kind", c"divider") && row.is(c"levelId", level);
    // Split at the far end first. Each pass visits only the existing
    // rows, in descending order, even if a split appends another piece.
    for cut in [b, a] {
        for i in (0..plan.view().field(c"walls").count()).rev() {
            let row = plan.view().field(c"walls").at(i);
            if !divider(row) {
                continue;
            }
            let x = row.point(c"a");
            let y = row.point(c"b");
            if cross(axis, sub(x, a)).abs() >= 0.5 || cross(axis, sub(y, a)).abs() >= 0.5 {
                continue;
            }
            if dist(cut, closest(cut, x, y)) < 0.5 {
                cut_wall(plan, i, cut);
            }
        }
    }
    let on_span = |p: V| dist(p, closest(p, a, b)) < 0.5;
    for i in (0..plan.view().field(c"walls").count()).rev() {
        let row = plan.view().field(c"walls").at(i);
        if divider(row) && on_span(row.point(c"a")) && on_span(row.point(c"b")) {
            erase_row(PlanRef::empty(), plan, c"walls", i);
        }
    }
}

/// Find the parts of a wall still needed, splitting crossings as we go.
/// Splits only append. The covering slot, when present, stays valid
/// until another command removes or reorders walls.
pub(crate) fn uncovered_spans(
    plan: &mut PlanEdit<'_>,
    level: &CStr,
    a: V,
    b: V,
    skip_auto: bool,
) -> (Vec<FreeWallInterval>, Option<i32>) {
    let len = dist(a, b);
    if !len.is_finite() {
        return (Vec::new(), None);
    }
    let axis = unit(sub(b, a));
    let mut cuts = vec![WallCut::default(), WallCut::new(len, 0)];
    let mut covered = None;
    for i in 0..plan.view().field(c"walls").count() {
        let wall = plan.view().field(c"walls").at(i);
        if !wall.is(c"levelId", level) || (skip_auto && wall.flag(c"foundationAuto")) {
            continue;
        }
        let x = sub(wall.point(c"a"), a);
        let y = sub(wall.point(c"b"), a);
        let dx = cross(axis, x);
        let dy = cross(axis, y);
        if dx.abs() < 0.5 && dy.abs() < 0.5 {
            let s = dot(x, axis);
            let t = dot(y, axis);
            let lo = fmax(0., fmin(s, t));
            let hi = fmin(len, fmax(s, t));
            if hi - lo >= 0.5 {
                if covered.is_none() || (lo <= len * 0.5 && hi >= len * 0.5) {
                    covered = Some(i);
                }
                cuts.push(WallCut::new(lo, 1));
                cuts.push(WallCut::new(hi, -1));
            }
        } else if (dx > 0.5 && dy < -0.5) || (dx < -0.5 && dy > 0.5) {
            let t = dot(axis, add(x, mul(sub(y, x), dx / (dx - dy))));
            if t >= 1. && t <= len - 1. && cut_wall(plan, i, add(a, mul(axis, t))) {
                cuts.push(WallCut::new(t, 0));
            }
        } else if skip_auto && (dx.abs() < 0.05 || dy.abs() < 0.05) {
            let first = dx.abs() < 0.05;
            let t = dot(axis, if first { x } else { y });
            if t >= 1. && t <= len - 1. {
                let side = if first { dy } else { dx };
                cuts.push(WallCut {
                    side: if side > 0. { 1 } else { -1 },
                    ..WallCut::new(t, 0)
                });
            }
        }
    }
    (open_stretches(cuts), covered)
}

/// # Safety
/// The caller lends an editable drawing, a terminated level and distinct
/// writable output slots (cover is optional). The returned array belongs
/// to the caller and must be freed through the CRT. The covering wall, if
/// any, stays in the drawing.
#[no_mangle]
pub unsafe extern "C" fn wall_spans(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    skip_auto: bool,
    cover: *mut *mut Json,
    size: *mut i32,
) -> *mut FreeWallInterval {
    if size.is_null() {
        return null_mut();
    }
    // SAFETY: initialize both outputs even on invalid input or count overflow.
    unsafe {
        size.write(0);
        if !cover.is_null() {
            cover.write(null_mut());
        }
    }
    if p.is_null() || level.is_null() {
        return null_mut();
    }
    // SAFETY: level may be stored in the plan, so copy it before splitting.
    let name = unsafe { CStr::from_ptr(level) }.to_owned();
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let (spans, covered) = uncovered_spans(&mut plan, &name, a, b, skip_auto);
    let Ok(n) = i32::try_from(spans.len()) else {
        return null_mut();
    };
    if let Some(index) = covered.filter(|_| !cover.is_null()) {
        unsafe { cover.write(plan.field(c"walls").at(index).as_mut_ptr()) };
    }
    unsafe { size.write(n) };
    own_slice(&spans)
}

/// Input properties borrow the caller's draft, independently of the
/// wall array. Import mode keeps adjoining records separate and treats
/// full overlap as a skipped record.
#[derive(Clone, Copy)]
pub(crate) struct WallSpec<'a> {
    level: &'a CStr,
    kind: &'a CStr,
    thickness: f64,
    fields: PlanRef<'a>,
}
impl<'a> WallSpec<'a> {
    pub(crate) fn new(level: &'a CStr, kind: &'a CStr, thickness: f64) -> Self {
        Self {
            level,
            kind,
            thickness,
            fields: PlanRef::empty(),
        }
    }
    pub(crate) fn with_fields(self, fields: PlanRef<'a>) -> Self {
        Self { fields, ..self }
    }

    pub(crate) fn insert(self, plan: &mut PlanEdit<'_>, a: V, b: V) -> Option<i32> {
        self.place(plan, a, b, true)
    }
    pub(crate) fn import(self, plan: &mut PlanEdit<'_>, a: V, b: V) -> Option<i32> {
        self.place(plan, a, b, false)
    }

    fn place(self, plan: &mut PlanEdit<'_>, a: V, b: V, interactive: bool) -> Option<i32> {
        let floor = plan.view().field(c"levels").find_id(self.level);
        let len = dist(a, b);
        if floor.is_null()
            || len < 1.
            || self.thickness <= 0.
            || !(len + self.thickness).is_finite()
        {
            return None;
        }
        let half = self.kind == c"half";
        let height = self
            .fields
            .number(c"height", if half { 42. } else { floor.num(c"height") });
        let finish = self.fields.number(c"heightB", height);
        let kind = if half { c"wall" } else { self.kind };
        let axis = unit(sub(b, a));
        if kind != c"divider" {
            replace_dividers(plan, self.level, a, b, axis);
        }
        let (spans, covered) = uncovered_spans(plan, self.level, a, b, false);
        let merge = interactive
            && plan
                .view()
                .settings()
                .option(c"autoMergeCollinearWalls", true)
            && !self.fields.has(c"curve");
        let mut first = None;
        for FreeWallInterval { start: x, end: y } in spans {
            let start = if x <= 0. { a } else { add(a, mul(axis, x)) };
            let end = if y >= len { b } else { add(a, mul(axis, y)) };
            let mut index = plan.view().field(c"walls").count();
            let mut wall = plan.append_entity(c"walls", Some(self.level));
            if wall.view().is_null() {
                return None;
            }
            for field in self.fields.children() {
                if let Some(key) = field.key().filter(|&name| name != c"id") {
                    wall.copy_value(key, field);
                }
            }
            wall.set_point(c"a", start);
            wall.set_point(c"b", end);
            wall.set_number(c"height", height + (finish - height) * x / len);
            wall.set_number(c"thickness", self.thickness);
            if ((finish - height) * (y - x) / len).abs() > 0.01 {
                wall.set_number(c"heightB", height + (finish - height) * y / len);
            } else {
                wall.unset(c"heightB");
            }
            if kind != c"wall" {
                wall.set_text(c"kind", kind);
            }
            if merge {
                let (current, joined) = join_end(plan, index, start, false, &mut first);
                index = join_end(plan, current, end, joined, &mut first).0;
            }
            first.get_or_insert(index);
        }
        if interactive {
            first.or(covered)
        } else {
            first
        }
    }
}

/// # Safety
/// Same requirements as wall_insert with interactive joining enabled.
#[no_mangle]
pub unsafe extern "C" fn wall_with(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
    attributes: *mut Json,
) -> *mut Json {
    unsafe { wall_insert(p, level, a, b, thickness, kind, attributes, true) }
}

/// # Safety
/// Lend a writable plan, terminated level and kind, and optionally a
/// readable attribute tree. They may point into walls removed during
/// placement. The returned wall belongs to the plan.
#[no_mangle]
pub unsafe extern "C" fn wall_insert(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
    attributes: *mut Json,
    interactive: bool,
) -> *mut Json {
    if p.is_null() || level.is_null() || kind.is_null() {
        return null_mut();
    }
    // SAFETY: detach every potentially aliased input before any edits.
    let (level, kind, attributes) = unsafe {
        (
            CStr::from_ptr(level).to_owned(),
            CStr::from_ptr(kind).to_owned(),
            PlanRef::from_raw(attributes).duplicate(),
        )
    };
    let fields = attributes
        .as_ref()
        .map_or(PlanRef::empty(), json::Owned::view);
    let spec = WallSpec::new(&level, &kind, thickness).with_fields(fields);
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = spec.place(&mut plan, a, b, interactive) else {
        return null_mut();
    };
    plan.field(c"walls").at(index).as_mut_ptr()
}

/// Positions along a wall that another opening's center rules out.
#[derive(Copy, Clone)]
struct Interval {
    lo: f64,
    hi: f64,
}

/// The free position nearest `want` between `start` and `end`.
fn nearest_gap(want: f64, mut start: f64, end: f64, mut blocked: Vec<Interval>) -> Option<f64> {
    blocked.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    blocked.push(Interval { lo: end, hi: end });
    let mut best = f64::INFINITY;
    for gap in blocked {
        if start > end + 1e-06 {
            break;
        }
        let hi = end.min(gap.lo);
        if hi >= start - 1e-06 {
            let candidate = clamp(want, start, hi);
            if (candidate - want).abs() < (best - want).abs() {
                best = candidate;
            }
        }
        start = start.max(gap.hi);
    }
    best.is_finite().then_some(best)
}

/// Stretch between the wall ends or the closest intersecting walls on this floor.
pub(crate) fn wall_stretch_at(p: PlanRef<'_>, w: PlanRef<'_>, want: f64) -> (f64, f64) {
    let a = w.point(c"a");
    let b = w.point(c"b");
    let len = dist(a, b);
    let mut lo = 0.;
    let mut hi = len;
    let u = unit(sub(b, a));
    for other in p.field(c"walls").children() {
        if other.same_node(w) || !other.is(c"levelId", w.text(c"levelId")) {
            continue;
        }
        for q in [other.point(c"a"), other.point(c"b")] {
            if dist(q, closest(q, a, b)) >= 0.5 {
                continue;
            }
            let s = dot(sub(q, a), u);
            if s <= 0.5 || s >= len - 0.5 {
                continue;
            }
            if s < want {
                lo = fmax(lo, s)
            } else {
                hi = fmin(hi, s)
            }
        }
    }
    (lo, hi)
}

pub(crate) fn opening_range(p: PlanRef<'_>, wall: PlanRef<'_>, want: f64) -> (f64, f64) {
    let (lo, hi) = wall_stretch_at(p, wall, want);
    let margin = fmin(wall.num(c"thickness") * 0.5 + 1., (hi - lo) / 4.);
    (lo + margin, hi - margin)
}

/// # Safety
/// Drawing and wall must be readable. Non-null outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn wall_stretch(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let (a, b) = unsafe { wall_stretch_at(PlanRef::from_raw(p), PlanRef::from_raw(w), want) };
    if !lo.is_null() {
        unsafe { lo.write(a) }
    }
    if !hi.is_null() {
        unsafe { hi.write(b) }
    }
}

/// # Safety
/// Drawing and wall must be readable. Non-null outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn opening_span(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let (a, b) = unsafe { opening_range(PlanRef::from_raw(p), PlanRef::from_raw(w), want) };
    if !lo.is_null() {
        unsafe { lo.write(a) }
    }
    if !hi.is_null() {
        unsafe { hi.write(b) }
    }
}

/// A placement owns the destination identifier. Read the drawing to find
/// room first, then apply both changes with exclusive access to the opening.
pub(crate) struct OpeningPosition {
    wall: std::ffi::CString,
    pub(crate) offset: f64,
}

impl OpeningPosition {
    pub(crate) fn apply(self, mut item: PlanEdit<'_>) {
        item.set_text(c"wallId", &self.wall);
        item.set_number(c"offset", self.offset);
    }
}

pub(crate) fn opening_position(
    p: PlanRef<'_>,
    w: PlanRef<'_>,
    o: PlanRef<'_>,
    want: f64,
) -> Option<OpeningPosition> {
    if !want.is_finite()
        || w.is_null()
        || o.is_null()
        || matches!(
            w.text(c"kind").to_bytes(),
            b"divider" | b"slab-footing" | b"railing" | b"deck-railing"
        )
    {
        return None;
    }
    let width = o.num(c"width");
    let sill = o.num(c"sill");
    let height = o.num(c"height");
    let h0 = w.num(c"height");
    if width <= 0.
        || height <= 0.
        || sill < 0.
        || sill + height > fmax(h0, w.num(c"heightB")) + 0.01
    {
        return None;
    }
    let (mut start, mut end) = opening_range(p, w, want);
    start += width / 2.;
    end -= width / 2.;
    let h1 = w.number(c"heightB", h0);
    if (h1 - h0).abs() > 1e-5 {
        let threshold = ((sill + height - h0) * length(w.direction())) / (h1 - h0);
        if h1 > h0 {
            start = fmax(start, threshold + width / 2.)
        } else {
            end = fmin(end, threshold - width / 2.)
        }
    }
    if start > end + 1e-6 {
        return None;
    }
    let id = o.id();
    let blocked = p
        .field(c"openings")
        .children()
        .filter_map(|t| {
            if t.same_node(o) || (!id.is_empty() && t.is(c"id", id)) || !t.is(c"wallId", w.id()) {
                return None;
            }
            let center = t.num(c"offset");
            let r = (t.num(c"width") + width) / 2. + 2.;
            Some(Interval {
                lo: center - r,
                hi: center + r,
            })
        })
        .collect();
    let offset = nearest_gap(want, start, end, blocked)?;
    Some(OpeningPosition {
        wall: w.id().to_owned(),
        offset,
    })
}

/// Resolve both identities from the same plan before moving a saved row.
pub(crate) fn position_saved_opening(
    mut p: PlanEdit<'_>,
    wall: *mut Json,
    item: *mut Json,
    want: f64,
) -> bool {
    let drawing = p.view();
    let w = drawing.field(c"walls").resolve_child(wall);
    let openings = drawing.field(c"openings");
    let Some(index) = openings.child_index(item) else {
        return false;
    };
    let Some(at) = opening_position(drawing, w, openings.at(index), want) else {
        return false;
    };
    at.apply(p.field(c"openings").at(index));
    true
}

pub(crate) fn position_opening_draft(
    drawing: PlanRef<'_>,
    wall: PlanRef<'_>,
    draft: PlanEdit<'_>,
    want: f64,
) -> bool {
    let Some(at) = opening_position(drawing, wall, draft.view(), want) else {
        return false;
    };
    at.apply(draft);
    true
}

/// # Safety
/// The plan and wall are readable for the lookup. The opening must be
/// exclusively writable after it, and may be a member of this plan.
#[no_mangle]
pub unsafe extern "C" fn place_opening(
    p: *mut Json,
    w: *mut Json,
    o: *mut Json,
    want: f64,
) -> bool {
    let Some(at) = (unsafe {
        opening_position(
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
            PlanRef::from_raw(o),
            want,
        )
    }) else {
        return false;
    };
    at.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

fn append_level(drawing: &mut PlanEdit<'_>, basement: bool) -> Option<i32> {
    let levels = drawing.view().field(c"levels");
    let index = levels.count();
    if index >= 256 {
        return None;
    }
    let offset = i32::from(levels.at(0).is(c"kind", c"basement"));
    let settings = drawing.view().settings();
    let height = settings.num(c"ceilingHeight");
    let thickness = settings.num(c"floorThickness");
    let mut level = drawing.append_entity(c"levels", None);
    if level.view().is_null() {
        return None;
    }
    let name = c_text(format!("Floor {}", index + 1 - offset));
    level.set_text(c"name", if basement { c"Basement" } else { &name });
    level.set_text(c"kind", if basement { c"basement" } else { c"floor" });
    level.set_number(c"height", height);
    level.set_number(c"floorThickness", thickness);
    if basement {
        let id = level.view().id().to_owned();
        drawing.field(c"levels").move_slot(index, 0);
        let mut foundation = drawing.field(c"foundation");
        foundation.set_text(c"type", c"basement");
        foundation.set_text(c"levelId", &id);
        foundation.set_flag(c"built", true);
        foundation.set_flag(c"auto", false);
        foundation.set_number(c"basementHeight", height);
    }
    stack_levels(&mut drawing.field(c"levels"));
    Some(if basement { 0 } else { index })
}

fn copy_level_outline(
    library: PlanRef<'_>,
    drawing: PlanEdit<'_>,
    index: i32,
    from: &CStr,
    basement: bool,
) {
    let level = drawing.view().field(c"levels").at(index);
    let height = level.num(c"height");
    let id = level.id().to_owned();
    derive_level_walls(library, drawing, from, &id, height, basement);
}

/// # Safety
/// Supply an editable drawing and a live scene library. The optional
/// source level may belong to the drawing. The result belongs to it.
#[no_mangle]
pub unsafe extern "C" fn add_level(p: *mut Json, from: *mut Json, basement: bool) -> *mut Json {
    if p.is_null() {
        return null_mut();
    }
    let source = (!from.is_null()).then(|| unsafe { PlanRef::from_raw(from) }.id().to_owned());
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = append_level(&mut drawing, basement) else {
        return null_mut();
    };
    if let Some(source) = source {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        copy_level_outline(library, drawing.reborrow(), index, &source, basement);
    }
    drawing.field(c"levels").at(index).as_mut_ptr()
}

pub(crate) fn outline_area(q: &[V]) -> f64 {
    let next = q.iter().cycle().skip(1);
    0.5 * q
        .iter()
        .zip(next)
        .fold(0.0, |area, (&a, &b)| area + cross(a, b))
}

#[no_mangle]
pub unsafe extern "C" fn ring_area(q: *mut V, n: i32) -> f64 {
    if n <= 0 {
        return 0.0;
    }
    outline_area(std::slice::from_raw_parts(q, n as usize))
}

/* One flag per outline edge. Ignore duplicate, fractional and stale indices. */

fn mark_edges(flags: &mut [bool], indices: impl Iterator<Item = f64>) {
    for index in indices {
        if index >= 0.0 && index < flags.len() as f64 && index.floor() == index {
            flags[index as usize] = true;
        }
    }
}

/// The caller frees the returned block through the CRT.
#[no_mangle]
pub unsafe extern "C" fn edge_flags(indices: *mut Json, n: i32) -> *mut bool {
    if n <= 0 {
        return null_mut::<bool>();
    }
    own_slice(&edge_mask(unsafe { PlanRef::from_raw(indices) }, n))
}

pub(crate) fn edge_mask(indices: PlanRef<'_>, n: i32) -> Vec<bool> {
    let mut flags = vec![false; n.max(0) as usize];
    if indices.kind() == ARRAY {
        let numbers = indices
            .children()
            .filter(|value| value.kind() == NUMBER)
            .map(PlanRef::scalar_number);
        mark_edges(&mut flags, numbers);
    }
    flags
}

/// # Safety
/// Supply a null or exclusively editable outline.
#[no_mangle]
pub unsafe extern "C" fn normalize_outline(pts: *mut Json) -> bool {
    normalize_ring(unsafe { PlanEdit::from_raw(pts) })
}

pub(crate) fn normalize_ring(mut pts: PlanEdit<'_>) -> bool {
    if pts.view().kind() != ARRAY || !(3..=2048).contains(&pts.view().count()) {
        return false;
    }
    let mut q: Vec<_> = pts.view().children().map(PlanRef::xy).collect();
    let reverse = outline_area(&q) < 0.0;
    if reverse {
        q.reverse();
    }
    let ok = simple_outline(&q);
    if reverse && ok {
        pts.reverse_rows();
    }
    ok
}

pub(crate) fn simple_outline(q: &[V]) -> bool {
    let n = q.len();
    if n < 3 || outline_area(q) < 1.0 {
        return false;
    }
    let edge = |i: usize| (q[i], q[(i + 1) % n]);
    let touches = |p: V, a: V, b: V| dist(p, closest(p, a, b)) < 0.001;
    for i in 0..n {
        let (a, b) = edge(i);
        let u = sub(b, a);
        if length(u) < 0.01 {
            return false;
        }
        // The first and last edges meet at a corner.
        let last = if i == 0 { n - 1 } else { n };
        for j in i + 2..last {
            let (c, d) = edge(j);
            let v0 = sub(d, c);
            let den = cross(u, v0);
            let crosses = if den.abs() < 1e-08 {
                touches(c, a, b) || touches(d, a, b) || touches(a, c, d) || touches(b, c, d)
            } else {
                let s = cross(sub(c, a), v0) / den;
                let t = cross(sub(c, a), u) / den;
                (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)
            };
            if crosses {
                return false;
            }
        }
    }
    true
}

/// Whether a level still has the name that the editor gave it.
fn numbered_floor(name: &[u8]) -> bool {
    name.strip_prefix(b"Floor ")
        .is_some_and(|digits| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
}

fn renumber(mut plan: PlanEdit<'_>) {
    let mut levels = plan.field(c"levels");
    let mut value = 0;
    for i in 0..levels.view().count() {
        let mut level = levels.at(i);
        if !level.view().is(c"kind", c"floor") {
            continue;
        }
        value += 1;
        if numbered_floor(level.view().text(c"name").to_bytes()) {
            level.set_text(c"name", &c_text(format!("Floor {value}")));
        }
    }
    stack_levels(&mut levels);
}

#[no_mangle]
pub unsafe extern "C" fn can_exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    can_exchange_levels_for(PlanRef::from_raw(p), first, second)
}

pub(crate) fn can_exchange_levels_for(p: PlanRef<'_>, first: i32, second: i32) -> bool {
    let levels = p.field(c"levels");
    first != second
        && levels.at(first).is(c"kind", c"floor")
        && levels.at(second).is(c"kind", c"floor")
}

#[no_mangle]
pub unsafe extern "C" fn exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    if !can_exchange_levels(p, first, second) {
        return false;
    }
    if !PlanEdit::from_raw(p)
        .field(c"levels")
        .swap_slots(first, second)
    {
        return false;
    }
    renumber(PlanEdit::from_raw(p));
    true
}

/// Detached floor input also covers callers that use an existing floor
/// as both the source of the walls and the source of the dimensions.
#[derive(Default)]
pub(crate) struct NewFloor {
    name: CString,
    height: f64,
    thickness: f64,
}

impl NewFloor {
    pub(crate) fn read(options: PlanRef<'_>) -> Self {
        Self {
            name: options.text(c"name").to_owned(),
            height: options.num(c"height"),
            thickness: options.num(c"floorThickness"),
        }
    }

    pub(crate) fn insert(
        &self,
        library: PlanRef<'_>,
        mut drawing: PlanEdit<'_>,
        index: i32,
        from: Option<&CStr>,
    ) -> bool {
        let levels = drawing.view().field(c"levels");
        if !(0..=levels.count()).contains(&index)
            || (index < levels.count() && !levels.at(index).is(c"kind", c"floor"))
        {
            return false;
        }
        let Some(last) = append_level(&mut drawing, false) else {
            return false;
        };
        let mut levels = drawing.field(c"levels");
        if index != last {
            levels.move_slot(last, index);
        }
        let mut level = levels.at(index);
        if !self.name.is_empty() {
            level.set_text(c"name", &self.name);
        }
        if self.height > 0. {
            level.set_number(c"height", self.height);
        }
        if self.thickness > 0. {
            level.set_number(c"floorThickness", self.thickness);
        }
        renumber(drawing.reborrow());
        if let Some(source) = from {
            copy_level_outline(library, drawing, index, source, false);
        }
        true
    }
}

/// # Safety
/// Supply an editable drawing, a live scene library, and readable optional
/// source and settings rows. The returned row belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn new_floor(
    p: *mut Json,
    index: i32,
    from: *mut Json,
    options: *mut Json,
) -> *mut Json {
    if p.is_null() {
        return null_mut();
    }
    // SAFETY: neither input borrow survives mutation of the levels array.
    let source = (!from.is_null()).then(|| unsafe { PlanRef::from_raw(from) }.id().to_owned());
    let values = NewFloor::read(unsafe { PlanRef::from_raw(options) });
    let library = if source.is_some() {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    if !values.insert(library, drawing.reborrow(), index, source.as_deref()) {
        return null_mut();
    }
    drawing.field(c"levels").at(index).as_mut_ptr()
}

/// # Safety
/// Supply an editable drawing and live scene library.
#[no_mangle]
pub unsafe extern "C" fn insert_level(p: *mut Json, index: i32) -> bool {
    if p.is_null() {
        return false;
    }
    let drawing = unsafe { PlanEdit::from_raw(p) };
    let source = drawing.view().field(c"levels").at(index);
    if source.is_null() {
        return false;
    }
    let id = source.id().to_owned();
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    NewFloor::default().insert(library, drawing, index, Some(&id))
}

#[test]
fn invalid_or_full_floor_insertions_do_not_change_the_drawing() {
    let mut plan = json::Owned::from_bytes(
        br#"{"levels":[{"id":"base","kind":"basement"},{"id":"ground","kind":"floor"}]}"#,
    )
    .unwrap();
    let values = NewFloor::default();
    for index in [-1, 0, 3, i32::MAX] {
        let stamp = plan.view().stamp(0);
        assert!(!values.insert(PlanRef::empty(), plan.edit(), index, None));
        assert_eq!(plan.view().stamp(0), stamp);
    }
    for _ in 2..256 {
        plan.edit().field(c"levels").append_object();
    }
    let stamp = plan.view().stamp(0);
    assert!(!values.insert(PlanRef::empty(), plan.edit(), 1, None));
    assert_eq!(plan.view().stamp(0), stamp);
}

pub(crate) fn removable_level(levels: PlanRef<'_>, index: i32) -> bool {
    let target = levels.at(index);
    !target.is_null()
        && levels.count() >= 2
        && (!target.is(c"kind", c"floor")
            || levels
                .children()
                .filter(|level| level.is(c"kind", c"floor"))
                .nth(1)
                .is_some())
}

/// # Safety
/// The drawing must be readable or null. The level is compared by identity.
#[no_mangle]
pub unsafe extern "C" fn can_delete_level(p: *mut Json, l: *mut Json) -> bool {
    let levels = unsafe { PlanRef::from_raw(p) }.field(c"levels");
    levels
        .child_index(l)
        .is_some_and(|index| removable_level(levels, index))
}

pub(crate) fn remove_floor(lib: PlanRef<'_>, mut plan: PlanEdit<'_>, index: i32) -> bool {
    let levels = plan.view().field(c"levels");
    if !removable_level(levels, index) {
        return false;
    }
    let level = levels.at(index).id().to_owned();
    // Layer cleanup may change other children. Copy only array names, not
    // their contents, and look up each surviving row immediately before use.
    let groups: Vec<_> = plan
        .view()
        .children()
        .filter(|a| a.kind() == ARRAY)
        .filter_map(PlanRef::key)
        .filter(|&key| key != c"levels")
        .map(CStr::to_owned)
        .collect();
    for group in groups {
        for row in (0..plan.view().field(&group).count()).rev() {
            if !plan.view().field(&group).at(row).is(c"levelId", &level) {
                continue;
            }
            if matches!(group.to_bytes(), b"walls" | b"objects") {
                erase_row(lib, &mut plan, &group, row);
            } else {
                clear_row_bindings(&mut plan, &group, row);
                plan.field(&group).remove(row);
            }
        }
    }
    let mut foundation = plan.field(c"foundation");
    if foundation.view().is(c"levelId", &level) {
        foundation.set_flag(c"built", false);
        foundation.set_flag(c"auto", false);
        foundation.unset(c"levelId");
        if foundation.view().option(c"gradeAuto", true) {
            plan.field(c"settings").unset(c"grade");
        }
    }
    plan.field(c"levels").remove(index);
    crate::designations::prune_floor_text(plan.reborrow());
    crate::layout::repair_detail_floors(&mut plan);
    renumber(plan);
    true
}

#[test]
fn removing_a_floor_cleans_its_designations_and_rehomes_detail_views() {
    let mut drawing = json::Owned::from_bytes(
        br#"{
        "levels":[{"id":"a","kind":"floor"},{"id":"b","kind":"floor"}],
        "settings":{"textMacros":[{"name":"trim","floorText":{"a":"Oak","b":"Pine"}}]},
        "layout":{"master":[{"kind":"plan","detailId":"d","levelId":"b"}],
                  "sheets":[{"items":[{"kind":"plan","detailId":"d","levelId":"b"}]}]}
    }"#,
    )
    .unwrap();
    assert!(remove_floor(PlanRef::empty(), drawing.edit(), 1));
    let text = drawing
        .view()
        .settings()
        .field(c"textMacros")
        .at(0)
        .field(c"floorText");
    assert_eq!(text.count(), 1);
    assert_eq!(text.text(c"a"), c"Oak");
    let layout = drawing.view().field(c"layout");
    assert_eq!(layout.field(c"master").at(0).text(c"levelId"), c"a");
    assert_eq!(
        layout
            .field(c"sheets")
            .at(0)
            .field(c"items")
            .at(0)
            .text(c"levelId"),
        c"a"
    );
}

/// # Safety
/// The caller grants exclusive editing of the plan. The active scene
/// catalog remains readable while resolving hosted objects.
#[no_mangle]
pub unsafe extern "C" fn delete_level(p: *mut Json, index: i32) -> bool {
    unsafe {
        remove_floor(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            index,
        )
    }
}

/// A wall type name without the width that an earlier resize added to it.
fn wall_type_root(name: &[u8]) -> &[u8] {
    let name = &name[..name.len().min(255)];
    match name.iter().rposition(|&b| b == b'(') {
        Some(i) if i > 0 && name[i - 1] == b' ' && name.ends_with(b")") => &name[..i - 1],
        _ => name,
    }
}

fn wall_type_named(types: PlanRef<'_>, want: &CStr) -> bool {
    types
        .children()
        .any(|t| compare_names(t.text(c"name"), want).is_eq())
}

/// Planning a wall size must not borrow any layer from a list that can grow.
enum WallSizing {
    Unchanged,
    Existing(i32),
    Append(json::Owned),
}

impl WallSizing {
    fn prepare(drawing: PlanRef<'_>, original: PlanRef<'_>, width: f64) -> Option<Self> {
        let current = wall_width(original);
        let layers = original.field(c"layers");
        if layers.count() == 0
            || !width.is_finite()
            || width <= 0.
            || width > 1200.
            || (width - current).abs() <= 0.001
        {
            return Some(Self::Unchanged);
        }
        let index = clamp(original.num(c"main"), 0., f64::from(layers.count() - 1)) as i32;
        let layer = layers.at(index);
        let thickness = layer.num(c"thickness");
        let adjusted = fmax(
            0.0625,
            round((thickness + width - current) * 10000.) / 10000.,
        );
        if layer.kind() != OBJECT || !adjusted.is_finite() || (adjusted - thickness).abs() < 1e-5 {
            return Some(Self::Unchanged);
        }
        let mut candidate = original.duplicate()?;
        candidate
            .edit()
            .field(c"layers")
            .at(index)
            .set_number(c"thickness", adjusted);
        let types = drawing.field(c"wallTypes");
        let edited = candidate.view();
        for (index, row) in types.children().enumerate() {
            if row.num(c"main") == edited.num(c"main")
                && row.is(c"use", edited.text(c"use"))
                && same_data(row.field(c"layers"), edited.field(c"layers"))
            {
                return Some(Self::Existing(i32::try_from(index).ok()?));
            }
        }
        if types.count() >= MAX_WALL_TYPES {
            return None;
        }
        let measure = plan_length_text(drawing, wall_width(edited));
        let root = wall_type_root(original.text(c"name").to_bytes());
        let base = [root, b" (", measure.as_bytes(), b")"].concat();
        let mut title = c_text(base.as_slice());
        let mut suffix = 2;
        while wall_type_named(types, &title) {
            title = c_text([base.as_slice(), format!(" {suffix}").as_bytes()].concat());
            suffix += 1;
        }
        candidate.edit().unset(c"id");
        candidate.edit().set_text(c"name", &title);
        Some(Self::Append(candidate))
    }

    fn apply(self, mut drawing: PlanEdit<'_>, original: Option<i32>) -> Option<i32> {
        match self {
            Self::Unchanged => original,
            Self::Existing(index) => Some(index),
            Self::Append(candidate) => {
                let index = drawing.view().field(c"wallTypes").count();
                let mut new_type = drawing.append_entity(c"wallTypes", None);
                if new_type.view().is_null() {
                    return None;
                }
                new_type.merge(candidate);
                Some(index)
            }
        }
    }
}

/// Return a row in the same drawing. The source row is never modified.
pub(crate) fn resize_wall_type(drawing: PlanEdit<'_>, index: i32, width: f64) -> Option<i32> {
    let original = drawing.view().field(c"wallTypes").at(index);
    if original.is_null() {
        return None;
    }
    WallSizing::prepare(drawing.view(), original, width)?.apply(drawing, Some(index))
}

/// # Safety
/// The drawing must be exclusively editable. The input type may be one
/// of its rows or a separate readable object. The result is borrowed.
#[no_mangle]
pub unsafe extern "C" fn sized_wall_type(p: *mut Json, type_: *mut Json, width: f64) -> *mut Json {
    let Some(sizing) =
        (unsafe { WallSizing::prepare(PlanRef::from_raw(p), PlanRef::from_raw(type_), width) })
    else {
        return null_mut();
    };
    if matches!(sizing, WallSizing::Unchanged) {
        return type_;
    }
    // No input view survives the append, even if the type belongs to p.
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    match sizing.apply(drawing.reborrow(), None) {
        Some(row) => drawing.field(c"wallTypes").at(row).as_mut_ptr(),
        None => null_mut(),
    }
}

#[test]
fn resizing_wall_layers_checks_indices_and_reuses_a_match_even_at_capacity() {
    let mut plan = json::Owned::from_bytes(br#"{"wallTypes":[{"id":"a","main":1,"name":"Brick (6)","layers":[{"thickness":1},{"thickness":5}]}]}"#).unwrap();
    assert_eq!(resize_wall_type(plan.edit(), -1, 7.), None);
    assert_eq!(resize_wall_type(plan.edit(), 0, f64::INFINITY), Some(0));
    assert_eq!(resize_wall_type(plan.edit(), 0, 6.), Some(0));
    assert_eq!(resize_wall_type(plan.edit(), 0, 7.), Some(1));
    let rows = plan.view().field(c"wallTypes");
    assert_eq!(wall_width(rows.at(0)), 6.);
    assert_eq!(wall_width(rows.at(1)), 7.);
    assert_eq!(rows.at(1).field(c"layers").at(0).num(c"thickness"), 1.);
    assert_ne!(rows.at(0).id(), rows.at(1).id());
    for _ in 2..MAX_WALL_TYPES {
        assert!(plan
            .edit()
            .field(c"wallTypes")
            .append_owned(json::Owned::empty_object()));
    }
    assert_eq!(resize_wall_type(plan.edit(), 0, 7.), Some(1));
    assert_eq!(resize_wall_type(plan.edit(), 0, 8.), None);
    assert_eq!(plan.view().field(c"wallTypes").count(), MAX_WALL_TYPES);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basement_and_floor_heights_stack_in_both_directions() {
        let doc = TestDoc::new(
            r#"{"levels":[{"kind":"basement","height":80},{"kind":"floor","height":100,"floorThickness":10},{"height":90,"floorThickness":8}]}"#,
        );
        let mut plan = unsafe { PlanEdit::from_raw(doc.0.plan) };
        stack_levels(&mut plan.field(c"levels"));
        let levels = plan.view().field(c"levels");
        assert_eq!(
            levels
                .children()
                .map(|l| l.num(c"elevation"))
                .collect::<Vec<_>>(),
            [-90.0, 0.0, 108.0]
        );
    }

    #[test]
    fn loading_plan_fills_missing_geometry_and_rejects_duplicate_floors() {
        let mut doc = TestDoc::new(
            r#"{"walls":[{"id":"w","a":{"x":1,"y":2},"b":{"x":2,"y":3}}],"roofPlanes":[{"baseA":{"x":5,"y":2},"up":{"x":0,"y":1}}]}"#,
        );
        let mut plan = unsafe { PlanEdit::from_raw(doc.0.plan) };
        assert!(prepare_settings(&mut plan, false));
        assert!(prepare_floors(&mut plan));
        assert!(prepare_entities(&mut plan));
        let wall = plan.view().field(c"walls").at(0);
        assert_eq!(wall.num(c"height"), 96.0);
        assert_eq!(wall.text(c"levelId"), c"L1");
        assert_eq!(
            plan.view().field(c"roofPlanes").at(0).point(c"baseB").x,
            6.0
        );
        assert_eq!(plan.view().text(c"activeLayerSet"), c"working");
        doc.set(r#"{"levels":[{"id":"x"},{"id":"x"}]}"#);
        let mut plan = unsafe { PlanEdit::from_raw(doc.0.plan) };
        assert!(prepare_settings(&mut plan, true));
        assert!(!prepare_floors(&mut plan));
    }

    #[test]
    fn cleanup_preserves_known_labels_and_removes_orphaned_schedules() {
        let doc = TestDoc::new(
            r#"{"levels":[{"id":"L1"},{"id":"L2"}],"livingAreaLabels":{"L1":{"text":"First"},"lost":{}},"planSchedules":[{"id":"s","scheduleId":"a","levelId":"L1","at":{"x":1,"y":2}},{"id":"other","scheduleId":"b","levelId":"lost","at":{"x":1,"y":2}}]}"#,
        );
        let mut plan = unsafe { PlanEdit::from_raw(doc.0.plan) };
        normalize_living_labels(&mut plan);
        normalize_schedules(&mut plan);
        let labels = plan.view().field(c"livingAreaLabels");
        assert_eq!(labels.count(), 2);
        assert_eq!(labels.field(c"L1").text(c"text"), c"First");
        assert_eq!(labels.field(c"L2").kind(), OBJECT);
        let rows = plan.view().field(c"planSchedules");
        assert_eq!(rows.count(), 1);
        assert_eq!(rows.at(0).num(c"size"), 6.0);
    }

    /// A document that skips plan migration, so each test controls its fields.
    struct TestDoc(Box<Document>);

    impl TestDoc {
        fn new(plan: &str) -> Self {
            // SAFETY: A zeroed document is the empty document.
            let mut doc = Self(Box::new(unsafe { zeroed() }));
            doc.0.max_undos = 50;
            doc.set(plan);
            unsafe {
                let plan = EncodedPlan::new(PlanRef::from_raw(doc.0.plan)).unwrap();
                let (step, display) = capture_fields(&mut doc.0, plan);
                doc.0.history[0] = step;
                doc.0.display = display;
            }
            doc
        }

        fn set(&mut self, plan: &str) {
            unsafe {
                drop(self.0.plan);
                self.0.plan = parse(plan.as_ptr().cast_mut().cast(), plan.len());
            }
            assert!(!self.0.plan.is_null(), "{plan}");
        }

        fn save(&mut self, plan: &str) {
            self.set(plan);
            unsafe { assert!(save_step(&raw mut *self.0, step_label(b"Edit"))) };
            self.check();
        }

        fn travel(&mut self, delta: i32) -> bool {
            let moved = unsafe { travel(&raw mut *self.0, delta) };
            self.check();
            moved
        }

        fn plan(&self) -> String {
            let plan = unsafe { EncodedPlan::new(PlanRef::from_raw(self.0.plan)) }.unwrap();
            String::from_utf8(plan.text.as_bytes().to_vec()).unwrap()
        }

        fn model(&self, step: usize) -> &[RetainedField] {
            unsafe { field_list(&self.0.history[step].data) }
        }

        /// Recount every reference and byte, and check which steps keep text.
        fn check(&self) {
            let doc = &self.0;
            let mut held: std::collections::HashMap<_, i32> = Default::default();
            let mut bytes = 0;
            let display = unsafe { field_list(&doc.display) };
            for list in (0..=doc.last as usize)
                .map(|i| self.model(i))
                .chain([display])
            {
                bytes += size_of_val(list);
                for f in list {
                    *held.entry(f).or_default() += 1;
                }
            }
            for (&f, &refs) in &held {
                assert_eq!(f.references(), refs);
                bytes += size_of::<HistoryField>() + f.text().len();
            }
            assert_eq!(doc.bytes, bytes);
            for (i, step) in doc.history.iter().enumerate() {
                assert_eq!(!step.json.is_null(), i == doc.current as usize);
                assert!(i <= doc.last as usize || step.data.n == 0);
            }
        }
    }

    impl Drop for TestDoc {
        fn drop(&mut self) {
            unsafe { release_doc(&raw mut *self.0) };
            assert_eq!(self.0.bytes, 0);
        }
    }

    fn label(text: &[i8]) -> &[u8] {
        unsafe { c_bytes(text.as_ptr()) }
    }

    #[test]
    fn save_text_outlives_history_replacement_and_checks_both_ends_of_the_cursor() {
        let mut doc = TestDoc::new(r#"{"n":1}"#);
        let image = unsafe { doc.0.committed_drawing() }.unwrap();
        assert_eq!(image.text.to_bytes(), br#"{"n":1}"#);
        assert_eq!(unsafe { doc.0.committed_size() }, 7);
        doc.save(r#"{"n":2}"#);
        assert_ne!(Some(image.position), HistoryPosition::read(&doc.0));
        let saved = (doc.0.current, doc.0.last);
        for (current, last) in [
            (0, -1),
            (1, 0),
            (0, MAX_UNDOS + 1),
            (-1, 1),
            (i32::MAX, i32::MAX),
        ] {
            doc.0.current = current;
            doc.0.last = last;
            assert!(unsafe { doc.0.committed_drawing() }.is_none());
            assert_eq!(unsafe { doc.0.committed_size() }, 0);
        }
        (doc.0.current, doc.0.last) = saved;
        std::mem::drop(doc);
        assert_eq!(image.text.to_bytes(), br#"{"n":1}"#);
    }

    #[test]
    fn abandoned_capture_releases_shared_and_private_references() {
        let doc = TestDoc::new(r#"{"walls":[1],"rendering":{}}"#);
        let old = doc.model(0);
        let view = unsafe { field_list(&doc.0.display) };
        let saved = doc.0.bytes;
        let edited = json::Owned::from_bytes(br#"{"new":1,"walls":[1],"rendering":{}}"#).unwrap();
        let plan = EncodedPlan::new(edited.view()).unwrap();
        {
            let (model, display, charge) = collect_fields(edited.view(), &plan, old, view);
            assert_eq!(model.new[1], old[0]);
            assert_eq!(display.new[0], view[0]);
            assert_eq!(old[0].references(), 2);
            assert_eq!(view[0].references(), 2);
            assert_eq!(
                charge,
                3 * size_of::<*mut HistoryField>() + size_of::<HistoryField>() + 7
            );
            assert_eq!(doc.0.bytes, saved);
        }
        assert_eq!(old[0].references(), 1);
        assert_eq!(view[0].references(), 1);
        doc.check();
    }

    #[test]
    fn undo_list_owns_bounded_captions_and_detects_shifted_rows() {
        let mut doc = TestDoc::new(r#"{"walls":[]}"#);
        doc.0.history[0].label = step_label(b"Start");
        doc.save(r#"{"walls":[1]}"#);
        doc.0.history[1].time_label = time_label(0, 1, 2);
        let history = HistoryList::read(&doc.0).unwrap();
        let position = history.position;
        assert_eq!(position.delta_to(0), Some(-1));
        assert_eq!(position.delta_to(1), None);
        assert_eq!(position.delta_to(i32::MIN), None);
        assert_eq!(position.delta_to(i32::MAX), None);
        assert_eq!(history.entries[0].label.as_c_str(), c"0.   Start (saved)");
        assert_eq!(
            history.entries[1].label.as_c_str(),
            c"Current: 1. 00:01:02  Edit"
        );
        unsafe { history_limit(&raw mut *doc.0, 0) };
        assert_ne!(HistoryPosition::read(&doc.0), Some(position));
        doc.0.history[0].label = [1; 128];
        doc.0.history[0].time_label = [1; 12];
        let new = HistoryList::read(&doc.0).unwrap();
        assert_eq!(new.entries[0].label.as_c_str(), c"Current: 0.   ");
        std::mem::drop(doc);
        assert_eq!(
            history.entries[1].label.as_c_str(),
            c"Current: 1. 00:01:02  Edit"
        );
    }

    #[test]
    fn retained_field_outlives_the_document_and_keeps_its_stamp() {
        let doc = TestDoc::new(r#"{"walls":[1]}"#);
        let field = doc.model(0)[0].clone();
        let stamp = field.header().drawing_stamp;
        assert_ne!(stamp, 0);
        // The document counts shared allocations once and only the final
        // owner pays for this field. Account for the external test handle.
        let allocation = field.bytes();
        let mut doc = doc;
        unsafe { release_doc(&raw mut *doc.0) };
        assert_eq!(doc.0.bytes, 0);
        assert_eq!(field.references(), 1);
        assert_eq!(field.header().drawing_stamp, stamp);
        assert_eq!(field.text(), br#""walls":[1]"#);
        assert_eq!(allocation, size_of::<HistoryField>() + field.text().len());
    }

    #[test]
    fn corrupt_navigation_cannot_index_or_trim_history() {
        let mut doc = TestDoc::new(r#"{"walls":[1]}"#);
        doc.save(r#"{"walls":[2]}"#);
        let bytes = doc.0.bytes;
        for (current, last) in [(i32::MIN, 1), (2, 1), (1, i32::MAX), (0, -1), (101, 101)] {
            doc.0.current = current;
            doc.0.last = last;
            let d = &raw mut *doc.0;
            // SAFETY: only navigation indices have changed. Ownership
            // of every snapshot and both allocated lists is intact.
            unsafe {
                assert!(!travel(d, 0));
                assert!(!travel(d, i32::MIN));
                assert!(!travel(d, i32::MAX));
                assert!(!save_step(d, step_label(b"invalid")));
                assert_eq!(drawing_revision(d), 0);
                assert!(saved_walls(d).is_null());
                history_limit(d, 0);
                mark_saved(d);
                assert!(!dirty(d));
            }
            assert_eq!(
                (doc.0.current, doc.0.last, doc.0.bytes, doc.0.max_undos),
                (current, last, bytes, 50)
            );
        }
        // Drop must still release every snapshot with an invalid cursor.
    }

    #[test]
    fn unchanged_fields_are_shared_between_steps() {
        let mut doc = TestDoc::new(r#"{"walls":[1],"objects":[2]}"#);
        doc.save(r#"{"walls":[1],"dimensions":[4],"objects":[2]}"#);
        doc.save(r#"{"walls":[3],"dimensions":[4],"objects":[2]}"#);
        assert_eq!(doc.model(0)[0], doc.model(1)[0]);
        assert_eq!(doc.model(0)[1], doc.model(2)[2]);
        assert_ne!(doc.model(1)[0], doc.model(2)[0]);
        // Saving the same plan again adds nothing.
        let revision = doc.0.revision;
        doc.save(r#"{"walls":[3],"dimensions":[4],"objects":[2]}"#);
        assert_eq!((doc.0.last, doc.0.revision), (2, revision));
    }

    #[test]
    fn undo_and_redo_restore_the_model_but_keep_the_display() {
        let mut doc = TestDoc::new(r#"{"walls":[1],"layers3d":{"a":true}}"#);
        unsafe { mark_saved(&raw mut *doc.0) };
        doc.save(r#"{"walls":[2],"layers3d":{"a":true}}"#);
        assert!(unsafe { dirty(&raw mut *doc.0) });
        assert!(doc.travel(-1));
        assert!(!unsafe { dirty(&raw mut *doc.0) });
        // A display change is not a step, but it still needs saving.
        doc.save(r#"{"walls":[1],"layers3d":{"a":false}}"#);
        assert_eq!((doc.0.current, doc.0.last), (0, 1));
        assert!(unsafe { dirty(&raw mut *doc.0) });
        assert!(doc.travel(1));
        assert_eq!(doc.plan(), r#"{"walls":[2],"layers3d":{"a":false}}"#);
        assert!(!doc.travel(1) && !doc.travel(-2) && !doc.travel(i32::MIN));
        // Travelling nowhere discards unsaved edits.
        doc.set(r#"{"walls":[9]}"#);
        assert!(doc.travel(0));
        assert_eq!(doc.plan(), r#"{"walls":[2],"layers3d":{"a":false}}"#);
    }

    #[test]
    fn an_edit_after_undo_replaces_the_redo_steps() {
        let mut doc = TestDoc::new(r#"{"walls":[0]}"#);
        for i in 1..4 {
            doc.save(&format!(r#"{{"walls":[{i}]}}"#));
        }
        assert!(doc.travel(-2));
        doc.save(r#"{"walls":[7]}"#);
        assert_eq!((doc.0.current, doc.0.last), (2, 2));
        assert!(doc.travel(-1));
        assert_eq!(doc.plan(), r#"{"walls":[1]}"#);
    }

    #[test]
    fn history_keeps_the_newest_steps_within_its_limits() {
        let mut doc = TestDoc::new(r#"{"walls":[0]}"#);
        unsafe { history_limit(&raw mut *doc.0, i32::MAX) };
        for i in 1..=120 {
            doc.save(&format!(r#"{{"walls":[{i}]}}"#));
        }
        assert_eq!((doc.0.current, doc.0.last), (100, 100));
        assert!(doc.travel(-100));
        assert_eq!(doc.plan(), r#"{"walls":[20]}"#);
        // With nothing left to undo, redo steps go first.
        unsafe { history_limit(&raw mut *doc.0, 3) };
        doc.check();
        assert_eq!((doc.0.current, doc.0.last), (0, 3));
        unsafe { history_limit(&raw mut *doc.0, -5) };
        doc.check();
        assert_eq!((doc.0.last, doc.0.max_undos), (0, 0));
    }

    #[test]
    fn history_drops_old_steps_over_the_byte_limit() {
        let plan = |c: &str| format!(r#"{{"notes":"{}"}}"#, c.repeat(20 * 1024 * 1024));
        let mut doc = TestDoc::new(&plan("a"));
        for c in ["b", "c", "d"] {
            doc.save(&plan(c));
        }
        assert_eq!((doc.0.current, doc.0.last), (2, 2));
        assert!(doc.0.bytes <= HISTORY_BYTES);
        assert!(doc.travel(-2));
        assert!(doc.plan() == plan("b"));
    }

    #[test]
    fn drawing_revision_ignores_sheets_and_survives_undo() {
        let revision = |doc: &mut TestDoc| unsafe { drawing_revision(&raw mut *doc.0) };
        let style = |doc: &mut TestDoc| unsafe { layer_style_revision(&raw mut *doc.0) };
        let mut doc = TestDoc::new(r#"{"walls":[1],"layout":{"n":1},"layers3d":{}}"#);
        let (first, first_style) = (revision(&mut doc), style(&mut doc));
        doc.save(r#"{"walls":[1],"layout":{"n":2},"layers3d":{}}"#);
        assert_eq!(revision(&mut doc), first);
        doc.save(r#"{"walls":[2],"layout":{"n":2},"layers3d":{}}"#);
        assert_ne!(revision(&mut doc), first);
        assert!(doc.travel(-1));
        assert_eq!(revision(&mut doc), first);
        doc.save(r#"{"walls":[1],"layout":{"n":2},"layers3d":{"a":true}}"#);
        assert_ne!(revision(&mut doc), first);
        assert_eq!(style(&mut doc), first_style);
    }

    #[test]
    fn saved_walls_come_from_the_current_step() {
        let mut doc = TestDoc::new(r#"{"wallTypes":[8],"walls":[1,2]}"#);
        doc.set(r#"{"walls":[]}"#);
        unsafe {
            let walls = saved_walls(&raw mut *doc.0);
            assert_eq!((count(walls), (*at(walls, 1)).number), (2, 2.0));
            drop(walls);
        }
        let mut bare = TestDoc::new(r#"{"wallTypes":[8]}"#);
        assert!(unsafe { saved_walls(&raw mut *bare.0) }.is_null());
    }

    #[test]
    fn step_labels_have_a_default_and_fit_their_storage() {
        assert_eq!(label(&step_label(b"")), b"Edit plan");
        assert_eq!(label(&step_label(b"Move wall")), b"Move wall");
        assert_eq!(label(&step_label(&[b'x'; 300])), [b'x'; 127]);
        assert_eq!(label(&time_label(7, 5, 9)), b"07:05:09");
        assert_eq!(label(&current_time_label()).len(), 8);
    }

    #[test]
    fn nearby_fields_are_checked_closest_first() {
        assert_eq!(nearby(5, 9).collect::<Vec<_>>(), [5, 6, 4, 7, 3]);
        assert_eq!(nearby(0, 2).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(nearby(3, 2).collect::<Vec<_>>(), [1]);
        assert_eq!(nearby(0, 0).count(), 0);
    }

    #[test]
    fn objects_join_fields_up_to_the_plan_limit() {
        assert_eq!(object_size([].into_iter()), Some(2));
        assert_eq!(object_size([5, 7].into_iter()), Some(15));
        assert_eq!(object_size([PLAN_BYTES - 2].into_iter()), Some(PLAN_BYTES));
        assert_eq!(object_size([PLAN_BYTES - 2, 0].into_iter()), None);
        assert_eq!(object_size([usize::MAX].into_iter()), None);
        let empty = assemble_fields(&[], &[]).unwrap();
        assert_eq!(empty.as_bytes(), b"{}");
    }

    #[test]
    fn insertion_detaches_native_inputs_before_replacing_a_divider() {
        let mut plan=json::Owned::from_bytes(br#"{
            "levels":[{"id":"L","height":108}],
            "walls":[{"id":"old","levelId":"L","kind":"divider","a":{"x":0},"b":{"x":240},
                "newKind":"wall","options":{"id":"ignore","typeId":"stone","height":86,"heightB":132}}],
            "objectLayers":{"wall:old":"hidden"}
        }"#).unwrap();
        let divider = plan.view().field(c"walls").at(0);
        let level = divider.text(c"levelId").as_ptr().cast_mut();
        let kind = divider.text(c"newKind").as_ptr().cast_mut();
        let options = divider.field(c"options").as_ptr().cast_mut();
        // SAFETY: all three borrowed inputs are live at entry, inside
        // the sole divider which placement is expected to remove.
        let result = unsafe {
            wall_insert(
                plan.as_mut_ptr(),
                level,
                v(0., 0.),
                v(240., 0.),
                6.,
                kind,
                options,
                true,
            )
        };
        let walls = plan.view().field(c"walls");
        assert_eq!(walls.count(), 1);
        let row = walls.resolve_child(result);
        assert!(!row.is_null() && row.id() != c"old" && row.id() != c"ignore");
        assert!(row.is(c"levelId", c"L") && row.is(c"typeId", c"stone"));
        assert_eq!(row.num(c"height"), 86.);
        assert_eq!(row.num(c"heightB"), 132.);
        assert!(!row.has(c"kind"));
        assert!(!plan.view().field(c"objectLayers").has(c"wall:old"));
    }

    #[test]
    fn wall_insertion_checks_geometry_and_preserves_import_overlap_rules() {
        let mut p =
            json::Owned::from_bytes(br#"{"levels":[{"id":"L","height":100}],"walls":[]}"#).unwrap();
        let add = WallSpec::new(c"L", c"wall", 6.);
        let a = v(0., 0.);
        let b = v(100., 0.);
        let c = v(200., 0.);
        assert!(add.insert(&mut p.edit(), a, v(f64::NAN, 0.)).is_none());
        assert!(WallSpec::new(c"L", c"wall", f64::INFINITY)
            .insert(&mut p.edit(), a, b)
            .is_none());
        assert!(WallSpec::new(c"missing", c"wall", 6.)
            .insert(&mut p.edit(), a, b)
            .is_none());
        assert_eq!(add.import(&mut p.edit(), a, b), Some(0));
        assert_eq!(add.import(&mut p.edit(), b, c), Some(1));
        assert_eq!(add.import(&mut p.edit(), a, c), None);
        assert_eq!(add.insert(&mut p.edit(), a, c), Some(1));
        assert_eq!(p.view().field(c"walls").count(), 2);
        let before = p.view().stamp(0);
        // SAFETY: a null length output cannot receive the allocation.
        let spans = unsafe {
            wall_spans(
                p.as_mut_ptr(),
                c"L".as_ptr().cast_mut(),
                v(50., -20.),
                v(50., 20.),
                false,
                null_mut(),
                null_mut(),
            )
        };
        assert!(spans.is_null());
        assert_eq!(p.view().stamp(0), before);
        let (spans, cover) = uncovered_spans(&mut p.edit(), c"L", v(50., -20.), v(50., 20.), false);
        assert!(cover.is_none());
        assert_eq!(
            spans.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>(),
            [(0., 20.), (20., 40.)]
        );
        assert_eq!(p.view().field(c"walls").count(), 3);
    }

    #[test]
    fn rejected_wall_joins_leave_materials_anchors_and_both_rows_untouched() {
        let mut plan=json::Owned::from_bytes(br#"{
            "walls":[{"id":"A","levelId":"L","height":96,"a":{"x":0},"b":{"x":120}},{"id":"B","levelId":"L","height":96,"a":{"x":120},"b":{"x":260}}],
            "dimensions":[{"a":{"x":120},"b":{"x":260},"anchors":[{"k":"wend","w":"B","end":"a"}]}],
            "materials":{"A:left":"blue","B:left":"blue","A:right":"red","B:right":"yellow"}
        }"#).unwrap();
        let mut detached = plan.view().field(c"walls").at(1).duplicate().unwrap();
        let a = plan.view().field(c"walls").at(0).as_ptr().cast_mut();
        let stamp = plan.view().stamp(0);
        // SAFETY: the candidate belongs to an independent draft.
        assert!(!unsafe { join_wall(plan.as_mut_ptr(), a, detached.as_mut_ptr()) });
        for (i, j) in [(0, 1), (1, 0), (-1, 0), (0, 2), (0, 0)] {
            assert_eq!(join_wall_rows(&mut plan.edit(), i, j), None);
            assert_eq!(plan.view().stamp(0), stamp);
        }
        plan.edit().field(c"materials").set_text(c"B:right", c"red");
        assert_eq!(join_wall_rows(&mut plan.edit(), 1, 0), Some(0));
        let p = plan.view();
        let walls = p.field(c"walls");
        assert_eq!(walls.count(), 1);
        let survivor = walls.at(0);
        assert_eq!(survivor.id(), c"B");
        assert_eq!(survivor.point(c"a").x, 0.);
        assert_eq!(survivor.point(c"b").x, 260.);
        let materials = p.field(c"materials");
        assert_eq!(materials.count(), 2);
        assert!(materials.is(c"B:left", c"blue") && materials.is(c"B:right", c"red"));
        let anchor = p.field(c"dimensions").at(0).field(c"anchors").at(0);
        assert!(anchor.is(c"w", c"B") && anchor.is(c"k", c"wpt") && !anchor.has(c"end"));
        assert_eq!(anchor.num(c"s"), 120.);
    }

    #[test]
    fn reversed_opening_parts_parse_complete_indices_and_preserve_unrelated_keys() {
        let key = |name: &CStr| reversed_part_key(name, c"op", 3);
        assert_eq!(key(c"op:c0:glass").unwrap().as_c_str(), c"op:c2:glass");
        assert_eq!(
            key(c"op:c +1:side:edge").unwrap().as_c_str(),
            c"op:c1:side:edge"
        );
        assert_eq!(key(c"op:c0002:").unwrap().as_c_str(), c"op:c0:");
        for invalid in [
            c"x",
            c"op:c0",
            c"op:c1x:glass",
            c"op:c-1:glass",
            c"op:c3:glass",
            c"op:c:glass",
            c"other:c1:glass",
            c"op:c99999999999999:glass",
        ] {
            assert!(key(invalid).is_none());
        }
    }

    #[test]
    fn absorbing_a_reversed_duplicate_keeps_the_original_host_layers_and_openings() {
        let mut plan=json::Owned::from_bytes(br#"{
            "walls":[{"id":"a","levelId":"L","a":{"x":0},"b":{"x":200}},{"id":"b","levelId":"L","a":{"x":200},"b":{"x":0}},{"id":"c","levelId":"U","a":{"x":200},"b":{"x":0}}],
            "objectLayers":{"wall:b":"custom"},
            "materials":{"a:left":"keep","b:left":"move","b:right":"ignored","op:c0:face":"green","op:c1:face":"red","b2:other":"safe"},
            "openings":[{"wallId":"b","id":"op","offset":63,"width":50,"swingRight":true,"mulled":{"components":[{"x":0,"width":20},{"x":25,"width":25}]}}],
            "cornerTrims":[{"wallId":"b","end":"a","side":"left"}],
            "roofPlanes":[{"returnOf":"b","clipWalls":["a","u","b"]}]
        }"#).unwrap();
        remove_duplicate_walls(plan.edit());
        let p = plan.view();
        assert_eq!(p.field(c"walls").count(), 2);
        assert_eq!(p.field(c"walls").at(1).id(), c"c");
        let item = p.field(c"openings").at(0);
        assert!(item.is(c"wallId", c"a") && item.flag(c"hingeAtB") && !item.has(c"swingRight"));
        assert_eq!(item.num(c"offset"), 137.);
        assert_eq!(
            item.field(c"mulled").field(c"components").at(1).num(c"x"),
            30.
        );
        let materials = p.field(c"materials");
        assert_eq!(materials.count(), 5);
        for (key, value) in [
            (c"a:left", c"keep"),
            (c"a:right", c"move"),
            (c"op:c0:face", c"red"),
            (c"op:c1:face", c"green"),
            (c"b2:other", c"safe"),
        ] {
            assert!(materials.is(key, value));
        }
        let trim = p.field(c"cornerTrims").at(0);
        assert!(trim.is(c"wallId", c"a") && trim.is(c"end", c"b") && trim.is(c"side", c"right"));
        let roof = p.field(c"roofPlanes").at(0);
        assert!(roof.is(c"returnOf", c"a"));
        let clips = roof.field(c"clipWalls");
        assert_eq!(clips.count(), 2);
        assert_eq!(clips.at(1).as_text(), c"a");
        let layers = p.field(c"objectLayers");
        assert_eq!(layers.count(), 1);
        assert!(layers.is(c"wall:a", c"custom"));
    }

    #[test]
    fn wall_cuts_check_membership_and_leave_drafts_and_blocked_openings_alone() {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "walls":[{"id":"a","a":{"x":0,"y":0},"b":{"x":100,"y":0}}],
            "openings":[{"wallId":"a","offset":50,"width":24}]
        }"#,
        )
        .unwrap();
        let mut detached = plan.view().field(c"walls").at(0).duplicate().unwrap();
        let before = plan.view().stamp(0);
        let copy = detached.view().stamp(0);
        // SAFETY: both trees are live and independent. A draft is not a wall in this drawing.
        assert!(!unsafe { split_wall(plan.as_mut_ptr(), detached.as_mut_ptr(), v(20., 0.)) });
        for (i, p) in [
            (-1, v(25., 0.)),
            (1, v(25., 0.)),
            (0, v(60., 1.)),
            (0, v(100., 20.)),
            (0, v(f64::NAN, 0.)),
        ] {
            assert!(!cut_wall(&mut plan.edit(), i, p));
        }
        assert_eq!(plan.view().stamp(0), before);
        assert_eq!(detached.view().stamp(0), copy);
    }

    #[test]
    fn split_keeps_slope_materials_and_end_references_with_their_half() {
        let mut plan=json::Owned::from_bytes(br#"{
            "walls":[{"id":"w","levelId":"L","height":100,"heightB":140,"a":{"x":0,"y":0},"b":{"x":200,"y":0},"ifcGuid":"keep","retainFraming":true}],
            "objectLayers":{"wall:w":"custom"},
            "materials":{"w:left@outside":"blue","w:right@old":"red","r:body":"green"},
            "openings":[{"wallId":"w","offset":160,"width":24}],
            "wallRegions":[{"id":"r","wallId":"w","s0":25,"s1":120}],
            "cornerTrims":[{"wallId":"w","end":"a"},{"wallId":"w","end":"b"}]
        }"#).unwrap();
        assert!(cut_wall(&mut plan.edit(), 0, v(50., 5.)));
        let p = plan.view();
        let a = p.field(c"walls").at(0);
        let b = p.field(c"walls").at(1);
        assert_eq!(a.text(c"ifcGuid"), c"keep");
        assert!(!b.has(c"ifcGuid") && b.flag(c"retainFraming"));
        assert_eq!(a.num(c"heightB"), 110.);
        assert_eq!(b.num(c"height"), 110.);
        assert_eq!(b.num(c"heightB"), 140.);
        assert_eq!(assigned_layer(p, c"walls", b, None), Some(c"custom"));
        assert!(p.field(c"cornerTrims").at(0).is(c"wallId", a.id()));
        assert!(p.field(c"cornerTrims").at(1).is(c"wallId", b.id()));
        let op = p.field(c"openings").at(0);
        assert!(op.is(c"wallId", b.id()));
        assert_eq!(op.num(c"offset"), 110.);
        let regions = p.field(c"wallRegions");
        assert_eq!(regions.at(0).num(c"s1"), 50.);
        assert_eq!(regions.at(1).num(c"s0"), 0.);
        assert_eq!(regions.at(1).num(c"s1"), 70.);
        assert!(regions.at(1).is(c"wallId", b.id()));
        let paint = p.field(c"materials");
        assert_eq!(paint.count(), 4);
        for wall in [a, b] {
            let key = binding_key(&[wall.id().to_bytes(), b":left"]).unwrap();
            assert_eq!(paint.text(&key), c"blue");
        }
        let key = binding_key(&[regions.at(1).id().to_bytes(), b":body"]).unwrap();
        assert_eq!(paint.text(&key), c"green");
    }

    #[test]
    fn new_walls_fill_only_the_uncovered_stretches() {
        let spans = |cuts: &[WallCut]| {
            let mut all = vec![WallCut::default(), WallCut::new(100.0, 0)];
            all.extend(cuts);
            open_stretches(all)
                .iter()
                .map(|s| (s.start, s.end))
                .collect::<Vec<_>>()
        };
        let touch = |pos, side| WallCut {
            side,
            ..WallCut::new(pos, 0)
        };
        assert_eq!(spans(&[]), [(0.0, 100.0)]);
        assert_eq!(
            spans(&[
                WallCut::new(60.0, -1),
                WallCut::new(20.0, 1),
                WallCut::new(30.0, 1),
                WallCut::new(40.0, -1),
            ]),
            [(0.0, 20.0), (60.0, 100.0)]
        );
        assert_eq!(spans(&[touch(50.0, 1)]), [(0.0, 100.0)]);
        assert_eq!(
            spans(&[touch(50.0, 1), touch(50.0, -1)]),
            [(0.0, 50.0), (50.0, 100.0)]
        );
    }

    #[test]
    fn opening_limits_use_the_same_floor_and_the_lower_side_of_a_slope() {
        let mut drawing=json::Owned::from_bytes(br#"{
            "walls":[{"id":"w","levelId":"L","height":60,"heightB":120,"thickness":6,"a":{},"b":{"x":240}},
                {"levelId":"L","a":{"x":140},"b":{"x":140,"y":30}},
                {"levelId":"other","a":{"x":100},"b":{"x":100,"y":60}}],
            "openings":[{"id":"door","width":24,"height":80,"wallId":"w","offset":106},
                {"id":"other","width":24,"height":70,"wallId":"w","offset":192}]
        }"#).unwrap();
        let p = drawing.view();
        let w = p.field(c"walls").at(0);
        let door = p.field(c"openings").at(0);
        assert_eq!(wall_stretch_at(p, w, 100.), (0., 140.));
        assert_eq!(opening_range(p, w, 150.), (144., 236.));
        assert_eq!(opening_position(p, w, door, 40.).unwrap().offset, 92.);
        let fit = opening_position(p, w, door, 194.).unwrap();
        assert_eq!(fit.offset, 218.);
        assert_eq!(door.num(c"offset"), 106.);
        assert!(opening_position(p, w, door, f64::NAN).is_none());
        fit.apply(drawing.edit().field(c"openings").at(0));
        assert_eq!(drawing.view().field(c"openings").at(0).num(c"offset"), 218.);
    }

    #[test]
    fn a_detached_wall_or_opening_cannot_overwrite_a_saved_row() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
            "walls":[{"id":"w","height":96,"b":{"x":160}}],
            "openings":[{"id":"door","width":30,"height":80,"wallId":"w","offset":70}]
        }"#,
        )
        .unwrap();
        let p = drawing.view();
        let original = p.stamp(0);
        let w = p.field(c"walls").at(0).as_ptr().cast_mut();
        let o = p.field(c"openings").at(0).as_ptr().cast_mut();
        let mut clone = p.duplicate().unwrap();
        let other = clone.as_mut_ptr();
        assert!(!position_saved_opening(drawing.edit(), other, o, 80.));
        assert!(!position_saved_opening(drawing.edit(), w, other, 80.));
        assert_eq!(drawing.view().stamp(0), original);
    }

    #[test]
    fn openings_take_the_nearest_gap() {
        let blocked = || {
            vec![
                Interval { lo: 60.0, hi: 80.0 },
                Interval { lo: 20.0, hi: 40.0 },
            ]
        };
        assert_eq!(nearest_gap(50.0, 0.0, 100.0, blocked()), Some(50.0));
        assert_eq!(nearest_gap(25.0, 0.0, 100.0, blocked()), Some(20.0));
        assert_eq!(nearest_gap(75.0, 0.0, 100.0, blocked()), Some(80.0));
        assert_eq!(nearest_gap(75.0, 65.0, 75.0, blocked()), None);
    }

    #[test]
    fn clearing_a_run_keeps_other_layer_types_with_the_same_identifier() {
        let mut plan=json::Owned::from_bytes(br#"{
            "mepRuns":[{"id":"a:b"}],"walls":[{"id":"a:b"}],
            "objectLayers":{"run:a:b":"pipes","wall:a:b":"walls","mepRun:a:b":"old","mepRuns:a:b":"other","run:a:bc":"kept"},
            "materials":{"a:b:body":"red","a:b:c0:body":"blue","a:b2:body":"green","w:left@a:b":"room"}}"#).unwrap();
        let run = plan.view().field(c"mepRuns").at(0);
        assert_eq!(
            assigned_layer(plan.view(), c"mepRuns", run, None),
            Some(c"pipes")
        );
        let stamp = plan.view().stamp(0);
        clear_row_bindings(&mut plan.edit(), c"mepRuns", 2);
        assert_eq!(plan.view().stamp(0), stamp);
        clear_row_bindings(&mut plan.edit(), c"mepRuns", 0);
        let layers = plan.view().field(c"objectLayers");
        assert_eq!(layers.count(), 2);
        assert_eq!(layers.text(c"wall:a:b"), c"walls");
        assert_eq!(layers.text(c"run:a:bc"), c"kept");
        assert_eq!(plan.view().field(c"materials").count(), 2);
        assert_eq!(
            plan.view().field(c"materials").text(c"a:b:c0:body"),
            c"blue"
        );
    }

    #[test]
    fn pruning_resolves_user_layers_and_preserves_automatic_room_references() {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "userLayers":[{"id":"plan:1"}],"objects":[{"id":"1"},{"id":"2"}],
            "objectLayers":{"object:1":"user:plan:1","object:2":"user:gone","wall:1":"exterior",
            "room-label:auto:4":"text","room:auto:4":"rooms","wall:":"invalid","bad":"invalid"}}"#,
        )
        .unwrap();
        prune_layers(plan.edit());
        assert_eq!(plan.view().field(c"objectLayers").count(), 3);
        let room = json::Owned::from_bytes(br#"{"id":"auto:4"}"#).unwrap();
        assert_eq!(
            assigned_layer(plan.view(), c"roomTags", room.view(), Some(c"room-dims")),
            Some(c"text")
        );
        assert_eq!(
            assigned_layer(plan.view(), c"roomTags", room.view(), Some(c"floors")),
            Some(c"rooms")
        );
    }

    #[test]
    fn finish_keys_belong_to_one_owner() {
        assert_eq!(slot_of(b"w1:left@room:2", b"w1"), Some(&b"left@room:2"[..]));
        assert_eq!(slot_of(b"w1:c0:glass", b"w1"), None);
        assert_eq!(slot_of(b"w12:left", b"w1"), None);
        assert_eq!(slot_of(b":left", b""), None);
        assert_eq!(opposite_slot(b"left@a").unwrap().concat(), b"right@a");
        assert_eq!(
            opposite_slot(b"lower-right").unwrap().concat(),
            b"lower-left"
        );
        assert!(opposite_slot(b"cap").is_none());
        assert!(binding_key(&[&[b'x'; KEY_BYTES - 1]]).is_some());
        assert!(binding_key(&[&[b'x'; KEY_BYTES]]).is_none());
    }

    #[test]
    fn outlines_reject_crossed_edges_and_short_sides() {
        let ring =
            |points: &[(f64, f64)]| -> Vec<V> { points.iter().map(|&(x, y)| v(x, y)).collect() };
        let square = ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        assert_eq!(outline_area(&square), 16.0);
        assert!(simple_outline(&square));
        assert!(!simple_outline(&square[..2]));
        assert!(!simple_outline(&ring(&[
            (0.0, 0.0),
            (9.0, 0.0),
            (9.0, 9.0),
            (4.0, -3.0),
            (0.0, 9.0),
        ])));
        let mut flags = [false; 3];
        mark_edges(&mut flags, [1.0, 1.0, 0.5, -1.0, 3.0, f64::NAN].into_iter());
        assert_eq!(flags, [false, true, false]);
    }

    #[test]
    fn level_and_wall_type_names_keep_custom_text() {
        assert!(numbered_floor(b"Floor 12"));
        assert!(!numbered_floor(b"Floor ") && !numbered_floor(b"Floor 2 plan"));
        assert_eq!(wall_type_root(b"Brick (8\")"), b"Brick");
        assert_eq!(wall_type_root(b"(8\")"), b"(8\")");
        assert_eq!(wall_type_root(b"Brick (old) veneer"), b"Brick (old) veneer");
    }

    #[test]
    fn the_wall_grid_finds_rounded_neighbors_in_either_direction() {
        let mut grid = WallGrid::new(3);
        let (a, b) = (v(0.0, 0.0), v(10.0, 0.0));
        grid.insert(0, WallGrid::cell(a, b));
        grid.insert(2, WallGrid::cell(a, b));
        let near = WallGrid::cell(v(10.0, -0.1), v(-0.1, 0.0));
        assert_eq!(grid.nearby(near).collect::<Vec<_>>(), [2, 0]);
        assert!(same_run(a, b, v(10.0, -0.1), v(-0.1, 0.0)));
        assert!(!same_run(a, b, a, v(11.0, 0.0)));
    }
}

#[test]
fn erase_finds_attached_items_before_removing_any_slot() {
    let lib = json::Owned::from_bytes(
        br#"{"items":{"sink":{"special":"counter"}},"cabinets":{"types":{"base":{}}}}"#,
    )
    .unwrap();
    let mut drawing=json::Owned::from_bytes(br#"{
        "objects":[
            {"id":"sink1","catalogId":"sink","host":{"id":"base"},"levelId":"a"},
            {"id":"keep","catalogId":"sink","host":{"id":"base"},"levelId":"b"},
            {"id":"base","catalogId":"base","levelId":"a"},
            {"id":"sink2","catalogId":"sink","host":{"id":"base"},"levelId":"a"}
        ],
        "materials":{"sink2:finish":"red","base:body":"oak","keep:body":"green"},
        "objectLayers":{"objects:sink1":"x","wires:w1":"x","objects:keep":"y"},
        "wires":[{"id":"w1","from":"sink1","to":"keep"},{"id":"w2","from":"keep","to":"base"},{"id":"w3","from":"keep","to":"other"}]
    }"#).unwrap();
    let child = drawing.view().field(c"objects").at(0).as_ptr().cast_mut();
    assert!(erase_row(lib.view(), &mut drawing.edit(), c"objects", 2));
    assert!(stored_location(drawing.view(), child).is_none());
    for (group, id) in [(c"objects", c"keep"), (c"wires", c"w3")] {
        let rows = drawing.view().field(group);
        assert_eq!(rows.count(), 1);
        assert_eq!(rows.at(0).id(), id);
    }
    assert_eq!(drawing.view().field(c"objectLayers").count(), 1);
    assert_eq!(drawing.view().field(c"materials").count(), 1);
}

#[test]
fn an_already_removed_identity_cannot_erase_another_row() {
    let mut drawing=json::Owned::from_bytes(br#"{"walls":[{"id":"a"},{"id":"b"}],"wallRegions":[{"wallId":"a"}],"openings":[{"id":"o","wallId":"a"},{"id":"p","wallId":"b"}]}"#).unwrap();
    let wall = drawing.view().field(c"walls").at(0).as_ptr().cast_mut();
    let opening = drawing.view().field(c"openings").at(0).as_ptr().cast_mut();
    // SAFETY: only the drawing is dereferenced. The second and third calls
    // receive the retired identities from the same deletion command.
    unsafe {
        erase(drawing.as_mut_ptr(), wall);
        erase(drawing.as_mut_ptr(), opening);
        erase(drawing.as_mut_ptr(), wall);
    }
    assert_eq!(drawing.view().field(c"walls").count(), 1);
    assert_eq!(drawing.view().field(c"openings").at(0).id(), c"p");
    assert_eq!(drawing.view().field(c"wallRegions").count(), 0);
}
