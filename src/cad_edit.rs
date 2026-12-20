use crate::*;
fn vertex(o: PlanRef<'_>, i: i32) -> V {
    return o.field(c"pts").at(i).xy();
}

fn open_line(o: PlanRef<'_>) -> bool {
    return ((o.is(c"kind", c"line") as i32) != 0 || (o.is(c"kind", c"polyline") as i32) != 0)
        && !o.flag(c"closed")
        && o.field(c"pts").count() >= 2;
}

pub(crate) fn selected_cad(drawing: PlanRef<'_>, level: i32, row: PlanRef<'_>) -> bool {
    !row.is_null()
        && row.is(c"levelId", drawing.field(c"levels").at(level).id())
        && drawing.field(c"cadShapes").find_id(row.id()).same_node(row)
}

/// # Safety
/// The editor owns the active drawing. The argument is an identity only.
#[no_mangle]
pub unsafe extern "C" fn cad_selected(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(c"cadShapes").resolve_child(o);
    selected_cad(drawing, app().level.get(), row)
}

fn intersect(a: V, u: V, b: V, w: V) -> Option<(f64, f64)> {
    let det = cross(u, w);
    if det.abs() < 1e-10 {
        return None;
    }
    let diff = sub(b, a);
    let t = cross(diff, w) / det;
    let s = cross(diff, u) / det;
    (t.is_finite() && s.is_finite()).then_some((t, s))
}

fn closest_edge(pts: PlanRef<'_>, closed: bool, p: V) -> Option<(i32, V)> {
    let mut best = 1e30;
    let n = pts.count();
    let mut edge = None;
    let count = if closed { n } else { n - 1 };
    for i in 0..count {
        let a = pts.at(i).xy();
        let b = pts.at((i + 1) % n).xy();
        let hit = closest(p, a, b);
        let distance = dist(p, hit);
        if distance < best && dist(a, b) > 0.05 {
            best = distance;
            edge = Some((i, hit));
        }
    }
    edge
}

unsafe fn clear_shape(o: *mut Json) {
    let mut keys: [*mut i8; 12] = [
        c"r".as_ptr().cast_mut(),
        c"rx".as_ptr().cast_mut(),
        c"ry".as_ptr().cast_mut(),
        c"rot".as_ptr().cast_mut(),
        c"rect".as_ptr().cast_mut(),
        c"box".as_ptr().cast_mut(),
        c"oval".as_ptr().cast_mut(),
        c"closed".as_ptr().cast_mut(),
        c"fill".as_ptr().cast_mut(),
        c"infinite".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 12]>() / size_of::<*mut i8>()) as i32)) {
            unset(o, keys[i as usize]);
            i += 1;
        }
    }
}

unsafe fn piece(
    src: *mut Json,
    kind: *mut i8,
    pts: *mut Json,
    first: bool,
    last: bool,
) -> *mut Json {
    let o: *mut Json = create(
        plan(),
        c"cadShapes".as_ptr().cast_mut(),
        text(src, c"levelId".as_ptr().cast_mut()),
    );
    let mut keys: [*mut i8; 8] = [
        c"color".as_ptr().cast_mut(),
        c"weight".as_ptr().cast_mut(),
        c"dash".as_ptr().cast_mut(),
        c"layer".as_ptr().cast_mut(),
        c"construction".as_ptr().cast_mut(),
        c"label".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            {
                if (!first && strcmp(keys[i as usize], c"arrowStart".as_ptr().cast_mut()) == 0)
                    || (!last && strcmp(keys[i as usize], c"arrowEnd".as_ptr().cast_mut()) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !get(src, keys[i as usize]).is_null() {
                    put(o, keys[i as usize], copy(get(src, keys[i as usize])));
                }
            }
            i += 1;
        }
    }
    let layer: *mut i8 = object_layer(plan(), src, text(src, c"layer".as_ptr().cast_mut()));
    if (*layer) != 0 {
        setstr(o, c"layer".as_ptr().cast_mut(), layer);
    }
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if !kind.is_null() {
            kind
        } else {
            (if count(pts) == 2 {
                c"line".as_ptr().cast_mut()
            } else {
                c"polyline".as_ptr().cast_mut()
            })
        },
    );
    put(o, c"pts".as_ptr().cast_mut(), pts);
    return o;
}

unsafe fn segment_pts(a: V, b: V) -> *mut Json {
    let r: *mut Json = node(ARRAY);
    push(r, point(a));
    push(r, point(b));
    return r;
}

unsafe fn arc_pts(first: V, middle: V, last: V) -> *mut Json {
    let r: *mut Json = segment_pts(first, middle);
    push(r, point(last));
    return r;
}

fn arc_position(start: V, center: V, sweep: f64, q: V) -> f64 {
    let u: V = sub(start, center);
    let v0: V = sub(q, center);
    let mut a: f64 = atan2(cross(u, v0), dot(u, v0));
    if a * sweep < 0.0f64 && fabs(a) > 1e-09f64 {
        a += if sweep > 0.0f64 {
            (2.0f64 * 3.141592653589793f64)
        } else {
            ((-2i32 as f64) * 3.141592653589793f64)
        };
    }
    return a / sweep;
}

unsafe fn replace_segments(o: *mut Json, i: i32, keep_a: bool, a: V, keep_b: bool, b: V) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let mut one: *mut Json = null_mut::<Json>();
    let mut two: *mut Json = null_mut::<Json>();
    if keep_a {
        let q: *mut Json = node(ARRAY);
        {
            let mut j: i32 = 0;
            while j <= i {
                push(q, copy(at(pts, j)));
                j += 1;
            }
        }
        if dist(xy(at(pts, i)), a) > 0.001f64 {
            push(q, point(a));
        }
        if count(q) >= 2 {
            one = piece(o, null_mut::<i8>(), q, true, false);
        } else {
            drop(q);
        }
    }
    if keep_b {
        let q: *mut Json = node(ARRAY);
        if dist(xy(at(pts, i + 1)), b) > 0.001f64 {
            push(q, point(b));
        }
        {
            let mut j: i32 = i + 1;
            while j < count(pts) {
                push(q, copy(at(pts, j)));
                j += 1;
            }
        }
        if count(q) >= 2 {
            two = piece(o, null_mut::<i8>(), q, false, true);
        } else {
            drop(q);
        }
    }
    if one.is_null() && two.is_null() {
        return false;
    }
    select_one(if !one.is_null() { one } else { two });
    if !one.is_null() && !two.is_null() {
        toggle_selection(two);
    }
    erase(plan(), o);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_split(o: *mut Json, q: V) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n == 0 {
        return false;
    }
    let a: V = vertex(PlanRef::from_raw(o), 0);
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        let r: f64 = num(o, c"r".as_ptr().cast_mut());
        if r <= 0.05f64 || dist(q, a) < 1e-08f64 {
            return false;
        }
        let u: V = mul(unit(sub(q, a)), r);
        clear_shape(o);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
        put(
            o,
            c"pts".as_ptr().cast_mut(),
            arc_pts(
                add(a, rotate(u, 0.001f64)),
                sub(a, u),
                add(a, rotate(u, -0.001f64)),
            ),
        );
        select_one(o);
        return true;
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0 && n == 3 {
        let mut c: V = V::default();
        let b: V = vertex(PlanRef::from_raw(o), 2);
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            a,
            vertex(PlanRef::from_raw(o), 1),
            b,
            &raw mut c,
            &raw mut sweep,
        ) || dist(q, c) < 1e-06f64
        {
            return false;
        }
        let t: f64 = arc_position(a, c, sweep, q);
        let radial: V = sub(a, c);
        let x: V = add(c, rotate(radial, t * sweep));
        if t <= 0.0f64 || t >= 1.0f64 || dist(x, a) < 0.05f64 || dist(x, b) < 0.05f64 {
            return false;
        }
        let one: *mut Json = piece(
            o,
            c"arc".as_ptr().cast_mut(),
            arc_pts(a, add(c, rotate(radial, t * sweep * 0.5f64)), x),
            true,
            false,
        );
        let two: *mut Json = piece(
            o,
            c"arc".as_ptr().cast_mut(),
            arc_pts(x, add(c, rotate(radial, (1.0f64 + t) * sweep * 0.5f64)), b),
            false,
            true,
        );
        select_one(one);
        toggle_selection(two);
        erase(plan(), o);
        return true;
    }
    if !is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
    let Some((k, split0)) = closest_edge(PlanRef::from_raw(pts), closed, q) else {
        return false;
    };
    if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
        let fraction: f64 = dist(a, split0) / dist(a, vertex(PlanRef::from_raw(o), 1));
        if fraction < 0.01f64 || fraction > 0.99f64 {
            return false;
        }
    }
    if closed {
        let ring: *mut Json = node(ARRAY);
        push(ring, point(split0));
        {
            let mut j: i32 = 1;
            while j <= n {
                {
                    let v0: V = xy(at(pts, (k + j) % n));
                    if dist(v0, split0) > 0.001f64 {
                        push(ring, point(v0));
                    }
                }
                j += 1;
            }
        }
        push(ring, point(split0));
        clear_shape(o);
        put(o, c"pts".as_ptr().cast_mut(), ring);
        select_one(o);
        return true;
    }
    if (k == 0 && dist(split0, a) < 0.05f64)
        || (k == n - 2 && dist(split0, vertex(PlanRef::from_raw(o), n - 1)) < 0.05f64)
    {
        return false;
    }
    return replace_segments(o, k, true, split0, true, split0);
}

