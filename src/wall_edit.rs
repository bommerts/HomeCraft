use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct SegmentEdit {
    pub wall: *mut Json,
    pub was: [V; 2],
    pub requested: [V; 2],
    pub to: [V; 2],
    pub anchors: [V; 2],
    pub moving: bool,
    pub held: [bool; 2],
    pub followed: [bool; 2],
    pub first_cut: i32,
    pub after_cut: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SearchBox {
    pub box_: Bounds,
    pub start: i32,
    pub end: i32,
    pub left: i32,
    pub right: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Contact {
    pub segment: *mut SegmentEdit,
    pub end: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct WallEdit {
    pub p: *mut Json,
    pub segments: *mut SegmentEdit,
    pub order: *mut *mut SegmentEdit,
    pub n: i32,
    pub tree: *mut SearchBox,
    pub nodes: i32,
    pub hits: *mut Contact,
    pub count: i32,
    pub motion: Transform,
    pub stretch: bool,
    pub merge: bool,
    pub selection: bool,
}
unsafe fn by_center(a: *mut SegmentEdit, b: *mut SegmentEdit, vertical: bool) -> i32 {
    let p: V = add(
        *(&raw mut (*a).was as *mut V).offset(0isize),
        *(&raw mut (*a).was as *mut V).offset(1isize),
    );
    let q: V = add(
        *(&raw mut (*b).was as *mut V).offset(0isize),
        *(&raw mut (*b).was as *mut V).offset(1isize),
    );
    let delta: f64 = if (vertical as i32) != 0 {
        (p.y - q.y)
    } else {
        (p.x - q.x)
    };
    return (((delta > 0.0f64) as i32) - ((delta < 0.0f64) as i32));
}

unsafe extern "C" fn center_x(a: *mut c_void, b: *mut c_void) -> i32 {
    return by_center(
        *(a as *mut *mut SegmentEdit),
        *(b as *mut *mut SegmentEdit),
        false,
    );
}

unsafe extern "C" fn center_y(a: *mut c_void, b: *mut c_void) -> i32 {
    return by_center(
        *(a as *mut *mut SegmentEdit),
        *(b as *mut *mut SegmentEdit),
        true,
    );
}

unsafe fn make_tree(edit: *mut WallEdit, begin: i32, end: i32) -> i32 {
    let r: i32 = {
        let place = &raw mut (*edit).nodes;
        let old = *place;
        *place += 1;
        old
    };
    let b: *mut SearchBox = (*edit).tree.offset(r as isize);
    (*b) = SearchBox {
        start: begin,
        end: end,
        ..zeroed()
    };
    {
        let mut i: i32 = begin;
        while i < end {
            {
                include(
                    &raw mut (*b).box_,
                    *(&raw mut (*(*(*edit).order.offset(i as isize))).was as *mut V).offset(0isize),
                );
                include(
                    &raw mut (*b).box_,
                    *(&raw mut (*(*(*edit).order.offset(i as isize))).was as *mut V).offset(1isize),
                );
            }
            i += 1;
        }
    }
    if end - begin > 8 {
        let size: V = sub((*b).box_.hi, (*b).box_.lo);
        qsort(
            (*edit).order.offset(begin as isize) as *mut c_void,
            (end - begin) as usize,
            size_of::<*mut SegmentEdit>(),
            if size.x >= size.y {
                (center_x as *mut c_void)
            } else {
                (center_y as *mut c_void)
            },
        );
        let mid: i32 = begin + (end - begin) / 2;
        (*b).left = make_tree(edit, begin, mid);
        (*b).right = make_tree(edit, mid, end);
    }
    return r;
}

unsafe fn find_contacts(edit: *mut WallEdit, root: i32, owner: *mut SegmentEdit, at0: V) {
    let b: *mut SearchBox = (*edit).tree.offset(root as isize);
    let a: V = (*b).box_.lo;
    let z: V = (*b).box_.hi;
    if at0.x < a.x - 0.5f64 || at0.y < a.y - 0.5f64 || at0.x > z.x + 0.5f64 || at0.y > z.y + 0.5f64
    {
        return;
    }
    if (*b).left != 0 {
        find_contacts(edit, (*b).left, owner, at0);
        find_contacts(edit, (*b).right, owner, at0);
    } else {
        {
            let mut i: i32 = (*b).start;
            'cycle1: while i < (*b).end {
                {
                    let o: *mut SegmentEdit = *(*edit).order.offset(i as isize);
                    if (*o).wall.is_null()
                        || owner == o
                        || !is(
                            (*o).wall,
                            c"levelId".as_ptr().cast_mut(),
                            text((*owner).wall, c"levelId".as_ptr().cast_mut()),
                        )
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let end: i32 = (if (dist(at0, *(&raw mut (*o).was as *mut V).offset(0isize))
                        < 0.5f64)
                    {
                        0
                    } else {
                        (if (dist(at0, *(&raw mut (*o).was as *mut V).offset(1isize)) < 0.5f64) {
                            1
                        } else {
                            (-1i32)
                        })
                    });
                    if (end >= 0
                        || dist(
                            at0,
                            closest(
                                at0,
                                *(&raw mut (*o).was as *mut V).offset(0isize),
                                *(&raw mut (*o).was as *mut V).offset(1isize),
                            ),
                        ) < 0.5f64)
                    {
                        (*(*edit).hits.offset({
                            let place = &raw mut (*edit).count;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = Contact {
                            segment: o,
                            end: end,
                        };
                    }
                }
                i += 1;
            }
        }
    }
}

unsafe extern "C" fn pointer_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: usize = *(a as *mut *mut Json) as usize;
    let y: usize = *(b as *mut *mut Json) as usize;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn precise_point(q: V) -> V {
    return v(
        round(q.x * 1000.0f64) / 1000.0f64,
        round(q.y * 1000.0f64) / 1000.0f64,
    );
}

unsafe fn set_target(segment: *mut SegmentEdit, end: i32, to: V) -> bool {
    if (*(&raw mut (*segment).followed as *mut bool).offset(end as isize) as i32) != 0
        && dist(*(&raw mut (*segment).to as *mut V).offset(end as isize), to) > 0.01f64
    {
        return false;
    }
    (*(&raw mut (*segment).to as *mut V).offset(end as isize)) = to;
    (*(&raw mut (*segment).followed as *mut bool).offset(end as isize)) = true;
    return true;
}

unsafe fn line_direction(ends: *mut V) -> V {
    return unit(sub(*ends.offset(1isize), *ends.offset(0isize)));
}

unsafe fn place_corner(edit: *mut WallEdit, own: *mut SegmentEdit, end: i32, slack: bool) -> bool {
    let from: V = *(&raw mut (*own).was as *mut V).offset(end as isize);
    let mut q: V = *(&raw mut (*own).requested as *mut V).offset(end as isize);
    let u: V = line_direction(&raw mut (*own).requested as *mut V);
    let old: V = line_direction(&raw mut (*own).was as *mut V);
    (*edit).count = 0;
    find_contacts(edit, 0, own, from);
    let mut held: bool = (((*edit).stretch as i32) != 0
        || ((*edit).motion.reflect as i32) != 0
        || get((*own).wall, c"curve".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    {
        let mut i: i32 = 0;
        while i < (*edit).count {
            {
                let c: Contact = *(*edit).hits.offset(i as isize);
                let o: *mut SegmentEdit = c.segment;
                if ((c.end >= 0 && !get((*o).wall, c"curve".as_ptr().cast_mut()).is_null())
                    || (((*o).moving as i32) != 0
                        && (c.end < 0
                            || fabs(cross(line_direction(&raw mut (*o).was as *mut V), old))
                                > 0.009f64
                            || (*edit).motion.angle != 0.0f64)))
                {
                    held = true;
                }
            }
            i += 1;
        }
    }
    if !held {
        let mut found: bool = false;
        let mut conflict: bool = false;
        let mut chosen: V = zeroed::<V>();
        let normal: f64 = fabs(cross(u, sub(from, q)));
        {
            let mut i: i32 = 0;
            'cycle2: while i < (*edit).count {
                {
                    let c: Contact = *(*edit).hits.offset(i as isize);
                    let o: *mut SegmentEdit = c.segment;
                    if (*o).moving {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let mut d: V = line_direction(&raw mut (*o).was as *mut V);
                    if c.end == 0 {
                        d = mul(d, -1i32 as f64);
                    }
                    let det: f64 = cross(d, u);
                    if fabs(det) < 0.0871557f64 || fabs(cross(d, old)) < 0.0871557f64 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let pivot0: V = *(&raw mut (*o).was as *mut V)
                        .offset((if c.end == 0 { 1 } else { 0 }) as isize);
                    let s: f64 = cross(sub(q, pivot0), u) / det;
                    let candidate: V = add(pivot0, mul(d, s));
                    if (slack as i32) != 0 && dist(candidate, from) > 4.0f64 * normal + 0.01f64 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if c.end < 0 {
                        if (s < (-0.001f64)
                            || s > dist(
                                *(&raw mut (*o).was as *mut V).offset(0isize),
                                *(&raw mut (*o).was as *mut V).offset(1isize),
                            ) + 0.001f64)
                        {
                            return false;
                        }
                    } else if s < 1.0f64 {
                        return false;
                    }
                    if !found {
                        chosen = candidate;
                    } else if dist(chosen, candidate) > 0.01f64 {
                        conflict = true;
                    }
                    found = true;
                }
                i += 1;
            }
        }
        if (found as i32) != 0 && !conflict {
            q = precise_point(chosen);
            (*(&raw mut (*own).held as *mut bool).offset(end as isize)) = dist(
                q,
                *(&raw mut (*own).requested as *mut V).offset(end as isize),
            ) > 0.001f64;
        }
    }
    (*(&raw mut (*own).to as *mut V).offset(end as isize)) = q;
    {
        let mut i: i32 = 0;
        while i < (*edit).count {
            {
                let c: Contact = *(*edit).hits.offset(i as isize);
                if !(*c.segment).moving && c.end >= 0 && !set_target(c.segment, c.end, q) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn place_branch(
    edit: *mut WallEdit,
    branch: *mut SegmentEdit,
    end: i32,
    slack: bool,
) -> bool {
    if *(&raw mut (*branch).followed as *mut bool).offset(end as isize) {
        return true;
    }
    let from: V = *(&raw mut (*branch).was as *mut V).offset(end as isize);
    let pivot0: V = *(&raw mut (*branch).was as *mut V).offset((1 - end) as isize);
    let d: V = unit(sub(from, pivot0));
    (*edit).count = 0;
    find_contacts(edit, 0, branch, from);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*edit).count {
            {
                let c: Contact = *(*edit).hits.offset(i as isize);
                let o: *mut SegmentEdit = c.segment;
                if c.end >= 0
                    || (!(*o).moving
                        && !(*(&raw mut (*o).followed as *mut bool).offset(0isize))
                        && !(*(&raw mut (*o).followed as *mut bool).offset(1isize)))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = line_direction(&raw mut (*o).to as *mut V);
                let den: f64 = cross(d, u);
                if (fabs(den) < 0.0871557f64
                    || fabs(cross(d, line_direction(&raw mut (*o).was as *mut V))) < 0.0871557f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let run: f64 =
                    cross(sub(*(&raw mut (*o).to as *mut V).offset(0isize), pivot0), u) / den;
                let mut x: V = add(pivot0, mul(d, run));
                let pos: f64 = dot(sub(x, *(&raw mut (*o).to as *mut V).offset(0isize)), u);
                if (pos < (-0.5f64)
                    || pos
                        > dist(
                            *(&raw mut (*o).to as *mut V).offset(0isize),
                            *(&raw mut (*o).to as *mut V).offset(1isize),
                        ) + 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (slack as i32) != 0
                    && dist(x, from)
                        > 4.0f64
                            * fabs(cross(
                                u,
                                sub(*(&raw mut (*o).to as *mut V).offset(0isize), from),
                            ))
                            + 0.01f64
                {
                    x = add(
                        *(&raw mut (*o).to as *mut V).offset(0isize),
                        mul(
                            sub(
                                *(&raw mut (*o).to as *mut V).offset(1isize),
                                *(&raw mut (*o).to as *mut V).offset(0isize),
                            ),
                            dist(*(&raw mut (*o).was as *mut V).offset(0isize), from)
                                / fmax(
                                    0.001f64,
                                    dist(
                                        *(&raw mut (*o).was as *mut V).offset(0isize),
                                        *(&raw mut (*o).was as *mut V).offset(1isize),
                                    ),
                                ),
                        ),
                    );
                } else if run < 1.0f64 {
                    return false;
                }
                if !set_target(branch, end, precise_point(x)) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn resolve_joints(edit: *mut WallEdit, slack: bool) -> bool {
    {
        let mut i: i32 = 0;
        while i < (*edit).n {
            {
                let s: *mut SegmentEdit = (*edit).segments.offset(i as isize);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            (*(&raw mut (*s).to as *mut V).offset(k as isize)) =
                                *(&raw mut (*s).requested as *mut V).offset(k as isize);
                            (*(&raw mut (*s).held as *mut bool).offset(k as isize)) = {
                                let value = false;
                                (*(&raw mut (*s).followed as *mut bool).offset(k as isize)) = value;
                                value
                            };
                            (*(&raw mut (*s).anchors as *mut V).offset(k as isize)) =
                                if ((*s).moving as i32) != 0 && !(*edit).stretch {
                                    (*(&raw mut (*s).requested as *mut V).offset(k as isize))
                                } else {
                                    (*(&raw mut (*s).was as *mut V).offset(k as isize))
                                };
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*edit).n {
            {
                let s: *mut SegmentEdit = (*edit).segments.offset(i as isize);
                if !(*s).moving {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if !place_corner(edit, s, 0, slack) || !place_corner(edit, s, 1, slack) {
                    return false;
                }
                if (dot(
                    sub(
                        *(&raw mut (*s).to as *mut V).offset(1isize),
                        *(&raw mut (*s).to as *mut V).offset(0isize),
                    ),
                    line_direction(&raw mut (*s).requested as *mut V),
                ) < 1.0f64 - 1e-06f64)
                {
                    return false;
                }
                if (*(&raw mut (*s).held as *mut bool).offset(0isize) as i32) != 0
                    && (*(&raw mut (*s).held as *mut bool).offset(1isize) as i32) != 0
                    && (*edit).motion.angle == 0.0
                {
                    let n: V = perp(line_direction(&raw mut (*s).was as *mut V));
                    let delta: V = mul(n, dot(n, (*edit).motion.delta));
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            (*(&raw mut (*s).anchors as *mut V).offset(k as isize)) =
                                add(*(&raw mut (*s).was as *mut V).offset(k as isize), delta);
                            k += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < (*edit).n {
            {
                let s: *mut SegmentEdit = (*edit).segments.offset(i as isize);
                if (*s).moving {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                if !place_branch(edit, s, 0, slack) || !place_branch(edit, s, 1, slack) {
                    return false;
                }
                if (((*(&raw mut (*s).followed as *mut bool).offset(0isize) as i32) != 0
                    || (*(&raw mut (*s).followed as *mut bool).offset(1isize) as i32) != 0)
                    && dist(
                        *(&raw mut (*s).to as *mut V).offset(0isize),
                        *(&raw mut (*s).to as *mut V).offset(1isize),
                    ) < 1.0f64 - 1e-06f64)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe extern "C" fn by_identifier(a: *mut c_void, b: *mut c_void) -> i32 {
    return strcmp(
        id((*(*(a as *mut *mut SegmentEdit))).wall),
        id((*(*(b as *mut *mut SegmentEdit))).wall),
    );
}

unsafe fn host_edit(by_id: *mut *mut SegmentEdit, n: i32, key: *mut i8) -> *mut SegmentEdit {
    let mut lo: i32 = 0;
    let mut hi: i32 = n;
    while lo < hi {
        let mid: i32 = lo + (hi - lo) / 2;
        let cmp: i32 = strcmp(key, id((*(*by_id.offset(mid as isize))).wall));
        if cmp == 0 {
            return *by_id.offset(mid as isize);
        }
        if cmp < 0 {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    return null_mut::<SegmentEdit>();
}

unsafe fn affected(s: *mut SegmentEdit) -> bool {
    return !s.is_null()
        && (((*s).moving as i32) != 0
            || (*(&raw mut (*s).followed as *mut bool).offset(0isize) as i32) != 0
            || (*(&raw mut (*s).followed as *mut bool).offset(1isize) as i32) != 0);
}

unsafe fn station(s: *mut SegmentEdit, pos: f64) -> f64 {
    if (dist(
        *(&raw mut (*s).anchors as *mut V).offset(0isize),
        *(&raw mut (*s).to as *mut V).offset(0isize),
    ) < 1e-08f64
        && dist(
            *(&raw mut (*s).anchors as *mut V).offset(1isize),
            *(&raw mut (*s).to as *mut V).offset(1isize),
        ) < 1e-08f64)
    {
        return pos;
    }
    let at0: V = add(
        *(&raw mut (*s).anchors as *mut V).offset(0isize),
        mul(line_direction(&raw mut (*s).anchors as *mut V), pos),
    );
    return round(
        1000.0f64
            * dot(
                sub(at0, *(&raw mut (*s).to as *mut V).offset(0isize)),
                line_direction(&raw mut (*s).to as *mut V),
            ),
    ) / 1000.0f64;
}

unsafe fn openings_fit(edit: *mut WallEdit, by_id: *mut *mut SegmentEdit, apply: bool) -> bool {
    let ops: *mut Json = get((*edit).p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let s: *mut SegmentEdit =
                    host_edit(by_id, (*edit).n, text(o, c"wallId".as_ptr().cast_mut()));
                if !affected(s) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pos: f64 = station(s, num(o, c"offset".as_ptr().cast_mut()));
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                if (pos < r - 0.01f64
                    || pos + r
                        > dist(
                            *(&raw mut (*s).to as *mut V).offset(0isize),
                            *(&raw mut (*s).to as *mut V).offset(1isize),
                        ) + 0.01f64)
                {
                    return false;
                }
                if (apply as i32) != 0
                    && fabs(num(o, c"offset".as_ptr().cast_mut()) - pos) > 1e-08f64
                {
                    setnum(o, c"offset".as_ptr().cast_mut(), pos);
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn shift_stops(edit: *mut WallEdit, by_id: *mut *mut SegmentEdit) {
    let regions: *mut Json = get((*edit).p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(regions) {
            {
                let r: *mut Json = at(regions, i);
                let s: *mut SegmentEdit =
                    host_edit(by_id, (*edit).n, text(r, c"wallId".as_ptr().cast_mut()));
                if !affected(s) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !flag(r, c"full".as_ptr().cast_mut())
                    || !get(r, c"from".as_ptr().cast_mut()).is_null()
                {
                    setnum(
                        r,
                        c"s0".as_ptr().cast_mut(),
                        station(s, num(r, c"s0".as_ptr().cast_mut())),
                    );
                }
                if !flag(r, c"full".as_ptr().cast_mut())
                    || !get(r, c"to".as_ptr().cast_mut()).is_null()
                {
                    setnum(
                        r,
                        c"s1".as_ptr().cast_mut(),
                        station(s, num(r, c"s1".as_ptr().cast_mut())),
                    );
                }
            }
            i += 1;
        }
    }
    let dims: *mut Json = get((*edit).p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let anchors: *mut Json = get(at(dims, i), c"anchors".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(anchors) {
                        {
                            let a: *mut Json = at(anchors, j);
                            if !is(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let s: *mut SegmentEdit =
                                host_edit(by_id, (*edit).n, text(a, c"w".as_ptr().cast_mut()));
                            if affected(s) {
                                setnum(
                                    a,
                                    c"s".as_ptr().cast_mut(),
                                    station(s, num(a, c"s".as_ptr().cast_mut())),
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

unsafe fn merge_ends(edit: *mut WallEdit, paste: bool) {
    if !(*edit).merge
        || !option(
            settings((*edit).p),
            c"autoMergeCollinearWalls".as_ptr().cast_mut(),
            true,
        )
    {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*edit).n {
            {
                let s: *mut SegmentEdit = (*edit).segments.offset(i as isize);
                if !(*s).moving || !get((*s).wall, c"curve".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            if (!paste
                                && dist(
                                    *(&raw mut (*s).was as *mut V).offset(end as isize),
                                    *(&raw mut (*s).to as *mut V).offset(end as isize),
                                ) < 0.001f64)
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*edit).count = 0;
                            find_contacts(
                                edit,
                                0,
                                s,
                                *(&raw mut (*s).to as *mut V).offset(end as isize),
                            );
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < (*edit).count {
                                    {
                                        let c: Contact = *(*edit).hits.offset(k as isize);
                                        if ((*c.segment).wall.is_null()
                                            || (affected(c.segment) as i32) != 0
                                            || c.end < 0)
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        if join_wall((*edit).p, (*s).wall, (*c.segment).wall) {
                                            (*c.segment).wall = null_mut::<Json>();
                                            break 'cycle3;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

/* A partition can slide along a wall that was split at its joint.
A rectangular finish stays at its world position even when the
wall segment under it changes. */

unsafe fn next_segment(p: *mut Json, w: *mut Json, end: i32, forward: *mut bool) -> *mut Json {
    let mut result: *mut Json = null_mut::<Json>();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let joint: V = pt(
        w,
        if end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    let u: V = mul(unit(vec(w)), (if end != 0 { 1 } else { (-1i32) }) as f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if w == o
                    || !get(o, c"curve".as_ptr().cast_mut()).is_null()
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || fabs(
                        num(o, c"thickness".as_ptr().cast_mut())
                            - num(w, c"thickness".as_ptr().cast_mut()),
                    ) > 0.01f64
                    || !carries_region(o)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let first: bool = dist(pt(o, c"a".as_ptr().cast_mut()), joint) < 0.5f64;
                if !first && dist(pt(o, c"b".as_ptr().cast_mut()), joint) >= 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let dir: V = sub(
                    pt(
                        o,
                        if (first as i32) != 0 {
                            c"b".as_ptr().cast_mut()
                        } else {
                            c"a".as_ptr().cast_mut()
                        },
                    ),
                    joint,
                );
                if length(dir) < 0.01f64 || dot(u, unit(dir)) <= 0.99999f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !result.is_null() {
                    return null_mut::<Json>();
                }
                result = o;
                (*forward) = first;
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn matching_rectangle(
    p: *mut Json,
    r: *mut Json,
    wall: *mut Json,
    side: *mut i8,
    a: f64,
    b: f64,
) -> *mut Json {
    let material: *mut i8 = surface_override(p, r, c"face".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, r, c"wall-regions".as_ptr().cast_mut());
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(regions) {
            {
                let other: *mut Json = at(regions, i);
                if (other == r
                    || !is(other, c"wallId".as_ptr().cast_mut(), id(wall))
                    || (flag(other, c"full".as_ptr().cast_mut()) as i32) != 0
                    || !is(other, c"side".as_ptr().cast_mut(), side)
                    || num(other, c"s0".as_ptr().cast_mut()) > b + 0.01f64
                    || num(other, c"s1".as_ptr().cast_mut()) < a - 0.01f64
                    || num(other, c"s1".as_ptr().cast_mut())
                        - num(other, c"s0".as_ptr().cast_mut())
                        < 0.01f64
                    || fabs(
                        num(other, c"y0".as_ptr().cast_mut()) - num(r, c"y0".as_ptr().cast_mut()),
                    ) > 0.01f64
                    || fabs(
                        num(other, c"y1".as_ptr().cast_mut()) - num(r, c"y1".as_ptr().cast_mut()),
                    ) > 0.01f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(
                    material,
                    surface_override(p, other, c"face".as_ptr().cast_mut()),
                ) == 0
                    && strcmp(
                        layer,
                        object_layer(p, other, c"wall-regions".as_ptr().cast_mut()),
                    ) == 0
                {
                    return other;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn pass_rectangle(p: *mut Json, w: *mut Json, r: *mut Json, end: i32) -> *mut Json {
    let lo: f64 = num(r, c"s0".as_ptr().cast_mut());
    let hi: f64 = num(r, c"s1".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    if (hi - lo < 0.01f64
        || (if end != 0 {
            ((hi <= len + 0.01f64) as i32)
        } else {
            ((lo >= (-0.01f64)) as i32)
        }) != 0)
    {
        return null_mut::<Json>();
    }
    let mut forward: bool = false;
    let next: *mut Json = next_segment(p, w, end, &raw mut forward);
    if next.is_null() {
        return null_mut::<Json>();
    }
    let mut a: f64 = if end != 0 {
        fmax(0.0f64, lo - len)
    } else {
        fmax(0.0f64, -hi)
    };
    let mut b: f64 = if end != 0 { (hi - len) } else { (-lo) };
    if !forward {
        let l: f64 = length(vec(next));
        let t: f64 = a;
        a = l - b;
        b = l - t;
    }
    a = round(a * 1000.0f64) / 1000.0f64;
    b = round(b * 1000.0f64) / 1000.0f64;
    let left: bool = (is(r, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32)
        == (((forward as i32) == ((end == 1) as i32)) as i32);
    let side: *mut i8 = if (left as i32) != 0 {
        c"left".as_ptr().cast_mut()
    } else {
        c"right".as_ptr().cast_mut()
    };
    let whole: bool = ((if end != 0 {
        ((lo >= len - 0.01f64) as i32)
    } else {
        ((hi <= 0.01f64) as i32)
    }) != 0);
    let mut target: *mut Json = matching_rectangle(p, r, next, side, a, b);
    if !target.is_null() {
        a = fmin(a, num(target, c"s0".as_ptr().cast_mut()));
        b = fmax(b, num(target, c"s1".as_ptr().cast_mut()));
    } else if whole {
        target = r;
    } else {
        target = push(get(p, c"wallRegions".as_ptr().cast_mut()), copy(r));
        assign_entity_id(target, c"wallRegions".as_ptr().cast_mut());
        let layer: *mut i8 = object_layer(p, r, null_mut::<i8>());
        if !layer.is_null() {
            set_object_layer(p, target, layer);
        }
        copy_finishes(p, r, target);
    }
    if target != r {
        if whole {
            setnum(
                r,
                c"s1".as_ptr().cast_mut(),
                num(r, c"s0".as_ptr().cast_mut()),
            );
        } else {
            setnum(
                r,
                if end != 0 {
                    c"s1".as_ptr().cast_mut()
                } else {
                    c"s0".as_ptr().cast_mut()
                },
                if end != 0 { len } else { 0.0f64 },
            );
        }
    }
    setstr(target, c"wallId".as_ptr().cast_mut(), id(next));
    setstr(target, c"side".as_ptr().cast_mut(), side);
    setnum(target, c"s0".as_ptr().cast_mut(), a);
    setnum(target, c"s1".as_ptr().cast_mut(), b);
    return target;
}

unsafe fn carry_rectangles(edit: *mut WallEdit, by_id: *mut *mut SegmentEdit) {
    let p: *mut Json = (*edit).p;
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    let mut queue: [*mut Json; 1000] = [null_mut::<Json>(); 1000];
    let n: i32 = count(regions);
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < n + used
            && used < ((size_of::<[*mut Json; 1000]>() / size_of::<*mut Json>()) as i32))
        {
            {
                let r: *mut Json = (if i < n {
                    at(regions, i)
                } else {
                    (*(&raw mut queue as *mut *mut Json).offset((i - n) as isize))
                });
                if flag(r, c"full".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let s: *mut SegmentEdit =
                    host_edit(by_id, (*edit).n, text(r, c"wallId".as_ptr().cast_mut()));
                if s.is_null()
                    || (i < n && !affected(s))
                    || !get((*s).wall, c"curve".as_ptr().cast_mut()).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while (end < 2
                        && used
                            < ((size_of::<[*mut Json; 1000]>() / size_of::<*mut Json>()) as i32))
                    {
                        {
                            let next: *mut Json = pass_rectangle(p, (*s).wall, r, end);
                            if !next.is_null() {
                                (*(&raw mut queue as *mut *mut Json).offset({
                                    let place = &raw mut used;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = next;
                            }
                            if next == r {
                                break 'cycle2;
                            }
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoomBoundary {
    pub sides: *mut i32,
    pub n: i32,
    pub tag: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct RoomChanges {
    pub items: *mut RoomBoundary,
    pub n: i32,
}
unsafe extern "C" fn side_order(a: *mut c_void, b: *mut c_void) -> i32 {
    return (*(a as *mut i32)) - (*(b as *mut i32));
}

unsafe extern "C" fn boundary_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut RoomBoundary = a as *mut RoomBoundary;
    let y: *mut RoomBoundary = b as *mut RoomBoundary;
    return (if (*x).n != (*y).n {
        ((*x).n - (*y).n)
    } else {
        memcmp(
            (*x).sides as *mut c_void,
            (*y).sides as *mut c_void,
            (((*x).n as usize) * size_of::<i32>()),
        )
    });
}

unsafe fn room_boundary(
    edit: *mut WallEdit,
    by_id: *mut *mut SegmentEdit,
    faces: *mut Faces,
    r: *mut Room,
    prior: bool,
) -> RoomBoundary {
    if (prior as i32) != 0
        && ((*r).tag.is_null()
            || (((*edit).selection as i32) != 0 && (selected((*r).tag) as i32) != 0))
    {
        return zeroed::<RoomBoundary>();
    }
    let key: RoomBoundary = RoomBoundary {
        sides: (resize(null_mut::<c_void>(), (((*r).n as usize) * size_of::<i32>())) as *mut i32),
        n: (*r).n,
        tag: (*r).tag,
    };
    let mut changed: bool = false;
    let mut all_moving: bool = true;
    {
        let mut i: i32 = 0;
        while i < (*r).n {
            {
                let edge: i32 = *(*r).edges.offset(i as isize);
                let w: *mut Json = (*(*faces).edge.offset((edge / 2) as isize)).wall;
                let s: *mut SegmentEdit = host_edit(by_id, (*edit).n, id(w));
                if s.is_null() || (*s).wall != w {
                    free(key.sides as *mut c_void);
                    return zeroed::<RoomBoundary>();
                }
                {
                    let place = &raw mut changed;
                    *place = ((*place as i32) | (affected(s) as i32)) != 0;
                    *place
                };
                {
                    let place = &raw mut all_moving;
                    *place = ((*place as i32) & ((*s).moving as i32)) != 0;
                    *place
                };
                (*key.sides.offset(i as isize)) =
                    2 * (s.offset_from((*edit).segments) as i32) + (edge & 1);
            }
            i += 1;
        }
    }
    if !changed || (((*edit).selection as i32) != 0 && (all_moving as i32) != 0) {
        free(key.sides as *mut c_void);
        return zeroed::<RoomBoundary>();
    }
    qsort(
        key.sides as *mut c_void,
        key.n as usize,
        size_of::<i32>(),
        side_order as *mut c_void,
    );
    return key;
}

unsafe fn affected_rooms(edit: *mut WallEdit, by_id: *mut *mut SegmentEdit) -> *mut RoomChanges {
    let tags: *mut Json = get((*edit).p, c"roomTags".as_ptr().cast_mut());
    let levels: *mut Json = get((*edit).p, c"levels".as_ptr().cast_mut());
    if count(tags) == 0 || count(levels) == 0 {
        return null_mut::<RoomChanges>();
    }
    let changes: *mut RoomChanges = (resize(
        null_mut::<c_void>(),
        ((count(levels) as usize) * size_of::<RoomChanges>()),
    ) as *mut RoomChanges);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let level: *mut i8 = id(at(levels, i));
                let c: *mut RoomChanges = changes.offset(i as isize);
                (*c) = zeroed::<RoomChanges>();
                let mut crossed: bool = false;
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < (*edit).n && !crossed {
                        {
                            let s: *mut SegmentEdit = (*edit).segments.offset(k as isize);
                            if !affected(s) || !is((*s).wall, c"levelId".as_ptr().cast_mut(), level)
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut swept: [V; 4] = [
                                *(&raw mut (*s).was as *mut V).offset(0isize),
                                *(&raw mut (*s).was as *mut V).offset(1isize),
                                *(&raw mut (*s).to as *mut V).offset(1isize),
                                *(&raw mut (*s).to as *mut V).offset(0isize),
                            ];
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < count(tags) {
                                    {
                                        let tag: *mut Json = at(tags, j);
                                        if !is(tag, c"levelId".as_ptr().cast_mut(), level) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let q: V = pt(tag, c"at".as_ptr().cast_mut());
                                        if ((inside(q, &raw mut swept as *mut V, 4) as i32) != 0
                                            || dist(
                                                q,
                                                closest(
                                                    q,
                                                    *(&raw mut (*s).to as *mut V).offset(0isize),
                                                    *(&raw mut (*s).to as *mut V).offset(1isize),
                                                ),
                                            ) < 0.01f64)
                                        {
                                            crossed = true;
                                            break 'cycle3;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                if !crossed {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut before: Faces = detect((*edit).p, level);
                if !before.limited && before.n != 0 {
                    (*c).items = (resize(
                        null_mut::<c_void>(),
                        ((before.n as usize) * size_of::<RoomBoundary>()),
                    ) as *mut RoomBoundary);
                    {
                        let mut k: i32 = 0;
                        while k < before.n {
                            {
                                let key: RoomBoundary = room_boundary(
                                    edit,
                                    by_id,
                                    &raw mut before,
                                    before.room.offset(k as isize),
                                    true,
                                );
                                if key.n != 0 {
                                    (*(*c).items.offset({
                                        let place = &raw mut (*c).n;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = key;
                                }
                            }
                            k += 1;
                        }
                    }
                    qsort(
                        (*c).items as *mut c_void,
                        (*c).n as usize,
                        size_of::<RoomBoundary>(),
                        boundary_order as *mut c_void,
                    );
                }
                free_faces(&raw mut before);
            }
            i += 1;
        }
    }
    return changes;
}

unsafe fn carry_room_tags(
    edit: *mut WallEdit,
    by_id: *mut *mut SegmentEdit,
    changes: *mut RoomChanges,
) {
    if changes.is_null() {
        return;
    }
    let levels: *mut Json = get((*edit).p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let c: *mut RoomChanges = changes.offset(i as isize);
                if (*c).n != 0 {
                    let mut after: Faces = detect((*edit).p, id(at(levels, i)));
                    {
                        let mut k: i32 = 0;
                        'cycle2: while k < after.n && !after.limited {
                            {
                                let r: *mut Room = after.room.offset(k as isize);
                                let mut key: RoomBoundary =
                                    room_boundary(edit, by_id, &raw mut after, r, false);
                                if key.n == 0 {
                                    {
                                        k += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let match_: *mut RoomBoundary = (bsearch(
                                    &raw mut key as *mut c_void,
                                    (*c).items as *mut c_void,
                                    (*c).n as usize,
                                    size_of::<RoomBoundary>(),
                                    boundary_order as *mut c_void,
                                )
                                    as *mut RoomBoundary);
                                if !match_.is_null()
                                    && (*match_).tag != (*r).tag
                                    && room_at(&raw mut after, (*r).label) == k
                                {
                                    setpt((*match_).tag, c"at".as_ptr().cast_mut(), (*r).label);
                                }
                                free(key.sides as *mut c_void);
                            }
                            k += 1;
                        }
                    }
                    free_faces(&raw mut after);
                }
                {
                    let mut j: i32 = 0;
                    while j < (*c).n {
                        free((*(*c).items.offset(j as isize)).sides as *mut c_void);
                        j += 1;
                    }
                }
                free((*c).items as *mut c_void);
            }
            i += 1;
        }
    }
    free(changes as *mut c_void);
}

unsafe fn apply_wall_changes(edit: *mut WallEdit, by_id: *mut *mut SegmentEdit) {
    let rooms: *mut RoomChanges = affected_rooms(edit, by_id);
    openings_fit(edit, by_id, true);
    shift_stops(edit, by_id);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*edit).n {
            {
                let s: *mut SegmentEdit = (*edit).segments.offset(i as isize);
                if !affected(s) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((*s).moving as i32) != 0 && !(*edit).stretch {
                    if (*edit).motion.reflect {
                        reflect_finishes((*edit).p, (*s).wall);
                    }
                    transform_item((*s).wall, (*edit).motion);
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let key: *mut i8 = if j != 0 {
                                c"b".as_ptr().cast_mut()
                            } else {
                                c"a".as_ptr().cast_mut()
                            };
                            if dist(
                                pt((*s).wall, key),
                                *(&raw mut (*s).to as *mut V).offset(j as isize),
                            ) > 1e-08f64
                            {
                                setpt(
                                    (*s).wall,
                                    key,
                                    *(&raw mut (*s).to as *mut V).offset(j as isize),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                let curve: *mut Json = get((*s).wall, c"curve".as_ptr().cast_mut());
                if !curve.is_null() {
                    let c: V = v(
                        num(curve, c"cx".as_ptr().cast_mut()),
                        num(curve, c"cy".as_ptr().cast_mut()),
                    );
                    if fabs(
                        dist(c, *(&raw mut (*s).to as *mut V).offset(0isize))
                            - num(curve, c"r".as_ptr().cast_mut()),
                    ) > 0.02f64
                        || fabs(
                            dist(c, *(&raw mut (*s).to as *mut V).offset(1isize))
                                - num(curve, c"r".as_ptr().cast_mut()),
                        ) > 0.02f64
                    {
                        unset((*s).wall, c"curve".as_ptr().cast_mut());
                    }
                }
            }
            i += 1;
        }
    }
    carry_room_tags(edit, by_id, rooms);
    carry_rectangles(edit, by_id);
    merge_ends(edit, false);
}

unsafe fn index_walls(e: *mut WallEdit) -> *mut *mut SegmentEdit {
    let walls: *mut Json = get((*e).p, c"walls".as_ptr().cast_mut());
    let n: i32 = {
        let value = count(walls);
        (*e).n = value;
        value
    };
    (*e).segments = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<SegmentEdit>()),
    ) as *mut SegmentEdit);
    (*e).order = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<*mut SegmentEdit>()),
    ) as *mut *mut SegmentEdit);
    (*e).tree = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<SearchBox>()),
    ) as *mut SearchBox);
    (*e).hits =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Contact>())) as *mut Contact);
    let by_id: *mut *mut SegmentEdit = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<*mut SegmentEdit>()),
    ) as *mut *mut SegmentEdit);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let s: *mut SegmentEdit = (*e).segments.offset(i as isize);
                (*s) = SegmentEdit {
                    wall: w,
                    was: [
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ],
                    ..zeroed()
                };
                (*(*e).order.offset(i as isize)) = {
                    let value = s;
                    (*by_id.offset(i as isize)) = value;
                    value
                };
            }
            i += 1;
        }
    }
    make_tree(e, 0, n);
    qsort(
        by_id as *mut c_void,
        n as usize,
        size_of::<*mut SegmentEdit>(),
        by_identifier as *mut c_void,
    );
    return by_id;
}

unsafe fn release_index(e: *mut WallEdit, by_id: *mut *mut SegmentEdit) {
    free(by_id as *mut c_void);
    free((*e).tree as *mut c_void);
    free((*e).hits as *mut c_void);
    free((*e).order as *mut c_void);
    free((*e).segments as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OpeningRange {
    pub o: *mut Json,
    pub owner: *mut SegmentEdit,
    pub offset: f64,
    pub first: f64,
    pub last: f64,
}
unsafe extern "C" fn opening_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut OpeningRange = a as *mut OpeningRange;
    let y: *mut OpeningRange = b as *mut OpeningRange;
    if (*x).owner != (*y).owner {
        return if (*x).owner < (*y).owner { (-1i32) } else { 1 };
    }
    return ((((*x).offset > (*y).offset) as i32) - (((*x).offset < (*y).offset) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn clamp_opening(w: *mut Json, o: *mut Json, first: f64, last: f64) -> bool {
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
        (last - first) * 0.25f64,
    );
    let width: f64 = fmin(
        num(o, c"width".as_ptr().cast_mut()),
        last - first - 2.0f64 * margin,
    );
    if width <= 0.01f64 {
        return false;
    }
    let center: f64 = clamp(
        num(o, c"offset".as_ptr().cast_mut()),
        first + margin + width * 0.5f64,
        last - margin - width * 0.5f64,
    );
    let mut top: f64 = round(wall_top(w, first) * 1000.0f64) / 1000.0f64;
    top = fmin(top, wall_top(w, center + width * 0.5f64));
    if top < 1.0f64 {
        return false;
    }
    let sill: f64 = clamp(num(o, c"sill".as_ptr().cast_mut()), 0.0f64, top - 1.0f64);
    let height: f64 = clamp(num(o, c"height".as_ptr().cast_mut()), 1.0f64, top - sill);
    if !get(o, c"mulled".as_ptr().cast_mut()).is_null()
        && (width < num(o, c"width".as_ptr().cast_mut()) - 0.001f64
            || height < num(o, c"height".as_ptr().cast_mut()) - 0.001f64
            || sill < num(o, c"sill".as_ptr().cast_mut()) - 0.001f64)
    {
        return false;
    }
    if fabs(num(o, c"offset".as_ptr().cast_mut()) - center) > 1e-07f64 {
        setnum(o, c"offset".as_ptr().cast_mut(), center);
    }
    if fabs(num(o, c"width".as_ptr().cast_mut()) - width) > 1e-07f64 {
        setnum(o, c"width".as_ptr().cast_mut(), width);
    }
    if fabs(num(o, c"sill".as_ptr().cast_mut()) - sill) > 1e-07f64 {
        setnum(o, c"sill".as_ptr().cast_mut(), sill);
    }
    if fabs(num(o, c"height".as_ptr().cast_mut()) - height) > 1e-07f64 {
        setnum(o, c"height".as_ptr().cast_mut(), height);
    }
    return true;
}

/* If one end moved into the group, pass the displacement through the
neighboring openings without changing their order or nominal widths. */

unsafe fn space_openings(cuts: *mut OpeningRange, n: i32) {
    if n < 2 {
        return;
    }
    let w: *mut Json = (*(*cuts).owner).wall;
    let span: f64 = (*cuts).last - (*cuts).first;
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
        span * 0.25f64,
    );
    let mut required: f64 = ((2 * (n - 1)) as f64) + margin * 2.0f64;
    let mut adjusted: bool = false;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                required += num((*cuts.offset(i as isize)).o, c"width".as_ptr().cast_mut());
                {
                    let place = &raw mut adjusted;
                    *place = ((*place as i32)
                        | ((fabs(
                            (*cuts.offset(i as isize)).offset
                                - num((*cuts.offset(i as isize)).o, c"offset".as_ptr().cast_mut()),
                        ) > 1e-06f64) as i32))
                        != 0;
                    *place
                };
            }
            i += 1;
        }
    }
    if !adjusted || required > span + 1e-06f64 {
        return;
    }
    let mut limit: f64 = (*cuts).first + margin;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = (*cuts.offset(i as isize)).o;
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                (*cuts.offset(i as isize)).offset =
                    fmax(limit + r, num(o, c"offset".as_ptr().cast_mut()));
                limit = (*cuts.offset(i as isize)).offset + r + 2.0f64;
            }
            i += 1;
        }
    }
    limit = (*cuts).last - margin;
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            {
                let o: *mut Json = (*cuts.offset(i as isize)).o;
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                let center: f64 = fmin(limit - r, (*cuts.offset(i as isize)).offset);
                if fabs(center - num(o, c"offset".as_ptr().cast_mut())) > 1e-06f64 {
                    setnum(o, c"offset".as_ptr().cast_mut(), center);
                    clamp_opening(w, o, (*cuts).first, (*cuts).last);
                }
                limit = center - r - 2.0f64;
            }
            i -= 1;
        }
    }
}

/* The sorted openings immediately before and after each T inherit its
station. Two linear passes propagate those limits along each wall. */

#[no_mangle]
pub unsafe extern "C" fn refit_openings(p: *mut Json) {
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    if count(ops) == 0 {
        return;
    }
    if count(get(p, c"walls".as_ptr().cast_mut())) == 0 {
        while count(ops) != 0 {
            remove_at(ops, count(ops) - 1);
        }
        return;
    }
    let mut e: WallEdit = WallEdit { p: p, ..zeroed() };
    let by_id: *mut *mut SegmentEdit = index_walls(&raw mut e);
    let cuts: *mut OpeningRange = (resize(
        null_mut::<c_void>(),
        ((count(ops) as usize) * size_of::<OpeningRange>()),
    ) as *mut OpeningRange);
    let mut n: i32 = 0;
    {
        let mut i: i32 = count(ops) - 1;
        'cycle2: while i >= 0 {
            {
                let o: *mut Json = at(ops, i);
                let owner: *mut SegmentEdit =
                    host_edit(by_id, e.n, text(o, c"wallId".as_ptr().cast_mut()));
                if owner.is_null() {
                    remove_at(ops, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                (*cuts.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = OpeningRange {
                    o: o,
                    owner: owner,
                    offset: num(o, c"offset".as_ptr().cast_mut()),
                    first: 0.0f64,
                    last: dist(
                        *(&raw mut (*owner).was as *mut V).offset(0isize),
                        *(&raw mut (*owner).was as *mut V).offset(1isize),
                    ),
                };
            }
            i -= 1;
        }
    }
    qsort(
        cuts as *mut c_void,
        n as usize,
        size_of::<OpeningRange>(),
        opening_order as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let s: *mut SegmentEdit = (*cuts.offset(i as isize)).owner;
                if (*s).after_cut == 0 {
                    (*s).first_cut = i;
                }
                (*s).after_cut = i + 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < e.n {
            {
                let mut j: i32 = 0;
                while j < 2 {
                    {
                        let q: V = *(&raw mut (*e.segments.offset(i as isize)).was as *mut V)
                            .offset(j as isize);
                        e.count = 0;
                        find_contacts(&raw mut e, 0, e.segments.offset(i as isize), q);
                        {
                            let mut k: i32 = 0;
                            'cycle6: while k < e.count {
                                {
                                    let c: Contact = *e.hits.offset(k as isize);
                                    let s: *mut SegmentEdit = c.segment;
                                    if c.end >= 0 || (*s).after_cut == 0 {
                                        {
                                            k += 1;
                                            continue 'cycle6;
                                        }
                                    }
                                    let offset: f64 = dot(
                                        sub(q, *(&raw mut (*s).was as *mut V).offset(0isize)),
                                        line_direction(&raw mut (*s).was as *mut V),
                                    );
                                    if (offset <= 0.5f64
                                        || offset
                                            >= dist(
                                                *(&raw mut (*s).was as *mut V).offset(0isize),
                                                *(&raw mut (*s).was as *mut V).offset(1isize),
                                            ) - 0.5f64)
                                    {
                                        {
                                            k += 1;
                                            continue 'cycle6;
                                        }
                                    }
                                    let mut lo: i32 = (*s).first_cut;
                                    let mut hi: i32 = (*s).after_cut;
                                    while lo < hi {
                                        let mid: i32 = lo + (hi - lo) / 2;
                                        if ((*cuts.offset(mid as isize)).offset <= offset) {
                                            lo = mid + 1;
                                        } else {
                                            hi = mid;
                                        }
                                    }
                                    if lo > (*s).first_cut {
                                        (*cuts.offset((lo - 1) as isize)).last =
                                            fmin((*cuts.offset((lo - 1) as isize)).last, offset);
                                    }
                                    if lo < (*s).after_cut {
                                        (*cuts.offset(lo as isize)).first =
                                            fmax((*cuts.offset(lo as isize)).first, offset);
                                    }
                                }
                                k += 1;
                            }
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = n - 2;
        while i >= 0 {
            if (*cuts.offset((i + 1) as isize)).owner == (*cuts.offset(i as isize)).owner {
                (*cuts.offset(i as isize)).last = fmin(
                    (*cuts.offset(i as isize)).last,
                    (*cuts.offset((i + 1) as isize)).last,
                );
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let r: *mut OpeningRange = cuts.offset(i as isize);
                if i != 0 && (*cuts.offset((i - 1) as isize)).owner == (*r).owner {
                    (*r).first = fmax((*r).first, (*cuts.offset((i - 1) as isize)).first);
                }
                clamp_opening((*(*r).owner).wall, (*r).o, (*r).first, (*r).last);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            let mut j: i32 = i + 1;
            while (j < n
                && (*cuts.offset(j as isize)).owner == (*cuts.offset(i as isize)).owner
                && (*cuts.offset(j as isize)).first == (*cuts.offset(i as isize)).first)
            {
                j += 1;
            }
            space_openings(cuts.offset(i as isize), j - i);
            i = j;
        }
    }
    free(cuts as *mut c_void);
    release_index(&raw mut e, by_id);
}

unsafe fn wall_operation(
    e: *mut WallEdit,
    items: *mut *mut Json,
    count0: i32,
    ends: *mut V,
    paste: bool,
    preview: *mut c_void,
    ctx: *mut c_void,
) -> bool {
    let walls: *mut Json = get((*e).p, c"walls".as_ptr().cast_mut());
    let n: i32 = count(walls);
    if n == 0 || count0 == 0 {
        return false;
    }
    let by_id: *mut *mut SegmentEdit = index_walls(e);
    let sorted: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        ((count0 as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    memcpy(
        sorted as *mut c_void,
        items as *mut c_void,
        ((count0 as usize) * size_of::<*mut Json>()),
    );
    qsort(
        sorted as *mut c_void,
        count0 as usize,
        size_of::<*mut Json>(),
        pointer_order as *mut c_void,
    );
    let mut moved: i32 = 0;
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let s: *mut SegmentEdit = (*e).segments.offset(i as isize);
                let mut w: *mut Json = (*s).wall;
                (*s).moving = (bsearch(
                    &raw mut w as *mut c_void,
                    sorted as *mut c_void,
                    count0 as usize,
                    size_of::<*mut Json>(),
                    pointer_order as *mut c_void,
                ) != null_mut::<c_void>());
                if (*s).moving {
                    moved += 1;
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            (*(&raw mut (*s).requested as *mut V).offset(j as isize)) = {
                                let value = if ((*s).moving as i32) != 0 {
                                    (if !ends.is_null() {
                                        (*ends.offset(j as isize))
                                    } else {
                                        mapped(
                                            *(&raw mut (*s).was as *mut V).offset(j as isize),
                                            (*e).motion,
                                        )
                                    })
                                } else {
                                    (*(&raw mut (*s).was as *mut V).offset(j as isize))
                                };
                                (*(&raw mut (*s).to as *mut V).offset(j as isize)) = value;
                                value
                            };
                            if !(fpclassify(
                                2,
                                1,
                                -1i32,
                                -2i32,
                                0,
                                ((*(&raw mut (*s).requested as *mut V).offset(j as isize)).x
                                    + (*(&raw mut (*s).requested as *mut V).offset(j as isize)).y)
                                    as f64,
                            ) <= 0)
                            {
                                ok = false;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(sorted as *mut c_void);
    if (ok as i32) != 0 && moved != 0 {
        if paste {
            merge_ends(e, true);
        } else {
            ok = ((resolve_joints(e, false) as i32) != 0 || (resolve_joints(e, true) as i32) != 0)
                && (openings_fit(e, by_id, false) as i32) != 0;
            if !preview.is_null() {
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let s: *mut SegmentEdit = (*e).segments.offset(i as isize);
                            if (if (ok as i32) != 0 {
                                (affected(s) as i32)
                            } else {
                                ((*s).moving as i32)
                            }) != 0
                            {
                                transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, *mut Json, V, V, bool),
                                >(preview)(
                                    ctx,
                                    (*s).wall,
                                    if (ok as i32) != 0 {
                                        (*(&raw mut (*s).to as *mut V).offset(0isize))
                                    } else {
                                        (*(&raw mut (*s).was as *mut V).offset(0isize))
                                    },
                                    if (ok as i32) != 0 {
                                        (*(&raw mut (*s).to as *mut V).offset(1isize))
                                    } else {
                                        (*(&raw mut (*s).was as *mut V).offset(1isize))
                                    },
                                    (*s).moving,
                                );
                            }
                        }
                        i += 1;
                    }
                }
            } else if ok {
                apply_wall_changes(e, by_id);
            }
        }
    }
    release_index(e, by_id);
    return (ok as i32) != 0 && moved > 0;
}

#[no_mangle]
pub unsafe extern "C" fn transform_walls(
    p: *mut Json,
    items: *mut *mut Json,
    count0: i32,
    t: Transform,
    preview: *mut c_void,
    ctx: *mut c_void,
) -> bool {
    let mut edit: WallEdit = WallEdit {
        p: p,
        motion: t,
        merge: true,
        ..zeroed()
    };
    return wall_operation(
        &raw mut edit,
        items,
        count0,
        null_mut::<V>(),
        false,
        preview,
        ctx,
    );
}

#[no_mangle]
pub unsafe extern "C" fn stretch_wall(
    p: *mut Json,
    mut w: *mut Json,
    a: V,
    b: V,
    merge: bool,
    preview: *mut c_void,
    ctx: *mut c_void,
) -> bool {
    let mut ends: [V; 2] = [a, b];
    let mut edit: WallEdit = WallEdit {
        p: p,
        stretch: true,
        merge: merge,
        ..zeroed()
    };
    return !w.is_null()
        && dist(a, b) >= 1.0f64
        && (wall_operation(
            &raw mut edit,
            &raw mut w,
            1,
            &raw mut ends as *mut V,
            false,
            preview,
            ctx,
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn move_wall(p: *mut Json, mut w: *mut Json, a: V, b: V) -> bool {
    if w.is_null() || dist(a, b) < 1.0f64 {
        return false;
    }
    let delta: V = sub(a, pt(w, c"a".as_ptr().cast_mut()));
    if dist(sub(b, pt(w, c"b".as_ptr().cast_mut())), delta) < 1e-07f64 {
        return transform_walls(
            p,
            &raw mut w,
            1,
            Transform {
                delta: delta,
                ..zeroed()
            },
            null_mut::<c_void>(),
            null_mut::<c_void>(),
        );
    }
    return stretch_wall(p, w, a, b, true, null_mut::<c_void>(), null_mut::<c_void>());
}

unsafe fn wall_selection(
    t: Transform,
    preview: *mut c_void,
    ctx: *mut c_void,
    paste: bool,
) -> bool {
    let items: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (((selection_count() + 1) as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let w: *mut Json = selected_at(i);
                if !get(w, c"a".as_ptr().cast_mut()).is_null()
                    && !get(w, c"thickness".as_ptr().cast_mut()).is_null()
                    && get(w, c"n".as_ptr().cast_mut()).is_null()
                {
                    (*items.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = w;
                }
            }
            i += 1;
        }
    }
    let mut edit: WallEdit = WallEdit {
        p: plan(),
        motion: t,
        merge: true,
        selection: true,
        ..zeroed()
    };
    let ok: bool = wall_operation(
        &raw mut edit,
        items,
        n,
        null_mut::<V>(),
        paste,
        preview,
        ctx,
    );
    free(items as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn shift_walls(t: Transform, preview: *mut c_void, ctx: *mut c_void) -> bool {
    return wall_selection(t, preview, ctx, false);
}

#[no_mangle]
pub unsafe extern "C" fn merge_pasted_walls() {
    wall_selection(
        zeroed::<Transform>(),
        null_mut::<c_void>(),
        null_mut::<c_void>(),
        true,
    );
}

unsafe fn end_limit(w: *mut Json) -> f64 {
    return fmax(
        fmax(1.0f64, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
        4.0f64 / fmax(tool_zoom(), 0.01f64),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Slide {
    pub axis: V,
    pub lo: f64,
    pub hi: f64,
    pub found: bool,
    pub held: bool,
}
unsafe fn guide(s: *mut Slide, from: V, a: V, b: V, margin: f64) {
    let u: V = unit(sub(b, a));
    if !(*s).found {
        (*s).axis = u;
        (*s).lo = -(1e+300f64 as f32) as f64;
        (*s).hi = f64::INFINITY;
        (*s).found = true;
    }
    if fabs(cross(u, (*s).axis)) > 0.00872654f64 {
        (*s).held = true;
    }
    let x: f64 = dot(sub(a, from), (*s).axis);
    let y: f64 = dot(sub(b, from), (*s).axis);
    (*s).lo = fmax((*s).lo, fmin(x, y) + margin);
    (*s).hi = fmin((*s).hi, fmax(x, y) - margin);
}

#[no_mangle]
pub unsafe extern "C" fn wall_joint_target(w: *mut Json, end: i32, mut target: V, ctrl: bool) -> V {
    let from: V = pt(
        w,
        if end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    let pivot0: V = pt(
        w,
        if end != 0 {
            c"a".as_ptr().cast_mut()
        } else {
            c"b".as_ptr().cast_mut()
        },
    );
    let mut slide: Slide = zeroed::<Slide>();
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut connected: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if other == w
                    || !is(
                        other,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(other, c"a".as_ptr().cast_mut());
                let b: V = pt(other, c"b".as_ptr().cast_mut());
                if dist(closest(from, a, b), from) > 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let at_a: bool = dist(a, from) < 0.5f64;
                let at_b: bool = dist(b, from) < 0.5f64;
                if !at_a && !at_b {
                    guide(&raw mut slide, from, a, b, end_limit(other));
                    connected = true;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ray: V = if (at_a as i32) != 0 { b } else { a };
                if !connected {
                    connected = true;
                }
                let mut branch: bool = false;
                let u: V = unit(sub(ray, from));
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        {
                            let t: *mut Json = at(walls, j);
                            if t == other
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: V = pt(t, c"a".as_ptr().cast_mut());
                            let y: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(from, x) >= 0.5f64 && dist(from, y) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let tip: V = if dist(from, x) < 0.5f64 { y } else { x };
                            let d: V = unit(sub(tip, from));
                            if fabs(cross(u, d)) >= 0.00872654f64 {
                                branch = true;
                            }
                        }
                        j += 1;
                    }
                }
                if !branch {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(walls) {
                        {
                            let t: *mut Json = at(walls, j);
                            if t == other
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let x: V = pt(t, c"a".as_ptr().cast_mut());
                            let y: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(from, x) >= 0.5f64 && dist(from, y) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let tip: V = if dist(from, x) < 0.5f64 { y } else { x };
                            let d: V = unit(sub(tip, from));
                            if fabs(cross(u, d)) < 0.00872654f64 && dot(u, d) < 0.0f64 {
                                guide(
                                    &raw mut slide,
                                    from,
                                    ray,
                                    tip,
                                    fmax(end_limit(t), end_limit(other)),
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
    if ((slide.held as i32) != 0
        || slide.lo > slide.hi
        || (!ctrl
            && (connected as i32) != 0
            && dist(target, from) < fmax(1.0f64, num(w, c"thickness".as_ptr().cast_mut()))))
    {
        return from;
    }
    if slide.found {
        let d: V = sub(target, pivot0);
        let den: f64 = cross(d, slide.axis);
        if !ctrl && fabs(den) > 1e-06f64 && fabs(cross(sub(pivot0, from), slide.axis)) > 0.01f64 {
            target = add(pivot0, mul(d, cross(sub(from, pivot0), slide.axis) / den));
        }
        let along0: f64 = clamp(dot(sub(target, from), slide.axis), slide.lo, slide.hi);
        target = add(from, mul(slide.axis, along0));
    }
    if dist(target, pivot0) < end_limit(w) {
        return from;
    }
    return precise_point(target);
}

#[no_mangle]
pub unsafe extern "C" fn wall_move_delta(
    w: *mut Json,
    raw: V,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> V {
    let mut n: V = perp(unit(vec(w)));
    let magnitude: f64 = if (alt as i32) != 0 {
        length(raw)
    } else {
        fabs(dot(n, raw))
    };
    if (!ctrl
        && (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && magnitude
            < clamp(
                number(app.prefs, c"snapRadius".as_ptr().cast_mut(), 12.0f64),
                1.0f64,
                80.0f64,
            ) / fmax(0.01f64, tool_zoom()))
    {
        return v(0.0f64, 0.0f64);
    }
    let grid: f64 = if (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
        clamp(
            number(
                app.prefs,
                c"grid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (10.0f64 / 25.4f64)
                } else {
                    1.0f64
                },
            ),
            0.001f64,
            12000.0f64,
        )
    } else {
        0.0625f64
    };
    if alt {
        if ctrl {
            return raw;
        }
        if option(app.prefs, c"angleSnaps".as_ptr().cast_mut(), true) {
            let angle: f64 = snap_rotation(atan2(raw.y, raw.x), false, shift);
            return precise_point(rotate(v(round(length(raw) / grid) * grid, 0.0f64), angle));
        }
        if fabs(cross(n, raw)) > fabs(dot(n, raw)) {
            n = perp(n);
        }
    }
    let amount: f64 = dot(n, raw);
    return mul(
        n,
        if (ctrl as i32) != 0 {
            amount
        } else {
            (round(amount / grid) * grid)
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wall_grip_angle(
    w: *mut Json,
    start: V,
    end: V,
    ctrl: bool,
    shift: bool,
) -> f64 {
    let mid: V = mul(
        add(
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        ),
        0.5f64,
    );
    let a: V = sub(start, mid);
    let b: V = sub(end, mid);
    let dir: V = vec(w);
    if length(a) < 0.001f64 || length(b) < 0.001f64 {
        return 0.0f64;
    }
    let now: f64 = atan2(dir.y, dir.x);
    return remainder(
        snap_rotation(now + atan2(cross(a, b), dot(a, b)), ctrl, shift) - now,
        2.0f64 * 3.141592653589793f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn near_corner(hit: *mut *mut Json, pos: V) -> i32 {
    let w: *mut Json = *hit;
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    if w.is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || get(w, c"a".as_ptr().cast_mut()).is_null()
        || find_id(walls, id(w)) != w
        || (item_locked(w) as i32) != 0
        || dist(
            closest(
                pos,
                pt(w, c"a".as_ptr().cast_mut()),
                pt(w, c"b".as_ptr().cast_mut()),
            ),
            pos,
        ) > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
            + 1.0f64 / fmax(0.01f64, tool_zoom())
    {
        return 0;
    }
    let mut best: f64 = 8.0f64 / fmax(0.01f64, tool_zoom());
    let mut grip: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if !here(o)
                    || !get(o, c"curve".as_ptr().cast_mut()).is_null()
                    || (item_locked(o) as i32) != 0
                    || !object_visible(plan(), o, c"walls".as_ptr().cast_mut(), false)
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
                                o,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let d: f64 = dist(q, pos);
                            if d > best
                                || dist(
                                    q,
                                    closest(
                                        q,
                                        pt(w, c"a".as_ptr().cast_mut()),
                                        pt(w, c"b".as_ptr().cast_mut()),
                                    ),
                                ) > 0.5f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if d == best && grip != 0 && o != w {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*hit) = o;
                            grip = k + 1;
                            best = d;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return grip;
}
