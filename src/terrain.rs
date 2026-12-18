use crate::*;
const MAX_SAMPLES: i32 = 320;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct TerrainBand {
    pub next: *mut TerrainBand,
    pub id: *mut i8,
    pub points: *mut V,
    pub count: i32,
    pub n: i32,
    pub ds: f64,
    pub z: *mut f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Sample {
    pub p: V,
    pub z: f64,
    pub t: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Surface {
    pub sample: [Sample; 320],
    pub n: i32,
    pub center: V,
    pub axis: V,
    pub scale: f64,
    pub weights: [f64; 323],
    pub line: bool,
    pub spline: bool,
}
#[no_mangle]
pub unsafe extern "C" fn site_floor(p: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                return at(levels, i);
            }
            i += 1;
        }
    }
    return at(levels, 0);
}

#[no_mangle]
pub unsafe extern "C" fn site_building_bounds(p: *mut Json) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    let homes: *mut Json = site_footprints(p);
    {
        let mut i: i32 = 0;
        while i < count(homes) {
            {
                let ring: *mut Json = at(homes, i);
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        include(&raw mut b, xy(at(ring, j)));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(homes);
    if b.valid {
        return b;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), id(site_floor(p))) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                include(&raw mut b, pt(w, c"a".as_ptr().cast_mut()));
                include(&raw mut b, pt(w, c"b".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    return b;
}

unsafe fn auto_perimeter(p: *mut Json, mut b: Bounds) -> Bounds {
    if b.valid {
        b.lo = sub(b.lo, v(300.0f64, 300.0f64));
        b.hi = add(b.hi, v(300.0f64, 300.0f64));
    }
    let mut sets: [*mut i8; 4] = [
        c"paved".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let all: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    while i < count(all) {
                        {
                            let item: *mut Json = at(all, i);
                            let pts: *mut Json = get(item, c"pts".as_ptr().cast_mut());
                            let m: f64 = 60.0f64
                                + (if (is(
                                    item,
                                    c"shape".as_ptr().cast_mut(),
                                    c"line".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    (num(item, c"width".as_ptr().cast_mut()) * 0.5f64)
                                } else {
                                    0.0f64
                                });
                            {
                                let mut j: i32 = 0;
                                while j < count(pts) {
                                    {
                                        let q: V = xy(at(pts, j));
                                        include(&raw mut b, sub(q, v(m, m)));
                                        include(&raw mut b, add(q, v(m, m)));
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
    let center: V = mul(add(b.lo, b.hi), 0.5f64);
    let mut size: V = sub(b.hi, b.lo);
    let wide0: bool = size.x >= size.y;
    size.x = ceil(
        fmax(
            size.x,
            (if (wide0 as i32) != 0 { 1200 } else { 600 }) as f64,
        ) / 12.0f64,
    ) * 12.0f64;
    size.y = ceil(
        fmax(
            size.y,
            (if (wide0 as i32) != 0 { 600 } else { 1200 }) as f64,
        ) / 12.0f64,
    ) * 12.0f64;
    let mut lo: V = sub(center, mul(size, 0.5f64));
    lo = v(
        floor(lo.x / 12.0f64 + 0.5f64) * 12.0f64,
        floor(lo.y / 12.0f64 + 0.5f64) * 12.0f64,
    );
    if b.valid {
        if lo.x > b.lo.x {
            lo.x -= 12.0f64;
        }
        if lo.y > b.lo.y {
            lo.y -= 12.0f64;
        }
        if lo.x + size.x < b.hi.x {
            size.x += 12.0f64;
        }
        if lo.y + size.y < b.hi.y {
            size.y += 12.0f64;
        }
    }
    b.lo = lo;
    b.hi = add(lo, size);
    b.valid = true;
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn site_bounds(p: *mut Json) -> Bounds {
    if flag(
        get(p, c"terrain".as_ptr().cast_mut()),
        c"cleared".as_ptr().cast_mut(),
    ) {
        return zeroed::<Bounds>();
    }
    return site_perimeter_bounds(p);
}

#[no_mangle]
pub unsafe extern "C" fn site_perimeter_bounds(p: *mut Json) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    let terrain: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let a: *mut Json = get(terrain, c"perimeter".as_ptr().cast_mut());
    if terrain.is_null() || (*terrain).kind != OBJECT {
        return b;
    }
    if count(a) < 3 {
        return auto_perimeter(p, site_building_bounds(p));
    }
    {
        let mut i: i32 = 0;
        while i < count(a) {
            include(&raw mut b, xy(at(a, i)));
            i += 1;
        }
    }
    return b;
}

unsafe fn box_ring(b: Bounds) -> *mut Json {
    let a: *mut Json = node(ARRAY);
    push(a, point(b.lo));
    push(a, point(v(b.hi.x, b.lo.y)));
    push(a, point(b.hi));
    push(a, point(v(b.lo.x, b.hi.y)));
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn fit_terrain(p: *mut Json) -> bool {
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let per: *mut Json = get(t, c"perimeter".as_ptr().cast_mut());
    if count(per) < 3 {
        return false;
    }
    let b: Bounds = site_building_bounds(p);
    if !b.valid {
        return false;
    }
    let mut c: [V; 4] = [b.lo, b.hi, v(b.lo.x, b.hi.y), v(b.hi.x, b.lo.y)];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 4]>() / size_of::<V>()) as i32)) {
            if (!in_outline(per, *(&raw mut c as *mut V).offset(i as isize))
                && site_project(
                    per,
                    true,
                    *(&raw mut c as *mut V).offset(i as isize),
                    null_mut::<f64>(),
                    null_mut::<V>(),
                    null_mut::<i32>(),
                ) > 0.0001f64)
            {
                let mut grown: Bounds = auto_perimeter(null_mut::<Json>(), b);
                {
                    let mut j: i32 = 0;
                    while j < count(per) {
                        include(&raw mut grown, xy(at(per, j)));
                        j += 1;
                    }
                }
                put(t, c"perimeter".as_ptr().cast_mut(), box_ring(grown));
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn sample_at(s: *mut Surface, p: V, z: f64) {
    if (*s).n >= MAX_SAMPLES
        || fabs(p.x) > 10000000.0f64
        || fabs(p.y) > 10000000.0f64
        || fabs(z) > 10000000.0f64
    {
        return;
    }
    (*(&raw mut (*s).sample as *mut Sample).offset({
        let place = &raw mut (*s).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Sample {
        p: p,
        z: z,
        t: 0.0f64,
    };
}

unsafe fn basis(d: V) -> f64 {
    let r2: f64 = dot(d, d);
    return if r2 > 1e-20f64 {
        (0.5f64 * r2 * log(r2))
    } else {
        0.0f64
    };
}

unsafe extern "C" fn order_sample(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Sample)).t - (*(b as *mut Sample)).t;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn solve(a: *mut f64, b: *mut f64, n: i32) -> bool {
    {
        let mut k: i32 = 0;
        while k < n {
            {
                let mut i: i32 = k;
                {
                    let mut j: i32 = k + 1;
                    while j < n {
                        if fabs(*a.offset((j * n + k) as isize))
                            > fabs(*a.offset((i * n + k) as isize))
                        {
                            i = j;
                        }
                        j += 1;
                    }
                }
                if (fabs(*a.offset((i * n + k) as isize)) < 1e-12f64) {
                    return false;
                }
                {
                    let mut j: i32 = k;
                    while j < n {
                        {
                            let tmp: f64 = *a.offset((i * n + j) as isize);
                            (*a.offset((i * n + j) as isize)) = *a.offset((k * n + j) as isize);
                            (*a.offset((k * n + j) as isize)) = tmp;
                        }
                        j += 1;
                    }
                }
                let tmp: f64 = *b.offset(i as isize);
                (*b.offset(i as isize)) = *b.offset(k as isize);
                (*b.offset(k as isize)) = tmp;
                {
                    let mut j: i32 = k + 1;
                    while j < n {
                        {
                            let coeff: f64 = (*a.offset((j * n + k) as isize))
                                / (*a.offset((k * n + k) as isize));
                            {
                                let mut t: i32 = k;
                                while t < n {
                                    *a.offset((j * n + t) as isize) -=
                                        coeff * (*a.offset((k * n + t) as isize));
                                    t += 1;
                                }
                            }
                            *b.offset(j as isize) -= coeff * (*b.offset(k as isize));
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    {
        let mut k: i32 = n - 1;
        while k >= 0 {
            {
                {
                    let mut j: i32 = k + 1;
                    while j < n {
                        *b.offset(k as isize) -=
                            (*a.offset((k * n + j) as isize)) * (*b.offset(j as isize));
                        j += 1;
                    }
                }
                *b.offset(k as isize) /= *a.offset((k * n + k) as isize);
            }
            k -= 1;
        }
    }
    return true;
}

/* Normalize the horizontal coordinates before solving the thin-plate spline.
Samples on a single survey line use linear interpolation along that line. */

unsafe fn fit_surface(s: *mut Surface) {
    let n: i32 = (*s).n;
    if n < 2 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            (*s).center = add(
                (*s).center,
                mul(
                    (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p,
                    1.0f64 / (n as f64),
                ),
            );
            i += 1;
        }
    }
    (*s).scale = 1.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let d: V = sub(
                    (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p,
                    (*s).center,
                );
                (*s).scale = fmax((*s).scale, fmax(fabs(d.x), fabs(d.y)));
            }
            i += 1;
        }
    }
    let mut xx: f64 = 0.0f64;
    let mut xy0: f64 = 0.0f64;
    let mut yy: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let q: V = mul(
                    sub(
                        (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p,
                        (*s).center,
                    ),
                    1.0f64 / (*s).scale,
                );
                (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p = q;
                xx += q.x * q.x;
                xy0 += q.x * q.y;
                yy += q.y * q.y;
            }
            i += 1;
        }
    }
    let mid: f64 = (xx + yy) / 2.0f64;
    let disc: f64 = hypot((xx - yy) / 2.0f64, xy0);
    if n == 2 || mid - disc < 1e-06f64 * (mid + disc) {
        (*s).line = true;
        (*s).axis = if fabs(xy0) > 1e-12f64 {
            unit(v((mid + disc) - yy, xy0))
        } else {
            (if yy > xx {
                v(0.0f64, 1.0f64)
            } else {
                v(1.0f64, 0.0f64)
            })
        };
        {
            let mut i: i32 = 0;
            while i < n {
                (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).t = dot(
                    (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p,
                    (*s).axis,
                );
                i += 1;
            }
        }
        qsort(
            (&raw mut (*s).sample as *mut Sample) as *mut c_void,
            n as usize,
            size_of::<Sample>(),
            order_sample as *mut c_void,
        );
        return;
    }
    let m: i32 = n + 3;
    let bytes: usize = ((m as usize) * (m as usize) * size_of::<f64>());
    let matrix: *mut f64 = (resize(null_mut::<c_void>(), bytes) as *mut f64);
    memset(matrix as *mut c_void, 0, bytes);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let q: V = (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p;
                {
                    let mut j: i32 = 0;
                    while j < n {
                        (*matrix.offset((i * m + j) as isize)) = basis(sub(
                            q,
                            (*(&raw mut (*s).sample as *mut Sample).offset(j as isize)).p,
                        ));
                        j += 1;
                    }
                }
                *matrix.offset((i * m + i) as isize) += 1e-10f64;
                (*matrix.offset((i * m + n) as isize)) = {
                    let value = 1.0f64;
                    (*matrix.offset((n * m + i) as isize)) = value;
                    value
                };
                (*matrix.offset((i * m + n + 1) as isize)) = {
                    let value = q.x;
                    (*matrix.offset(((n + 1) * m + i) as isize)) = value;
                    value
                };
                (*matrix.offset((i * m + n + 2) as isize)) = {
                    let value = q.y;
                    (*matrix.offset(((n + 2) * m + i) as isize)) = value;
                    value
                };
                (*(&raw mut (*s).weights as *mut f64).offset(i as isize)) =
                    (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).z;
            }
            i += 1;
        }
    }
    (*s).spline = solve(matrix, &raw mut (*s).weights as *mut f64, m);
    free(matrix as *mut c_void);
}

unsafe fn spline_value(s: *mut Surface, p: V) -> f64 {
    let n: i32 = (*s).n;
    if n == 0 {
        return 0.0f64;
    }
    if n == 1 {
        return (*(&raw mut (*s).sample as *mut Sample).offset(0isize)).z;
    }
    let q: V = mul(sub(p, (*s).center), 1.0f64 / (*s).scale);
    if (*s).line {
        let t: f64 = dot(q, (*s).axis);
        if (t <= (*(&raw mut (*s).sample as *mut Sample).offset(0isize)).t) {
            return (*(&raw mut (*s).sample as *mut Sample).offset(0isize)).z;
        }
        {
            let mut i: i32 = 1;
            while i < n {
                {
                    let a: Sample = *(&raw mut (*s).sample as *mut Sample).offset((i - 1) as isize);
                    let b: Sample = *(&raw mut (*s).sample as *mut Sample).offset(i as isize);
                    if t <= b.t {
                        return a.z + ((b.z - a.z) * (t - a.t)) / fmax(1e-12f64, b.t - a.t);
                    }
                }
                i += 1;
            }
        }
        return (*(&raw mut (*s).sample as *mut Sample).offset((n - 1) as isize)).z;
    }
    let w: *mut f64 = &raw mut (*s).weights as *mut f64;
    let mut z: f64 = 0.0f64;
    let mut den: f64 = 0.0f64;
    if (*s).spline {
        z = (*w.offset(n as isize))
            + (*w.offset((n + 1) as isize)) * q.x
            + (*w.offset((n + 2) as isize)) * q.y;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let d: V = sub(
                    q,
                    (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).p,
                );
                if (*s).spline {
                    z += (*w.offset(i as isize)) * basis(d);
                } else {
                    let k: f64 = 1.0f64 / fmax(1e-15f64, dot(d, d));
                    z += k * (*(&raw mut (*s).sample as *mut Sample).offset(i as isize)).z;
                    den += k;
                }
            }
            i += 1;
        }
    }
    return if ((*s).spline as i32) != 0 {
        z
    } else {
        (z / den)
    };
}

#[no_mangle]
pub unsafe extern "C" fn site_path(o: *mut Json, closed: bool) -> *mut Json {
    let src: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let mut a: *mut Json = if !src.is_null() && (*src).kind == ARRAY {
        copy(src)
    } else {
        node(ARRAY)
    };
    if !flag(o, c"spline".as_ptr().cast_mut()) || count(a) < 3 {
        return a;
    }
    {
        let mut i: i32 = 0;
        while i < 3 && count(a) <= 2048 {
            {
                let b: *mut Json = node(ARRAY);
                if !closed {
                    push(b, copy(at(a, 0)));
                }
                let n: i32 = count(a);
                {
                    let mut j: i32 = 0;
                    while (j < n - (if (closed as i32) != 0 { 0 } else { 1 })) {
                        {
                            let p: V = xy(at(a, j));
                            let q: V = xy(at(a, (j + 1) % n));
                            push(b, point(add(mul(p, 0.75f64), mul(q, 0.25f64))));
                            push(b, point(add(mul(p, 0.25f64), mul(q, 0.75f64))));
                        }
                        j += 1;
                    }
                }
                if !closed {
                    push(b, copy(at(a, n - 1)));
                }
                drop(a);
                a = b;
            }
            i += 1;
        }
    }
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn site_path_length(pts: *mut Json, closed: bool) -> f64 {
    let mut s: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while (i < count(pts) + (if (closed as i32) != 0 { 1 } else { 0 })) {
            s += dist(xy(at(pts, i - 1)), xy(at(pts, i % count(pts))));
            i += 1;
        }
    }
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn site_path_at(pts: *mut Json, closed: bool, mut s: f64, dir: *mut V) -> V {
    let n: i32 = count(pts) + (if (closed as i32) != 0 { 1 } else { 0 });
    if !dir.is_null() {
        (*dir) = v(1.0f64, 0.0f64);
    }
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let a: V = xy(at(pts, i - 1));
                let d: V = sub(xy(at(pts, i % count(pts))), a);
                let len: f64 = length(d);
                if s <= len || i + 1 == n {
                    let u: V = unit(d);
                    if !dir.is_null() {
                        (*dir) = u;
                    }
                    return add(a, mul(u, clamp(s, 0.0f64, len)));
                }
                s -= len;
            }
            i += 1;
        }
    }
    return xy(at(pts, 0));
}

#[no_mangle]
pub unsafe extern "C" fn site_project(
    pts: *mut Json,
    closed: bool,
    p: V,
    s: *mut f64,
    on: *mut V,
    seg: *mut i32,
) -> f64 {
    let mut best: f64 = f64::INFINITY;
    let mut acc: f64 = 0.0f64;
    if !s.is_null() {
        (*s) = 0.0f64;
    }
    if !on.is_null() {
        (*on) = xy(at(pts, 0));
    }
    if !seg.is_null() {
        (*seg) = -1i32;
    }
    {
        let mut i: i32 = 1;
        while (i < count(pts) + (if (closed as i32) != 0 { 1 } else { 0 })) {
            {
                let a: V = xy(at(pts, i - 1));
                let b: V = xy(at(pts, i % count(pts)));
                let q: V = closest(p, a, b);
                let delta: V = sub(p, q);
                let d: f64 = dot(delta, delta);
                if d < best {
                    best = d;
                    if !s.is_null() {
                        (*s) = acc + dist(a, q);
                    }
                    if !on.is_null() {
                        (*on) = q;
                    }
                    if !seg.is_null() {
                        (*seg) = i - 1;
                    }
                }
                if !s.is_null() {
                    acc += dist(a, b);
                }
            }
            i += 1;
        }
    }
    return sqrt(best);
}

unsafe fn grid_point(f: *mut TerrainField, index: i32) -> V {
    return add(
        (*f).box_.lo,
        v(
            (*f).dx * ((index % ((*f).nx + 1)) as f64),
            (*f).dy * ((index / ((*f).nx + 1)) as f64),
        ),
    );
}

unsafe fn grid_index(f: *mut TerrainField, p: V) -> i32 {
    let rel: V = sub(p, (*f).box_.lo);
    return (clamp(round(rel.x / (*f).dx), 0.0f64, (*f).nx as f64) as i32)
        + ((*f).nx + 1) * (clamp(round(rel.y / (*f).dy), 0.0f64, (*f).ny as f64) as i32);
}

unsafe fn nodes(f: *mut TerrainField) -> i32 {
    return ((*f).nx + 1) * ((*f).ny + 1);
}

unsafe fn smooth(mut x: f64) -> f64 {
    x = clamp(x, 0.0f64, 1.0f64);
    return x * x * (3.0f64 - 2.0f64 * x);
}

#[no_mangle]
pub unsafe extern "C" fn terrain_value(f: *mut TerrainField, at0: V) -> f64 {
    if f.is_null() {
        return 0.0f64;
    }
    let rel: V = sub(at0, (*f).box_.lo);
    let mut x: f64 = clamp(rel.x / (*f).dx, 0.0f64, (*f).nx as f64);
    let mut y: f64 = clamp(rel.y / (*f).dy, 0.0f64, (*f).ny as f64);
    let i: i32 = if x >= ((*f).nx as f64) {
        ((*f).nx - 1)
    } else {
        (x as i32)
    };
    let j: i32 = if y >= ((*f).ny as f64) {
        ((*f).ny - 1)
    } else {
        (y as i32)
    };
    let row: *mut f64 = (*f)
        .z
        .offset((j * ((*f).nx + 1)) as isize)
        .offset(i as isize);
    let next: *mut f64 = row.offset((*f).nx as isize).offset(1isize);
    x -= i as f64;
    y -= j as f64;
    return ((*row.offset(0isize)) * (1.0f64 - x) + (*row.offset(1isize)) * x) * (1.0f64 - y)
        + ((*next.offset(0isize)) * (1.0f64 - x) + (*next.offset(1isize)) * x) * y;
}

#[no_mangle]
pub unsafe extern "C" fn site_height(f: *mut TerrainField, at0: V, fallback: f64) -> f64 {
    return if !f.is_null() {
        ((terrain_value(f, at0) + (*f).grade) - (*f).datum)
    } else {
        fallback
    };
}

#[no_mangle]
pub unsafe extern "C" fn landscape_height(f: *mut TerrainField, mut q: V, grade: f64) -> f64 {
    if !f.is_null() && count((*f).perimeter) >= 3 && !in_outline((*f).perimeter, q) {
        let mut on: V = zeroed::<V>();
        let d: f64 = site_project(
            (*f).perimeter,
            true,
            q,
            null_mut::<f64>(),
            &raw mut on,
            null_mut::<i32>(),
        );
        if d > 1e-07f64 {
            q = add(on, mul(sub(on, q), 0.5f64 / d));
        }
    }
    return site_height(f, q, grade) - 0.6f64;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_bottom(f: *mut TerrainField, t: *mut Json) -> f64 {
    return ((*f).low + (*f).grade)
        - (*f).datum
        - 0.6f64
        - number(t, c"skirt".as_ptr().cast_mut(), 24.0f64)
        - 1.0f64;
}

unsafe fn band_z(band: *mut TerrainBand, s: f64) -> f64 {
    let t: f64 = clamp(s / (*band).ds, 0.0f64, (*band).n as f64);
    let k: i32 = if t >= ((*band).n as f64) {
        ((*band).n - 1)
    } else {
        (t as i32)
    };
    return (*(*band).z.offset(k as isize))
        + ((*(*band).z.offset((k + 1) as isize)) - (*(*band).z.offset(k as isize)))
            * (t - (k as f64));
}

#[no_mangle]
pub unsafe extern "C" fn paving_height(
    field: *mut TerrainField,
    paved: *mut Json,
    pos: V,
    grade: f64,
) -> f64 {
    let raise: f64 = number(paved, c"raise".as_ptr().cast_mut(), 1.0f64);
    if !field.is_null()
        && (is(
            paved,
            c"shape".as_ptr().cast_mut(),
            c"line".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        {
            let mut b: *mut TerrainBand = (*field).bands;
            'cycle1: while !b.is_null() {
                {
                    if !(strcmp(id(paved), (*b).id) == 0) {
                        {
                            b = (*b).next;
                            continue 'cycle1;
                        }
                    }
                    let mut best: f64 = f64::INFINITY;
                    let mut before: f64 = 0.0f64;
                    let mut nearest: f64 = 0.0f64;
                    {
                        let mut i: i32 = 1;
                        while i < (*b).count {
                            {
                                let a: V = *(*b).points.offset((i - 1) as isize);
                                let end: V = *(*b).points.offset(i as isize);
                                let q: V = closest(pos, a, end);
                                let d: V = sub(q, pos);
                                let distance: f64 = dot(d, d);
                                if distance < best {
                                    best = distance;
                                    nearest = before + dist(a, q);
                                }
                                before += dist(a, end);
                            }
                            i += 1;
                        }
                    }
                    return (((*field).grade + band_z(b, nearest)) - (*field).datum - 0.6f64)
                        + raise;
                }
                b = (*b).next;
            }
        }
    }
    return landscape_height(field, pos, grade) + raise;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_inside(f: *mut TerrainField, at0: V) -> bool {
    if f.is_null() {
        return false;
    }
    let mut yes: bool = false;
    {
        let mut i: i32 = 0;
        while i < count((*f).rings) {
            if in_outline(at((*f).rings, i), at0) {
                yes = !yes;
            }
            i += 1;
        }
    }
    return yes;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_free(field: *mut TerrainField) {
    if field.is_null() || {
        let place = &raw mut (*field).refs;
        *place -= 1;
        *place
    } > 0
    {
        return;
    }
    while !(*field).bands.is_null() {
        let b: *mut TerrainBand = (*field).bands;
        (*field).bands = (*b).next;
        free((*b).points as *mut c_void);
        free((*b).id as *mut c_void);
        free((*b).z as *mut c_void);
        free(b as *mut c_void);
    }
    drop((*field).perimeter);
    free_contours((*field).contours);
    drop((*field).rings);
    free((*field).z as *mut c_void);
    free(field as *mut c_void);
}

unsafe extern "C" fn number_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

// Readings in the same one-inch cell contribute equally. The first
// location is retained even when several repeated survey lines cross.

unsafe fn merge_samples(pts: *mut Sample, n: i32) -> i32 {
    if n < 2 {
        return n;
    }
    let mut cap: i32 = 8;
    while cap < 2 * n {
        cap *= 2;
    }
    let table: *mut i32 =
        (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<i32>())) as *mut i32);
    memset(table as *mut c_void, 0, ((cap as usize) * size_of::<i32>()));
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let p: V = (*pts.offset(i as isize)).p;
                if (!(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    (p.x + p.y + (*pts.offset(i as isize)).z) as f64,
                ) <= 0)
                    || fabs(p.x) > 10000000.0f64
                    || fabs(p.y) > 10000000.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let x: i32 = floor(p.x + 0.5f64) as i32;
                let y: i32 = floor(p.y + 0.5f64) as i32;
                let mask: u32 = (cap as u32) - 1u32;
                let mut k: u32 = (((x as u32) * 73856093u32) ^ ((y as u32) * 19349663u32)) & mask;
                'cycle3: while (*table.offset(k as isize)) != 0 {
                    let s: *mut Sample = pts.offset(((*table.offset(k as isize)) - 1) as isize);
                    if floor((*s).p.x + 0.5f64) == (x as f64)
                        && floor((*s).p.y + 0.5f64) == (y as f64)
                    {
                        (*s).t += 1.0;
                        (*s).z += ((*pts.offset(i as isize)).z - (*s).z) / (*s).t;
                        break 'cycle3;
                    }
                    k = (k + 1u32) & mask;
                }
                if (*table.offset(k as isize)) == 0 {
                    (*pts.offset(used as isize)) = *pts.offset(i as isize);
                    (*pts.offset(used as isize)).t = 1.0f64;
                    (*table.offset(k as isize)) = {
                        let place = &raw mut used;
                        *place += 1;
                        *place
                    };
                }
            }
            i += 1;
        }
    }
    free(table as *mut c_void);
    return used;
}

/* Survey samples are capped separately for smooth and linear interpolation.
Subsample the entire survey when either budget is exceeded. */

unsafe fn collect_samples(t: *mut Json, samples: *mut Sample, max: i32) -> i32 {
    let points: *mut Json = get(t, c"points".as_ptr().cast_mut());
    let lines: *mut Json = get(t, c"lines".as_ptr().cast_mut());
    let mut point_limit: i32 = max;
    if count(lines) != 0 {
        point_limit -= fmin(
            (max / 4) as f64,
            fmax(8.0f64, (count(lines) as f64) * 2.0f64),
        ) as i32;
    }
    let mut n: i32 = 0;
    let used: i32 = if count(points) < point_limit {
        count(points)
    } else {
        point_limit
    };
    {
        let mut i: i32 = 0;
        while i < used {
            {
                let index: i32 = if used == count(points) {
                    i
                } else {
                    (round((((count(points) as f64) - 1.0f64) * (i as f64)) / ((used - 1) as f64))
                        as i32)
                };
                let obj: *mut Json = at(points, index);
                let p: V = pt(obj, c"p".as_ptr().cast_mut());
                let z: f64 = num(obj, c"z".as_ptr().cast_mut());
                if fabs(p.x) <= 10000000.0f64
                    && fabs(p.y) <= 10000000.0f64
                    && fabs(z) <= 10000000.0f64
                {
                    (*samples.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Sample {
                        p: p,
                        z: z,
                        ..zeroed()
                    };
                }
            }
            i += 1;
        }
    }
    if n == max || count(lines) == 0 {
        return merge_samples(samples, n);
    }
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
                let line: *mut Json = site_path(o, closed);
                total += site_path_length(line, closed);
                drop(line);
            }
            i += 1;
        }
    }
    let spacing: f64 = fmax(24.0f64, total / fmax(8.0f64, (max - n) as f64));
    let cap: i32 = 2 * max + 2 * count(lines) + 16;
    let mut m: i32 = 0;
    let line: *mut Sample =
        (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<Sample>())) as *mut Sample);
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
                let pts: *mut Json = site_path(o, closed);
                let z: f64 = num(o, c"z".as_ptr().cast_mut());
                let mut d: f64 = spacing;
                if count(pts) == 0 || m >= cap {
                    drop(pts);
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                (*line.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Sample {
                    p: xy(at(pts, 0)),
                    z: z,
                    ..zeroed()
                };
                {
                    let mut j: i32 = 1;
                    'cycle4: while (j < count(pts) + (if (closed as i32) != 0 { 1 } else { 0 })) {
                        {
                            let a: V = xy(at(pts, j - 1));
                            let b: V = xy(at(pts, j % count(pts)));
                            let delta: V = sub(b, a);
                            let len: f64 = length(delta);
                            if len < 1e-06f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            while d < len - 1e-06f64 && m < cap {
                                (*line.offset({
                                    let place = &raw mut m;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = Sample {
                                    p: add(a, mul(delta, d / len)),
                                    z: z,
                                    ..zeroed()
                                };
                                d += spacing;
                            }
                            d -= len;
                        }
                        j += 1;
                    }
                }
                if !closed && m < cap {
                    (*line.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Sample {
                        p: xy(at(pts, count(pts) - 1)),
                        z: z,
                        ..zeroed()
                    };
                }
                drop(pts);
            }
            i += 1;
        }
    }
    let mut rem: i32 = max - n;
    if rem > m {
        rem = m;
    }
    {
        let mut i: i32 = 0;
        while i < rem {
            (*samples.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *line.offset((((i as usize) * (m as usize)) / (rem as usize)) as isize);
            i += 1;
        }
    }
    free(line as *mut c_void);
    return merge_samples(samples, n);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SurveyTriangle {
    pub i: [i32; 3],
    pub c: V,
    pub r2: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Pair {
    pub a: i32,
    pub b: i32,
}
unsafe fn circle_fit(t: *mut SurveyTriangle, pts: *mut Sample, i: i32, j: i32, k: i32) -> bool {
    let a: V = (*pts.offset(i as isize)).p;
    let b: V = sub((*pts.offset(j as isize)).p, a);
    let c: V = sub((*pts.offset(k as isize)).p, a);
    let twice: f64 = 2.0f64 * cross(b, c);
    if fabs(twice) < 1e-10f64 {
        return false;
    }
    let delta: V = mul(
        sub(mul(perp(b), dot(c, c)), mul(perp(c), dot(b, b))),
        1.0f64 / twice,
    );
    (*t) = SurveyTriangle {
        i: [i, j, k],
        c: add(a, delta),
        r2: dot(delta, delta),
    };
    return true;
}

unsafe extern "C" fn pair_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Pair = a as *mut Pair;
    let y: *mut Pair = b as *mut Pair;
    return if (*x).a != (*y).a {
        ((*x).a - (*y).a)
    } else {
        ((*x).b - (*y).b)
    };
}

unsafe fn unique_edges(edges: *mut Pair, n: i32) -> i32 {
    if n > 3 {
        qsort(
            edges as *mut c_void,
            n as usize,
            size_of::<Pair>(),
            pair_order as *mut c_void,
        );
    }
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            let mut j: i32 = i + 1;
            while (j < n
                && pair_order(
                    edges.offset(i as isize) as *mut c_void,
                    edges.offset(j as isize) as *mut c_void,
                ) == 0)
            {
                j += 1;
            }
            if ((j - i) & 1) != 0 {
                (*edges.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *edges.offset(i as isize);
            }
            i = j;
        }
    }
    return m;
}

unsafe fn tri_edges(edges: *mut Pair, mut t: SurveyTriangle) {
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let a: i32 = *(&raw mut t.i as *mut i32).offset(i as isize);
                let b: i32 = *(&raw mut t.i as *mut i32).offset(((i + 1) % 3) as isize);
                (*edges.offset(i as isize)) = if a < b {
                    Pair { a: a, b: b }
                } else {
                    Pair { a: b, b: a }
                };
            }
            i += 1;
        }
    }
}

/* Rasterize each Delaunay triangle directly into the elevation grid.
Outside the survey hull, interpolate the closest boundary edge. */

unsafe fn linear_grid(
    f: *mut TerrainField,
    pts: *mut Sample,
    n: i32,
    fraction: f64,
    region: *mut i32,
    target: i32,
) {
    if n < 3 {
        return;
    }
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < n {
            include(&raw mut b, (*pts.offset(i as isize)).p);
            i += 1;
        }
    }
    let mid: V = mul(add(b.lo, b.hi), 0.5f64);
    let span: V = sub(b.hi, b.lo);
    let r: f64 = 30.0f64 * fmax(1.0f64, fmax(span.x, span.y));
    (*pts.offset(n as isize)).p = add(mid, v(-r, -r));
    (*pts.offset((n + 1) as isize)).p = add(mid, v(r, -r));
    (*pts.offset((n + 2) as isize)).p = add(mid, v(0.0f64, r));
    let cap: i32 = n * 3 + 16;
    let mut m: i32 = 1;
    let tris: *mut SurveyTriangle = (resize(
        null_mut::<c_void>(),
        ((cap as usize) * size_of::<SurveyTriangle>()),
    ) as *mut SurveyTriangle);
    let edges: *mut Pair = (resize(
        null_mut::<c_void>(),
        ((cap as usize) * 3usize * size_of::<Pair>()),
    ) as *mut Pair);
    'to_done: {
        if !circle_fit(tris, pts, n, n + 1, n + 2) {
            break 'to_done;
        }
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let mut kept: i32 = 0;
                    let mut e: i32 = 0;
                    {
                        let mut j: i32 = 0;
                        while j < m {
                            {
                                let t: SurveyTriangle = *tris.offset(j as isize);
                                let delta: V = sub((*pts.offset(i as isize)).p, t.c);
                                if dot(delta, delta) < t.r2 * (1.0f64 + 1e-12f64) {
                                    tri_edges(edges.offset(e as isize), t);
                                    e += 3;
                                } else {
                                    (*tris.offset({
                                        let place = &raw mut kept;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = t;
                                }
                            }
                            j += 1;
                        }
                    }
                    m = kept;
                    e = unique_edges(edges, e);
                    {
                        let mut j: i32 = 0;
                        while j < e {
                            {
                                if m >= cap {
                                    break 'to_done;
                                }
                                if circle_fit(
                                    tris.offset(m as isize),
                                    pts,
                                    (*edges.offset(j as isize)).a,
                                    (*edges.offset(j as isize)).b,
                                    i,
                                ) {
                                    m += 1;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        let z: *mut f64 = (resize(
            null_mut::<c_void>(),
            ((nodes(f) as usize) * size_of::<f64>()),
        ) as *mut f64);
        {
            let mut i: i32 = 0;
            while i < nodes(f) {
                (*z.offset(i as isize)) = f32::NAN as f64;
                i += 1;
            }
        }
        let mut e: i32 = 0;
        {
            let mut j: i32 = 0;
            'cycle6: while j < m {
                {
                    let mut t: SurveyTriangle = *tris.offset(j as isize);
                    if (*(&raw mut t.i as *mut i32).offset(0isize)) >= n
                        || (*(&raw mut t.i as *mut i32).offset(1isize)) >= n
                        || (*(&raw mut t.i as *mut i32).offset(2isize)) >= n
                    {
                        {
                            j += 1;
                            continue 'cycle6;
                        }
                    }
                    tri_edges(edges.offset(e as isize), t);
                    e += 3;
                    let u: Sample =
                        *pts.offset(*(&raw mut t.i as *mut i32).offset(0isize) as isize);
                    let w: Sample =
                        *pts.offset(*(&raw mut t.i as *mut i32).offset(1isize) as isize);
                    let q: Sample =
                        *pts.offset(*(&raw mut t.i as *mut i32).offset(2isize) as isize);
                    let mut box_: Bounds = zeroed::<Bounds>();
                    include(&raw mut box_, u.p);
                    include(&raw mut box_, w.p);
                    include(&raw mut box_, q.p);
                    let lo: i32 = grid_index(f, box_.lo);
                    let hi: i32 = grid_index(f, box_.hi);
                    let stride: i32 = (*f).nx + 1;
                    let ab: V = sub(w.p, u.p);
                    let ac: V = sub(q.p, u.p);
                    let det: f64 = cross(ab, ac);
                    {
                        let mut y: i32 = lo / stride;
                        while y <= hi / stride {
                            {
                                let mut x: i32 = lo % stride;
                                while x <= (hi % stride) {
                                    {
                                        let index: i32 = y * stride + x;
                                        let d: V = sub(grid_point(f, index), u.p);
                                        let s: f64 = cross(d, ac) / det;
                                        let h: f64 = cross(ab, d) / det;
                                        if s >= (-1e-09f64)
                                            && h >= (-1e-09f64)
                                            && s + h <= 1.0f64 + 1e-09f64
                                        {
                                            (*z.offset(index as isize)) =
                                                u.z + (w.z - u.z) * s + (q.z - u.z) * h;
                                        }
                                    }
                                    x += 1;
                                }
                            }
                            y += 1;
                        }
                    }
                }
                j += 1;
            }
        }
        e = unique_edges(edges, e);
        if e != 0 {
            {
                let mut i: i32 = 0;
                'cycle9: while i < nodes(f) {
                    {
                        if !region.is_null() && (*region.offset(i as isize)) != target {
                            {
                                i += 1;
                                continue 'cycle9;
                            }
                        }
                        if !(fpclassify(2, 1, -1i32, -2i32, 0, *z.offset(i as isize) as f64) <= 0) {
                            let p: V = grid_point(f, i);
                            let mut best: f64 = f64::INFINITY;
                            {
                                let mut j: i32 = 0;
                                while j < e {
                                    {
                                        let a: Sample =
                                            *pts.offset((*edges.offset(j as isize)).a as isize);
                                        let c: Sample =
                                            *pts.offset((*edges.offset(j as isize)).b as isize);
                                        let d: V = sub(c.p, a.p);
                                        let t: f64 = clamp(
                                            dot(sub(p, a.p), d) / fmax(1e-12f64, dot(d, d)),
                                            0.0f64,
                                            1.0f64,
                                        );
                                        let delta: V = sub(add(a.p, mul(d, t)), p);
                                        let dist2: f64 = dot(delta, delta);
                                        if dist2 < best {
                                            best = dist2;
                                            (*z.offset(i as isize)) = a.z + t * (c.z - a.z);
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        if (fpclassify(2, 1, -1i32, -2i32, 0, *z.offset(i as isize) as f64) <= 0) {
                            *(*f).z.offset(i as isize) +=
                                fraction * ((*z.offset(i as isize)) - (*(*f).z.offset(i as isize)));
                        }
                    }
                    i += 1;
                }
            }
        }
        free(z as *mut c_void);
    }
    free(edges as *mut c_void);
    free(tris as *mut c_void);
}

unsafe fn cut_edges(f: *mut TerrainField, pts: *mut Json, cuts: *mut u8) {
    let stride: i32 = (*f).nx + 1;
    {
        let mut i: i32 = 1;
        while i < count(pts) {
            {
                let mut a: V = sub(xy(at(pts, i - 1)), (*f).box_.lo);
                let mut b: V = sub(xy(at(pts, i)), (*f).box_.lo);
                a = v(a.x / (*f).dx, a.y / (*f).dy);
                b = v(b.x / (*f).dx, b.y / (*f).dy);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            let nx: i32 = if k != 0 { (*f).ny } else { (*f).nx };
                            let ny: i32 = if k != 0 { (*f).nx } else { (*f).ny };
                            if fabs(a.y - b.y) > 1e-09f64 {
                                let y0: i32 =
                                    clamp(ceil(fmin(a.y, b.y)), 0.0f64, (ny + 1) as f64) as i32;
                                let y1: i32 =
                                    clamp(ceil(fmax(a.y, b.y)), 0.0f64, (ny + 1) as f64) as i32;
                                {
                                    let mut j: i32 = y0;
                                    'cycle3: while j < y1 {
                                        {
                                            let t: f64 = ((j as f64) - a.y) / (b.y - a.y);
                                            let x: f64 = a.x + (b.x - a.x) * t;
                                            if (x < 0.0f64 || x >= (nx as f64)) {
                                                {
                                                    j += 1;
                                                    continue 'cycle3;
                                                }
                                            }
                                            let index: i32 = if k != 0 {
                                                ((x as i32) * stride + j)
                                            } else {
                                                (j * stride + (x as i32))
                                            };
                                            {
                                                let place = cuts.offset(index as isize);
                                                *place = (((*place as i32)
                                                    | (((1 << k) as u8) as i32))
                                                    as u8);
                                                *place
                                            };
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            a = v(a.y, a.x);
                            b = v(b.y, b.x);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn sample_side(line: *mut Json, q: V) -> f64 {
    let mut on: V = zeroed::<V>();
    let mut seg: i32 = 0;
    site_project(line, false, q, null_mut::<f64>(), &raw mut on, &raw mut seg);
    if seg < 0 {
        return 0.0f64;
    }
    return cross(sub(xy(at(line, seg + 1)), xy(at(line, seg))), sub(q, on));
}

unsafe fn break_field(
    f: *mut TerrainField,
    breaks: *mut Json,
    samples: *mut Sample,
    n: i32,
    dense: *mut Sample,
    m: i32,
    fraction: f64,
) {
    if count(breaks) == 0 || n < 2 {
        return;
    }
    let stride: i32 = (*f).nx + 1;
    let total: i32 = nodes(f);
    let cuts: *mut u8 = (resize(null_mut::<c_void>(), total as usize) as *mut u8);
    let region: *mut i32 =
        (resize(null_mut::<c_void>(), ((total as usize) * size_of::<i32>())) as *mut i32);
    let queue: *mut i32 =
        (resize(null_mut::<c_void>(), ((total as usize) * size_of::<i32>())) as *mut i32);
    memset(cuts as *mut c_void, 0, total as usize);
    memset(
        region as *mut c_void,
        0,
        ((total as usize) * size_of::<i32>()),
    );
    {
        let mut i: i32 = 0;
        while i < count(breaks) {
            cut_edges(f, at(breaks, i), cuts);
            i += 1;
        }
    }
    let mut groups: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < total {
            if (*region.offset(j as isize)) == 0 {
                let mut last: i32 = 1;
                (*queue.offset(0isize)) = j;
                (*region.offset(j as isize)) = {
                    let place = &raw mut groups;
                    *place += 1;
                    *place
                };
                {
                    let mut k: i32 = 0;
                    while k < last {
                        {
                            let q: i32 = *queue.offset(k as isize);
                            let mut next: [i32; 4] = [q + 1, q + stride, q - 1, q - stride];
                            let mut open: [bool; 4] = [
                                ((q % stride) < (*f).nx
                                    && ((*cuts.offset(q as isize) as i32) & 1) == 0),
                                (q / stride < (*f).ny
                                    && ((*cuts.offset(q as isize) as i32) & 2) == 0),
                                (q % stride) > 0
                                    && ((*cuts.offset((q - 1) as isize) as i32) & 1) == 0,
                                q >= stride
                                    && ((*cuts.offset((q - stride) as isize) as i32) & 2) == 0,
                            ];
                            {
                                let mut side: i32 = 0;
                                while side < 4 {
                                    if (*(&raw mut open as *mut bool).offset(side as isize) as i32)
                                        != 0
                                        && (*region.offset(
                                            *(&raw mut next as *mut i32).offset(side as isize)
                                                as isize,
                                        )) == 0
                                    {
                                        (*region.offset(
                                            *(&raw mut next as *mut i32).offset(side as isize)
                                                as isize,
                                        )) = groups;
                                        (*queue.offset({
                                            let place = &raw mut last;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) =
                                            *(&raw mut next as *mut i32).offset(side as isize);
                                    }
                                    side += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    free(queue as *mut c_void);
    free(cuts as *mut c_void);
    let chosen: *mut Sample = ((if m != 0 {
        resize(
            null_mut::<c_void>(),
            (((m as usize) + 3usize) * size_of::<Sample>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut Sample);
    if groups > 1 {
        let by_index: *mut i32 = (resize(
            null_mut::<c_void>(),
            (((groups as usize) + 1usize) * size_of::<i32>()),
        ) as *mut i32);
        memset(
            by_index as *mut c_void,
            0,
            (((groups as usize) + 1usize) * size_of::<i32>()),
        );
        let local: *mut Surface = (resize(
            null_mut::<c_void>(),
            (((n as usize) + 1usize) * size_of::<Surface>()),
        ) as *mut Surface);
        memset(
            local as *mut c_void,
            0,
            (((n as usize) + 1usize) * size_of::<Surface>()),
        );
        let mut fitted: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let slot: *mut i32 =
                        by_index.offset(
                            *region.offset(grid_index(f, (*samples.offset(i as isize)).p) as isize)
                                as isize,
                        );
                    if (*slot) == 0 {
                        (*slot) = {
                            let place = &raw mut fitted;
                            *place += 1;
                            *place
                        };
                    }
                    sample_at(
                        local.offset(*slot as isize),
                        (*samples.offset(i as isize)).p,
                        (*samples.offset(i as isize)).z,
                    );
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 1;
            while i <= fitted {
                fit_surface(local.offset(i as isize));
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < total {
                {
                    let k: i32 = *by_index.offset(*region.offset(i as isize) as isize);
                    if k != 0 {
                        (*(*f).z.offset(i as isize)) =
                            spline_value(local.offset(k as isize), grid_point(f, i));
                    }
                }
                i += 1;
            }
        }
        {
            let mut k: i32 = 1;
            'cycle8: while m != 0 && k <= groups {
                {
                    if (*by_index.offset(k as isize)) == 0 {
                        {
                            k += 1;
                            continue 'cycle8;
                        }
                    }
                    let mut picked: i32 = 0;
                    {
                        let mut j: i32 = 0;
                        while j < m {
                            if (*region
                                .offset(grid_index(f, (*dense.offset(j as isize)).p) as isize))
                                == k
                            {
                                (*chosen.offset({
                                    let place = &raw mut picked;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = *dense.offset(j as isize);
                            }
                            j += 1;
                        }
                    }
                    linear_grid(f, chosen, picked, fraction, region, k);
                }
                k += 1;
            }
        }
        free(local as *mut c_void);
        free(by_index as *mut c_void);
    }
    {
        let mut k: i32 = 0;
        'cycle10: while k < count(breaks) {
            {
                let line: *mut Json = at(breaks, k);
                let len: f64 = site_path_length(line, false);
                if len < 1.0f64 || k >= 64 {
                    {
                        k += 1;
                        continue 'cycle10;
                    }
                }
                let mut dir: V = zeroed::<V>();
                let mid: V = site_path_at(line, false, len * 0.5f64, &raw mut dir);
                let off: V = mul(perp(dir), 1.5f64 * fmax((*f).dx, (*f).dy));
                if (*region.offset(grid_index(f, add(mid, off)) as isize))
                    != (*region.offset(grid_index(f, sub(mid, off)) as isize))
                {
                    {
                        k += 1;
                        continue 'cycle10;
                    }
                }
                let mut local: [Surface; 2] = [zeroed::<Surface>(); 2];
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let q: V = (*samples.offset(i as isize)).p;
                            let sign: f64 = sample_side(line, q);
                            if sign >= 0.0f64 {
                                sample_at(
                                    &raw mut local as *mut Surface,
                                    q,
                                    (*samples.offset(i as isize)).z,
                                );
                            }
                            if sign <= 0.0f64 {
                                sample_at(
                                    (&raw mut local as *mut Surface).offset(1isize),
                                    q,
                                    (*samples.offset(i as isize)).z,
                                );
                            }
                        }
                        i += 1;
                    }
                }
                fit_surface(&raw mut local as *mut Surface);
                fit_surface((&raw mut local as *mut Surface).offset(1isize));
                let reach: f64 = fmax(120.0f64, len * 0.5f64);
                let blend: f64 = clamp(len / 4.0f64, 12.0f64, 120.0f64);
                let mut graded: TerrainField = *f;
                graded.z = (resize(null_mut::<c_void>(), ((total as usize) * size_of::<f64>()))
                    as *mut f64);
                let sides: *mut i32 =
                    (resize(null_mut::<c_void>(), ((total as usize) * size_of::<i32>()))
                        as *mut i32);
                let weights: *mut f64 =
                    (resize(null_mut::<c_void>(), ((total as usize) * size_of::<f64>()))
                        as *mut f64);
                let mut extent: Bounds = zeroed::<Bounds>();
                {
                    let mut j: i32 = 0;
                    while j < count(line) {
                        include(&raw mut extent, xy(at(line, j)));
                        j += 1;
                    }
                }
                let mut used: [bool; 2] = [false; 2];
                {
                    let mut i: i32 = 0;
                    'cycle13: while i < total {
                        {
                            (*sides.offset(i as isize)) = -1i32;
                            let q: V = grid_point(f, i);
                            let mut on: V = zeroed::<V>();
                            if q.x < extent.lo.x - reach
                                || q.y < extent.lo.y - reach
                                || q.x > extent.hi.x + reach
                                || q.y > extent.hi.y + reach
                            {
                                {
                                    i += 1;
                                    continue 'cycle13;
                                }
                            }
                            let mut seg: i32 = 0;
                            let mut s: f64 = 0.0;
                            let d: f64 =
                                site_project(line, false, q, &raw mut s, &raw mut on, &raw mut seg);
                            if d >= reach || s <= 0.0f64 || s >= len || seg < 0 {
                                {
                                    i += 1;
                                    continue 'cycle13;
                                }
                            }
                            let w: f64 = smooth(fmin(s, len - s) / blend)
                                * (1.0f64 - smooth((2.0f64 * d) / reach - 1.0f64));
                            let side: i32 =
                                ((cross(sub(xy(at(line, seg + 1)), xy(at(line, seg))), sub(q, on))
                                    < 0.0f64) as i32);
                            if (*(&raw mut local as *mut Surface).offset(side as isize)).n != 0 {
                                (*sides.offset(i as isize)) = side;
                                (*(&raw mut used as *mut bool).offset(side as isize)) = true;
                                (*weights.offset(i as isize)) = w;
                                (*graded.z.offset(i as isize)) = spline_value(
                                    (&raw mut local as *mut Surface).offset(side as isize),
                                    q,
                                );
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut side: i32 = 0;
                    'cycle14: while m != 0 && side < 2 {
                        {
                            if !(*(&raw mut used as *mut bool).offset(side as isize)) {
                                {
                                    side += 1;
                                    continue 'cycle14;
                                }
                            }
                            let mut picked: i32 = 0;
                            {
                                let mut j: i32 = 0;
                                while j < m {
                                    {
                                        let sign: f64 =
                                            sample_side(line, (*dense.offset(j as isize)).p);
                                        if ((if side != 0 {
                                            ((sign <= 0.0f64) as i32)
                                        } else {
                                            ((sign >= 0.0f64) as i32)
                                        }) != 0)
                                        {
                                            (*chosen.offset({
                                                let place = &raw mut picked;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = *dense.offset(j as isize);
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            linear_grid(&raw mut graded, chosen, picked, fraction, sides, side);
                        }
                        side += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < total {
                        if (*sides.offset(i as isize)) >= 0 {
                            *(*f).z.offset(i as isize) += (*weights.offset(i as isize))
                                * ((*graded.z.offset(i as isize)) - (*(*f).z.offset(i as isize)));
                        }
                        i += 1;
                    }
                }
                free(graded.z as *mut c_void);
                free(sides as *mut c_void);
                free(weights as *mut c_void);
            }
            k += 1;
        }
    }
    free(chosen as *mut c_void);
    free(region as *mut c_void);
}

unsafe fn rings_for(p: *mut Json, t: *mut Json) -> *mut Json {
    let breaks: *mut Json = node(ARRAY);
    let mut sets: [*mut Json; 2] = [
        get(t, c"breaks".as_ptr().cast_mut()),
        get(p, c"terrainWalls".as_ptr().cast_mut()),
    ];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut i: i32 = 0;
                while (i < count(*(&raw mut sets as *mut *mut Json).offset(k as isize))) {
                    {
                        let o: *mut Json =
                            at(*(&raw mut sets as *mut *mut Json).offset(k as isize), i);
                        if (k == 0
                            || (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"retaining".as_ptr().cast_mut(),
                            ) as i32)
                                != 0)
                            && count(get(o, c"pts".as_ptr().cast_mut())) >= 2
                        {
                            push(breaks, site_path(o, false));
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    return breaks;
}

unsafe fn survey_grid(f: *mut TerrainField, p: *mut Json, t: *mut Json) {
    let mut samples: [Sample; 320] = [zeroed::<Sample>(); 320];
    let n: i32 = collect_samples(t, &raw mut samples as *mut Sample, MAX_SAMPLES);
    let mut s: Surface = zeroed::<Surface>();
    {
        let mut i: i32 = 0;
        while i < n {
            sample_at(
                &raw mut s,
                (*(&raw mut samples as *mut Sample).offset(i as isize)).p,
                (*(&raw mut samples as *mut Sample).offset(i as isize)).z,
            );
            i += 1;
        }
    }
    fit_surface(&raw mut s);
    {
        let mut i: i32 = 0;
        while i < nodes(f) {
            (*(*f).z.offset(i as isize)) = spline_value(&raw mut s, grid_point(f, i));
            i += 1;
        }
    }
    let fraction: f64 = if (is(
        t,
        c"smoothing".as_ptr().cast_mut(),
        c"linear".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        1.0f64
    } else {
        (if (is(
            t,
            c"smoothing".as_ptr().cast_mut(),
            c"low".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            0.8f64
        } else {
            (if (is(
                t,
                c"smoothing".as_ptr().cast_mut(),
                c"medium".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                0.5f64
            } else {
                0.0f64
            })
        })
    };
    let mut dense: *mut Sample = null_mut::<Sample>();
    let mut m: i32 = 0;
    if fraction > 0.0f64 {
        dense = (resize(null_mut::<c_void>(), 6003usize * size_of::<Sample>()) as *mut Sample);
        m = collect_samples(t, dense, 6000);
        linear_grid(f, dense, m, fraction, null_mut::<i32>(), 0);
    }
    let breaks: *mut Json = rings_for(p, t);
    break_field(
        f,
        breaks,
        &raw mut samples as *mut Sample,
        n,
        dense,
        m,
        fraction,
    );
    free(dense as *mut c_void);
    drop(breaks);
    let lines: *mut Json = get(t, c"lines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(lines) {
            {
                let l: *mut Json = at(lines, i);
                if !flag(l, c"closed".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let ring: *mut Json = site_path(l, true);
                {
                    let mut j: i32 = 0;
                    while j < nodes(f) {
                        if in_outline(ring, grid_point(f, j)) {
                            (*(*f).z.offset(j as isize)) = num(l, c"z".as_ptr().cast_mut());
                        }
                        j += 1;
                    }
                }
                drop(ring);
            }
            i += 1;
        }
    }
}

unsafe fn modifier_ring(o: *mut Json) -> *mut Json {
    if get(o, c"c".as_ptr().cast_mut()).is_null() || num(o, c"r".as_ptr().cast_mut()) <= 0.0f64 {
        return site_path(o, true);
    }
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < 48 {
            push(
                ring,
                point(add(
                    pt(o, c"c".as_ptr().cast_mut()),
                    rotate(
                        v(num(o, c"r".as_ptr().cast_mut()), 0.0f64),
                        (2.0f64 * 3.141592653589793f64 * (i as f64)) / 48.0f64,
                    ),
                )),
            );
            i += 1;
        }
    }
    return ring;
}

unsafe fn modifier(f: *mut TerrainField, o: *mut Json) {
    let flat: bool = is(o, c"kind".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut());
    let hill: bool = (is(o, c"kind".as_ptr().cast_mut(), c"hill".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"valley".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let circular: bool =
        !get(o, c"c".as_ptr().cast_mut()).is_null() && num(o, c"r".as_ptr().cast_mut()) > 0.0f64;
    let mut center: V = pt(o, c"c".as_ptr().cast_mut());
    let radius: f64 = num(o, c"r".as_ptr().cast_mut());
    let ring: *mut Json = modifier_ring(o);
    if count(ring) < 3 {
        drop(ring);
        return;
    }
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            include(&raw mut b, xy(at(ring, i)));
            i += 1;
        }
    }
    let mut depth: f64 = radius;
    if !circular {
        let size: i32 = count(ring);
        let q: *mut V =
            (resize(null_mut::<c_void>(), ((size as usize) * size_of::<V>())) as *mut V);
        {
            let mut i: i32 = 0;
            while i < count(ring) {
                (*q.offset(i as isize)) = xy(at(ring, i));
                i += 1;
            }
        }
        center = polygon_label(q, size, ring_area(q, size));
        depth = site_project(
            ring,
            true,
            center,
            null_mut::<f64>(),
            null_mut::<V>(),
            null_mut::<i32>(),
        );
        let cell: V = mul(sub(b.hi, b.lo), 1.0f64 / 14.0f64);
        {
            let mut i: i32 = 0;
            while i <= 14 {
                {
                    let mut j: i32 = 0;
                    while j <= 14 {
                        {
                            let pos: V = add(b.lo, v((i as f64) * cell.x, (j as f64) * cell.y));
                            if inside(pos, q, size) {
                                depth = fmax(
                                    depth,
                                    site_project(
                                        ring,
                                        true,
                                        pos,
                                        null_mut::<f64>(),
                                        null_mut::<V>(),
                                        null_mut::<i32>(),
                                    ),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                i += 1;
            }
        }
        free(q as *mut c_void);
    }
    if depth <= 1e-09f64 {
        drop(ring);
        return;
    }
    let inner: *mut f64 = (resize(
        null_mut::<c_void>(),
        ((nodes(f) as usize) * size_of::<f64>()),
    ) as *mut f64);
    let mut sum: f64 = 0.0f64;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < nodes(f) {
            {
                let q: V = grid_point(f, i);
                let mut d: f64 = 0.0f64;
                if q.x >= b.lo.x && q.x <= b.hi.x && q.y >= b.lo.y && q.y <= b.hi.y {
                    d = (if (circular as i32) != 0 {
                        (radius - dist(center, q))
                    } else {
                        (if (in_outline(ring, q) as i32) != 0 {
                            site_project(
                                ring,
                                true,
                                q,
                                null_mut::<f64>(),
                                null_mut::<V>(),
                                null_mut::<i32>(),
                            )
                        } else {
                            0.0f64
                        })
                    });
                }
                (*inner.offset(i as isize)) = d;
                if d > 0.0f64 {
                    sum += *(*f).z.offset(i as isize);
                    n += 1;
                }
            }
            i += 1;
        }
    }
    let height: f64 = fabs(num(o, c"height".as_ptr().cast_mut()))
        * ((if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"valley".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"lowered".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            (-1i32)
        } else {
            1
        }) as f64);
    let level: f64 = number(
        o,
        c"elevation".as_ptr().cast_mut(),
        if n != 0 {
            (sum / (n as f64))
        } else {
            terrain_value(f, center)
        },
    );
    let band: f64 = fmin(depth, fmax(18.0f64, depth * 0.35f64));
    {
        let mut i: i32 = 0;
        while i < nodes(f) {
            if (*inner.offset(i as isize)) > 0.0f64 {
                let w: f64 = if (hill as i32) != 0 {
                    ((1.0f64
                        - cos(3.141592653589793f64
                            * fmin(1.0f64, (*inner.offset(i as isize)) / depth)))
                        * 0.5f64)
                } else {
                    smooth((*inner.offset(i as isize)) / band)
                };
                *(*f).z.offset(i as isize) += (if (flat as i32) != 0 {
                    (level - (*(*f).z.offset(i as isize)))
                } else {
                    height
                }) * w;
            }
            i += 1;
        }
    }
    free(inner as *mut c_void);
    drop(ring);
}

unsafe fn grade_path(f: *mut TerrainField, o: *mut Json) {
    let line: *mut Json = site_path(o, false);
    let len: f64 = site_path_length(line, false);
    if len < 1.0f64 {
        drop(line);
        return;
    }
    let width: f64 = num(o, c"width".as_ptr().cast_mut())
        + ((if (flag(o, c"curb".as_ptr().cast_mut()) as i32) != 0 {
            0
        } else {
            6
        }) as f64);
    let half: f64 = width * 0.5f64;
    let margin: f64 = clamp(
        num(o, c"width".as_ptr().cast_mut()) * 0.3f64,
        18.0f64,
        60.0f64,
    );
    let ideal: f64 = clamp(fmin((*f).dx, (*f).dy) * 0.5f64, 6.0f64, 24.0f64);
    let n: i32 = clamp(ceil(len / ideal), 1.0f64, 8192.0f64) as i32;
    let ds: f64 = len / (n as f64);
    let prefix: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 2usize) * size_of::<f64>()),
    ) as *mut f64);
    let height: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 1usize) * size_of::<f64>()),
    ) as *mut f64);
    (*prefix.offset(0isize)) = 0.0f64;
    {
        let mut i: i32 = 0;
        while i <= n {
            (*prefix.offset((i + 1) as isize)) = ((*prefix.offset(i as isize))
                + terrain_value(
                    f,
                    site_path_at(line, false, ds * (i as f64), null_mut::<V>()),
                ));
            i += 1;
        }
    }
    let radius: i32 = clamp(round(half / ds), 1.0f64, n as f64) as i32;
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let lo: i32 = if i < radius { 0 } else { (i - radius) };
                let hi: i32 = if i + radius > n { n } else { (i + radius) };
                (*height.offset(i as isize)) = ((*prefix.offset((hi + 1) as isize))
                    - (*prefix.offset(lo as isize)))
                    / (((hi + 1) - lo) as f64);
            }
            i += 1;
        }
    }
    let mut band: TerrainBand = TerrainBand {
        count: count(line),
        n: n,
        ds: ds,
        z: height,
        ..zeroed()
    };
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut j: i32 = 0;
        while j < count(line) {
            include(&raw mut box_, xy(at(line, j)));
            j += 1;
        }
    }
    let buffer: V = v(half + margin, half + margin);
    box_.lo = sub(box_.lo, buffer);
    box_.hi = add(box_.hi, buffer);
    {
        let mut i: i32 = 0;
        'cycle4: while i < nodes(f) {
            {
                let q: V = grid_point(f, i);
                if q.x < box_.lo.x || q.y < box_.lo.y || q.x > box_.hi.x || q.y > box_.hi.y {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut s: f64 = 0.0;
                let d: f64 = site_project(
                    line,
                    false,
                    q,
                    &raw mut s,
                    null_mut::<V>(),
                    null_mut::<i32>(),
                );
                if d > half + margin {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let target: f64 = band_z(&raw mut band, s);
                *(*f).z.offset(i as isize) += (target - (*(*f).z.offset(i as isize)))
                    * (1.0f64 - smooth((d - half) / margin));
            }
            i += 1;
        }
    }
    free(prefix as *mut c_void);
    let cost: i32 = n + 1 + band.count * 2 + 16;
    if cost <= 1048576 - (*f).band_samples {
        (*f).band_samples += cost;
        let size: usize = strlen(id(o)) + 1usize;
        band.id = (memcpy(
            resize(null_mut::<c_void>(), size),
            id(o) as *mut c_void,
            size,
        ) as *mut i8);
        band.points = (resize(
            null_mut::<c_void>(),
            ((band.count as usize) * size_of::<V>()),
        ) as *mut V);
        {
            let mut j: i32 = 0;
            while j < count(line) {
                (*band.points.offset(j as isize)) = xy(at(line, j));
                j += 1;
            }
        }
        band.next = (*f).bands;
        (*f).bands = (resize(null_mut::<c_void>(), size_of::<TerrainBand>()) as *mut TerrainBand);
        (*(*f).bands) = band;
    } else {
        free(height as *mut c_void);
    }
    drop(line);
}

unsafe fn building_pad(f: *mut TerrainField, t: *mut Json, homes: *mut Json) {
    let mut total: f64 = 0.0f64;
    let mut samples: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < count(homes) {
            {
                let pts: *mut Json = at(homes, j);
                {
                    let mut i: i32 = 0;
                    while i < count(pts) {
                        {
                            let a: V = xy(at(pts, i));
                            let b: V = xy(at(pts, (i + 1) % count(pts)));
                            let steps: i32 =
                                clamp(ceil(dist(a, b) / 24.0f64), 1.0f64, 4096.0f64) as i32;
                            {
                                let mut k: i32 = 0;
                                while k < steps {
                                    {
                                        total += terrain_value(
                                            f,
                                            add(a, mul(sub(b, a), (k as f64) / (steps as f64))),
                                        );
                                        samples += 1;
                                    }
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
    (*f).reference = mul(add((*f).box_.lo, (*f).box_.hi), 0.5f64);
    if samples == 0 && count((*f).perimeter) >= 3 {
        let n: i32 = count((*f).perimeter);
        let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
        {
            let mut i: i32 = 0;
            while i < n {
                (*q.offset(i as isize)) = xy(at((*f).perimeter, i));
                i += 1;
            }
        }
        (*f).reference = polygon_label(q, n, ring_area(q, n));
        free(q as *mut c_void);
    }
    (*f).datum = if samples != 0 {
        (total / (samples as f64))
    } else {
        terrain_value(f, (*f).reference)
    };
    if (is(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"reference".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !get(
            get(t, c"refPoint".as_ptr().cast_mut()),
            c"x".as_ptr().cast_mut(),
        )
        .is_null()
    {
        (*f).reference = pt(t, c"refPoint".as_ptr().cast_mut());
        (*f).datum = terrain_value(f, (*f).reference);
    } else if is(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"contour0".as_ptr().cast_mut(),
    ) {
        (*f).datum = 0.0f64;
    } else if is(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"pad".as_ptr().cast_mut(),
    ) {
        (*f).datum = number(t, c"datum".as_ptr().cast_mut(), (*f).datum);
    } else if samples != 0 {
        let mut best: f64 = f64::INFINITY;
        {
            let mut i: i32 = 0;
            while i < count(homes) {
                {
                    let ring: *mut Json = at(homes, i);
                    {
                        let mut j: i32 = 0;
                        while j < count(ring) {
                            {
                                let q: V = xy(at(ring, j));
                                let d: f64 = fabs(terrain_value(f, q) - (*f).datum);
                                if d < best {
                                    best = d;
                                    (*f).reference = q;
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
    if !option(t, c"pad".as_ptr().cast_mut(), true) || count(homes) == 0 {
        return;
    }
    let margin: f64 = number(t, c"padMargin".as_ptr().cast_mut(), 60.0f64);
    {
        let mut i: i32 = 0;
        while i < nodes(f) {
            {
                let q: V = grid_point(f, i);
                let mut d: f64 = f64::INFINITY;
                {
                    let mut j: i32 = 0;
                    'cycle8: while j < count(homes) {
                        {
                            let ring: *mut Json = at(homes, j);
                            if in_outline(ring, q) {
                                d = 0.0f64;
                                break 'cycle8;
                            }
                            d = fmin(
                                d,
                                site_project(
                                    ring,
                                    true,
                                    q,
                                    null_mut::<f64>(),
                                    null_mut::<V>(),
                                    null_mut::<i32>(),
                                ),
                            );
                        }
                        j += 1;
                    }
                }
                (*(*f).z.offset(i as isize)) = (*f).datum
                    + ((*(*f).z.offset(i as isize)) - (*f).datum) * smooth((d - margin) / 96.0f64);
            }
            i += 1;
        }
    }
}

unsafe fn terrain_rings(
    f: *mut TerrainField,
    p: *mut Json,
    t: *mut Json,
    homes: *mut Json,
) -> *mut Json {
    let outer: *mut Json = node(ARRAY);
    let holes: *mut Json = node(ARRAY);
    let mods: *mut Json = get(t, c"modifiers".as_ptr().cast_mut());
    push(outer, copy((*f).perimeter));
    if option(t, c"clipBuilding".as_ptr().cast_mut(), true) {
        {
            let mut i: i32 = 0;
            while i < count(homes) {
                push(holes, copy(at(homes, i)));
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(mods) {
            if is(
                at(mods, i),
                c"kind".as_ptr().cast_mut(),
                c"hole".as_ptr().cast_mut(),
            ) {
                push(holes, modifier_ring(at(mods, i)));
            }
            i += 1;
        }
    }
    let paved: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(paved) {
            if is(
                at(paved, i),
                c"kind".as_ptr().cast_mut(),
                c"pond".as_ptr().cast_mut(),
            ) {
                push(holes, site_path(at(paved, i), true));
            }
            i += 1;
        }
    }
    let mut result: *mut Json = if count(holes) != 0 {
        shape_boolean(outer, holes, SHAPE_DIFFERENCE)
    } else {
        null_mut::<Json>()
    };
    if result.is_null() {
        result = copy(outer);
    }
    drop(outer);
    drop(holes);
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_compute(p: *mut Json) -> *mut TerrainField {
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let b: Bounds = site_bounds(p);
    let size: V = sub(b.hi, b.lo);
    if (!b.valid
        || size.x < 1.0f64
        || size.y < 1.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (size.x + size.y) as f64) <= 0))
    {
        return null_mut::<TerrainField>();
    }
    let f: *mut TerrainField =
        (resize(null_mut::<c_void>(), size_of::<TerrainField>()) as *mut TerrainField);
    (*f) = TerrainField {
        box_: b,
        refs: 1,
        ..zeroed()
    };
    let per: *mut Json = get(t, c"perimeter".as_ptr().cast_mut());
    (*f).perimeter = if count(per) >= 3 {
        copy(per)
    } else {
        box_ring(b)
    };
    let target: f64 = if (is(
        t,
        c"quality".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        clamp(
            number(t, c"triangles".as_ptr().cast_mut(), 32000.0f64) * 0.5f64,
            100.0f64,
            62000.0f64,
        )
    } else {
        ((if (is(
            t,
            c"quality".as_ptr().cast_mut(),
            c"low".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            6000
        } else {
            (if (is(
                t,
                c"quality".as_ptr().cast_mut(),
                c"high".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                36000
            } else {
                16000
            })
        }) as f64)
    };
    let step: f64 = fmax(
        fmax(6.0f64, fmax(size.x, size.y) / 250.0f64),
        sqrt((size.x * size.y) / target),
    );
    (*f).nx = clamp(ceil(size.x / step - 1e-09f64), 1.0f64, 250.0f64) as i32;
    (*f).ny = clamp(ceil(size.y / step - 1e-09f64), 1.0f64, 250.0f64) as i32;
    (*f).dx = {
        let value = step;
        (*f).dy = value;
        value
    };
    let margin: V = mul(
        sub(v(step * ((*f).nx as f64), step * ((*f).ny as f64)), size),
        0.5f64,
    );
    (*f).box_.lo = sub(b.lo, margin);
    (*f).box_.hi = add(b.hi, margin);
    (*f).z = (resize(
        null_mut::<c_void>(),
        ((nodes(f) as usize) * size_of::<f64>()),
    ) as *mut f64);
    (*f).grade = number(
        settings(p),
        c"grade".as_ptr().cast_mut(),
        number(
            get(p, c"foundation".as_ptr().cast_mut()),
            c"grade".as_ptr().cast_mut(),
            -12i32 as f64,
        ),
    );
    if (is(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"reference".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            t,
            c"elevationMode".as_ptr().cast_mut(),
            c"contour0".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        (*f).grade = number(t, c"surfaceAt".as_ptr().cast_mut(), (*f).grade);
    }
    survey_grid(f, p, t);
    let mods: *mut Json = get(t, c"modifiers".as_ptr().cast_mut());
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut i: i32 = 0;
                while i < count(mods) {
                    {
                        let m: *mut Json = at(mods, i);
                        if !is(m, c"kind".as_ptr().cast_mut(), c"hole".as_ptr().cast_mut())
                            && (is(m, c"kind".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut())
                                as i32)
                                == pass
                        {
                            modifier(f, m);
                        }
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    let homes: *mut Json = site_footprints(p);
    building_pad(f, t, homes);
    let paved: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(paved) {
            {
                let o: *mut Json = at(paved, i);
                if (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
                    && ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"driveway".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"sidewalk".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                {
                    grade_path(f, o);
                }
            }
            i += 1;
        }
    }
    (*f).rings = terrain_rings(f, p, t, homes);
    drop(homes);
    (*f).low = f64::INFINITY;
    (*f).high = -(1e+300f64 as f32) as f64;
    let mut low: f64 = f64::INFINITY;
    let mut high: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle4: while i < nodes(f) {
            {
                (*(*f).z.offset(i as isize)) =
                    clamp(*(*f).z.offset(i as isize), -10000000.0f64, 10000000.0f64);
                low = fmin(low, *(*f).z.offset(i as isize));
                high = fmax(high, *(*f).z.offset(i as isize));
                if !in_outline((*f).perimeter, grid_point(f, i)) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                (*f).low = fmin((*f).low, *(*f).z.offset(i as isize));
                (*f).high = fmax((*f).high, *(*f).z.offset(i as isize));
            }
            i += 1;
        }
    }
    if !(fpclassify(2, 1, -1i32, -2i32, 0, (*f).low as f64) <= 0) {
        (*f).low = low;
        (*f).high = high;
    }
    return f;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ScanEdge {
    pub x0: f64,
    pub x1: f64,
}
unsafe extern "C" fn scan_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut ScanEdge = a as *mut ScanEdge;
    let q: *mut ScanEdge = b as *mut ScanEdge;
    let x: f64 = (*p).x0 + (*p).x1;
    let y: f64 = (*q).x0 + (*q).x1;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn slice_x(in_: *mut V, n: i32, out: *mut V, x: f64, right: bool) -> i32 {
    let mut m: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let a: V = *in_.offset(j as isize);
                let b: V = *in_.offset(((j + 1) % n) as isize);
                let u: bool = ((if (right as i32) != 0 {
                    ((a.x >= x) as i32)
                } else {
                    ((a.x <= x) as i32)
                }) != 0);
                let v0: bool = ((if (right as i32) != 0 {
                    ((b.x >= x) as i32)
                } else {
                    ((b.x <= x) as i32)
                }) != 0);
                if u {
                    (*out.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                }
                if (u as i32) != (v0 as i32) {
                    (*out.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = v(x, a.y + ((x - a.x) * (b.y - a.y)) / (b.x - a.x));
                }
            }
            j += 1;
        }
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_triangles(
    field: *mut TerrainField,
    rings: *mut Json,
    visit: *mut c_void,
    context: *mut c_void,
) {
    if rings.is_null() || count(rings) == 0 || visit.is_null() {
        return;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(rings) {
            {
                if count(at(rings, i)) > 8192 - n {
                    return;
                }
                n += count(at(rings, i));
            }
            i += 1;
        }
    }
    if n < 3 {
        return;
    }
    let cuts: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 252usize) * size_of::<f64>()),
    ) as *mut f64);
    let edges: *mut ScanEdge =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<ScanEdge>())) as *mut ScanEdge);
    let mut m: i32 = 0;
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(rings) {
            {
                let ring: *mut Json = at(rings, i);
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        {
                            let q: V = xy(at(ring, j));
                            (*cuts.offset({
                                let place = &raw mut m;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = q.y;
                            include(&raw mut box_, q);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !field.is_null() {
        {
            let mut i: i32 = 0;
            while i <= (*field).ny {
                {
                    let y: f64 = (*field).box_.lo.y + (i as f64) * (*field).dy;
                    if y > box_.lo.y && y < box_.hi.y {
                        (*cuts.offset({
                            let place = &raw mut m;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = y;
                    }
                }
                i += 1;
            }
        }
    }
    qsort(
        cuts as *mut c_void,
        m as usize,
        size_of::<f64>(),
        number_order as *mut c_void,
    );
    let mut emitted: i32 = 0;
    {
        let mut i: i32 = 1;
        'cycle5: while i < m && emitted < 1500000 {
            {
                let y0: f64 = *cuts.offset((i - 1) as isize);
                let y1: f64 = *cuts.offset(i as isize);
                let mid: f64 = (y0 + y1) * 0.5f64;
                if y1 - y0 < 1e-08f64 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let mut e: i32 = 0;
                {
                    let mut k: i32 = 0;
                    while k < count(rings) {
                        {
                            let r: *mut Json = at(rings, k);
                            {
                                let mut j: i32 = 0;
                                'cycle7: while j < count(r) {
                                    {
                                        let a: V = xy(at(r, j));
                                        let b: V = xy(at(r, (j + 1) % count(r)));
                                        if ((a.y > mid) as i32) == ((b.y > mid) as i32) {
                                            {
                                                j += 1;
                                                continue 'cycle7;
                                            }
                                        }
                                        let slope: f64 = (b.x - a.x) / (b.y - a.y);
                                        (*edges.offset({
                                            let place = &raw mut e;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) = ScanEdge {
                                            x0: a.x + (y0 - a.y) * slope,
                                            x1: a.x + (y1 - a.y) * slope,
                                        };
                                    }
                                    j += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                qsort(
                    edges as *mut c_void,
                    e as usize,
                    size_of::<ScanEdge>(),
                    scan_order as *mut c_void,
                );
                {
                    let mut j: i32 = 0;
                    while j + 1 < e {
                        {
                            let a: ScanEdge = *edges.offset(j as isize);
                            let b: ScanEdge = *edges.offset((j + 1) as isize);
                            let mut q: [V; 4] =
                                [v(a.x0, y0), v(b.x0, y0), v(b.x1, y1), v(a.x1, y1)];
                            let mut low: f64 = fmin(a.x0, a.x1);
                            let high: f64 = fmax(b.x0, b.x1);
                            let mut k: i32 = if !field.is_null() {
                                (clamp(
                                    floor((low - (*field).box_.lo.x) / (*field).dx) + 1.0f64,
                                    0.0f64,
                                    ((*field).nx + 1) as f64,
                                ) as i32)
                            } else {
                                0
                            };
                            'cycle9: while low < high - 1e-08f64 {
                                let x: f64 = (if !field.is_null() && k <= (*field).nx {
                                    fmin(high, (*field).box_.lo.x + (k as f64) * (*field).dx)
                                } else {
                                    high
                                });
                                k += 1;
                                if x <= low {
                                    {
                                        continue 'cycle9;
                                    }
                                }
                                let mut tmp: [V; 10] = [zeroed::<V>(); 10];
                                let mut out: [V; 10] = [zeroed::<V>(); 10];
                                let count0: i32 = slice_x(
                                    &raw mut q as *mut V,
                                    4,
                                    &raw mut tmp as *mut V,
                                    low,
                                    true,
                                );
                                let size: i32 = slice_x(
                                    &raw mut tmp as *mut V,
                                    count0,
                                    &raw mut out as *mut V,
                                    x,
                                    false,
                                );
                                {
                                    let mut l: i32 = 1;
                                    'cycle10: while l + 1 < size {
                                        {
                                            if (fabs(cross(
                                                sub(
                                                    *(&raw mut out as *mut V).offset(l as isize),
                                                    *(&raw mut out as *mut V).offset(0isize),
                                                ),
                                                sub(
                                                    *(&raw mut out as *mut V)
                                                        .offset((l + 1) as isize),
                                                    *(&raw mut out as *mut V).offset(0isize),
                                                ),
                                            )) < 1e-08f64)
                                            {
                                                {
                                                    l += 1;
                                                    continue 'cycle10;
                                                }
                                            }
                                            transmute::<
                                                *mut c_void,
                                                unsafe extern "C" fn(*mut c_void, V, V, V),
                                            >(visit)(
                                                context,
                                                *(&raw mut out as *mut V).offset(0isize),
                                                *(&raw mut out as *mut V).offset(l as isize),
                                                *(&raw mut out as *mut V).offset((l + 1) as isize),
                                            );
                                            emitted += 1;
                                        }
                                        l += 1;
                                    }
                                }
                                low = x;
                            }
                        }
                        j += 2;
                    }
                }
            }
            i += 1;
        }
    }
    free(edges as *mut c_void);
    free(cuts as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Ground {
    pub field: *mut TerrainField,
    pub scene: *mut Scene,
    pub rgb: u32,
}
unsafe extern "C" fn terrain_face(ctx: *mut c_void, a: V, b: V, c: V) {
    let g: *mut Ground = ctx as *mut Ground;
    let mut q: [V; 3] = [a, b, c];
    let mut points: [V3; 3] = [zeroed::<V3>(); 3];
    {
        let mut i: i32 = 0;
        while i < 3 {
            (*(&raw mut points as *mut V3).offset(i as isize)) = V3 {
                x: (*(&raw mut q as *mut V).offset(i as isize)).x,
                y: site_height(
                    (*g).field,
                    *(&raw mut q as *mut V).offset(i as isize),
                    0.0f64,
                ) - 0.6f64,
                z: (*(&raw mut q as *mut V).offset(i as isize)).y,
            };
            i += 1;
        }
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
        (*(*g).scene).triangle,
    )(
        (*(*g).scene).user,
        *(&raw mut points as *mut V3).offset(0isize),
        *(&raw mut points as *mut V3).offset(2isize),
        *(&raw mut points as *mut V3).offset(1isize),
        (*g).rgb,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ContourVisitor {
    pub visit: *mut c_void,
    pub context: *mut c_void,
}
unsafe extern "C" fn contour_segments(ctx: *mut c_void, q: *mut V, n: i32, z: f64, primary: bool) {
    let v0: *mut ContourVisitor = ctx as *mut ContourVisitor;
    {
        let mut i: i32 = 1;
        while i < n {
            transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V, V, f64, bool)>(
                (*v0).visit,
            )(
                (*v0).context,
                *q.offset((i - 1) as isize),
                *q.offset(i as isize),
                z,
                primary,
            );
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn terrain_mesh(
    p: *mut Json,
    scene: *mut Scene,
    contour: *mut c_void,
    context: *mut c_void,
) {
    let mut f: *mut TerrainField = if !scene.is_null() {
        (*scene).ground
    } else {
        null_mut::<TerrainField>()
    };
    let own: bool = f.is_null();
    if f.is_null() {
        f = terrain_field(p);
    }
    if f.is_null() {
        return;
    }
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if !scene.is_null() {
        let mut g: Ground = Ground {
            field: f,
            scene: scene,
            rgb: surface_finish(
                scene,
                t,
                c"surface".as_ptr().cast_mut(),
                text(t, c"material".as_ptr().cast_mut()),
                9676396u32,
            ),
        };
        terrain_triangles(
            f,
            (*f).rings,
            terrain_face as *mut c_void,
            &raw mut g as *mut c_void,
        );
    }
    if !contour.is_null() {
        let mut visitor: ContourVisitor = ContourVisitor {
            visit: contour,
            context: context,
        };
        terrain_contours(
            f,
            t,
            units(p),
            contour_segments as *mut c_void,
            &raw mut visitor as *mut c_void,
        );
    }
    if own {
        terrain_free(f);
    }
}

#[no_mangle]
pub unsafe extern "C" fn terrain_skirt(s: *mut Scene) {
    let f: *mut TerrainField = (*s).ground;
    let t: *mut Json = get((*s).plan, c"terrain".as_ptr().cast_mut());
    let depth: f64 = number(t, c"skirt".as_ptr().cast_mut(), 24.0f64);
    if f.is_null() || depth <= 0.0f64 {
        return;
    }
    let follow: bool = is(
        t,
        c"skirtMode".as_ptr().cast_mut(),
        c"follow".as_ptr().cast_mut(),
    );
    let rgb: u32 = surface_finish(
        s,
        t,
        c"skirt".as_ptr().cast_mut(),
        text(t, c"skirtMaterial".as_ptr().cast_mut()),
        8808003u32,
    );
    let bottom: f64 = ((*f).low + (*f).grade) - (*f).datum - 0.6f64 - depth;
    {
        let mut i: i32 = 0;
        while i < count((*f).rings) {
            {
                let r: *mut Json = at((*f).rings, i);
                {
                    let mut j: i32 = 0;
                    while j < count(r) {
                        {
                            let a: V = xy(at(r, j));
                            let b: V = xy(at(r, (j + 1) % count(r)));
                            let steps: i32 =
                                clamp(ceil(dist(a, b) / fmin((*f).dx, (*f).dy)), 1.0f64, 512.0f64)
                                    as i32;
                            let mut last: V3 = zeroed::<V3>();
                            let mut below: V3 = zeroed::<V3>();
                            {
                                let mut k: i32 = 0;
                                while k <= steps {
                                    {
                                        let q: V =
                                            add(a, mul(sub(b, a), (k as f64) / (steps as f64)));
                                        let top: V3 = V3 {
                                            x: q.x,
                                            y: site_height(f, q, 0.0f64) - 0.6f64,
                                            z: q.y,
                                        };
                                        let base: V3 = V3 {
                                            x: q.x,
                                            y: if (follow as i32) != 0 {
                                                (top.y - depth)
                                            } else {
                                                bottom
                                            },
                                            z: q.y,
                                        };
                                        if k != 0 {
                                            transmute::<
                                                *mut c_void,
                                                unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32),
                                            >(
                                                (*s).triangle
                                            )(
                                                (*s).user, last, top, base, rgb
                                            );
                                            transmute::<
                                                *mut c_void,
                                                unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32),
                                            >(
                                                (*s).triangle
                                            )(
                                                (*s).user, last, base, below, rgb
                                            );
                                        }
                                        last = top;
                                        below = base;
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
}
