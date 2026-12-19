use crate::*;
use std::ffi::CStr;

fn anchor_for(kind: &CStr, key: &CStr, entity: PlanRef<'_>) -> json::Owned {
    let mut a = json::Owned::empty_object();
    a.edit().set_text(c"k", kind);
    a.edit().set_text(key, entity.id());
    a
}

pub(crate) fn wall_end_anchor(w: PlanRef<'_>, end: bool, side: i32) -> json::Owned {
    let mut a = anchor_for(c"wend", c"w", w);
    a.edit().set_text(c"end", if end { c"b" } else { c"a" });
    a.edit().set_number(c"side", f64::from(side));
    a
}

pub(crate) fn wall_face_anchor(w: PlanRef<'_>, q: V, side: i32) -> json::Owned {
    let mut a = anchor_for(c"wpt", c"w", w);
    a.edit()
        .set_number(c"s", dot(sub(q, w.point(c"a")), unit(w.direction())));
    a.edit().set_number(c"side", f64::from(side));
    a
}

pub(crate) fn opening_anchor(o: PlanRef<'_>, side: i32, mark: i32, allowance: f64) -> json::Owned {
    let mut a = anchor_for(c"open", c"o", o);
    let place = if mark < 0 {
        c"s0"
    } else if mark > 0 {
        c"s1"
    } else {
        c"c"
    };
    a.edit().set_text(c"at", place);
    a.edit().set_number(c"side", f64::from(side));
    if allowance != 0. {
        a.edit().set_number(c"d", allowance);
    }
    a
}

fn object_anchor(o: PlanRef<'_>, lx: f64, ly: f64) -> json::Owned {
    let mut a = anchor_for(c"obj", c"o", o);
    a.edit().set_number(c"lx", lx);
    a.edit().set_number(c"ly", ly);
    a
}

fn cad_anchor(o: PlanRef<'_>, index: i32) -> json::Owned {
    let mut a = anchor_for(c"cad", c"id", o);
    a.edit().set_number(c"i", f64::from(index));
    a
}

/// # Safety
/// Borrow a readable wall for this call. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dim_wall_end(w: *mut Json, end: i32, side: i32) -> *mut Json {
    wall_end_anchor(unsafe { PlanRef::from_raw(w) }, end != 0, side).into_raw()
}

/// # Safety
/// Borrow a readable wall for this call. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dim_wall_face(w: *mut Json, q: V, side: i32) -> *mut Json {
    wall_face_anchor(unsafe { PlanRef::from_raw(w) }, q, side).into_raw()
}

/// # Safety
/// Borrow a readable opening. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dim_open(o: *mut Json, side: i32, mark: i32, allowance: f64) -> *mut Json {
    opening_anchor(unsafe { PlanRef::from_raw(o) }, side, mark, allowance).into_raw()
}

/// # Safety
/// Borrow a readable object. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dim_object(o: *mut Json, lx: f64, ly: f64) -> *mut Json {
    object_anchor(unsafe { PlanRef::from_raw(o) }, lx, ly).into_raw()
}

/// # Safety
/// Borrow a readable shape. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dim_cad(o: *mut Json, index: i32) -> *mut Json {
    cad_anchor(unsafe { PlanRef::from_raw(o) }, index).into_raw()
}

fn endpoint(w: PlanRef<'_>, end: bool) -> V {
    w.point(if end { c"b" } else { c"a" })
}

fn end_point(walls: PlanRef<'_>, w: PlanRef<'_>, end: bool, side: i32) -> V {
    if side == 0 {
        return endpoint(w, end);
    }
    let corners = WallSet::all(walls).outline(w);
    let i = usize::from(end);
    corners[if side > 0 { i } else { 3 - i }]
}

#[derive(Clone, Copy)]
struct WallEnd<'a> {
    wall: PlanRef<'a>,
    end: bool,
    side: i32,
    q: V,
}

impl WallEnd<'_> {
    fn anchor(self) -> json::Owned {
        wall_end_anchor(self.wall, self.end, self.side)
    }
}

fn neighbor(w: PlanRef<'_>, other: PlanRef<'_>) -> bool {
    !other.same_node(w)
        && other.is(c"levelId", w.text(c"levelId"))
        && !other.is(c"kind", c"divider")
}

/// Find the nearest branch crossing this side of a through wall.
fn tee_bound<'a>(
    walls: PlanRef<'a>,
    w: PlanRef<'_>,
    end: bool,
    side: i32,
    position: f64,
) -> Option<WallEnd<'a>> {
    let start = w.point(c"a");
    let axis = unit(w.direction());
    let span = length(w.direction());
    let sign = if end { 1 } else { -1 };
    let mut best = 1e16;
    let mut found = None;
    for t in walls.children().filter(|&t| neighbor(w, t)) {
        for j in [false, true] {
            let q = endpoint(t, j);
            let delta = sub(q, start);
            let x = dot(delta, axis);
            let approach = cross(axis, sub(endpoint(t, !j), q));
            if x <= 0.5
                || x >= span - 0.5
                || cross(axis, delta).abs() > 0.5
                || approach.abs() < 1e-6
                || f64::from(side) * approach < 0.
                || f64::from(sign) * (x - position) < -0.01
            {
                continue;
            }
            let face = if side == 0 {
                0
            } else {
                sign * if approach < 0. { -1 } else { 1 } * if j { -1 } else { 1 }
            };
            let corner = end_point(walls, t, j, face);
            let distance = f64::from(sign) * (dot(sub(corner, start), axis) - position);
            if distance >= -0.01 && distance < best {
                best = distance;
                found = Some(WallEnd {
                    wall: t,
                    end: j,
                    side: face,
                    q: corner,
                });
            }
        }
    }
    found
}

/// Continue through a joint only on the unobstructed side. A malformed
/// cycle cannot keep the search walking around the same walls forever.
fn run_end<'a>(
    walls: PlanRef<'a>,
    mut w: PlanRef<'a>,
    mut end: bool,
    mut side: i32,
) -> WallEnd<'a> {
    for _ in 0..walls.count().min(500) {
        let q = endpoint(w, end);
        let sign = if end { 1 } else { -1 };
        let u = mul(unit(w.direction()), f64::from(sign));
        let toward = side * sign;
        let mut next = None;
        let mut blocked = false;
        for t in walls.children().filter(|&t| neighbor(w, t)) {
            let a = t.point(c"a");
            let b = t.point(c"b");
            if dist(q, closest(q, a, b)) > 0.5 {
                continue;
            }
            for j in [false, true] {
                let arm = sub(endpoint(t, j), q);
                if length(arm) < 0.5 {
                    continue;
                }
                let away = unit(arm);
                if dot(u, away) > 0.9999 && next.is_none() && dist(q, endpoint(t, !j)) < 0.5 {
                    next = Some((t, j));
                    continue;
                }
                if toward == 0 || cross(u, away) * f64::from(toward) > 1e-6 {
                    blocked = true;
                }
            }
        }
        let Some((wall, j)) = next else {
            break;
        };
        if blocked || (side != 0 && (w.num(c"thickness") - wall.num(c"thickness")).abs() > 0.01) {
            break;
        }
        w = wall;
        end = j;
        side = toward * if end { 1 } else { -1 };
        let at = if end { 0. } else { length(w.direction()) };
        if let Some(tee) = tee_bound(walls, w, end, side, at) {
            return tee;
        }
    }
    WallEnd {
        wall: w,
        end,
        side,
        q: end_point(walls, w, end, side),
    }
}

fn face_point(w: PlanRef<'_>, s: f64, side: i32) -> V {
    add(
        w.along(s),
        mul(
            perp(unit(w.direction())),
            f64::from(side) * w.num(c"thickness") * 0.5,
        ),
    )
}

fn object_point(o: PlanRef<'_>, lx: f64, ly: f64) -> V {
    let x = if o.flag(c"mirrored") { -lx } else { lx };
    add(
        o.xy(),
        rotate(
            v(x * o.num(c"width") * 0.5, ly * o.num(c"depth") * 0.5),
            o.num(c"rotation"),
        ),
    )
}

