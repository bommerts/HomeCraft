use crate::*;
const MAX_PLOT_EDGES: i32 = 1800000;
const MAX_PLOT_SEGMENTS: i32 = 240000;
const MAX_PLOT_CACHE: i32 = 8;
#[repr(C)]
#[derive(Copy, Clone)]
struct Projected {
    pub x: f32,
    pub y: f32,
    pub d: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Edge {
    pub a: Projected,
    pub b: Projected,
    pub nx: f32,
    pub ny: f32,
    pub nz: f32,
    pub cut: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Segment {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub style: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlotCamera {
    pub forward: V3,
    pub right: V3,
    pub up: V3,
    pub eye: V3,
    pub perspective: bool,
    pub horizontal: bool,
    pub focal: f64,
    pub aspect: f64,
    pub grade: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Projection {
    pub camera: PlotCamera,
    pub box_: Bounds,
    pub view: Bounds,
    pub edges: *mut Edge,
    pub n: i32,
    pub cap: i32,
    pub width: i32,
    pub height: i32,
    pub pixel: f64,
    pub z: *mut f32,
    pub surface: *mut u32,
    pub bounds_only: bool,
    pub limited: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Plot {
    pub plan0: *mut Json,
    pub stamp: u64,
    pub revision: u64,
    pub lines: *mut Segment,
    pub n: i32,
    pub cap: i32,
    pub ext: Bounds,
    pub live: bool,
    pub valid: bool,
    pub pixels: *mut u32,
    pub w: i32,
    pub h: i32,
}
static mut plots: [Plot; 8] = unsafe { [zeroed::<Plot>(); 8] };
static mut next_slot: i32 = unsafe { 0 };
unsafe fn release_plot(p: *mut Plot) {
    free((*p).lines as *mut c_void);
    free((*p).pixels as *mut c_void);
    (*p) = zeroed::<Plot>();
}

#[no_mangle]
pub unsafe extern "C" fn clear_plots(cmd: i32) {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Plot; 8]>() / size_of::<Plot>()) as i32)) {
            if cmd == LY_UPDATE
                || ((*(&raw mut plots as *mut Plot).offset(i as isize)).live as i32)
                    == ((cmd == LY_LIVE) as i32)
            {
                release_plot((&raw mut plots as *mut Plot).offset(i as isize));
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dispose_plots() {
    clear_plots(LY_UPDATE);
    next_slot = 0;
}

unsafe fn linked_camera(o: *mut Json) -> *mut Json {
    let saved: *mut Json = (if (*text(o, c"cameraId".as_ptr().cast_mut()) as i32) != 0 {
        find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            text(o, c"cameraId".as_ptr().cast_mut()),
        )
    } else {
        null_mut::<Json>()
    });
    return if !saved.is_null() {
        saved
    } else {
        get(o, c"pose".as_ptr().cast_mut())
    };
}

unsafe fn vector_at(camera: *mut Json, key: *mut i8) -> V3 {
    let p: *mut Json = get(camera, key);
    return V3 {
        x: num(p, c"x".as_ptr().cast_mut()),
        y: num(p, c"y".as_ptr().cast_mut()),
        z: num(p, c"z".as_ptr().cast_mut()),
    };
}

unsafe fn minus3(a: V3, b: V3) -> V3 {
    return plus(a, times(b, -1i32 as f64));
}

unsafe fn orientation(o: *mut Json, c: *mut PlotCamera) -> bool {
    let cam: *mut Json = linked_camera(o);
    if cam.is_null()
        && ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"view3d".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (*text(o, c"cameraId".as_ptr().cast_mut()) as i32) != 0)
    {
        return false;
    }
    let mut forward: V3 = V3 {
        x: 0.0f64,
        y: 0.0f64,
        z: -1i32 as f64,
    };
    if !cam.is_null() {
        let pos: V3 = vector_at(cam, c"position".as_ptr().cast_mut());
        let target: V3 = vector_at(cam, c"target".as_ptr().cast_mut());
        forward = normalized(minus3(target, pos));
        if dot3(forward, forward) < 0.5f64 {
            return false;
        }
        if (is(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"elevation".as_ptr().cast_mut(),
            )
        {
            (*c).perspective = true;
            (*c).eye = pos;
            (*c).focal = 1.0f64
                / tan((clamp(
                    number(cam, c"fov".as_ptr().cast_mut(), 55.0f64),
                    1.0f64,
                    175.0f64,
                ) * 3.141592653589793f64)
                    / 360.0f64);
            (*c).aspect = clamp(
                num(o, c"w".as_ptr().cast_mut()) / fmax(0.05f64, num(o, c"h".as_ptr().cast_mut())),
                0.01f64,
                100.0f64,
            );
        }
    } else if is(o, c"side".as_ptr().cast_mut(), c"back".as_ptr().cast_mut()) {
        forward.z = 1.0f64;
    } else if is(o, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) {
        forward = V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        };
    } else if is(o, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) {
        forward = V3 {
            x: -1i32 as f64,
            y: 0.0f64,
            z: 0.0f64,
        };
    }
    let vertical: V3 = if fabs(forward.y) > 0.999f64 {
        V3 {
            x: 0.0f64,
            y: 0.0f64,
            z: -1i32 as f64,
        }
    } else {
        V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        }
    };
    (*c).forward = forward;
    (*c).right = normalized(normal3(forward, vertical));
    (*c).up = normal3((*c).right, forward);
    (*c).grade = grade_height(plan());
    (*c).horizontal = !(*c).perspective && fabs(forward.y) < 0.001f64;
    return true;
}

unsafe fn project(c: *mut PlotCamera, q: V3) -> Projected {
    let p: V3 = minus3(q, (*c).eye);
    let mut d: f64 = dot3(p, (*c).forward);
    let mut x: f64 = dot3(p, (*c).right);
    let mut y: f64 = dot3(p, (*c).up);
    if (*c).perspective {
        d = 1.0f64 / fmax(2.0f64, d);
        x *= ((*c).focal * d) / (*c).aspect;
        y *= (*c).focal * d;
    } else {
        d = -d;
    }
    return Projected {
        x: x as f32,
        y: y as f32,
        d: d as f32,
    };
}

unsafe fn near_clip(c: *mut PlotCamera, q: *mut V3, out: *mut V3) -> i32 {
    if !(*c).perspective {
        memcpy(
            out as *mut c_void,
            q as *mut c_void,
            3usize * size_of::<V3>(),
        );
        return 3;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let a: V3 = *q.offset(i as isize);
                let b: V3 = *q.offset(((i + 1) % 3) as isize);
                let da: f64 = dot3(minus3(a, (*c).eye), (*c).forward) - 2.0f64;
                let db: f64 = dot3(minus3(b, (*c).eye), (*c).forward) - 2.0f64;
                if da >= 0.0f64 {
                    (*out.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                }
                if ((da >= 0.0f64) as i32) != ((db >= 0.0f64) as i32) {
                    (*out.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = plus(a, times(minus3(b, a), da / (da - db)));
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn raster_point(p: *mut Projection, a: Projected) -> V {
    return v(
        ((a.x as f64) - (*p).view.lo.x) / (*p).pixel,
        ((*p).view.hi.y - (a.y as f64)) / (*p).pixel,
    );
}

unsafe fn depth_triangle(
    p: *mut Projection,
    a: Projected,
    b: Projected,
    c: Projected,
    surface: u32,
) {
    let start: V = raster_point(p, a);
    let u: V = sub(raster_point(p, b), start);
    let v0: V = sub(raster_point(p, c), start);
    let det: f64 = cross(u, v0);
    if fabs(det) < 1e-10f64 {
        return;
    }
    let x: f64 = start.x;
    let y: f64 = start.y;
    let x0: i32 = clamp(
        floor(x + fmin(0.0f64, fmin(u.x, v0.x))),
        0.0f64,
        (*p).width as f64,
    ) as i32;
    let y0: i32 = clamp(
        floor(y + fmin(0.0f64, fmin(u.y, v0.y))),
        0.0f64,
        (*p).height as f64,
    ) as i32;
    let x1: i32 = clamp(
        ceil(x + fmax(0.0f64, fmax(u.x, v0.x))),
        0.0f64,
        (*p).width as f64,
    ) as i32;
    let y1: i32 = clamp(
        ceil(y + fmax(0.0f64, fmax(u.y, v0.y))),
        0.0f64,
        (*p).height as f64,
    ) as i32;
    if x0 == x1 || y0 == y1 {
        return;
    }
    let inv: f64 = 1.0f64 / det;
    {
        let mut j: i32 = y0;
        while j < y1 {
            {
                let pos: V = v(((x0 as f64) + 0.5f64) - x, ((j as f64) + 0.5f64) - y);
                let mut f: f64 = cross(pos, v0) * inv;
                let mut g: f64 = cross(u, pos) * inv;
                let row: *mut f32 = (*p).z.offset((j * (*p).width) as isize);
                {
                    let mut i: i32 = x0;
                    'cycle2: while i < x1 {
                        {
                            if f < (-1e-07f64) || g < (-1e-07f64) || f + g > 1.0000001f64 {
                                {
                                    {
                                        {
                                            i += 1;
                                            f += v0.y * inv
                                        };
                                        g -= u.y * inv
                                    };
                                    continue 'cycle2;
                                }
                            }
                            let d: f32 = ((a.d as f64)
                                + f * ((b.d as f64) - (a.d as f64))
                                + g * ((c.d as f64) - (a.d as f64)))
                                as f32;
                            if d > (*row.offset(i as isize)) {
                                (*row.offset(i as isize)) = d;
                                (*(*p).surface.offset((j * (*p).width + i) as isize)) = surface;
                            }
                        }
                        {
                            {
                                i += 1;
                                f += v0.y * inv
                            };
                            g -= u.y * inv
                        };
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn position_order(p: Projected, q: Projected) -> i32 {
    if p.x != q.x {
        return if p.x < q.x { (-1i32) } else { 1 };
    }
    if p.y != q.y {
        return if p.y < q.y { (-1i32) } else { 1 };
    }
    return (((p.d > q.d) as i32) - ((p.d < q.d) as i32));
}

unsafe extern "C" fn edge_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Edge = x as *mut Edge;
    let b: *mut Edge = y as *mut Edge;
    let mut diff: i32 = position_order((*a).a, (*b).a);
    if diff == 0 {
        diff = position_order((*a).b, (*b).b);
    }
    return diff;
}

unsafe fn add_edge(p: *mut Projection, mut a: Projected, mut b: Projected, normal: V3, cut: bool) {
    if a.x == b.x && a.y == b.y {
        return;
    }
    if (((a.x as f64) < (*p).view.lo.x && (b.x as f64) < (*p).view.lo.x)
        || ((a.x as f64) > (*p).view.hi.x && (b.x as f64) > (*p).view.hi.x)
        || ((a.y as f64) < (*p).view.lo.y && (b.y as f64) < (*p).view.lo.y)
        || ((a.y as f64) > (*p).view.hi.y && (b.y as f64) > (*p).view.hi.y))
    {
        return;
    }
    if (*p).n >= MAX_PLOT_EDGES {
        (*p).limited = true;
        return;
    }
    if (*p).n == (*p).cap {
        (*p).cap = if (*p).cap != 0 { ((*p).cap * 2) } else { 8192 };
        if (*p).cap > MAX_PLOT_EDGES {
            (*p).cap = MAX_PLOT_EDGES;
        }
        (*p).edges = (resize(
            (*p).edges as *mut c_void,
            (size_of::<Edge>() * ((*p).cap as usize)),
        ) as *mut Edge);
    }
    if position_order(a, b) > 0 {
        let tmp: Projected = a;
        a = b;
        b = tmp;
    }
    (*(*p).edges.offset({
        let place = &raw mut (*p).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Edge {
        a: a,
        b: b,
        nx: normal.x as f32,
        ny: normal.y as f32,
        nz: normal.z as f32,
        cut: cut as u32,
    };
}

unsafe extern "C" fn project_face(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let p: *mut Projection = arg as *mut Projection;
    if (*p).limited {
        return;
    }
    let mut src: [V3; 3] = [a, b, c];
    let mut q: [V3; 4] = [zeroed::<V3>(); 4];
    let n: i32 = near_clip(
        &raw mut (*p).camera,
        &raw mut src as *mut V3,
        &raw mut q as *mut V3,
    );
    if n < 3 {
        return;
    }
    let mut pts: [Projected; 4] = [zeroed::<Projected>(); 4];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*(&raw mut pts as *mut Projected).offset(i as isize)) = project(
                    &raw mut (*p).camera,
                    *(&raw mut q as *mut V3).offset(i as isize),
                );
                if (!(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    (*(&raw mut pts as *mut Projected).offset(i as isize)).x as f64,
                ) <= 0)
                    || !(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        (*(&raw mut pts as *mut Projected).offset(i as isize)).y as f64,
                    ) <= 0)
                    || !(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        (*(&raw mut pts as *mut Projected).offset(i as isize)).d as f64,
                    ) <= 0))
                {
                    return;
                }
                if (*p).bounds_only {
                    include(
                        &raw mut (*p).box_,
                        v(
                            (*(&raw mut pts as *mut Projected).offset(i as isize)).x as f64,
                            (*(&raw mut pts as *mut Projected).offset(i as isize)).y as f64,
                        ),
                    );
                }
            }
            i += 1;
        }
    }
    if (*p).bounds_only {
        return;
    }
    let normal: V3 = normalized(normal3(minus3(b, a), minus3(c, a)));
    if dot3(normal, normal) < 0.5f64 {
        return;
    }
    let mut canonical: V3 = normal;
    if normal.x < (-1e-05f64)
        || (fabs(normal.x) < 1e-05f64
            && (normal.y < (-1e-05f64) || (fabs(normal.y) < 1e-05f64 && normal.z < 0.0f64)))
    {
        canonical = times(normal, -1i32 as f64);
    }
    let mut surface: u32 = rgb;
    let mut values: [f64; 4] = [
        canonical.x * 10000.0f64,
        canonical.y * 10000.0f64,
        canonical.z * 10000.0f64,
        dot3(a, canonical) * 100.0f64,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 4]>() / size_of::<f64>()) as i32)) {
            surface = (surface
                ^ ((clamp(
                    round(*(&raw mut values as *mut f64).offset(i as isize)),
                    -2000000000.0f64,
                    2000000000.0f64,
                ) as i32) as u32))
                * 16777619u32;
            i += 1;
        }
    }
    if surface == 0 {
        surface = 1u32;
    }
    {
        let mut i: i32 = 1;
        while i + 1 < n {
            depth_triangle(
                p,
                *(&raw mut pts as *mut Projected).offset(0isize),
                *(&raw mut pts as *mut Projected).offset(i as isize),
                *(&raw mut pts as *mut Projected).offset((i + 1) as isize),
                surface,
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            add_edge(
                p,
                *(&raw mut pts as *mut Projected).offset(i as isize),
                *(&raw mut pts as *mut Projected).offset(((i + 1) % n) as isize),
                normal,
                (rgb & 536870912u32) != 0u32,
            );
            i += 1;
        }
    }
}

unsafe fn project_scene(p: *mut Projection, o: *mut Json) {
    let cam: *mut Json = linked_camera(o);
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        triangle: project_face as *mut c_void,
        user: p as *mut c_void,
        framing: is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"framing".as_ptr().cast_mut(),
        ),
        ceilings: flag(cam, c"showCeilings".as_ptr().cast_mut()),
        glass: project_face as *mut c_void,
        skip_terrain: true,
        ..zeroed()
    };
    if !cam.is_null() {
        s.camera = camera_xz(cam, c"position".as_ptr().cast_mut());
        s.camera_known = true;
    }
    let mut book: MaterialBook = zeroed::<MaterialBook>();
    if !(*p).bounds_only && !get(cam, c"section".as_ptr().cast_mut()).is_null() {
        s.book = &raw mut book;
    }
    if !cam.is_null() {
        let options: *mut Json = render_options(plan(), cam);
        let pose: *mut Json = copy(cam);
        render_slices(options, pose);
        build_view(&raw mut s, pose);
        drop(pose);
        drop(options);
    } else {
        build_view(&raw mut s, null_mut::<Json>());
    }
    if !s.book.is_null() {
        free_material_book(&raw mut book);
    }
}

#[no_mangle]
pub unsafe extern "C" fn plot_extent(o: *mut Json) -> Bounds {
    let mut p: Projection = Projection {
        bounds_only: true,
        ..zeroed()
    };
    if orientation(o, &raw mut p.camera) {
        project_scene(&raw mut p, o);
    }
    return p.box_;
}

unsafe fn clip_axis(
    val: f64,
    delta: f64,
    lo: f64,
    hi: f64,
    start: *mut f64,
    end: *mut f64,
) -> bool {
    if fabs(delta) < 1e-12f64 {
        return val >= lo && val <= hi;
    }
    let a: f64 = (lo - val) / delta;
    let b: f64 = (hi - val) / delta;
    (*start) = fmax(*start, fmin(a, b));
    (*end) = fmin(*end, fmax(a, b));
    return (*end) > (*start);
}

unsafe fn visible_sample(p: *mut Projection, x: f64, y: f64, d: f64, cut: bool) -> bool {
    let i: i32 = floor(x) as i32;
    let j: i32 = floor(y) as i32;
    if i < 1 || j < 1 || i >= (*p).width - 1 || j >= (*p).height - 1 {
        return true;
    }
    let z: f64 = if ((*p).camera.perspective as i32) != 0 {
        (1.0f64 / fmax(1.0f64, 0.996f64 / fmax(1e-14f64, d) - 0.75f64))
    } else {
        (d + fmax(0.75f64, (*p).pixel * 1.5f64))
    };
    let mut visible0: bool = false;
    let surface: u32 = *(*p).surface.offset((j * (*p).width + i) as isize);
    let mut seam: bool = !cut && surface != 0;
    {
        let mut row: i32 = j - 1;
        while row <= j + 1 {
            {
                let data: *mut f32 = (*p)
                    .z
                    .offset((row * (*p).width) as isize)
                    .offset(i as isize);
                if z >= (*data.offset(-1i32 as isize) as f64)
                    || z >= (*data.offset(0isize) as f64)
                    || z >= (*data.offset(1isize) as f64)
                {
                    visible0 = true;
                }
                let ids: *mut u32 = (*p)
                    .surface
                    .offset((row * (*p).width) as isize)
                    .offset(i as isize);
                if (*ids.offset(-1i32 as isize)) != surface
                    || (*ids.offset(0isize)) != surface
                    || (*ids.offset(1isize)) != surface
                {
                    seam = false;
                }
                if (visible0 as i32) != 0 && !seam {
                    return true;
                }
            }
            row += 1;
        }
    }
    if (visible0 as i32) != 0 && (seam as i32) != 0 {
        let center: *mut f32 = (*p).z.offset((j * (*p).width) as isize).offset(i as isize);
        let sample: f64 = (*center as f64)
            + (((*center.offset(1isize)) - (*center.offset(-1i32 as isize))) as f64)
                * (x - (i as f64) - 0.5f64)
                * 0.5f64
            + (((*center.offset((*p).width as isize)) - (*center.offset(-(*p).width as isize)))
                as f64)
                * (y - (j as f64) - 0.5f64)
                * 0.5f64;
        return d > sample
            + (if ((*p).camera.perspective as i32) != 0 {
                (d * 2e-05f64)
            } else {
                0.02f64
            });
    }
    return false;
}

unsafe fn append_segment(plot: *mut Plot, a: V, b: V, style: i32) {
    if (*plot).n == MAX_PLOT_SEGMENTS {
        (*plot).valid = false;
        return;
    }
    if (*plot).n == (*plot).cap {
        (*plot).cap = if (*plot).cap != 0 {
            ((*plot).cap * 2)
        } else {
            2048
        };
        if (*plot).cap > MAX_PLOT_SEGMENTS {
            (*plot).cap = MAX_PLOT_SEGMENTS;
        }
        (*plot).lines = (resize(
            (*plot).lines as *mut c_void,
            (((*plot).cap as usize) * size_of::<Segment>()),
        ) as *mut Segment);
    }
    (*(*plot).lines.offset({
        let place = &raw mut (*plot).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Segment {
        x: a.x as f32,
        y: a.y as f32,
        u: b.x as f32,
        v: b.y as f32,
        style: style,
    };
}

unsafe fn emit_segment(plot: *mut Plot, p: *mut Projection, e: *mut Edge, t0: f64, t1: f64) {
    let first: V = v((*e).a.x as f64, (*e).a.y as f64);
    let delta: V = sub(v((*e).b.x as f64, (*e).b.y as f64), first);
    let a: V = add(first, mul(delta, t0));
    let b: V = add(first, mul(delta, t1));
    if dist(a, b) < (*p).pixel * 0.35f64 {
        return;
    }
    if (*e).cut != 0 {
        append_segment(plot, a, b, 2);
        return;
    }
    if !(*p).camera.horizontal {
        append_segment(plot, a, b, 0);
        return;
    }
    let grade: f64 = (*p).camera.grade;
    if (((a.y < grade) as i32) != ((b.y < grade) as i32)) {
        let m: V = add(a, mul(sub(b, a), (grade - a.y) / (b.y - a.y)));
        append_segment(plot, a, m, ((a.y < grade) as i32));
        append_segment(plot, m, b, ((b.y < grade) as i32));
    } else {
        append_segment(plot, a, b, ((a.y < grade) as i32));
    }
}

unsafe fn visible_edge(plot: *mut Plot, p: *mut Projection, e: *mut Edge) {
    let a: V = raster_point(p, (*e).a);
    let b: V = raster_point(p, (*e).b);
    let delta: V = sub(b, a);
    let mut t0: f64 = 0.0f64;
    let mut t1: f64 = 1.0f64;
    if !clip_axis(
        a.x,
        delta.x,
        0.0f64,
        (*p).width as f64,
        &raw mut t0,
        &raw mut t1,
    ) || !clip_axis(
        a.y,
        delta.y,
        0.0f64,
        (*p).height as f64,
        &raw mut t0,
        &raw mut t1,
    ) {
        return;
    }
    let n: i32 = clamp(ceil(length(delta) * (t1 - t0) * 2.0f64), 1.0f64, 10000.0f64) as i32;
    let step: f64 = (t1 - t0) / (n as f64);
    let mut begin: f64 = -1i32 as f64;
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let t: f64 = t0 + (i as f64) * step;
                let show: bool = visible_sample(
                    p,
                    a.x + delta.x * t,
                    a.y + delta.y * t,
                    ((*e).a.d as f64) + (((*e).b.d - (*e).a.d) as f64) * t,
                    (*e).cut != 0u32,
                );
                if ((show as i32) != 0 && begin < 0.0f64) {
                    begin = fmax(t0, t - step * 0.5f64);
                }
                if !show && begin >= 0.0f64 {
                    emit_segment(plot, p, e, begin, t - step * 0.5f64);
                    begin = -1i32 as f64;
                }
            }
            i += 1;
        }
    }
    if begin >= 0.0f64 {
        emit_segment(plot, p, e, begin, t1);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PlotRun {
    pub style: i32,
    pub angle: i32,
    pub offset: f64,
    pub start: f64,
    pub end: f64,
    pub a: V,
    pub b: V,
}
unsafe extern "C" fn run_order(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut PlotRun = left as *mut PlotRun;
    let b: *mut PlotRun = right as *mut PlotRun;
    if (*a).style != (*b).style {
        return (*a).style - (*b).style;
    }
    if (*a).angle != (*b).angle {
        return (*a).angle - (*b).angle;
    }
    if (*a).offset != (*b).offset {
        return if (*a).offset > (*b).offset {
            1
        } else {
            (-1i32)
        };
    }
    return ((((*a).start > (*b).start) as i32) - (((*a).start < (*b).start) as i32));
}

/* Join adjacent spans while retaining exact endpoints. Work in projected
units so changing the sheet scale does not move the edges of a wall. */

unsafe fn merge_plot(plot: *mut Plot, pixel: f64) {
    if !(*plot).valid || (*plot).n < 2 {
        return;
    }
    let runs: *mut PlotRun = (calloc((*plot).n as usize, size_of::<PlotRun>()) as *mut PlotRun);
    if runs.is_null() {
        return;
    }
    let eps: f64 = fmin(0.02f64, pixel * 0.25f64);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*plot).n {
            {
                let s: Segment = *(*plot).lines.offset(i as isize);
                let mut a: V = v(s.x as f64, s.y as f64);
                let mut b: V = v(s.u as f64, s.v as f64);
                if dist(a, b) < eps * 0.1f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if a.x > b.x || (a.x == b.x && a.y > b.y) {
                    let t: V = a;
                    a = b;
                    b = t;
                }
                let u: V = unit(sub(b, a));
                let angle: i32 = round(atan2(u.y, u.x) / 0.0001f64) as i32;
                let offset: f64 = round(cross(u, a) / eps);
                (*runs.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = PlotRun {
                    style: s.style,
                    angle: angle,
                    offset: offset,
                    start: dot(a, u),
                    end: dot(b, u),
                    a: a,
                    b: b,
                };
            }
            i += 1;
        }
    }
    qsort(
        runs as *mut c_void,
        n as usize,
        size_of::<PlotRun>(),
        run_order as *mut c_void,
    );
    (*plot).n = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            let mut r: PlotRun = *runs.offset({
                let place = &raw mut i;
                let old = *place;
                *place += 1;
                old
            } as isize);
            while (i < n
                && (*runs.offset(i as isize)).style == r.style
                && (*runs.offset(i as isize)).angle == r.angle
                && (*runs.offset(i as isize)).offset == r.offset
                && (*runs.offset(i as isize)).start <= r.end + pixel * 0.5f64)
            {
                if (*runs.offset(i as isize)).end > r.end {
                    r.end = (*runs.offset(i as isize)).end;
                    r.b = (*runs.offset(i as isize)).b;
                }
                i += 1;
            }
            append_segment(plot, r.a, r.b, r.style);
        }
    }
    free(runs as *mut c_void);
}

