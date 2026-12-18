use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Border {
    pub p: *mut V,
    pub wall: *mut *mut Json,
    pub fixed: *mut bool,
    pub n: i32,
}
unsafe fn new_border(n: i32) -> Border {
    let mut b: Border = zeroed::<Border>();
    if n < 3 || n > 1024 * 2 {
        return b;
    }
    b.n = n;
    b.p = (resize(null_mut::<c_void>(), (size_of::<V>() * (n as usize))) as *mut V);
    b.wall = (resize(
        null_mut::<c_void>(),
        (size_of::<*mut Json>() * (n as usize)),
    ) as *mut *mut Json);
    b.fixed = (resize(null_mut::<c_void>(), (size_of::<bool>() * (n as usize))) as *mut bool);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*b.wall.offset(i as isize)) = null_mut::<Json>();
                (*b.fixed.offset(i as isize)) = false;
            }
            i += 1;
        }
    }
    return b;
}

unsafe fn free_border(b: *mut Border) {
    free((*b).p as *mut c_void);
    free((*b).wall as *mut c_void);
    free((*b).fixed as *mut c_void);
    (*b) = zeroed::<Border>();
}

#[no_mangle]
pub unsafe extern "C" fn free_deck(d: *mut Deck) {
    free((*d).outline as *mut c_void);
    free((*d).parts as *mut c_void);
    free((*d).rails.runs as *mut c_void);
    (*d) = zeroed::<Deck>();
}

unsafe fn supporting(w: *mut Json) -> bool {
    return !w.is_null()
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        );
}

#[no_mangle]
pub unsafe extern "C" fn is_platform(p: *mut Json, tag: *mut Json) -> bool {
    if tag.is_null() {
        return false;
    }
    let fn_: *mut i8 = room_function(app.lib, p, tag);
    return strcmp(fn_, c"deck".as_ptr().cast_mut()) == 0
        || ((is(tag, c"levelId".as_ptr().cast_mut(), id(site_floor(p))) as i32) != 0
            && strcmp(fn_, c"porch".as_ptr().cast_mut()) == 0);
}

