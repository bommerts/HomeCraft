use crate::*;
const TRACE_LIMIT: i32 = 32768;
const FRONT_LIMIT: i32 = 2048;
/* Most traces one wave may hold: the starting edges plus pitch changes. */
const TRACE_SLOTS: usize = 1024;
/* Most segments one trace may collect. */
const SEGMENT_LIMIT: usize = 4096;

#[derive(Copy, Clone)]
struct Segment {
    a: V,
    b: V,
}

#[derive(Clone, Default)]
struct Trace {
    normal: V,
    dir: V,
    intercept: f64,
    speed: f64,
    start: f64,
    change: f64,
    after: f64,
    edge: i32,
    stage: i32,
    segments: Vec<Segment>,
}

/* `in_` and `out` index `Wave::trace`. */
#[derive(Copy, Clone)]
struct Corner {
    in_: usize,
    out: usize,
    start: V,
    zero: V,
    velocity: V,
}

#[derive(Clone, Default)]
struct Front {
    corners: Vec<Corner>,
    area: f64,
}

struct Wave {
    fronts: Vec<Front>,
    trace: Vec<Trace>,
    segments: i32,
    height: f64,
    work: u64,
    failed: bool,
}

const PITCH_EVENT: i32 = 0;
const EDGE_EVENT: i32 = 1;
const SPLIT_EVENT: i32 = 2;
const FINISHED: i32 = 3;

#[derive(Copy, Clone, Default)]
struct Event {
    type_: i32,
    time: f64,
    loop_: i32,
    i: i32,
    other: i32,
    j: i32,
    /* Trace index for pitch events. */
    edge: usize,
}

fn position(c: Corner, h: f64) -> V {
    add(c.zero, mul(c.velocity, h))
}

fn intersection(a: V, b: V, da: f64, db: f64) -> V {
    let det: f64 = cross(a, b);
    v((da * b.y - db * a.y) / det, (db * a.x - da * b.x) / det)
}

fn vertex(traces: &[Trace], a: usize, b: usize, p: V, height: f64) -> Corner {
    let (ta, tb) = (&traces[a], &traces[b]);
    let mut velocity: V = V::default();
    if fabs(cross(ta.normal, tb.normal)) > 1e-09f64 {
        velocity = intersection(ta.normal, tb.normal, ta.speed, tb.speed);
    } else if dot(ta.normal, tb.normal) > 0.0f64 {
        velocity = mul(ta.normal, (ta.speed + tb.speed) * 0.5f64);
    }
    Corner {
        in_: a,
        out: b,
        start: p,
        zero: sub(p, mul(velocity, height)),
        velocity,
    }
}

fn segment(w: &mut Wave, r: usize, a: V, b: V) {
    let t = &w.trace[r];
    if t.speed == 0.0 || dist(a, b) <= 0.0001f64 {
        return;
    }
    if w.segments >= TRACE_LIMIT
        || t.segments.len() >= SEGMENT_LIMIT
        || !(a.x + a.y + b.x + b.y).is_finite()
    {
        w.failed = true;
        return;
    }
    w.trace[r].segments.push(Segment { a, b });
    w.segments += 1;
}

fn finish_vertex(w: &mut Wave, c: Corner, p: V) {
    segment(w, c.in_, c.start, p);
    segment(w, c.out, c.start, p);
}

fn pop_front(w: &mut Wave, k: usize) {
    w.fronts.remove(k);
}

fn close_front(w: &mut Wave, k: usize) {
    let n = w.fronts[k].corners.len();
    for i in 0..n {
        let u: Corner = w.fronts[k].corners[i];
        let p: V = position(u, w.height);
        if n > 1 {
            let next = position(w.fronts[k].corners[(i + 1) % n], w.height);
            segment(w, u.out, p, next);
        }
        finish_vertex(w, u, p);
    }
    pop_front(w, k);
}