unsafe fn keep_end(line: *mut Json, x: V, click: V) -> V {
    let a: V = vertex(PlanRef::from_raw(line), 0);
    let b: V = vertex(PlanRef::from_raw(line), 1);
    let d: V = unit(sub(b, a));
    let p: f64 = dot(sub(a, x), d);
    let q: f64 = dot(sub(b, x), d);
    let side: f64 = dot(sub(click, x), d);
    if fabs(side) < 1e-06f64 || p * q >= 0.0f64 {
        return if fabs(p) >= fabs(q) { a } else { b };
    }
    return if p * side > 0.0f64 { a } else { b };
}

unsafe fn same_pen(a: *mut Json, b: *mut Json) -> bool {
    return strcmp(
        text(a, c"color".as_ptr().cast_mut()),
        text(b, c"color".as_ptr().cast_mut()),
    ) == 0
        && strcmp(
            text(a, c"dash".as_ptr().cast_mut()),
            text(b, c"dash".as_ptr().cast_mut()),
        ) == 0
        && strcmp(
            object_layer(plan(), a, text(a, c"layer".as_ptr().cast_mut())),
            object_layer(plan(), b, text(b, c"layer".as_ptr().cast_mut())),
        ) == 0
        && number(a, c"weight".as_ptr().cast_mut(), 1.0f64)
            == number(b, c"weight".as_ptr().cast_mut(), 1.0f64)
        && (flag(a, c"construction".as_ptr().cast_mut()) as i32)
            == (flag(b, c"construction".as_ptr().cast_mut()) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit(
    a: *mut Json,
    pick_a: V,
    b: *mut Json,
    pick_b: V,
    op: i32,
    amount: f64,
) -> bool {
    if a.is_null()
        || b.is_null()
        || a == b
        || !open_line(PlanRef::from_raw(a))
        || !open_line(PlanRef::from_raw(b))
        || count(get(a, c"pts".as_ptr().cast_mut())) != 2
        || count(get(b, c"pts".as_ptr().cast_mut())) != 2
        || amount < 0.0f64
    {
        return false;
    }
    let p: V = vertex(PlanRef::from_raw(a), 0);
    let q: V = vertex(PlanRef::from_raw(b), 0);
    let u: V = sub(vertex(PlanRef::from_raw(a), 1), p);
    let v0: V = sub(vertex(PlanRef::from_raw(b), 1), q);
    let Some((t, _)) = intersect(p, u, q, v0) else {
        return false;
    };
    let x: V = add(p, mul(u, t));
    let k1: V = keep_end(a, x, pick_a);
    let k2: V = keep_end(b, x, pick_b);
    if dist(k1, x) <= 0.05f64 || dist(k2, x) <= 0.05f64 {
        return false;
    }
    let d1: V = unit(sub(k1, x));
    let d2: V = unit(sub(k2, x));
    let theta: f64 = acos(clamp(dot(d1, d2), -1i32 as f64, 1.0f64));
    if theta < 1e-06f64 || theta > 3.141592653589793f64 - 1e-06f64 {
        return false;
    }
    let cut: f64 = if op == CAD_JOIN {
        0.0f64
    } else {
        (if op == CAD_FILLET {
            (amount / tan(theta * 0.5f64))
        } else {
            amount
        })
    };
    if cut > dist(k1, x) - 0.05f64 || cut > dist(k2, x) - 0.05f64 {
        return false;
    }
    let l: V = add(x, mul(d1, cut));
    let r: V = add(x, mul(d2, cut));
    let curved: bool = op == CAD_FILLET && cut > 1e-06f64;
    if (same_pen(a, b) as i32) != 0 && !curved {
        let points: *mut Json = segment_pts(k1, l);
        if cut > 1e-06f64 {
            push(points, point(r));
        }
        push(points, point(k2));
        select_one(piece(
            a,
            c"polyline".as_ptr().cast_mut(),
            points,
            false,
            false,
        ));
    } else {
        select_one(piece(
            a,
            c"line".as_ptr().cast_mut(),
            segment_pts(k1, l),
            false,
            false,
        ));
        if curved {
            let mid: V = add(
                x,
                mul(unit(add(d1, d2)), amount / sin(theta * 0.5f64) - amount),
            );
            toggle_selection(piece(
                a,
                c"arc".as_ptr().cast_mut(),
                arc_pts(l, mid, r),
                false,
                false,
            ));
        } else if cut > 1e-06f64 {
            toggle_selection(piece(
                a,
                c"line".as_ptr().cast_mut(),
                segment_pts(l, r),
                false,
                false,
            ));
        }
        toggle_selection(piece(
            b,
            c"line".as_ptr().cast_mut(),
            segment_pts(k2, r),
            false,
            false,
        ));
    }
    erase(plan(), a);
    erase(plan(), b);
    return true;
}

/// Analytic intersections keep the trimmed ends exactly on a curved boundary.
/// Emit hits in drawing order. The caller can bound the work and storage.
pub(crate) fn line_hits(
    boundary: PlanRef<'_>,
    a: V,
    b: V,
    ray: bool,
    limit: usize,
    mut emit: impl FnMut(V),
) {
    let u = sub(b, a);
    if length(u) < 1e-9 || limit == 0 {
        return;
    }
    let mut remaining = limit;
    let arc = boundary.is(c"kind", c"arc");
    let ellipse = boundary.is(c"kind", c"ellipse") && !boundary.flag(c"oval");
    let start = vertex(boundary, 0);
    let curve = if arc {
        arc_through(start, vertex(boundary, 1), vertex(boundary, 2))
    } else if ellipse || boundary.is(c"kind", c"circle") {
        Some((start, 0.0))
    } else {
        None
    };
    let on_line = |t: f64| t >= -1e-8 && (ray || t <= 1.0 + 1e-8);
    if let Some((center, sweep)) = curve {
        let rx = if arc {
            dist(start, center)
        } else {
            boundary.number(c"rx", boundary.num(c"r"))
        };
        let ry = boundary.number(c"ry", rx);
        if rx <= 1e-12 || ry <= 1e-12 {
            return;
        }
        let local = |p: V| {
            let q = rotate(p, -boundary.num(c"rot"));
            v(q.x / rx, q.y / ry)
        };
        let x = local(sub(a, center));
        let d = local(u);
        let qa = dot(d, d);
        let qb = dot(x, d);
        let qc = dot(x, x) - 1.0;
        let disc = qb * qb - qa * qc;
        if disc < -1e-10 || qa <= 0.0 {
            return;
        }
        let root = sqrt(fmax(0.0, disc));
        for t in [(-qb - root) / qa, (-qb + root) / qa] {
            if on_line(t) {
                let hit = add(a, mul(u, t));
                if !arc || (-1e-7..=1.0 + 1e-7).contains(&arc_position(start, center, sweep, hit)) {
                    emit(hit);
                    remaining -= 1;
                }
            }
            if disc <= 1e-12 || remaining == 0 {
                break;
            }
        }
        return;
    }
    let infinite = boundary.flag(c"infinite");
    for (c, d) in cad_polyline(boundary, 96).segments() {
        let Some((t, s)) = intersect(a, u, c, sub(d, c)) else {
            continue;
        };
        if on_line(t) && (infinite || (-1e-8..=1.0 + 1e-8).contains(&s)) {
            emit(add(a, mul(u, t)));
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
    }
}

/// # Safety
/// The boundary is null or a live, read-only tree. A non-null output buffer
/// has room for cap vertices and does not overlap the tree.
#[no_mangle]
pub unsafe extern "C" fn cad_line_hits(
    boundary: *mut Json,
    a: V,
    b: V,
    ray: bool,
    hits: *mut V,
    cap: i32,
) -> i32 {
    if hits.is_null() || cap <= 0 {
        return 0;
    }
    // SAFETY: the separate output may be uninitialized. A path has at most
    // 65,536 edges, so a larger buffer never needs to be borrowed.
    let out = unsafe {
        std::slice::from_raw_parts_mut(
            hits.cast::<std::mem::MaybeUninit<V>>(),
            cap.min(65_536) as usize,
        )
    };
    let mut used = 0;
    // SAFETY: the boundary stays live and unmodified while visiting its edges.
    line_hits(
        unsafe { PlanRef::from_raw(boundary) },
        a,
        b,
        ray,
        out.len(),
        |hit| {
            out[used].write(hit);
            used += 1;
        },
    );
    used as i32
}

#[no_mangle]
pub unsafe extern "C" fn cad_trim(
    o: *mut Json,
    pick0: V,
    boundaries: *mut Json,
    extend: bool,
) -> bool {
    if !open_line(PlanRef::from_raw(o)) || count(boundaries) == 0 {
        return false;
    }
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    let last: bool = dist(pick0, vertex(PlanRef::from_raw(o), n - 1))
        <= dist(pick0, vertex(PlanRef::from_raw(o), 0));
    let k = if extend {
        if last {
            n - 2
        } else {
            0
        }
    } else if let Some((k, _)) = closest_edge(PlanRef::from_raw(pts), false, pick0) {
        k
    } else {
        return false;
    };
    let mut a: V = vertex(PlanRef::from_raw(o), k);
    let mut b: V = vertex(PlanRef::from_raw(o), k + 1);
    if (extend as i32) != 0 && !last {
        let tmp: V = a;
        a = b;
        b = tmp;
    }
    let u: V = sub(b, a);
    let len2: f64 = dot(u, u);
    if len2 < 1e-08f64 {
        return false;
    }
    let tp: f64 = dot(sub(pick0, a), u) / len2;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = if (extend as i32) != 0 {
        1e+30f64
    } else {
        1.0f64
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(boundaries) {
            {
                let mut bound: *mut Json = at(boundaries, i);
                if get(bound, c"pts".as_ptr().cast_mut()).is_null() {
                    bound = find_id(get(plan(), c"cadShapes".as_ptr().cast_mut()), id(bound));
                }
                if bound.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if bound == o || ((*id(o) as i32) != 0 && strcmp(id(o), id(bound)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let shape = PlanRef::from_raw(bound);
                let cap = shape
                    .field(c"pts")
                    .count()
                    .saturating_mul(12)
                    .clamp(128, 65536);
                line_hits(shape, a, b, extend, cap as usize, |hit| {
                    let t = dot(sub(hit, a), u) / len2;
                    if extend {
                        if t > 1.0 + 1e-6 && t < hi {
                            hi = t;
                        }
                    } else if t > 1e-6 && t < 1.0 - 1e-6 {
                        if t <= tp {
                            lo = fmax(lo, t);
                        } else {
                            hi = fmin(hi, t);
                        }
                    }
                });
            }
            i += 1;
        }
    }
    if extend {
        if hi > 1e+29f64 {
            return false;
        }
        setxy(
            at(pts, if (last as i32) != 0 { (n - 1) } else { 0 }),
            add(a, mul(u, hi)),
        );
        return true;
    }
    if lo == 0.0 && hi == 1.0f64 {
        return false;
    }
    return replace_segments(
        o,
        k,
        lo > 0.0f64,
        add(a, mul(u, lo)),
        hi < 1.0f64,
        add(a, mul(u, hi)),
    );
}

unsafe fn offset_copy(o: *mut Json, mut amount: f64) -> *mut Json {
    let points: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(points);
    if (n == 0
        || fabs(amount) < 1e-06f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0))
    {
        return null_mut::<Json>();
    }
    let mut new_pts: *mut Json = null_mut::<Json>();
    if (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
        if n < 2 {
            return null_mut::<Json>();
        }
        if (closed as i32) != 0 && polygon_signed_area(points) > 0.0f64 {
            amount = -amount;
        }
        new_pts = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let p: V = vertex(PlanRef::from_raw(o), i);
                    let u: V = unit(sub(p, vertex(PlanRef::from_raw(o), ((i + n) - 1) % n)));
                    let w: V = unit(sub(vertex(PlanRef::from_raw(o), (i + 1) % n), p));
                    let x: V = add(p, mul(perp(u), amount));
                    let y: V = add(p, mul(perp(w), amount));
                    let mut result = y;
                    if !closed && i == n - 1 {
                        result = x;
                    } else if closed || i != 0 {
                        if let Some((t, _)) = intersect(x, u, y, w) {
                            if t.abs() > 1e6 {
                                drop(new_pts);
                                return null_mut::<Json>();
                            }
                            result = add(x, mul(u, t));
                        }
                    }
                    push(new_pts, point(result));
                }
                i += 1;
            }
        }
        if closed {
            let before: f64 = polygon_signed_area(points);
            let after: f64 = polygon_signed_area(new_pts);
            if before * after <= 0.0f64 {
                drop(new_pts);
                return null_mut::<Json>();
            }
            {
                let mut j: i32 = 0;
                while j < n {
                    {
                        let old: V = sub(
                            vertex(PlanRef::from_raw(o), (j + 1) % n),
                            vertex(PlanRef::from_raw(o), j),
                        );
                        let new0: V = sub(xy(at(new_pts, (j + 1) % n)), xy(at(new_pts, j)));
                        if dot(old, new0) <= 0.0f64 {
                            drop(new_pts);
                            return null_mut::<Json>();
                        }
                    }
                    j += 1;
                }
            }
        }
    } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
        let mut c: V = V::default();
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            vertex(PlanRef::from_raw(o), 0),
            vertex(PlanRef::from_raw(o), 1),
            vertex(PlanRef::from_raw(o), 2),
            &raw mut c,
            &raw mut sweep,
        ) {
            return null_mut::<Json>();
        }
        let r: f64 = dist(c, vertex(PlanRef::from_raw(o), 0)) + amount;
        if r < 0.1f64 {
            return null_mut::<Json>();
        }
        new_pts = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < 3 {
                push(
                    new_pts,
                    point(add(
                        c,
                        mul(unit(sub(vertex(PlanRef::from_raw(o), i), c)), r),
                    )),
                );
                i += 1;
            }
        }
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        if num(o, c"r".as_ptr().cast_mut()) + amount < 0.1f64 {
            return null_mut::<Json>();
        }
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        if fmin(
            num(o, c"rx".as_ptr().cast_mut()),
            num(o, c"ry".as_ptr().cast_mut()),
        ) + amount
            < 0.1f64
        {
            return null_mut::<Json>();
        }
    } else {
        return null_mut::<Json>();
    }
    let r: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(o) {
            if !(strcmp((*at(o, i)).key, c"id".as_ptr().cast_mut()) == 0) {
                put(r, (*at(o, i)).key, copy(at(o, i)));
            }
            i += 1;
        }
    }
    if !new_pts.is_null() {
        put(r, c"pts".as_ptr().cast_mut(), new_pts);
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        setnum(
            r,
            c"r".as_ptr().cast_mut(),
            num(o, c"r".as_ptr().cast_mut()) + amount,
        );
    } else {
        setnum(
            r,
            c"rx".as_ptr().cast_mut(),
            num(o, c"rx".as_ptr().cast_mut()) + amount,
        );
        setnum(
            r,
            c"ry".as_ptr().cast_mut(),
            num(o, c"ry".as_ptr().cast_mut()) + amount,
        );
    }
    let layer: *mut i8 = object_layer(plan(), o, text(o, c"layer".as_ptr().cast_mut()));
    if (*layer) != 0 {
        setstr(r, c"layer".as_ptr().cast_mut(), layer);
    }
    return r;
}

