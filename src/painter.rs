use crate::*;
use std::cmp::Ordering;
use std::{cell::Cell, rc::Rc};
unsafe fn painter() -> *mut Json {
    let mut state: *mut Json = ensure(app().prefs.get(), c"materials".as_ptr().cast_mut(), OBJECT);
    if state.is_null() && !app().prefs.get().is_null() {
        state = put(
            app().prefs.get(),
            c"materials".as_ptr().cast_mut(),
            node(OBJECT),
        );
    }
    return state;
}

#[no_mangle]
pub unsafe extern "C" fn paint_current() -> *mut Json {
    let value: *mut Json = get(painter(), c"material".as_ptr().cast_mut());
    if !value.is_null() && (*value).kind == NIL {
        return null_mut::<Json>();
    }
    let m: *mut Json = catalog_material(plan(), str(value));
    return if !m.is_null() {
        m
    } else {
        catalog_material(plan(), c"paint-white".as_ptr().cast_mut())
    };
}

#[no_mangle]
pub unsafe extern "C" fn paint_activate(mat: *mut Json) {
    let state: *mut Json = painter();
    if !mat.is_null() {
        setstr(state, c"material".as_ptr().cast_mut(), id(mat));
        let mut recent: *mut Json = ensure(state, c"recent".as_ptr().cast_mut(), ARRAY);
        if recent.is_null() {
            recent = put(state, c"recent".as_ptr().cast_mut(), node(ARRAY));
        }
        {
            let mut j: i32 = count(recent) - 1;
            while j >= 0 {
                if strcmp(str(at(recent, j)), id(mat)) == 0 {
                    remove_at(recent, j);
                }
                j -= 1;
            }
        }
        while count(recent) >= 12 {
            remove_at(recent, count(recent) - 1);
        }
        let first: *mut Json = push(recent, string_value(id(mat)));
        if !first.is_null() {
            memmove(
                (*recent).child.offset(1isize) as *mut c_void,
                (*recent).child as *mut c_void,
                (((count(recent) - 1) as usize) * size_of::<*mut Json>()),
            );
            (*(*recent).child.offset(0isize)) = first;
        }
    } else {
        put(state, c"material".as_ptr().cast_mut(), node(NIL));
    }
    preferences_save();
    set_tool(PAINT_TOOL);
}

#[no_mangle]
pub unsafe extern "C" fn material_set_scope(scope: *mut i8) {
    let key: *mut i8 = if app().variant.get() == PAINT_EDIT {
        c"adjustScope".as_ptr().cast_mut()
    } else {
        c"scope".as_ptr().cast_mut()
    };
    setstr(painter(), key, scope);
    if app().tool.get() != PAINT_TOOL || app().variant.get() == PAINT_PICK {
        set_tool(PAINT_TOOL);
    }
    refresh_painter();
}

/// The text of a slot buffer. A buffer without a terminator ends at its size.
fn slot_text(slot: &[i8; 128]) -> impl Iterator<Item = u8> + '_ {
    slot.iter().map(|&c| c as u8).take_while(|&c| c != 0)
}

/// The side of a wall face slot, such as `left` or `right@2`.
fn wall_face(slot: &[i8; 128]) -> Option<&'static [u8]> {
    let sides: [&'static [u8]; 2] = [b"left", b"right"];
    sides.into_iter().find(|side| {
        let mut text = slot_text(slot);
        side.iter().all(|&c| text.next() == Some(c)) && matches!(text.next(), None | Some(b'@'))
    })
}

fn wall_side(slot: &[i8; 128]) -> bool {
    wall_face(slot).is_some()
}

fn room_slot(slot: &[i8; 128]) -> bool {
    slot_text(slot).eq(*b"floor") || slot_text(slot).eq(*b"ceiling")
}

/// Bytewise slot order. Every face on one side of a wall sorts as that side.
fn slot_order(x: &[i8; 128], y: &[i8; 128]) -> Ordering {
    match (wall_face(x), wall_face(y)) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(a), None) => a.iter().copied().cmp(slot_text(y)),
        (None, Some(b)) => slot_text(x).cmp(b.iter().copied()),
        (None, None) => slot_text(x).cmp(slot_text(y)),
    }
}

/// The identity of a painted surface: level, owner, slot, and the room for
/// room surfaces and wall faces. Addresses only group hits within one plan.
fn paint_order(x: &PaintHit, y: &PaintHit) -> Ordering {
    (x.level as usize)
        .cmp(&(y.level as usize))
        .then_with(|| (x.owner as usize).cmp(&(y.owner as usize)))
        .then_with(|| slot_order(&x.slot, &y.slot))
        .then_with(|| {
            if x.owner.is_null() || wall_side(&x.slot) {
                x.room.cmp(&y.room)
            } else {
                Ordering::Equal
            }
        })
}

/// Sort the hits and move one of each surface to the front, preferring a hit
/// with a known source finish. Returns the number of distinct surfaces.
fn distinct_hits(items: &mut [PaintHit]) -> usize {
    if items.len() < 2 {
        return items.len();
    }
    crt_sort(items, paint_order);
    let mut n = 1;
    for i in 1..items.len() {
        let item = items[i];
        if paint_order(&items[n - 1], &item).is_ne() {
            items[n] = item;
            n += 1;
        } else if items[n - 1].source.is_null() && !item.source.is_null() {
            items[n - 1].source = item.source;
        }
    }
    n
}

/// The hits of a set. An empty or unallocated set has none.
///
/// # Safety
/// `set.items` must hold `set.n` initialized hits which stay unchanged
/// during the borrow.
unsafe fn paint_hits(set: &PaintSet) -> &[PaintHit] {
    match usize::try_from(set.n) {
        Ok(n) if n != 0 && !set.items.is_null() => std::slice::from_raw_parts(set.items, n),
        _ => &[],
    }
}

unsafe fn set_slot(hit: *mut PaintHit, key: *mut i8) {
    snprintf(
        &raw mut (*hit).slot as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        key,
    );
}