fn collapse_edge(w: &mut Wave, k: usize, i: usize) {
    let n = w.fronts[k].corners.len();
    let j = (i + 1) % n;
    let a: Corner = w.fronts[k].corners[i];
    let b: Corner = w.fronts[k].corners[j];
    let p: V = mul(add(position(a, w.height), position(b, w.height)), 0.5f64);
    finish_vertex(w, a, p);
    finish_vertex(w, b, p);
    if n <= 2 {
        pop_front(w, k);
        return;
    }
    let joined = vertex(&w.trace, a.in_, b.out, p, w.height);
    let corners = &mut w.fronts[k].corners;
    corners[i] = joined;
    corners.remove(j);
}

/* Append src[first..=last], wrapping around the ring. Indices may be one
past either end. */
fn append_range(dest: &mut Vec<Corner>, src: &[Corner], first: i32, last: i32) {
    let n = src.len() as i32;
    let stop = (last + n) % n;
    let mut i: i32 = (first + n) % n;
    loop {
        dest.push(src[i as usize]);
        if i == stop {
            return;
        }
        i = (i + 1) % n;
    }
}

fn split_front(w: &mut Wave, k: i32, i: i32, l: i32, j: i32) {
    let an = w.fronts[k as usize].corners.len() as i32;
    let bn = w.fronts[l as usize].corners.len() as i32;
    if w.fronts.len() as i32 >= FRONT_LIMIT - 1
        || (k != l && an + bn >= FRONT_LIMIT)
        || an < 3
        || bn < 3
        || (k == l && (i == j || i == ((j + 1) % bn)))
    {
        w.failed = true;
        return;
    }
    let c: Corner = w.fronts[k as usize].corners[i as usize];
    let e: usize = w.fronts[l as usize].corners[j as usize].out;
    let p: V = position(c, w.height);
    finish_vertex(w, c, p);
    let first: Corner = vertex(&w.trace, c.in_, e, p, w.height);
    let second: Corner = vertex(&w.trace, e, c.out, p, w.height);
    if k == l {
        let a = &w.fronts[k as usize].corners;
        let mut x: Vec<Corner> = Vec::with_capacity((an + 1) as usize);
        let mut y: Vec<Corner> = Vec::with_capacity((an + 1) as usize);
        x.push(first);
        append_range(&mut x, a, j + 1, i - 1);
        y.push(second);
        append_range(&mut y, a, i + 1, j);
        w.fronts[k as usize] = Front {
            corners: x,
            area: 0.0,
        };
        w.fronts.insert(
            (k + 1) as usize,
            Front {
                corners: y,
                area: 0.0,
            },
        );
    } else {
        let a = &w.fronts[k as usize].corners;
        let b = &w.fronts[l as usize].corners;
        let mut merged: Vec<Corner> = Vec::with_capacity((an + bn + 2) as usize);
        merged.push(first);
        append_range(&mut merged, b, j + 1, j);
        merged.push(second);
        append_range(&mut merged, a, i + 1, i - 1);
        w.fronts[k as usize] = Front {
            corners: merged,
            area: 0.0,
        };
        pop_front(w, l as usize);
    }
}

fn reflex(traces: &[Trace], c: Corner) -> bool {
    cross(traces[c.in_].dir, traces[c.out].dir) < (-1e-09f64)
}

fn guard_wave(w: &mut Wave, n: usize) -> bool {
    w.work += n as u64;
    if w.work > 64000000u64 {
        w.failed = true;
    }
    !w.failed
}

