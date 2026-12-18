use crate::*;
#[no_mangle]
pub unsafe extern "C" fn point(p: V) -> *mut Json {
    let j: *mut Json = node(OBJECT);
    setxy(j, p);
    return j;
}

#[no_mangle]
pub unsafe extern "C" fn setpt(j: *mut Json, key: *mut i8, p: V) {
    let c: *mut Json = get(j, key);
    if c.is_null() || (*c).kind != OBJECT {
        put(j, key, point(p));
    } else {
        setxy(c, p);
    }
}

#[no_mangle]
pub unsafe extern "C" fn closest(p: V, a: V, b: V) -> V {
    let d: V = sub(b, a);
    let n: f64 = dot(d, d);
    return if n < 1e-12f64 {
        a
    } else {
        add(a, mul(d, clamp(dot(sub(p, a), d) / n, 0.0f64, 1.0f64)))
    };
}

#[no_mangle]
pub unsafe extern "C" fn inside(p: V, poly: *mut V, n: i32) -> bool {
    let mut in_: bool = false;
    {
        let mut i: i32 = 0;
        let mut j: i32 = n - 1;
        while i < n {
            {
                let a: V = *poly.offset(i as isize);
                let b: V = *poly.offset(j as isize);
                if (((a.y > p.y) as i32) != ((b.y > p.y) as i32)
                    && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x)
                {
                    in_ = !in_;
                }
            }
            j = {
                let place = &raw mut i;
                let old = *place;
                *place += 1;
                old
            };
        }
    }
    return in_;
}

#[no_mangle]
pub unsafe extern "C" fn include(b: *mut Bounds, p: V) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, p.x as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, p.y as f64) <= 0)
        || fabs(p.x) > 100000000.0f64
        || fabs(p.y) > 100000000.0f64)
    {
        return;
    }
    if !(*b).valid {
        (*b).lo = {
            let value = p;
            (*b).hi = value;
            value
        };
        (*b).valid = true;
    }
    (*b).lo = v(fmin((*b).lo.x, p.x), fmin((*b).lo.y, p.y));
    (*b).hi = v(fmax((*b).hi.x, p.x), fmax((*b).hi.y, p.y));
}

