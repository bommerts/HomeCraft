use crate::*;
use std::collections::HashMap;
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Border {
    pub a: V,
    pub b: V,
    pub wall: *mut Json,
    pub line: *mut Json,
    pub upper: bool,
    pub gable: bool,
    pub used: bool,
    pub line_depth: f64,
    pub bearing: f64,
    thickness: f64,
    forward: bool,
}
/* Most edges one boundary holds. */
const BOUNDARY_LIMIT: usize = 1024;
/* Fixed-capacity edge set: `edge` always has BOUNDARY_LIMIT slots and the
first `n` are live. */
struct Boundary {
    pub edge: Vec<Border>,
    pub n: i32,
    pub overflow: bool,
}
impl Boundary {
    fn new() -> Boundary {
        Boundary {
            edge: vec![Border::default(); BOUNDARY_LIMIT],
            n: 0,
            overflow: false,
        }
    }
}
fn rounded_point(p: V) -> V {
    return v(
        round(p.x * 10000.0f64) / 10000.0f64,
        round(p.y * 10000.0f64) / 10000.0f64,
    );
}

fn center_of(a: V, b: V) -> V {
    return mul(add(a, b), 0.5f64);
}

fn edge_dir(e: Border) -> V {
    return unit(sub(e.b, e.a));
}

/* Crossing of lines p + t u and q + s d, or None when they are parallel or
the crossing is not finite. */
fn line_cross(p: V, u: V, q: V, d: V) -> Option<V> {
    let det: f64 = cross(u, d);
    if fabs(det) < 1e-09f64 {
        return None;
    }
    let result = add(p, mul(u, cross(sub(q, p), d) / det));
    (result.x + result.y).is_finite().then_some(result)
}

fn add_edge(set: &mut Boundary, edge: Border) {
    if dist(edge.a, edge.b) < 0.001f64 {
        return;
    }
    if set.n as usize >= BOUNDARY_LIMIT {
        (*set).overflow = true;
        return;
    }
    (*set).edge[{
        let old = (*set).n;
        (*set).n += 1;
        old
    } as usize] = edge;
}

/* Walk one closed loop from `start` into `out`, marking edges used. Returns
the loop size or -1 when it does not close within ROOF_EDGES (or `out`). */
fn next_loop(set: &mut Boundary, start: i32, out: &mut [Border]) -> i32 {
    let mut current: i32 = start;
    let mut n: i32 = 0;
    loop {
        if current < 0 || n >= ROOF_EDGES || n as usize >= out.len() {
            return -1i32;
        }
        let e: &mut Border = &mut set.edge[current as usize];
        out[n as usize] = *e;
        n += 1;
        e.used = true;
        let e: Border = *e;
        if dist(e.b, out[0].a) < 0.02f64 {
            return n;
        }
        current = -1i32;
        let mut best: f64 = -10i32 as f64;
        for (j, t) in set.edge[..set.n as usize].iter().enumerate() {
            if t.used || dist(e.b, t.a) > 0.02f64 {
                continue;
            }
            let d: V = edge_dir(e);
            let v0: V = edge_dir(*t);
            let angle: f64 = atan2(cross(d, v0), dot(d, v0));
            if angle > best {
                best = angle;
                current = j as i32;
            }
        }
    }
}

// Resolve graph identities against this drawing before reading a tag or wall.
// A face can survive a wall replacement between editor events.
fn plan_borders(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    graph: FaceView<'_>,
    upper: bool,
) -> Vec<Border> {
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags: HashMap<_, _> = drawing
        .field(c"roomTags")
        .children()
        .map(|tag| (tag.as_ptr().cast_mut(), tag))
        .collect();
    let covered: Vec<bool> = graph
        .rooms()
        .iter()
        .map(|room| {
            let tag = tags.get(&room.tag).copied().unwrap_or_else(PlanRef::empty);
            upper || tag.option(c"roofOver", profiles.kind(tag) != c"exterior")
        })
        .collect();
    let inside = |index: i32| covered.get(index as usize).copied().unwrap_or(false);
    let walls: HashMap<_, _> = drawing
        .field(c"walls")
        .children()
        .map(|wall| (wall.as_ptr().cast_mut(), wall))
        .collect();
    graph
        .edges()
        .iter()
        .filter_map(|edge| {
            let left = inside(edge.left);
            if left == inside(edge.right) {
                return None;
            }
            let wall = *walls.get(&edge.wall)?;
            let (a, b) = if left {
                (edge.a, edge.b)
            } else {
                (edge.b, edge.a)
            };
            // Bearing is sampled at the original wall cut, before reversing the edge.
            let h = wall_height_at(wall, dist(wall.point(c"a"), edge.a));
            Some(Border {
                a,
                b,
                wall: edge.wall,
                upper,
                bearing: round(h * 1000.) / 1000.,
                forward: dot(unit(sub(b, a)), wall.direction()) > 0.,
                thickness: wall.num(c"thickness"),
                ..Border::default()
            })
        })
        .collect()
}

fn border_corner(prev: Border, cur: Border) -> V {
    let d = edge_dir(prev);
    let e = edge_dir(cur);
    let a = sub(prev.b, mul(perp(d), prev.thickness * 0.5));
    let b = sub(cur.a, mul(perp(e), cur.thickness * 0.5));
    match line_cross(a, d, b, e) {
        Some(out) if dist(out, b) < 1200. => out,
        _ => b,
    }
}

fn footprint_borders(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    upper: bool,
    all: &mut Boundary,
) -> bool {
    if level.is_null() {
        return true;
    }
    let faces = DetectedFaces::new(drawing, level.id());
    if faces.limited() {
        return false;
    }
    let mut raw = Boundary::new();
    for edge in plan_borders(library, drawing, FaceView::detected(&faces), upper) {
        add_edge(&mut raw, edge);
        if raw.overflow {
            return false;
        }
    }
    let mut ring = vec![Border::default(); ROOF_EDGES as usize];
    for i in 0..raw.n {
        if raw.edge[i as usize].used {
            continue;
        }
        let count = next_loop(&mut raw, i, &mut ring);
        if count < 3 {
            return false;
        }
        let n = count as usize;
        let first = usize::from(ring[0].forward);
        for k in 0..n {
            let j = (k + first) % n;
            let e = ring[j];
            add_edge(
                all,
                Border {
                    a: border_corner(ring[(j + n - 1) % n], e),
                    b: border_corner(e, ring[(j + 1) % n]),
                    ..e
                },
            );
        }
    }
    !all.overflow
}