fn repair(w: &mut Wave) -> bool {
    let h = w.height;
    for k in 0..w.fronts.len() {
        let n = w.fronts[k].corners.len();
        if !guard_wave(w, n) {
            return false;
        }
        if n >= 2 {
            for i in 0..n {
                let corners = &w.fronts[k].corners;
                let a: V = position(corners[i], h);
                let b: V = position(corners[(i + 1) % n], h);
                if dist(a, b) < 0.0001f64 {
                    collapse_edge(w, k, i);
                    return true;
                }
            }
        }
    }
    for k in 0..w.fronts.len() {
        let f = &mut w.fronts[k];
        let n = f.corners.len();
        let mut area: f64 = 0.0f64;
        let mut perimeter: f64 = 0.0f64;
        for i in 0..n {
            let a: V = position(f.corners[i], h);
            let b: V = position(f.corners[(i + 1) % n], h);
            area += cross(a, b);
            perimeter += dist(a, b);
        }
        f.area = area * 0.5f64;
        if n < 3 || fabs(f.area) < 1e-05f64 * fmax(1.0f64, perimeter) {
            close_front(w, k);
            return true;
        }
    }
    for k in 0..w.fronts.len() {
        let n = w.fronts[k].corners.len();
        for i in 0..n {
            let c: Corner = w.fronts[k].corners[i];
            if !reflex(&w.trace, c) {
                continue;
            }
            if !guard_wave(w, n) {
                return false;
            }
            let p: V = position(c, h);
            for j in 0..n {
                let next = (j + 1) % n;
                if i == j || i == next {
                    continue;
                }
                let corners = &w.fronts[k].corners;
                let a: V = position(corners[j], h);
                let b: V = position(corners[next], h);
                if dist(p, closest(p, a, b)) < 0.0001f64 {
                    split_front(w, k as i32, i as i32, k as i32, j as i32);
                    return true;
                }
            }
        }
    }
    false
}

fn consider(best: &mut Event, e: Event) {
    if e.time < best.time - 1e-07f64
        || (fabs(e.time - best.time) <= 1e-07f64 && e.type_ < best.type_)
    {
        *best = e;
    }
}