fn arc_center(shape: PlanRef<'_>) -> Option<V> {
    let pts = shape.field(c"pts");
    if !shape.is(c"kind", c"arc") || pts.count() != 3 {
        return None;
    }
    arc_through(pts.at(0).xy(), pts.at(1).xy(), pts.at(2).xy()).map(|(center, _)| center)
}

pub(crate) fn resolve_anchor(
    p: PlanRef<'_>,
    level: &CStr,
    a: PlanRef<'_>,
    previous: Option<V>,
) -> Option<V> {
    if a.kind() != OBJECT {
        return None;
    }
    let side = clamp(a.num(c"side"), -1., 1.) as i32;
    let on_level = |item: PlanRef<'_>| !item.is_null() && item.is(c"levelId", level);
    let q = match a.text(c"k").to_bytes() {
        b"wend" | b"wpt" => {
            let walls = p.field(c"walls");
            let w = walls.find_id(a.text(c"w"));
            if !on_level(w) {
                return None;
            }
            if a.is(c"k", c"wend") {
                let e = run_end(walls, w, a.is(c"end", c"b"), side);
                add(e.q, a.point(c"off"))
            } else {
                let s = previous.map_or_else(
                    || a.num(c"s"),
                    |prev| dot(sub(prev, w.point(c"a")), unit(w.direction())),
                );
                face_point(w, s, side)
            }
        }
        b"open" => {
            let o = p.field(c"openings").find_id(a.text(c"o"));
            let w = p.field(c"walls").find_id(o.text(c"wallId"));
            if !on_level(w) {
                return None;
            }
            let mark = match a.text(c"at").to_bytes() {
                b"s0" => -1.,
                b"s1" => 1.,
                _ => 0.,
            };
            face_point(
                w,
                o.num(c"offset") + mark * (o.num(c"width") * 0.5 + a.num(c"d")),
                side,
            )
        }
        b"obj" => {
            let o = p.field(c"objects").find_id(a.text(c"o"));
            if !on_level(o) {
                return None;
            }
            object_point(o, a.num(c"lx"), a.num(c"ly"))
        }
        b"cad" => {
            let o = p.field(c"cadShapes").find_id(a.id());
            if !on_level(o) {
                return None;
            }
            let pts = o.field(c"pts");
            let index = clamp(a.num(c"i"), -1., 10000000.) as i32;
            if index == 3 && pts.count() == 3 && o.is(c"kind", c"arc") {
                arc_center(o)?
            } else {
                let point = pts.at(index);
                if point.is_null() {
                    return None;
                }
                point.xy()
            }
        }
        _ => return None,
    };
    (q.x.abs() < 10000000. && q.y.abs() < 10000000.).then_some(q)
}

/// # Safety
/// Trees and the terminated level name are borrowed for this call.
/// Copy the optional previous point before writing the result, as the
/// native caller may use one variable for both.
#[no_mangle]
pub unsafe extern "C" fn dim_resolve(
    p: *mut Json,
    level: *mut i8,
    a: *mut Json,
    previous: *mut V,
    result: *mut V,
) -> bool {
    if level.is_null() || result.is_null() {
        return false;
    }
    let point = unsafe {
        resolve_anchor(
            PlanRef::from_raw(p),
            CStr::from_ptr(level),
            PlanRef::from_raw(a),
            previous.as_ref().copied(),
        )
    };
    let Some(q) = point else {
        return false;
    };
    unsafe { result.write(q) };
    true
}

// A wall may belong to the plan being modified. Keep its identity and
// geometry independent of the tree before taking an exclusive edit.
struct WallReference {
    id: std::ffi::CString,
    start: V,
    direction: V,
}

impl WallReference {
    fn read(wall: PlanRef<'_>) -> Self {
        Self {
            id: wall.id().to_owned(),
            start: wall.point(c"a"),
            direction: wall.direction(),
        }
    }
}

fn edit_anchors(plan: &mut PlanEdit<'_>, mut edit: impl FnMut(&mut PlanEdit<'_>, PlanRef<'_>)) {
    let (mut dimensions, openings) = plan.field_with(c"dimensions", c"openings");
    for i in 0..dimensions.view().count() {
        let mut dimension = dimensions.at(i);
        let mut anchors = dimension.field(c"anchors");
        for j in 0..anchors.view().count() {
            edit(&mut anchors.at(j), openings);
        }
    }
}

