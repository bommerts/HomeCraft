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

#[no_mangle]
pub unsafe extern "C" fn dim_hit(list: *mut DimHits, q: V, owned: *mut Json, center: bool) {
    if (*list).n >= DIM_MAX_POINTS {
        drop(owned);
        (*list).limited = true;
        return;
    }
    if (*list).n == (*list).cap {
        (*list).cap = if (*list).cap != 0 {
            (2 * (*list).cap)
        } else {
            16
        };
        (*list).hits = (resize(
            (*list).hits as *mut c_void,
            (((*list).cap as usize) * size_of::<DimHit>()),
        ) as *mut DimHit);
    }
    // SAFETY: growth above made room for one more initialized hit.
    (*list).hits.add((*list).n as usize).write(DimHit {
        p: q,
        anchor: owned,
        center,
        ..Default::default()
    });
    (*list).n += 1;
}

impl DimHits {
    /// # Safety
    /// The list must own its initialized prefix, with no other access while borrowed.
    unsafe fn entries(&mut self) -> &mut [DimHit] {
        if self.n <= 0 {
            return &mut [];
        }
        std::slice::from_raw_parts_mut(self.hits, self.n as usize)
    }
}

#[no_mangle]
pub unsafe extern "C" fn free_dim_hits(list: *mut DimHits) {
    let list = &mut *list;
    for hit in list.entries() {
        drop(hit.anchor);
    }
    free(list.hits.cast());
    *list = DimHits::default();
}

