use crate::*;
const MAX_BARRIERS: i32 = 262144;
const MAX_WALK_POINTS: i32 = 524288;
const LEAF_SIZE: i32 = 12;
#[repr(C)]
#[derive(Copy, Clone)]
struct Barrier {
    pub a: V,
    pub b: V,
    pub half: f64,
    pub low: f64,
    pub high: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Branch {
    pub lo: V,
    pub hi: V,
    pub left: i32,
    pub right: i32,
    pub first: i32,
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SurfacePatch {
    pub box_: Bounds,
    pub first: i32,
    pub n: i32,
    pub origin: V,
    pub slope: V,
    pub z: f64,
    pub deck: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WalkWorld {
    pub p: *mut Json,
    pub site: *mut WalkSite,
    blocks: *mut Barrier,
    pub n: i32,
    pub capacity: i32,
    tree: *mut Branch,
    pub nodes: i32,
    surfaces: *mut SurfacePatch,
    pub patches: i32,
    pub patch_capacity: i32,
    pub points: *mut V,
    pub vertices: i32,
    pub point_capacity: i32,
    pub limited: bool,
}
unsafe fn block(w: *mut WalkWorld, a: V, b: V, thick: f64, low: f64, high: f64) {
    if (!(high > low + 0.0001f64)
        || thick < 0.0f64
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (a.x + a.y + b.x + b.y + thick + low + high) as f64,
        ) <= 0))
    {
        return;
    }
    if (*w).n == MAX_BARRIERS {
        (*w).limited = true;
        return;
    }
    if (*w).n == (*w).capacity {
        (*w).capacity = if (*w).capacity != 0 {
            ((*w).capacity * 2)
        } else {
            64
        };
        (*w).blocks = (resize(
            (*w).blocks as *mut c_void,
            (size_of::<Barrier>() * ((*w).capacity as usize)),
        ) as *mut Barrier);
    }
    (*(*w).blocks.offset({
        let place = &raw mut (*w).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Barrier {
        a: a,
        b: b,
        half: thick * 0.5f64,
        low: low,
        high: high,
    };
}

unsafe extern "C" fn horizontal_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut Barrier = a as *mut Barrier;
    let q: *mut Barrier = b as *mut Barrier;
    let x: f64 = (*p).a.x + (*p).b.x;
    let y: f64 = (*q).a.x + (*q).b.x;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn vertical_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut Barrier = a as *mut Barrier;
    let q: *mut Barrier = b as *mut Barrier;
    let x: f64 = (*p).a.y + (*p).b.y;
    let y: f64 = (*q).a.y + (*q).b.y;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn partition_blocks(w: *mut WalkWorld, first: i32, n: i32) -> i32 {
    let slot: i32 = {
        let place = &raw mut (*w).nodes;
        let old = *place;
        *place += 1;
        old
    };
    let b: *mut Branch = (*w).tree.offset(slot as isize);
    let mut a: V = v(f64::INFINITY, f64::INFINITY);
    let mut z: V = v(-(1e+300f64 as f32) as f64, -(1e+300f64 as f32) as f64);
    {
        let mut i: i32 = first;
        while i < first + n {
            {
                let r: Barrier = *(*w).blocks.offset(i as isize);
                a.x = fmin(a.x, fmin(r.a.x, r.b.x) - r.half);
                a.y = fmin(a.y, fmin(r.a.y, r.b.y) - r.half);
                z.x = fmax(z.x, fmax(r.a.x, r.b.x) + r.half);
                z.y = fmax(z.y, fmax(r.a.y, r.b.y) + r.half);
            }
            i += 1;
        }
    }
    (*b) = Branch {
        lo: a,
        hi: z,
        first: first,
        n: n,
        ..zeroed()
    };
    if n > LEAF_SIZE {
        qsort(
            (*w).blocks.offset(first as isize) as *mut c_void,
            n as usize,
            size_of::<Barrier>(),
            if z.x - a.x > z.y - a.y {
                (horizontal_order as *mut c_void)
            } else {
                (vertical_order as *mut c_void)
            },
        );
        (*b).left = partition_blocks(w, first, n / 2);
        (*b).right = partition_blocks(w, first + n / 2, n - n / 2);
    }
    return slot;
}

#[no_mangle]
pub unsafe extern "C" fn camera_crosses(from: V, to: V, a: V, b: V, clearance: f64) -> bool {
    let d: f64 = dist(to, closest(to, a, b));
    if d < clearance && d < dist(from, closest(from, a, b)) - 1e-06f64 {
        return true;
    }
    let delta: V = sub(to, from);
    let wall: V = sub(b, a);
    return cross(wall, sub(from, a)) * cross(wall, sub(to, a)) < 0.0f64
        && cross(delta, sub(a, from)) * cross(delta, sub(b, from)) < 0.0f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Sweep {
    pub from: V,
    pub to: V,
    pub lo: V,
    pub hi: V,
    pub foot: f64,
    pub head: f64,
    pub radius: f64,
    pub moving: bool,
}
unsafe fn obstructed(w: *mut WalkWorld, k: i32, s: *mut Sweep) -> bool {
    let b: *mut Branch = (*w).tree.offset(k as isize);
    if (*b).hi.x < (*s).lo.x
        || (*b).hi.y < (*s).lo.y
        || (*b).lo.x > (*s).hi.x
        || (*b).lo.y > (*s).hi.y
    {
        return false;
    }
    if (*b).n > LEAF_SIZE {
        return (obstructed(w, (*b).left, s) as i32) != 0
            || (obstructed(w, (*b).right, s) as i32) != 0;
    }
    {
        let mut j: i32 = (*b).first;
        'cycle1: while j < (*b).first + (*b).n {
            {
                let r: *mut Barrier = (*w).blocks.offset(j as isize);
                if (*r).high <= (*s).foot || (*r).low >= (*s).head {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let clear: f64 = (*r).half + (*s).radius;
                if ((if ((*s).moving as i32) != 0 {
                    (camera_crosses((*s).from, (*s).to, (*r).a, (*r).b, clear) as i32)
                } else {
                    ((dist((*s).to, closest((*s).to, (*r).a, (*r).b)) < clear) as i32)
                }) != 0)
                {
                    return true;
                }
            }
            j += 1;
        }
    }
    return false;
}

unsafe fn blocked(
    w: *mut WalkWorld,
    from: V,
    to: V,
    low: f64,
    high: f64,
    radius: f64,
    moving: bool,
) -> bool {
    if w.is_null() {
        return false;
    }
    if (*w).limited {
        return true;
    }
    let mut test: Sweep = Sweep {
        from: from,
        to: to,
        lo: v(fmin(from.x, to.x) - radius, fmin(from.y, to.y) - radius),
        hi: v(fmax(from.x, to.x) + radius, fmax(from.y, to.y) + radius),
        foot: low,
        head: high,
        radius: radius,
        moving: moving,
    };
    return (*w).n != 0 && (obstructed(w, 0, &raw mut test) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn camera_bump(w: *mut WalkWorld, from: V, to: V, eye: f64) -> bool {
    return blocked(
        w,
        from,
        to,
        eye - 6.000001f64,
        eye + 6.000001f64,
        6.0f64,
        true,
    );
}

unsafe fn patch(w: *mut WalkWorld, q: *mut V, n: i32, z: f64, origin: V, slope: V, deck: bool) {
    if (n < 3 || !(fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0)) {
        return;
    }
    if n > MAX_WALK_POINTS - (*w).vertices {
        (*w).limited = true;
        return;
    }
    if (*w).patches == (*w).patch_capacity {
        (*w).patch_capacity = if (*w).patch_capacity != 0 {
            ((*w).patch_capacity * 2)
        } else {
            32
        };
        (*w).surfaces = (resize(
            (*w).surfaces as *mut c_void,
            (size_of::<SurfacePatch>() * ((*w).patch_capacity as usize)),
        ) as *mut SurfacePatch);
    }
    if (*w).vertices + n > (*w).point_capacity {
        let mut capacity: i32 = if (*w).point_capacity != 0 {
            (*w).point_capacity
        } else {
            128
        };
        while capacity < (*w).vertices + n {
            capacity *= 2;
        }
        (*w).points = (resize(
            (*w).points as *mut c_void,
            (size_of::<V>() * (capacity as usize)),
        ) as *mut V);
        (*w).point_capacity = capacity;
    }
    let f: *mut SurfacePatch = (*w).surfaces.offset({
        let place = &raw mut (*w).patches;
        let old = *place;
        *place += 1;
        old
    } as isize);
    (*f) = SurfacePatch {
        first: (*w).vertices,
        n: n,
        origin: origin,
        slope: slope,
        z: z,
        deck: deck,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                include(&raw mut (*f).box_, *q.offset(i as isize));
                (*(*w).points.offset({
                    let place = &raw mut (*w).vertices;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *q.offset(i as isize);
            }
            i += 1;
        }
    }
}

unsafe fn surface_at(w: *mut WalkWorld, q: V, last: f64, deck: bool) -> f64 {
    let mut best: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*w).patches {
            {
                let s: *mut SurfacePatch = (*w).surfaces.offset(i as isize);
                let tol: f64 = if (deck as i32) != 0 {
                    0.26f64
                } else {
                    1e-05f64
                };
                if (((*s).deck as i32) != (deck as i32)
                    || q.x < (*s).box_.lo.x - tol
                    || q.x > (*s).box_.hi.x + tol
                    || q.y < (*s).box_.lo.y - tol
                    || q.y > (*s).box_.hi.y + tol)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let points: *mut V = (*w).points.offset((*s).first as isize);
                let mut hit: bool = inside(q, points, (*s).n);
                {
                    let mut k: i32 = 0;
                    while k < (*s).n && !hit {
                        hit = (dist(
                            q,
                            closest(
                                q,
                                *points.offset(k as isize),
                                *points.offset(((k + 1) % (*s).n) as isize),
                            ),
                        ) <= tol);
                        k += 1;
                    }
                }
                if !hit {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = (*s).z + dot((*s).slope, sub(q, (*s).origin));
                if fabs(z - last) < fabs(best - last) {
                    best = z;
                }
            }
            i += 1;
        }
    }
    return best;
}

unsafe extern "C" fn stair_patch(ctx: *mut c_void, t: *mut Tread) {
    let w: *mut WalkWorld = ctx as *mut WalkWorld;
    let mut z: f64 = (*t).top;
    let mut slope: V = zeroed::<V>();
    if (*t).flight != 0 || ((*t).ramp as i32) != 0 {
        let d: V = sub(
            *(&raw mut (*t).back as *mut V).offset(0isize),
            *(&raw mut (*t).front as *mut V).offset(0isize),
        );
        slope = mul(d, (*t).step / fmax(1e-09f64, dot(d, d)));
        z -= (*t).step
            * (if ((*t).ramp as i32) != 0 {
                1.0f64
            } else {
                0.5f64
            });
        {
            let mut i: i32 = 0;
            while i < 2 {
                block(
                    w,
                    *(&raw mut (*t).front as *mut V).offset(i as isize),
                    *(&raw mut (*t).back as *mut V).offset(i as isize),
                    1.5f64,
                    (*t).top - (*t).step - ((if ((*t).ramp as i32) != 0 { 2 } else { 10 }) as f64),
                    (*t).top + 2.0f64,
                );
                i += 1;
            }
        }
    }
    patch(
        w,
        (*t).points,
        (*t).count,
        z,
        *(&raw mut (*t).front as *mut V).offset(0isize),
        slope,
        false,
    );
}

unsafe fn rails(w: *mut WalkWorld, list: *mut RailList) {
    {
        let mut i: i32 = 0;
        while i < (*list).n {
            {
                let r: RailRun = *(*list).runs.offset(i as isize);
                let n: i32 = (if fabs(r.za - r.zb) < 0.001f64 {
                    1
                } else {
                    (clamp(ceil(dist(r.a, r.b) / 12.0f64), 1.0f64, 2048.0f64) as i32)
                });
                let d: V = mul(sub(r.b, r.a), 1.0f64 / (n as f64));
                let dz: f64 = (r.zb - r.za) / (n as f64);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let z: f64 = r.za + (j as f64) * dz;
                            block(
                                w,
                                add(r.a, mul(d, j as f64)),
                                add(r.a, mul(d, (j + 1) as f64)),
                                if (r.guard as i32) != 0 {
                                    3.5f64
                                } else {
                                    3.0f64
                                },
                                fmin(z, z + dz) - 2.0f64,
                                fmax(z, z + dz) + r.height,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    (*list).n = 0;
}

unsafe fn deck_patches(w: *mut WalkWorld, d: *mut Deck) {
    patch(
        w,
        (*d).outline,
        (*d).n,
        (*d).top,
        v(0.0f64, 0.0f64),
        v(0.0f64, 0.0f64),
        true,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).used {
            {
                let p: *mut DeckPart = (*d).parts.offset(i as isize);
                if (*p).type_ == DK_STEP || (*p).type_ == DK_STEP_BLOCK || (*p).type_ == DK_PAD {
                    patch(
                        w,
                        &raw mut (*p).q as *mut V,
                        4,
                        (*p).z,
                        v(0.0f64, 0.0f64),
                        v(0.0f64, 0.0f64),
                        true,
                    );
                } else if (*p).type_ == DK_COLUMN {
                    block(
                        w,
                        mul(
                            add(
                                *(&raw mut (*p).q as *mut V).offset(0isize),
                                *(&raw mut (*p).q as *mut V).offset(3isize),
                            ),
                            0.5f64,
                        ),
                        mul(
                            add(
                                *(&raw mut (*p).q as *mut V).offset(1isize),
                                *(&raw mut (*p).q as *mut V).offset(2isize),
                            ),
                            0.5f64,
                        ),
                        dist(
                            *(&raw mut (*p).q as *mut V).offset(0isize),
                            *(&raw mut (*p).q as *mut V).offset(3isize),
                        ),
                        (*p).z - (*p).depth,
                        (*p).z,
                    );
                }
            }
            i += 1;
        }
    }
    rails(w, &raw mut (*d).rails);
    free_deck(d);
}

unsafe extern "C" fn opening_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let u: *mut Json = *(a as *mut *mut Json);
    let z: *mut Json = *(b as *mut *mut Json);
    let order: i32 = strcmp(
        text(u, c"wallId".as_ptr().cast_mut()),
        text(z, c"wallId".as_ptr().cast_mut()),
    );
    if order != 0 {
        return order;
    }
    let x: f64 =
        num(u, c"offset".as_ptr().cast_mut()) - 0.5f64 * num(u, c"width".as_ptr().cast_mut());
    let y: f64 =
        num(z, c"offset".as_ptr().cast_mut()) - 0.5f64 * num(z, c"width".as_ptr().cast_mut());
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn wall_span(
    world: *mut WalkWorld,
    wall: *mut Json,
    profile: Profiles,
    base: f64,
    start: f64,
    end: f64,
    gap: *mut Json,
) {
    if end - start < 0.001f64 {
        return;
    }
    let mid: f64 = (start + end) * 0.5f64;
    let mut top: f64 = fmax(
        top_at(wall, profile, start, mid),
        top_at(wall, profile, end, mid),
    );
    {
        let mut i: i32 = 0;
        while i < profile.n {
            {
                let r: Rise = *profile.items.offset(i as isize);
                if r.a >= start && r.a < end {
                    top = fmax(top, top_at(wall, profile, r.a, r.a + 0.0001f64));
                }
                if r.b <= end && r.b > start {
                    top = fmax(top, top_at(wall, profile, r.b, r.b - 0.0001f64));
                }
            }
            i += 1;
        }
    }
    top += base;
    let a: V = along(wall, start);
    let b: V = along(wall, end);
    let width: f64 = num(wall, c"thickness".as_ptr().cast_mut());
    if gap.is_null()
        || (is(
            gap,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        block(world, a, b, width, base, top);
    } else {
        let sill: f64 = base + num(gap, c"sill".as_ptr().cast_mut());
        block(world, a, b, width, base, fmin(sill, top));
        block(
            world,
            a,
            b,
            width,
            fmax(base, sill + num(gap, c"height".as_ptr().cast_mut())),
            top,
        );
    }
}

unsafe fn wall_blocks(
    world: *mut WalkWorld,
    wall: *mut Json,
    profile: Profiles,
    base: f64,
    slots: *mut *mut Json,
    n: i32,
) {
    if (is(
        wall,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            wall,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let mut first: i32 = 0;
    let mut limit: i32 = n;
    while first < limit {
        let j: i32 = first + (limit - first) / 2;
        if (strcmp(
            text(*slots.offset(j as isize), c"wallId".as_ptr().cast_mut()),
            id(wall),
        ) < 0)
        {
            first = j + 1;
        } else {
            limit = j;
        }
    }
    let mut start: f64 = 0.0f64;
    let len: f64 = length(vec(wall));
    {
        let mut j: i32 = first;
        while (j < n
            && (is(
                *slots.offset(j as isize),
                c"wallId".as_ptr().cast_mut(),
                id(wall),
            ) as i32)
                != 0)
        {
            {
                let gap: *mut Json = *slots.offset(j as isize);
                let mid: f64 = num(gap, c"offset".as_ptr().cast_mut());
                let half: f64 = num(gap, c"width".as_ptr().cast_mut()) * 0.5f64;
                let a: f64 = clamp(mid - half, start, len);
                let b: f64 = clamp(mid + half, a, len);
                wall_span(world, wall, profile, base, start, a, null_mut::<Json>());
                wall_span(world, wall, profile, base, a, b, gap);
                start = b;
            }
            j += 1;
        }
    }
    wall_span(world, wall, profile, base, start, len, null_mut::<Json>());
}

unsafe fn object_blocks(w: *mut WalkWorld, level: *mut Json) {
    let p: *mut Json = (*w).p;
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let bottom: f64 = base + num(o, c"elevation".as_ptr().cast_mut());
                if !cabinet_type(o).is_null() {
                    let c: Cabinet = cabinet(p, o);
                    if (c.wall as i32) != 0 || strcmp(c.family, c"shelf".as_ptr().cast_mut()) == 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut shape: Footprint = cabinet_outline(c, false);
                    {
                        let mut j: i32 = 0;
                        while j < shape.n {
                            block(
                                w,
                                *(&raw mut shape.pt as *mut V).offset(j as isize),
                                *(&raw mut shape.pt as *mut V).offset(((j + 1) % shape.n) as isize),
                                1.0f64,
                                bottom,
                                bottom + c.height + 2.0f64,
                            );
                            j += 1;
                        }
                    }
                } else if is(
                    get(definition(app.lib, o), c"fx".as_ptr().cast_mut()),
                    c"chimney".as_ptr().cast_mut(),
                    c"masonry".as_ptr().cast_mut(),
                ) {
                    let c: Cabinet = cabinet(p, o);
                    let depth: f64 = fmax(
                        6.0f64,
                        c.depth
                            - num(
                                get(o, c"props".as_ptr().cast_mut()),
                                c"hearthDepth".as_ptr().cast_mut(),
                            ),
                    );
                    let mid: V = add(c.center, mul(c.d, (depth - c.depth) * 0.5f64));
                    let r: V = mul(c.u, c.width * 0.5f64);
                    block(
                        w,
                        sub(mid, r),
                        add(mid, r),
                        depth,
                        bottom,
                        bottom + c.height,
                    );
                }
            }
            i += 1;
        }
    }
    let tops: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(tops) {
            {
                let top: *mut Json = at(tops, i);
                if !is(top, c"levelId".as_ptr().cast_mut(), id(level))
                    || count(get(top, c"waterfall".as_ptr().cast_mut())) == 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut kitchen: Kitchen = counter_runs(p, level);
                {
                    let mut j: i32 = 0;
                    while j < kitchen.n {
                        {
                            let t: Counter = *kitchen.tops.offset(j as isize);
                            let n: i32 = count(t.outline);
                            {
                                let mut a: i32 = 0;
                                while !t.waterfall.is_null() && a < n {
                                    if *t.waterfall.offset(a as isize) {
                                        block(
                                            w,
                                            xy(at(t.outline, a)),
                                            xy(at(t.outline, (a + 1) % n)),
                                            t.thickness,
                                            base,
                                            base + t.bottom,
                                        );
                                    }
                                    a += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free_kitchen(&raw mut kitchen);
                break 'cycle3;
            }
            i += 1;
        }
    }
}

unsafe fn level_blocks(
    w: *mut WalkWorld,
    index: i32,
    slots: *mut *mut Json,
    n: i32,
    rail: *mut RailList,
) {
    let p: *mut Json = (*w).p;
    let level: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let beams: *mut Json = get(p, c"beams".as_ptr().cast_mut());
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let mut faces: Faces = detect(p, id(level));
    let prof: Profiles = build_wall_profiles(app.lib, p, index, &raw mut faces);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                if !is(wall, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) {
                    railing_runs(p, wall, rail);
                    rails(w, rail);
                } else if is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"deck-railing".as_ptr().cast_mut(),
                ) {
                    let mut d: Deck = deck_railing(p, wall, &raw mut faces);
                    deck_patches(w, &raw mut d);
                } else {
                    wall_blocks(w, wall, wall_profile(prof, wall), base, slots, n);
                }
            }
            i += 1;
        }
    }
    free(prof.items as *mut c_void);
    if index > 0 && count(get(p, c"stairs".as_ptr().cast_mut())) != 0 {
        well_guards(p, index, &raw mut faces, rail);
        rails(w, rail);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(beams) {
            {
                let o: *mut Json = at(beams, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let top: f64 = base + beam_top(app.lib, p, level, &raw mut faces, o);
                block(
                    w,
                    pt(o, c"a".as_ptr().cast_mut()),
                    pt(o, c"b".as_ptr().cast_mut()),
                    num(o, c"width".as_ptr().cast_mut()),
                    top - num(o, c"depth".as_ptr().cast_mut()),
                    top,
                );
            }
            i += 1;
        }
    }
    object_blocks(w, level);
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    {
        let mut i: i32 = -count(decks);
        'cycle3: while i < faces.n {
            {
                let o: *mut Json = (if i < 0 {
                    at(decks, (-i) - 1)
                } else {
                    (*faces.room.offset(i as isize)).tag
                });
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                    || (i >= 0 && !is_platform(p, o))
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut d: Deck = walking_deck(p, o, &raw mut faces, i);
                deck_patches(w, &raw mut d);
            }
            i += 1;
        }
    }
    free_faces(&raw mut faces);
}

unsafe fn boundary_blocks(w: *mut WalkWorld) {
    let p: *mut Json = (*w).p;
    let fences: *mut Json = get(p, c"fences".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"terrainWalls".as_ptr().cast_mut());
    if count(fences) == 0 && count(walls) == 0 {
        return;
    }
    let field: *mut TerrainField = terrain_field(p);
    let grade: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    {
        let mut i: i32 = 0;
        while i < count(fences) {
            {
                let o: *mut Json = at(fences, i);
                let mut f: FenceLayout = fence_layout(o);
                if f.limited {
                    (*w).limited = true;
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < f.n && (j + 1 < f.n || (f.closed as i32) != 0)) {
                        {
                            if (*f.post.offset(j as isize)).gate {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let a: V = (*f.post.offset(j as isize)).p;
                            let b: V = (*f.post.offset(((j + 1) % f.n) as isize)).p;
                            let x: f64 = landscape_height(field, a, grade);
                            let y: f64 = landscape_height(field, b, grade);
                            block(
                                w,
                                a,
                                b,
                                4.0f64,
                                fmin(x, y) - 6.0f64,
                                fmax(x, y) + num(o, c"height".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
                free_fence(&raw mut f);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if is(o, c"kind".as_ptr().cast_mut(), c"curb".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
                let line: *mut Json = site_path(o, closed);
                {
                    let mut j: i32 = 0;
                    while (j < count(line) && (j + 1 < count(line) || (closed as i32) != 0)) {
                        {
                            let a: V = xy(at(line, j));
                            let b: V = xy(at(line, (j + 1) % count(line)));
                            let x: f64 = landscape_height(field, a, grade);
                            let y: f64 = landscape_height(field, b, grade);
                            block(
                                w,
                                a,
                                b,
                                number(o, c"thickness".as_ptr().cast_mut(), 4.0f64),
                                fmin(x, y) - 12.0f64,
                                fmax(x, y) + num(o, c"height".as_ptr().cast_mut()) + 48.0f64,
                            );
                        }
                        j += 1;
                    }
                }
                drop(line);
            }
            i += 1;
        }
    }
    terrain_free(field);
}

#[no_mangle]
pub unsafe extern "C" fn walk_world(p: *mut Json, site: *mut WalkSite) -> *mut WalkWorld {
    let w: *mut WalkWorld =
        (resize(null_mut::<c_void>(), size_of::<WalkWorld>()) as *mut WalkWorld);
    (*w) = WalkWorld {
        p: p,
        site: site,
        ..zeroed()
    };
    let mut runs: RailList = zeroed::<RailList>();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let mut slots: *mut *mut Json = null_mut::<*mut Json>();
    if count(ops) != 0 {
        let bytes: usize = ((count(ops) as usize) * size_of::<*mut Json>());
        slots = (resize(null_mut::<c_void>(), bytes) as *mut *mut Json);
        memcpy(slots as *mut c_void, (*ops).child as *mut c_void, bytes);
        qsort(
            slots as *mut c_void,
            count(ops) as usize,
            size_of::<*mut Json>(),
            opening_order as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            level_blocks(w, i, slots, count(ops), &raw mut runs);
            i += 1;
        }
    }
    free(slots as *mut c_void);
    {
        let mut i: i32 = 0;
        while i < count(stairs) {
            {
                let o: *mut Json = at(stairs, i);
                stair_layout(p, o, stair_patch as *mut c_void, w as *mut c_void);
                stair_rails(p, o, &raw mut runs);
                rails(w, &raw mut runs);
            }
            i += 1;
        }
    }
    free(runs.runs as *mut c_void);
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: p,
        ..zeroed()
    };
    chimney_list(&raw mut scene);
    {
        let mut i: i32 = 0;
        while i < scene.nstacks {
            {
                let mut c: Chimney = *scene.stacks.offset(i as isize);
                {
                    let mut j: i32 = 0;
                    while j < c.n {
                        block(
                            w,
                            *(&raw mut c.q as *mut V).offset(j as isize),
                            *(&raw mut c.q as *mut V).offset(((j + 1) % c.n) as isize),
                            0.0f64,
                            c.base,
                            c.top,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(scene.stacks as *mut c_void);
    boundary_blocks(w);
    if (*w).n != 0 {
        (*w).tree = (resize(
            null_mut::<c_void>(),
            (((4usize * ((*w).n as usize)) / (LEAF_SIZE as usize) + 1usize) * size_of::<Branch>()),
        ) as *mut Branch);
        partition_blocks(w, 0, (*w).n);
    }
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn free_walk_world(w: *mut WalkWorld) {
    if w.is_null() {
        return;
    }
    free((*w).tree as *mut c_void);
    free((*w).blocks as *mut c_void);
    free((*w).points as *mut c_void);
    free((*w).surfaces as *mut c_void);
    free(w as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn walkable(p: *mut Json, level: *mut i8, pos: V) -> bool {
    let floor: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), level);
    if floor.is_null() {
        return false;
    }
    let w: *mut WalkWorld = walk_world(p, null_mut::<WalkSite>());
    let base: f64 = num(floor, c"elevation".as_ptr().cast_mut());
    let ok: bool = !blocked(
        w,
        pos,
        pos,
        base + 14.0f64,
        base + fmax(
            15.0f64,
            number(
                camera_defaults(p),
                c"eyeHeight".as_ptr().cast_mut(),
                60.0f64,
            ),
        ),
        10.0f64,
        false,
    );
    free_walk_world(w);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn walking_step(
    world: *mut WalkWorld,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    eye: f64,
    bump: bool,
) -> bool {
    let p: *mut Json = (*world).p;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let current: *mut Json = at(levels, *floor_index);
    if current.is_null() {
        return false;
    }
    let site: *mut WalkSite = (*world).site;
    let last: f64 = *height;
    if (bump as i32) != 0
        && (blocked(
            world,
            start,
            end,
            last + 14.0f64,
            last + fmax(15.0f64, eye),
            10.0f64,
            true,
        ) as i32)
            != 0
    {
        return false;
    }
    let mut candidate: f64 = surface_at(world, end, last, false);
    if fabs(candidate - last) > 14.0001f64 {
        candidate = -(1e+300f64 as f32) as f64;
    }
    let on_stair: bool = fabs(surface_at(world, start, last, false) - last) < 0.1f64;
    if !(fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        let porch: f64 = surface_at(world, end, last, true);
        if (fpclassify(2, 1, -1i32, -2i32, 0, porch as f64) <= 0
            && fabs(porch - last) <= 14.0001f64)
        {
            (*height) = porch;
            return true;
        }
        if !on_stair
            && (!site.is_null()
                || count(get(p, c"slabs".as_ptr().cast_mut())) != 0
                || count(get(p, c"roomTags".as_ptr().cast_mut())) != 0
                || fabs(last - num(current, c"elevation".as_ptr().cast_mut())) > 0.01f64)
        {
            let z: f64 = walk_level_base(p, current, site, end);
            if (fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
                if fabs(z - last) > 14.0001f64 {
                    return false;
                }
                (*height) = z;
                return true;
            }
        }
    }
    let mut nearest: i32 = *floor_index;
    let target: f64 = (if (fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        candidate
    } else {
        last
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                if ((is(
                    level,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && num(level, c"height".as_ptr().cast_mut()) < 72.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(num(level, c"elevation".as_ptr().cast_mut()) - target)
                    < fabs(num(at(levels, nearest), c"elevation".as_ptr().cast_mut()) - target)
                {
                    nearest = i;
                }
            }
            i += 1;
        }
    }
    let mut ground: f64 = num(at(levels, nearest), c"elevation".as_ptr().cast_mut());
    if !(fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        let grade: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
        if (fabs(last - grade) < fabs(last - ground)
            && ((on_stair as i32) != 0 || fabs(last - grade) <= 14.0001f64))
        {
            ground = grade;
        }
        if (on_stair as i32) != 0 && fabs(ground - last) > 14.0001f64 {
            return false;
        }
        candidate = ground;
    }
    if nearest != (*floor_index) && fabs(candidate - ground) < 10.0f64 {
        if (bump as i32) != 0
            && (blocked(
                world,
                start,
                end,
                candidate + 14.0f64,
                candidate + fmax(15.0f64, eye),
                10.0f64,
                true,
            ) as i32)
                != 0
        {
            return false;
        }
        (*floor_index) = nearest;
    }
    (*height) = candidate;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn walk_step(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
) -> bool {
    let site: *mut WalkSite = walk_site(p);
    let ok: bool = walk_step_on(p, floor_index, start, end, height, site);
    walk_site_free(site);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn walk_step_on(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    site: *mut WalkSite,
) -> bool {
    let w: *mut WalkWorld = walk_world(p, site);
    let ok: bool = walking_step(
        w,
        floor_index,
        start,
        end,
        height,
        number(
            camera_defaults(p),
            c"eyeHeight".as_ptr().cast_mut(),
            60.0f64,
        ),
        true,
    );
    free_walk_world(w);
    return ok;
}