/* Keep direction changes, including retraced edges. A distance-only test
can remove real corners from short segments and retain straight long ones. */

fn simplify(mut o: PlanEdit<'_>, duplicates: bool) {
    let closed = o.view().flag(c"closed");
    let points = o.view().field(c"pts");
    let n = points.count();
    let minimum = if closed { 3 } else { 2 };
    if n <= minimum {
        return;
    }
    let at = |i| points.at(i).xy();
    // Compare each original pair, even if the earlier one was a duplicate.
    let mut kept: Vec<_> = (0..n)
        .filter(|&i| !duplicates || i == 0 || dist(at(i), at(i - 1)) > 0.05)
        .collect();
    if duplicates
        && closed
        && kept.len() > minimum as usize
        && dist(at(kept[0]), at(kept[kept.len() - 1])) <= 0.05
    {
        kept.pop();
    }
    let m = kept.len();
    if m < minimum as usize {
        return;
    }
    let mut mask = vec![false; n as usize];
    let mut left = 0;
    for (i, &index) in kept.iter().enumerate() {
        let point = at(index);
        let u = unit(sub(point, at(kept[(i + m - 1) % m])));
        let v = unit(sub(at(kept[(i + 1) % m]), point));
        if (!closed && (i == 0 || i + 1 == m)) || cross(u, v).abs() >= 1e-6 || dot(u, v) <= 0.0 {
            mask[index as usize] = true;
            left += 1;
        }
    }
    if left >= minimum && left < n {
        o.field(c"pts").retain_slots(&mask);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct JoinPart {
    pub pts: *mut Json,
    pub start: V,
    pub end: V,
    pub used: bool,
}
#[no_mangle]
pub unsafe extern "C" fn cad_join_selection() -> *mut Json {
    let n: i32 = selection_count();
    if (n < 2
        || !open_line(PlanRef::from_raw(app().sel.get()))
        || !cad_selected(app().sel.get())
        || (item_locked(app().sel.get()) as i32) != 0)
    {
        return null_mut::<Json>();
    }
    let parts: *mut JoinPart =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<JoinPart>())) as *mut JoinPart);
    let order: *mut i32 = (resize(
        null_mut::<c_void>(),
        (((2 * n - 1) as usize) * size_of::<i32>()),
    ) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = selected_at(i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                (*parts.offset(i as isize)) = JoinPart::default();
                if (cad_selected(o) as i32) != 0
                    && (open_line(PlanRef::from_raw(o)) as i32) != 0
                    && !item_locked(o)
                {
                    (*parts.offset(i as isize)) = JoinPart {
                        pts: pts,
                        start: vertex(PlanRef::from_raw(o), 0),
                        end: vertex(PlanRef::from_raw(o), count(pts) - 1),
                        used: i == 0,
                    };
                }
            }
            i += 1;
        }
    }
    let mut head: i32 = n - 1;
    let mut tail: i32 = n;
    let mut total: i32 = count((*parts.offset(0isize)).pts);
    (*order.offset(head as isize)) = 1;
    let mut a: V = (*parts.offset(0isize)).start;
    let mut b: V = (*parts.offset(0isize)).end;
    'cycle2: loop {
        let before: i32 = tail - head;
        {
            let mut j: i32 = 1;
            'cycle3: while j < n {
                {
                    let part: *mut JoinPart = parts.offset(j as isize);
                    let len: i32 = count((*part).pts);
                    if ((*part).used as i32) != 0 || len == 0 || len - 1 > 65536 - total {
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    if dist((*part).start, b) <= 0.5f64 {
                        (*order.offset({
                            let old = tail;
                            tail += 1;
                            old
                        } as isize)) = j + 1;
                        b = (*part).end;
                    } else if dist((*part).end, b) <= 0.5f64 {
                        (*order.offset({
                            let old = tail;
                            tail += 1;
                            old
                        } as isize)) = -(j + 1);
                        b = (*part).start;
                    } else if dist((*part).end, a) <= 0.5f64 {
                        (*order.offset({
                            head -= 1;
                            head
                        } as isize)) = j + 1;
                        a = (*part).start;
                    } else if dist((*part).start, a) <= 0.5f64 {
                        (*order.offset({
                            head -= 1;
                            head
                        } as isize)) = -(j + 1);
                        a = (*part).end;
                    } else {
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    (*part).used = true;
                    total += len - 1;
                }
                j += 1;
            }
        }
        if tail - head == before {
            break 'cycle2;
        }
    }
    let mut out: *mut Json = null_mut::<Json>();
    if tail - head > 1 {
        let chain: *mut Json = node(ARRAY);
        {
            let mut i: i32 = head;
            while i < tail {
                {
                    let pts: *mut Json =
                        (*parts.offset((abs(*order.offset(i as isize)) - 1) as isize)).pts;
                    {
                        let mut k: i32 = if i == head { 0 } else { 1 };
                        while k < count(pts) {
                            push(
                                chain,
                                copy(at(
                                    pts,
                                    (if ((*order.offset(i as isize)) < 0) {
                                        (count(pts) - 1 - k)
                                    } else {
                                        k
                                    }),
                                )),
                            );
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        let closed: bool = total > 3 && dist(a, b) < 0.5f64;
        if closed {
            remove_at(chain, count(chain) - 1);
        }
        out = piece(
            app().sel.get(),
            c"polyline".as_ptr().cast_mut(),
            chain,
            false,
            false,
        );
        if closed {
            setbool(out, c"closed".as_ptr().cast_mut(), true);
        }
        simplify(PlanEdit::from_raw(out), false);
        {
            let mut i: i32 = n - 1;
            while i >= 0 {
                if (*parts.offset(i as isize)).used {
                    erase(plan(), selected_at(i));
                }
                i -= 1;
            }
        }
        select_one(out);
    }
    free(parts as *mut c_void);
    free(order as *mut c_void);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn cad_offset(o: *mut Json, amount: f64) -> *mut Json {
    let r: *mut Json = offset_copy(o, amount);
    if r.is_null() {
        return null_mut::<Json>();
    }
    assign_entity_id(r, c"cadShapes".as_ptr().cast_mut());
    return push(get(plan(), c"cadShapes".as_ptr().cast_mut()), r);
}

fn conversion_path(shape: PlanRef<'_>, detail: i32) -> CadPolyline {
    let kind = shape.text(c"kind").to_bytes();
    if detail < 3 || !matches!(kind, b"arc" | b"circle" | b"ellipse") {
        return cad_polyline(shape, detail);
    }
    let segments = detail.min(1024);
    if kind == b"arc" {
        let (a, b) = (vertex(shape, 0), vertex(shape, 2));
        let Some((center, sweep)) = arc_through(a, vertex(shape, 1), b) else {
            return CadPolyline::default();
        };
        // Keep the original endpoints bit-for-bit when converting to lines.
        let mut points = Vec::with_capacity(segments as usize + 1);
        points.push(a);
        for i in 1..segments {
            let angle = sweep * f64::from(i) / f64::from(segments);
            points.push(add(center, rotate(sub(a, center), angle)));
        }
        points.push(b);
        return CadPolyline {
            points,
            closed: false,
        };
    }
    if shape.flag(c"oval") {
        let outline = cad_polyline(shape, 1024);
        let ring = &outline.points;
        if ring.len() < 3 {
            return outline;
        }
        let length = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&a, &b)| dist(a, b))
            .sum::<f64>();
        let mut points = Vec::with_capacity(segments as usize);
        let mut start = 0.0;
        let mut edge = 0;
        for i in 0..segments {
            let t = length * f64::from(i) / f64::from(segments);
            loop {
                let a = ring[edge];
                let b = ring[(edge + 1) % ring.len()];
                let len = dist(a, b);
                if start + len >= t || edge + 1 == ring.len() {
                    let fraction = clamp((t - start) / fmax(1e-10, len), 0.0, 1.0);
                    points.push(add(a, mul(sub(b, a), fraction)));
                    break;
                }
                start += len;
                edge += 1;
            }
        }
        return CadPolyline {
            points,
            closed: true,
        };
    }
    if segments == 3 {
        let mut out = cad_polyline(shape, 6);
        if out.points.len() == 6 {
            out.points = out.points.into_iter().step_by(2).collect();
        }
        return out;
    }
    cad_polyline(shape, segments)
}

#[no_mangle]
pub unsafe extern "C" fn cad_convert(o: *mut Json, target: *mut i8, detail: i32) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if o.is_null() || count(pts) == 0 || (item_locked(o) as i32) != 0 {
        return false;
    }
    if strcmp(target, c"flip".as_ptr().cast_mut()) == 0 {
        let a: V = vertex(PlanRef::from_raw(o), 0);
        let b: V = vertex(PlanRef::from_raw(o), count(pts) - 1);
        if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
            let mut mid: V = sub(mul(add(a, b), 0.5f64), mul(perp(sub(b, a)), 0.2f64));
            mid = v(
                floor(mid.x * 1000.0f64 + 0.5f64) / 1000.0f64,
                floor(mid.y * 1000.0f64 + 0.5f64) / 1000.0f64,
            );
            setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
            put(o, c"pts".as_ptr().cast_mut(), arc_pts(a, mid, b));
        } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
            setstr(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
            put(o, c"pts".as_ptr().cast_mut(), segment_pts(a, b));
        } else {
            return false;
        }
    } else if strcmp(target, c"close".as_ptr().cast_mut()) == 0 {
        if count(pts) < 3
            || (!is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polyline".as_ptr().cast_mut(),
            ) && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"spline".as_ptr().cast_mut(),
            ))
        {
            return false;
        }
        if flag(o, c"closed".as_ptr().cast_mut()) {
            unset(o, c"closed".as_ptr().cast_mut());
            unset(o, c"rect".as_ptr().cast_mut());
            unset(o, c"box".as_ptr().cast_mut());
            unset(o, c"fill".as_ptr().cast_mut());
        } else {
            setbool(o, c"closed".as_ptr().cast_mut(), true);
        }
    } else if strcmp(target, c"simplify".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        simplify(PlanEdit::from_raw(o), true);
    } else if strcmp(target, c"spline".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && count(pts) > 2
    {
        unset(o, c"rect".as_ptr().cast_mut());
        unset(o, c"box".as_ptr().cast_mut());
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        );
    } else if strcmp(target, c"unspline".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
    } else if (strcmp(target, c"construction".as_ptr().cast_mut()) == 0
        || strcmp(target, c"line".as_ptr().cast_mut()) == 0)
        && (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
    {
        let guide: bool = strcmp(target, c"construction".as_ptr().cast_mut()) == 0;
        setbool(o, c"construction".as_ptr().cast_mut(), guide);
        unset(o, c"infinite".as_ptr().cast_mut());
        setstr(
            o,
            c"layer".as_ptr().cast_mut(),
            if (guide as i32) != 0 {
                c"cad-construction".as_ptr().cast_mut()
            } else {
                c"cad".as_ptr().cast_mut()
            },
        );
    } else if strcmp(target, c"polyline".as_ptr().cast_mut()) == 0
        || strcmp(target, c"cloud".as_ptr().cast_mut()) == 0
        || strcmp(target, c"segments".as_ptr().cast_mut()) == 0
    {
        let path0 = conversion_path(PlanRef::from_raw(o), detail);
        let cloud = strcmp(target, c"cloud".as_ptr().cast_mut()) == 0;
        let split = strcmp(target, c"segments".as_ptr().cast_mut()) == 0;
        let n = path0.points.len();
        if n < 2 || (cloud && !path0.closed) || (split && n > 4096) {
            return false;
        }
        if split {
            select_one(null_mut());
            for (i, (a, b)) in (usize::from(!path0.closed)..n).zip(path0.segments()) {
                if dist(a, b) > 0.05 {
                    toggle_selection(piece(
                        o,
                        c"line".as_ptr().cast_mut(),
                        segment_pts(a, b),
                        i == 1,
                        i == n - 1,
                    ));
                }
            }
            if selection_count() == 0 {
                return false;
            }
            erase(plan(), o);
            return true;
        }
        let points = node(ARRAY);
        for vertex in path0.points {
            push(points, point(vertex));
        }
        if cloud {
            let mark: *mut Json = create(
                plan(),
                c"annotations".as_ptr().cast_mut(),
                text(o, c"levelId".as_ptr().cast_mut()),
            );
            setstr(
                mark,
                c"kind".as_ptr().cast_mut(),
                c"cloud".as_ptr().cast_mut(),
            );
            setnum(mark, c"arc".as_ptr().cast_mut(), 15.0f64);
            put(mark, c"pts".as_ptr().cast_mut(), points);
            select_one(mark);
            erase(plan(), o);
            return true;
        }
        unset(o, c"r".as_ptr().cast_mut());
        unset(o, c"rx".as_ptr().cast_mut());
        unset(o, c"ry".as_ptr().cast_mut());
        unset(o, c"rot".as_ptr().cast_mut());
        unset(o, c"oval".as_ptr().cast_mut());
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
        put(o, c"pts".as_ptr().cast_mut(), points);
        if path0.closed {
            setbool(o, c"closed".as_ptr().cast_mut(), true);
        }
    } else {
        return false;
    }
    return true;
}

