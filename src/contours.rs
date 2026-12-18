use crate::*;
const POINT_LIMIT: i32 = 524288;
const PATH_LIMIT: i32 = 65536;
const BOUNDARY_LIMIT: i32 = 8192;
#[repr(C)]
#[derive(Copy, Clone)]
struct IsoLine {
    pub first: i32,
    pub n: i32,
    pub z: f64,
    pub major: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ContourMap {
    pub points: *mut V,
    paths: *mut IsoLine,
    pub count: i32,
    pub cap: i32,
    pub n: i32,
    pub capacity: i32,
    pub primary: i32,
    pub passes: i32,
    pub base: f64,
    pub offset: f64,
}
#[no_mangle]
pub unsafe extern "C" fn free_contours(map: *mut ContourMap) {
    if map.is_null() {
        return;
    }
    free((*map).paths as *mut c_void);
    free((*map).points as *mut c_void);
    free(map as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn contour_interval(terrain: *mut Json, u: i32) -> f64 {
    return clamp(
        number(
            terrain,
            c"contourInterval".as_ptr().cast_mut(),
            if u >= MM {
                (250.0f64 / 25.4f64)
            } else {
                12.0f64
            },
        ),
        0.1f64,
        1000000.0f64,
    );
}

unsafe fn decimals_for(mut step: f64) -> i32 {
    {
        let mut i: i32 = 0;
        while i < 4 {
            if fabs(step - round(step)) < 1e-06f64 {
                return i;
            }
            {
                i += 1;
                step *= 10.0f64
            };
        }
    }
    return 4;
}

#[no_mangle]
pub unsafe extern "C" fn contour_label(out: *mut i8, terrain: *mut Json, u: i32, z: f64) {
    let mut key: *mut i8 = text(terrain, c"labelUnits".as_ptr().cast_mut());
    if (*key) == 0 || strcmp(key, c"auto".as_ptr().cast_mut()) == 0 {
        key = if u == MM {
            c"mm".as_ptr().cast_mut()
        } else {
            (if u >= MM {
                c"m".as_ptr().cast_mut()
            } else {
                c"in".as_ptr().cast_mut()
            })
        };
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) || fabs(z) > 100000000.0f64) {
        strcpy(out, c"?".as_ptr().cast_mut());
        return;
    }
    if strcmp(key, c"mm".as_ptr().cast_mut()) == 0 {
        snprintf(
            out,
            64usize,
            c"%.0f mm".as_ptr().cast_mut(),
            floor(z * 25.4f64 + 0.5f64),
        );
    } else if strcmp(key, c"ft".as_ptr().cast_mut()) == 0
        || strcmp(key, c"m".as_ptr().cast_mut()) == 0
    {
        let metric: bool = strcmp(key, c"m".as_ptr().cast_mut()) == 0;
        let factor: f64 = if (metric as i32) != 0 {
            0.0254f64
        } else {
            (1.0f64 / 12.0f64)
        };
        let mut digits: i32 = decimals_for(contour_interval(terrain, u) * factor);
        if (metric as i32) != 0 && digits > 3 {
            digits = 3;
        }
        let mut a: [i8; 48] = [0; 48];
        snprintf(
            &raw mut a as *mut i8,
            size_of::<[i8; 48]>(),
            c"%.*f".as_ptr().cast_mut(),
            digits,
            z * factor,
        );
        let mut n: usize = strlen(&raw mut a as *mut i8);
        if digits != 0 {
            while n != 0 && (*(&raw mut a as *mut i8).offset((n - 1usize) as isize) as i32) == 48 {
                (*(&raw mut a as *mut i8).offset({
                    let place = &raw mut n;
                    *place -= 1;
                    *place
                } as isize)) = 0 as i8;
            }
            if n != 0 && (*(&raw mut a as *mut i8).offset((n - 1usize) as isize) as i32) == 46 {
                (*(&raw mut a as *mut i8).offset({
                    let place = &raw mut n;
                    *place -= 1;
                    *place
                } as isize)) = 0 as i8;
            }
        }
        snprintf(
            out,
            64usize,
            c"%s%s".as_ptr().cast_mut(),
            if strcmp(&raw mut a as *mut i8, c"-0".as_ptr().cast_mut()) == 0 {
                c"0".as_ptr().cast_mut()
            } else {
                (&raw mut a as *mut i8)
            },
            if (metric as i32) != 0 {
                c" m".as_ptr().cast_mut()
            } else {
                c"'".as_ptr().cast_mut()
            },
        );
    } else {
        format_length(out, floor(z + 0.5f64), FEET, 1);
        let n: usize = strlen(out);
        if n > 3usize
            && strcmp(
                out.offset(n as isize).offset(-3isize),
                c" 0\"".as_ptr().cast_mut(),
            ) == 0
        {
            (*out.offset((n - 3usize) as isize)) = 0 as i8;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CutEdge {
    pub a: V,
    pub b: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct TraceEdge {
    pub next: [i32; 2],
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Tracer {
    pub f: *mut TerrainField,
    pub map: *mut ContourMap,
    pub trace: *mut TraceEdge,
    pub clip: *mut CutEdge,
    pub count: i32,
    pub edges: i32,
    pub passes: i32,
    pub cuts: *mut f64,
    pub level: f64,
    pub major: bool,
    pub zones: *mut u8,
    pub piece: *mut V,
    pub smooth: *mut V,
    pub part: i32,
    pub capacity: i32,
    pub allocated: i32,
}
unsafe extern "C" fn sort_cuts(pa: *mut c_void, pb: *mut c_void) -> i32 {
    let a: f64 = *(pa as *mut f64);
    let b: f64 = *(pb as *mut f64);
    return (((a > b) as i32) - ((a < b) as i32));
}

unsafe fn cell_at(pos: f64, start: f64, step: f64, count0: i32) -> i32 {
    return clamp(floor((pos - start) / step), 0.0f64, (count0 - 1) as f64) as i32;
}

// Classify the field just once. Only cells crossed by a perimeter or hole
// need full segment clipping for each level.

unsafe fn clip_setup(c: *mut Tracer) -> bool {
    let f: *mut TerrainField = (*c).f;
    {
        let mut k: i32 = 0;
        while k < count((*f).rings) {
            {
                let n: i32 = count(at((*f).rings, k));
                if n > BOUNDARY_LIMIT - (*c).count {
                    return false;
                }
                (*c).count += n;
            }
            k += 1;
        }
    }
    if (*c).count == 0 {
        return false;
    }
    (*c).clip = (resize(
        null_mut::<c_void>(),
        (((*c).count as usize) * size_of::<CutEdge>()),
    ) as *mut CutEdge);
    (*c).cuts = (resize(
        null_mut::<c_void>(),
        ((((*c).count + 2) as usize) * size_of::<f64>()),
    ) as *mut f64);
    (*c).zones = (resize(
        null_mut::<c_void>(),
        ((*f).nx as usize) * ((*f).ny as usize),
    ) as *mut u8);
    memset(
        (*c).zones as *mut c_void,
        0,
        ((*f).nx as usize) * ((*f).ny as usize),
    );
    let mut n: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < count((*f).rings) {
            {
                let ring: *mut Json = at((*f).rings, k);
                {
                    let mut i: i32 = 0;
                    while i < count(ring) {
                        {
                            let a: V = xy(at(ring, i));
                            let b: V = xy(at(ring, (i + 1) % count(ring)));
                            (*(*c).clip.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = CutEdge { a: a, b: b };
                            let start: i32 = cell_at(
                                fmin(a.y, b.y) - 1e-07f64,
                                (*f).box_.lo.y,
                                (*f).dy,
                                (*f).ny,
                            );
                            let end: i32 = cell_at(
                                fmax(a.y, b.y) + 1e-07f64,
                                (*f).box_.lo.y,
                                (*f).dy,
                                (*f).ny,
                            );
                            {
                                let mut j: i32 = start;
                                while j <= end {
                                    {
                                        let lo: f64 = (*f).box_.lo.y + (j as f64) * (*f).dy;
                                        let hi: f64 = lo + (*f).dy;
                                        let t0: f64 = if fabs(b.y - a.y) < 1e-10f64 {
                                            0.0f64
                                        } else {
                                            clamp((lo - a.y) / (b.y - a.y), 0.0f64, 1.0f64)
                                        };
                                        let t1: f64 = if fabs(b.y - a.y) < 1e-10f64 {
                                            1.0f64
                                        } else {
                                            clamp((hi - a.y) / (b.y - a.y), 0.0f64, 1.0f64)
                                        };
                                        let x0: f64 = a.x + t0 * (b.x - a.x);
                                        let x1: f64 = a.x + t1 * (b.x - a.x);
                                        let mut x: i32 = cell_at(
                                            fmin(x0, x1) - 1e-07f64,
                                            (*f).box_.lo.x,
                                            (*f).dx,
                                            (*f).nx,
                                        );
                                        let right: i32 = cell_at(
                                            fmax(x0, x1) + 1e-07f64,
                                            (*f).box_.lo.x,
                                            (*f).dx,
                                            (*f).nx,
                                        );
                                        while x <= right {
                                            (*(*c).zones.offset((j * (*f).nx + x) as isize)) = 2u8;
                                            x += 1;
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
            k += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < (*f).ny {
            {
                let y: f64 = (*f).box_.lo.y + ((j as f64) + 0.5f64) * (*f).dy;
                let mut hits: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < (*c).count {
                        {
                            let e: CutEdge = *(*c).clip.offset(i as isize);
                            if ((e.a.y > y) as i32) != ((e.b.y > y) as i32) {
                                (*(*c).cuts.offset({
                                    let place = &raw mut hits;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) =
                                    e.a.x + ((y - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y);
                            }
                        }
                        i += 1;
                    }
                }
                qsort(
                    (*c).cuts as *mut c_void,
                    hits as usize,
                    size_of::<f64>(),
                    sort_cuts as *mut c_void,
                );
                let mut k: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < (*f).nx {
                        {
                            let x: f64 = (*f).box_.lo.x + ((i as f64) + 0.5f64) * (*f).dx;
                            while (k < hits && (*(*c).cuts.offset(k as isize)) <= x) {
                                k += 1;
                            }
                            if (k & 1) != 0 && (*(*c).zones.offset((j * (*f).nx + i) as isize)) == 0
                            {
                                (*(*c).zones.offset((j * (*f).nx + i) as isize)) = 1u8;
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    return true;
}

unsafe fn finish_piece(c: *mut Tracer) -> bool {
    let m: *mut ContourMap = (*c).map;
    let mut n: i32 = (*c).part;
    (*c).part = 0;
    if n < 2 {
        return true;
    }
    let mut target: i32 = n;
    let closed: bool = (dist(
        *(*c).piece.offset(0isize),
        *(*c).piece.offset((n - 1) as isize),
    ) < 1e-06f64);
    {
        let mut i: i32 = 0;
        while n >= 3 && i < (*c).passes {
            target = target * 2 - (closed as i32);
            i += 1;
        }
    }
    if (*m).n >= PATH_LIMIT || target > POINT_LIMIT - (*m).count {
        return false;
    }
    if (*m).n == (*m).capacity {
        (*m).capacity = if (*m).capacity != 0 {
            ((*m).capacity * 2)
        } else {
            64
        };
        (*m).paths = (resize(
            (*m).paths as *mut c_void,
            (((*m).capacity as usize) * size_of::<IsoLine>()),
        ) as *mut IsoLine);
    }
    while (*m).cap < (*m).count + target {
        (*m).cap = if (*m).cap != 0 { ((*m).cap * 2) } else { 1024 };
        (*m).points = (resize(
            (*m).points as *mut c_void,
            (((*m).cap as usize) * size_of::<V>()),
        ) as *mut V);
    }
    let out: *mut V = (*m).points.offset((*m).count as isize);
    if n >= 3 && (*c).passes != 0 {
        if (*c).allocated < target {
            (*c).allocated = target;
            (*c).smooth = (resize(
                (*c).smooth as *mut c_void,
                ((target as usize) * size_of::<V>()),
            ) as *mut V);
        }
        let mut current: *mut V = (*c).piece;
        {
            let mut i: i32 = 0;
            while i < (*c).passes {
                {
                    let next: *mut V = if (((*c).passes - i) % 2) != 0 {
                        out
                    } else {
                        (*c).smooth
                    };
                    let mut j: i32 = 0;
                    if !closed {
                        (*next.offset({
                            let place = &raw mut j;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = *current.offset(0isize);
                    }
                    {
                        let mut k: i32 = 1;
                        while k < n {
                            {
                                let a: V = *current.offset((k - 1) as isize);
                                let d: V = sub(*current.offset(k as isize), a);
                                (*next.offset({
                                    let place = &raw mut j;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = add(a, mul(d, 0.25f64));
                                (*next.offset({
                                    let place = &raw mut j;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = add(a, mul(d, 0.75f64));
                            }
                            k += 1;
                        }
                    }
                    (*next.offset(j as isize)) = if (closed as i32) != 0 {
                        (*next.offset(0isize))
                    } else {
                        (*current.offset((n - 1) as isize))
                    };
                    current = next;
                    n = j + 1;
                }
                i += 1;
            }
        }
    } else {
        memcpy(
            out as *mut c_void,
            (*c).piece as *mut c_void,
            ((n as usize) * size_of::<V>()),
        );
    }
    (*(*m).paths.offset({
        let place = &raw mut (*m).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = IsoLine {
        first: (*m).count,
        n: n,
        z: (*c).level,
        major: (*c).major,
    };
    (*m).count += n;
    return true;
}

unsafe fn add_segment(c: *mut Tracer, a: V, b: V) -> bool {
    if dist(a, b) < 1e-08f64 {
        return true;
    }
    if (*c).part != 0
        && dist(*(*c).piece.offset(((*c).part - 1) as isize), a) > 1e-05f64
        && !finish_piece(c)
    {
        return false;
    }
    if (*c).part + 2 > (*c).capacity {
        if (*c).capacity >= POINT_LIMIT {
            return false;
        }
        (*c).capacity = if (*c).capacity != 0 {
            ((*c).capacity * 2)
        } else {
            256
        };
        (*c).piece = (resize(
            (*c).piece as *mut c_void,
            (((*c).capacity as usize) * size_of::<V>()),
        ) as *mut V);
    }
    if (*c).part == 0 {
        (*(*c).piece.offset({
            let place = &raw mut (*c).part;
            let old = *place;
            *place += 1;
            old
        } as isize)) = a;
    }
    (*(*c).piece.offset({
        let place = &raw mut (*c).part;
        let old = *place;
        *place += 1;
        old
    } as isize)) = b;
    return true;
}

unsafe fn clipped(c: *mut Tracer, a: V, b: V) -> bool {
    let f: *mut TerrainField = (*c).f;
    let mid: V = mul(add(a, b), 0.5f64);
    let x: i32 = cell_at(mid.x, (*f).box_.lo.x, (*f).dx, (*f).nx);
    let y: i32 = cell_at(mid.y, (*f).box_.lo.y, (*f).dy, (*f).ny);
    let zone: i32 = *(*c).zones.offset((y * (*f).nx + x) as isize) as i32;
    if zone == 0 {
        return finish_piece(c);
    }
    if zone == 1 {
        return add_segment(c, a, b);
    }
    let d: V = sub(b, a);
    let mut n: i32 = 2;
    (*(*c).cuts.offset(0isize)) = 0.0f64;
    (*(*c).cuts.offset(1isize)) = 1.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*c).count {
            {
                let e: CutEdge = *(*c).clip.offset(i as isize);
                let g: V = sub(e.b, e.a);
                let h: V = sub(e.a, a);
                let den: f64 = cross(d, g);
                if fabs(den) < 1e-12f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(h, g) / den;
                let u: f64 = cross(h, d) / den;
                if t > 1e-09f64
                    && t < 1.0f64 - 1e-09f64
                    && u >= (-1e-09f64)
                    && u <= 1.0f64 + 1e-09f64
                {
                    (*(*c).cuts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = t;
                }
            }
            i += 1;
        }
    }
    if n > 2 {
        qsort(
            (*c).cuts as *mut c_void,
            n as usize,
            size_of::<f64>(),
            sort_cuts as *mut c_void,
        );
    }
    {
        let mut j: i32 = 1;
        'cycle2: while j < n {
            {
                let t: f64 = *(*c).cuts.offset((j - 1) as isize);
                let u: f64 = *(*c).cuts.offset(j as isize);
                if u - t < 1e-09f64 {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let q: V = add(a, mul(d, (t + u) * 0.5f64));
                let mut inside0: bool = false;
                {
                    let mut k: i32 = 0;
                    while k < (*c).count {
                        {
                            let e: CutEdge = *(*c).clip.offset(k as isize);
                            if (((e.a.y > q.y) as i32) != ((e.b.y > q.y) as i32)
                                && q.x
                                    < e.a.x + ((q.y - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y))
                            {
                                inside0 = !inside0;
                            }
                        }
                        k += 1;
                    }
                }
                if inside0 {
                    if !add_segment(c, add(a, mul(d, t)), add(a, mul(d, u))) {
                        return false;
                    }
                } else if !finish_piece(c) {
                    return false;
                }
            }
            j += 1;
        }
    }
    return true;
}

unsafe fn connect_edges(edges: *mut TraceEdge, a: i32, b: i32) {
    (*(&raw mut (*edges.offset(a as isize)).next as *mut i32).offset({
        let place = &raw mut (*edges.offset(a as isize)).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = b;
    (*(&raw mut (*edges.offset(b as isize)).next as *mut i32).offset({
        let place = &raw mut (*edges.offset(b as isize)).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = a;
}

unsafe fn crossing(c: *mut Tracer, edge: i32) -> V {
    let f: *mut TerrainField = (*c).f;
    let horizontal: i32 = (*f).nx * ((*f).ny + 1);
    let vertical: bool = edge >= horizontal;
    let e: i32 = if (vertical as i32) != 0 {
        (edge - horizontal)
    } else {
        edge
    };
    let w: i32 = (*f).nx + (vertical as i32);
    let i: i32 = e % w;
    let j: i32 = e / w;
    let k: i32 = j * ((*f).nx + 1) + i;
    let za: f64 = *(*f).z.offset(k as isize);
    let zb: f64 = *(*f).z.offset(
        (k + (if (vertical as i32) != 0 {
            ((*f).nx + 1)
        } else {
            1
        })) as isize,
    );
    let t: f64 = if za == zb {
        0.5f64
    } else {
        clamp(((*c).level - za) / (zb - za), 0.0f64, 1.0f64)
    };
    return add(
        (*f).box_.lo,
        v(
            ((i as f64) + (if (vertical as i32) != 0 { 0.0f64 } else { t })) * (*f).dx,
            ((j as f64) + (if (vertical as i32) != 0 { t } else { 0.0f64 })) * (*f).dy,
        ),
    );
}

unsafe fn trace_level(c: *mut Tracer) -> bool {
    let f: *mut TerrainField = (*c).f;
    let edges: *mut TraceEdge = (*c).trace;
    memset(
        edges as *mut c_void,
        0,
        (((*c).edges as usize) * size_of::<TraceEdge>()),
    );
    let w: i32 = (*f).nx + 1;
    let vertical: i32 = (*f).nx * ((*f).ny + 1);
    {
        let mut j: i32 = 0;
        while j < (*f).ny {
            {
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < (*f).nx {
                        {
                            let z: *mut f64 = (*f).z.offset((j * w) as isize).offset(i as isize);
                            let mask: i32 = ((((((*z.offset(0isize)) >= (*c).level) as i32)
                                | ((((*z.offset(1isize)) >= (*c).level) as i32) << 1))
                                | ((((*z.offset((w + 1) as isize)) >= (*c).level) as i32) << 2))
                                | ((((*z.offset(w as isize)) >= (*c).level) as i32) << 3));
                            if mask == 0 || mask == 15 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let bottom: i32 = j * (*f).nx + i;
                            let top: i32 = bottom + (*f).nx;
                            let left: i32 = vertical + j * w + i;
                            let right: i32 = left + 1;
                            'cases3: {
                                match mask {
                                    1 | 14 => {
                                        connect_edges(edges, left, bottom);
                                    }
                                    2 | 13 => {
                                        connect_edges(edges, bottom, right);
                                    }
                                    3 | 12 => {
                                        connect_edges(edges, left, right);
                                    }
                                    4 | 11 => {
                                        connect_edges(edges, right, top);
                                    }
                                    6 | 9 => {
                                        connect_edges(edges, bottom, top);
                                    }
                                    7 | 8 => {
                                        connect_edges(edges, left, top);
                                    }
                                    5 | 10 => {
                                        if ((mask == 5) as i32)
                                            == ((((*z.offset(0isize))
                                                + (*z.offset(1isize))
                                                + (*z.offset(w as isize))
                                                + (*z.offset((w + 1) as isize)))
                                                * 0.25f64
                                                >= (*c).level)
                                                as i32)
                                        {
                                            connect_edges(edges, left, top);
                                            connect_edges(edges, bottom, right);
                                        } else {
                                            connect_edges(edges, left, bottom);
                                            connect_edges(edges, right, top);
                                        }
                                    }
                                    _ => {}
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
    {
        let mut degree: i32 = 1;
        while degree <= 2 {
            {
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < (*c).edges {
                        {
                            if (*edges.offset(i as isize)).n != degree {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let mut prev: i32 = -1i32;
                            let mut id0: i32 = i;
                            let mut a: V = crossing(c, id0);
                            'cycle6: while (*edges.offset(id0 as isize)).n != 0 {
                                let edge: *mut TraceEdge = edges.offset(id0 as isize);
                                (*edge).n = 0;
                                let next: i32 = if (*(&raw mut (*edge).next as *mut i32)
                                    .offset(0isize))
                                    != prev
                                {
                                    (*(&raw mut (*edge).next as *mut i32).offset(0isize))
                                } else {
                                    (*(&raw mut (*edge).next as *mut i32).offset(1isize))
                                };
                                let b: V = crossing(c, next);
                                if !clipped(c, a, b) {
                                    return false;
                                }
                                prev = id0;
                                id0 = next;
                                a = b;
                                if id0 == i || (*edges.offset(id0 as isize)).n == 1 {
                                    (*edges.offset(id0 as isize)).n = 0;
                                    break 'cycle6;
                                }
                            }
                            if !finish_piece(c) {
                                return false;
                            }
                        }
                        i += 1;
                    }
                }
            }
            degree += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_contours(
    f: *mut TerrainField,
    terrain: *mut Json,
    u: i32,
    visit: *mut c_void,
    context: *mut c_void,
) -> i32 {
    if f.is_null()
        || visit.is_null()
        || (*f).nx < 1
        || (*f).ny < 1
        || (*f).nx > 250
        || (*f).ny > 250
        || (*f).high - (*f).low < 1e-09f64
    {
        return 0;
    }
    let base: f64 = contour_interval(terrain, u);
    let offset: f64 = clamp(
        num(terrain, c"contourOffset".as_ptr().cast_mut()),
        -10000000.0f64,
        10000000.0f64,
    );
    let primary: i32 = clamp(
        round(number(
            terrain,
            c"primaryEvery".as_ptr().cast_mut(),
            (if u >= MM { 4 } else { 5 }) as f64,
        )),
        1.0f64,
        1000.0f64,
    ) as i32;
    let passes: i32 = clamp(
        round(number(
            terrain,
            c"contourSmoothing".as_ptr().cast_mut(),
            1.0f64,
        )),
        0.0f64,
        6.0f64,
    ) as i32;
    let mut map: *mut ContourMap = (*f).contours;
    if map.is_null()
        || base != (*map).base
        || offset != (*map).offset
        || passes != (*map).passes
        || primary != (*map).primary
    {
        if map.is_null() {
            (*f).contours = {
                let value =
                    (resize(null_mut::<c_void>(), size_of::<ContourMap>()) as *mut ContourMap);
                map = value;
                value
            };
            (*map) = zeroed::<ContourMap>();
        }
        (*map).base = base;
        (*map).offset = offset;
        (*map).passes = passes;
        (*map).primary = primary;
        (*map).n = {
            let value = 0;
            (*map).count = value;
            value
        };
        let mut c: Tracer = Tracer {
            f: f,
            map: map,
            passes: passes,
            ..zeroed()
        };
        if !clip_setup(&raw mut c) {
            return 0;
        }
        c.edges = (*f).nx * ((*f).ny + 1) + (*f).ny * ((*f).nx + 1);
        c.trace = (resize(
            null_mut::<c_void>(),
            ((c.edges as usize) * size_of::<TraceEdge>()),
        ) as *mut TraceEdge);
        let mut step: f64 = base;
        while ((*f).high - (*f).low) / step > 250.0f64 {
            step *= 2.0f64;
        }
        {
            let mut attempt: i32 = 0;
            'cycle2: while attempt < 20 {
                {
                    c.part = {
                        let value = {
                            let value = 0;
                            (*map).count = value;
                            value
                        };
                        (*map).n = value;
                        value
                    };
                    let first: f64 = ceil(((*f).low - offset) / step - 1e-09f64);
                    let last: f64 = floor(((*f).high - offset) / step + 1e-09f64);
                    let mut complete: bool = true;
                    {
                        let mut k: f64 = first;
                        'cycle3: while k <= last {
                            {
                                c.level = offset + k * step;
                                c.major = fmod(round((k * step) / base), primary as f64) == 0.0f64;
                                if !trace_level(&raw mut c) {
                                    complete = false;
                                    break 'cycle3;
                                }
                            }
                            k += 1.0;
                        }
                    }
                    if complete {
                        break 'cycle2;
                    }
                    (*map).n = {
                        let value = 0;
                        (*map).count = value;
                        value
                    };
                    if c.passes != 0 {
                        c.passes -= 1;
                    } else {
                        step *= 2.0f64;
                    }
                }
                attempt += 1;
            }
        }
        free(c.trace as *mut c_void);
        free(c.clip as *mut c_void);
        free(c.cuts as *mut c_void);
        free(c.zones as *mut c_void);
        free(c.piece as *mut c_void);
        free(c.smooth as *mut c_void);
    }
    {
        let mut i: i32 = 0;
        while i < (*map).n {
            {
                let line: IsoLine = *(*map).paths.offset(i as isize);
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut V, i32, f64, bool)>(
                    visit,
                )(
                    context,
                    (*map).points.offset(line.first as isize),
                    line.n,
                    line.z,
                    line.major,
                );
            }
            i += 1;
        }
    }
    return (*map).n;
}