unsafe fn edge_facing(point: *mut Projected, edge: *mut Edge, cam: *mut PlotCamera) -> f64 {
    let mut direction: V3 = (*cam).forward;
    if (*cam).perspective {
        direction = plus(
            direction,
            times(
                (*cam).right,
                (((*point).x as f64) * (*cam).aspect) / (*cam).focal,
            ),
        );
        direction = plus(
            direction,
            times((*cam).up, ((*point).y as f64) / (*cam).focal),
        );
    }
    return dot3(
        direction,
        V3 {
            x: (*edge).nx as f64,
            y: (*edge).ny as f64,
            z: (*edge).nz as f64,
        },
    );
}

unsafe fn calculate_plot(plot: *mut Plot, o: *mut Json) -> bool {
    let mut p: Projection = zeroed::<Projection>();
    if !orientation(o, &raw mut p.camera) {
        return false;
    }
    let extent: Bounds = plot_extent(o);
    if !extent.valid {
        return false;
    }
    if p.camera.perspective {
        p.view = Bounds {
            lo: V {
                x: -1i32 as f64,
                y: -1i32 as f64,
            },
            hi: V {
                x: 1.0f64,
                y: 1.0f64,
            },
            valid: true,
        };
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    ) {
        let s: f64 =
            (*(&raw mut scales as *mut DrawingScale).offset(scale_index(o) as isize)).divisor;
        let center: V = v(
            num(o, c"cx".as_ptr().cast_mut()),
            num(o, c"cy".as_ptr().cast_mut()),
        );
        let half: V = mul(
            v(
                fmax(0.05f64, num(o, c"w".as_ptr().cast_mut())),
                fmax(0.05f64, num(o, c"h".as_ptr().cast_mut())),
            ),
            s * 0.5f64,
        );
        p.view = Bounds {
            lo: sub(center, half),
            hi: add(center, half),
            valid: true,
        };
    } else {
        let size: V = sub(extent.hi, extent.lo);
        let center: V = mul(add(extent.lo, extent.hi), 0.5f64);
        let aspect: f64 = clamp(
            num(o, c"w".as_ptr().cast_mut()) / fmax(0.05f64, num(o, c"h".as_ptr().cast_mut())),
            0.01f64,
            100.0f64,
        );
        let half: f64 = fmax(1.0f64, fmax(size.x / aspect, size.y) * 0.54f64);
        p.view = Bounds {
            lo: sub(center, v(half * aspect, half)),
            hi: add(center, v(half * aspect, half)),
            valid: true,
        };
    }
    (*plot).ext = p.view;
    let size: V = sub(p.view.hi, p.view.lo);
    p.pixel = fmax(
        fmax(size.x, size.y) / 2400.0f64,
        sqrt((size.x * size.y) / 4000000.0f64),
    );
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, p.pixel as f64) <= 0) || p.pixel < 1e-10f64) {
        return false;
    }
    p.width = clamp(ceil(size.x / p.pixel), 1.0f64, 2400.0f64) as i32;
    p.height = clamp(ceil(size.y / p.pixel), 1.0f64, 2400.0f64) as i32;
    p.z = (resize(
        null_mut::<c_void>(),
        ((p.width as usize) * (p.height as usize) * size_of::<f32>()),
    ) as *mut f32);
    p.surface = (calloc((p.width as usize) * (p.height as usize), size_of::<u32>()) as *mut u32);
    if p.surface.is_null() {
        free(p.z as *mut c_void);
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < p.width * p.height {
            (*p.z.offset(i as isize)) = -3.40282347E+38f32;
            i += 1;
        }
    }
    project_scene(&raw mut p, o);
    (*plot).valid = !p.limited;
    if ((*plot).valid as i32) != 0 && p.n != 0 {
        qsort(
            p.edges as *mut c_void,
            p.n as usize,
            size_of::<Edge>(),
            edge_order as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while (i < p.n && ((*plot).valid as i32) != 0) {
            let a: *mut Edge = p.edges.offset(i as isize);
            let mut j: i32 = i + 1;
            let mut sharp: bool = false;
            while (j < p.n
                && edge_order(a as *mut c_void, p.edges.offset(j as isize) as *mut c_void) == 0)
            {
                let b: *mut Edge = p.edges.offset(j as isize);
                let dot0: f64 = ((*a).nx * (*b).nx + (*a).ny * (*b).ny + (*a).nz * (*b).nz) as f64;
                if fabs(dot0) < 0.8829476f64
                    || (*a).cut != (*b).cut
                    || (dot0 > 0.88f64
                        && edge_facing(&raw mut (*a).a, a, &raw mut p.camera)
                            * edge_facing(&raw mut (*a).a, b, &raw mut p.camera)
                            < 0.0f64)
                {
                    sharp = true;
                }
                (*a).cut |= (*b).cut;
                j += 1;
            }
            if (sharp as i32) != 0 || j == i + 1 {
                visible_edge(plot, &raw mut p, a);
            }
            i = j;
        }
    }
    if ((p.camera.horizontal as i32) != 0
        && p.camera.grade >= extent.lo.y - 1.0f64
        && p.camera.grade < extent.hi.y)
    {
        append_segment(
            plot,
            v(extent.lo.x - 24.0f64, p.camera.grade),
            v(extent.hi.x + 24.0f64, p.camera.grade),
            3,
        );
    }
    free(p.z as *mut c_void);
    free(p.surface as *mut c_void);
    free(p.edges as *mut c_void);
    merge_plot(plot, p.pixel);
    return (*plot).valid;
}