#[no_mangle]
pub unsafe extern "C" fn paint_target(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    pos: V,
    picked: *mut Json,
    hit: *mut PaintHit,
) -> bool {
    if level.is_null() || faces.is_null() {
        return false;
    }
    (*hit) = PaintHit {
        owner: picked,
        level: level,
        at: pos,
        room: room_at(faces, pos),
        ..zeroed()
    };
    let group: *mut i8 = entity_group(p, picked);
    if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        if is(
            picked,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) {
            return false;
        }
        let left: bool =
            cross(vec(picked), sub(pos, pt(picked, c"a".as_ptr().cast_mut()))) >= 0.0f64;
        (*hit).room = side_room(faces, picked, left, pos);
        if is(
            picked,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) {
            set_slot(hit, c"railing".as_ptr().cast_mut());
        } else if is(
            picked,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) {
            set_slot(hit, c"rail".as_ptr().cast_mut());
        } else {
            face_slot(
                faces,
                picked,
                left,
                (*hit).room,
                &raw mut (*hit).slot as *mut i8,
            );
        }
    } else if strcmp(group, c"objects".as_ptr().cast_mut()) == 0 {
        let def: *mut Json = definition(scene_library(), picked);
        let slot: *mut Json = at(get(def, c"slots".as_ptr().cast_mut()), 0);
        set_slot(
            hit,
            if !cabinet_type(picked).is_null() {
                (if (cabinet(p, picked).top as i32) != 0 {
                    c"countertop-run".as_ptr().cast_mut()
                } else {
                    c"door".as_ptr().cast_mut()
                })
            } else {
                (if !slot.is_null() {
                    (*slot).key
                } else {
                    c"body".as_ptr().cast_mut()
                })
            },
        );
        (*hit).room = room_at(faces, xy(picked));
    } else if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
        let w: *mut Json = host(p, picked);
        let left: bool =
            !w.is_null() && cross(vec(w), sub(pos, pt(w, c"a".as_ptr().cast_mut()))) >= 0.0f64;
        if !w.is_null() {
            (*hit).room = side_room(faces, w, left, pos);
        }
        let mut key: *mut i8 = if (is(
            picked,
            c"kind".as_ptr().cast_mut(),
            c"door".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"leaf".as_ptr().cast_mut()
        } else {
            c"frame".as_ptr().cast_mut()
        };
        if !w.is_null() && !get(picked, c"mulled".as_ptr().cast_mut()).is_null() {
            let x: f64 = (dot(sub(pos, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)))
                - num(picked, c"offset".as_ptr().cast_mut()))
                + num(picked, c"width".as_ptr().cast_mut()) * 0.5f64;
            let parts: *mut Json = property(picked, c"mulled.components".as_ptr().cast_mut());
            key = c"frame".as_ptr().cast_mut();
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(parts) {
                    {
                        let part: *mut Json = at(parts, i);
                        let dx: f64 = x - num(part, c"x".as_ptr().cast_mut());
                        if dx < 0.0f64 || dx > num(part, c"width".as_ptr().cast_mut()) {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        snprintf(
                            &raw mut (*hit).slot as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"c%d:%s".as_ptr().cast_mut(),
                            i,
                            if (is(
                                part,
                                c"kind".as_ptr().cast_mut(),
                                c"door".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"leaf".as_ptr().cast_mut()
                            } else {
                                c"frame".as_ptr().cast_mut()
                            },
                        );
                        return true;
                    }
                    i += 1;
                }
            }
        }
        set_slot(hit, key);
    } else if strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0 {
        set_slot(
            hit,
            if (is(
                run_info(picked),
                c"family".as_ptr().cast_mut(),
                c"duct".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"duct".as_ptr().cast_mut()
            } else {
                c"pipe".as_ptr().cast_mut()
            },
        );
    } else if strcmp(group, c"moldingPolylines".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"molding".as_ptr().cast_mut());
    } else if strcmp(group, c"countertops".as_ptr().cast_mut()) == 0 {
        if flag(picked, c"hole".as_ptr().cast_mut()) {
            return false;
        }
        set_slot(hit, c"countertop".as_ptr().cast_mut());
    } else if strcmp(group, c"backsplashes".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"backsplash".as_ptr().cast_mut());
    } else if strcmp(group, c"decks".as_ptr().cast_mut()) == 0 {
        set_slot(
            hit,
            if (is(
                picked,
                c"kind".as_ptr().cast_mut(),
                c"patio".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"surface".as_ptr().cast_mut()
            } else {
                c"decking".as_ptr().cast_mut()
            },
        );
    } else if strcmp(group, c"stairs".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"tread".as_ptr().cast_mut());
    } else if strcmp(group, c"beams".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"body".as_ptr().cast_mut());
    } else if strcmp(group, c"wallRegions".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"face".as_ptr().cast_mut());
    } else if strcmp(group, c"dormers".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"walls".as_ptr().cast_mut());
    } else if strcmp(group, c"skylights".as_ptr().cast_mut()) == 0 {
        set_slot(hit, c"frame".as_ptr().cast_mut());
    } else if strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0
        || strcmp(group, c"slabs".as_ptr().cast_mut()) == 0
        || strcmp(group, c"paved".as_ptr().cast_mut()) == 0
        || strcmp(group, c"piers".as_ptr().cast_mut()) == 0
    {
        set_slot(hit, c"surface".as_ptr().cast_mut());
    } else {
        if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
            (*hit).room = room_at(faces, pt(picked, c"at".as_ptr().cast_mut()));
        }
        if (*hit).room < 0 {
            return false;
        }
        (*hit).owner = (*(*faces).room.offset((*hit).room as isize)).tag;
        set_slot(
            hit,
            if (is(
                painter(),
                c"roomSlot".as_ptr().cast_mut(),
                c"ceiling".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"ceiling".as_ptr().cast_mut()
            } else {
                c"floor".as_ptr().cast_mut()
            },
        );
    }
    return (*(&raw mut (*hit).slot as *mut i8) as i32) != 0;
}

unsafe fn shown_id(p: *mut Json, mut hit: PaintHit) -> *mut i8 {
    let name: *mut i8 = surface_override(p, hit.owner, &raw mut hit.slot as *mut i8);
    if hit.owner.is_null()
        && strcmp(&raw mut hit.slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0
        && (*name) == 0
    {
        return c"ground-grass".as_ptr().cast_mut();
    }
    if (*name) == 0 && !hit.source.is_null() {
        return id(hit.source);
    }
    return if (*name as i32) != 0 {
        name
    } else {
        surface_default(scene_library(), p, hit.owner, &raw mut hit.slot as *mut i8)
    };
}

#[no_mangle]
pub unsafe extern "C" fn shown_material(p: *mut Json, hit: PaintHit) -> *mut Json {
    return catalog_material(p, shown_id(p, hit));
}

unsafe extern "C" fn note_surface(ctx: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    a;
    b;
    c;
    let book: *mut MaterialBook = ctx as *mut MaterialBook;
    if ((rgb & 1073741824u32) != 0 && ((rgb & 16777215u32) as i32) < (*book).count) {
        (*(*book).refs.offset(((rgb & 16777215u32) as i32) as isize)).used = true;
    }
}

/* Only surfaces which actually produced geometry enter the paint index. */

#[no_mangle]
pub unsafe extern "C" fn surface_index(p: *mut Json, only_level: *mut Json) -> MaterialBook {
    let mut book: MaterialBook = MaterialBook::default();
    let mut s: Scene = Scene {
        lib: scene_library(),
        plan: p,
        triangle: Triangle::new(note_surface),
        user: &raw mut book as *mut c_void,
        ceilings: true,
        only_level: if !only_level.is_null() {
            id(only_level)
        } else {
            null_mut::<i8>()
        },
        glass: Triangle::new(note_surface),
        book: &raw mut book,
        ..Default::default()
    };
    scene_build(&raw mut s);
    return book;
}

unsafe fn ensure_room(p: *mut Json, l: *mut Json, f: *mut Faces, i: i32) -> *mut Json {
    if i < 0 || i >= (*f).n {
        return null_mut::<Json>();
    }
    let r: *mut Room = (*f).room.offset(i as isize);
    if (*r).tag.is_null() {
        (*r).tag = create(p, c"roomTags".as_ptr().cast_mut(), id(l));
        setpt((*r).tag, c"at".as_ptr().cast_mut(), (*r).label);
    }
    return (*r).tag;
}

unsafe fn write_target(p: *mut Json, f: *mut Faces, mut hit: PaintHit, value: *mut i8) -> bool {
    let erase0: bool = value.is_null();
    if hit.owner.is_null() && hit.room >= 0 && hit.room < (*f).n {
        hit.owner = (*(*f).room.offset(hit.room as isize)).tag;
        if hit.owner.is_null() && !erase0 {
            hit.owner = ensure_room(p, hit.level, f, hit.room);
        }
    }
    if hit.owner.is_null() || (*id(hit.owner)) == 0 || (*(&raw mut hit.slot as *mut i8)) == 0 {
        return false;
    }
    if !cabinet_type(hit.owner).is_null()
        && (strcmp(
            &raw mut hit.slot as *mut i8,
            c"countertop-run".as_ptr().cast_mut(),
        ) == 0
            || strcmp(
                &raw mut hit.slot as *mut i8,
                c"backsplash-run".as_ptr().cast_mut(),
            ) == 0)
    {
        return change_counter_finish(
            p,
            hit.owner,
            if strcmp(
                &raw mut hit.slot as *mut i8,
                c"countertop-run".as_ptr().cast_mut(),
            ) == 0
            {
                c"countertop".as_ptr().cast_mut()
            } else {
                c"backsplash".as_ptr().cast_mut()
            },
            value,
        );
    }
    if wall_side(&hit.slot) {
        let left: bool = (*(&raw mut hit.slot as *mut i8) as i32) == 108;
        if !face_slot(f, hit.owner, left, hit.room, &raw mut hit.slot as *mut i8) {
            if (erase0 as i32) != 0
                || ensure_room(p, hit.level, f, hit.room).is_null()
                || !face_slot(f, hit.owner, left, hit.room, &raw mut hit.slot as *mut i8)
            {
                return false;
            }
        }
    }
    let mut key: [i8; 768] = [0; 768];
    let n: i32 = snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(hit.owner),
        &raw mut hit.slot as *mut i8,
    );
    if (n < 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
        return false;
    }
    let m: *mut Json = ensure(p, c"materials".as_ptr().cast_mut(), OBJECT);
    if m.is_null() {
        return false;
    }
    if erase0 {
        if get(m, &raw mut key as *mut i8).is_null() {
            return false;
        }
        unset(m, &raw mut key as *mut i8);
    } else {
        if is(m, &raw mut key as *mut i8, value) {
            return false;
        }
        setstr(m, &raw mut key as *mut i8, value);
    }
    return true;
}