fn in_box(p: V, a: V, b: V) -> bool {
    return p.x >= fmin(a.x, b.x) - 1e-06f64
        && p.x <= fmax(a.x, b.x) + 1e-06f64
        && p.y >= fmin(a.y, b.y) - 1e-06f64
        && p.y <= fmax(a.y, b.y) + 1e-06f64;
}

#[derive(Clone, Copy)]
pub(crate) struct CadStretch {
    a: V,
    b: V,
    delta: V,
}

impl CadStretch {
    pub(crate) fn from_box(options: PlanRef<'_>, delta: V) -> Option<Self> {
        options.has(c"a").then(|| Self {
            a: options.point(c"a"),
            b: options.point(c"b"),
            delta,
        })
    }

    fn includes(self, p: V) -> bool {
        in_box(p, self.a, self.b)
    }

    fn shifted(self, p: V) -> V {
        let q = add(p, self.delta);
        v(
            floor(q.x * 1000. + 0.5) * 0.001,
            floor(q.y * 1000. + 0.5) * 0.001,
        )
    }

    fn target(
        self,
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        level: &std::ffi::CStr,
        group: &std::ffi::CStr,
        row: PlanRef<'_>,
    ) -> Option<ItemTransform> {
        if !row.is(c"levelId", level) {
            return None;
        }
        let points = row.field(c"pts");
        let inside = if points.count() == 0 {
            row.has(c"at") && self.includes(row.point(c"at"))
        } else {
            points.children().any(|p| self.includes(p.xy()))
        };
        if !inside {
            return None;
        }
        let layer = group_layer_name(lib, drawing, group, row);
        if !item_visible(drawing, group, row, layer, false)
            || group_locked(lib, drawing, group, row)
        {
            return None;
        }
        Some(ItemTransform::resolve(lib, drawing, row))
    }

