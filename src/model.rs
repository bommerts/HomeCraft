use crate::*;
use std::{
    ffi::{CStr, CString},
    mem::MaybeUninit,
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

/// Finish keys longer than this are skipped, as the C editor did.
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

/// Join a finish key, rejecting one that the C editor could not have stored.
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

fn keep_entities(mut plan: PlanEdit<'_>, ids: PlanRef<'_>) {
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

impl PlanEdit<'_> {
    /// Add a named item and keep the returned edit tied to this drawing.
    /// A malformed collection is left in place.
    pub(crate) fn append_entity(
        &mut self,
        collection: &CStr,
        level: Option<&CStr>,
    ) -> PlanEdit<'_> {
        let Some(&initial) = collection.to_bytes().first() else {
            return PlanEdit::missing();
        };
        self.default_array(collection);
        let mut rows = self.field(collection);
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

// An opening can belong to a shared gable. Promote a surviving member when
// the original opening disappears, including when pasting a partial group.

#[no_mangle]
pub unsafe extern "C" fn relink_gable(line: *mut Json, openings: *mut Json) -> bool {
    let more: *mut Json = get(line, c"otherOpeningIds".as_ptr().cast_mut());
    if more.is_null() && get(line, c"openingId".as_ptr().cast_mut()).is_null() {
        return true;
    }
    let paste: bool = !openings.is_null() && (*openings).kind == OBJECT;
    let old: *mut i8 = text(line, c"openingId".as_ptr().cast_mut());
    if more.is_null() && !paste {
        return (find_id(openings, old) != (null_mut::<c_void>() as *mut Json));
    }
    let mut first: *mut i8 = if (paste as i32) != 0 {
        text(openings, old)
    } else {
        id(find_id(openings, old))
    };
    let mut links: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(more) {
            {
                let key: *mut i8 = str(at(more, i));
                let next: *mut i8 = if (paste as i32) != 0 {
                    text(openings, key)
                } else {
                    id(find_id(openings, key))
                };
                if (*next) == 0 || strcmp(first, next) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*first) == 0 {
                    first = next;
                } else {
                    if links.is_null() {
                        links = node(ARRAY);
                    }
                    push(links, string_value(next));
                }
            }
            i += 1;
        }
    }
    if (*first) != 0 {
        setstr(line, c"openingId".as_ptr().cast_mut(), first);
    } else {
        unset(line, c"openingId".as_ptr().cast_mut());
    }
    if !links.is_null() {
        put(line, c"otherOpeningIds".as_ptr().cast_mut(), links);
    } else {
        unset(line, c"otherOpeningIds".as_ptr().cast_mut());
    }
    return (*first as i32) != 0;
}