#[no_mangle]
pub unsafe extern "C" fn clip_polygon(
    points: *mut V,
    n: i32,
    normal: V,
    threshold: f64,
    out: *mut V,
    capacity: i32,
) -> i32 {
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = *points.offset(i as isize);
                let b: V = *points.offset(((i + 1) % n) as isize);
                let da: f64 = dot(a, normal) - threshold;
                let db: f64 = dot(b, normal) - threshold;
                if da >= (-1e-07f64) {
                    if m >= capacity {
                        return 0;
                    }
                    (*out.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                }
                if (da > 1e-07f64 && db < (-1e-07f64)) || (db > 1e-07f64 && da < (-1e-07f64)) {
                    if m >= capacity {
                        return 0;
                    }
                    (*out.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = add(a, mul(sub(b, a), da / (da - db)));
                }
            }
            i += 1;
        }
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn arc_geometry(
    start: V,
    mid: V,
    end: V,
    center: *mut V,
    sweep: *mut f64,
) -> bool {
    let a: V = sub(mid, start);
    let b: V = sub(end, start);
    let det: f64 = cross(a, b) * 2.0f64;
    if fabs(det) <= 1e-08f64 {
        return false;
    }
    (*center) = add(
        start,
        mul(
            perp(sub(mul(a, dot(b, b)), mul(b, dot(a, a)))),
            1.0f64 / det,
        ),
    );
    let u: V = sub(start, *center);
    let t: V = sub(end, *center);
    (*sweep) = atan2(cross(u, t), dot(u, t));
    if (*sweep) * det < 0.0f64 {
        *sweep += if det > 0.0f64 {
            (2.0f64 * 3.141592653589793f64)
        } else {
            ((-2i32 as f64) * 3.141592653589793f64)
        };
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn bounds(plan: *mut Json, level: *mut i8) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    let terrain: *mut Json = get(plan, c"terrain".as_ptr().cast_mut());
    if !terrain.is_null()
        && !flag(terrain, c"cleared".as_ptr().cast_mut())
        && (level.is_null() || strcmp(level, id(site_floor(plan))) == 0)
    {
        b = site_bounds(plan);
    }
    let mut names: [*mut i8; 25] = [
        c"walls".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"cadBlocks".as_ptr().cast_mut(),
        c"cadImports".as_ptr().cast_mut(),
        c"framingLines".as_ptr().cast_mut(),
        c"framingMembers".as_ptr().cast_mut(),
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"moldingPolylines".as_ptr().cast_mut(),
        c"gableLines".as_ptr().cast_mut(),
        c"ceilingPlanes".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"piers".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 25]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(plan, *(&raw mut names as *mut *mut i8).offset(i as isize));
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(a) {
                        {
                            let x: *mut Json = at(a, k);
                            if strcmp(
                                *(&raw mut names as *mut *mut i8).offset(i as isize),
                                c"framingMembers".as_ptr().cast_mut(),
                            ) == 0
                            {
                                let floor_id: *mut i8 =
                                    if (*text(x, c"planLevelId".as_ptr().cast_mut()) as i32) != 0 {
                                        text(x, c"planLevelId".as_ptr().cast_mut())
                                    } else {
                                        text(x, c"levelId".as_ptr().cast_mut())
                                    };
                                let mut start: V = zeroed::<V>();
                                let mut end: V = zeroed::<V>();
                                if (level.is_null() || strcmp(level, floor_id) == 0)
                                    && (frame_endpoints(x, &raw mut start, &raw mut end) as i32)
                                        != 0
                                {
                                    include(&raw mut b, start);
                                    include(&raw mut b, end);
                                }
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !level.is_null()
                                && !get(x, c"levelId".as_ptr().cast_mut()).is_null()
                                && !is(x, c"levelId".as_ptr().cast_mut(), level)
                                && !is(x, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut())
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(
                                *(&raw mut names as *mut *mut i8).offset(i as isize),
                                c"cadBlocks".as_ptr().cast_mut(),
                            ) == 0
                                || strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"dimensions".as_ptr().cast_mut(),
                                ) == 0
                                || strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"cadImports".as_ptr().cast_mut(),
                                ) == 0
                            {
                                let bb: Bounds = if strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"dimensions".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    dim_bounds(plan, x)
                                } else {
                                    (if strcmp(
                                        *(&raw mut names as *mut *mut i8).offset(i as isize),
                                        c"cadImports".as_ptr().cast_mut(),
                                    ) == 0
                                    {
                                        imported_bounds(plan, x)
                                    } else {
                                        cad_block_bounds(plan, x)
                                    })
                                };
                                if bb.valid {
                                    include(&raw mut b, bb.lo);
                                    include(&raw mut b, bb.hi);
                                }
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(
                                *(&raw mut names as *mut *mut i8).offset(i as isize),
                                c"cadShapes".as_ptr().cast_mut(),
                            ) == 0
                            {
                                include_cad(&raw mut b, x);
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if strcmp(
                                *(&raw mut names as *mut *mut i8).offset(i as isize),
                                c"ceilingPlanes".as_ptr().cast_mut(),
                            ) == 0
                                || strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"piers".as_ptr().cast_mut(),
                                ) == 0
                            {
                                let mut q: [V; 32] = [zeroed::<V>(); 32];
                                let mut n: i32 = 4;
                                if strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"piers".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    n = pier_outline(x, &raw mut q as *mut V);
                                } else {
                                    ceiling_corners(x, &raw mut q as *mut V);
                                }
                                {
                                    let mut j: i32 = 0;
                                    while j < n {
                                        include(
                                            &raw mut b,
                                            *(&raw mut q as *mut V).offset(j as isize),
                                        );
                                        j += 1;
                                    }
                                }
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !get(x, c"a".as_ptr().cast_mut()).is_null() {
                                include(&raw mut b, pt(x, c"a".as_ptr().cast_mut()));
                                include(&raw mut b, pt(x, c"b".as_ptr().cast_mut()));
                                if !get(x, c"offset".as_ptr().cast_mut()).is_null() {
                                    let d: V = mul(
                                        perp(unit(vec(x))),
                                        num(x, c"offset".as_ptr().cast_mut()),
                                    );
                                    include(&raw mut b, add(pt(x, c"a".as_ptr().cast_mut()), d));
                                    include(&raw mut b, add(pt(x, c"b".as_ptr().cast_mut()), d));
                                }
                            }
                            if !get(x, c"at".as_ptr().cast_mut()).is_null() {
                                include(&raw mut b, pt(x, c"at".as_ptr().cast_mut()));
                            }
                            if !get(x, c"x".as_ptr().cast_mut()).is_null() {
                                let q: V = xy(x);
                                let mut corners: [V; 4] = [zeroed::<V>(); 4];
                                let angle: f64 = num(x, c"rotation".as_ptr().cast_mut());
                                let depth: f64 = num(x, c"depth".as_ptr().cast_mut());
                                if strcmp(
                                    *(&raw mut names as *mut *mut i8).offset(i as isize),
                                    c"stairs".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    let layout: StairLayout = stair_layout(
                                        plan,
                                        x,
                                        null_mut::<c_void>(),
                                        null_mut::<c_void>(),
                                    );
                                    include(&raw mut b, layout.box_.lo);
                                    include(&raw mut b, layout.box_.hi);
                                    {
                                        k += 1;
                                        continue 'cycle2;
                                    }
                                }
                                footprint(
                                    q,
                                    angle,
                                    num(x, c"width".as_ptr().cast_mut()),
                                    depth,
                                    &raw mut corners as *mut V,
                                );
                                {
                                    let mut j: i32 = 0;
                                    while j < 4 {
                                        include(
                                            &raw mut b,
                                            *(&raw mut corners as *mut V).offset(j as isize),
                                        );
                                        j += 1;
                                    }
                                }
                            }
                            let mut pts: *mut Json = get(x, c"pts".as_ptr().cast_mut());
                            if pts.is_null() {
                                pts = get(x, c"outline".as_ptr().cast_mut());
                            }
                            {
                                let mut t: i32 = 0;
                                while t < count(pts) {
                                    {
                                        let q: V = xy(at(pts, t));
                                        let r: f64 = if (is(
                                            x,
                                            c"shape".as_ptr().cast_mut(),
                                            c"line".as_ptr().cast_mut(),
                                        )
                                            as i32)
                                            != 0
                                        {
                                            (num(x, c"width".as_ptr().cast_mut()) / 2.0f64)
                                        } else {
                                            fmax(
                                                num(x, c"r".as_ptr().cast_mut()),
                                                fmax(
                                                    num(x, c"rx".as_ptr().cast_mut()),
                                                    num(x, c"ry".as_ptr().cast_mut()),
                                                ),
                                            )
                                        };
                                        include(&raw mut b, sub(q, v(r, r)));
                                        include(&raw mut b, add(q, v(r, r)));
                                    }
                                    t += 1;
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
    return b;
}

/* Intersect two offset wall faces. Limit the spike at nearly parallel joins. */

unsafe fn join(p: V, u: V, h: f64, q: V, d: V, k: f64) -> V {
    let a: V = add(p, mul(perp(u), h));
    let b: V = add(q, mul(perp(d), k));
    let det: f64 = cross(u, d);
    if fabs(det) < 1e-07f64 {
        return a;
    }
    let s: f64 = cross(sub(b, a), d) / det;
    return if fabs(s) > 8.0f64 * (fabs(h) + fabs(k)) {
        a
    } else {
        add(a, mul(u, s))
    };
}

#[no_mangle]
pub unsafe extern "C" fn offset_ring(points: *mut V, n: i32, inset: f64, out: *mut V) -> bool {
    if n < 3 || n > 8192 {
        return false;
    }
    let mut signed_area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            signed_area += cross(
                *points.offset(i as isize),
                *points.offset(((i + 1) % n) as isize),
            );
            i += 1;
        }
    }
    if fabs(signed_area) < 0.001f64 {
        return false;
    }
    let amount: f64 = if signed_area < 0.0f64 {
        (-inset)
    } else {
        inset
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let p: V = *points.offset(i as isize);
                let u: V = unit(sub(p, *points.offset((((i + n) - 1) % n) as isize)));
                let d: V = unit(sub(*points.offset(((i + 1) % n) as isize), p));
                (*out.offset(i as isize)) = join(p, u, amount, p, d, amount);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let next: i32 = (i + 1) % n;
                if (dot(
                    sub(*out.offset(next as isize), *out.offset(i as isize)),
                    sub(*points.offset(next as isize), *points.offset(i as isize)),
                ) <= 1e-06f64)
                {
                    return false;
                }
                if inset > 0.0f64 && !inside(*out.offset(i as isize), points, n) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

/* All offsets are signed distances to the left of the directed wall. */

#[no_mangle]
pub unsafe extern "C" fn wall_band(p: *mut Json, w: *mut Json, section: i32) -> Range1 {
    let mut half: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    if section == WALL_FOOTING {
        half = number(
            w,
            c"footingWidth".as_ptr().cast_mut(),
            number(
                get(p, c"foundation".as_ptr().cast_mut()),
                c"footingWidth".as_ptr().cast_mut(),
                16.0f64,
            ),
        ) * 0.5f64;
        return Range1 {
            lo: -half,
            hi: half,
        };
    }
    let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
    let plain: Range1 = Range1 {
        lo: -half,
        hi: half,
    };
    if section == WALL_UPPER
        || pony.is_null()
        || (section == WALL_CAP && !flag(pony, c"cap".as_ptr().cast_mut()))
    {
        return plain;
    }
    let lower: *mut Json = find_id(
        get(p, c"wallTypes".as_ptr().cast_mut()),
        text(pony, c"lowerTypeId".as_ptr().cast_mut()),
    );
    let lo: f64 = type_width(lower) * 0.5f64;
    if lo <= 0.0f64 {
        return plain;
    }
    let shift: f64 = pony_offset(p, w, lower);
    if section == WALL_LOWER {
        return Range1 {
            lo: shift - lo,
            hi: shift + lo,
        };
    }
    let sign: f64 = (if (flag(w, c"reverseLayers".as_ptr().cast_mut()) as i32) != 0 {
        (-1i32)
    } else {
        1
    }) as f64;
    let inner: f64 = sign * (half - 0.25f64);
    let outer: f64 = sign * (fmax(half, lo + sign * shift) + 1.0f64);
    return Range1 {
        lo: fmin(inner, outer),
        hi: fmax(inner, outer),
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallBox {
    pub lo: V,
    pub hi: V,
    pub index: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WallIndex {
    pub all: *mut Json,
    pub nearby: Json,
    boxes: *mut WallBox,
    pub matches: *mut i32,
}
unsafe extern "C" fn wall_x(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut WallBox = left as *mut WallBox;
    let b: *mut WallBox = right as *mut WallBox;
    let x: f64 = (*a).lo.x + (*a).hi.x;
    let y: f64 = (*b).lo.x + (*b).hi.x;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn wall_y(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut WallBox = left as *mut WallBox;
    let b: *mut WallBox = right as *mut WallBox;
    let x: f64 = (*a).lo.y + (*a).hi.y;
    let y: f64 = (*b).lo.y + (*b).hi.y;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn wall_sequence(left: *mut c_void, right: *mut c_void) -> i32 {
    return (*(left as *mut i32)) - (*(right as *mut i32));
}

unsafe fn wall_box(w: *mut Json, index: i32) -> WallBox {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    return WallBox {
        lo: v(fmin(a.x, b.x), fmin(a.y, b.y)),
        hi: v(fmax(a.x, b.x), fmax(a.y, b.y)),
        index: index,
    };
}

// Interior boxes use the second half of the same allocation. A subtree of
// n leaves occupies n-1 interior slots, so neither links nor pointers are needed.

unsafe fn group_walls(leaf: *mut WallBox, tree: *mut WallBox, n: i32) {
    if n < 2 {
        return;
    }
    (*tree) = *leaf;
    {
        let mut i: i32 = 1;
        while i < n {
            {
                (*tree).lo.x = fmin((*tree).lo.x, (*leaf.offset(i as isize)).lo.x);
                (*tree).lo.y = fmin((*tree).lo.y, (*leaf.offset(i as isize)).lo.y);
                (*tree).hi.x = fmax((*tree).hi.x, (*leaf.offset(i as isize)).hi.x);
                (*tree).hi.y = fmax((*tree).hi.y, (*leaf.offset(i as isize)).hi.y);
            }
            i += 1;
        }
    }
    if n <= 8 {
        return;
    }
    qsort(
        leaf as *mut c_void,
        n as usize,
        size_of::<WallBox>(),
        if (*tree).hi.x - (*tree).lo.x >= (*tree).hi.y - (*tree).lo.y {
            (wall_x as *mut c_void)
        } else {
            (wall_y as *mut c_void)
        },
    );
    let left: i32 = n / 2;
    group_walls(leaf, tree.offset(1isize), left);
    group_walls(
        leaf.offset(left as isize),
        tree.offset(left as isize),
        n - left,
    );
}

#[no_mangle]
pub unsafe extern "C" fn wall_index(walls: *mut Json) -> *mut WallIndex {
    let index: *mut WallIndex =
        (resize(null_mut::<c_void>(), size_of::<WallIndex>()) as *mut WallIndex);
    (*index) = WallIndex {
        all: walls,
        ..zeroed()
    };
    let n: i32 = count(walls);
    if n < 32 {
        return index;
    }
    (*index).nearby = Json {
        kind: ARRAY,
        cap: n,
        child: (resize(
            null_mut::<c_void>(),
            ((n as usize) * size_of::<*mut Json>()),
        ) as *mut *mut Json),
        ..zeroed()
    };
    (*index).boxes = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<WallBox>()),
    ) as *mut WallBox);
    (*index).matches =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < n {
            (*(*index).boxes.offset(i as isize)) = wall_box(at(walls, i), i);
            i += 1;
        }
    }
    group_walls((*index).boxes, (*index).boxes.offset(n as isize), n);
    return index;
}

#[no_mangle]
pub unsafe extern "C" fn free_wall_index(index: *mut WallIndex) {
    if index.is_null() {
        return;
    }
    free((*index).boxes as *mut c_void);
    free((*index).matches as *mut c_void);
    free((*index).nearby.child as *mut c_void);
    free(index as *mut c_void);
}

unsafe fn intersects_wall(a: *mut WallBox, b: *mut WallBox) -> bool {
    return (*a).lo.x <= (*b).hi.x
        && (*a).hi.x >= (*b).lo.x
        && (*a).lo.y <= (*b).hi.y
        && (*a).hi.y >= (*b).lo.y;
}

unsafe fn scan_walls(
    index: *mut WallIndex,
    leaf: *mut WallBox,
    tree: *mut WallBox,
    n: i32,
    query: *mut WallBox,
) {
    if !intersects_wall(tree, query) {
        return;
    }
    if n <= 8 {
        {
            let mut i: i32 = 0;
            while i < n {
                if intersects_wall(leaf.offset(i as isize), query) {
                    (*(*index).matches.offset({
                        let place = &raw mut (*index).nearby.n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (*leaf.offset(i as isize)).index;
                }
                i += 1;
            }
        }
        return;
    }
    let left: i32 = n / 2;
    scan_walls(index, leaf, tree.offset(1isize), left, query);
    scan_walls(
        index,
        leaf.offset(left as isize),
        tree.offset(left as isize),
        n - left,
        query,
    );
}

#[no_mangle]
pub unsafe extern "C" fn nearby_walls(index: *mut WallIndex, wall: *mut Json) -> *mut Json {
    if (*index).boxes.is_null() {
        return (*index).all;
    }
    let mut query: WallBox = wall_box(wall, 0);
    query.lo = sub(query.lo, v(0.52f64, 0.52f64));
    query.hi = add(query.hi, v(0.52f64, 0.52f64));
    (*index).nearby.n = 0;
    let size: i32 = (*index).nearby.cap;
    scan_walls(
        index,
        (*index).boxes,
        (*index).boxes.offset(size as isize),
        size,
        &raw mut query,
    );
    let n: i32 = (*index).nearby.n;
    if n > size / 2 {
        return (*index).all;
    }
    if n > 1 {
        qsort(
            (*index).matches as *mut c_void,
            n as usize,
            size_of::<i32>(),
            wall_sequence as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while i < n {
            (*(*index).nearby.child.offset(i as isize)) =
                at((*index).all, *(*index).matches.offset(i as isize));
            i += 1;
        }
    }
    return &raw mut (*index).nearby;
}

unsafe fn wall_distance(band: Range1, reverse: bool, side: i32) -> f64 {
    if reverse {
        return if side != 0 { (-band.hi) } else { (-band.lo) };
    }
    return if side != 0 { band.lo } else { band.hi };
}

unsafe fn joined_outline(
    plan0: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    corners: *mut V,
) {
    let band: Range1 = wall_band(plan0, w, section);
    {
        let mut end: i32 = 0;
        while end < 2 {
            {
                let p: V = pt(
                    w,
                    if end != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                );
                let u: V = mul(unit(vec(w)), (if end != 0 { (-1i32) } else { 1 }) as f64);
                let mut best: [f64; 2] =
                    [2.0f64 * 3.141592653589793f64, 2.0f64 * 3.141592653589793f64];
                let mut tips: [V; 2] = [zeroed::<V>(); 2];
                {
                    let mut side: i32 = 0;
                    while side < 2 {
                        (*(&raw mut tips as *mut V).offset(side as isize)) =
                            add(p, mul(perp(u), wall_distance(band, end != 0, side)));
                        side += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(walls) {
                        {
                            let other: *mut Json = at(walls, i);
                            if other == w
                                || !is(
                                    other,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                                || (is(
                                    other,
                                    c"kind".as_ptr().cast_mut(),
                                    c"divider".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if section == WALL_FOOTING && !has_footing(plan0, other) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = pt(other, c"a".as_ptr().cast_mut());
                            let b: V = pt(other, c"b".as_ptr().cast_mut());
                            let q: V = closest(p, a, b);
                            if dist(p, q) > 0.51f64 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let adjacent: Range1 = wall_band(plan0, other, section);
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < 2 {
                                    {
                                        let t: V = sub(if j != 0 { b } else { a }, q);
                                        if length(t) < 0.51f64 {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let d: V = unit(t);
                                        let mut angle: f64 = atan2(cross(u, d), dot(u, d));
                                        if angle < 0.0f64 {
                                            angle += 2.0f64 * 3.141592653589793f64;
                                        }
                                        {
                                            let mut side: i32 = 0;
                                            'cycle5: while side < 2 {
                                                {
                                                    let delta: f64 = if side != 0 {
                                                        (2.0f64 * 3.141592653589793f64 - angle)
                                                    } else {
                                                        angle
                                                    };
                                                    if (delta < 0.001f64
                                                        || delta
                                                            >= (*(&raw mut best as *mut f64)
                                                                .offset(side as isize)))
                                                    {
                                                        {
                                                            side += 1;
                                                            continue 'cycle5;
                                                        }
                                                    }
                                                    (*(&raw mut best as *mut f64)
                                                        .offset(side as isize)) = delta;
                                                    (*(&raw mut tips as *mut V)
                                                        .offset(side as isize)) = join(
                                                        p,
                                                        u,
                                                        wall_distance(band, end != 0, side),
                                                        q,
                                                        d,
                                                        wall_distance(adjacent, j == 0, 1 - side),
                                                    );
                                                }
                                                side += 1;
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
                (*corners.offset((if end != 0 { 2 } else { 0 }) as isize)) =
                    *(&raw mut tips as *mut V).offset(0isize);
                (*corners.offset((if end != 0 { 1 } else { 3 }) as isize)) =
                    *(&raw mut tips as *mut V).offset(1isize);
            }
            end += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn outline(walls: *mut Json, w: *mut Json, corners: *mut V) {
    joined_outline(null_mut::<Json>(), walls, w, WALL_UPPER, corners);
}

#[no_mangle]
pub unsafe extern "C" fn section_corners(
    p: *mut Json,
    w: *mut Json,
    section: i32,
    start: f64,
    end: f64,
    out: *mut V,
) {
    section_outline(
        p,
        get(p, c"walls".as_ptr().cast_mut()),
        w,
        section,
        start,
        end,
        out,
    );
}

#[no_mangle]
pub unsafe extern "C" fn section_outline(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    start: f64,
    end: f64,
    out: *mut V,
) {
    let band: Range1 = wall_band(p, w, section);
    let u: V = unit(vec(w));
    let n: V = perp(u);
    let full: f64 = length(vec(w));
    if start < 1e-05f64 || end >= full - 1e-05f64 {
        joined_outline(p, walls, w, section, out);
    }
    if start >= 1e-05f64 {
        let a: V = along(w, start);
        (*out.offset(0isize)) = add(a, mul(n, band.hi));
        (*out.offset(3isize)) = add(a, mul(n, band.lo));
    }
    if end < full - 1e-05f64 {
        let b: V = along(w, end);
        (*out.offset(1isize)) = add(b, mul(n, band.hi));
        (*out.offset(2isize)) = add(b, mul(n, band.lo));
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Line {
    pub a: V,
    pub b: V,
    pub u: V,
    pub len: f64,
    pub w: *mut Json,
    pub n: i32,
    pub cap: i32,
    pub cuts: *mut f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Vertex {
    pub p: V,
    pub first: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Half {
    pub start: i32,
    pub end: i32,
    pub sibling: i32,
    pub next: i32,
    pub seen: bool,
    pub dir: V,
    pub half: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct FaceTee {
    pub stem: *mut Json,
    pub end: i32,
    pub side: i32,
    pub s: f64,
    pub lo: f64,
    pub hi: f64,
}
#[no_mangle]
pub unsafe extern "C" fn carries_region(w: *mut Json) -> bool {
    return !w.is_null()
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        )
        && length(vec(w)) > 0.01f64;
}

unsafe extern "C" fn tee_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut FaceTee = x as *mut FaceTee;
    let b: *mut FaceTee = y as *mut FaceTee;
    return (if (*a).lo < (*b).lo {
        (-1i32)
    } else {
        (((*a).lo > (*b).lo) as i32)
    });
}

unsafe fn find_tees(walls: *mut Json, w: *mut Json, count0: *mut i32, all: bool) -> *mut FaceTee {
    let mut list: *mut FaceTee = null_mut::<FaceTee>();
    let mut n: i32 = 0;
    let mut cap: i32 = 0;
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let len: f64 = length(vec(w));
    let half: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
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
                    || (!all && !carries_region(other))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            let q: V = pt(
                                other,
                                if end != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let arm: V = unit(sub(
                                pt(
                                    other,
                                    if end != 0 {
                                        c"a".as_ptr().cast_mut()
                                    } else {
                                        c"b".as_ptr().cast_mut()
                                    },
                                ),
                                q,
                            ));
                            let rel: V = sub(q, origin);
                            let s: f64 = dot(rel, u);
                            let off: f64 = dot(rel, normal);
                            let mut det: f64 = dot(arm, normal);
                            if s <= 0.01f64
                                || s >= len - 0.01f64
                                || fabs(off) > 0.5f64
                                || fabs(det) < 1e-06f64
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let side: i32 = if det > 0.0f64 { 1 } else { (-1i32) };
                            if ((all as i32) != 0 && fabs(det) < 0.1f64) {
                                det = (side as f64) * 0.1f64;
                            }
                            let mid: f64 = s + (dot(arm, u) * ((side as f64) * half - off)) / det;
                            let reach: f64 =
                                fabs((num(other, c"thickness".as_ptr().cast_mut()) * 0.5f64) / det);
                            if n == cap {
                                cap = if cap != 0 { (cap * 2) } else { 8 };
                                list = (resize(
                                    list as *mut c_void,
                                    ((cap as usize) * size_of::<FaceTee>()),
                                ) as *mut FaceTee);
                            }
                            (*list.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = FaceTee {
                                stem: other,
                                end: end,
                                side: side,
                                s: s,
                                lo: mid - reach,
                                hi: mid + reach,
                            };
                            break 'cycle2;
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if n > 1 {
        qsort(
            list as *mut c_void,
            n as usize,
            size_of::<FaceTee>(),
            tee_order as *mut c_void,
        );
    }
    (*count0) = n;
    return list;
}

unsafe fn wall_tees(p: *mut Json, w: *mut Json, n: *mut i32) -> *mut FaceTee {
    return find_tees(get(p, c"walls".as_ptr().cast_mut()), w, n, false);
}

/* The finish plane starts at the miter, not at the centerline junction.
T branches hide only the face they approach, including oblique joints. */

#[no_mangle]
pub unsafe extern "C" fn wall_face_spans(
    walls: *mut Json,
    wall: *mut Json,
    faces: *mut Faces,
    out: *mut *mut WallFinishSpan,
) -> i32 {
    (*out) = null_mut::<WallFinishSpan>();
    let mut first: i32 = -1i32;
    let mut last: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*faces).edges {
            {
                if (*(*faces).edge.offset(i as isize)).wall == wall {
                    if first < 0 {
                        first = i;
                    }
                    last = i;
                } else if first >= 0 {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let origin: V = pt(wall, c"a".as_ptr().cast_mut());
    let dir: V = unit(vec(wall));
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    outline(walls, wall, &raw mut q as *mut V);
    let mut count0: i32 = 0;
    let mut n: i32 = 0;
    let mut cap: i32 = 0;
    let tees: *mut FaceTee = find_tees(walls, wall, &raw mut count0, true);
    {
        let mut side: i32 = 0;
        while side < 2 {
            {
                let a: f64 = dot(
                    sub(
                        *(&raw mut q as *mut V).offset((if side != 0 { 3 } else { 0 }) as isize),
                        origin,
                    ),
                    dir,
                );
                let b: f64 = dot(
                    sub(
                        *(&raw mut q as *mut V).offset((if side != 0 { 2 } else { 1 }) as isize),
                        origin,
                    ),
                    dir,
                );
                let mut from: f64 = fmin(a, b);
                let end: f64 = fmax(a, b);
                let sign: i32 = if side != 0 { (-1i32) } else { 1 };
                {
                    let mut i: i32 = first;
                    while i <= last {
                        {
                            let e: Stretch = (if i < 0 {
                                Stretch {
                                    a: origin,
                                    b: pt(wall, c"b".as_ptr().cast_mut()),
                                    wall: wall,
                                    left: -1i32,
                                    right: -1i32,
                                }
                            } else {
                                (*(*faces).edge.offset(i as isize))
                            });
                            let start: f64 = fmax(0.0f64, dot(sub(e.a, origin), dir));
                            let stop: f64 = dot(sub(e.b, origin), dir);
                            let mut to: f64 = if i == last { end } else { stop };
                            let mut next: f64 = to;
                            let mut joint: bool = false;
                            {
                                let mut k: i32 = 0;
                                'cycle4: while k < count0 && i != last {
                                    {
                                        let t: FaceTee = *tees.offset(k as isize);
                                        if t.side != sign || fabs(t.s - stop) >= 0.5f64 {
                                            {
                                                k += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        to = if (joint as i32) != 0 {
                                            fmin(to, t.lo)
                                        } else {
                                            t.lo
                                        };
                                        next = if (joint as i32) != 0 {
                                            fmax(next, t.hi)
                                        } else {
                                            t.hi
                                        };
                                        joint = true;
                                    }
                                    k += 1;
                                }
                            }
                            let mut x: f64 = from;
                            {
                                let mut k: i32 = 0;
                                'cycle5: while k <= count0 && to > x + 0.01f64 {
                                    {
                                        if (k < count0
                                            && ((*tees.offset(k as isize)).side != sign
                                                || (*tees.offset(k as isize)).hi <= x))
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        let y: f64 = (if k < count0 {
                                            fmin(to, (*tees.offset(k as isize)).lo)
                                        } else {
                                            to
                                        });
                                        if y > x + 0.01f64 {
                                            if n == cap {
                                                cap = if cap != 0 { (2 * cap) } else { 8 };
                                                (*out) = (resize(
                                                    *out as *mut c_void,
                                                    ((cap as usize) * size_of::<WallFinishSpan>()),
                                                )
                                                    as *mut WallFinishSpan);
                                            }
                                            (*(*out).offset({
                                                let place = &raw mut n;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = WallFinishSpan {
                                                from: x,
                                                to: y,
                                                start: start,
                                                stop: stop,
                                                edge: i,
                                                room: if side != 0 { e.right } else { e.left },
                                                left: side == 0,
                                            };
                                        }
                                        if k == count0 || y >= to {
                                            break 'cycle5;
                                        }
                                        x = fmax(x, (*tees.offset(k as isize)).hi);
                                    }
                                    k += 1;
                                }
                            }
                            from = next;
                        }
                        i += 1;
                    }
                }
            }
            side += 1;
        }
    }
    free(tees as *mut c_void);
    return n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct JointGap {
    pub position: f64,
    pub left: Range1,
    pub right: Range1,
}
unsafe extern "C" fn by_gap(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut JointGap)).position - (*(b as *mut JointGap)).position;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn add_cover(side: *mut Range1, cut: Range1) {
    if (*side).hi <= (*side).lo {
        (*side) = cut;
    } else {
        (*side) = Range1 {
            lo: fmin(cut.lo, (*side).lo),
            hi: fmax(cut.hi, (*side).hi),
        };
    }
}

/* Join edges run from each branch face to the centre of the tee.
A through junction instead connects opposing branch faces. */

unsafe fn layer_gaps(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    band: Range1,
    out: *mut i32,
) -> *mut JointGap {
    let mut n: i32 = 0;
    let tee: *mut FaceTee = find_tees(walls, w, &raw mut n, false);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut cap: i32 = n + 8;
    let mut gaps: *mut JointGap = (resize(
        null_mut::<c_void>(),
        ((cap as usize) * size_of::<JointGap>()),
    ) as *mut JointGap);
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let t: FaceTee = *tee.offset(i as isize);
                let a: V = pt(
                    t.stem,
                    if t.end != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                );
                let arm: V = mul(
                    unit(vec(t.stem)),
                    (if t.end != 0 { (-1i32) } else { 1 }) as f64,
                );
                let det: f64 = dot(arm, normal);
                let offset: f64 = dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), normal);
                let middle: f64 = t.s
                    + (dot(arm, u) * ((if t.side > 0 { band.hi } else { band.lo }) - offset)) / det;
                let side: Range1 = wall_band(p, t.stem, section);
                let x: f64 = middle - wall_distance(side, t.end != 0, 0) / det;
                let y: f64 = middle - wall_distance(side, t.end != 0, 1) / det;
                let cut: Range1 = Range1 {
                    lo: fmin(x, y),
                    hi: fmax(x, y),
                };
                let point0: Range1 = Range1 { lo: t.s, hi: t.s };
                (*gaps.offset(i as isize)) = JointGap {
                    position: t.s,
                    left: if t.side > 0 { cut } else { point0 },
                    right: if t.side < 0 { cut } else { point0 },
                };
            }
            i += 1;
        }
    }
    free(tee as *mut c_void);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w))
                    || (section == WALL_LOWER
                        && num(o, c"sill".as_ptr().cast_mut())
                            >= num(
                                get(w, c"pony".as_ptr().cast_mut()),
                                c"height".as_ptr().cast_mut(),
                            ))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let s: f64 = num(o, c"offset".as_ptr().cast_mut());
                let h: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                if h <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if n == cap {
                    cap *= 2;
                    gaps = (resize(
                        gaps as *mut c_void,
                        ((cap as usize) * size_of::<JointGap>()),
                    ) as *mut JointGap);
                }
                (*gaps.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = JointGap {
                    position: s,
                    left: Range1 {
                        lo: s - h,
                        hi: s + h,
                    },
                    right: Range1 {
                        lo: s - h,
                        hi: s + h,
                    },
                };
            }
            i += 1;
        }
    }
    if n > 1 {
        qsort(
            gaps as *mut c_void,
            n as usize,
            size_of::<JointGap>(),
            by_gap as *mut c_void,
        );
    }
    let mut j: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                if (j != 0
                    && fabs(
                        (*gaps.offset((j - 1) as isize)).position
                            - (*gaps.offset(i as isize)).position,
                    ) < 0.01f64)
                {
                    add_cover(
                        &raw mut (*gaps.offset((j - 1) as isize)).left,
                        (*gaps.offset(i as isize)).left,
                    );
                    add_cover(
                        &raw mut (*gaps.offset((j - 1) as isize)).right,
                        (*gaps.offset(i as isize)).right,
                    );
                } else {
                    (*gaps.offset({
                        let place = &raw mut j;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *gaps.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    (*out) = j;
    return gaps;
}

unsafe extern "C" fn range_start(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Range1 = x as *mut Range1;
    let b: *mut Range1 = y as *mut Range1;
    return ((((*a).lo > (*b).lo) as i32) - (((*a).lo < (*b).lo) as i32));
}

/* At a T only the face touching the branch is interrupted. A wall end
joined to another wall has no visible cap. */

#[no_mangle]
pub unsafe extern "C" fn framing_edges(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    corners: *mut V,
    emit: *mut c_void,
    context: *mut c_void,
) {
    if emit.is_null() || !framed_wall(p, w) {
        return;
    }
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let mut n: i32 = 0;
    let gaps: *mut JointGap = layer_gaps(
        p,
        walls,
        w,
        WALL_UPPER,
        wall_band(p, w, WALL_UPPER),
        &raw mut n,
    );
    let ranges: *mut Range1 = ((if n != 0 {
        resize(null_mut::<c_void>(), ((n as usize) * size_of::<Range1>()))
    } else {
        null_mut::<c_void>()
    }) as *mut Range1);
    {
        let mut side: i32 = 0;
        while side < 2 {
            {
                let start: V = add(
                    origin,
                    mul(
                        normal,
                        if side != 0 {
                            ((-width) * 0.5f64)
                        } else {
                            (width * 0.5f64)
                        },
                    ),
                );
                let mut a: f64 = dot(
                    sub(
                        *corners.offset((if side != 0 { 3 } else { 0 }) as isize),
                        origin,
                    ),
                    u,
                );
                let b: f64 = dot(
                    sub(
                        *corners.offset((if side != 0 { 2 } else { 1 }) as isize),
                        origin,
                    ),
                    u,
                );
                let mut used: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let span: Range1 = if side != 0 {
                                (*gaps.offset(i as isize)).right
                            } else {
                                (*gaps.offset(i as isize)).left
                            };
                            if span.hi > span.lo + 0.01f64 {
                                (*ranges.offset({
                                    let place = &raw mut used;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = span;
                            }
                        }
                        i += 1;
                    }
                }
                if used > 1 {
                    qsort(
                        ranges as *mut c_void,
                        used as usize,
                        size_of::<Range1>(),
                        range_start as *mut c_void,
                    );
                }
                {
                    let mut i: i32 = 0;
                    while i < used && a < b {
                        {
                            let span: Range1 = *ranges.offset(i as isize);
                            if span.lo > a + 0.01f64 {
                                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V, V)>(
                                    emit,
                                )(
                                    context,
                                    add(start, mul(u, a)),
                                    add(start, mul(u, fmin(span.lo, b))),
                                );
                            }
                            a = fmax(a, span.hi);
                        }
                        i += 1;
                    }
                }
                if a < b - 0.01f64 {
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V, V)>(emit)(
                        context,
                        add(start, mul(u, a)),
                        add(start, mul(u, b)),
                    );
                }
            }
            side += 1;
        }
    }
    free(ranges as *mut c_void);
    free(gaps as *mut c_void);
    {
        let mut end: i32 = 0;
        while end < 2 {
            {
                let q: V = pt(
                    w,
                    if end != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                );
                let mut joined: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < count(walls) {
                        {
                            let other: *mut Json = at(walls, i);
                            if other == w
                                || !is(
                                    other,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                                || !carries_region(other)
                            {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            if dist(
                                q,
                                closest(
                                    q,
                                    pt(other, c"a".as_ptr().cast_mut()),
                                    pt(other, c"b".as_ptr().cast_mut()),
                                ),
                            ) < 0.51f64
                            {
                                joined = true;
                                break 'cycle5;
                            }
                        }
                        i += 1;
                    }
                }
                if !joined {
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V, V)>(emit)(
                        context,
                        *corners.offset(end as isize),
                        *corners.offset((3 - end) as isize),
                    );
                }
            }
            end += 1;
        }
    }
    let openings: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(openings) {
            {
                let o: *mut Json = at(openings, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                {
                    let mut k: i32 = -1i32;
                    while k <= 1 {
                        {
                            let c: V = along(
                                w,
                                num(o, c"offset".as_ptr().cast_mut())
                                    + (k as f64) * num(o, c"width".as_ptr().cast_mut()) * 0.5f64,
                            );
                            let half: V = mul(normal, width * 0.5f64);
                            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V, V)>(emit)(
                                context,
                                sub(c, half),
                                add(c, half),
                            );
                        }
                        k += 2;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn across(g: JointGap, t: f64) -> Range1 {
    return Range1 {
        lo: g.left.lo + (g.right.lo - g.left.lo) * t,
        hi: g.left.hi + (g.right.hi - g.left.hi) * t,
    };
}

unsafe fn edge_at(corners: *mut V, origin: V, u: V, t: f64, end: i32) -> f64 {
    let a: V = *corners.offset(end as isize);
    return dot(
        sub(
            add(a, mul(sub(*corners.offset((3 - end) as isize), a), t)),
            origin,
        ),
        u,
    );
}

unsafe fn same_boundary(w: *mut Json, type_: *mut Json, off: f64) -> bool {
    let sign: f64 = (if (flag(w, c"reverseLayers".as_ptr().cast_mut()) as i32) != 0 {
        (-1i32)
    } else {
        1
    }) as f64;
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let mut cursor: f64 = width * 0.5f64;
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let total: f64 = type_width(type_);
    if fabs(cursor - sign * off) < 0.02f64 {
        return true;
    }
    if total > 0.0f64 {
        {
            let mut i: i32 = 0;
            while i < count(layers) {
                {
                    cursor -=
                        (width * num(at(layers, i), c"thickness".as_ptr().cast_mut())) / total;
                    if fabs(cursor - sign * off) < 0.02f64 {
                        return true;
                    }
                }
                i += 1;
            }
        }
    }
    return false;
}

// Give both faces of the main structural layer first choice when finishes
// are too close together to show at this zoom. Walk in exterior order on
// both sides of a reversed wall so flipping it mirrors the same lines.

unsafe fn layer_lines(type_: *mut Json, total: f64, width: f64, spacing: f64, show: *mut bool) {
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let main_layer: i32 = clamp(
        num(type_, c"main".as_ptr().cast_mut()),
        0.0f64,
        (count(layers) - 1) as f64,
    ) as i32;
    let mut priority: [f64; 2] = [-(1e+300f64 as f32) as f64, -(1e+300f64 as f32) as f64];
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut pos: f64 = 0.0f64;
                let mut last: f64 = 0.0f64;
                {
                    let mut k: i32 = 1;
                    'cycle2: while k < count(layers) {
                        {
                            pos += (width
                                * fmax(
                                    0.0f64,
                                    num(at(layers, k - 1), c"thickness".as_ptr().cast_mut()),
                                ))
                                / total;
                            let main_face: bool = k == main_layer || k == main_layer + 1;
                            if (main_face as i32) != ((pass == 0) as i32) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*show.offset(k as isize)) =
                                pos - last >= spacing && width - pos >= spacing;
                            if (!main_face
                                && (fabs(pos - (*(&raw mut priority as *mut f64).offset(0isize)))
                                    < spacing
                                    || fabs(
                                        pos - (*(&raw mut priority as *mut f64).offset(1isize)),
                                    ) < spacing))
                            {
                                (*show.offset(k as isize)) = false;
                            }
                            if *show.offset(k as isize) {
                                last = pos;
                                if main_face {
                                    (*(&raw mut priority as *mut f64)
                                        .offset((k - main_layer) as isize)) = pos;
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
            pass += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wall_strips(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    spacing: f64,
    visit: *mut c_void,
    ctx: *mut c_void,
) {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let top: *mut Json = find_id(types, text(w, c"typeId".as_ptr().cast_mut()));
    let lower: bool = section == WALL_LOWER;
    let type_: *mut Json = if (lower as i32) != 0 {
        find_id(
            types,
            text(
                get(w, c"pony".as_ptr().cast_mut()),
                c"lowerTypeId".as_ptr().cast_mut(),
            ),
        )
    } else {
        top
    };
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let band: Range1 = wall_band(p, w, section);
    let full: f64 = band.hi - band.lo;
    let total: f64 = type_width(type_);
    let len: f64 = length(vec(w));
    if visit.is_null() || total <= 0.0f64 || full <= 0.0f64 || len <= 0.0f64 || section == WALL_CAP
    {
        return;
    }
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    let normal: V = perp(u);
    section_outline(p, walls, w, section, 0.0f64, len, &raw mut q as *mut V);
    let mut n: i32 = 0;
    let gap: *mut JointGap = layer_gaps(p, walls, w, section, band, &raw mut n);
    let reverse: bool = flag(w, c"reverseLayers".as_ptr().cast_mut());
    let mut small: [bool; 32] = [false; 32];
    let show: *mut bool =
        ((if (!lower && count(layers) > ((size_of::<[bool; 32]>() / size_of::<bool>()) as i32)) {
            resize(
                null_mut::<c_void>(),
                ((count(layers) as usize) * size_of::<bool>()),
            )
        } else {
            ((&raw mut small as *mut bool) as *mut c_void)
        }) as *mut bool);
    if !lower {
        layer_lines(type_, total, full, spacing, show);
    }
    let mut t: f64 = 0.0f64;
    let mut last: f64 = f64::INFINITY;
    {
        let mut j: i32 = 0;
        while (j < count(layers) + (lower as i32)) {
            {
                let k: i32 = if (reverse as i32) != 0 {
                    (count(layers) - j - 1)
                } else {
                    j
                };
                let l: *mut Json = at(layers, k);
                let next: f64 = fmin(1.0f64, t + num(l, c"thickness".as_ptr().cast_mut()) / total);
                let ya: f64 = band.hi - full * t;
                let yb: f64 = band.hi - full * next;
                let line: bool = (if (lower as i32) != 0 {
                    ((fabs(last - ya) >= spacing && !same_boundary(w, top, ya)) as i32)
                } else {
                    ((j > 0
                        && (*show.offset(
                            (if (reverse as i32) != 0 {
                                (count(layers) - j)
                            } else {
                                j
                            }) as isize,
                        ) as i32)
                            != 0) as i32)
                }) != 0;
                if line {
                    last = ya;
                }
                if (!lower && next > t) || (line as i32) != 0 {
                    let mut a: f64 = edge_at(&raw mut q as *mut V, origin, u, t, 0);
                    let mut b: f64 = edge_at(&raw mut q as *mut V, origin, u, next, 0);
                    let stopa: f64 = edge_at(&raw mut q as *mut V, origin, u, t, 1);
                    let stopb: f64 = edge_at(&raw mut q as *mut V, origin, u, next, 1);
                    let head: V = add(origin, mul(normal, ya));
                    let tail: V = add(origin, mul(normal, yb));
                    {
                        let mut i: i32 = 0;
                        while i <= n {
                            {
                                let mut x: f64 = stopa;
                                let mut y: f64 = stopb;
                                let mut cut_a: Range1 = zeroed::<Range1>();
                                let mut cut_b: Range1 = zeroed::<Range1>();
                                if i < n {
                                    cut_a = across(*gap.offset(i as isize), t);
                                    cut_b = across(*gap.offset(i as isize), next);
                                    x = fmin(x, cut_a.lo);
                                    y = fmin(y, cut_b.lo);
                                }
                                if x > a + 0.001f64 || (!lower && y > b + 0.001f64) {
                                    let mut corners: [V; 4] = [
                                        add(head, mul(u, a)),
                                        add(head, mul(u, fmax(x, a))),
                                        add(tail, mul(u, fmax(y, b))),
                                        add(tail, mul(u, b)),
                                    ];
                                    transmute::<
                                        *mut c_void,
                                        unsafe extern "C" fn(*mut c_void, *mut V, *mut Json, bool),
                                    >(visit)(
                                        ctx,
                                        &raw mut corners as *mut V,
                                        (if (lower as i32) != 0 {
                                            null_mut::<Json>()
                                        } else {
                                            l
                                        }),
                                        (line as i32) != 0 && x > a + 0.001f64,
                                    );
                                }
                                if i < n {
                                    a = fmin(stopa, fmax(a, cut_a.hi));
                                    b = fmin(stopb, fmax(b, cut_b.hi));
                                }
                            }
                            i += 1;
                        }
                    }
                }
                t = next;
            }
            j += 1;
        }
    }
    if show != (&raw mut small as *mut bool) {
        free(show as *mut c_void);
    }
    free(gap as *mut c_void);
}

/* Area under a sloped wall top, clipped to a horizontal strip. The triangle
term handles a slope that crosses the split height or an opening head. */

unsafe fn above_height(a: f64, b: f64, h: f64) -> f64 {
    let lo: f64 = fmin(a, b) - h;
    let hi: f64 = fmax(a, b) - h;
    if hi <= 0.0f64 {
        return 0.0f64;
    }
    if lo >= 0.0f64 {
        return (lo + hi) * 0.5f64;
    }
    return (0.5f64 * hi * hi) / (hi - lo);
}

unsafe fn vertical_strip(w: *mut Json, x: f64, y: f64, bottom: f64, top: f64) -> f64 {
    if x >= y || bottom >= top {
        return 0.0f64;
    }
    let rise: f64 = (number(
        w,
        c"heightB".as_ptr().cast_mut(),
        num(w, c"height".as_ptr().cast_mut()),
    ) - num(w, c"height".as_ptr().cast_mut()))
        / fmax(0.001f64, length(vec(w)));
    let a: f64 = num(w, c"height".as_ptr().cast_mut()) + x * rise;
    let b: f64 = num(w, c"height".as_ptr().cast_mut()) + y * rise;
    return (above_height(a, b, bottom) - above_height(a, b, top)) * (y - x);
}

unsafe fn wall_voids(w: *mut Json, ops: *mut Json, x: f64, y: f64, low: f64, high: f64) -> f64 {
    let mut holes: f64 = 0.0f64;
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
                let s: f64 = num(o, c"offset".as_ptr().cast_mut());
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                let b: f64 = num(o, c"sill".as_ptr().cast_mut());
                holes += vertical_strip(
                    w,
                    fmax(x, s - r),
                    fmin(y, s + r),
                    fmax(low, b),
                    fmin(high, b + num(o, c"height".as_ptr().cast_mut())),
                );
            }
            i += 1;
        }
    }
    return holes;
}

#[no_mangle]
pub unsafe extern "C" fn wall_net_area(
    w: *mut Json,
    ops: *mut Json,
    x: f64,
    y: f64,
    low: f64,
    high: f64,
) -> f64 {
    return fmax(
        0.0f64,
        vertical_strip(w, x, y, low, high) - wall_voids(w, ops, x, y, low, high),
    ) / 144.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn measure_wall_layers(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    visit: *mut c_void,
    context: *mut c_void,
) {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let upper: *mut Json = find_id(types, text(w, c"typeId".as_ptr().cast_mut()));
    let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
    let lower: *mut Json = find_id(types, text(pony, c"lowerTypeId".as_ptr().cast_mut()));
    let len: f64 = length(vec(w));
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if visit.is_null() || upper.is_null() || len < 0.001f64 || width < 0.001f64 {
        return;
    }
    let split: f64 = if !lower.is_null() {
        num(pony, c"height".as_ptr().cast_mut())
    } else {
        0.0f64
    };
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    let u: V = unit(vec(w));
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    outline(walls, w, &raw mut q as *mut V);
    let mut n: i32 = 0;
    let tees: *mut FaceTee = find_tees(walls, w, &raw mut n, true);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut pass: i32 = if !lower.is_null() { 0 } else { 1 };
        'cycle1: while pass < 2 {
            {
                let bottom: f64 = if pass != 0 { split } else { 0.0f64 };
                let top: f64 = if pass != 0 { f64::INFINITY } else { split };
                let type_: *mut Json = if pass != 0 { upper } else { lower };
                let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
                let holes: f64 = wall_voids(w, ops, 0.0f64, len, bottom, top);
                let mut covered: [f64; 2] = [0.0; 2];
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let t: FaceTee = *tees.offset(k as isize);
                            let mid: f64 = t.s;
                            let half: f64 = fmin(
                                (t.hi - t.lo) * 0.5f64,
                                5.0f64 * num(t.stem, c"thickness".as_ptr().cast_mut()),
                            );
                            (*(&raw mut covered as *mut f64)
                                .offset(((t.side < 0) as i32) as isize)) +=
                                vertical_strip(w, mid - half, mid + half, bottom, top);
                        }
                        k += 1;
                    }
                }
                let band: Range1 = wall_band(p, w, if pass != 0 { WALL_UPPER } else { WALL_LOWER });
                let reverse: bool = flag(w, c"reverseLayers".as_ptr().cast_mut());
                let mut cursor: f64 = if (reverse as i32) != 0 {
                    band.lo
                } else {
                    band.hi
                };
                let full: f64 = type_width(type_);
                if full <= 0.0f64 {
                    {
                        pass += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < count(layers) {
                        {
                            let delta: f64 =
                                ((num(at(layers, i), c"thickness".as_ptr().cast_mut())
                                    * (band.hi - band.lo))
                                    / full)
                                    * ((if (reverse as i32) != 0 { 1 } else { (-1i32) }) as f64);
                            let t: f64 =
                                clamp(0.5f64 - (cursor + delta * 0.5f64) / width, -0.5f64, 1.5f64);
                            let a: f64 = edge_at(&raw mut q as *mut V, origin, u, t, 0);
                            let b: f64 = edge_at(&raw mut q as *mut V, origin, u, t, 1);
                            let loss: f64 = fmax(
                                0.0f64,
                                (*(&raw mut covered as *mut f64).offset(0isize))
                                    + t * ((*(&raw mut covered as *mut f64).offset(1isize))
                                        - (*(&raw mut covered as *mut f64).offset(0isize))),
                            );
                            let area: f64 =
                                fmax(0.0f64, vertical_strip(w, a, b, bottom, top) - holes - loss);
                            transmute::<
                                *mut c_void,
                                unsafe extern "C" fn(*mut c_void, *mut Json, i32, f64),
                            >(visit)(context, type_, i, area / 144.0f64);
                            cursor += delta;
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    free(tees as *mut c_void);
}

unsafe fn set_stop(r: *mut Json, key: *mut i8, t: *mut FaceTee) {
    let stop: *mut Json = put(r, key, node(OBJECT));
    if t.is_null() {
        return;
    }
    setstr(stop, c"stem".as_ptr().cast_mut(), id((*t).stem));
    setstr(
        stop,
        c"end".as_ptr().cast_mut(),
        if (*t).end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
}

unsafe fn round_stop(s: f64) -> f64 {
    return round(s * 1000.0f64) / 1000.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn full_region(p: *mut Json, w: *mut Json, r: *mut Json, x: f64) {
    let mut n: i32 = 0;
    let side: i32 =
        if (is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        };
    let tees: *mut FaceTee = wall_tees(p, w, &raw mut n);
    let mut a: *mut FaceTee = null_mut::<FaceTee>();
    let mut b: *mut FaceTee = null_mut::<FaceTee>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let t: *mut FaceTee = tees.offset(i as isize);
                if (*t).side != side {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*t).s <= x && (a.is_null() || (*a).s < (*t).s) {
                    a = t;
                }
                if (*t).s > x && (b.is_null() || (*t).s < (*b).s) {
                    b = t;
                }
            }
            i += 1;
        }
    }
    setnum(
        r,
        c"s0".as_ptr().cast_mut(),
        if !a.is_null() {
            round_stop((*a).s)
        } else {
            0.0f64
        },
    );
    setnum(
        r,
        c"s1".as_ptr().cast_mut(),
        round_stop(if !b.is_null() { (*b).s } else { length(vec(w)) }),
    );
    if !a.is_null() {
        set_stop(r, c"from".as_ptr().cast_mut(), a);
    } else {
        unset(r, c"from".as_ptr().cast_mut());
    }
    if !b.is_null() {
        set_stop(r, c"to".as_ptr().cast_mut(), b);
    } else {
        unset(r, c"to".as_ptr().cast_mut());
    }
    free(tees as *mut c_void);
}

unsafe fn find_stop(
    list: *mut FaceTee,
    n: i32,
    stop: *mut Json,
    x: f64,
    side: i32,
) -> *mut FaceTee {
    let mut fallback: *mut FaceTee = null_mut::<FaceTee>();
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let t: *mut FaceTee = list.offset(i as isize);
                if (is(stop, c"stem".as_ptr().cast_mut(), id((*t).stem)) as i32) != 0
                    && (*t).end
                        == (is(stop, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut()) as i32)
                {
                    return t;
                }
                if fabs((*t).s - x) < 0.01f64 && (fallback.is_null() || (*t).side == side) {
                    fallback = t;
                }
            }
            i += 1;
        }
    }
    return fallback;
}

unsafe fn settle_region(p: *mut Json, w: *mut Json, r: *mut Json) -> bool {
    if !carries_region(w) || (*id(r)) == 0 {
        return false;
    }
    let len: f64 = length(vec(w));
    let h: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if !flag(r, c"full".as_ptr().cast_mut()) {
        let a: f64 = fmax(
            -h,
            fmin(
                num(r, c"s0".as_ptr().cast_mut()),
                num(r, c"s1".as_ptr().cast_mut()),
            ),
        );
        let b: f64 = fmin(
            len + h,
            fmax(
                num(r, c"s0".as_ptr().cast_mut()),
                num(r, c"s1".as_ptr().cast_mut()),
            ),
        );
        if b - a < 0.5f64
            || fabs(num(r, c"y0".as_ptr().cast_mut()) - num(r, c"y1".as_ptr().cast_mut())) < 0.5f64
        {
            return false;
        }
        if a != num(r, c"s0".as_ptr().cast_mut()) {
            setnum(r, c"s0".as_ptr().cast_mut(), a);
        }
        if b != num(r, c"s1".as_ptr().cast_mut()) {
            setnum(r, c"s1".as_ptr().cast_mut(), b);
        }
        return true;
    }
    let mut n: i32 = 0;
    let side: i32 =
        if (is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        };
    let tees: *mut FaceTee = if !get(r, c"from".as_ptr().cast_mut()).is_null()
        || !get(r, c"to".as_ptr().cast_mut()).is_null()
    {
        wall_tees(p, w, &raw mut n)
    } else {
        null_mut::<FaceTee>()
    };
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let key: *mut i8 = if k != 0 {
                    c"to".as_ptr().cast_mut()
                } else {
                    c"from".as_ptr().cast_mut()
                };
                let offset: *mut i8 = if k != 0 {
                    c"s1".as_ptr().cast_mut()
                } else {
                    c"s0".as_ptr().cast_mut()
                };
                let stop: *mut Json = get(r, key);
                let mut x: f64 = num(r, offset);
                if !stop.is_null() {
                    let stem: *mut Json = find_id(
                        get(p, c"walls".as_ptr().cast_mut()),
                        text(stop, c"stem".as_ptr().cast_mut()),
                    );
                    let t: *mut FaceTee = find_stop(tees, n, stop, x, side);
                    if (!stem.is_null()
                        && dist(
                            pt(
                                stem,
                                if (is(stop, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                                {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            ),
                            pt(
                                w,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            ),
                        ) < 0.01f64)
                    {
                        unset(r, key);
                    } else if !t.is_null() {
                        x = (*t).s;
                        if !is(stop, c"stem".as_ptr().cast_mut(), id((*t).stem))
                            || !is(
                                stop,
                                c"end".as_ptr().cast_mut(),
                                if (*t).end != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            )
                        {
                            set_stop(r, key, t);
                        }
                    } else if (*text(stop, c"stem".as_ptr().cast_mut())) != 0 {
                        set_stop(r, key, null_mut::<FaceTee>());
                    }
                    if ((if k != 0 {
                        ((x >= len - 0.01f64) as i32)
                    } else {
                        ((x <= 0.01f64) as i32)
                    }) != 0)
                    {
                        unset(r, key);
                    }
                }
                if get(r, key).is_null() {
                    x = if k != 0 { len } else { 0.0f64 };
                }
                if round_stop(x) != num(r, offset) {
                    setnum(r, offset, round_stop(x));
                }
            }
            k += 1;
        }
    }
    free(tees as *mut c_void);
    return num(r, c"s1".as_ptr().cast_mut()) - num(r, c"s0".as_ptr().cast_mut()) >= 0.5f64;
}

#[no_mangle]
pub unsafe extern "C" fn normalize_regions(p: *mut Json) {
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = count(regions) - 1;
        while i >= 0 {
            {
                let r: *mut Json = at(regions, i);
                if !settle_region(p, host(p, r), r) {
                    erase(p, r);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn region_spans(
    p: *mut Json,
    w: *mut Json,
    r: *mut Json,
    q: *mut V,
    out: *mut *mut Range1,
) -> i32 {
    (*out) = null_mut::<Range1>();
    if !carries_region(w) {
        return 0;
    }
    let mut n: i32 = 0;
    let side: i32 =
        if (is(r, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        };
    let tees: *mut FaceTee = wall_tees(p, w, &raw mut n);
    let mut a: f64 = num(r, c"s0".as_ptr().cast_mut());
    let mut b: f64 = num(r, c"s1".as_ptr().cast_mut());
    let mut lo: f64 = fmin(a, b);
    let mut hi: f64 = fmax(a, b);
    if flag(r, c"full".as_ptr().cast_mut()) {
        let start: *mut Json = get(r, c"from".as_ptr().cast_mut());
        let end: *mut Json = get(r, c"to".as_ptr().cast_mut());
        let first: *mut FaceTee = if !start.is_null() {
            find_stop(tees, n, start, a, side)
        } else {
            null_mut::<FaceTee>()
        };
        let last: *mut FaceTee = if !end.is_null() {
            find_stop(tees, n, end, b, side)
        } else {
            null_mut::<FaceTee>()
        };
        lo = if start.is_null() {
            (-(1e+300f64 as f32) as f64)
        } else {
            (if first.is_null() {
                a
            } else {
                (if (*first).side == side {
                    (*first).lo
                } else {
                    (*first).s
                })
            })
        };
        hi = if end.is_null() {
            f64::INFINITY
        } else {
            (if last.is_null() {
                b
            } else {
                (if (*last).side == side {
                    (*last).hi
                } else {
                    (*last).s
                })
            })
        };
    }
    let u: V = unit(vec(w));
    let o: V = pt(w, c"a".as_ptr().cast_mut());
    a = dot(
        sub(*q.offset((if side == 1 { 0 } else { 3 }) as isize), o),
        u,
    );
    b = dot(
        sub(*q.offset((if side == 1 { 1 } else { 2 }) as isize), o),
        u,
    );
    lo = fmax(lo, fmin(a, b));
    hi = fmin(hi, fmax(a, b));
    let spans: *mut Range1 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 1usize) * size_of::<Range1>()),
    ) as *mut Range1);
    let mut count0: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n && hi - lo >= 0.01f64 {
            {
                let t: FaceTee = *tees.offset(i as isize);
                if t.side != side || t.hi <= lo || t.lo >= hi {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if t.lo - lo >= 0.01f64 {
                    (*spans.offset({
                        let place = &raw mut count0;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Range1 { lo: lo, hi: t.lo };
                }
                lo = fmax(lo, t.hi);
            }
            i += 1;
        }
    }
    if hi - lo >= 0.01f64 {
        (*spans.offset({
            let place = &raw mut count0;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Range1 { lo: lo, hi: hi };
    }
    free(tees as *mut c_void);
    (*out) = spans;
    return count0;
}

unsafe extern "C" fn cmp_double(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn cut(l: *mut Line, x: f64) {
    if (*l).n == (*l).cap {
        (*l).cap = if (*l).cap != 0 { (2 * (*l).cap) } else { 4 };
        (*l).cuts = (resize(
            (*l).cuts as *mut c_void,
            (((*l).cap as usize) * size_of::<f64>()),
        ) as *mut f64);
    }
    (*(*l).cuts.offset({
        let place = &raw mut (*l).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = x;
}

unsafe fn vertex(nodes: *mut Vertex, n: *mut i32, p: V) -> i32 {
    {
        let mut i: i32 = (*n) - 1;
        while i >= 0 {
            {
                let d: V = sub((*nodes.offset(i as isize)).p, p);
                if dot(d, d) <= 0.25f64 {
                    return i;
                }
            }
            i -= 1;
        }
    }
    (*nodes.offset(*n as isize)).p = p;
    (*nodes.offset(*n as isize)).first = -1i32;
    return {
        let place = n;
        let old = *place;
        *place += 1;
        old
    };
}

#[no_mangle]
pub unsafe extern "C" fn polygon_label(p: *mut V, n: i32, area: f64) -> V {
    if n <= 0 || fabs(area) < 1e-09f64 {
        return if n > 0 {
            (*p.offset(0isize))
        } else {
            v(0.0f64, 0.0f64)
        };
    }
    let mut c: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = *p.offset(i as isize);
                let b: V = *p.offset(((i + 1) % n) as isize);
                c = add(c, mul(add(a, b), cross(a, b)));
            }
            i += 1;
        }
    }
    c = mul(c, 1.0f64 / (6.0f64 * area));
    if inside(c, p, n) {
        return c;
    }
    let xs: *mut f64 =
        (resize(null_mut::<c_void>(), (size_of::<f64>() * (n as usize))) as *mut f64);
    let mut best: f64 = 0.0f64;
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < n {
            include(&raw mut b, *p.offset(i as isize));
            i += 1;
        }
    }
    {
        let mut row: i32 = 1;
        while row < 12 {
            {
                let y: f64 = b.lo.y + ((b.hi.y - b.lo.y) * (row as f64)) / 12.0f64;
                let mut m: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let a: V = *p.offset(i as isize);
                            let z: V = *p.offset(((i + 1) % n) as isize);
                            if ((a.y > y) as i32) != ((z.y > y) as i32) {
                                (*xs.offset({
                                    let place = &raw mut m;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = a.x + ((z.x - a.x) * (y - a.y)) / (z.y - a.y);
                            }
                        }
                        i += 1;
                    }
                }
                qsort(
                    xs as *mut c_void,
                    m as usize,
                    size_of::<f64>(),
                    cmp_double as *mut c_void,
                );
                {
                    let mut j: i32 = 1;
                    while j < m {
                        if (*xs.offset(j as isize)) - (*xs.offset((j - 1) as isize)) > best {
                            best = (*xs.offset(j as isize)) - (*xs.offset((j - 1) as isize));
                            c = v(
                                ((*xs.offset(j as isize)) + (*xs.offset((j - 1) as isize)))
                                    * 0.5f64,
                                y,
                            );
                        }
                        j += 2;
                    }
                }
            }
            row += 1;
        }
    }
    free(xs as *mut c_void);
    return c;
}

#[no_mangle]
pub unsafe extern "C" fn room_at(f: *mut Faces, p: V) -> i32 {
    let mut best: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).n {
            {
                let r: *mut Room = (*f).room.offset(i as isize);
                if (((*r).bounds.valid as i32) != 0
                    && (p.x < (*r).bounds.lo.x
                        || p.x > (*r).bounds.hi.x
                        || p.y < (*r).bounds.lo.y
                        || p.y > (*r).bounds.hi.y))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((best < 0 || (*r).area < (*(*f).room.offset(best as isize)).area)
                    && (inside(p, (*r).p, (*r).n) as i32) != 0)
                {
                    best = i;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn free_faces(f: *mut Faces) {
    {
        let mut i: i32 = 0;
        while i < (*f).n {
            {
                free((*(*f).room.offset(i as isize)).p as *mut c_void);
                free((*(*f).room.offset(i as isize)).edges as *mut c_void);
            }
            i += 1;
        }
    }
    free((*f).room as *mut c_void);
    free((*f).edge as *mut c_void);
    memset(f as *mut c_void, 0, size_of::<Faces>());
}

unsafe extern "C" fn smaller_room(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Room = *(a as *mut *mut Room);
    let y: *mut Room = *(b as *mut *mut Room);
    return (if (*x).area != (*y).area {
        (if (*x).area > (*y).area { 1 } else { (-1i32) })
    } else {
        (((x > y) as i32) - ((x < y) as i32))
    });
}

// Use wall centerlines so a tag still belongs to its room when a new
// finish covers the anchor. An enclosed room gets first choice of tags.

unsafe fn match_rooms(f: *mut Faces, tags: *mut Json, level: *mut i8) {
    if count(tags) == 0 || (*f).n == 0 {
        return;
    }
    let left: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (size_of::<*mut Json>() * (count(tags) as usize)),
    ) as *mut *mut Json);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            if is(at(tags, i), c"levelId".as_ptr().cast_mut(), level) {
                (*left.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = at(tags, i);
            }
            i += 1;
        }
    }
    if n != 0 {
        let order: *mut *mut Room = (resize(
            null_mut::<c_void>(),
            (size_of::<*mut Room>() * ((*f).n as usize)),
        ) as *mut *mut Room);
        let mut max_edges: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < (*f).n {
                {
                    (*order.offset(i as isize)) = (*f).room.offset(i as isize);
                    if (*(*order.offset(i as isize))).n > max_edges {
                        max_edges = (*(*order.offset(i as isize))).n;
                    }
                }
                i += 1;
            }
        }
        qsort(
            order as *mut c_void,
            (*f).n as usize,
            size_of::<*mut Room>(),
            smaller_room as *mut c_void,
        );
        let center: *mut V = (resize(
            null_mut::<c_void>(),
            (size_of::<V>() * (max_edges as usize)),
        ) as *mut V);
        {
            let mut i: i32 = 0;
            while i < (*f).n {
                {
                    let r: *mut Room = *order.offset(i as isize);
                    {
                        let mut j: i32 = 0;
                        while j < (*r).n {
                            {
                                let k: i32 = *(*r).edges.offset(j as isize);
                                let e: Stretch = *(*f).edge.offset((k / 2) as isize);
                                (*center.offset(j as isize)) = if (k & 1) != 0 { e.b } else { e.a };
                            }
                            j += 1;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        'cycle5: while j < n {
                            if !(*left.offset(j as isize)).is_null()
                                && (inside(
                                    pt(*left.offset(j as isize), c"at".as_ptr().cast_mut()),
                                    center,
                                    (*r).n,
                                ) as i32)
                                    != 0
                            {
                                (*r).tag = *left.offset(j as isize);
                                (*left.offset(j as isize)) = null_mut::<Json>();
                                break 'cycle5;
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        free(center as *mut c_void);
        free(order as *mut c_void);
    }
    free(left as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Direction {
    pub angle: f64,
    pub half: i32,
}
unsafe extern "C" fn by_heading(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Direction = a as *mut Direction;
    let y: *mut Direction = b as *mut Direction;
    return if (*x).angle < (*y).angle {
        (-1i32)
    } else {
        (if (*x).angle > (*y).angle {
            1
        } else {
            ((*x).half - (*y).half)
        })
    };
}

/* A dead-end partition changes neither the outline nor the measured room.
Keep it as a stretch for picking, materials and temporary dimensions. */

unsafe fn order_faces(nodes: *mut Vertex, nn: i32, h: *mut Half, m: i32, order: *mut i32) -> i32 {
    let degree: *mut i32 =
        (resize(null_mut::<c_void>(), (size_of::<i32>() * (nn as usize))) as *mut i32);
    let queue: *mut i32 =
        (resize(null_mut::<c_void>(), (size_of::<i32>() * (nn as usize))) as *mut i32);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < nn {
            {
                (*degree.offset(i as isize)) = 0;
                {
                    let mut j: i32 = (*nodes.offset(i as isize)).first;
                    while j >= 0 {
                        *degree.offset(i as isize) += 1;
                        j = (*h.offset(j as isize)).sibling;
                    }
                }
                if (*degree.offset(i as isize)) == 1 {
                    (*queue.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = i;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < n {
            {
                let node_index: i32 = *queue.offset(i as isize);
                if (*degree.offset(node_index as isize)) != 1 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                {
                    let mut j: i32 = (*nodes.offset(node_index as isize)).first;
                    'cycle4: while j >= 0 {
                        {
                            if (*h.offset(j as isize)).seen {
                                {
                                    j = (*h.offset(j as isize)).sibling;
                                    continue 'cycle4;
                                }
                            }
                            (*h.offset(j as isize)).seen = {
                                let value = true;
                                (*h.offset((j ^ 1) as isize)).seen = value;
                                value
                            };
                            (*degree.offset(node_index as isize)) = 0;
                            if {
                                let place = degree.offset((*h.offset(j as isize)).end as isize);
                                *place -= 1;
                                *place
                            } == 1
                            {
                                (*queue.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = (*h.offset(j as isize)).end;
                            }
                            break 'cycle4;
                        }
                        j = (*h.offset(j as isize)).sibling;
                    }
                }
            }
            i += 1;
        }
    }
    free(queue as *mut c_void);
    let dirs: *mut Direction = (resize(
        null_mut::<c_void>(),
        (size_of::<Direction>() * (m as usize)),
    ) as *mut Direction);
    let mut out: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle5: while i < nn {
            {
                if ((*degree.offset(i as isize)) < 2) {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                n = 0;
                {
                    let mut j: i32 = (*nodes.offset(i as isize)).first;
                    while j >= 0 {
                        if !(*h.offset(j as isize)).seen {
                            (*dirs.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Direction {
                                angle: atan2(
                                    (*h.offset(j as isize)).dir.y,
                                    (*h.offset(j as isize)).dir.x,
                                ),
                                half: j,
                            };
                        }
                        j = (*h.offset(j as isize)).sibling;
                    }
                }
                qsort(
                    dirs as *mut c_void,
                    n as usize,
                    size_of::<Direction>(),
                    by_heading as *mut c_void,
                );
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let half: i32 = (*dirs.offset(k as isize)).half;
                            (*h.offset((half ^ 1) as isize)).next = (*dirs
                                .offset((if k != 0 { (k - 1) } else { (n - 1) }) as isize))
                            .half;
                            (*order.offset({
                                let place = &raw mut out;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = half;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(dirs as *mut c_void);
    free(degree as *mut c_void);
    return out;
}

unsafe fn room_corner(prev: V, p: V, a: Half, b: Half) -> V {
    let x: V = add(prev, mul(perp(a.dir), a.half));
    let y: V = add(p, mul(perp(b.dir), b.half));
    let det: f64 = cross(a.dir, b.dir);
    if fabs(det) < 1e-08f64 {
        return y;
    }
    let q: V = add(x, mul(a.dir, cross(sub(y, x), b.dir) / det));
    let miter: f64 = 6.0f64 * fmax(fabs(a.half), fabs(b.half));
    return if dist(q, p) <= miter { q } else { y };
}

#[no_mangle]
pub unsafe extern "C" fn detect(plan: *mut Json, level: *mut i8) -> Faces {
    return detect_boundaries(plan, level, null_mut::<Json>());
}

#[no_mangle]
pub unsafe extern "C" fn detect_boundaries(
    plan: *mut Json,
    level: *mut i8,
    outer: *mut Json,
) -> Faces {
    let mut f: Faces = zeroed::<Faces>();
    let walls: *mut Json = get(plan, c"walls".as_ptr().cast_mut());
    let mut n: i32 = 0;
    let lines: *mut Line = (resize(
        null_mut::<c_void>(),
        ((count(walls) as usize) * size_of::<Line>()),
    ) as *mut Line);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (!is(w, c"levelId".as_ptr().cast_mut(), level)
                    || (flag(w, c"noRoomDef".as_ptr().cast_mut()) as i32) != 0
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"slab-footing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || length(vec(w)) < 0.51f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if n == 8192 {
                    f.limited = true;
                    break 'cycle1;
                }
                let mut l: Line = Line {
                    a: pt(w, c"a".as_ptr().cast_mut()),
                    b: pt(w, c"b".as_ptr().cast_mut()),
                    u: unit(vec(w)),
                    len: length(vec(w)),
                    w: w,
                    n: 0,
                    cap: 0,
                    cuts: null_mut::<f64>(),
                };
                cut(&raw mut l, 0.0f64);
                cut(&raw mut l, l.len);
                (*lines.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = l;
            }
            i += 1;
        }
    }
    let mut cuts: i32 = 2 * n;
    {
        let mut i: i32 = 0;
        while i < n && !f.limited {
            {
                let mut j: i32 = i + 1;
                'cycle3: while j < n {
                    {
                        let a: *mut Line = lines.offset(i as isize);
                        let b: *mut Line = lines.offset(j as isize);
                        let det: f64 = cross((*a).u, (*b).u);
                        if fabs(det) < 1e-08f64 {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        let diff: V = sub((*b).a, (*a).a);
                        let s: f64 = cross(diff, (*b).u) / det;
                        let t: f64 = cross(diff, (*a).u) / det;
                        if s < (-0.5f64)
                            || s > (*a).len + 0.5f64
                            || t < (-0.5f64)
                            || t > (*b).len + 0.5f64
                        {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        if s > 0.5f64 && s < (*a).len - 0.5f64 {
                            cut(a, s);
                            cuts += 1;
                        }
                        if t > 0.5f64 && t < (*b).len - 0.5f64 {
                            cut(b, t);
                            cuts += 1;
                        }
                        if cuts > 32768 {
                            f.limited = true;
                            break 'cycle3;
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    let nodes: *mut Vertex = (resize(
        null_mut::<c_void>(),
        (size_of::<Vertex>() * (cuts as usize) * (2u64 as usize)),
    ) as *mut Vertex);
    let h: *mut Half = (resize(
        null_mut::<c_void>(),
        (size_of::<Half>() * (cuts as usize) * (2u64 as usize)),
    ) as *mut Half);
    f.edge = (resize(
        null_mut::<c_void>(),
        (size_of::<Stretch>() * (cuts as usize)),
    ) as *mut Stretch);
    let mut nn: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let l: Line = *lines.offset(i as isize);
                qsort(
                    l.cuts as *mut c_void,
                    l.n as usize,
                    size_of::<f64>(),
                    cmp_double as *mut c_void,
                );
                let mut ia: i32 = vertex(nodes, &raw mut nn, l.a);
                {
                    let mut j: i32 = 1;
                    'cycle5: while j < l.n && !f.limited {
                        {
                            let ib: i32 = vertex(
                                nodes,
                                &raw mut nn,
                                if j == l.n - 1 {
                                    l.b
                                } else {
                                    add(l.a, mul(l.u, *l.cuts.offset(j as isize)))
                                },
                            );
                            if ia == ib {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let e: i32 = {
                                let place = &raw mut f.edges;
                                let old = *place;
                                *place += 1;
                                old
                            };
                            let a: V = (*nodes.offset(ia as isize)).p;
                            let b: V = (*nodes.offset(ib as isize)).p;
                            (*f.edge.offset(e as isize)) = Stretch {
                                a: a,
                                b: b,
                                wall: l.w,
                                left: -1i32,
                                right: -1i32,
                            };
                            {
                                let mut k: i32 = 0;
                                while k < 2 {
                                    {
                                        let s: i32 = if k != 0 { ib } else { ia };
                                        (*h.offset((e * 2 + k) as isize)) = Half {
                                            start: s,
                                            end: if k != 0 { ia } else { ib },
                                            sibling: (*nodes.offset(s as isize)).first,
                                            next: -1i32,
                                            seen: false,
                                            dir: mul(
                                                unit(sub(b, a)),
                                                (if k != 0 { (-1i32) } else { 1 }) as f64,
                                            ),
                                            half: num(l.w, c"thickness".as_ptr().cast_mut())
                                                / 2.0f64,
                                        };
                                        (*nodes.offset(s as isize)).first = e * 2 + k;
                                    }
                                    k += 1;
                                }
                            }
                            ia = ib;
                        }
                        j += 1;
                    }
                }
                free(l.cuts as *mut c_void);
            }
            i += 1;
        }
    }
    free(lines as *mut c_void);
    let m: i32 = f.edges * 2;
    let order: *mut i32 =
        (resize(null_mut::<c_void>(), (size_of::<i32>() * (m as usize))) as *mut i32);
    let total: i32 = order_faces(nodes, nn, h, m, order);
    let loop_: *mut i32 =
        (resize(null_mut::<c_void>(), (size_of::<i32>() * (m as usize))) as *mut i32);
    {
        let mut step: i32 = 0;
        'cycle7: while step < total {
            {
                let i: i32 = *order.offset(step as isize);
                if (*h.offset(i as isize)).seen {
                    {
                        step += 1;
                        continue 'cycle7;
                    }
                }
                let mut j: i32 = i;
                let mut k: i32 = 0;
                let mut signed_area: f64 = 0.0f64;
                while !(*h.offset(j as isize)).seen {
                    (*h.offset(j as isize)).seen = true;
                    (*loop_.offset({
                        let place = &raw mut k;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = j;
                    signed_area += cross(
                        (*nodes.offset((*h.offset(j as isize)).start as isize)).p,
                        (*nodes.offset((*h.offset(j as isize)).end as isize)).p,
                    );
                    j = (*h.offset(j as isize)).next;
                }
                if j != i
                    || k < 3
                    || fabs(signed_area) <= 1.0f64
                    || (signed_area < 0.0f64 && outer.is_null())
                {
                    {
                        step += 1;
                        continue 'cycle7;
                    }
                }
                let poly: *mut V =
                    (resize(null_mut::<c_void>(), ((k as usize) * size_of::<V>())) as *mut V);
                let mut area: f64 = 0.0f64;
                {
                    let mut t: i32 = 0;
                    while t < k {
                        {
                            let a: Half =
                                *h.offset(*loop_.offset((((t + k) - 1) % k) as isize) as isize);
                            let b: Half = *h.offset(*loop_.offset(t as isize) as isize);
                            let p: V = (*nodes.offset(b.start as isize)).p;
                            (*poly.offset(t as isize)) =
                                room_corner((*nodes.offset(a.start as isize)).p, p, a, b);
                        }
                        t += 1;
                    }
                }
                {
                    let mut t: i32 = 0;
                    while t < k {
                        area += cross(
                            *poly.offset(t as isize),
                            *poly.offset(((t + 1) % k) as isize),
                        ) / 2.0f64;
                        t += 1;
                    }
                }
                if signed_area < 0.0f64 {
                    let ring: *mut Json = node(ARRAY);
                    {
                        let mut t: i32 = k - 1;
                        while t >= 0 {
                            push(ring, point(*poly.offset(t as isize)));
                            t -= 1;
                        }
                    }
                    push(outer, ring);
                    free(poly as *mut c_void);
                    {
                        step += 1;
                        continue 'cycle7;
                    }
                }
                if area <= 1.0f64 {
                    free(poly as *mut c_void);
                    {
                        step += 1;
                        continue 'cycle7;
                    }
                }
                {
                    let mut t: i32 = 0;
                    while t < k {
                        {
                            let s: *mut Stretch =
                                f.edge.offset(((*loop_.offset(t as isize)) / 2) as isize);
                            if ((*loop_.offset(t as isize)) & 1) != 0 {
                                (*s).right = f.n;
                            } else {
                                (*s).left = f.n;
                            }
                        }
                        t += 1;
                    }
                }
                f.room = (resize(
                    f.room as *mut c_void,
                    (size_of::<Room>() * ((f.n + 1) as usize)),
                ) as *mut Room);
                let edges: *mut i32 =
                    (resize(null_mut::<c_void>(), ((k as usize) * size_of::<i32>())) as *mut i32);
                memcpy(
                    edges as *mut c_void,
                    loop_ as *mut c_void,
                    ((k as usize) * size_of::<i32>()),
                );
                let room: *mut Room = f.room.offset({
                    let place = &raw mut f.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*room) = Room {
                    p: poly,
                    label: polygon_label(poly, k, area),
                    n: k,
                    area: area,
                    tag: null_mut::<Json>(),
                    edges: edges,
                    ..zeroed()
                };
                {
                    let mut t: i32 = 0;
                    while t < k {
                        include(&raw mut (*room).bounds, *poly.offset(t as isize));
                        t += 1;
                    }
                }
            }
            step += 1;
        }
    }
    free(order as *mut c_void);
    free(nodes as *mut c_void);
    free(loop_ as *mut c_void);
    free(h as *mut c_void);
    match_rooms(
        &raw mut f,
        get(plan, c"roomTags".as_ptr().cast_mut()),
        level,
    );
    {
        let mut i: i32 = 0;
        while i < f.edges {
            {
                let s: *mut Stretch = f.edge.offset(i as isize);
                let center: V = mul(add((*s).a, (*s).b), 0.5f64);
                let off: V = mul(
                    perp(unit(sub((*s).b, (*s).a))),
                    num((*s).wall, c"thickness".as_ptr().cast_mut()) / 2.0f64 + 1.0f64,
                );
                if (*s).left < 0 {
                    (*s).left = room_at(&raw mut f, add(center, off));
                }
                if (*s).right < 0 {
                    (*s).right = room_at(&raw mut f, sub(center, off));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let r: *mut Room = f.room.offset(i as isize);
                let mut first: V = zeroed::<V>();
                let mut prev: V = zeroed::<V>();
                let mut standard: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        {
                            let ia: i32 =
                                *(*r).edges.offset((((j + (*r).n) - 1) % (*r).n) as isize);
                            let ib: i32 = *(*r).edges.offset(j as isize);
                            let a: Stretch = *f.edge.offset((ia / 2) as isize);
                            let b: Stretch = *f.edge.offset((ib / 2) as isize);
                            let x: V = if (ia & 1) != 0 { a.b } else { a.a };
                            let y: V = if (ib & 1) != 0 { b.b } else { b.a };
                            let z: V = if (ib & 1) != 0 { b.a } else { b.b };
                            let ha: f64 = if a.left < 0 || a.right < 0 {
                                ((-num(a.wall, c"thickness".as_ptr().cast_mut())) * 0.5f64)
                            } else {
                                0.0f64
                            };
                            let hb: f64 = if b.left < 0 || b.right < 0 {
                                ((-num(b.wall, c"thickness".as_ptr().cast_mut())) * 0.5f64)
                            } else {
                                0.0f64
                            };
                            let q: V = join(y, unit(sub(y, x)), ha, y, unit(sub(z, y)), hb);
                            if j == 0 {
                                first = q;
                            } else {
                                standard += cross(prev, q);
                            }
                            prev = q;
                        }
                        j += 1;
                    }
                }
                (*r).standard_area = fabs(standard + cross(prev, first)) * 0.5f64;
            }
            i += 1;
        }
    }
    return f;
}

#[no_mangle]
pub unsafe extern "C" fn in_outline(ring: *mut Json, q: V) -> bool {
    if count(ring) < 3 || count(ring) > 8192 {
        return false;
    }
    let mut hit: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % count(ring)));
                if dist(q, closest(q, a, b)) < 0.01f64 {
                    return true;
                }
                if ((a.y > q.y) as i32) != ((b.y > q.y) as i32)
                    && a.x + ((q.y - a.y) * (b.x - a.x)) / (b.y - a.y) > q.x
                {
                    hit = !hit;
                }
            }
            i += 1;
        }
    }
    return hit;
}

unsafe extern "C" fn by_span_start(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = (*(a as *mut Range1)).lo;
    let y: f64 = (*(b as *mut Range1)).lo;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn by_cut(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

/* Intersection with an infinite line, including collinear boundary edges. */

#[no_mangle]
pub unsafe extern "C" fn ring_spans(
    ring: *mut Json,
    origin: V,
    dir: V,
    lo: f64,
    hi: f64,
    out: *mut Range1,
    cap: i32,
) -> i32 {
    let n: i32 = count(ring);
    if n < 3 || n > 8192 || hi <= lo || cap < 1 {
        return 0;
    }
    let mut local: [f64; 128] = [0.0; 128];
    let x: *mut f64 = ((if (n <= ((size_of::<[f64; 128]>() / size_of::<f64>()) as i32)) {
        ((&raw mut local as *mut f64) as *mut c_void)
    } else {
        resize(null_mut::<c_void>(), (size_of::<f64>() * (n as usize)))
    }) as *mut f64);
    let mut small: [Range1; 192] = [zeroed::<Range1>(); 192];
    let a: *mut Range1 = ((if n <= 128 {
        ((&raw mut small as *mut Range1) as *mut c_void)
    } else {
        resize(
            null_mut::<c_void>(),
            (size_of::<Range1>() * 2usize * (n as usize)),
        )
    }) as *mut Range1);
    let mut hits: i32 = 0;
    let mut m: i32 = 0;
    let mut k: i32 = 0;
    let u: V = unit(dir);
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let p: V = sub(xy(at(ring, i)), origin);
                let q: V = sub(xy(at(ring, (i + 1) % n)), origin);
                let x0: f64 = dot(p, u);
                let x1: f64 = dot(q, u);
                let mut y0: f64 = cross(u, p);
                let mut y1: f64 = cross(u, q);
                if fabs(y0) < 1e-07f64 {
                    y0 = 0.0f64;
                }
                if fabs(y1) < 1e-07f64 {
                    y1 = 0.0f64;
                }
                if ((y0 > 0.0f64) as i32) != ((y1 > 0.0f64) as i32) {
                    (*x.offset({
                        let place = &raw mut hits;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = x0 + ((x1 - x0) * y0) / (y0 - y1);
                } else if y0 == 0.0 && y1 == 0.0 {
                    (*a.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Range1 {
                        lo: fmin(x0, x1),
                        hi: fmax(x0, x1),
                    };
                }
            }
            i += 1;
        }
    }
    qsort(
        x as *mut c_void,
        hits as usize,
        size_of::<f64>(),
        by_cut as *mut c_void,
    );
    {
        let mut i: i32 = 1;
        while i < hits {
            (*a.offset({
                let place = &raw mut m;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Range1 {
                lo: *x.offset((i - 1) as isize),
                hi: *x.offset(i as isize),
            };
            i += 2;
        }
    }
    qsort(
        a as *mut c_void,
        m as usize,
        size_of::<Range1>(),
        by_span_start as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        'cycle3: while i < m {
            {
                let r: Range1 = Range1 {
                    lo: fmax(lo, (*a.offset(i as isize)).lo),
                    hi: fmin(hi, (*a.offset(i as isize)).hi),
                };
                if r.hi <= r.lo + 1e-06f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if (k != 0 && r.lo <= (*out.offset((k - 1) as isize)).hi + 1e-06f64) {
                    (*out.offset((k - 1) as isize)).hi =
                        fmax((*out.offset((k - 1) as isize)).hi, r.hi);
                } else if k < cap {
                    (*out.offset({
                        let place = &raw mut k;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = r;
                }
            }
            i += 1;
        }
    }
    if a != (&raw mut small as *mut Range1) {
        free(a as *mut c_void);
    }
    if x != (&raw mut local as *mut f64) {
        free(x as *mut c_void);
    }
    return k;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AreaRing {
    pub q: *mut V,
    pub n: i32,
    pub box_: Bounds,
    pub second: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Areas {
    pub rings: *mut AreaRing,
    pub n: i32,
    pub operation: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct OutlineEdge {
    pub a: V,
    pub b: V,
    pub used: bool,
}
unsafe fn area_test(set: *mut Areas, p: V) -> bool {
    let mut in_: [bool; 2] = [false; 2];
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*set).n {
            {
                let a: *mut AreaRing = (*set).rings.offset(i as isize);
                if ((*(&raw mut in_ as *mut bool).offset((*a).second as isize) as i32) != 0
                    || p.x < (*a).box_.lo.x
                    || p.y < (*a).box_.lo.y
                    || p.x > (*a).box_.hi.x
                    || p.y > (*a).box_.hi.y)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if inside(p, (*a).q, (*a).n) {
                    if (*set).operation == SHAPE_UNION {
                        return true;
                    }
                    if (*set).operation == SHAPE_DIFFERENCE && ((*a).second as i32) != 0 {
                        return false;
                    }
                    (*(&raw mut in_ as *mut bool).offset((*a).second as isize)) = true;
                }
            }
            i += 1;
        }
    }
    return (if (*set).operation == SHAPE_INTERSECTION {
        (((*(&raw mut in_ as *mut bool).offset(0isize) as i32) != 0
            && (*(&raw mut in_ as *mut bool).offset(1isize) as i32) != 0) as i32)
    } else {
        (*(&raw mut in_ as *mut bool).offset(0isize) as i32)
    }) != 0;
}

unsafe fn push_edge(edges: *mut OutlineEdge, n: *mut i32, a: V, b: V) -> bool {
    if dist(a, b) < 1e-06f64 {
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < (*n) {
            if (fabs((*edges.offset(i as isize)).a.x - a.x) < 1e-06f64
                && dist((*edges.offset(i as isize)).a, a) < 1e-06f64
                && dist((*edges.offset(i as isize)).b, b) < 1e-06f64)
            {
                return true;
            }
            i += 1;
        }
    }
    if (*n) >= 8192 {
        return false;
    }
    (*edges.offset({
        let place = n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = OutlineEdge {
        a: a,
        b: b,
        used: false,
    };
    return true;
}

unsafe fn trace_borders(e: *mut OutlineEdge, n: i32) -> *mut Json {
    let points: *mut V =
        (resize(null_mut::<c_void>(), (((n + 1) as usize) * size_of::<V>())) as *mut V);
    let out: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                if (*e.offset(i as isize)).used {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut m: i32 = 0;
                let mut k: i32 = i;
                'cycle2: loop {
                    if k < 0 || m >= n {
                        free(points as *mut c_void);
                        drop(out);
                        return null_mut::<Json>();
                    }
                    let a: V = (*e.offset(k as isize)).a;
                    let b: V = (*e.offset(k as isize)).b;
                    (*points.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                    (*e.offset(k as isize)).used = true;
                    if (dist(b, (*e.offset(i as isize)).a) < 1e-05f64) {
                        break 'cycle2;
                    }
                    let mut best: i32 = -1i32;
                    let mut angle: f64 = -10i32 as f64;
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            if (!(*e.offset(j as isize)).used
                                && fabs((*e.offset(j as isize)).a.x - b.x) < 1e-05f64
                                && dist((*e.offset(j as isize)).a, b) < 1e-05f64)
                            {
                                let x: V = sub(b, a);
                                let y: V = sub((*e.offset(j as isize)).b, b);
                                let turn: f64 = atan2(cross(x, y), dot(x, y));
                                if turn > angle {
                                    angle = turn;
                                    best = j;
                                }
                            }
                            j += 1;
                        }
                    }
                    k = best;
                }
                if m < 3 || fabs(ring_area(points, m)) < 1e-05f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = node(ARRAY);
                {
                    let mut j: i32 = 0;
                    while j < m {
                        {
                            let a: V = *points.offset((((j + m) - 1) % m) as isize);
                            let b: V = *points.offset(j as isize);
                            let c: V = *points.offset(((j + 1) % m) as isize);
                            if dist(b, closest(b, a, c)) > 1e-06f64 {
                                push(ring, point(b));
                            }
                        }
                        j += 1;
                    }
                }
                if count(ring) >= 3 {
                    push(out, ring);
                } else {
                    drop(ring);
                }
            }
            i += 1;
        }
    }
    free(points as *mut c_void);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn shape_boolean(
    left: *mut Json,
    right: *mut Json,
    operation: i32,
) -> *mut Json {
    let mut sets: [*mut Json; 2] = [left, right];
    let mut total: i32 = 0;
    let mut loops: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut i: i32 = 0;
                while (i < count(*(&raw mut sets as *mut *mut Json).offset(k as isize))) {
                    {
                        let n: i32 =
                            count(at(*(&raw mut sets as *mut *mut Json).offset(k as isize), i));
                        if n >= 3 {
                            if n > 4096 - total {
                                return null_mut::<Json>();
                            }
                            total += n;
                            loops += 1;
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    if total == 0 {
        return node(ARRAY);
    }
    let mut a: Areas = Areas {
        rings: (calloc(loops as usize, size_of::<AreaRing>()) as *mut AreaRing),
        n: 0,
        operation: operation,
    };
    if a.rings.is_null() {
        return null_mut::<Json>();
    }
    let q: *mut V = (resize(null_mut::<c_void>(), (size_of::<V>() * (total as usize))) as *mut V);
    let mut idx: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut i: i32 = 0;
                'cycle4: while (i < count(*(&raw mut sets as *mut *mut Json).offset(k as isize))) {
                    {
                        let ring: *mut Json =
                            at(*(&raw mut sets as *mut *mut Json).offset(k as isize), i);
                        let n: i32 = count(ring);
                        if n < 3 {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let r: *mut AreaRing = a.rings.offset({
                            let place = &raw mut a.n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize);
                        (*r).n = n;
                        (*r).q = q.offset(idx as isize);
                        (*r).second = k != 0;
                        {
                            let mut j: i32 = 0;
                            while j < count(ring) {
                                {
                                    (*q.offset(idx as isize)) = xy(at(ring, j));
                                    include(
                                        &raw mut (*r).box_,
                                        *q.offset({
                                            let place = &raw mut idx;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize),
                                    );
                                }
                                j += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    let mut count0: i32 = 0;
    let edges: *mut OutlineEdge =
        (resize(null_mut::<c_void>(), size_of::<OutlineEdge>() * 8192usize) as *mut OutlineEdge);
    let cuts: *mut f64 = (resize(
        null_mut::<c_void>(),
        (size_of::<f64>() * ((2 * total + 2) as usize)),
    ) as *mut f64);
    let mut result: *mut Json = null_mut::<Json>();
    let mut work: usize = 0usize;
    'to_done: {
        {
            let mut i: i32 = 0;
            while i < a.n {
                {
                    let r: AreaRing = *a.rings.offset(i as isize);
                    {
                        let mut j: i32 = 0;
                        'cycle7: while j < r.n {
                            {
                                let start: V = *r.q.offset(j as isize);
                                let end: V = *r.q.offset(((j + 1) % r.n) as isize);
                                let axis: V = unit(sub(end, start));
                                let length0: f64 = dist(start, end);
                                if length0 < 1e-06f64 {
                                    {
                                        j += 1;
                                        continue 'cycle7;
                                    }
                                }
                                (*cuts.offset(0isize)) = 0.0f64;
                                (*cuts.offset(1isize)) = length0;
                                let mut n: i32 = 2;
                                {
                                    let mut k: i32 = 0;
                                    'cycle8: while k < a.n {
                                        {
                                            let s: AreaRing = *a.rings.offset(k as isize);
                                            if k == i
                                                || s.box_.lo.x > fmax(start.x, end.x) + 1e-06f64
                                                || s.box_.hi.x < fmin(start.x, end.x) - 1e-06f64
                                                || s.box_.lo.y > fmax(start.y, end.y) + 1e-06f64
                                                || s.box_.hi.y < fmin(start.y, end.y) - 1e-06f64
                                            {
                                                {
                                                    k += 1;
                                                    continue 'cycle8;
                                                }
                                            }
                                            {
                                                let mut t: i32 = 0;
                                                'cycle9: while t < s.n {
                                                    {
                                                        let p: V =
                                                            sub(*s.q.offset(t as isize), start);
                                                        let d: V = sub(
                                                            *s.q.offset(((t + 1) % s.n) as isize),
                                                            *s.q.offset(t as isize),
                                                        );
                                                        let det: f64 = cross(axis, d);
                                                        if fabs(det) < 1e-09f64 {
                                                            if fabs(cross(axis, p)) > 1e-07f64 {
                                                                {
                                                                    t += 1;
                                                                    continue 'cycle9;
                                                                }
                                                            }
                                                            (*cuts.offset({
                                                                let place = &raw mut n;
                                                                let old = *place;
                                                                *place += 1;
                                                                old
                                                            }
                                                                as isize)) = clamp(
                                                                dot(p, axis),
                                                                0.0f64,
                                                                length0,
                                                            );
                                                            (*cuts.offset({
                                                                let place = &raw mut n;
                                                                let old = *place;
                                                                *place += 1;
                                                                old
                                                            }
                                                                as isize)) = clamp(
                                                                dot(add(p, d), axis),
                                                                0.0f64,
                                                                length0,
                                                            );
                                                        } else {
                                                            let x: f64 = cross(p, d) / det;
                                                            let y: f64 = cross(p, axis) / det;
                                                            if y >= (-1e-08f64)
                                                                && y <= 1.0f64 + 1e-08f64
                                                                && x > 0.0f64
                                                                && x < length0
                                                            {
                                                                (*cuts.offset({
                                                                    let place = &raw mut n;
                                                                    let old = *place;
                                                                    *place += 1;
                                                                    old
                                                                }
                                                                    as isize)) = x;
                                                            }
                                                        }
                                                    }
                                                    t += 1;
                                                }
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                                qsort(
                                    cuts as *mut c_void,
                                    n as usize,
                                    size_of::<f64>(),
                                    by_cut as *mut c_void,
                                );
                                {
                                    let mut k: i32 = 1;
                                    'cycle10: while k < n {
                                        {
                                            let x: f64 = *cuts.offset((k - 1) as isize);
                                            let y: f64 = *cuts.offset(k as isize);
                                            if y - x < 1e-06f64 {
                                                {
                                                    k += 1;
                                                    continue 'cycle10;
                                                }
                                            }
                                            work += total as usize;
                                            if work > (64000000u32 as usize) {
                                                break 'to_done;
                                            }
                                            let mid: V = add(start, mul(axis, (x + y) / 2.0f64));
                                            let offset: V =
                                                mul(perp(axis), fmin(0.0001f64, (y - x) * 0.01f64));
                                            let before: bool =
                                                area_test(&raw mut a, add(mid, offset));
                                            let after: bool =
                                                area_test(&raw mut a, sub(mid, offset));
                                            if (before as i32) == (after as i32) {
                                                {
                                                    k += 1;
                                                    continue 'cycle10;
                                                }
                                            }
                                            let from: V = add(start, mul(axis, x));
                                            let to: V = add(start, mul(axis, y));
                                            if !push_edge(
                                                edges,
                                                &raw mut count0,
                                                if (before as i32) != 0 { from } else { to },
                                                if (before as i32) != 0 { to } else { from },
                                            ) {
                                                break 'to_done;
                                            }
                                        }
                                        k += 1;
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
        result = trace_borders(edges, count0);
    }
    free(edges as *mut c_void);
    free(cuts as *mut c_void);
    free(q as *mut c_void);
    free(a.rings as *mut c_void);
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn polygon_signed_area(ring: *mut Json) -> f64 {
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            area += cross(xy(at(ring, i)), xy(at(ring, (i + 1) % count(ring))));
            i += 1;
        }
    }
    return area * 0.5f64;
}