    fn apply(self, mut row: PlanEdit<'_>, change: ItemTransform) {
        let mut points = row.field(c"pts");
        let total = points.view().count();
        if total == 0 {
            let anchor = row.view().point(c"at");
            let tip = row.view().point(c"tip");
            change.apply(
                row.reborrow(),
                Transform {
                    delta: sub(self.shifted(anchor), anchor),
                    ..Default::default()
                },
            );
            if row.view().is(c"kind", c"label") && row.view().has(c"tip") {
                row.set_point(c"tip", tip)
            }
            return;
        }
        let mut moved = 0;
        for i in 0..total {
            let mut point = points.at(i);
            let p = point.view().xy();
            if self.includes(p) {
                point.set_xy(self.shifted(p));
                moved += 1;
            }
        }
        let item = row.view();
        if moved < total && (item.flag(c"box") || item.flag(c"rect")) {
            let u = sub(vertex(item, 1), vertex(item, 0));
            let w = sub(vertex(item, 3), vertex(item, 0));
            if total != 4
                || length(u) < 0.05
                || length(w) < 0.05
                || dot(unit(u), unit(w)).abs() > 0.0001
                || dist(vertex(item, 2), add(vertex(item, 1), w)) > 0.002
            {
                row.unset(c"rect");
                row.unset(c"box");
            }
        }
    }