#[no_mangle]
pub unsafe extern "C" fn platform_height(p: *mut Json, tag: *mut Json) -> f64 {
    return number(
        get(tag, c"deck".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
        if strcmp(room_function(app.lib, p, tag), c"deck".as_ptr().cast_mut()) == 0 {
            (-7.5f64)
        } else {
            (-1i32 as f64)
        },
    );
}

unsafe fn default_surface(kind: *mut i8) -> *mut i8 {
    return if strcmp(kind, c"patio".as_ptr().cast_mut()) == 0 {
        c"concrete-broom".as_ptr().cast_mut()
    } else {
        (if strcmp(kind, c"porch".as_ptr().cast_mut()) == 0 {
            c"decking-composite-gray".as_ptr().cast_mut()
        } else {
            c"decking-composite-brown".as_ptr().cast_mut()
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn deck_base_material(o: *mut Json) -> *mut i8 {
    return default_surface(text(o, c"kind".as_ptr().cast_mut()));
}

unsafe fn masonry(mat: *mut i8) -> bool {
    let mut names: [*mut i8; 6] = [
        c"pavers".as_ptr().cast_mut(),
        c"flagstone".as_ptr().cast_mut(),
        c"stone".as_ptr().cast_mut(),
        c"tile".as_ptr().cast_mut(),
        c"brick".as_ptr().cast_mut(),
        c"slate".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if strncmp(
                mat,
                *(&raw mut names as *mut *mut i8).offset(i as isize),
                strlen(*(&raw mut names as *mut *mut i8).offset(i as isize)),
            ) == 0
            {
                return true;
            }
            i += 1;
        }
    }
    return (strstr(mat, c"concrete".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut i8));
}

unsafe fn joist_depth(name: *mut i8) -> f64 {
    return if strcmp(name, c"2x6".as_ptr().cast_mut()) == 0 {
        5.5f64
    } else {
        (if strcmp(name, c"2x10".as_ptr().cast_mut()) == 0 {
            9.25f64
        } else {
            (if strcmp(name, c"2x12".as_ptr().cast_mut()) == 0 {
                11.25f64
            } else {
                7.25f64
            })
        })
    };
}

unsafe fn house_offset(walls: *mut Json, level: *mut i8, a: V, b: V, host0: *mut *mut Json) -> f64 {
    let u: V = unit(sub(b, a));
    let len: f64 = dist(a, b);
    let mut best: f64 = fmin(12.0f64, len * 0.25f64);
    let mut result: f64 = 0.0f64;
    (*host0) = null_mut::<Json>();
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(walls) {
            {
                let w: *mut Json = at(walls, j);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || !supporting(w)
                    || fabs(cross(u, unit(vec(w)))) > 0.02f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let d: f64 = cross(u, sub(pt(w, c"a".as_ptr().cast_mut()), a));
                if fabs(d) > 0.5f64
                    && (d > 0.0f64
                        || fabs(d + num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64) > 1.5f64)
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let s: f64 = dot(sub(pt(w, c"a".as_ptr().cast_mut()), a), u);
                let t: f64 = dot(sub(pt(w, c"b".as_ptr().cast_mut()), a), u);
                let overlap: f64 = fmin(len, fmax(s, t)) - fmax(0.0f64, fmin(s, t));
                if overlap > best {
                    best = overlap;
                    result = d;
                    (*host0) = w;
                }
            }
            j += 1;
        }
    }
    return result;
}

unsafe fn intersection(a: V, dir: V, b: V, axis: V) -> V {
    let det: f64 = cross(dir, axis);
    if fabs(det) < 1e-07f64 {
        return b;
    }
    let p: V = add(a, mul(dir, cross(sub(b, a), axis) / det));
    return if dist(p, b) > fmax(144.0f64, 10.0f64 * dist(a, b)) {
        b
    } else {
        p
    };
}

/* Keep edge ownership as the offset changes across a tee. Parallel edges
with unlike offsets need a short return at their junction. */

unsafe fn move_border(b: Border, offsets: *mut f64, jogs: bool) -> Border {
    let n: i32 = b.n;
    let mut out: Border = new_border(if (jogs as i32) != 0 { (2 * n) } else { n });
    if out.n == 0 {
        return out;
    }
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let prev: i32 = ((i + n) - 1) % n;
                let u: V = unit(sub(*b.p.offset(i as isize), *b.p.offset(prev as isize)));
                let axis: V = unit(sub(
                    *b.p.offset(((i + 1) % n) as isize),
                    *b.p.offset(i as isize),
                ));
                let a: V = add(
                    *b.p.offset(i as isize),
                    mul(perp(u), *offsets.offset(prev as isize)),
                );
                let v0: V = add(
                    *b.p.offset(i as isize),
                    mul(perp(axis), *offsets.offset(i as isize)),
                );
                if ((jogs as i32) != 0 && fabs(cross(u, axis)) < 1e-05f64 && dist(a, v0) > 0.01f64)
                {
                    (*out.p.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                }
                (*out.p.offset(m as isize)) = intersection(a, u, v0, axis);
                (*out.fixed.offset(m as isize)) = *b.fixed.offset(i as isize);
                (*out.wall.offset(m as isize)) = *b.wall.offset(i as isize);
                m += 1;
            }
            i += 1;
        }
    }
    out.n = m;
    return out;
}

unsafe fn inset(b: Border, open: f64, house: f64) -> Border {
    if b.n == 0 {
        return zeroed::<Border>();
    }
    let offsets: *mut f64 =
        (resize(null_mut::<c_void>(), ((b.n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < b.n {
            (*offsets.offset(i as isize)) = if (*b.fixed.offset(i as isize) as i32) != 0 {
                house
            } else {
                open
            };
            i += 1;
        }
    }
    let result: Border = move_border(b, offsets, false);
    free(offsets as *mut c_void);
    return result;
}

unsafe fn platform_border(faces: *mut Faces, index: i32) -> Border {
    let r: Room = *(*faces).room.offset(index as isize);
    if r.n > 1024 || r.edges.is_null() {
        return zeroed::<Border>();
    }
    let mut b: Border = new_border(r.n);
    let offsets: *mut f64 =
        (resize(null_mut::<c_void>(), ((b.n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut j: i32 = 0;
        while j < b.n {
            {
                let k: i32 = *r.edges.offset(j as isize);
                let s: Stretch = *(*faces).edge.offset((k / 2) as isize);
                let w: *mut Json = s.wall;
                (*b.p.offset(j as isize)) = if (k & 1) != 0 { s.b } else { s.a };
                (*b.wall.offset(j as isize)) = w;
                (*b.fixed.offset(j as isize)) = supporting(w);
                (*offsets.offset(j as isize)) = if (is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    0.0f64
                } else {
                    ((if (*b.fixed.offset(j as isize) as i32) != 0 {
                        0.5f64
                    } else {
                        (-0.5f64)
                    }) * num(w, c"thickness".as_ptr().cast_mut()))
                };
            }
            j += 1;
        }
    }
    let out: Border = move_border(b, offsets, true);
    free(offsets as *mut c_void);
    free_border(&raw mut b);
    return out;
}

unsafe fn legacy_border(p: *mut Json, o: *mut Json) -> Border {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    if count(pts) > 1024 {
        return zeroed::<Border>();
    }
    let b: Border = new_border(count(pts));
    {
        let mut i: i32 = 0;
        while i < b.n {
            {
                let a: V = xy(at(pts, i));
                let x: V = xy(at(pts, (i + 1) % b.n));
                (*b.p.offset(i as isize)) = a;
                house_offset(
                    walls,
                    text(o, c"levelId".as_ptr().cast_mut()),
                    a,
                    x,
                    b.wall.offset(i as isize),
                );
                (*b.fixed.offset(i as isize)) =
                    ((*b.wall.offset(i as isize)) != (null_mut::<c_void>() as *mut Json));
            }
            i += 1;
        }
    }
    return b;
}

unsafe fn repair_deck(o: *mut Json) {
    let mut pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let steps: *mut Json = get(o, c"steps".as_ptr().cast_mut());
    if pts.is_null() || count(pts) > 1024 {
        return;
    }
    let mut edge: i32 = -1i32;
    let mut n: i32 = 0;
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((count(pts) as usize) * size_of::<V>()),
    ) as *mut V);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(pts) {
            {
                let x: V = xy(at(pts, i));
                if (n > 0 && dist(*q.offset((n - 1) as isize), x) <= 0.25f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !steps.is_null() && num(steps, c"edge".as_ptr().cast_mut()) == (i as f64) {
                    edge = n;
                }
                (*q.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = x;
            }
            i += 1;
        }
    }
    while (n > 1 && dist(*q.offset(0isize), *q.offset((n - 1) as isize)) <= 0.25f64) {
        n -= 1;
    }
    let reverse: bool = ring_area(q, n) < 0.0f64;
    if n != count(pts) || (reverse as i32) != 0 {
        pts = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut j: i32 = 0;
            while j < n {
                setxy(
                    push(pts, node(OBJECT)),
                    *q.offset(
                        (if (reverse as i32) != 0 {
                            (n - 1 - j)
                        } else {
                            j
                        }) as isize,
                    ),
                );
                j += 1;
            }
        }
    }
    if !steps.is_null() && (*steps).kind == OBJECT {
        if edge < 0 || edge >= n || n < 3 {
            unset(o, c"steps".as_ptr().cast_mut());
        } else {
            setnum(
                steps,
                c"edge".as_ptr().cast_mut(),
                (if (reverse as i32) != 0 {
                    ((2 * n - 2 - edge) % n)
                } else {
                    edge
                }) as f64,
            );
            let position: f64 = clamp(
                number(steps, c"at".as_ptr().cast_mut(), 0.5f64),
                0.0f64,
                1.0f64,
            );
            setnum(
                steps,
                c"at".as_ptr().cast_mut(),
                if (reverse as i32) != 0 {
                    (1.0f64 - position)
                } else {
                    position
                },
            );
        }
    }
    free(q as *mut c_void);
}

unsafe fn deck_boundary(faces: *mut Faces, r: *mut Room) -> bool {
    {
        let mut j: i32 = 0;
        while j < (*r).n {
            if is(
                (*(*faces)
                    .edge
                    .offset(((*(*r).edges.offset(j as isize)) / 2) as isize))
                .wall,
                c"kind".as_ptr().cast_mut(),
                c"deck-railing".as_ptr().cast_mut(),
            ) {
                return true;
            }
            j += 1;
        }
    }
    return false;
}

// Earlier Windows plans painted every platform through the decking slot.
// Keep the visible paint when moving it to the plan's floor or patio slot.

unsafe fn upgrade_paint(p: *mut Json, o: *mut Json, slot: *mut i8) {
    let paint: *mut i8 = surface_override(p, o, c"decking".as_ptr().cast_mut());
    if (*paint as i32) != 0 && (assign_surface(p, o, slot, paint) as i32) != 0 {
        assign_surface(p, o, c"decking".as_ptr().cast_mut(), null_mut::<i8>());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_decks(p: *mut Json, loading: bool) {
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = count(decks) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(decks, i);
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                    if !loading {
                        erase(p, o);
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
                }
                if !is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut())
                    && !is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut())
                    && !is(o, c"kind".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut())
                {
                    setstr(o, c"kind".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut());
                }
                if (loading as i32) != 0
                    && (is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut()) as i32)
                        != 0
                {
                    upgrade_paint(p, o, c"surface".as_ptr().cast_mut());
                }
                repair_deck(o);
                if count(get(o, c"pts".as_ptr().cast_mut())) < 3 {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    if loading {
        {
            let mut i: i32 = count(tags) - 1;
            'cycle2: while i >= 0 {
                {
                    let t: *mut Json = at(tags, i);
                    if is_platform(p, t) {
                        upgrade_paint(p, t, c"floor".as_ptr().cast_mut());
                    }
                    if !is(t, c"type".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut())
                        || (*text(t, c"name".as_ptr().cast_mut()) as i32) != 0
                    {
                        {
                            i -= 1;
                            continue 'cycle2;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < i {
                            {
                                let other: *mut Json = at(tags, j);
                                let a: V = pt(t, c"at".as_ptr().cast_mut());
                                let b: V = pt(other, c"at".as_ptr().cast_mut());
                                if (is(
                                    other,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(t, c"levelId".as_ptr().cast_mut()),
                                ) as i32)
                                    != 0
                                    && round(a.x * 100.0f64) == round(b.x * 100.0f64)
                                    && round(a.y * 100.0f64) == round(b.y * 100.0f64)
                                {
                                    erase(p, t);
                                    break 'cycle3;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                i -= 1;
            }
        }
    }
    {
        let mut k: i32 = 0;
        'cycle4: while k < count(levels) {
            {
                let l: *mut Json = at(levels, k);
                let mut rail: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < count(walls) {
                        if (is(
                            at(walls, i),
                            c"kind".as_ptr().cast_mut(),
                            c"deck-railing".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            && (is(at(walls, i), c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                        {
                            rail = true;
                            break 'cycle5;
                        }
                        i += 1;
                    }
                }
                if !rail {
                    {
                        k += 1;
                        continue 'cycle4;
                    }
                }
                let mut f: Faces = detect(p, id(l));
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < f.n {
                        {
                            let r: *mut Room = f.room.offset(j as isize);
                            let mut t: *mut Json = (*r).tag;
                            if ((*text(t, c"type".as_ptr().cast_mut()) as i32) != 0
                                && !is(
                                    t,
                                    c"type".as_ptr().cast_mut(),
                                    c"unspecified".as_ptr().cast_mut(),
                                ))
                                || !deck_boundary(&raw mut f, r)
                            {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            if t.is_null() {
                                if (*r).area < 144.0f64 || room_at(&raw mut f, (*r).label) != j {
                                    {
                                        j += 1;
                                        continue 'cycle6;
                                    }
                                }
                                let mut duplicate: bool = false;
                                {
                                    let mut i: i32 = 0;
                                    'cycle7: while i < count(tags) {
                                        if ((is(at(tags, i), c"levelId".as_ptr().cast_mut(), id(l))
                                            as i32)
                                            != 0
                                            && dist(
                                                pt(at(tags, i), c"at".as_ptr().cast_mut()),
                                                (*r).label,
                                            ) < 0.5f64)
                                        {
                                            duplicate = true;
                                            break 'cycle7;
                                        }
                                        i += 1;
                                    }
                                }
                                if duplicate {
                                    {
                                        j += 1;
                                        continue 'cycle6;
                                    }
                                }
                                t = create(p, c"roomTags".as_ptr().cast_mut(), id(l));
                                setpt(t, c"at".as_ptr().cast_mut(), (*r).label);
                            }
                            setstr(t, c"type".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut());
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            k += 1;
        }
    }
}

unsafe fn add_part(
    d: *mut Deck,
    type_: i32,
    q: *mut V,
    top: f64,
    depth: f64,
    len: f64,
    slope: f64,
) {
    if (*d).used >= 32768 {
        (*d).limited = true;
        return;
    }
    if (*d).cap == (*d).used {
        (*d).cap = if (*d).cap != 0 { (2 * (*d).cap) } else { 32 };
        (*d).parts = (resize(
            (*d).parts as *mut c_void,
            (((*d).cap as usize) * size_of::<DeckPart>()),
        ) as *mut DeckPart);
    }
    let part: *mut DeckPart = (*d).parts.offset({
        let place = &raw mut (*d).used;
        let old = *place;
        *place += 1;
        old
    } as isize);
    memcpy(
        (&raw mut (*part).q as *mut V) as *mut c_void,
        q as *mut c_void,
        4usize * size_of::<V>(),
    );
    (*part).z = top;
    (*part).depth = depth;
    (*part).length = len;
    (*part).type_ = type_;
    (*part).slope = slope;
    *(&raw mut (*d).counts as *mut i32).offset(type_ as isize) += 1;
    *(&raw mut (*d).lengths as *mut f64).offset(type_ as isize) += len;
}

unsafe fn plank(
    d: *mut Deck,
    type_: i32,
    a: V,
    b: V,
    width: f64,
    top: f64,
    depth: f64,
    slope: f64,
) {
    if dist(a, b) < 0.01f64 || width <= 0.0f64 {
        return;
    }
    let off: V = mul(perp(unit(sub(b, a))), width * 0.5f64);
    let mut q: [V; 4] = [sub(a, off), sub(b, off), add(b, off), add(a, off)];
    add_part(
        d,
        type_,
        &raw mut q as *mut V,
        top,
        depth,
        dist(a, b),
        slope,
    );
}

unsafe fn pier(d: *mut Deck, kind: i32, p: V, u: V, size: f64, bottom: f64, top: f64) {
    if top - bottom <= 0.01f64 {
        return;
    }
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    footprint(p, atan2(u.y, u.x), size, size, &raw mut q as *mut V);
    add_part(
        d,
        kind,
        &raw mut q as *mut V,
        top,
        top - bottom,
        top - bottom,
        0.0f64,
    );
}

unsafe fn local_at(u: V, axis: V, s: f64, t: f64) -> V {
    return add(mul(u, s), mul(axis, t));
}

unsafe fn extent(b: Border, u: V) -> Range1 {
    let mut r: Range1 = Range1 {
        lo: f64::INFINITY,
        hi: -(1e+300f64 as f32) as f64,
    };
    {
        let mut i: i32 = 0;
        while i < b.n {
            {
                let x: f64 = dot(*b.p.offset(i as isize), u);
                r.lo = fmin(r.lo, x);
                r.hi = fmax(r.hi, x);
            }
            i += 1;
        }
    }
    return r;
}

unsafe extern "C" fn scalar_compare(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

/* Lines through a concave outline can cross several bays. Half-open
endpoints keep a vertex on the scan line from being counted twice. */

#[no_mangle]
pub unsafe extern "C" fn line_intervals(
    q: *mut V,
    n: i32,
    u: V,
    axis: V,
    t: f64,
    out: *mut Range1,
    capacity: i32,
) -> i32 {
    if n < 3 || n > 8192 || capacity < 1 {
        return 0;
    }
    let mut small: [f64; 64] = [0.0; 64];
    let hits: *mut f64 = ((if (n <= ((size_of::<[f64; 64]>() / size_of::<f64>()) as i32)) {
        ((&raw mut small as *mut f64) as *mut c_void)
    } else {
        resize(null_mut::<c_void>(), (size_of::<f64>() * (n as usize)))
    }) as *mut f64);
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let a: V = *q.offset(i as isize);
                let b: V = *q.offset(((i + 1) % n) as isize);
                let start: f64 = dot(a, axis);
                let end: f64 = dot(b, axis);
                if ((start > t) as i32) == ((end > t) as i32) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*hits.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = dot(a, u) + ((t - start) / (end - start)) * dot(sub(b, a), u);
            }
            i += 1;
        }
    }
    qsort(
        hits as *mut c_void,
        m as usize,
        size_of::<f64>(),
        scalar_compare as *mut c_void,
    );
    let mut used: i32 = 0;
    {
        let mut i: i32 = 1;
        while i < m && used < capacity {
            if (*hits.offset(i as isize)) - (*hits.offset((i - 1) as isize)) > 0.001f64 {
                (*out.offset({
                    let place = &raw mut used;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Range1 {
                    lo: *hits.offset((i - 1) as isize),
                    hi: *hits.offset(i as isize),
                };
            }
            i += 2;
        }
    }
    if hits != (&raw mut small as *mut f64) {
        free(hits as *mut c_void);
    }
    return used;
}

unsafe fn board_direction(b: Border, cfg: *mut Json) -> V {
    if !get(cfg, c"boardAngle".as_ptr().cast_mut()).is_null()
        && (*get(cfg, c"boardAngle".as_ptr().cast_mut())).kind == NUMBER
    {
        return rotate(
            v(1.0f64, 0.0f64),
            (num(cfg, c"boardAngle".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64,
        );
    }
    let mut attached: bool = false;
    let mut best: f64 = 0.0f64;
    let mut u: V = v(1.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < b.n {
            {
                if (attached as i32) != 0 && !(*b.fixed.offset(i as isize)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let diff: V = sub(
                    *b.p.offset(((i + 1) % b.n) as isize),
                    *b.p.offset(i as isize),
                );
                let len: f64 = length(diff);
                if (!attached && (*b.fixed.offset(i as isize) as i32) != 0) || len > best + 1e-06f64
                {
                    attached = *b.fixed.offset(i as isize);
                    best = len;
                    u = unit(diff);
                }
            }
            i += 1;
        }
    }
    return (if u.x < (-1e-08f64) || (fabs(u.x) < 1e-08f64 && u.y < 0.0f64) {
        mul(u, -1i32 as f64)
    } else {
        u
    });
}

unsafe fn field_board(
    d: *mut Deck,
    lo: Range1,
    hi: Range1,
    ya: f64,
    yb: f64,
    spans: Range1,
    spacing: f64,
    limit: f64,
    row: i32,
) {
    let u: V = (*d).u;
    let axis: V = (*d).v;
    let left: f64 = fmin(lo.lo, hi.lo);
    let right: f64 = fmax(lo.hi, hi.hi);
    (*d).plank_length += (((lo.hi - lo.lo) + hi.hi) - hi.lo) * 0.5f64;
    let mut a: V = local_at(u, axis, lo.lo, ya);
    let mut b: V = local_at(u, axis, hi.lo, yb);
    if limit >= 24.0f64 && right - left > limit + 1e-06f64 {
        let mut x: f64 = left;
        let mut reach: f64 = limit * (1.0f64 - ((row % 3) as f64) / 3.0f64);
        'cycle1: while right - x > reach + 1e-06f64 && !(*d).limited {
            let mut cut: f64 = x + reach;
            let joist: f64 = spans.lo + floor(((cut - spans.lo) + 1e-06f64) / spacing) * spacing;
            if joist > spans.lo && joist < spans.hi - 3.0f64 && joist > x + 12.0f64 {
                cut = joist;
            }
            if cut <= fmax(lo.lo, hi.lo) + 1.0f64
                || cut >= fmin(lo.hi, hi.hi) - 1.0f64
                || cut >= right - 12.0f64
                || cut <= x + 0.1f64
            {
                break 'cycle1;
            }
            let mut q: [V; 4] = [
                a,
                local_at(u, axis, cut - 0.0625f64, ya),
                local_at(u, axis, cut - 0.0625f64, yb),
                b,
            ];
            add_part(
                d,
                DK_PLANK,
                &raw mut q as *mut V,
                (*d).top,
                1.0f64,
                dist(
                    *(&raw mut q as *mut V).offset(0isize),
                    *(&raw mut q as *mut V).offset(1isize),
                ),
                0.0f64,
            );
            plank(
                d,
                DK_JOINT,
                local_at(u, axis, cut, ya),
                local_at(u, axis, cut, yb),
                0.125f64,
                (*d).top,
                0.0f64,
                0.0f64,
            );
            a = local_at(u, axis, cut + 0.0625f64, ya);
            b = local_at(u, axis, cut + 0.0625f64, yb);
            x = cut;
            reach = limit;
        }
    }
    let mut q: [V; 4] = [
        a,
        local_at(u, axis, lo.hi, ya),
        local_at(u, axis, hi.hi, yb),
        b,
    ];
    add_part(
        d,
        DK_PLANK,
        &raw mut q as *mut V,
        (*d).top,
        1.0f64,
        dist(
            *(&raw mut q as *mut V).offset(0isize),
            *(&raw mut q as *mut V).offset(1isize),
        ),
        0.0f64,
    );
}

unsafe fn lay_boards(d: *mut Deck, b: Border, spans: Range1, spacing: f64) {
    let cfg: *mut Json = (*d).cfg;
    let borders: i32 = clamp(
        round(num(cfg, c"borderPlanks".as_ptr().cast_mut())),
        0.0f64,
        4.0f64,
    ) as i32;
    let no_house: bool = option(cfg, c"noBorderAgainstWalls".as_ptr().cast_mut(), true);
    let width: f64 = clamp(
        number(cfg, c"boardWidth".as_ptr().cast_mut(), 5.5f64),
        1.0f64,
        120.0f64,
    );
    let pitch: f64 = width
        + clamp(
            number(cfg, c"boardGap".as_ptr().cast_mut(), 0.25f64),
            0.0f64,
            6.0f64,
        );
    {
        let mut k: i32 = 0;
        while k < borders {
            {
                let mut outer: Border = inset(
                    b,
                    (k as f64) * pitch,
                    if (no_house as i32) != 0 {
                        0.0f64
                    } else {
                        ((k as f64) * pitch)
                    },
                );
                let mut inner: Border = inset(
                    b,
                    (k as f64) * pitch + width,
                    if (no_house as i32) != 0 {
                        0.0f64
                    } else {
                        ((k as f64) * pitch + width)
                    },
                );
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < b.n {
                        {
                            if (no_house as i32) != 0 && (*b.fixed.offset(i as isize) as i32) != 0 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let j: i32 = (i + 1) % b.n;
                            let mut q: [V; 4] = [
                                *outer.p.offset(i as isize),
                                *outer.p.offset(j as isize),
                                *inner.p.offset(j as isize),
                                *inner.p.offset(i as isize),
                            ];
                            let u: V = unit(sub(*b.p.offset(j as isize), *b.p.offset(i as isize)));
                            if (dot(
                                sub(
                                    *(&raw mut q as *mut V).offset(1isize),
                                    *(&raw mut q as *mut V).offset(0isize),
                                ),
                                u,
                            ) < 0.25f64
                                || dot(
                                    sub(
                                        *(&raw mut q as *mut V).offset(2isize),
                                        *(&raw mut q as *mut V).offset(3isize),
                                    ),
                                    u,
                                ) < 0.25f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let len: f64 = (dist(
                                *(&raw mut q as *mut V).offset(0isize),
                                *(&raw mut q as *mut V).offset(1isize),
                            ) + dist(
                                *(&raw mut q as *mut V).offset(2isize),
                                *(&raw mut q as *mut V).offset(3isize),
                            )) * 0.5f64;
                            add_part(
                                d,
                                DK_BORDER,
                                &raw mut q as *mut V,
                                (*d).top,
                                1.0f64,
                                len,
                                0.0f64,
                            );
                            (*d).plank_length += len;
                        }
                        i += 1;
                    }
                }
                free_border(&raw mut outer);
                free_border(&raw mut inner);
            }
            k += 1;
        }
    }
    let mut field0: Border = inset(
        b,
        (borders as f64) * pitch,
        if (no_house as i32) != 0 {
            0.0f64
        } else {
            ((borders as f64) * pitch)
        },
    );
    let mut valid: bool = ring_area(field0.p, field0.n) > 1.0f64;
    {
        let mut i: i32 = 0;
        while i < b.n && borders != 0 {
            {
                let j: i32 = (i + 1) % b.n;
                if (dot(
                    sub(*field0.p.offset(j as isize), *field0.p.offset(i as isize)),
                    unit(sub(*b.p.offset(j as isize), *b.p.offset(i as isize))),
                ) < 0.25f64)
                {
                    valid = false;
                }
            }
            i += 1;
        }
    }
    if !valid {
        free_border(&raw mut field0);
        return;
    }
    let rows: Range1 = extent(field0, (*d).v);
    let cap: i32 = b.n / 2 + 1;
    let a: *mut Range1 = (resize(
        null_mut::<c_void>(),
        (3usize * (cap as usize) * size_of::<Range1>()),
    ) as *mut Range1);
    let c: *mut Range1 = a.offset(cap as isize);
    let m: *mut Range1 = c.offset(cap as isize);
    let mut row: i32 = 0;
    let mut maxlen: f64 = num(cfg, c"maxPlankLength".as_ptr().cast_mut());
    if maxlen > 0.0f64 {
        maxlen = fmax(24.0f64, maxlen);
    }
    {
        let mut t: f64 = rows.lo;
        'cycle4: while t < rows.hi - 1e-06f64 && !(*d).limited {
            {
                if row >= 32768 || t + pitch <= t {
                    (*d).limited = true;
                    break 'cycle4;
                }
                let end: f64 = fmin(t + width, rows.hi);
                if end - t < 1.0f64 {
                    break 'cycle4;
                }
                let na: i32 = line_intervals(field0.p, b.n, (*d).u, (*d).v, t + 0.01f64, a, cap);
                let nc: i32 = line_intervals(field0.p, b.n, (*d).u, (*d).v, end - 0.01f64, c, cap);
                let nm: i32 =
                    line_intervals(field0.p, b.n, (*d).u, (*d).v, (end + t) * 0.5f64, m, cap);
                {
                    let mut j: i32 = 0;
                    while j < nm && !(*d).limited {
                        {
                            let match_: bool = na == nm && nc == nm;
                            field_board(
                                d,
                                if (match_ as i32) != 0 {
                                    (*a.offset(j as isize))
                                } else {
                                    (*m.offset(j as isize))
                                },
                                if (match_ as i32) != 0 {
                                    (*c.offset(j as isize))
                                } else {
                                    (*m.offset(j as isize))
                                },
                                t,
                                end,
                                spans,
                                spacing,
                                maxlen,
                                row,
                            );
                        }
                        j += 1;
                    }
                }
            }
            {
                t += pitch;
                row += 1
            };
        }
    }
    free(a as *mut c_void);
    free_border(&raw mut field0);
}

unsafe fn beam_supports(d: *mut Deck, a: V, b: V) {
    let bottom: f64 = (*d).beam_top - (*d).beam_depth;
    let footings: bool = option((*d).cfg, c"footings".as_ptr().cast_mut(), true);
    let posts: bool = (option((*d).cfg, c"posts".as_ptr().cast_mut(), true) as i32) != 0
        && bottom > (*d).grade + 3.0f64;
    if !footings && !posts {
        return;
    }
    let spacing: f64 = fmax(
        24.0f64,
        number((*d).cfg, c"postSpacing".as_ptr().cast_mut(), 72.0f64),
    );
    let len: f64 = dist(a, b);
    let offset: f64 = fmin(len * 0.5f64, (*d).post_width * 0.5f64 + 3.0f64);
    let span: f64 = len - 2.0f64 * offset;
    let n: i32 = clamp(ceil(span / spacing - 1e-09f64), 0.0f64, 4096.0f64) as i32;
    {
        let mut j: i32 = 0;
        'cycle1: while j <= n && !(*d).limited {
            {
                let x: V = add(
                    a,
                    mul(
                        (*d).u,
                        offset
                            + (if n != 0 {
                                ((span * (j as f64)) / (n as f64))
                            } else {
                                0.0f64
                            }),
                    ),
                );
                let mut exists: bool = false;
                {
                    let mut k: i32 = (*d).used - 1;
                    'cycle2: while k >= 0 {
                        {
                            let mut part: DeckPart = *(*d).parts.offset(k as isize);
                            if part.type_ == DK_JOIST || part.type_ == DK_RIM {
                                break 'cycle2;
                            }
                            if part.type_ != DK_FOOT && part.type_ != DK_POST {
                                {
                                    k -= 1;
                                    continue 'cycle2;
                                }
                            }
                            let point0: V = mul(
                                add(
                                    *(&raw mut part.q as *mut V).offset(0isize),
                                    *(&raw mut part.q as *mut V).offset(2isize),
                                ),
                                0.5f64,
                            );
                            if dot(sub(x, point0), (*d).v) > 6.0f64 {
                                break 'cycle2;
                            }
                            if dist(x, point0) < 6.0f64 {
                                exists = true;
                                break 'cycle2;
                            }
                        }
                        k -= 1;
                    }
                }
                if exists {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if footings {
                    pier(
                        d,
                        DK_FOOT,
                        x,
                        (*d).u,
                        16.0f64,
                        (*d).grade - 40.0f64,
                        (*d).grade + 2.0f64,
                    );
                }
                if posts {
                    pier(
                        d,
                        DK_POST,
                        x,
                        (*d).u,
                        (*d).post_width,
                        (*d).grade + 2.0f64,
                        bottom,
                    );
                }
            }
            j += 1;
        }
    }
}

unsafe fn platform_frame(d: *mut Deck, frame: Border) {
    let bounds0: Range1 = extent(frame, (*d).u);
    let cross0: Range1 = extent(frame, (*d).v);
    let cfg: *mut Json = (*d).cfg;
    let n: i32 = frame.n;
    let spacing: f64 = fmax(
        6.0f64,
        number(cfg, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
    );
    let beam_spacing: f64 = fmax(
        24.0f64,
        number(cfg, c"beamSpacing".as_ptr().cast_mut(), 96.0f64),
    );
    let mut attached: i32 = 0;
    let mut mean: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let a: V = *frame.p.offset(i as isize);
                let b: V = *frame.p.offset(((i + 1) % n) as isize);
                if dist(a, b) < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let inward: V = mul(perp(unit(sub(b, a))), 0.75f64);
                plank(
                    d,
                    if (*frame.fixed.offset(i as isize) as i32) != 0 {
                        DK_LEDGER
                    } else {
                        DK_RIM
                    },
                    add(a, inward),
                    add(b, inward),
                    1.5f64,
                    (*d).joist_top,
                    (*d).joist_depth,
                    0.0f64,
                );
                if *frame.fixed.offset(i as isize) {
                    mean += dot(mul(add(a, b), 0.5f64), (*d).v);
                    attached += 1;
                }
            }
            i += 1;
        }
    }
    let cap: i32 = n / 2 + 1;
    let spans: *mut Range1 =
        (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<Range1>())) as *mut Range1);
    let mut row: i32 = 0;
    {
        let mut x: f64 = bounds0.lo + spacing;
        'cycle2: while x < bounds0.hi - 3.0f64 && !(*d).limited {
            {
                if {
                    let place = &raw mut row;
                    let old = *place;
                    *place += 1;
                    old
                } >= 32768
                    || x + spacing <= x
                {
                    (*d).limited = true;
                    break 'cycle2;
                }
                let used: i32 = line_intervals(frame.p, n, (*d).v, (*d).u, x, spans, cap);
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < used {
                        {
                            if ((*spans.offset(j as isize)).hi - (*spans.offset(j as isize)).lo
                                < 4.0f64)
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = local_at(
                                (*d).u,
                                (*d).v,
                                x,
                                (*spans.offset(j as isize)).lo + 1.5f64,
                            );
                            let b: V = local_at(
                                (*d).u,
                                (*d).v,
                                x,
                                (*spans.offset(j as isize)).hi - 1.5f64,
                            );
                            plank(
                                d,
                                DK_JOIST,
                                a,
                                b,
                                1.5f64,
                                (*d).joist_top,
                                (*d).joist_depth,
                                0.0f64,
                            );
                        }
                        j += 1;
                    }
                }
            }
            x += spacing;
        }
    }
    if (option(cfg, c"beams".as_ptr().cast_mut(), true) as i32) != 0
        && (*d).beam_top - (*d).beam_depth > (*d).grade - 6.0f64
    {
        let inset0: f64 = fmin(
            clamp(
                number(cfg, c"beamEdgeOffset".as_ptr().cast_mut(), 12.0f64),
                0.0f64,
                48.0f64,
            ),
            (cross0.hi - cross0.lo) / 4.0f64,
        );
        let high: bool =
            attached != 0 && mean / (attached as f64) >= (cross0.lo + cross0.hi) * 0.5f64;
        let a: f64 = if attached != 0 {
            (if (high as i32) != 0 {
                cross0.hi
            } else {
                cross0.lo
            })
        } else {
            (cross0.lo + inset0)
        };
        let b: f64 = if (high as i32) != 0 {
            (cross0.lo + inset0)
        } else {
            (cross0.hi - inset0)
        };
        let nb: i32 = clamp(
            ceil(fabs(b - a) / beam_spacing - 1e-09f64),
            1.0f64,
            4096.0f64,
        ) as i32;
        {
            let mut k: i32 = if attached != 0 { 1 } else { 0 };
            while k <= nb && !(*d).limited {
                {
                    let t: f64 = a + ((b - a) * (k as f64)) / (nb as f64);
                    let used: i32 = line_intervals(frame.p, n, (*d).u, (*d).v, t, spans, cap);
                    {
                        let mut j: i32 = 0;
                        'cycle5: while j < used && !(*d).limited {
                            {
                                if ((*spans.offset(j as isize)).hi - (*spans.offset(j as isize)).lo
                                    < 12.0f64)
                                {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let x: V = local_at(
                                    (*d).u,
                                    (*d).v,
                                    (*spans.offset(j as isize)).lo + 0.75f64,
                                    t,
                                );
                                let y: V = local_at(
                                    (*d).u,
                                    (*d).v,
                                    (*spans.offset(j as isize)).hi - 0.75f64,
                                    t,
                                );
                                plank(
                                    d,
                                    DK_BEAM,
                                    x,
                                    y,
                                    1.5f64 * ((*d).plies as f64),
                                    (*d).beam_top,
                                    (*d).beam_depth,
                                    0.0f64,
                                );
                                beam_supports(d, x, y);
                            }
                            j += 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    free(spans as *mut c_void);
}

unsafe fn deck_steps(d: *mut Deck, a: V, b: V, out: V) {
    let h: f64 = (*d).top - (*d).grade;
    let width: f64 = dist(a, b);
    if width < 18.0f64 || h <= 3.0f64 {
        return;
    }
    let count0: i32 = clamp(ceil(h / 7.75f64 - 1e-09f64), 1.0f64, 512.0f64) as i32;
    let rise: f64 = h / (count0 as f64);
    let run0: f64 = (11 * (count0 - 1)) as f64;
    let gap: f64 = clamp(
        number((*d).cfg, c"boardGap".as_ptr().cast_mut(), 0.25f64),
        0.0f64,
        3.0f64,
    );
    let board: f64 = (11.0f64 - gap) * 0.5f64;
    let u: V = unit(sub(b, a));
    {
        let mut k: i32 = 1;
        while k < count0 {
            {
                let z: f64 = (*d).top - (k as f64) * rise;
                if (*d).slab {
                    let off: V = mul(out, ((k as f64) - 0.5f64) * 11.0f64);
                    plank(
                        d,
                        DK_STEP_BLOCK,
                        add(a, off),
                        add(b, off),
                        11.0f64,
                        z,
                        (z - (*d).grade) + 4.0f64,
                        0.0f64,
                    );
                } else {
                    {
                        let mut j: i32 = 0;
                        while j < 2 {
                            {
                                let pos: f64 = (((k - 1) * 11) as f64)
                                    + (j as f64) * (board + gap)
                                    + (board + (j as f64)) * 0.5f64;
                                let off: V = mul(out, pos);
                                plank(
                                    d,
                                    DK_STEP,
                                    add(a, off),
                                    add(b, off),
                                    board + (j as f64),
                                    z,
                                    1.0f64,
                                    0.0f64,
                                );
                            }
                            j += 1;
                        }
                    }
                }
            }
            k += 1;
        }
    }
    if !(*d).slab && count0 > 1 {
        {
            let mut i: i32 = 0;
            while i < (if width > 40.0f64 { 3 } else { 2 }) {
                {
                    let p: V = add(
                        a,
                        mul(
                            u,
                            if i == 0 {
                                1.5f64
                            } else {
                                (if i == 1 {
                                    (width - 1.5f64)
                                } else {
                                    (width * 0.5f64)
                                })
                            },
                        ),
                    );
                    plank(
                        d,
                        DK_STRINGER,
                        p,
                        add(p, mul(out, run0)),
                        1.5f64,
                        (*d).top - rise - 1.0f64,
                        7.25f64,
                        (-(run0 / 11.0f64)) * rise,
                    );
                }
                i += 1;
            }
        }
    }
    let shift: V = mul(out, run0 + 18.0f64);
    plank(
        d,
        DK_PAD,
        add(sub(a, mul(u, 6.0f64)), shift),
        add(add(b, mul(u, 6.0f64)), shift),
        36.0f64,
        (*d).grade + 0.5f64,
        4.5f64,
        0.0f64,
    );
}

unsafe fn stair_rails_to_grade(
    d: *mut Deck,
    owner: *mut Json,
    a: V,
    b: V,
    out: V,
    top: f64,
    height: f64,
    style: *mut i8,
    first: bool,
    last: bool,
) {
    let rise: f64 = top - (*d).grade;
    if rise <= 3.0f64 * 7.75f64 || dist(a, b) < 18.0f64 {
        return;
    }
    let steps: i32 = clamp(ceil(rise / 7.75f64 - 1e-09f64), 4.0f64, 512.0f64) as i32;
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let start: V = if i != 0 { b } else { a };
                let rail: RailRun = RailRun {
                    a: start,
                    b: add(start, mul(out, (((steps - 1) * 11) as f64) + 7.75f64)),
                    za: top,
                    zb: (*d).grade,
                    height: height,
                    step: rise / (steps as f64),
                    owner: owner,
                    style: style,
                    start: (if i != 0 {
                        (last as i32)
                    } else {
                        (first as i32)
                    }) != 0,
                    end: true,
                    ..zeroed()
                };
                rail_add(&raw mut (*d).rails, rail);
            }
            i += 1;
        }
    }
}

unsafe fn platform_edges(d: *mut Deck, b: Border, frame: Border, room: bool) {
    let cfg: *mut Json = (*d).cfg;
    let steps: *mut Json = get(cfg, c"steps".as_ptr().cast_mut());
    let railing: bool = !room && (option(cfg, c"railing".as_ptr().cast_mut(), true) as i32) != 0;
    let mut rails: Border = (if (railing as i32) != 0 {
        inset(b, 2.25f64, 2.25f64)
    } else {
        zeroed::<Border>()
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < b.n && !(*d).limited {
            {
                if *b.fixed.offset(i as isize) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let j: i32 = (i + 1) % b.n;
                let w: *mut Json = *b.wall.offset(i as isize);
                let a: V = *b.p.offset(i as isize);
                let x: V = *b.p.offset(j as isize);
                let u: V = unit(sub(x, a));
                let out: V = mul(perp(u), -1i32 as f64);
                let len: f64 = dist(a, x);
                let mut lo: f64 = 0.0f64;
                let mut hi: f64 = 0.0f64;
                if len < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*d).top - (*d).grade > 3.0f64 {
                    if !room
                        && !steps.is_null()
                        && (*steps).kind == OBJECT
                        && num(steps, c"edge".as_ptr().cast_mut()) == (i as f64)
                    {
                        let width: f64 = fmin(
                            number(steps, c"width".as_ptr().cast_mut(), 48.0f64),
                            len - 2.0f64,
                        );
                        let mid: f64 = clamp(
                            number(steps, c"at".as_ptr().cast_mut(), 0.5f64) * len,
                            width * 0.5f64,
                            len - width * 0.5f64,
                        );
                        lo = mid - width * 0.5f64;
                        hi = mid + width * 0.5f64;
                    } else if (room as i32) != 0
                        && (is(
                            w,
                            c"kind".as_ptr().cast_mut(),
                            c"deck-railing".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        && (is(
                            get(w, c"deckRail".as_ptr().cast_mut()),
                            c"edge".as_ptr().cast_mut(),
                            c"steps".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        let span0: f64 = dot(sub(pt(w, c"a".as_ptr().cast_mut()), a), u);
                        let span1: f64 = dot(sub(pt(w, c"b".as_ptr().cast_mut()), a), u);
                        lo = fmax(0.0f64, fmin(span0, span1)) + 2.25f64;
                        hi = fmin(len, fmax(span0, span1)) - 2.25f64;
                    }
                }
                let open: bool = hi - lo >= 18.0f64;
                if open {
                    let from: V = add(a, mul(u, lo));
                    let to: V = add(a, mul(u, hi));
                    deck_steps(d, from, to, out);
                    if railing {
                        let offset: V = mul(out, -2.25f64);
                        stair_rails_to_grade(
                            d,
                            (*d).owner,
                            add(from, offset),
                            add(to, offset),
                            out,
                            (*d).top,
                            number(cfg, c"railingHeight".as_ptr().cast_mut(), 36.0f64),
                            if (*text(cfg, c"railingStyle".as_ptr().cast_mut()) as i32) != 0 {
                                text(cfg, c"railingStyle".as_ptr().cast_mut())
                            } else {
                                c"balusters".as_ptr().cast_mut()
                            },
                            false,
                            false,
                        );
                    }
                }
                {
                    let mut k: i32 = 0;
                    while (k < (if (open as i32) != 0 { 2 } else { 1 })) {
                        {
                            let start: f64 = if k != 0 {
                                hi
                            } else {
                                (-(1e+300f64 as f32) as f64)
                            };
                            let end: f64 = if !open || k != 0 { f64::INFINITY } else { lo };
                            if railing {
                                let first: V = *rails.p.offset(i as isize);
                                let last: V = *rails.p.offset(j as isize);
                                let left: f64 = fmax(0.0f64, start - dot(sub(first, a), u));
                                let right: f64 = fmin(0.0f64, end - dot(sub(last, a), u));
                                let from: V = add(first, mul(u, left));
                                let to: V = add(last, mul(u, right));
                                if dot(sub(to, from), u) >= 4.0f64 {
                                    let r: RailRun = RailRun {
                                        a: from,
                                        b: to,
                                        za: (*d).top,
                                        zb: (*d).top,
                                        height: number(
                                            cfg,
                                            c"railingHeight".as_ptr().cast_mut(),
                                            36.0f64,
                                        ),
                                        owner: (*d).owner,
                                        style: if (*text(cfg, c"railingStyle".as_ptr().cast_mut())
                                            as i32)
                                            != 0
                                        {
                                            text(cfg, c"railingStyle".as_ptr().cast_mut())
                                        } else {
                                            c"balusters".as_ptr().cast_mut()
                                        },
                                        start: true,
                                        end: true,
                                        ..zeroed()
                                    };
                                    rail_add(&raw mut (*d).rails, r);
                                }
                            }
                            if (option(cfg, c"skirt".as_ptr().cast_mut(), (*d).porch) as i32) != 0
                                && !(*d).slab
                                && (*d).top - (*d).grade > 4.0f64
                            {
                                let first: V = *frame.p.offset(i as isize);
                                let last: V = *frame.p.offset(j as isize);
                                let from: V =
                                    add(first, mul(u, fmax(0.0f64, start - dot(sub(first, a), u))));
                                let to: V =
                                    add(last, mul(u, fmin(0.0f64, end - dot(sub(last, a), u))));
                                let top: f64 = (*d).joist_top - (*d).joist_depth - 0.5f64;
                                if dot(sub(to, from), u) >= 1.0f64 && top > (*d).grade - 1.0f64 {
                                    let off: V = mul(perp(u), -0.375f64);
                                    plank(
                                        d,
                                        DK_SKIRT,
                                        add(from, off),
                                        add(to, off),
                                        0.75f64,
                                        top,
                                        (top - (*d).grade) + 1.0f64,
                                        0.0f64,
                                    );
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_border(&raw mut rails);
}

// Elevated decks can cover part of the house. Remove posts and footings
// inside a lower room from both the rendered geometry and the takeoff.

unsafe fn clear_lower_rooms(d: *mut Deck, p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if l == (*d).level
                    || ((*(&raw mut (*d).counts as *mut i32).offset(DK_FOOT as isize)) == 0
                        && (*(&raw mut (*d).counts as *mut i32).offset(DK_POST as isize)) == 0)
                {
                    break 'cycle1;
                }
                if !is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut below: Faces = detect(p, id(l));
                let mut kept: i32 = 0;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*d).used {
                        {
                            let part: *mut DeckPart = (*d).parts.offset(j as isize);
                            if ((*part).type_ == DK_FOOT || (*part).type_ == DK_POST)
                                && room_at(
                                    &raw mut below,
                                    mul(
                                        add(
                                            *(&raw mut (*part).q as *mut V).offset(0isize),
                                            *(&raw mut (*part).q as *mut V).offset(2isize),
                                        ),
                                        0.5f64,
                                    ),
                                ) >= 0
                            {
                                *(&raw mut (*d).counts as *mut i32)
                                    .offset((*part).type_ as isize) -= 1;
                                *(&raw mut (*d).lengths as *mut f64)
                                    .offset((*part).type_ as isize) -= (*part).length;
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if kept != j {
                                (*(*d).parts.offset(kept as isize)) = *part;
                            }
                            kept += 1;
                        }
                        j += 1;
                    }
                }
                (*d).used = kept;
                free_faces(&raw mut below);
            }
            i += 1;
        }
    }
}

unsafe fn make_deck(
    p: *mut Json,
    mut o: *mut Json,
    faces: *mut Faces,
    room: i32,
    walking: bool,
) -> Deck {
    let platform: bool = !faces.is_null() && room >= 0 && room < (*faces).n;
    if platform {
        o = (*(*faces).room.offset(room as isize)).tag;
    }
    let mut d: Deck = Deck {
        owner: o,
        cfg: if (platform as i32) != 0 {
            get(o, c"deck".as_ptr().cast_mut())
        } else {
            o
        },
        level: find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        ),
        ..zeroed()
    };
    if o.is_null() || d.level.is_null() || ((platform as i32) != 0 && !is_platform(p, o)) {
        return d;
    }
    let mut b: Border = if (platform as i32) != 0 {
        platform_border(faces, room)
    } else {
        legacy_border(p, o)
    };
    if b.n < 3 || ring_area(b.p, b.n) < 1.0f64 {
        free_border(&raw mut b);
        return d;
    }
    d.porch = (if (platform as i32) != 0 {
        (!(strcmp(room_function(app.lib, p, o), c"deck".as_ptr().cast_mut()) == 0) as i32)
    } else {
        (is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut()) as i32)
    }) != 0;
    d.patio =
        !platform && (is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut()) as i32) != 0;
    d.grade = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    let cfg: *mut Json = d.cfg;
    let base: f64 = num(d.level, c"elevation".as_ptr().cast_mut());
    d.top = base
        + number(
            cfg,
            c"height".as_ptr().cast_mut(),
            if (d.patio as i32) != 0 {
                (d.grade - base)
            } else {
                (if (d.porch as i32) != 0 {
                    (-1i32 as f64)
                } else {
                    (-7.5f64)
                })
            },
        );
    d.surface_slot = if (platform as i32) != 0 {
        c"floor".as_ptr().cast_mut()
    } else {
        (if (d.patio as i32) != 0 {
            c"surface".as_ptr().cast_mut()
        } else {
            c"decking".as_ptr().cast_mut()
        })
    };
    d.material = surface_override(p, o, d.surface_slot);
    if (*d.material) == 0 && !platform {
        d.material = text(o, c"material".as_ptr().cast_mut());
    }
    if (*d.material) == 0 {
        d.material = if (platform as i32) != 0 {
            (if (d.porch as i32) != 0 {
                c"concrete-broom".as_ptr().cast_mut()
            } else {
                c"decking-cedar".as_ptr().cast_mut()
            })
        } else {
            deck_base_material(o)
        };
    }
    d.slab = (d.patio as i32) != 0
        || ((platform as i32) != 0 && (d.porch as i32) != 0 && (masonry(d.material) as i32) != 0);
    d.thickness = if (d.patio as i32) != 0 {
        fmax(1.0f64, number(o, c"thickness".as_ptr().cast_mut(), 4.0f64))
    } else {
        (if (d.slab as i32) != 0 {
            fmax(4.0f64, (d.top - d.grade) + 6.0f64)
        } else {
            1.0f64
        })
    };
    let natural: V = board_direction(b, null_mut::<Json>());
    d.auto_angle =
        round((atan2(natural.y, natural.x) * 18000.0f64) / 3.141592653589793f64) / 100.0f64;
    d.u = if !get(cfg, c"boardAngle".as_ptr().cast_mut()).is_null() {
        board_direction(b, cfg)
    } else {
        natural
    };
    d.v = perp(d.u);
    d.joist_size = if (*text(cfg, c"joistSize".as_ptr().cast_mut()) as i32) != 0 {
        text(cfg, c"joistSize".as_ptr().cast_mut())
    } else {
        c"2x8".as_ptr().cast_mut()
    };
    d.joist_depth = joist_depth(d.joist_size);
    d.beam_size = if (*text(cfg, c"beamSize".as_ptr().cast_mut()) as i32) != 0 {
        text(cfg, c"beamSize".as_ptr().cast_mut())
    } else {
        c"2x10".as_ptr().cast_mut()
    };
    d.beam_depth = joist_depth(d.beam_size);
    d.plies = clamp(
        round(number(cfg, c"beamPlies".as_ptr().cast_mut(), 2.0f64)),
        1.0f64,
        4.0f64,
    ) as i32;
    d.post_width = if (is(
        cfg,
        c"postSize".as_ptr().cast_mut(),
        c"4x4".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        3.5f64
    } else {
        5.5f64
    };
    d.joist_top = d.top - 1.0f64;
    d.beam_top = d.joist_top
        - (if (is(
            cfg,
            c"beamPosition".as_ptr().cast_mut(),
            c"with".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            0.0f64
        } else {
            d.joist_depth
        });
    if d.beam_top - d.beam_depth < d.grade + 4.0f64 {
        d.beam_top = d.joist_top;
    }
    if !d.patio {
        let mut frame: Border = inset(
            b,
            clamp(
                number(cfg, c"overhang".as_ptr().cast_mut(), 1.5f64),
                0.0f64,
                12.0f64,
            ),
            0.0f64,
        );
        if !d.slab && !walking {
            lay_boards(
                &raw mut d,
                b,
                extent(frame, d.u),
                fmax(
                    6.0f64,
                    number(cfg, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
                ),
            );
            platform_frame(&raw mut d, frame);
            if platform {
                clear_lower_rooms(&raw mut d, p);
            }
        }
        platform_edges(&raw mut d, b, frame, platform);
        free_border(&raw mut frame);
    }
    d.n = b.n;
    d.outline = b.p;
    b.p = null_mut::<V>();
    free_border(&raw mut b);
    return d;
}

#[no_mangle]
pub unsafe extern "C" fn deck_layout(
    p: *mut Json,
    o: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> Deck {
    return make_deck(p, o, faces, room, false);
}

#[no_mangle]
pub unsafe extern "C" fn walking_deck(
    p: *mut Json,
    o: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> Deck {
    return make_deck(p, o, faces, room, true);
}

#[no_mangle]
pub unsafe extern "C" fn deck_at(d: *mut Deck, pos: V) -> f64 {
    if (*d).n == 0 {
        return -(1e+300f64 as f32) as f64;
    }
    if inside(pos, (*d).outline, (*d).n) {
        return (*d).top;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).used {
            {
                let mut part: DeckPart = *(*d).parts.offset(i as isize);
                if part.type_ != DK_PAD && part.type_ != DK_STEP && part.type_ != DK_STEP_BLOCK {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if inside(pos, &raw mut part.q as *mut V, 4) {
                    return part.z;
                }
                {
                    let mut j: i32 = 0;
                    while j < 4 {
                        if (dist(
                            pos,
                            closest(
                                pos,
                                *(&raw mut part.q as *mut V).offset(j as isize),
                                *(&raw mut part.q as *mut V).offset(((j + 1) % 4) as isize),
                            ),
                        ) <= 0.26f64)
                        {
                            return part.z;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return -(1e+300f64 as f32) as f64;
}

#[no_mangle]
pub unsafe extern "C" fn deck_surface(p: *mut Json, level: *mut Json, pos: V, last: f64) -> f64 {
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let mut platform: bool = false;
    let mut best: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(tags) {
            {
                let tag: *mut Json = at(tags, i);
                if (is(tag, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && (is_platform(p, tag) as i32) != 0
                {
                    platform = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let mut own: Faces = zeroed::<Faces>();
    let mut f: *mut Faces = &raw mut own;
    if platform {
        if plan() == p && floor_data() == level && app.faces.n != 0 {
            f = &raw mut app.faces;
        } else {
            own = detect(p, id(level));
        }
    }
    {
        let mut j: i32 = -count(decks);
        'cycle2: while j < (*f).n {
            {
                let o: *mut Json = (if j < 0 {
                    at(decks, (-j) - 1)
                } else {
                    (*(*f).room.offset(j as isize)).tag
                });
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                    || (j >= 0 && !is_platform(p, o))
                {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let mut d: Deck = make_deck(p, o, f, j, true);
                let z: f64 = deck_at(&raw mut d, pos);
                if fabs(z - last) < fabs(best - last) {
                    best = z;
                }
                free_deck(&raw mut d);
            }
            j += 1;
        }
    }
    free_faces(&raw mut own);
    return best;
}

unsafe fn choose_steps(walls: *mut Json, level: *mut i8, b: Border, width: f64) -> i32 {
    let mut center: V = zeroed::<V>();
    let mut houses: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < b.n {
            if *b.fixed.offset(i as isize) {
                center = add(
                    center,
                    mul(
                        add(
                            *b.p.offset(i as isize),
                            *b.p.offset(((i + 1) % b.n) as isize),
                        ),
                        0.5f64,
                    ),
                );
                houses += 1;
            }
            i += 1;
        }
    }
    if houses != 0 {
        center = mul(center, 1.0f64 / (houses as f64));
    } else {
        let mut box_: Bounds = zeroed::<Bounds>();
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if !supporting(w) || !is(w, c"levelId".as_ptr().cast_mut(), level) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    include(&raw mut box_, pt(w, c"a".as_ptr().cast_mut()));
                    include(&raw mut box_, pt(w, c"b".as_ptr().cast_mut()));
                }
                i += 1;
            }
        }
        if box_.valid {
            center = mul(add(box_.lo, box_.hi), 0.5f64);
            houses += 1;
        }
    }
    let mut best: i32 = -1i32;
    let mut score: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < b.n {
            {
                if *b.fixed.offset(i as isize) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let a: V = *b.p.offset(i as isize);
                let end: V = *b.p.offset(((i + 1) % b.n) as isize);
                let mid: V = mul(add(a, end), 0.5f64);
                let len: f64 = dist(a, end);
                if len < width + 19.0f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let out: V = mul(perp(unit(sub(end, a))), -1i32 as f64);
                let next: f64 = len
                    + (if houses != 0 {
                        (1000.0f64 * dot(unit(sub(mid, center)), out))
                    } else {
                        0.0f64
                    });
                if next > score {
                    score = next;
                    best = i;
                }
            }
            i += 1;
        }
    }
    return best;
}

unsafe fn deck_segment(
    p: *mut Json,
    level: *mut Json,
    a: V,
    b: V,
    mode: *mut i8,
    opts: *mut Json,
) -> bool {
    if dist(a, b) < 1.0f64 {
        return false;
    }
    let attributes: *mut Json = node(OBJECT);
    let cfg: *mut Json = ensure(attributes, c"deckRail".as_ptr().cast_mut(), OBJECT);
    if (*mode as i32) != 0 && !(strcmp(mode, c"railing".as_ptr().cast_mut()) == 0) {
        setstr(cfg, c"edge".as_ptr().cast_mut(), mode);
    }
    if (*text(opts, c"style".as_ptr().cast_mut())) != 0 {
        setstr(
            cfg,
            c"style".as_ptr().cast_mut(),
            text(opts, c"style".as_ptr().cast_mut()),
        );
    }
    if !get(opts, c"postToBeam".as_ptr().cast_mut()).is_null() {
        setbool(
            cfg,
            c"postToBeam".as_ptr().cast_mut(),
            flag(opts, c"postToBeam".as_ptr().cast_mut()),
        );
    }
    setnum(
        attributes,
        c"height".as_ptr().cast_mut(),
        number(opts, c"railHeight".as_ptr().cast_mut(), 36.0f64),
    );
    let added: bool = (wall_with(
        p,
        id(level),
        a,
        b,
        3.5f64,
        c"deck-railing".as_ptr().cast_mut(),
        attributes,
    ) != (null_mut::<c_void>() as *mut Json));
    drop(attributes);
    return added;
}

/* An edge against the house can extend past one or both ends of it. Close
those portions only. A tee leaves the wall and its openings intact. */

unsafe fn exposed_parts(
    p: *mut Json,
    level: *mut Json,
    a: V,
    b: V,
    mode: *mut i8,
    opts: *mut Json,
) -> bool {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let n: i32 = count(walls);
    let mut m: i32 = 0;
    let len: f64 = dist(a, b);
    let u: V = unit(sub(b, a));
    let cuts: *mut Range1 = (resize(
        null_mut::<c_void>(),
        (((n + 1) as usize) * size_of::<Range1>()),
    ) as *mut Range1);
    {
        let mut j: i32 = 0;
        'cycle1: while j < n {
            {
                let w: *mut Json = at(walls, j);
                if !is(w, c"levelId".as_ptr().cast_mut(), id(level))
                    || fabs(cross(unit(vec(w)), u)) > 0.02f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
                let y: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
                if fabs(cross(x, u)) > 0.05f64 || fabs(cross(y, u)) > 0.05f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let start: f64 = dot(x, u);
                let end: f64 = dot(y, u);
                let cut: Range1 = Range1 {
                    lo: fmax(0.0f64, fmin(start, end)),
                    hi: fmin(len, fmax(start, end)),
                };
                if cut.hi > cut.lo {
                    (*cuts.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = cut;
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 1;
        while j < m {
            {
                let span: Range1 = *cuts.offset(j as isize);
                let mut k: i32 = j;
                while k > 0 && (*cuts.offset((k - 1) as isize)).lo > span.lo {
                    (*cuts.offset(k as isize)) = *cuts.offset((k - 1) as isize);
                    k -= 1;
                }
                (*cuts.offset(k as isize)) = span;
            }
            j += 1;
        }
    }
    let mut cur: f64 = 0.0f64;
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while (i <= m && (ok as i32) != 0) {
            {
                let end: f64 = (if i < m {
                    (*cuts.offset(i as isize)).lo
                } else {
                    len
                });
                if end - cur >= 1.0f64 {
                    ok = deck_segment(
                        p,
                        level,
                        add(a, mul(u, cur)),
                        add(a, mul(u, end)),
                        mode,
                        opts,
                    );
                }
                if i < m {
                    cur = fmax(cur, (*cuts.offset(i as isize)).hi);
                }
            }
            i += 1;
        }
    }
    free(cuts as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn add_deck_room(
    p: *mut Json,
    level: *mut Json,
    kind: *mut i8,
    pts: *mut Json,
    opts: *mut Json,
) -> *mut Json {
    let mut n: i32 = count(pts);
    if n < 3
        || n > 1024
        || level.is_null()
        || !normalize_outline(pts)
        || polygon_signed_area(pts) < 576.0f64
    {
        return null_mut::<Json>();
    }
    n = count(pts);
    let mut raw: Border = new_border(n);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let offset: *mut f64 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = xy(at(pts, i));
                let b: V = xy(at(pts, (i + 1) % n));
                (*raw.p.offset(i as isize)) = a;
                (*offset.offset(i as isize)) =
                    house_offset(walls, id(level), a, b, raw.wall.offset(i as isize));
                (*raw.fixed.offset(i as isize)) =
                    ((*raw.wall.offset(i as isize)) != (null_mut::<c_void>() as *mut Json));
            }
            i += 1;
        }
    }
    let mut b: Border = move_border(raw, offset, true);
    free(offset as *mut c_void);
    free_border(&raw mut raw);
    let porch: bool = strcmp(kind, c"porch".as_ptr().cast_mut()) == 0;
    let above: f64 = (num(level, c"elevation".as_ptr().cast_mut())
        + number(
            opts,
            c"height".as_ptr().cast_mut(),
            if (porch as i32) != 0 {
                (-1i32 as f64)
            } else {
                (-7.5f64)
            },
        ))
        - number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    let mode: *mut i8 = (if (is(
        opts,
        c"edges".as_ptr().cast_mut(),
        c"open".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"open".as_ptr().cast_mut()
    } else {
        (if (is(
            opts,
            c"edges".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"railing".as_ptr().cast_mut()
        } else {
            (if (((porch as i32) != 0
                || (is(
                    opts,
                    c"edges".as_ptr().cast_mut(),
                    c"auto".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
                && above <= 30.0f64)
            {
                c"open".as_ptr().cast_mut()
            } else {
                c"railing".as_ptr().cast_mut()
            })
        })
    });
    let prior_steps: *mut Json = get(opts, c"priorSteps".as_ptr().cast_mut());
    let width: f64 = clamp(
        number(
            prior_steps,
            c"width".as_ptr().cast_mut(),
            (if (porch as i32) != 0 { 60 } else { 48 }) as f64,
        ),
        18.0f64,
        1200.0f64,
    );
    let mut stair: i32 =
        if above > 4.0f64 && (option(opts, c"steps".as_ptr().cast_mut(), true) as i32) != 0 {
            choose_steps(walls, id(level), b, width)
        } else {
            (-1i32)
        };
    if !prior_steps.is_null() && above > 4.0f64 && b.n == n {
        let prev: i32 = clamp(
            num(prior_steps, c"edge".as_ptr().cast_mut()),
            0.0f64,
            (n - 1) as f64,
        ) as i32;
        if !(*b.fixed.offset(prev as isize))
            && dist(
                *b.p.offset(prev as isize),
                *b.p.offset(((prev + 1) % n) as isize),
            ) >= width + 4.5f64
        {
            stair = prev;
        }
    }
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while (i < b.n && (ok as i32) != 0) {
            {
                let a: V = *b.p.offset(i as isize);
                let end: V = *b.p.offset(((i + 1) % b.n) as isize);
                if i == stair {
                    let margin: f64 = (width + 4.5f64) * 0.5f64;
                    let len: f64 = dist(a, end);
                    let axis: V = unit(sub(end, a));
                    let mid: V = add(
                        a,
                        mul(
                            axis,
                            clamp(
                                number(prior_steps, c"at".as_ptr().cast_mut(), 0.5f64) * len,
                                margin,
                                len - margin,
                            ),
                        ),
                    );
                    let off: V = mul(axis, margin);
                    let first: V = sub(mid, off);
                    let last: V = add(mid, off);
                    ok = (exposed_parts(p, level, a, first, mode, opts) as i32) != 0
                        && (exposed_parts(p, level, first, last, c"steps".as_ptr().cast_mut(), opts)
                            as i32)
                            != 0
                        && (exposed_parts(p, level, last, end, mode, opts) as i32) != 0;
                } else {
                    ok = exposed_parts(p, level, a, end, mode, opts);
                }
            }
            i += 1;
        }
    }
    let mut f: Faces = detect(p, id(level));
    let mut target: i32 = -1i32;
    {
        let mut j: i32 = 0;
        'cycle3: while (j < f.n && (ok as i32) != 0) {
            {
                let r: *mut Room = f.room.offset(j as isize);
                if !inside((*r).label, b.p, b.n)
                    || !deck_boundary(&raw mut f, r)
                    || (*r).area < 144.0f64
                {
                    {
                        j += 1;
                        continue 'cycle3;
                    }
                }
                if (target < 0 || (*f.room.offset(target as isize)).area < (*r).area) {
                    target = j;
                }
            }
            j += 1;
        }
    }
    let mut tag: *mut Json = null_mut::<Json>();
    if target >= 0 {
        let r: *mut Room = f.room.offset(target as isize);
        if (*r).tag.is_null()
            || get((*r).tag, c"type".as_ptr().cast_mut()).is_null()
            || (is(
                (*r).tag,
                c"type".as_ptr().cast_mut(),
                c"unspecified".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is_platform(p, (*r).tag) as i32) != 0
        {
            tag = if !(*r).tag.is_null() {
                (*r).tag
            } else {
                create(p, c"roomTags".as_ptr().cast_mut(), id(level))
            };
            setpt(tag, c"at".as_ptr().cast_mut(), (*r).label);
            setstr(tag, c"type".as_ptr().cast_mut(), kind);
            if !get(opts, c"settings".as_ptr().cast_mut()).is_null() {
                put(
                    tag,
                    c"deck".as_ptr().cast_mut(),
                    copy(get(opts, c"settings".as_ptr().cast_mut())),
                );
            }
            if !get(opts, c"height".as_ptr().cast_mut()).is_null() {
                setnum(
                    ensure(tag, c"deck".as_ptr().cast_mut(), OBJECT),
                    c"height".as_ptr().cast_mut(),
                    num(opts, c"height".as_ptr().cast_mut()),
                );
            }
            if (*text(opts, c"material".as_ptr().cast_mut())) != 0 {
                let mut key: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%s:floor".as_ptr().cast_mut(),
                    id(tag),
                );
                setstr(
                    ensure(p, c"materials".as_ptr().cast_mut(), OBJECT),
                    &raw mut key as *mut i8,
                    text(opts, c"material".as_ptr().cast_mut()),
                );
            }
        }
    }
    free_faces(&raw mut f);
    free_border(&raw mut b);
    return tag;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Bay {
    pub porch: bool,
    pub overhead: bool,
    pub guard: bool,
    pub gate: bool,
    pub steps: bool,
    pub inward: i32,
    pub top: f64,
    pub spacing: f64,
    pub style: *mut i8,
}
unsafe fn bay_context(p: *mut Json, f: *mut Faces, e: Stretch, base: f64) -> Bay {
    let cfg: *mut Json = get(e.wall, c"deckRail".as_ptr().cast_mut());
    let mut b: Bay = Bay {
        gate: is(
            cfg,
            c"edge".as_ptr().cast_mut(),
            c"gate".as_ptr().cast_mut(),
        ),
        steps: is(
            cfg,
            c"edge".as_ptr().cast_mut(),
            c"steps".as_ptr().cast_mut(),
        ),
        top: -(1e+300f64 as f32) as f64,
        style: if (*text(cfg, c"style".as_ptr().cast_mut()) as i32) != 0 {
            text(cfg, c"style".as_ptr().cast_mut())
        } else {
            c"balusters".as_ptr().cast_mut()
        },
        ..zeroed()
    };
    b.guard = !b.steps
        && !b.gate
        && !is(
            cfg,
            c"edge".as_ptr().cast_mut(),
            c"open".as_ptr().cast_mut(),
        );
    {
        let mut j: i32 = 0;
        'cycle1: while j < 2 {
            {
                let k: i32 = if j != 0 { e.right } else { e.left };
                if k < 0 || k >= (*f).n {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let tag: *mut Json = (*(*f).room.offset(k as isize)).tag;
                if strcmp(room_kind(app.lib, p, tag), c"porch".as_ptr().cast_mut()) == 0 {
                    b.porch = true;
                }
                if (is_platform(p, tag) as i32) != 0 && base + platform_height(p, tag) > b.top {
                    b.inward = if j != 0 { (-1i32) } else { 1 };
                    b.top = base + platform_height(p, tag);
                }
            }
            j += 1;
        }
    }
    if !(fpclassify(2, 1, -1i32, -2i32, 0, b.top as f64) <= 0) {
        b.top = base;
    }
    b.overhead = option(cfg, c"postToBeam".as_ptr().cast_mut(), b.porch);
    b.spacing = number(cfg, c"postSpacing".as_ptr().cast_mut(), 0.0f64);
    if b.spacing < 24.0f64 {
        b.spacing = (if (b.overhead as i32) != 0 { 96 } else { 72 }) as f64;
    }
    return b;
}

unsafe fn owns_corner(
    p: *mut Json,
    f: *mut Faces,
    index: i32,
    pos: V,
    overhead: bool,
    base: f64,
) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                if i == index
                    || !is(
                        e.wall,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    )
                    || (dist(pos, e.a) > 0.1f64 && dist(pos, e.b) > 0.1f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: Bay = bay_context(p, f, e, base);
                if !b.guard
                    && !b.gate
                    && !b.overhead
                    && !((b.steps as i32) != 0
                        && b.inward != 0
                        && b.top
                            - number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p))
                            > 3.0f64 * 7.75f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (b.overhead as i32) != (overhead as i32) {
                    if b.overhead {
                        return false;
                    }
                } else if i < index {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

// At a house, the rail starts at the wall face. A terminal post sits
// just inside the rail. Shared posts stay centered on their junction.

unsafe fn railing_end(f: *mut Faces, e: Stretch, last: bool, size: f64) -> V {
    let q: V = if (last as i32) != 0 { e.b } else { e.a };
    let axis: V = unit(sub(if (last as i32) != 0 { e.a } else { e.b }, q));
    let mut trim: f64 = 0.0f64;
    let mut attached: bool = false;
    let mut house: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let other: Stretch = *(*f).edge.offset(i as isize);
                if other.wall == e.wall
                    || (dist(other.a, q) > 0.51f64 && dist(other.b, q) > 0.51f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                attached = true;
                if !supporting(other.wall) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let det: f64 = fabs(cross(unit(vec(other.wall)), axis));
                if det < 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                house = true;
                trim = fmax(
                    trim,
                    (num(other.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64) / det,
                );
            }
            i += 1;
        }
    }
    if (house as i32) != 0 || !attached {
        trim += size * 0.5f64;
    }
    return add(q, mul(axis, fmin(trim, dist(e.a, e.b) * 0.4f64)));
}

unsafe fn stair_guard(
    d: *mut Deck,
    w: *mut Json,
    bay: Bay,
    a: V,
    b: V,
    height: f64,
    first: bool,
    last: bool,
) {
    if bay.inward != 0 {
        stair_rails_to_grade(
            d,
            w,
            a,
            b,
            mul(perp(unit(sub(b, a))), -bay.inward as f64),
            bay.top,
            height,
            bay.style,
            !bay.overhead && (first as i32) != 0,
            !bay.overhead && (last as i32) != 0,
        );
    }
}

unsafe fn railing_bay(d: *mut Deck, p: *mut Json, f: *mut Faces, e: Stretch, index: i32) {
    let o: *mut Json = e.wall;
    let base: f64 = num((*d).level, c"elevation".as_ptr().cast_mut());
    let mut len: f64 = dist(e.a, e.b);
    let h: f64 = number(o, c"height".as_ptr().cast_mut(), 36.0f64);
    if len < 1.0f64 {
        return;
    }
    let b: Bay = bay_context(p, f, e, base);
    let u: V = unit(sub(e.b, e.a));
    let size: f64 = if (b.overhead as i32) != 0 {
        5.5f64
    } else {
        3.5f64
    };
    let a: V = railing_end(f, e, false, size);
    let end: V = railing_end(f, e, true, size);
    len = dist(a, end);
    let count0: i32 = clamp(ceil(len / b.spacing - 1e-09f64), 1.0f64, 2048.0f64) as i32;
    let first: bool = owns_corner(p, f, index, e.a, b.overhead, base);
    let last: bool = owns_corner(p, f, index, e.b, b.overhead, base);
    (*d).top = b.top;
    if b.overhead {
        let top: f64 = base + num((*d).level, c"height".as_ptr().cast_mut());
        plank(
            d,
            DK_LINTEL,
            sub(a, mul(u, 2.75f64)),
            add(end, mul(u, 2.75f64)),
            5.5f64,
            top,
            9.25f64,
            0.0f64,
        );
        {
            let mut j: i32 = 0;
            'cycle1: while j <= count0 {
                {
                    if (j == 0 && !first) || (j == count0 && !last) {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    pier(
                        d,
                        DK_COLUMN,
                        add(a, mul(u, (len * (j as f64)) / (count0 as f64))),
                        u,
                        5.5f64,
                        b.top,
                        top - 9.25f64,
                    );
                }
                j += 1;
            }
        }
    }
    if b.guard {
        let r: RailRun = RailRun {
            a: a,
            b: end,
            za: b.top,
            zb: b.top,
            height: h,
            owner: o,
            style: b.style,
            start: !b.overhead && (first as i32) != 0,
            end: !b.overhead && (last as i32) != 0,
            ..zeroed()
        };
        let before: i32 = (*d).rails.n;
        rail_add(&raw mut (*d).rails, r);
        if (*d).rails.n > before {
            (*(*d).rails.runs.offset(before as isize)).posts = if (b.overhead as i32) != 0 {
                0
            } else {
                (count0 - 1)
            };
            (*(*d).rails.runs.offset(before as isize)).columns = if (b.overhead as i32) != 0 {
                (count0 + 1)
            } else {
                0
            };
        }
    } else if b.gate {
        if !b.overhead && (first as i32) != 0 {
            pier(d, DK_COLUMN, a, u, size, b.top, b.top + h + 1.0f64);
        }
        if !b.overhead && (last as i32) != 0 {
            pier(d, DK_COLUMN, end, u, size, b.top, b.top + h + 1.0f64);
        }
        let from: V = add(a, mul(u, size * 0.5f64));
        let to: V = sub(end, mul(u, size * 0.5f64));
        if len > size + 8.0f64 {
            plank(
                d,
                DK_GATE,
                if b.inward < 0 { to } else { from },
                if b.inward < 0 { from } else { to },
                3.5f64,
                (b.top + h) - 1.0f64,
                h - 4.0f64,
                0.0f64,
            );
        }
    } else if b.steps {
        stair_guard(d, o, b, a, end, h, first, last);
    }
}

#[no_mangle]
pub unsafe extern "C" fn gate_leaves(gate: *mut DeckPart, hinge: *mut V, latch: *mut V) -> i32 {
    let a: V = mul(
        add(
            *(&raw mut (*gate).q as *mut V).offset(0isize),
            *(&raw mut (*gate).q as *mut V).offset(3isize),
        ),
        0.5f64,
    );
    let b: V = mul(
        add(
            *(&raw mut (*gate).q as *mut V).offset(1isize),
            *(&raw mut (*gate).q as *mut V).offset(2isize),
        ),
        0.5f64,
    );
    let gap: V = mul(unit(sub(b, a)), 0.5f64);
    (*hinge.offset(0isize)) = add(a, gap);
    (*latch.offset(0isize)) = sub(b, gap);
    if dist(a, b) <= 60.0f64 {
        return 1;
    }
    let center: V = mul(add(a, b), 0.5f64);
    (*hinge.offset(1isize)) = *latch.offset(0isize);
    (*latch.offset(0isize)) = sub(center, gap);
    (*latch.offset(1isize)) = add(center, gap);
    return 2;
}

#[no_mangle]
pub unsafe extern "C" fn deck_railing(p: *mut Json, w: *mut Json, f: *mut Faces) -> Deck {
    let mut d: Deck = Deck {
        owner: w,
        level: find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(w, c"levelId".as_ptr().cast_mut()),
        ),
        grade: number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p)),
        ..zeroed()
    };
    if w.is_null()
        || f.is_null()
        || !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        )
    {
        return d;
    }
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*f).edges {
            if (*(*f).edge.offset(i as isize)).wall == w {
                railing_bay(&raw mut d, p, f, *(*f).edge.offset(i as isize), i);
                found = true;
            }
            i += 1;
        }
    }
    if !found {
        railing_bay(
            &raw mut d,
            p,
            f,
            Stretch {
                a: pt(w, c"a".as_ptr().cast_mut()),
                b: pt(w, c"b".as_ptr().cast_mut()),
                wall: w,
                left: -1i32,
                right: -1i32,
            },
            -1i32,
        );
    }
    return d;
}

unsafe fn platform_auto(
    h: *mut c_void,
    edits: *mut Json,
    key: *mut i8,
    toggle: *mut i8,
    last: *mut f64,
    automatic: *mut bool,
    fallback: f64,
) {
    let mut current: f64 = number(edits, key, *last);
    let mut follow: bool = option(edits, toggle, *automatic);
    if (follow as i32) != 0 && !(*automatic) {
        current = fallback;
        setnum(edits, key, current);
        refresh_inspector_field(h, key);
    } else if (follow as i32) != 0 && fabs(current - (*last)) > 1e-08f64 {
        follow = false;
        setbool(edits, toggle, false);
        refresh_inspector_field(h, toggle);
    }
    (*automatic) = follow;
    (*last) = current;
}

unsafe fn platform_grade(state: *mut PlatformEdit) {
    let mut above: [i8; 64] = [0; 64];
    plan_length(
        &raw mut above as *mut i8,
        ((*state).base + (*state).height) - (*state).grade,
        plan(),
    );
    setstr(
        (*state).defaults,
        c"_deckGrade".as_ptr().cast_mut(),
        &raw mut above as *mut i8,
    );
}

unsafe fn porch_base(edits: *mut Json, slab: bool) {
    setstr(
        edits,
        c"_floorMaterial".as_ptr().cast_mut(),
        if (slab as i32) != 0 {
            c"concrete-broom".as_ptr().cast_mut()
        } else {
            c"decking-composite-gray".as_ptr().cast_mut()
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn platform_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let state: *mut PlatformEdit = context as *mut PlatformEdit;
    if state.is_null() || (*state).defaults.is_null() {
        return;
    }
    let defaults: *mut Json = (*state).defaults;
    if !(*state).kind.is_null()
        && !get(edits, c"deck.kind".as_ptr().cast_mut()).is_null()
        && !is(edits, c"deck.kind".as_ptr().cast_mut(), (*state).kind)
    {
        let kind: *mut i8 = if (is(
            edits,
            c"deck.kind".as_ptr().cast_mut(),
            c"patio".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"patio".as_ptr().cast_mut()
        } else {
            (if (is(
                edits,
                c"deck.kind".as_ptr().cast_mut(),
                c"porch".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"porch".as_ptr().cast_mut()
            } else {
                c"deck".as_ptr().cast_mut()
            })
        };
        let current: *mut i8 = if !get(edits, c"deck.material".as_ptr().cast_mut()).is_null() {
            text(edits, c"deck.material".as_ptr().cast_mut())
        } else {
            text(
                get(defaults, c"deck".as_ptr().cast_mut()),
                c"material".as_ptr().cast_mut(),
            )
        };
        if strcmp(current, default_surface((*state).kind)) == 0
            || ((strcmp(kind, c"patio".as_ptr().cast_mut()) == 0) as i32)
                != ((strcmp((*state).kind, c"patio".as_ptr().cast_mut()) == 0) as i32)
        {
            setstr(
                edits,
                c"deck.material".as_ptr().cast_mut(),
                default_surface(kind),
            );
            refresh_inspector_field(h, c"deck.material".as_ptr().cast_mut());
        }
        (*state).kind = kind;
        (*state).height = {
            let value = if strcmp(kind, c"patio".as_ptr().cast_mut()) == 0 {
                ((*state).grade - (*state).base)
            } else {
                (if strcmp(kind, c"porch".as_ptr().cast_mut()) == 0 {
                    (-1i32 as f64)
                } else {
                    (-7.5f64)
                })
            };
            (*state).auto_height = value;
            value
        };
        (*state).follow = true;
        setnum(edits, c"deck.height".as_ptr().cast_mut(), (*state).height);
        setbool(edits, c"deck.resetHeight".as_ptr().cast_mut(), true);
        refresh_inspector_field(h, c"deck.height".as_ptr().cast_mut());
        refresh_inspector_field(h, c"deck.resetHeight".as_ptr().cast_mut());
        platform_grade(state);
        refresh_inspector_field(h, c"_deckGrade".as_ptr().cast_mut());
    }
    let old: f64 = (*state).height;
    platform_auto(
        h,
        edits,
        c"deck.height".as_ptr().cast_mut(),
        c"deck.resetHeight".as_ptr().cast_mut(),
        &raw mut (*state).height,
        &raw mut (*state).follow,
        (*state).auto_height,
    );
    if old != (*state).height {
        platform_grade(state);
        refresh_inspector_field(h, c"_deckGrade".as_ptr().cast_mut());
    }
    platform_auto(
        h,
        edits,
        c"deck.boardAngle".as_ptr().cast_mut(),
        c"deck.autoAngle".as_ptr().cast_mut(),
        &raw mut (*state).angle,
        &raw mut (*state).align,
        (*state).auto_angle,
    );
    if (*state).porch {
        let chosen: bool = (if !get(edits, c"_porchFloor".as_ptr().cast_mut()).is_null() {
            (is(
                edits,
                c"_porchFloor".as_ptr().cast_mut(),
                c"slab".as_ptr().cast_mut(),
            ) as i32)
        } else {
            ((*state).slab as i32)
        }) != 0;
        if (chosen as i32) != ((*state).slab as i32) {
            (*state).slab = chosen;
            porch_base(edits, chosen);
            refresh_inspector_field(h, c"_floorMaterial".as_ptr().cast_mut());
        } else if !get(edits, c"_floorMaterial".as_ptr().cast_mut()).is_null()
            && !is(
                edits,
                c"_floorMaterial".as_ptr().cast_mut(),
                c"_mixed".as_ptr().cast_mut(),
            )
        {
            let name: *mut i8 = text(edits, c"_floorMaterial".as_ptr().cast_mut());
            let concrete: bool = (*name) == 0 || (masonry(name) as i32) != 0;
            if (concrete as i32) != ((*state).slab as i32) {
                (*state).slab = concrete;
                setstr(
                    edits,
                    c"_porchFloor".as_ptr().cast_mut(),
                    if (concrete as i32) != 0 {
                        c"slab".as_ptr().cast_mut()
                    } else {
                        c"framed".as_ptr().cast_mut()
                    },
                );
                refresh_inspector_field(h, c"_porchFloor".as_ptr().cast_mut());
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn platform_settings(
    fields: *mut Setting,
    cap: i32,
    state: *mut PlatformEdit,
    defaults: *mut Json,
    deck: *mut Deck,
) -> i32 {
    let porch: bool = (*deck).porch;
    let patio: bool = (*deck).patio;
    let room: bool = !(*deck).surface_slot.is_null()
        && strcmp((*deck).surface_slot, c"floor".as_ptr().cast_mut()) == 0;
    let cfg: *mut Json = (*deck).cfg;
    let base: f64 = num((*deck).level, c"elevation".as_ptr().cast_mut());
    (*state) = PlatformEdit {
        defaults: defaults,
        height: (*deck).top - base,
        angle: number(cfg, c"boardAngle".as_ptr().cast_mut(), (*deck).auto_angle),
        base: base,
        grade: (*deck).grade,
        auto_height: if (patio as i32) != 0 {
            ((*deck).grade - base)
        } else {
            (if (porch as i32) != 0 {
                (-1i32 as f64)
            } else {
                (-7.5f64)
            })
        },
        auto_angle: (*deck).auto_angle,
        follow: get(cfg, c"height".as_ptr().cast_mut()).is_null(),
        align: get(cfg, c"boardAngle".as_ptr().cast_mut()).is_null(),
        porch: (porch as i32) != 0 && (room as i32) != 0,
        slab: (*deck).slab,
        kind: (if (room as i32) != 0 {
            null_mut::<i8>()
        } else {
            (if (patio as i32) != 0 {
                c"patio".as_ptr().cast_mut()
            } else {
                (if (porch as i32) != 0 {
                    c"porch".as_ptr().cast_mut()
                } else {
                    c"deck".as_ptr().cast_mut()
                })
            })
        }),
    };
    platform_grade(state);
    if !room {
        let mut area: [i8; 64] = [0; 64];
        let mut length0: [i8; 64] = [0; 64];
        let mut perimeter: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < (*deck).n {
                perimeter += dist(
                    *(*deck).outline.offset(i as isize),
                    *(*deck).outline.offset(((i + 1) % (*deck).n) as isize),
                );
                i += 1;
            }
        }
        format_area(
            &raw mut area as *mut i8,
            fabs(ring_area((*deck).outline, (*deck).n)),
            units(plan()),
        );
        plan_length(&raw mut length0 as *mut i8, perimeter, plan());
        setstr(
            defaults,
            c"_deckArea".as_ptr().cast_mut(),
            &raw mut area as *mut i8,
        );
        setstr(
            defaults,
            c"_deckPerimeter".as_ptr().cast_mut(),
            &raw mut length0 as *mut i8,
        );
    }
    if !patio && !visiting_specs() {
        let mut length0: [i8; 64] = [0; 64];
        let mut note: [i8; 192] = [0; 192];
        plan_length(&raw mut length0 as *mut i8, (*deck).plank_length, plan());
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 192]>(),
            c"%d (%s total)".as_ptr().cast_mut(),
            (*(&raw mut (*deck).counts as *mut i32).offset(DK_PLANK as isize))
                + (*(&raw mut (*deck).counts as *mut i32).offset(DK_BORDER as isize)),
            &raw mut length0 as *mut i8,
        );
        setstr(
            defaults,
            c"_deckPlanks".as_ptr().cast_mut(),
            &raw mut note as *mut i8,
        );
        if (*(&raw mut (*deck).counts as *mut i32).offset(DK_LEDGER as isize)) != 0 {
            plan_length(
                &raw mut length0 as *mut i8,
                *(&raw mut (*deck).lengths as *mut f64).offset(DK_LEDGER as isize),
                plan(),
            );
            snprintf(
                &raw mut note as *mut i8,
                size_of::<[i8; 192]>(),
                c"%s treated, %s along the house".as_ptr().cast_mut(),
                (*deck).joist_size,
                &raw mut length0 as *mut i8,
            );
        } else {
            strcpy(&raw mut note as *mut i8, c"None".as_ptr().cast_mut());
        }
        setstr(
            defaults,
            c"_deckLedger".as_ptr().cast_mut(),
            &raw mut note as *mut i8,
        );
        snprintf(
            &raw mut note as *mut i8,
            size_of::<[i8; 192]>(),
            c"%d joists, %d beams, %d posts, %d footings"
                .as_ptr()
                .cast_mut(),
            *(&raw mut (*deck).counts as *mut i32).offset(DK_JOIST as isize),
            *(&raw mut (*deck).counts as *mut i32).offset(DK_BEAM as isize),
            *(&raw mut (*deck).counts as *mut i32).offset(DK_POST as isize),
            *(&raw mut (*deck).counts as *mut i32).offset(DK_FOOT as isize),
        );
        setstr(
            defaults,
            c"_deckParts".as_ptr().cast_mut(),
            &raw mut note as *mut i8,
        );
    }
    let mut more: [Setting; 24] = [
        Setting {
            page: wide_ptr!("Deck"),
            path: c"deck.height".as_ptr().cast_mut(),
            label: wide_ptr!("Height above floor"),
            type_: DISTANCE,
            initial: (*state).height,
            min: -2400i32 as f64,
            max: 600.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck"),
            path: c"deck.resetHeight".as_ptr().cast_mut(),
            label: if (patio as i32) != 0 {
                wide_ptr!("At grade")
            } else {
                wide_ptr!("Automatic height")
            },
            type_: CHECK_BOX,
            initial: (*state).follow as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck"),
            path: c"_deckGrade".as_ptr().cast_mut(),
            label: wide_ptr!("Above grade"),
            type_: READ_FIELD,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.boardWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Plank width"),
            type_: POSITIVE,
            initial: 5.5f64,
            min: 1.0f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.boardGap".as_ptr().cast_mut(),
            label: wide_ptr!("Plank gap"),
            type_: DISTANCE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 2.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang"),
            type_: DISTANCE,
            initial: 1.5f64,
            min: 0.0f64,
            max: 12.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.boardAngle".as_ptr().cast_mut(),
            label: wide_ptr!("Plank angle (degrees)"),
            type_: REAL_VALUE,
            initial: (*state).angle,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.autoAngle".as_ptr().cast_mut(),
            label: wide_ptr!("Align to house"),
            type_: CHECK_BOX,
            initial: (*state).align as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.borderPlanks".as_ptr().cast_mut(),
            label: wide_ptr!("Border planks"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.noBorderAgainstWalls".as_ptr().cast_mut(),
            label: wide_ptr!("Skip borders at walls"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.maxPlankLength".as_ptr().cast_mut(),
            label: wide_ptr!("Max length (0 for full)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Planking"),
            path: c"deck.skirt".as_ptr().cast_mut(),
            label: wide_ptr!("Skirt boards to grade"),
            type_: CHECK_BOX,
            initial: porch as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.joistSize".as_ptr().cast_mut(),
            label: wide_ptr!("Joist size"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.joistSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Joist spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 6.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beams".as_ptr().cast_mut(),
            label: wide_ptr!("Beams"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beamPosition".as_ptr().cast_mut(),
            label: wide_ptr!("Position"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"under=Under joists|with=Flush with joists"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beamSize".as_ptr().cast_mut(),
            label: wide_ptr!("Beam size"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beamPlies".as_ptr().cast_mut(),
            label: wide_ptr!("Beam plies"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beamSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Max beam spacing"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 24.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Deck Support"),
            path: c"deck.beamEdgeOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Offset from deck edge"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Posts"),
            path: c"deck.posts".as_ptr().cast_mut(),
            label: wide_ptr!("Use posts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Posts"),
            path: c"deck.postSize".as_ptr().cast_mut(),
            label: wide_ptr!("Post size"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"4x4|6x6".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Posts"),
            path: c"deck.postSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Max spacing"),
            type_: POSITIVE,
            initial: 72.0f64,
            min: 24.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Posts"),
            path: c"deck.footings".as_ptr().cast_mut(),
            label: wide_ptr!("Concrete footings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
    ];
    let mut n: i32 = 3;
    if (cap
        < (if (patio as i32) != 0 {
            3
        } else {
            (((size_of::<[Setting; 24]>() / size_of::<Setting>()) as i32) + 4)
        }))
    {
        return 0;
    }
    memcpy(
        fields as *mut c_void,
        (&raw mut more as *mut Setting) as *mut c_void,
        ((n as usize) * size_of::<Setting>()),
    );
    if (*state).porch {
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Deck"),
            path: c"_porchFloor".as_ptr().cast_mut(),
            label: wide_ptr!("Porch floor"),
            type_: CHOICE,
            initial: (if ((*state).slab as i32) != 0 { 0 } else { 1 }) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"slab=Concrete slab|framed=Framed with deck planking"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    }
    if !visiting_specs() && !(*deck).slab {
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Deck"),
            path: c"_deckPlanks".as_ptr().cast_mut(),
            label: wide_ptr!("Current planks"),
            type_: READ_FIELD,
            ..zeroed()
        };
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Deck"),
            path: c"_deckLedger".as_ptr().cast_mut(),
            label: wide_ptr!("Current ledger board"),
            type_: READ_FIELD,
            ..zeroed()
        };
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Deck"),
            path: c"_deckParts".as_ptr().cast_mut(),
            label: wide_ptr!("Current supports"),
            type_: READ_FIELD,
            ..zeroed()
        };
    }
    if !patio {
        memcpy(
            fields.offset(n as isize) as *mut c_void,
            (&raw mut more as *mut Setting).offset(3isize) as *mut c_void,
            (((((size_of::<[Setting; 24]>() / size_of::<Setting>()) as i32) - 3) as usize)
                * size_of::<Setting>()),
        );
        n += (((size_of::<[Setting; 24]>() / size_of::<Setting>()) as i32) - 3);
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn finish_platform_settings(
    state: *mut PlatformEdit,
    original: *mut Json,
    temp: *mut Json,
) {
    let draft: *mut Json = get(temp, c"deck".as_ptr().cast_mut());
    if !get(temp, c"_porchFloor".as_ptr().cast_mut()).is_null()
        && get(temp, c"_floorMaterial".as_ptr().cast_mut()).is_null()
        && ((*state).porch as i32) != 0
        && ((*state).slab as i32)
            != (is(
                temp,
                c"_porchFloor".as_ptr().cast_mut(),
                c"slab".as_ptr().cast_mut(),
            ) as i32)
    {
        porch_base(
            temp,
            is(
                temp,
                c"_porchFloor".as_ptr().cast_mut(),
                c"slab".as_ptr().cast_mut(),
            ),
        );
    }
    unset(temp, c"_porchFloor".as_ptr().cast_mut());
    if draft.is_null() {
        return;
    }
    if flag(draft, c"resetHeight".as_ptr().cast_mut()) {
        unset(draft, c"height".as_ptr().cast_mut());
        unset(original, c"height".as_ptr().cast_mut());
    } else if !get(draft, c"resetHeight".as_ptr().cast_mut()).is_null()
        && get(draft, c"height".as_ptr().cast_mut()).is_null()
    {
        setnum(draft, c"height".as_ptr().cast_mut(), (*state).height);
    }
    if flag(draft, c"autoAngle".as_ptr().cast_mut()) {
        unset(draft, c"boardAngle".as_ptr().cast_mut());
        unset(original, c"boardAngle".as_ptr().cast_mut());
    } else if !get(draft, c"autoAngle".as_ptr().cast_mut()).is_null()
        && get(draft, c"boardAngle".as_ptr().cast_mut()).is_null()
    {
        setnum(draft, c"boardAngle".as_ptr().cast_mut(), (*state).angle);
    }
    if !get(draft, c"boardAngle".as_ptr().cast_mut()).is_null()
        && num(draft, c"boardAngle".as_ptr().cast_mut())
            != num(original, c"boardAngle".as_ptr().cast_mut())
    {
        setnum(
            draft,
            c"boardAngle".as_ptr().cast_mut(),
            fmod(
                fmod(num(draft, c"boardAngle".as_ptr().cast_mut()), 180.0f64) + 180.0f64,
                180.0f64,
            ),
        );
    }
    unset(draft, c"resetHeight".as_ptr().cast_mut());
    unset(draft, c"autoAngle".as_ptr().cast_mut());
    if !get(draft, c"maxPlankLength".as_ptr().cast_mut()).is_null() {
        if num(draft, c"maxPlankLength".as_ptr().cast_mut()) == 0.0f64 {
            unset(draft, c"maxPlankLength".as_ptr().cast_mut());
            unset(original, c"maxPlankLength".as_ptr().cast_mut());
        } else if num(draft, c"maxPlankLength".as_ptr().cast_mut()) < 24.0f64 {
            setnum(draft, c"maxPlankLength".as_ptr().cast_mut(), 24.0f64);
        }
    }
    if count(draft) == 0 {
        unset(temp, c"deck".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn convert_deck_room(p: *mut Json, o: *mut Json) -> *mut Json {
    if o.is_null()
        || find_id(get(p, c"decks".as_ptr().cast_mut()), id(o)) != o
        || (is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut()) as i32) != 0
    {
        return null_mut::<Json>();
    }
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    let opts: *mut Json = node(OBJECT);
    let cfg: *mut Json = put(opts, c"settings".as_ptr().cast_mut(), node(OBJECT));
    let mut keys: [*mut i8; 20] = [
        c"boardWidth".as_ptr().cast_mut(),
        c"boardGap".as_ptr().cast_mut(),
        c"boardAngle".as_ptr().cast_mut(),
        c"overhang".as_ptr().cast_mut(),
        c"joistSize".as_ptr().cast_mut(),
        c"joistSpacing".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"beamSpacing".as_ptr().cast_mut(),
        c"posts".as_ptr().cast_mut(),
        c"postSpacing".as_ptr().cast_mut(),
        c"footings".as_ptr().cast_mut(),
        c"skirt".as_ptr().cast_mut(),
        c"borderPlanks".as_ptr().cast_mut(),
        c"noBorderAgainstWalls".as_ptr().cast_mut(),
        c"maxPlankLength".as_ptr().cast_mut(),
        c"beamSize".as_ptr().cast_mut(),
        c"beamPlies".as_ptr().cast_mut(),
        c"beamPosition".as_ptr().cast_mut(),
        c"beamEdgeOffset".as_ptr().cast_mut(),
        c"postSize".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 20]>() / size_of::<*mut i8>()) as i32)) {
            if !get(o, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                put(
                    cfg,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    copy(get(o, *(&raw mut keys as *mut *mut i8).offset(i as isize))),
                );
            }
            i += 1;
        }
    }
    if !get(o, c"height".as_ptr().cast_mut()).is_null() {
        setnum(
            opts,
            c"height".as_ptr().cast_mut(),
            num(o, c"height".as_ptr().cast_mut()),
        );
    }
    let mut mat: *mut i8 = surface_override(p, o, c"decking".as_ptr().cast_mut());
    if (*mat) == 0 {
        mat = text(o, c"material".as_ptr().cast_mut());
    }
    setstr(
        opts,
        c"material".as_ptr().cast_mut(),
        if (*mat as i32) != 0 {
            mat
        } else {
            deck_base_material(o)
        },
    );
    setstr(
        opts,
        c"edges".as_ptr().cast_mut(),
        if (option(o, c"railing".as_ptr().cast_mut(), true) as i32) != 0 {
            c"railing".as_ptr().cast_mut()
        } else {
            c"open".as_ptr().cast_mut()
        },
    );
    setnum(
        opts,
        c"railHeight".as_ptr().cast_mut(),
        number(o, c"railingHeight".as_ptr().cast_mut(), 36.0f64),
    );
    setstr(
        opts,
        c"style".as_ptr().cast_mut(),
        text(o, c"railingStyle".as_ptr().cast_mut()),
    );
    let steps: *mut Json = get(o, c"steps".as_ptr().cast_mut());
    setbool(
        opts,
        c"steps".as_ptr().cast_mut(),
        !steps.is_null() && (*steps).kind == OBJECT,
    );
    if flag(opts, c"steps".as_ptr().cast_mut()) {
        put(opts, c"priorSteps".as_ptr().cast_mut(), copy(steps));
    }
    let tag: *mut Json = add_deck_room(
        p,
        l,
        text(o, c"kind".as_ptr().cast_mut()),
        get(o, c"pts".as_ptr().cast_mut()),
        opts,
    );
    if !tag.is_null() {
        let mut slots: [*mut i8; 3] = [
            c"framing".as_ptr().cast_mut(),
            c"fascia".as_ptr().cast_mut(),
            c"skirt".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let paint: *mut i8 = surface_override(
                        p,
                        o,
                        *(&raw mut slots as *mut *mut i8).offset(i as isize),
                    );
                    if (*paint) != 0 {
                        assign_surface(
                            p,
                            tag,
                            *(&raw mut slots as *mut *mut i8).offset(i as isize),
                            paint,
                        );
                    }
                }
                i += 1;
            }
        }
        erase(p, o);
    }
    drop(opts);
    return tag;
}

#[no_mangle]
pub unsafe extern "C" fn deck_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) {
        let mut fields: [Setting; 13] = [Setting { page: wide_ptr!("Edge"), path: c"deckRail.edge".as_ptr().cast_mut(), label: wide_ptr!("Edge type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"railing=Railing|open=Open edge|gate=Gate|steps=Steps to grade".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"deckRail.style".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Railing height"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 3.5f64, min: 1.0f64, max: 24.0f64, ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"deckRail.postSpacing".as_ptr().cast_mut(), label: wide_ptr!("Maximum post spacing"), type_: POSITIVE, initial: 72.0f64, min: 24.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"deckRail.postToBeam".as_ptr().cast_mut(), label: wide_ptr!("Posts up to beam"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"autoPosts".as_ptr().cast_mut(), label: wide_ptr!("Follow porch for posts"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Edge"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_finish.railing".as_ptr().cast_mut(), label: wide_ptr!("Railing"), type_: CHOICE, ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_finish.balusters".as_ptr().cast_mut(), label: wide_ptr!("Balusters"), type_: CHOICE, ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_finish.posts".as_ptr().cast_mut(), label: wide_ptr!("Posts"), type_: CHOICE, ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_finish.beam".as_ptr().cast_mut(), label: wide_ptr!("Beam"), type_: CHOICE, ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_clear".as_ptr().cast_mut(), label: wide_ptr!("Restore original materials"), type_: CHECK_BOX, ..zeroed() }];
        let t: *mut Json = copy(o);
        let mut inferred: bool = false;
        if get(
            get(o, c"deckRail".as_ptr().cast_mut()),
            c"postToBeam".as_ptr().cast_mut(),
        )
        .is_null()
        {
            {
                let mut j: i32 = 0;
                'cycle1: while j < app.faces.edges {
                    if (*app.faces.edge.offset(j as isize)).wall == o {
                        let b: Bay = bay_context(
                            plan(),
                            &raw mut app.faces,
                            *app.faces.edge.offset(j as isize),
                            num(floor_data(), c"elevation".as_ptr().cast_mut()),
                        );
                        if b.overhead {
                            inferred = true;
                            setbool(
                                ensure(t, c"deckRail".as_ptr().cast_mut(), OBJECT),
                                c"postToBeam".as_ptr().cast_mut(),
                                true,
                            );
                            break 'cycle1;
                        }
                    }
                    j += 1;
                }
            }
        }
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Deck Railing Specification"),
            target: t,
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32),
            ..zeroed()
        };
        if inspect_finishes(&raw mut ui, o) {
            if (flag(t, c"autoPosts".as_ptr().cast_mut()) as i32) != 0
                || ((inferred as i32) != 0
                    && (flag(
                        get(t, c"deckRail".as_ptr().cast_mut()),
                        c"postToBeam".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
            {
                unset(
                    get(t, c"deckRail".as_ptr().cast_mut()),
                    c"postToBeam".as_ptr().cast_mut(),
                );
                unset(
                    get(o, c"deckRail".as_ptr().cast_mut()),
                    c"postToBeam".as_ptr().cast_mut(),
                );
            }
            unset(t, c"autoPosts".as_ptr().cast_mut());
            merge_fields(o, t);
            changed(true);
        }
        drop(t);
        return true;
    }
    if find_id(get(plan(), c"decks".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    let temp: *mut Json = node(OBJECT);
    let defaults: *mut Json = node(OBJECT);
    let mut t: *mut Json = put(defaults, c"deck".as_ptr().cast_mut(), copy(o));
    let mats: *mut Json = finish_choices(
        c"Use default material".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    let mut d: Deck = (if (visiting_specs() as i32) != 0 {
        walking_deck(plan(), o, null_mut::<Faces>(), -1i32)
    } else {
        deck_layout(plan(), o, null_mut::<Faces>(), -1i32)
    });
    let patio: bool = is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut());
    let porch: bool = is(o, c"kind".as_ptr().cast_mut(), c"porch".as_ptr().cast_mut());
    setstr(
        t,
        c"material".as_ptr().cast_mut(),
        if !d.material.is_null() {
            d.material
        } else {
            deck_base_material(o)
        },
    );
    let steps: *mut Json = get(o, c"steps".as_ptr().cast_mut());
    let has_steps: bool = !steps.is_null() && (*steps).kind == OBJECT;
    setbool(defaults, c"steps".as_ptr().cast_mut(), has_steps);
    let mut edge: i32 = 0;
    if has_steps {
        edge = clamp(
            num(steps, c"edge".as_ptr().cast_mut()),
            0.0f64,
            (1024 - 1) as f64,
        ) as i32;
    } else if !patio {
        let mut b: Border = legacy_border(plan(), o);
        edge = choose_steps(
            get(plan(), c"walls".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
            b,
            (if (porch as i32) != 0 { 60 } else { 48 }) as f64,
        );
        free_border(&raw mut b);
    }
    setnum(
        defaults,
        c"edge".as_ptr().cast_mut(),
        ((if edge < 0 { 1 } else { (edge + 1) }) as f64),
    );
    let mut main_fields: [Setting; 13] = [Setting { page: wide_ptr!("General"), path: c"deck.kind".as_ptr().cast_mut(), label: wide_ptr!("Type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"deck=Deck|porch=Porch|patio=Patio".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"deck.material".as_ptr().cast_mut(), label: wide_ptr!("Surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("General"), path: c"deck.thickness".as_ptr().cast_mut(), label: wide_ptr!("Slab thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 24.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"_deckArea".as_ptr().cast_mut(), label: wide_ptr!("Area"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"_deckPerimeter".as_ptr().cast_mut(), label: wide_ptr!("Perimeter"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Railing"), path: c"deck.railing".as_ptr().cast_mut(), label: wide_ptr!("Rail open edges"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Railing"), path: c"deck.railingStyle".as_ptr().cast_mut(), label: wide_ptr!("Style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Railing"), path: c"deck.railingHeight".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Railing"), path: c"deck.railingMaterial".as_ptr().cast_mut(), label: wide_ptr!("Material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Steps"), path: c"steps".as_ptr().cast_mut(), label: wide_ptr!("Steps down to grade"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Steps"), path: c"edge".as_ptr().cast_mut(), label: wide_ptr!("Edge number"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max:  count(get(o, c"pts".as_ptr().cast_mut())) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Steps"), path: c"deck.steps.width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial:  (if  (porch as i32) != 0  { 60 } else { 48 }) as f64 , min: 18.0f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Steps"), path: c"deck.steps.at".as_ptr().cast_mut(), label: wide_ptr!("Position (0 to 1)"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..zeroed() }];
    let mut fields: [Setting; 52] = [zeroed::<Setting>(); 52];
    let mut n: i32 = (if (patio as i32) != 0 {
        5
    } else {
        ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32)
    });
    memcpy(
        (&raw mut fields as *mut Setting) as *mut c_void,
        (&raw mut main_fields as *mut Setting) as *mut c_void,
        ((n as usize) * size_of::<Setting>()),
    );
    let mut state: PlatformEdit = zeroed::<PlatformEdit>();
    n += platform_settings(
        (&raw mut fields as *mut Setting).offset(n as isize),
        (((size_of::<[Setting; 52]>() / size_of::<Setting>()) as i32) - n),
        &raw mut state,
        defaults,
        &raw mut d,
    );
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Deck, Porch and Patio Specification"),
        target: temp,
        fields: &raw mut fields as *mut Setting,
        count: n,
        defaults: defaults,
        context: &raw mut state as *mut c_void,
        on_edit: platform_changed as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        t = ensure(temp, c"deck".as_ptr().cast_mut(), OBJECT);
        let switch_kind: bool = !get(t, c"kind".as_ptr().cast_mut()).is_null()
            && !is(
                t,
                c"kind".as_ptr().cast_mut(),
                text(o, c"kind".as_ptr().cast_mut()),
            );
        let slab: bool = (if !get(t, c"kind".as_ptr().cast_mut()).is_null() {
            (is(t, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut()) as i32)
        } else {
            (patio as i32)
        }) != 0;
        let mut ok: bool = true;
        if switch_kind {
            if get(t, c"height".as_ptr().cast_mut()).is_null() {
                unset(o, c"height".as_ptr().cast_mut());
            }
            if get(t, c"material".as_ptr().cast_mut()).is_null()
                && ((slab as i32) != (patio as i32)
                    || strcmp(
                        if !d.material.is_null() {
                            d.material
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        deck_base_material(o),
                    ) == 0)
            {
                setstr(t, c"material".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
            }
        }
        if !get(t, c"material".as_ptr().cast_mut()).is_null() {
            ok = ((assign_surface(plan(), o, c"decking".as_ptr().cast_mut(), null_mut::<i8>())
                as i32)
                != 0
                && (assign_surface(plan(), o, c"surface".as_ptr().cast_mut(), null_mut::<i8>())
                    as i32)
                    != 0);
            if (*text(t, c"material".as_ptr().cast_mut())) == 0
                || strcmp(
                    text(t, c"material".as_ptr().cast_mut()),
                    deck_base_material(if (switch_kind as i32) != 0 { t } else { o }),
                ) == 0
            {
                unset(o, c"material".as_ptr().cast_mut());
                unset(t, c"material".as_ptr().cast_mut());
            } else {
                ok = (ok as i32) != 0
                    && (catalog_install(
                        plan(),
                        catalog_material(plan(), text(t, c"material".as_ptr().cast_mut())),
                    ) as i32)
                        != 0;
            }
        }
        if !get(t, c"railingMaterial".as_ptr().cast_mut()).is_null() {
            ok = ((ok as i32) != 0
                && (assign_surface(plan(), o, c"railing".as_ptr().cast_mut(), null_mut::<i8>())
                    as i32)
                    != 0);
            if (*text(t, c"railingMaterial".as_ptr().cast_mut())) == 0 {
                unset(t, c"railingMaterial".as_ptr().cast_mut());
                unset(o, c"railingMaterial".as_ptr().cast_mut());
            } else {
                ok = (ok as i32) != 0
                    && (catalog_install(
                        plan(),
                        catalog_material(plan(), text(t, c"railingMaterial".as_ptr().cast_mut())),
                    ) as i32)
                        != 0;
            }
        }
        if (option(temp, c"steps".as_ptr().cast_mut(), has_steps) as i32) != 0 && !slab {
            let st: *mut Json = ensure(t, c"steps".as_ptr().cast_mut(), OBJECT);
            setnum(
                st,
                c"edge".as_ptr().cast_mut(),
                number(
                    temp,
                    c"edge".as_ptr().cast_mut(),
                    num(defaults, c"edge".as_ptr().cast_mut()),
                ) - 1.0f64,
            );
            if get(st, c"width".as_ptr().cast_mut()).is_null()
                && get(steps, c"width".as_ptr().cast_mut()).is_null()
            {
                setnum(
                    st,
                    c"width".as_ptr().cast_mut(),
                    (if (is(
                        if (switch_kind as i32) != 0 { t } else { o },
                        c"kind".as_ptr().cast_mut(),
                        c"porch".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        60
                    } else {
                        48
                    }) as f64,
                );
            }
            if get(st, c"at".as_ptr().cast_mut()).is_null()
                && get(steps, c"at".as_ptr().cast_mut()).is_null()
            {
                setnum(st, c"at".as_ptr().cast_mut(), 0.5f64);
            }
        } else {
            unset(t, c"steps".as_ptr().cast_mut());
            unset(o, c"steps".as_ptr().cast_mut());
        }
        finish_platform_settings(&raw mut state, o, temp);
        merge_fields(o, get(temp, c"deck".as_ptr().cast_mut()));
        changed(ok);
    }
    free_deck(&raw mut d);
    drop(defaults);
    drop(temp);
    release_finish_choices(mats);
    return true;
}

unsafe fn active_deck(cmd: i32) -> *mut DeckPreset {
    return (if cmd == DECK {
        (&raw mut app.deck_preset as *mut DeckPreset)
    } else {
        (if cmd == DRAW_PORCH {
            (&raw mut app.deck_preset as *mut DeckPreset).offset(1isize)
        } else {
            (if cmd == PATIO {
                (&raw mut app.deck_preset as *mut DeckPreset).offset(2isize)
            } else {
                null_mut::<DeckPreset>()
            })
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn deck_preset(command: i32) -> *mut Json {
    let d: *mut DeckPreset = active_deck(command);
    if d.is_null() {
        return null_mut::<Json>();
    }
    let patio: bool = command == PATIO;
    let o: *mut Json = node(OBJECT);
    if (*d).fixed {
        setnum(o, c"height".as_ptr().cast_mut(), (*d).height);
    }
    setstr(
        o,
        c"material".as_ptr().cast_mut(),
        if (*(&raw mut (*d).material as *mut i8) as i32) != 0 {
            (&raw mut (*d).material as *mut i8)
        } else {
            (if command == DECK {
                c"decking-cedar".as_ptr().cast_mut()
            } else {
                c"concrete-broom".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        o,
        c"edges".as_ptr().cast_mut(),
        if (*(&raw mut (*d).edges as *mut i8) as i32) != 0 {
            (&raw mut (*d).edges as *mut i8)
        } else {
            (if (patio as i32) != 0 {
                c"open".as_ptr().cast_mut()
            } else {
                (if command == DECK {
                    c"railing".as_ptr().cast_mut()
                } else {
                    c"auto".as_ptr().cast_mut()
                })
            })
        },
    );
    setbool(
        o,
        c"steps".as_ptr().cast_mut(),
        (if (*(&raw mut (*d).edges as *mut i8) as i32) != 0 {
            ((*d).steps as i32)
        } else {
            (!patio as i32)
        }) != 0,
    );
    setstr(
        o,
        c"style".as_ptr().cast_mut(),
        if (*(&raw mut (*d).style as *mut i8) as i32) != 0 {
            (&raw mut (*d).style as *mut i8)
        } else {
            c"balusters".as_ptr().cast_mut()
        },
    );
    setnum(
        o,
        c"railHeight".as_ptr().cast_mut(),
        if (*d).rail != 0.0 { (*d).rail } else { 36.0f64 },
    );
    return o;
}

unsafe fn edit_deck_preset(reset: bool) {
    let d: *mut DeckPreset = active_deck(app.variant);
    if d.is_null() {
        return;
    }
    if reset {
        (*d) = zeroed::<DeckPreset>();
    } else {
        let o: *mut Json = deck_preset(app.variant);
        let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
        let patio: bool = app.variant == PATIO;
        let height: f64 = if (patio as i32) != 0 {
            (number(
                settings(plan()),
                c"grade".as_ptr().cast_mut(),
                grade_height(plan()),
            ) - num(floor_data(), c"elevation".as_ptr().cast_mut()))
        } else {
            (if app.variant == DRAW_PORCH {
                (-1i32 as f64)
            } else {
                (-7.5f64)
            })
        };
        setbool(o, c"automatic".as_ptr().cast_mut(), !(*d).fixed);
        if !(*d).fixed {
            setnum(o, c"height".as_ptr().cast_mut(), height);
        }
        let mut fields: [Setting; 7] = [Setting { page: wide_ptr!("Platform"), path: c"automatic".as_ptr().cast_mut(), label:  if  (patio as i32) != 0  { wide_ptr!("At grade") } else { wide_ptr!("Automatic height") } , type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Platform"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height above floor"), type_: DISTANCE, initial: height, min:   -12000i32  as f64 , max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Platform"), path: c"material".as_ptr().cast_mut(), label: wide_ptr!("Surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Platform"), path: c"edges".as_ptr().cast_mut(), label: wide_ptr!("Open edges"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Railing above 30 inches|railing=Railing|open=No railing".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Platform"), path: c"steps".as_ptr().cast_mut(), label: wide_ptr!("Steps down to grade"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Platform"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Platform"), path: c"railHeight".as_ptr().cast_mut(), label: wide_ptr!("Railing height"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 120.0f64, ..zeroed() }];
        let mut ui: Inspector = Inspector {
            title: if (patio as i32) != 0 {
                wide_ptr!("New Patio Settings")
            } else {
                (if app.variant == DRAW_PORCH {
                    wide_ptr!("New Porch Settings")
                } else {
                    wide_ptr!("New Deck Settings")
                })
            },
            target: o,
            fields: &raw mut fields as *mut Setting,
            count: (if (patio as i32) != 0 {
                3
            } else {
                ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32)
            }),
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            (*d).fixed = !flag(o, c"automatic".as_ptr().cast_mut());
            (*d).height = num(o, c"height".as_ptr().cast_mut());
            (*d).steps = flag(o, c"steps".as_ptr().cast_mut());
            (*d).rail = num(o, c"railHeight".as_ptr().cast_mut());
            snprintf(
                &raw mut (*d).material as *mut i8,
                size_of::<[i8; 256]>(),
                c"%s".as_ptr().cast_mut(),
                text(o, c"material".as_ptr().cast_mut()),
            );
            snprintf(
                &raw mut (*d).edges as *mut i8,
                size_of::<[i8; 16]>(),
                c"%s".as_ptr().cast_mut(),
                text(o, c"edges".as_ptr().cast_mut()),
            );
            snprintf(
                &raw mut (*d).style as *mut i8,
                size_of::<[i8; 32]>(),
                c"%s".as_ptr().cast_mut(),
                text(o, c"style".as_ptr().cast_mut()),
            );
        }
        drop(o);
        release_finish_choices(mats);
    }
    update_ui();
    redraw();
}

unsafe extern "C" fn finish_deck(pts: *mut Json) {
    if polygon_signed_area(pts) < 576.0f64 {
        notice(wide_ptr!("Draw a platform of at least four square feet."));
        return;
    }
    let opts: *mut Json = deck_preset(app.variant);
    if !opts.is_null() && !app.tool_options.is_null() {
        merge_fields(opts, app.tool_options);
    }
    let mut o: *mut Json = null_mut::<Json>();
    if app.variant == PATIO {
        o = create(plan(), c"decks".as_ptr().cast_mut(), level_id());
        setstr(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut());
        put(o, c"pts".as_ptr().cast_mut(), copy(pts));
        if !get(opts, c"height".as_ptr().cast_mut()).is_null() {
            setnum(
                o,
                c"height".as_ptr().cast_mut(),
                num(opts, c"height".as_ptr().cast_mut()),
            );
        }
        if (*text(opts, c"material".as_ptr().cast_mut())) != 0 {
            setstr(
                o,
                c"material".as_ptr().cast_mut(),
                text(opts, c"material".as_ptr().cast_mut()),
            );
        }
    } else {
        o = add_deck_room(
            plan(),
            floor_data(),
            if app.variant == DRAW_PORCH {
                c"porch".as_ptr().cast_mut()
            } else {
                c"deck".as_ptr().cast_mut()
            },
            pts,
            opts,
        );
    }
    drop(opts);
    if !o.is_null() {
        select_one(o);
    }
    changed((o != (null_mut::<c_void>() as *mut Json)));
}

#[no_mangle]
pub unsafe extern "C" fn deck_command(cmd: i32) -> bool {
    if cmd == NEW_DECK_OPTIONS || cmd == RESET_DECK_OPTIONS {
        edit_deck_preset(cmd == RESET_DECK_OPTIONS);
        return true;
    }
    if cmd == DECK_TO_ROOM {
        let old: *mut Json = app.sel;
        if old.is_null()
            || find_id(get(plan(), c"decks".as_ptr().cast_mut()), id(old)) != old
            || (is(
                old,
                c"kind".as_ptr().cast_mut(),
                c"patio".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return true;
        }
        select_one(null_mut::<Json>());
        let tag: *mut Json = convert_deck_room(plan(), old);
        if !tag.is_null() {
            select_one(tag);
        }
        changed((tag != (null_mut::<c_void>() as *mut Json)));
        return true;
    }
    if cmd == DECK_RAIL {
        start_variant(HALF_WALL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == DECK || cmd == DRAW_PORCH || cmd == PATIO {
        start_sketch(
            if cmd == PATIO { PATIO } else { DECK },
            cmd,
            true,
            finish_deck as *mut c_void,
            null_mut::<Json>(),
        );
        return true;
    }
    if cmd != DECK_DETAILS {
        return false;
    }
    if deck_specification(app.sel) {
        return true;
    }
    let i: i32 = room_at(&raw mut app.faces, app.mouse);
    if !app.sel.is_null() && (is_platform(plan(), app.sel) as i32) != 0 {
        room_specification(app.sel, -1i32);
    } else if i >= 0 && (is_platform(plan(), (*app.faces.room.offset(i as isize)).tag) as i32) != 0
    {
        room_specification(null_mut::<Json>(), i);
    } else {
        notice(wide_ptr!("Select a deck, porch or railing first."));
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn deck_draw(a: V, b: V) -> bool {
    if app.variant != DECK_RAIL {
        return false;
    }
    let w: *mut Json = draw_railing(plan(), floor_data(), a, b, true);
    if !w.is_null() {
        select_one(w);
        changed(true);
    }
    return true;
}