fn connected(w: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    let a: V = w.point(c"a");
    let b: V = w.point(c"b");
    let x: V = wall.point(c"a");
    let y: V = wall.point(c"b");
    return dist(a, x) < 0.01f64
        || dist(a, y) < 0.01f64
        || dist(b, x) < 0.01f64
        || dist(b, y) < 0.01f64;
}

unsafe fn same_run(w: *mut Json, t: *mut Json) -> bool {
    let a: *mut i8 = text(w, c"kind".as_ptr().cast_mut());
    let b: *mut i8 = text(t, c"kind".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    return (w != t
        && (is(
            t,
            c"levelId".as_ptr().cast_mut(),
            text(w, c"levelId".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && strcmp(
            if (*a as i32) != 0 {
                a
            } else {
                c"wall".as_ptr().cast_mut()
            },
            if (*b as i32) != 0 {
                b
            } else {
                c"wall".as_ptr().cast_mut()
            },
        ) == 0
        && (is(
            t,
            c"typeId".as_ptr().cast_mut(),
            text(w, c"typeId".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && fabs(
            num(w, c"thickness".as_ptr().cast_mut()) - num(t, c"thickness".as_ptr().cast_mut()),
        ) < 0.01f64
        && fabs(cross(u, unit(vec(t)))) < 0.001f64
        && fabs(cross(
            u,
            sub(
                pt(t, c"a".as_ptr().cast_mut()),
                pt(w, c"a".as_ptr().cast_mut()),
            ),
        )) < 0.5f64
        && fabs(cross(
            u,
            sub(
                pt(t, c"b".as_ptr().cast_mut()),
                pt(w, c"a".as_ptr().cast_mut()),
            ),
        )) < 0.5f64);
}

unsafe fn add_paint(p: *mut Json, set: *mut PaintSet, mut hit: PaintHit) {
    if (hit.level.is_null()
        || (*(&raw mut hit.slot as *mut i8)) == 0
        || (hit.owner.is_null()
            && hit.room < 0
            && !(strcmp(&raw mut hit.slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0)))
    {
        return;
    }
    if (*set).n >= 131072 {
        (*set).limited = true;
        return;
    }
    if (*set).n == (*set).capacity {
        (*set).capacity = if (*set).capacity != 0 {
            (2 * (*set).capacity)
        } else {
            8
        };
        (*set).items = (resize(
            (*set).items as *mut c_void,
            (((*set).capacity as usize) * size_of::<PaintHit>()),
        ) as *mut PaintHit);
    }
    if hit.source.is_null() {
        hit.source = shown_material(p, hit);
    }
    (*(*set).items.offset({
        let old = (*set).n;
        (*set).n += 1;
        old
    } as isize)) = hit;
}

unsafe fn distinct_paint(set: *mut PaintSet) {
    let set = &mut *set;
    if set.n < 2 || set.items.is_null() {
        return;
    }
    // SAFETY: the set owns `n` initialized hits, and nothing else refers to
    // them while its owner asks for them to be reduced.
    let items = std::slice::from_raw_parts_mut(set.items, set.n as usize);
    set.n = distinct_hits(items) as i32;
}

unsafe fn continued(
    p: *mut Json,
    faces: *mut Faces,
    mut hit: PaintHit,
    before: *mut i8,
    set: *mut PaintSet,
) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let w: *mut Json = hit.owner;
    let total = count(walls);
    let mut list: Vec<*mut Json> = Vec::with_capacity(total.max(0) as usize + 1);
    list.push(w);
    // Walls of the same run which have not joined the list yet.
    let mut state: Vec<bool> = Vec::with_capacity(total.max(0) as usize);
    for i in 0..total {
        state.push(same_run(w, at(walls, i)));
    }
    {
        let mut k: usize = 0;
        while k < list.len() {
            {
                let mut i: i32 = 0;
                'cycle3: while i < total {
                    {
                        let t: *mut Json = at(walls, i);
                        if !state[i as usize]
                            || !connected(PlanRef::from_raw(t), PlanRef::from_raw(list[k]))
                        {
                            {
                                i += 1;
                                continue 'cycle3;
                            }
                        }
                        state[i as usize] = false;
                        list.push(t);
                        let left: bool = ((dot(vec(w), vec(t)) >= 0.0f64) as i32)
                            == (((*(&raw mut hit.slot as *mut i8) as i32) == 108) as i32);
                        let mut other: PaintHit = PaintHit {
                            owner: t,
                            level: hit.level,
                            room: hit.room,
                            ..zeroed()
                        };
                        let mut adjacent0: bool = false;
                        let mut found: bool = false;
                        {
                            let mut j: i32 = 0;
                            'cycle4: while j < (*faces).edges {
                                if (*(*faces).edge.offset(j as isize)).wall == t {
                                    let e: Stretch = *(*faces).edge.offset(j as isize);
                                    found = true;
                                    if (if (left as i32) != 0 { e.left } else { e.right })
                                        == hit.room
                                    {
                                        adjacent0 = true;
                                        break 'cycle4;
                                    }
                                }
                                j += 1;
                            }
                        }
                        if !adjacent0 && ((found as i32) != 0 || hit.room != (-1i32)) {
                            {
                                i += 1;
                                continue 'cycle3;
                            }
                        }
                        face_slot(faces, t, left, hit.room, &raw mut other.slot as *mut i8);
                        if strcmp(shown_id(p, other), before) == 0 {
                            add_paint(p, set, other);
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
}

unsafe fn belongs_to(f: *mut Faces, ref_: *mut FinishRef, room: i32) -> bool {
    if room < 0 {
        return false;
    }
    if (*ref_).room >= 0 {
        return (*ref_).room == room;
    }
    let owner: *mut Json = (*ref_).owner;
    if !get(owner, c"wallId".as_ptr().cast_mut()).is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*f).edges {
                {
                    let e: Stretch = *(*f).edge.offset(i as isize);
                    if !is(owner, c"wallId".as_ptr().cast_mut(), id(e.wall)) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let point0: V = along(e.wall, num(owner, c"offset".as_ptr().cast_mut()));
                    if dist(point0, closest(point0, e.a, e.b)) < 0.01f64
                        && (e.left == room || e.right == room)
                    {
                        return true;
                    }
                }
                i += 1;
            }
        }
        return false;
    }
    if !get(owner, c"x".as_ptr().cast_mut()).is_null() {
        return room_at(f, xy(owner)) == room;
    }
    return false;
}

/* Capture the original finish on every target before changing anything. This
lets a single paint stroke tint brick, wood and solid surfaces independently. */

unsafe fn collect_paint(
    p: *mut Json,
    mut hit: PaintHit,
    scope: *mut i8,
    match_: bool,
    before: *mut i8,
    mut index: *mut MaterialBook,
) -> PaintSet {
    let mut out: PaintSet = PaintSet::default();
    let whole: bool = strcmp(scope, c"plan".as_ptr().cast_mut()) == 0;
    let floor0: bool = strcmp(scope, c"floor".as_ptr().cast_mut()) == 0;
    let room0: bool = strcmp(scope, c"room".as_ptr().cast_mut()) == 0;
    let object: bool = strcmp(scope, c"object".as_ptr().cast_mut()) == 0;
    let face: bool = wall_side(&hit.slot);
    if !hit.level.is_null() && (*(&raw mut hit.slot as *mut i8) as i32) != 0 {
        add_paint(p, &raw mut out, hit);
        if hit.owner.is_null()
            && strcmp(&raw mut hit.slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0
        {
            return out;
        }
    }
    if !whole && !floor0 && !room0 && !object && !face {
        return out;
    }
    let need: bool = (whole as i32) != 0
        || (floor0 as i32) != 0
        || (object as i32) != 0
        || ((room0 as i32) != 0 && hit.room >= 0);
    let mut own: MaterialBook = MaterialBook::default();
    if (need as i32) != 0 && index.is_null() {
        own = surface_index(
            p,
            (if (whole as i32) != 0 {
                null_mut::<Json>()
            } else {
                hit.level
            }),
        );
        index = &raw mut own;
    }
    if (need as i32) != 0 && !index.is_null() && ((*index).limited as i32) != 0 {
        out.limited = true;
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(levels) {
            {
                let l: *mut Json = at(levels, k);
                if (out.limited as i32) != 0 || (!whole && l != hit.level) {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let mut faces: Faces = detect(p, id(l));
                if faces.limited {
                    out.limited = true;
                }
                if (face as i32) != 0 && !whole && !floor0 && !room0 {
                    continued(p, &raw mut faces, hit, before, &raw mut out);
                    if object {
                        let left: bool = (*(&raw mut hit.slot as *mut i8) as i32) != 108;
                        let mut opposite: PaintHit = hit;
                        opposite.source = null_mut::<Json>();
                        opposite.room = side_room(&raw mut faces, hit.owner, left, hit.at);
                        face_slot(
                            &raw mut faces,
                            hit.owner,
                            left,
                            opposite.room,
                            &raw mut opposite.slot as *mut i8,
                        );
                        if !match_ || strcmp(shown_id(p, opposite), before) == 0 {
                            add_paint(p, &raw mut out, opposite);
                        }
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while ((need as i32) != 0 && i < (*index).count) {
                        {
                            let ref_: *mut FinishRef = (*index).refs.offset(i as isize);
                            if !(*ref_).used || (*ref_).level != l {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut candidate: PaintHit = PaintHit {
                                owner: (*ref_).owner,
                                level: l,
                                room: (*ref_).room,
                                molding: (*ref_).molding,
                                source: (if (*ref_).map >= 0 {
                                    (*(*index).maps.offset((*ref_).map as isize)).def
                                } else {
                                    null_mut::<Json>()
                                }),
                                ..zeroed()
                            };
                            set_slot(&raw mut candidate, &raw mut (*ref_).slot as *mut i8);
                            let side: bool = wall_side(&(*ref_).slot);
                            let same: bool = strcmp(
                                before,
                                if !candidate.source.is_null() {
                                    id(candidate.source)
                                } else {
                                    shown_id(p, candidate)
                                },
                            ) == 0;
                            if (whole as i32) != 0 || (floor0 as i32) != 0 {
                                if !same {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            } else if room0 {
                                if !match_ && (face as i32) != 0 {
                                    if !side {
                                        {
                                            i += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                } else if !match_ && room_slot(&hit.slot) {
                                    if !(strcmp(
                                        &raw mut hit.slot as *mut i8,
                                        &raw mut candidate.slot as *mut i8,
                                    ) == 0)
                                    {
                                        {
                                            i += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                } else if !same {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            } else if (*ref_).owner != hit.owner
                                || (hit.owner.is_null() && (*ref_).room != hit.room)
                                || ((match_ as i32) != 0 && !same)
                                || ((face as i32) != 0 && (side as i32) != 0)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (side as i32) != 0
                                && !shared_side(
                                    &raw mut faces,
                                    candidate.owner,
                                    (*(&raw mut candidate.slot as *mut i8) as i32) == 108,
                                )
                            {
                                candidate.room = side_room(
                                    &raw mut faces,
                                    candidate.owner,
                                    (*(&raw mut candidate.slot as *mut i8) as i32) == 108,
                                    pt(candidate.owner, c"a".as_ptr().cast_mut()),
                                );
                            }
                            if (room0 as i32) != 0
                                && (if (side as i32) != 0 {
                                    ((candidate.room != hit.room) as i32)
                                } else {
                                    (!belongs_to(&raw mut faces, ref_, hit.room) as i32)
                                }) != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            add_paint(p, &raw mut out, candidate);
                        }
                        i += 1;
                    }
                }
                free_faces(&raw mut faces);
            }
            k += 1;
        }
    }
    if (whole as i32) != 0
        && strcmp(
            before,
            if (*text(
                get(p, c"materials".as_ptr().cast_mut()),
                c"ground".as_ptr().cast_mut(),
            )
            .offset(0isize) as i32)
                != 0
            {
                text(
                    get(p, c"materials".as_ptr().cast_mut()),
                    c"ground".as_ptr().cast_mut(),
                )
            } else {
                c"ground-grass".as_ptr().cast_mut()
            },
        ) == 0
    {
        let mut ground: PaintHit = PaintHit {
            level: site_floor(p),
            room: -1i32,
            ..zeroed()
        };
        set_slot(&raw mut ground, c"ground".as_ptr().cast_mut());
        add_paint(p, &raw mut out, ground);
    }
    free_material_book(&raw mut own);
    distinct_paint(&raw mut out);
    return out;
}

unsafe fn apply_ground(p: *mut Json, value: *mut i8) -> bool {
    let m: *mut Json = ensure(p, c"materials".as_ptr().cast_mut(), OBJECT);
    if (m.is_null()
        || (if !value.is_null() {
            (is(m, c"ground".as_ptr().cast_mut(), value) as i32)
        } else {
            ((get(m, c"ground".as_ptr().cast_mut()) == (null_mut::<c_void>() as *mut Json)) as i32)
        }) != 0)
    {
        return false;
    }
    if !value.is_null() {
        setstr(m, c"ground".as_ptr().cast_mut(), value);
    } else {
        unset(m, c"ground".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn apply_paint(
    p: *mut Json,
    set: *mut PaintSet,
    paint: *mut Json,
    blend: bool,
    replace: *mut i8,
) -> i32 {
    if (*set).limited {
        return -1i32;
    }
    if !paint.is_null() && !catalog_install(p, paint) {
        return -1i32;
    }
    let tint: bool = (blend as i32) != 0
        && !paint.is_null()
        && (*text(paint, c"texture".as_ptr().cast_mut())) == 0;
    let blends: *mut Json = (if (tint as i32) != 0 {
        node(OBJECT)
    } else {
        null_mut::<Json>()
    });
    {
        let mut i: i32 = 0;
        'cycle1: while (i < (*set).n && (tint as i32) != 0) {
            {
                let base: *mut Json = (*(*set).items.offset(i as isize)).source;
                if (*text(base, c"texture".as_ptr().cast_mut())) == 0
                    || !get(blends, id(base)).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mixed: *mut Json = blend_material(p, base, paint);
                if mixed.is_null() {
                    drop(blends);
                    return -1i32;
                }
                setstr(blends, id(base), id(mixed));
            }
            i += 1;
        }
    }
    let mut total: i32 = 0;
    let mut level: *mut Json = null_mut::<Json>();
    let mut faces: Faces = Faces::default();
    {
        let mut i: i32 = 0;
        while i < (*set).n {
            {
                let mut hit: PaintHit = *(*set).items.offset(i as isize);
                if level != hit.level {
                    free_faces(&raw mut faces);
                    level = hit.level;
                    faces = detect(p, id(level));
                }
                let mut value: *mut i8 = if !paint.is_null() {
                    id(paint)
                } else {
                    null_mut::<i8>()
                };
                if !get(blends, id(hit.source)).is_null() {
                    value = text(blends, id(hit.source));
                }
                if hit.owner.is_null()
                    && strcmp(&raw mut hit.slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0
                {
                    total += apply_ground(p, value) as i32;
                } else {
                    total += write_target(p, &raw mut faces, hit, value) as i32;
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut faces);
    if !replace.is_null() && (*replace as i32) != 0 {
        let mut value: *mut i8 = if !paint.is_null() {
            id(paint)
        } else {
            null_mut::<i8>()
        };
        if !get(blends, replace).is_null() {
            value = text(blends, replace);
        }
        let m: *mut Json = get(p, c"materials".as_ptr().cast_mut());
        {
            let mut i: i32 = count(m) - 1;
            'cycle3: while i >= 0 {
                {
                    let entry: *mut Json = at(m, i);
                    if !(strcmp(str(entry), replace) == 0)
                        || (!value.is_null() && strcmp(value, replace) == 0)
                    {
                        {
                            i -= 1;
                            continue 'cycle3;
                        }
                    }
                    if !value.is_null() {
                        setstr(m, (*entry).key, value);
                    } else {
                        remove_at(m, i);
                    }
                    total += 1;
                }
                i -= 1;
            }
        }
    }
    drop(blends);
    return total;
}

#[no_mangle]
pub unsafe extern "C" fn paint_apply(
    p: *mut Json,
    mut hit: PaintHit,
    scope: *mut i8,
    match_: bool,
    material0: *mut Json,
    blend: bool,
) -> i32 {
    if hit.level.is_null() || (*(&raw mut hit.slot as *mut i8)) == 0 {
        return 0;
    }
    let prior: *mut Json = string_value(shown_id(p, hit));
    let mut set: PaintSet = collect_paint(
        p,
        hit,
        scope,
        match_,
        str(prior),
        null_mut::<MaterialBook>(),
    );
    let replace: bool = strcmp(scope, c"plan".as_ptr().cast_mut()) == 0
        && !(strcmp(&raw mut hit.slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0);
    let n: i32 = apply_paint(
        p,
        &raw mut set,
        material0,
        blend,
        (if (replace as i32) != 0 {
            str(prior)
        } else {
            null_mut::<i8>()
        }),
    );
    free(set.items as *mut c_void);
    drop(prior);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn replace_material(p: *mut Json, from: *mut i8, to: *mut Json) -> i32 {
    if from.is_null() || (*from) == 0 || (!to.is_null() && strcmp(from, id(to)) == 0) {
        return 0;
    }
    let prior: *mut Json = string_value(from);
    let mut set: PaintSet = collect_paint(
        p,
        zeroed::<PaintHit>(),
        c"plan".as_ptr().cast_mut(),
        true,
        str(prior),
        null_mut::<MaterialBook>(),
    );
    let n: i32 = apply_paint(p, &raw mut set, to, false, str(prior));
    free(set.items as *mut c_void);
    drop(prior);
    return n;
}

// Resolve all selected finishes before writing. A large merge builds the model once.

#[no_mangle]
pub unsafe extern "C" fn merge_finishes(p: *mut Json, sources: *mut Json, keep: *mut Json) -> i32 {
    if keep.is_null() || count(sources) == 0 {
        return 0;
    }
    let mut book: MaterialBook = surface_index(p, null_mut::<Json>());
    let mut all: PaintSet = PaintSet {
        limited: book.limited,
        ..Default::default()
    };
    // Whether each finish in the book is one of the merged sources.
    let mut moved: Vec<bool> = Vec::with_capacity(book.n.max(0) as usize);
    for i in 0..book.n {
        moved.push(!get(sources, id((*book.maps.offset(i as isize)).def)).is_null());
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < book.count {
            {
                let r: *mut FinishRef = book.refs.offset(i as isize);
                if (!(*r).used || (*r).map < 0 || !moved.get((*r).map as usize).is_some_and(|&m| m))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut hit: PaintHit = PaintHit {
                    owner: (*r).owner,
                    level: (*r).level,
                    room: (*r).room,
                    molding: (*r).molding,
                    source: (*book.maps.offset((*r).map as isize)).def,
                    ..zeroed()
                };
                set_slot(&raw mut hit, &raw mut (*r).slot as *mut i8);
                add_paint(p, &raw mut all, hit);
            }
            i += 1;
        }
    }
    free_material_book(&raw mut book);
    let paints: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    if (*text(paints, c"ground".as_ptr().cast_mut())) == 0
        && !get(sources, c"ground-grass".as_ptr().cast_mut()).is_null()
    {
        let mut hit: PaintHit = PaintHit {
            level: site_floor(p),
            room: -1i32,
            ..zeroed()
        };
        set_slot(&raw mut hit, c"ground".as_ptr().cast_mut());
        add_paint(p, &raw mut all, hit);
    }
    distinct_paint(&raw mut all);
    let mut n: i32 = apply_paint(p, &raw mut all, keep, false, null_mut::<i8>());
    free(all.items as *mut c_void);
    if n < 0 {
        return -1i32;
    }
    {
        let mut i: i32 = 0;
        while i < count(paints) {
            {
                let item: *mut Json = at(paints, i);
                if (*str(item) as i32) != 0 && !get(sources, str(item)).is_null() {
                    setstr(paints, (*item).key, id(keep));
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn paint_contains(set: *mut PaintSet, hit: *mut PaintHit) -> bool {
    // SAFETY: the caller passes a live, sorted set and a live hit. Both are
    // only read, so the hit may be one of the set's own.
    let (set, hit) = (&*set, &*hit);
    crt_search(paint_hits(set), |item| paint_order(hit, item)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn paint_outside(p: *mut Json, hit: PaintHit, scope: *mut i8) -> i32 {
    if (*scope) == 0 || strcmp(scope, c"plan".as_ptr().cast_mut()) == 0 {
        return 0;
    }
    let before: *mut i8 = shown_id(p, hit);
    let mut book: MaterialBook = surface_index(p, null_mut::<Json>());
    let mut local: PaintSet = collect_paint(p, hit, scope, true, before, &raw mut book);
    let all: PaintSet = collect_paint(
        p,
        zeroed::<PaintHit>(),
        c"plan".as_ptr().cast_mut(),
        true,
        before,
        &raw mut book,
    );
    let mut outside: i32 = 0;
    let mut shown_overrides: i32 = 0;
    let overrides: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < all.n {
            {
                let q: *mut PaintHit = all.items.offset(i as isize);
                if !paint_contains(&raw mut local, q) {
                    outside += 1;
                }
                let mut key: [i8; 768] = [0; 768];
                if (*q).owner.is_null()
                    && strcmp(&raw mut (*q).slot as *mut i8, c"ground".as_ptr().cast_mut()) == 0
                {
                    strcpy(&raw mut key as *mut i8, c"ground".as_ptr().cast_mut());
                } else if !(*q).owner.is_null() {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 768]>(),
                        c"%s:%s".as_ptr().cast_mut(),
                        id((*q).owner),
                        &raw mut (*q).slot as *mut i8,
                    );
                } else {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(overrides, &raw mut key as *mut i8, before) {
                    shown_overrides += 1;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(overrides) {
            if strcmp(str(at(overrides, i)), before) == 0 && {
                shown_overrides -= 1;
                shown_overrides
            } < 0
            {
                outside += 1;
            }
            i += 1;
        }
    }
    if (local.limited as i32) != 0 || (all.limited as i32) != 0 || (book.limited as i32) != 0 {
        outside = -1i32;
    }
    free(local.items as *mut c_void);
    free(all.items as *mut c_void);
    free_material_book(&raw mut book);
    return outside;
}

unsafe fn next_copy_name(out: *mut i8, p: *mut Json, material: *mut Json) {
    let mut base: [u16; 1024] = [0; 1024];
    wide_label(
        &raw mut base as *mut u16,
        (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) - 12),
        text(material, c"name".as_ptr().cast_mut()),
    );
    let mut n: i32 = wcslen(&raw mut base as *mut u16) as i32;
    base[{
        let old = n;
        n += 1;
        old
    } as usize] = 32u16;
    base[n as usize] = 0u16;
    let mut sources: [*mut Json; 3] = [
        get(p, c"customMaterials".as_ptr().cast_mut()),
        get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
        get(scene_library().data, c"materials".as_ptr().cast_mut()),
    ];
    let mut limit: i32 = 3;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            limit += count(sources[i as usize]);
            i += 1;
        }
    }
    // Copy numbers already used by a finish with the same base name.
    let mut taken: Vec<bool> = vec![false; limit as usize];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            {
                let mut j: i32 = 0;
                'cycle3: while (j < count(sources[i as usize])) {
                    {
                        let mut value: [u16; 1024] = [0; 1024];
                        wide(
                            &raw mut value as *mut u16,
                            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                            text(at(sources[i as usize], j), c"name".as_ptr().cast_mut()),
                        );
                        if ((wcslen(&raw mut value as *mut u16) as i32) <= n
                            || CompareStringOrdinal(
                                &raw mut base as *mut u16,
                                n,
                                &raw mut value as *mut u16,
                                n,
                                1,
                            ) != 2
                            || (value[n as usize] as i32) < (49u16 as i32)
                            || (value[n as usize] as i32) > (57u16 as i32))
                        {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        let mut end: *mut u16 = null_mut::<u16>();
                        let k: i32 = wcstol(
                            (&raw mut value as *mut u16).offset(n as isize),
                            &raw mut end,
                            10,
                        );
                        if (*end) == 0 && k >= 2 && k < limit {
                            taken[k as usize] = true;
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    let next: i32 = (2..limit).find(|&k| !taken[k as usize]).unwrap_or(limit);
    swprintf(
        (&raw mut base as *mut u16).offset(n as isize),
        ((((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) - n) as usize),
        wide_ptr!("%d"),
        next,
    );
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut base as *mut u16,
        -1i32,
        out,
        4096,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        strcpy(out, c"Custom Material".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn copy_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    context;
    enable_inspector_field(
        h,
        c"name".as_ptr().cast_mut(),
        !is(
            changes,
            c"action".as_ptr().cast_mut(),
            c"source".as_ptr().cast_mut(),
        ),
    );
}

unsafe fn adjusted_copy(
    p: *mut Json,
    hit: PaintHit,
    material: *mut Json,
    scope: *mut i8,
) -> *mut Json {
    let n: i32 = paint_outside(p, hit, scope);
    if n < 0 {
        notice(wide_ptr!(
            "This plan has too many surfaces to check where this material is used."
        ));
        return null_mut::<Json>();
    }
    if n == 0 {
        return material_draft(material, true);
    }
    let opts: *mut Json = node(OBJECT);
    let mut count0: [i8; 120] = [0; 120];
    let mut name: [i8; 4096] = [0; 4096];
    snprintf(
        &raw mut count0 as *mut i8,
        size_of::<[i8; 120]>(),
        c"%d other surface%s".as_ptr().cast_mut(),
        n,
        if n == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
    );
    next_copy_name(&raw mut name as *mut i8, p, material);
    setstr(opts, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    let mut fields: [Setting; 4] = [
        Setting {
            page: wide_ptr!("Material"),
            path: c"_name".as_ptr().cast_mut(),
            label: wide_ptr!("Material in use"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(material, c"name".as_ptr().cast_mut()),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Material"),
            path: c"_uses".as_ptr().cast_mut(),
            label: wide_ptr!("Outside this selection"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut count0 as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Material"),
            path: c"action".as_ptr().cast_mut(),
            label: wide_ptr!("Apply changes to"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"copy=Copy for these surfaces|source=Original throughout plan"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Material"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Copy name"),
            type_: LABEL,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Create Copy of Material"),
        target: opts,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    ui.on_edit = Some(copy_fields);
    let mut draft: *mut Json = null_mut::<Json>();
    if inspect_settings(&raw mut ui) {
        let all: bool = is(
            opts,
            c"action".as_ptr().cast_mut(),
            c"source".as_ptr().cast_mut(),
        );
        draft = material_draft(material, all);
        if !all {
            setstr(
                draft,
                c"name".as_ptr().cast_mut(),
                if (*trim_field(opts, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(opts, c"name".as_ptr().cast_mut())
                } else {
                    (&raw mut name as *mut i8)
                },
            );
        }
    }
    drop(opts);
    return draft;
}

#[no_mangle]
pub unsafe extern "C" fn paint_hit(hit: PaintHit) -> bool {
    let p: *mut Json = plan();
    let state: *mut Json = painter();
    let current: *mut Json = shown_material(p, hit);
    if app().variant.get() == PAINT_PICK
        || (app().variant.get() != PAINT_EDIT && (keydown(18) as i32) != 0)
    {
        if !current.is_null() {
            paint_activate(current);
        } else {
            notice(wide_ptr!("Select a surface with a material to sample."));
        }
        return true;
    }
    if app().variant.get() == PAINT_EDIT {
        if current.is_null() {
            notice(wide_ptr!("That surface has no editable material."));
            return true;
        }
        let scope: *mut i8 = text(state, c"adjustScope".as_ptr().cast_mut());
        let draft: *mut Json = adjusted_copy(p, hit, current, scope);
        if draft.is_null() {
            return true;
        }
        let all: bool = strcmp(id(draft), id(current)) == 0;
        if define_material(draft) {
            let saved: *mut Json = save_material(p, draft);
            if saved.is_null() {
                notice(wide_ptr!("The plan material limit has been reached."));
            } else if all {
                changed(true);
            } else {
                changed(paint_apply(p, hit, scope, true, saved, false) > 0);
            }
        }
        drop(draft);
        return true;
    }
    let n: i32 = paint_apply(
        p,
        hit,
        text(state, c"scope".as_ptr().cast_mut()),
        option(state, c"match".as_ptr().cast_mut(), true),
        paint_current(),
        flag(state, c"blend".as_ptr().cast_mut()),
    );
    if n != 0 {
        changed(n > 0);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn paint_at(pos: V, hit: *mut PaintHit) -> bool {
    let p: *mut Json = plan();
    let picked: *mut Json = pick(pos);
    let group: *mut i8 = entity_group(p, picked);
    if !picked.is_null()
        && !(strcmp(group, c"walls".as_ptr().cast_mut()) == 0)
        && !(strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0)
        && (paint_target(p, floor_data(), app().faces.as_ptr(), pos, picked, hit) as i32) != 0
        && (*hit).owner == picked
    {
        return true;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut reach: f64 = 10.0f64 / fmax(tool_zoom(), 0.02f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w)
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"invisible".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !object_visible(p, w, c"walls".as_ptr().cast_mut(), false)
                    || (item_locked(w) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let axis: V = vec(w);
                let d: f64 = dot(sub(pos, a), axis);
                if d <= 0.0f64 || d >= dot(axis, axis) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let gap: f64 = dist(pos, closest(pos, a, pt(w, c"b".as_ptr().cast_mut())))
                    - num(w, c"thickness".as_ptr().cast_mut()) / 2.0f64;
                if gap <= reach {
                    reach = gap;
                    best = w;
                }
            }
            i += 1;
        }
    }
    return paint_target(p, floor_data(), app().faces.as_ptr(), pos, best, hit);
}

struct PaintHover {
    p: Cell<*mut Json>,
    revision: Cell<u64>,
    book: Cell<MaterialBook>,
    indexed: Cell<bool>,
    pending: Cell<bool>,
    ready: Cell<bool>,
    pick0: Cell<bool>,
    match_: Cell<bool>,
    scope: Cell<[i8; 24]>,
    hit: Cell<PaintHit>,
    set: Cell<PaintSet>,
    pixel: Cell<V>,
    pos: Cell<V>,
    view: Cell<i32>,
    label: Cell<[i8; 512]>,
}
impl Default for PaintHover {
    fn default() -> Self {
        Self {
            p: Cell::new(Default::default()),
            revision: Cell::new(Default::default()),
            book: Cell::new(Default::default()),
            indexed: Cell::new(Default::default()),
            pending: Cell::new(Default::default()),
            ready: Cell::new(Default::default()),
            pick0: Cell::new(Default::default()),
            match_: Cell::new(Default::default()),
            scope: Cell::new(Default::default()),
            hit: Cell::new(Default::default()),
            set: Cell::new(Default::default()),
            pixel: Cell::new(Default::default()),
            pos: Cell::new(Default::default()),
            view: Cell::new(Default::default()),
            label: Cell::new([Default::default(); 512]),
        }
    }
}
impl PaintHover {
    fn reset(&self) {
        self.p.set(Default::default());
        self.revision.set(Default::default());
        self.book.set(Default::default());
        self.indexed.set(Default::default());
        self.pending.set(Default::default());
        self.ready.set(Default::default());
        self.pick0.set(Default::default());
        self.match_.set(Default::default());
        self.scope.set(Default::default());
        self.hit.set(Default::default());
        self.set.set(Default::default());
        self.pixel.set(Default::default());
        self.pos.set(Default::default());
        self.view.set(Default::default());
        self.label.set([Default::default(); 512]);
    }
}
thread_local! {
    static PAINT_HOVER: Rc<PaintHover> = Rc::default();
}

#[no_mangle]
pub unsafe extern "C" fn clear_paint_hover() {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    if (paint_hover.pending.get() as i32) != 0 && !app().main.get().is_null() {
        KillTimer(app().main.get(), 9u64);
    }
    free_material_book(paint_hover.book.as_ptr());
    free(paint_hover.set.get().items as *mut c_void);
    paint_hover.reset();
}

unsafe fn describe_paint(hit: PaintHit) {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    let current: *mut Json = shown_material(plan(), hit);
    let color0: *mut Json = paint_current();
    let name: *mut i8 = if !current.is_null() {
        text(current, c"name".as_ptr().cast_mut())
    } else {
        c"Default finish".as_ptr().cast_mut()
    };
    let pick0: bool = app().variant.get() == PAINT_PICK
        || ((keydown(18) as i32) != 0 && app().variant.get() != PAINT_EDIT);
    let mut count0: [i8; 48] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if paint_hover.set.get().n > 1 {
        snprintf(
            &raw mut count0 as *mut i8,
            size_of::<[i8; 48]>(),
            c"  (%d surfaces)".as_ptr().cast_mut(),
            paint_hover.set.get().n,
        );
    }
    format_utf8!(
        ((paint_hover.label.as_ptr()) as *mut i8),
        size_of::<[i8; 512]>(),
        c"%.185s  %s%.185s%s".as_ptr().cast_mut(),
        name,
        (if ((pick0 as i32) != 0) {
            c"(pick up)".as_ptr().cast_mut()
        } else {
            (if (app().variant.get() == PAINT_EDIT) {
                c"(edit)".as_ptr().cast_mut()
            } else {
                c"->  ".as_ptr().cast_mut()
            })
        }),
        (if (((pick0 as i32) != 0) || (app().variant.get() == PAINT_EDIT)) {
            c"".as_ptr().cast_mut()
        } else {
            (if !(color0).is_null() {
                text(color0, c"name".as_ptr().cast_mut())
            } else {
                c"Default finish".as_ptr().cast_mut()
            })
        }),
        ((&raw mut count0) as *mut i8)
    );
}

unsafe extern "C" fn paint_readout(h: *mut c_void, message: u32, timer: u64, time0: u32) {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    message;
    time0;
    if !h.is_null() {
        KillTimer(h, timer);
    }
    paint_hover.pending.set(false);
    if app().drag.get() != 0
        || app().tool.get() != PAINT_TOOL
        || app().view.get() != paint_hover.view.get()
        || app().view.get() == PLAN_VIEW
    {
        return;
    }
    let mut hit: PaintHit = zeroed::<PaintHit>();
    paint_hover.label.as_array_of_cells()[0].set(0 as i8);
    if view_surface(
        paint_hover.pixel.get().x as i32,
        paint_hover.pixel.get().y as i32,
        &raw mut hit,
    ) {
        describe_paint(hit);
    }
    status();
}

#[no_mangle]
pub extern "C" fn paint_preview() -> *mut PaintSet {
    if !editor_available() {
        return null_mut();
    }
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    if app().tool.get() != PAINT_TOOL
        || app().view.get() != paint_hover.view.get()
        || app().drag.get() != 0
        || (app().printing.get() as i32) != 0
        || !paint_hover.ready.get()
        || paint_hover.p.get() != plan()
        || app().doc.get().revision != paint_hover.revision.get()
    {
        return null_mut::<PaintSet>();
    }
    return paint_hover.set.as_ptr();
}

#[no_mangle]
pub extern "C" fn paint_readout_text() -> *mut i8 {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    return if !paint_preview().is_null() {
        (paint_hover.label.as_ptr() as *mut i8)
    } else {
        c"".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn paint_motion(pos: V, pixel: V) {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    if app().tool.get() != PAINT_TOOL || app().drag.get() != 0 || (app().printing.get() as i32) != 0
    {
        return;
    }
    if app().view.get() != paint_hover.view.get()
        || paint_hover.p.get() != plan()
        || paint_hover.revision.get() != app().doc.get().revision
    {
        clear_paint_hover();
        paint_hover.view.set(app().view.get());
        paint_hover.p.set(plan());
        paint_hover.revision.set(app().doc.get().revision);
    }
    paint_hover.pos.set(pos);
    paint_hover.pixel.set(pixel);
    if app().view.get() != PLAN_VIEW {
        paint_hover.ready.set(true);
        if !paint_hover.pending.get() {
            if !app().main.get().is_null()
                && SetTimer(app().main.get(), 9u64, 90u32, Some(paint_readout)) != 0
            {
                paint_hover.pending.set(true);
            } else {
                paint_readout(null_mut::<c_void>(), 0u32, 0u64, 0u32);
            }
        }
        return;
    }
    let mut hit: PaintHit = zeroed::<PaintHit>();
    let p: *mut Json = plan();
    let state: *mut Json = painter();
    if !paint_at(pos, &raw mut hit) {
        paint_hover.ready.set(false);
        return;
    }
    let mut scope: *mut i8 = text(
        state,
        if app().variant.get() == PAINT_EDIT {
            c"adjustScope".as_ptr().cast_mut()
        } else {
            c"scope".as_ptr().cast_mut()
        },
    );
    if (*scope) == 0 {
        scope = if app().variant.get() == PAINT_EDIT {
            c"plan".as_ptr().cast_mut()
        } else {
            c"component".as_ptr().cast_mut()
        };
    }
    let pick0: bool = app().variant.get() == PAINT_PICK
        || ((keydown(18) as i32) != 0 && app().variant.get() != PAINT_EDIT);
    let match_: bool = app().variant.get() == PAINT_EDIT
        || (option(state, c"match".as_ptr().cast_mut(), true) as i32) != 0;
    let previous_hit = paint_hover.hit.get();
    if !paint_hover.ready.get()
        || (paint_hover.pick0.get() as i32) != (pick0 as i32)
        || (paint_hover.match_.get() as i32) != (match_ as i32)
        || !(strcmp(scope, paint_hover.scope.as_ptr() as *mut i8) == 0)
        || paint_order(&hit, &previous_hit).is_ne()
        || (strcmp(scope, c"object".as_ptr().cast_mut()) == 0
            && wall_side(&hit.slot)
            && side_room(
                app().faces.as_ptr(),
                hit.owner,
                (*(&raw mut hit.slot as *mut i8) as i32) != 108,
                hit.at,
            ) != side_room(
                app().faces.as_ptr(),
                hit.owner,
                (*(&raw mut hit.slot as *mut i8) as i32) != 108,
                paint_hover.hit.get().at,
            ))
    {
        if !pick0
            && !(strcmp(scope, c"component".as_ptr().cast_mut()) == 0)
            && !paint_hover.indexed.get()
        {
            paint_hover.book.set(surface_index(p, null_mut::<Json>()));
            paint_hover.indexed.set(true);
        }
        free(paint_hover.set.get().items as *mut c_void);
        paint_hover.set.set(PaintSet::default());
        if pick0 {
            add_paint(p, paint_hover.set.as_ptr(), hit);
        } else {
            paint_hover.set.set(collect_paint(
                p,
                hit,
                scope,
                match_,
                shown_id(p, hit),
                (if (paint_hover.indexed.get() as i32) != 0 {
                    (paint_hover.book.as_ptr())
                } else {
                    null_mut::<MaterialBook>()
                }),
            ));
        }
        paint_hover.hit.set(hit);
        paint_hover.pick0.set(pick0);
        paint_hover.match_.set(match_);
        snprintf(
            paint_hover.scope.as_ptr() as *mut i8,
            size_of::<[i8; 24]>(),
            c"%s".as_ptr().cast_mut(),
            scope,
        );
    }
    paint_hover.ready.set(true);
    describe_paint(hit);
}

unsafe fn refresh_painter() {
    let paint_hover = PAINT_HOVER.with(Rc::clone);
    preferences_save();
    if !paint_preview().is_null() {
        paint_motion(paint_hover.pos.get(), paint_hover.pixel.get());
    }
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn paint_click(pos: V) -> bool {
    if app().tool.get() != PAINT_TOOL {
        return false;
    }
    let mut hit: PaintHit = zeroed::<PaintHit>();
    if paint_at(pos, &raw mut hit) {
        paint_hit(hit);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn painter_command(cmd: i32) -> bool {
    if cmd == PAINT_PICK || cmd == PAINT_EDIT {
        start_variant(PAINT_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == MAT_RESTORE {
        let mut material: *mut Json = null_mut::<Json>();
        if paint_current().is_null() {
            let recent: *mut Json = get(painter(), c"recent".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(recent) {
                    {
                        material = catalog_material(plan(), str(at(recent, i)));
                        if !material.is_null() {
                            break 'cycle1;
                        }
                    }
                    i += 1;
                }
            }
            if material.is_null() {
                material = catalog_material(plan(), c"paint-white".as_ptr().cast_mut());
            }
        }
        paint_activate(material);
        return true;
    }
    if cmd >= MAT_COMPONENT && cmd <= MAT_WHOLE {
        const SCOPE: [*mut i8; 5] = [
            c"component".as_ptr().cast_mut(),
            c"object".as_ptr().cast_mut(),
            c"room".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
            c"plan".as_ptr().cast_mut(),
        ];
        material_set_scope(SCOPE[(cmd - MAT_COMPONENT) as usize]);
        return true;
    }
    if cmd == MAT_MATCH || cmd == MAT_BLEND {
        let key: *mut i8 = if cmd == MAT_MATCH {
            c"match".as_ptr().cast_mut()
        } else {
            c"blend".as_ptr().cast_mut()
        };
        let state: *mut Json = painter();
        setbool(state, key, !option(state, key, cmd == MAT_MATCH));
        refresh_painter();
        return true;
    }
    if cmd == MAT_OPTIONS {
        let state: *mut Json = painter();
        let mut fields: [Setting; 5] = [
            Setting {
                page: wide_ptr!("Painter"),
                path: c"scope".as_ptr().cast_mut(),
                label: wide_ptr!("Paint scope"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"component=Component|object=Object|room=Room|floor=Floor|plan=Plan"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Painter"),
                path: c"match".as_ptr().cast_mut(),
                label: wide_ptr!("Match the clicked material"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Painter"),
                path: c"roomSlot".as_ptr().cast_mut(),
                label: wide_ptr!("Inside a room"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"floor=Floor|ceiling=Ceiling".as_ptr().cast_mut(),
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Painter"),
                path: c"blend".as_ptr().cast_mut(),
                label: wide_ptr!("Blend colors with textures"),
                type_: CHECK_BOX,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Painter"),
                path: c"adjustScope".as_ptr().cast_mut(),
                label: wide_ptr!("Adjust definition in"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"plan=Plan|floor=Floor|room=Room|object=Object|component=Component"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Material Painter"),
            target: state,
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
            ..Default::default()
        };
        if inspect_settings(&raw mut ui) {
            refresh_painter();
        }
        return true;
    }
    return false;
}

#[cfg(test)]
mod paint_tests {
    use super::*;

    fn node(n: usize) -> *mut Json {
        // Only compared, never read.
        (n * 64) as *mut Json
    }

    fn slot(text: &str) -> [i8; 128] {
        let mut out = [0; 128];
        for (to, from) in out.iter_mut().zip(text.bytes()) {
            *to = from as i8;
        }
        out
    }

    fn hit(level: usize, owner: usize, name: &str, room: i32) -> PaintHit {
        PaintHit {
            owner: node(owner),
            level: node(level),
            room,
            slot: slot(name),
            // SAFETY: a hit is plain data, and zero is valid for each field.
            ..unsafe { zeroed() }
        }
    }

    #[test]
    fn wall_faces_are_named_by_their_side() {
        let left: &[u8] = b"left";
        let right: &[u8] = b"right";
        assert_eq!(wall_face(&slot("left")), Some(left));
        assert_eq!(wall_face(&slot("left@room-1")), Some(left));
        assert_eq!(wall_face(&slot("right")), Some(right));
        assert_eq!(wall_face(&slot("right@outside")), Some(right));
        for other in ["", "lef", "lefty", "left-", "rights", "floor", "trim@left"] {
            assert_eq!(wall_face(&slot(other)), None, "{other}");
            assert!(!wall_side(&slot(other)), "{other}");
        }
        assert!(room_slot(&slot("floor")));
        assert!(room_slot(&slot("ceiling")));
        assert!(!room_slot(&slot("floors")));
        assert!(!room_slot(&slot("ceil")));
        assert!(!room_slot(&slot("")));
        // A full buffer has no terminator.
        assert_eq!(slot_text(&[97; 128]).count(), 128);
    }

    #[test]
    fn slots_sort_bytewise_with_faces_as_sides() {
        use Ordering::*;
        let order = |a: &str, b: &str| slot_order(&slot(a), &slot(b));
        assert_eq!(order("left@a", "left@b"), Equal);
        assert_eq!(order("left@a", "left"), Equal);
        assert_eq!(order("left@a", "right@a"), Less);
        assert_eq!(order("right", "left@z"), Greater);
        assert_eq!(order("ceiling", "floor"), Less);
        assert_eq!(order("floor", "floor"), Equal);
        assert_eq!(order("floor", "floors"), Less);
        assert_eq!(order("left", "lefty"), Less);
        assert_eq!(order("lefty", "left@a"), Greater);
        assert_eq!(order("trim", "right@a"), Greater);
        assert_eq!(order("", "left"), Less);
        // Bytes above 127 sort after plain text, as `strcmp` does.
        assert_eq!(order("\u{e9}", "z"), Greater);
    }

    #[test]
    fn surfaces_are_identified_by_level_owner_slot_and_room() {
        use Ordering::*;
        assert_eq!(paint_order(&hit(1, 9, "top", 0), &hit(2, 1, "a", 0)), Less);
        assert_eq!(paint_order(&hit(2, 1, "top", 0), &hit(2, 3, "a", 0)), Less);
        assert_eq!(paint_order(&hit(2, 3, "b", 0), &hit(2, 3, "a", 5)), Greater);
        // Only room surfaces and wall faces depend on the room.
        assert_eq!(
            paint_order(&hit(2, 3, "top", 1), &hit(2, 3, "top", 2)),
            Equal
        );
        assert_eq!(
            paint_order(&hit(2, 0, "floor", 1), &hit(2, 0, "floor", 2)),
            Less
        );
        assert_eq!(
            paint_order(&hit(2, 3, "left@a", 4), &hit(2, 3, "left@b", 1)),
            Greater
        );
        assert_eq!(
            paint_order(&hit(2, 3, "left@a", 4), &hit(2, 3, "left", 4)),
            Equal
        );
    }

    #[test]
    fn duplicate_hits_collapse_and_keep_a_source() {
        let mut items = vec![
            hit(1, 2, "left@a", 3),
            hit(1, 1, "top", 0),
            hit(1, 2, "left", 3),
            hit(1, 0, "floor", 3),
            hit(1, 2, "right", 3),
            hit(1, 1, "top", 8),
            hit(1, 2, "left@a", 5),
        ];
        items[5].source = node(77);
        let n = distinct_hits(&mut items);
        let found: Vec<(usize, Vec<u8>, i32)> = items[..n]
            .iter()
            .map(|h| (h.owner as usize / 64, slot_text(&h.slot).collect(), h.room))
            .collect();
        assert_eq!(found.len(), 5);
        assert_eq!(found[0], (0, b"floor".to_vec(), 3));
        assert_eq!(found[1].0, 1);
        assert_eq!(items[1].source, node(77));
        assert_eq!((found[2].0, found[2].2), (2, 3));
        assert_eq!((found[3].0, found[3].2), (2, 5));
        assert_eq!(found[4], (2, b"right".to_vec(), 3));
        let hits = &items[..n];
        assert!(hits
            .windows(2)
            .all(|pair| paint_order(&pair[0], &pair[1]).is_lt()));
        let listed = |h: PaintHit| crt_search(hits, |item| paint_order(&h, item)).is_some();
        assert!(listed(hit(1, 2, "left@other", 5)));
        assert!(listed(hit(1, 1, "top", 99)));
        assert!(!listed(hit(1, 2, "left", 4)));
        assert!(!listed(hit(2, 2, "left", 3)));
        assert!(!listed(hit(1, 0, "ceiling", 3)));

        assert_eq!(distinct_hits(&mut []), 0);
        assert_eq!(distinct_hits(&mut [hit(1, 1, "top", 0)]), 1);
    }

    #[test]
    fn an_empty_set_contains_nothing() {
        let mut items = [hit(1, 1, "top", 0), hit(1, 2, "top", 0)];
        let mut set = PaintSet {
            items: items.as_mut_ptr(),
            n: 2,
            capacity: 2,
            limited: false,
        };
        let mut probe = hit(1, 2, "top", 4);
        let mut empty = PaintSet::default();
        // SAFETY: the set describes the local array, and the probe is live.
        unsafe {
            assert!(paint_contains(&mut set, &mut probe));
            let first = set.items;
            assert!(paint_contains(&mut set, first));
            probe.owner = node(3);
            assert!(!paint_contains(&mut set, &mut probe));
            assert!(!paint_contains(&mut empty, &mut probe));
            distinct_paint(&mut empty);
            distinct_paint(&mut set);
        }
        assert_eq!(set.n, 2);
    }
}