    pub(crate) fn preview(
        self,
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        level: &std::ffi::CStr,
        group: &std::ffi::CStr,
        row: PlanRef<'_>,
    ) -> Option<json::Owned> {
        let change = self.target(lib, drawing, level, group, row)?;
        let mut draft = row.duplicate()?;
        self.apply(draft.edit(), change);
        Some(draft)
    }

    fn update(self, lib: PlanRef<'_>, mut plan: PlanEdit<'_>, floor: i32) -> bool {
        if !self.delta.x.is_finite() || !self.delta.y.is_finite() || length(self.delta) < 0.0005 {
            return false;
        }
        let level = plan.view().field(c"levels").at(floor).id().to_owned();
        let mut edited = false;
        for group in [c"cadShapes", c"annotations", c"cadBlocks"] {
            for i in 0..plan.view().field(group).count() {
                let drawing = plan.view();
                let Some(change) =
                    self.target(lib, drawing, &level, group, drawing.field(group).at(i))
                else {
                    continue;
                };
                self.apply(plan.field(group).at(i), change);
                edited = true;
            }
        }
        edited
    }
}

/// # Safety
/// The active editor lends the catalog and exclusive drawing for the
/// stretch. No drawing callback runs during the edit.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch(a: V, b: V, delta: V) -> bool {
    if !editor_available() {
        return false;
    }
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    CadStretch { a, b, delta }.update(lib, drawing, app().level.get())
}

/// # Safety
/// The editor owns all active roots and the supplied row is readable.
/// A successful preview belongs to the caller and must be released.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_preview(o: *mut Json) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let editor = app();
    if editor.variant.get() != CAD_STRETCH || editor.drag.get() != DRAG_CAD || editor.printing.get()
    {
        return null_mut();
    }
    let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let Some(stretch) = CadStretch::from_box(options, sub(editor.end.get(), editor.start.get()))
    else {
        return null_mut();
    };
    let (lib, drawing, row) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        )
    };
    let group = entity_location(drawing, row).map_or(c"", |(group, _)| group);
    let level = drawing.field(c"levels").at(editor.level.get()).id();
    stretch
        .preview(lib, drawing, level, group, row)
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The current CAD tool owns its editable options on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_start(q: V) {
    if !editor_available() {
        return;
    }
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    if !options.view().has(c"a")
        || !in_box(q, options.view().point(c"a"), options.view().point(c"b"))
    {
        options.unset(c"a");
        options.unset(c"b");
    }
}

/// # Safety
/// The editor lends separate tool and drawing roots. All changes to the
/// tool rectangle finish before notifying the rest of the editor.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_release(start: V, end: V) {
    if !editor_available() {
        return;
    }
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    let Some(stretch) = CadStretch::from_box(options.view(), sub(end, start)) else {
        if (start.x - end.x).abs() >= 1. && (start.y - end.y).abs() >= 1. {
            options.set_point(c"a", start);
            options.set_point(c"b", end);
        }
        return;
    };
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    if stretch.update(lib, drawing, app().level.get()) {
        options.set_point(c"a", add(stretch.a, stretch.delta));
        options.set_point(c"b", add(stretch.b, stretch.delta));
        unsafe {
            changed(true);
        }
    }
}

#[test]
fn stretch_preview_and_commit_agree_and_preserve_label_leaders() {
    let mut drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"L"}],"annotations":[{"levelId":"L","kind":"label","at":{"x":7,"y":8},"tip":{"x":9,"y":13}}]}"#).unwrap();
    let before = drawing.view().stamp(0);
    let stretch = CadStretch {
        a: v(12., 14.),
        b: v(1., 1.),
        delta: v(3.1254, 4.),
    };
    let row = drawing.view().field(c"annotations").at(0);
    let preview = stretch
        .preview(PlanRef::empty(), drawing.view(), c"L", c"annotations", row)
        .unwrap();
    assert_eq!(drawing.view().stamp(0), before);
    assert_eq!(preview.view().point(c"at").x, 10.125);
    assert_eq!(preview.view().point(c"tip").y, 13.);
    assert!(stretch.update(PlanRef::empty(), drawing.edit(), 0));
    assert_eq!(
        preview.view().stamp(0),
        drawing.view().field(c"annotations").at(0).stamp(0)
    );
}