/// Sort by position, keeping ties in input order. Move every discarded hit
/// into the tail so its anchor is released exactly once by the caller.
fn rank_dimensions(
    hits: &mut [DimHit],
    start: V,
    axis: V,
    nearest: bool,
    same_kind: impl Fn(&DimHit, &DimHit) -> bool,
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
            if (old.anchor.is_null() && !x.anchor.is_null())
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

unsafe fn sort_hits(list: *mut DimHits, start: V, axis: V, nearest: bool) {
    let list = &mut *list;
    let hits = list.entries();
    let kept = rank_dimensions(hits, start, axis, nearest, |x, old| {
        // SAFETY: all anchors are still owned by the list during ranking.
        PlanRef::from_raw(x.anchor).is(c"k", PlanRef::from_raw(old.anchor).text(c"k"))
    });
    for hit in &mut hits[kept..] {
        drop(std::mem::take(&mut hit.anchor));
    }
    list.n = kept as i32;
}

#[no_mangle]
pub unsafe extern "C" fn dim_sort(list: *mut DimHits, start: V, axis: V) {
    sort_hits(list, start, axis, true);
}

#[no_mangle]
pub unsafe extern "C" fn dim_sort_auto(list: *mut DimHits, start: V, axis: V) {
    sort_hits(list, start, axis, false);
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

pub(crate) fn dimension_from_points(
    level: &CStr,
    hits: &[DimensionHit],
    mut axis: V,
    line: V,
    tool: &CStr,
    centers: bool,
    widths: bool,
) -> Option<json::Owned> {
    let [first, middle @ .., last] = hits else {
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

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct MeasureLine {
    pub a: V,
    pub u: V,
    pub len: f64,
    pub reach: f64,
    pub hits: DimHits,
}
unsafe fn within(line: *mut MeasureLine, q: V) -> bool {
    let t: f64 = dot(sub(q, (*line).a), (*line).u);
    return t >= (-0.5f64) && t <= (*line).len + 0.5f64;
}

unsafe fn across(line: *mut MeasureLine, q: V) -> f64 {
    return cross((*line).u, sub(q, (*line).a));
}

unsafe fn reaches(line: *mut MeasureLine, a: V, b: V) -> bool {
    let ta: f64 = across(line, a);
    let tb: f64 = across(line, b);
    return fmin(ta, tb) <= (*line).reach && fmax(ta, tb) >= (-(*line).reach);
}

unsafe fn locate_wall(
    line: *mut MeasureLine,
    w: *mut Json,
    opts: *mut Json,
    a: V,
    b: V,
    exterior: i32,
) {
    if !reaches(line, a, b) {
        return;
    }
    let wu: V = unit(vec(w));
    let normal: V = perp(wu);
    let da: f64 = dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), wu);
    let db: f64 = dot(sub(b, pt(w, c"a".as_ptr().cast_mut())), wu);
    let from: f64 = fmin(da, db);
    let to: f64 = fmax(da, db);
    {
        let mut side: i32 = -1i32;
        'cycle1: while side <= 1 {
            {
                if side == 0 {
                    if exterior != 0 || !flag(opts, c"intCenters".as_ptr().cast_mut()) {
                        {
                            side += 1;
                            continue 'cycle1;
                        }
                    }
                } else {
                    let face: V = mul(normal, side as f64);
                    let primary: bool =
                        face.x < (-0.5f64) || (fabs(face.x) <= 0.5f64 && face.y > 0.0f64);
                    let key: *mut i8 = if exterior != 0 {
                        (if side == exterior {
                            c"extPrimary".as_ptr().cast_mut()
                        } else {
                            c"extSecondary".as_ptr().cast_mut()
                        })
                    } else {
                        (if (primary as i32) != 0 {
                            c"intPrimary".as_ptr().cast_mut()
                        } else {
                            c"intSecondary".as_ptr().cast_mut()
                        })
                    };
                    if !option(opts, key, true) {
                        {
                            side += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let base: V = face_point(PlanRef::from_raw(w), 0.0f64, side);
                let t: f64 = clamp((-across(line, base)) / cross((*line).u, wu), from, to);
                let q: V = add(base, mul(wu, t));
                if within(line, q) {
                    dim_hit(
                        &raw mut (*line).hits,
                        q,
                        dim_wall_face(w, q, side),
                        side == 0,
                    );
                }
            }
            side += 1;
        }
    }
}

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
    let mut m: MeasureLine = MeasureLine {
        a: a,
        u: unit(sub(b, a)),
        len: dist(a, b),
        reach: reach,
        ..Default::default()
    };
    if m.len < 0.5f64 {
        return m.hits;
    }
    let tol: f64 = 0.035f64;
    let parallel: f64 = 1.0f64 - 0.035f64 * 0.035f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let objs: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let shapes: *mut Json = get(p, c"cadShapes".as_ptr().cast_mut());
    if !is(
        opts,
        c"walls".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    ) {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let wu: V = unit(vec(w));
                    let cos0: f64 = fabs(dot(wu, m.u));
                    if cos0 < tol {
                        let mut found: bool = false;
                        if !faces.is_null() {
                            {
                                let mut j: i32 = 0;
                                'cycle2: while j < (*faces).edges {
                                    {
                                        let st: Stretch = *(*faces).edge.offset(j as isize);
                                        if st.wall != w {
                                            {
                                                j += 1;
                                                continue 'cycle2;
                                            }
                                        }
                                        found = true;
                                        locate_wall(
                                            &raw mut m,
                                            w,
                                            opts,
                                            st.a,
                                            st.b,
                                            dim_exterior(st),
                                        );
                                    }
                                    j += 1;
                                }
                            }
                        }
                        if !found {
                            locate_wall(
                                &raw mut m,
                                w,
                                opts,
                                pt(w, c"a".as_ptr().cast_mut()),
                                pt(w, c"b".as_ptr().cast_mut()),
                                0,
                            );
                        }
                    } else if cos0 > parallel
                        && fabs(across(&raw mut m, pt(w, c"a".as_ptr().cast_mut())))
                            - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
                            <= reach
                    {
                        let side: i32 =
                            if cross(wu, sub(a, pt(w, c"a".as_ptr().cast_mut()))) >= 0.0f64 {
                                1
                            } else {
                                (-1i32)
                            };
                        {
                            let mut j: i32 = 0;
                            'cycle3: while j < 2 {
                                {
                                    if wall_joint_at(
                                        PlanRef::from_raw(walls),
                                        PlanRef::from_raw(w),
                                        pt(
                                            w,
                                            if j != 0 {
                                                c"b".as_ptr().cast_mut()
                                            } else {
                                                c"a".as_ptr().cast_mut()
                                            },
                                        ),
                                    ) {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let q = end_point(
                                        PlanRef::from_raw(walls),
                                        PlanRef::from_raw(w),
                                        j != 0,
                                        side,
                                    );
                                    if within(&raw mut m, q) {
                                        dim_hit(
                                            &raw mut m.hits,
                                            q,
                                            dim_wall_end(w, j, side),
                                            false,
                                        );
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if flag(opts, c"openings".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle4: while i < count(ops) {
                {
                    let o: *mut Json = at(ops, i);
                    let w: *mut Json = host(p, o);
                    if w.is_null()
                        || !is(w, c"levelId".as_ptr().cast_mut(), level)
                        || fabs(dot(unit(vec(w)), m.u)) < parallel
                    {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let h: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                    let sc: f64 = cross(unit(vec(w)), sub(a, pt(w, c"a".as_ptr().cast_mut())));
                    if fabs(across(&raw mut m, pt(w, c"a".as_ptr().cast_mut()))) - h > reach {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let side: i32 = if fabs(sc) <= h {
                        0
                    } else {
                        (if sc < 0.0f64 { (-1i32) } else { 1 })
                    };
                    {
                        let mut j: i32 = -2i32;
                        'cycle5: while j <= 2 {
                            {
                                let extra: f64 = (if abs(j) == 2 { 1 } else { 0 }) as f64;
                                let mark: i32 = (((j > 0) as i32) - ((j < 0) as i32));
                                if !flag(
                                    opts,
                                    if extra != 0.0 {
                                        c"openRough".as_ptr().cast_mut()
                                    } else {
                                        (if j != 0 {
                                            c"openSides".as_ptr().cast_mut()
                                        } else {
                                            c"openCenters".as_ptr().cast_mut()
                                        })
                                    },
                                ) {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let q: V = face_point(
                                    PlanRef::from_raw(w),
                                    num(o, c"offset".as_ptr().cast_mut())
                                        + (mark as f64)
                                            * (num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                                                + extra),
                                    side,
                                );
                                if within(&raw mut m, q) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        q,
                                        dim_open(o, side, mark, extra),
                                        j == 0,
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if flag(opts, c"objects".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle6: while i < count(objs) {
                {
                    let o: *mut Json = at(objs, i);
                    if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    let x: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
                    let y: V = perp(x);
                    let c: V = xy(o);
                    let along_x: bool = fabs(dot(x, m.u)) > parallel;
                    let along_y: bool = fabs(dot(y, m.u)) > parallel;
                    let off: f64 = across(&raw mut m, c);
                    let hx: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                    let hy: f64 = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64;
                    if fabs(off) - fabs(cross(m.u, x)) * hx - fabs(cross(m.u, y)) * hy > reach {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    if (flag(opts, c"objCenters".as_ptr().cast_mut()) as i32) != 0
                        && (within(&raw mut m, c) as i32) != 0
                    {
                        dim_hit(&raw mut m.hits, c, dim_object(o, 0.0f64, 0.0f64), true);
                    }
                    if !flag(opts, c"objSides".as_ptr().cast_mut()) || (!along_x && !along_y) {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    let side: i32 = (if off > 0.0f64 { (-1i32) } else { 1 })
                        * (if cross(m.u, if (along_x as i32) != 0 { y } else { x }) >= 0.0f64 {
                            1
                        } else {
                            (-1i32)
                        });
                    {
                        let mut j: i32 = -1i32;
                        while j <= 1 {
                            {
                                let lx: i32 = (if (along_x as i32) != 0 { j } else { side })
                                    * (if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                                        (-1i32)
                                    } else {
                                        1
                                    });
                                let ly: i32 = if (along_x as i32) != 0 { side } else { j };
                                let q: V = object_point(PlanRef::from_raw(o), lx as f64, ly as f64);
                                if within(&raw mut m, q) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        q,
                                        dim_object(o, lx as f64, ly as f64),
                                        false,
                                    );
                                }
                            }
                            j += 2;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if flag(opts, c"cad".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle8: while i < count(shapes) {
                {
                    let o: *mut Json = at(shapes, i);
                    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                    if !is(o, c"levelId".as_ptr().cast_mut(), level)
                        || (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"circle".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        {
                            i += 1;
                            continue 'cycle8;
                        }
                    }
                    {
                        let mut k: i32 = 0;
                        'cycle9: while k < count(pts) {
                            {
                                let q: V = xy(at(pts, k));
                                if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                                    && k == 1
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                if ((flag(opts, c"cadEnds".as_ptr().cast_mut()) as i32) != 0
                                    && fabs(across(&raw mut m, q)) <= reach
                                    && (within(&raw mut m, q) as i32) != 0)
                                {
                                    dim_hit(&raw mut m.hits, q, dim_cad(o, k), false);
                                }
                                if !flag(opts, c"cadLines".as_ptr().cast_mut())
                                    || (is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"arc".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    || (k == count(pts) - 1
                                        && !flag(o, c"closed".as_ptr().cast_mut()))
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                let j: i32 = (k + 1) % count(pts);
                                let r: V = xy(at(pts, j));
                                if dist(q, r) < 0.25f64
                                    || fabs(dot(m.u, unit(sub(r, q)))) > tol
                                    || !reaches(&raw mut m, q, r)
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                let first: bool =
                                    fabs(across(&raw mut m, q)) <= fabs(across(&raw mut m, r));
                                if within(&raw mut m, if (first as i32) != 0 { q } else { r }) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        if (first as i32) != 0 { q } else { r },
                                        dim_cad(o, if (first as i32) != 0 { k } else { j }),
                                        false,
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
    dim_sort(&raw mut m.hits, a, m.u);
    return m.hits;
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
        let input =
            [(2., 2.), (0., 4.), (0., 3.), (0.1, 2.), (0.3, 8.), (2., 1.)].map(|(x, y)| DimHit {
                p: v(x, y),
                ..Default::default()
            });
        let mut hits = input;
        let kept = rank_dimensions(&mut hits, v(0., 0.), v(1., 0.), true, |_, _| true);
        assert_eq!(
            hits[..kept].iter().map(|h| h.order).collect::<Vec<_>>(),
            [3, 5]
        );
        let mut order = hits.map(|h| h.order);
        order.sort();
        assert_eq!(order, [0, 1, 2, 3, 4, 5]);
        let mut hits = input;
        let kept = rank_dimensions(&mut hits, v(0., 0.), v(1., 0.), false, |_, _| true);
        assert_eq!(
            hits[..kept].iter().map(|h| h.order).collect::<Vec<_>>(),
            [1, 4, 0]
        );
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
