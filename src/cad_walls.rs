use crate::*;
const MAX_SEGMENTS: i32 = 16384;
const MAX_TRACES: i32 = 4096;
const MAX_PAIRS: i32 = 200000;
const MAX_WORK: i32 = 48000000;
static mut degree: f64 = unsafe { (3.141592653589793f64 / 180.0f64) };
#[repr(C)]
#[derive(Copy, Clone)]
struct Range {
    pub start: f64,
    pub end: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct FaceLine {
    pub a: V,
    pub b: V,
    pub u: V,
    pub normal: V,
    pub theta: f64,
    pub offset: f64,
    pub lo: f64,
    pub hi: f64,
    pub width: f64,
    pub index: i32,
    pub group: i32,
    pub used: *mut Range,
    pub n: i32,
    pub cap: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Gap {
    pub u: V,
    pub n: V,
    pub offset: f64,
    pub start: f64,
    pub end: f64,
    pub width: f64,
}
/* Normalize before evaluating lengths at a wall threshold. */

unsafe fn trace_length(d: V) -> f64 {
    let x: f64 = fabs(d.x);
    let y: f64 = fabs(d.y);
    let longest: f64 = fmax(x, y);
    let t: f64 = if longest != 0.0 {
        (fmin(x, y) / longest)
    } else {
        0.0f64
    };
    return longest * sqrt(1.0f64 + t * t);
}

unsafe fn trace_distance(a: V, b: V) -> f64 {
    return trace_length(sub(a, b));
}

unsafe fn precision(x: f64) -> f64 {
    return floor(x * 100000000.0f64 + 0.5f64) / 100000000.0f64;
}

unsafe fn line_of(line: *mut FaceLine, w: WallTrace, index: i32) -> bool {
    let d: V = sub(w.b, w.a);
    let len: f64 = trace_length(d);
    if (len < 1e-06f64 || !(fpclassify(2, 1, -1i32, -2i32, 0, (len + w.thickness) as f64) <= 0)) {
        return false;
    }
    let mut angle: f64 = atan2(d.y, d.x);
    if angle < 0.0f64 {
        angle += 3.141592653589793f64;
    }
    if angle >= 3.141592653589793f64 - degree - 1e-10f64 {
        angle -= 3.141592653589793f64;
    }
    let back: bool = dot(v(cos(angle), sin(angle)), d) < 0.0f64;
    let a: V = if (back as i32) != 0 { w.b } else { w.a };
    let b: V = if (back as i32) != 0 { w.a } else { w.b };
    let u: V = v(
        d.x / (if (back as i32) != 0 { (-len) } else { len }),
        d.y / (if (back as i32) != 0 { (-len) } else { len }),
    );
    let n: V = perp(u);
    (*line) = FaceLine {
        a: a,
        b: b,
        u: u,
        normal: n,
        theta: precision(angle),
        offset: dot(n, a),
        lo: dot(u, a),
        hi: dot(u, b),
        width: w.thickness,
        index: index,
        ..zeroed()
    };
    return true;
}

unsafe extern "C" fn order_angle(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut FaceLine = a as *mut FaceLine;
    let y: *mut FaceLine = b as *mut FaceLine;
    return if (*x).theta == (*y).theta {
        ((*x).index - (*y).index)
    } else {
        (if (*x).theta < (*y).theta { (-1i32) } else { 1 })
    };
}

unsafe extern "C" fn order_offset(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut FaceLine = a as *mut FaceLine;
    let y: *mut FaceLine = b as *mut FaceLine;
    return if (*x).offset == (*y).offset {
        ((*x).index - (*y).index)
    } else {
        (if (*x).offset < (*y).offset {
            (-1i32)
        } else {
            1
        })
    };
}

unsafe extern "C" fn order_angle_offset(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut FaceLine = a as *mut FaceLine;
    let y: *mut FaceLine = b as *mut FaceLine;
    return if (*x).theta == (*y).theta {
        order_offset(a, b)
    } else {
        order_angle(a, b)
    };
}

unsafe extern "C" fn order_start(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut FaceLine = a as *mut FaceLine;
    let y: *mut FaceLine = b as *mut FaceLine;
    if (*x).group != (*y).group {
        return (*x).group - (*y).group;
    }
    return if (*x).lo == (*y).lo {
        ((*x).index - (*y).index)
    } else {
        (if (*x).lo < (*y).lo { (-1i32) } else { 1 })
    };
}

unsafe fn in_opening(l: *mut FaceLine, gaps: *mut Gap, n: i32) -> bool {
    let mid: V = mul(add((*l).a, (*l).b), 0.5f64);
    {
        let mut k: i32 = 0;
        'cycle1: while k < n {
            {
                let g: Gap = *gaps.offset(k as isize);
                if (*l).width >= g.width
                    || fabs(dot(g.n, mid) - g.offset) > g.width * 0.5f64
                    || fabs((*l).theta - atan2(g.u.y, g.u.x)) > degree
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = dot(g.u, (*l).a);
                let b: f64 = dot(g.u, (*l).b);
                if fmin(a, b) >= g.start - 1.0f64 && fmax(a, b) <= g.end + 1.0f64 {
                    return true;
                }
            }
            k += 1;
        }
    }
    return false;
}

/* Merge collinear fragments first. When bridging known walls, do this only
for matching thicknesses and remove narrow trim spanning the closed gap. */

unsafe fn merge_lines(walls: *mut WallTrace, count0: i32, gap: f64, bridge: bool) -> i32 {
    if count0 == 0 {
        return 0;
    }
    let lines: *mut FaceLine = (resize(
        null_mut::<c_void>(),
        ((count0 as usize) * size_of::<FaceLine>()),
    ) as *mut FaceLine);
    let gaps: *mut Gap = ((if (bridge as i32) != 0 {
        resize(null_mut::<c_void>(), ((count0 as usize) * size_of::<Gap>()))
    } else {
        null_mut::<c_void>()
    }) as *mut Gap);
    let result: *mut WallTrace = (resize(
        null_mut::<c_void>(),
        ((count0 as usize) * size_of::<WallTrace>()),
    ) as *mut WallTrace);
    let mut n: i32 = 0;
    let mut out: i32 = 0;
    let mut ng: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count0 {
            {
                if (!bridge
                    && trace_distance((*walls.offset(i as isize)).a, (*walls.offset(i as isize)).b)
                        < 0.25f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if line_of(lines.offset(n as isize), *walls.offset(i as isize), i) {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    qsort(
        lines as *mut c_void,
        n as usize,
        size_of::<FaceLine>(),
        order_angle as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        let mut j: i32 = 0;
        while i < n {
            {
                j = i + 1;
                while (j < n
                    && (*lines.offset(j as isize)).theta - (*lines.offset((j - 1) as isize)).theta
                        < degree
                            * (if (bridge as i32) != 0 {
                                0.5f64
                            } else {
                                0.25f64
                            }))
                {
                    j += 1;
                }
                let u: V = (*lines.offset(i as isize)).u;
                let normal: V = (*lines.offset(i as isize)).normal;
                {
                    let mut k: i32 = i;
                    while k < j {
                        {
                            let l: *mut FaceLine = lines.offset(k as isize);
                            (*l).offset = dot(
                                normal,
                                if (bridge as i32) != 0 {
                                    mul(add((*l).a, (*l).b), 0.5f64)
                                } else {
                                    (*l).a
                                },
                            );
                            let s: f64 = dot(u, (*l).a);
                            let t: f64 = dot(u, (*l).b);
                            (*l).lo = fmin(s, t);
                            (*l).hi = fmax(s, t);
                        }
                        k += 1;
                    }
                }
                qsort(
                    lines.offset(i as isize) as *mut c_void,
                    (j - i) as usize,
                    size_of::<FaceLine>(),
                    order_offset as *mut c_void,
                );
                {
                    let mut k: i32 = i;
                    let mut m: i32 = 0;
                    while k < j {
                        {
                            m = k + 1;
                            while (m < j
                                && (*lines.offset(m as isize)).offset
                                    - (*lines.offset((m - 1) as isize)).offset
                                    < (if (bridge as i32) != 0 { 0.5f64 } else { 0.1f64 })
                                        - 1e-07f64)
                            {
                                m += 1;
                            }
                            if bridge {
                                let mut first: [i32; 257] = [0; 257];
                                {
                                    let mut b: i32 = k;
                                    while b < m {
                                        {
                                            let w: i32 = clamp(
                                                floor(
                                                    (*lines.offset(b as isize)).width * 4.0f64
                                                        + 0.5f64,
                                                ),
                                                0.0f64,
                                                256.0f64,
                                            )
                                                as i32;
                                            if (*(&raw mut first as *mut i32).offset(w as isize))
                                                == 0
                                            {
                                                (*(&raw mut first as *mut i32)
                                                    .offset(w as isize)) = b + 1;
                                            }
                                            (*lines.offset(b as isize)).group =
                                                *(&raw mut first as *mut i32).offset(w as isize);
                                        }
                                        b += 1;
                                    }
                                }
                            }
                            qsort(
                                lines.offset(k as isize) as *mut c_void,
                                (m - k) as usize,
                                size_of::<FaceLine>(),
                                order_start as *mut c_void,
                            );
                            {
                                let mut h: i32 = k;
                                let mut until: i32 = 0;
                                while h < m {
                                    {
                                        until = h + 1;
                                        let mut sum: f64 = (*lines.offset(h as isize)).offset;
                                        while (until < m
                                            && (*lines.offset(until as isize)).group
                                                == (*lines.offset(h as isize)).group)
                                        {
                                            sum += (*lines.offset({
                                                let place = &raw mut until;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize))
                                            .offset;
                                        }
                                        let c: f64 = sum / ((until - h) as f64);
                                        let width: f64 = (*lines.offset(h as isize)).width;
                                        let base: V = mul(normal, c);
                                        {
                                            let mut f: i32 = h;
                                            let mut next: i32 = 0;
                                            while f < until {
                                                {
                                                    let a: f64 = (*lines.offset(f as isize)).lo;
                                                    let mut b: f64 = (*lines.offset(f as isize)).hi;
                                                    next = f + 1;
                                                    while (next < until
                                                        && (*lines.offset(next as isize)).lo
                                                            <= b + gap + 1e-07f64)
                                                    {
                                                        if (bridge as i32) != 0
                                                            && (*lines.offset(next as isize)).lo > b
                                                        {
                                                            (*gaps.offset({
                                                                let place = &raw mut ng;
                                                                let old = *place;
                                                                *place += 1;
                                                                old
                                                            }
                                                                as isize)) = Gap {
                                                                u: u,
                                                                n: normal,
                                                                offset: c,
                                                                start: b,
                                                                end: (*lines.offset(next as isize))
                                                                    .lo,
                                                                width: width,
                                                            };
                                                        }
                                                        b = fmax(
                                                            b,
                                                            (*lines.offset(next as isize)).hi,
                                                        );
                                                        next += 1;
                                                    }
                                                    (*result.offset({
                                                        let place = &raw mut out;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) =
                                                        if (bridge as i32) != 0 && next == f + 1 {
                                                            (*walls.offset(
                                                                (*lines.offset(f as isize)).index
                                                                    as isize,
                                                            ))
                                                        } else {
                                                            WallTrace {
                                                                a: add(mul(u, a), base),
                                                                b: add(mul(u, b), base),
                                                                thickness: width,
                                                            }
                                                        };
                                                }
                                                f = next;
                                            }
                                        }
                                    }
                                    h = until;
                                }
                            }
                        }
                        k = m;
                    }
                }
            }
            i = j;
        }
    }
    let mut kept: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < out {
            {
                let mut l: FaceLine = zeroed::<FaceLine>();
                if ng == 0
                    || ((line_of(&raw mut l, *result.offset(i as isize), i) as i32) != 0
                        && !in_opening(&raw mut l, gaps, ng))
                {
                    (*walls.offset({
                        let place = &raw mut kept;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *result.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    free(lines as *mut c_void);
    free(gaps as *mut c_void);
    free(result as *mut c_void);
    return kept;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Match {
    pub i: i32,
    pub j: i32,
    pub d: f64,
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn order_pair(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut Match = a as *mut Match;
    let q: *mut Match = b as *mut Match;
    if (*p).d != (*q).d {
        return if (*p).d < (*q).d { (-1i32) } else { 1 };
    }
    let x: f64 = precision((*p).hi - (*p).lo);
    let y: f64 = precision((*q).hi - (*q).lo);
    if x != y {
        return if x > y { (-1i32) } else { 1 };
    }
    return if (*p).i != (*q).i {
        ((*p).i - (*q).i)
    } else {
        ((*p).j - (*q).j)
    };
}

unsafe extern "C" fn order_range(a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut Range = a as *mut Range;
    let q: *mut Range = b as *mut Range;
    return (if (*p).start < (*q).start {
        (-1i32)
    } else {
        (((*p).start > (*q).start) as i32)
    });
}

unsafe fn face_position(l: *mut FaceLine, t: f64) -> V {
    return add((*l).a, mul((*l).u, t - (*l).lo));
}

unsafe fn project(src: *mut FaceLine, dst: *mut FaceLine, part: Range) -> Range {
    let a: f64 = dot((*dst).u, face_position(src, part.start));
    let b: f64 = dot((*dst).u, face_position(src, part.end));
    return Range {
        start: fmin(a, b),
        end: fmax(a, b),
    };
}

unsafe fn mark_used(l: *mut FaceLine, part: Range) {
    if (*l).n == (*l).cap {
        (*l).cap = if (*l).cap != 0 { ((*l).cap * 2) } else { 2 };
        (*l).used = (resize(
            (*l).used as *mut c_void,
            (((*l).cap as usize) * size_of::<Range>()),
        ) as *mut Range);
    }
    (*(*l).used.offset({
        let place = &raw mut (*l).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = part;
}

unsafe fn sixteenth(value: f64) -> f64 {
    return floor(value * 16.0f64 + 0.5f64) / 16.0f64;
}

unsafe fn midpoint_on(a: *mut FaceLine, b: *mut FaceLine, t: f64) -> V {
    let point0: V = face_position(a, t);
    return add(
        point0,
        mul((*a).normal, 0.5f64 * dot((*a).normal, sub((*b).a, point0))),
    );
}

unsafe fn pair_faces(walls: *mut WallTrace, count0: i32, o: TraceOptions) -> i32 {
    let lines: *mut FaceLine = (resize(
        null_mut::<c_void>(),
        ((count0 as usize) * size_of::<FaceLine>()),
    ) as *mut FaceLine);
    let mut pairs: *mut Match = null_mut::<Match>();
    let mut used: *mut Range = null_mut::<Range>();
    let mut n: i32 = 0;
    let mut np: i32 = 0;
    let mut cap: i32 = 0;
    let mut m: i32 = 0;
    let mut work: i32 = MAX_WORK;
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let l: *mut FaceLine = lines.offset(n as isize);
                if (line_of(l, *walls.offset(i as isize), i) as i32) != 0
                    && ((*l).hi - (*l).lo) + 1e-07f64 >= fmin(o.minimum, o.shortest)
                {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    qsort(
        lines as *mut c_void,
        n as usize,
        size_of::<FaceLine>(),
        order_angle_offset as *mut c_void,
    );
    'to_done: {
        'to_overflow: {
            {
                let mut i: i32 = 0;
                while i < n {
                    {
                        let a: *mut FaceLine = lines.offset(i as isize);
                        {
                            let mut j: i32 = i + 1;
                            'cycle3: while (j < n
                                && (*lines.offset(j as isize)).theta - (*a).theta <= degree)
                            {
                                {
                                    if {
                                        let place = &raw mut work;
                                        *place -= 1;
                                        *place
                                    } < 0
                                    {
                                        break 'to_overflow;
                                    }
                                    let b: *mut FaceLine = lines.offset(j as isize);
                                    if (*b).theta == (*a).theta
                                        && (*b).offset - (*a).offset > o.maximum + 0.5f64
                                    {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let da: f64 = dot((*a).normal, (*b).a) - (*a).offset;
                                    let db: f64 = dot((*a).normal, (*b).b) - (*a).offset;
                                    if fabs(da - db) > 0.5f64 {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let d: f64 = precision(fabs((da + db) * 0.5f64));
                                    if d < o.minimum - 0.01f64 || d > o.maximum + 0.01f64 {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let u: f64 = dot((*a).u, (*b).a);
                                    let v0: f64 = dot((*a).u, (*b).b);
                                    let start: f64 = fmax((*a).lo, fmin(u, v0));
                                    let end: f64 = fmin((*a).hi, fmax(u, v0));
                                    if (end - start) + 1e-07f64 < fmax(o.shortest, d) {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    if np >= MAX_PAIRS {
                                        break 'to_overflow;
                                    }
                                    if np == cap {
                                        cap = if cap != 0 { (cap * 2) } else { 128 };
                                        pairs = (resize(
                                            pairs as *mut c_void,
                                            ((cap as usize) * size_of::<Match>()),
                                        )
                                            as *mut Match);
                                    }
                                    (*pairs.offset({
                                        let place = &raw mut np;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = Match {
                                        i: i,
                                        j: j,
                                        d: d,
                                        lo: start,
                                        hi: end,
                                    };
                                }
                                j += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            if np != 0 {
                qsort(
                    pairs as *mut c_void,
                    np as usize,
                    size_of::<Match>(),
                    order_pair as *mut c_void,
                );
            }
            used = (resize(
                null_mut::<c_void>(),
                (((2 * MAX_TRACES + 1) as usize) * size_of::<Range>()),
            ) as *mut Range);
            {
                let mut i: i32 = 0;
                while i < np {
                    {
                        let pair: Match = *pairs.offset(i as isize);
                        let a: *mut FaceLine = lines.offset(pair.i as isize);
                        let b: *mut FaceLine = lines.offset(pair.j as isize);
                        let occupied: i32 = (*a).n + (*b).n;
                        if {
                            let place = &raw mut work;
                            *place = (*place) - occupied;
                            *place
                        } < 0
                        {
                            break 'to_overflow;
                        }
                        if (*a).n != 0 {
                            memcpy(
                                used as *mut c_void,
                                (*a).used as *mut c_void,
                                (((*a).n as usize) * size_of::<Range>()),
                            );
                        }
                        {
                            let mut k: i32 = 0;
                            while k < (*b).n {
                                (*used.offset(((*a).n + k) as isize)) =
                                    project(b, a, *(*b).used.offset(k as isize));
                                k += 1;
                            }
                        }
                        qsort(
                            used as *mut c_void,
                            occupied as usize,
                            size_of::<Range>(),
                            order_range as *mut c_void,
                        );
                        let mut start: f64 = pair.lo;
                        {
                            let mut k: i32 = 0;
                            while k <= occupied && start < pair.hi {
                                {
                                    let end: f64 = if k == occupied {
                                        pair.hi
                                    } else {
                                        fmin((*used.offset(k as isize)).start, pair.hi)
                                    };
                                    if (end - start) + 1e-07f64 >= fmax(o.shortest, pair.d) {
                                        if m >= MAX_TRACES {
                                            break 'to_overflow;
                                        }
                                        (*walls.offset({
                                            let place = &raw mut m;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) = WallTrace {
                                            a: midpoint_on(a, b, start),
                                            b: midpoint_on(a, b, end),
                                            thickness: sixteenth(pair.d),
                                        };
                                        let occupied0: Range = Range {
                                            start: start,
                                            end: end,
                                        };
                                        mark_used(a, occupied0);
                                        mark_used(b, project(a, b, occupied0));
                                    }
                                    if k < occupied {
                                        start = fmax(start, (*used.offset(k as isize)).end);
                                    }
                                }
                                k += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            break 'to_done;
        }
        m = -1i32;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            free((*lines.offset(i as isize)).used as *mut c_void);
            i += 1;
        }
    }
    free(lines as *mut c_void);
    free(pairs as *mut c_void);
    free(used as *mut c_void);
    return m;
}

unsafe fn extend_walls(walls: *mut WallTrace, n: i32, paired: bool, join: f64) {
    let result: *mut WallTrace = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<WallTrace>()),
    ) as *mut WallTrace);
    let dirs: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    let lengths: *mut f64 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*result.offset(i as isize)) = *walls.offset(i as isize);
                let d: V = sub((*walls.offset(i as isize)).b, (*walls.offset(i as isize)).a);
                (*lengths.offset(i as isize)) = trace_length(d);
                (*dirs.offset(i as isize)) = if (*lengths.offset(i as isize)) >= 1e-06f64 {
                    v(
                        d.x / (*lengths.offset(i as isize)),
                        d.y / (*lengths.offset(i as isize)),
                    )
                } else {
                    v(0.0f64, 0.0f64)
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: WallTrace = *walls.offset(i as isize);
                let u: V = *dirs.offset(i as isize);
                let mut best: [f64; 2] = [f64::INFINITY, f64::INFINITY];
                let reachA: f64 = join
                    + (if (paired as i32) != 0 {
                        (a.thickness * 0.5f64)
                    } else {
                        0.0f64
                    });
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < n {
                        {
                            if j == i {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let b: WallTrace = *walls.offset(j as isize);
                            let bdir: V = *dirs.offset(j as isize);
                            let den: f64 = cross(u, bdir);
                            if fabs(den) < 0.2f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let reachB: f64 = join
                                + (if (paired as i32) != 0 {
                                    (b.thickness * 0.5f64)
                                } else {
                                    0.0f64
                                });
                            {
                                let mut k: i32 = 0;
                                'cycle4: while k < 2 {
                                    {
                                        let end: V = if k != 0 { a.b } else { a.a };
                                        let t: f64 = cross(sub(b.a, end), bdir) / den;
                                        if fabs(t) > reachB + 1e-07f64
                                            || fabs(t)
                                                >= (*(&raw mut best as *mut f64).offset(k as isize))
                                                    - 1e-07f64
                                            || (if k != 0 { (-t) } else { t })
                                                > (*lengths.offset(i as isize)) * 0.5f64 + 1e-07f64
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let q: V = add(end, mul(u, t));
                                        let s: f64 = dot(sub(q, b.a), bdir);
                                        if (s < (-reachA) - 1e-07f64
                                            || s > (*lengths.offset(j as isize))
                                                + reachA
                                                + 1e-07f64)
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        (*(&raw mut best as *mut f64).offset(k as isize)) = fabs(t);
                                        (*(if k != 0 {
                                            (&raw mut (*result.offset(i as isize)).b)
                                        } else {
                                            (&raw mut (*result.offset(i as isize)).a)
                                        })) = if (*(&raw mut best as *mut f64).offset(k as isize))
                                            > 1e-06f64
                                        {
                                            q
                                        } else {
                                            end
                                        };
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
    if n != 0 {
        memcpy(
            walls as *mut c_void,
            result as *mut c_void,
            ((n as usize) * size_of::<WallTrace>()),
        );
    }
    free(result as *mut c_void);
    free(dirs as *mut c_void);
    free(lengths as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Junction {
    pub pos: V,
    pub sum: V,
    pub parent: i32,
    pub n: i32,
}
unsafe fn connection(a: *mut Junction, mut i: i32) -> i32 {
    while i != (*a.offset(i as isize)).parent {
        (*a.offset(i as isize)).parent =
            (*a.offset((*a.offset(i as isize)).parent as isize)).parent;
        i = (*a.offset(i as isize)).parent;
    }
    return i;
}

unsafe fn join_tips(walls: *mut WallTrace, n: i32, mut tolerance: f64) {
    tolerance += 1e-07f64;
    let size: i32 = 2 * n;
    let a: *mut Junction = (resize(
        null_mut::<c_void>(),
        ((size as usize) * size_of::<Junction>()),
    ) as *mut Junction);
    {
        let mut i: i32 = 0;
        while i < size {
            (*a.offset(i as isize)) = Junction {
                pos: if (i % 2) != 0 {
                    (*walls.offset((i / 2) as isize)).b
                } else {
                    (*walls.offset((i / 2) as isize)).a
                },
                sum: zeroed::<V>(),
                parent: i,
                n: 0,
            };
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < size {
            {
                let p: V = (*a.offset(i as isize)).pos;
                {
                    let mut j: i32 = (i / 2 + 1) * 2;
                    'cycle3: while j < size {
                        {
                            let q: V = (*a.offset(j as isize)).pos;
                            if fabs(q.x - p.x) > tolerance
                                || fabs(q.y - p.y) > tolerance
                                || trace_distance(p, q) > tolerance
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let j0: i32 = connection(a, j);
                            let i0: i32 = connection(a, i);
                            (*a.offset(i0 as isize)).parent = j0;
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
        while i < size {
            {
                let group: *mut Junction = a.offset(connection(a, i) as isize);
                (*group).sum = add((*group).sum, (*a.offset(i as isize)).pos);
                (*group).n += 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < size {
            {
                let group: *mut Junction = a.offset(connection(a, i) as isize);
                if (*group).n > 1 {
                    (*(if (i % 2) != 0 {
                        (&raw mut (*walls.offset((i / 2) as isize)).b)
                    } else {
                        (&raw mut (*walls.offset((i / 2) as isize)).a)
                    })) = v(
                        (*group).sum.x / ((*group).n as f64),
                        (*group).sum.y / ((*group).n as f64),
                    );
                }
            }
            i += 1;
        }
    }
    free(a as *mut c_void);
}

unsafe fn rounded(p: V) -> V {
    return v(sixteenth(p.x), sixteenth(p.y));
}

#[no_mangle]
pub unsafe extern "C" fn trace_cad_walls(
    input: *mut WallTrace,
    mut n: i32,
    options: TraceOptions,
    out: *mut *mut WallTrace,
) -> i32 {
    (*out) = null_mut::<WallTrace>();
    let o: TraceOptions = options;
    if (n < 0
        || n > MAX_SEGMENTS
        || (input.is_null() && n != 0)
        || o.minimum < 0.1f64
        || o.maximum < o.minimum
        || o.maximum > 60.0f64
        || o.thickness <= 0.0f64
        || o.thickness > 60.0f64
        || o.join < 0.0f64
        || o.shortest < 1.0f64
        || o.gap < 0.0f64
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (o.minimum + o.maximum + o.thickness + o.join + o.shortest + o.gap) as f64,
        ) <= 0))
    {
        return -1i32;
    }
    if n == 0 {
        return 0;
    }
    let walls: *mut WallTrace = (resize(
        null_mut::<c_void>(),
        (((if n > MAX_TRACES { n } else { MAX_TRACES }) as usize) * size_of::<WallTrace>()),
    ) as *mut WallTrace);
    let mut ref_: i32 = 0;
    let mut max_len: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let len: f64 = precision(trace_distance(
                    (*input.offset(i as isize)).a,
                    (*input.offset(i as isize)).b,
                ));
                if len > max_len {
                    max_len = len;
                    ref_ = i;
                }
            }
            i += 1;
        }
    }
    let origin: V = (*input.offset(ref_ as isize)).a;
    let axis: V = unit(sub((*input.offset(ref_ as isize)).b, origin));
    let normal: V = perp(axis);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = sub((*input.offset(i as isize)).a, origin);
                let b: V = sub((*input.offset(i as isize)).b, origin);
                (*walls.offset(i as isize)) = WallTrace {
                    a: v(precision(dot(a, axis)), precision(dot(a, normal))),
                    b: v(precision(dot(b, axis)), precision(dot(b, normal))),
                    thickness: 0.0f64,
                };
            }
            i += 1;
        }
    }
    n = merge_lines(walls, n, o.join, false);
    let mut m: i32 = 0;
    if o.pairs {
        m = pair_faces(walls, n, o);
        if m > 0 {
            m = merge_lines(walls, m, o.maximum + o.join, true);
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < n {
                if trace_distance((*walls.offset(i as isize)).a, (*walls.offset(i as isize)).b)
                    + 1e-07f64
                    >= o.shortest
                {
                    (*walls.offset(i as isize)).thickness = o.thickness;
                    (*walls.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *walls.offset(i as isize);
                }
                i += 1;
            }
        }
    }
    if m <= 0 || m > MAX_TRACES {
        free(walls as *mut c_void);
        return if m == 0 { 0 } else { (-1i32) };
    }
    extend_walls(walls, m, o.pairs, o.join);
    join_tips(walls, m, o.join);
    if o.gap > 0.0f64 {
        m = merge_lines(walls, m, o.gap, true);
    }
    let mut count0: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < m {
            {
                let mut w: WallTrace = *walls.offset(i as isize);
                w.a = rounded(add(origin, add(mul(axis, w.a.x), mul(normal, w.a.y))));
                w.b = rounded(add(origin, add(mul(axis, w.b.x), mul(normal, w.b.y))));
                if trace_distance(w.a, w.b) >= 1.0f64 {
                    (*walls.offset({
                        let place = &raw mut count0;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = w;
                }
            }
            i += 1;
        }
    }
    (*out) = walls;
    return count0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LineSource {
    pub imported: *mut Json,
    pub layers: *mut Json,
    pub options: *mut Json,
    pub include: *mut bool,
    pub segments: *mut WallTrace,
    pub n: i32,
    pub cap: i32,
    pub too_many: bool,
}
unsafe fn clear_source(source: *mut LineSource) {
    drop((*source).layers);
    drop((*source).options);
    free((*source).include as *mut c_void);
    free((*source).segments as *mut c_void);
    (*source) = zeroed::<LineSource>();
}

unsafe fn wall_layer(mut name: *mut i8) -> bool {
    while (*name) != 0 {
        if _strnicmp(name, c"wall".as_ptr().cast_mut(), 4usize) == 0
            || _strnicmp(name, c"mur".as_ptr().cast_mut(), 3usize) == 0
            || _strnicmp(name, c"wand".as_ptr().cast_mut(), 4usize) == 0
        {
            return true;
        }
        name = name.add(1);
    }
    return false;
}

unsafe fn add_segment(source: *mut LineSource, a: V, b: V) -> bool {
    if dist(a, b) < 0.25f64 {
        return true;
    }
    if ((*source).n >= MAX_SEGMENTS
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (a.x + a.y + b.x + b.y) as f64) <= 0)
        || length(a) > 100000000.0f64
        || length(b) > 100000000.0f64)
    {
        (*source).too_many = true;
        return false;
    }
    if (*source).cap == (*source).n {
        (*source).cap = if (*source).cap != 0 {
            ((*source).cap * 2)
        } else {
            64
        };
        (*source).segments = (resize(
            (*source).segments as *mut c_void,
            (((*source).cap as usize) * size_of::<WallTrace>()),
        ) as *mut WallTrace);
    }
    (*(*source).segments.offset({
        let place = &raw mut (*source).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = WallTrace {
        a: a,
        b: b,
        thickness: 0.0f64,
    };
    return true;
}

unsafe extern "C" fn imported_lines(ctx: *mut c_void, e: *mut ImportElement) -> bool {
    let s: *mut LineSource = ctx as *mut LineSource;
    if (*e).kind != IMPORT_PATH
        || ((*e).hatch as i32) != 0
        || !(*(*s)
            .include
            .offset((num((*e).source, c"l".as_ptr().cast_mut()) as i32) as isize))
    {
        return true;
    }
    {
        let mut i: i32 = 1;
        while i < (*e).n {
            if !add_segment(
                s,
                *(*e).points.offset((i - 1) as isize),
                *(*e).points.offset(i as isize),
            ) {
                return false;
            }
            i += 1;
        }
    }
    return (!(*e).closed
        || (*e).n < 3
        || (add_segment(
            s,
            *(*e).points.offset(((*e).n - 1) as isize),
            *(*e).points.offset(0isize),
        ) as i32)
            != 0);
}

unsafe fn traceable(o: *mut Json) -> bool {
    return (here(o) as i32) != 0
        && ((is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polyline".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32) != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polygon".as_ptr().cast_mut(),
            ) as i32)
                != 0)
        && get(o, c"hatchSpacing".as_ptr().cast_mut()).is_null()
        && count(get(o, c"pts".as_ptr().cast_mut())) >= 2
        && strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0;
}

unsafe fn collect_segments(s: *mut LineSource) {
    (*s).n = 0;
    (*s).too_many = false;
    if !(*s).imported.is_null() {
        let data: *mut Json = cad_source_data(plan(), (*s).imported);
        let layers: *mut Json = get(data, c"layers".as_ptr().cast_mut());
        if count(layers) > IMPORT_LAYER_LIMIT {
            (*s).too_many = true;
            return;
        }
        if count(layers) == 0 {
            return;
        }
        (*s).include = (resize(
            (*s).include as *mut c_void,
            ((count(layers) as usize) * size_of::<bool>()),
        ) as *mut bool);
        {
            let mut i: i32 = 0;
            while i < count(layers) {
                (*(*s).include.offset(i as isize)) = !cad_layer_hidden(
                    (*s).options,
                    text(at(layers, i), c"name".as_ptr().cast_mut()),
                );
                i += 1;
            }
        }
        if !visit_import(
            plan(),
            (*s).imported,
            false,
            null_mut::<i32>(),
            imported_lines as *mut c_void,
            s as *mut c_void,
        ) {
            (*s).too_many = true;
        }
    } else {
        {
            let mut i: i32 = 0;
            'cycle2: while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                    if !traceable(o) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    {
                        let mut j: i32 = 1;
                        while j < count(pts) {
                            if !add_segment(s, xy(at(pts, j - 1)), xy(at(pts, j))) {
                                return;
                            }
                            j += 1;
                        }
                    }
                    if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
                        && count(pts) > 2
                        && !add_segment(s, xy(at(pts, count(pts) - 1)), xy(at(pts, 0)))
                    {
                        return;
                    }
                }
                i += 1;
            }
        }
    }
}

unsafe fn select_source(s: *mut LineSource, imported: *mut Json) {
    clear_source(s);
    (*s).imported = imported;
    if !imported.is_null() {
        (*s).layers = node(ARRAY);
        (*s).options = node(OBJECT);
        let data: *mut Json = cad_source_data(plan(), imported);
        let layers: *mut Json = get(data, c"layers".as_ptr().cast_mut());
        let shapes: *mut Json = get(data, c"shapes".as_ptr().cast_mut());
        if count(layers) > IMPORT_LAYER_LIMIT {
            (*s).too_many = true;
            return;
        }
        let counts: *mut i32 =
            (calloc((count(layers) as usize) + 1usize, size_of::<i32>()) as *mut i32);
        if counts.is_null() {
            (*s).too_many = true;
            return;
        }
        {
            let mut i: i32 = 0;
            while i < count(shapes) {
                {
                    let o: *mut Json = at(shapes, i);
                    let index: f64 = num(o, c"l".as_ptr().cast_mut());
                    if ((is(o, c"t".as_ptr().cast_mut(), c"pl".as_ptr().cast_mut()) as i32) != 0
                        && get(o, c"h".as_ptr().cast_mut()).is_null()
                        && count(get(o, c"p".as_ptr().cast_mut())) >= 4
                        && index >= 0.0f64
                        && index < (count(layers) as f64))
                    {
                        *counts.offset((index as i32) as isize) += 1;
                    }
                }
                i += 1;
            }
        }
        let mut prefer: bool = false;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(layers) {
                {
                    if (*counts.offset(i as isize)) == 0 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let l: *mut Json = push((*s).layers, copy(at(layers, i)));
                    setnum(
                        l,
                        c"count".as_ptr().cast_mut(),
                        *counts.offset(i as isize) as f64,
                    );
                    let name: *mut i8 = text(l, c"name".as_ptr().cast_mut());
                    if (wall_layer(name) as i32) != 0 && !cad_layer_hidden(imported, name) {
                        prefer = true;
                    }
                }
                i += 1;
            }
        }
        free(counts as *mut c_void);
        let hidden: *mut Json = put((*s).options, c"hidden".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut j: i32 = 0;
            while j < count((*s).layers) {
                {
                    let name: *mut i8 = text(at((*s).layers, j), c"name".as_ptr().cast_mut());
                    if (cad_layer_hidden(imported, name) as i32) != 0
                        || ((prefer as i32) != 0 && !wall_layer(name))
                    {
                        push(hidden, string_value(name));
                    }
                }
                j += 1;
            }
        }
    }
    collect_segments(s);
}

unsafe fn hide_sources(s: *mut LineSource) {
    if (*s).imported.is_null() {
        return;
    }
    let a: *mut Json = ensure((*s).imported, c"hidden".as_ptr().cast_mut(), ARRAY);
    {
        let mut i: i32 = 0;
        while i < count((*s).layers) {
            {
                let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
                if !cad_layer_hidden((*s).options, name) && !cad_layer_hidden((*s).imported, name) {
                    push(a, string_value(name));
                }
            }
            i += 1;
        }
    }
}

/* Use the regular wall command so intersections split at crossings and
existing walls or openings aren't duplicated. Roll back excessive cuts. */

unsafe fn add_traces(walls: *mut WallTrace, n: i32) -> i32 {
    if n <= 0 {
        return n;
    }
    let mut added: i32 = 0;
    let p: *mut Json = plan();
    let existing: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let before: i32 = count(existing);
    let level: *mut i8 = level_id();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let w: WallTrace = *walls.offset(i as isize);
                let mut free_count: i32 = 0;
                let mut cover: *mut Json = null_mut::<Json>();
                let free_parts: *mut FreeWallInterval = wall_spans(
                    p,
                    level,
                    w.a,
                    w.b,
                    false,
                    &raw mut cover,
                    &raw mut free_count,
                );
                free(free_parts as *mut c_void);
                if free_count == 0
                    && !is(
                        cover,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (count(existing) - before) + free_count > 8192 {
                    travel(&raw mut app.doc, 0);
                    select_one(null_mut::<Json>());
                    refresh();
                    return -1i32;
                }
                if !wall_add(p, level, w.a, w.b, w.thickness, c"wall".as_ptr().cast_mut()).is_null()
                {
                    added += 1;
                }
            }
            i += 1;
        }
    }
    return added;
}

#[no_mangle]
pub unsafe extern "C" fn walls_from_cad(
    pairs: bool,
    thickness: f64,
    min_width: f64,
    max_width: f64,
    join: f64,
    min_length: f64,
    gap: f64,
) -> i32 {
    let opt: TraceOptions = TraceOptions {
        pairs: pairs,
        thickness: thickness,
        minimum: min_width,
        maximum: max_width,
        join: join,
        shortest: min_length,
        gap: gap,
    };
    let mut s: LineSource = zeroed::<LineSource>();
    select_source(
        &raw mut s,
        (if (here(app.sel) as i32) != 0 && !cad_source_data(plan(), app.sel).is_null() {
            app.sel
        } else {
            null_mut::<Json>()
        }),
    );
    let mut walls: *mut WallTrace = null_mut::<WallTrace>();
    let n: i32 = if (s.too_many as i32) != 0 {
        (-1i32)
    } else {
        trace_cad_walls(s.segments, s.n, opt, &raw mut walls)
    };
    let added: i32 = add_traces(walls, n);
    free(walls as *mut c_void);
    clear_source(&raw mut s);
    return added;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Conversion {
    pub draft: *mut Json,
    pub source: LineSource,
    pub walls: *mut WallTrace,
    pub n: i32,
    pub stamp: u64,
}
unsafe fn configure_source(c: *mut Conversion, key: *mut i8) {
    let o: *mut Json = find_id(get(plan(), c"cadImports".as_ptr().cast_mut()), key);
    if (o != (*c).source.imported || (o.is_null() && (*c).source.segments.is_null()))
        && (o.is_null() || (here(o) as i32) != 0)
    {
        select_source(&raw mut (*c).source, o);
        (*c).stamp = 0u64;
    }
}

unsafe extern "C" fn trace_controls(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let c: *mut Conversion = ctx as *mut Conversion;
    let key: *mut i8 = if !get(changes, c"source".as_ptr().cast_mut()).is_null() {
        text(changes, c"source".as_ptr().cast_mut())
    } else {
        text((*c).draft, c"source".as_ptr().cast_mut())
    };
    configure_source(c, key);
    let source: *mut LineSource = &raw mut (*c).source;
    if ((flag(changes, c"_layers".as_ptr().cast_mut()) as i32) != 0
        && !(*source).imported.is_null()
        && (edit_import_layers(
            h,
            (*source).layers,
            null_mut::<Json>(),
            (*source).options,
            CAD_MAP_WALLS,
        ) as i32)
            != 0)
    {
        collect_segments(source);
        (*c).stamp = 0u64;
    }
    let mut page: [u16; 64] = [0; 64];
    GetDlgItemTextW(
        h,
        12,
        &raw mut page as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
    );
    if wcscmp(&raw mut page as *mut u16, wide_ptr!("Source")) != 0 {
        return;
    }
    let pairs: bool = !is(
        if !get(changes, c"mode".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*c).draft
        },
        c"mode".as_ptr().cast_mut(),
        c"centerlines".as_ptr().cast_mut(),
    );
    EnableWindow(GetDlgItem(h, 301), (count((*source).layers) > 0) as i32);
    EnableWindow(GetDlgItem(h, 303), !pairs as i32);
    EnableWindow(GetDlgItem(h, 304), pairs as i32);
    EnableWindow(GetDlgItem(h, 305), pairs as i32);
    EnableWindow(
        GetDlgItem(h, 307),
        (((*source).imported != (null_mut::<c_void>() as *mut Json)) as i32),
    );
}

unsafe fn compute_traces(c: *mut Conversion, opts: *mut Json) {
    configure_source(c, text(opts, c"source".as_ptr().cast_mut()));
    let stamp: u64 = json_stamp(0u64, opts);
    if stamp != 0 && (*c).stamp == stamp {
        return;
    }
    (*c).stamp = stamp;
    let a: f64 = num(opts, c"min".as_ptr().cast_mut());
    let b: f64 = num(opts, c"max".as_ptr().cast_mut());
    let o: TraceOptions = TraceOptions {
        pairs: !is(
            opts,
            c"mode".as_ptr().cast_mut(),
            c"centerlines".as_ptr().cast_mut(),
        ),
        thickness: num(opts, c"thickness".as_ptr().cast_mut()),
        minimum: fmin(a, b),
        maximum: fmax(a, b),
        join: num(opts, c"join".as_ptr().cast_mut()),
        shortest: num(opts, c"length".as_ptr().cast_mut()),
        gap: num(opts, c"gap".as_ptr().cast_mut()),
    };
    free((*c).walls as *mut c_void);
    (*c).walls = null_mut::<WallTrace>();
    (*c).n = if ((*c).source.too_many as i32) != 0 {
        (-1i32)
    } else {
        trace_cad_walls((*c).source.segments, (*c).source.n, o, &raw mut (*c).walls)
    };
}

unsafe fn preview_tip(pos: V, offset: V, zoom: f64) -> tagPOINT {
    let p: V = add(offset, mul(pos, zoom));
    return tagPOINT {
        x: round(p.x) as i32,
        y: round(p.y) as i32,
    };
}

unsafe extern "C" fn trace_preview(
    dc: *mut c_void,
    mut rect: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let c: *mut Conversion = ctx as *mut Conversion;
    compute_traces(c, draft);
    FillRect(dc, &raw mut rect, GetSysColorBrush(5));
    SetBkMode(dc, 1);
    SetTextColor(dc, GetSysColor(8));
    let mut tm: tagTEXTMETRICW = zeroed::<tagTEXTMETRICW>();
    GetTextMetricsW(dc, &raw mut tm);
    let mut message: tagRECT = rect;
    message.top = {
        let place = &raw mut rect.bottom;
        *place = (*place) - 3 * (tm.tmHeight + 3);
        *place
    };
    let mut caption: [u16; 384] = [0; 384];
    let mut b: Bounds = zeroed::<Bounds>();
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*c).source.n {
            {
                let w: WallTrace = *(*c).source.segments.offset(i as isize);
                include(&raw mut b, w.a);
                include(&raw mut b, w.b);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*c).n {
            total += dist(
                (*(*c).walls.offset(i as isize)).a,
                (*(*c).walls.offset(i as isize)).b,
            );
            i += 1;
        }
    }
    if (*c).n < 0 {
        wcscpy(
            &raw mut caption as *mut u16,
            wide_ptr!("Too many segments. Choose fewer layers."),
        );
    } else if (*c).n == 0 {
        wcscpy(
            &raw mut caption as *mut u16,
            if (is(
                draft,
                c"mode".as_ptr().cast_mut(),
                c"centerlines".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                wide_ptr!("No lines long enough.")
            } else {
                wide_ptr!("No wall pairs found. Check layers or spacing.")
            },
        );
    } else {
        let mut size: [i8; 64] = [0; 64];
        let mut distance0: [u16; 96] = [0; 96];
        plan_length(&raw mut size as *mut i8, total, plan());
        wide(
            &raw mut distance0 as *mut u16,
            ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
            &raw mut size as *mut i8,
        );
        swprintf(
            &raw mut caption as *mut u16,
            (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d wall%ls\n%ls in all"),
            (*c).n,
            if (*c).n == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
            &raw mut distance0 as *mut u16,
        );
    }
    DrawTextW(
        dc,
        &raw mut caption as *mut u16,
        -1i32,
        &raw mut message,
        ((1 | 2048) | 16) as u32,
    );
    if !b.valid || rect.right - rect.left < 30 || rect.bottom - rect.top < 30 {
        return;
    }
    let save: i32 = SaveDC(dc);
    IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
    let size: V = sub(b.hi, b.lo);
    let zoom: f64 = fmin(
        ((rect.right - rect.left - 28) as f64) / fmax(1.0f64, size.x),
        ((rect.bottom - rect.top - 28) as f64) / fmax(1.0f64, size.y),
    );
    let offset: V = sub(
        v(
            ((rect.right + rect.left) as f64) * 0.5f64,
            ((rect.bottom + rect.top) as f64) * 0.5f64,
        ),
        mul(add(b.hi, b.lo), zoom * 0.5f64),
    );
    SelectObject(dc, GetStockObject(19));
    SetDCPenColor(dc, GetSysColor(17));
    {
        let mut i: i32 = 0;
        while i < (*c).source.n {
            {
                let w: WallTrace = *(*c).source.segments.offset(i as isize);
                let a: tagPOINT = preview_tip(w.a, offset, zoom);
                let end: tagPOINT = preview_tip(w.b, offset, zoom);
                MoveToEx(dc, a.x, a.y, null_mut::<tagPOINT>());
                LineTo(dc, end.x, end.y);
            }
            i += 1;
        }
    }
    SelectObject(dc, GetStockObject(18));
    SetDCPenColor(
        dc,
        ((((47u8 as i32) | (((125u8 as u16) as i32) << 8)) as u32) | ((225u8 as u32) << 16)),
    );
    SetDCBrushColor(
        dc,
        ((((162u8 as i32) | (((197u8 as u16) as i32) << 8)) as u32) | ((242u8 as u32) << 16)),
    );
    {
        let mut i: i32 = 0;
        while i < (*c).n {
            {
                let w: WallTrace = *(*c).walls.offset(i as isize);
                let side: V = mul(perp(unit(sub(w.b, w.a))), w.thickness * 0.5f64);
                let mut q: [tagPOINT; 4] = [
                    preview_tip(add(w.a, side), offset, zoom),
                    preview_tip(add(w.b, side), offset, zoom),
                    preview_tip(sub(w.b, side), offset, zoom),
                    preview_tip(sub(w.a, side), offset, zoom),
                ];
                Polygon(dc, &raw mut q as *mut tagPOINT, 4);
            }
            i += 1;
        }
    }
    if save != 0 {
        RestoreDC(dc, save);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_walls_available() -> bool {
    let items: *mut Json = get(plan(), c"cadImports".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(items) {
            if (here(at(items, i)) as i32) != 0 && !cad_source_data(plan(), at(items, i)).is_null()
            {
                return true;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            if traceable(selected_at(i)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn convert_cad_walls() -> bool {
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CadWallsRecord726 {
        pub single: bool,
        pub hide: bool,
        pub minimum: f64,
        pub maximum: f64,
        pub gap: f64,
    }
    static mut last: CadWallsRecord726 = unsafe {
        CadWallsRecord726 {
            single: false,
            hide: false,
            minimum: 2.0f64,
            maximum: 16.0f64,
            gap: 0.0f64,
        }
    };
    let items: *mut Json = get(plan(), c"cadImports".as_ptr().cast_mut());
    let sources: *mut Json = node(ARRAY);
    let mut initial: *mut i8 = null_mut::<i8>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            if traceable(selected_at(i)) {
                let entry: *mut Json = push(sources, node(OBJECT));
                setstr(
                    entry,
                    c"id".as_ptr().cast_mut(),
                    c"_selection".as_ptr().cast_mut(),
                );
                setstr(
                    entry,
                    c"name".as_ptr().cast_mut(),
                    c"Selected CAD objects".as_ptr().cast_mut(),
                );
                initial = id(entry);
                break 'cycle1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !here(o) || cad_source_data(plan(), o).is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let entry: *mut Json = push(sources, node(OBJECT));
                setstr(entry, c"id".as_ptr().cast_mut(), id(o));
                setstr(
                    entry,
                    c"name".as_ptr().cast_mut(),
                    text(o, c"name".as_ptr().cast_mut()),
                );
                if initial.is_null() || (selected(o) as i32) != 0 {
                    initial = id(o);
                }
            }
            i += 1;
        }
    }
    if initial.is_null() {
        drop(sources);
        notice(wide_ptr!(
            "Import a drawing on this floor or select CAD lines and polylines to convert."
        ));
        return false;
    }
    let draft: *mut Json = node(OBJECT);
    setstr(draft, c"source".as_ptr().cast_mut(), initial);
    setstr(
        draft,
        c"mode".as_ptr().cast_mut(),
        if (last.single as i32) != 0 {
            c"centerlines".as_ptr().cast_mut()
        } else {
            c"pairs".as_ptr().cast_mut()
        },
    );
    setnum(
        draft,
        c"thickness".as_ptr().cast_mut(),
        clamp(
            number(
                settings(plan()),
                c"exteriorWallThickness".as_ptr().cast_mut(),
                6.0f64,
            ),
            0.5f64,
            48.0f64,
        ),
    );
    setnum(draft, c"min".as_ptr().cast_mut(), last.minimum);
    setnum(draft, c"max".as_ptr().cast_mut(), last.maximum);
    setnum(draft, c"join".as_ptr().cast_mut(), 1.0f64);
    setnum(draft, c"length".as_ptr().cast_mut(), 6.0f64);
    setnum(draft, c"gap".as_ptr().cast_mut(), last.gap);
    setbool(draft, c"hide".as_ptr().cast_mut(), last.hide);
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Source"),
            path: c"source".as_ptr().cast_mut(),
            label: wide_ptr!("Drawing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: sources,
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_layers".as_ptr().cast_mut(),
            label: wide_ptr!("Layers with wall lines"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Select Layers...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"mode".as_ptr().cast_mut(),
            label: wide_ptr!("Lines are"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"pairs=Wall faces (double lines)|centerlines=Centerlines (single lines)"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Centerline wall thickness"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 0.5f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"min".as_ptr().cast_mut(),
            label: wide_ptr!("Thinnest wall"),
            type_: POSITIVE,
            initial: 2.0f64,
            min: 0.5f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"max".as_ptr().cast_mut(),
            label: wide_ptr!("Thickest wall"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 1.0f64,
            max: 60.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"gap".as_ptr().cast_mut(),
            label: wide_ptr!("Close gaps up to"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"hide".as_ptr().cast_mut(),
            label: wide_ptr!("Hide converted drawing layers"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"join".as_ptr().cast_mut(),
            label: wide_ptr!("Join tolerance"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Minimum wall length"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 1.0f64,
            max: 120000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"_note".as_ptr().cast_mut(),
            label: wide_ptr!("Door and window gaps"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Set the gap to zero to keep openings.".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"_limit".as_ptr().cast_mut(),
            label: wide_ptr!("Limits"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"16,384 segments and 4,096 walls per conversion."
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let mut c: Conversion = Conversion {
        draft: draft,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Convert CAD to Walls"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..zeroed()
    };
    ui.context = &raw mut c as *mut c_void;
    ui.on_edit = trace_controls as *mut c_void;
    ui.diagram = trace_preview as *mut c_void;
    configure_source(&raw mut c, initial);
    let mut added: i32 = 0;
    if inspect_settings(&raw mut ui) {
        last.single = is(
            draft,
            c"mode".as_ptr().cast_mut(),
            c"centerlines".as_ptr().cast_mut(),
        );
        last.minimum = num(draft, c"min".as_ptr().cast_mut());
        last.maximum = num(draft, c"max".as_ptr().cast_mut());
        last.gap = num(draft, c"gap".as_ptr().cast_mut());
        last.hide = flag(draft, c"hide".as_ptr().cast_mut());
        compute_traces(&raw mut c, draft);
        added = add_traces(c.walls, c.n);
        if added > 0 {
            if last.hide {
                hide_sources(&raw mut c.source);
            }
            select_one(null_mut::<Json>());
        } else if added < 0 {
            notice(wide_ptr!(
                "This conversion is too large. Select fewer layers or lines."
            ));
        } else if c.n != 0 {
            notice(wide_ptr!(
                "The selected lines are already covered by walls."
            ));
        } else {
            notice(wide_ptr!(
                "No walls found. Check the drawing, layers, line type and thickness range."
            ));
        }
    }
    clear_source(&raw mut c.source);
    free(c.walls as *mut c_void);
    drop(sources);
    drop(draft);
    return added > 0;
}