#[no_mangle]
pub extern "C" fn cad_picking() -> bool {
    if !editor_available() {
        return false;
    }
    let cmd: i32 = app().variant.get();
    return cmd == CAD_PICK
        || cmd == CAD_BREAK
        || cmd == CAD_JOIN
        || cmd == CAD_FILLET
        || cmd == CAD_CHAMFER
        || cmd == CAD_TRIM
        || cmd == CAD_EXTEND;
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_motion(p: V, keys: u64) {
    app().snap_active.set(false);
    if app().variant.get() == CAD_BREAK {
        snap_position(
            p,
            false,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            false,
        );
    } else {
        let hit: *mut Json = cad_target(p);
        if !hit.is_null() {
            setstr(
                app().tool_options.get(),
                c"hover".as_ptr().cast_mut(),
                id(hit),
            );
        } else {
            unset(app().tool_options.get(), c"hover".as_ptr().cast_mut());
        }
    }
    redraw();
}

unsafe fn restore_boundaries(ids: *mut Json) {
    let shapes: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < count(ids) {
            {
                let target: *mut Json = find_id(shapes, id(at(ids, i)));
                if (cad_selected(target) as i32) != 0 && !item_locked(target) {
                    toggle_selection(target);
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_click(p: V) -> bool {
    let cmd: i32 = app().variant.get();
    if !cad_picking() {
        return false;
    }
    let ops: *mut Json = app().tool_options.get();
    let o: *mut Json = cad_target(p);
    let shapes: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    if cmd == CAD_PICK {
        select_one(o);
        set_tool(SELECT_TOOL);
        return true;
    }
    let mut ok: bool = false;
    if cmd == CAD_BREAK {
        let mut src: *mut Json = find_id(shapes, text(ops, c"target".as_ptr().cast_mut()));
        if src.is_null() {
            src = o;
        }
        if !src.is_null() && !item_locked(src) {
            ok = cad_split(
                src,
                snap_position(p, false, keydown(17), keydown(83), false),
            );
        }
    } else if cmd == CAD_TRIM || cmd == CAD_EXTEND {
        let boundaries: *mut Json = get(ops, c"boundaries".as_ptr().cast_mut());
        if count(boundaries) == 0 && !o.is_null() {
            setstr(
                push(
                    ensure(ops, c"boundaries".as_ptr().cast_mut(), ARRAY),
                    node(OBJECT),
                ),
                c"id".as_ptr().cast_mut(),
                id(o),
            );
            select_one(o);
            redraw();
            return true;
        }
        if o.is_null() {
            return true;
        }
        if cad_trim(o, p, boundaries, cmd == CAD_EXTEND) {
            restore_boundaries(boundaries);
            unset(ops, c"hover".as_ptr().cast_mut());
            changed(true);
            return true;
        }
    } else if !o.is_null() {
        let first: *mut Json = find_id(shapes, text(ops, c"first".as_ptr().cast_mut()));
        if first.is_null() {
            if !open_line(PlanRef::from_raw(o)) || count(get(o, c"pts".as_ptr().cast_mut())) != 2 {
                notice(wide_ptr!("Choose a straight CAD line."));
                return true;
            }
            setstr(ops, c"first".as_ptr().cast_mut(), id(o));
            setpt(ops, c"pick".as_ptr().cast_mut(), p);
            select_one(o);
            redraw();
            return true;
        }
        let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
        let amount: f64 = if cmd == CAD_CHAMFER {
            number(cfg, c"chamfer".as_ptr().cast_mut(), 6.0f64)
        } else {
            number(cfg, c"filletRadius".as_ptr().cast_mut(), 12.0f64)
        };
        ok = cad_edit(
            first,
            pt(ops, c"pick".as_ptr().cast_mut()),
            o,
            p,
            cmd,
            amount,
        );
    }
    if !ok {
        notice(if cmd == CAD_BREAK {
            wide_ptr!("Click between the endpoints of a CAD line, arc, circle or polyline.")
        } else {
            (if cmd == CAD_TRIM || cmd == CAD_EXTEND {
                wide_ptr!("Select a line or open polyline that can meet the cutting boundary.")
            } else {
                wide_ptr!(
                    "Choose two intersecting line directions with enough room for the corner."
                )
            })
        });
        return true;
    }
    set_tool(SELECT_TOOL);
    changed(true);
    return true;
}

unsafe fn set_radius() {
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Corner"),
            path: c"filletRadius".as_ptr().cast_mut(),
            label: wide_ptr!("Fillet radius"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Corner"),
            path: c"chamfer".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer distance"),
            type_: DISTANCE,
            initial: 6.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..Default::default()
        },
    ];
    let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
    let draft: *mut Json = if !cfg.is_null() {
        copy(cfg)
    } else {
        node(OBJECT)
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fillet and Chamfer"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(
            settings(plan()),
            c"cadDefaults".as_ptr().cast_mut(),
            copy(draft),
        );
        changed(true);
    }
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OffsetEdit {
    pub ui: *mut Inspector,
    pub copies: *mut Json,
    pub distance: f64,
    pub side: i32,
    pub count: [i8; 80],
}
impl Default for OffsetEdit {
    fn default() -> Self {
        Self {
            ui: null_mut(),
            copies: null_mut(),
            distance: 0.0,
            side: 0,
            count: [0; 80],
        }
    }
}

unsafe extern "C" fn offset_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let state: *mut OffsetEdit = context as *mut OffsetEdit;
    let side: i32 = if (is(
        edits,
        c"side".as_ptr().cast_mut(),
        c"both".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        2
    } else {
        (if (is(
            edits,
            c"side".as_ptr().cast_mut(),
            c"in".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (-1i32)
        } else {
            1
        })
    };
    let distance: f64 = number(
        edits,
        c"distance".as_ptr().cast_mut(),
        (*(*(*state).ui).fields.offset(0isize)).initial,
    );
    if !(*state).copies.is_null() && distance == (*state).distance && side == (*state).side {
        return;
    }
    (*state).distance = distance;
    (*state).side = side;
    drop((*state).copies);
    (*state).copies = node(ARRAY);
    (*(*state).ui).validation_error = null_mut::<u16>();
    if side == 2 && selection_count() > 2048 {
        (*(*state).ui).validation_error =
            wide_ptr!("Select up to 2,048 shapes for a two-sided offset.");
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() && (*(*state).ui).validation_error.is_null() {
            {
                let o: *mut Json = selected_at(i);
                if !cad_selected(o) {
                    (*(*state).ui).validation_error =
                        wide_ptr!("Select CAD lines, polylines, arcs, circles or ellipses.");
                    break 'cycle1;
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < (if side == 2 { 2 } else { 1 }) {
                        {
                            let r: *mut Json = offset_copy(
                                o,
                                if side < 0 || k != 0 {
                                    (-distance)
                                } else {
                                    distance
                                },
                            );
                            if r.is_null() {
                                (*(*state).ui).validation_error = wide_ptr!("Cannot offset every selected shape. Choose a smaller distance or a different side.");
                                break 'cycle2;
                            }
                            push((*state).copies, r);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !(*(*state).ui).validation_error.is_null() {
        strcpy(
            &raw mut (*state).count as *mut i8,
            c"No copies".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*state).count as *mut i8,
            size_of::<[i8; 80]>(),
            if count((*state).copies) == 1 {
                c"%d selected, %d copy".as_ptr().cast_mut()
            } else {
                c"%d selected, %d copies".as_ptr().cast_mut()
            },
            selection_count(),
            count((*state).copies),
        );
    }
    refresh_inspector_field(h, c"_count".as_ptr().cast_mut());
}

unsafe fn make_offset() {
    let opts: *mut Json = node(OBJECT);
    let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
    let mut state: OffsetEdit = OffsetEdit::default();
    let mut f: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Offset"),
            path: c"distance".as_ptr().cast_mut(),
            label: wide_ptr!("Distance"),
            type_: POSITIVE,
            initial: number(cfg, c"offset".as_ptr().cast_mut(), 12.0f64),
            min: 0.1f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Offset"),
            path: c"side".as_ptr().cast_mut(),
            label: wide_ptr!("Side"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"out=Outside or left|in=Inside or right|both=Both sides"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Offset"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Result"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut state.count as *mut i8,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Offset"),
        target: opts,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
        context: &raw mut state as *mut c_void,
        on_edit: Some(offset_changed),
        ..Default::default()
    };
    state.ui = &raw mut ui;
    if (inspect_settings(&raw mut ui) as i32) != 0 && count(state.copies) != 0 {
        setnum(
            ensure(settings(plan()), c"cadDefaults".as_ptr().cast_mut(), OBJECT),
            c"offset".as_ptr().cast_mut(),
            state.distance,
        );
        select_one(null_mut::<Json>());
        let list: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(state.copies) {
                {
                    let o: *mut Json = at(state.copies, i);
                    assign_entity_id(o, c"cadShapes".as_ptr().cast_mut());
                    push(list, o);
                    toggle_selection(o);
                }
                i += 1;
            }
        }
        (*state.copies).n = 0;
        changed(true);
    }
    drop(state.copies);
    drop(opts);
}

unsafe fn convert_dialog(o: *mut Json) -> bool {
    let rows: *mut Json = node(ARRAY);
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) {
        setstr(
            list_row(rows, c"Polyline".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && count(get(o, c"pts".as_ptr().cast_mut())) > 2
    {
        setstr(
            list_row(rows, c"Spline".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        );
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"spline".as_ptr().cast_mut(),
    ) {
        setstr(
            list_row(
                rows,
                c"Polyline through control points".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"unspline".as_ptr().cast_mut(),
        );
    }
    if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
        setstr(
            list_row(
                rows,
                if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                    c"Plain line".as_ptr().cast_mut()
                } else {
                    c"Construction line".as_ptr().cast_mut()
                },
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                c"line".as_ptr().cast_mut()
            } else {
                c"construction".as_ptr().cast_mut()
            },
        );
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
    {
        setstr(
            list_row(
                rows,
                c"Revision cloud".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"cloud".as_ptr().cast_mut(),
        );
    }
    setstr(
        list_row(
            rows,
            c"Separate line segments".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"segments".as_ptr().cast_mut(),
    );
    let curve: bool = (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let draft: *mut Json = node(OBJECT);
    setstr(draft, c"target".as_ptr().cast_mut(), id(at(rows, 0)));
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Polyline"),
            path: c"target".as_ptr().cast_mut(),
            label: wide_ptr!("Convert to"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Polyline"),
            path: c"sides".as_ptr().cast_mut(),
            label: if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Number of segments")
            } else {
                wide_ptr!("Number of sides")
            },
            type_: INTEGER,
            initial: 24.0f64,
            min: 3.0f64,
            max: 1024.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Convert Polyline"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: if (curve as i32) != 0 { 2 } else { 1 },
        ..Default::default()
    };
    let mut ok: bool = false;
    if inspect_settings(&raw mut ui) {
        ok = cad_convert(
            o,
            text(draft, c"target".as_ptr().cast_mut()),
            if (curve as i32) != 0 {
                (number(draft, c"sides".as_ptr().cast_mut(), 24.0f64) as i32)
            } else {
                96
            },
        );
        if !ok {
            notice(wide_ptr!("This shape cannot be converted. Check the shape and the requested number of segments."));
        }
    }
    drop(draft);
    drop(rows);
    return ok;
}

fn cad_edit_options(
    cmd: i32,
    drawing: PlanRef<'_>,
    level: i32,
    selected: &[*mut Json],
    click: Option<V>,
    zoom: f64,
) -> json::Owned {
    let mut options = json::Owned::empty_object();
    let rows = drawing.field(c"cadShapes");
    let editable = selected
        .iter()
        .map(|&id| rows.resolve_child(id))
        .filter(|&item| selected_cad(drawing, level, item));
    if matches!(cmd, CAD_TRIM | CAD_EXTEND) {
        let mut root = options.edit();
        let mut boundaries = root.require_array(c"boundaries");
        for item in editable {
            boundaries.append_object().set_text(c"id", item.id());
        }
    } else if let Some(&first) = selected.first() {
        let row = rows.resolve_child(first);
        if selected_cad(drawing, level, row) {
            if cmd == CAD_BREAK {
                options.edit().set_text(c"target", row.id());
            } else if matches!(cmd, CAD_JOIN | CAD_FILLET | CAD_CHAMFER)
                && open_line(row)
                && row.field(c"pts").count() == 2
            {
                let (a, b) = (vertex(row, 0), vertex(row, 1));
                let q = click
                    .filter(|&at| dist(closest(at, a, b), at) * zoom < 12.)
                    .unwrap_or_else(|| mul(add(a, b), 0.5));
                options.edit().set_text(c"first", row.id());
                options.edit().set_point(c"pick", q);
            }
        }
    }
    options
}

#[test]
fn cad_edit_keeps_valid_boundaries_without_substituting_for_a_stale_first_pick() {
    let plan = json::Owned::from_bytes(
        br#"{"levels":[{"id":"one"}],"cadShapes":[
        {"id":"wall","levelId":"one","kind":"line","pts":[{"x":4},{"x":18}]},
        {"id":"other","levelId":"two"}]}"#,
    )
    .unwrap();
    let rows = plan.view().field(c"cadShapes");
    let ids = [
        plan.view().as_ptr().cast_mut(),
        rows.at(1).as_ptr().cast_mut(),
        rows.at(0).as_ptr().cast_mut(),
    ];
    let opts = |cmd, idx| cad_edit_options(cmd, plan.view(), 0, &ids[idx..], Some(v(5., 1.)), 1.);
    let trim = opts(CAD_TRIM, 0);
    let bounds = trim.view().field(c"boundaries");
    assert_eq!(bounds.count(), 1);
    assert_eq!(bounds.at(0).id(), c"wall");
    assert!(!opts(CAD_BREAK, 0).view().has(c"target"));
    assert_eq!(opts(CAD_BREAK, 2).view().text(c"target"), c"wall");
    assert_eq!(opts(CAD_JOIN, 2).view().point(c"pick").x, 5.);
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_command(cmd: i32) -> bool {
    if cmd == CAD_SET_RADIUS {
        set_radius();
        return true;
    }
    if cmd == CAD_STRETCH {
        begin_variant(RECT_TOOL, cmd, Some(json::Owned::empty_object()));
        return true;
    }
    if cmd == CAD_PICK
        || cmd == CAD_BREAK
        || cmd == CAD_TRIM
        || cmd == CAD_EXTEND
        || cmd == CAD_JOIN
        || cmd == CAD_FILLET
        || cmd == CAD_CHAMFER
    {
        let editor = app();
        let ids: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
        let options = cad_edit_options(
            cmd,
            unsafe { PlanRef::from_raw(plan()) },
            editor.level.get(),
            &ids,
            editor.have_click.get().then(|| editor.last_click.get()),
            tool_zoom(),
        );
        unsafe { begin_variant(SELECT_TOOL, cmd, Some(options)) };
        return true;
    }
    if cmd != CAD_LINE_ARC
        && cmd != CAD_CLOSE
        && cmd != CAD_SIMPLIFY
        && cmd != CAD_CONVERT
        && cmd != CAD_OFFSET
        && cmd != CAD_JOIN_CHAINS
        && cmd != CAD_SPLIT_LINES
    {
        return false;
    }
    if !cad_selected(app().sel.get()) {
        notice(wide_ptr!("Select a CAD object first."));
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            if item_locked(selected_at(i)) {
                return true;
            }
            i += 1;
        }
    }
    if cmd == CAD_OFFSET {
        make_offset();
        return true;
    }
    if cmd == CAD_CONVERT {
        if convert_dialog(app().sel.get()) {
            changed(true);
        }
        return true;
    }
    let mut ok: bool = false;
    if cmd == CAD_JOIN_CHAINS {
        ok = (cad_join_selection() != (null_mut::<c_void>() as *mut Json));
    } else if cmd == CAD_SPLIT_LINES {
        ok = cad_convert(app().sel.get(), c"segments".as_ptr().cast_mut(), 96);
    } else {
        {
            let mut i: i32 = 0;
            while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if (cad_selected(o) as i32) != 0
                        && (cad_convert(
                            o,
                            if cmd == CAD_LINE_ARC {
                                c"flip".as_ptr().cast_mut()
                            } else {
                                (if cmd == CAD_CLOSE {
                                    c"close".as_ptr().cast_mut()
                                } else {
                                    c"simplify".as_ptr().cast_mut()
                                })
                            },
                            0,
                        ) as i32)
                            != 0
                    {
                        ok = true;
                    }
                }
                i += 1;
            }
        }
    }
    if ok {
        changed(true);
    } else {
        notice(wide_ptr!("Select a compatible CAD shape. Joining needs open lines or polylines with matching endpoints."));
    }
    return true;
}

#[cfg(test)]
mod intersection_tests {
    use super::*;

    #[test]
    fn simplification_keeps_endpoint_metadata_and_never_collapses_a_path() {
        let mut line = json::Owned::from_bytes(
            br#"{"pts":[{"x":0,"id":"a"},{"x":1},{"x":1.001},{"x":5,"id":"b"}]}"#,
        )
        .unwrap();
        let end = line.view().field(c"pts").at(3).as_ptr();
        simplify(line.edit(), true);
        let points = line.view().field(c"pts");
        assert_eq!(points.count(), 2);
        assert_eq!(points.at(1).as_ptr(), end);
        assert_eq!(points.at(0).id(), c"a");
        let mut tiny = json::Owned::from_bytes(br#"{"closed":true,"pts":[{},{},{},{}]}"#).unwrap();
        simplify(tiny.edit(), true);
        assert_eq!(tiny.view().field(c"pts").count(), 4);
    }

    #[test]
    fn circle_tangent_is_emitted_once_and_hits_respect_the_budget() {
        let circle = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        let hits = |y, limit| {
            let mut points = Vec::new();
            line_hits(circle.view(), v(-3.0, y), v(3.0, y), false, limit, |p| {
                points.push(p.x)
            });
            points
        };
        assert_eq!(hits(0.0, 2), [-2.0, 2.0]);
        assert_eq!(hits(2.0, 2), [0.0]);
        assert_eq!(hits(0.0, 1), [-2.0]);
        assert!(hits(0.0, 0).is_empty());
        assert!(hits(2.5, 2).is_empty());
    }

    #[test]
    fn native_hit_output_only_initializes_the_requested_prefix() {
        let mut shape = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        let mut out = [v(17.0, 19.0); 2];
        let (a, b) = (v(-3.0, 0.0), v(3.0, 0.0));
        // SAFETY: the shape is live and separate from the writable output.
        unsafe {
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, null_mut(), 1),
                0
            );
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, out.as_mut_ptr(), -1),
                0
            );
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, out.as_mut_ptr(), 1),
                1
            );
        }
        assert_eq!(out[0].x, -2.0);
        assert_eq!((out[1].x, out[1].y), (17.0, 19.0));
    }

    #[test]
    fn conversion_preserves_exact_endpoints_and_the_requested_vertex_count() {
        let arc =
            json::Owned::from_bytes(br#"{"kind":"arc","pts":[{"x":2},{"y":2},{"x":-2}]}"#).unwrap();
        let path = conversion_path(arc.view(), 6);
        assert_eq!(path.points.len(), 7);
        assert_eq!(path.points[6].y, 0.0);
        assert_eq!(path.points[6].x, -2.0);
        let oval =
            json::Owned::from_bytes(br#"{"kind":"ellipse","oval":true,"pts":[{}],"rx":6,"ry":3}"#)
                .unwrap();
        let path = conversion_path(oval.view(), 13);
        assert!(path.closed);
        assert_eq!(path.points.len(), 13);
        let circle = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        assert_eq!(conversion_path(circle.view(), 3).points.len(), 3);
    }
}
