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

/// Borrow a node's children. Null and empty nodes have none.
///
/// # Safety
/// `j` must be null or a valid node. Nothing may add, remove or reorder its
/// children while the slice is in use.
unsafe fn child_slice<'a>(j: *mut Json) -> &'a [*mut Json] {
    if count(j) <= 0 || (*j).child.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts((*j).child, (*j).n as usize)
    }
}

/// Borrow a node's children for reordering.
///
/// # Safety
/// As `child_slice`, and nothing else may read the child array meanwhile.
unsafe fn child_slice_mut<'a>(j: *mut Json) -> &'a mut [*mut Json] {
    if count(j) <= 0 || (*j).child.is_null() {
        &mut []
    } else {
        std::slice::from_raw_parts_mut((*j).child, (*j).n as usize)
    }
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

#[no_mangle]
pub unsafe extern "C" fn isolate_entities(p: *mut Json, ids: *mut Json) {
    for &group in &COLLECTIONS {
        if [c"levels", c"cadBlockDefs", c"layerSets", c"textures"].contains(&group) {
            continue;
        }
        let list: *mut Json = get(p, group.as_ptr().cast_mut());
        if list.is_null() {
            continue;
        }
        let entities = child_slice_mut(list);
        let mut kept = 0;
        for i in 0..entities.len() {
            let o = entities[i];
            if !get(ids, id(o)).is_null()
                || (group == c"openings" && flag(ids, text(o, c"wallId".as_ptr().cast_mut())))
                || (group == c"roofPlanes"
                    && !get(ids, text(o, c"dormerId".as_ptr().cast_mut())).is_null())
            {
                entities[kept] = o;
                kept += 1;
            } else {
                drop(o);
            }
        }
        (*list).n = kept as i32;
    }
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

unsafe fn defaults(obj: *mut Json, key: *mut i8, x: f64) {
    if get(obj, key).is_null() {
        setnum(obj, key, x);
    }
}

unsafe fn valid_point(j: *mut Json) -> bool {
    return !j.is_null()
        && (*j).kind == OBJECT
        && fabs(number(j, c"x".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64
        && fabs(number(j, c"y".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn restack(p: *mut Json) {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut base: i32 = 0;
    while (base + 1 < count(a)
        && (is(
            at(a, base),
            c"kind".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        base += 1;
    }
    let floor: *mut Json = at(a, base);
    if !is(
        floor,
        c"kind".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
    ) {
        setstr(
            floor,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        );
    }
    setnum(floor, c"elevation".as_ptr().cast_mut(), 0.0f64);
    {
        let mut i: i32 = base + 1;
        while i < count(a) {
            {
                let prev: *mut Json = at(a, i - 1);
                let l: *mut Json = at(a, i);
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(prev, c"elevation".as_ptr().cast_mut())
                        + num(prev, c"height".as_ptr().cast_mut())
                        + num(l, c"floorThickness".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = base - 1;
        while i >= 0 {
            {
                let above: *mut Json = at(a, i + 1);
                let l: *mut Json = at(a, i);
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(above, c"elevation".as_ptr().cast_mut())
                        - num(above, c"floorThickness".as_ptr().cast_mut())
                        - num(l, c"height".as_ptr().cast_mut()),
                );
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn assign_entity_id(obj: *mut Json, collection: *mut i8) {
    static SERIAL: AtomicU32 = AtomicU32::new(1);
    let prefix = char::from(*collection as u8);
    let seconds = time(null_mut::<i64>()) as u64;
    let ticks = clock() as u32;
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let name = c_text(format!("{prefix}{seconds:x}-{ticks:x}-{serial:x}"));
    setstr(obj, c"id".as_ptr().cast_mut(), name.as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn create(p: *mut Json, collection: *mut i8, level: *mut i8) -> *mut Json {
    let mut a: *mut Json = get(p, collection);
    if a.is_null() {
        a = put(p, collection, node(ARRAY));
    }
    let obj: *mut Json = push(a, node(OBJECT));
    assign_entity_id(obj, collection);
    if !level.is_null() {
        setstr(obj, c"levelId".as_ptr().cast_mut(), level);
    }
    return obj;
}

unsafe fn fill(obj: *mut Json, key: *mut i8, kind: i32) {
    if get(obj, key).is_null() {
        put(obj, key, node(kind));
    }
}

unsafe fn normalize_schedules(p: *mut Json) {
    let a: *mut Json = get(p, c"planSchedules".as_ptr().cast_mut());
    if !a.is_null() && (*a).kind != ARRAY {
        unset(p, c"planSchedules".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = count(a) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(a, i);
                if (*id(r)) == 0
                    || (*text(r, c"scheduleId".as_ptr().cast_mut())) == 0
                    || !valid_point(get(r, c"at".as_ptr().cast_mut()))
                    || find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(r, c"levelId".as_ptr().cast_mut()),
                    )
                    .is_null()
                {
                    remove_at(a, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if num(r, c"size".as_ptr().cast_mut()) <= 0.0f64 {
                    setnum(r, c"size".as_ptr().cast_mut(), 6.0f64);
                }
            }
            i -= 1;
        }
    }
}

/* Keep the editable per-floor label independent of any particular room.
The position itself follows the footprint and need not be saved. */

unsafe fn normalize_living_labels(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if get(p, c"livingAreaLabels".as_ptr().cast_mut()).is_null()
        || (*get(p, c"livingAreaLabels".as_ptr().cast_mut())).kind != OBJECT
    {
        put(p, c"livingAreaLabels".as_ptr().cast_mut(), node(OBJECT));
    }
    let labels: *mut Json = get(p, c"livingAreaLabels".as_ptr().cast_mut());
    {
        let mut i: i32 = count(labels) - 1;
        while i >= 0 {
            if (*at(labels, i)).kind != OBJECT || find_id(levels, (*at(labels, i)).key).is_null() {
                remove_at(labels, i);
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            fill(labels, id(at(levels, i)), OBJECT);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn gable_covers(line: *mut Json, opening: *mut i8) -> bool {
    if opening.is_null() || (*opening) == 0 {
        return false;
    }
    if is(line, c"openingId".as_ptr().cast_mut(), opening) {
        return true;
    }
    let links: *mut Json = get(line, c"otherOpeningIds".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(links) {
            if strcmp(str(at(links, k)), opening) == 0 {
                return true;
            }
            k += 1;
        }
    }
    return false;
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

unsafe fn migrate(p: *mut Json) -> bool {
    if (num(p, c"version".as_ptr().cast_mut()) != 1.0f64
        && num(p, c"version".as_ptr().cast_mut()) != 2.0f64)
        || get(p, c"walls".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let old: bool = num(p, c"version".as_ptr().cast_mut()) == 1.0f64;
    let had_roof: bool =
        (get(p, c"roofPlanes".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    normalize_schedules(p);
    setnum(p, c"version".as_ptr().cast_mut(), 2.0f64);
    if (*text(p, c"ifcProjectId".as_ptr().cast_mut())) == 0 {
        assign_project_id(p);
    }
    {
        let mut i: i32 = 0;
        while (i < (COLLECTIONS.len() as i32)) {
            {
                fill(p, COLLECTIONS[i as usize].as_ptr().cast_mut(), ARRAY);
                let a: *mut Json = get(p, COLLECTIONS[i as usize].as_ptr().cast_mut());
                if (*a).kind != ARRAY {
                    return false;
                }
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        if (*at(a, k)).kind != OBJECT {
                            return false;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    fill(p, c"settings".as_ptr().cast_mut(), OBJECT);
    fill(p, c"materials".as_ptr().cast_mut(), OBJECT);
    fill(p, c"layers3d".as_ptr().cast_mut(), OBJECT);
    let s: *mut Json = settings(p);
    if (*s).kind != OBJECT {
        return false;
    }
    if get(s, c"autoRoof".as_ptr().cast_mut()).is_null() {
        setbool(s, c"autoRoof".as_ptr().cast_mut(), !old && !had_roof);
    }
    defaults(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64);
    defaults(s, c"roofThickness".as_ptr().cast_mut(), 8.75f64);
    defaults(s, c"eaveOverhang".as_ptr().cast_mut(), 18.0f64);
    defaults(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64);
    defaults(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64);
    defaults(s, c"fasciaHeight".as_ptr().cast_mut(), 7.25f64);
    if get(s, c"roofFraming".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"roofFraming".as_ptr().cast_mut(),
            c"rafters".as_ptr().cast_mut(),
        );
    }
    if get(s, c"roofMaterial".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"roofMaterial".as_ptr().cast_mut(),
            c"roof-shingle-charcoal".as_ptr().cast_mut(),
        );
    }
    if get(s, c"soffit".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"soffit".as_ptr().cast_mut(),
            c"boxed".as_ptr().cast_mut(),
        );
    }
    if get(s, c"gutters".as_ptr().cast_mut()).is_null() {
        setbool(s, c"gutters".as_ptr().cast_mut(), true);
    }
    defaults(s, c"exteriorWallThickness".as_ptr().cast_mut(), 6.0f64);
    defaults(s, c"interiorWallThickness".as_ptr().cast_mut(), 4.5f64);
    defaults(s, c"ceilingHeight".as_ptr().cast_mut(), 96.0f64);
    defaults(s, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    if !get(s, c"roomLabels".as_ptr().cast_mut()).is_null() {
        let labels: *mut Json = get(s, c"roomLabels".as_ptr().cast_mut());
        if num(labels, c"rev".as_ptr().cast_mut()) < 2.0f64 {
            unset(labels, c"unspecified".as_ptr().cast_mut());
        }
        setnum(labels, c"rev".as_ptr().cast_mut(), 2.0f64);
    }
    defaults(s, c"northAngle".as_ptr().cast_mut(), 0.0f64);
    defaults(s, c"latitude".as_ptr().cast_mut(), 39.1f64);
    defaults(s, c"longitude".as_ptr().cast_mut(), -94.6f64);
    fill(s, c"door".as_ptr().cast_mut(), OBJECT);
    fill(s, c"window".as_ptr().cast_mut(), OBJECT);
    normalize_plan_units(p);
    defaults(
        get(s, c"door".as_ptr().cast_mut()),
        c"width".as_ptr().cast_mut(),
        36.0f64,
    );
    defaults(
        get(s, c"door".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
        80.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"width".as_ptr().cast_mut(),
        36.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
        48.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"sill".as_ptr().cast_mut(),
        32.0f64,
    );
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(levels) == 0 {
        push(levels, node(OBJECT));
    }
    if count(levels) > 256 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if (*id(l)) == 0 {
                    let name = c_text(format!("L{}", i + 1));
                    setstr(l, c"id".as_ptr().cast_mut(), name.as_ptr().cast_mut());
                }
                if find_id(levels, id(l)) != l {
                    return false;
                }
                if (*text(l, c"name".as_ptr().cast_mut())) == 0 {
                    let name = c_text(format!("Floor {}", i + 1));
                    setstr(l, c"name".as_ptr().cast_mut(), name.as_ptr().cast_mut());
                }
                defaults(
                    l,
                    c"height".as_ptr().cast_mut(),
                    num(s, c"ceilingHeight".as_ptr().cast_mut()),
                );
                defaults(
                    l,
                    c"floorThickness".as_ptr().cast_mut(),
                    num(s, c"floorThickness".as_ptr().cast_mut()),
                );
                if !is(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) {
                    setstr(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut());
                }
                if num(l, c"height".as_ptr().cast_mut()) <= 0.0f64
                    || num(l, c"height".as_ptr().cast_mut()) > 100000.0f64
                    || fabs(num(l, c"floorThickness".as_ptr().cast_mut())) > 100000.0f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    restack(p);
    let mut first: *mut i8 = id(at(levels, 0));
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                first = id(at(levels, i));
                break 'cycle4;
            }
            i += 1;
        }
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !valid_point(get(w, c"a".as_ptr().cast_mut()))
                    || !valid_point(get(w, c"b".as_ptr().cast_mut()))
                    || (*id(w)) == 0
                {
                    return false;
                }
                defaults(
                    w,
                    c"height".as_ptr().cast_mut(),
                    num(s, c"ceilingHeight".as_ptr().cast_mut()),
                );
                defaults(
                    w,
                    c"thickness".as_ptr().cast_mut(),
                    num(s, c"exteriorWallThickness".as_ptr().cast_mut()),
                );
                if num(w, c"height".as_ptr().cast_mut()) < 0.0f64
                    || num(w, c"height".as_ptr().cast_mut()) > 100000.0f64
                    || fabs(num(w, c"thickness".as_ptr().cast_mut())) > 100000.0f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 1;
        while i <= 4 {
            if i != 2 {
                let a: *mut Json = get(p, COLLECTIONS[i as usize].as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(a) {
                        if (*text(at(a, j), c"levelId".as_ptr().cast_mut())) == 0 {
                            setstr(at(a, j), c"levelId".as_ptr().cast_mut(), first);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                defaults(o, c"sill".as_ptr().cast_mut(), 0.0f64);
                defaults(o, c"width".as_ptr().cast_mut(), 36.0f64);
                defaults(o, c"height".as_ptr().cast_mut(), 80.0f64);
                if (*text(o, c"kind".as_ptr().cast_mut())) == 0 {
                    setstr(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if count(sets) == 0 {
        let l: *mut Json = push(sets, node(OBJECT));
        setstr(l, c"id".as_ptr().cast_mut(), c"working".as_ptr().cast_mut());
        setstr(
            l,
            c"name".as_ptr().cast_mut(),
            c"Working Plan".as_ptr().cast_mut(),
        );
    }
    if find_id(sets, text(p, c"activeLayerSet".as_ptr().cast_mut())).is_null() {
        setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(at(sets, 0)));
    }
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            fill(at(sets, i), c"overrides".as_ptr().cast_mut(), OBJECT);
            i += 1;
        }
    }
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if !valid_point(get(r, c"baseB".as_ptr().cast_mut()))
                    && (valid_point(get(r, c"baseA".as_ptr().cast_mut())) as i32) != 0
                {
                    setpt(
                        r,
                        c"baseB".as_ptr().cast_mut(),
                        sub(
                            pt(r, c"baseA".as_ptr().cast_mut()),
                            perp(pt(r, c"up".as_ptr().cast_mut())),
                        ),
                    );
                }
                defaults(r, c"thickness".as_ptr().cast_mut(), 9.0f64);
                if (*text(r, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(r, c"levelId".as_ptr().cast_mut(), first);
                }
            }
            i += 1;
        }
    }
    remove_duplicate_walls(p);
    normalize_wall_types(p, true, old);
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
    normalize_structure(p, true);
    normalize_stairs(p, true);
    normalize_frames(p, true);
    normalize_materials(p);
    normalize_cabinets(p);
    normalize_fixtures(p, true);
    normalize_plants(p);
    normalize_cad(p);
    normalize_imports(p, true);
    normalize_trim(p, true);
    normalize_electrical(p, true);
    normalize_mep(p, true);
    normalize_layout(p, true);
    normalize_dimensions(p, true);
    normalize_cameras(p, true);
    normalize_solar(p, true);
    normalize_render(p, true);
    site_normalize(p, true);
    normalize_living_labels(p);
    normalize_regions(p);
    prune_layers(p);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn entity_collection(group: *mut i8) -> bool {
    let group = c_bytes(group);
    COLLECTIONS.iter().any(|name| name.to_bytes() == group)
}

#[no_mangle]
pub unsafe extern "C" fn entity_group(p: *mut Json, item: *mut Json) -> *mut i8 {
    let mut position: i32 = 0;
    return entity_position(p, item, &raw mut position);
}

#[no_mangle]
pub unsafe extern "C" fn entity_position(
    p: *mut Json,
    item: *mut Json,
    index: *mut i32,
) -> *mut i8 {
    (*index) = -1i32;
    if item.is_null() {
        return c"".as_ptr().cast_mut();
    }
    if item == get(p, c"foundation".as_ptr().cast_mut()) && flag(item, c"built".as_ptr().cast_mut())
    {
        return c"foundation".as_ptr().cast_mut();
    }
    let find = |owner: *mut Json, groups: &[&'static CStr]| {
        groups.iter().find_map(|group| {
            let list = child_slice(get(owner, group.as_ptr().cast_mut()));
            let found = list.iter().position(|&o| o == item)?;
            Some((group.as_ptr().cast_mut(), found as i32))
        })
    };
    if let Some((group, found)) = find(p, &COLLECTIONS) {
        (*index) = found;
        return group;
    }
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if t == item {
        return c"terrain".as_ptr().cast_mut();
    }
    if let Some((group, found)) = find(p, &[c"livingAreaLabels", c"sunShadows"])
        .or_else(|| find(t, &[c"points", c"lines", c"modifiers", c"breaks"]))
    {
        (*index) = found;
        return group;
    }
    if automatic_room(item) {
        c"roomTags".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn entity_type(group: *mut i8) -> *mut i8 {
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
    let wanted = c_bytes(group);
    NAMES
        .iter()
        .find(|(name, _)| name.to_bytes() == wanted)
        .map_or(group, |(_, kind)| kind.as_ptr().cast_mut())
}

#[no_mangle]
pub unsafe extern "C" fn entity_kind(group: *mut i8, o: *mut Json) -> *mut i8 {
    if strcmp(group, c"annotations".as_ptr().cast_mut()) == 0 {
        if is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) {
            return c"north-arrow".as_ptr().cast_mut();
        }
        if is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) {
            return c"revision-cloud".as_ptr().cast_mut();
        }
        if (*text(o, c"kind".as_ptr().cast_mut())) != 0 {
            return text(o, c"kind".as_ptr().cast_mut());
        }
    }
    return entity_type(group);
}

/* Layer references are typed. A wall and a fixture imported with the same
identifier can still have separate layers. The identifier may contain ':'. */

unsafe fn type_prefix(key: *mut i8, type_: *mut i8) -> bool {
    c_bytes(key)
        .strip_prefix(c_bytes(type_))
        .is_some_and(|rest| rest.starts_with(b":"))
}

unsafe fn layer_ref(p: *mut Json, entry: *mut Json, o: *mut Json, fallback: *mut i8) -> bool {
    let key: *mut i8 = (*entry).key;
    let sep: *mut i8 = if !key.is_null() {
        strchr(key, 58)
    } else {
        null_mut::<i8>()
    };
    if sep.is_null() || o.is_null() {
        return false;
    }
    let identifier: *mut i8 = if (*id(o) as i32) != 0 {
        id(o)
    } else {
        (*o).key
    };
    if identifier.is_null() || (*identifier) == 0 || !(strcmp(sep.offset(1isize), identifier) == 0)
    {
        return false;
    }
    let group: *mut i8 = entity_group(p, o);
    if (*group) == 0 {
        return false;
    }
    if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0
        && (type_prefix(key, c"room-label".as_ptr().cast_mut()) as i32) != 0
    {
        return fallback.is_null()
            || strcmp(fallback, c"room-labels".as_ptr().cast_mut()) == 0
            || strcmp(fallback, c"room-dims".as_ptr().cast_mut()) == 0;
    }
    return (type_prefix(key, entity_kind(group, o)) as i32) != 0
        || (type_prefix(key, group) as i32) != 0
        || (strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"mepRun".as_ptr().cast_mut()) as i32) != 0)
        || (strcmp(group, c"walkPaths".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"walkPath".as_ptr().cast_mut()) as i32) != 0)
        || (strcmp(group, c"annotations".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"annotation".as_ptr().cast_mut()) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn clear_layer(p: *mut Json, o: *mut Json) {
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    {
        let mut i: i32 = count(over) - 1;
        while i >= 0 {
            if layer_ref(p, at(over, i), o, null_mut::<i8>()) {
                remove_at(over, i);
            }
            i -= 1;
        }
    }
    if !over.is_null() && count(over) == 0 {
        unset(p, c"objectLayers".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn set_object_layer(p: *mut Json, o: *mut Json, layer: *mut i8) {
    if o.is_null() {
        return;
    }
    let group: *mut i8 = entity_group(p, o);
    let kind = c_bytes(entity_kind(group, o));
    let identifier = c_bytes(
        if matches!(
            c_bytes(group),
            b"livingAreaLabels" | b"sunShadows" | b"terrain"
        ) {
            (*o).key
        } else {
            id(o)
        },
    );
    if kind.is_empty() || identifier.is_empty() {
        return;
    }
    // Clearing the old layer can free the text that `layer` points to.
    let key = c_text([kind, b":", identifier].concat());
    let value = c_text(c_bytes(layer));
    clear_layer(p, o);
    if !value.is_empty() {
        setstr(
            ensure(p, c"objectLayers".as_ptr().cast_mut(), OBJECT),
            key.as_ptr().cast_mut(),
            value.as_ptr().cast_mut(),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn object_layer(p: *mut Json, o: *mut Json, fallback: *mut i8) -> *mut i8 {
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    if !o.is_null() && count(over) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(over) {
                {
                    let entry: *mut Json = at(over, i);
                    if (*str(entry) as i32) != 0 && (layer_ref(p, entry, o, fallback) as i32) != 0 {
                        return str(entry);
                    }
                }
                i += 1;
            }
        }
    }
    return fallback;
}

unsafe fn prune_layers(p: *mut Json) {
    let mut users: *mut Json = get(p, c"userLayers".as_ptr().cast_mut());
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    if !users.is_null() && ((*users).kind != ARRAY || count(users) == 0) {
        unset(p, c"userLayers".as_ptr().cast_mut());
        users = null_mut::<Json>();
    }
    if over.is_null() {
        return;
    }
    if (*over).kind != OBJECT {
        unset(p, c"objectLayers".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = count(over) - 1;
        while i >= 0 {
            {
                let e: *mut Json = at(over, i);
                let layer: *mut i8 = str(e);
                let key: *mut i8 = (*e).key;
                let sep: *mut i8 = if !key.is_null() {
                    strchr(key, 58)
                } else {
                    null_mut::<i8>()
                };
                let mut gone: bool = (*layer) == 0
                    || sep.is_null()
                    || (*sep.offset(1isize)) == 0
                    || (strncmp(layer, c"user:".as_ptr().cast_mut(), 5usize) == 0
                        && find_id(users, layer.offset(5isize)).is_null());
                if !gone {
                    let id0: *mut i8 = sep.offset(1isize);
                    if (type_prefix(key, c"room".as_ptr().cast_mut()) as i32) != 0
                        || (type_prefix(key, c"room-label".as_ptr().cast_mut()) as i32) != 0
                    {
                        gone = strncmp(id0, c"auto:".as_ptr().cast_mut(), 5usize) != 0
                            && find_id(get(p, c"roomTags".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"wall".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"walls".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"opening".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"openings".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"object".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"objects".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"living-area".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"levels".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"sunshadow".as_ptr().cast_mut()) {
                        gone = get(get(p, c"sunShadows".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"sunangle".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"sunAngles".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"terrain".as_ptr().cast_mut()) {
                        gone = get(p, c"terrain".as_ptr().cast_mut()).is_null();
                    } else if type_prefix(key, c"foundation".as_ptr().cast_mut()) {
                        gone = !flag(
                            get(p, c"foundation".as_ptr().cast_mut()),
                            c"built".as_ptr().cast_mut(),
                        );
                    }
                }
                if gone {
                    remove_at(over, i);
                }
            }
            i -= 1;
        }
    }
    if count(over) == 0 {
        unset(p, c"objectLayers".as_ptr().cast_mut());
    }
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

#[no_mangle]
pub unsafe extern "C" fn visibility(p: *mut Json, three: bool) -> *mut Json {
    return if (three as i32) != 0 {
        get(p, c"layers3d".as_ptr().cast_mut())
    } else {
        get(
            find_id(
                get(p, c"layerSets".as_ptr().cast_mut()),
                text(p, c"activeLayerSet".as_ptr().cast_mut()),
            ),
            c"overrides".as_ptr().cast_mut(),
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn visible(p: *mut Json, layer: *mut i8, three: bool) -> bool {
    if layer.is_null() || (*layer) == 0 {
        return true;
    }
    let over: *mut Json = visibility(p, three);
    if !get(over, layer).is_null() {
        return flag(over, layer);
    }
    if ((three as i32) != 0
        && (strcmp(layer, c"plumbing".as_ptr().cast_mut()) == 0
            || strcmp(layer, c"hvac".as_ptr().cast_mut()) == 0
            || strcmp(layer, c"room-labels-3d".as_ptr().cast_mut()) == 0))
        || (!three && strcmp(layer, c"opening-headers".as_ptr().cast_mut()) == 0)
        || strcmp(layer, c"framing".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"framing-labels".as_ptr().cast_mut()) == 0
    {
        return false;
    }
    if strncmp(layer, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
        return option(
            find_id(
                get(p, c"userLayers".as_ptr().cast_mut()),
                layer.offset(5isize),
            ),
            if (three as i32) != 0 {
                c"visible3d".as_ptr().cast_mut()
            } else {
                c"visible".as_ptr().cast_mut()
            },
            true,
        );
    }
    return true;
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
    for (&field, text) in child_slice(p).iter().zip(plan.fields()) {
        let key = c_bytes((*field).key);
        let list = if display_field(key) {
            &mut view
        } else {
            &mut model
        };
        doc.bytes += size_of::<*mut HistoryField>();
        if let Some(stored) = list.retain(text) {
            doc.bytes += size_of::<HistoryField>() + text.len();
            if !sheet_field(key) {
                (*stored).drawing_stamp = json_stamp(0, field);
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

unsafe fn room_stamp(p: *mut Json) -> u64 {
    let tags = child_slice(get(p, c"roomTags".as_ptr().cast_mut()));
    if tags.is_empty() {
        return 0;
    }
    let walls = json_stamp(0, get(p, c"walls".as_ptr().cast_mut()));
    tags.iter().fold(walls, |stamp, &tag| {
        [c"id", c"levelId", c"at"].iter().fold(stamp, |stamp, key| {
            json_stamp(stamp, get(tag, key.as_ptr().cast_mut()))
        })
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

unsafe fn roof_stamp(p: *mut Json) -> u64 {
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
    let s: *mut Json = settings(p);
    let automatic = flag(s, c"autoRoof".as_ptr().cast_mut());
    let sets = &SETS[..if automatic { SETS.len() } else { 3 }];
    let stamp = sets.iter().fold(
        json_stamp(0, get(s, c"autoRoof".as_ptr().cast_mut())),
        |stamp, set| json_stamp(stamp, get(p, set.as_ptr().cast_mut())),
    );
    child_slice(s)
        .iter()
        .filter(|&&field| roof_setting(c_bytes((*field).key)))
        .fold(stamp, |stamp, &field| json_stamp(stamp, field))
}

/// Give the document a plan, which it then owns, and refresh what depends on it.
///
/// # Safety
/// The caller must already have dropped or handed over the previous plan. The
/// terrain code reads the document through `d`, so hold no reference to it.
unsafe fn install_plan(d: *mut Document, p: *mut Json) {
    (*d).plan = p;
    terrain_reset(d);
    (*d).room_stamp = room_stamp(p);
    (*d).roof_stamp = roof_stamp(p);
    (*d).shadow_stamp = shadow_revision(p);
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
    remove_duplicate_walls((*d).plan);
    normalize_wall_types((*d).plan, false, false);
    normalize_openings((*d).plan, false);
    prune_roof_links((*d).plan);
    normalize_decks((*d).plan, false);
    if room_stamp((*d).plan) != (*d).room_stamp {
        center_room_tags((*d).plan);
        (*d).room_stamp = room_stamp((*d).plan);
    }
    normalize_room_tags((*d).plan);
    normalize_cabinets((*d).plan);
    normalize_fixtures((*d).plan, false);
    normalize_plants((*d).plan);
    normalize_cad((*d).plan);
    normalize_imports((*d).plan, false);
    normalize_trim((*d).plan, false);
    normalize_electrical((*d).plan, false);
    normalize_mep((*d).plan, false);
    if !sync_foundation((*d).plan, false) {
        (*d).edit_error = wide_ptr!("The foundation could not be rebuilt. Check the first-floor walls. The previous plan was restored.");
    } else if roof_stamp((*d).plan) != (*d).roof_stamp && !roof_update((*d).plan) {
        (*d).edit_error = wide_ptr!("The roof could not be rebuilt. Check the roof outlines and openings. The previous plan was restored.");
    }
    if !(*d).edit_error.is_null() {
        travel(d, 0);
        return false;
    }
    (*d).roof_stamp = roof_stamp((*d).plan);
    normalize_structure((*d).plan, false);
    normalize_stairs((*d).plan, false);
    normalize_frames((*d).plan, false);
    normalize_schedules((*d).plan);
    normalize_layout((*d).plan, false);
    normalize_dimensions((*d).plan, false);
    normalize_cameras((*d).plan, false);
    normalize_solar((*d).plan, false);
    normalize_render((*d).plan, false);
    site_normalize((*d).plan, false);
    terrain_commit(d);
    normalize_living_labels((*d).plan);
    normalize_regions((*d).plan);
    if !adopt_finishes((*d).plan) {
        (*d).edit_error = wide_ptr!(
            "The plan could not include the selected materials. The previous plan was restored."
        );
        travel(d, 0);
        return false;
    }
    prune_layers((*d).plan);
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

#[no_mangle]
pub unsafe extern "C" fn has_paint(p: *mut Json, w: *mut Json) -> bool {
    let materials: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(materials) {
            if !owner_slot(at(materials, i), w).is_null() {
                return true;
            }
            i += 1;
        }
    }
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(regions) {
            if is(at(regions, i), c"wallId".as_ptr().cast_mut(), id(w)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn copy_finishes(p: *mut Json, o: *mut Json, to: *mut Json) {
    let list: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    for i in (0..count(list)).rev() {
        let entry: *mut Json = at(list, i);
        let slot: *mut i8 = owner_slot(entry, o);
        if slot.is_null() {
            continue;
        }
        if let Some(key) = binding_key(&[c_bytes(id(to)), b":", c_bytes(slot)]) {
            setstr(list, key.as_ptr().cast_mut(), str(entry));
        }
    }
}

unsafe fn split_finishes(p: *mut Json, w: *mut Json, r: *mut Json, at0: f64, length0: f64) {
    if !has_paint(p, w) {
        return;
    }
    copy_finishes(p, w, r);
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = count(regions) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(regions, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let from: f64 = if (flag(o, c"full".as_ptr().cast_mut()) as i32) != 0
                    && get(o, c"from".as_ptr().cast_mut()).is_null()
                {
                    0.0f64
                } else {
                    num(o, c"s0".as_ptr().cast_mut())
                };
                let to: f64 = if (flag(o, c"full".as_ptr().cast_mut()) as i32) != 0
                    && get(o, c"to".as_ptr().cast_mut()).is_null()
                {
                    length0
                } else {
                    num(o, c"s1".as_ptr().cast_mut())
                };
                if to <= at0 {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut next: *mut Json = o;
                if from < at0 {
                    next = create(p, c"wallRegions".as_ptr().cast_mut(), null_mut::<i8>());
                    copy_fields(next, o);
                    let layer: *mut i8 = object_layer(p, o, null_mut::<i8>());
                    if !layer.is_null() {
                        set_object_layer(p, next, layer);
                    }
                    setnum(o, c"s1".as_ptr().cast_mut(), at0);
                    unset(o, c"to".as_ptr().cast_mut());
                    unset(next, c"from".as_ptr().cast_mut());
                    copy_finishes(p, o, next);
                }
                setnum(next, c"s0".as_ptr().cast_mut(), fmax(0.0f64, from - at0));
                setnum(next, c"s1".as_ptr().cast_mut(), to - at0);
                setstr(next, c"wallId".as_ptr().cast_mut(), id(r));
            }
            i -= 1;
        }
    }
    let mut f: Faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
    let list: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut sides: [*mut Json; 2] = [w, r];
    if !f.limited {
        {
            let mut k: i32 = 0;
            while k < 2 {
                {
                    let wall0: *mut Json = sides[k as usize];
                    {
                        let mut i: i32 = count(list) - 1;
                        'cycle3: while i >= 0 {
                            {
                                let entry: *mut Json = at(list, i);
                                let slot: *mut i8 = owner_slot(entry, wall0);
                                if slot.is_null()
                                    || (strncmp(slot, c"left@".as_ptr().cast_mut(), 5usize) != 0
                                        && strncmp(slot, c"right@".as_ptr().cast_mut(), 6usize)
                                            != 0)
                                {
                                    {
                                        i -= 1;
                                        continue 'cycle3;
                                    }
                                }
                                let left: bool = (*slot.offset(0isize) as i32) == 108;
                                let mut present: bool = false;
                                let room: *mut i8 = strchr(slot, 64).offset(1isize);
                                {
                                    let mut j: i32 = 0;
                                    'cycle4: while j < f.edges {
                                        {
                                            let e: Stretch = *f.edge.offset(j as isize);
                                            if e.wall != wall0 {
                                                {
                                                    j += 1;
                                                    continue 'cycle4;
                                                }
                                            }
                                            let n: i32 =
                                                if (left as i32) != 0 { e.left } else { e.right };
                                            if (strcmp(
                                                room,
                                                (if n < 0 {
                                                    c"outside".as_ptr().cast_mut()
                                                } else {
                                                    id((*f.room.offset(n as isize)).tag)
                                                }),
                                            ) == 0)
                                            {
                                                present = true;
                                                break 'cycle4;
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                                if (present as i32) != 0
                                    && (shared_side(&raw mut f, wall0, left) as i32) != 0
                                {
                                    {
                                        i -= 1;
                                        continue 'cycle3;
                                    }
                                }
                                if present {
                                    let side: &[u8] = if left { b"left" } else { b"right" };
                                    let mut key = [c_bytes(id(wall0)), b":", side].concat();
                                    key.truncate(KEY_BYTES - 1);
                                    setstr(list, c_text(key).as_ptr().cast_mut(), str(entry));
                                }
                                remove_at(list, i);
                            }
                            i -= 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    free_faces(&raw mut f);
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

unsafe fn turn_finish_keys(p: *mut Json, w: *mut Json) {
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let writes: *mut Json = node(OBJECT);
    for i in (0..count(mats)).rev() {
        let entry: *mut Json = at(mats, i);
        let slot = owner_slot(entry, w);
        if slot.is_null() {
            continue;
        }
        let Some([side, suffix]) = opposite_slot(c_bytes(slot)) else {
            continue;
        };
        let Some(key) = binding_key(&[c_bytes(id(w)), b":", side, suffix]) else {
            continue;
        };
        setstr(writes, key.as_ptr().cast_mut(), str(entry));
        remove_at(mats, i);
    }
    merge_fields(mats, writes);
    drop(writes);
}

#[no_mangle]
pub unsafe extern "C" fn reflect_finishes(p: *mut Json, w: *mut Json) {
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    turn_finish_keys(p, w);
    {
        let mut i: i32 = 0;
        while i < count(regions) {
            {
                let region: *mut Json = at(regions, i);
                if is(region, c"wallId".as_ptr().cast_mut(), id(w)) {
                    setstr(
                        region,
                        c"side".as_ptr().cast_mut(),
                        if (is(
                            region,
                            c"side".as_ptr().cast_mut(),
                            c"left".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"right".as_ptr().cast_mut()
                        } else {
                            c"left".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn erase_materials(p: *mut Json, item: *mut Json) {
    let materials: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let n: usize = strlen(id(item));
    if n == 0 {
        return;
    }
    {
        let mut i: i32 = count(materials) - 1;
        while i >= 0 {
            {
                let key: *mut i8 = (*at(materials, i)).key;
                let section: *mut i8 = if !key.is_null() {
                    strchr(key, 64)
                } else {
                    null_mut::<i8>()
                };
                if !owner_slot(at(materials, i), item).is_null()
                    || (!section.is_null() && strcmp(section.offset(1isize), id(item)) == 0)
                {
                    remove_at(materials, i);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn clear_entity_bindings(p: *mut Json, item: *mut Json) {
    clear_layer(p, item);
    erase_materials(p, item);
}

#[no_mangle]
pub unsafe extern "C" fn erase(p: *mut Json, item: *mut Json) {
    if item.is_null() {
        return;
    }
    clear_entity_bindings(p, item);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    if find_id(get(p, c"walls".as_ptr().cast_mut()), id(item)) == item {
        let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
        {
            let mut j: i32 = count(regions) - 1;
            while j >= 0 {
                if is(at(regions, j), c"wallId".as_ptr().cast_mut(), id(item)) {
                    erase(p, at(regions, j));
                }
                j -= 1;
            }
        }
        {
            let mut i: i32 = count(ops) - 1;
            while i >= 0 {
                if is(at(ops, i), c"wallId".as_ptr().cast_mut(), id(item)) {
                    clear_layer(p, at(ops, i));
                    erase_materials(p, at(ops, i));
                    remove_at(ops, i);
                }
                i -= 1;
            }
        }
    }
    if !get(item, c"catalogId".as_ptr().cast_mut()).is_null() {
        if !cabinet_type(item).is_null() {
            let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
            {
                let mut i: i32 = count(objects) - 1;
                while i >= 0 {
                    if carries_object(item, at(objects, i)) {
                        erase(p, at(objects, i));
                    }
                    i -= 1;
                }
            }
        }
        let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
        {
            let mut i: i32 = count(wires) - 1;
            while i >= 0 {
                {
                    let wire: *mut Json = at(wires, i);
                    if (is(wire, c"from".as_ptr().cast_mut(), id(item)) as i32) != 0
                        || (is(wire, c"to".as_ptr().cast_mut(), id(item)) as i32) != 0
                    {
                        clear_layer(p, wire);
                        remove_at(wires, i);
                    }
                }
                i -= 1;
            }
        }
    }
    let mut site: [*mut i8; 4] = [
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(get(p, c"terrain".as_ptr().cast_mut()), site[j as usize]);
                {
                    let mut i: i32 = 0;
                    while i < count(a) {
                        if at(a, i) == item {
                            remove_at(a, i);
                            return;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 1;
        while (j < (COLLECTIONS.len() as i32) - 2) {
            {
                let a: *mut Json = get(p, COLLECTIONS[j as usize].as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        if at(a, k) == item {
                            remove_at(a, k);
                            return;
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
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

#[no_mangle]
pub unsafe extern "C" fn split_wall(p: *mut Json, w: *mut Json, mut pos: V) -> bool {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    pos = closest(pos, a, b);
    let s: f64 = dist(a, pos);
    if s < 1.0f64 || dist(b, pos) < 1.0f64 {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if ((is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && fabs(num(o, c"offset".as_ptr().cast_mut()) - s)
                        < num(o, c"width".as_ptr().cast_mut()) / 2.0f64 + 1.0f64)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    let r: *mut Json = create(p, c"walls".as_ptr().cast_mut(), null_mut::<i8>());
    copy_fields(r, w);
    unset(r, c"ifcGuid".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, w, null_mut::<i8>());
    if !layer.is_null() {
        set_object_layer(p, r, layer);
    }
    if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        let top: f64 = wall_top(w, s);
        setnum(w, c"heightB".as_ptr().cast_mut(), top);
        setnum(r, c"height".as_ptr().cast_mut(), top);
    }
    setpt(w, c"b".as_ptr().cast_mut(), pos);
    setpt(r, c"a".as_ptr().cast_mut(), pos);
    split_finishes(p, w, r, s, dist(a, b));
    dim_split(p, w, r, s);
    frame_transfer(p, w, r, true);
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(trim) {
            {
                let t: *mut Json = at(trim, i);
                if (is(t, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && (is(t, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut()) as i32) != 0
                {
                    setstr(t, c"wallId".as_ptr().cast_mut(), id(r));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if (is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && num(o, c"offset".as_ptr().cast_mut()) > s
                {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(r));
                    setnum(
                        o,
                        c"offset".as_ptr().cast_mut(),
                        num(o, c"offset".as_ptr().cast_mut()) - s,
                    );
                }
            }
            i += 1;
        }
    }
    return true;
}

/* Move all references before disposing of a duplicate or joining two runs.
Distances are measured from the new first endpoint, even on a reversed wall. */

unsafe fn switch_flag(o: *mut Json, key: *mut i8) {
    if flag(o, key) {
        unset(o, key);
    } else {
        setbool(o, key, true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn turn_opening(p: *mut Json, o: *mut Json) {
    switch_flag(o, c"hingeAtB".as_ptr().cast_mut());
    switch_flag(o, c"swingRight".as_ptr().cast_mut());
    let parts: *mut Json = get(
        get(o, c"mulled".as_ptr().cast_mut()),
        c"components".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(parts) {
            {
                let c: *mut Json = at(parts, i);
                setnum(
                    c,
                    c"x".as_ptr().cast_mut(),
                    num(o, c"width".as_ptr().cast_mut())
                        - num(c, c"x".as_ptr().cast_mut())
                        - num(c, c"width".as_ptr().cast_mut()),
                );
                switch_flag(c, c"hingeAtB".as_ptr().cast_mut());
                switch_flag(c, c"swingRight".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    if count(parts) == 0 {
        return;
    }
    child_slice_mut(parts).reverse();
    let mat: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let writes: *mut Json = node(OBJECT);
    let n: usize = strlen(id(o));
    {
        let mut i: i32 = count(mat) - 1;
        'cycle3: while i >= 0 {
            {
                let m: *mut Json = at(mat, i);
                let key: *mut i8 = (*m).key;
                if key.is_null()
                    || strncmp(key, id(o), n) != 0
                    || strncmp(key.offset(n as isize), c":c".as_ptr().cast_mut(), 2usize) != 0
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let mut end: *mut i8 = null_mut::<i8>();
                let k: i32 = strtol(key.offset(n as isize).offset(2isize), &raw mut end, 10);
                if ((*end as i32) != 58
                    || end == key.offset(n as isize).offset(2isize)
                    || k < 0
                    || k >= count(parts))
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let part = format!(":c{}", count(parts) - 1 - k);
                if let Some(name) = binding_key(&[c_bytes(id(o)), part.as_bytes(), c_bytes(end)]) {
                    setstr(writes, name.as_ptr().cast_mut(), str(m));
                    remove_at(mat, i);
                }
            }
            i -= 1;
        }
    }
    merge_fields(mat, writes);
    drop(writes);
}

unsafe fn transfer(p: *mut Json, from: *mut Json, to: *mut Json, origin: V, axis: V) {
    let reverse: bool = dot(vec(from), axis) < 0.0f64;
    frame_transfer(p, from, to, false);
    dim_transfer(p, from, to, origin, axis);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setnum(
                    o,
                    c"offset".as_ptr().cast_mut(),
                    dot(
                        sub(along(from, num(o, c"offset".as_ptr().cast_mut())), origin),
                        axis,
                    ),
                );
                if reverse {
                    turn_opening(p, o);
                }
                if from != to {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(trim) {
            {
                let t: *mut Json = at(trim, i);
                if !is(t, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if reverse {
                    if !get(t, c"end".as_ptr().cast_mut()).is_null() {
                        setstr(
                            t,
                            c"end".as_ptr().cast_mut(),
                            if (is(t, c"end".as_ptr().cast_mut(), c"a".as_ptr().cast_mut()) as i32)
                                != 0
                            {
                                c"b".as_ptr().cast_mut()
                            } else {
                                c"a".as_ptr().cast_mut()
                            },
                        );
                    }
                    if !get(t, c"side".as_ptr().cast_mut()).is_null() {
                        setstr(
                            t,
                            c"side".as_ptr().cast_mut(),
                            if (is(t, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut())
                                as i32)
                                != 0
                            {
                                c"right".as_ptr().cast_mut()
                            } else {
                                c"left".as_ptr().cast_mut()
                            },
                        );
                    }
                }
                if from != to {
                    setstr(t, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
    if from == to {
        return;
    }
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                let clips: *mut Json = get(r, c"clipWalls".as_ptr().cast_mut());
                if is(r, c"returnOf".as_ptr().cast_mut(), id(from)) {
                    setstr(r, c"returnOf".as_ptr().cast_mut(), id(to));
                }
                let mut seen: bool = false;
                {
                    let mut j: i32 = count(clips) - 1;
                    'cycle4: while j >= 0 {
                        {
                            let s: *mut i8 = str(at(clips, j));
                            if !(strcmp(s, id(from)) == 0) && !(strcmp(s, id(to)) == 0) {
                                {
                                    j -= 1;
                                    continue 'cycle4;
                                }
                            }
                            if seen {
                                remove_at(clips, j);
                            } else if strcmp(s, id(from)) == 0 {
                                drop(*(*clips).child.offset(j as isize));
                                (*(*clips).child.offset(j as isize)) = string_value(id(to));
                            }
                            seen = true;
                        }
                        j -= 1;
                    }
                }
            }
            i += 1;
        }
    }
}

/* When a wall extends, a full-height face still stops at the former joint.
When a stem slides, only explicitly positioned stops stay fixed in space. */

unsafe fn shift_regions(
    p: *mut Json,
    from: *mut Json,
    to: *mut Json,
    origin: V,
    axis: V,
    length0: f64,
    joining: bool,
) {
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    let reverse: bool = dot(vec(from), axis) < 0.0f64;
    let len: f64 = length(vec(from));
    let base: f64 = dot(
        sub(
            pt(
                from,
                if (reverse as i32) != 0 {
                    c"b".as_ptr().cast_mut()
                } else {
                    c"a".as_ptr().cast_mut()
                },
            ),
            origin,
        ),
        axis,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(regions) {
            {
                let o: *mut Json = at(regions, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let full: bool = flag(o, c"full".as_ptr().cast_mut());
                let mut low: f64 =
                    if (full as i32) != 0 && get(o, c"from".as_ptr().cast_mut()).is_null() {
                        0.0f64
                    } else {
                        num(o, c"s0".as_ptr().cast_mut())
                    };
                let mut high: f64 =
                    if (full as i32) != 0 && get(o, c"to".as_ptr().cast_mut()).is_null() {
                        len
                    } else {
                        num(o, c"s1".as_ptr().cast_mut())
                    };
                if reverse {
                    let tmp: f64 = low;
                    low = len - high;
                    high = len - tmp;
                    setstr(
                        o,
                        c"side".as_ptr().cast_mut(),
                        if (is(o, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32)
                            != 0
                        {
                            c"left".as_ptr().cast_mut()
                        } else {
                            c"right".as_ptr().cast_mut()
                        },
                    );
                    let first: *mut Json = copy(get(o, c"from".as_ptr().cast_mut()));
                    let last: *mut Json = copy(get(o, c"to".as_ptr().cast_mut()));
                    unset(o, c"from".as_ptr().cast_mut());
                    unset(o, c"to".as_ptr().cast_mut());
                    if !first.is_null() {
                        put(o, c"to".as_ptr().cast_mut(), first);
                    }
                    if !last.is_null() {
                        put(o, c"from".as_ptr().cast_mut(), last);
                    }
                }
                if (joining as i32) != 0 && (full as i32) != 0 {
                    if base > 0.01f64 {
                        ensure(o, c"from".as_ptr().cast_mut(), OBJECT);
                    }
                    if base + len < length0 - 0.01f64 {
                        ensure(o, c"to".as_ptr().cast_mut(), OBJECT);
                    }
                }
                if !full || !get(o, c"from".as_ptr().cast_mut()).is_null() {
                    setnum(o, c"s0".as_ptr().cast_mut(), low + base);
                }
                if !full || !get(o, c"to".as_ptr().cast_mut()).is_null() {
                    setnum(o, c"s1".as_ptr().cast_mut(), high + base);
                }
                if from != to {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn slide_wall_references(p: *mut Json, w: *mut Json, start: V, end: V) {
    let axis: V = unit(sub(end, start));
    dim_transfer(p, w, w, start, axis);
    shift_regions(p, w, w, start, axis, dist(start, end), false);
}

unsafe fn wall_end_height(w: *mut Json, end: bool) -> f64 {
    return if (end as i32) != 0 {
        number(
            w,
            c"heightB".as_ptr().cast_mut(),
            num(w, c"height".as_ptr().cast_mut()),
        )
    } else {
        num(w, c"height".as_ptr().cast_mut())
    };
}

unsafe fn same_data(a: *mut Json, b: *mut Json) -> bool {
    if a == b {
        return true;
    }
    let (Some(x), Some(y)) = (a.as_ref(), b.as_ref()) else {
        return false;
    };
    if x.kind != y.kind || x.n != y.n {
        return false;
    }
    match x.kind {
        STRING => c_bytes(x.value) == c_bytes(y.value),
        NUMBER | J_BOOL => x.number == y.number,
        OBJECT => child_slice(a)
            .iter()
            .all(|&field| same_data(field, get(b, (*field).key))),
        _ => child_slice(a)
            .iter()
            .zip(child_slice(b))
            .all(|(&x, &y)| same_data(x, y)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn reverse_wall(p: *mut Json, w: *mut Json) {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    let dir: V = unit(sub(a, b));
    transfer(p, w, w, b, dir);
    turn_finish_keys(p, w);
    shift_regions(p, w, w, b, dir, dist(a, b), false);
    if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        let h: f64 = num(w, c"height".as_ptr().cast_mut());
        setnum(
            w,
            c"height".as_ptr().cast_mut(),
            num(w, c"heightB".as_ptr().cast_mut()),
        );
        setnum(w, c"heightB".as_ptr().cast_mut(), h);
    }
    if !get(w, c"typeId".as_ptr().cast_mut()).is_null() {
        switch_flag(w, c"reverseLayers".as_ptr().cast_mut());
    }
    if !get(w, c"extSide".as_ptr().cast_mut()).is_null() {
        setstr(
            w,
            c"extSide".as_ptr().cast_mut(),
            if (is(
                w,
                c"extSide".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"right".as_ptr().cast_mut()
            } else {
                c"left".as_ptr().cast_mut()
            },
        );
    }
    if is(w, c"lock".as_ptr().cast_mut(), c"end".as_ptr().cast_mut()) {
        unset(w, c"lock".as_ptr().cast_mut());
    } else if !is(
        w,
        c"lock".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    ) {
        setstr(w, c"lock".as_ptr().cast_mut(), c"end".as_ptr().cast_mut());
    }
    setpt(w, c"a".as_ptr().cast_mut(), b);
    setpt(w, c"b".as_ptr().cast_mut(), a);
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

unsafe fn remove_duplicate_walls(p: *mut Json) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let n = count(walls);
    if n < 2 {
        return;
    }
    let mut grid = WallGrid::new(n as usize);
    let mut duplicate = vec![false; n as usize];
    for i in 0..n {
        let w: *mut Json = at(walls, i);
        let a: V = pt(w, c"a".as_ptr().cast_mut());
        let b: V = pt(w, c"b".as_ptr().cast_mut());
        let cell = WallGrid::cell(a, b);
        let same = grid
            .nearby(cell)
            .map(|index| at(walls, index as i32))
            .find(|&t| {
                is(
                    t,
                    c"levelId".as_ptr().cast_mut(),
                    text(w, c"levelId".as_ptr().cast_mut()),
                ) && same_run(
                    a,
                    b,
                    pt(t, c"a".as_ptr().cast_mut()),
                    pt(t, c"b".as_ptr().cast_mut()),
                )
            });
        let Some(same) = same else {
            grid.insert(i as usize, cell);
            continue;
        };
        duplicate[i as usize] = true;
        if c_bytes(id(w)) != c_bytes(id(same)) {
            absorb_duplicate(p, w, same);
        }
    }
    if duplicate.contains(&true) {
        let list = child_slice_mut(walls);
        let mut kept = 0;
        for (i, &gone) in duplicate.iter().enumerate() {
            if gone {
                drop(list[i]);
            } else {
                list[kept] = list[i];
                kept += 1;
            }
        }
        (*walls).n = kept as i32;
    }
}

/// Move everything attached to `w` onto the wall that coincides with it.
unsafe fn absorb_duplicate(p: *mut Json, w: *mut Json, same: *mut Json) {
    let origin: V = pt(same, c"a".as_ptr().cast_mut());
    let axis: V = unit(vec(same));
    if dot(axis, vec(w)) < 0.0f64 {
        turn_finish_keys(p, w);
    }
    shift_regions(p, w, same, origin, axis, length(vec(same)), false);
    transfer(p, w, same, origin, axis);
    let layer: *mut i8 = object_layer(p, w, null_mut::<i8>());
    if !layer.is_null() && object_layer(p, same, null_mut::<i8>()).is_null() {
        set_object_layer(p, same, layer);
    }
    clear_layer(p, w);
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    for j in (0..count(mats)).rev() {
        let entry: *mut Json = at(mats, j);
        let slot: *mut i8 = owner_slot(entry, w);
        if slot.is_null() {
            continue;
        }
        if let Some(key) = binding_key(&[c_bytes(id(same)), b":", c_bytes(slot)]) {
            if get(mats, key.as_ptr().cast_mut()).is_null() {
                setstr(mats, key.as_ptr().cast_mut(), str(entry));
            }
        }
        remove_at(mats, j);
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
                if merge_field(c_bytes((*entry).key)) && !same_data(entry, get(b, (*entry).key)) {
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

unsafe fn clear_joint(walls: *mut Json, a: *mut Json, b: *mut Json, p: V, dir: V) -> bool {
    let mut side: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if o == a
                    || o == b
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(a, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = pt(o, c"a".as_ptr().cast_mut());
                let y: V = pt(o, c"b".as_ptr().cast_mut());
                let start: bool = dist(p, x) < 0.5f64;
                if !start && dist(p, y) >= 0.5f64 {
                    if dist(p, closest(p, x, y)) < 0.5f64 {
                        return false;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: f64 = cross(dir, sub(if (start as i32) != 0 { y } else { x }, p));
                let next: i32 = if n > 0.0f64 { 1 } else { (-1i32) };
                if fabs(n) < 0.5f64 || (side != 0 && next != side) {
                    return false;
                }
                side = next;
            }
            i += 1;
        }
    }
    return true;
}

/* The kept wall keeps its direction, identity and exterior side. Requests
are local to a single endpoint, so a manual break elsewhere stays put. */

#[no_mangle]
pub unsafe extern "C" fn join_wall(p: *mut Json, keep: *mut Json, other: *mut Json) -> bool {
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
    let left: f64 = wall_end_height(keep, head);
    let right: f64 = wall_end_height(other, from_a);
    let mid: f64 = wall_end_height(keep, !head);
    if fabs(mid - wall_end_height(other, !from_a)) > 0.01f64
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
        || !clear_joint(walls, keep, other, q, out)
        || !merge_finishes(p, keep, other, turn)
    {
        return false;
    }
    joint_references(p, keep, other, q);
    shift_regions(p, keep, keep, a, axis, dist(a, b), true);
    shift_regions(p, other, keep, a, axis, dist(a, b), true);
    transfer(p, keep, keep, a, axis);
    transfer(p, other, keep, a, axis);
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

#[no_mangle]
pub unsafe extern "C" fn wall_stretch(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let len: f64 = dist(a, b);
    let mut s0: f64 = 0.0f64;
    let mut s1: f64 = len;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let t: *mut Json = at(walls, i);
                if t == w
                    || !is(
                        t,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            let q: V = pt(
                                t,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            if dist(q, closest(q, a, b)) >= 0.5f64 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let s: f64 = dot(sub(q, a), unit(sub(b, a)));
                            if s <= 0.5f64 || s >= len - 0.5f64 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if s < want {
                                s0 = fmax(s0, s);
                            } else {
                                s1 = fmin(s1, s);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    (*lo) = s0;
    (*hi) = s1;
}

#[no_mangle]
pub unsafe extern "C" fn opening_span(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let mut s0: f64 = 0.0;
    let mut s1: f64 = 0.0;
    wall_stretch(p, w, want, &raw mut s0, &raw mut s1);
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
        (s1 - s0) / 4.0f64,
    );
    (*lo) = s0 + margin;
    (*hi) = s1 - margin;
}

#[no_mangle]
pub unsafe extern "C" fn place_opening(
    p: *mut Json,
    w: *mut Json,
    o: *mut Json,
    want: f64,
) -> bool {
    if w.is_null()
        || o.is_null()
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let sill: f64 = num(o, c"sill".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    if width <= 0.0f64
        || height <= 0.0f64
        || sill < 0.0f64
        || sill + height
            > fmax(
                num(w, c"height".as_ptr().cast_mut()),
                num(w, c"heightB".as_ptr().cast_mut()),
            ) + 0.01f64
    {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut start: f64 = 0.0;
    let mut end: f64 = 0.0;
    opening_span(p, w, want, &raw mut start, &raw mut end);
    start += width / 2.0f64;
    end -= width / 2.0f64;
    let h0: f64 = num(w, c"height".as_ptr().cast_mut());
    let h1: f64 = number(w, c"heightB".as_ptr().cast_mut(), h0);
    if fabs(h1 - h0) > 1e-05f64 {
        let threshold: f64 = (((sill + height) - h0) * length(vec(w))) / (h1 - h0);
        if h1 > h0 {
            start = fmax(start, threshold + width / 2.0f64);
        } else {
            end = fmin(end, threshold - width / 2.0f64);
        }
    }
    if start > end + 1e-06f64 {
        return false;
    }
    let mut blocked = Vec::new();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let t: *mut Json = at(ops, i);
                if t == o
                    || ((*id(o) as i32) != 0
                        && (is(t, c"id".as_ptr().cast_mut(), id(o)) as i32) != 0)
                    || !is(t, c"wallId".as_ptr().cast_mut(), id(w))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let center: f64 = num(t, c"offset".as_ptr().cast_mut());
                let r: f64 = (num(t, c"width".as_ptr().cast_mut()) + width) / 2.0f64 + 2.0f64;
                blocked.push(Interval {
                    lo: center - r,
                    hi: center + r,
                });
            }
            i += 1;
        }
    }
    let Some(best) = nearest_gap(want, start, end, blocked) else {
        return false;
    };
    setstr(o, c"wallId".as_ptr().cast_mut(), id(w));
    setnum(o, c"offset".as_ptr().cast_mut(), best);
    return true;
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
        child_slice_mut(levels).rotate_right(1);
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

fn outline_area(q: &[V]) -> f64 {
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
    if !indices.is_null() && (*indices).kind == ARRAY {
        let numbers = child_slice(indices)
            .iter()
            .filter(|&&value| (*value).kind == NUMBER)
            .map(|&value| (*value).number);
        mark_edges(&mut flags, numbers);
    }
    own_slice(&flags)
}

#[no_mangle]
pub unsafe extern "C" fn normalize_outline(pts: *mut Json) -> bool {
    if pts.is_null() || (*pts).kind != ARRAY || !(3..=2048).contains(&count(pts)) {
        return false;
    }
    let mut q: Vec<V> = child_slice(pts).iter().map(|&point| xy(point)).collect();
    let reverse = outline_area(&q) < 0.0;
    if reverse {
        q.reverse();
    }
    let ok = simple_outline(&q);
    if reverse && ok {
        child_slice_mut(pts).reverse();
    }
    ok
}

fn simple_outline(q: &[V]) -> bool {
    let n = q.len();
    if n < 3 || outline_area(q) < 1.0 {
        return false;
    }
    let edge = |i: usize| (q[i], q[(i + 1) % n]);
    // SAFETY: `closest` only does arithmetic on the values passed to it.
    let touches = |p: V, a: V, b: V| dist(p, unsafe { closest(p, a, b) }) < 0.001;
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

unsafe fn renumber(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut value: i32 = 0;
    for i in 0..count(levels) {
        let level: *mut Json = at(levels, i);
        if !is(
            level,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) {
            continue;
        }
        value += 1;
        if numbered_floor(c_bytes(text(level, c"name".as_ptr().cast_mut()))) {
            let name = c_text(format!("Floor {value}"));
            setstr(level, c"name".as_ptr().cast_mut(), name.as_ptr().cast_mut());
        }
    }
    restack(p);
}

#[no_mangle]
pub unsafe extern "C" fn can_exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    return first != second
        && (is(
            at(levels, first),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (is(
            at(levels, second),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    if !can_exchange_levels(p, first, second) {
        return false;
    }
    child_slice_mut(get(p, c"levels".as_ptr().cast_mut())).swap(first as usize, second as usize);
    renumber(p);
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
        child_slice_mut(a)[index as usize..].rotate_right(1);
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
    renumber(p);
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

#[no_mangle]
pub unsafe extern "C" fn can_delete_level(p: *mut Json, l: *mut Json) -> bool {
    let levels = child_slice(get(p, c"levels".as_ptr().cast_mut()));
    if l.is_null() || levels.len() < 2 || !levels.contains(&l) {
        return false;
    }
    let floor = |level: *mut Json| {
        is(
            level,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        )
    };
    !floor(l) || levels.iter().filter(|&&level| floor(level)).count() > 1
}

#[no_mangle]
pub unsafe extern "C" fn delete_level(p: *mut Json, index: i32) -> bool {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(a, index);
    if !can_delete_level(p, l) {
        return false;
    }
    let level: *mut i8 = id(l);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(p) {
            {
                let arr: *mut Json = at(p, i);
                if arr == a || (*arr).kind != ARRAY {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = count(arr) - 1;
                    'cycle2: while j >= 0 {
                        {
                            let o: *mut Json = at(arr, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                                {
                                    j -= 1;
                                    continue 'cycle2;
                                }
                            }
                            clear_layer(p, o);
                            erase_materials(p, o);
                            if strcmp((*arr).key, c"walls".as_ptr().cast_mut()) == 0
                                || strcmp((*arr).key, c"objects".as_ptr().cast_mut()) == 0
                            {
                                erase(p, o);
                            } else {
                                remove_at(arr, j);
                            }
                        }
                        j -= 1;
                    }
                }
            }
            i += 1;
        }
    }
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if is(f, c"levelId".as_ptr().cast_mut(), level) {
        setbool(f, c"built".as_ptr().cast_mut(), false);
        setbool(f, c"auto".as_ptr().cast_mut(), false);
        unset(f, c"levelId".as_ptr().cast_mut());
        if option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
            unset(settings(p), c"grade".as_ptr().cast_mut());
        }
    }
    remove_at(a, index);
    renumber(p);
    return true;
}

unsafe fn main_layer(type_: *mut Json) -> *mut Json {
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    return at(
        layers,
        clamp(
            num(type_, c"main".as_ptr().cast_mut()),
            0.0f64,
            (count(layers) - 1) as f64,
        ) as i32,
    );
}

/// A wall type name without the width that an earlier resize added to it.
fn wall_type_root(name: &[u8]) -> &[u8] {
    let name = &name[..name.len().min(255)];
    match name.iter().rposition(|&b| b == b'(') {
        Some(i) if i > 0 && name[i - 1] == b' ' && name.ends_with(b")") => &name[..i - 1],
        _ => name,
    }
}

unsafe fn wall_type_named(types: *mut Json, want: &CStr) -> bool {
    child_slice(types).iter().any(|&t| {
        _stricmp(
            text(t, c"name".as_ptr().cast_mut()),
            want.as_ptr().cast_mut(),
        ) == 0
    })
}

#[no_mangle]
pub unsafe extern "C" fn sized_wall_type(p: *mut Json, type_: *mut Json, width: f64) -> *mut Json {
    let now: f64 = type_width(type_);
    if (type_.is_null()
        || !(fpclassify(2, 1, -1i32, -2i32, 0, width as f64) <= 0)
        || width <= 0.0f64
        || width > 1200.0f64
        || fabs(width - now) <= 0.001f64)
    {
        return type_;
    }
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let base: *mut Json = main_layer(type_);
    if base.is_null() {
        return type_;
    }
    let adjusted: f64 = fmax(
        0.0625f64,
        round(((num(base, c"thickness".as_ptr().cast_mut()) + width) - now) * 10000.0f64)
            / 10000.0f64,
    );
    if fabs(adjusted - num(base, c"thickness".as_ptr().cast_mut())) < 1e-05f64 {
        return type_;
    }
    let candidate: *mut Json = copy(type_);
    setnum(
        main_layer(candidate),
        c"thickness".as_ptr().cast_mut(),
        adjusted,
    );
    {
        let mut i: i32 = 0;
        while i < count(types) {
            {
                let t: *mut Json = at(types, i);
                if num(t, c"main".as_ptr().cast_mut())
                    == num(candidate, c"main".as_ptr().cast_mut())
                    && (is(
                        t,
                        c"use".as_ptr().cast_mut(),
                        text(candidate, c"use".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (same_data(
                        get(t, c"layers".as_ptr().cast_mut()),
                        get(candidate, c"layers".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                {
                    drop(candidate);
                    return t;
                }
            }
            i += 1;
        }
    }
    if count(types) >= MAX_WALL_TYPES {
        drop(candidate);
        return null_mut::<Json>();
    }
    let mut measure: [i8; 64] = [0; 64];
    plan_length(&raw mut measure as *mut i8, type_width(candidate), p);
    let root = wall_type_root(c_bytes(text(type_, c"name".as_ptr().cast_mut())));
    let base_title = [root, b" (", c_bytes(measure.as_ptr()), b")"].concat();
    let mut title = c_text(base_title.as_slice());
    let mut k = 2;
    while wall_type_named(types, &title) {
        title = c_text([base_title.as_slice(), format!(" {k}").as_bytes()].concat());
        k += 1;
    }
    let out: *mut Json = create(p, c"wallTypes".as_ptr().cast_mut(), null_mut::<i8>());
    copy_fields(out, candidate);
    setstr(out, c"name".as_ptr().cast_mut(), title.as_ptr().cast_mut());
    drop(candidate);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn apply_wall_type(p: *mut Json, w: *mut Json, type_: *mut Json) -> bool {
    if w.is_null()
        || get(w, c"a".as_ptr().cast_mut()).is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || type_.is_null()
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let mut width: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            width += num(at(layers, i), c"thickness".as_ptr().cast_mut());
            i += 1;
        }
    }
    if width <= 0.0f64 || width > 1000.0f64 {
        return false;
    }
    setnum(w, c"thickness".as_ptr().cast_mut(), width);
    setstr(w, c"typeId".as_ptr().cast_mut(), id(type_));
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(w) {
            if strcmp((*at(w, i)).key, c"typeAuto".as_ptr().cast_mut()) == 0 {
                remove_at(w, i);
                break 'cycle2;
            }
            i += 1;
        }
    }
    let mut faces: Faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
    orient_wall_layers(p, w, &raw mut faces);
    free_faces(&raw mut faces);
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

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