unsafe fn gable_bumps(p: *mut Json, level: *mut Json, all: &mut Boundary) {
    let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
    let original: i32 = (*all).n;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let line: *mut Json = at(lines, i);
                if !is(line, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(line, c"a".as_ptr().cast_mut());
                let b: V = pt(line, c"b".as_ptr().cast_mut());
                let center: V = center_of(a, b);
                let u: V = unit(sub(b, a));
                let mut hit: Option<Border> = None;
                let mut best: f64 = 120.01f64;
                let mut alcove: bool = false;
                for e in &all.edge[..original as usize] {
                    let d: V = edge_dir(*e);
                    if e.upper || fabs(cross(d, u)) > 0.02f64 {
                        continue;
                    }
                    let x: f64 = dot(sub(a, e.a), d);
                    let y: f64 = dot(sub(b, e.a), d);
                    let height: f64 = -dot(sub(center, e.a), perp(d));
                    let overlap: f64 = fmin(dist(e.a, e.b), fmax(x, y)) - fmax(0.0f64, fmin(x, y));
                    if fabs(height) <= 0.5f64 && overlap > (-1i32 as f64) {
                        alcove = true;
                    }
                    if overlap < 6.0f64 || height <= 0.5f64 || height > 120.0f64 || height >= best {
                        continue;
                    }
                    best = height;
                    hit = Some(*e);
                }
                let Some(hit) = hit.filter(|_| dist(a, b) >= 12.0f64) else {
                    i += 1;
                    continue 'cycle1;
                };
                let d: V = edge_dir(hit);
                let up: V = perp(d);
                let left: V = if dot(d, u) > 0.0f64 { a } else { b };
                let right: V = if dot(d, u) > 0.0f64 { b } else { a };
                let q: [V; 4] = [
                    add(left, mul(up, best)),
                    left,
                    right,
                    add(right, mul(up, best)),
                ];
                let h: f64 = if hit.bearing > 0.0f64 {
                    hit.bearing
                } else {
                    num(level, c"height".as_ptr().cast_mut())
                };
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        add_edge(
                            all,
                            Border {
                                a: q[k as usize],
                                b: q[((k + 1) % 4) as usize],
                                line: if k == 3 { null_mut::<Json>() } else { line },
                                gable: k == 1 && !alcove,
                                line_depth: best,
                                bearing: h,
                                ..Default::default()
                            },
                        );
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

fn region_inside(all: &Boundary, q: V) -> bool {
    let mut winding: [i32; 2] = [0; 2];
    for e in &all.edge[..all.n as usize] {
        if (e.a.y > q.y) == (e.b.y > q.y) {
            continue;
        }
        if e.a.x + ((q.y - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y) > q.x {
            winding[e.upper as usize] += if e.b.y > e.a.y { 1 } else { -1i32 };
        }
    }
    winding[0] > 0 && winding[1] == 0
}

// Split a lower footprint at every contact with the story above. Only
// intervals with room for a roof on exactly one side remain.

fn difference(all: &Boundary, result: &mut Boundary) -> bool {
    if all.overflow {
        return false;
    }
    let edges = &all.edge[..all.n as usize];
    let mut cuts: Vec<f64> = Vec::with_capacity(2 + 2 * edges.len());
    for (i, &e) in edges.iter().enumerate() {
        let axis: V = edge_dir(e);
        let len: f64 = dist(e.a, e.b);
        cuts.clear();
        cuts.push(0.0f64);
        cuts.push(len);
        for (j, t) in edges.iter().enumerate() {
            if i == j {
                continue;
            }
            let u: V = sub(t.b, t.a);
            let delta: V = sub(t.a, e.a);
            let det: f64 = cross(axis, u);
            if fabs(det) < 1e-08f64 {
                if fabs(cross(delta, axis)) > 0.01f64 {
                    continue;
                }
                cuts.push(clamp(dot(delta, axis), 0.0f64, len));
                cuts.push(clamp(dot(sub(t.b, e.a), axis), 0.0f64, len));
            } else {
                let x: f64 = cross(delta, u) / det;
                let y: f64 = cross(delta, axis) / det;
                if y >= (-1e-05f64) && y <= 1.00001f64 && x > 0.0f64 && x < len {
                    cuts.push(x);
                }
            }
        }
        /* Same order as the old qsort for finite cuts; NaN sorts last. */
        cuts.sort_unstable_by(f64::total_cmp);
        for j in 1..cuts.len() {
            if cuts[j] - cuts[j - 1] < 0.005f64 {
                continue;
            }
            let a: V = add(e.a, mul(axis, cuts[j - 1]));
            let b: V = add(e.a, mul(axis, cuts[j]));
            let mid: V = center_of(a, b);
            let shift: V = mul(perp(axis), 0.01f64);
            let left: bool = region_inside(all, add(mid, shift));
            let right: bool = region_inside(all, sub(mid, shift));
            if left == right {
                continue;
            }
            let mut item: Border = e;
            item.a = if left { a } else { b };
            item.b = if left { b } else { a };
            let n = result.n as usize;
            match result.edge[..n]
                .iter_mut()
                .find(|prev| dist(prev.a, item.a) < 0.01f64 && dist(prev.b, item.b) < 0.01f64)
            {
                Some(prev) => {
                    if item.upper {
                        *prev = item;
                    }
                }
                None => add_edge(result, item),
            }
            if result.overflow {
                return false;
            }
        }
    }
    true
}

/* Merge collinear neighbours and fold small or narrow alcoves in the first
`n` borders of `loop_`. Returns the new count. Needs `n <= loop_.len()`. */
unsafe fn clean_loop(loop_: &mut [Border], mut n: i32, s: *mut Json) -> i32 {
    let alcove: f64 = number(s, c"roofMinAlcove".as_ptr().cast_mut(), 24.0f64);
    {
        let mut i: i32 = 0;
        while i < n && n > 3 {
            let j: i32 = (i + 1) % n;
            let a: Border = loop_[i as usize];
            let b: Border = loop_[j as usize];
            if dot(edge_dir(a), edge_dir(b)) > 0.999999f64
                && (a.upper as i32) == (b.upper as i32)
                && (a.gable as i32) == (b.gable as i32)
            {
                let mut joined: Border = if dist(a.a, a.b) >= dist(b.a, b.b) {
                    a
                } else {
                    b
                };
                joined.a = a.a;
                joined.b = b.b;
                loop_[i as usize] = joined;
                loop_.copy_within((j + 1) as usize..n as usize, j as usize);
                n -= 1;
                i = 0;
            } else {
                i += 1;
            }
        }
    }
    if !s.is_null() && n >= 8 {
        {
            let mut i: i32 = 0;
            'cycle2: while i < n {
                {
                    let a: Border = loop_[i as usize];
                    let b: Border = loop_[((i + 1) % n) as usize];
                    let c: Border = loop_[((i + 2) % n) as usize];
                    let d: Border = loop_[((i + 3) % n) as usize];
                    let e: Border = loop_[((i + 4) % n) as usize];
                    if ((a.upper as i32) != 0
                        || (b.upper as i32) != 0
                        || (c.upper as i32) != 0
                        || (d.upper as i32) != 0
                        || (e.upper as i32) != 0
                        || !b.line.is_null()
                        || !c.line.is_null()
                        || !d.line.is_null()
                        || cross(edge_dir(a), edge_dir(b)) < 0.99f64
                        || dot(edge_dir(a), edge_dir(c)) < 0.99999f64
                        || dot(edge_dir(b), edge_dir(d)) > (-0.99999f64)
                        || dot(edge_dir(a), edge_dir(e)) < 0.99999f64
                        || fabs(cross(edge_dir(a), sub(e.a, a.a))) > 0.5f64)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let width: f64 = dist(c.a, c.b);
                    let small: bool =
                        width < alcove && fmax(dist(b.a, b.b), dist(d.a, d.b)) < alcove;
                    if !small
                        && width
                            >= build_edge(b, null_mut::<Json>(), s, false).overhang
                                + build_edge(d, null_mut::<Json>(), s, false).overhang
                                + 1.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let mut tmp: Vec<Border> = Vec::with_capacity(n as usize);
                    let mut joined: Border = if dist(a.a, a.b) >= dist(e.a, e.b) {
                        a
                    } else {
                        e
                    };
                    joined.a = a.a;
                    joined.b = e.b;
                    tmp.push(joined);
                    for j in 1..n - 4 {
                        tmp.push(loop_[((i + 4 + j) % n) as usize]);
                    }
                    n -= 4;
                    loop_[..n as usize].copy_from_slice(&tmp);
                    i = -1i32;
                    if n < 8 {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    return n;
}

fn rise_allowance(s: PlanRef<'_>) -> f64 {
    return s.num(c"roofRaiseLower")
        + (if (s.is(c"roofFraming", c"trusses") as i32) != 0 {
            s.num(c"roofHeelHeight")
        } else {
            s.num(c"roofRaiseOffPlate")
        });
}

fn square_depth(s: PlanRef<'_>, pitch: f64) -> f64 {
    return clamp(s.number(c"roofThickness", 8.75f64), 0.01f64, 1200.0f64)
        * hypot(1.0f64, pitch / 12.0f64);
}

unsafe fn roof_cover(s: *mut Json, pitch: f64) -> *mut i8 {
    let key: *mut i8 = if pitch < 2.0f64 {
        c"roofLowSlopeMaterial".as_ptr().cast_mut()
    } else {
        c"roofMaterial".as_ptr().cast_mut()
    };
    let cover: *mut i8 = text(s, key);
    return (if (*cover as i32) != 0 {
        cover
    } else {
        (if pitch < 2.0f64 {
            c"roof-membrane-white".as_ptr().cast_mut()
        } else {
            c"roof-shingle-charcoal".as_ptr().cast_mut()
        })
    });
}

unsafe fn set_style(loop_: *mut Border, n: i32, style: *mut i8, s: *mut Json, source: &Boundary) {
    if style.is_null() || strcmp(style, c"keep".as_ptr().cast_mut()) == 0 {
        return;
    }
    let mut high: i32 = 0;
    let mut max: f64 = 0.0f64;
    let mut b: Bounds = Bounds::default();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let e: Border = *loop_.offset(i as isize);
                include(&raw mut b, e.a);
                if (e.upper as i32) != 0 || e.wall.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let v0: f64 =
                    dist(e.a, e.b) * ((if edge_dir(e).x > 0.7f64 { 2 } else { 1 }) as f64);
                if v0 > max {
                    max = v0;
                    high = i;
                }
            }
            i += 1;
        }
    }
    let half: f64 = fmin(b.hi.x - b.lo.x, b.hi.y - b.lo.y) * 0.5f64;
    let pitch: f64 = number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64);
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let a: Border = *loop_.offset((((i + n) - 1) % n) as isize);
                let e: Border = *loop_.offset(i as isize);
                let next: Border = *loop_.offset(((i + 1) % n) as isize);
                let wall: *mut Json = e.wall;
                if wall.is_null() || (e.upper as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let d: V = edge_dir(e);
                let before: V = edge_dir(a);
                let after: V = edge_dir(next);
                let length0: f64 = dist(e.a, e.b);
                let other: f64 = fmax(dist(a.a, a.b), dist(next.a, next.b));
                let end: bool = cross(before, d) > 0.5f64
                    && cross(d, after) > 0.5f64
                    && dot(before, after) < (-0.95f64)
                    && (length0 < other - 0.5f64
                        || (fabs(length0 - other) <= 0.5f64 && fabs(d.y) > fabs(d.x)));
                let r: *mut Json = node(OBJECT);
                let h: f64 = (if e.bearing > 0.0f64 {
                    e.bearing
                } else {
                    num(wall, c"height".as_ptr().cast_mut())
                }) + square_depth(PlanRef::from_raw(s), pitch);
                if strcmp(style, c"flat".as_ptr().cast_mut()) == 0 {
                    setnum(r, c"pitch".as_ptr().cast_mut(), 0.0f64);
                } else if strcmp(style, c"shed".as_ptr().cast_mut()) == 0 {
                    let highdir: V = edge_dir(*loop_.offset(high as isize));
                    if fabs(cross(d, highdir)) >= 0.1f64 {
                        setbool(r, c"gable".as_ptr().cast_mut(), true);
                    } else if dot(d, highdir) > 0.9f64 {
                        setbool(r, c"shedHigh".as_ptr().cast_mut(), true);
                    } else {
                        setnum(r, c"pitch".as_ptr().cast_mut(), pitch);
                    }
                } else if strcmp(style, c"dutch".as_ptr().cast_mut()) == 0 && (end as i32) != 0 {
                    setbool(r, c"dutch".as_ptr().cast_mut(), true);
                    setnum(
                        r,
                        c"upperStart".as_ptr().cast_mut(),
                        round(h + (fmin(half * 0.4f64, 72.0f64) * pitch) / 12.0f64),
                    );
                } else if (end as i32) != 0
                    && (strcmp(style, c"gable".as_ptr().cast_mut()) == 0
                        || strcmp(style, c"saltbox".as_ptr().cast_mut()) == 0
                        || strcmp(style, c"gambrel".as_ptr().cast_mut()) == 0)
                {
                    setbool(r, c"gable".as_ptr().cast_mut(), true);
                } else if strcmp(style, c"gambrel".as_ptr().cast_mut()) == 0
                    || strcmp(style, c"mansard".as_ptr().cast_mut()) == 0
                {
                    let mansard: bool = strcmp(style, c"mansard".as_ptr().cast_mut()) == 0;
                    let lower: f64 = if (mansard as i32) != 0 {
                        24.0f64
                    } else {
                        clamp(pitch * 3.0f64, 16.0f64, 24.0f64)
                    };
                    setnum(r, c"pitch".as_ptr().cast_mut(), lower);
                    setnum(
                        r,
                        c"upperPitch".as_ptr().cast_mut(),
                        if (mansard as i32) != 0 {
                            fmin(4.0f64, pitch)
                        } else {
                            pitch
                        },
                    );
                    setnum(
                        r,
                        c"upperStart".as_ptr().cast_mut(),
                        round(
                            h + ((if (mansard as i32) != 0 {
                                clamp(half * 0.2f64, 18.0f64, 48.0f64)
                            } else {
                                fmax(24.0f64, half * 0.3f64)
                            }) * lower)
                                / 12.0f64,
                        ),
                    );
                } else if strcmp(style, c"saltbox".as_ptr().cast_mut()) == 0 {
                    setnum(
                        r,
                        c"pitch".as_ptr().cast_mut(),
                        if d.x < (-0.5f64) {
                            fmin(24.0f64, pitch * 2.0f64)
                        } else {
                            pitch
                        },
                    );
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < (*source).n {
                        {
                            let part: Border = (*source).edge[j as usize];
                            if part.wall.is_null()
                                || (part.upper as i32) != 0
                                || fabs(cross(edge_dir(part), d)) > 0.002f64
                                || fabs(cross(d, sub(part.a, e.a))) > 0.5f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a0: f64 = dot(d, sub(part.a, e.a));
                            let b0: f64 = dot(d, sub(part.b, e.a));
                            if fmin(length0, fmax(a0, b0)) - fmax(0.0f64, fmin(a0, b0)) < 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let knee: bool = flag(
                                get(part.wall, c"roof".as_ptr().cast_mut()),
                                c"knee".as_ptr().cast_mut(),
                            );
                            if count(r) != 0 || (knee as i32) != 0 {
                                let item: *mut Json =
                                    put(part.wall, c"roof".as_ptr().cast_mut(), copy(r));
                                if knee {
                                    setbool(item, c"knee".as_ptr().cast_mut(), true);
                                }
                            } else {
                                unset(part.wall, c"roof".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                drop(r);
            }
            i += 1;
        }
    }
}

unsafe fn build_edge(edge: Border, level: *mut Json, s: *mut Json, plain: bool) -> RoofEdge {
    let w: *mut Json = edge.wall;
    let r: *mut Json = (if (plain as i32) != 0 {
        null_mut::<Json>()
    } else {
        (if !edge.line.is_null() {
            edge.line
        } else {
            get(w, c"roof".as_ptr().cast_mut())
        })
    });
    let pitch: f64 = clamp(
        number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
        0.0f64,
        120.0f64,
    );
    let rail: bool = (is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut h: f64 = if (rail as i32) != 0 {
        num(level, c"height".as_ptr().cast_mut())
    } else {
        number(
            w,
            c"height".as_ptr().cast_mut(),
            num(level, c"height".as_ptr().cast_mut()),
        )
    };
    if !rail && edge.bearing > 0.0f64 {
        h = edge.bearing;
    }
    if edge.upper {
        h = num(level, c"height".as_ptr().cast_mut());
    }
    let gable: bool =
        !plain && ((flag(r, c"gable".as_ptr().cast_mut()) as i32) != 0 || (edge.gable as i32) != 0);
    let mut result: RoofEdge = RoofEdge {
        a: edge.a,
        b: edge.b,
        wall: if !w.is_null() { w } else { edge.line },
        base: num(level, c"elevation".as_ptr().cast_mut())
            + h
            + square_depth(PlanRef::from_raw(s), pitch)
            + rise_allowance(PlanRef::from_raw(s)),
        pitch: clamp(
            number(r, c"pitch".as_ptr().cast_mut(), pitch),
            0.0f64,
            120.0f64,
        ),
        fixed: (edge.upper as i32) != 0
            || (gable as i32) != 0
            || (flag(r, c"shedHigh".as_ptr().cast_mut()) as i32) != 0,
        abut: edge.upper,
        ..Default::default()
    };
    let eave: f64 = number(s, c"eaveOverhang".as_ptr().cast_mut(), 18.0f64);
    if result.fixed {
        result.overhang = if (edge.upper as i32) != 0 {
            0.0f64
        } else {
            number(
                r,
                c"overhang".as_ptr().cast_mut(),
                if (gable as i32) != 0 {
                    number(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64)
                } else {
                    eave
                },
            )
        };
    } else if !flag(s, c"roofSameEaves".as_ptr().cast_mut())
        && (option(s, c"roofSameHeight".as_ptr().cast_mut(), true) as i32) != 0
    {
        let factor: f64 = if result.pitch > 0.01f64 && pitch > 0.01f64 {
            clamp(pitch / result.pitch, 0.25f64, 2.0f64)
        } else {
            1.0f64
        };
        result.overhang = if !edge.line.is_null() {
            (eave * factor)
        } else {
            number(r, c"overhang".as_ptr().cast_mut(), eave * factor)
        };
    } else {
        result.overhang = if !edge.line.is_null() {
            eave
        } else {
            number(r, c"overhang".as_ptr().cast_mut(), eave)
        };
        result.base += (result.pitch * result.overhang - pitch * eave) / 12.0f64;
    }
    if !plain && !edge.line.is_null() && (edge.gable as i32) != 0 {
        result.overhang = number(
            edge.line,
            c"overhang".as_ptr().cast_mut(),
            fmax(
                number(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64),
                eave - edge.line_depth,
            ),
        );
    }
    if !edge.upper
        && ((flag(r, c"dutch".as_ptr().cast_mut()) as i32) != 0
            || num(r, c"upperPitch".as_ptr().cast_mut()) > 0.0f64)
    {
        result.change = num(level, c"elevation".as_ptr().cast_mut())
            + number(r, c"upperStart".as_ptr().cast_mut(), h + 36.0f64);
        result.upper = if (flag(r, c"dutch".as_ptr().cast_mut()) as i32) != 0 {
            0.0f64
        } else {
            clamp(num(r, c"upperPitch".as_ptr().cast_mut()), 0.0f64, 120.0f64)
        };
    }
    return result;
}

/* One region being built. `edges` never holds more than ROOF_EDGES items. */
struct Draft {
    pub level: *mut Json,
    pub s: *mut Json,
    pub out: *mut Json,
    pub edges: Vec<RoofEdge>,
}
unsafe fn plane_id(out: *mut Json, plane: *mut Json, level: *mut Json, e: RoofEdge, stage: i32) {
    let mut key: [i8; 512] = [0; 512];
    let mut name: [i8; 560] = [0; 560];
    if !e.wall.is_null() && (*id(e.wall) as i32) != 0 {
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 512]>(),
            c"rf_%.460s%s".as_ptr().cast_mut(),
            id((e).wall),
            (if (stage != 0) {
                c"_u1".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        );
    } else {
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 512]>(),
            c"rf_%.400s_%.0f_%.0f%s".as_ptr().cast_mut(),
            id(level),
            ((((e).a).x + ((e).b).x) * 0.5f64),
            ((((e).a).y + ((e).b).y) * 0.5f64),
            (if (stage != 0) {
                c"_u1".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        );
    }
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 560]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    {
        let mut k: i32 = 2;
        while !find_id(out, &raw mut name as *mut i8).is_null() {
            snprintf(
                &raw mut name as *mut i8,
                size_of::<[i8; 560]>(),
                c"%s_%d".as_ptr().cast_mut(),
                &raw mut key as *mut i8,
                k,
            );
            k += 1;
        }
    }
    setstr(plane, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
}

unsafe fn roof_data(
    s: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    normal: V,
    base: f64,
    pitch: f64,
    outline: *mut Json,
) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level);
    setpt(o, c"baseA".as_ptr().cast_mut(), rounded_point(a));
    setpt(o, c"baseB".as_ptr().cast_mut(), rounded_point(b));
    setpt(o, c"up".as_ptr().cast_mut(), normal);
    setnum(
        o,
        c"baseHeight".as_ptr().cast_mut(),
        round(base * 10000.0f64) / 10000.0f64,
    );
    setnum(
        o,
        c"pitch".as_ptr().cast_mut(),
        round(pitch * 1000000.0f64) / 1000000.0f64,
    );
    setnum(
        o,
        c"thickness".as_ptr().cast_mut(),
        round(square_depth(PlanRef::from_raw(s), pitch) * 10000.0f64) / 10000.0f64,
    );
    setnum(
        o,
        c"rafterDepth".as_ptr().cast_mut(),
        number(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
    );
    setstr(
        o,
        c"framing".as_ptr().cast_mut(),
        if (is(
            s,
            c"roofFraming".as_ptr().cast_mut(),
            c"trusses".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"trusses".as_ptr().cast_mut()
        } else {
            c"rafters".as_ptr().cast_mut()
        },
    );
    setstr(o, c"material".as_ptr().cast_mut(), roof_cover(s, pitch));
    put(o, c"outline".as_ptr().cast_mut(), outline);
    return o;
}

fn on_line(a: V, b: V, normal: V, c: f64) -> bool {
    return fabs(dot(a, normal) - c) < 0.01f64 && fabs(dot(b, normal) - c) < 0.01f64;
}

/* Drop duplicate and collinear points from the first `n` of `q`. Returns the
new count. Needs `n <= q.len()`. */
fn simplify(q: &mut [V], mut n: i32) -> i32 {
    let mut i: i32 = 0;
    while i < n && n >= 3 {
        let a: V = q[((i + n - 1) % n) as usize];
        let b: V = q[i as usize];
        let c: V = q[((i + 1) % n) as usize];
        if dist(a, b) < 0.0001f64 || dist(closest(b, a, c), b) < 0.0001f64 {
            q.copy_within((i + 1) as usize..n as usize, i as usize);
            n -= 1;
            i = 0;
        } else {
            i += 1;
        }
    }
    n
}

/* Move each side of ring `q` outward by its own `shift` and return the new
corners. Corners that land on the previous one are dropped. Needs one shift
per point; extra shifts are ignored. */
fn offset_ring(q: &[V], shift: &[f64]) -> Vec<V> {
    let n = q.len();
    let mut poly: Vec<V> = Vec::with_capacity(n);
    for i in 0..n {
        let j = (i + n - 1) % n;
        let a: V = unit(sub(q[i], q[j]));
        let b: V = unit(sub(q[(i + 1) % n], q[i]));
        let first: V = add(q[i], mul(perp(a), shift[j]));
        let second: V = add(q[i], mul(perp(b), shift[i]));
        let result: V = match line_cross(first, a, second, b) {
            Some(x) if !(dist(x, q[i]) > 100000.0f64) => x,
            _ => second,
        };
        let result = rounded_point(result);
        if poly
            .last()
            .map_or(true, |&last| dist(last, result) >= 0.01f64)
        {
            poly.push(result);
        }
    }
    if poly.len() > 1 && dist(poly[0], poly[poly.len() - 1]) < 0.01f64 {
        poly.pop();
    }
    poly
}

unsafe fn edge_offset(q: &[V], shift: &[f64]) -> *mut Json {
    let poly: *mut Json = node(ARRAY);
    for p in offset_ring(q, shift) {
        push(poly, point(p));
    }
    return poly;
}

/* How far each side of face ring `q` moves out to form the overhang. A side
on the face's own eave uses that edge's overhang; a side along a fixed edge
uses the first matching fixed edge. All other sides stay put. */
fn face_shifts(face: &RoofFace, e: &RoofEdge, q: &[V], edges: &[RoofEdge]) -> Vec<f64> {
    let n = q.len();
    let mut shift: Vec<f64> = vec![0.0f64; n];
    for i in 0..n {
        let a: V = q[i];
        let b: V = q[(i + 1) % n];
        if face.stage == 0 && on_line(a, b, face.normal, face.offset) {
            shift[i] = (dot(e.a, face.normal) - e.overhang - face.offset)
                * dot(face.normal, perp(unit(sub(b, a))));
            continue;
        }
        for t in edges {
            if !t.fixed || t.overhang <= 0.0f64 {
                continue;
            }
            let dir: V = unit(sub(t.b, t.a));
            let normal: V = perp(dir);
            let d: f64 = dot(sub(center_of(a, b), t.a), dir);
            if d < -1.0f64
                || d > dist(t.a, t.b) + 1.0f64
                || !on_line(a, b, normal, dot(t.a, normal))
            {
                continue;
            }
            shift[i] = (-t.overhang) * dot(dir, unit(sub(b, a)));
            break;
        }
    }
    shift
}

unsafe extern "C" fn make_face(
    context: *mut c_void,
    face: RoofFace,
    q: *mut V,
    mut n: i32,
) -> bool {
    // SAFETY: generate_region passes its live Draft as the context, and
    // nothing changes it while roof_skeleton runs.
    let draft: &Draft = &*(context as *const Draft);
    if n > 2048 || count(draft.out) >= 4096 {
        return false;
    }
    // SAFETY: roof_skeleton passes `q` with `n` live points for this call.
    let q: &mut [V] = if n > 0 && !q.is_null() {
        std::slice::from_raw_parts_mut(q, n as usize)
    } else {
        &mut []
    };
    n = simplify(q, q.len() as i32);
    if n < 3 {
        return true;
    }
    let q: &[V] = &q[..n as usize];
    if fabs(outline_area(q)) < 1.0f64 {
        return true;
    }
    let Some(&e) = usize::try_from(face.edge)
        .ok()
        .and_then(|i| draft.edges.get(i))
    else {
        return false;
    };
    let shift = face_shifts(&face, &e, q, &draft.edges);
    let ring: *mut Json = edge_offset(q, &shift);
    if !normalize_outline(ring) {
        drop(ring);
        return false;
    }
    let mut a: V = e.a;
    let mut b: V = e.b;
    let mut base: f64 = e.base;
    if face.stage != 0 {
        a = add(a, mul(face.normal, face.offset - dot(a, face.normal)));
        b = add(b, mul(face.normal, face.offset - dot(b, face.normal)));
        base = face.start;
    }
    let o: *mut Json = roof_data(
        draft.s,
        id(draft.level),
        a,
        b,
        face.normal,
        base,
        face.pitch,
        ring,
    );
    plane_id(draft.out, o, draft.level, e, face.stage);
    setbool(o, c"auto".as_ptr().cast_mut(), true);
    push(draft.out, o);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RegionRing {
    pub start: i32,
    pub n: i32,
    pub parent: i32,
    pub area: f64,
}

/* Split the draft edges into rings, each as (first edge, corners, shifts). A
ring ends at the edge that points back to its first edge. */
fn flat_rings(edges: &[RoofEdge]) -> Vec<(usize, Vec<V>, Vec<f64>)> {
    let mut rings = Vec::new();
    let mut i = 0usize;
    while i < edges.len() {
        let start = i;
        let mut q: Vec<V> = Vec::new();
        let mut shift: Vec<f64> = Vec::new();
        loop {
            let edge = edges[i];
            i += 1;
            q.push(edge.a);
            shift.push(-edge.overhang);
            if edge.next == start as i32 || i >= edges.len() {
                break;
            }
        }
        rings.push((start, q, shift));
    }
    rings
}

unsafe fn flat_region(draft: &Draft) -> bool {
    let Some(&e) = draft.edges.first() else {
        return false;
    };
    let holes: *mut Json = node(ARRAY);
    let mut outline: *mut Json = null_mut::<Json>();
    for (start, q, shift) in flat_rings(&draft.edges) {
        let ring: *mut Json = edge_offset(&q, &shift);
        if !normalize_outline(ring) {
            drop(ring);
            drop(holes);
            drop(outline);
            return false;
        }
        if start == 0 {
            outline = ring;
        } else {
            push(holes, ring);
        }
    }
    let normal: V = perp(unit(sub(e.b, e.a)));
    let o: *mut Json = roof_data(
        draft.s,
        id(draft.level),
        e.a,
        e.b,
        normal,
        (e.base
            - square_depth(
                PlanRef::from_raw(draft.s),
                number(draft.s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            ))
            + number(draft.s, c"roofThickness".as_ptr().cast_mut(), 8.75f64),
        0.0f64,
        outline,
    );
    if count(holes) != 0 {
        put(o, c"cutouts".as_ptr().cast_mut(), holes);
    } else {
        drop(holes);
    }
    plane_id(draft.out, o, draft.level, e, 0);
    setbool(o, c"auto".as_ptr().cast_mut(), true);
    push(draft.out, o);
    return true;
}

unsafe fn make_returns(d: *mut Draft, n: i32) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let edges: &[RoofEdge] = &(*d).edges;
                let g: RoofEdge = edges[i as usize];
                let ret: *mut Json = get(
                    get(g.wall, c"roof".as_ptr().cast_mut()),
                    c"roofReturn".as_ptr().cast_mut(),
                );
                if !g.fixed
                    || ret.is_null()
                    || (is(
                        ret,
                        c"style".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !flag(
                        get(g.wall, c"roof".as_ptr().cast_mut()),
                        c"gable".as_ptr().cast_mut(),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let tangent: V = unit(sub(g.b, g.a));
                let out: V = mul(perp(tangent), -1i32 as f64);
                let length0: f64 = dist(g.a, g.b);
                let depth: f64 = fmax(
                    1.0f64,
                    g.overhang + fmax(0.0f64, num(ret, c"extend".as_ptr().cast_mut())),
                );
                let full: bool = is(
                    ret,
                    c"style".as_ptr().cast_mut(),
                    c"full".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < (if (full as i32) != 0 { 1 } else { 2 })) {
                        {
                            let close: RoofEdge =
                                edges[((i + (if j != 0 { 1 } else { n - 1 })) % n) as usize];
                            let next: RoofEdge = edges[((i + 1) % n) as usize];
                            if ((close.fixed as i32) != 0
                                || close.pitch < 0.5f64
                                || ((full as i32) != 0 && (next.fixed as i32) != 0))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let corner: V = if j != 0 { g.b } else { g.a };
                            let dir: V = if j != 0 {
                                mul(tangent, -1i32 as f64)
                            } else {
                                tangent
                            };
                            let extent: f64 = if (full as i32) != 0 {
                                (length0 + next.overhang)
                            } else {
                                clamp(
                                    number(ret, c"length".as_ptr().cast_mut(), 24.0f64),
                                    6.0f64,
                                    length0 * 0.5f64,
                                )
                            };
                            let h: f64 = close.base - (close.pitch / 12.0f64) * close.overhang;
                            let pitch: f64 = if (option(ret, c"sloping".as_ptr().cast_mut(), true)
                                as i32)
                                != 0
                            {
                                close.pitch
                            } else {
                                0.0f64
                            };
                            let hip: bool = (get(ret, c"style".as_ptr().cast_mut()).is_null()
                                || (is(
                                    ret,
                                    c"style".as_ptr().cast_mut(),
                                    c"hip".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                                && pitch > 0.0f64
                                && extent - depth > (-close.overhang);
                            let a: V = sub(corner, mul(dir, close.overhang));
                            let b: V = add(corner, mul(dir, extent));
                            let c: V = add(a, mul(out, depth));
                            let e: V = add(b, mul(out, depth));
                            let x: V =
                                sub(b, mul(dir, if (hip as i32) != 0 { depth } else { 0.0f64 }));
                            {
                                let mut k: i32 = 0;
                                'cycle3: while (k < (if (hip as i32) != 0 { 2 } else { 1 })) {
                                    {
                                        let corners: [V; 4] = [
                                            if k != 0 { e } else { a },
                                            if k != 0 { b } else { c },
                                            if k != 0 { x } else { e },
                                            x,
                                        ];
                                        let ring: *mut Json = node(ARRAY);
                                        {
                                            let mut t: i32 = 0;
                                            while t < (if k != 0 { 3 } else { 4 }) {
                                                push(
                                                    ring,
                                                    point(rounded_point(corners[t as usize])),
                                                );
                                                t += 1;
                                            }
                                        }
                                        if !normalize_outline(ring) || count((*d).out) >= 4096 {
                                            drop(ring);
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let o: *mut Json = roof_data(
                                            (*d).s,
                                            id((*d).level),
                                            if k != 0 { e } else { c },
                                            if k != 0 { b } else { e },
                                            mul(if k != 0 { dir } else { out }, -1i32 as f64),
                                            h,
                                            pitch,
                                            ring,
                                        );
                                        if pitch == 0.0 {
                                            setnum(
                                                o,
                                                c"thickness".as_ptr().cast_mut(),
                                                number(
                                                    (*d).s,
                                                    c"fasciaHeight".as_ptr().cast_mut(),
                                                    7.25f64,
                                                ) + 1.5f64,
                                            );
                                        }
                                        setstr(o, c"returnOf".as_ptr().cast_mut(), id(g.wall));
                                        setbool(o, c"auto".as_ptr().cast_mut(), true);
                                        let mut uid: [i8; 512] = [0; 512];
                                        format_utf8!(
                                            ((&raw mut uid) as *mut i8),
                                            size_of::<[i8; 512]>(),
                                            c"rf_%.450s_ret%s%s".as_ptr().cast_mut(),
                                            id((g).wall),
                                            (if ((full as i32) != 0) {
                                                c"".as_ptr().cast_mut()
                                            } else {
                                                (if (j != 0) {
                                                    c"b".as_ptr().cast_mut()
                                                } else {
                                                    c"a".as_ptr().cast_mut()
                                                })
                                            }),
                                            (if (k != 0) {
                                                c"_h".as_ptr().cast_mut()
                                            } else {
                                                c"".as_ptr().cast_mut()
                                            })
                                        );
                                        if !find_id((*d).out, &raw mut uid as *mut i8).is_null() {
                                            drop(o);
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        setstr(
                                            o,
                                            c"id".as_ptr().cast_mut(),
                                            &raw mut uid as *mut i8,
                                        );
                                        let options: *mut Json =
                                            put(o, c"options".as_ptr().cast_mut(), node(OBJECT));
                                        setbool(
                                            options,
                                            c"gutters".as_ptr().cast_mut(),
                                            flag(ret, c"gutters".as_ptr().cast_mut()),
                                        );
                                        if !get(ret, c"shadowBoards".as_ptr().cast_mut()).is_null()
                                        {
                                            setbool(
                                                options,
                                                c"shadowBoards".as_ptr().cast_mut(),
                                                flag(ret, c"shadowBoards".as_ptr().cast_mut()),
                                            );
                                        }
                                        if !get(ret, c"ridgeCaps".as_ptr().cast_mut()).is_null() {
                                            setbool(
                                                options,
                                                c"ridgeCaps".as_ptr().cast_mut(),
                                                flag(ret, c"ridgeCaps".as_ptr().cast_mut()),
                                            );
                                        }
                                        push((*d).out, o);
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

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Extension {
    pub run: *mut Border,
    pub n: i32,
    pub keep: bool,
}
unsafe fn bay_mode(e: Border) -> *mut i8 {
    return text(
        get(e.wall, c"roof".as_ptr().cast_mut()),
        c"bayRoof".as_ptr().cast_mut(),
    );
}

unsafe fn collapse_bays(ring: *mut Border, mut n: i32, out: *mut Extension, nr: *mut i32) -> i32 {
    {
        let mut guard: i32 = 0;
        'cycle1: while guard < 24 && n >= 6 {
            {
                let mut found: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < n {
                        {
                            let mode: *mut i8 = bay_mode(*ring.offset(i as isize));
                            let mut cnt: i32 = 0;
                            let before: Border = *ring.offset((((i + n) - 1) % n) as isize);
                            if (*mode as i32) != 0 && (*bay_mode(before)) == 0 {
                                while (cnt < n - 2
                                    && (*bay_mode(*ring.offset(((i + cnt) % n) as isize)) as i32)
                                        != 0)
                                {
                                    cnt += 1;
                                }
                            } else if ((flag(
                                get(
                                    (*ring.offset(((i + 1) % n) as isize)).wall,
                                    c"roof".as_ptr().cast_mut(),
                                ),
                                c"extendDown".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                && cross(edge_dir(before), edge_dir(*ring.offset(i as isize)))
                                    < (-0.99f64)
                                && dot(
                                    edge_dir(before),
                                    edge_dir(*ring.offset(((i + 1) % n) as isize)),
                                ) > 0.99f64)
                            {
                                cnt = 3;
                            }
                            if cnt < 2 || n - cnt < 3 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let after: Border = *ring.offset(((i + cnt) % n) as isize);
                            let dir: V = edge_dir(before);
                            let outward: V = mul(perp(dir), -1i32 as f64);
                            if ((before.upper as i32) != 0
                                || (after.upper as i32) != 0
                                || dot(dir, edge_dir(after)) < 0.999f64
                                || fabs(dot(sub(after.a, before.b), outward)) > 0.5f64
                                || dot(sub(after.a, before.b), dir) < 1.0f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut depth: f64 = 0.0f64;
                            let mut length0: f64 = 0.0f64;
                            let mut front: Border = *ring.offset(i as isize);
                            let mut outside: bool = true;
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < cnt {
                                    {
                                        let e: Border = *ring.offset(((i + j) % n) as isize);
                                        let h: f64 = dot(sub(e.b, before.b), outward);
                                        if ((j < cnt - 1 && h < 0.5f64) || (e.upper as i32) != 0) {
                                            outside = false;
                                            break 'cycle4;
                                        }
                                        if dist(e.a, e.b) > length0 {
                                            front = e;
                                            length0 = dist(e.a, e.b);
                                        }
                                        depth = fmax(depth, h);
                                    }
                                    j += 1;
                                }
                            }
                            if !outside {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let temp: *mut Border = (resize(
                                null_mut::<c_void>(),
                                (((n + 1) as usize) * size_of::<Border>()),
                            ) as *mut Border);
                            let mut m: i32 = 0;
                            if strcmp(mode, c"rect".as_ptr().cast_mut()) == 0 {
                                if cnt < 3 {
                                    free(temp as *mut c_void);
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let q: [V; 4] = [
                                    before.b,
                                    add(before.b, mul(outward, depth)),
                                    add(after.a, mul(outward, depth)),
                                    after.a,
                                ];
                                {
                                    let mut j: i32 = 0;
                                    while j < 3 {
                                        {
                                            (*temp.offset(m as isize)) = front;
                                            (*temp.offset(m as isize)).a = q[j as usize];
                                            (*temp.offset({
                                                let old = m;
                                                m += 1;
                                                old
                                            }
                                                as isize))
                                            .b = q[(j + 1) as usize];
                                        }
                                        j += 1;
                                    }
                                }
                            } else {
                                if (*nr) >= 24 {
                                    free(temp as *mut c_void);
                                    return n;
                                }
                                let x: *mut Extension = out.offset({
                                    let place = nr;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize);
                                (*x) = Extension {
                                    run: (resize(
                                        null_mut::<c_void>(),
                                        ((cnt as usize) * size_of::<Border>()),
                                    ) as *mut Border),
                                    n: cnt,
                                    keep: strcmp(mode, c"existing".as_ptr().cast_mut()) == 0,
                                };
                                {
                                    let mut j: i32 = 0;
                                    while j < cnt {
                                        (*(*x).run.offset(j as isize)) =
                                            *ring.offset(((i + j) % n) as isize);
                                        j += 1;
                                    }
                                }
                                (*temp.offset(m as isize)) = before;
                                (*temp.offset(m as isize)).a = before.b;
                                (*temp.offset({
                                    let old = m;
                                    m += 1;
                                    old
                                } as isize))
                                .b = after.a;
                            }
                            {
                                let mut j: i32 = cnt;
                                while j < n {
                                    (*temp.offset({
                                        let old = m;
                                        m += 1;
                                        old
                                    }
                                        as isize)) = *ring.offset(((i + j) % n) as isize);
                                    j += 1;
                                }
                            }
                            memcpy(
                                ring as *mut c_void,
                                temp as *mut c_void,
                                (size_of::<Border>() * (m as usize)),
                            );
                            free(temp as *mut c_void);
                            // SAFETY: `ring` holds the `m` borders just copied in.
                            n = clean_loop(
                                std::slice::from_raw_parts_mut(ring, m as usize),
                                m,
                                null_mut::<Json>(),
                            );
                            found = true;
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                if !found {
                    break 'cycle1;
                }
            }
            guard += 1;
        }
    }
    return n;
}

unsafe fn extend_plane(d: *mut Draft, x: Extension, start: i32) -> bool {
    let a: V = (*x.run.offset(0isize)).a;
    let b: V = (*x.run.offset((x.n - 1) as isize)).b;
    let dir: V = unit(sub(b, a));
    let u: V = perp(dir);
    let probe: V = add(center_of(a, b), u);
    let mut target: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = start;
        'cycle1: while i < count((*d).out) {
            {
                let r: *mut Json = at((*d).out, i);
                if dot(pt(r, c"up".as_ptr().cast_mut()), u) > 0.999f64
                    && (in_outline(get(r, c"outline".as_ptr().cast_mut()), probe) as i32) != 0
                {
                    target = r;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if target.is_null() {
        return false;
    }
    let clip: *mut Json = ensure(target, c"clipWalls".as_ptr().cast_mut(), ARRAY);
    {
        let mut i: i32 = 0;
        while i < x.n {
            {
                let name: *mut i8 = id((*x.run.offset(i as isize)).wall);
                let mut seen: bool = false;
                {
                    let mut j: i32 = 0;
                    while j < count(clip) {
                        if strcmp(str(at(clip, j)), name) == 0 {
                            seen = true;
                        }
                        j += 1;
                    }
                }
                if !seen && (*name as i32) != 0 {
                    push(clip, string_value(name));
                }
            }
            i += 1;
        }
    }
    if x.keep {
        return true;
    }
    let ring: *mut Json = get(target, c"outline".as_ptr().cast_mut());
    let mid: V = center_of(a, b);
    let mut best: f64 = 1e+30f64;
    let mut edge: i32 = -1i32;
    {
        let mut j: i32 = 0;
        'cycle4: while j < count(ring) {
            {
                let p: V = xy(at(ring, j));
                let q: V = xy(at(ring, (j + 1) % count(ring)));
                if dot(unit(sub(q, p)), dir) < 0.9999f64 {
                    {
                        j += 1;
                        continue 'cycle4;
                    }
                }
                let dx: f64 = dist(closest(mid, p, q), mid);
                if dx < best {
                    best = dx;
                    edge = j;
                }
            }
            j += 1;
        }
    }
    if edge < 0 {
        return false;
    }
    let first: V = xy(at(ring, edge));
    let last: V = xy(at(ring, (edge + 1) % count(ring)));
    let mut prev: V = first;
    let mut direction: V = dir;
    let result: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i <= edge {
            push(result, copy(at(ring, i)));
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j <= x.n {
            {
                let mut line: V = first;
                let mut next: V = dir;
                if j < x.n {
                    let e: Border = *x.run.offset(j as isize);
                    next = edge_dir(e);
                    line = sub(
                        e.a,
                        mul(
                            perp(next),
                            build_edge(e, (*d).level, (*d).s, false).overhang,
                        ),
                    );
                }
                let corner: V = match line_cross(prev, direction, line, next) {
                    Some(corner)
                        if !(dist(corner, a) > 1000000.0f64
                            || (j == 0 && dot(sub(corner, first), dir) < (-0.01f64))
                            || (j == x.n && dot(sub(corner, last), dir) > 0.01f64)) =>
                    {
                        corner
                    }
                    _ => {
                        drop(result);
                        return false;
                    }
                };
                push(result, point(rounded_point(corner)));
                prev = line;
                direction = next;
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = edge + 1;
        while i < count(ring) {
            push(result, copy(at(ring, i)));
            i += 1;
        }
    }
    if !normalize_outline(result) {
        drop(result);
        return false;
    }
    put(target, c"outline".as_ptr().cast_mut(), result);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Seam {
    pub a: V,
    pub b: V,
    pub lo: V,
    pub hi: V,
    pub owner: i32,
    pub group: i32,
    pub reverse: bool,
    pub internal: bool,
}
fn roof_point_order(a: V, b: V) -> i32 {
    return (if a.x != b.x {
        (((a.x > b.x) as i32) - ((a.x < b.x) as i32))
    } else {
        (((a.y > b.y) as i32) - ((a.y < b.y) as i32))
    });
}

fn seam_order(a: &Seam, b: &Seam) -> i32 {
    let c: i32 = roof_point_order(a.lo, b.lo);
    return if c != 0 {
        c
    } else {
        roof_point_order(a.hi, b.hi)
    };
}

// The order of ties picks the first corner in each merged outline.
fn sort_seams(edges: &mut [Seam]) {
    crt_sort(edges, |a, b| seam_order(a, b).cmp(&0));
}

/* Union-find root with path halving. Every entry must be a valid index. */
fn primary_plane(groups: &mut [i32], mut i: i32) -> i32 {
    while i != groups[i as usize] {
        groups[i as usize] = groups[groups[i as usize] as usize];
        i = groups[i as usize];
    }
    return i;
}

unsafe fn same_surface(a: *mut Json, b: *mut Json) -> bool {
    if fabs(num(a, c"pitch".as_ptr().cast_mut()) - num(b, c"pitch".as_ptr().cast_mut())) > 1e-06f64
    {
        return false;
    }
    if num(a, c"pitch".as_ptr().cast_mut()) < 1e-06f64 {
        return fabs(
            num(a, c"baseHeight".as_ptr().cast_mut()) - num(b, c"baseHeight".as_ptr().cast_mut()),
        ) < 0.001f64;
    }
    return dot(
        pt(a, c"up".as_ptr().cast_mut()),
        pt(b, c"up".as_ptr().cast_mut()),
    ) > 1.0f64 - 1e-09f64
        && fabs(
            roof_z(a, pt(b, c"baseA".as_ptr().cast_mut()))
                - num(b, c"baseHeight".as_ptr().cast_mut()),
        ) < 0.001f64;
}

fn seam_point(p: V) -> V {
    return v(
        floor(p.x * 100.0f64 + 0.5f64),
        floor(p.y * 100.0f64 + 0.5f64),
    );
}

/* The outline side from `a` to `b` of plane `owner`, keyed by its rounded
ends in a fixed order so both planes on a shared side get the same key. */
fn seam_of(a: V, b: V, owner: i32) -> Seam {
    let x: V = seam_point(a);
    let y: V = seam_point(b);
    let reverse: bool = roof_point_order(x, y) > 0;
    Seam {
        a: a,
        b: b,
        lo: if reverse { y } else { x },
        hi: if reverse { x } else { y },
        owner: owner,
        group: owner,
        reverse: reverse,
        internal: false,
    }
}

/* Sorted seams come in runs with equal keys. Returns the end of the run that
starts at `i`. */
fn seam_run_end(edges: &[Seam], i: usize) -> usize {
    let mut j = i + 1;
    while j < edges.len() && seam_order(&edges[i], &edges[j]) == 0 {
        j += 1;
    }
    j
}

/* Chain the outer seams of one merged group into a single simplified ring.
None when they do not form exactly one closed loop within the limits. */
fn merged_outline(
    seams: &[Seam],
    loops: &mut Boundary,
    chain: &mut [Border],
    points: &mut [V],
) -> Option<usize> {
    loops.n = 0;
    loops.overflow = false;
    let mut joined: bool = false;
    for edge in seams {
        if edge.internal {
            joined = true;
        } else {
            add_edge(
                loops,
                Border {
                    a: edge.a,
                    b: edge.b,
                    ..Default::default()
                },
            );
        }
    }
    if !joined
        || loops.overflow
        || loops.n < 3
        || loops.n > ROOF_EDGES
        || next_loop(loops, 0, chain) != loops.n
    {
        return None;
    }
    for k in 0..loops.n as usize {
        points[k] = chain[k].a;
    }
    let size: i32 = simplify(points, loops.n);
    if size >= 3 && outline_area(&points[..size as usize]) > 0.0f64 {
        Some(size as usize)
    } else {
        None
    }
}

unsafe fn merge_slopes(out: *mut Json, start: i32) {
    let end: i32 = count(out);
    let n: i32 = end - start;
    let mut total: i32 = 0;
    if n < 2 {
        return;
    }
    {
        let mut i: i32 = start;
        while i < end {
            total += count(get(at(out, i), c"outline".as_ptr().cast_mut()));
            i += 1;
        }
    }
    if total <= 0 || total > 65536 {
        return;
    }
    let mut groups: Vec<i32> = (0..n).collect();
    let mut edges: Vec<Seam> = Vec::with_capacity(total as usize);
    for i in 0..n {
        let ring: *mut Json = get(at(out, start + i), c"outline".as_ptr().cast_mut());
        let size: i32 = count(ring);
        for j in 0..size {
            edges.push(seam_of(xy(at(ring, j)), xy(at(ring, (j + 1) % size)), i));
        }
    }
    let total: usize = edges.len();
    sort_seams(&mut edges);
    let mut joins: i32 = 0;
    {
        let mut i: usize = 0;
        while i < total {
            let j: usize = seam_run_end(&edges, i);
            if j - i == 2 && edges[i].reverse != edges[i + 1].reverse {
                let a: i32 = edges[i].owner;
                let b: i32 = edges[i + 1].owner;
                if a != b && same_surface(at(out, start + a), at(out, start + b)) {
                    let x: i32 = primary_plane(&mut groups, a);
                    let y: i32 = primary_plane(&mut groups, b);
                    if x != y {
                        if strcmp(id(at(out, start + x)), id(at(out, start + y))) < 0 {
                            groups[y as usize] = x;
                        } else {
                            groups[x as usize] = y;
                        }
                        joins += 1;
                    }
                    edges[i].internal = true;
                    edges[i + 1].internal = true;
                }
            }
            i = j;
        }
    }
    if joins == 0 {
        return;
    }
    for edge in edges.iter_mut() {
        edge.group = primary_plane(&mut groups, edge.owner);
    }
    crt_sort(&mut edges, |a, b| a.group.cmp(&b.group));
    let mut loops = Boundary::new();
    let mut chain: Vec<Border> = vec![Border::default(); ROOF_EDGES as usize];
    let mut points: Vec<V> = vec![V::default(); ROOF_EDGES as usize];
    {
        let mut i: usize = 0;
        while i < total {
            let group: i32 = edges[i].group;
            let mut j: usize = i;
            while j < total && edges[j].group == group {
                j += 1;
            }
            if let Some(size) = merged_outline(&edges[i..j], &mut loops, &mut chain, &mut points) {
                let ring: *mut Json = node(ARRAY);
                for &p in &points[..size] {
                    push(ring, point(p));
                }
                if normalize_outline(ring) {
                    put(at(out, start + group), c"outline".as_ptr().cast_mut(), ring);
                    for edge in &edges[i..j] {
                        if edge.owner != group {
                            groups[edge.owner as usize] = -1i32;
                        }
                    }
                } else {
                    drop(ring);
                }
            }
            i = j;
        }
    }
    {
        let mut i: i32 = n - 1;
        while i >= 0 {
            if groups[i as usize] < 0 {
                remove_at(out, start + i);
            }
            i -= 1;
        }
    }
}

unsafe fn generate_region(
    d: &mut Draft,
    ordered: &[Border],
    rings: &[RegionRing],
    k: i32,
    plain: bool,
) -> bool {
    d.edges.clear();
    let mut moving: i32 = 0;
    let mut flat: bool = true;
    for (j, ring) in rings.iter().enumerate() {
        if j as i32 != k && ring.parent != k {
            continue;
        }
        let start: i32 = d.edges.len() as i32;
        if start + ring.n > ROOF_EDGES {
            return false;
        }
        for t in 0..ring.n {
            let mut edge: RoofEdge =
                build_edge(ordered[(ring.start + t) as usize], d.level, d.s, plain);
            edge.next = if t + 1 == ring.n {
                start
            } else {
                d.edges.len() as i32 + 1
            };
            d.edges.push(edge);
            if !edge.fixed {
                moving += 1;
                if edge.pitch > 0.01f64 || edge.change > 0.0f64 {
                    flat = false;
                }
            }
        }
    }
    if moving == 0 {
        return true;
    }
    let first: i32 = count(d.out);
    let ok: bool = if flat {
        flat_region(d)
    } else {
        // roof_skeleton and make_face only read the draft while this runs.
        let edges: *mut RoofEdge = d.edges.as_ptr().cast_mut();
        let n: i32 = d.edges.len() as i32;
        roof_skeleton(edges, n, Some(make_face), &raw mut *d as *mut c_void)
    };
    if ok && !flat {
        merge_slopes(d.out, first);
    }
    if ok && !flat && !plain {
        make_returns(d, rings[k as usize].n);
    }
    return ok;
}

/* For each hole (negative area), find the smallest outer ring that holds its
first corner. `q` is scratch space of at least the longest ring. */
fn nest_rings(rings: &mut [RegionRing], ordered: &[Border], q: &mut [V]) {
    for i in 0..rings.len() {
        if rings[i].area >= 0.0f64 {
            continue;
        }
        let mut best: f64 = 1e+30f64;
        for j in 0..rings.len() {
            let o: RegionRing = rings[j];
            if o.area <= 0.0f64 || o.area >= best {
                continue;
            }
            let (start, n) = (o.start as usize, o.n as usize);
            for (corner, edge) in q[..n].iter_mut().zip(&ordered[start..start + n]) {
                *corner = edge.a;
            }
            if contains(&q[..n], ordered[rings[i].start as usize].a) {
                rings[i].parent = j as i32;
                best = o.area;
            }
        }
    }
}

unsafe fn build_level_roofs(
    p: *mut Json,
    l: *mut Json,
    above: *mut Json,
    out: *mut Json,
    style: *mut i8,
    fallback: *mut bool,
) -> bool {
    let mut all = Boundary::new();
    let mut result = Boundary::new();

    let mut ok = true;
    {
        // The graph is local and retired before any wall settings change.
        let library = PlanRef::from_raw(scene_library().data);
        let drawing = PlanRef::from_raw(p);
        if !footprint_borders(library, drawing, PlanRef::from_raw(l), false, &mut all) {
            return false;
        }
        gable_bumps(p, l, &mut all);
        if !footprint_borders(library, drawing, PlanRef::from_raw(above), true, &mut all)
            || !difference(&all, &mut result)
        {
            return false;
        }
    }
    let s: *mut Json = settings(p);
    let mut rings: Vec<RegionRing> = Vec::new();
    /* Every boundary edge lands in at most one ring, so this never grows past
    BOUNDARY_LIMIT. */
    let mut ordered: Vec<Border> = Vec::new();
    let mut buf: Vec<Border> = vec![Border::default(); ROOF_EDGES as usize];
    let mut q: Vec<V> = vec![V::default(); ROOF_EDGES as usize];
    {
        let mut i: i32 = 0;
        'cycle1: while i < result.n {
            {
                if result.edge[i as usize].used {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut n: i32 = next_loop(&mut result, i, &mut buf);
                if n < 3 || rings.len() >= ROOF_EDGES as usize {
                    ok = false;
                    break 'cycle1;
                }
                n = clean_loop(&mut buf, n, s);
                let size: usize = n.max(0) as usize;
                for j in 0..size {
                    q[j] = buf[j].a;
                }
                let area: f64 = outline_area(&q[..size]);
                if fabs(area) < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if area > 0.0f64 {
                    set_style(buf.as_mut_ptr(), n, style, s, &all);
                }
                rings.push(RegionRing {
                    start: ordered.len() as i32,
                    n: n,
                    parent: -1i32,
                    area: area,
                });
                ordered.extend_from_slice(&buf[..size]);
            }
            i += 1;
        }
    }
    nest_rings(&mut rings, &ordered, &mut q);
    let mut d: Draft = Draft {
        level: l,
        s: s,
        out: out,
        edges: Vec::with_capacity(ROOF_EDGES as usize),
    };
    {
        let mut i: usize = 0;
        'cycle6: while i < rings.len() && ok {
            {
                if rings[i].area <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let before: i32 = count(out);
                let mut ext: [Extension; 24] = [Extension::default(); 24];
                let mut ne: i32 = 0;
                let start: usize = rings[i].start as usize;
                let n: i32 = rings[i].n;
                let size: usize = n as usize;
                buf[..size].copy_from_slice(&ordered[start..start + size]);
                rings[i].n = collapse_bays(
                    ordered[start..start + size].as_mut_ptr(),
                    n,
                    &raw mut ext as *mut Extension,
                    &raw mut ne,
                );
                ok = generate_region(&mut d, &ordered, &rings, i as i32, false);
                {
                    let mut t: i32 = 0;
                    while t < ne {
                        {
                            if ok {
                                ok = extend_plane(&raw mut d, ext[t as usize], before);
                            }
                            free(ext[t as usize].run as *mut c_void);
                        }
                        t += 1;
                    }
                }
                rings[i].n = n;
                ordered[start..start + size].copy_from_slice(&buf[..size]);
                if !ok {
                    while count(out) > before {
                        remove_at(out, count(out) - 1);
                    }
                    if !fallback.is_null() {
                        (*fallback) = true;
                    }
                    ok = generate_region(&mut d, &ordered, &rings, i as i32, true);
                }
            }
            i += 1;
        }
    }
    return ok;
}

/// # Safety
/// The drawing and any non-null strings must be readable for this query.
/// The result belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn roof_at(
    p: *mut Json,
    level: *mut i8,
    at0: V,
    preferred: *mut i8,
) -> *mut Json {
    if level.is_null() {
        return null_mut();
    }
    // SAFETY: the caller supplies a live drawing and terminated identifiers.
    let (plan, level, preferred) = unsafe {
        (
            PlanRef::from_raw(p),
            std::ffi::CStr::from_ptr(level),
            (!preferred.is_null()).then(|| std::ffi::CStr::from_ptr(preferred)),
        )
    };
    roof_above(plan, level, at0, preferred).as_ptr().cast_mut()
}

pub(crate) fn roof_above<'a>(
    plan: PlanRef<'a>,
    level: &std::ffi::CStr,
    point: V,
    preferred: Option<&std::ffi::CStr>,
) -> PlanRef<'a> {
    let mut result = PlanRef::empty();
    let mut height = -1e30;
    for plane in plan.field(c"roofPlanes").children() {
        if !plane.is(c"levelId", level)
            || !plane.field(c"dormerId").is_null()
            || !plane.field(c"returnOf").is_null()
            || !inside_ring(plane.field(c"outline"), point)
        {
            continue;
        }
        if preferred == Some(plane.id()) {
            return plane;
        }
        let z = roof_elevation(plane, point);
        if z > height {
            height = z;
            result = plane;
        }
    }
    result
}

fn same_plane(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    if !a.is(c"levelId", b.text(c"levelId"))
        || fabs(a.num(c"pitch") - b.num(c"pitch")) > 1e-06f64
        || fabs(a.num(c"baseHeight") - b.num(c"baseHeight")) > 0.01f64
        || dist(a.point(c"up"), b.point(c"up")) > 1e-06f64
    {
        return false;
    }
    let ring = a.field(c"outline");
    let other = b.field(c"outline");
    let n = ring.count();
    // The same boundary can start at any vertex.
    n == other.count()
        && (0..n).any(|i| (0..n).all(|j| dist(ring.at(j).xy(), other.at((i + j) % n).xy()) < 0.01))
}

fn retained(s: PlanRef<'_>, r: PlanRef<'_>) -> bool {
    let key = if r.flag(c"edited") {
        c"roofRetainEdited"
    } else {
        c"roofRetainManual"
    };
    !r.flag(c"auto") && (!r.field(c"dormerId").is_null() || s.option(key, true))
}

unsafe fn masked(s: *mut Json, r: *mut Json, planes: *mut Json) -> bool {
    let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
    let mut center: V = V::default();
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            center = add(center, xy(at(ring, i)));
            i += 1;
        }
    }
    center = mul(center, 1.0f64 / fmax(1.0f64, count(ring) as f64));
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !retained(PlanRef::from_raw(s), PlanRef::from_raw(o))
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(r, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if strcmp(id(o), id(r)) == 0 {
                    return true;
                }
                if fabs(num(o, c"pitch".as_ptr().cast_mut()) - num(r, c"pitch".as_ptr().cast_mut()))
                    > 1e-06f64
                    || dist(
                        pt(o, c"up".as_ptr().cast_mut()),
                        pt(r, c"up".as_ptr().cast_mut()),
                    ) > 0.0001f64
                    || fabs(roof_z(o, center) - roof_z(r, center)) > 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if in_outline(get(o, c"outline".as_ptr().cast_mut()), center) {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn rebuild_roofs(p: *mut Json, style: *mut i8, fallback: *mut bool) -> bool {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let out: *mut Json = node(ARRAY);
    let s: *mut Json = settings(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if !fallback.is_null() {
        (*fallback) = false;
    }
    let mut last: i32 = count(levels) - 1;
    if flag(s, c"roofIgnoreTopFloor".as_ptr().cast_mut()) {
        let mut top: i32 = -1i32;
        {
            let mut i: i32 = last;
            'cycle1: while i >= 0 {
                {
                    let l: *mut Json = at(levels, i);
                    if !is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) {
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    let mut f: Faces = detect(p, id(l));
                    let built: bool = f.n > 0;
                    free_faces(&raw mut f);
                    if built {
                        if top >= 0 {
                            last = top - 1;
                            break 'cycle1;
                        }
                        top = i;
                    }
                }
                i -= 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i <= last {
            {
                let l: *mut Json = at(levels, i);
                if is(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !build_level_roofs(
                    p,
                    l,
                    if i == last {
                        null_mut::<Json>()
                    } else {
                        at(levels, i + 1)
                    },
                    out,
                    style,
                    fallback,
                ) {
                    drop(out);
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = count(out) - 1;
        'cycle3: while i >= 0 {
            {
                let o: *mut Json = at(out, i);
                if masked(s, o, planes) {
                    remove_at(out, i);
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                if find_id(planes, id(o)).is_null() {
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < count(planes) {
                            {
                                let r: *mut Json = at(planes, j);
                                if (flag(r, c"auto".as_ptr().cast_mut()) as i32) != 0
                                    && find_id(out, id(r)).is_null()
                                    && (same_plane(PlanRef::from_raw(o), PlanRef::from_raw(r))
                                        as i32)
                                        != 0
                                {
                                    setstr(o, c"id".as_ptr().cast_mut(), id(r));
                                    break 'cycle4;
                                }
                            }
                            j += 1;
                        }
                    }
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(planes) - 1;
        'cycle5: while i >= 0 {
            {
                let r: *mut Json = at(planes, i);
                if retained(PlanRef::from_raw(s), PlanRef::from_raw(r)) {
                    {
                        i -= 1;
                        continue 'cycle5;
                    }
                }
                let draft: *mut Json = find_id(out, id(r));
                if draft.is_null() {
                    erase(p, r);
                    {
                        i -= 1;
                        continue 'cycle5;
                    }
                }
                let generated: [*mut i8; 3] = [
                    c"clipWalls".as_ptr().cast_mut(),
                    c"cutouts".as_ptr().cast_mut(),
                    c"returnOf".as_ptr().cast_mut(),
                ];
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                        if get(draft, generated[j as usize]).is_null() {
                            unset(r, generated[j as usize]);
                        }
                        j += 1;
                    }
                }
                merge_fields(r, draft);
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(out) {
            if find_id(planes, id(at(out, i))).is_null() {
                push(planes, copy(at(out, i)));
            }
            i += 1;
        }
    }
    drop(out);
    return true;
}

/// Returns true if the drawing's automatic rebuild setting also needs
/// to be turned off. Manual planes keep their existing flags.
pub(crate) fn mark_edited_plane(mut plane: PlanEdit<'_>) -> bool {
    if !plane.view().flag(c"auto") {
        return false;
    }
    plane.set_flag(c"auto", false);
    plane.set_flag(c"edited", true);
    true
}

/// # Safety
/// Both nodes are writable. The plane may belong to the drawing or be
/// a detached plane. No other accesses overlap these sequential edits.
#[no_mangle]
pub unsafe extern "C" fn mark_plane(p: *mut Json, r: *mut Json) {
    // SAFETY: release the child edit before borrowing its possible parent.
    if mark_edited_plane(unsafe { PlanEdit::from_raw(r) }) {
        unsafe { PlanEdit::from_raw(p) }
            .field(c"settings")
            .set_flag(c"autoRoof", false);
    }
}

#[no_mangle]
pub unsafe extern "C" fn roof_update(p: *mut Json) -> bool {
    if ((flag(settings(p), c"autoRoof".as_ptr().cast_mut()) as i32) != 0
        && !rebuild_roofs(p, null_mut::<i8>(), null_mut::<bool>()))
    {
        return false;
    }
    return refresh_children(p);
}

unsafe fn plane_runs(o: *mut Json, lo: *mut f64, hi: *mut f64) {
    let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
    let u: V = pt(o, c"up".as_ptr().cast_mut());
    let a: V = pt(o, c"baseA".as_ptr().cast_mut());
    (*lo) = f64::INFINITY;
    (*hi) = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let t: f64 = dot(sub(xy(at(ring, i)), a), u);
                (*lo) = fmin(*lo, t);
                (*hi) = fmax(*hi, t);
            }
            i += 1;
        }
    }
    if count(ring) == 0 {
        (*lo) = {
            let value = 0.0f64;
            (*hi) = value;
            value
        };
    }
}

unsafe fn target_run(key: *mut i8, lo: f64, hi: f64) -> f64 {
    return if strcmp(key, c"fascia".as_ptr().cast_mut()) == 0 {
        lo
    } else {
        (if strcmp(key, c"ridge".as_ptr().cast_mut()) == 0 {
            hi
        } else {
            0.0f64
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn change_plane(
    o: *mut Json,
    key: *mut i8,
    value: f64,
    lock: *mut i8,
) -> bool {
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    plane_runs(o, &raw mut lo, &raw mut hi);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0)
        || count(get(o, c"outline".as_ptr().cast_mut())) < 3)
    {
        return false;
    }
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let base: f64 = num(o, c"baseHeight".as_ptr().cast_mut());
    let pivot: f64 = target_run(lock, lo, hi);
    let run: f64 = target_run(key, lo, hi);
    let fixed: f64 = base + (pitch * pivot) / 12.0f64;
    let old: f64 = base + (pitch * run) / 12.0f64;
    if strcmp(key, c"overhang".as_ptr().cast_mut()) == 0 {
        let ring: *mut Json = copy(get(o, c"outline".as_ptr().cast_mut()));
        let u: V = pt(o, c"up".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(ring) {
                {
                    let q: V = xy(at(ring, i));
                    if fabs(dot(sub(q, pt(o, c"baseA".as_ptr().cast_mut())), u) - lo) < 0.05f64 {
                        setxy(
                            at(ring, i),
                            rounded_point(add(q, mul(u, (-fmax(0.0f64, value)) - lo))),
                        );
                    }
                }
                i += 1;
            }
        }
        if !normalize_outline(ring) {
            drop(ring);
            return false;
        }
        put(o, c"outline".as_ptr().cast_mut(), ring);
        return true;
    }
    let mut next: f64 = pitch;
    if strcmp(key, c"pitch".as_ptr().cast_mut()) == 0 {
        next = value;
    } else if strcmp(lock, c"pitch".as_ptr().cast_mut()) == 0
        || strcmp(key, lock) == 0
        || fabs(run - pivot) < 0.5f64
    {
        setnum(o, c"baseHeight".as_ptr().cast_mut(), (base + value) - old);
        return true;
    } else {
        next = (12.0f64 * (value - fixed)) / (run - pivot);
    }
    if (next < 0.0f64 || next > 120.0f64 || !(fpclassify(2, 1, -1i32, -2i32, 0, next as f64) <= 0))
    {
        return false;
    }
    setnum(
        o,
        c"thickness".as_ptr().cast_mut(),
        (num(o, c"thickness".as_ptr().cast_mut()) * hypot(1.0f64, next / 12.0f64))
            / hypot(1.0f64, pitch / 12.0f64),
    );
    setnum(o, c"pitch".as_ptr().cast_mut(), next);
    setnum(
        o,
        c"baseHeight".as_ptr().cast_mut(),
        fixed - (next * pivot) / 12.0f64,
    );
    return true;
}

/* Move the side of ring `q` nearest to `pos` onto the line through `p` along
`d`, sliding its ends along the two neighbouring sides. False, with `q`
possibly changed, when the result would flip, vanish or blow up. Needs at
least three points. */
fn slide_side(q: &mut [V], pos: V, p: V, d: V) -> bool {
    let n = q.len();
    let mut best: f64 = f64::INFINITY;
    let mut k: usize = 0;
    for i in 0..n {
        let dx: f64 = dist(pos, closest(pos, q[i], q[(i + 1) % n]));
        if dx < best {
            k = i;
            best = dx;
        }
    }
    let before: f64 = outline_area(q);
    let a: V = q[(k + n - 1) % n];
    let b: V = q[(k + 2) % n];
    let x: Option<V> = line_cross(a, sub(q[k], a), p, d);
    let y: Option<V> = line_cross(b, sub(q[(k + 1) % n], b), p, d);
    let (x, y) = match (x, y) {
        (Some(x), Some(y)) if dist(x, y) >= 1.0f64 => (x, y),
        _ => return false,
    };
    q[k] = rounded_point(x);
    q[(k + 1) % n] = rounded_point(y);
    let area: f64 = outline_area(q);
    area * before > 0.0f64 && fabs(area) >= 8.0f64 && fabs(area) <= fabs(before) * 50.0f64
}

unsafe fn joined_ring(plane: *mut Json, pos: V, p: V, d: V) -> *mut Json {
    let ring: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
    let n: i32 = count(ring);
    if n < 3 || n > 2048 {
        return null_mut::<Json>();
    }
    let mut q: Vec<V> = Vec::with_capacity(n as usize);
    for i in 0..n {
        q.push(xy(at(ring, i)));
    }
    if !slide_side(&mut q, pos, p, d) {
        return null_mut::<Json>();
    }
    let result: *mut Json = node(ARRAY);
    for &corner in &q {
        push(result, point(corner));
    }
    if !normalize_outline(result) {
        drop(result);
        return null_mut::<Json>();
    }
    return result;
}

unsafe fn meet_planes(a: *mut Json, b: *mut Json, first: V, second: *mut V) -> bool {
    if a.is_null()
        || b.is_null()
        || a == b
        || !is(
            b,
            c"levelId".as_ptr().cast_mut(),
            text(a, c"levelId".as_ptr().cast_mut()),
        )
    {
        return false;
    }
    let n: V = sub(
        mul(
            pt(a, c"up".as_ptr().cast_mut()),
            num(a, c"pitch".as_ptr().cast_mut()) / 12.0f64,
        ),
        mul(
            pt(b, c"up".as_ptr().cast_mut()),
            num(b, c"pitch".as_ptr().cast_mut()) / 12.0f64,
        ),
    );
    if dot(n, n) < 1e-10f64 {
        return false;
    }
    let p: V = mul(
        n,
        (roof_z(b, v(0.0f64, 0.0f64)) - roof_z(a, v(0.0f64, 0.0f64))) / dot(n, n),
    );
    let d: V = perp(unit(n));
    let left: *mut Json = joined_ring(a, first, p, d);
    let right: *mut Json = if !second.is_null() {
        joined_ring(b, *second, p, d)
    } else {
        null_mut::<Json>()
    };
    if left.is_null() || (!second.is_null() && right.is_null()) {
        drop(left);
        drop(right);
        return false;
    }
    put(a, c"outline".as_ptr().cast_mut(), left);
    if !right.is_null() {
        put(b, c"outline".as_ptr().cast_mut(), right);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn join_roofs(a: *mut Json, b: *mut Json, first: V, mut second: V) -> bool {
    return meet_planes(a, b, first, &raw mut second);
}

/// The same perimeter is used for roof cuts, plan strokes and 3D glazing.
pub(crate) enum SkyOutline {
    Rectangle([V; 4]),
    Oval([V; 24]),
}

impl SkyOutline {
    pub(crate) fn read(opening: PlanRef<'_>, plane: PlanRef<'_>) -> Self {
        let up = if plane.is_null() {
            v(0., 1.)
        } else {
            unit(plane.point(c"up"))
        };
        let center = opening.point(c"center");
        let width = opening.number(c"width", 24.);
        let circle = opening.is(c"shape", c"circle");
        let length = if circle {
            width
        } else {
            opening.number(c"length", 24.)
        };
        let height = length / hypot(1., plane.num(c"pitch") / 12.);
        if circle || opening.is(c"shape", c"oval") {
            Self::Oval(std::array::from_fn(|i| {
                let angle = std::f64::consts::TAU * i as f64 / 24.;
                add(
                    center,
                    sub(
                        mul(up, sin(angle) * height * 0.5),
                        mul(perp(up), cos(angle) * width * 0.5),
                    ),
                )
            }))
        } else {
            Self::Rectangle(footprint_points(center, atan2(-up.x, up.y), width, height))
        }
    }

    pub(crate) fn points(&self) -> &[V] {
        match self {
            Self::Rectangle(points) => points,
            Self::Oval(points) => points,
        }
    }

    pub(crate) fn crossbars(&self) -> [(V, V); 2] {
        match self {
            Self::Rectangle(p) => [(p[0], p[2]), (p[1], p[3])],
            Self::Oval(p) => [(p[3], p[15]), (p[9], p[21])],
        }
    }
}

/// # Safety
/// The input nodes are readable or null. A non-null output has room for
/// four points for rectangles and 24 for round or oval openings.
#[no_mangle]
pub unsafe extern "C" fn sky_outline(o: *mut Json, r: *mut Json, q: *mut V) -> i32 {
    if q.is_null() {
        return 0;
    }
    let outline = unsafe { SkyOutline::read(PlanRef::from_raw(o), PlanRef::from_raw(r)) };
    let points = outline.points();
    // SAFETY: the local array is independent of the caller's output.
    unsafe { q.copy_from_nonoverlapping(points.as_ptr(), points.len()) };
    points.len() as i32
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DormerFrame {
    pub origin: V,
    pub axis: V,
    pub up: V,
    pub hw: f64,
    pub settings: *mut Json,
    pub dm: *mut Json,
    pub host: *mut Json,
    pub planes: *mut Json,
}
unsafe fn dormer_point(f: *mut DormerFrame, x: f64, y: f64) -> V {
    return rounded_point(add((*f).origin, add(mul((*f).axis, x), mul((*f).up, y))));
}

unsafe fn dormer_plane(
    f: *mut DormerFrame,
    local: *mut V,
    n: i32,
    baseline: f64,
    h: f64,
    pitch: f64,
    front: bool,
) {
    {
        let mut sign: i32 = 1;
        'cycle1: while sign >= (if (front as i32) != 0 { 1 } else { (-1i32) }) {
            {
                let poly: *mut Json = node(ARRAY);
                {
                    let mut i: i32 = 0;
                    while i < n {
                        push(
                            poly,
                            point(dormer_point(
                                f,
                                (*local.offset(i as isize)).x * (sign as f64),
                                (*local.offset(i as isize)).y,
                            )),
                        );
                        i += 1;
                    }
                }
                if !normalize_outline(poly) {
                    drop(poly);
                    {
                        sign -= 2;
                        continue 'cycle1;
                    }
                }
                let a: V = if (front as i32) != 0 {
                    dormer_point(f, -(*f).hw, baseline)
                } else {
                    dormer_point(f, baseline * (sign as f64), 0.0f64)
                };
                let b: V = if (front as i32) != 0 {
                    dormer_point(f, (*f).hw, baseline)
                } else {
                    dormer_point(f, baseline * (sign as f64), 12.0f64)
                };
                let u: V = if (front as i32) != 0 {
                    (*f).up
                } else {
                    mul((*f).axis, sign as f64)
                };
                let r: *mut Json = roof_data(
                    (*f).settings,
                    text((*f).dm, c"levelId".as_ptr().cast_mut()),
                    a,
                    b,
                    u,
                    h,
                    pitch,
                    poly,
                );
                setstr(
                    r,
                    c"material".as_ptr().cast_mut(),
                    text((*f).host, c"material".as_ptr().cast_mut()),
                );
                setstr(r, c"dormerId".as_ptr().cast_mut(), id((*f).dm));
                let mut key: [i8; 512] = [0; 512];
                format_utf8!(
                    ((&raw mut key) as *mut i8),
                    size_of::<[i8; 512]>(),
                    c"%.450s_r%d".as_ptr().cast_mut(),
                    id((*f).dm),
                    (count((*f).planes) + 1)
                );
                setstr(r, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                push((*f).planes, r);
            }
            sign -= 2;
        }
    }
}

unsafe fn dormer_profile(
    q: *mut V,
    kind: *mut i8,
    hw: f64,
    eave: f64,
    pitch: f64,
    upper: f64,
    inset: f64,
) -> i32 {
    let k: f64 = pitch / 12.0f64;
    let mut n: i32 = 0;
    if eave > 0.0001f64 {
        (*q.offset({
            let old = n;
            n += 1;
            old
        } as isize)) = v((-hw) - eave, (-k) * eave);
    }
    if strcmp(kind, c"barrel".as_ptr().cast_mut()) == 0 {
        let angle: f64 = atan(k);
        let r: f64 = hw / sin(angle);
        (*q.offset({
            let old = n;
            n += 1;
            old
        } as isize)) = v(-hw, 0.0f64);
        {
            let mut i: i32 = 1;
            while i <= 6 {
                {
                    let phi: f64 = angle * (1.0f64 - (i as f64) / 6.0f64);
                    (*q.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = v((-r) * sin(phi), r * (cos(phi) - cos(angle)));
                }
                i += 1;
            }
        }
    } else {
        if n == 0 {
            (*q.offset({
                let old = n;
                n += 1;
                old
            } as isize)) = v(-hw, 0.0f64);
        }
        let two: bool = strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0
            || strcmp(kind, c"gambrel".as_ptr().cast_mut()) == 0;
        if two {
            (*q.offset({
                let old = n;
                n += 1;
                old
            } as isize)) = v((-hw) + inset, k * inset);
        }
        (*q.offset({
            let old = n;
            n += 1;
            old
        } as isize)) = v(
            0.0f64,
            if (two as i32) != 0 {
                (k * inset + (upper / 12.0f64) * (hw - inset))
            } else {
                (k * hw)
            },
        );
    }
    return n;
}

unsafe fn ridge_distance(host: *mut Json, origin: V, up: V) -> f64 {
    let ring: *mut Json = get(host, c"outline".as_ptr().cast_mut());
    let mut span: f64 = 1e+30f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ring) {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % count(ring)));
                let Some(q) = line_cross(origin, up, a, sub(b, a))
                    .filter(|q| !(dist(closest(*q, a, b), *q) > 0.01f64))
                else {
                    i += 1;
                    continue 'cycle1;
                };
                let t: f64 = dot(sub(q, origin), up);
                if t > 0.0f64 {
                    span = fmin(span, t);
                }
            }
            i += 1;
        }
    }
    return span;
}

#[no_mangle]
pub unsafe extern "C" fn dormer_model(p: *mut Json, dm: *mut Json, host: *mut Json) -> *mut Json {
    let main_pitch: f64 = num(host, c"pitch".as_ptr().cast_mut());
    let k: f64 = main_pitch / 12.0f64;
    if host.is_null() || main_pitch < 2.0f64 {
        return null_mut::<Json>();
    }
    let u: V = pt(host, c"up".as_ptr().cast_mut());
    let origin: V = pt(dm, c"at".as_ptr().cast_mut());
    let mut q: [V; 8] = [V::default(); 8];
    let h: f64 = roof_z(host, origin);
    let mut height: f64 = clamp(
        number(dm, c"wallHeight".as_ptr().cast_mut(), 48.0f64),
        12.0f64,
        1200.0f64,
    );
    let hw: f64 = clamp(
        number(dm, c"width".as_ptr().cast_mut(), 66.0f64),
        12.0f64,
        2400.0f64,
    ) * 0.5f64;
    let eave: f64 = clamp(
        number(dm, c"overhang".as_ptr().cast_mut(), 6.0f64),
        0.0f64,
        240.0f64,
    );
    let mut kind: *mut i8 = if (*text(dm, c"type".as_ptr().cast_mut()) as i32) != 0 {
        text(dm, c"type".as_ptr().cast_mut())
    } else {
        c"gable".as_ptr().cast_mut()
    };
    let shed: bool = strcmp(kind, c"shed".as_ptr().cast_mut()) == 0;
    let mansard: bool = strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0;
    let two: bool = (mansard as i32) != 0 || strcmp(kind, c"gambrel".as_ptr().cast_mut()) == 0;
    let mut pitch: f64 = clamp(
        number(dm, c"pitch".as_ptr().cast_mut(), 8.0f64),
        0.5f64,
        120.0f64,
    );
    let mut upper: f64 = if (two as i32) != 0 {
        clamp(
            number(
                dm,
                c"upperPitch".as_ptr().cast_mut(),
                (if (mansard as i32) != 0 { 4 } else { 5 }) as f64,
            ),
            0.5f64,
            120.0f64,
        )
    } else {
        pitch
    };
    let inset: f64 = clamp(
        number(
            dm,
            c"inFromEave".as_ptr().cast_mut(),
            (if (mansard as i32) != 0 { 14 } else { 18 }) as f64,
        ) - eave,
        1.0f64,
        hw - 2.0f64,
    );
    let s: *mut Json = settings(p);
    let span: f64 = ridge_distance(host, origin, u);
    if shed {
        let fit: f64 = 12.0f64
            * (k - (height + square_depth(PlanRef::from_raw(s), pitch))
                / fmax(1.0f64, 0.9f64 * span));
        pitch = fmax(0.5f64, fmin(fmin(pitch, fit), main_pitch - 1.0f64));
        if k - pitch / 12.0f64 < 0.02f64 {
            return null_mut::<Json>();
        }
    } else {
        pitch = fmax(2.0f64, pitch);
        let mut n: i32 = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
        let limit: f64 = k * span - 4.0f64 - square_depth(PlanRef::from_raw(s), pitch);
        if height + q[(n - 1) as usize].y > limit {
            height = fmax(fmin(24.0f64, height), limit - q[(n - 1) as usize].y);
        }
        {
            let mut i: i32 = 0;
            while (i < 60 && q[(n - 1) as usize].y > limit - height && pitch > 2.0f64) {
                {
                    pitch = fmax(2.0f64, pitch * 0.95f64 - 0.05f64);
                    upper = if (two as i32) != 0 {
                        fmax(0.5f64, upper * 0.95f64 - 0.05f64)
                    } else {
                        pitch
                    };
                    n = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
                }
                i += 1;
            }
        }
    }
    let n: i32 = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
    let plate: f64 = h + height;
    let base: f64 = plate + square_depth(PlanRef::from_raw(s), pitch);
    let slope: f64 = pitch / 12.0f64;
    let end: f64 = ((base + q[(n - 1) as usize].y) - h) / k;
    let edge: f64 = (base - slope * eave - h) / k;
    if end <= hw + 1.0f64 {
        if strcmp(kind, c"hip".as_ptr().cast_mut()) == 0 {
            kind = c"gable".as_ptr().cast_mut();
        }
        if mansard {
            kind = c"gambrel".as_ptr().cast_mut();
        }
    }
    let result: *mut Json = node(OBJECT);
    let planes: *mut Json = put(result, c"planes".as_ptr().cast_mut(), node(ARRAY));
    let hole: *mut Json = put(result, c"hole".as_ptr().cast_mut(), node(ARRAY));
    let mut frame: DormerFrame = DormerFrame {
        origin: origin,
        axis: perp(u),
        up: u,
        hw: hw,
        settings: s,
        dm: dm,
        host: host,
        planes: planes,
    };
    setnum(result, c"wallHeight".as_ptr().cast_mut(), height);
    setnum(result, c"pitch".as_ptr().cast_mut(), pitch);
    setnum(result, c"upperPitch".as_ptr().cast_mut(), upper);
    setnum(result, c"base".as_ptr().cast_mut(), h);
    setnum(result, c"plate".as_ptr().cast_mut(), plate);
    setstr(result, c"type".as_ptr().cast_mut(), kind);
    let cheek: f64 = height / (k - (if (shed as i32) != 0 { slope } else { 0.0f64 }));
    setnum(result, c"cheek".as_ptr().cast_mut(), cheek);
    push(hole, point(dormer_point(&raw mut frame, -hw, 0.0f64)));
    push(hole, point(dormer_point(&raw mut frame, hw, 0.0f64)));
    let hipped: bool = strcmp(kind, c"hip".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0;
    if shed {
        let y: f64 = (base - h) / (k - slope);
        let mut poly: [V; 4] = [
            V {
                x: (-hw) - eave,
                y: -eave,
            },
            V {
                x: hw + eave,
                y: -eave,
            },
            V { x: hw + eave, y: y },
            V {
                x: (-hw) - eave,
                y: y,
            },
        ];
        dormer_plane(
            &raw mut frame,
            &raw mut poly as *mut V,
            4,
            0.0f64,
            base,
            pitch,
            true,
        );
        push(hole, point(dormer_point(&raw mut frame, hw, y)));
        push(hole, point(dormer_point(&raw mut frame, -hw, y)));
    } else {
        if hipped {
            let x: f64 = if (mansard as i32) != 0 {
                ((-hw) + inset)
            } else {
                0.0f64
            };
            let y: f64 = if (mansard as i32) != 0 { inset } else { hw };
            let mid: f64 = if (mansard as i32) != 0 {
                (((base + slope * inset) - h) / k)
            } else {
                end
            };
            let mut sides: [V; 4] = [
                V {
                    x: (-hw) - eave,
                    y: -eave,
                },
                V { x: x, y: y },
                V { x: x, y: mid },
                V {
                    x: (-hw) - eave,
                    y: edge,
                },
            ];
            let mut front: [V; 4] = [
                V {
                    x: (-hw) - eave,
                    y: -eave,
                },
                V {
                    x: hw + eave,
                    y: -eave,
                },
                V { x: -x, y: y },
                V { x: x, y: y },
            ];
            dormer_plane(
                &raw mut frame,
                &raw mut sides as *mut V,
                4,
                -hw,
                base,
                pitch,
                false,
            );
            dormer_plane(
                &raw mut frame,
                &raw mut front as *mut V,
                if (mansard as i32) != 0 { 4 } else { 3 },
                0.0f64,
                base,
                pitch,
                true,
            );
            if mansard {
                let mut sides2: [V; 4] = [
                    V { x: x, y: y },
                    V { x: 0.0f64, y: hw },
                    V { x: 0.0f64, y: end },
                    V { x: x, y: mid },
                ];
                let mut front2: [V; 3] =
                    [V { x: x, y: y }, V { x: -x, y: y }, V { x: 0.0f64, y: hw }];
                dormer_plane(
                    &raw mut frame,
                    &raw mut sides2 as *mut V,
                    4,
                    x,
                    base + slope * inset,
                    upper,
                    false,
                );
                dormer_plane(
                    &raw mut frame,
                    &raw mut front2 as *mut V,
                    3,
                    y,
                    base + slope * inset,
                    upper,
                    true,
                );
            }
        } else {
            {
                let mut i: i32 = 1;
                while i < n {
                    {
                        let prev: V = q[(i - 1) as usize];
                        let cur: V = q[i as usize];
                        let m: f64 = (cur.y - prev.y) / fmax(1e-06f64, cur.x - prev.x);
                        let bx: f64 = if i == 1 { fmin(-hw, cur.x) } else { prev.x };
                        let mut rect: [V; 4] = [
                            V {
                                x: prev.x,
                                y: -eave,
                            },
                            V { x: cur.x, y: -eave },
                            V {
                                x: cur.x,
                                y: ((base + cur.y) - h) / k,
                            },
                            V {
                                x: prev.x,
                                y: ((base + prev.y) - h) / k,
                            },
                        ];
                        dormer_plane(
                            &raw mut frame,
                            &raw mut rect as *mut V,
                            4,
                            bx,
                            base + prev.y + m * (bx - prev.x),
                            12.0f64 * m,
                            false,
                        );
                    }
                    i += 1;
                }
            }
        }
        push(
            hole,
            point(dormer_point(&raw mut frame, hw, (base - h) / k)),
        );
        {
            let mut i: i32 = 0;
            while i < n - 1 {
                if q[i as usize].x > (-hw) + 1e-05f64 {
                    push(
                        hole,
                        point(dormer_point(
                            &raw mut frame,
                            -q[i as usize].x,
                            ((base + q[i as usize].y) - h) / k,
                        )),
                    );
                }
                i += 1;
            }
        }
        push(hole, point(dormer_point(&raw mut frame, 0.0f64, end)));
        {
            let mut i: i32 = n - 2;
            while i >= 0 {
                if q[i as usize].x > (-hw) + 1e-05f64 {
                    push(
                        hole,
                        point(dormer_point(
                            &raw mut frame,
                            q[i as usize].x,
                            ((base + q[i as usize].y) - h) / k,
                        )),
                    );
                }
                i -= 1;
            }
        }
        push(
            hole,
            point(dormer_point(&raw mut frame, -hw, (base - h) / k)),
        );
    }
    if count(planes) == 0 || !normalize_outline(hole) {
        drop(result);
        return null_mut::<Json>();
    }
    let front: *mut Json = put(result, c"front".as_ptr().cast_mut(), node(ARRAY));
    push(front, point(v(-hw, h - 1.5f64)));
    push(front, point(v(hw, h - 1.5f64)));
    push(front, point(v(hw, plate)));
    if !shed && !hipped {
        {
            let mut i: i32 = 1;
            while i < n {
                if q[i as usize].x > (-hw) + 1e-05f64 {
                    let m: f64 = (q[i as usize].y - q[(i - 1) as usize].y)
                        / fmax(1e-06f64, q[i as usize].x - q[(i - 1) as usize].x);
                    push(
                        front,
                        point(v(
                            -q[i as usize].x,
                            (base + q[i as usize].y)
                                - square_depth(PlanRef::from_raw(s), 12.0f64 * m),
                        )),
                    );
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = count(front) - 2;
            while i >= 3 {
                {
                    let pt0: V = xy(at(front, i));
                    push(front, point(v(-pt0.x, pt0.y)));
                }
                i -= 1;
            }
        }
    }
    push(front, point(v(-hw, plate)));
    let ww: f64 = fmin(
        number(dm, c"windowWidth".as_ptr().cast_mut(), 36.0f64),
        hw * 2.0f64 - 11.0f64,
    );
    let wh: f64 = fmin(
        number(dm, c"windowHeight".as_ptr().cast_mut(), 30.0f64),
        height - 8.0f64,
    );
    if ww >= 8.0f64 && wh >= 8.0f64 {
        setnum(result, c"windowWidth".as_ptr().cast_mut(), ww);
        setnum(result, c"windowHeight".as_ptr().cast_mut(), wh);
        setnum(
            result,
            c"sill".as_ptr().cast_mut(),
            h + fmax(4.0f64, (height - wh) / 2.0f64),
        );
    }
    return result;
}

unsafe fn update_cuts(r: *mut Json, hole: *mut Json) {
    if get(r, c"childCuts".as_ptr().cast_mut()).is_null()
        && count(get(r, c"holes".as_ptr().cast_mut())) != 0
        && get(r, c"cutouts".as_ptr().cast_mut()).is_null()
    {
        put(
            r,
            c"cutouts".as_ptr().cast_mut(),
            copy(get(r, c"holes".as_ptr().cast_mut())),
        );
    }
    setbool(r, c"childCuts".as_ptr().cast_mut(), true);
    push(ensure(r, c"holes".as_ptr().cast_mut(), ARRAY), hole);
}

#[no_mangle]
pub unsafe extern "C" fn refresh_children(p: *mut Json) -> bool {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let dm: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    let sky: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    if count(dm) > 256 || count(sky) > 1024 {
        return false;
    }
    {
        let mut i: i32 = count(planes) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(planes, i);
                if !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
                    remove_at(planes, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut known: bool = flag(r, c"childCuts".as_ptr().cast_mut());
                if !known {
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(dm) {
                            if is(at(dm, j), c"planeId".as_ptr().cast_mut(), id(r)) {
                                known = true;
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                }
                if !known {
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < count(sky) {
                            if is(at(sky, j), c"planeId".as_ptr().cast_mut(), id(r)) {
                                known = true;
                                break 'cycle3;
                            }
                            j += 1;
                        }
                    }
                }
                if (known as i32) != 0 || !get(r, c"cutouts".as_ptr().cast_mut()).is_null() {
                    if count(get(r, c"cutouts".as_ptr().cast_mut())) != 0 {
                        put(
                            r,
                            c"holes".as_ptr().cast_mut(),
                            copy(get(r, c"cutouts".as_ptr().cast_mut())),
                        );
                    } else {
                        unset(r, c"holes".as_ptr().cast_mut());
                    }
                    unset(r, c"childCuts".as_ptr().cast_mut());
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(dm) {
            {
                let d: *mut Json = at(dm, i);
                let r: *mut Json = roof_at(
                    p,
                    text(d, c"levelId".as_ptr().cast_mut()),
                    pt(d, c"at".as_ptr().cast_mut()),
                    text(d, c"planeId".as_ptr().cast_mut()),
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                setstr(d, c"planeId".as_ptr().cast_mut(), id(r));
                let data: *mut Json = dormer_model(p, d, r);
                if data.is_null() {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let roof: *mut Json = get(data, c"planes".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(roof) {
                        push(planes, copy(at(roof, j)));
                        j += 1;
                    }
                }
                update_cuts(r, copy(get(data, c"hole".as_ptr().cast_mut())));
                drop(data);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(sky) {
            {
                let o: *mut Json = at(sky, i);
                let r: *mut Json = roof_at(
                    p,
                    text(o, c"levelId".as_ptr().cast_mut()),
                    pt(o, c"center".as_ptr().cast_mut()),
                    text(o, c"planeId".as_ptr().cast_mut()),
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                setstr(o, c"planeId".as_ptr().cast_mut(), id(r));
                let outline = SkyOutline::read(PlanRef::from_raw(o), PlanRef::from_raw(r));
                let ring = owned_ring(outline.points().iter().copied().map(rounded_point));
                update_cuts(r, ring.into_raw());
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn generate_now(style: *mut i8) {
    select_one(null_mut::<Json>());
    let mut fallback: bool = false;
    let ok: bool = rebuild_roofs(plan(), style, &raw mut fallback);
    changed(ok);
    if (ok as i32) != 0 && (fallback as i32) != 0 {
        notice(wide_ptr!("Some roof sections needed a regular hip roof. Check the wall pitches and gable settings."));
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BuildRoof {
    pub draft: *mut Json,
    pub fallback: bool,
    pub valid: bool,
    pub stamp: u64,
    pub depth: [i8; 64],
    pub note: [i8; 160],
}
impl Default for BuildRoof {
    fn default() -> Self {
        Self {
            draft: null_mut(),
            fallback: false,
            valid: false,
            stamp: 0,
            depth: [0; 64],
            note: [0; 160],
        }
    }
}

unsafe extern "C" fn roof_field_state(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut BuildRoof = context as *mut BuildRoof;
    let s: *mut Json = copy(settings(plan()));
    merge_fields(s, changes);
    let truss: bool = is(
        s,
        c"roofFraming".as_ptr().cast_mut(),
        c"trusses".as_ptr().cast_mut(),
    );
    let boxed: bool = !is(
        s,
        c"soffit".as_ptr().cast_mut(),
        c"sloped".as_ptr().cast_mut(),
    );
    enable_inspector_field(h, c"roofHeelHeight".as_ptr().cast_mut(), truss);
    enable_inspector_field(h, c"roofRaiseOffPlate".as_ptr().cast_mut(), !truss);
    enable_inspector_field(h, c"roofFlushEave".as_ptr().cast_mut(), boxed);
    enable_inspector_field(
        h,
        c"roofGutterStyle".as_ptr().cast_mut(),
        option(s, c"gutters".as_ptr().cast_mut(), true),
    );
    enable_inspector_field(
        h,
        c"roofRafterTailLength".as_ptr().cast_mut(),
        flag(s, c"roofRafterTails".as_ptr().cast_mut()),
    );
    enable_inspector_field(
        h,
        c"roofFriezeHeight".as_ptr().cast_mut(),
        flag(s, c"roofFrieze".as_ptr().cast_mut()),
    );
    enable_inspector_field(
        h,
        c"roofShadowBoardHeight".as_ptr().cast_mut(),
        flag(s, c"roofShadowBoards".as_ptr().cast_mut()),
    );
    plan_length(
        &raw mut (*e).depth as *mut i8,
        square_depth(
            PlanRef::from_raw(s),
            number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
        ),
        plan(),
    );
    refresh_inspector_field(h, c"_verticalDepth".as_ptr().cast_mut());
    strcpy(
        &raw mut (*e).note as *mut i8,
        if (boxed as i32) != 0 {
            c"Choose sloped soffits to show exposed rafter tails."
                .as_ptr()
                .cast_mut()
        } else {
            c"Tails extend under the open eaves.".as_ptr().cast_mut()
        },
    );
    refresh_inspector_field(h, c"_tailInfo".as_ptr().cast_mut());
    drop(s);
}

unsafe fn apply_roof_height_rule(s: *mut Json) {
    if !get(s, c"_eaveRule".as_ptr().cast_mut()).is_null() {
        setbool(
            s,
            c"roofSameEaves".as_ptr().cast_mut(),
            is(
                s,
                c"_eaveRule".as_ptr().cast_mut(),
                c"eaves".as_ptr().cast_mut(),
            ),
        );
        setbool(
            s,
            c"roofSameHeight".as_ptr().cast_mut(),
            is(
                s,
                c"_eaveRule".as_ptr().cast_mut(),
                c"walls".as_ptr().cast_mut(),
            ),
        );
        unset(s, c"_eaveRule".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn roof_example(
    dc: *mut c_void,
    mut r: tagRECT,
    options: *mut Json,
    context: *mut c_void,
) {
    let e: *mut BuildRoof = context as *mut BuildRoof;
    let build: bool = flag(options, c"_build".as_ptr().cast_mut());
    let style: *mut i8 = if (build as i32) != 0 {
        text(options, c"style".as_ptr().cast_mut())
    } else {
        c"keep".as_ptr().cast_mut()
    };
    let stamp: u64 = json_stamp(0u64, options);
    if (*e).draft.is_null() || stamp != (*e).stamp {
        (*e).stamp = stamp;
        drop((*e).draft);
        let work: *mut Json = {
            let value = node(OBJECT);
            (*e).draft = value;
            value
        };
        let sets: [*mut i8; 9] = [
            c"walls".as_ptr().cast_mut(),
            c"wallTypes".as_ptr().cast_mut(),
            c"roomTags".as_ptr().cast_mut(),
            c"roomTypes".as_ptr().cast_mut(),
            c"gableLines".as_ptr().cast_mut(),
            c"roofPlanes".as_ptr().cast_mut(),
            c"levels".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
            c"dormers".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let items: *mut Json = get(plan(), sets[i as usize]);
                    if !items.is_null() {
                        put(work, sets[i as usize], copy(items));
                    }
                }
                i += 1;
            }
        }
        let s: *mut Json = put(work, c"settings".as_ptr().cast_mut(), copy(options));
        apply_roof_height_rule(s);
        if is(s, c"style".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut()) {
            setnum(
                s,
                c"roofPitch".as_ptr().cast_mut(),
                number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            );
        }
        (*e).valid = (rebuild_roofs(work, style, &raw mut (*e).fallback) as i32) != 0
            && (refresh_children(work) as i32) != 0;
    }
    let save: i32 = SaveDC(dc);
    theme_fill(dc, &raw mut r, ui_colors().field);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_colors().text);
    let p: *mut Json = (*e).draft;
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut level: *mut Json = null_mut::<Json>();
    let mut generated: i32 = 0;
    let mut kept: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if flag(o, c"auto".as_ptr().cast_mut()) {
                    generated += 1;
                } else {
                    kept += 1;
                }
                if level.is_null()
                    || (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0
                {
                    level = find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    );
                }
            }
            i += 1;
        }
    }
    InflateRect(&raw mut r, -6i32, -6i32);
    if !(*e).valid || level.is_null() {
        DrawTextW(
            dc,
            if ((*e).valid as i32) != 0 {
                wide_ptr!("Close the exterior walls around a room to build a roof.")
            } else {
                wide_ptr!("These settings cannot generate a roof on this plan.")
            },
            -1i32,
            &raw mut r,
            ((1 | 16) | 2048) as u32,
        );
    } else {
        let mut name: [u16; 160] = [0; 160];
        let mut title: [u16; 256] = [0; 256];
        write_wide(&mut name, PlanRef::from_raw(level).text(c"name"));
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\n%d automatic, %d retained"),
            &raw mut name as *mut u16,
            generated,
            kept,
        );
        let mut top: tagRECT = r;
        let lines: i32 = DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut top,
            (((1 | 16) | 2048) | 1024) as u32,
        );
        top = r;
        top.bottom = top.top + lines;
        DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut top,
            ((1 | 16) | 2048) as u32,
        );
        r.top = top.bottom + 4;
        let hint: *mut u16 = if ((*e).fallback as i32) != 0 {
            wide_ptr!("Some sections need a regular hip roof.")
        } else {
            (if !build
                && !is(
                    options,
                    c"style".as_ptr().cast_mut(),
                    c"keep".as_ptr().cast_mut(),
                )
            {
                wide_ptr!("Check Build roof planes now to apply this style.")
            } else {
                (if !build && !flag(options, c"autoRoof".as_ptr().cast_mut()) {
                    wide_ptr!("Preview only. Check Build roof planes now to build.")
                } else {
                    (if (is(
                        options,
                        c"style".as_ptr().cast_mut(),
                        c"keep".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        wide_ptr!("Using exterior wall settings.")
                    } else {
                        wide_ptr!("The style will update exterior wall settings.")
                    })
                })
            })
        };
        let mut note: tagRECT = r;
        let height: i32 = DrawTextW(
            dc,
            hint,
            -1i32,
            &raw mut note,
            (((1 | 16) | 2048) | 1024) as u32,
        );
        note = r;
        note.top = note.bottom - height;
        DrawTextW(dc, hint, -1i32, &raw mut note, ((1 | 16) | 2048) as u32);
        r.bottom = note.top - 4;
        draw_roof_example(dc, r, p, id(level));
    }
    RestoreDC(dc, save);
}

unsafe fn build_options() {
    let s: *mut Json = settings(plan());
    let temp: *mut Json = copy(s);
    let m: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let mut e: BuildRoof = BuildRoof::default();
    let mut f: [Setting; 44] = [Setting { page: wide_ptr!("Roof"), path: c"_build".as_ptr().cast_mut(), label: wide_ptr!("Build roof planes now"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"autoRoof".as_ptr().cast_mut(), label: wide_ptr!("Auto rebuild roofs"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Roof style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"keep=Use wall settings|hip=Hip|gable=Gable|dutch=Dutch gable|shed=Shed|gambrel=Gambrel|mansard=Mansard|saltbox=Saltbox|flat=Flat".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: 6.0f64, min: 0.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitchDegrees".as_ptr().cast_mut(), label: wide_ptr!("Pitch in degrees"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"eaveOverhang".as_ptr().cast_mut(), label: wide_ptr!("Eave overhang"), type_: DISTANCE, initial: 18.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"gableOverhang".as_ptr().cast_mut(), label: wide_ptr!("Gable overhang"), type_: DISTANCE, initial: 12.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofRetainManual".as_ptr().cast_mut(), label: wide_ptr!("Retain drawn planes"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofRetainEdited".as_ptr().cast_mut(), label: wide_ptr!("Retain edited planes"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof height"), path: c"roofIgnoreTopFloor".as_ptr().cast_mut(), label: wide_ptr!("Ignore top floor"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof height"), path: c"roofMinAlcove".as_ptr().cast_mut(), label: wide_ptr!("Minimum alcove size"), type_: DISTANCE, initial: 24.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof height"), path: c"_eaveRule".as_ptr().cast_mut(), label: wide_ptr!("Match heights at"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"walls=Exterior walls|eaves=Eaves".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"roofThickness".as_ptr().cast_mut(), label: wide_ptr!("Assembly thickness"), type_: POSITIVE, initial: 8.75f64, min: 0.1f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"roofFraming".as_ptr().cast_mut(), label: wide_ptr!("Framing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"rafters=Rafters|trusses=Trusses".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"rafterDepth".as_ptr().cast_mut(), label: wide_ptr!("Rafter depth"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"roofRaiseOffPlate".as_ptr().cast_mut(), label: wide_ptr!("Raise off plate"), type_: DISTANCE, initial: 0.0f64, min:   -120i32  as f64 , max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"roofHeelHeight".as_ptr().cast_mut(), label: wide_ptr!("Truss heel height"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"roofRaiseLower".as_ptr().cast_mut(), label: wide_ptr!("Raise or lower all"), type_: DISTANCE, initial: 0.0f64, min:   -1200i32  as f64 , max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"_verticalDepth".as_ptr().cast_mut(), label: wide_ptr!("Vertical structure depth"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  e .depth  as *mut i8 , ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"fasciaHeight".as_ptr().cast_mut(), label: wide_ptr!("Fascia height"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"soffit".as_ptr().cast_mut(), label: wide_ptr!("Soffit style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"boxed=Boxed|sloped=Sloped".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"roofCut".as_ptr().cast_mut(), label: wide_ptr!("Rafter cut"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plumb=Plumb|square=Square".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"roofFlushEave".as_ptr().cast_mut(), label: wide_ptr!("Flush eave"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"gutters".as_ptr().cast_mut(), label: wide_ptr!("Gutters"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Fascia"), path: c"roofGutterStyle".as_ptr().cast_mut(), label: wide_ptr!("Gutter style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"k=K style|half-round=Half round".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofRidgeCaps".as_ptr().cast_mut(), label: wide_ptr!("Ridge caps"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofRafterTails".as_ptr().cast_mut(), label: wide_ptr!("Exposed rafter tails"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofRafterTailLength".as_ptr().cast_mut(), label: wide_ptr!("Tail length"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofFrieze".as_ptr().cast_mut(), label: wide_ptr!("Frieze board"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofFriezeHeight".as_ptr().cast_mut(), label: wide_ptr!("Frieze height"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofShadowBoards".as_ptr().cast_mut(), label: wide_ptr!("Shadow boards"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"roofShadowBoardHeight".as_ptr().cast_mut(), label: wide_ptr!("Shadow board height"), type_: POSITIVE, initial: 3.5f64, min: 0.1f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Details"), path: c"_tailInfo".as_ptr().cast_mut(), label: wide_ptr!("Rafter tails"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  e .note  as *mut i8 , ..Default::default() }, Setting { page: wide_ptr!("Materials"), path: c"roofMaterial".as_ptr().cast_mut(), label: wide_ptr!("Roof surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"roof-shingle-charcoal".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofLowSlopeMaterial".as_ptr().cast_mut(), label: wide_ptr!("Low-slope surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"roof-membrane-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofFasciaMaterial".as_ptr().cast_mut(), label: wide_ptr!("Fascia"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofSoffitMaterial".as_ptr().cast_mut(), label: wide_ptr!("Soffit"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofGutterMaterial".as_ptr().cast_mut(), label: wide_ptr!("Gutter"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofCeilingMaterial".as_ptr().cast_mut(), label: wide_ptr!("Ceiling and shafts"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"paint-ceiling".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.edgeFlashing".as_ptr().cast_mut(), label: wide_ptr!("Edge flashing"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.ridgeVent".as_ptr().cast_mut(), label: wide_ptr!("Ridge ventilation"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.dripEdgeEave".as_ptr().cast_mut(), label: wide_ptr!("Eave drip edge"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.dripEdgeGable".as_ptr().cast_mut(), label: wide_ptr!("Gable drip edge"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.valleyFlashing".as_ptr().cast_mut(), label: wide_ptr!("Valley flashing"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }];
    setstr(
        temp,
        c"style".as_ptr().cast_mut(),
        c"keep".as_ptr().cast_mut(),
    );
    setstr(
        temp,
        c"_eaveRule".as_ptr().cast_mut(),
        if (flag(temp, c"roofSameEaves".as_ptr().cast_mut()) as i32) != 0
            || !option(temp, c"roofSameHeight".as_ptr().cast_mut(), true)
        {
            c"eaves".as_ptr().cast_mut()
        } else {
            c"walls".as_ptr().cast_mut()
        },
    );
    let mut ui: Inspector = Inspector { title: wide_ptr!("Build Roof"), target: temp, fields:   &raw mut f  as *mut Setting , count: ((size_of::<[Setting; 44]>() / size_of::<Setting>()) as i32), diagram:  Some(roof_example), context:   &raw mut e  as *mut c_void , on_edit:  Some(roof_field_state), help: wide_ptr!("Build roof planes over a closed exterior wall outline. Choose a roof style here, then use the Roof panel of individual walls to set gables and pitches. Turn on automatic rebuilding to follow wall edits. Use the retain options to keep manual or edited roof planes."), ..Default::default() };
    if inspect_settings(&raw mut ui) {
        let mut style: [i8; 48] = [0; 48];
        snprintf(
            &raw mut style as *mut i8,
            size_of::<[i8; 48]>(),
            c"%s".as_ptr().cast_mut(),
            text(temp, c"style".as_ptr().cast_mut()),
        );
        unset(temp, c"style".as_ptr().cast_mut());
        let build: bool = flag(temp, c"_build".as_ptr().cast_mut());
        if strcmp(&raw mut style as *mut i8, c"flat".as_ptr().cast_mut()) == 0 {
            setnum(
                temp,
                c"roofPitch".as_ptr().cast_mut(),
                number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            );
        }
        unset(temp, c"_build".as_ptr().cast_mut());
        let mut discard: bool = false;
        let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
        if (build as i32) != 0 || (flag(temp, c"autoRoof".as_ptr().cast_mut()) as i32) != 0 {
            {
                let mut i: i32 = 0;
                while i < count(planes) {
                    {
                        let plane: *mut Json = at(planes, i);
                        if !flag(plane, c"auto".as_ptr().cast_mut())
                            && !retained(PlanRef::from_raw(temp), PlanRef::from_raw(plane))
                        {
                            discard = true;
                        }
                    }
                    i += 1;
                }
            }
        }
        if !discard
            || native_prompt(
                app().main.get(),
                wide_ptr!(
                    "Rebuilding will discard the unchecked categories of roof planes. Continue?"
                ),
                wide_ptr!("Build Roof"),
                ((4 | 48) | 256) as u32,
            ) == 6
        {
            apply_roof_height_rule(temp);
            merge_fields(s, temp);
            if build {
                generate_now(&raw mut style as *mut i8);
            } else {
                changed(true);
            }
        }
    }
    drop(e.draft);
    release_finish_choices(m);
    drop(temp);
}

// Project the outline onto the eave side of the baseline. Integrate the
// clipped edges in order so concave planes keep their signed area.

unsafe fn projected_eaves(plane: *mut Json, perimeter: *mut f64) -> f64 {
    let ring: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
    let origin: V = pt(plane, c"baseA".as_ptr().cast_mut());
    let up: V = pt(plane, c"up".as_ptr().cast_mut());
    let mut sum: f64 = 0.0f64;
    let slope: f64 = num(plane, c"pitch".as_ptr().cast_mut()) / 12.0f64;
    (*perimeter) = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ring) {
            {
                let mut a: V = sub(xy(at(ring, i)), origin);
                let mut b: V = sub(xy(at(ring, (i + 1) % count(ring))), origin);
                let ra: f64 = dot(a, up);
                let rb: f64 = dot(b, up);
                *perimeter += hypot(dist(a, b), slope * (rb - ra));
                if ra >= 0.0f64 && rb >= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ra > 0.0f64 || rb > 0.0f64 {
                    let intersection: V = add(a, mul(sub(b, a), ra / (ra - rb)));
                    if ra > 0.0f64 {
                        a = intersection;
                    } else {
                        b = intersection;
                    }
                }
                sum += cross(a, b);
            }
            i += 1;
        }
    }
    return fabs(sum) * 0.5f64;
}

unsafe fn plate_elevation(plane: *mut Json) -> f64 {
    let a: V = pt(plane, c"baseA".as_ptr().cast_mut());
    let b: V = pt(plane, c"baseB".as_ptr().cast_mut());
    let along: V = unit(sub(b, a));
    let span: f64 = dist(a, b);
    let mut plate: f64 = -(1e+300f64 as f32) as f64;
    if span < 1.0f64 {
        return f32::NAN as f64;
    }
    let level: *mut i8 = text(plane, c"levelId".as_ptr().cast_mut());
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let start: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
                let end: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
                let run: V = vec(w);
                let len: f64 = length(run);
                if len < 1.0f64
                    || fabs(cross(along, unit(run))) > 0.03f64
                    || fabs(
                        fabs(cross(along, start))
                            - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                    ) > 1.5f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let s0: f64 = dot(start, along);
                let s1: f64 = dot(end, along);
                let l: f64 = fmin(s0, s1);
                let r: f64 = fmax(s0, s1);
                if (r < (-1i32 as f64) || l > span + 1.0f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let from: f64 = len * clamp((fmax(0.0f64, l) - s0) / (s1 - s0), 0.0f64, 1.0f64);
                let to: f64 = len * clamp((fmin(span, r) - s0) / (s1 - s0), 0.0f64, 1.0f64);
                plate = fmax(plate, fmax(wall_top(w, from), wall_top(w, to)));
            }
            i += 1;
        }
    }
    return num(
        find_id(get(plan(), c"levels".as_ptr().cast_mut()), level),
        c"elevation".as_ptr().cast_mut(),
    ) + plate;
}

const ROOF_DIMENSIONS: [*mut i8; 8] = [
    c"pitch".as_ptr().cast_mut(),
    c"baseHeight".as_ptr().cast_mut(),
    c"ridge".as_ptr().cast_mut(),
    c"fascia".as_ptr().cast_mut(),
    c"overhang".as_ptr().cast_mut(),
    c"raise".as_ptr().cast_mut(),
    c"thickness".as_ptr().cast_mut(),
    c"_squareThickness".as_ptr().cast_mut(),
];
const HEIGHT_LOCKS: [*mut i8; 4] = [
    c"baseline".as_ptr().cast_mut(),
    c"ridge".as_ptr().cast_mut(),
    c"fascia".as_ptr().cast_mut(),
    c"pitch".as_ptr().cast_mut(),
];
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct RoofChange {
    pub dimension: i32,
    pub lock: i32,
    pub value: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct RoofEdit {
    pub ui: *mut Inspector,
    pub plane: *mut Json,
    pub values: *mut Json,
    pub steps: *mut RoofChange,
    pub n: i32,
    pub all: bool,
    pub dirty: bool,
    pub raise: f64,
    pub plate: [i8; 64],
    pub angle: [i8; 64],
    pub perimeter: [i8; 64],
    pub area: [i8; 64],
    pub surface: [i8; 64],
    pub eaves: [i8; 64],
    pub eave_surface: [i8; 64],
}
unsafe fn roof_readings(e: *mut RoofEdit, h: *mut c_void) {
    let o: *mut Json = (*e).plane;
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let sec: f64 = hypot(1.0f64, pitch / 12.0f64);
    let mut perimeter: f64 = 0.0;
    let over: f64 = projected_eaves(o, &raw mut perimeter);
    let u: i32 = units(plan());
    format_area(
        &raw mut (*e).area as *mut i8,
        fabs(polygon_signed_area(get(o, c"outline".as_ptr().cast_mut()))),
        u,
    );
    format_area(
        &raw mut (*e).surface as *mut i8,
        plane_footprint_area(PlanRef::from_raw(o)) * sec,
        u,
    );
    format_area(&raw mut (*e).eaves as *mut i8, over, u);
    format_area(&raw mut (*e).eave_surface as *mut i8, over * sec, u);
    plan_length(&raw mut (*e).perimeter as *mut i8, perimeter, plan());
    snprintf(
        &raw mut (*e).angle as *mut i8,
        size_of::<[i8; 64]>(),
        c"%.2f degrees".as_ptr().cast_mut(),
        (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
    );
    if !h.is_null() {
        let names: [*mut i8; 6] = [
            c"_angle".as_ptr().cast_mut(),
            c"_perimeter".as_ptr().cast_mut(),
            c"_area".as_ptr().cast_mut(),
            c"_surface".as_ptr().cast_mut(),
            c"_eaves".as_ptr().cast_mut(),
            c"_eaveSurface".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                refresh_inspector_field(h, names[i as usize]);
                i += 1;
            }
        }
    }
}

unsafe fn slope_values(e: *mut RoofEdit, h: *mut c_void, changes: *mut Json) {
    let o: *mut Json = (*e).plane;
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    plane_runs(o, &raw mut lo, &raw mut hi);
    let base: f64 = num(o, c"baseHeight".as_ptr().cast_mut());
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let t: f64 = num(o, c"thickness".as_ptr().cast_mut());
    let values: [f64; 8] = [
        pitch,
        base,
        base + (hi * pitch) / 12.0f64,
        base + (lo * pitch) / 12.0f64,
        fmax(0.0f64, -lo),
        (*e).raise,
        t,
        t / hypot(1.0f64, pitch / 12.0f64),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 8]>() / size_of::<f64>()) as i32)) {
            {
                let key: *mut i8 = ROOF_DIMENSIONS[i as usize];
                let shown: f64 = number(changes, key, num((*e).values, key));
                setnum((*e).values, key, values[i as usize]);
                unset(changes, key);
                if !h.is_null() && fabs(shown - values[i as usize]) > 1e-07f64 {
                    refresh_inspector_field(h, key);
                }
            }
            i += 1;
        }
    }
    if !visiting_specs() {
        roof_readings(e, h);
    }
}

unsafe fn slope_change(dim: i32, value: f64, lock: *mut i8) -> RoofChange {
    let mut index: i32 = 0;
    {
        let mut i: i32 = 1;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(lock, HEIGHT_LOCKS[i as usize]) == 0 {
                index = i;
            }
            i += 1;
        }
    }
    return RoofChange {
        dimension: dim,
        lock: index,
        value: value,
    };
}

unsafe fn apply_slope(o: *mut Json, c: RoofChange) -> bool {
    let key: *mut i8 = ROOF_DIMENSIONS[c.dimension as usize];
    if strcmp(key, c"raise".as_ptr().cast_mut()) == 0 {
        setnum(
            o,
            c"baseHeight".as_ptr().cast_mut(),
            num(o, c"baseHeight".as_ptr().cast_mut()) + c.value,
        );
    } else if strcmp(key, c"_squareThickness".as_ptr().cast_mut()) == 0 {
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            c.value * hypot(1.0f64, num(o, c"pitch".as_ptr().cast_mut()) / 12.0f64),
        );
    } else if strcmp(key, c"thickness".as_ptr().cast_mut()) == 0 {
        setnum(o, c"thickness".as_ptr().cast_mut(), c.value);
    } else if !change_plane(o, key, c.value, HEIGHT_LOCKS[c.lock as usize]) {
        return false;
    }
    return (fpclassify(
        2,
        1,
        -1i32,
        -2i32,
        0,
        num(o, c"baseHeight".as_ptr().cast_mut()) as f64,
    ) <= 0
        && fabs(num(o, c"baseHeight".as_ptr().cast_mut())) <= 1000000.0f64
        && num(o, c"thickness".as_ptr().cast_mut()) > 0.0f64
        && num(o, c"thickness".as_ptr().cast_mut()) <= 12000.0f64);
}

unsafe extern "C" fn roof_changed(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut RoofEdit = context as *mut RoofEdit;
    (*(*e).ui).validation_error = null_mut::<u16>();
    let lock: *mut i8 = text(
        if !get(changes, c"lock".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*e).values
        },
        c"lock".as_ptr().cast_mut(),
    );
    let mut soffit: *mut i8 = if !get(changes, c"options.soffit".as_ptr().cast_mut()).is_null() {
        text(changes, c"options.soffit".as_ptr().cast_mut())
    } else {
        str(property((*e).values, c"options.soffit".as_ptr().cast_mut()))
    };
    if (*soffit) == 0 {
        soffit = text(settings(plan()), c"soffit".as_ptr().cast_mut());
    }
    enable_inspector_field(
        h,
        c"options.flushEave".as_ptr().cast_mut(),
        !(strcmp(soffit, c"sloped".as_ptr().cast_mut()) == 0),
    );
    let mut work: *mut Json = null_mut::<Json>();
    let mut raise: f64 = (*e).raise;
    let mut batch: [RoofChange; 8] = [RoofChange::default(); 8];
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = ROOF_DIMENSIONS[i as usize];
                if get(changes, key).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut amount: f64 = num(changes, key);
                if fabs(num((*e).values, key) - amount) < 1e-07f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if work.is_null() {
                    work = copy((*e).plane);
                }
                if strcmp(key, c"raise".as_ptr().cast_mut()) == 0 {
                    raise = amount;
                    amount -= (*e).raise;
                }
                let c: RoofChange = slope_change(i, amount, lock);
                if !apply_slope(work, c) {
                    (*(*e).ui).validation_error = wide_ptr!("These heights would turn the roof over or exceed its limits. Check the fixed height and pitch.");
                    drop(work);
                    return;
                }
                batch[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = c;
            }
            i += 1;
        }
    }
    if work.is_null() {
        return;
    }
    if (*e).all {
        if (*e).n + n > 512 {
            (*(*e).ui).validation_error =
                wide_ptr!("Apply this set of roof changes before making more edits.");
            drop(work);
            return;
        }
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let c: RoofChange = batch[i as usize];
                    let last: *mut RoofChange = (if (*e).n != 0 {
                        (*e).steps.offset((*e).n as isize).offset(-1isize)
                    } else {
                        null_mut::<RoofChange>()
                    });
                    if !last.is_null() && (*last).dimension == c.dimension && (*last).lock == c.lock
                    {
                        if strcmp(
                            ROOF_DIMENSIONS[c.dimension as usize],
                            c"raise".as_ptr().cast_mut(),
                        ) == 0
                        {
                            (*last).value += c.value;
                        } else {
                            (*last).value = c.value;
                        }
                    } else {
                        (*(*e).steps.offset({
                            let old = (*e).n;
                            (*e).n += 1;
                            old
                        } as isize)) = c;
                    }
                }
                i += 1;
            }
        }
    }
    drop((*e).plane);
    (*e).plane = work;
    (*e).dirty = true;
    (*e).raise = raise;
    slope_values(e, h, changes);
    let geometry: *mut Json = put(changes, c"_roofGeometry".as_ptr().cast_mut(), node(OBJECT));
    let paths: [*mut i8; 4] = [
        c"baseHeight".as_ptr().cast_mut(),
        c"pitch".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"outline".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            put(
                geometry,
                paths[i as usize],
                copy(get(work, paths[i as usize])),
            );
            i += 1;
        }
    }
}

unsafe fn apply_roof_options(plane: *mut Json, changes: *mut Json) {
    let s: *mut Json = settings(plan());
    let options: *mut Json = get(changes, c"options".as_ptr().cast_mut());
    if flag(changes, c"reset".as_ptr().cast_mut()) {
        unset(plane, c"options".as_ptr().cast_mut());
    } else if !options.is_null() {
        let names: [*mut i8; 8] = [
            c"soffit".as_ptr().cast_mut(),
            c"cut".as_ptr().cast_mut(),
            c"flushEave".as_ptr().cast_mut(),
            c"gutters".as_ptr().cast_mut(),
            c"frieze".as_ptr().cast_mut(),
            c"shadowBoards".as_ptr().cast_mut(),
            c"rafterTails".as_ptr().cast_mut(),
            c"ridgeCaps".as_ptr().cast_mut(),
        ];
        let keys: [*mut i8; 8] = [
            c"soffit".as_ptr().cast_mut(),
            c"roofCut".as_ptr().cast_mut(),
            c"roofFlushEave".as_ptr().cast_mut(),
            c"gutters".as_ptr().cast_mut(),
            c"roofFrieze".as_ptr().cast_mut(),
            c"roofShadowBoards".as_ptr().cast_mut(),
            c"roofRafterTails".as_ptr().cast_mut(),
            c"roofRidgeCaps".as_ptr().cast_mut(),
        ];
        let result: *mut Json = ensure(plane, c"options".as_ptr().cast_mut(), OBJECT);
        {
            let mut i: i32 = 0;
            'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let value: *mut Json = get(options, names[i as usize]);
                    if value.is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let fallback: *mut i8 = if i != 0 {
                        c"plumb".as_ptr().cast_mut()
                    } else {
                        c"boxed".as_ptr().cast_mut()
                    };
                    let base: *mut i8 = if (*text(s, keys[i as usize]) as i32) != 0 {
                        text(s, keys[i as usize])
                    } else {
                        fallback
                    };
                    let same: bool = ((if i < 2 {
                        ((strcmp(str(value), base) == 0) as i32)
                    } else {
                        (((flag(options, names[i as usize]) as i32)
                            == (option(s, keys[i as usize], i == 3 || i == 7) as i32))
                            as i32)
                    }) != 0);
                    if same {
                        unset(result, names[i as usize]);
                    } else {
                        put(result, names[i as usize], copy(value));
                    }
                }
                i += 1;
            }
        }
        if count(result) == 0 {
            unset(plane, c"options".as_ptr().cast_mut());
        }
    }
    if !get(changes, c"material".as_ptr().cast_mut()).is_null() {
        let name: *mut i8 = text(changes, c"material".as_ptr().cast_mut());
        assign_surface(
            plan(),
            plane,
            c"surface".as_ptr().cast_mut(),
            if (is(plane, c"material".as_ptr().cast_mut(), name) as i32) != 0 {
                c"".as_ptr().cast_mut()
            } else {
                name
            },
        );
    }
    if !get(changes, c"framing".as_ptr().cast_mut()).is_null() {
        setstr(
            plane,
            c"framing".as_ptr().cast_mut(),
            text(changes, c"framing".as_ptr().cast_mut()),
        );
    }
    if !get(changes, c"rafterDepth".as_ptr().cast_mut()).is_null() {
        setnum(
            plane,
            c"rafterDepth".as_ptr().cast_mut(),
            num(changes, c"rafterDepth".as_ptr().cast_mut()),
        );
    }
}

unsafe fn plane_property(o: *mut Json, all: bool) -> bool {
    let temp: *mut Json = node(OBJECT);
    let m: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let s: *mut Json = settings(plan());
    let values: *mut Json = copy(o);
    let mut lock: *mut i8 =
        if (*(&raw mut (*app().roof_preset.as_ptr()).lock as *mut i8) as i32) != 0 {
            (&raw mut (*app().roof_preset.as_ptr()).lock as *mut i8)
        } else {
            c"baseline".as_ptr().cast_mut()
        };
    setstr(values, c"lock".as_ptr().cast_mut(), lock);
    let paint: *mut i8 = surface_override(plan(), o, c"surface".as_ptr().cast_mut());
    if (*paint as i32) != 0 || (*text(o, c"material".as_ptr().cast_mut())) == 0 {
        setstr(
            values,
            c"material".as_ptr().cast_mut(),
            if (*paint as i32) != 0 {
                paint
            } else {
                roof_cover(s, num(o, c"pitch".as_ptr().cast_mut()))
            },
        );
    }
    if get(o, c"framing".as_ptr().cast_mut()).is_null() {
        setstr(
            values,
            c"framing".as_ptr().cast_mut(),
            if (is(
                s,
                c"roofFraming".as_ptr().cast_mut(),
                c"trusses".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"trusses".as_ptr().cast_mut()
            } else {
                c"rafters".as_ptr().cast_mut()
            },
        );
    }
    let mut e: RoofEdit = RoofEdit {
        plane: copy(o),
        values: values,
        all: all,
        ..zeroed()
    };
    if all {
        e.steps =
            (resize(null_mut::<c_void>(), 512usize * size_of::<RoofChange>()) as *mut RoofChange);
    }
    let plate: f64 = if (visiting_specs() as i32) != 0 {
        (f32::NAN as f64)
    } else {
        plate_elevation(o)
    };
    if (fpclassify(2, 1, -1i32, -2i32, 0, plate as f64) <= 0) {
        plan_length(&raw mut e.plate as *mut i8, plate, plan());
    } else {
        strcpy(&raw mut e.plate as *mut i8, c"N/A".as_ptr().cast_mut());
    }
    slope_values(&raw mut e, null_mut::<c_void>(), null_mut::<Json>());
    let mut f: [Setting; 31] = [
        Setting {
            page: wide_ptr!("General"),
            path: c"lock".as_ptr().cast_mut(),
            label: wide_ptr!("Hold fixed"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"baseline=Baseline|ridge=Ridge|fascia=Fascia|pitch=Pitch"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: 6.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"baseHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Baseline height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"ridge".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"fascia".as_ptr().cast_mut(),
            label: wide_ptr!("Fascia height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang from baseline"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"raise".as_ptr().cast_mut(),
            label: wide_ptr!("Raise or lower"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"roofPitchDegrees".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch in degrees"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofPitchDegrees".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.angle as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical structure depth"),
            type_: POSITIVE,
            initial: 8.75f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"rafterDepth".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter or top chord depth"),
            type_: POSITIVE,
            initial: number(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"framing".as_ptr().cast_mut(),
            label: wide_ptr!("Framing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"rafters=Rafters|trusses=Trusses".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Roof material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_retainRoof".as_ptr().cast_mut(),
            label: wide_ptr!("Retain roof framing"),
            type_: CHECK_BOX,
            initial: frame_retained(plan(), FRAME_ROOF, o) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_squareThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Structure thickness"),
            type_: POSITIVE,
            initial: 8.75f64,
            min: 0.5f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_plate".as_ptr().cast_mut(),
            label: wide_ptr!("Top of plate"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.plate as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_edited".as_ptr().cast_mut(),
            label: wide_ptr!("Mark as edited"),
            type_: CHECK_BOX,
            initial: flag(o, c"edited".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.soffit".as_ptr().cast_mut(),
            label: wide_ptr!("Soffit style"),
            type_: CHOICE,
            initial: (if (is(
                s,
                c"soffit".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            }) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"boxed=Boxed|sloped=Sloped".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.cut".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter cut"),
            type_: CHOICE,
            initial: (if (is(
                s,
                c"roofCut".as_ptr().cast_mut(),
                c"square".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            }) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"plumb=Plumb|square=Square".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.flushEave".as_ptr().cast_mut(),
            label: wide_ptr!("Flush eave"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofFlushEave".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.gutters".as_ptr().cast_mut(),
            label: wide_ptr!("Gutters"),
            type_: CHECK_BOX,
            initial: option(s, c"gutters".as_ptr().cast_mut(), true) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.frieze".as_ptr().cast_mut(),
            label: wide_ptr!("Frieze"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofFrieze".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.shadowBoards".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow boards"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofShadowBoards".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.rafterTails".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter tails"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofRafterTails".as_ptr().cast_mut()) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.ridgeCaps".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge caps"),
            type_: CHECK_BOX,
            initial: option(s, c"roofRidgeCaps".as_ptr().cast_mut(), true) as i32 as f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use Build Roof defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_perimeter".as_ptr().cast_mut(),
            label: wide_ptr!("Perimeter"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.perimeter as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Projected area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.area as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_surface".as_ptr().cast_mut(),
            label: wide_ptr!("Roof surface area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.surface as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_eaves".as_ptr().cast_mut(),
            label: wide_ptr!("Projected overhang area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.eaves as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_eaveSurface".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.eave_surface as *mut i8,
            ..Default::default()
        },
    ];
    if !all && !flag(o, c"auto".as_ptr().cast_mut()) && !flag(o, c"edited".as_ptr().cast_mut()) {
        f[16] = Setting {
            page: wide_ptr!("Structure"),
            path: c"_kind".as_ptr().cast_mut(),
            label: wide_ptr!("Kind"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Manual roof plane".as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if (all as i32) != 0 {
            wide_ptr!("Edit All Roof Planes")
        } else {
            wide_ptr!("Roof Plane Specification")
        },
        target: temp,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32),
        defaults: values,
        context: &raw mut e as *mut c_void,
        on_edit: Some(roof_changed),
        ..Default::default()
    };
    e.ui = &raw mut ui;
    let apply: bool = inspect_settings(&raw mut ui);
    if apply {
        let mut ok: bool = true;
        if !get(temp, c"lock".as_ptr().cast_mut()).is_null() {
            lock = text(temp, c"lock".as_ptr().cast_mut());
        }
        if !get(temp, c"roofPitchDegrees".as_ptr().cast_mut()).is_null() {
            setbool(
                s,
                c"roofPitchDegrees".as_ptr().cast_mut(),
                flag(temp, c"roofPitchDegrees".as_ptr().cast_mut()),
            );
        }
        let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(planes) {
                {
                    let plane: *mut Json = at(planes, i);
                    if (!all && plane != o)
                        || !get(plane, c"dormerId".as_ptr().cast_mut()).is_null()
                        || ((all as i32) != 0 && (item_locked(plane) as i32) != 0)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let original: u64 = json_stamp(0u64, plane);
                    if all {
                        {
                            let mut j: i32 = 0;
                            while (j < e.n && (ok as i32) != 0) {
                                ok = apply_slope(plane, *e.steps.offset(j as isize));
                                j += 1;
                            }
                        }
                    } else if e.dirty {
                        merge_fields(plane, get(temp, c"_roofGeometry".as_ptr().cast_mut()));
                    } else if visiting_specs() {
                        {
                            let mut j: i32 = 0;
                            while (j < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
                                && (ok as i32) != 0)
                            {
                                {
                                    let key: *mut i8 = ROOF_DIMENSIONS[j as usize];
                                    if !get(temp, key).is_null() {
                                        ok = apply_slope(
                                            plane,
                                            slope_change(j, num(temp, key), lock),
                                        );
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                    if !ok {
                        break 'cycle1;
                    }
                    apply_roof_options(plane, temp);
                    if !get(temp, c"_retainRoof".as_ptr().cast_mut()).is_null()
                        && (frame_retained(plan(), FRAME_ROOF, plane) as i32)
                            != (flag(temp, c"_retainRoof".as_ptr().cast_mut()) as i32)
                    {
                        ok = retain_frame(
                            plan(),
                            FRAME_ROOF,
                            plane,
                            flag(temp, c"_retainRoof".as_ptr().cast_mut()),
                        );
                        if !ok {
                            break 'cycle1;
                        }
                    }
                    if json_stamp(0u64, plane) != original {
                        mark_plane(plan(), plane);
                    }
                    if !get(temp, c"_edited".as_ptr().cast_mut()).is_null()
                        && ((flag(plane, c"auto".as_ptr().cast_mut()) as i32) != 0
                            || (flag(plane, c"edited".as_ptr().cast_mut()) as i32) != 0)
                    {
                        if flag(temp, c"_edited".as_ptr().cast_mut()) {
                            mark_plane(plan(), plane);
                        } else {
                            setbool(plane, c"auto".as_ptr().cast_mut(), true);
                            unset(plane, c"edited".as_ptr().cast_mut());
                        }
                    }
                }
                i += 1;
            }
        }
        if (ok as i32) != 0
            && !visiting_specs()
            && !get(temp, c"lock".as_ptr().cast_mut()).is_null()
        {
            snprintf(
                &raw mut (*app().roof_preset.as_ptr()).lock as *mut i8,
                size_of::<[i8; 16]>(),
                c"%s".as_ptr().cast_mut(),
                lock,
            );
        }
        changed(ok);
    }
    free(e.steps as *mut c_void);
    drop(e.plane);
    drop(values);
    release_finish_choices(m);
    drop(temp);
    return apply;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoofOpening {
    pub item: *mut Json,
    pub roof: *mut Json,
    pub defaults: *mut Json,
    pub dormer: bool,
    pub last_pitch: f64,
    pub roof_text: [i8; 160],
    pub fit: [i8; 256],
}
impl Default for RoofOpening {
    fn default() -> Self {
        Self {
            item: null_mut(),
            roof: null_mut(),
            defaults: null_mut(),
            dormer: false,
            last_pitch: 0.0,
            roof_text: [0; 160],
            fit: [0; 256],
        }
    }
}

unsafe fn pitch_summary(out: *mut i8, pitch: f64) {
    if flag(settings(plan()), c"roofPitchDegrees".as_ptr().cast_mut()) {
        snprintf(
            out,
            48usize,
            c"%.2f degrees".as_ptr().cast_mut(),
            (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
        );
    } else {
        snprintf(out, 48usize, c"%.5g in 12".as_ptr().cast_mut(), pitch);
    }
}

unsafe fn dormer_dimensions(
    h: *mut c_void,
    e: *mut RoofOpening,
    draft: *mut Json,
    edits: *mut Json,
) {
    let def: f64 = dormer_pitch(draft);
    let pitch: f64 = number(draft, c"pitch".as_ptr().cast_mut(), (*e).last_pitch);
    if (*e).last_pitch != def && fabs(pitch - (*e).last_pitch) < 1e-07f64 {
        setnum(edits, c"pitch".as_ptr().cast_mut(), def);
        setnum(draft, c"pitch".as_ptr().cast_mut(), def);
        refresh_inspector_field(h, c"pitch".as_ptr().cast_mut());
    }
    if (*e).last_pitch != def {
        let keys: [*mut i8; 2] = [
            c"upperPitch".as_ptr().cast_mut(),
            c"inFromEave".as_ptr().cast_mut(),
        ];
        let mansard: bool = is(
            draft,
            c"type".as_ptr().cast_mut(),
            c"mansard".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < 2 {
                if get(draft, keys[i as usize]).is_null() {
                    setnum(
                        (*e).defaults,
                        keys[i as usize],
                        (if i != 0 {
                            (if (mansard as i32) != 0 { 14 } else { 18 })
                        } else {
                            (if (mansard as i32) != 0 { 4 } else { 5 })
                        }) as f64,
                    );
                    refresh_inspector_field(h, keys[i as usize]);
                }
                i += 1;
            }
        }
    }
    (*e).last_pitch = def;
    let two: bool = (is(
        draft,
        c"type".as_ptr().cast_mut(),
        c"mansard".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            draft,
            c"type".as_ptr().cast_mut(),
            c"gambrel".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    enable_inspector_field(h, c"upperPitch".as_ptr().cast_mut(), two);
    enable_inspector_field(h, c"inFromEave".as_ptr().cast_mut(), two);
    if (*e).roof.is_null() {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"Move the dormer onto a roof plane.".as_ptr().cast_mut(),
        );
    } else if num((*e).roof, c"pitch".as_ptr().cast_mut()) < 2.0f64 {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"This roof is too flat for a dormer.".as_ptr().cast_mut(),
        );
    } else if (is(
        draft,
        c"type".as_ptr().cast_mut(),
        c"shed".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && num(draft, c"pitch".as_ptr().cast_mut())
            >= num((*e).roof, c"pitch".as_ptr().cast_mut()) - 1.0f64
    {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"A shed dormer needs a lower pitch than its roof."
                .as_ptr()
                .cast_mut(),
        );
    } else {
        let d: *mut Json = dormer_model(plan(), draft, (*e).roof);
        if d.is_null() {
            strcpy(
                &raw mut (*e).fit as *mut i8,
                c"The dormer does not fit here.".as_ptr().cast_mut(),
            );
        } else if !is(
            d,
            c"type".as_ptr().cast_mut(),
            text(draft, c"type".as_ptr().cast_mut()),
        ) {
            snprintf(
                &raw mut (*e).fit as *mut i8,
                size_of::<[i8; 256]>(),
                c"Built as a %s dormer. Too short for hips."
                    .as_ptr()
                    .cast_mut(),
                text(d, c"type".as_ptr().cast_mut()),
            );
        } else if num(d, c"wallHeight".as_ptr().cast_mut())
            < num(draft, c"wallHeight".as_ptr().cast_mut()) - 0.05f64
            || num(d, c"pitch".as_ptr().cast_mut())
                < num(draft, c"pitch".as_ptr().cast_mut()) - 0.05f64
        {
            let mut high: [i8; 64] = [0; 64];
            let mut slope: [i8; 48] = [0; 48];
            plan_length(
                &raw mut high as *mut i8,
                num(d, c"wallHeight".as_ptr().cast_mut()),
                plan(),
            );
            pitch_summary(
                &raw mut slope as *mut i8,
                num(d, c"pitch".as_ptr().cast_mut()),
            );
            snprintf(
                &raw mut (*e).fit as *mut i8,
                size_of::<[i8; 256]>(),
                c"Built %s high at %s to stay under the ridge."
                    .as_ptr()
                    .cast_mut(),
                &raw mut high as *mut i8,
                &raw mut slope as *mut i8,
            );
        } else {
            strcpy(
                &raw mut (*e).fit as *mut i8,
                c"Fits at the specified height and pitch."
                    .as_ptr()
                    .cast_mut(),
            );
        }
        drop(d);
    }
    refresh_inspector_field(h, c"_fit".as_ptr().cast_mut());
}

unsafe extern "C" fn roof_opening_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut RoofOpening = context as *mut RoofOpening;
    let draft: *mut Json = copy((*e).item);
    merge_fields(draft, edits);
    if (*e).dormer {
        dormer_dimensions(h, e, draft, edits);
    } else {
        let circle: bool = is(
            draft,
            c"shape".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        );
        let hole: bool = flag(draft, c"hole".as_ptr().cast_mut());
        enable_inspector_field(h, c"length".as_ptr().cast_mut(), !circle);
        enable_inspector_field(h, c"curb".as_ptr().cast_mut(), !hole);
        enable_inspector_field(h, c"_frame".as_ptr().cast_mut(), !hole);
        enable_inspector_field(h, c"_glass".as_ptr().cast_mut(), !hole);
        if (circle as i32) != 0
            && num(draft, c"length".as_ptr().cast_mut()) != num(draft, c"width".as_ptr().cast_mut())
        {
            setnum(
                edits,
                c"length".as_ptr().cast_mut(),
                num(draft, c"width".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"length".as_ptr().cast_mut());
        }
    }
    drop(draft);
}

unsafe fn edit_roof_opening(o: *mut Json, dormer: bool) {
    let p: *mut Json = plan();
    let values: *mut Json = copy(o);
    let changes: *mut Json = node(OBJECT);
    let m: *mut Json = finish_choices(
        (if (dormer as i32) != 0 {
            c"Match exterior walls".as_ptr().cast_mut()
        } else {
            null_mut::<i8>()
        }),
        c"".as_ptr().cast_mut(),
    );
    let dp: f64 = dormer_pitch(o);
    let mut e: RoofOpening = RoofOpening {
        item: o,
        defaults: values,
        dormer: dormer,
        last_pitch: dp,
        ..Default::default()
    };
    if !visiting_specs() {
        e.roof = roof_at(
            p,
            text(o, c"levelId".as_ptr().cast_mut()),
            pt(
                o,
                if (dormer as i32) != 0 {
                    c"at".as_ptr().cast_mut()
                } else {
                    c"center".as_ptr().cast_mut()
                },
            ),
            text(o, c"planeId".as_ptr().cast_mut()),
        );
        if !e.roof.is_null() {
            pitch_summary(
                &raw mut e.roof_text as *mut i8,
                num(e.roof, c"pitch".as_ptr().cast_mut()),
            );
        } else {
            strcpy(
                &raw mut e.roof_text as *mut i8,
                c"Move onto a roof plane.".as_ptr().cast_mut(),
            );
        }
    }
    let fields: [*mut i8; 3] = [
        c"_walls".as_ptr().cast_mut(),
        c"_frame".as_ptr().cast_mut(),
        c"_glass".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = if (dormer as i32) != 0 { 0 } else { 1 };
        while (j < (if (dormer as i32) != 0 { 1 } else { 3 })) {
            {
                let slot: *mut i8 = fields[j as usize].offset(1isize);
                let mut name: *mut i8 = surface_override(p, o, slot);
                if (*name) == 0 && !dormer {
                    name = surface_default(scene_library(), p, o, slot);
                }
                setstr(values, fields[j as usize], name);
            }
            j += 1;
        }
    }
    let mut f: [Setting; 13] = [
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Roof style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 66.0f64,
            min: 12.0f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"wallHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Wall height"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: dp,
            min: 0.5f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang"),
            type_: DISTANCE,
            initial: 6.0f64,
            min: 0.0f64,
            max: 240.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"floating".as_ptr().cast_mut(),
            label: wide_ptr!("Floating dormer"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof pitch"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.roof_text as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_fit".as_ptr().cast_mut(),
            label: wide_ptr!("Fit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.fit as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_walls".as_ptr().cast_mut(),
            label: wide_ptr!("Wall material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Upper pitch"),
            path: c"upperPitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: (if (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"mansard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                4
            } else {
                5
            }) as f64,
            min: 0.5f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Upper pitch"),
            path: c"inFromEave".as_ptr().cast_mut(),
            label: wide_ptr!("In from eave"),
            type_: POSITIVE,
            initial: (if (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"mansard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                14
            } else {
                18
            }) as f64,
            min: 1.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Window"),
            path: c"windowWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: DISTANCE,
            initial: 36.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Window"),
            path: c"windowHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: DISTANCE,
            initial: 30.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
    ];
    let mut g: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"rect=Rectangular|circle=Circular|oval=Oval"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width or diameter"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Length up slope"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"curb".as_ptr().cast_mut(),
            label: wide_ptr!("Curb height"),
            type_: DISTANCE,
            initial: 5.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"shaft".as_ptr().cast_mut(),
            label: wide_ptr!("Create shaft to room below"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"hole".as_ptr().cast_mut(),
            label: wide_ptr!("Roof hole only"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"_roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof pitch"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.roof_text as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_frame".as_ptr().cast_mut(),
            label: wide_ptr!("Frame"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_glass".as_ptr().cast_mut(),
            label: wide_ptr!("Glass"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (dormer as i32) != 0 {
            wide_ptr!("Dormer Specification")
        } else {
            wide_ptr!("Skylight Specification")
        },
        target: changes,
        fields: if (dormer as i32) != 0 {
            (&raw mut f as *mut Setting)
        } else {
            (&raw mut g as *mut Setting)
        },
        count: (if (dormer as i32) != 0 {
            ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32)
        }),
        defaults: values,
        context: &raw mut e as *mut c_void,
        on_edit: Some(roof_opening_changed),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let mut ok: bool = true;
        {
            let mut i: i32 = 0;
            'cycle2: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if get(changes, fields[i as usize]).is_null() {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let slot: *mut i8 = fields[i as usize].offset(1isize);
                    let mut val: *mut i8 = text(changes, fields[i as usize]);
                    if !dormer && strcmp(val, surface_default(scene_library(), p, o, slot)) == 0 {
                        val = c"".as_ptr().cast_mut();
                    }
                    ok = (assign_surface(p, o, slot, val) as i32) != 0 && (ok as i32) != 0;
                    unset(changes, fields[i as usize]);
                }
                i += 1;
            }
        }
        let old: f64 = number(o, c"pitch".as_ptr().cast_mut(), dp);
        merge_fields(o, changes);
        if (dormer as i32) != 0 && (visiting_specs() as i32) != 0 {
            update_dormer_pitch(o, dp, old);
        }
        if !dormer
            && (is(
                o,
                c"shape".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            setnum(
                o,
                c"length".as_ptr().cast_mut(),
                num(o, c"width".as_ptr().cast_mut()),
            );
        }
        changed(ok);
    }
    drop(values);
    drop(changes);
    release_finish_choices(m);
}

#[no_mangle]
pub unsafe extern "C" fn roof_specification(mut o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let p: *mut Json = plan();
    if find_id(get(p, c"roofPlanes".as_ptr().cast_mut()), id(o)) == o {
        if !get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
            o = find_id(
                get(p, c"dormers".as_ptr().cast_mut()),
                text(o, c"dormerId".as_ptr().cast_mut()),
            );
        } else {
            plane_property(o, false);
            return true;
        }
    }
    if o.is_null() {
        return false;
    }
    let dormer: bool = find_id(get(p, c"dormers".as_ptr().cast_mut()), id(o)) == o;
    let sky: bool = find_id(get(p, c"skylights".as_ptr().cast_mut()), id(o)) == o;
    if !sky && !dormer && find_id(get(p, c"gableLines".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    if (dormer as i32) != 0 || (sky as i32) != 0 {
        edit_roof_opening(o, dormer);
    } else {
        let mut h: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Gable"),
                path: c"pitch".as_ptr().cast_mut(),
                label: wide_ptr!("Pitch"),
                type_: ROOF_PITCH,
                initial: number(settings(p), c"roofPitch".as_ptr().cast_mut(), 6.0f64),
                min: 0.5f64,
                max: 120.0f64,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Gable"),
                path: c"overhang".as_ptr().cast_mut(),
                label: wide_ptr!("Overhang"),
                type_: DISTANCE,
                initial: number(settings(p), c"gableOverhang".as_ptr().cast_mut(), 12.0f64),
                min: 0.0f64,
                max: 1200.0f64,
                ..Default::default()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Gable Line"),
            target: o,
            fields: &raw mut h as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            ..Default::default()
        };
        if inspect_settings(&raw mut ui) {
            changed(true);
        }
    }
    return true;
}

/* Use the same mitered footprint as the roof generator. Ceiling planes
instead start on a room's inside face. */

struct PlanePick {
    query: V,
    corner: f64,
    edge: f64,
    point: Option<V>,
}

impl PlanePick {
    fn new(query: V, radius: f64) -> Self {
        Self {
            query,
            corner: radius,
            edge: radius * 0.8,
            point: None,
        }
    }

    fn consider(&mut self, a: V, b: V) {
        let d = dist(self.query, a);
        if d < self.corner {
            self.corner = d;
            self.edge = 0.;
            self.point = Some(a);
        } else if self.edge != 0. {
            let t = dist(self.query, closest(self.query, a, b));
            if t < self.edge {
                let dir = unit(sub(b, a));
                let step = clamp(round(dot(sub(self.query, a), dir)), 0., dist(a, b));
                self.point = Some(add(a, mul(dir, step)));
                self.edge = t;
            }
        }
    }

    fn ceiling(mut self, graph: FaceView<'_>) -> Option<V> {
        for i in 0..graph.rooms().len() {
            let corners = graph.corners(i as i32);
            for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                self.consider(a, b);
            }
        }
        self.point
    }
    fn roof(mut self, borders: &[Border]) -> Option<V> {
        let radius = self.corner;
        for (i, &edge) in borders.iter().enumerate() {
            let offset = mul(perp(edge_dir(edge)), edge.thickness * -0.5);
            let mut x = add(edge.a, offset);
            let mut y = add(edge.b, offset);
            if dist(self.query, closest(self.query, x, y)) > radius + edge.thickness * 3. {
                continue;
            }
            for (j, &other) in borders.iter().enumerate() {
                if i == j {
                    continue;
                }
                if dist(other.b, edge.a) < 0.01 {
                    x = border_corner(other, edge);
                }
                if dist(other.a, edge.b) < 0.01 {
                    y = border_corner(edge, other);
                }
            }
            self.consider(x, y);
        }
        self.point
    }
}

// SAFETY: callers supply a live editor graph. Its room arrays, drawing
// and library are read in place without pumping messages or running callbacks.
unsafe fn current_borders(graph: FaceView<'_>) -> Vec<Border> {
    unsafe {
        plan_borders(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            graph,
            false,
        )
    }
}

/// # Safety
/// The active editor must own a live drawing and detected graph.
pub(crate) unsafe fn plane_snap_target(q: V, ceiling: bool) -> Option<V> {
    if !editor_available() {
        return None;
    }
    let pick = PlanePick::new(q, 10. / fmax(0.01, tool_zoom()));
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    if ceiling {
        pick.ceiling(graph)
    } else {
        pick.roof(&unsafe { current_borders(graph) })
    }
}

/// # Safety
/// The editor graph and plan must be live. A non-null output must
/// accept one point and must not overlap editor data.
#[no_mangle]
pub unsafe extern "C" fn plane_snap(q: V, ceiling: bool, out: *mut V) -> bool {
    if out.is_null() {
        return false;
    }
    let Some(target) = (unsafe { plane_snap_target(q, ceiling) }) else {
        return false;
    };
    unsafe {
        out.write(target);
    }
    true
}

fn gable_alignment(a: V, b: V, borders: &[Border]) -> V {
    let mut best = 160.;
    let mut target = b;
    for &edge in borders {
        if dist(edge.a, edge.b) < 1. {
            continue;
        }
        let dir = edge_dir(edge);
        let offset = mul(perp(dir), -edge.thickness * 0.5);
        let d = dist(a, closest(a, add(edge.a, offset), add(edge.b, offset)));
        if d >= best {
            continue;
        }
        best = d;
        target = add(a, mul(dir, dot(sub(b, a), dir)));
    }
    rounded_point(target)
}

/// # Safety
/// The active editor must own a live drawing and detected graph.
#[no_mangle]
pub unsafe extern "C" fn gable_target(a: V, b: V, freehand: bool) -> V {
    if freehand || !editor_available() {
        return b;
    }
    let borders = unsafe { current_borders(FaceView::from_raw(app().faces.as_ptr())) };
    gable_alignment(a, b, &borders)
}

unsafe fn manual_plane(a: V, b: V, q: V) -> *mut Json {
    let d: f64 = dist(a, b);
    if d < 6.0f64 {
        return null_mut::<Json>();
    }
    let mut u: V = perp(unit(sub(b, a)));
    let mut h: f64 = dot(sub(q, a), u);
    if h < 0.0f64 {
        u = mul(u, -1i32 as f64);
        h = -h;
    }
    if h < 6.0f64 {
        return null_mut::<Json>();
    }
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let ring: *mut Json = node(ARRAY);
    let over: f64 = plane_overhang();
    let pitch: f64 = plane_pitch();
    push(ring, point(sub(a, mul(u, over))));
    push(ring, point(sub(b, mul(u, over))));
    push(ring, point(add(b, mul(u, h))));
    push(ring, point(add(a, mul(u, h))));
    if !normalize_outline(ring) {
        drop(ring);
        return null_mut::<Json>();
    }
    let l: *mut Json = floor_data();
    let mut z: f64 = num(l, c"elevation".as_ptr().cast_mut())
        + num(l, c"height".as_ptr().cast_mut())
        + square_depth(
            PlanRef::from_raw(s),
            number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
        )
        + rise_allowance(PlanRef::from_raw(s));
    let w: *mut Json = nearest_wall(center_of(a, b), 18.0f64, null_mut::<Json>());
    if !w.is_null() {
        z += wall_top(
            w,
            dist(
                pt(w, c"a".as_ptr().cast_mut()),
                closest(
                    center_of(a, b),
                    pt(w, c"a".as_ptr().cast_mut()),
                    pt(w, c"b".as_ptr().cast_mut()),
                ),
            ),
        ) - num(l, c"height".as_ptr().cast_mut());
    }
    let under: *mut Json = roof_at(p, level_id(), a, null_mut::<i8>());
    if !under.is_null() {
        z = roof_z(under, a);
    }
    let o: *mut Json = roof_data(s, level_id(), a, b, u, z, pitch, ring);
    let r: *mut Json = create(p, c"roofPlanes".as_ptr().cast_mut(), level_id());
    merge_fields(r, o);
    drop(o);
    setbool(r, c"auto".as_ptr().cast_mut(), false);
    return r;
}

pub(crate) fn default_dormer_pitch(o: PlanRef<'_>) -> f64 {
    match o.text(c"type").to_bytes() {
        b"shed" => 3.,
        b"gambrel" => 16.,
        b"mansard" => 20.,
        b"barrel" => 12.,
        _ => 8.,
    }
}

pub(crate) fn adjust_dormer_pitch(mut o: PlanEdit<'_>, old_default: f64, old_pitch: f64) {
    let pitch = default_dormer_pitch(o.view());
    if !o.view().is_null()
        && old_pitch == old_default
        && pitch != old_default
        && o.view().number(c"pitch", old_pitch) == old_pitch
    {
        o.set_number(c"pitch", pitch);
    }
}

/// # Safety
/// A non-null dormer must be readable during this call.
#[no_mangle]
pub unsafe extern "C" fn dormer_pitch(o: *mut Json) -> f64 {
    default_dormer_pitch(unsafe { PlanRef::from_raw(o) })
}

/// # Safety
/// A non-null dormer must be exclusively editable during this call.
#[no_mangle]
pub unsafe extern "C" fn update_dormer_pitch(o: *mut Json, old_default: f64, old_pitch: f64) {
    adjust_dormer_pitch(unsafe { PlanEdit::from_raw(o) }, old_default, old_pitch);
}

pub(crate) fn plane_pitch_for(drawing: PlanRef, preset: AppPart1, ceiling: bool) -> f64 {
    let default = drawing.settings().number(c"roofPitch", 6.);
    if ceiling {
        if preset.ceiling_pitch_set {
            preset.ceiling_pitch
        } else {
            clamp(default, 0., 24.)
        }
    } else if preset.pitch_set {
        preset.pitch
    } else {
        default
    }
}

/// # Safety
/// The current drawing remains readable for the preset lookup.
#[no_mangle]
pub unsafe extern "C" fn plane_pitch() -> f64 {
    if !editor_available() {
        return 6.;
    }
    plane_pitch_for(
        unsafe { PlanRef::from_raw(plan()) },
        app().roof_preset.get(),
        app().variant.get() == CEILING_PLANE,
    )
}

#[no_mangle]
pub unsafe extern "C" fn plane_overhang() -> f64 {
    return if (app().roof_preset.get().overhang_set as i32) != 0 {
        app().roof_preset.get().overhang
    } else {
        number(
            settings(plan()),
            c"eaveOverhang".as_ptr().cast_mut(),
            18.0f64,
        )
    };
}

#[no_mangle]
pub extern "C" fn roof_placement() -> bool {
    if !editor_available() {
        return false;
    }
    return app().variant.get() == DORMER
        || app().variant.get() == FLOAT_DORMER
        || app().variant.get() == SKY_LIGHT
        || app().variant.get() == ROOF_HOLE
        || app().variant.get() == ROOF_PLANE
        || app().variant.get() == CEILING_PLANE;
}

unsafe fn edit_roof_preset(reset: bool) {
    let plane: bool = app().variant.get() == ROOF_PLANE || app().variant.get() == CEILING_PLANE;
    let dormer: bool = app().variant.get() == DORMER || app().variant.get() == FLOAT_DORMER;
    if dormer {
        if !reset {
            plan_defaults(wide_ptr!("Dormer"));
        }
        return;
    }
    if !roof_placement() {
        return;
    }
    if reset {
        if app().variant.get() == CEILING_PLANE {
            {
                let value = false;
                app().roof_preset.update(|mut state| {
                    state.ceiling_pitch_set = value;
                    state
                });
            };
        } else if plane {
            {
                let value = false;
                app().roof_preset.update(|mut state| {
                    state.pitch_set = value;
                    state
                });
            };
            {
                let value = false;
                app().roof_preset.update(|mut state| {
                    state.overhang_set = value;
                    state
                });
            };
        } else {
            app().roof_preset.update(|mut preset| {
                preset.shape[0] = 0;
                preset
            });
            {
                let value = false;
                app().roof_preset.update(|mut state| {
                    state.shaft = value;
                    state
                });
            };
        }
    } else {
        let o: *mut Json = node(OBJECT);
        let mut pf: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Plane"),
                path: c"pitch".as_ptr().cast_mut(),
                label: wide_ptr!("Pitch"),
                type_: ROOF_PITCH,
                initial: plane_pitch(),
                min: 0.0f64,
                max: (if app().variant.get() == CEILING_PLANE {
                    24
                } else {
                    120
                }) as f64,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Plane"),
                path: c"overhang".as_ptr().cast_mut(),
                label: wide_ptr!("Eave overhang"),
                type_: DISTANCE,
                initial: plane_overhang(),
                min: 0.0f64,
                max: 1200.0f64,
                ..Default::default()
            },
        ];
        let mut sf: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Opening"),
                path: c"shape".as_ptr().cast_mut(),
                label: wide_ptr!("Shape"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"rect=Rectangular|circle=Circular|oval=Oval"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Opening"),
                path: c"shaft".as_ptr().cast_mut(),
                label: wide_ptr!("Create shaft to room below"),
                type_: CHECK_BOX,
                initial: app().roof_preset.get().shaft as i32 as f64,
                ..Default::default()
            },
        ];
        if !plane && (*(&raw mut (*app().roof_preset.as_ptr()).shape as *mut i8) as i32) != 0 {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                &raw mut (*app().roof_preset.as_ptr()).shape as *mut i8,
            );
        }
        let mut ui: Inspector = Inspector {
            title: if app().variant.get() == ROOF_PLANE {
                wide_ptr!("New Roof Planes")
            } else {
                (if app().variant.get() == CEILING_PLANE {
                    wide_ptr!("New Ceiling Planes")
                } else {
                    (if app().variant.get() == SKY_LIGHT {
                        wide_ptr!("New Skylights")
                    } else {
                        wide_ptr!("New Roof Holes")
                    })
                })
            },
            target: o,
            fields: if (plane as i32) != 0 {
                (&raw mut pf as *mut Setting)
            } else {
                (&raw mut sf as *mut Setting)
            },
            count: (if (plane as i32) != 0 {
                (if app().variant.get() == ROOF_PLANE {
                    ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32)
                } else {
                    1
                })
            } else {
                ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32)
            }),
            ..Default::default()
        };
        if inspect_settings(&raw mut ui) {
            if !get(o, c"pitch".as_ptr().cast_mut()).is_null()
                && app().variant.get() == CEILING_PLANE
            {
                {
                    let value = num(o, c"pitch".as_ptr().cast_mut());
                    app().roof_preset.update(|mut state| {
                        state.ceiling_pitch = value;
                        state
                    });
                };
                {
                    let value = true;
                    app().roof_preset.update(|mut state| {
                        state.ceiling_pitch_set = value;
                        state
                    });
                };
            } else if !get(o, c"pitch".as_ptr().cast_mut()).is_null() {
                {
                    let value = num(o, c"pitch".as_ptr().cast_mut());
                    app().roof_preset.update(|mut state| {
                        state.pitch = value;
                        state
                    });
                };
                {
                    let value = true;
                    app().roof_preset.update(|mut state| {
                        state.pitch_set = value;
                        state
                    });
                };
            }
            if !get(o, c"overhang".as_ptr().cast_mut()).is_null() {
                {
                    let value = num(o, c"overhang".as_ptr().cast_mut());
                    app().roof_preset.update(|mut state| {
                        state.overhang = value;
                        state
                    });
                };
                {
                    let value = true;
                    app().roof_preset.update(|mut state| {
                        state.overhang_set = value;
                        state
                    });
                };
            }
            if !get(o, c"shape".as_ptr().cast_mut()).is_null() {
                snprintf(
                    &raw mut (*app().roof_preset.as_ptr()).shape as *mut i8,
                    size_of::<[i8; 12]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"shape".as_ptr().cast_mut()),
                );
            }
            if !get(o, c"shaft".as_ptr().cast_mut()).is_null() {
                {
                    let value = flag(o, c"shaft".as_ptr().cast_mut());
                    app().roof_preset.update(|mut state| {
                        state.shaft = value;
                        state
                    });
                };
            }
        }
        drop(o);
    }
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn roof_draft(a: V, b: V, plane: *mut *mut Json) -> *mut Json {
    let r: *mut Json = roof_at(plan(), level_id(), a, null_mut::<i8>());
    if !plane.is_null() {
        (*plane) = r;
    }
    let dormer: bool = app().variant.get() == DORMER || app().variant.get() == FLOAT_DORMER;
    if (r.is_null()
        || ((dormer as i32) != 0 && num(r, c"pitch".as_ptr().cast_mut()) < 2.0f64)
        || (!dormer && app().variant.get() != SKY_LIGHT && app().variant.get() != ROOF_HOLE))
    {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(o, c"planeId".as_ptr().cast_mut(), id(r));
    if dormer {
        let defaults: *mut Json = get(settings(plan()), c"roofDormerDefaults".as_ptr().cast_mut());
        let mut kind: *mut i8 = text(defaults, c"type".as_ptr().cast_mut());
        if !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"hip".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"shed".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"mansard".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"barrel".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"gambrel".as_ptr().cast_mut(),
        ) {
            kind = c"gable".as_ptr().cast_mut();
        }
        setpt(o, c"at".as_ptr().cast_mut(), a);
        setstr(o, c"type".as_ptr().cast_mut(), kind);
        setbool(
            o,
            c"floating".as_ptr().cast_mut(),
            app().variant.get() == FLOAT_DORMER,
        );
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct RoofsRecord2531 {
            pub name: *mut i8,
            pub initial: f64,
            pub lo: f64,
            pub hi: f64,
        }
        let fields: [RoofsRecord2531; 8] = [
            RoofsRecord2531 {
                name: c"width".as_ptr().cast_mut(),
                initial: 66.0f64,
                lo: 24.0f64,
                hi: 360.0f64,
            },
            RoofsRecord2531 {
                name: c"wallHeight".as_ptr().cast_mut(),
                initial: 48.0f64,
                lo: 18.0f64,
                hi: 144.0f64,
            },
            RoofsRecord2531 {
                name: c"pitch".as_ptr().cast_mut(),
                initial: dormer_pitch(o),
                lo: 0.5f64,
                hi: 24.0f64,
            },
            RoofsRecord2531 {
                name: c"overhang".as_ptr().cast_mut(),
                initial: 6.0f64,
                lo: 0.0f64,
                hi: 36.0f64,
            },
            RoofsRecord2531 {
                name: c"windowWidth".as_ptr().cast_mut(),
                initial: 36.0f64,
                lo: 0.0f64,
                hi: 240.0f64,
            },
            RoofsRecord2531 {
                name: c"windowHeight".as_ptr().cast_mut(),
                initial: 30.0f64,
                lo: 0.0f64,
                hi: 120.0f64,
            },
            RoofsRecord2531 {
                name: c"upperPitch".as_ptr().cast_mut(),
                initial: 5.0f64,
                lo: 0.5f64,
                hi: 24.0f64,
            },
            RoofsRecord2531 {
                name: c"inFromEave".as_ptr().cast_mut(),
                initial: 18.0f64,
                lo: 2.0f64,
                hi: 120.0f64,
            },
        ];
        {
            let mut i: i32 = 0;
            'cycle1: while (i
                < ((size_of::<[RoofsRecord2531; 8]>() / size_of::<RoofsRecord2531>()) as i32))
            {
                {
                    let key: *mut i8 = fields[i as usize].name;
                    if i >= 6 && get(defaults, key).is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setnum(
                        o,
                        key,
                        clamp(
                            number(defaults, key, fields[i as usize].initial),
                            fields[i as usize].lo,
                            fields[i as usize].hi,
                        ),
                    );
                }
                i += 1;
            }
        }
    } else {
        let drag: bool = dist(a, b) >= 6.0f64;
        let hole: bool = app().variant.get() == ROOF_HOLE;
        let d: V = sub(b, a);
        let up: V = pt(r, c"up".as_ptr().cast_mut());
        let w: f64 = if (drag as i32) != 0 {
            fmax(8.0f64, round(fabs(dot(d, perp(up)))))
        } else {
            24.0f64
        };
        let h: f64 = if (drag as i32) != 0 {
            fmax(
                8.0f64,
                round(
                    fabs(dot(d, up))
                        * hypot(1.0f64, num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64),
                ),
            )
        } else {
            24.0f64
        };
        setpt(
            o,
            c"center".as_ptr().cast_mut(),
            if (drag as i32) != 0 {
                center_of(a, b)
            } else {
                a
            },
        );
        setstr(
            o,
            c"shape".as_ptr().cast_mut(),
            if (*(&raw mut (*app().roof_preset.as_ptr()).shape as *mut i8) as i32) != 0 {
                (&raw mut (*app().roof_preset.as_ptr()).shape as *mut i8)
            } else {
                c"rect".as_ptr().cast_mut()
            },
        );
        setnum(o, c"width".as_ptr().cast_mut(), w);
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            if (is(
                o,
                c"shape".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                w
            } else {
                h
            },
        );
        if !hole {
            setnum(o, c"curb".as_ptr().cast_mut(), 5.0f64);
        }
        setbool(o, c"hole".as_ptr().cast_mut(), hole);
        setbool(
            o,
            c"shaft".as_ptr().cast_mut(),
            app().roof_preset.get().shaft,
        );
    }
    return o;
}

unsafe fn place_roof_opening(a: V, b: V) {
    let dormer: bool = app().variant.get() == DORMER || app().variant.get() == FLOAT_DORMER;
    let draft: *mut Json = roof_draft(a, b, null_mut::<*mut Json>());
    if draft.is_null() {
        notice(if (dormer as i32) != 0 {
            wide_ptr!("Place the dormer on a roof with a pitch of at least 2 in 12.")
        } else {
            wide_ptr!("Draw inside a roof plane.")
        });
        return;
    }
    let o: *mut Json = create(
        plan(),
        if (dormer as i32) != 0 {
            c"dormers".as_ptr().cast_mut()
        } else {
            c"skylights".as_ptr().cast_mut()
        },
        level_id(),
    );
    merge_fields(o, draft);
    drop(draft);
    select_one(o);
    changed(true);
}

#[no_mangle]
pub unsafe extern "C" fn roof_draw(a: V, mut b: V) -> bool {
    let p: *mut Json = plan();
    if app().variant.get() == ROOF_PLANE || app().variant.get() == CEILING_PLANE {
        if dist(a, b) >= 6.0f64 {
            unset(app().tool_options.get(), c"firstPt".as_ptr().cast_mut());
            setpt(app().tool_options.get(), c"a".as_ptr().cast_mut(), a);
            setpt(app().tool_options.get(), c"b".as_ptr().cast_mut(), b);
        } else if !plane_pending() {
            setpt(app().tool_options.get(), c"firstPt".as_ptr().cast_mut(), a);
        }
        redraw();
        status();
        return true;
    }
    if app().variant.get() == GABLE_LINE {
        b = gable_target(
            a,
            b,
            (app().drag_ctrl.get() as i32) != 0 || (keydown(17) as i32) != 0,
        );
        let pending: bool = (get(app().tool_options.get(), c"firstPt".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        unset(app().tool_options.get(), c"firstPt".as_ptr().cast_mut());
        if dist(a, b) < 12.0f64 {
            if !pending {
                setpt(app().tool_options.get(), c"firstPt".as_ptr().cast_mut(), a);
            }
            status();
            redraw();
            return true;
        }
        let g: *mut Json = create(p, c"gableLines".as_ptr().cast_mut(), level_id());
        setpt(g, c"a".as_ptr().cast_mut(), a);
        setpt(g, c"b".as_ptr().cast_mut(), b);
        select_one(g);
        changed(true);
        return true;
    }
    if app().variant.get() == SKY_LIGHT || app().variant.get() == ROOF_HOLE {
        place_roof_opening(a, b);
        return true;
    }
    return false;
}

unsafe fn join_target(p: V, first: *mut Json, reference: bool) -> *mut Json {
    let mut best: f64 = 18.0f64 / fmax(tool_zoom(), 0.01f64);
    let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
    let mut result: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if r == first
                    || !here(r)
                    || !get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                    || !object_visible(plan(), r, c"roof".as_ptr().cast_mut(), false)
                    || (!reference && (item_locked(r) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                let mut distance: f64 = f64::INFINITY;
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        {
                            let a: V = xy(at(ring, j));
                            let b: V = xy(at(ring, (j + 1) % count(ring)));
                            distance = fmin(distance, dist(closest(p, a, b), p));
                        }
                        j += 1;
                    }
                }
                if reference {
                    if ((distance <= 2.0f64 || (in_outline(ring, p) as i32) != 0)
                        && (result.is_null()
                            || num(r, c"baseHeight".as_ptr().cast_mut())
                                > num(result, c"baseHeight".as_ptr().cast_mut())))
                    {
                        result = r;
                    }
                } else if distance < best {
                    best = distance;
                    result = r;
                }
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn roof_click(p: V) -> bool {
    let data: *mut Json = app().tool_options.get();
    if app().variant.get() == ROOF_PLANE && !get(data, c"a".as_ptr().cast_mut()).is_null() {
        let o: *mut Json = manual_plane(
            pt(data, c"a".as_ptr().cast_mut()),
            pt(data, c"b".as_ptr().cast_mut()),
            p,
        );
        if !o.is_null() {
            unset(data, c"a".as_ptr().cast_mut());
            unset(data, c"b".as_ptr().cast_mut());
            select_one(o);
            changed(true);
        }
        return true;
    }
    if app().variant.get() == ROOF_JOIN_TOOL || app().variant.get() == JOIN_ROOFS {
        let first: *mut Json = find_id(
            get(plan(), c"roofPlanes".as_ptr().cast_mut()),
            text(data, c"first".as_ptr().cast_mut()),
        );
        let reference: bool = flag(data, c"selected".as_ptr().cast_mut());
        if !get(data, c"first".as_ptr().cast_mut()).is_null()
            && (first.is_null()
                || !here(first)
                || (item_locked(first) as i32) != 0
                || !object_visible(plan(), first, c"roof".as_ptr().cast_mut(), false))
        {
            set_tool(SELECT_TOOL);
            select_one(null_mut::<Json>());
            status();
            redraw();
            return true;
        }
        let r: *mut Json = join_target(p, first, reference);
        if r.is_null() {
            if !app().status.get().is_null() && (reference as i32) != 0 {
                SetWindowTextW(
                    app().status.get(),
                    wide_ptr!("Click inside another roof plane on this floor."),
                );
            }
            return true;
        }
        if first.is_null() {
            select_one(r);
            setstr(data, c"first".as_ptr().cast_mut(), id(r));
            setpt(data, c"at".as_ptr().cast_mut(), p);
            status();
            redraw();
            return true;
        }
        if ((if (reference as i32) != 0 {
            (meet_planes(first, r, p, null_mut::<V>()) as i32)
        } else {
            (join_roofs(first, r, pt(data, c"at".as_ptr().cast_mut()), p) as i32)
        }) != 0)
        {
            mark_plane(plan(), first);
            if !reference {
                mark_plane(plan(), r);
            }
            set_tool(SELECT_TOOL);
            select_one(if (reference as i32) != 0 { first } else { r });
            changed(true);
        } else {
            notice(wide_ptr!("Choose two roof planes that can meet at the same height. Parallel planes cannot be joined."));
        }
        return true;
    }
    if app().variant.get() == DORMER || app().variant.get() == FLOAT_DORMER {
        place_roof_opening(p, p);
        return true;
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GableSpan {
    pub opening: *mut Json,
    pub wall: *mut Json,
    pub outside: V,
    pub lo: f64,
    pub hi: f64,
}

/// Consume consecutive openings on the same side with at most 30 inches between them.
fn joined_openings(spans: &[GableSpan]) -> Option<(GableSpan, usize)> {
    let (first, rest) = spans.split_first()?;
    let mut part = *first;
    let mut used = 1;
    for next in rest {
        if !(part.wall == next.wall
            && dot(part.outside, next.outside) > 0.99
            && (next.lo - part.hi) + 24.0 <= 30.0)
        {
            break;
        }
        part.hi = part.hi.max(next.hi);
        used += 1;
    }
    Some((part, used))
}

#[no_mangle]
pub unsafe extern "C" fn gable_openings(remove: bool) -> bool {
    if !remove && (layer_locked(c"roof-gable-lines".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let p: *mut Json = plan();
    let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
    let covered: *mut Json = node(OBJECT);
    let mut spans = Vec::with_capacity(selection_count().max(0) as usize);
    for i in 0..selection_count() {
        let o = selected_at(i);
        let w = host(p, o);
        if w.is_null()
            || find_id(get(p, c"openings".as_ptr().cast_mut()), id(o)) != o
            || item_locked(o)
        {
            continue;
        }
        let mut normal = V::default();
        let x = num(o, c"offset".as_ptr().cast_mut());
        if !remove
            && (flag(
                get(w, c"roof".as_ptr().cast_mut()),
                c"gable".as_ptr().cast_mut(),
            ) || length(vec(w)) < 1.0
                || !roof_edge(w, x, &raw mut normal))
        {
            continue;
        }
        let margin = num(o, c"width".as_ptr().cast_mut()) * 0.5 + 12.0;
        spans.push(GableSpan {
            opening: o,
            wall: w,
            outside: normal,
            lo: x - margin,
            hi: x + margin,
        });
        setbool(covered, id(o), true);
    }
    let mut edited: bool = false;
    for j in (0..count(lines)).rev() {
        let g = at(lines, j);
        let view = PlanRef::from_raw(g);
        let selected = PlanRef::from_raw(covered);
        if !selected.flag(view.text(c"openingId"))
            && !view
                .field(c"otherOpeningIds")
                .children()
                .any(|v| selected.flag(v.as_text()))
        {
            continue;
        }
        if item_locked(g) {
            for span in &mut spans {
                if !span.opening.is_null() && gable_covers(g, id(span.opening)) {
                    span.opening = null_mut();
                }
            }
        } else {
            erase(p, g);
            edited = true;
        }
    }
    if !remove {
        spans.retain(|span| !span.opening.is_null());
        crt_sort(&mut spans, |a, b| {
            PlanRef::from_raw(a.wall)
                .id()
                .cmp(PlanRef::from_raw(b.wall).id())
                .then_with(|| a.lo.partial_cmp(&b.lo).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut remaining = spans.as_slice();
        while let Some((part, used)) = joined_openings(remaining) {
            let shift: V = mul(
                part.outside,
                num(part.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
            );
            let line: *mut Json = create(
                p,
                c"gableLines".as_ptr().cast_mut(),
                text(part.wall, c"levelId".as_ptr().cast_mut()),
            );
            setstr(line, c"openingId".as_ptr().cast_mut(), id(part.opening));
            if used > 1 {
                let others = put(line, c"otherOpeningIds".as_ptr().cast_mut(), node(ARRAY));
                for other in &remaining[1..used] {
                    push(others, string_value(id(other.opening)));
                }
            }
            remaining = &remaining[used..];
            setpt(
                line,
                c"a".as_ptr().cast_mut(),
                rounded_point(add(along(part.wall, part.lo), shift)),
            );
            setpt(
                line,
                c"b".as_ptr().cast_mut(),
                rounded_point(add(along(part.wall, part.hi), shift)),
            );
            edited = true;
        }
    }
    drop(covered);
    return edited;
}

/* A wall split for a joint or opening can still carry a single gable. */

unsafe fn set_gable_run(gable: bool) -> bool {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    if count(walls) == 0 || selection_count() == 0 {
        return false;
    }
    let mut n: i32 = 0;
    let list: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        ((count(walls) as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let seen: *mut u8 = (resize(null_mut::<c_void>(), count(walls) as usize) as *mut u8);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                (*seen.offset(i as isize)) =
                    ((!here(w) || (item_locked(w) as i32) != 0) as i32) as u8;
                if ((*seen.offset(i as isize)) == 0
                    && (selected(w) as i32) != 0
                    && (roof_edge(w, -1i32 as f64, null_mut::<V>()) as i32) != 0)
                {
                    (*list.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = w;
                    (*seen.offset(i as isize)) = 1u8;
                }
            }
            i += 1;
        }
    }
    if n != selection_count() {
        free(list as *mut c_void);
        free(seen as *mut c_void);
        return false;
    }
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let w: *mut Json = *list.offset(j as isize);
                let r: *mut Json = ensure(w, c"roof".as_ptr().cast_mut(), OBJECT);
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                let axis: V = unit(vec(w));
                unset(r, c"dutch".as_ptr().cast_mut());
                unset(r, c"shedHigh".as_ptr().cast_mut());
                unset(r, c"extendDown".as_ptr().cast_mut());
                if gable {
                    setbool(r, c"gable".as_ptr().cast_mut(), true);
                } else {
                    unset(r, c"gable".as_ptr().cast_mut());
                    unset(r, c"roofReturn".as_ptr().cast_mut());
                }
                if count(r) == 0 {
                    unset(w, c"roof".as_ptr().cast_mut());
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(walls) {
                        {
                            if (*seen.offset(i as isize)) != 0 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let t: *mut Json = at(walls, i);
                            let c: V = pt(t, c"a".as_ptr().cast_mut());
                            let d: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(a, c) >= 0.5f64
                                && dist(a, d) >= 0.5f64
                                && dist(b, c) >= 0.5f64
                                && dist(b, d) >= 0.5f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (fabs(cross(axis, unit(vec(t)))) >= 0.01f64
                                || fabs(cross(axis, sub(c, a))) >= 0.5f64
                                || fabs(cross(axis, sub(d, a))) >= 0.5f64
                                || !roof_edge(t, -1i32 as f64, null_mut::<V>()))
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            (*list.offset({
                                let old = n;
                                n += 1;
                                old
                            } as isize)) = t;
                            (*seen.offset(i as isize)) = 1u8;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    free(seen as *mut c_void);
    free(list as *mut c_void);
    return true;
}

pub(crate) fn first_editable_roof(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    deleting: bool,
) -> Option<i32> {
    let planes = drawing.field(c"roofPlanes");
    let all = deleting && drawing.field(c"layerLocks").count() != 0;
    let mut first = None;
    for index in 0..planes.count() {
        let plane = planes.at(index);
        if group_locked(library, drawing, c"roofPlanes", plane) {
            if deleting {
                return None;
            }
        } else if !plane.has(c"dormerId") {
            if !all {
                return Some(index);
            }
            first.get_or_insert(index);
        }
    }
    let first = first?;
    for group in [c"skylights", c"dormers"] {
        if drawing
            .field(group)
            .children()
            .any(|row| group_locked(library, drawing, group, row))
        {
            return None;
        }
    }
    Some(first)
}

/// # Safety
/// The native editor owns the returned plane. It expires on mutation or reentry.
#[no_mangle]
pub unsafe extern "C" fn editable_roof(deleting: bool) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    first_editable_roof(library, drawing, deleting).map_or(null_mut(), |index| {
        drawing.field(c"roofPlanes").at(index).as_ptr().cast_mut()
    })
}

fn delete_roof_rows(library: PlanRef<'_>, mut drawing: PlanEdit<'_>) {
    drawing.field(c"settings").set_flag(c"autoRoof", false);
    for group in [c"skylights", c"dormers", c"roofPlanes"] {
        for index in (0..drawing.view().field(group).count()).rev() {
            erase_row(library, &mut drawing, group, index);
        }
    }
}

fn joinable_roof(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: i32,
    plane: PlanRef<'_>,
) -> bool {
    !plane.is_null()
        && !plane.has(c"dormerId")
        && plane.is(c"levelId", drawing.field(c"levels").at(level).id())
        && !group_locked(library, drawing, c"roofPlanes", plane)
        && item_visible(drawing, c"roofPlanes", plane, c"roof", false)
}

unsafe fn begin_join(cmd: i32) {
    let mut options = json::Owned::empty_object();
    let mut target = None;
    if selection_count() == 1 {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let planes = drawing.field(c"roofPlanes");
        let selected = app().sel.get();
        let first = planes.resolve_child(selected);
        if !first.is_null() && planes.find_id(first.id()).same_node(first) {
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            if !joinable_roof(library, drawing, app().level.get(), first) {
                return;
            }
            target = DrawingRow::capture(drawing, c"roofPlanes", selected);
            if target.is_none() {
                return;
            }
            options.edit().set_text(c"first", first.id());
            options.edit().set_flag(c"selected", true);
        }
    }
    // Switching tools can send window messages, replace the plan or change a lock.
    unsafe { begin_variant(LINE_TOOL, cmd, Some(options)) };
    let Some(target) = target else { return };
    if app().variant.get() != cmd || app().tool.get() != LINE_TOOL || selection_count() != 0 {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    let first = drawing.field(c"roofPlanes").at(index);
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if joinable_roof(library, drawing, app().level.get(), first) {
        unsafe {
            select_one(first.as_ptr().cast_mut());
            status();
            redraw();
        }
    }
}

unsafe fn confirm_roof_change(deleting: bool) -> bool {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    let (message, title, flags) = if deleting {
        (
            wide_ptr!(
                "Delete automatic and manually drawn roof planes and their dormers and skylights?"
            ),
            wide_ptr!("Delete Roof Planes"),
            4 | 48 | 256,
        )
    } else {
        (
            wide_ptr!("Turn off automatic rebuilding to draw roof planes manually?"),
            wide_ptr!("Roof Plane"),
            4 | 32,
        )
    };
    let answer = unsafe { native_prompt(app().main.get(), message, title, flags) };
    answer == 6 && unsafe { mark.current() }
}

#[no_mangle]
pub unsafe extern "C" fn roof_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    match cmd {
        ROOF => {
            unsafe { build_options() };
        }
        REBUILD_ROOF => {
            unsafe { generate_now(null_mut()) };
        }
        AUTO_ROOF => {
            let mut settings = unsafe { PlanEdit::from_raw(plan()) }.into_field(c"settings");
            let automatic = settings.view().flag(c"autoRoof");
            settings.set_flag(c"autoRoof", !automatic);
            app().clear_selection();
            unsafe { changed(true) };
        }
        DELETE_ROOF => {
            if !unsafe { editable_roof(true) }.is_null() && unsafe { confirm_roof_change(true) } {
                app().clear_selection();
                let (library, drawing) = unsafe {
                    (
                        PlanRef::from_raw(scene_library().data),
                        PlanEdit::from_raw(plan()),
                    )
                };
                delete_roof_rows(library, drawing);
                unsafe { changed(true) };
            }
        }
        EDIT_ROOFS => {
            let plane = unsafe { editable_roof(false) };
            if !plane.is_null() {
                unsafe { plane_property(plane, true) };
            }
        }
        NEW_ROOF_OPTIONS | RESET_ROOF_OPTIONS => {
            unsafe { edit_roof_preset(cmd == RESET_ROOF_OPTIONS) };
        }
        DORMER_DEFAULTS => {
            unsafe { plan_defaults(wide_ptr!("Dormer")) };
        }
        ROOF_PLANE | GABLE_LINE => {
            if cmd == ROOF_PLANE
                && unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .flag(c"autoRoof")
            {
                let Some(mark) = DrawingMark::capture() else {
                    return true;
                };
                if !unsafe { confirm_roof_change(false) } {
                    return true;
                }
                unsafe { PlanEdit::from_raw(plan()) }
                    .field(c"settings")
                    .set_flag(c"autoRoof", false);
                unsafe { changed(true) };
                if !mark.same_drawing() {
                    return true;
                }
            }
            unsafe { begin_variant(LINE_TOOL, cmd, Some(json::Owned::empty_object())) };
        }
        ROOF_JOIN_TOOL | JOIN_ROOFS => unsafe { begin_join(cmd) },
        SKY_LIGHT | ROOF_HOLE | DORMER | FLOAT_DORMER => {
            unsafe { begin_variant(RECT_TOOL, cmd, None) };
        }
        GABLE_WINDOW | REMOVE_GABLE => {
            if unsafe { gable_openings(cmd == REMOVE_GABLE) } {
                unsafe { changed(true) };
            } else {
                unsafe { notice(wide_ptr!("Select a door or window on an exterior wall.")) };
            }
        }
        GABLE_WALLS | HIP_WALLS => {
            if unsafe { set_gable_run(cmd == GABLE_WALLS) } {
                unsafe { changed(true) };
            } else {
                unsafe { notice(wide_ptr!("Select one or more exterior walls.")) };
            }
        }
        _ => return false,
    }
    true
}

/// # Safety
/// Native callers lend readable settings, a plane and a terminated key.
#[no_mangle]
pub unsafe extern "C" fn roof_option(s: *mut Json, r: *mut Json, key: *mut i8) -> bool {
    if key.is_null() {
        return false;
    }
    unsafe {
        roof_feature(
            PlanRef::from_raw(s),
            PlanRef::from_raw(r),
            std::ffi::CStr::from_ptr(key),
        )
    }
}

pub(crate) fn roof_feature(
    settings: PlanRef<'_>,
    plane: PlanRef<'_>,
    key: &std::ffi::CStr,
) -> bool {
    let Some((&first, rest)) = key.to_bytes().split_first() else {
        return false;
    };
    let mut storage = [0u8; 64];
    let global = if key == c"gutters" {
        key
    } else {
        // Preserve the original 63-byte limit and first-byte conversion.
        storage[..4].copy_from_slice(b"roof");
        storage[4] = first.wrapping_sub(b'a' - b'A');
        let n = rest.len().min(storage.len() - 6);
        storage[5..5 + n].copy_from_slice(&rest[..n]);
        std::ffi::CStr::from_bytes_until_nul(&storage).unwrap_or(c"")
    };
    let default = matches!(key.to_bytes(), b"ridgeCaps" | b"gutters");
    plane
        .field(c"options")
        .option(key, settings.option(global, default))
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum RoofBoundary {
    #[default]
    Eave = EDGE_EAVE,
    Rake = EDGE_RAKE,
    Top = EDGE_TOP,
    Ridge = EDGE_RIDGE,
    Hip = EDGE_HIP,
    Valley = EDGE_VALLEY,
    Break = EDGE_BREAK,
    Wall = EDGE_WALL,
}
impl RoofBoundary {
    pub(crate) fn perimeter(self) -> bool {
        matches!(self, Self::Eave | Self::Rake | Self::Top)
    }
}

/// The adjacent planes and wall remain borrowed from the same drawing.
/// The native export borrows the same nodes for the C caller.
#[derive(Copy, Clone, Default)]
pub(crate) struct RoofSegment<'a> {
    pub a: V,
    pub b: V,
    pub out: V,
    pub ma: V,
    pub mb: V,
    pub ha: f64,
    pub hb: f64,
    pub span: f64,
    pub overhang: f64,
    pub plane: PlanRef<'a>,
    pub other: PlanRef<'a>,
    pub wall: PlanRef<'a>,
    pub kind: RoofBoundary,
    pub gutter: bool,
    pub down_a: bool,
    pub down_b: bool,
}
impl RoofSegment<'_> {
    fn native(self) -> RoofLine {
        RoofLine {
            a: self.a,
            b: self.b,
            out: self.out,
            ma: self.ma,
            mb: self.mb,
            ha: self.ha,
            hb: self.hb,
            span: self.span,
            overhang: self.overhang,
            plane: self.plane.as_ptr().cast_mut(),
            other: self.other.as_ptr().cast_mut(),
            wall: self.wall.as_ptr().cast_mut(),
            kind: self.kind as i32,
            gutter: self.gutter,
            down_a: self.down_a,
            down_b: self.down_b,
        }
    }
}

fn line_position(a: &RoofSegment<'_>, b: &RoofSegment<'_>) -> std::cmp::Ordering {
    let dx = a.a.x.min(a.b.x) - b.a.x.min(b.b.x);
    let dy = a.a.y.min(a.b.y) - b.a.y.min(b.b.y);
    for delta in [dx, dy] {
        if delta.abs() > 0.0 {
            return if delta < 0.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
    }
    std::cmp::Ordering::Equal
}

fn partnered(a: RoofSegment<'_>, b: RoofSegment<'_>) -> bool {
    if a.plane.same_node(b.plane)
        || dot(sub(b.a, a.a), a.out).abs() > 0.05
        || dot(sub(b.b, a.a), a.out).abs() > 0.05
    {
        return false;
    }
    let axis = perp(a.out);
    let x = dot(sub(b.a, a.a), axis);
    let y = dot(sub(b.b, a.a), axis);
    let lo = fmax(0., fmin(x, y));
    let hi = fmin(dist(a.a, a.b), fmax(x, y));
    if hi - lo < 0.9 * fmax(dist(a.a, a.b), dist(b.a, b.b)) {
        return false;
    }
    [lo, hi].into_iter().all(|t| {
        let p = add(a.a, mul(axis, t));
        (roof_elevation(a.plane, p) - roof_elevation(b.plane, p)).abs() < 0.5
    })
}

fn on_another(line: RoofSegment<'_>, planes: PlanRef<'_>) -> bool {
    let mid = center_of(line.a, line.b);
    let height = (line.ha + line.hb) * 0.5;
    planes.children().any(|plane| {
        if plane.same_node(line.plane)
            || !plane.is(c"levelId", line.plane.text(c"levelId"))
            || (roof_elevation(plane, mid) - height).abs() >= 0.75
        {
            return false;
        }
        let ring = plane.field(c"outline");
        (roof_elevation(plane, line.a) - line.ha).abs() < 0.75
            && (roof_elevation(plane, line.b) - line.hb).abs() < 0.75
            && inside_ring(ring, mid)
            && inside_ring(ring, line.a)
            && inside_ring(ring, line.b)
    })
}

fn wall_at_line<'a>(plan: PlanRef<'a>, level: PlanRef<'_>, line: &mut RoofSegment<'a>) {
    let levels = plan.field(c"levels");
    let mid = center_of(line.a, line.b);
    let mut best = 1e30;
    for wall in plan.field(c"walls").children() {
        let axis = unit(wall.direction());
        if wall.is(c"kind", c"divider") || dot(axis, line.out).abs() > 0.05 {
            continue;
        }
        let half = wall.num(c"thickness") * 0.5;
        let delta = sub(mid, wall.point(c"a"));
        let offset = dot(delta, line.out);
        let x = dot(delta, axis);
        if x < -half * 2. || x > length(wall.direction()) + half * 2. {
            continue;
        }
        let base = levels.find_id(wall.text(c"levelId")).num(c"elevation");
        if offset.abs() <= half + 1.5
            && (line.plane.has(c"returnOf")
                || (base < fmax(line.ha, line.hb) - 1.
                    && base + wall_height_at(wall, x) > fmin(line.ha, line.hb) + 1.))
        {
            line.wall = wall;
            line.kind = RoofBoundary::Wall;
            line.overhang = 0.;
            return;
        }
        if wall.is(c"levelId", level.id()) && offset >= -0.1 && offset < best && offset < 1200. {
            best = offset;
            line.wall = wall;
            line.overhang = fmax(0., offset - half);
        }
    }
    if line.wall.is_null() && line.kind == RoofBoundary::Eave {
        line.overhang = fmax(0., dot(sub(mid, line.plane.point(c"baseA")), line.out));
    }
}

fn miter_dir(a: V, b: V) -> V {
    let d: f64 = 1.0f64 + dot(a, b);
    return if d < 0.05f64 {
        b
    } else {
        mul(add(a, b), 1.0f64 / d)
    };
}

/* Link gutter edges end to end, set the mitre at each joint and place the
downspouts. Edges whose eave sits above `low` lose their gutter. */
fn connect_gutters(edges: &mut [RoofSegment<'_>], low: f64) {
    let n = edges.len();
    let mut chain: Vec<usize> = vec![0; 2 * n + 1];
    let mut used: Vec<bool> = vec![false; n];
    for e in edges.iter_mut() {
        e.ma = e.out;
        e.mb = e.out;
        if fmin(e.ha, e.hb) > low {
            e.gutter = false;
        }
    }
    for i in 0..n {
        if !edges[i].gutter || used[i] {
            continue;
        }
        used[i] = true;
        let mut start: usize = n;
        let mut end: usize = n;
        chain[start] = i;
        for k in 0..2 {
            loop {
                let cur = edges[chain[if k != 0 { start } else { end }]];
                let found = (0..n).find(|&j| {
                    let c = &edges[j];
                    c.gutter
                        && !used[j]
                        && (if k != 0 {
                            dist(c.b, cur.a)
                        } else {
                            dist(c.a, cur.b)
                        }) < 0.5f64
                        && fabs((c.ha + c.hb) - cur.ha - cur.hb) < 1.0f64
                });
                let Some(j) = found else {
                    break;
                };
                used[j] = true;
                if k != 0 {
                    start -= 1;
                    chain[start] = j;
                } else {
                    end += 1;
                    chain[end] = j;
                }
            }
        }
        let closed: bool =
            end - start >= 2 && dist(edges[chain[start]].a, edges[chain[end]].b) < 0.5f64;
        let after = |j: usize| chain[if j == end { start } else { j + 1 }];
        let mut corners: i32 = 0;
        for j in start..=end {
            if j == end && !closed {
                break;
            }
            let (a, b) = (chain[j], after(j));
            let value: V = miter_dir(edges[a].out, edges[b].out);
            edges[b].ma = value;
            edges[a].mb = value;
            if cross(edges[a].out, edges[b].out) > 0.5f64 {
                corners += 1;
            }
        }
        if !closed {
            edges[chain[end]].down_b = true;
            edges[chain[start]].down_a = true;
        } else {
            let step: i32 = (corners + 3) / 4;
            let mut index: i32 = 0;
            for j in start..=end {
                let (a, b) = (chain[j], after(j));
                if cross(edges[a].out, edges[b].out) > 0.5f64 && step != 0 {
                    if index % step == 0 {
                        edges[a].down_b = true;
                    }
                    index += 1;
                }
            }
        }
    }
}

const ROOF_LINE_LIMIT: usize = 65_536;

fn roof_capacity(planes: PlanRef<'_>, level: PlanRef<'_>) -> Option<usize> {
    let mut capacity = 0;
    for plane in planes.children().filter(|o| o.is(c"levelId", level.id())) {
        let n = usize::try_from(plane.field(c"outline").count()).ok()?;
        if n > ROOF_LINE_LIMIT - capacity {
            return None;
        }
        if n >= 3 {
            capacity += n;
        }
    }
    Some(capacity)
}

fn plane_segments<'a>(edges: &mut Vec<RoofSegment<'a>>, plane: PlanRef<'a>) {
    let ring = plane.field(c"outline");
    let n = ring.count();
    if n < 3 {
        return;
    }
    let edge = |i| (ring.at(i).xy(), ring.at((i + 1) % n).xy());
    let mut area = 0.;
    for i in 0..n {
        let (a, b) = edge(i);
        area += cross(a, b);
    }
    for i in 0..n {
        let (mut a, mut b) = edge(i);
        if dist(a, b) < 0.01 {
            continue;
        }
        if area < 0. {
            std::mem::swap(&mut a, &mut b);
        }
        let ha = roof_elevation(plane, a);
        let hb = roof_elevation(plane, b);
        edges.push(RoofSegment {
            a,
            b,
            out: perp(unit(sub(a, b))),
            ha,
            hb,
            span: hypot(dist(a, b), ha - hb),
            plane,
            ..RoofSegment::default()
        });
    }
}

fn classify_edge<'a>(plan: PlanRef<'a>, level: PlanRef<'_>, edge: &mut RoofSegment<'a>) {
    use RoofBoundary::*;
    let plane = edge.plane;
    let pitch = plane.num(c"pitch");
    let rise = -dot(plane.point(c"up"), edge.out) * pitch * 0.5;
    let flat = (edge.ha - edge.hb).abs() < 0.25;
    if !edge.other.is_null() {
        let other = dot(edge.other.point(c"up"), edge.out) * edge.other.num(c"pitch") * 0.5;
        edge.kind = if rise < -0.01 && other < -0.01 {
            if flat {
                Ridge
            } else {
                Hip
            }
        } else if rise > 0.01 && other > 0.01 {
            Valley
        } else {
            Break
        };
        return;
    }
    edge.kind = if !flat {
        Rake
    } else if pitch < 0.01 || rise > 0.01 {
        Eave
    } else {
        Top
    };
    wall_at_line(plan, level, edge);
    if edge.kind != Wall && on_another(*edge, plan.field(c"roofPlanes")) {
        edge.kind = Valley;
    }
    edge.gutter = edge.kind == Eave
        && edge.span > 0.5
        && pitch >= 1.
        && !plane.has(c"dormerId")
        && roof_feature(plan.settings(), plane, c"gutters")
        && (!plane.has(c"returnOf") || plane.field(c"options").flag(c"gutters"));
}

pub(crate) fn roof_segments<'a>(plan: PlanRef<'a>, level: PlanRef<'_>) -> Vec<RoofSegment<'a>> {
    let planes = plan.field(c"roofPlanes");
    let Some(cap) = roof_capacity(planes, level) else {
        return Vec::new();
    };
    let mut edges = Vec::new();
    if cap == 0 || edges.try_reserve_exact(cap).is_err() {
        return edges;
    }
    for plane in planes.children().filter(|p| p.is(c"levelId", level.id())) {
        plane_segments(&mut edges, plane);
    }
    crt_sort(&mut edges, |a, b| {
        line_position(a, b).then_with(|| a.plane.id().cmp(b.plane.id()))
    });
    let mut lowest = f64::INFINITY;
    let mut written = 0;
    for i in 0..edges.len() {
        let mut edge = edges[i];
        if edge.plane.is_null() {
            continue;
        }
        for candidate in &mut edges[i + 1..] {
            if candidate.a.x.min(candidate.b.x) > edge.a.x.max(edge.b.x) + 0.05 {
                break;
            }
            if !candidate.plane.is_null() && partnered(edge, *candidate) {
                edge.other = candidate.plane;
                // Consume the matching side once. The write cursor never
                // overtakes the unread portion of the sorted edges.
                candidate.plane = PlanRef::empty();
                break;
            }
        }
        classify_edge(plan, level, &mut edge);
        if edge.gutter {
            lowest = fmin(lowest, fmin(edge.ha, edge.hb));
        }
        edges[written] = edge;
        written += 1;
    }
    edges.truncate(written);
    if lowest.is_finite() {
        let high =
            level.num(c"elevation") + level.num(c"height") + rise_allowance(plan.settings()) + 24.;
        connect_gutters(&mut edges, fmax(lowest + 12., high));
    }
    edges
}

/// # Safety
/// The host lends readable plan and level objects and a writable output
/// slot. It frees the returned array with free. Its plane and wall
/// pointers are borrowed and expire when the drawing changes.
#[no_mangle]
pub unsafe extern "C" fn roof_lines(
    p: *mut Json,
    level: *mut Json,
    out: *mut *mut RoofLine,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let edges = unsafe { roof_segments(PlanRef::from_raw(p), PlanRef::from_raw(level)) };
    let buffer = json::try_crt_map(&edges, |line| line.native());
    // SAFETY: only the CRT copy crosses the ABI, never a Vec allocation.
    unsafe { out.write_unaligned(buffer.unwrap_or(null_mut())) };
    if buffer.is_some() {
        edges.len() as i32
    } else {
        0
    }
}

pub(crate) fn roof_coverage(library: PlanRef<'_>, drawing: PlanRef<'_>, index: i32) -> f64 {
    let levels = drawing.field(c"levels");
    let level = levels.at(index);
    if level.is_null() {
        return 0.;
    }
    let above = if drawing.settings().flag(c"roofIgnoreTopFloor") && index == levels.count() - 2 {
        PlanRef::empty()
    } else {
        levels.at(index + 1)
    };
    let mut all = Boundary::new();
    let mut out = Boundary::new();
    if !footprint_borders(library, drawing, level, false, &mut all)
        || !footprint_borders(library, drawing, above, true, &mut all)
        || !difference(&all, &mut out)
    {
        return 0.;
    }
    let sum = out.edge[..out.n as usize]
        .iter()
        .fold(0., |value, e| value + cross(e.a, e.b));
    fabs(sum) * 0.5
}

/// # Safety
/// The drawing and active scene library must remain readable during this call.
#[no_mangle]
pub unsafe extern "C" fn roof_covered(p: *mut Json, index: i32) -> f64 {
    if p.is_null() || (!editor_available() && !rendering_copy()) {
        return 0.;
    }
    unsafe {
        roof_coverage(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            index,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roof_picking_prefers_closer_corners_and_never_overwrites_on_a_miss() {
        let mut pick = PlanePick::new(v(21.2, 3.), 10.);
        pick.consider(v(0., 0.), v(50., 0.));
        assert_eq!(dist(pick.point.unwrap(), v(21., 0.)), 0.);
        pick.consider(v(25., 8.), v(50., 0.));
        pick.consider(v(0., 3.), v(50., 3.));
        assert_eq!(dist(pick.point.unwrap(), v(25., 8.)), 0.);
        pick.consider(v(21., 3.), v(50., 0.));
        assert_eq!(dist(pick.point.unwrap(), v(21., 3.)), 0.);
        let mut out = v(82., 53.);
        // The test editor has an empty graph. A miss leaves the output intact.
        unsafe {
            assert!(!plane_snap(v(0., 0.), true, &mut out));
            assert!(!plane_snap(v(0., 0.), false, std::ptr::null_mut()));
        }
        assert_eq!(dist(out, v(82., 53.)), 0.);
    }

    #[test]
    fn roof_snap_and_coverage_use_only_walls_still_in_the_drawing() {
        let drawing = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"L"}],"walls":[
            {"levelId":"L","a":{"x":0,"y":0},"b":{"x":100,"y":0},"thickness":6},
            {"levelId":"L","a":{"x":100,"y":0},"b":{"x":100,"y":60},"thickness":6},
            {"levelId":"L","a":{"x":100,"y":60},"b":{"x":0,"y":60},"thickness":6},
            {"levelId":"L","a":{"x":0,"y":60},"b":{"x":0,"y":0},"thickness":6}
            ]}"#,
        )
        .unwrap();
        let lib = PlanRef::empty();
        let faces = DetectedFaces::new(drawing.view(), c"L");
        let graph = FaceView::detected(&faces);
        let edges = plan_borders(lib, drawing.view(), graph, false);
        assert_eq!(edges.len(), 4);
        assert!(plan_borders(lib, lib, graph, false).is_empty());
        let q = v(-2., -2.);
        assert_eq!(
            dist(PlanePick::new(q, 8.).roof(&edges).unwrap(), v(-3., -3.)),
            0.
        );
        assert_eq!(
            dist(PlanePick::new(q, 8.).ceiling(graph).unwrap(), v(3., 3.)),
            0.
        );
        assert_eq!(roof_coverage(lib, drawing.view(), 0), 106. * 66.);
        for i in [i32::MIN, -1, 1, i32::MAX] {
            assert_eq!(roof_coverage(lib, drawing.view(), i), 0.);
        }
    }

    #[test]
    fn roof_edges_keep_owned_coordinates_and_only_borrow_their_floor() {
        let mut house = json::Owned::from_bytes(
            br#"{
          "levels":[{"id":"L1"},{"id":"L2"}],
          "roofPlanes":[
            {"id":"flat","levelId":"L1","outline":[{},{"x":16},{"x":16},{"y":12},{}]},
            {"id":"empty","levelId":"L1","outline":[{},{}]},
            {"id":"upper","levelId":"L2","outline":[{},{"x":10},{"y":4}]}]
        }"#,
        )
        .unwrap();
        let plan = house.view();
        let floor = plan.field(c"levels").at(0);
        let segments = roof_segments(plan, floor);
        assert_eq!(segments.len(), 3);
        assert!(segments
            .iter()
            .all(|e| e.plane.id() == c"flat" && e.other.is_null() && e.kind == RoofBoundary::Eave));
        assert_eq!(segments.iter().map(|e| e.span).sum::<f64>(), 48.);
        let mut output = null_mut();
        // SAFETY: the inputs and output slot stay live through the native
        // call. Only the CRT buffer is owned by this test.
        unsafe {
            assert_eq!(
                roof_lines(
                    plan.as_ptr().cast_mut(),
                    floor.as_ptr().cast_mut(),
                    &mut output
                ),
                3
            );
            assert!(!output.is_null());
            for (i, e) in segments.iter().enumerate() {
                let raw = output.add(i).read();
                assert_eq!(raw.plane, e.plane.as_ptr().cast_mut());
                assert_eq!(raw.span, e.span);
                assert_eq!(raw.kind, EDGE_EAVE);
            }
            free(output.cast());
            assert_eq!(roof_lines(null_mut(), null_mut(), null_mut()), 0);
            assert_eq!(roof_lines(null_mut(), null_mut(), &mut output), 0);
            assert!(output.is_null());
        }
        house
            .edit()
            .replace(c"roofPlanes", json::Owned::empty_array());
        assert!(roof_segments(house.view(), PlanRef::empty()).is_empty());
    }

    #[test]
    fn roof_edge_budget_applies_to_the_combined_outlines() {
        let repeated = "0,".repeat(ROOF_LINE_LIMIT - 4);
        let input = format!(
            r#"[{{"levelId":"A","outline":[{repeated}0]}},{{"levelId":"A","outline":[0,0,0]}},{{"levelId":"B","outline":[0,0,0]}}]"#
        );
        let mut planes = json::Owned::from_bytes(input.as_bytes()).unwrap();
        let level = json::Owned::from_bytes(br#"{"id":"A"}"#).unwrap();
        assert_eq!(
            roof_capacity(planes.view(), level.view()),
            Some(ROOF_LINE_LIMIT)
        );
        planes.edit().at(2).set_text(c"levelId", c"A");
        assert_eq!(roof_capacity(planes.view(), level.view()), None);
    }

    #[test]
    fn feature_keys_preserve_plane_override_and_roof_defaults() {
        let data=json::Owned::from_bytes(br#"{"roofFlushEave":true,"roofRidgeCaps":false,"gutters":false,"options":{"ridgeCaps":true}}"#).unwrap();
        let empty = PlanRef::empty();
        assert!(roof_feature(empty, empty, c"gutters"));
        assert!(roof_feature(empty, empty, c"ridgeCaps"));
        assert!(roof_feature(data.view(), empty, c"flushEave"));
        assert!(!roof_feature(data.view(), empty, c"ridgeCaps"));
        assert!(roof_feature(data.view(), data.view(), c"ridgeCaps"));
        assert!(!roof_feature(data.view(), empty, c"gutters"));
        assert!(!roof_feature(empty, empty, c""));
    }

    fn border(a: (f64, f64), b: (f64, f64), upper: bool) -> Border {
        Border {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            upper,
            ..Default::default()
        }
    }

    fn square(set: &mut Boundary, x0: f64, x1: f64, upper: bool) {
        let p = [(x0, 0.0), (x1, 0.0), (x1, 10.0), (x0, 10.0)];
        for i in 0..4 {
            add_edge(set, border(p[i], p[(i + 1) % 4], upper));
        }
    }

    fn twice_area(set: &Boundary) -> f64 {
        set.edge[..set.n as usize]
            .iter()
            .map(|e| cross(e.a, e.b))
            .sum()
    }

    #[test]
    fn line_cross_handles_parallel_and_nan() {
        let x = line_cross(v(0.0, 0.0), v(1.0, 0.0), v(5.0, -5.0), v(0.0, 1.0));
        assert_eq!(x.map(|p| (p.x, p.y)), Some((5.0, 0.0)));
        assert!(line_cross(v(0.0, 0.0), v(1.0, 0.0), v(0.0, 1.0), v(2.0, 0.0)).is_none());
        assert!(line_cross(v(f64::NAN, 0.0), v(1.0, 0.0), v(5.0, -5.0), v(0.0, 1.0)).is_none());
    }

    #[test]
    fn simplify_drops_duplicates_and_collinear_points() {
        let mut q = [
            v(0.0, 0.0),
            v(5.0, 0.0),
            v(10.0, 0.0),
            v(10.0, 10.0),
            v(10.0, 10.0),
            v(0.0, 10.0),
        ];
        let n = simplify(&mut q, 6);
        assert_eq!(n, 4);
        let got: Vec<(f64, f64)> = q[..4].iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        assert_eq!(simplify(&mut q, 0), 0);
    }

    #[test]
    fn boundary_skips_tiny_edges_and_caps_size() {
        let mut set = Boundary::new();
        add_edge(&mut set, border((0.0, 0.0), (0.0005, 0.0), false));
        assert_eq!(set.n, 0);
        for i in 0..BOUNDARY_LIMIT + 3 {
            add_edge(
                &mut set,
                border((i as f64, 0.0), (i as f64 + 1.0, 0.0), false),
            );
        }
        assert_eq!(set.n as usize, BOUNDARY_LIMIT);
        assert!(set.overflow);
    }

    #[test]
    fn next_loop_follows_shuffled_edges() {
        let mut set = Boundary::new();
        let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        for i in [0usize, 2, 1, 3] {
            add_edge(&mut set, border(p[i], p[(i + 1) % 4], false));
        }
        let mut out = vec![Border::default(); ROOF_EDGES as usize];
        assert_eq!(next_loop(&mut set, 0, &mut out), 4);
        for (i, e) in out[..4].iter().enumerate() {
            assert_eq!((e.a.x, e.a.y), p[i]);
        }
        assert!(set.edge[..4].iter().all(|e| e.used));

        let mut open = Boundary::new();
        add_edge(&mut open, border(p[0], p[1], false));
        add_edge(&mut open, border(p[1], p[2], false));
        assert_eq!(next_loop(&mut open, 0, &mut out), -1);
        let mut short = Boundary::new();
        square(&mut short, 0.0, 10.0, false);
        assert_eq!(next_loop(&mut short, 0, &mut out[..2]), -1);
    }

    #[test]
    fn difference_removes_area_under_upper_story() {
        let mut all = Boundary::new();
        square(&mut all, 0.0, 10.0, false);
        let mut result = Boundary::new();
        assert!(difference(&all, &mut result));
        assert_eq!(result.n, 4);
        assert!((twice_area(&result) - 200.0).abs() < 1e-9);

        square(&mut all, 5.0, 10.0, true);
        let mut result = Boundary::new();
        assert!(difference(&all, &mut result));
        assert_eq!(result.n, 4);
        assert!((twice_area(&result) - 100.0).abs() < 1e-9);
        assert!(region_inside(&all, v(2.0, 5.0)));
        assert!(!region_inside(&all, v(7.0, 5.0)));

        all.overflow = true;
        assert!(!difference(&all, &mut Boundary::new()));
    }

    #[test]
    fn clean_loop_merges_collinear_borders() {
        let mut ring = vec![
            border((0.0, 0.0), (4.0, 0.0), false),
            border((4.0, 0.0), (10.0, 0.0), false),
            border((10.0, 0.0), (10.0, 10.0), false),
            border((10.0, 10.0), (0.0, 10.0), false),
            border((0.0, 10.0), (0.0, 0.0), false),
        ];
        let n = unsafe { clean_loop(&mut ring, 5, null_mut()) };
        assert_eq!(n, 4);
        assert_eq!((ring[0].a.x, ring[0].b.x), (0.0, 10.0));
        assert_eq!((ring[3].a.y, ring[3].b.y), (10.0, 0.0));
    }

    /* Repeatable pseudo-random numbers in 0..1. */
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn below(&mut self, n: usize) -> usize {
            ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
        }
    }

    // Fingerprints of the original roof calculations, including the ordering and
    // exact floating point values from the fixed input sequences below.
    fn record(state: &mut u64, value: u64) {
        *state = (*state ^ value).wrapping_mul(0x100000001b3);
    }

    fn bits(p: V) -> (u64, u64) {
        (p.x.to_bits(), p.y.to_bits())
    }

    fn points(list: &[(f64, f64)]) -> Vec<V> {
        list.iter().map(|&(x, y)| v(x, y)).collect()
    }

    fn tricky_rings() -> Vec<Vec<V>> {
        vec![
            /* Square, L shape, and a thin sliver. */
            points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
            points(&[
                (0.0, 0.0),
                (20.0, 0.0),
                (20.0, 8.0),
                (8.0, 8.0),
                (8.0, 20.0),
                (0.0, 20.0),
            ]),
            points(&[(0.0, 0.0), (100.0, 0.0), (100.0, 0.002), (0.0, 0.002)]),
            /* A repeated corner, a straight-through corner and a spike. */
            points(&[
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ]),
            points(&[
                (0.0, 0.0),
                (5.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ]),
            points(&[(0.0, 0.0), (10.0, 0.0), (5.0, 0.0), (5.0, 10.0)]),
            /* Nearly parallel sides, which push the crossing far away. */
            points(&[
                (0.0, 0.0),
                (1000.0, 0.0),
                (2000.0, 0.000001),
                (1000.0, 50.0),
            ]),
            /* Too few points to be a ring. */
            points(&[(3.0, 4.0)]),
            points(&[(0.0, 0.0), (10.0, 0.0)]),
            Vec::new(),
        ]
    }

    #[test]
    fn offset_ring_grows_a_square() {
        let q = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        let got: Vec<(f64, f64)> = offset_ring(&q, &[-2.0; 4])
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(
            got,
            [(-2.0, -2.0), (12.0, -2.0), (12.0, 12.0), (-2.0, 12.0)]
        );
        /* Only the bottom side moves. */
        let got: Vec<(f64, f64)> = offset_ring(&q, &[-3.0, 0.0, 0.0, 0.0])
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(got, [(0.0, -3.0), (10.0, -3.0), (10.0, 10.0), (0.0, 10.0)]);
        assert!(offset_ring(&[], &[]).is_empty());
    }

    #[test]
    fn offset_ring_matches_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(7);
        let mut rings = tricky_rings();
        for _ in 0..200 {
            let n = 3 + dice.below(9);
            rings.push(
                (0..n)
                    .map(|_| {
                        /* Snap to a coarse grid so repeats and straight runs turn up. */
                        v(
                            (dice.next() * 12.0).floor() * 5.0,
                            (dice.next() * 12.0).floor() * 5.0,
                        )
                    })
                    .collect(),
            );
        }
        for q in rings {
            let shift: Vec<f64> = q
                .iter()
                .map(|_| match dice.below(4) {
                    0 => 0.0,
                    1 => -12.0,
                    _ => dice.next() * 40.0 - 30.0,
                })
                .collect();
            let new = offset_ring(&q, &shift);
            for v in &new {
                record(&mut stamp, v.x.to_bits());
                record(&mut stamp, v.y.to_bits());
            }
        }
        assert_eq!(stamp, 0x3a4f8b35c4711065);
    }

    fn eave(a: (f64, f64), b: (f64, f64), overhang: f64, fixed: bool) -> RoofEdge {
        RoofEdge {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            overhang,
            fixed,
            ..Default::default()
        }
    }

    #[test]
    fn face_shifts_use_eave_and_fixed_edges() {
        /* Square house: sloped front eave, fixed (gable) right side. */
        let edges = [
            eave((0.0, 0.0), (10.0, 0.0), 2.0, false),
            eave((10.0, 0.0), (10.0, 10.0), 1.5, true),
            eave((10.0, 10.0), (0.0, 10.0), 2.0, false),
            eave((0.0, 10.0), (0.0, 0.0), 0.0, true),
        ];
        let face = RoofFace {
            normal: v(0.0, 1.0),
            pitch: 6.0,
            offset: 0.0,
            start: 0.0,
            edge: 0,
            stage: 0,
        };
        let q = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
        let shift = face_shifts(&face, &edges[0], &q, &edges);
        /* Eave out by 2, gable side out by 1.5, ridge and the zero-overhang side stay. */
        assert_eq!(shift, [-2.0, -1.5, 0.0, 0.0]);
        let ring = offset_ring(&q, &shift);
        let got: Vec<(f64, f64)> = ring.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, -2.0), (11.5, -2.0), (11.5, 5.0), (0.0, 5.0)]);
        /* An upper stage ignores the eave rule. */
        let upper = RoofFace { stage: 1, ..face };
        assert_eq!(
            face_shifts(&upper, &edges[0], &q, &edges),
            [0.0, -1.5, 0.0, 0.0]
        );
        assert!(face_shifts(&face, &edges[0], &[], &edges).is_empty());
    }

    #[test]
    fn face_shifts_match_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(11);
        for round in 0..300 {
            let count = 3 + dice.below(6);
            let grid = |dice: &mut Dice| (dice.next() * 8.0).floor() * 5.0;
            let edges: Vec<RoofEdge> = (0..count)
                .map(|_| {
                    let a = (grid(&mut dice), grid(&mut dice));
                    let b = (grid(&mut dice), grid(&mut dice));
                    eave(a, b, dice.next() * 4.0 - 1.0, dice.below(2) == 0)
                })
                .collect();
            let e = edges[dice.below(count)];
            let along = unit(sub(e.b, e.a));
            let face = RoofFace {
                normal: perp(along),
                pitch: 6.0,
                offset: dot(e.a, perp(along)),
                start: 0.0,
                edge: 0,
                stage: (round % 3 == 0) as i32,
            };
            /* Mix face corners on edge lines with stray ones. */
            let n = 3 + dice.below(6);
            let q: Vec<V> = (0..n)
                .map(|_| {
                    let t = edges[dice.below(count)];
                    match dice.below(3) {
                        0 => t.a,
                        1 => t.b,
                        _ => v(grid(&mut dice), grid(&mut dice)),
                    }
                })
                .collect();
            let new = face_shifts(&face, &e, &q, &edges);
            for v in &new {
                record(&mut stamp, v.to_bits());
            }
        }
        assert_eq!(stamp, 0xd07ca3d9e9ab204d);
    }

    #[test]
    fn flat_rings_split_outline_and_holes() {
        let mut edges = Vec::new();
        for (base, size) in [(0, 4), (4, 3)] {
            for t in 0..size {
                let mut e = eave((t as f64, base as f64), (0.0, 0.0), 1.0 + t as f64, false);
                e.next = if t + 1 == size { base } else { base + t + 1 };
                edges.push(e);
            }
        }
        let rings = flat_rings(&edges);
        assert_eq!(rings.len(), 2);
        assert_eq!((rings[0].0, rings[0].1.len()), (0, 4));
        assert_eq!((rings[1].0, rings[1].1.len()), (4, 3));
        assert_eq!(rings[0].2, [-1.0, -2.0, -3.0, -4.0]);
        assert_eq!((rings[1].1[2].x, rings[1].1[2].y), (2.0, 4.0));
        /* A ring that never closes runs to the end instead of off it. */
        edges[6].next = 99;
        assert_eq!(flat_rings(&edges)[1].1.len(), 3);
        assert!(flat_rings(&[]).is_empty());
    }

    #[test]
    fn primary_plane_finds_roots_and_shortens_paths() {
        let mut groups = vec![0, 0, 1, 2, 4];
        assert_eq!(primary_plane(&mut groups, 3), 0);
        assert_eq!(primary_plane(&mut groups, 4), 4);
        assert_eq!(groups, [0, 0, 1, 1, 4]);
    }

    fn square_seams(x0: f64, owner: i32) -> Vec<Seam> {
        let p = [(x0, 0.0), (x0 + 10.0, 0.0), (x0 + 10.0, 10.0), (x0, 10.0)];
        (0..4)
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % 4]);
                seam_of(v(a.0, a.1), v(b.0, b.1), owner)
            })
            .collect()
    }

    #[test]
    fn shared_sides_sort_together_and_merge() {
        /* Two squares side by side; the second is off by less than the seam grid. */
        let mut edges = square_seams(0.0, 0);
        edges.extend(square_seams(10.001, 1));
        sort_seams(&mut edges);
        let mut shared = 0;
        let mut i = 0;
        while i < edges.len() {
            let j = seam_run_end(&edges, i);
            if j - i == 2 {
                assert_ne!(edges[i].reverse, edges[i + 1].reverse);
                assert_ne!(edges[i].owner, edges[i + 1].owner);
                edges[i].internal = true;
                edges[i + 1].internal = true;
                shared += 1;
            } else {
                assert_eq!(j - i, 1);
            }
            i = j;
        }
        assert_eq!(shared, 1);
        for edge in edges.iter_mut() {
            edge.group = 0;
        }
        crt_sort(&mut edges, |a, b| a.group.cmp(&b.group));
        let mut loops = Boundary::new();
        let mut chain = vec![Border::default(); ROOF_EDGES as usize];
        let mut ring = vec![V::default(); ROOF_EDGES as usize];
        let size = merged_outline(&edges, &mut loops, &mut chain, &mut ring).unwrap();
        /* The two straight-through corners on the shared side are gone. */
        assert_eq!(size, 4);
        assert!((outline_area(&ring[..size]) - 200.0).abs() < 0.05);

        /* Nothing shared: no merge. A gap in the outline: no merge either. */
        let apart = square_seams(0.0, 0);
        assert!(merged_outline(&apart, &mut loops, &mut chain, &mut ring).is_none());
        let open: Vec<Seam> = edges
            .iter()
            .filter(|e| e.internal || e.a.y != 0.0 || e.b.y != 0.0)
            .copied()
            .collect();
        assert!(merged_outline(&open, &mut loops, &mut chain, &mut ring).is_none());
    }

    #[test]
    fn nest_rings_picks_smallest_holder() {
        let mut ordered = Vec::new();
        let mut rings = Vec::new();
        let mut add = |lo: f64, hi: f64, hole: bool| {
            let mut p = vec![(lo, lo), (hi, lo), (hi, hi), (lo, hi)];
            if hole {
                p.reverse();
            }
            rings.push(RegionRing {
                start: ordered.len() as i32,
                n: 4,
                parent: -1,
                area: (hi - lo) * (hi - lo) * if hole { -1.0 } else { 1.0 },
            });
            for i in 0..4 {
                ordered.push(border(p[i], p[(i + 1) % 4], false));
            }
        };
        add(0.0, 100.0, false);
        add(40.0, 60.0, true);
        add(30.0, 70.0, false);
        add(200.0, 210.0, true);
        let mut q = vec![V::default(); ROOF_EDGES as usize];
        nest_rings(&mut rings, &ordered, &mut q);
        let parents: Vec<i32> = rings.iter().map(|r| r.parent).collect();
        assert_eq!(parents, [-1, 2, -1, -1]);
    }

    #[test]
    fn slide_side_moves_nearest_side_only() {
        let square = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        let mut q = square.clone();
        /* Pull the right side out to x = 15. */
        assert!(slide_side(&mut q, v(11.0, 5.0), v(15.0, 0.0), v(0.0, 1.0)));
        let got: Vec<(f64, f64)> = q.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, 0.0), (15.0, 0.0), (15.0, 10.0), (0.0, 10.0)]);
        /* A skewed target line still follows the neighbouring sides. */
        let mut q = square.clone();
        assert!(slide_side(&mut q, v(11.0, 5.0), v(12.0, 0.0), v(1.0, 5.0)));
        assert_eq!((q[1].x, q[1].y, q[2].x, q[2].y), (12.0, 0.0, 14.0, 10.0));
        /* Parallel to the neighbours, past the far side, or far too big. */
        let mut q = square.clone();
        assert!(!slide_side(&mut q, v(11.0, 5.0), v(15.0, 0.0), v(1.0, 0.0)));
        let mut q = square.clone();
        assert!(!slide_side(&mut q, v(11.0, 5.0), v(-5.0, 0.0), v(0.0, 1.0)));
        let mut q = square.clone();
        assert!(!slide_side(
            &mut q,
            v(11.0, 5.0),
            v(900.0, 0.0),
            v(0.0, 1.0)
        ));
        /* On a triangle both ends slide toward the opposite corner. */
        let mut q = points(&[(0.0, 0.0), (20.0, 0.0), (10.0, 10.0)]);
        assert!(slide_side(&mut q, v(10.0, -1.0), v(0.0, 4.0), v(1.0, 0.0)));
        assert_eq!((q[0].x, q[0].y, q[1].x, q[1].y), (4.0, 4.0, 16.0, 4.0));
    }

    fn gutter(a: (f64, f64), b: (f64, f64), height: f64) -> RoofSegment<'static> {
        let (a, b) = (v(a.0, a.1), v(b.0, b.1));
        RoofSegment {
            a,
            b,
            out: mul(perp(unit(sub(b, a))), -1.),
            ha: height,
            hb: height,
            gutter: true,
            ..Default::default()
        }
    }

    fn loop_of(p: &[(f64, f64)], height: f64) -> Vec<RoofSegment<'static>> {
        (0..p.len())
            .map(|i| gutter(p[i], p[(i + 1) % p.len()], height))
            .collect()
    }

    #[test]
    fn gutters_mitre_corners_and_place_downspouts() {
        let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut lines = loop_of(&p, 100.0);
        connect_gutters(&mut lines, 112.0);
        for (i, line) in lines.iter().enumerate() {
            /* Each end points along the corner bisector, away from the house. */
            let before = lines[(i + 3) % 4].out;
            let after = lines[(i + 1) % 4].out;
            assert_eq!(bits(line.ma), bits(add(before, line.out)));
            assert_eq!(bits(line.mb), bits(add(line.out, after)));
            assert!(line.gutter && line.down_b && !line.down_a);
        }

        /* An open run gets a downspout at each free end and square end cuts. */
        let mut open = loop_of(&p, 100.0);
        open.remove(3);
        open.swap(0, 2);
        connect_gutters(&mut open, 112.0);
        assert!(open[2].down_a && !open[2].down_b);
        assert!(open[0].down_b && !open[0].down_a);
        assert!(!open[1].down_a && !open[1].down_b);
        assert_eq!(bits(open[2].ma), bits(open[2].out));
        assert_eq!(bits(open[0].mb), bits(open[0].out));

        /* Eaves above the limit lose their gutter and do not join the run. */
        let mut mixed = loop_of(&p, 100.0);
        mixed[1].ha = 300.0;
        mixed[1].hb = 300.0;
        connect_gutters(&mut mixed, 112.0);
        assert!(!mixed[1].gutter && !mixed[1].down_a && !mixed[1].down_b);
        assert!(mixed[2].down_a && mixed[0].down_b);
        connect_gutters(&mut [], 0.0);
    }

    #[test]
    fn gutters_match_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(23);
        for _ in 0..200 {
            let mut lines = Vec::new();
            for _ in 0..1 + dice.below(4) {
                /* Rectangles and L shapes at a few shared heights and spots. */
                let x = (dice.below(3) * 30) as f64;
                let y = (dice.below(2) * 30) as f64;
                let w = 10.0 + (dice.below(3) * 10) as f64;
                let height = 100.0 + (dice.below(3) as f64) * 0.4;
                let mut p = vec![(x, y), (x + w, y), (x + w, y + 20.0), (x, y + 20.0)];
                if dice.below(2) == 0 {
                    p.splice(
                        2..3,
                        [(x + w, y + 8.0), (x + 5.0, y + 8.0), (x + 5.0, y + 20.0)],
                    );
                }
                if dice.below(3) == 0 {
                    p.reverse();
                }
                lines.extend(loop_of(&p, height));
            }
            for line in lines.iter_mut() {
                match dice.below(8) {
                    0 => line.gutter = false,
                    1 => line.ha = 200.0,
                    2 => line.hb += 0.7,
                    _ => {}
                }
            }
            for i in (1..lines.len()).rev() {
                lines.swap(i, dice.below(i + 1));
            }
            lines.truncate(lines.len() - dice.below(3).min(lines.len() - 1));
            connect_gutters(&mut lines, 150.0);
            for line in &lines {
                for value in [line.ma.x, line.ma.y, line.mb.x, line.mb.y] {
                    record(&mut stamp, value.to_bits());
                }
                for flag in [line.gutter, line.down_a, line.down_b] {
                    record(&mut stamp, flag as u64);
                }
            }
        }
        assert_eq!(stamp, 0x4512ee3ec1ab7fc4);
    }

    #[test]
    fn joined_gables_use_the_farthest_end_and_keep_opposite_sides_separate() {
        let span = |lo, hi, side| GableSpan {
            wall: null_mut(),
            opening: null_mut(),
            outside: v(0.0, side),
            lo,
            hi,
        };
        let spans = [
            span(0.0, 36.0, 1.0),
            span(2.0, 33.0, 1.0),
            span(42.0, 75.0, 1.0),
            span(55.0, 80.0, -1.0),
            span(86.1, 110.0, -1.0),
        ];
        let (joined, n) = joined_openings(&spans).unwrap();
        assert_eq!((n, joined.lo, joined.hi), (3, 0.0, 75.0));
        assert_eq!(joined_openings(&spans[n..]).unwrap().1, 1);
        assert!(joined_openings(&[]).is_none());
    }
}