unsafe fn prune_roof_links(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let openings: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut sets: [*mut i8; 4] = [
        c"gableLines".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let list: *mut Json = get(p, sets[k as usize]);
                {
                    let mut i: i32 = count(list) - 1;
                    while i >= 0 {
                        {
                            let o: *mut Json = at(list, i);
                            if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                                || (k == 0 && !relink_gable(o, openings))
                                || (k == 3 && count(get(o, c"outline".as_ptr().cast_mut())) < 3)
                            {
                                erase(p, o);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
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
    normalize_openings(p, true);
    prune_roof_links(p);
    normalize_decks(p, true);
    normalize_room_tags(p);
    normalize_foundation(p, old);
    if !sync_foundation(p, false) {
        return false;
    }
    if ((flag(s, c"autoRoof".as_ptr().cast_mut()) as i32) != 0
        && !rebuild_roofs(p, null_mut::<i8>(), null_mut::<bool>()))
    {
        setbool(s, c"autoRoof".as_ptr().cast_mut(), false);
    }
    if !refresh_children(p) {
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
    normalize_cabinets(p);
    normalize_fixtures(p, true);
    repair_plants(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw(p),
    );
    normalize_cad(p);
    normalize_imports(p, true);
    normalize_trim(p, true);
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

/// Look up a possibly retired identity without dereferencing it.
pub(crate) fn stored_location(
    plan: PlanRef<'_>,
    candidate: *mut Json,
) -> Option<(&'static CStr, i32)> {
    if candidate.is_null() {
        return None;
    }
    if candidate == plan.field(c"foundation").as_ptr().cast_mut()
        && plan.field(c"foundation").flag(c"built")
    {
        return Some((c"foundation", -1));
    }
    let find = |owner: PlanRef<'_>, groups: &[&'static CStr]| {
        groups.iter().find_map(|&group| {
            owner
                .field(group)
                .child_index(candidate)
                .map(|i| (group, i))
        })
    };
    if let Some(found) = find(plan, &COLLECTIONS) {
        return Some(found);
    }
    let terrain = plan.field(c"terrain");
    if terrain.as_ptr().cast_mut() == candidate {
        return Some((c"terrain", -1));
    }
    find(plan, &[c"livingAreaLabels", c"sunShadows"])
        .or_else(|| find(terrain, &[c"points", c"lines", c"modifiers", c"breaks"]))
}

/// Recover a view through live storage. The candidate itself may have
/// been removed, or may identify one of the terrain's nested rows.
pub(crate) fn stored_entity(
    plan: PlanRef<'_>,
    candidate: *mut Json,
) -> Option<(&'static CStr, i32, PlanRef<'_>)> {
    let (group, index) = stored_location(plan, candidate)?;
    let row = if index < 0 {
        plan.field(group)
    } else if matches!(
        group.to_bytes(),
        b"points" | b"lines" | b"modifiers" | b"breaks"
    ) {
        plan.field(c"terrain").field(group).at(index)
    } else {
        plan.field(group).at(index)
    };
    (row.as_ptr().cast_mut() == candidate).then_some((group, index, row))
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

/// Set the override for a checked row without retaining the item while the
/// drawing's layer map grows or releases the previous binding.
pub(crate) fn set_row_layer(
    plan: &mut PlanEdit<'_>,
    group: &CStr,
    index: i32,
    value: Option<&CStr>,
) {
    let drawing = plan.view();
    let item = drawing.field(group).at(index);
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

/// One top-level plan field, shared by every undo step that left it alone. It
/// is a single CRT block: this header, then `len` bytes of encoded text.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct HistoryField {
    pub len: usize,
    pub refs: i32,
    pub data: *mut i8,
    pub drawing_stamp: u64,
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

/// Encoded text in a CRT block, freed unless it is handed to the document.
struct PlanText {
    text: *mut i8,
    len: usize,
}

impl PlanText {
    fn as_bytes(&self) -> &[u8] {
        if self.text.is_null() {
            return &[];
        }
        // SAFETY: both constructors store a block holding `len` written bytes,
        // and only this value can free it.
        unsafe { std::slice::from_raw_parts(self.text.cast(), self.len) }
    }

    /// Hand the block to the caller, who must free it through the CRT.
    fn into_raw(mut self) -> *mut i8 {
        std::mem::replace(&mut self.text, null_mut())
    }
}

impl Drop for PlanText {
    fn drop(&mut self) {
        // SAFETY: this value owns the CRT block. `into_raw` leaves null.
        unsafe { free(self.text.cast()) };
    }
}

/// A plan encoded once, along with where each top-level field starts.
struct EncodedPlan {
    text: PlanText,
    starts: Vec<usize>,
}

impl EncodedPlan {
    /// # Safety
    /// `p` must be a valid plan tree.
    unsafe fn new(p: *mut Json) -> Option<Self> {
        let mut starts = vec![0; count(p).max(0) as usize + 1];
        let text = encode_fields(p, starts.as_mut_ptr());
        // The last offset is the length of the whole plan.
        let len = starts.last().copied().unwrap_or(0);
        (!text.is_null()).then_some(Self {
            text: PlanText { text, len },
            starts,
        })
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

/// Write a NUL-terminated object and return the number of bytes written.
fn write_object<'a>(out: &mut [MaybeUninit<u8>], fields: impl Iterator<Item = &'a [u8]>) -> usize {
    let mut pos = 0;
    let mut put = |bytes: &[u8]| {
        out[pos..pos + bytes.len()].write_copy_of_slice(bytes);
        pos += bytes.len();
    };
    put(b"{");
    for (i, field) in fields.enumerate() {
        if i > 0 {
            put(b",");
        }
        put(field);
    }
    put(b"}\0");
    pos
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

/// Fields that only affect sheets, so they carry no drawing stamp.
fn sheet_field(key: &[u8]) -> bool {
    matches!(key, b"layout" | b"layoutImages" | b"drawingSheet")
}

/// The step that `delta` leads to, if the history holds it.
fn travel_target(current: i32, last: i32, delta: i32) -> Option<usize> {
    let next = current.checked_add(delta)?;
    (0..=last)
        .contains(&next)
        .then(|| usize::try_from(next).ok())?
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

/// Borrow the field pointers of one step.
///
/// # Safety
/// The list must be empty or built by `FieldCapture::finish`, and not yet freed.
unsafe fn field_list(list: &HistoryFields) -> &[*mut HistoryField] {
    if list.n <= 0 || list.fields.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(list.fields, list.n as usize)
    }
}

/// Borrow the text of a retained field. Only its header ever changes, so the
/// slice stays valid while the reference count is edited.
///
/// # Safety
/// `f` must stay retained while the slice is in use.
unsafe fn field_text<'a>(f: *mut HistoryField) -> &'a [u8] {
    std::slice::from_raw_parts((*f).data.cast(), (*f).len)
}

unsafe fn new_field(text: &[u8]) -> *mut HistoryField {
    let f = resize(null_mut(), size_of::<HistoryField>() + text.len()).cast::<HistoryField>();
    let data = f.add(1).cast::<u8>();
    std::ptr::copy_nonoverlapping(text.as_ptr(), data, text.len());
    f.write(HistoryField {
        len: text.len(),
        refs: 1,
        data: data.cast(),
        drawing_stamp: 0,
    });
    f
}

/// Collects the fields of a new step, sharing those that match the old one.
struct FieldCapture<'a> {
    old: &'a [*mut HistoryField],
    new: Vec<*mut HistoryField>,
}

impl<'a> FieldCapture<'a> {
    /// # Safety
    /// Every field in `old` must stay retained while this value is in use.
    unsafe fn new(old: &'a [*mut HistoryField]) -> Self {
        Self {
            old,
            new: Vec::with_capacity(old.len() + 1),
        }
    }

    /// Returns the field only when it had to be stored.
    unsafe fn retain(&mut self, text: &[u8]) -> Option<*mut HistoryField> {
        let shared = nearby(self.new.len(), self.old.len())
            .map(|k| self.old[k])
            .find(|&f| field_text(f) == text);
        if let Some(f) = shared {
            (*f).refs += 1;
            self.new.push(f);
            return None;
        }
        let f = new_field(text);
        self.new.push(f);
        Some(f)
    }

    /// Move the references into a CRT list, which `free_fields` releases.
    fn finish(self) -> HistoryFields {
        if self.new.is_empty() {
            return NO_FIELDS;
        }
        HistoryFields {
            fields: own_slice(&self.new),
            n: self.new.len() as i32,
        }
    }
}

unsafe fn drawing_fields(d: *mut Document, display: bool) -> u64 {
    let doc = &*d;
    let model = field_list(&doc.history[doc.current as usize].data);
    let view = if display {
        field_list(&doc.display)
    } else {
        &[]
    };
    combine_stamps(model.iter().chain(view).map(|&f| (*f).drawing_stamp))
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

#[no_mangle]
pub unsafe extern "C" fn saved_walls(d: *mut Document) -> *mut Json {
    let doc = &*d;
    field_list(&doc.history[doc.current as usize].data)
        .iter()
        .find_map(|&f| {
            field_text(f)
                .strip_prefix(b"\"walls\":")
                .filter(|value| !value.is_empty())
        })
        .map_or(null_mut(), |value| {
            parse(value.as_ptr().cast_mut().cast(), value.len())
        })
}

/// Release one reference to each field and leave the list empty.
///
/// # Safety
/// The list must own its references, and `bytes` must include their storage.
unsafe fn free_fields(bytes: &mut usize, list: &mut HistoryFields) {
    let list = std::mem::replace(list, NO_FIELDS);
    let fields = field_list(&list);
    for &f in fields {
        (*f).refs -= 1;
        if (*f).refs == 0 {
            *bytes -= size_of::<HistoryField>() + (*f).len;
            free(f.cast());
        }
    }
    *bytes -= size_of_val(fields);
    free(list.fields.cast());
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
    let p = doc.plan;
    let mut model = FieldCapture::new(field_list(&doc.history[doc.current as usize].data));
    let mut view = FieldCapture::new(field_list(&doc.display));
    for (field, text) in PlanRef::from_raw(p).children().zip(plan.fields()) {
        let key = field.key().unwrap_or(c"").to_bytes();
        let list = if display_field(key) {
            &mut view
        } else {
            &mut model
        };
        doc.bytes += size_of::<*mut HistoryField>();
        if let Some(stored) = list.retain(text) {
            doc.bytes += size_of::<HistoryField>() + text.len();
            if !sheet_field(key) {
                (*stored).drawing_stamp = field.stamp(0);
            }
        }
    }
    let step = Snapshot {
        data: model.finish(),
        json: plan.text.into_raw(),
        ..EMPTY_STEP
    };
    (step, view.finish())
}

/// Join retained fields into one plan, unless it would exceed the size limit.
///
/// # Safety
/// Every field must stay retained during the call.
unsafe fn assemble_fields(
    model: &[*mut HistoryField],
    display: &[*mut HistoryField],
) -> Option<PlanText> {
    let fields = || model.iter().chain(display).map(|&f| field_text(f));
    let len = object_size(fields().map(<[u8]>::len))?;
    let text = resize(null_mut(), len + 1).cast::<i8>();
    let out = std::slice::from_raw_parts_mut(text.cast::<MaybeUninit<u8>>(), len + 1);
    let written = write_object(out, fields());
    debug_assert_eq!(written, len + 1);
    Some(PlanText { text, len })
}

#[no_mangle]
pub unsafe extern "C" fn release_doc(d: *mut Document) {
    terrain_forget(d);
    drop((*d).schedule_cache);
    drop((*d).plan);
    let doc = &mut *d;
    for i in 0..=doc.last {
        free_step(&mut doc.bytes, &mut doc.history[i as usize]);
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
unsafe fn install_plan(d: *mut Document, p: *mut Json) {
    (*d).plan = p;
    terrain_reset(d);
    (*d).room_stamp = room_stamp(PlanRef::from_raw(p));
    (*d).roof_stamp = roof_stamp(PlanRef::from_raw(p));
    (*d).shadow_stamp = shadow_stamp(PlanRef::from_raw(p));
}

#[no_mangle]
pub unsafe extern "C" fn load_doc(d: *mut Document, p: *mut Json) -> bool {
    static NEXT_INSTANCE: AtomicU32 = AtomicU32::new(1);
    if !migrate(p) {
        drop(p);
        return false;
    }
    center_room_tags(p);
    let Some(plan) = EncodedPlan::new(p) else {
        drop(p);
        return false;
    };
    release_doc(d);
    (*d).instance = NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed);
    install_plan(d, p);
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
        // SAFETY: load_doc consumes the drawing on success and on failure.
        unsafe { load_doc(doc.0.as_mut(), drawing.into_raw()) }.then_some(doc)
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
    let doc = &mut *d;
    let Some(next) = travel_target(doc.current, doc.last, delta) else {
        return false;
    };
    // Parse before changing anything, so a failure leaves the document intact.
    let p = if delta == 0 {
        let saved = c_bytes(doc.history[next].json);
        parse(saved.as_ptr().cast_mut().cast(), saved.len())
    } else {
        let Some(plan) = assemble_fields(
            field_list(&doc.history[next].data),
            field_list(&doc.display),
        ) else {
            return false;
        };
        let p = parse(plan.text, plan.len);
        if !p.is_null() {
            // Only the current step keeps its whole text.
            let before = &mut doc.history[doc.current as usize].json;
            free(std::mem::replace(before, null_mut()).cast());
            doc.history[next].json = plan.into_raw();
        }
        p
    };
    if p.is_null() {
        return false;
    }
    drop(std::mem::replace(&mut doc.schedule_cache, null_mut()));
    drop(std::mem::replace(&mut doc.plan, null_mut()));
    install_plan(d, p);
    (*d).current = next as i32;
    true
}

#[no_mangle]
pub unsafe extern "C" fn dirty(d: *mut Document) -> bool {
    let doc = &*d;
    doc.history[doc.current as usize].revision != doc.saved
}

#[no_mangle]
pub unsafe extern "C" fn mark_saved(d: *mut Document) {
    let doc = &mut *d;
    doc.saved = doc.history[doc.current as usize].revision;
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
    let doc = &mut *d;
    doc.max_undos = steps.clamp(0, MAX_UNDOS);
    trim_history(doc);
}

unsafe fn save_step(d: *mut Document, label: *mut i8) -> bool {
    // Read the label first, in case it points into the history.
    let label = step_label(c_bytes(label));
    let doc = &mut *d;
    if doc.current < 0 || doc.last < doc.current || doc.last > MAX_UNDOS {
        return false;
    }
    let Some(plan) = EncodedPlan::new(doc.plan) else {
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
            doc.revision += 1;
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
        doc.revision += 1;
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

#[no_mangle]
pub unsafe extern "C" fn commit_action(d: *mut Document, label: *mut i8) -> bool {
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
    normalize_openings((*d).plan, false);
    prune_roof_links((*d).plan);
    normalize_decks((*d).plan, false);
    if room_stamp(PlanRef::from_raw((*d).plan)) != (*d).room_stamp {
        center_room_tags((*d).plan);
        (*d).room_stamp = room_stamp(PlanRef::from_raw((*d).plan));
    }
    normalize_room_tags((*d).plan);
    normalize_cabinets((*d).plan);
    normalize_fixtures((*d).plan, false);
    repair_plants(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
    );
    normalize_cad((*d).plan);
    normalize_imports((*d).plan, false);
    normalize_trim((*d).plan, false);
    repair_electrical(
        PlanRef::from_raw(scene_library().data),
        PlanEdit::from_raw((*d).plan),
        false,
    );
    normalize_mep((*d).plan, false);
    if !sync_foundation((*d).plan, false) {
        (*d).edit_error = wide_ptr!("The foundation could not be rebuilt. Check the first-floor walls. The previous plan was restored.");
    } else if roof_stamp(PlanRef::from_raw((*d).plan)) != (*d).roof_stamp && !roof_update((*d).plan)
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
    return commit_action(d, c"Edit plan".as_ptr().cast_mut());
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

/// The slot of a finish key such as `wall-id:left@room-id`, or null when the
/// key belongs to another object or to a numbered part of this one.
unsafe fn owner_slot(binding: *mut Json, o: *mut Json) -> *mut i8 {
    let key: *mut i8 = (*binding).key;
    let owner = c_bytes(id(o));
    if slot_of(c_bytes(key), owner).is_some() {
        key.add(owner.len() + 1)
    } else {
        null_mut()
    }
}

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

/// Copy the row into a new entity. Keep the original order of its
/// properties, but assign a new identity and a separate layer binding.
fn copy_entity(plan: &mut PlanEdit<'_>, group: &CStr, index: i32) -> Option<i32> {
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
            if n < 0 {
                return room == b"outside";
            }
            faces
                .rooms()
                .get(n as usize)
                .is_some_and(|found| tags.resolve_child(found.tag).id().to_bytes() == room)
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

fn reflect_wall_finishes(mut plan: PlanEdit, owner: &CStr) {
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

unsafe fn erase_materials(p: *mut Json, item: *mut Json) {
    // SAFETY: the plan and item are readable until the lookup ends. Only
    // the indices survive into the exclusive edit of the material list.
    let rows = unsafe { bound_materials(PlanRef::from_raw(p), PlanRef::from_raw(item)) };
    let mut materials = unsafe { PlanEdit::from_raw(p) }.into_field(c"materials");
    for i in rows {
        materials.remove(i);
    }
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

fn terrain_group(group: &CStr) -> bool {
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
    if group == c"walls" && items.find_id(target.id()).same_node(target) {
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

unsafe fn copy_fields(dest: *mut Json, source: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(source) {
            {
                let field: *mut Json = at(source, i);
                if !(strcmp((*field).key, c"id".as_ptr().cast_mut()) == 0) {
                    put(dest, (*field).key, copy(field));
                }
            }
            i += 1;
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

unsafe fn wall_compatible(p: *mut Json, a: *mut Json, b: *mut Json) -> bool {
    let kind: *mut i8 = if (*text(a, c"kind".as_ptr().cast_mut()) as i32) != 0 {
        text(a, c"kind".as_ptr().cast_mut())
    } else {
        c"wall".as_ptr().cast_mut()
    };
    if !(strcmp(
        kind,
        if (*text(b, c"kind".as_ptr().cast_mut()) as i32) != 0 {
            text(b, c"kind".as_ptr().cast_mut())
        } else {
            c"wall".as_ptr().cast_mut()
        },
    ) == 0)
        || !get(a, c"curve".as_ptr().cast_mut()).is_null()
        || !get(b, c"curve".as_ptr().cast_mut()).is_null()
        || (flag(a, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
        || (flag(b, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let auto_type: bool = (is(
        a,
        c"typeAuto".as_ptr().cast_mut(),
        c"position".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (is(
            b,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if !auto_type
        && (fabs(
            num(a, c"thickness".as_ptr().cast_mut()) - num(b, c"thickness".as_ptr().cast_mut()),
        ) > 0.01f64
            || !is(
                a,
                c"typeId".as_ptr().cast_mut(),
                text(b, c"typeId".as_ptr().cast_mut()),
            ))
    {
        return false;
    }
    if ((!get(a, c"extSide".as_ptr().cast_mut()).is_null()
        && (flag(a, c"reverseLayers".as_ptr().cast_mut()) as i32)
            != (is(
                a,
                c"extSide".as_ptr().cast_mut(),
                c"right".as_ptr().cast_mut(),
            ) as i32)) as i32)
        != ((!get(b, c"extSide".as_ptr().cast_mut()).is_null()
            && (flag(b, c"reverseLayers".as_ptr().cast_mut()) as i32)
                != (is(
                    b,
                    c"extSide".as_ptr().cast_mut(),
                    c"right".as_ptr().cast_mut(),
                ) as i32)) as i32)
    {
        return false;
    }
    if get(a, c"extSide".as_ptr().cast_mut()).is_null()
        && get(b, c"extSide".as_ptr().cast_mut()).is_null()
        && (flag(a, c"reverseLayers".as_ptr().cast_mut()) as i32)
            != (flag(b, c"reverseLayers".as_ptr().cast_mut()) as i32)
    {
        return false;
    }
    let la: *mut i8 = object_layer(p, a, null_mut::<i8>());
    let lb: *mut i8 = object_layer(p, b, null_mut::<i8>());
    if c_bytes(la) != c_bytes(lb) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let entry: *mut Json = at(a, i);
                if merge_field(c_bytes((*entry).key))
                    && !same_data(
                        PlanRef::from_raw(entry),
                        PlanRef::from_raw(get(b, (*entry).key)),
                    )
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(b) {
            {
                let key: *mut i8 = (*at(b, i)).key;
                if merge_field(c_bytes(key)) && get(a, key).is_null() {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

fn wall_paint_slot(slot: &[u8]) -> bool {
    matches!(slot, b"left" | b"right") || slot.starts_with(b"left@") || slot.starts_with(b"right@")
}

/* A room-specific finish can survive a merge. Two different finishes facing
the same room need a break. Unlabelled rooms share the plain side. */

unsafe fn merge_finishes(p: *mut Json, a: *mut Json, b: *mut Json, turn: bool) -> bool {
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut painted: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(mats) {
            {
                let entry: *mut Json = at(mats, i);
                let mut slot: *mut i8 = owner_slot(entry, a);
                let mut other: *mut Json = b;
                if slot.is_null() {
                    slot = owner_slot(entry, b);
                    other = a;
                }
                if slot.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if wall_paint_slot(c_bytes(slot)) {
                    painted = true;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (turn as i32) != 0 && strcmp(slot, c"lower-left".as_ptr().cast_mut()) == 0 {
                    slot = c"lower-right".as_ptr().cast_mut();
                } else if (turn as i32) != 0
                    && strcmp(slot, c"lower-right".as_ptr().cast_mut()) == 0
                {
                    slot = c"lower-left".as_ptr().cast_mut();
                }
                if !(strcmp(str(entry), surface_override(p, other, slot)) == 0) {
                    return false;
                }
            }
            i += 1;
        }
    }
    if !painted {
        return true;
    }
    let mut f: Faces = detect(p, text(a, c"levelId".as_ptr().cast_mut()));
    let mut ok: bool = !f.limited;
    let out: *mut Json = node(OBJECT);
    {
        let mut side: i32 = 0;
        while (side < 2 && (ok as i32) != 0) {
            {
                let name: *mut i8 = if side != 0 {
                    c"right".as_ptr().cast_mut()
                } else {
                    c"left".as_ptr().cast_mut()
                };
                let rooms: *mut Json = node(OBJECT);
                {
                    let mut k: i32 = 0;
                    while (k < 2 && (ok as i32) != 0) {
                        {
                            let w: *mut Json = if k != 0 { b } else { a };
                            let left: bool =
                                ((side == 0) as i32) != ((k != 0 && (turn as i32) != 0) as i32);
                            let own: *mut i8 = if (left as i32) != 0 {
                                c"left".as_ptr().cast_mut()
                            } else {
                                c"right".as_ptr().cast_mut()
                            };
                            let mut found: bool = false;
                            {
                                let mut i: i32 = 0;
                                'cycle4: while i < f.edges {
                                    {
                                        let e: Stretch = *f.edge.offset(i as isize);
                                        if e.wall != w {
                                            {
                                                i += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let room: i32 =
                                            if (left as i32) != 0 { e.left } else { e.right };
                                        let tag: *mut i8 = (if room < 0 {
                                            c"outside".as_ptr().cast_mut()
                                        } else {
                                            id((*f.room.offset(room as isize)).tag)
                                        });
                                        if strlen(tag) > 118usize {
                                            ok = false;
                                            break 'cycle4;
                                        }
                                        let slot =
                                            c_text([c_bytes(own), b"@", c_bytes(tag)].concat());
                                        let mat: *mut i8 =
                                            surface_override(p, w, slot.as_ptr().cast_mut());
                                        if !get(rooms, tag).is_null() && !is(rooms, tag, mat) {
                                            ok = false;
                                            break 'cycle4;
                                        }
                                        setstr(rooms, tag, mat);
                                        found = true;
                                    }
                                    i += 1;
                                }
                            }
                            if !found {
                                let mat: *mut i8 = surface_override(p, w, own);
                                if !get(rooms, c"outside".as_ptr().cast_mut()).is_null()
                                    && !is(rooms, c"outside".as_ptr().cast_mut(), mat)
                                {
                                    ok = false;
                                }
                                setstr(rooms, c"outside".as_ptr().cast_mut(), mat);
                            }
                        }
                        k += 1;
                    }
                }
                let mut base: *mut i8 = str(at(rooms, 0));
                {
                    let mut j: i32 = 0;
                    while j < count(rooms) {
                        if !(strcmp(str(at(rooms, j)), base) == 0) {
                            base = c"".as_ptr().cast_mut();
                        }
                        j += 1;
                    }
                }
                if (*base) == 0 && (*text(rooms, c"".as_ptr().cast_mut()) as i32) != 0 {
                    base = text(rooms, c"".as_ptr().cast_mut());
                }
                if (*base) != 0 {
                    if let Some(key) = binding_key(&[c_bytes(id(a)), b":", c_bytes(name)]) {
                        setstr(out, key.as_ptr().cast_mut(), base);
                    } else {
                        ok = false;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < count(rooms) {
                        {
                            let e: *mut Json = at(rooms, j);
                            if strcmp(str(e), base) == 0 {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            if (*(*e).key) == 0 || (*str(e)) == 0 {
                                ok = false;
                                break 'cycle6;
                            }
                            let Some(key) = binding_key(&[
                                c_bytes(id(a)),
                                b":",
                                c_bytes(name),
                                b"@",
                                c_bytes((*e).key),
                            ]) else {
                                ok = false;
                                break 'cycle6;
                            };
                            setstr(out, key.as_ptr().cast_mut(), str(e));
                        }
                        j += 1;
                    }
                }
                drop(rooms);
            }
            side += 1;
        }
    }
    if ok {
        {
            let mut i: i32 = count(mats) - 1;
            while i >= 0 {
                if wall_paint_slot(c_bytes(owner_slot(at(mats, i), a))) {
                    remove_at(mats, i);
                }
                i -= 1;
            }
        }
        merge_fields(mats, out);
    }
    free_faces(&raw mut f);
    drop(out);
    return ok;
}

unsafe fn joint_references(p: *mut Json, a: *mut Json, b: *mut Json, q: V) {
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let d: *mut Json = at(dims, i);
                let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(anchors) {
                        {
                            let an: *mut Json = at(anchors, k);
                            if !is(an, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let w: *mut Json =
                                (if (is(an, c"w".as_ptr().cast_mut(), id(a)) as i32) != 0 {
                                    a
                                } else {
                                    (if (is(an, c"w".as_ptr().cast_mut(), id(b)) as i32) != 0 {
                                        b
                                    } else {
                                        null_mut::<Json>()
                                    })
                                });
                            if w.is_null()
                                || dist(pt(w, text(an, c"end".as_ptr().cast_mut())), q) >= 0.5f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut old: V = dim_point(d, k);
                            if !get(an, c"off".as_ptr().cast_mut()).is_null() {
                                old = sub(old, pt(an, c"off".as_ptr().cast_mut()));
                            }
                            let s: f64 =
                                dot(sub(old, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
                            setstr(an, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut());
                            setnum(an, c"s".as_ptr().cast_mut(), s);
                            unset(an, c"end".as_ptr().cast_mut());
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let trims: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(trims) {
            {
                let t: *mut Json = at(trims, i);
                let w: *mut Json = (if (is(t, c"wallId".as_ptr().cast_mut(), id(a)) as i32) != 0 {
                    a
                } else {
                    (if (is(t, c"wallId".as_ptr().cast_mut(), id(b)) as i32) != 0 {
                        b
                    } else {
                        null_mut::<Json>()
                    })
                });
                if w.is_null()
                    || get(t, c"end".as_ptr().cast_mut()).is_null()
                    || dist(pt(w, text(t, c"end".as_ptr().cast_mut())), q) >= 0.5f64
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let pos: V = sub(pt(t, c"at".as_ptr().cast_mut()), q);
                unset(t, c"end".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(walls) {
                        {
                            let stem: *mut Json = at(walls, j);
                            if stem == a
                                || stem == b
                                || !is(
                                    stem,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let at_a: bool = dist(pt(stem, c"a".as_ptr().cast_mut()), q) < 0.5f64;
                            if !at_a && dist(pt(stem, c"b".as_ptr().cast_mut()), q) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let other_end: V = sub(
                                pt(
                                    stem,
                                    if (at_a as i32) != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                q,
                            );
                            if cross(vec(a), other_end) * cross(vec(a), pos) <= 0.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            setstr(t, c"wallId".as_ptr().cast_mut(), id(stem));
                            setstr(
                                t,
                                c"end".as_ptr().cast_mut(),
                                if (at_a as i32) != 0 {
                                    c"a".as_ptr().cast_mut()
                                } else {
                                    c"b".as_ptr().cast_mut()
                                },
                            );
                            setstr(
                                t,
                                c"side".as_ptr().cast_mut(),
                                if cross(vec(stem), pos) > 0.0f64 {
                                    c"left".as_ptr().cast_mut()
                                } else {
                                    c"right".as_ptr().cast_mut()
                                },
                            );
                            break 'cycle4;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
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

/* The kept wall keeps its direction, identity and exterior side. Requests
are local to a single endpoint, so a manual break elsewhere stays put. */

#[no_mangle]
pub unsafe extern "C" fn join_wall(p: *mut Json, keep: *mut Json, other: *mut Json) -> bool {
    let rows = unsafe { PlanRef::from_raw(p) }.field(c"walls");
    let (Some(i), Some(j)) = (rows.child_index(keep), rows.child_index(other)) else {
        return false;
    };
    if keep.is_null()
        || other.is_null()
        || keep == other
        || !is(
            keep,
            c"levelId".as_ptr().cast_mut(),
            text(other, c"levelId".as_ptr().cast_mut()),
        )
    {
        return false;
    }
    let ka: V = pt(keep, c"a".as_ptr().cast_mut());
    let kb: V = pt(keep, c"b".as_ptr().cast_mut());
    let oa: V = pt(other, c"a".as_ptr().cast_mut());
    let ob: V = pt(other, c"b".as_ptr().cast_mut());
    let head: bool = dist(ka, oa) < 0.5f64 || dist(ka, ob) < 0.5f64;
    let q: V = if (head as i32) != 0 { ka } else { kb };
    let from_a: bool = dist(q, oa) < 0.5f64;
    if !from_a && dist(q, ob) >= 0.5f64 {
        return false;
    }
    let other_end: V = if (from_a as i32) != 0 { ob } else { oa };
    let out: V = unit(sub(q, if (head as i32) != 0 { kb } else { ka }));
    let l1: f64 = dist(ka, kb);
    let l2: f64 = dist(oa, ob);
    if l1 < 1.0f64
        || l2 < 1.0f64
        || dot(out, unit(sub(other_end, q))) < 1.0f64 - 1e-06f64
        || fabs(cross(out, sub(other_end, q))) > 0.25f64
    {
        return false;
    }
    let left: f64 = wall_end_height(PlanRef::from_raw(keep), head);
    let right: f64 = wall_end_height(PlanRef::from_raw(other), from_a);
    let mid: f64 = wall_end_height(PlanRef::from_raw(keep), !head);
    if fabs(mid - wall_end_height(PlanRef::from_raw(other), !from_a)) > 0.01f64
        || fabs((left + ((right - left) * l1) / (l1 + l2)) - mid) > 0.01f64
    {
        return false;
    }
    let a: V = if (head as i32) != 0 { other_end } else { ka };
    let b: V = if (head as i32) != 0 { kb } else { other_end };
    let axis: V = unit(sub(b, a));
    let turn: bool = dot(vec(other), axis) < 0.0f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    if !wall_compatible(p, keep, other)
        || !clear_joint(
            PlanRef::from_raw(walls),
            PlanRef::from_raw(keep),
            PlanRef::from_raw(other),
            q,
            out,
        )
        || !merge_finishes(p, keep, other, turn)
    {
        return false;
    }
    joint_references(p, keep, other, q);
    let mut drawing = PlanEdit::from_raw(p);
    let (Some(first), Some(second)) = (
        WallChange::read(drawing.view(), i, i, a, axis),
        WallChange::read(drawing.view(), j, i, a, axis),
    ) else {
        return false;
    };
    first.shift_regions(drawing.field(c"wallRegions"), dist(a, b), true);
    second.shift_regions(drawing.field(c"wallRegions"), dist(a, b), true);
    first.move_references(&mut drawing);
    second.move_references(&mut drawing);
    setpt(keep, c"a".as_ptr().cast_mut(), a);
    setpt(keep, c"b".as_ptr().cast_mut(), b);
    setnum(
        keep,
        c"height".as_ptr().cast_mut(),
        if (head as i32) != 0 { right } else { left },
    );
    if fabs(right - left) > 0.01f64 {
        setnum(
            keep,
            c"heightB".as_ptr().cast_mut(),
            if (head as i32) != 0 { left } else { right },
        );
    } else {
        unset(keep, c"heightB".as_ptr().cast_mut());
    }
    if get(other, c"typeAuto".as_ptr().cast_mut()).is_null() {
        unset(keep, c"typeAuto".as_ptr().cast_mut());
    } else if (is(
        keep,
        c"typeAuto".as_ptr().cast_mut(),
        c"position".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !is(
            other,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        )
    {
        setstr(
            keep,
            c"typeAuto".as_ptr().cast_mut(),
            text(other, c"typeAuto".as_ptr().cast_mut()),
        );
    }
    if get(keep, c"ifcGuid".as_ptr().cast_mut()).is_null()
        && !get(other, c"ifcGuid".as_ptr().cast_mut()).is_null()
    {
        setstr(
            keep,
            c"ifcGuid".as_ptr().cast_mut(),
            text(other, c"ifcGuid".as_ptr().cast_mut()),
        );
    }
    clear_layer(p, other);
    erase_materials(p, other);
    remove_from(walls, other);
    return true;
}

unsafe fn join_end(
    p: *mut Json,
    w: *mut Json,
    q: V,
    keep_new: bool,
    merged: *mut bool,
) -> *mut Json {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if w == other
                    || !is(
                        w,
                        c"levelId".as_ptr().cast_mut(),
                        text(other, c"levelId".as_ptr().cast_mut()),
                    )
                    || (dist(pt(other, c"a".as_ptr().cast_mut()), q) >= 0.5f64
                        && dist(pt(other, c"b".as_ptr().cast_mut()), q) >= 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let keep: *mut Json = if (keep_new as i32) != 0 { w } else { other };
                if join_wall(p, keep, if (keep_new as i32) != 0 { other } else { w }) {
                    if !merged.is_null() {
                        (*merged) = true;
                    }
                    return keep;
                }
            }
            i += 1;
        }
    }
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn wall_add(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
) -> *mut Json {
    return wall_with(p, level, a, b, thickness, kind, null_mut::<Json>());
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

unsafe fn replace_dividers(p: *mut Json, level: *mut i8, a: V, b: V, axis: V) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let cut: V = if k != 0 { a } else { b };
                {
                    let mut i: i32 = count(walls) - 1;
                    'cycle2: while i >= 0 {
                        {
                            let w: *mut Json = at(walls, i);
                            if !is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"divider".as_ptr().cast_mut(),
                            ) || !is(w, c"levelId".as_ptr().cast_mut(), level)
                            {
                                {
                                    i -= 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: V = pt(w, c"a".as_ptr().cast_mut());
                            let y: V = pt(w, c"b".as_ptr().cast_mut());
                            if fabs(cross(axis, sub(x, a))) >= 0.5f64
                                || fabs(cross(axis, sub(y, a))) >= 0.5f64
                            {
                                {
                                    i -= 1;
                                    continue 'cycle2;
                                }
                            }
                            if dist(cut, closest(cut, x, y)) < 0.5f64 {
                                split_wall(p, w, cut);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = count(walls) - 1;
        while i >= 0 {
            {
                let w: *mut Json = at(walls, i);
                if ((is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(w, c"levelId".as_ptr().cast_mut(), level) as i32) != 0
                    && dist(
                        pt(w, c"a".as_ptr().cast_mut()),
                        closest(pt(w, c"a".as_ptr().cast_mut()), a, b),
                    ) < 0.5f64
                    && dist(
                        pt(w, c"b".as_ptr().cast_mut()),
                        closest(pt(w, c"b".as_ptr().cast_mut()), a, b),
                    ) < 0.5f64)
                {
                    erase(p, w);
                }
            }
            i -= 1;
        }
    }
}

/// Find where a new wall is needed, splitting existing walls that it crosses.
/// Also returns a wall that already covers it, or null.
unsafe fn uncovered_spans(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    skip_auto: bool,
) -> (Vec<FreeWallInterval>, *mut Json) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let len: f64 = dist(a, b);
    let axis: V = unit(sub(b, a));
    let mut cuts = vec![WallCut::default(), WallCut::new(len, 0)];
    let mut covered: *mut Json = null_mut::<Json>();
    // Splitting appends walls. They need no visit of their own.
    for i in 0..count(walls) {
        let w: *mut Json = at(walls, i);
        if !is(w, c"levelId".as_ptr().cast_mut(), level)
            || (skip_auto && flag(w, c"foundationAuto".as_ptr().cast_mut()))
        {
            continue;
        }
        let x: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
        let y: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
        let dx: f64 = cross(axis, x);
        let dy: f64 = cross(axis, y);
        if fabs(dx) < 0.5f64 && fabs(dy) < 0.5f64 {
            let s: f64 = dot(x, axis);
            let t: f64 = dot(y, axis);
            let lo: f64 = fmax(0.0f64, fmin(s, t));
            let hi: f64 = fmin(len, fmax(s, t));
            if hi - lo >= 0.5f64 {
                if covered.is_null() || (lo <= len * 0.5f64 && hi >= len * 0.5f64) {
                    covered = w;
                }
                cuts.push(WallCut::new(lo, 1));
                cuts.push(WallCut::new(hi, -1));
            }
        } else if (dx > 0.5f64 && dy < (-0.5f64)) || (dx < (-0.5f64) && dy > 0.5f64) {
            let t: f64 = dot(axis, add(x, mul(sub(y, x), dx / (dx - dy))));
            if t >= 1.0f64 && t <= len - 1.0f64 && split_wall(p, w, add(a, mul(axis, t))) {
                cuts.push(WallCut::new(t, 0));
            }
        } else if skip_auto && (fabs(dx) < 0.05f64 || fabs(dy) < 0.05f64) {
            let first: bool = fabs(dx) < 0.05f64;
            let t: f64 = dot(axis, if first { x } else { y });
            if t >= 1.0f64 && t <= len - 1.0f64 {
                cuts.push(WallCut {
                    side: if (if first { dy } else { dx }) > 0.0f64 {
                        1
                    } else {
                        -1
                    },
                    ..WallCut::new(t, 0)
                });
            }
        }
    }
    (open_stretches(cuts), covered)
}

/// The caller frees the returned block through the CRT.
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
    let (spans, covered) = uncovered_spans(p, level, a, b, skip_auto);
    if !cover.is_null() {
        (*cover) = covered;
    }
    (*size) = spans.len() as i32;
    own_slice(&spans)
}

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
    return wall_insert(p, level, a, b, thickness, kind, attributes, true);
}

/* Importers must keep adjoining walls distinct and detect fully overlapped records. */

#[no_mangle]
pub unsafe extern "C" fn wall_insert(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    mut kind: *mut i8,
    attributes: *mut Json,
    interactive: bool,
) -> *mut Json {
    let l: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), level);
    let len: f64 = dist(a, b);
    if (l.is_null()
        || len < 1.0f64
        || thickness <= 0.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (len + thickness) as f64) <= 0))
    {
        return null_mut::<Json>();
    }
    let height: f64 = number(
        attributes,
        c"height".as_ptr().cast_mut(),
        if strcmp(kind, c"half".as_ptr().cast_mut()) == 0 {
            42.0f64
        } else {
            num(l, c"height".as_ptr().cast_mut())
        },
    );
    let finish: f64 = number(attributes, c"heightB".as_ptr().cast_mut(), height);
    if strcmp(kind, c"half".as_ptr().cast_mut()) == 0 {
        kind = c"wall".as_ptr().cast_mut();
    }
    let axis: V = unit(sub(b, a));
    if !(strcmp(kind, c"divider".as_ptr().cast_mut()) == 0) {
        replace_dividers(p, level, a, b, axis);
    }
    let mut first: *mut Json = null_mut::<Json>();
    let (spans, covered) = uncovered_spans(p, level, a, b, false);
    let merge: bool = (interactive as i32) != 0
        && (option(
            settings(p),
            c"autoMergeCollinearWalls".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0
        && get(attributes, c"curve".as_ptr().cast_mut()).is_null();
    for FreeWallInterval { start: x, end: y } in spans {
        let start: V = if x <= 0.0f64 { a } else { add(a, mul(axis, x)) };
        let end: V = if y >= len { b } else { add(a, mul(axis, y)) };
        let mut w: *mut Json = create(p, c"walls".as_ptr().cast_mut(), level);
        if !attributes.is_null() {
            copy_fields(w, attributes);
        }
        setpt(w, c"a".as_ptr().cast_mut(), start);
        setpt(w, c"b".as_ptr().cast_mut(), end);
        setnum(
            w,
            c"height".as_ptr().cast_mut(),
            height + ((finish - height) * x) / len,
        );
        setnum(w, c"thickness".as_ptr().cast_mut(), thickness);
        if fabs(((finish - height) * (y - x)) / len) > 0.01f64 {
            setnum(
                w,
                c"heightB".as_ptr().cast_mut(),
                height + ((finish - height) * y) / len,
            );
        } else {
            unset(w, c"heightB".as_ptr().cast_mut());
        }
        if !(strcmp(kind, c"wall".as_ptr().cast_mut()) == 0) {
            setstr(w, c"kind".as_ptr().cast_mut(), kind);
        }
        if merge {
            let mut joined: bool = false;
            w = join_end(p, w, start, false, &raw mut joined);
            w = join_end(p, w, end, joined, null_mut::<bool>());
        }
        if first.is_null() {
            first = w;
        }
    }
    return if !first.is_null() || !interactive {
        first
    } else {
        covered
    };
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

#[no_mangle]
pub unsafe extern "C" fn add_level(p: *mut Json, from: *mut Json, basement: bool) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(levels) >= 256 {
        return null_mut::<Json>();
    }
    let l: *mut Json = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
    let name = c_text(format!(
        "Floor {}",
        count(levels)
            - (if (is(
                at(levels, 0),
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            })
    ));
    setstr(
        l,
        c"name".as_ptr().cast_mut(),
        if (basement as i32) != 0 {
            c"Basement".as_ptr().cast_mut()
        } else {
            name.as_ptr().cast_mut()
        },
    );
    setstr(
        l,
        c"kind".as_ptr().cast_mut(),
        if (basement as i32) != 0 {
            c"basement".as_ptr().cast_mut()
        } else {
            c"floor".as_ptr().cast_mut()
        },
    );
    setnum(
        l,
        c"height".as_ptr().cast_mut(),
        num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
    );
    setnum(
        l,
        c"floorThickness".as_ptr().cast_mut(),
        num(settings(p), c"floorThickness".as_ptr().cast_mut()),
    );
    if basement {
        // The new level was added last. Basements go first.
        PlanEdit::from_raw(levels).move_slot(count(levels) - 1, 0);
        let foundation: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
        setstr(
            foundation,
            c"type".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        );
        setstr(foundation, c"levelId".as_ptr().cast_mut(), id(l));
        setbool(foundation, c"built".as_ptr().cast_mut(), true);
        setbool(foundation, c"auto".as_ptr().cast_mut(), false);
        setnum(
            foundation,
            c"basementHeight".as_ptr().cast_mut(),
            num(l, c"height".as_ptr().cast_mut()),
        );
    }
    restack(p);
    if !from.is_null() {
        derive_walls(p, from, l, basement);
    }
    return l;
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
    let mut flags = vec![false; n as usize];
    let indices = unsafe { PlanRef::from_raw(indices) };
    if indices.kind() == ARRAY {
        let numbers = indices
            .children()
            .filter(|value| value.kind() == NUMBER)
            .map(PlanRef::scalar_number);
        mark_edges(&mut flags, numbers);
    }
    own_slice(&flags)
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

fn can_exchange_levels_for(p: PlanRef<'_>, first: i32, second: i32) -> bool {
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

#[no_mangle]
pub unsafe extern "C" fn new_floor(
    p: *mut Json,
    index: i32,
    from: *mut Json,
    options: *mut Json,
) -> *mut Json {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let current: *mut Json = at(a, index);
    if index < 0
        || index > count(a)
        || (!current.is_null()
            && !is(
                current,
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ))
    {
        return null_mut::<Json>();
    }
    let l: *mut Json = add_level(p, null_mut::<Json>(), false);
    if l.is_null() {
        return null_mut::<Json>();
    }
    if !current.is_null() {
        // The new level was added last. Move it into place.
        PlanEdit::from_raw(a).move_slot(count(a) - 1, index);
    }
    if (*text(options, c"name".as_ptr().cast_mut())) != 0 {
        setstr(
            l,
            c"name".as_ptr().cast_mut(),
            text(options, c"name".as_ptr().cast_mut()),
        );
    }
    if num(options, c"height".as_ptr().cast_mut()) > 0.0f64 {
        setnum(
            l,
            c"height".as_ptr().cast_mut(),
            num(options, c"height".as_ptr().cast_mut()),
        );
    }
    if num(options, c"floorThickness".as_ptr().cast_mut()) > 0.0f64 {
        setnum(
            l,
            c"floorThickness".as_ptr().cast_mut(),
            num(options, c"floorThickness".as_ptr().cast_mut()),
        );
    }
    renumber(PlanEdit::from_raw(p));
    if !from.is_null() {
        derive_walls(p, from, l, false);
    }
    return l;
}

#[no_mangle]
pub unsafe extern "C" fn insert_level(p: *mut Json, index: i32) -> bool {
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    return !l.is_null() && !new_floor(p, index, l, null_mut::<Json>()).is_null();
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
    renumber(plan);
    true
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
                let plan = EncodedPlan::new(doc.0.plan).unwrap();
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
            unsafe { assert!(save_step(&raw mut *self.0, c"Edit".as_ptr().cast_mut())) };
            self.check();
        }

        fn travel(&mut self, delta: i32) -> bool {
            let moved = unsafe { travel(&raw mut *self.0, delta) };
            self.check();
            moved
        }

        fn plan(&self) -> String {
            let plan = unsafe { EncodedPlan::new(self.0.plan) }.unwrap();
            String::from_utf8(plan.text.as_bytes().to_vec()).unwrap()
        }

        fn model(&self, step: usize) -> &[*mut HistoryField] {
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
                for &f in list {
                    *held.entry(f).or_default() += 1;
                }
            }
            for (&f, &refs) in &held {
                assert_eq!(unsafe { (*f).refs }, refs);
                bytes += size_of::<HistoryField>() + unsafe { (*f).len };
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
        let empty = unsafe { assemble_fields(&[], &[]) }.unwrap();
        assert_eq!(empty.as_bytes(), b"{}");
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