unsafe fn render_live(plot: *mut Plot, o: *mut Json) -> bool {
    let cam: *mut Json = linked_camera(o);
    if cam.is_null() {
        return false;
    }
    let aspect: f64 = clamp(
        num(o, c"w".as_ptr().cast_mut()) / fmax(0.05f64, num(o, c"h".as_ptr().cast_mut())),
        0.01f64,
        100.0f64,
    );
    let w: i32 = clamp(round(1600.0f64 * aspect), 1.0f64, 1600.0f64) as i32;
    let h: i32 = clamp(round(1600.0f64 / aspect), 1.0f64, 1600.0f64) as i32;
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    if dc.is_null() {
        return false;
    }
    let mut info: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    info.bmiHeader = tagBITMAPINFOHEADER {
        biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
        biWidth: w,
        biHeight: -h,
        biPlanes: 1u16,
        biBitCount: 32u16,
        ..zeroed()
    };
    let mut data: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = CreateDIBSection(
        dc,
        &raw mut info,
        0u32,
        &raw mut data,
        null_mut::<c_void>(),
        0u32,
    );
    let old: *mut c_void = if !bitmap.is_null() {
        SelectObject(dc, bitmap)
    } else {
        null_mut::<c_void>()
    };
    let ok: bool = !old.is_null()
        && !data.is_null()
        && (draw_camera(
            dc,
            tagRECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            cam,
        ) as i32)
            != 0;
    if ok {
        GdiFlush();
        let bytes: usize = (w as usize) * (h as usize) * 4usize;
        (*plot).pixels = (resize(null_mut::<c_void>(), bytes) as *mut u32);
        memcpy((*plot).pixels as *mut c_void, data, bytes);
        (*plot).w = w;
        (*plot).h = h;
    }
    if !old.is_null() {
        SelectObject(dc, old);
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    DeleteDC(dc);
    return ok;
}

unsafe fn plot_stamp(o: *mut Json) -> u64 {
    let mut keys: [*mut i8; 11] = [
        c"id".as_ptr().cast_mut(),
        c"kind".as_ptr().cast_mut(),
        c"side".as_ptr().cast_mut(),
        c"cameraId".as_ptr().cast_mut(),
        c"pose".as_ptr().cast_mut(),
        c"scale".as_ptr().cast_mut(),
        c"w".as_ptr().cast_mut(),
        c"h".as_ptr().cast_mut(),
        c"style".as_ptr().cast_mut(),
        c"cx".as_ptr().cast_mut(),
        c"cy".as_ptr().cast_mut(),
    ];
    let mut h: u64 = 0u64;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 11]>() / size_of::<*mut i8>()) as i32)) {
            h = json_stamp(
                h,
                get(o, *(&raw mut keys as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    return json_stamp(h, linked_camera(o));
}

unsafe fn find_plot(stamp: u64) -> *mut Plot {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Plot; 8]>() / size_of::<Plot>()) as i32)) {
            {
                let p: *mut Plot = (&raw mut plots as *mut Plot).offset(i as isize);
                if ((*p).valid as i32) != 0 && (*p).stamp == stamp && (*p).plan0 == plan() {
                    return p;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Plot>();
}

#[no_mangle]
pub unsafe extern "C" fn plot_stale(o: *mut Json) -> bool {
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"view3d".as_ptr().cast_mut(),
    ) && !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let p: *mut Plot = find_plot(plot_stamp(o));
    return (if !p.is_null() {
        (((*p).revision != drawing_revision(&raw mut app.doc)) as i32)
    } else {
        (((*text(o, c"imageId".as_ptr().cast_mut()) as i32) != 0) as i32)
    }) != 0;
}

unsafe fn cached_plot(o: *mut Json, output: bool) -> *mut Plot {
    let stamp: u64 = plot_stamp(o);
    let rev: u64 = drawing_revision(&raw mut app.doc);
    let live: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"view3d".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !is(
            o,
            c"style".as_ptr().cast_mut(),
            c"lines".as_ptr().cast_mut(),
        );
    let mut p: *mut Plot = find_plot(stamp);
    if !p.is_null()
        && ((*p).revision == rev
            || (!output
                && !((is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"view3d".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (flag(o, c"always".as_ptr().cast_mut()) as i32) != 0)))
    {
        return p;
    }
    let mut next: Plot = Plot {
        plan0: plan(),
        stamp: stamp,
        revision: rev,
        live: live,
        ..zeroed()
    };
    next.valid = (if (live as i32) != 0 {
        (render_live(&raw mut next, o) as i32)
    } else {
        (calculate_plot(&raw mut next, o) as i32)
    }) != 0;
    if !next.valid {
        release_plot(&raw mut next);
        return null_mut::<Plot>();
    }
    if p.is_null() {
        p = (&raw mut plots as *mut Plot).offset(next_slot as isize);
        next_slot = ((next_slot + 1) % ((size_of::<[Plot; 8]>() / size_of::<Plot>()) as i32));
    }
    release_plot(p);
    (*p) = next;
    return p;
}

#[no_mangle]
pub unsafe extern "C" fn refresh_plot(o: *mut Json) -> bool {
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"view3d".as_ptr().cast_mut(),
    ) && !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let p: *mut Plot = find_plot(plot_stamp(o));
    if !p.is_null() {
        release_plot(p);
    }
    return (cached_plot(o, true) != (null_mut::<c_void>() as *mut Plot));
}

#[no_mangle]
pub unsafe extern "C" fn plot_segments(o: *mut Json, style: i32) -> i32 {
    let p: *mut Plot = cached_plot(o, true);
    if p.is_null() {
        return -1i32;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*p).n {
            if (style < 0 || (*(*p).lines.offset(i as isize)).style == style) {
                n += 1;
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn draw_plot(
    dc: *mut c_void,
    r: tagRECT,
    o: *mut Json,
    dpi: f64,
    output: bool,
) -> bool {
    if r.left >= r.right || r.top >= r.bottom {
        return false;
    }
    let plot: *mut Plot = cached_plot(o, output);
    if plot.is_null() {
        return false;
    }
    let saved: i32 = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let mut ok: bool = true;
    if (*plot).live {
        let mut info: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
        info.bmiHeader = tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: (*plot).w,
            biHeight: -(*plot).h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            ..zeroed()
        };
        SetStretchBltMode(dc, 4);
        ok = StretchDIBits(
            dc,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            0,
            0,
            (*plot).w,
            (*plot).h,
            (*plot).pixels as *mut c_void,
            &raw mut info,
            0u32,
            13369376u32,
        ) > 0;
    } else {
        let size: V = sub((*plot).ext.hi, (*plot).ext.lo);
        let sx: f64 = ((r.right - r.left) as f64) / size.x;
        let sy: f64 = ((r.bottom - r.top) as f64) / size.y;
        {
            let mut style: i32 = 0;
            'cycle1: while style < 4 {
                {
                    let ink: u32 = (if style == 1 {
                        ((((102u8 as i32) | (((102u8 as u16) as i32) << 8)) as u32)
                            | ((102u8 as u32) << 16))
                    } else {
                        ((((28u8 as i32) | (((27u8 as u16) as i32) << 8)) as u32)
                            | ((24u8 as u32) << 16))
                    });
                    let pen: *mut c_void = CreatePen(
                        if style == 1 { 1 } else { 0 },
                        if style == 1 {
                            1
                        } else {
                            (fmax(
                                1.0f64,
                                round((dpi * (if style >= 2 { 0.5f64 } else { 0.2f64 })) / 25.4f64),
                            ) as i32)
                        },
                        ink,
                    );
                    if pen.is_null() {
                        ok = false;
                        break 'cycle1;
                    }
                    let prior: *mut c_void = SelectObject(dc, pen);
                    {
                        let mut i: i32 = 0;
                        'cycle2: while i < (*plot).n {
                            {
                                let s: Segment = *(*plot).lines.offset(i as isize);
                                if s.style != style {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let x: i32 = clamp(
                                    round((r.left as f64) + ((s.x as f64) - (*plot).ext.lo.x) * sx),
                                    -8000000i32 as f64,
                                    8000000.0f64,
                                ) as i32;
                                let y: i32 = clamp(
                                    round((r.top as f64) + ((*plot).ext.hi.y - (s.y as f64)) * sy),
                                    -8000000i32 as f64,
                                    8000000.0f64,
                                ) as i32;
                                let u: i32 = clamp(
                                    round((r.left as f64) + ((s.u as f64) - (*plot).ext.lo.x) * sx),
                                    -8000000i32 as f64,
                                    8000000.0f64,
                                ) as i32;
                                let v0: i32 = clamp(
                                    round((r.top as f64) + ((*plot).ext.hi.y - (s.v as f64)) * sy),
                                    -8000000i32 as f64,
                                    8000000.0f64,
                                ) as i32;
                                if x == u && y == v0 {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                MoveToEx(dc, x, y, null_mut::<tagPOINT>());
                                LineTo(dc, u, v0);
                            }
                            i += 1;
                        }
                    }
                    SelectObject(dc, prior);
                    DeleteObject(pen);
                }
                style += 1;
            }
        }
    }
    RestoreDC(dc, saved);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn update_plots(layout: *mut Json, cmd: i32) -> bool {
    clear_plots(cmd);
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let mut ok: bool = true;
    {
        let mut i: i32 = -1i32;
        while i < count(a) {
            {
                let items: *mut Json = if i < 0 {
                    get(layout, c"master".as_ptr().cast_mut())
                } else {
                    get(at(a, i), c"items".as_ptr().cast_mut())
                };
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(items) {
                        {
                            let o: *mut Json = at(items, j);
                            if !is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"view3d".as_ptr().cast_mut(),
                            ) && !is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"elevation".as_ptr().cast_mut(),
                            ) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let live: bool = (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"view3d".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                && !is(
                                    o,
                                    c"style".as_ptr().cast_mut(),
                                    c"lines".as_ptr().cast_mut(),
                                );
                            if (cmd == LY_LIVE && !live) || (cmd == LY_PLOTS && (live as i32) != 0)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if cached_plot(o, true).is_null() {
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
    return ok;
}
