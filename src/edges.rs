use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct FeatureFace {
    pub p: [V3; 3],
    pub normal: V3,
    pub group: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct EdgeIndex {
    pub key: [i32; 7],
    pub index: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct EndPoint {
    pub t: f64,
    pub index: i32,
    pub start: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Incident {
    pub pos: i32,
    pub normal: V3,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Sweep {
    pub events: *mut EndPoint,
    pub edges: *mut Incident,
    pub active: *mut i32,
    pub cap: i32,
}
const MAX_EDGE_FACES: i32 = 500000;
static mut tolerance: f64 = unsafe { (1.0f64 / 32.0f64) };
unsafe fn hash_vertex(mut hash: u32, p: V3) -> u32 {
    let mut values: [f32; 3] = [p.x as f32, p.y as f32, p.z as f32];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let mut bits: u32 = 0;
                memcpy(
                    &raw mut bits as *mut c_void,
                    (&raw mut values as *mut f32).offset(k as isize) as *mut c_void,
                    size_of::<u32>(),
                );
                hash = (hash ^ bits) * 16777619u32;
            }
            k += 1;
        }
    }
    return hash;
}

#[no_mangle]
pub unsafe extern "C" fn edge_triangle(mesh: *mut FeatureMesh, a: V3, b: V3, c: V3, group: u32) {
    if (*mesh).n >= MAX_EDGE_FACES {
        (*mesh).limited = true;
        return;
    }
    let n: V3 = normal3(
        plus(b, times(a, -1i32 as f64)),
        plus(c, times(a, -1i32 as f64)),
    );
    let r: f64 = dot3(n, n);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, r as f64) <= 0) || r < 1e-18f64) {
        return;
    }
    if (*mesh).n == (*mesh).cap {
        (*mesh).cap = if (*mesh).cap != 0 {
            ((*mesh).cap * 2)
        } else {
            256
        };
        if (*mesh).cap > MAX_EDGE_FACES {
            (*mesh).cap = MAX_EDGE_FACES;
        }
        (*mesh).faces = (resize(
            (*mesh).faces as *mut c_void,
            (((*mesh).cap as usize) * size_of::<FeatureFace>()),
        ) as *mut FeatureFace);
    }
    if (*mesh).n == 0 {
        (*mesh).hash = 2166136261u32;
    }
    (*mesh).hash = hash_vertex(hash_vertex(hash_vertex((*mesh).hash, a), b), c);
    (*(*mesh).faces.offset({
        let place = &raw mut (*mesh).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = FeatureFace {
        p: [a, b, c],
        normal: times(n, 1.0f64 / sqrt(r)),
        group: group,
    };
}

unsafe extern "C" fn compare_edge(lhs: *mut c_void, rhs: *mut c_void) -> i32 {
    let a: *mut EdgeIndex = lhs as *mut EdgeIndex;
    let b: *mut EdgeIndex = rhs as *mut EdgeIndex;
    let order: i32 = memcmp(
        (&raw mut (*a).key as *mut i32) as *mut c_void,
        (&raw mut (*b).key as *mut i32) as *mut c_void,
        size_of::<[i32; 7]>(),
    );
    return if order != 0 {
        order
    } else {
        ((*a).index - (*b).index)
    };
}

unsafe extern "C" fn compare_end(lhs: *mut c_void, rhs: *mut c_void) -> i32 {
    let a: *mut EndPoint = lhs as *mut EndPoint;
    let b: *mut EndPoint = rhs as *mut EndPoint;
    if (*a).t != (*b).t {
        return if (*a).t < (*b).t { (-1i32) } else { 1 };
    }
    return (*a).index - (*b).index;
}

unsafe fn line_direction(a: V3, b: V3) -> V3 {
    let mut v0: V3 = plus(b, times(a, -1i32 as f64));
    let len: f64 = sqrt(dot3(v0, v0));
    if (len < tolerance || !(fpclassify(2, 1, -1i32, -2i32, 0, len as f64) <= 0)) {
        return zeroed::<V3>();
    }
    v0 = times(v0, 1.0f64 / len);
    let eps: f64 = 1e-06f64;
    if v0.x < (-eps)
        || (fabs(v0.x) <= eps && (v0.y < (-eps) || (fabs(v0.y) <= eps && v0.z < 0.0f64)))
    {
        v0 = times(v0, -1i32 as f64);
    }
    return v0;
}

unsafe fn index_mesh(mesh: *mut FeatureMesh, out: *mut EdgeIndex) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*mesh).n {
            {
                let f: *mut FeatureFace = (*mesh).faces.offset(i as isize);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 3 {
                        {
                            let a: V3 = *(&raw mut (*f).p as *mut V3).offset(j as isize);
                            let b: V3 =
                                *(&raw mut (*f).p as *mut V3).offset(((j + 1) % 3) as isize);
                            let d: V3 = line_direction(a, b);
                            if dot3(d, d) < 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let p: V3 = plus(a, times(d, -dot3(a, d)));
                            if !(fabs(p.x) < 66000000.0f64
                                && fabs(p.y) < 66000000.0f64
                                && fabs(p.z) < 66000000.0f64)
                            {
                                (*mesh).limited = true;
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*out.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = EdgeIndex {
                                key: [
                                    (*f).group as i32,
                                    floor(d.x * 2000.0f64 + 0.5f64) as i32,
                                    floor(d.y * 2000.0f64 + 0.5f64) as i32,
                                    floor(d.z * 2000.0f64 + 0.5f64) as i32,
                                    floor(p.x * 32.0f64 + 0.5f64) as i32,
                                    floor(p.y * 32.0f64 + 0.5f64) as i32,
                                    floor(p.z * 32.0f64 + 0.5f64) as i32,
                                ],
                                index: 3 * i + j,
                            };
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if n > 1 {
        qsort(
            out as *mut c_void,
            n as usize,
            size_of::<EdgeIndex>(),
            compare_edge as *mut c_void,
        );
    }
    return n;
}

unsafe fn at_distance(origin: V3, dir: V3, t: f64) -> V3 {
    return plus(origin, times(dir, t));
}

/* Avoid an unbounded pair search on stacked or repeated imported faces. */

unsafe fn crease(s: *mut Sweep, count0: i32) -> bool {
    let cutoff: f64 = 0.8660254037844386f64;
    if count0 <= 1 {
        return count0 == 1;
    }
    let mut live: [V3; 96] = [zeroed::<V3>(); 96];
    let mut copies: [i32; 96] = [0; 96];
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let v0: V3 = (*(*s).edges.offset(*(*s).active.offset(i as isize) as isize)).normal;
                let mut same: i32 = -1i32;
                let mut opposite: i32 = -1i32;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < n {
                        {
                            let d: f64 = dot3(v0, *(&raw mut live as *mut V3).offset(j as isize));
                            if d < (-0.9995f64) {
                                opposite = j;
                                break 'cycle2;
                            }
                            if d > 0.999999999f64 {
                                same = j;
                            }
                        }
                        j += 1;
                    }
                }
                if opposite >= 0 {
                    if {
                        let place = (&raw mut copies as *mut i32).offset(opposite as isize);
                        *place -= 1;
                        *place
                    } == 0
                    {
                        (*(&raw mut live as *mut V3).offset(opposite as isize)) = *(&raw mut live
                            as *mut V3)
                            .offset({
                                let place = &raw mut n;
                                *place -= 1;
                                *place
                            } as isize);
                        (*(&raw mut copies as *mut i32).offset(opposite as isize)) =
                            *(&raw mut copies as *mut i32).offset(n as isize);
                    }
                } else if same >= 0 {
                    *(&raw mut copies as *mut i32).offset(same as isize) += 1;
                } else if (n < ((size_of::<[V3; 96]>() / size_of::<V3>()) as i32)) {
                    (*(&raw mut live as *mut V3).offset(n as isize)) = v0;
                    (*(&raw mut copies as *mut i32).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 1;
                } else {
                    return true;
                }
            }
            i += 1;
        }
    }
    if n <= 1 {
        return n != 0 && (*(&raw mut copies as *mut i32).offset(0isize)) == 1;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut j: i32 = 0;
                while j < i {
                    if (dot3(
                        *(&raw mut live as *mut V3).offset(i as isize),
                        *(&raw mut live as *mut V3).offset(j as isize),
                    ) < cutoff)
                    {
                        return true;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn sweep_line(
    s: *mut Sweep,
    faces: *mut FeatureFace,
    index: *mut EdgeIndex,
    n: i32,
    draw: *mut c_void,
    context: *mut c_void,
) -> i32 {
    let f: *mut FeatureFace = faces.offset(((*index).index / 3) as isize);
    let j: i32 = (*index).index % 3;
    let a: V3 = *(&raw mut (*f).p as *mut V3).offset(j as isize);
    let b: V3 = *(&raw mut (*f).p as *mut V3).offset(((j + 1) % 3) as isize);
    if n == 1 {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3)>(draw)(context, a, b);
        return 1;
    }
    let dir: V3 = line_direction(a, b);
    let base: V3 = plus(a, times(dir, -dot3(a, dir)));
    if n > (*s).cap {
        (*s).cap = if n > 32 { (n + n / 2) } else { 64 };
        (*s).events = (resize(
            (*s).events as *mut c_void,
            (((*s).cap as usize) * 2usize * size_of::<EndPoint>()),
        ) as *mut EndPoint);
        (*s).active = (resize(
            (*s).active as *mut c_void,
            (((*s).cap as usize) * size_of::<i32>()),
        ) as *mut i32);
        (*s).edges = (resize(
            (*s).edges as *mut c_void,
            (((*s).cap as usize) * size_of::<Incident>()),
        ) as *mut Incident);
    }
    let mut num_events: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let k: i32 = (*index.offset(i as isize)).index;
                let face: *mut FeatureFace = faces.offset((k / 3) as isize);
                let t: f64 = dot3(
                    *(&raw mut (*face).p as *mut V3).offset((k % 3) as isize),
                    dir,
                );
                let u: f64 = dot3(
                    *(&raw mut (*face).p as *mut V3).offset(((k + 1) % 3) as isize),
                    dir,
                );
                (*(*s).edges.offset(i as isize)) = Incident {
                    pos: -1i32,
                    normal: (*face).normal,
                };
                (*(*s).events.offset({
                    let place = &raw mut num_events;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = EndPoint {
                    t: fmin(t, u),
                    index: i,
                    start: true,
                };
                (*(*s).events.offset({
                    let place = &raw mut num_events;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = EndPoint {
                    t: fmax(t, u),
                    index: i,
                    start: false,
                };
            }
            i += 1;
        }
    }
    if n == 2
        && fabs((*(*s).events.offset(0isize)).t - (*(*s).events.offset(2isize)).t) <= tolerance
        && fabs((*(*s).events.offset(1isize)).t - (*(*s).events.offset(3isize)).t) <= tolerance
    {
        let d: f64 = dot3((*f).normal, (*(*s).edges.offset(1isize)).normal);
        if d < (-0.9995f64) || d >= 0.8660254037844386f64 {
            return 0;
        }
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3)>(draw)(context, a, b);
        return 1;
    }
    qsort(
        (*s).events as *mut c_void,
        num_events as usize,
        size_of::<EndPoint>(),
        compare_end as *mut c_void,
    );
    let mut live: i32 = 0;
    let mut segments: i32 = 0;
    let mut drawing: bool = false;
    let mut start: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < num_events {
            let here: f64 = (*(*s).events.offset(i as isize)).t;
            while (i < num_events && (*(*s).events.offset(i as isize)).t <= here + tolerance) {
                let e: EndPoint = *(*s).events.offset({
                    let place = &raw mut i;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                let pos: i32 = (*(*s).edges.offset(e.index as isize)).pos;
                if e.start {
                    (*(*s).edges.offset(e.index as isize)).pos = live;
                    (*(*s).active.offset({
                        let place = &raw mut live;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = e.index;
                } else if pos >= 0 {
                    let last: i32 = *(*s).active.offset({
                        let place = &raw mut live;
                        *place -= 1;
                        *place
                    } as isize);
                    (*(*s).active.offset(pos as isize)) = last;
                    (*(*s).edges.offset(last as isize)).pos = pos;
                    (*(*s).edges.offset(e.index as isize)).pos = -1i32;
                }
            }
            let show: bool = (i < num_events && (crease(s, live) as i32) != 0);
            if (show as i32) != 0 && !drawing {
                start = here;
            } else if !show && (drawing as i32) != 0 {
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3)>(draw)(
                    context,
                    at_distance(base, dir, start),
                    at_distance(base, dir, here),
                );
                segments += 1;
            }
            drawing = show;
        }
    }
    return segments;
}

#[no_mangle]
pub unsafe extern "C" fn feature_edges(
    mesh: *mut FeatureMesh,
    draw: *mut c_void,
    context: *mut c_void,
) -> i32 {
    let mut segments: i32 = 0;
    if (*mesh).n != 0 && !draw.is_null() {
        let index: *mut EdgeIndex = (resize(
            null_mut::<c_void>(),
            (3usize * ((*mesh).n as usize) * size_of::<EdgeIndex>()),
        ) as *mut EdgeIndex);
        let n: i32 = index_mesh(mesh, index);
        let mut s: Sweep = zeroed::<Sweep>();
        {
            let mut i: i32 = 0;
            while i < n {
                let mut j: i32 = i + 1;
                while (j < n
                    && memcmp(
                        (&raw mut (*index.offset(i as isize)).key as *mut i32) as *mut c_void,
                        (&raw mut (*index.offset(j as isize)).key as *mut i32) as *mut c_void,
                        size_of::<[i32; 7]>(),
                    ) == 0)
                {
                    j += 1;
                }
                segments += sweep_line(
                    &raw mut s,
                    (*mesh).faces,
                    index.offset(i as isize),
                    j - i,
                    draw,
                    context,
                );
                i = j;
            }
        }
        free(s.active as *mut c_void);
        free(s.edges as *mut c_void);
        free(s.events as *mut c_void);
        free(index as *mut c_void);
    }
    free((*mesh).faces as *mut c_void);
    (*mesh) = FeatureMesh {
        limited: (*mesh).limited,
        ..zeroed()
    };
    return segments;
}

unsafe fn random_ink(s: *mut EdgeSketch) -> f64 {
    let mut t: u32 = {
        let place = &raw mut (*s).seed;
        *place = (*place) + 1831565813u32;
        *place
    };
    t = (t ^ (t >> 15)) * (t | 1u32);
    t ^= t + (t ^ (t >> 7)) * (t | 61u32);
    return ((t ^ (t >> 14)) as f64) / 4294967296.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn sketch_edge(context: *mut c_void, a: V3, b: V3) {
    let s: *mut EdgeSketch = context as *mut EdgeSketch;
    let mut d: V3 = plus(b, times(a, -1i32 as f64));
    let len: f64 = sqrt(dot3(d, d));
    if len < 1e-06f64 {
        return;
    }
    d = times(d, 1.0f64 / len);
    let p: V3 = if fabs(d.y) > 0.9f64 {
        V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        }
    } else {
        normalized(V3 {
            x: -d.z,
            y: 0.0f64,
            z: d.x,
        })
    };
    let q: V3 = normal3(d, p);
    let pieces: i32 = clamp(ceil((len * (*s).frequency) / 40.0f64), 1.0f64, 32.0f64) as i32;
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let over: f64 = (*s).extend * (if pass != 0 { 0.6f64 } else { 1.0f64 });
                let t0: f64 = -fmin(len * 0.25f64, over * (0.4f64 + 0.8f64 * random_ink(s)));
                let t1: f64 = len + fmin(len * 0.25f64, over * (0.4f64 + 0.8f64 * random_ink(s)));
                let amp: f64 = (*s).amplitude * (if pass != 0 { 1.3f64 } else { 1.0f64 });
                let phase: f64 = random_ink(s) * 3.141592653589793f64 * 2.0f64;
                let phase2: f64 = random_ink(s) * 3.141592653589793f64 * 2.0f64;
                let drift: f64 = (random_ink(s) - 0.5f64) * (*s).amplitude * 0.8f64 * (pass as f64);
                let mut last: V3 = zeroed::<V3>();
                {
                    let mut j: i32 = 0;
                    while j <= pieces {
                        {
                            let f: f64 = (j as f64) / (pieces as f64);
                            let wobble: f64 = if (*s).frequency > 0.0f64 {
                                (amp * sin(3.141592653589793f64 * f))
                            } else {
                                0.0f64
                            };
                            let u: f64 = wobble
                                * sin(phase
                                    + f * 3.141592653589793f64
                                        * 2.0f64
                                        * fmax(0.5f64, (len / 120.0f64) * (*s).frequency))
                                + drift;
                            let v0: f64 =
                                wobble * 0.5f64 * sin(phase2 + f * 3.141592653589793f64 * 3.0f64);
                            let point: V3 = plus(
                                at_distance(a, d, t0 + (t1 - t0) * f),
                                plus(times(p, u), times(q, v0)),
                            );
                            if j != 0 {
                                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3)>(
                                    (*s).draw,
                                )((*s).context, last, point);
                            }
                            last = point;
                        }
                        j += 1;
                    }
                }
            }
            pass += 1;
        }
    }
}
