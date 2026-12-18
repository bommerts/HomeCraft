use crate::*;
const TRACE_LIMIT: i32 = 32768;
const FRONT_LIMIT: i32 = 2048;
#[repr(C)]
#[derive(Copy, Clone)]
struct Segment {
    pub a: V,
    pub b: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Trace {
    pub normal: V,
    pub dir: V,
    pub intercept: f64,
    pub speed: f64,
    pub start: f64,
    pub change: f64,
    pub after: f64,
    pub edge: i32,
    pub stage: i32,
    pub n: i32,
    pub cap: i32,
    pub segments: *mut Segment,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Corner {
    pub in_: *mut Trace,
    pub out: *mut Trace,
    pub start: V,
    pub zero: V,
    pub velocity: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Front {
    pub corners: *mut Corner,
    pub n: i32,
    pub area: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Wave {
    pub fronts: [Front; 2048],
    pub n: i32,
    pub trace: [Trace; 1024],
    pub traces: i32,
    pub segments: i32,
    pub height: f64,
    pub work: u64,
    pub failed: bool,
}
const PITCH_EVENT: i32 = 0;
const EDGE_EVENT: i32 = 1;
const SPLIT_EVENT: i32 = 2;
const FINISHED: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
struct Event {
    pub type_: i32,
    pub time: f64,
    pub loop_: i32,
    pub i: i32,
    pub other: i32,
    pub j: i32,
    pub edge: *mut Trace,
}
unsafe fn position(c: Corner, h: f64) -> V {
    return add(c.zero, mul(c.velocity, h));
}

unsafe fn intersection(a: V, b: V, da: f64, db: f64) -> V {
    let det: f64 = cross(a, b);
    return v((da * b.y - db * a.y) / det, (db * a.x - da * b.x) / det);
}

unsafe fn vertex(a: *mut Trace, b: *mut Trace, p: V, height: f64) -> Corner {
    let mut velocity: V = zeroed::<V>();
    if fabs(cross((*a).normal, (*b).normal)) > 1e-09f64 {
        velocity = intersection((*a).normal, (*b).normal, (*a).speed, (*b).speed);
    } else if dot((*a).normal, (*b).normal) > 0.0f64 {
        velocity = mul((*a).normal, ((*a).speed + (*b).speed) * 0.5f64);
    }
    return Corner {
        in_: a,
        out: b,
        start: p,
        zero: sub(p, mul(velocity, height)),
        velocity: velocity,
    };
}

unsafe fn segment(w: *mut Wave, r: *mut Trace, a: V, b: V) {
    if (*r).speed == 0.0 || dist(a, b) <= 0.0001f64 {
        return;
    }
    if ((*w).segments >= TRACE_LIMIT
        || (*r).n >= 4096
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (a.x + a.y + b.x + b.y) as f64) <= 0))
    {
        (*w).failed = true;
        return;
    }
    if (*r).n == (*r).cap {
        (*r).cap = if (*r).cap != 0 { (2 * (*r).cap) } else { 8 };
        (*r).segments = (resize(
            (*r).segments as *mut c_void,
            (size_of::<Segment>() * ((*r).cap as usize)),
        ) as *mut Segment);
    }
    (*(*r).segments.offset({
        let place = &raw mut (*r).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Segment { a: a, b: b };
    (*w).segments += 1;
}

unsafe fn finish_vertex(w: *mut Wave, c: Corner, p: V) {
    segment(w, c.in_, c.start, p);
    segment(w, c.out, c.start, p);
}

unsafe fn pop_front(w: *mut Wave, k: i32) {
    free((*(&raw mut (*w).fronts as *mut Front).offset(k as isize)).corners as *mut c_void);
    (*w).n -= 1;
    memmove(
        (&raw mut (*w).fronts as *mut Front).offset(k as isize) as *mut c_void,
        (&raw mut (*w).fronts as *mut Front)
            .offset(k as isize)
            .offset(1isize) as *mut c_void,
        (size_of::<Front>() * (((*w).n - k) as usize)),
    );
}

unsafe fn close_front(w: *mut Wave, k: i32) {
    let f: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let u: Corner = *f.corners.offset(i as isize);
                let p: V = position(u, (*w).height);
                if f.n > 1 {
                    segment(
                        w,
                        u.out,
                        p,
                        position(*f.corners.offset(((i + 1) % f.n) as isize), (*w).height),
                    );
                }
                finish_vertex(w, u, p);
            }
            i += 1;
        }
    }
    pop_front(w, k);
}

unsafe fn collapse_edge(w: *mut Wave, k: i32, i: i32) {
    let f: *mut Front = (&raw mut (*w).fronts as *mut Front).offset(k as isize);
    let j: i32 = (i + 1) % (*f).n;
    let c: *mut Corner = (*f).corners;
    let a: Corner = *c.offset(i as isize);
    let b: Corner = *c.offset(j as isize);
    let p: V = mul(
        add(position(a, (*w).height), position(b, (*w).height)),
        0.5f64,
    );
    finish_vertex(w, a, p);
    finish_vertex(w, b, p);
    if (*f).n <= 2 {
        pop_front(w, k);
        return;
    }
    (*c.offset(i as isize)) = vertex(a.in_, b.out, p, (*w).height);
    memmove(
        c.offset(j as isize) as *mut c_void,
        c.offset(j as isize).offset(1isize) as *mut c_void,
        ((((*f).n - 1 - j) as usize) * size_of::<Corner>()),
    );
    (*f).n -= 1;
}

unsafe fn append_range(dest: *mut Front, src: Front, first: i32, last: i32) {
    {
        let mut i: i32 = (first + src.n) % src.n;
        loop {
            {
                (*(*dest).corners.offset({
                    let place = &raw mut (*dest).n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *src.corners.offset(i as isize);
                if i == ((last + src.n) % src.n) {
                    return;
                }
            }
            i = (i + 1) % src.n;
        }
    }
}

unsafe fn split_front(w: *mut Wave, k: i32, i: i32, l: i32, j: i32) {
    let a: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
    let b: Front = *(&raw mut (*w).fronts as *mut Front).offset(l as isize);
    if (*w).n >= FRONT_LIMIT - 1
        || (k != l && a.n + b.n >= FRONT_LIMIT)
        || a.n < 3
        || b.n < 3
        || (k == l && (i == j || i == ((j + 1) % b.n)))
    {
        (*w).failed = true;
        return;
    }
    let c: Corner = *a.corners.offset(i as isize);
    let e: *mut Trace = (*b.corners.offset(j as isize)).out;
    let p: V = position(c, (*w).height);
    finish_vertex(w, c, p);
    let first: Corner = vertex(c.in_, e, p, (*w).height);
    let second: Corner = vertex(e, c.out, p, (*w).height);
    if k == l {
        let mut x: Front = Front {
            corners: (resize(
                null_mut::<c_void>(),
                (size_of::<Corner>() * ((a.n + 1) as usize)),
            ) as *mut Corner),
            ..zeroed()
        };
        let mut y: Front = Front {
            corners: (resize(
                null_mut::<c_void>(),
                (size_of::<Corner>() * ((a.n + 1) as usize)),
            ) as *mut Corner),
            ..zeroed()
        };
        (*x.corners.offset({
            let place = &raw mut x.n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = first;
        append_range(&raw mut x, a, j + 1, i - 1);
        (*y.corners.offset({
            let place = &raw mut y.n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = second;
        append_range(&raw mut y, a, i + 1, j);
        free(a.corners as *mut c_void);
        memmove(
            (&raw mut (*w).fronts as *mut Front)
                .offset(k as isize)
                .offset(2isize) as *mut c_void,
            (&raw mut (*w).fronts as *mut Front)
                .offset(k as isize)
                .offset(1isize) as *mut c_void,
            (size_of::<Front>() * (((*w).n - k - 1) as usize)),
        );
        (*(&raw mut (*w).fronts as *mut Front).offset(k as isize)) = x;
        (*(&raw mut (*w).fronts as *mut Front).offset((k + 1) as isize)) = y;
        (*w).n += 1;
    } else {
        let mut merged: Front = Front {
            corners: (resize(
                null_mut::<c_void>(),
                (size_of::<Corner>() * ((a.n + b.n + 2) as usize)),
            ) as *mut Corner),
            ..zeroed()
        };
        (*merged.corners.offset({
            let place = &raw mut merged.n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = first;
        append_range(&raw mut merged, b, j + 1, j);
        (*merged.corners.offset({
            let place = &raw mut merged.n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = second;
        append_range(&raw mut merged, a, i + 1, i - 1);
        free(a.corners as *mut c_void);
        (*(&raw mut (*w).fronts as *mut Front).offset(k as isize)) = merged;
        pop_front(w, l);
    }
}

unsafe fn reflex(c: Corner) -> bool {
    return cross((*c.in_).dir, (*c.out).dir) < (-1e-09f64);
}

unsafe fn guard_wave(w: *mut Wave, n: i32) -> bool {
    (*w).work += n as u64;
    if (*w).work > 64000000u64 {
        (*w).failed = true;
    }
    return !(*w).failed;
}

unsafe fn repair(w: *mut Wave) -> bool {
    {
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: *mut Front = (&raw mut (*w).fronts as *mut Front).offset(k as isize);
                if !guard_wave(w, (*f).n) {
                    return false;
                }
                {
                    let mut i: i32 = 0;
                    while (*f).n >= 2 && i < (*f).n {
                        {
                            let a: V = position(*(*f).corners.offset(i as isize), (*w).height);
                            let b: V = position(
                                *(*f).corners.offset(((i + 1) % (*f).n) as isize),
                                (*w).height,
                            );
                            if dist(a, b) < 0.0001f64 {
                                collapse_edge(w, k, i);
                                return true;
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
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: *mut Front = (&raw mut (*w).fronts as *mut Front).offset(k as isize);
                let mut area: f64 = 0.0f64;
                let mut perimeter: f64 = 0.0f64;
                {
                    let mut i: i32 = 0;
                    while i < (*f).n {
                        {
                            let a: V = position(*(*f).corners.offset(i as isize), (*w).height);
                            let b: V = position(
                                *(*f).corners.offset(((i + 1) % (*f).n) as isize),
                                (*w).height,
                            );
                            area += cross(a, b);
                            perimeter += dist(a, b);
                        }
                        i += 1;
                    }
                }
                (*f).area = area * 0.5f64;
                if (*f).n < 3 || fabs((*f).area) < 1e-05f64 * fmax(1.0f64, perimeter) {
                    close_front(w, k);
                    return true;
                }
            }
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
                {
                    let mut i: i32 = 0;
                    'cycle6: while i < f.n {
                        {
                            let c: Corner = *f.corners.offset(i as isize);
                            if !reflex(c) {
                                {
                                    i += 1;
                                    continue 'cycle6;
                                }
                            }
                            if !guard_wave(w, f.n) {
                                return false;
                            }
                            let p: V = position(c, (*w).height);
                            {
                                let mut j: i32 = 0;
                                'cycle7: while j < f.n {
                                    {
                                        let next: i32 = (j + 1) % f.n;
                                        if i == j || i == next {
                                            {
                                                j += 1;
                                                continue 'cycle7;
                                            }
                                        }
                                        let a: V =
                                            position(*f.corners.offset(j as isize), (*w).height);
                                        let b: V =
                                            position(*f.corners.offset(next as isize), (*w).height);
                                        if dist(p, closest(p, a, b)) < 0.0001f64 {
                                            split_front(w, k, i, k, j);
                                            return true;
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
    return false;
}

unsafe fn consider(best: *mut Event, e: Event) {
    if e.time < (*best).time - 1e-07f64
        || (fabs(e.time - (*best).time) <= 1e-07f64 && e.type_ < (*best).type_)
    {
        (*best) = e;
    }
}

unsafe fn next_event(w: *mut Wave) -> Event {
    let mut next: Event = Event {
        type_: FINISHED,
        time: f64::INFINITY,
        ..zeroed()
    };
    {
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < f.n {
                        {
                            let a: Corner = *f.corners.offset(i as isize);
                            let b: Corner = *f.corners.offset(((i + 1) % f.n) as isize);
                            let edge: *mut Trace = a.out;
                            if (*edge).change > 0.0f64 {
                                consider(
                                    &raw mut next,
                                    Event {
                                        type_: PITCH_EVENT,
                                        time: fmax((*edge).change, (*w).height),
                                        edge: edge,
                                        ..zeroed()
                                    },
                                );
                            }
                            let speed: f64 = dot(sub(b.velocity, a.velocity), (*edge).dir);
                            if speed >= (-1e-12f64) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let h: f64 = (-dot(sub(b.zero, a.zero), (*edge).dir)) / speed;
                            if h >= (*w).height - 1e-07f64 {
                                consider(
                                    &raw mut next,
                                    Event {
                                        type_: EDGE_EVENT,
                                        time: fmax((*w).height, h),
                                        loop_: k,
                                        i: i,
                                        ..zeroed()
                                    },
                                );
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
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
                {
                    let mut i: i32 = 0;
                    'cycle4: while i < f.n {
                        {
                            let c: Corner = *f.corners.offset(i as isize);
                            if !reflex(c) {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            let p: V = position(c, (*w).height);
                            {
                                let mut l: i32 = 0;
                                'cycle5: while l < (*w).n {
                                    {
                                        let target: Front = *(&raw mut (*w).fronts as *mut Front)
                                            .offset(l as isize);
                                        if l != k && f.area > 0.0f64 && target.area > 0.0f64 {
                                            {
                                                l += 1;
                                                continue 'cycle5;
                                            }
                                        }
                                        if !guard_wave(w, target.n) {
                                            return next;
                                        }
                                        {
                                            let mut j: i32 = 0;
                                            'cycle6: while j < target.n {
                                                {
                                                    let after: i32 = (j + 1) % target.n;
                                                    if k == l && (i == j || i == after) {
                                                        {
                                                            j += 1;
                                                            continue 'cycle6;
                                                        }
                                                    }
                                                    let a: Corner =
                                                        *target.corners.offset(j as isize);
                                                    let b: Corner =
                                                        *target.corners.offset(after as isize);
                                                    let e: *mut Trace = a.out;
                                                    let rel: f64 =
                                                        dot(c.velocity, (*e).normal) - (*e).speed;
                                                    if rel >= (-1e-12f64) {
                                                        {
                                                            j += 1;
                                                            continue 'cycle6;
                                                        }
                                                    }
                                                    let d: f64 = dot(p, (*e).normal)
                                                        - (*e).intercept
                                                        - (*e).speed * (*w).height;
                                                    if d < (-0.0001f64) {
                                                        {
                                                            j += 1;
                                                            continue 'cycle6;
                                                        }
                                                    }
                                                    let h: f64 =
                                                        (*w).height + fmax(0.0f64, d) / (-rel);
                                                    if h > next.time + 1e-07f64 {
                                                        {
                                                            j += 1;
                                                            continue 'cycle6;
                                                        }
                                                    }
                                                    let x: f64 = dot(position(c, h), (*e).dir);
                                                    if x < dot(position(a, h), (*e).dir) - 0.0001f64
                                                        || x > dot(position(b, h), (*e).dir)
                                                            + 0.0001f64
                                                    {
                                                        {
                                                            j += 1;
                                                            continue 'cycle6;
                                                        }
                                                    }
                                                    consider(
                                                        &raw mut next,
                                                        Event {
                                                            type_: SPLIT_EVENT,
                                                            time: h,
                                                            loop_: k,
                                                            i: i,
                                                            other: l,
                                                            j: j,
                                                            ..zeroed()
                                                        },
                                                    );
                                                }
                                                j += 1;
                                            }
                                        }
                                    }
                                    l += 1;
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
    return next;
}

unsafe fn change_pitch(w: *mut Wave, r: *mut Trace) {
    (*r).change = 0.0f64;
    if fabs((*r).after - (*r).speed) < 1e-09f64 {
        return;
    }
    if ((*w).traces >= ((size_of::<[Trace; 1024]>() / size_of::<Trace>()) as i32)) {
        (*w).failed = true;
        return;
    }
    let new_trace: *mut Trace = (&raw mut (*w).trace as *mut Trace).offset({
        let place = &raw mut (*w).traces;
        let old = *place;
        *place += 1;
        old
    } as isize);
    (*new_trace) = Trace {
        normal: (*r).normal,
        dir: (*r).dir,
        intercept: (*r).intercept + ((*r).speed - (*r).after) * (*w).height,
        speed: (*r).after,
        start: (*w).height,
        edge: (*r).edge,
        stage: 1,
        ..zeroed()
    };
    {
        let mut k: i32 = 0;
        while k < (*w).n {
            {
                let f: Front = *(&raw mut (*w).fronts as *mut Front).offset(k as isize);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < f.n {
                        {
                            let c: Corner = *f.corners.offset(i as isize);
                            if c.out != r {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let a: V = position(c, (*w).height);
                            let b: V =
                                position(*f.corners.offset(((i + 1) % f.n) as isize), (*w).height);
                            segment(w, r, a, b);
                            segment(w, new_trace, a, b);
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < f.n {
                        {
                            let c: Corner = *f.corners.offset(i as isize);
                            if c.in_ != r && c.out != r {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let p: V = position(c, (*w).height);
                            finish_vertex(w, c, p);
                            (*f.corners.offset(i as isize)) = vertex(
                                if c.in_ == r { new_trace } else { c.in_ },
                                if c.out == r { new_trace } else { c.out },
                                p,
                                (*w).height,
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Link {
    pub a: i32,
    pub b: i32,
    pub used: bool,
}
unsafe fn point_index(points: *mut V, n: *mut i32, p: V) -> i32 {
    {
        let mut i: i32 = 0;
        while i < (*n) {
            if (fabs((*points.offset(i as isize)).x - p.x) <= 0.001f64
                && fabs((*points.offset(i as isize)).y - p.y) <= 0.001f64)
            {
                return i;
            }
            i += 1;
        }
    }
    (*points.offset(*n as isize)) = p;
    return {
        let place = n;
        let old = *place;
        *place += 1;
        old
    };
}

unsafe fn collect_face(r: *mut Trace, emit: *mut c_void, ctx: *mut c_void, area: *mut f64) -> bool {
    if (*r).n == 0 || (*r).speed < 1e-09f64 {
        return true;
    }
    let links: *mut Link = (resize(
        null_mut::<c_void>(),
        (size_of::<Link>() * ((*r).n as usize)),
    ) as *mut Link);
    let points: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * ((*r).n as usize) * (2u64 as usize)),
    ) as *mut V);
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * (((*r).n + 1) as usize)),
    ) as *mut V);
    let mut m: i32 = 0;
    let mut n: i32 = 0;
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*r).n {
            {
                let a: i32 = point_index(points, &raw mut n, (*(*r).segments.offset(i as isize)).a);
                let b: i32 = point_index(points, &raw mut n, (*(*r).segments.offset(i as isize)).b);
                if a == b {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < m
                    && !(((*links.offset(k as isize)).a == a
                        && (*links.offset(k as isize)).b == b)
                        || ((*links.offset(k as isize)).a == b
                            && (*links.offset(k as isize)).b == a)))
                {
                    k += 1;
                }
                if k < m {
                    (*links.offset(k as isize)).used = !(*links.offset(k as isize)).used;
                } else {
                    (*links.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Link {
                        a: a,
                        b: b,
                        used: false,
                    };
                }
            }
            i += 1;
        }
    }
    let face: RoofFace = RoofFace {
        normal: (*r).normal,
        pitch: 12.0f64 / (*r).speed,
        offset: (*r).intercept + (*r).speed * (*r).start,
        start: (*r).start,
        edge: (*r).edge,
        stage: (*r).stage,
    };
    {
        let mut k: i32 = 0;
        'cycle3: while (k < m && (ok as i32) != 0) {
            {
                if (*links.offset(k as isize)).used {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                let first: i32 = (*links.offset(k as isize)).a;
                let mut prev: i32 = first;
                let mut current: i32 = (*links.offset(k as isize)).b;
                let mut size: i32 = 1;
                (*q.offset(0isize)) = *points.offset(first as isize);
                (*links.offset(k as isize)).used = true;
                'cycle4: while current != first && size <= m {
                    let mut pick: i32 = -1i32;
                    let mut next: i32 = -1i32;
                    let mut best: f64 = -2i32 as f64;
                    let dir: V = unit(sub(
                        *points.offset(current as isize),
                        *points.offset(prev as isize),
                    ));
                    {
                        let mut j: i32 = 0;
                        'cycle5: while j < m {
                            {
                                if ((*links.offset(j as isize)).used as i32) != 0
                                    || ((*links.offset(j as isize)).a != current
                                        && (*links.offset(j as isize)).b != current)
                                {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let other: i32 = if (*links.offset(j as isize)).a == current {
                                    (*links.offset(j as isize)).b
                                } else {
                                    (*links.offset(j as isize)).a
                                };
                                let score: f64 = dot(
                                    dir,
                                    unit(sub(
                                        *points.offset(other as isize),
                                        *points.offset(current as isize),
                                    )),
                                );
                                if score > best {
                                    best = score;
                                    pick = j;
                                    next = other;
                                }
                            }
                            j += 1;
                        }
                    }
                    if pick < 0 {
                        ok = false;
                        break 'cycle4;
                    }
                    (*q.offset({
                        let place = &raw mut size;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *points.offset(current as isize);
                    (*links.offset(pick as isize)).used = true;
                    prev = current;
                    current = next;
                }
                if current != first {
                    ok = false;
                    break 'cycle3;
                }
                let a: f64 = ring_area(q, size);
                if fabs(a) < 1e-06f64 {
                    {
                        k += 1;
                        continue 'cycle3;
                    }
                }
                *area += fabs(a);
                if a < 0.0f64 {
                    {
                        let mut i: i32 = 0;
                        while i < size / 2 {
                            {
                                let p: V = *q.offset(i as isize);
                                (*q.offset(i as isize)) = *q.offset((size - i - 1) as isize);
                                (*q.offset((size - i - 1) as isize)) = p;
                            }
                            i += 1;
                        }
                    }
                }
                if !transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut c_void, RoofFace, *mut V, i32) -> bool,
                >(emit)(ctx, face, q, size)
                {
                    ok = false;
                }
            }
            k += 1;
        }
    }
    free(q as *mut c_void);
    free(points as *mut c_void);
    free(links as *mut c_void);
    return ok;
}

unsafe fn inward_speed(pitch: f64) -> f64 {
    return 12.0f64 / clamp(pitch, 0.125f64, 120.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn roof_skeleton(
    edges: *mut RoofEdge,
    count0: i32,
    emit: *mut c_void,
    ctx: *mut c_void,
) -> bool {
    if edges.is_null() || emit.is_null() || count0 < 3 || count0 > ROOF_EDGES {
        return false;
    }
    let w: *mut Wave = (calloc(1usize, size_of::<Wave>()) as *mut Wave);
    if w.is_null() {
        return false;
    }
    (*w).height = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < count0 {
            if !(*edges.offset(i as isize)).fixed {
                (*w).height = fmin((*w).height, (*edges.offset(i as isize)).base);
            }
            i += 1;
        }
    }
    if !(fpclassify(2, 1, -1i32, -2i32, 0, (*w).height as f64) <= 0) {
        free(w as *mut c_void);
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let e: RoofEdge = *edges.offset(i as isize);
                let dir: V = unit(sub(e.b, e.a));
                let normal: V = perp(dir);
                let speed: f64 = if (e.fixed as i32) != 0 {
                    0.0f64
                } else {
                    inward_speed(e.pitch)
                };
                (*(&raw mut (*w).trace as *mut Trace).offset({
                    let place = &raw mut (*w).traces;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Trace {
                    normal: normal,
                    dir: dir,
                    intercept: dot(e.a, normal) - speed * e.base,
                    speed: speed,
                    start: (*w).height,
                    change: e.change,
                    after: if e.upper > 0.0f64 {
                        inward_speed(e.upper)
                    } else {
                        0.0f64
                    },
                    edge: i,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    let mut order: [i32; 512] = [0; 512];
    let mut used: [bool; 512] = [false; 512];
    let mut wanted: f64 = 0.0f64;
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < count0 && !(*w).failed {
            {
                if *(&raw mut used as *mut bool).offset(i as isize) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut n: i32 = 0;
                let mut k: i32 = i;
                'cycle4: loop {
                    {
                        if (k < 0
                            || k >= count0
                            || (*(&raw mut used as *mut bool).offset(k as isize) as i32) != 0)
                        {
                            (*w).failed = true;
                            break 'cycle4;
                        }
                        (*(&raw mut order as *mut i32).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = k;
                        (*(&raw mut used as *mut bool).offset(k as isize)) = true;
                        k = (*edges.offset(k as isize)).next;
                    }
                    if !(k != i) {
                        break;
                    }
                }
                if (((*w).failed as i32) != 0 || n < 3) {
                    (*w).failed = true;
                    break 'cycle3;
                }
                let f: *mut Front = (&raw mut (*w).fronts as *mut Front).offset({
                    let place = &raw mut (*w).n;
                    let old = *place;
                    *place += 1;
                    old
                }
                    as isize);
                (*f).corners = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Corner>()))
                    as *mut Corner);
                (*f).n = n;
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let a: *mut Trace = (&raw mut (*w).trace as *mut Trace).offset(
                                *(&raw mut order as *mut i32).offset((((j + n) - 1) % n) as isize)
                                    as isize,
                            );
                            let b: *mut Trace = (&raw mut (*w).trace as *mut Trace)
                                .offset(*(&raw mut order as *mut i32).offset(j as isize) as isize);
                            let mut p: V = (*edges
                                .offset(*(&raw mut order as *mut i32).offset(j as isize) as isize))
                            .a;
                            if fabs(cross((*a).normal, (*b).normal)) > 1e-06f64 {
                                let x: V = intersection(
                                    (*a).normal,
                                    (*b).normal,
                                    (*a).intercept + (*a).speed * (*w).height,
                                    (*b).intercept + (*b).speed * (*w).height,
                                );
                                if dist(x, p) < 10000.0f64 {
                                    p = x;
                                }
                            }
                            (*(*f).corners.offset(j as isize)) = vertex(a, b, p, (*w).height);
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let a: V = (*(*f).corners.offset(j as isize)).start;
                            let b: V = (*(*f).corners.offset(((j + 1) % n) as isize)).start;
                            segment(w, (*(*f).corners.offset(j as isize)).out, a, b);
                            wanted += cross(a, b) * 0.5f64;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let limit: i32 = 60 * count0 + 200;
    {
        let mut step: i32 = 0;
        'cycle7: while !(*w).failed && (*w).n != 0 {
            {
                if step >= limit {
                    (*w).failed = true;
                    break 'cycle7;
                }
                if repair(w) {
                    {
                        step += 1;
                        continue 'cycle7;
                    }
                }
                let e: Event = next_event(w);
                if ((*w).failed as i32) != 0 || e.type_ == FINISHED || e.time > 1000000000.0f64 {
                    break 'cycle7;
                }
                (*w).height = fmax((*w).height, e.time);
                if e.type_ == PITCH_EVENT {
                    change_pitch(w, e.edge);
                } else if e.type_ == EDGE_EVENT {
                    collapse_edge(w, e.loop_, e.i);
                } else {
                    split_front(w, e.loop_, e.i, e.other, e.j);
                }
            }
            step += 1;
        }
    }
    while (*w).n != 0 {
        close_front(w, (*w).n - 1);
    }
    let mut ok: bool = !(*w).failed;
    {
        let mut i: i32 = 0;
        while i < (*w).traces {
            {
                let r: *mut Trace = (&raw mut (*w).trace as *mut Trace).offset(i as isize);
                if (ok as i32) != 0 && !collect_face(r, emit, ctx, &raw mut area) {
                    ok = false;
                }
                free((*r).segments as *mut c_void);
            }
            i += 1;
        }
    }
    free(w as *mut c_void);
    return ((ok as i32) != 0
        && wanted > 0.0f64
        && fabs(area - wanted) <= fmax(1.0f64, wanted * 0.005f64));
}