fn move_targets(
    plan: &mut PlanEdit<'_>,
    from: &std::ffi::CStr,
    to: &std::ffi::CStr,
    accept: impl Fn(PlanRef<'_>) -> bool,
) {
    let mut notes = plan.field(c"annotations");
    for i in 0..notes.view().count() {
        let mut note = notes.at(i);
        let target = note.view().field(c"target");
        if target.is(c"type", c"wall") && target.is(c"id", from) && accept(note.view()) {
            note.field(c"target").set_text(c"id", to);
        }
    }
}

fn split_references(
    plan: &mut PlanEdit<'_>,
    left: WallReference,
    right: &std::ffi::CStr,
    cut: f64,
) {
    edit_anchors(plan, |anchor, _| {
        let a = anchor.view();
        if !a.is(c"w", &left.id) {
            return;
        }
        if a.is(c"k", c"wend") && a.is(c"end", c"b") {
            anchor.set_text(c"w", right);
        } else if a.is(c"k", c"wpt") && a.num(c"s") > cut {
            let offset = a.num(c"s") - cut;
            anchor.set_text(c"w", right);
            anchor.set_number(c"s", offset);
        }
    });
    let axis = unit(left.direction);
    move_targets(plan, &left.id, right, |note| {
        note.is(c"kind", c"label") && dot(sub(note.point(c"tip"), left.start), axis) > cut
    });
}

#[no_mangle]
pub unsafe extern "C" fn dim_split(p: *mut Json, left: *mut Json, right: *mut Json, cut: f64) {
    let left = WallReference::read(PlanRef::from_raw(left));
    let right = PlanRef::from_raw(right).id().to_owned();
    split_references(&mut PlanEdit::from_raw(p), left, &right, cut);
}

fn transfer_references(
    plan: &mut PlanEdit<'_>,
    from: WallReference,
    to: Option<&std::ffi::CStr>,
    origin: V,
    axis: V,
) {
    let reverse = dot(from.direction, axis) < 0.;
    edit_anchors(plan, |anchor, openings| {
        let a = anchor.view();
        if reverse && a.is(c"k", c"open") {
            let opening = openings.find_id(a.text(c"o"));
            if !opening.is(c"wallId", &from.id) {
                return;
            }
            if !a.is(c"at", c"c") {
                let at = if a.is(c"at", c"s0") { c"s1" } else { c"s0" };
                anchor.set_text(c"at", at);
            }
        } else if (a.is(c"k", c"wpt") || a.is(c"k", c"wend")) && a.is(c"w", &from.id) {
            if a.is(c"k", c"wpt") {
                let pt = add(from.start, mul(unit(from.direction), a.num(c"s")));
                anchor.set_number(c"s", dot(sub(pt, origin), axis));
            } else if reverse {
                let end = if a.is(c"end", c"a") { c"b" } else { c"a" };
                anchor.set_text(c"end", end);
            }
            if let Some(to) = to {
                anchor.set_text(c"w", to);
            }
        } else {
            return;
        }
        if reverse {
            anchor.set_number(c"side", -anchor.view().num(c"side"));
        }
    });
    if let Some(to) = to {
        move_targets(plan, &from.id, to, |_| true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_transfer(
    p: *mut Json,
    from: *mut Json,
    to: *mut Json,
    origin: V,
    axis: V,
) {
    let next = (from != to).then(|| PlanRef::from_raw(to).id().to_owned());
    let old = WallReference::read(PlanRef::from_raw(from));
    transfer_references(
        &mut PlanEdit::from_raw(p),
        old,
        next.as_deref(),
        origin,
        axis,
    );
}

unsafe fn note_layers(p: *mut Json) {
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if !find_id(sets, c"dimensioned".as_ptr().cast_mut()).is_null() {
        return;
    }
    let o: *mut Json = push(sets, node(OBJECT));
    let values: *mut Json = put(o, c"overrides".as_ptr().cast_mut(), node(OBJECT));
    setstr(
        o,
        c"id".as_ptr().cast_mut(),
        c"dimensioned".as_ptr().cast_mut(),
    );
    setstr(
        o,
        c"name".as_ptr().cast_mut(),
        c"Dimensioned Plan".as_ptr().cast_mut(),
    );
    let mut names: [*mut i8; 7] = [
        c"dimensions".as_ptr().cast_mut(),
        c"dimensions-auto".as_ptr().cast_mut(),
        c"text".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"cad".as_ptr().cast_mut(),
        c"rooms".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            setbool(values, names[i as usize], i < 5);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_dimensions(p: *mut Json, migration: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let notes: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    if migration {
        note_layers(p);
    } else {
        refresh_dimensions(p);
    }
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let d: *mut Json = at(list, i);
                if (*text(d, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(d, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let level: *mut i8 = text(d, c"levelId".as_ptr().cast_mut());
                if find_id(levels, level).is_null() {
                    clear_layer(p, d);
                    remove_at(list, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (*text(d, c"kind".as_ptr().cast_mut())) == 0 {
                    setstr(
                        d,
                        c"kind".as_ptr().cast_mut(),
                        c"aligned".as_ptr().cast_mut(),
                    );
                }
                if get(d, c"offset".as_ptr().cast_mut()).is_null() {
                    setnum(d, c"offset".as_ptr().cast_mut(), 0.0f64);
                }
                if get(d, c"anchors".as_ptr().cast_mut()).is_null() || dim_count(d) > DIM_MAX_POINTS
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut live: bool = false;
                let mut had: bool = false;
                {
                    let mut j: i32 = dim_count(d) - 1;
                    'cycle2: while j >= 0 {
                        {
                            let a: *mut Json = at(get(d, c"anchors".as_ptr().cast_mut()), j);
                            if a.is_null() || (*a).kind != OBJECT {
                                {
                                    j -= 1;
                                    continue 'cycle2;
                                }
                            }
                            had = true;
                            let mut prev: V = dim_point(d, j);
                            let mut q: V = V::default();
                            if dim_resolve(p, level, a, &raw mut prev, &raw mut q) {
                                live = true;
                                if dist(q, prev) > 1e-08f64 {
                                    dim_set_point(d, j, q);
                                }
                                if is(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) {
                                    let w: *mut Json = find_id(
                                        get(p, c"walls".as_ptr().cast_mut()),
                                        text(a, c"w".as_ptr().cast_mut()),
                                    );
                                    setnum(
                                        a,
                                        c"s".as_ptr().cast_mut(),
                                        dot(sub(q, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w))),
                                    );
                                }
                            } else if !dim_remove(d, j) {
                                set_dimension_option(
                                    &mut PlanEdit::from_raw(d),
                                    c"anchors",
                                    j,
                                    None,
                                );
                            }
                        }
                        j -= 1;
                    }
                }
                if !live {
                    unset(d, c"anchors".as_ptr().cast_mut());
                    if (had as i32) != 0 && (flag(d, c"auto".as_ptr().cast_mut()) as i32) != 0 {
                        clear_layer(p, d);
                        remove_at(list, i);
                    }
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(notes) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(notes, i);
                let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
                if (*text(o, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let mut orphan: bool =
                    !is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut())
                        && find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null();
                if (is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) as i32) != 0
                    && ((is(
                        ref_,
                        c"type".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"opening".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"object".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"cad".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"dimension".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || ((is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"room".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            && strncmp(id(ref_), c"auto:".as_ptr().cast_mut(), 5usize) != 0))
                {
                    if label_target(p, o).is_null() {
                        orphan = true;
                    }
                }
                if orphan {
                    clear_layer(p, o);
                    remove_at(notes, i);
                }
            }
            i -= 1;
        }
    }
}

pub(crate) fn exterior_edge(wall: PlanRef<'_>, e: Stretch) -> i32 {
    if matches!(
        wall.text(c"kind").to_bytes(),
        b"railing" | b"deck-railing" | b"divider" | b"slab-footing"
    ) {
        0
    } else {
        i32::from(e.right >= 0) - i32::from(e.left >= 0)
    }
}

/// # Safety
/// The stretch must refer to a live wall or null.
#[no_mangle]
pub unsafe extern "C" fn dim_exterior(e: Stretch) -> i32 {
    exterior_edge(PlanRef::from_raw(e.wall), e)
}

pub(crate) fn outside_at(faces: FaceView<'_>, wall: PlanRef<'_>, q: V) -> i32 {
    for e in faces.edges() {
        if e.wall != wall.as_ptr().cast_mut() || dist(q, closest(q, e.a, e.b)) > 0.01 {
            continue;
        }
        if (e.left < 0) == (e.right < 0) {
            return 0;
        }
        let side = if e.left < 0 { 1 } else { -1 };
        return if dot(wall.direction(), sub(e.b, e.a)) >= 0.0 {
            side
        } else {
            -side
        };
    }
    0
}

/// # Safety
/// Borrow the wall and the detected room arrays for this call only.
#[no_mangle]
pub unsafe extern "C" fn dim_outside(f: *mut Faces, w: *mut Json, q: V) -> i32 {
    outside_at(FaceView::from_raw(f), PlanRef::from_raw(w), q)
}

/// # Safety
/// The list owns its CRT buffer and initialized prefix. A non-null
/// anchor is detached and consumed even if insertion fails.
#[no_mangle]
pub unsafe extern "C" fn dim_hit(list: *mut DimHits, q: V, owned: *mut Json, center: bool) {
    let Some(list) = (unsafe { list.as_mut() }) else {
        unsafe { drop(owned) };
        return;
    };
    let hit = DimHit {
        p: q,
        anchor: owned,
        center,
        ..Default::default()
    };
    // SAFETY: the native list exclusively owns its buffer. The checked
    // append only publishes the count after it initializes the new slot.
    if !unsafe {
        json::crt_append(
            &mut list.hits,
            &mut list.n,
            &mut list.cap,
            hit,
            16,
            DIM_MAX_POINTS,
        )
    } {
        list.limited = true;
        unsafe { drop(owned) };
    }
}

impl DimHits {
    /// # Safety
    /// The list owns the initialized prefix and its distinct anchors.
    unsafe fn entries(&mut self) -> Option<&mut [DimHit]> {
        if !(0..=DIM_MAX_POINTS).contains(&self.n) || self.n > self.cap {
            return None;
        }
        if self.n == 0 {
            return Some(&mut []);
        }
        if self.hits.is_null() {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts_mut(self.hits, self.n as usize) })
    }
}

/// # Safety
/// Release a list allocated by dim_hit or locate_dims, with no concurrent
/// access to the buffer or its anchors.
#[no_mangle]
pub unsafe extern "C" fn free_dim_hits(list: *mut DimHits) {
    let Some(list) = (unsafe { list.as_mut() }) else {
        return;
    };
    let mut owned = std::mem::take(list);
    if let Some(entries) = unsafe { owned.entries() } {
        for hit in entries {
            unsafe { drop(std::mem::take(&mut hit.anchor)) };
        }
    }
    unsafe { free(owned.hits.cast()) };
}

/// Sort by position, keeping ties in input order. Move every discarded hit
/// into the tail so its anchor is released exactly once by the caller.
fn rank_dimensions(
    hits: &mut [DimensionHit],
    start: V,
    axis: V,
    nearest: bool,
    same_kind: impl Fn(&DimensionHit, &DimensionHit) -> bool,
) -> usize {
    for (i, h) in hits.iter_mut().enumerate() {
        let delta = sub(h.p, start);
        h.along = dot(delta, axis);
        h.away = fabs(cross(axis, delta));
        h.order = i as i32;
    }
    hits.sort_unstable_by(|a, b| {
        (a.along + 0.0)
            .total_cmp(&(b.along + 0.0))
            .then(a.order.cmp(&b.order))
    });
    let mut kept = 0usize;
    for i in 0..hits.len() {
        let x = &hits[i];
        if kept != 0 && fabs(hits[kept - 1].along - x.along) < 0.25 {
            let old = &hits[kept - 1];
            if (old.anchor.is_none() && x.anchor.is_some())
                || (nearest && x.away < old.away - 0.01 && same_kind(x, old))
            {
                hits.swap(kept - 1, i);
            }
        } else {
            hits.swap(kept, i);
            kept += 1;
        }
    }
    kept
}

#[derive(Default)]
pub(crate) struct DimensionHits {
    pub(crate) items: Vec<DimensionHit>,
    pub(crate) limited: bool,
}

impl DimensionHits {
    pub(crate) fn push(&mut self, hit: DimensionHit) {
        if self.items.len() >= DIM_MAX_POINTS as usize {
            self.limited = true;
        } else {
            self.items.push(hit);
        }
    }
    pub(crate) fn add(&mut self, q: V, anchor: Option<json::Owned>, center: bool) {
        self.push(DimensionHit::new(q, anchor, center));
    }
    pub(crate) fn sort(&mut self, start: V, axis: V, nearest: bool) {
        let kept = rank_dimensions(&mut self.items, start, axis, nearest, |x, old| {
            x.reference().is(c"k", old.reference().text(c"k"))
        });
        self.items.truncate(kept);
    }

    fn into_native(self) -> DimHits {
        if self.items.is_empty() {
            return DimHits {
                limited: self.limited,
                ..Default::default()
            };
        }
        let capacity = self
            .items
            .capacity()
            .clamp(16, DIM_MAX_POINTS as usize)
            .next_power_of_two();
        let data: Vec<_> = self
            .items
            .into_iter()
            .map(DimensionHit::into_native)
            .collect();
        DimHits {
            hits: json::crt_copy_with_capacity(&data, capacity),
            n: data.len() as i32,
            cap: capacity as i32,
            limited: self.limited,
        }
    }
}

impl DimensionHit {
    fn into_native(self) -> DimHit {
        DimHit {
            p: self.p,
            anchor: self.anchor.map_or(null_mut(), json::Owned::into_raw),
            center: self.center,
            along: self.along,
            away: self.away,
            order: self.order,
        }
    }
}

/// Sort in the caller's existing allocation. Transfer the anchors out
/// first, so truncation drops exactly those omitted from the result.
unsafe fn sort_hits(list: *mut DimHits, start: V, axis: V, nearest: bool) {
    let Some(list) = (unsafe { list.as_mut() }) else {
        return;
    };
    let Some(entries) = (unsafe { list.entries() }) else {
        list.limited = true;
        return;
    };
    let mut hits = DimensionHits::default();
    for hit in entries.iter_mut() {
        // SAFETY: the list owns each anchor exactly once. Empty the
        // original slot before giving its tree to the Rust collection.
        let anchor = unsafe { json::Owned::take_root(std::mem::take(&mut hit.anchor)) };
        hits.add(hit.p, anchor, hit.center);
    }
    hits.sort(start, axis, nearest);
    let kept = hits.items.len();
    for (slot, hit) in entries.iter_mut().zip(hits.items) {
        *slot = hit.into_native();
    }
    list.n = kept as i32;
}

/// # Safety
/// The list exclusively owns the initialized prefix and detached anchors.
#[no_mangle]
pub unsafe extern "C" fn dim_sort(list: *mut DimHits, start: V, axis: V) {
    unsafe { sort_hits(list, start, axis, true) };
}

/// # Safety
/// The list exclusively owns the initialized prefix and detached anchors.
#[no_mangle]
pub unsafe extern "C" fn dim_sort_auto(list: *mut DimHits, start: V, axis: V) {
    unsafe { sort_hits(list, start, axis, false) };
}

/// An anchor and the point it measures always move together. Cloning a
/// reference for a second dimension copies its tree, never its address.
#[derive(Default)]
pub(crate) struct DimensionHit {
    pub(crate) p: V,
    pub(crate) anchor: Option<json::Owned>,
    pub(crate) center: bool,
    pub(crate) along: f64,
    pub(crate) away: f64,
    pub(crate) order: i32,
}

impl DimensionHit {
    pub(crate) fn new(p: V, anchor: Option<json::Owned>, center: bool) -> Self {
        Self {
            p,
            anchor,
            center,
            ..Default::default()
        }
    }
    pub(crate) fn reference(&self) -> PlanRef<'_> {
        self.anchor
            .as_ref()
            .map_or(PlanRef::empty(), json::Owned::view)
    }
    pub(crate) fn duplicate(&self) -> Self {
        Self::new(self.p, self.reference().duplicate(), self.center)
    }
}

pub(crate) fn dimension_from_points<'a>(
    level: &CStr,
    hits: impl IntoIterator<Item = &'a DimensionHit>,
    mut axis: V,
    line: V,
    tool: &CStr,
    centers: bool,
    widths: bool,
) -> Option<json::Owned> {
    let hits: Vec<_> = hits.into_iter().take(DIM_MAX_POINTS as usize + 1).collect();
    let [first, middle @ .., last] = hits.as_slice() else {
        return None;
    };
    if hits.len() > DIM_MAX_POINTS as usize {
        return None;
    }
    let mut draft = json::Owned::empty_object();
    let mut dimension = draft.edit();
    dimension.set_text(c"levelId", level);
    dimension.set_text(c"tool", tool);
    if axis.y.abs() < 1e-6 {
        dimension.set_text(c"kind", c"horizontal");
    } else if axis.x.abs() < 1e-6 {
        dimension.set_text(c"kind", c"vertical");
    } else {
        dimension.set_text(c"kind", c"linear");
        if axis.x < 0. {
            axis = mul(axis, -1.);
        }
        dimension.set_number(c"dir", atan2(axis.y, axis.x));
    }
    dimension.set_point(c"a", first.p);
    dimension.set_point(c"b", last.p);
    let offset = dot(sub(line, first.p), perp(dimension_axis(dimension.view())));
    dimension.set_number(c"offset", floor(offset * 1000. + 0.5) / 1000.);
    if !widths {
        dimension.set_flag(c"wallWidths", false);
    }
    if tool == c"running" {
        dimension.set_flag(c"running", true);
    }
    if !middle.is_empty() {
        let mut positions = dimension.require_array(c"mid");
        for hit in middle {
            positions.append_object().set_xy(hit.p);
        }
    }
    for (i, hit) in hits.iter().enumerate() {
        if let Some(anchor) = hit.reference().duplicate() {
            set_dimension_option(&mut dimension, c"anchors", i as i32, Some(anchor));
        }
        if centers && hit.center {
            dimension_extension(&mut dimension, i as i32).set_flag(c"center", true);
        }
    }
    Some(draft)
}

/// # Safety
/// The caller lends n initialized hits and their readable anchors.
/// Both names must be terminated. The new dimension belongs to the caller.
#[no_mangle]
pub unsafe extern "C" fn dim_from_hits(
    level: *mut i8,
    hits: *mut DimHit,
    n: i32,
    axis: V,
    line: V,
    tool: *mut i8,
    centers: bool,
    widths: bool,
) -> *mut Json {
    if hits.is_null() || !(2..=DIM_MAX_POINTS).contains(&n) {
        return null_mut();
    }
    let hits = unsafe { std::slice::from_raw_parts(hits, n as usize) };
    let points: Vec<_> = hits
        .iter()
        .map(|h| {
            let anchor = unsafe { PlanRef::from_raw(h.anchor) }.duplicate();
            DimensionHit::new(h.p, anchor, h.center)
        })
        .collect();
    let level = if level.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(level) }
    };
    let tool = if tool.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(tool) }
    };
    dimension_from_points(level, &points, axis, line, tool, centers, widths)
        .map_or(null_mut(), json::Owned::into_raw)
}

fn wall_run<'a>(
    p: PlanRef<'a>,
    faces: Option<FaceView<'_>>,
    w: PlanRef<'a>,
    q: V,
) -> Option<([WallEnd<'a>; 2], i32)> {
    if w.is_null() {
        return None;
    }
    let u = unit(w.direction());
    let a = w.point(c"a");
    let projection = closest(q, a, w.point(c"b"));
    let pos = dot(sub(projection, a), u);
    let mut side = faces.map_or(0, |faces| outside_at(faces, w, projection));
    if side == 0 {
        side = if cross(u, sub(q, projection)) < 0. {
            -1
        } else {
            1
        };
    }
    let walls = p.field(c"walls");
    let ends = [false, true]
        .map(|j| tee_bound(walls, w, j, side, pos).unwrap_or_else(|| run_end(walls, w, j, side)));
    (dist(ends[0].q, ends[1].q) >= 1.).then_some((ends, side))
}

/// Temporary dimensions use only the geometry, without creating or
/// dropping any JSON for the permanent dimension or its anchors.
pub(crate) fn wall_run_positions(p: PlanRef<'_>, w: PlanRef<'_>, q: V) -> Option<[V; 2]> {
    wall_run(p, None, w, q).map(|(ends, _)| ends.map(|e| e.q))
}

pub(crate) fn end_dimension(
    p: PlanRef<'_>,
    faces: Option<FaceView<'_>>,
    w: PlanRef<'_>,
    q: V,
) -> Option<json::Owned> {
    let (ends, side) = wall_run(p, faces, w, q)?;
    let hits = ends.map(|e| DimensionHit::new(e.q, Some(e.anchor()), false));
    let u = unit(w.direction());
    let shift = f64::from(side * 30);
    let line = add(hits[0].p, mul(perp(u), shift));
    let mut draft = dimension_from_points(w.text(c"levelId"), &hits, u, line, c"end", false, true)?;
    let offset = floor(shift * dot(unit(draft.view().direction()), u) + 0.5);
    draft.edit().set_text(c"kind", c"aligned");
    draft.edit().unset(c"dir");
    draft.edit().set_number(c"offset", offset);
    Some(draft)
}

/// # Safety
/// The plan, wall and optional room arrays stay readable during the call.
/// The caller takes ownership of any returned dimension.
#[no_mangle]
pub unsafe extern "C" fn dim_end_to_end(
    p: *mut Json,
    faces: *mut Faces,
    w: *mut Json,
    q: V,
) -> *mut Json {
    unsafe {
        end_dimension(
            PlanRef::from_raw(p),
            Some(FaceView::from_raw(faces)),
            PlanRef::from_raw(w),
            q,
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

struct SnapSearch {
    origin: V,
    limit: f64,
    result: DimensionHit,
}

impl SnapSearch {
    fn consider(&mut self, point: V, anchor: impl FnOnce() -> json::Owned) {
        let distance = dist(self.origin, point);
        if distance > self.limit || self.limit < 0. {
            return;
        }
        self.result = DimensionHit::new(point, Some(anchor()), false);
        self.limit = distance - 1e-8;
    }
}

pub(crate) fn dimension_snap(p: PlanRef<'_>, level: &CStr, at: V, radius: f64) -> DimensionHit {
    let walls = p.field(c"walls");
    let mut search = SnapSearch {
        origin: at,
        limit: radius,
        result: DimensionHit::new(at, None, false),
    };
    let on_level = |item: &PlanRef<'_>| item.is(c"levelId", level);
    for w in walls.children().filter(on_level) {
        for j in [false, true] {
            if dist(at, endpoint(w, j)) > radius + w.num(c"thickness") * 8. {
                continue;
            }
            for side in -1..=1 {
                let e = run_end(walls, w, j, side);
                if e.wall.same_node(w) {
                    search.consider(e.q, || wall_end_anchor(w, j, side));
                }
            }
        }
    }
    for o in p.field(c"openings").children() {
        let wall = walls.find_id(o.text(c"wallId"));
        if !on_level(&wall) {
            continue;
        }
        for side in -1..=1 {
            for k in -1..=1 {
                let x = face_point(
                    wall,
                    o.num(c"offset") + f64::from(k) * o.num(c"width") * 0.5,
                    side,
                );
                search.consider(x, || opening_anchor(o, side, k, 0.));
            }
        }
    }
    for o in p.field(c"objects").children().filter(on_level) {
        for x in [-1., 0., 1.] {
            for y in [-1., 0., 1.] {
                search.consider(object_point(o, x, y), || object_anchor(o, x, y));
            }
        }
    }
    for shape in p.field(c"cadShapes").children().filter(on_level) {
        for (i, pt) in shape.field(c"pts").children().enumerate() {
            search.consider(pt.xy(), || cad_anchor(shape, i as i32));
        }
        if let Some(center) = arc_center(shape) {
            search.consider(center, || cad_anchor(shape, 3));
        }
    }
    // A named feature wins before considering a free point on a wall.
    if search.result.anchor.is_some() {
        return search.result;
    }
    for w in walls.children().filter(on_level) {
        let c = closest(at, w.point(c"a"), w.point(c"b"));
        if dist(c, at) > radius + w.num(c"thickness") * 0.5 {
            continue;
        }
        for side in -1..=1 {
            let x = add(
                c,
                mul(
                    perp(unit(w.direction())),
                    f64::from(side) * w.num(c"thickness") * 0.5,
                ),
            );
            search.consider(x, || wall_face_anchor(w, x, side));
        }
    }
    search.result
}

/// # Safety
/// Borrow the plan and terminated level name for the search. The output
/// receives one point and the caller owns any returned anchor.
#[no_mangle]
pub unsafe extern "C" fn dim_snap(
    p: *mut Json,
    level: *mut i8,
    at: V,
    radius: f64,
    q: *mut V,
) -> *mut Json {
    if q.is_null() {
        return null_mut();
    }
    let hit = if level.is_null() {
        DimensionHit::new(at, None, false)
    } else {
        unsafe { dimension_snap(PlanRef::from_raw(p), CStr::from_ptr(level), at, radius) }
    };
    unsafe { q.write(hit.p) };
    hit.anchor.map_or(null_mut(), json::Owned::into_raw)
}

struct MeasureLine {
    start: V,
    axis: V,
    len: f64,
    reach: f64,
    hits: DimensionHits,
}

const ANGLE_TOLERANCE: f64 = 0.035;
const PARALLEL: f64 = 1. - ANGLE_TOLERANCE * ANGLE_TOLERANCE;

impl MeasureLine {
    fn within(&self, q: V) -> bool {
        let along = dot(sub(q, self.start), self.axis);
        along >= -0.5 && along <= self.len + 0.5
    }
    fn across(&self, q: V) -> f64 {
        cross(self.axis, sub(q, self.start))
    }
    fn reaches(&self, a: V, b: V) -> bool {
        let ta = self.across(a);
        let tb = self.across(b);
        fmin(ta, tb) <= self.reach && fmax(ta, tb) >= -self.reach
    }
    fn record(&mut self, q: V, center: bool, anchor: impl FnOnce() -> json::Owned) {
        if !self.within(q) {
            return;
        }
        if self.hits.items.len() >= DIM_MAX_POINTS as usize {
            self.hits.limited = true;
        } else {
            self.hits.add(q, Some(anchor()), center);
        }
    }
    fn wall_face(&mut self, w: PlanRef<'_>, opts: PlanRef<'_>, a: V, b: V, exterior: i32) {
        if !self.reaches(a, b) {
            return;
        }
        let wu = unit(w.direction());
        let normal = perp(wu);
        let da = dot(sub(a, w.point(c"a")), wu);
        let db = dot(sub(b, w.point(c"a")), wu);
        for side in -1..=1 {
            if side == 0 {
                if exterior != 0 || !opts.flag(c"intCenters") {
                    continue;
                }
            } else {
                let face = mul(normal, f64::from(side));
                let primary = face.x < -0.5 || (face.x.abs() <= 0.5 && face.y > 0.);
                let key = if exterior != 0 {
                    if side == exterior {
                        c"extPrimary"
                    } else {
                        c"extSecondary"
                    }
                } else if primary {
                    c"intPrimary"
                } else {
                    c"intSecondary"
                };
                if !opts.option(key, true) {
                    continue;
                }
            }
            let base = face_point(w, 0., side);
            let t = clamp(
                -self.across(base) / cross(self.axis, wu),
                fmin(da, db),
                fmax(da, db),
            );
            let q = add(base, mul(wu, t));
            self.record(q, side == 0, || wall_face_anchor(w, q, side));
        }
    }
    fn wall(&mut self, walls: PlanRef<'_>, w: PlanRef<'_>, faces: FaceView<'_>, opts: PlanRef<'_>) {
        let wu = unit(w.direction());
        let cosine = dot(wu, self.axis).abs();
        let a = w.point(c"a");
        if cosine < ANGLE_TOLERANCE {
            let mut found = false;
            for &edge in faces
                .edges()
                .iter()
                .filter(|e| e.wall == w.as_ptr().cast_mut())
            {
                found = true;
                self.wall_face(w, opts, edge.a, edge.b, exterior_edge(w, edge));
            }
            if !found {
                self.wall_face(w, opts, a, w.point(c"b"), 0);
            }
        } else if cosine > PARALLEL
            && self.across(a).abs() - w.num(c"thickness") * 0.5 <= self.reach
        {
            let side = if cross(wu, sub(self.start, a)) >= 0. {
                1
            } else {
                -1
            };
            for end in [false, true] {
                if wall_joint_at(walls, w, endpoint(w, end)) {
                    continue;
                }
                let q = end_point(walls, w, end, side);
                self.record(q, false, || wall_end_anchor(w, end, side));
            }
        }
    }
    fn opening(&mut self, o: PlanRef<'_>, wall: PlanRef<'_>, opts: PlanRef<'_>) {
        let axis = unit(wall.direction());
        let origin = wall.point(c"a");
        let h = wall.num(c"thickness") * 0.5;
        if dot(axis, self.axis).abs() < PARALLEL || self.across(origin).abs() - h > self.reach {
            return;
        }
        let sc = cross(axis, sub(self.start, origin));
        let side = if sc.abs() <= h {
            0
        } else if sc < 0. {
            -1
        } else {
            1
        };
        for j in -2i32..=2 {
            let (key, extra) = match j.abs() {
                2 => (c"openRough", 1.),
                1 => (c"openSides", 0.),
                _ => (c"openCenters", 0.),
            };
            if !opts.flag(key) {
                continue;
            }
            let mark = j.signum();
            let t = o.num(c"offset") + f64::from(mark) * (o.num(c"width") * 0.5 + extra);
            self.record(face_point(wall, t, side), j == 0, || {
                opening_anchor(o, side, mark, extra)
            });
        }
    }
    fn object(&mut self, o: PlanRef<'_>, opts: PlanRef<'_>) {
        let x = rotate(v(1., 0.), o.num(c"rotation"));
        let y = perp(x);
        let c = o.xy();
        let along_x = dot(x, self.axis).abs() > PARALLEL;
        let along_y = dot(y, self.axis).abs() > PARALLEL;
        let off = self.across(c);
        let hx = o.num(c"width") * 0.5;
        let hy = o.num(c"depth") * 0.5;
        if off.abs() - cross(self.axis, x).abs() * hx - cross(self.axis, y).abs() * hy > self.reach
        {
            return;
        }
        if opts.flag(c"objCenters") {
            self.record(c, true, || object_anchor(o, 0., 0.));
        }
        if !opts.flag(c"objSides") || (!along_x && !along_y) {
            return;
        }
        let facing = if off > 0. { -1 } else { 1 };
        let side = facing
            * if cross(self.axis, if along_x { y } else { x }) >= 0. {
                1
            } else {
                -1
            };
        let sign = if o.flag(c"mirrored") { -1 } else { 1 };
        for j in [-1, 1] {
            let lx = f64::from(if along_x { j } else { side } * sign);
            let ly = f64::from(if along_x { side } else { j });
            self.record(object_point(o, lx, ly), false, || object_anchor(o, lx, ly));
        }
    }
    fn cad(&mut self, o: PlanRef<'_>, opts: PlanRef<'_>) {
        if o.is(c"kind", c"circle") {
            return;
        }
        let points = o.field(c"pts");
        let arc = o.is(c"kind", c"arc");
        let n = points.count();
        for k in 0..n {
            if arc && k == 1 {
                continue;
            }
            let q = points.at(k).xy();
            if opts.flag(c"cadEnds") && self.across(q).abs() <= self.reach {
                self.record(q, false, || cad_anchor(o, k));
            }
            if !opts.flag(c"cadLines") || arc || (k == n - 1 && !o.flag(c"closed")) {
                continue;
            }
            let j = if k == n - 1 { 0 } else { k + 1 };
            let r = points.at(j).xy();
            if dist(q, r) < 0.25
                || dot(self.axis, unit(sub(r, q))).abs() > ANGLE_TOLERANCE
                || !self.reaches(q, r)
            {
                continue;
            }
            let (point, index) = if self.across(q).abs() <= self.across(r).abs() {
                (q, k)
            } else {
                (r, j)
            };
            self.record(point, false, || cad_anchor(o, index));
        }
    }
}

pub(crate) fn locate_dimensions(
    p: PlanRef<'_>,
    level: &CStr,
    faces: FaceView<'_>,
    a: V,
    b: V,
    opts: PlanRef<'_>,
    reach: f64,
) -> DimensionHits {
    let mut line = MeasureLine {
        start: a,
        axis: unit(sub(b, a)),
        len: dist(a, b),
        reach,
        hits: DimensionHits::default(),
    };
    if line.len < 0.5 {
        return line.hits;
    }
    let walls = p.field(c"walls");
    let on_level = |o: &PlanRef<'_>| o.is(c"levelId", level);
    if !opts.is(c"walls", c"none") {
        for w in walls.children().filter(on_level) {
            line.wall(walls, w, faces, opts);
        }
    }
    if opts.flag(c"openings") {
        for o in p.field(c"openings").children() {
            let w = walls.find_id(o.text(c"wallId"));
            if !w.is_null() && on_level(&w) {
                line.opening(o, w, opts);
            }
        }
    }
    if opts.flag(c"objects") {
        for o in p.field(c"objects").children().filter(on_level) {
            line.object(o, opts);
        }
    }
    if opts.flag(c"cad") {
        for o in p.field(c"cadShapes").children().filter(on_level) {
            line.cad(o, opts);
        }
    }
    line.hits.sort(a, line.axis, true);
    line.hits
}

/// # Safety
/// The optional room arrays, plan, level name and options are borrowed
/// only for this search. Release the returned buffer with free_dim_hits.
#[no_mangle]
pub unsafe extern "C" fn locate_dims(
    p: *mut Json,
    level: *mut i8,
    faces: *mut Faces,
    a: V,
    b: V,
    opts: *mut Json,
    reach: f64,
) -> DimHits {
    if level.is_null() {
        return DimHits::default();
    }
    unsafe {
        locate_dimensions(
            PlanRef::from_raw(p),
            CStr::from_ptr(level),
            FaceView::from_raw(faces),
            a,
            b,
            PlanRef::from_raw(opts),
            reach,
        )
    }
    .into_native()
}

/* Resizing a measured run translates the far wall as a unit. Resolve all contacts
against the old positions, so shared corners are moved exactly once. */

#[no_mangle]
pub unsafe extern "C" fn resize_dimension(
    p: *mut Json,
    d: *mut Json,
    target: f64,
    apply: bool,
) -> bool {
    let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let level: *mut i8 = text(d, c"levelId".as_ptr().cast_mut());
    if dim_count(d) != 2 || count(anchors) != 2 || count(walls) > 8192 {
        return false;
    }
    let mut ends = [V::default(); 2];
    let wall_rows = unsafe { PlanRef::from_raw(walls) };
    let anchors = unsafe { PlanRef::from_raw(anchors) };
    let floor = unsafe { PlanRef::from_raw(d) }.text(c"levelId");
    for (k, q) in ends.iter_mut().enumerate() {
        let a = anchors.at(k as i32);
        let w = wall_rows.find_id(a.text(c"w"));
        if w.is_null() || !w.is(c"levelId", floor) || !a.is(c"k", c"wend") {
            return false;
        }
        let e = run_end(
            wall_rows,
            w,
            a.is(c"end", c"b"),
            clamp(a.num(c"side"), -1., 1.) as i32,
        );
        *q = endpoint(e.wall, e.end);
    }
    let t: V = unit(sub(ends[1], ends[0]));
    let u: V = dim_axis(d);
    let cosine: f64 = fabs(dot(t, u));
    let span: f64 = dist(ends[0], ends[1]);
    let value: f64 = fabs(dot(vec(d), u));
    if cosine < 0.99f64 || span < 1.0f64 || value < 1.0f64 {
        return false;
    }
    let side: f64 = cross(t, sub(pt(d, c"a".as_ptr().cast_mut()), ends[0]));
    let mut covered: f64 = 0.0f64;
    {
        let mut pass: i32 = 0;
        while pass < count(walls) && covered < span - 0.5f64 {
            {
                let mut limit: f64 = covered;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(walls) {
                        {
                            let w: *mut Json = at(walls, i);
                            if !is(w, c"levelId".as_ptr().cast_mut(), level)
                                || fabs(dot(unit(vec(w)), t)) < 0.9999f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = sub(pt(w, c"a".as_ptr().cast_mut()), ends[0]);
                            let b: V = sub(pt(w, c"b".as_ptr().cast_mut()), ends[0]);
                            if fabs(cross(a, t)) > 0.5f64 || fabs(cross(b, t)) > 0.5f64 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if fmin(dot(a, t), dot(b, t)) <= covered + 0.5f64 {
                                limit = fmax(limit, fmax(dot(a, t), dot(b, t)));
                            }
                        }
                        i += 1;
                    }
                }
                if limit <= covered {
                    return false;
                }
                covered = limit;
            }
            pass += 1;
        }
    }
    if covered < span - 0.5f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || fabs(dot(unit(vec(w)), t)) > 0.9999f64
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < 2 {
                        {
                            let q: V = sub(
                                pt(
                                    w,
                                    if j != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                ends[0],
                            );
                            if fabs(cross(t, q)) > 0.5f64
                                || dot(t, q) <= 0.5f64
                                || dot(t, q) >= span - 0.5f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            if (fabs(side) < 0.01f64
                                || side
                                    * cross(
                                        t,
                                        sub(
                                            pt(
                                                w,
                                                if j != 0 {
                                                    c"a".as_ptr().cast_mut()
                                                } else {
                                                    c"b".as_ptr().cast_mut()
                                                },
                                            ),
                                            ends[0],
                                        ),
                                    )
                                    > 0.0f64)
                            {
                                return false;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !apply {
        return true;
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, target as f64) <= 0)
        || target <= 1.0f64
        || target > 1000000.0f64
        || span + (target - value) / cosine < 1.0f64)
    {
        return false;
    }
    let move_: V = mul(t, (target - value) / cosine);
    if length(move_) < 1e-07f64 {
        return true;
    }
    let moved: *mut i32 = (calloc(count(walls) as usize, size_of::<i32>()) as *mut i32);
    if moved.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || fabs(dot(unit(vec(w)), t)) > 0.9999f64
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if (dist(
                    ends[1],
                    closest(
                        ends[1],
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ),
                ) < 0.5f64)
                {
                    (*moved.offset(i as isize)) = 3;
                }
            }
            i += 1;
        }
    }
    {
        let mut pass: i32 = 0;
        'cycle7: while pass < count(walls) {
            {
                let mut more: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle8: while i < count(walls) {
                        {
                            let w: *mut Json = at(walls, i);
                            if (*moved.offset(i as isize)) != 0
                                || !is(w, c"levelId".as_ptr().cast_mut(), level)
                            {
                                {
                                    i += 1;
                                    continue 'cycle8;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle9: while j < count(walls) {
                                    {
                                        let z: *mut Json = at(walls, j);
                                        if ((*moved.offset(j as isize)) != 3
                                            || fabs(dot(unit(vec(w)), unit(vec(z)))) < 0.9999f64)
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle9;
                                            }
                                        }
                                        if dist(
                                            pt(w, c"a".as_ptr().cast_mut()),
                                            closest(
                                                pt(w, c"a".as_ptr().cast_mut()),
                                                pt(z, c"a".as_ptr().cast_mut()),
                                                pt(z, c"b".as_ptr().cast_mut()),
                                            ),
                                        ) < 0.5f64
                                            || dist(
                                                pt(w, c"b".as_ptr().cast_mut()),
                                                closest(
                                                    pt(w, c"b".as_ptr().cast_mut()),
                                                    pt(z, c"a".as_ptr().cast_mut()),
                                                    pt(z, c"b".as_ptr().cast_mut()),
                                                ),
                                            ) < 0.5f64
                                        {
                                            (*moved.offset(i as isize)) = 3;
                                            more = true;
                                            break 'cycle9;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
                if !more {
                    break 'cycle7;
                }
            }
            pass += 1;
        }
    }
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle10: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (*moved.offset(i as isize)) == 3 || !is(w, c"levelId".as_ptr().cast_mut(), level)
                {
                    {
                        i += 1;
                        continue 'cycle10;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let q: V = pt(
                                w,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let mut join: bool = (dist(q, ends[1]) < 0.5f64);
                            if !join {
                                {
                                    let mut k: i32 = 0;
                                    'cycle12: while k < count(walls) {
                                        {
                                            if (*moved.offset(k as isize)) != 3 {
                                                {
                                                    k += 1;
                                                    continue 'cycle12;
                                                }
                                            }
                                            let z: *mut Json = at(walls, k);
                                            if dist(
                                                q,
                                                closest(
                                                    q,
                                                    pt(z, c"a".as_ptr().cast_mut()),
                                                    pt(z, c"b".as_ptr().cast_mut()),
                                                ),
                                            ) < 0.5f64
                                            {
                                                join = true;
                                                break 'cycle12;
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                            }
                            if join {
                                *moved.offset(i as isize) |= 1 << j;
                            }
                        }
                        j += 1;
                    }
                }
                if (*moved.offset(i as isize)) == 0 || (*moved.offset(i as isize)) == 3 {
                    {
                        i += 1;
                        continue 'cycle10;
                    }
                }
                let after: V = add(
                    vec(w),
                    mul(
                        move_,
                        (if (*moved.offset(i as isize)) == 1 {
                            (-1i32)
                        } else {
                            1
                        }) as f64,
                    ),
                );
                if dot(after, unit(vec(w))) < 1.0f64 {
                    ok = false;
                }
                let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(ops) {
                        {
                            let o: *mut Json = at(ops, k);
                            if (is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                                && num(o, c"offset".as_ptr().cast_mut())
                                    + num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                                    > length(after) + 0.01f64
                            {
                                ok = false;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if ok {
        {
            let mut i: i32 = 0;
            while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if ((*moved.offset(i as isize)) & 1) != 0 {
                        setpt(
                            w,
                            c"a".as_ptr().cast_mut(),
                            add(pt(w, c"a".as_ptr().cast_mut()), move_),
                        );
                    }
                    if ((*moved.offset(i as isize)) & 2) != 0 {
                        setpt(
                            w,
                            c"b".as_ptr().cast_mut(),
                            add(pt(w, c"b".as_ptr().cast_mut()), move_),
                        );
                    }
                }
                i += 1;
            }
        }
    }
    free(moved as *mut c_void);
    return ok;
}

#[cfg(test)]
mod anchor_tests {
    use super::*;

    fn tee_plan() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"walls":[
            {"id":"w","levelId":"L","kind":"wall","thickness":6,"a":{"x":0},"b":{"x":120}},
            {"id":"t","levelId":"L","kind":"wall","thickness":4,"a":{"x":60},"b":{"x":60,"y":50}},
            {"id":"r","levelId":"L","kind":"wall","thickness":6,"a":{"x":200},"b":{"x":120}}
        ]}"#,
        )
        .unwrap()
    }

    #[test]
    fn run_uses_the_crossing_branch_only_on_its_own_side() {
        let plan = tee_plan();
        let p = plan.view();
        let w = p.field(c"walls").at(0);
        let branch = wall_run_positions(p, w, v(30., 1.)).unwrap();
        let free = wall_run_positions(p, w, v(30., -1.)).unwrap();
        assert_eq!([branch[0].x, branch[1].x], [0., 58.]);
        assert_eq!([free[0].x, free[1].x], [0., 200.]);
        let row = end_dimension(p, None, w, v(30., 1.)).unwrap();
        let last = row.view().field(c"anchors").at(1);
        assert!(last.is(c"w", c"t"));
        assert_eq!(resolve_anchor(p, c"L", last, None).unwrap().x, 58.);
        assert!(resolve_anchor(p, c"unrelated", last, None).is_none());
    }

    #[test]
    fn a_snapped_reference_is_independent_of_the_source_plan() {
        let snap = dimension_snap(tee_plan().view(), c"L", v(60., 49.), 3.);
        assert_eq!(snap.p.y, 50.);
        assert!(snap.reference().is(c"w", c"t"));
        let mut plan = tee_plan();
        plan.edit()
            .field(c"walls")
            .at(1)
            .set_point(c"b", v(60., 62.));
        assert_eq!(
            resolve_anchor(plan.view(), c"L", snap.reference(), None)
                .unwrap()
                .y,
            62.
        );
        plan.edit().field(c"walls").remove(1);
        assert!(resolve_anchor(plan.view(), c"L", snap.reference(), None).is_none());
        assert_eq!(snap.p.y, 50.);
    }

    #[test]
    fn dimension_builder_copies_only_valid_ranges_and_owns_the_result() {
        let mut points = [
            DimensionHit::new(v(1., 2.), None, false),
            DimensionHit::new(v(20., 0.), None, true),
        ];
        let build = |hits: &[DimensionHit]| {
            dimension_from_points(c"L", hits, v(1., 0.), v(0., 5.), c"running", true, false)
        };
        assert!(build(&points[..1]).is_none());
        points[1].anchor = Some(wall_end_anchor(
            tee_plan().view().field(c"walls").at(1),
            true,
            0,
        ));
        let draft = build(&points).unwrap();
        std::mem::drop(points);
        assert!(draft.view().field(c"anchors").at(1).is(c"w", c"t"));
        assert!(draft.view().field(c"exts").at(1).flag(c"center"));
        assert_eq!(draft.view().num(c"offset"), 3.);
        assert!(draft.view().flag(c"running"));
    }

    #[test]
    fn ranking_keeps_ties_and_partitions_discarded_hits() {
        let input = || {
            [(2., 2.), (0., 4.), (0., 3.), (0.1, 2.), (0.3, 8.), (2., 1.)]
                .map(|(x, y)| DimensionHit::new(v(x, y), None, false))
        };
        let mut hits = input();
        let kept = rank_dimensions(&mut hits, v(0., 0.), v(1., 0.), true, |_, _| true);
        assert_eq!(
            hits[..kept].iter().map(|h| h.order).collect::<Vec<_>>(),
            [3, 5]
        );
        let mut order = hits.map(|h| h.order);
        order.sort();
        assert_eq!(order, [0, 1, 2, 3, 4, 5]);
        let mut hits = input();
        let kept = rank_dimensions(&mut hits, v(0., 0.), v(1., 0.), false, |_, _| true);
        assert_eq!(
            hits[..kept].iter().map(|h| h.order).collect::<Vec<_>>(),
            [1, 4, 0]
        );
    }

    #[test]
    fn native_hits_preserve_the_winning_anchor_and_own_their_buffer() {
        let mut list = DimHits::default();
        let plan = tee_plan();
        let w = plan.view().field(c"walls").at(1);
        let far = wall_end_anchor(w, true, 1).into_raw();
        let near = wall_end_anchor(w, false, -1).into_raw();
        // SAFETY: each detached anchor is transferred once. Only the
        // winning pointer is compared after sorting, never dereferenced.
        unsafe {
            dim_hit(&mut list, v(15., 50.), far, false);
            dim_hit(&mut list, v(15., 20.), near, true);
            dim_hit(&mut list, v(2., 1.), null_mut(), false);
            let allocation = list.hits;
            dim_sort(&mut list, v(0., 0.), v(1., 0.));
            assert_eq!(list.hits, allocation);
            assert_eq!(list.n, 2);
            let entries = list.entries().unwrap();
            assert_eq!(entries[1].anchor, near);
            assert!(entries[1].center);
            free_dim_hits(&mut list);
            free_dim_hits(&mut list);
        }
        assert!(list.hits.is_null());
        assert_eq!((list.n, list.cap), (0, 0));
    }

    #[test]
    fn hits_bound_storage_and_reject_invalid_native_lengths() {
        let mut hits = DimensionHits::default();
        for i in 0..=DIM_MAX_POINTS {
            hits.add(v(f64::from(i), 0.), None, false);
        }
        assert!(hits.limited);
        assert_eq!(hits.items.len(), DIM_MAX_POINTS as usize);
        let mut list = hits.into_native();
        let mut bad = DimHits {
            n: 5,
            cap: 1,
            ..Default::default()
        };
        // SAFETY: invalid lengths are rejected before touching any
        // element. The valid list owns its full initialized prefix.
        unsafe {
            assert!(bad.entries().is_none());
            dim_hit(&mut bad, V::default(), null_mut(), false);
            assert!(bad.limited);
            assert!(dim_from_hits(
                null_mut(),
                null_mut(),
                2,
                V::default(),
                V::default(),
                null_mut(),
                false,
                false
            )
            .is_null());
            assert_eq!(list.entries().unwrap().len(), DIM_MAX_POINTS as usize);
            free_dim_hits(&mut list);
        }
    }

    fn with_plan(edit: impl FnOnce(&mut PlanEdit<'_>)) {
        let source = br#"{
            "dimensions":[{"anchors":[
                {"k":"wend","w":"left","end":"b","side":1},
                {"k":"wpt","w":"left","s":40,"side":-1},
                {"k":"wpt","w":"left","s":70},
                {"k":"open","o":"door","at":"s0","side":1},
                {"k":"open","o":"door","at":"c","side":1},
                {"k":"open","o":"other","at":"s1","side":1}
            ]}],
            "openings":[{"id":"door","wallId":"left"},{"id":"other","wallId":"next"}],
            "annotations":[
                {"kind":"label","tip":{"x":51},"target":{"type":"wall","id":"left"}},
                {"kind":"label","tip":{"x":50},"target":{"type":"wall","id":"left"}},
                {"kind":"label","tip":{"x":55},"target":{"type":"room","id":"left"}}
            ]
        }"#;
        // SAFETY: the parsed tree has one owner and no views escape the closure.
        unsafe {
            let plan = parse(source.as_ptr().cast_mut().cast(), source.len());
            assert!(!plan.is_null());
            edit(&mut PlanEdit::from_raw(plan));
            drop(plan);
        }
    }

    fn left() -> WallReference {
        WallReference {
            id: c"left".to_owned(),
            start: v(10., 0.),
            direction: v(100., 0.),
        }
    }

    #[test]
    fn split_keeps_points_and_labels_on_the_cut() {
        with_plan(|plan| {
            split_references(plan, left(), c"right", 40.);
            let a = plan.view().field(c"dimensions").at(0).field(c"anchors");
            assert!(a.at(0).is(c"w", c"right"));
            assert!(a.at(1).is(c"w", c"left"));
            assert_eq!(a.at(1).num(c"s"), 40.);
            assert!(a.at(2).is(c"w", c"right"));
            assert_eq!(a.at(2).num(c"s"), 30.);
            let notes = plan.view().field(c"annotations");
            assert!(notes.at(0).field(c"target").is(c"id", c"right"));
            assert!(notes.at(1).field(c"target").is(c"id", c"left"));
            assert!(notes.at(2).field(c"target").is(c"id", c"left"));
        });
    }

    #[test]
    fn reversal_swaps_ends_and_preserves_the_door_center() {
        with_plan(|plan| {
            transfer_references(plan, left(), Some(c"merged"), v(110., 0.), v(-1., 0.));
            let a = plan.view().field(c"dimensions").at(0).field(c"anchors");
            assert!(a.at(0).is(c"end", c"a"));
            assert!(a.at(0).is(c"w", c"merged"));
            assert_eq!(a.at(1).num(c"s"), 60.);
            assert_eq!(a.at(1).num(c"side"), 1.);
            assert!(a.at(3).is(c"at", c"s1"));
            assert!(a.at(4).is(c"at", c"c"));
            assert_eq!(a.at(4).num(c"side"), -1.);
            assert_eq!(a.at(5).num(c"side"), 1.);
            let notes = plan.view().field(c"annotations");
            assert!(notes.at(1).field(c"target").is(c"id", c"merged"));
            assert!(notes.at(2).field(c"target").is(c"id", c"left"));
        });
    }
}
