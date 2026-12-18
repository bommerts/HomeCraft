use crate::*;
unsafe fn vertical_cut(a: V, u: V) -> CutPlane {
    return CutPlane {
        n: V3 {
            x: u.x,
            y: 0.0f64,
            z: u.y,
        },
        k: -dot(a, u),
    };
}

#[no_mangle]
pub unsafe extern "C" fn section_planes(
    p: *mut Json,
    camera: *mut Json,
    planes: *mut CutPlane,
) -> i32 {
    let s: *mut Json = get(camera, c"section".as_ptr().cast_mut());
    let clip: *mut Json = get(camera, c"clip".as_ptr().cast_mut());
    let ys: *mut Json = get(s, c"clipY".as_ptr().cast_mut());
    let mut n: i32 = 0;
    if is(
        camera,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) {
        let level: *mut Json = find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(camera, c"levelId".as_ptr().cast_mut()),
        );
        if level.is_null() {
            return 0;
        }
        let y: f64 = num(level, c"elevation".as_ptr().cast_mut());
        (*planes.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = CutPlane {
            n: V3 {
                x: 0.0f64,
                y: -1i32 as f64,
                z: 0.0f64,
            },
            k: (y + num(level, c"height".as_ptr().cast_mut())) - 0.25f64,
        };
        if !option(camera, c"showLowerFloors".as_ptr().cast_mut(), true) {
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = CutPlane {
                n: V3 {
                    x: 0.0f64,
                    y: 1.0f64,
                    z: 0.0f64,
                },
                k: (-y) + num(level, c"floorThickness".as_ptr().cast_mut()) + 0.5f64,
            };
        }
    } else if !s.is_null() && length(vec(s)) > 1e-06f64 {
        let u: V = unit(vec(s));
        let d: V = mul(
            perp(u),
            (if num(s, c"look".as_ptr().cast_mut()) == (-1i32 as f64) {
                (-1i32)
            } else {
                1
            }) as f64,
        );
        let a: V = pt(s, c"a".as_ptr().cast_mut());
        (*planes.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = vertical_cut(a, d);
        if num(s, c"backClip".as_ptr().cast_mut()) > 0.0f64 {
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = vertical_cut(
                add(a, mul(d, num(s, c"backClip".as_ptr().cast_mut()))),
                mul(d, -1i32 as f64),
            );
        }
        if flag(s, c"clipSides".as_ptr().cast_mut()) {
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = vertical_cut(a, u);
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = vertical_cut(pt(s, c"b".as_ptr().cast_mut()), mul(u, -1i32 as f64));
        }
        if count(ys) == 2 {
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = CutPlane {
                n: V3 {
                    x: 0.0f64,
                    y: 1.0f64,
                    z: 0.0f64,
                },
                k: -(*at(ys, 0)).number,
            };
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = CutPlane {
                n: V3 {
                    x: 0.0f64,
                    y: -1i32 as f64,
                    z: 0.0f64,
                },
                k: (*at(ys, 1)).number,
            };
        }
    } else if !clip.is_null() {
        let normal: *mut Json = get(clip, c"normal".as_ptr().cast_mut());
        let d: V3 = V3 {
            x: num(normal, c"x".as_ptr().cast_mut()),
            y: num(normal, c"y".as_ptr().cast_mut()),
            z: num(normal, c"z".as_ptr().cast_mut()),
        };
        let m: f64 = sqrt(dot3(d, d));
        if m > 1e-05f64 {
            (*planes.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = CutPlane {
                n: times(d, 1.0f64 / m),
                k: num(clip, c"constant".as_ptr().cast_mut()) / m,
            };
        }
    }
    return n;
}

unsafe fn side_of(p: CutPlane, q: V3) -> f64 {
    return dot3(p.n, q) + p.k;
}

unsafe fn intersection3(a: V3, b: V3, da: f64, db: f64) -> V3 {
    let t: f64 = da / (da - db);
    return plus(times(a, 1.0f64 - t), times(b, t));
}

/* One convex polygon gains at most one vertex per clip plane. */

unsafe fn clip_face(planes: *mut CutPlane, n: i32, a: V3, b: V3, c: V3, out: *mut V3) -> i32 {
    if n < 0 || n > 9 {
        return 0;
    }
    (*out.offset(0isize)) = a;
    (*out.offset(1isize)) = b;
    (*out.offset(2isize)) = c;
    let mut m: i32 = 3;
    let mut scratch: [V3; 13] = [zeroed::<V3>(); 13];
    let mut in_: *mut V3 = out;
    let mut dst: *mut V3 = &raw mut scratch as *mut V3;
    {
        let mut k: i32 = 0;
        while k < n {
            {
                let mut r: i32 = 0;
                let plane: CutPlane = *planes.offset(k as isize);
                let mut prev: V3 = *in_.offset((m - 1) as isize);
                let mut dp: f64 = side_of(plane, prev);
                if fabs(dp) < 1e-07f64 {
                    dp = 0.0f64;
                }
                {
                    let mut i: i32 = 0;
                    while i < m {
                        {
                            let mut d: f64 = side_of(plane, *in_.offset(i as isize));
                            if fabs(d) < 1e-07f64 {
                                d = 0.0f64;
                            }
                            if (d < 0.0f64 && dp > 0.0f64) || (d > 0.0f64 && dp < 0.0f64) {
                                if r >= 13 {
                                    return 0;
                                }
                                (*dst.offset({
                                    let place = &raw mut r;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = intersection3(prev, *in_.offset(i as isize), dp, d);
                            }
                            if d >= 0.0f64 {
                                if r >= 13 {
                                    return 0;
                                }
                                (*dst.offset({
                                    let place = &raw mut r;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = *in_.offset(i as isize);
                            }
                            dp = d;
                            prev = *in_.offset(i as isize);
                        }
                        i += 1;
                    }
                }
                if r < 3 {
                    return 0;
                }
                let tmp: *mut V3 = dst;
                dst = in_;
                in_ = tmp;
                m = r;
            }
            k += 1;
        }
    }
    if in_ != out {
        memcpy(
            out as *mut c_void,
            in_ as *mut c_void,
            (size_of::<V3>() * (m as usize)),
        );
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn cut_triangle(
    planes: *mut CutPlane,
    n: i32,
    a: V3,
    b: V3,
    c: V3,
    out: *mut V3,
) -> i32 {
    return if n <= 6 {
        clip_face(planes, n, a, b, c, out)
    } else {
        0
    };
}

// Only temporary view snapshots receive the current floor limit. Saved cameras,
// sheet drawings and model exports stay independent of this window setting.

#[no_mangle]
pub unsafe extern "C" fn display_slices(options: *mut Json, camera: *mut Json) {
    render_slices(options, camera);
    if !camera.is_null()
        && (app.hide_above as i32) != 0
        && app.preview_hosts.is_null()
        && (!app.printing || (app.image_output as i32) != 0)
        && !walker_view()
        && !walk_playing()
        && get(camera, c"section".as_ptr().cast_mut()).is_null()
        && !is(
            camera,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        )
        && !floor_data().is_null()
    {
        setstr(camera, c"_topLevel".as_ptr().cast_mut(), level_id());
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_slices(options: *mut Json, camera: *mut Json) {
    if camera.is_null() {
        return;
    }
    if !get(options, c"hideFacingWalls".as_ptr().cast_mut()).is_null() {
        setbool(
            camera,
            c"hideFacing".as_ptr().cast_mut(),
            flag(options, c"hideFacingWalls".as_ptr().cast_mut()),
        );
    }
    unset(camera, c"_topLevel".as_ptr().cast_mut());
    unset(camera, c"_slices".as_ptr().cast_mut());
    if !flag(options, c"sliceX".as_ptr().cast_mut())
        && !flag(options, c"sliceY".as_ptr().cast_mut())
        && !flag(options, c"sliceZ".as_ptr().cast_mut())
    {
        return;
    }
    let cuts: *mut Json = put(camera, c"_slices".as_ptr().cast_mut(), node(OBJECT));
    let mut keys: [*mut i8; 8] = [
        c"sliceX".as_ptr().cast_mut(),
        c"sliceY".as_ptr().cast_mut(),
        c"sliceZ".as_ptr().cast_mut(),
        c"sliceXPos".as_ptr().cast_mut(),
        c"sliceYPos".as_ptr().cast_mut(),
        c"sliceZPos".as_ptr().cast_mut(),
        c"sliceXFrom".as_ptr().cast_mut(),
        c"sliceYFrom".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if !get(options, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                put(
                    cuts,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    copy(get(
                        options,
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    )),
                );
            }
            i += 1;
        }
    }
}

unsafe fn slider_planes(p: *mut Json, cuts: *mut Json, out: *mut CutPlane) -> i32 {
    if cuts.is_null() {
        return 0;
    }
    let mut hi: f64 = 0.0;
    let b: Bounds = model_box(p, null_mut::<f64>(), &raw mut hi);
    if !b.valid {
        return 0;
    }
    let mut n: i32 = 0;
    if flag(cuts, c"sliceX".as_ptr().cast_mut()) {
        let back: bool = num(cuts, c"sliceXFrom".as_ptr().cast_mut()) < 0.0f64;
        let offset: f64 = num(cuts, c"sliceXPos".as_ptr().cast_mut());
        (*out.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = CutPlane {
            n: V3 {
                x: (if (back as i32) != 0 { (-1i32) } else { 1 }) as f64,
                y: 0.0f64,
                z: 0.0f64,
            },
            k: (if (back as i32) != 0 {
                b.hi.x
            } else {
                (-b.lo.x)
            }) - offset,
        };
    }
    if flag(cuts, c"sliceY".as_ptr().cast_mut()) {
        let back: bool = num(cuts, c"sliceYFrom".as_ptr().cast_mut()) < 0.0f64;
        let offset: f64 = num(cuts, c"sliceYPos".as_ptr().cast_mut());
        (*out.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = CutPlane {
            n: V3 {
                x: 0.0f64,
                y: 0.0f64,
                z: (if (back as i32) != 0 { (-1i32) } else { 1 }) as f64,
            },
            k: (if (back as i32) != 0 {
                b.hi.y
            } else {
                (-b.lo.y)
            }) - offset,
        };
    }
    if flag(cuts, c"sliceZ".as_ptr().cast_mut()) {
        (*out.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = CutPlane {
            n: V3 {
                x: 0.0f64,
                y: -1i32 as f64,
                z: 0.0f64,
            },
            k: hi - num(cuts, c"sliceZPos".as_ptr().cast_mut()),
        };
    }
    return n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SliceEdge {
    pub a: V,
    pub b: V,
    pub rgb: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Crossing {
    pub y: f64,
    pub lo: f64,
    pub hi: f64,
    pub rgb: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Section {
    pub source: *mut Scene,
    pub solid: *mut c_void,
    pub glass: *mut c_void,
    pub user: *mut c_void,
    pub planes: [CutPlane; 9],
    pub n: i32,
    pub group: i32,
    pub edges: i32,
    pub cap: i32,
    pub poche: bool,
    pub overflow: bool,
    pub u: V3,
    pub v: V3,
    pub origin: V3,
    pub edge: *mut SliceEdge,
}
unsafe fn emit_cut(s: *mut Section, fn_: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    if fn_.is_null() {
        return;
    }
    let mut pts: [V3; 13] = [zeroed::<V3>(); 13];
    let n: i32 = clip_face(
        &raw mut (*s).planes as *mut CutPlane,
        (*s).n,
        a,
        b,
        c,
        &raw mut pts as *mut V3,
    );
    {
        let mut i: i32 = 2;
        while i < n {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(fn_)(
                (*s).user,
                *(&raw mut pts as *mut V3).offset(0isize),
                *(&raw mut pts as *mut V3).offset((i - 1) as isize),
                *(&raw mut pts as *mut V3).offset(i as isize),
                rgb,
            );
            i += 1;
        }
    }
}

unsafe fn lift_point(s: *mut Section, x: f64, y: f64) -> V3 {
    return plus((*s).origin, plus(times((*s).u, x), times((*s).v, y)));
}

unsafe fn cut_quad(s: *mut Section, x0: f64, x1: f64, a: Crossing, b: Crossing, rgb: u32) {
    let p: V3 = lift_point(s, x0, a.lo);
    let q: V3 = lift_point(s, x1, a.hi);
    let r: V3 = lift_point(s, x1, b.hi);
    let t: V3 = lift_point(s, x0, b.lo);
    emit_cut(s, (*s).solid, p, q, r, rgb);
    emit_cut(s, (*s).solid, p, r, t, rgb);
}

unsafe extern "C" fn cmp_x(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut f64)) - (*(b as *mut f64));
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe extern "C" fn cmp_y(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Crossing)).y - (*(b as *mut Crossing)).y;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

const MAX_CUT_EDGES: i32 = 65536;
const MAX_CUT_WORK: i32 = 4194304;
unsafe fn append_edge(s: *mut Section, a: V, b: V, rgb: u32) {
    if (*s).edges >= MAX_CUT_EDGES {
        (*s).overflow = true;
        return;
    }
    if (*s).edges == (*s).cap {
        (*s).cap = if (*s).cap != 0 { ((*s).cap * 2) } else { 64 };
        (*s).edge = (resize(
            (*s).edge as *mut c_void,
            (((*s).cap as usize) * size_of::<SliceEdge>()),
        ) as *mut SliceEdge);
    }
    (*(*s).edge.offset({
        let place = &raw mut (*s).edges;
        let old = *place;
        *place += 1;
        old
    } as isize)) = SliceEdge {
        a: if a.x < b.x { a } else { b },
        b: if a.x < b.x { b } else { a },
        rgb: rgb,
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SliceEnd {
    pub p: V,
    pub edge: i32,
}
unsafe extern "C" fn end_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let l: *mut SliceEnd = a as *mut SliceEnd;
    let r: *mut SliceEnd = b as *mut SliceEnd;
    let mut d: f64 = (*l).p.x - (*r).p.x;
    if d == 0.0f64 {
        d = (*l).p.y - (*r).p.y;
    }
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe extern "C" fn edge_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let l: *mut SliceEdge = a as *mut SliceEdge;
    let r: *mut SliceEdge = b as *mut SliceEdge;
    let d: f64 = (*l).a.x - (*r).a.x;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn root_of(parents: *mut i32, mut index: i32) -> i32 {
    while (*parents.offset(index as isize)) != index {
        (*parents.offset(index as isize)) =
            *parents.offset(*parents.offset(index as isize) as isize);
        index = *parents.offset(index as isize);
    }
    return index;
}

unsafe fn join_edges(parents: *mut i32, i: i32, j: i32) {
    (*parents.offset(root_of(parents, i) as isize)) = root_of(parents, j);
}

/* The cut of a closed mesh consists of rings. Weld shared triangle ends,
bridge small seams in roof panels and discard only the open components. */

unsafe fn close_rings(s: *mut Section) {
    let n: i32 = (*s).edges;
    let mut local: [SliceEnd; 128] = [zeroed::<SliceEnd>(); 128];
    let ends: *mut SliceEnd = ((if n <= 64 {
        ((&raw mut local as *mut SliceEnd) as *mut c_void)
    } else {
        resize(
            null_mut::<c_void>(),
            ((n as usize) * 2usize * size_of::<SliceEnd>()),
        )
    }) as *mut SliceEnd);
    let mut roots: [i32; 128] = [0; 128];
    let parents: *mut i32 = ((if n <= 64 {
        ((&raw mut roots as *mut i32) as *mut c_void)
    } else {
        resize(
            null_mut::<c_void>(),
            ((n as usize) * 2usize * size_of::<i32>()),
        )
    }) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*parents.offset(i as isize)) = i;
                (*ends.offset((2 * i) as isize)) = SliceEnd {
                    p: (*(*s).edge.offset(i as isize)).a,
                    edge: i,
                };
                (*ends.offset((2 * i + 1) as isize)) = SliceEnd {
                    p: (*(*s).edge.offset(i as isize)).b,
                    edge: i,
                };
            }
            i += 1;
        }
    }
    qsort(
        ends as *mut c_void,
        (n as usize) * 2usize,
        size_of::<SliceEnd>(),
        end_order as *mut c_void,
    );
    let mut loose: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < 2 * n {
            let mut j: i32 = i + 1;
            while (j < 2 * n
                && dist((*ends.offset(i as isize)).p, (*ends.offset(j as isize)).p) < 1e-06f64)
            {
                join_edges(
                    parents,
                    (*ends.offset(i as isize)).edge,
                    (*ends.offset(j as isize)).edge,
                );
                j += 1;
            }
            if ((j - i) % 2) != 0 {
                (*ends.offset({
                    let place = &raw mut loose;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *ends.offset(i as isize);
            }
            i = j;
        }
    }
    let mut work: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle4: while i < loose {
            {
                if ((*ends.offset(i as isize)).edge < 0) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let p: V = (*ends.offset(i as isize)).p;
                let mut best: i32 = -1i32;
                let mut gap: f64 = 1.000001f64;
                {
                    let mut j: i32 = i + 1;
                    'cycle5: while (j < loose && (*ends.offset(j as isize)).p.x - p.x <= gap) {
                        {
                            if {
                                let place = &raw mut work;
                                *place += 1;
                                *place
                            } > MAX_CUT_WORK
                            {
                                (*s).overflow = true;
                                break 'cycle5;
                            }
                            if ((*ends.offset(j as isize)).edge < 0) {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let delta: f64 = dist((*ends.offset(j as isize)).p, p);
                            if delta < gap {
                                best = j;
                                gap = delta;
                            }
                        }
                        j += 1;
                    }
                }
                if (*s).overflow {
                    break 'cycle4;
                }
                if best < 0 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let a: i32 = (*ends.offset(i as isize)).edge;
                let b: i32 = (*ends.offset(best as isize)).edge;
                join_edges(parents, a, b);
                (*parents.offset((*s).edges as isize)) = a;
                append_edge(
                    s,
                    p,
                    (*ends.offset(best as isize)).p,
                    (*(*s).edge.offset(a as isize)).rgb,
                );
                (*ends.offset(i as isize)).edge = {
                    let value = -1i32;
                    (*ends.offset(best as isize)).edge = value;
                    value
                };
            }
            i += 1;
        }
    }
    if loose != 0 && !(*s).overflow {
        {
            let mut i: i32 = 0;
            while i < (*s).edges {
                (*parents.offset(i as isize)) = root_of(parents, i);
                i += 1;
            }
        }
        {
            let mut j: i32 = 0;
            while j < loose {
                {
                    let k: i32 = (*ends.offset(j as isize)).edge;
                    if k >= 0 && (*parents.offset(k as isize)) >= 0 {
                        (*parents.offset(*parents.offset(k as isize) as isize)) = -1i32;
                    }
                }
                j += 1;
            }
        }
        let mut kept: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < (*s).edges {
                if (*parents.offset(i as isize)) >= 0
                    && (*parents.offset(*parents.offset(i as isize) as isize)) >= 0
                {
                    (*(*s).edge.offset({
                        let place = &raw mut kept;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *(*s).edge.offset(i as isize);
                }
                i += 1;
            }
        }
        (*s).edges = kept;
    }
    if ends != (&raw mut local as *mut SliceEnd) {
        free(ends as *mut c_void);
    }
    if parents != (&raw mut roots as *mut i32) {
        free(parents as *mut c_void);
    }
}

/* Sweep active edges so a large section does not rescan the whole mesh for
each strip. The even-odd fill keeps holes in walls and floor slabs open. */

unsafe fn cap_solid(s: *mut Section) {
    if ((*s).edges < 2 || ((*s).overflow as i32) != 0) {
        return;
    }
    close_rings(s);
    if ((*s).edges < 2 || ((*s).overflow as i32) != 0) {
        return;
    }
    let n: i32 = (*s).edges;
    let mut local: [f64; 128] = [0.0; 128];
    let xs: *mut f64 = ((if n <= 64 {
        ((&raw mut local as *mut f64) as *mut c_void)
    } else {
        resize(
            null_mut::<c_void>(),
            ((n as usize) * 2usize * size_of::<f64>()),
        )
    }) as *mut f64);
    let mut stack: [Crossing; 64] = [zeroed::<Crossing>(); 64];
    let row: *mut Crossing = ((if n <= 64 {
        ((&raw mut stack as *mut Crossing) as *mut c_void)
    } else {
        resize(null_mut::<c_void>(), ((n as usize) * size_of::<Crossing>()))
    }) as *mut Crossing);
    let mut ids: [i32; 64] = [0; 64];
    let active: *mut i32 = ((if n <= 64 {
        ((&raw mut ids as *mut i32) as *mut c_void)
    } else {
        resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>()))
    }) as *mut i32);
    qsort(
        (*s).edge as *mut c_void,
        n as usize,
        size_of::<SliceEdge>(),
        edge_order as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*xs.offset((2 * i) as isize)) = (*(*s).edge.offset(i as isize)).a.x;
                (*xs.offset((2 * i + 1) as isize)) = (*(*s).edge.offset(i as isize)).b.x;
            }
            i += 1;
        }
    }
    qsort(
        xs as *mut c_void,
        (n as usize) * 2usize,
        size_of::<f64>(),
        cmp_x as *mut c_void,
    );
    let mut next: i32 = 0;
    let mut used: i32 = 0;
    let mut work: i32 = 0;
    {
        let mut j: i32 = 1;
        'cycle2: while j < 2 * n {
            {
                let x: f64 = *xs.offset((j - 1) as isize);
                let z: f64 = *xs.offset(j as isize);
                let mid: f64 = (x + z) * 0.5f64;
                if z - x < 1e-06f64 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                while (next < n && (*(*s).edge.offset(next as isize)).a.x < mid) {
                    (*active.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = {
                        let place = &raw mut next;
                        let old = *place;
                        *place += 1;
                        old
                    };
                }
                work += used;
                if work > MAX_CUT_WORK {
                    break 'cycle2;
                }
                let mut hits: i32 = 0;
                {
                    let mut i: i32 = 0;
                    'cycle4: while i < used {
                        {
                            let e: SliceEdge =
                                *(*s).edge.offset(*active.offset(i as isize) as isize);
                            if e.b.x <= mid {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            let slope: f64 = (e.b.y - e.a.y) / (e.b.x - e.a.x);
                            (*active.offset(hits as isize)) = *active.offset(i as isize);
                            (*row.offset({
                                let place = &raw mut hits;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Crossing {
                                y: e.a.y + slope * (mid - e.a.x),
                                lo: e.a.y + slope * (x - e.a.x),
                                hi: e.a.y + slope * (z - e.a.x),
                                rgb: e.rgb,
                            };
                        }
                        i += 1;
                    }
                }
                used = hits;
                if (hits % 2) != 0 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                qsort(
                    row as *mut c_void,
                    hits as usize,
                    size_of::<Crossing>(),
                    cmp_y as *mut c_void,
                );
                {
                    let mut k: i32 = 1;
                    while k < hits {
                        if (*row.offset(k as isize)).y - (*row.offset((k - 1) as isize)).y
                            > 1e-05f64
                        {
                            let code: u32 = if ((*row.offset(k as isize)).rgb & 1073741824u32) != 0
                            {
                                (*row.offset(k as isize)).rgb
                            } else {
                                (*row.offset((k - 1) as isize)).rgb
                            };
                            cut_quad(
                                s,
                                x,
                                z,
                                *row.offset((k - 1) as isize),
                                *row.offset(k as isize),
                                536870912u32
                                    | (if (code & 1073741824u32) != 0 {
                                        code
                                    } else {
                                        3749427u32
                                    }),
                            );
                        }
                        k += 2;
                    }
                }
            }
            j += 1;
        }
    }
    if xs != (&raw mut local as *mut f64) {
        free(xs as *mut c_void);
    }
    if row != (&raw mut stack as *mut Crossing) {
        free(row as *mut c_void);
    }
    if active != (&raw mut ids as *mut i32) {
        free(active as *mut c_void);
    }
}

unsafe fn slice_face(s: *mut Section, a: V3, b: V3, c: V3, rgb: u32) {
    if (*s).group != (*(*s).source).cut_index {
        cap_solid(s);
        (*s).group = (*(*s).source).cut_index;
        (*s).edges = 0;
        (*s).overflow = false;
    }
    let mut pts: [V3; 3] = [a, b, c];
    let mut q: [V3; 2] = [zeroed::<V3>(); 2];
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let p: V3 = *(&raw mut pts as *mut V3).offset(i as isize);
                let r: V3 = *(&raw mut pts as *mut V3).offset(((i + 1) % 3) as isize);
                let dp: f64 = side_of(*(&raw mut (*s).planes as *mut CutPlane).offset(0isize), p);
                let dr: f64 = side_of(*(&raw mut (*s).planes as *mut CutPlane).offset(0isize), r);
                if (((dp > 0.0f64) as i32) != ((dr > 0.0f64) as i32) && m < 2) {
                    (*(&raw mut q as *mut V3).offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = intersection3(p, r, dp, dr);
                }
            }
            i += 1;
        }
    }
    if m != 2 {
        return;
    }
    let x: V = v(
        dot3(*(&raw mut q as *mut V3).offset(0isize), (*s).u),
        dot3(*(&raw mut q as *mut V3).offset(0isize), (*s).v),
    );
    let y: V = v(
        dot3(*(&raw mut q as *mut V3).offset(1isize), (*s).u),
        dot3(*(&raw mut q as *mut V3).offset(1isize), (*s).v),
    );
    if dist(x, y) > 1e-07f64 {
        append_edge(s, x, y, rgb);
    }
}

unsafe extern "C" fn cut_only(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    slice_face(arg as *mut Section, a, b, c, rgb);
}

unsafe extern "C" fn cut_mesh(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let s: *mut Section = arg as *mut Section;
    if ((*s).poche as i32) != 0
        && ((*(*s).source).section_solid as i32) != 0
        && (rgb & 134217728u32) == 0
    {
        slice_face(s, a, b, c, rgb);
    }
    emit_cut(s, (*s).solid, a, b, c, rgb);
}

unsafe extern "C" fn cut_glass(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let s: *mut Section = arg as *mut Section;
    emit_cut(s, (*s).glass, a, b, c, rgb);
}

/* Soil on the cut plane stops at excavated rooms. Include room outlines
from every basement to preserve stepped foundations and deep pits. */

unsafe fn cut_earth(s: *mut Section) {
    let p: *mut Json = (*(*s).source).plan;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let b: Bounds = model_box(p, null_mut::<f64>(), null_mut::<f64>());
    if !b.valid {
        return;
    }
    let u: V = v((*s).u.x, (*s).u.z);
    let dir: V = v(
        (*(&raw mut (*s).planes as *mut CutPlane).offset(0isize))
            .n
            .x,
        (*(&raw mut (*s).planes as *mut CutPlane).offset(0isize))
            .n
            .z,
    );
    let t: f64 = -(*(&raw mut (*s).planes as *mut CutPlane).offset(0isize)).k;
    let grade: f64 = grade_height(p);
    let mut lo: f64 = 10000000000.0f64;
    let mut hi: f64 = -10000000000.0f64;
    let mut low: f64 = grade - 60.0f64;
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let x: f64 = dot(
                    u,
                    v(
                        if (i & 1) != 0 { b.lo.x } else { b.hi.x },
                        if (i & 2) != 0 { b.lo.y } else { b.hi.y },
                    ),
                );
                lo = fmin(lo, x - 250.0f64);
                hi = fmax(hi, x + 250.0f64);
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Hole {
        pub range: Range1,
        pub top: f64,
    }
    let holes: *mut Hole =
        (resize(null_mut::<c_void>(), 4096usize * size_of::<Hole>()) as *mut Hole);
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if num(l, c"elevation".as_ptr().cast_mut()) >= grade - 12.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let top: f64 = num(l, c"elevation".as_ptr().cast_mut())
                    - num(l, c"floorThickness".as_ptr().cast_mut())
                    - 1.0f64;
                low = fmin(low, top - 36.0f64);
                let mut f: Faces = detect(p, id(l));
                {
                    let mut j: i32 = 0;
                    while j < f.n && used < 4096 {
                        {
                            let mut r: [Range1; 256] = [zeroed::<Range1>(); 256];
                            let n: i32 = line_intervals(
                                (*f.room.offset(j as isize)).p,
                                (*f.room.offset(j as isize)).n,
                                u,
                                dir,
                                t,
                                &raw mut r as *mut Range1,
                                ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
                            );
                            {
                                let mut k: i32 = 0;
                                while k < n && used < 4096 {
                                    (*holes.offset({
                                        let place = &raw mut used;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = Hole {
                                        range: *(&raw mut r as *mut Range1).offset(k as isize),
                                        top: top,
                                    };
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    let x: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((used as usize) * 2usize + 2usize) * size_of::<f64>()),
    ) as *mut f64);
    (*x.offset(0isize)) = lo;
    (*x.offset(1isize)) = hi;
    {
        let mut i: i32 = 0;
        while i < used {
            {
                (*x.offset((2 * i + 2) as isize)) = (*holes.offset(i as isize)).range.lo;
                (*x.offset((2 * i + 3) as isize)) = (*holes.offset(i as isize)).range.hi;
            }
            i += 1;
        }
    }
    qsort(
        x as *mut c_void,
        2usize + (used as usize) * 2usize,
        size_of::<f64>(),
        cmp_x as *mut c_void,
    );
    (*s).origin = plus(
        (*s).origin,
        times(
            (*(&raw mut (*s).planes as *mut CutPlane).offset(0isize)).n,
            0.08f64,
        ),
    );
    {
        let mut i: i32 = 1;
        'cycle6: while i < 2 * used + 2 {
            {
                if ((*x.offset(i as isize)) - (*x.offset((i - 1) as isize)) < 0.001f64) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let mid: f64 = ((*x.offset(i as isize)) + (*x.offset((i - 1) as isize))) * 0.5f64;
                let mut top: f64 = grade;
                {
                    let mut k: i32 = 0;
                    while k < used {
                        if (mid > (*holes.offset(k as isize)).range.lo
                            && mid < (*holes.offset(k as isize)).range.hi)
                        {
                            top = fmin(top, (*holes.offset(k as isize)).top);
                        }
                        k += 1;
                    }
                }
                cut_quad(
                    s,
                    *x.offset((i - 1) as isize),
                    *x.offset(i as isize),
                    Crossing {
                        y: low,
                        lo: low,
                        hi: low,
                        ..zeroed()
                    },
                    Crossing {
                        y: top,
                        lo: top,
                        hi: top,
                        ..zeroed()
                    },
                    11969162u32,
                );
            }
            i += 1;
        }
    }
    free(holes as *mut c_void);
    free(x as *mut c_void);
}

/* The distant ground is a view surface. It never enters building bounds,
takeoffs, section cuts, or model exports. */

#[no_mangle]
pub unsafe extern "C" fn draw_ground(
    s: *mut Scene,
    camera: *mut Json,
    level: i32,
    walk: bool,
) -> bool {
    let p: *mut Json = (*s).plan;
    let floor0: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level);
    let mut z: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    if (*s).xray {
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                z = fmin(
                    z,
                    num(at(levels, i), c"elevation".as_ptr().cast_mut())
                        - num(at(levels, i), c"floorThickness".as_ptr().cast_mut())
                        - 6.0f64,
                );
                i += 1;
            }
        }
    }
    if ((*s).triangle.is_null()
        || ((*s).framing as i32) != 0
        || ((*s).skip_terrain as i32) != 0
        || ((*s).omit_roofs as i32) != 0
        || !get(camera, c"section".as_ptr().cast_mut()).is_null()
        || !get(camera, c"clip".as_ptr().cast_mut()).is_null()
        || !get(camera, c"_slices".as_ptr().cast_mut()).is_null()
        || !visible(p, c"ground".as_ptr().cast_mut(), true)
        || (!walk
            && !floor0.is_null()
            && num(floor0, c"elevation".as_ptr().cast_mut()) < z - 1.0f64))
    {
        return false;
    }
    let mut ground: Scene = *s;
    ground.level = site_floor(p);
    ground.room = -1i32;
    ground.proxy = null_mut::<Json>();
    let material: u32 = surface_finish(
        &raw mut ground,
        null_mut::<Json>(),
        c"ground".as_ptr().cast_mut(),
        c"ground-grass".as_ptr().cast_mut(),
        8231514u32,
    );
    z -= 0.6f64;
    if (visible(p, c"terrain".as_ptr().cast_mut(), true) as i32) != 0
        && !flag(
            get(p, c"terrain".as_ptr().cast_mut()),
            c"cleared".as_ptr().cast_mut(),
        )
    {
        let f: *mut TerrainField = if !(*s).ground.is_null() {
            (*s).ground
        } else {
            terrain_field(p)
        };
        if !f.is_null() {
            z = fmin(z, terrain_bottom(f, get(p, c"terrain".as_ptr().cast_mut())));
        }
        if (*s).ground.is_null() {
            terrain_free(f);
        }
    }
    let center: V3 = V3 {
        x: 0.0f64,
        y: z,
        z: 0.0f64,
    };
    let mut previous: V3 = V3 {
        x: 25000.0f64,
        y: z,
        z: 0.0f64,
    };
    {
        let mut i: i32 = 1;
        while i <= 64 {
            {
                let angle: f64 = (((i * 2) as f64) * 3.141592653589793f64) / 64.0f64;
                let q: V3 = V3 {
                    x: 25000.0f64 * cos(angle),
                    y: z,
                    z: 25000.0f64 * sin(angle),
                };
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                    (*s).triangle,
                )((*s).user, center, q, previous, material);
                previous = q;
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn camera_cuts(
    p: *mut Json,
    camera: *mut Json,
    planes: *mut CutPlane,
) -> i32 {
    let n: i32 = section_planes(p, camera, planes);
    return n + slider_planes(
        p,
        get(camera, c"_slices".as_ptr().cast_mut()),
        planes.offset(n as isize),
    );
}

#[no_mangle]
pub unsafe extern "C" fn slice_model(s: *mut Scene, camera: *mut Json, draw: *mut c_void) {
    let mut view: Scene = *s;
    view.hide_facing = (flag(camera, c"hideFacing".as_ptr().cast_mut()) as i32) != 0
        && (view.camera_known as i32) != 0;
    if view.hide_facing {
        let height: f64 = num(
            get(camera, c"position".as_ptr().cast_mut()),
            c"y".as_ptr().cast_mut(),
        );
        let levels: *mut Json = get((*s).plan, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                {
                    let l: *mut Json = at(levels, i);
                    let floor0: f64 = num(l, c"elevation".as_ptr().cast_mut());
                    if height < floor0 - 1.0f64
                        || height
                            > floor0 + number(l, c"height".as_ptr().cast_mut(), 96.0f64) + 1.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut f: Faces = detect((*s).plan, id(l));
                    let inside0: bool = room_at(&raw mut f, view.camera) >= 0;
                    free_faces(&raw mut f);
                    if inside0 {
                        view.hide_facing = false;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if !get(camera, c"section".as_ptr().cast_mut()).is_null()
        || (is(
            camera,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        view.ceilings = true;
    }
    if !get(camera, c"_topLevel".as_ptr().cast_mut()).is_null()
        && get(camera, c"section".as_ptr().cast_mut()).is_null()
    {
        view.top_level = find_id(
            get((*s).plan, c"levels".as_ptr().cast_mut()),
            text(camera, c"_topLevel".as_ptr().cast_mut()),
        );
    }
    if (is(
        camera,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !find_id(
            get((*s).plan, c"levels".as_ptr().cast_mut()),
            text(camera, c"levelId".as_ptr().cast_mut()),
        )
        .is_null()
    {
        view.cut_floor = text(camera, c"levelId".as_ptr().cast_mut());
        view.only_level =
            (if (option(camera, c"showLowerFloors".as_ptr().cast_mut(), true) as i32) != 0 {
                null_mut::<i8>()
            } else {
                view.cut_floor
            });
        view.ceilings = false;
        view.omit_roofs = true;
    }
    let mut sec: Section = Section {
        source: &raw mut view,
        solid: (*s).triangle,
        glass: (*s).glass,
        user: (*s).user,
        ..zeroed()
    };
    sec.n = camera_cuts((*s).plan, camera, &raw mut sec.planes as *mut CutPlane);
    if sec.n != 0 {
        sec.poche = option(camera, c"poche".as_ptr().cast_mut(), true);
        if (sec.poche as i32) != 0 && !get(camera, c"section".as_ptr().cast_mut()).is_null() {
            view.cut_only = cut_only as *mut c_void;
        }
        let cut: CutPlane = *(&raw mut sec.planes as *mut CutPlane).offset(0isize);
        sec.origin = times(cut.n, -cut.k);
        sec.u = normalized(normal3(
            cut.n,
            if fabs(cut.n.y) > 0.9999f64 {
                V3 {
                    x: 0.0f64,
                    y: 0.0f64,
                    z: 1.0f64,
                }
            } else {
                V3 {
                    x: 0.0f64,
                    y: 1.0f64,
                    z: 0.0f64,
                }
            },
        ));
        sec.v = normal3(sec.u, cut.n);
        view.user = &raw mut sec as *mut c_void;
        view.triangle = cut_mesh as *mut c_void;
        if !(*s).glass.is_null() {
            view.glass = cut_glass as *mut c_void;
        }
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut Scene)>(draw)(&raw mut view);
    (*s).turning_plants = view.turning_plants;
    if sec.n == 0 {
        return;
    }
    cap_solid(&raw mut sec);
    if !get(camera, c"section".as_ptr().cast_mut()).is_null()
        && !is(
            camera,
            c"view".as_ptr().cast_mut(),
            c"wall-elevation".as_ptr().cast_mut(),
        )
    {
        cut_earth(&raw mut sec);
    }
    free(sec.edge as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn build_view(s: *mut Scene, camera: *mut Json) {
    slice_model(s, camera, scene_build as *mut c_void);
}
