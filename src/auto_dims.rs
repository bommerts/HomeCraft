use crate::*;
const MAX_AUTO_ROWS: i32 = 4096;
const MAX_AUTO_EXTENSIONS: i32 = 32768;
#[repr(C)]
#[derive(Copy, Clone)]
struct DimFloor {
    pub p: *mut Json,
    pub style: *mut Json,
    pub loc: *mut Json,
    pub rows: *mut Json,
    pub level: *mut i8,
    pub f: Faces,
    pub points: i32,
    pub limited: bool,
}
unsafe fn positive_axis(u: V) -> V {
    return (if u.x < (-1e-09f64) || (fabs(u.x) < 1e-09f64 && u.y < 0.0f64) {
        mul(u, -1i32 as f64)
    } else {
        u
    });
}

unsafe fn add_row(f: *mut DimFloor, row: *mut Json) {
    if row.is_null() {
        return;
    }
    (*f).points += dim_count(row);
    if ((*f).limited as i32) != 0
        || count((*f).rows) >= MAX_AUTO_ROWS
        || (*f).points > MAX_AUTO_EXTENSIONS
    {
        drop(row);
        (*f).limited = true;
        return;
    }
    setbool(row, c"auto".as_ptr().cast_mut(), true);
    setstr(
        row,
        c"autoKind".as_ptr().cast_mut(),
        if (is(
            row,
            c"tool".as_ptr().cast_mut(),
            c"auto-exterior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"exterior".as_ptr().cast_mut()
        } else {
            c"room".as_ptr().cast_mut()
        },
    );
    push((*f).rows, row);
}

unsafe fn corner_ref(f: *mut DimFloor, q: V) -> *mut Json {
    let mut snapped: V = zeroed::<V>();
    let a: *mut Json = dim_snap((*f).p, (*f).level, q, 0.75f64, &raw mut snapped);
    if is(a, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) {
        return a;
    }
    drop(a);
    return null_mut::<Json>();
}

unsafe fn dimension_opening_marks(f: *mut DimFloor, hits: *mut DimHits, edge: Stretch, side: i32) {
    if !flag((*f).loc, c"openings".as_ptr().cast_mut()) {
        return;
    }
    let ops: *mut Json = get((*f).p, c"openings".as_ptr().cast_mut());
    let w: *mut Json = edge.wall;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pos: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                if dist(pos, closest(pos, edge.a, edge.b)) > 0.1f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = -2i32;
                    'cycle2: while j <= 2 {
                        {
                            let extra: f64 = (if abs(j) == 2 { 1 } else { 0 }) as f64;
                            let mark: i32 = (((j > 0) as i32) - ((j < 0) as i32));
                            if !flag(
                                (*f).loc,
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
                                    continue 'cycle2;
                                }
                            }
                            let a: *mut Json = dim_open(o, side, mark, extra);
                            let mut q: V = zeroed::<V>();
                            if dim_resolve((*f).p, (*f).level, a, null_mut::<V>(), &raw mut q) {
                                dim_hit(hits, q, a, mark == 0);
                            } else {
                                drop(a);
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

unsafe fn junctions(f: *mut DimFloor, hits: *mut DimHits, st: Stretch, axis: V, normal: V) {
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let q: V = if k != 0 { st.b } else { st.a };
                let off: V = mul(
                    normal,
                    num(st.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                );
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*f).f.edges {
                        {
                            let e: Stretch = *(*f).f.edge.offset(j as isize);
                            if e.wall == st.wall || dim_exterior(e) != 0 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let end: i32 = if dist(e.a, q) < 0.5f64 {
                                0
                            } else {
                                (if dist(e.b, q) < 0.5f64 { 1 } else { (-1i32) })
                            };
                            if end < 0
                                || dot(unit(sub(if end != 0 { e.a } else { e.b }, q)), normal)
                                    > (-0.5f64)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let terminal: bool = dist(
                                pt(
                                    e.wall,
                                    if end != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                q,
                            ) < 0.5f64;
                            {
                                let mut s: i32 = -1i32;
                                'cycle3: while s <= 1 {
                                    {
                                        if (if s == 0 {
                                            (!flag((*f).loc, c"intCenters".as_ptr().cast_mut())
                                                as i32)
                                        } else {
                                            ((!flag((*f).loc, c"intPrimary".as_ptr().cast_mut())
                                                && !flag(
                                                    (*f).loc,
                                                    c"intSecondary".as_ptr().cast_mut(),
                                                ))
                                                as i32)
                                        }) != 0
                                        {
                                            {
                                                s += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let offset: V = add(
                                            off,
                                            mul(
                                                axis,
                                                (s as f64)
                                                    * num(e.wall, c"thickness".as_ptr().cast_mut())
                                                    * 0.5f64,
                                            ),
                                        );
                                        let x: V = add(q, offset);
                                        let end_wall: *mut Json = if (terminal as i32) != 0 {
                                            e.wall
                                        } else {
                                            st.wall
                                        };
                                        let j0: i32 = if (terminal as i32) != 0 { end } else { k };
                                        let a: *mut Json = dim_wall_end(end_wall, j0, 0);
                                        setpt(
                                            a,
                                            c"off".as_ptr().cast_mut(),
                                            sub(
                                                x,
                                                pt(
                                                    end_wall,
                                                    if j0 != 0 {
                                                        c"b".as_ptr().cast_mut()
                                                    } else {
                                                        c"a".as_ptr().cast_mut()
                                                    },
                                                ),
                                            ),
                                        );
                                        dim_hit(hits, x, a, s == 0);
                                    }
                                    s += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn deck_offset(f: *mut DimFloor, u: V, n: V, lo: f64, hi: f64, outer: f64) -> f64 {
    let decks: *mut Json = get((*f).p, c"decks".as_ptr().cast_mut());
    let mut extra: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(decks) {
            {
                let deck: *mut Json = at(decks, i);
                let pts: *mut Json = get(deck, c"pts".as_ptr().cast_mut());
                if !is(deck, c"levelId".as_ptr().cast_mut(), (*f).level) || count(pts) < 3 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut a: f64 = 1000000000000.0f64;
                let mut b: f64 = -1000000000000.0f64;
                let mut c: f64 = 1000000000000.0f64;
                let mut d: f64 = -1000000000000.0f64;
                {
                    let mut k: i32 = 0;
                    while k < count(pts) {
                        {
                            let q: V = xy(at(pts, k));
                            let x: f64 = dot(q, u);
                            let y: f64 = dot(q, n);
                            a = fmin(a, x);
                            b = fmax(b, x);
                            c = fmin(c, y);
                            d = fmax(d, y);
                        }
                        k += 1;
                    }
                }
                if b > lo + 1.0f64 && a < hi - 1.0f64 && c < outer + 24.0f64 && d > outer + 1.0f64 {
                    extra = fmax(extra, d - outer);
                }
            }
            i += 1;
        }
    }
    return extra;
}

unsafe fn same_row(a: *mut DimHits, b: *mut DimHits, u: V) -> bool {
    if (*a).n != (*b).n {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < (*a).n {
            if fabs(dot(
                sub(
                    (*(*a).hits.offset(i as isize)).p,
                    (*(*b).hits.offset(i as isize)).p,
                ),
                u,
            )) >= 0.25f64
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Facade {
    pub a: V,
    pub b: V,
    pub n: V,
    pub ext: f64,
    pub used: bool,
}
unsafe extern "C" fn outward_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Facade = a as *mut Facade;
    let y: *mut Facade = b as *mut Facade;
    return if (*x).ext > (*y).ext {
        (-1i32)
    } else {
        (if (*x).ext < (*y).ext { 1 } else { 0 })
    };
}

unsafe fn exterior_row(f: *mut DimFloor, hits: *mut DimHits, u: V, n: V, base: f64) {
    if (*hits).limited {
        (*f).limited = true;
        return;
    }
    let row: *mut Json = dim_from_hits(
        (*f).level,
        (*hits).hits,
        (*hits).n,
        u,
        mul(n, base),
        c"auto-exterior".as_ptr().cast_mut(),
        false,
        true,
    );
    add_row(f, row);
}

unsafe fn on_facade(set: *mut Facade, count0: i32, x: V) -> bool {
    {
        let mut i: i32 = 0;
        while i < count0 {
            if (dist(
                x,
                closest(x, (*set.offset(i as isize)).a, (*set.offset(i as isize)).b),
            ) < 0.75f64)
            {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn exterior_side(
    f: *mut DimFloor,
    ring: *mut Json,
    set: *mut Facade,
    count0: i32,
    n: V,
    principal: bool,
) {
    let u: V = positive_axis(perp(n));
    let mut lo: V = xy(at(ring, 0));
    let mut hi: V = lo;
    let mut extent: f64 = -1000000000000.0f64;
    let reach: f64 = fmax(
        0.0f64,
        number((*f).style, c"extReach".as_ptr().cast_mut(), 120.0f64),
    );
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let x: V = xy(at(ring, i));
                extent = fmax(extent, dot(x, n));
                let a: f64 = dot(sub(x, lo), u);
                let b: f64 = dot(sub(x, hi), u);
                if a < (-0.25f64) || (fabs(a) < 0.25f64 && dot(sub(x, lo), n) > 0.0f64) {
                    lo = x;
                }
                if b > 0.25f64 || (fabs(b) < 0.25f64 && dot(sub(x, hi), n) > 0.0f64) {
                    hi = x;
                }
            }
            i += 1;
        }
    }
    let pushout: f64 = deck_offset(f, u, n, dot(lo, u), dot(hi, u), extent);
    qsort(
        set as *mut c_void,
        count0 as usize,
        size_of::<Facade>(),
        outward_order as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < count0 && !(*f).limited {
            let mut end: i32 = i + 1;
            while (end < count0
                && (*set.offset(i as isize)).ext - (*set.offset(end as isize)).ext
                    <= reach + 0.5f64)
            {
                end += 1;
            }
            let mut base: f64 =
                (if i != 0 {
                    (*set.offset(i as isize)).ext
                } else {
                    (fmax(extent, (*set.offset(i as isize)).ext) + pushout)
                }) + number((*f).style, c"firstOffset".as_ptr().cast_mut(), 40.0f64);
            let overall: bool = option((*f).style, c"overall".as_ptr().cast_mut(), true);
            let inner: bool = option((*f).style, c"inner".as_ptr().cast_mut(), true);
            let mut corners: DimHits = zeroed::<DimHits>();
            let mut openings: DimHits = zeroed::<DimHits>();
            let mut all: DimHits = zeroed::<DimHits>();
            {
                let mut k: i32 = i;
                while k < end {
                    {
                        dim_hit(
                            &raw mut corners,
                            (*set.offset(k as isize)).a,
                            corner_ref(f, (*set.offset(k as isize)).a),
                            false,
                        );
                        dim_hit(
                            &raw mut corners,
                            (*set.offset(k as isize)).b,
                            corner_ref(f, (*set.offset(k as isize)).b),
                            false,
                        );
                    }
                    k += 1;
                }
            }
            {
                let mut j: i32 = 0;
                'cycle5: while j < (*f).f.edges {
                    {
                        let st: Stretch = *(*f).f.edge.offset(j as isize);
                        let side: i32 = dim_exterior(st);
                        if side == 0 {
                            {
                                j += 1;
                                continue 'cycle5;
                            }
                        }
                        let outward: V = mul(perp(unit(vec(st.wall))), side as f64);
                        if dot(n, outward) < 0.9998f64 {
                            {
                                j += 1;
                                continue 'cycle5;
                            }
                        }
                        let face: V = add(
                            mul(add(st.a, st.b), 0.5f64),
                            mul(
                                outward,
                                num(st.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                            ),
                        );
                        if !on_facade(set.offset(i as isize), end - i, face) {
                            {
                                j += 1;
                                continue 'cycle5;
                            }
                        }
                        junctions(f, &raw mut corners, st, u, n);
                        dimension_opening_marks(f, &raw mut openings, st, side);
                    }
                    j += 1;
                }
            }
            let origin: V = mul(n, base);
            dim_sort_auto(&raw mut corners, origin, u);
            if openings.n != 0 {
                {
                    let mut k: i32 = 0;
                    while k < corners.n {
                        {
                            let h: *mut DimHit = corners.hits.offset(k as isize);
                            dim_hit(&raw mut openings, (*h).p, copy((*h).anchor), (*h).center);
                        }
                        k += 1;
                    }
                }
                dim_sort_auto(&raw mut openings, origin, u);
            }
            if i == 0 && (principal as i32) != 0 && (overall as i32) != 0 {
                dim_hit(&raw mut all, lo, corner_ref(f, lo), false);
                dim_hit(&raw mut all, hi, corner_ref(f, hi), false);
            }
            let sep: f64 = number((*f).style, c"separation".as_ptr().cast_mut(), 20.0f64);
            if (inner as i32) != 0
                && openings.n != 0
                && !same_row(&raw mut openings, &raw mut corners, u)
            {
                exterior_row(f, &raw mut openings, u, n, base);
                base += sep;
            }
            if ((inner as i32) != 0 && !same_row(&raw mut corners, &raw mut all, u))
                || (!inner && i == 0 && !principal && (overall as i32) != 0)
            {
                exterior_row(f, &raw mut corners, u, n, base);
                base += sep;
            }
            if all.n != 0 {
                exterior_row(f, &raw mut all, u, n, base);
            }
            free_dim_hits(&raw mut all);
            free_dim_hits(&raw mut openings);
            free_dim_hits(&raw mut corners);
            i = end;
        }
    }
}

unsafe fn straight_side(a: *mut Json, b: *mut Json, c: *mut Json) -> bool {
    let first: V = unit(sub(xy(b), xy(a)));
    let next: V = unit(sub(xy(c), xy(b)));
    return fabs(cross(first, next)) < 0.0001f64 && dot(first, next) > 0.0f64;
}

unsafe fn clean_boundary(ring: *mut Json) {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ring) {
            {
                let q: *mut Json = at(ring, i);
                if n > 0 && dist(xy(at(ring, n - 1)), xy(q)) < 0.05f64 {
                    drop(q);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                while n > 1 && (straight_side(at(ring, n - 2), at(ring, n - 1), q) as i32) != 0 {
                    drop(at(ring, {
                        let place = &raw mut n;
                        *place -= 1;
                        *place
                    }));
                }
                (*(*ring).child.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = q;
            }
            i += 1;
        }
    }
    (*ring).n = n;
    'cycle3: while {
        let value = count(ring);
        n = value;
        value
    } > 3
    {
        if (dist(xy(at(ring, n - 1)), xy(at(ring, 0))) < 0.05f64
            || (straight_side(at(ring, n - 2), at(ring, n - 1), at(ring, 0)) as i32) != 0)
        {
            remove_at(ring, n - 1);
        } else if straight_side(at(ring, n - 1), at(ring, 0), at(ring, 1)) {
            remove_at(ring, 0);
        } else {
            break 'cycle3;
        }
    }
}

unsafe fn exterior_polygon(f: *mut DimFloor, ring: *mut Json) {
    clean_boundary(ring);
    let m: i32 = count(ring);
    if m < 3
        || fabs(polygon_signed_area(ring))
            < number((*f).style, c"minArea".as_ptr().cast_mut(), 144.0f64)
    {
        return;
    }
    let edges: *mut Facade = (calloc(m as usize, size_of::<Facade>()) as *mut Facade);
    let set: *mut Facade = (calloc(m as usize, size_of::<Facade>()) as *mut Facade);
    if edges.is_null() || set.is_null() {
        free(edges as *mut c_void);
        free(set as *mut c_void);
        (*f).limited = true;
        return;
    }
    let mut main_axis: V = zeroed::<V>();
    let mut longest: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < m {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % m));
                let n: V = perp(unit(sub(a, b)));
                if dist(a, b) > longest {
                    longest = dist(a, b);
                    main_axis = n;
                }
                (*edges.offset(i as isize)) = Facade {
                    a: a,
                    b: b,
                    n: n,
                    ext: dot(a, n),
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < m && !(*f).limited {
            {
                if (*edges.offset(i as isize)).used {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let n: V = (*edges.offset(i as isize)).n;
                let mut count0: i32 = 0;
                {
                    let mut j: i32 = i;
                    while j < m {
                        if !(*edges.offset(j as isize)).used
                            && dot((*edges.offset(j as isize)).n, n) > 0.9998f64
                        {
                            (*edges.offset(j as isize)).used = true;
                            (*set.offset(count0 as isize)) = *edges.offset(j as isize);
                            (*set.offset({
                                let place = &raw mut count0;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize))
                            .ext = dot((*edges.offset(j as isize)).a, n);
                        }
                        j += 1;
                    }
                }
                let principal: bool =
                    fabs(cross(main_axis, n)) < 0.01f64 || fabs(dot(main_axis, n)) < 0.01f64;
                exterior_side(f, ring, set, count0, n, principal);
            }
            i += 1;
        }
    }
    free(edges as *mut c_void);
    free(set as *mut c_void);
}

unsafe fn room_hit(faces: *mut Faces, r: *mut Room, q: V, dir: V, result: *mut V) -> *mut Json {
    let mut edge: i32 = -1i32;
    let mut best: f64 = 1e+16f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*r).n {
            {
                let a: V = *(*r).p.offset(i as isize);
                let b: V = *(*r).p.offset(((i + 1) % (*r).n) as isize);
                let d: V = sub(b, a);
                let det: f64 = cross(dir, d);
                if fabs(det) < 1e-08f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let diff: V = sub(a, q);
                let t: f64 = cross(diff, d) / det;
                let s: f64 = cross(diff, dir) / det;
                if t > 1e-06f64 && t < best && s >= (-1e-06f64) && s <= 1.0f64 + 1e-06f64 {
                    best = t;
                    edge = i;
                }
            }
            i += 1;
        }
    }
    if edge < 0 {
        return null_mut::<Json>();
    }
    (*result) = add(q, mul(dir, best));
    let index: i32 = *(*r).edges.offset(edge as isize);
    return dim_wall_face(
        (*(*faces).edge.offset((index / 2) as isize)).wall,
        *result,
        if (index & 1) != 0 { (-1i32) } else { 1 },
    );
}

#[no_mangle]
pub unsafe extern "C" fn room_span_dim(
    level: *mut i8,
    faces: *mut Faces,
    room: i32,
    q: V,
    u: V,
) -> *mut Json {
    if faces.is_null() || room < 0 || room >= (*faces).n {
        return null_mut::<Json>();
    }
    let r: *mut Room = (*faces).room.offset(room as isize);
    if !inside(q, (*r).p, (*r).n) {
        return null_mut::<Json>();
    }
    let mut hits: [DimHit; 2] = [zeroed::<DimHit>(); 2];
    {
        let mut j: i32 = 0;
        while j < 2 {
            (*(&raw mut hits as *mut DimHit).offset(j as isize)).anchor = room_hit(
                faces,
                r,
                q,
                mul(u, (if j != 0 { 1 } else { (-1i32) }) as f64),
                &raw mut (*(&raw mut hits as *mut DimHit).offset(j as isize)).p,
            );
            j += 1;
        }
    }
    let row: *mut Json = (if !(*(&raw mut hits as *mut DimHit).offset(0isize))
        .anchor
        .is_null()
        && !(*(&raw mut hits as *mut DimHit).offset(1isize))
            .anchor
            .is_null()
    {
        dim_from_hits(
            level,
            &raw mut hits as *mut DimHit,
            2,
            u,
            q,
            c"interior".as_ptr().cast_mut(),
            false,
            false,
        )
    } else {
        null_mut::<Json>()
    });
    drop((*(&raw mut hits as *mut DimHit).offset(0isize)).anchor);
    drop((*(&raw mut hits as *mut DimHit).offset(1isize)).anchor);
    return row;
}

unsafe fn duplicate_room_row(f: *mut DimFloor, first: i32, hits: *mut DimHits, u: V) -> bool {
    {
        let mut j: i32 = first;
        'cycle1: while j < count((*f).rows) {
            {
                let d: *mut Json = at((*f).rows, j);
                if dim_count(d) != (*hits).n || fabs(dot(dim_axis(d), u)) < 0.9999f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                'cycle2: while k < (*hits).n {
                    if fabs(dot(
                        sub(dim_point(d, k), (*(*hits).hits.offset(k as isize)).p),
                        u,
                    )) > 0.05f64
                    {
                        break 'cycle2;
                    }
                    k += 1;
                }
                if k == (*hits).n {
                    return true;
                }
            }
            j += 1;
        }
    }
    return false;
}

unsafe fn room_ref(f: *mut DimFloor, r: *mut Room, first: i32, count0: i32, q: V) -> *mut Json {
    let mut fallback: *mut Json = null_mut::<Json>();
    let walls: *mut Json = get((*f).p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let k: i32 = *(*r).edges.offset(((first + i) % (*r).n) as isize);
                let side: i32 = if (k & 1) != 0 { (-1i32) } else { 1 };
                let w: *mut Json = (*(*f).f.edge.offset((k / 2) as isize)).wall;
                if fallback.is_null() {
                    fallback = dim_wall_face(w, q, side);
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let ref_: *mut Json = dim_wall_end(w, j, side);
                            let mut x: V = zeroed::<V>();
                            if ((dim_resolve((*f).p, (*f).level, ref_, null_mut::<V>(), &raw mut x)
                                as i32)
                                != 0
                                && dist(q, x) < 0.75f64)
                            {
                                drop(fallback);
                                return ref_;
                            }
                            drop(ref_);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let k: i32 = *(*r).edges.offset(((first + i) % (*r).n) as isize);
                let host0: *mut Json = (*(*f).f.edge.offset((k / 2) as isize)).wall;
                let a: V = pt(host0, c"a".as_ptr().cast_mut());
                let b: V = pt(host0, c"b".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if w == host0 || !is(w, c"levelId".as_ptr().cast_mut(), (*f).level) {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            {
                                let mut end: i32 = 0;
                                'cycle5: while end < 2 {
                                    {
                                        let p: V = pt(
                                            w,
                                            if end != 0 {
                                                c"b".as_ptr().cast_mut()
                                            } else {
                                                c"a".as_ptr().cast_mut()
                                            },
                                        );
                                        if dist(p, a) <= 0.5f64
                                            || dist(p, b) <= 0.5f64
                                            || dist(p, closest(p, a, b)) > 0.5f64
                                            || dist(q, p)
                                                > 8.0f64
                                                    * fmax(
                                                        num(w, c"thickness".as_ptr().cast_mut()),
                                                        num(
                                                            host0,
                                                            c"thickness".as_ptr().cast_mut(),
                                                        ),
                                                    )
                                                    + 0.75f64
                                        {
                                            {
                                                end += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        {
                                            let mut side: i32 = 1;
                                            while side >= (-1i32) {
                                                {
                                                    let ref_: *mut Json =
                                                        dim_wall_end(w, end, side);
                                                    let mut x: V = zeroed::<V>();
                                                    if ((dim_resolve(
                                                        (*f).p,
                                                        (*f).level,
                                                        ref_,
                                                        null_mut::<V>(),
                                                        &raw mut x,
                                                    )
                                                        as i32)
                                                        != 0
                                                        && dist(q, x) < 0.75f64)
                                                    {
                                                        drop(fallback);
                                                        return ref_;
                                                    }
                                                    drop(ref_);
                                                }
                                                side -= 2;
                                            }
                                        }
                                    }
                                    end += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return fallback;
}

unsafe fn room_run(f: *mut DimFloor, r: *mut Room, first: i32, count0: i32, prior: i32) {
    let a: V = *(*r).p.offset(first as isize);
    let b: V = *(*r).p.offset(((first + count0) % (*r).n) as isize);
    if dist(a, b) < 24.0f64 {
        return;
    }
    let dir: V = unit(sub(b, a));
    let u: V = positive_axis(dir);
    let mut inward: V = perp(dir);
    let mid: V = mul(add(a, b), 0.5f64);
    if !inside(add(mid, inward), (*r).p, (*r).n) {
        inward = mul(inward, -1i32 as f64);
    }
    let mut depth: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*r).n {
            depth = fmax(depth, dot(sub(*(*r).p.offset(i as isize), a), inward));
            i += 1;
        }
    }
    let offset: f64 = number((*f).style, c"roomOffset".as_ptr().cast_mut(), 18.0f64);
    let mut off: f64 = fmin(offset, depth * 0.25f64);
    let size: f64 = number((*f).style, c"textSize".as_ptr().cast_mut(), 6.0f64);
    let outside: bool = is(
        (*f).style,
        c"roomLinePos".as_ptr().cast_mut(),
        c"outside".as_ptr().cast_mut(),
    );
    let name: *mut i8 = text((*r).tag, c"name".as_ptr().cast_mut());
    let hw: f64 = fmax(15.0f64 * 3.6f64, (strlen(name) as f64) * 5.4f64) * 0.5f64 + 2.0f64;
    let hh: f64 = ((if (*name as i32) != 0 { 21 } else { 12 }) as f64) * 0.675f64 + 1.0f64;
    let along0: f64 = fabs(u.x) * hw + fabs(u.y) * hh;
    let across: f64 = fabs(inward.x) * hw + fabs(inward.y) * hh;
    if !outside && fabs(dot(sub((*r).label, mid), u)) < dist(a, b) * 0.5f64 + along0 {
        let avail: f64 = dot(sub((*r).label, a), inward) - across - 3.0f64;
        off = fmin(off, fmax(size * 1.5f64, avail));
    }
    let line: V = add(
        a,
        mul(
            inward,
            if (outside as i32) != 0 {
                (-offset)
            } else {
                off
            },
        ),
    );
    let mut hits: DimHits = zeroed::<DimHits>();
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let k: i32 = *(*r).edges.offset(((first + i) % (*r).n) as isize);
                let side: i32 = if (k & 1) != 0 { (-1i32) } else { 1 };
                let e: Stretch = *(*f).f.edge.offset((k / 2) as isize);
                if i == 0 {
                    dim_hit(&raw mut hits, a, room_ref(f, r, first, count0, a), false);
                }
                if i == count0 - 1 {
                    dim_hit(&raw mut hits, b, room_ref(f, r, first, count0, b), false);
                }
                dimension_opening_marks(f, &raw mut hits, e, side);
            }
            i += 1;
        }
    }
    dim_sort_auto(&raw mut hits, line, u);
    if hits.limited {
        (*f).limited = true;
    }
    if hits.n >= 2 && !duplicate_room_row(f, prior, &raw mut hits, u) {
        let d: *mut Json = dim_from_hits(
            (*f).level,
            hits.hits,
            hits.n,
            u,
            line,
            c"auto-room".as_ptr().cast_mut(),
            false,
            false,
        );
        setpt(d, c"autoAt".as_ptr().cast_mut(), (*r).label);
        let mut buf: [i8; 256] = [0; 256];
        format_utf8!(
            ((&raw mut buf) as *mut i8),
            size_of::<[i8; 256]>(),
            c"auto:%.200s:%.0f,%.0f".as_ptr().cast_mut(),
            (*f).level,
            floor((((*r).label).x + 0.5f64)),
            floor((((*r).label).y + 0.5f64))
        );
        setstr(
            d,
            c"autoRoom".as_ptr().cast_mut(),
            if (*id((*r).tag) as i32) != 0 {
                id((*r).tag)
            } else {
                (&raw mut buf as *mut i8)
            },
        );
        if !is(
            (*f).style,
            c"textPos".as_ptr().cast_mut(),
            c"centered".as_ptr().cast_mut(),
        ) {
            let up: V = mul(
                perp(u),
                ((if fabs(u.x) < 1e-09f64 { 1 } else { (-1i32) }) as f64),
            );
            setstr(
                d,
                c"textPos".as_ptr().cast_mut(),
                if dot(up, inward) < 0.0f64 {
                    c"above".as_ptr().cast_mut()
                } else {
                    c"below".as_ptr().cast_mut()
                },
            );
        }
        add_row(f, d);
    }
    free_dim_hits(&raw mut hits);
}

unsafe fn room_rows(f: *mut DimFloor, r: *mut Room) {
    if (*r).n < 3 {
        return;
    }
    let prior: i32 = count((*f).rows);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*r).n && !(*f).limited {
            {
                let a: V = *(*r).p.offset(i as isize);
                let u: V = unit(sub(*(*r).p.offset(((i + 1) % (*r).n) as isize), a));
                let before: V = unit(sub(
                    a,
                    *(*r).p.offset((((i + (*r).n) - 1) % (*r).n) as isize),
                ));
                if dot(u, before) > 0.999999f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut n: i32 = 1;
                'cycle2: while n < (*r).n {
                    let d: V = sub(
                        *(*r).p.offset(((i + n + 1) % (*r).n) as isize),
                        *(*r).p.offset(((i + n) % (*r).n) as isize),
                    );
                    if dot(u, unit(d)) <= 0.999999f64 {
                        break 'cycle2;
                    }
                    n += 1;
                }
                room_run(f, r, i, n, prior);
                i += n - 1;
            }
            i += 1;
        }
    }
}

unsafe fn requested_rooms(fac: *mut Faces, where_: *mut Json) -> *mut bool {
    if where_.is_null() || (*fac).n == 0 {
        return null_mut::<bool>();
    }
    let active: *mut bool = (resize(
        null_mut::<c_void>(),
        (((*fac).n as usize) * size_of::<bool>()),
    ) as *mut bool);
    memset(
        active as *mut c_void,
        0,
        (((*fac).n as usize) * size_of::<bool>()),
    );
    {
        let mut i: i32 = 0;
        while i < count(where_) {
            {
                let q: *mut Json = at(where_, i);
                let tag: *mut i8 = text(q, c"room".as_ptr().cast_mut());
                let mut n: i32 = -1i32;
                if (*tag) != 0 {
                    {
                        let mut k: i32 = 0;
                        'cycle2: while k < (*fac).n {
                            if strcmp(id((*(*fac).room.offset(k as isize)).tag), tag) == 0 {
                                n = k;
                                break 'cycle2;
                            }
                            k += 1;
                        }
                    }
                }
                if n < 0 {
                    n = room_at(fac, xy(q));
                }
                if n >= 0 {
                    (*active.offset(n as isize)) = true;
                }
            }
            i += 1;
        }
    }
    return active;
}

unsafe fn room_target(d: *mut Json, where_: *mut Json, generated: *mut Json) -> bool {
    if !get(generated, text(d, c"autoRoom".as_ptr().cast_mut())).is_null() {
        return true;
    }
    if !get(d, c"autoAt".as_ptr().cast_mut()).is_null() {
        {
            let mut i: i32 = 0;
            while i < count(where_) {
                if dist(xy(at(where_, i)), pt(d, c"autoAt".as_ptr().cast_mut())) < 1.0f64 {
                    return true;
                }
                i += 1;
            }
        }
    }
    return false;
}

unsafe fn signature(p: *mut Json, level: *mut i8, rooms: bool, key: *mut i8, stamp: *mut i8) {
    format_utf8!(
        key,
        (256usize),
        c"%.240s:%s".as_ptr().cast_mut(),
        level,
        (if ((rooms as i32) != 0) {
            c"room".as_ptr().cast_mut()
        } else {
            c"ext".as_ptr().cast_mut()
        })
    );
    let mut sets: [*mut i8; 4] = [
        c"walls".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
    ];
    let mut fields: [*mut i8; 13] = [
        c"id".as_ptr().cast_mut(),
        c"a".as_ptr().cast_mut(),
        c"b".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"noRoomDef".as_ptr().cast_mut(),
        c"kind".as_ptr().cast_mut(),
        c"wallId".as_ptr().cast_mut(),
        c"offset".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"pts".as_ptr().cast_mut(),
        c"name".as_ptr().cast_mut(),
        c"type".as_ptr().cast_mut(),
        c"at".as_ptr().cast_mut(),
    ];
    let mut h: u64 = 0u64;
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let list: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(j as isize));
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(list) {
                        {
                            let o: *mut Json = at(list, i);
                            if !is(
                                if j == 1 { host(p, o) } else { o },
                                c"levelId".as_ptr().cast_mut(),
                                level,
                            ) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut k: i32 = 0;
                                while (k
                                    < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32))
                                {
                                    h = json_stamp(
                                        h,
                                        get(
                                            o,
                                            *(&raw mut fields as *mut *mut i8).offset(k as isize),
                                        ),
                                    );
                                    k += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    let s: *mut Json = get(settings(p), c"dimStyle".as_ptr().cast_mut());
    let mut options: [*mut i8; 11] = [
        c"firstOffset".as_ptr().cast_mut(),
        c"separation".as_ptr().cast_mut(),
        c"extReach".as_ptr().cast_mut(),
        c"overall".as_ptr().cast_mut(),
        c"inner".as_ptr().cast_mut(),
        c"minArea".as_ptr().cast_mut(),
        c"roomOffset".as_ptr().cast_mut(),
        c"roomLinePos".as_ptr().cast_mut(),
        c"roomMinArea".as_ptr().cast_mut(),
        c"textSize".as_ptr().cast_mut(),
        c"textPos".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 11]>() / size_of::<*mut i8>()) as i32)) {
            h = json_stamp(
                h,
                get(s, *(&raw mut options as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    h = json_stamp(
        h,
        property(
            s,
            if (rooms as i32) != 0 {
                c"locate.autoRoom".as_ptr().cast_mut()
            } else {
                c"locate.autoExterior".as_ptr().cast_mut()
            },
        ),
    );
    snprintf(stamp, 32usize, c"%llx".as_ptr().cast_mut(), h);
}

unsafe fn generate(
    p: *mut Json,
    level: *mut i8,
    rooms: bool,
    where_: *mut Json,
    replace_all: bool,
) -> i32 {
    if find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null() {
        return -1i32;
    }
    let rings: *mut Json = (if (rooms as i32) != 0 {
        null_mut::<Json>()
    } else {
        node(ARRAY)
    });
    let mut f: DimFloor = DimFloor {
        p: p,
        style: dim_defaults(p),
        rows: node(ARRAY),
        level: level,
        f: detect_boundaries(p, level, rings),
        ..zeroed()
    };
    f.loc = property(
        f.style,
        if (rooms as i32) != 0 {
            c"locate.autoRoom".as_ptr().cast_mut()
        } else {
            c"locate.autoExterior".as_ptr().cast_mut()
        },
    );
    f.limited = f.f.limited;
    if rooms {
        let active: *mut bool = requested_rooms(&raw mut f.f, where_);
        {
            let mut i: i32 = 0;
            'cycle1: while i < f.f.n && !f.limited {
                {
                    let r: *mut Room = f.f.room.offset(i as isize);
                    if ((if !active.is_null() {
                        (!(*active.offset(i as isize)) as i32)
                    } else {
                        (((*r).area
                            < number(f.style, c"roomMinArea".as_ptr().cast_mut(), 2880.0f64))
                            as i32)
                    }) != 0)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    room_rows(&raw mut f, r);
                }
                i += 1;
            }
        }
        free(active as *mut c_void);
    } else {
        {
            let mut i: i32 = 0;
            while i < count(rings) {
                if !f.limited {
                    exterior_polygon(&raw mut f, at(rings, i));
                }
                i += 1;
            }
        }
        drop(rings);
    }
    let n: i32 = if (f.limited as i32) != 0 {
        (-1i32)
    } else {
        count(f.rows)
    };
    if !f.limited {
        let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
        let generated: *mut Json = (if (rooms as i32) != 0 && !replace_all {
            node(OBJECT)
        } else {
            null_mut::<Json>()
        });
        if !generated.is_null() {
            {
                let mut k: i32 = 0;
                while k < count(f.rows) {
                    setbool(
                        generated,
                        text(at(f.rows, k), c"autoRoom".as_ptr().cast_mut()),
                        true,
                    );
                    k += 1;
                }
            }
        }
        {
            let mut i: i32 = count(list) - 1;
            'cycle4: while i >= 0 {
                {
                    let d: *mut Json = at(list, i);
                    if !flag(d, c"auto".as_ptr().cast_mut())
                        || !is(d, c"levelId".as_ptr().cast_mut(), level)
                    {
                        {
                            i -= 1;
                            continue 'cycle4;
                        }
                    }
                    if rooms {
                        if !is(
                            d,
                            c"autoKind".as_ptr().cast_mut(),
                            c"room".as_ptr().cast_mut(),
                        ) && (((replace_all as i32) != 0 && !where_.is_null())
                            || !is(
                                d,
                                c"autoKind".as_ptr().cast_mut(),
                                c"interior".as_ptr().cast_mut(),
                            ))
                        {
                            {
                                i -= 1;
                                continue 'cycle4;
                            }
                        }
                        if !replace_all && !room_target(d, where_, generated) {
                            {
                                i -= 1;
                                continue 'cycle4;
                            }
                        }
                    } else if !is(
                        d,
                        c"autoKind".as_ptr().cast_mut(),
                        c"exterior".as_ptr().cast_mut(),
                    ) && !is(
                        d,
                        c"tool".as_ptr().cast_mut(),
                        c"auto-exterior".as_ptr().cast_mut(),
                    ) {
                        {
                            i -= 1;
                            continue 'cycle4;
                        }
                    }
                    clear_layer(p, d);
                    remove_at(list, i);
                }
                i -= 1;
            }
        }
        drop(generated);
        {
            let mut i: i32 = 0;
            while i < count(f.rows) {
                merge_fields(
                    create(p, c"dimensions".as_ptr().cast_mut(), level),
                    at(f.rows, i),
                );
                i += 1;
            }
        }
        let mut key: [i8; 256] = [0; 256];
        let mut stamp: [i8; 32] = [0; 32];
        signature(
            p,
            level,
            rooms,
            &raw mut key as *mut i8,
            &raw mut stamp as *mut i8,
        );
        setstr(
            ensure(settings(p), c"autoDimSig".as_ptr().cast_mut(), OBJECT),
            &raw mut key as *mut i8,
            &raw mut stamp as *mut i8,
        );
    }
    free_faces(&raw mut f.f);
    drop(f.rows);
    drop(f.style);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn auto_dimensions(
    p: *mut Json,
    level: *mut i8,
    rooms: bool,
    where_: *mut Json,
) -> i32 {
    return generate(p, level, rooms, where_, where_.is_null());
}

#[no_mangle]
pub unsafe extern "C" fn refresh_dimensions(p: *mut Json) {
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let s: *mut Json = get(settings(p), c"dimStyle".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let sig: *mut Json = get(settings(p), c"autoDimSig".as_ptr().cast_mut());
    if count(list) == 0 && count(sig) == 0 {
        return;
    }
    {
        let mut j: i32 = count(sig) - 1;
        while j >= 0 {
            {
                let field: *mut Json = at(sig, j);
                let mut keep: bool = false;
                if !(*field).key.is_null() {
                    {
                        let mut k: i32 = 0;
                        'cycle2: while k < count(levels) {
                            {
                                let mut key: [i8; 256] = [0; 256];
                                format_utf8!(
                                    ((&raw mut key) as *mut i8),
                                    size_of::<[i8; 256]>(),
                                    c"%.240s:".as_ptr().cast_mut(),
                                    id(at(levels, k))
                                );
                                if strncmp(
                                    (*field).key,
                                    &raw mut key as *mut i8,
                                    strlen(&raw mut key as *mut i8),
                                ) == 0
                                {
                                    keep = true;
                                    break 'cycle2;
                                }
                            }
                            k += 1;
                        }
                    }
                }
                if !keep {
                    remove_at(sig, j);
                }
            }
            j -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let level: *mut i8 = id(at(levels, i));
                {
                    let mut type_: i32 = 0;
                    'cycle4: while type_ < 2 {
                        {
                            if !option(
                                s,
                                if type_ != 0 {
                                    c"roomAutoRefresh".as_ptr().cast_mut()
                                } else {
                                    c"autoRefresh".as_ptr().cast_mut()
                                },
                                true,
                            ) {
                                {
                                    type_ += 1;
                                    continue 'cycle4;
                                }
                            }
                            let mut has: bool = false;
                            let points: *mut Json = if type_ != 0 {
                                node(ARRAY)
                            } else {
                                null_mut::<Json>()
                            };
                            {
                                let mut j: i32 = 0;
                                'cycle5: while j < count(list) {
                                    {
                                        let d: *mut Json = at(list, j);
                                        if !flag(d, c"auto".as_ptr().cast_mut())
                                            || !is(d, c"levelId".as_ptr().cast_mut(), level)
                                            || !is(
                                                d,
                                                c"autoKind".as_ptr().cast_mut(),
                                                if type_ != 0 {
                                                    c"room".as_ptr().cast_mut()
                                                } else {
                                                    c"exterior".as_ptr().cast_mut()
                                                },
                                            )
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        if type_ == 0 {
                                            has = true;
                                            break 'cycle5;
                                        }
                                        if get(d, c"autoAt".as_ptr().cast_mut()).is_null() {
                                            {
                                                j += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        has = true;
                                        let mut seen: bool = false;
                                        {
                                            let mut k: i32 = 0;
                                            'cycle6: while k < count(points) {
                                                if dist(
                                                    xy(at(points, k)),
                                                    pt(d, c"autoAt".as_ptr().cast_mut()),
                                                ) < 1.0f64
                                                {
                                                    seen = true;
                                                    break 'cycle6;
                                                }
                                                k += 1;
                                            }
                                        }
                                        if !seen && count(points) < MAX_AUTO_ROWS {
                                            let q: *mut Json = push(
                                                points,
                                                point(pt(d, c"autoAt".as_ptr().cast_mut())),
                                            );
                                            setstr(
                                                q,
                                                c"room".as_ptr().cast_mut(),
                                                text(d, c"autoRoom".as_ptr().cast_mut()),
                                            );
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            if has {
                                let mut key: [i8; 256] = [0; 256];
                                let mut stamp: [i8; 32] = [0; 32];
                                signature(
                                    p,
                                    level,
                                    type_ != 0,
                                    &raw mut key as *mut i8,
                                    &raw mut stamp as *mut i8,
                                );
                                if !is(
                                    get(settings(p), c"autoDimSig".as_ptr().cast_mut()),
                                    &raw mut key as *mut i8,
                                    &raw mut stamp as *mut i8,
                                ) {
                                    generate(p, level, type_ != 0, points, true);
                                }
                            }
                            drop(points);
                        }
                        type_ += 1;
                    }
                }
            }
            i += 1;
        }
    }
}