fn next_event(w: &mut Wave) -> Event {
    let h = w.height;
    let mut next: Event = Event {
        type_: FINISHED,
        time: f64::INFINITY,
        ..Default::default()
    };
    for (k, f) in w.fronts.iter().enumerate() {
        let n = f.corners.len();
        for i in 0..n {
            let a: Corner = f.corners[i];
            let b: Corner = f.corners[(i + 1) % n];
            let edge = &w.trace[a.out];
            if edge.change > 0.0f64 {
                consider(
                    &mut next,
                    Event {
                        type_: PITCH_EVENT,
                        time: fmax(edge.change, h),
                        edge: a.out,
                        ..Default::default()
                    },
                );
            }
            let speed: f64 = dot(sub(b.velocity, a.velocity), edge.dir);
            if speed >= (-1e-12f64) {
                continue;
            }
            let t: f64 = (-dot(sub(b.zero, a.zero), edge.dir)) / speed;
            if t >= h - 1e-07f64 {
                consider(
                    &mut next,
                    Event {
                        type_: EDGE_EVENT,
                        time: fmax(h, t),
                        loop_: k as i32,
                        i: i as i32,
                        ..Default::default()
                    },
                );
            }
        }
    }
    for k in 0..w.fronts.len() {
        let n = w.fronts[k].corners.len();
        let f_area = w.fronts[k].area;
        for i in 0..n {
            let c: Corner = w.fronts[k].corners[i];
            if !reflex(&w.trace, c) {
                continue;
            }
            let p: V = position(c, h);
            for l in 0..w.fronts.len() {
                let tn = w.fronts[l].corners.len();
                if l != k && f_area > 0.0f64 && w.fronts[l].area > 0.0f64 {
                    continue;
                }
                if !guard_wave(w, tn) {
                    return next;
                }
                let target = &w.fronts[l].corners;
                for j in 0..tn {
                    let after = (j + 1) % tn;
                    if k == l && (i == j || i == after) {
                        continue;
                    }
                    let a: Corner = target[j];
                    let b: Corner = target[after];
                    let e = &w.trace[a.out];
                    let rel: f64 = dot(c.velocity, e.normal) - e.speed;
                    if rel >= (-1e-12f64) {
                        continue;
                    }
                    let d: f64 = dot(p, e.normal) - e.intercept - e.speed * h;
                    if d < (-0.0001f64) {
                        continue;
                    }
                    let t: f64 = h + fmax(0.0f64, d) / (-rel);
                    if t > next.time + 1e-07f64 {
                        continue;
                    }
                    let x: f64 = dot(position(c, t), e.dir);
                    if x < dot(position(a, t), e.dir) - 0.0001f64
                        || x > dot(position(b, t), e.dir) + 0.0001f64
                    {
                        continue;
                    }
                    consider(
                        &mut next,
                        Event {
                            type_: SPLIT_EVENT,
                            time: t,
                            loop_: k as i32,
                            i: i as i32,
                            other: l as i32,
                            j: j as i32,
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }
    next
}

fn change_pitch(w: &mut Wave, r: usize) {
    w.trace[r].change = 0.0f64;
    if fabs(w.trace[r].after - w.trace[r].speed) < 1e-09f64 {
        return;
    }
    if w.trace.len() >= TRACE_SLOTS {
        w.failed = true;
        return;
    }
    let h = w.height;
    let old = &w.trace[r];
    let replacement = Trace {
        normal: old.normal,
        dir: old.dir,
        intercept: old.intercept + (old.speed - old.after) * h,
        speed: old.after,
        start: h,
        edge: old.edge,
        stage: 1,
        ..Default::default()
    };
    let new_trace = w.trace.len();
    w.trace.push(replacement);
    for k in 0..w.fronts.len() {
        let n = w.fronts[k].corners.len();
        for i in 0..n {
            let c: Corner = w.fronts[k].corners[i];
            if c.out != r {
                continue;
            }
            let a: V = position(c, h);
            let b: V = position(w.fronts[k].corners[(i + 1) % n], h);
            segment(w, r, a, b);
            segment(w, new_trace, a, b);
        }
        for i in 0..n {
            let c: Corner = w.fronts[k].corners[i];
            if c.in_ != r && c.out != r {
                continue;
            }
            let p: V = position(c, h);
            finish_vertex(w, c, p);
            w.fronts[k].corners[i] = vertex(
                &w.trace,
                if c.in_ == r { new_trace } else { c.in_ },
                if c.out == r { new_trace } else { c.out },
                p,
                h,
            );
        }
    }
}

#[derive(Copy, Clone)]
struct Link {
    a: i32,
    b: i32,
    used: bool,
}

fn point_index(points: &mut Vec<V>, p: V) -> i32 {
    for (i, q) in points.iter().enumerate() {
        if fabs(q.x - p.x) <= 0.001f64 && fabs(q.y - p.y) <= 0.001f64 {
            return i as i32;
        }
    }
    points.push(p);
    (points.len() - 1) as i32
}

fn ring_area_of(q: &[V]) -> f64 {
    let next = q.iter().cycle().skip(1);
    0.5 * q
        .iter()
        .zip(next)
        .fold(0.0, |area, (&a, &b)| area + cross(a, b))
}

/* Stitch one trace's segments into closed rings and emit each one. */
fn collect_face(
    r: &Trace,
    emit: &mut dyn FnMut(RoofFace, &mut [V]) -> bool,
    area: &mut f64,
) -> bool {
    if r.segments.is_empty() || r.speed < 1e-09f64 {
        return true;
    }
    let mut links: Vec<Link> = Vec::with_capacity(r.segments.len());
    let mut points: Vec<V> = Vec::with_capacity(r.segments.len() * 2);
    let mut q: Vec<V> = Vec::with_capacity(r.segments.len() + 1);
    let mut ok: bool = true;
    for s in &r.segments {
        let a: i32 = point_index(&mut points, s.a);
        let b: i32 = point_index(&mut points, s.b);
        if a == b {
            continue;
        }
        match links
            .iter_mut()
            .find(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            Some(l) => l.used = !l.used,
            None => links.push(Link { a, b, used: false }),
        }
    }
    let m = links.len();
    let face: RoofFace = RoofFace {
        normal: r.normal,
        pitch: 12.0f64 / r.speed,
        offset: r.intercept + r.speed * r.start,
        start: r.start,
        edge: r.edge,
        stage: r.stage,
    };
    let mut k = 0usize;
    while k < m && ok {
        if links[k].used {
            k += 1;
            continue;
        }
        let first: i32 = links[k].a;
        let mut prev: i32 = first;
        let mut current: i32 = links[k].b;
        q.clear();
        q.push(points[first as usize]);
        links[k].used = true;
        while current != first && q.len() <= m {
            let mut pick: Option<usize> = None;
            let mut next: i32 = -1i32;
            let mut best: f64 = -2.0f64;
            let dir: V = unit(sub(points[current as usize], points[prev as usize]));
            for (j, l) in links.iter().enumerate() {
                if l.used || (l.a != current && l.b != current) {
                    continue;
                }
                let other: i32 = if l.a == current { l.b } else { l.a };
                let score: f64 = dot(
                    dir,
                    unit(sub(points[other as usize], points[current as usize])),
                );
                if score > best {
                    best = score;
                    pick = Some(j);
                    next = other;
                }
            }
            let Some(pick) = pick else {
                ok = false;
                break;
            };
            q.push(points[current as usize]);
            links[pick].used = true;
            prev = current;
            current = next;
        }
        if current != first {
            ok = false;
            break;
        }
        let a: f64 = ring_area_of(&q);
        if fabs(a) < 1e-06f64 {
            k += 1;
            continue;
        }
        *area += fabs(a);
        if a < 0.0f64 {
            q.reverse();
        }
        if !emit(face, &mut q) {
            ok = false;
        }
        k += 1;
    }
    ok
}

fn inward_speed(pitch: f64) -> f64 {
    12.0f64 / clamp(pitch, 0.125f64, 120.0f64)
}

/* Safe core of `roof_skeleton`: `emit` gets each face and its ring. */
pub(crate) fn skeleton_faces(
    edges: &[RoofEdge],
    emit: &mut dyn FnMut(RoofFace, &mut [V]) -> bool,
) -> bool {
    if !(3..=ROOF_EDGES as usize).contains(&edges.len()) {
        return false;
    }
    let count0 = edges.len() as i32;
    let mut w = Wave {
        fronts: Vec::new(),
        trace: Vec::with_capacity(TRACE_SLOTS),
        segments: 0,
        height: f64::INFINITY,
        work: 0,
        failed: false,
    };
    for e in edges.iter().filter(|e| !e.fixed) {
        w.height = fmin(w.height, e.base);
    }
    if !w.height.is_finite() {
        return false;
    }
    for (i, e) in edges.iter().enumerate() {
        let dir: V = unit(sub(e.b, e.a));
        let normal: V = perp(dir);
        let speed: f64 = if e.fixed {
            0.0f64
        } else {
            inward_speed(e.pitch)
        };
        w.trace.push(Trace {
            normal,
            dir,
            intercept: dot(e.a, normal) - speed * e.base,
            speed,
            start: w.height,
            change: e.change,
            after: if e.upper > 0.0f64 {
                inward_speed(e.upper)
            } else {
                0.0f64
            },
            edge: i as i32,
            ..Default::default()
        });
    }
    let mut order = [0; ROOF_EDGES as usize];
    let mut used = [false; ROOF_EDGES as usize];
    let mut wanted: f64 = 0.0f64;
    let mut area: f64 = 0.0f64;
    let mut i: i32 = 0;
    while i < count0 && !w.failed {
        if used[i as usize] {
            i += 1;
            continue;
        }
        let mut n: i32 = 0;
        let mut k: i32 = i;
        loop {
            if k < 0 || k >= count0 || used[k as usize] {
                w.failed = true;
                break;
            }
            order[n as usize] = k;
            n += 1;
            used[k as usize] = true;
            k = edges[k as usize].next;
            if k == i {
                break;
            }
        }
        if w.failed || n < 3 {
            w.failed = true;
            break;
        }
        let mut corners: Vec<Corner> = Vec::with_capacity(n as usize);
        for j in 0..n {
            let a = order[((j + n - 1) % n) as usize] as usize;
            let b = order[j as usize] as usize;
            let (ta, tb) = (&w.trace[a], &w.trace[b]);
            let mut p: V = edges[b].a;
            if fabs(cross(ta.normal, tb.normal)) > 1e-06f64 {
                let x: V = intersection(
                    ta.normal,
                    tb.normal,
                    ta.intercept + ta.speed * w.height,
                    tb.intercept + tb.speed * w.height,
                );
                if dist(x, p) < 10000.0f64 {
                    p = x;
                }
            }
            corners.push(vertex(&w.trace, a, b, p, w.height));
        }
        for j in 0..n as usize {
            let a: V = corners[j].start;
            let b: V = corners[(j + 1) % n as usize].start;
            segment(&mut w, corners[j].out, a, b);
            wanted += cross(a, b) * 0.5f64;
        }
        w.fronts.push(Front { corners, area: 0.0 });
        i += 1;
    }
    let limit: i32 = 60 * count0 + 200;
    let mut step: i32 = 0;
    while !w.failed && !w.fronts.is_empty() {
        if step >= limit {
            w.failed = true;
            break;
        }
        step += 1;
        if repair(&mut w) {
            continue;
        }
        let e: Event = next_event(&mut w);
        if w.failed || e.type_ == FINISHED || e.time > 1000000000.0f64 {
            break;
        }
        w.height = fmax(w.height, e.time);
        if e.type_ == PITCH_EVENT {
            change_pitch(&mut w, e.edge);
        } else if e.type_ == EDGE_EVENT {
            collapse_edge(&mut w, e.loop_ as usize, e.i as usize);
        } else {
            split_front(&mut w, e.loop_, e.i, e.other, e.j);
        }
    }
    while !w.fronts.is_empty() {
        let last = w.fronts.len() - 1;
        close_front(&mut w, last);
    }
    let mut ok: bool = !w.failed;
    for r in &w.trace {
        if ok && !collect_face(r, emit, &mut area) {
            ok = false;
        }
    }
    ok && wanted > 0.0f64 && fabs(area - wanted) <= fmax(1.0f64, wanted * 0.005f64)
}

/// # Safety
/// Supply a readable array of edges until the first callback. The callback
/// must accept the given context and borrow the ring only for that call.
/// It may start another solve or release the original edge array.
#[no_mangle]
pub unsafe extern "C" fn roof_skeleton(
    edges: *mut RoofEdge,
    count0: i32,
    emit: Option<RoofSweep>,
    ctx: *mut c_void,
) -> bool {
    if edges.is_null() || count0 < 3 || count0 > ROOF_EDGES {
        return false;
    }

    let Some(emit_fn) = emit else {
        return false;
    };
    // Finish borrowing caller memory before a callback can replace or
    // free that array. Only the geometric fields of each edge are used.
    let input = unsafe { std::slice::from_raw_parts(edges, count0 as usize) }.to_vec();
    skeleton_faces(&input, &mut |face, ring| {
        // SAFETY: `ring` is a live buffer of `ring.len()` points for the
        // duration of the call, and `ctx` is forwarded unchanged.
        unsafe { emit_fn(ctx, face, ring.as_mut_ptr(), ring.len() as i32) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)], pitch: f64) -> Vec<RoofEdge> {
        let n = points.len();
        (0..n)
            .map(|i| {
                let (ax, ay) = points[i];
                let (bx, by) = points[(i + 1) % n];
                RoofEdge {
                    a: v(ax, ay),
                    b: v(bx, by),
                    pitch,
                    next: ((i + 1) % n) as i32,
                    ..Default::default()
                }
            })
            .collect()
    }

    fn run(edges: &[RoofEdge]) -> (bool, Vec<(RoofFace, Vec<V>)>) {
        let mut faces = Vec::new();
        let ok = skeleton_faces(edges, &mut |f, q: &mut [V]| {
            faces.push((f, q.to_vec()));
            true
        });
        (ok, faces)
    }

    #[test]
    fn square_hip_roof_has_four_faces() {
        let edges = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 6.0);
        let (ok, faces) = run(&edges);
        assert!(ok);
        assert_eq!(faces.len(), 4);
        let total: f64 = faces.iter().map(|(_, q)| ring_area_of(q)).sum();
        assert!((total - 100.0).abs() < 1e-6, "{total}");
        for (f, q) in &faces {
            assert!(ring_area_of(q) > 0.0);
            assert!((f.pitch - 6.0).abs() < 1e-9);
        }
    }

    #[test]
    fn l_shape_covers_footprint() {
        let pts = [
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (10.0, 10.0),
            (10.0, 20.0),
            (0.0, 20.0),
        ];
        let (ok, faces) = run(&ring(&pts, 8.0));
        assert!(ok);
        assert_eq!(faces.len(), 6);
        let total: f64 = faces.iter().map(|(_, q)| ring_area_of(q)).sum();
        assert!((total - 300.0).abs() < 0.5, "{total}");
    }

    #[test]
    fn rejects_bad_input() {
        let mut edges = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 6.0);
        assert!(!run(&edges[..2]).0);
        edges[1].next = 7;
        assert!(!run(&edges).0);
        let mut fixed = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 6.0);
        for e in &mut fixed {
            e.fixed = true;
        }
        assert!(!run(&fixed).0);
    }

    #[test]
    fn emit_failure_stops() {
        let edges = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 6.0);
        let mut calls = 0;
        let ok = skeleton_faces(&edges, &mut |_, _: &mut [V]| {
            calls += 1;
            false
        });
        assert!(!ok);
        assert_eq!(calls, 1);
    }

    unsafe extern "C" fn count_face(ctx: *mut c_void, _: RoofFace, q: *mut V, n: i32) -> bool {
        assert!(!q.is_null() && n >= 3);
        *(ctx as *mut i32) += 1;
        true
    }

    #[test]
    fn native_callback_may_retire_input_and_solve_again() {
        struct State {
            edges: Vec<RoofEdge>,
            outer: usize,
            inner: i32,
        }
        unsafe extern "C" fn replace_edges(
            ctx: *mut c_void,
            _: RoofFace,
            _: *mut V,
            _: i32,
        ) -> bool {
            // SAFETY: the outer solve owns this state for the test. The
            // nested solve uses only the separate integer as its context.
            let state = unsafe { &mut *ctx.cast::<State>() };
            state.outer += 1;
            if state.outer == 1 {
                state.edges = ring(&[(0., 0.), (30., 0.), (15., 16.)], 8.);
                return unsafe {
                    roof_skeleton(
                        state.edges.as_mut_ptr(),
                        3,
                        Some(count_face),
                        (&raw mut state.inner).cast(),
                    )
                };
            }
            true
        }
        let mut state = State {
            edges: ring(&[(0., 0.), (10., 0.), (10., 10.), (0., 10.)], 6.),
            outer: 0,
            inner: 0,
        };
        let ok = unsafe {
            roof_skeleton(
                state.edges.as_mut_ptr(),
                4,
                Some(replace_edges),
                (&raw mut state).cast(),
            )
        };
        assert!(ok);
        assert_eq!((state.outer, state.inner), (4, 3));
    }

    #[test]
    fn c_entry_point_forwards_faces() {
        let mut edges = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 6.0);
        let mut count = 0i32;
        let ok = unsafe {
            roof_skeleton(
                edges.as_mut_ptr(),
                edges.len() as i32,
                Some(count_face),
                (&mut count as *mut i32).cast(),
            )
        };
        assert!(ok);
        assert_eq!(count, 4);
        let none = unsafe { roof_skeleton(edges.as_mut_ptr(), 2, Some(count_face), null_mut()) };
        assert!(!none);
    }
}
