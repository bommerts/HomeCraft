use crate::*;
use std::{ffi::CString, rc::Rc};

fn gate_here(gates: PlanRef<'_>, s: f64, tol: f64) -> bool {
    gates
        .children()
        .any(|gate| (gate.num(c"s") - s).abs() < gate.num(c"width") * 0.5 - tol)
}

fn fence_posts(
    pts: PlanRef<'_>,
    closed: bool,
    gates: PlanRef<'_>,
    len: f64,
    spacing: f64,
) -> Option<Vec<FencePost>> {
    let count = pts.count() as usize;
    let budget = (len / spacing).ceil() + count as f64 + gates.count() as f64 * 2. + 3.;
    if !budget.is_finite() || budget > 8192. {
        return None;
    }
    let point = |i: usize| pts.at(i as i32).xy();
    let mut stops = Vec::with_capacity(budget as usize);
    let mut s = 0.;
    for i in 1..count + usize::from(closed) {
        let d = dist(point(i - 1), point(i % count));
        let pieces = (d / spacing - 1e-6).ceil().max(1.0) as usize;
        if pieces > 8192 - stops.len() {
            return None;
        }
        for j in 0..pieces {
            stops.push(FencePost {
                s: s + d * j as f64 / pieces as f64,
                end: j == 0,
                ..Default::default()
            });
        }
        s += d;
    }
    stops.push(FencePost {
        s: len,
        end: true,
        ..Default::default()
    });
    for gate in gates.children() {
        let half = gate.num(c"width") * 0.5;
        for q in [gate.num(c"s") - half, gate.num(c"s") + half] {
            if (0.0..=len).contains(&q) {
                stops.push(FencePost {
                    s: q,
                    end: true,
                    ..Default::default()
                });
            }
        }
    }
    crt_sort(&mut stops, |a, b| compare_measure(a.s, b.s));
    stops.retain(|a| !gate_here(gates, a.s, 0.5));
    stops.dedup_by(|next, prev| {
        if next.s - prev.s < 0.5 {
            prev.end |= next.end;
            true
        } else {
            false
        }
    });
    let mut used = 0;
    for i in 0..stops.len() {
        let mut a = stops[i];
        if !a.end
            && ((i > 0 && stops[i - 1].end && a.s - stops[i - 1].s < 12.)
                || (i + 1 < stops.len() && stops[i + 1].end && stops[i + 1].s - a.s < 12.))
        {
            continue;
        }
        if closed && i + 1 == stops.len() && a.s >= len - 0.5 && stops[0].s < 0.5 {
            continue;
        }
        (a.p, a.dir) = crate::terrain::path_at(count, closed, a.s, point);
        stops[used] = a;
        used += 1;
    }
    stops.truncate(used);
    for i in 0..stops.len() {
        let next = stops.get(i + 1).map_or(len, |p| p.s);
        stops[i].gate = gate_here(gates, (stops[i].s + next) * 0.5, 0.);
    }
    Some(stops)
}

#[derive(Default)]
pub(crate) struct FencePath {
    pub(crate) posts: Vec<FencePost>,
    pub(crate) length: f64,
    pub(crate) closed: bool,
    pub(crate) limited: bool,
}

impl FencePath {
    pub(crate) fn new(item: PlanRef<'_>) -> Self {
        let pts = item.field(c"pts");
        let closed = item.flag(c"closed") && pts.count() > 2;
        let length = SitePath::Saved(pts).length(closed);
        let mut path = Self {
            length,
            closed,
            ..Self::default()
        };
        if length >= 1. && pts.count() >= 2 {
            let spacing = item.number(c"postSpacing", 96.).max(12.);
            if let Some(posts) = fence_posts(pts, closed, item.field(c"gates"), length, spacing) {
                path.posts = posts;
            } else {
                path.limited = true;
            }
        }
        path
    }

    pub(crate) fn segments(&self) -> impl Iterator<Item = (&FencePost, &FencePost)> {
        let next = self
            .posts
            .iter()
            .skip(1)
            .chain(self.posts.first().filter(|_| self.closed));
        self.posts.iter().zip(next)
    }
}

/// # Safety
/// The optional record owns an unreleased native copy from fence_layout.
#[no_mangle]
pub unsafe extern "C" fn free_fence(f: *mut FenceLayout) {
    if let Some(layout) = unsafe { f.as_mut() } {
        let old = std::mem::take(layout);
        unsafe { free(old.post.cast()) };
    }
}

/// # Safety
/// Supply a readable fence. Release the returned layout with free_fence.
#[no_mangle]
pub unsafe extern "C" fn fence_layout(o: *mut Json) -> FenceLayout {
    let path = FencePath::new(unsafe { PlanRef::from_raw(o) });
    let mut layout = FenceLayout {
        length: path.length,
        closed: path.closed,
        limited: path.limited,
        ..Default::default()
    };
    if !path.posts.is_empty() {
        // SAFETY: fence_posts limits the number of posts and the new CRT
        // block is exactly large enough for the initialized slice.
        unsafe {
            layout.post = resize(null_mut(), std::mem::size_of_val(path.posts.as_slice())).cast();
            std::ptr::copy_nonoverlapping(path.posts.as_ptr(), layout.post, path.posts.len());
        }
        layout.n = path.posts.len() as i32;
    }
    layout
}

fn xyz0(p: V, z: f64) -> V3 {
    return V3 {
        x: p.x,
        y: z,
        z: p.y,
    };
}

unsafe fn graded_bar(
    s: *mut Scene,
    a: V,
    b: V,
    w: f64,
    lo0: f64,
    hi0: f64,
    lo1: f64,
    hi1: f64,
    rgb: u32,
) {
    if dist(a, b) < 0.001f64 || w <= 0.0f64 {
        return;
    }
    let off: V = mul(perp(unit(sub(b, a))), w * 0.5f64);
    let mut q: [V; 4] = [add(a, off), add(b, off), sub(b, off), sub(a, off)];
    let mut top: [V3; 4] = [V3::default(); 4];
    let mut base: [V3; 4] = [V3::default(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let end: bool = i == 1 || i == 2;
                top[i as usize] = xyz0(q[i as usize], if (end as i32) != 0 { hi1 } else { hi0 });
                base[i as usize] = xyz0(q[i as usize], if (end as i32) != 0 { lo1 } else { lo0 });
            }
            i += 1;
        }
    }
    model_quad(s, top[0], top[1], top[2], top[3], rgb);
    model_quad(s, base[3], base[2], base[1], base[0], rgb);
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let j: i32 = (i + 1) % 4;
                model_quad(
                    s,
                    base[i as usize],
                    base[j as usize],
                    top[j as usize],
                    top[i as usize],
                    rgb,
                );
            }
            i += 1;
        }
    }
}

unsafe fn ground(s: *mut Scene, q: V) -> f64 {
    return landscape_height(
        (*s).ground,
        q,
        number(
            settings((*s).plan),
            c"grade".as_ptr().cast_mut(),
            grade_height((*s).plan),
        ),
    );
}

unsafe fn fence_model(s: *mut Scene, o: *mut Json) {
    let mut f: FenceLayout = fence_layout(o);
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    let iron: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"wrought-iron".as_ptr().cast_mut(),
    );
    let chain: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"chain-link".as_ptr().cast_mut(),
    );
    let split: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"split-rail".as_ptr().cast_mut(),
    );
    let horizontal: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"horizontal".as_ptr().cast_mut(),
    );
    let picket: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"picket".as_ptr().cast_mut(),
    );
    let finish: *mut i8 = if (iron as i32) != 0 {
        c"metal-black".as_ptr().cast_mut()
    } else {
        (if (chain as i32) != 0 {
            c"metal-galvanized".as_ptr().cast_mut()
        } else {
            (if (picket as i32) != 0 {
                c"paint-white".as_ptr().cast_mut()
            } else {
                c"wood-cedar".as_ptr().cast_mut()
            })
        })
    };
    let base: u32 = (if (iron as i32) != 0 {
        2434088
    } else {
        (if (chain as i32) != 0 {
            9738138
        } else {
            (if (picket as i32) != 0 {
                16776950
            } else {
                11897184
            })
        })
    }) as u32;
    let posts: u32 = surface_finish(s, o, c"posts".as_ptr().cast_mut(), finish, base);
    let rails: u32 = surface_finish(s, o, c"rails".as_ptr().cast_mut(), finish, base);
    let boards: u32 = surface_finish(s, o, c"boards".as_ptr().cast_mut(), finish, base);
    let mut budget: i32 = 50000;
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.n {
            {
                let post: FencePost = *f.post.offset(i as isize);
                let a: V = post.p;
                let z: f64 = ground(s, a);
                let cap: f64 = z + h + ((if (split as i32) != 0 { 6 } else { 3 }) as f64);
                if chain {
                    cylinder_model(
                        s,
                        xyz0(a, z - 3.0f64),
                        xyz0(a, cap),
                        1.25f64,
                        1.25f64,
                        8,
                        posts,
                    );
                } else {
                    let mut q: [V; 4] = [V::default(); 4];
                    let width: f64 = (if (iron as i32) != 0 {
                        2
                    } else {
                        (if (split as i32) != 0 { 5 } else { 4 })
                    }) as f64;
                    footprint(
                        a,
                        atan2(post.dir.y, post.dir.x),
                        width,
                        width,
                        &raw mut q as *mut V,
                    );
                    model_block(s, &raw mut q as *mut V, z - 3.0f64, cap, posts);
                    if !split {
                        footprint(
                            a,
                            atan2(post.dir.y, post.dir.x),
                            width + 1.0f64,
                            width + 1.0f64,
                            &raw mut q as *mut V,
                        );
                        model_block(s, &raw mut q as *mut V, cap, cap + 1.0f64, posts);
                    }
                }
                if !f.closed && i + 1 == f.n {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: V = (*f.post.offset(((i + 1) % f.n) as isize)).p;
                let u: V = unit(sub(b, a));
                let length0: f64 = dist(a, b);
                if length0 < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z1: f64 = ground(s, b);
                let rails0: i32 = if (split as i32) != 0 { 3 } else { 2 };
                {
                    let mut j: i32 = 0;
                    while j < rails0 {
                        {
                            let y: f64 = if (split as i32) != 0 {
                                ((h * ((j + 1) as f64)) / 3.0f64)
                            } else {
                                (if j != 0 {
                                    (h - ((if (chain as i32) != 0 { 0 } else { 7 }) as f64))
                                } else {
                                    7.0f64
                                })
                            };
                            if chain {
                                cylinder_model(
                                    s,
                                    xyz0(a, z + y),
                                    xyz0(b, z1 + y),
                                    0.7f64,
                                    0.7f64,
                                    8,
                                    rails,
                                );
                            } else {
                                graded_bar(
                                    s,
                                    a,
                                    b,
                                    if (iron as i32) != 0 {
                                        1.5f64
                                    } else {
                                        ((if (split as i32) != 0 { 3 } else { 2 }) as f64)
                                    },
                                    (z + y) - 1.5f64,
                                    z + y + 1.5f64,
                                    (z1 + y) - 1.5f64,
                                    z1 + y + 1.5f64,
                                    rails,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                if post.gate {
                    graded_bar(
                        s,
                        a,
                        b,
                        2.0f64,
                        z + 6.0f64,
                        z + 9.0f64,
                        (z1 + h) - 10.0f64,
                        (z1 + h) - 7.0f64,
                        rails,
                    );
                }
                if ((split as i32) != 0 || budget <= 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if horizontal {
                    let n: i32 = clamp(round(h / 6.0f64), 1.0f64, 100.0f64) as i32;
                    {
                        let mut j: i32 = 0;
                        while j < n && budget > 0 {
                            {
                                let bottom: f64 = 2.0f64 + ((h - 2.0f64) * (j as f64)) / (n as f64);
                                let top: f64 = (bottom + (h - 2.0f64) / (n as f64)) - 0.45f64;
                                graded_bar(
                                    s,
                                    a,
                                    b,
                                    1.0f64,
                                    z + bottom,
                                    z + top,
                                    z1 + bottom,
                                    z1 + top,
                                    boards,
                                );
                            }
                            {
                                j += 1;
                                budget -= 1
                            };
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pitch: f64 = if (chain as i32) != 0 {
                    4.0f64
                } else {
                    (if (iron as i32) != 0 {
                        5.0f64
                    } else {
                        (if (picket as i32) != 0 { 6.0f64 } else { 5.6f64 })
                    })
                };
                let n: i32 = clamp(round(length0 / pitch), 1.0f64, 512.0f64) as i32;
                if chain {
                    let spacing: f64 = length0 / (n as f64);
                    {
                        let mut k: i32 = -n;
                        while k <= n && budget > 0 {
                            {
                                let mut side: i32 = -1i32;
                                'cycle5: while side <= 1 {
                                    {
                                        let t0: f64 = clamp((k as f64) * spacing, 0.0f64, length0);
                                        let t1: f64 = clamp(
                                            ((k as f64) * spacing + h) - 8.0f64,
                                            0.0f64,
                                            length0,
                                        );
                                        if t1 <= t0 {
                                            {
                                                side += 2;
                                                continue 'cycle5;
                                            }
                                        }
                                        let x0: f64 = if side < 0 { (length0 - t0) } else { t0 };
                                        let x1: f64 = if side < 0 { (length0 - t1) } else { t1 };
                                        let start: V = add(a, mul(u, x0));
                                        let end: V = add(a, mul(u, x1));
                                        let y0: f64 = (z + ((z1 - z) * x0) / length0 + 5.0f64 + t0)
                                            - (k as f64) * spacing;
                                        let y1: f64 = (z + ((z1 - z) * x1) / length0 + 5.0f64 + t1)
                                            - (k as f64) * spacing;
                                        cylinder_model(
                                            s,
                                            xyz0(start, y0),
                                            xyz0(end, y1),
                                            0.085f64,
                                            0.085f64,
                                            4,
                                            boards,
                                        );
                                        budget -= 1;
                                    }
                                    side += 2;
                                }
                            }
                            k += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < n && budget > 0 {
                        {
                            let t: f64 = ((j as f64) + 0.5f64) / (n as f64);
                            let bottom: f64 = z + (z1 - z) * t + 2.0f64;
                            let q: V = add(
                                add(a, mul(sub(b, a), t)),
                                mul(perp(u), if (iron as i32) != 0 { 0.0f64 } else { 1.4f64 }),
                            );
                            let w: f64 = if (iron as i32) != 0 {
                                0.65f64
                            } else {
                                (if (picket as i32) != 0 {
                                    3.5f64
                                } else {
                                    (length0 / (n as f64) - 0.12f64)
                                })
                            };
                            if w <= 0.0f64 {
                                {
                                    {
                                        j += 1;
                                        budget -= 1
                                    };
                                    continue 'cycle6;
                                }
                            }
                            let arm: V = mul(u, w * 0.5f64);
                            bar_model(
                                s,
                                sub(q, arm),
                                add(q, arm),
                                if (iron as i32) != 0 { 0.65f64 } else { 0.85f64 },
                                bottom,
                                (bottom + h) - 2.0f64,
                                boards,
                            );
                            if (picket as i32) != 0 || (iron as i32) != 0 {
                                cylinder_model(
                                    s,
                                    xyz0(q, (bottom + h) - 2.0f64),
                                    xyz0(q, bottom + h + 0.75f64),
                                    w * 0.48f64,
                                    0.0f64,
                                    4,
                                    boards,
                                );
                            }
                        }
                        {
                            j += 1;
                            budget -= 1
                        };
                    }
                }
            }
            i += 1;
        }
    }
    free_fence(&raw mut f);
}

unsafe fn wall_heights(field: *mut TerrainField, o: *mut Json, p: V, dir: V, grade: f64) -> Range1 {
    let mut a: f64 = landscape_height(field, p, grade);
    let mut b: f64 = a;
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"retaining".as_ptr().cast_mut(),
    ) {
        let off: V = mul(
            perp(dir),
            num(o, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 8.0f64,
        );
        a = landscape_height(field, add(p, off), grade);
        b = landscape_height(field, sub(p, off), grade);
    }
    return Range1 {
        lo: fmin(a, b) - 6.0f64,
        hi: fmax(a, b) + num(o, c"height".as_ptr().cast_mut()),
    };
}

#[no_mangle]
pub unsafe extern "C" fn terrain_wall(
    scene: *mut Scene,
    field: *mut TerrainField,
    o: *mut Json,
    grade: f64,
) -> f64 {
    let line: *mut Json = site_path(o, false);
    let material: u32 = if !scene.is_null() {
        surface_finish(
            scene,
            o,
            c"surface".as_ptr().cast_mut(),
            text(o, c"material".as_ptr().cast_mut()),
            13025720u32,
        )
    } else {
        0u32
    };
    let mut area: f64 = 0.0f64;
    let total: f64 = site_path_length(line, false);
    let mut start: f64 = 0.0f64;
    let divisions: i32 = clamp(ceil(total / 24.0f64), 1.0f64, 65536.0f64) as i32;
    let mut station: i32 = 1;
    let mut h: Range1 = Range1::default();
    let mut first: bool = true;
    {
        let mut i: i32 = 1;
        'cycle1: while i < count(line) {
            {
                let a: V = xy(at(line, i - 1));
                let b: V = xy(at(line, i));
                let d: V = sub(b, a);
                let u: V = unit(d);
                let end: f64 = start + length(d);
                if end <= start + 1e-09f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if first {
                    h = wall_heights(field, o, a, u, grade);
                }
                first = false;
                let mut last: V = a;
                'cycle2: loop {
                    let s: f64 = (total * (station as f64)) / (divisions as f64);
                    let vertex: bool = station >= divisions || s >= end - 1e-08f64;
                    let next: V = if (vertex as i32) != 0 {
                        b
                    } else {
                        add(a, mul(u, s - start))
                    };
                    let t: Range1 = wall_heights(field, o, next, u, grade);
                    area += dist(last, next) * ((((h.hi - h.lo) + t.hi) - t.lo) * 0.5f64 - 6.0f64);
                    if !scene.is_null() {
                        graded_bar(
                            scene,
                            last,
                            next,
                            num(o, c"thickness".as_ptr().cast_mut()),
                            h.lo,
                            h.hi,
                            t.lo,
                            t.hi,
                            material,
                        );
                    }
                    h = t;
                    last = next;
                    if s <= end + 1e-08f64 && station < divisions {
                        station += 1;
                    }
                    if vertex {
                        break 'cycle2;
                    }
                }
                start = end;
            }
            i += 1;
        }
    }
    drop(line);
    return fmax(0.0f64, area);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Hardscape {
    pub scene: *mut Scene,
    pub o: *mut Json,
    pub grade: f64,
    pub curb: f64,
    pub thickness: f64,
    pub water: f64,
    pub pond: bool,
    pub surface: u32,
    pub side: u32,
}
unsafe fn paved_top(h: *mut Hardscape, p: V) -> f64 {
    return if ((*h).pond as i32) != 0 {
        (*h).water
    } else {
        (paving_height((*(*h).scene).ground, (*h).o, p, (*h).grade) + (*h).curb)
    };
}

unsafe extern "C" fn slab_face(context: *mut c_void, a: V, b: V, c: V) {
    let h: *mut Hardscape = context as *mut Hardscape;
    let s: *mut Scene = (*h).scene;
    let mut pts: [V; 3] = [a, b, c];
    let mut upper: [V3; 3] = [V3::default(); 3];
    let mut lower: [V3; 3] = [V3::default(); 3];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let z: f64 = paved_top(h, pts[i as usize]);
                upper[i as usize] = xyz0(pts[i as usize], z);
                lower[i as usize] = xyz0(pts[i as usize], z - (*h).thickness);
            }
            i += 1;
        }
    }
    (*s).triangle
        .emit((*s).user, upper[0], upper[2], upper[1], (*h).surface);
    if (*h).pond {
        (*s).triangle
            .emit((*s).user, lower[0], lower[2], lower[1], (*h).side);
    } else {
        (*s).triangle
            .emit((*s).user, lower[0], lower[1], lower[2], (*h).side);
    }
}

unsafe fn draped_slab(h: *mut Hardscape, ring: *mut Json) {
    let s: *mut Scene = (*h).scene;
    let mut rings: *mut Json = node(ARRAY);
    push(rings, ring);
    if !(*h).pond && !(*s).ground.is_null() && count((*(*s).ground).perimeter) >= 3 {
        let clip: *mut Json = node(ARRAY);
        push(clip, copy((*(*s).ground).perimeter));
        let cut: *mut Json = shape_boolean(rings, clip, SHAPE_INTERSECTION);
        drop(clip);
        if !cut.is_null() {
            drop(rings);
            rings = cut;
        }
    }
    terrain_triangles((*s).ground, rings, Some(slab_face), h as *mut c_void);
    {
        let mut k: i32 = 0;
        while k < count(rings) {
            {
                let loop_: *mut Json = at(rings, k);
                {
                    let mut i: i32 = 0;
                    while i < count(loop_) {
                        {
                            let start: V = xy(at(loop_, i));
                            let end: V = xy(at(loop_, (i + 1) % count(loop_)));
                            let n: i32 =
                                clamp(ceil(dist(start, end) / 12.0f64), 1.0f64, 512.0f64) as i32;
                            let mut prev: V3 = V3::default();
                            let mut below: V3 = V3::default();
                            {
                                let mut j: i32 = 0;
                                while j <= n {
                                    {
                                        let q: V = add(
                                            start,
                                            mul(sub(end, start), (j as f64) / (n as f64)),
                                        );
                                        let z: f64 = if ((*h).pond as i32) != 0 {
                                            ground(s, q)
                                        } else {
                                            paved_top(h, q)
                                        };
                                        let up: V3 = xyz0(q, z);
                                        let down: V3 = xyz0(
                                            q,
                                            (if ((*h).pond as i32) != 0 {
                                                (*h).water
                                            } else {
                                                z
                                            }) - (*h).thickness,
                                        );
                                        if j != 0 {
                                            model_quad(s, prev, below, down, up, (*h).side);
                                        }
                                        prev = up;
                                        below = down;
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
    drop(rings);
}

unsafe fn paved_model(s: *mut Scene, o: *mut Json) {
    let ring: *mut Json = site_polygon(o);
    let depth: f64 = number(o, c"thickness".as_ptr().cast_mut(), 4.0f64);
    let mut h: Hardscape = Hardscape {
        scene: s,
        o: o,
        grade: number(
            settings((*s).plan),
            c"grade".as_ptr().cast_mut(),
            grade_height((*s).plan),
        ),
        thickness: depth + fmax(0.0f64, number(o, c"raise".as_ptr().cast_mut(), 1.0f64)),
        water: f64::INFINITY,
        pond: is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut()),
        ..Default::default()
    };
    h.surface = surface_finish(
        s,
        o,
        c"surface".as_ptr().cast_mut(),
        text(o, c"material".as_ptr().cast_mut()),
        (if (h.pond as i32) != 0 {
            5872822
        } else {
            12499899
        }) as u32,
    );
    h.side = if (h.pond as i32) != 0 {
        surface_finish(
            s,
            o,
            c"bank".as_ptr().cast_mut(),
            c"dirt".as_ptr().cast_mut(),
            8940618u32,
        )
    } else {
        h.surface
    };
    if h.pond {
        {
            let mut i: i32 = 0;
            while i < count(ring) {
                {
                    let a: V = xy(at(ring, i));
                    let b: V = xy(at(ring, (i + 1) % count(ring)));
                    let n: i32 = clamp(ceil(dist(a, b) / 12.0f64), 1.0f64, 512.0f64) as i32;
                    {
                        let mut k: i32 = 0;
                        while k < n {
                            h.water = fmin(
                                h.water,
                                ground(s, add(a, mul(sub(b, a), (k as f64) / (n as f64)))) - 4.0f64,
                            );
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        h.thickness = fmax(
            6.0f64,
            fabs(number(o, c"raise".as_ptr().cast_mut(), -12i32 as f64)),
        );
    }
    draped_slab(&raw mut h, ring);
    if (flag(o, c"curb".as_ptr().cast_mut()) as i32) != 0
        && (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
    {
        let line: *mut Json = site_path(o, false);
        h.surface = {
            let value = surface_finish(
                s,
                o,
                c"curb".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
                10855840u32,
            );
            h.side = value;
            value
        };
        h.curb = number(o, c"curbHeight".as_ptr().cast_mut(), 6.0f64);
        h.thickness = h.curb + depth;
        let w: f64 = fmin(6.0f64, num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                {
                    let edge: *mut Json = site_offset(
                        line,
                        (num(o, c"width".as_ptr().cast_mut()) - w) * (k as f64) * 0.5f64,
                        false,
                    );
                    let strip: *mut Json = site_offset(edge, w * 0.5f64, false);
                    let outer: *mut Json = site_offset(edge, (-w) * 0.5f64, false);
                    {
                        let mut i: i32 = count(outer) - 1;
                        while i >= 0 {
                            push(strip, copy(at(outer, i)));
                            i -= 1;
                        }
                    }
                    drop(outer);
                    drop(edge);
                    draped_slab(&raw mut h, strip);
                }
                k += 2;
            }
        }
        drop(line);
    }
}

struct Walkway {
    line: Option<CString>,
    raise: f64,
    points: Vec<V>,
    bounds: Bounds,
}

struct SiteSurface {
    field: Option<TerrainOwner>,
    grade: f64,
    below: f64,
    paving: Vec<Walkway>,
}

/// Independent of the source plan. A walk world can keep using the
/// snapshot after the original route or site handle has been released.
#[derive(Clone)]
pub struct WalkSite(Rc<SiteSurface>);

pub(crate) fn finished_grade(plan: PlanRef<'_>) -> f64 {
    plan.settings().number(c"grade", site_grade(plan))
}

impl WalkSite {
    fn new(plan: PlanRef<'_>, field: Option<TerrainOwner>) -> Self {
        const LIMIT: usize = 524288;
        let grade = finished_grade(plan);
        let below = field
            .as_ref()
            .map_or(grade, |f| f.view().bottom(plan.field(c"terrain")));
        let mut remaining = LIMIT;
        let mut paving = Vec::new();
        for item in plan.field(c"paved").children() {
            if remaining < 3 {
                break;
            }
            if item.is(c"kind", c"pond") {
                continue;
            }
            let points = paving_points(item);
            if !(3..=remaining).contains(&points.len()) {
                continue;
            }
            remaining -= points.len();
            paving.push(Walkway {
                line: item.is(c"shape", c"line").then(|| item.id().to_owned()),
                raise: item.number(c"raise", 1.),
                bounds: ring_bounds(&points),
                points,
            });
        }
        Self(Rc::new(SiteSurface {
            field,
            grade,
            below,
            paving,
        }))
    }

    /// # Safety
    /// The drawing and its terrain cache are available for a synchronous
    /// read on the owning thread. No plan pointer enters the snapshot.
    pub(crate) unsafe fn capture(plan: PlanRef<'_>) -> Option<Self> {
        let terrain = plan.field(c"terrain");
        if (terrain.is_null() || terrain.flag(c"cleared")) && plan.field(c"paved").count() == 0 {
            return None;
        }
        let field = unsafe { acquire_terrain(plan) };
        Some(Self::new(plan, field))
    }

    pub(crate) fn height(&self, pos: V, limit: f64) -> f64 {
        let site = &self.0;
        let field = site.field.as_ref().map(TerrainOwner::view);
        let mut best = f64::NEG_INFINITY;
        if let Some(g) = field {
            if !inside_ring(g.perimeter, pos) {
                return if site.below <= limit {
                    site.below
                } else {
                    best
                };
            }
            if g.inside(pos) {
                let surface = g.site_height(pos) - 0.6;
                if surface <= limit {
                    best = surface;
                }
            }
        }
        for path in &site.paving {
            let b = path.bounds;
            if pos.x < b.lo.x
                || pos.x > b.hi.x
                || pos.y < b.lo.y
                || pos.y > b.hi.y
                || !contains(&path.points, pos)
            {
                continue;
            }
            let z = field.map_or(site.grade - 0.6 + path.raise, |g| {
                g.paving(path.line.as_deref(), path.raise, pos)
            });
            if z <= limit && z > best {
                best = z;
            }
        }
        best
    }
}

/// # Safety
/// The plan is readable on its drawing thread. The caller releases this
/// opaque handle once on the same thread with walk_site_free.
#[no_mangle]
pub unsafe extern "C" fn walk_site(p: *mut Json) -> *mut WalkSite {
    if !editor_available() && !rendering_copy() {
        return null_mut();
    }
    unsafe { WalkSite::capture(PlanRef::from_raw(p)) }
        .map_or(null_mut(), |site| Box::into_raw(Box::new(site)))
}

/// # Safety
/// Pass null or a unique handle returned by walk_site on this thread.
#[no_mangle]
pub unsafe extern "C" fn walk_site_free(site: *mut WalkSite) {
    if !site.is_null() {
        unsafe { std::mem::drop(Box::from_raw(site)) };
    }
}

/// # Safety
/// A non-null site must be a live handle returned by walk_site.
#[no_mangle]
pub unsafe extern "C" fn walk_site_height(site: *mut WalkSite, pos: V, limit: f64) -> f64 {
    unsafe { site.as_ref() }.map_or(f64::NEG_INFINITY, |site| site.height(pos, limit))
}

struct WalkRoom {
    bounds: Bounds,
    area: f64,
    points: Vec<V>,
    top: Option<f64>,
}

struct WalkSlab {
    top: f64,
    points: Vec<V>,
    cuts: Vec<Rc<[V]>>,
}

/// Only geometry and scalar heights are retained. Room tags and cutout
/// identities are resolved while the source drawing is still borrowed.
pub(crate) struct WalkLevel {
    pub(crate) elevation: f64,
    pub(crate) low_basement: bool,
    ground: bool,
    rooms: Vec<WalkRoom>,
    slabs: Vec<WalkSlab>,
}

impl WalkLevel {
    pub(crate) fn new(
        library: PlanRef<'_>,
        plan: PlanRef<'_>,
        level: PlanRef<'_>,
        faces: FaceView<'_>,
    ) -> Self {
        let elevation = level.num(c"elevation");
        let tags = plan.field(c"roomTags");
        let rooms = faces
            .rooms()
            .iter()
            .enumerate()
            .map(|(index, room)| {
                let tag = tags.resolve_child(room.tag);
                let top = (!tag.is(c"type", c"open-below"))
                    .then(|| elevation + room_base_offset(library, plan, level, tag));
                WalkRoom {
                    bounds: room.bounds,
                    area: room.area,
                    points: faces.corners(index as i32).to_vec(),
                    top,
                }
            })
            .collect();
        // Neighboring slabs can share the same opening. Copy the ring once
        // and keep the drawing's per-slab limit and cutout order.
        let mut openings = std::collections::HashMap::new();
        let mut slabs = Vec::new();
        for slab in plan.field(c"slabs").children() {
            let pts = slab.field(c"pts");
            if slab.flag(c"hole")
                || !slab.is(c"levelId", level.id())
                || !(3..=8192).contains(&pts.count())
            {
                continue;
            }
            let cuts = slab_openings(plan, slab)
                .map(|ring| {
                    let points = openings
                        .entry(ring.as_ptr())
                        .or_insert_with(|| Rc::<[V]>::from(outline_points(ring)));
                    Rc::clone(points)
                })
                .collect();
            slabs.push(WalkSlab {
                top: elevation + slab.num(c"top"),
                points: outline_points(pts),
                cuts,
            });
        }
        Self {
            elevation,
            low_basement: level.is(c"kind", c"basement") && level.num(c"height") < 72.,
            ground: level.same_node(first_site_floor(plan)),
            rooms,
            slabs,
        }
    }

    pub(crate) fn base(&self, site: Option<&WalkSite>, pos: V) -> f64 {
        let room = geometry::smallest_ring(
            self.rooms
                .iter()
                .map(|room| (room.bounds, room.area, room.points.as_slice())),
            pos,
        );
        let mut best = self
            .rooms
            .get(room as usize)
            .and_then(|r| r.top)
            .unwrap_or_else(|| {
                site.filter(|_| self.ground)
                    .map_or(f64::NEG_INFINITY, |site| site.height(pos, f64::INFINITY))
            });
        for slab in &self.slabs {
            if slab.top <= best || !touches_ring(slab.points.iter().copied(), pos) {
                continue;
            }
            if !slab
                .cuts
                .iter()
                .any(|ring| touches_ring(ring.iter().copied(), pos))
            {
                best = slab.top;
            }
        }
        best
    }
}

/// # Safety
/// The caller owns this editor or render scene. No callback may replace
/// the loaded catalog, active drawing or face cache during the visit.
pub(crate) unsafe fn with_level_cache<R>(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    read: impl for<'g> FnOnce(PlanRef<'g>, Option<FaceView<'g>>) -> R,
) -> R {
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let cache = if !rendering_copy()
        && editor_available()
        && app().doc.get().plan == drawing.as_ptr().cast_mut()
        && drawing
            .field(c"levels")
            .at(app().level.get())
            .same_node(level)
        && app().faces.get().n != 0
    {
        Some(unsafe { FaceView::from_raw(app().faces.as_ptr()) })
    } else {
        None
    };
    read(lib, cache)
}

fn level_snapshot(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    cache: Option<FaceView<'_>>,
) -> WalkLevel {
    if let Some(faces) = cache {
        return WalkLevel::new(library, plan, level, faces);
    }
    let graph = DetectedFaces::new(plan, level.id());
    WalkLevel::new(library, plan, level, FaceView::detected(&graph))
}

/// # Safety
/// Readable plan, level, optional site and room graph on their owning thread.
#[no_mangle]
pub unsafe extern "C" fn walk_level_base(
    p: *mut Json,
    level: *mut Json,
    site: *mut WalkSite,
    pos: V,
) -> f64 {
    if !editor_available() && !rendering_copy() {
        return f64::NEG_INFINITY;
    }
    let (drawing, floor) = unsafe { (PlanRef::from_raw(p), PlanRef::from_raw(level)) };
    let surface = unsafe {
        with_level_cache(drawing, floor, |lib, cache| {
            level_snapshot(lib, drawing, floor, cache)
        })
    };
    surface.base(unsafe { site.as_ref() }, pos)
}

/// # Safety
/// The supplied level belongs to the readable drawing. The current scene
/// library, cache and room graph stay available throughout the query.
#[no_mangle]
pub unsafe extern "C" fn walk_base_at(p: *mut Json, level: *mut Json, pos: V) -> f64 {
    if !editor_available() && !rendering_copy() {
        return f64::NEG_INFINITY;
    }
    let (plan, floor) = unsafe { (PlanRef::from_raw(p), PlanRef::from_raw(level)) };
    unsafe { walking_height(plan, floor, pos) }
}

/// # Safety
/// The scene thread keeps the library and any active face and terrain
/// caches live for this query. No reference to them leaves this function.
pub(crate) unsafe fn walking_height(plan: PlanRef<'_>, floor: PlanRef<'_>, pos: V) -> f64 {
    let base = floor.num(c"elevation");
    enum Ground {
        Platform(f64),
        Level(WalkLevel),
    }
    let surface = unsafe {
        with_level_cache(plan, floor, |lib, cache| {
            let z = platform_at(lib, plan, floor, cache, pos, base);
            if z.is_finite() {
                Ground::Platform(z)
            } else {
                Ground::Level(level_snapshot(lib, plan, floor, cache))
            }
        })
    };
    let level = match surface {
        Ground::Level(level) => level,
        Ground::Platform(z) => return z,
    };
    let site = if level.ground {
        unsafe { WalkSite::capture(plan) }
    } else {
        None
    };
    let z = level.base(site.as_ref(), pos);
    if z.is_finite() {
        z
    } else if level.ground {
        finished_grade(plan)
    } else {
        base
    }
}

#[no_mangle]
pub unsafe extern "C" fn landscape_model(s: *mut Scene) {
    let mut sets: [*mut i8; 3] = [
        c"paved".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get((*s).plan, sets[j as usize]);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            if !object_visible((*s).plan, o, c"site".as_ptr().cast_mut(), true) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            scene_part(s, o, c"site".as_ptr().cast_mut());
                            if j == 0 {
                                paved_model(s, o);
                            } else if j == 1 {
                                terrain_wall(
                                    s,
                                    (*s).ground,
                                    o,
                                    number(
                                        settings((*s).plan),
                                        c"grade".as_ptr().cast_mut(),
                                        grade_height((*s).plan),
                                    ),
                                );
                            } else {
                                fence_model(s, o);
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

#[cfg(test)]
mod fence_tests {
    use super::*;
    #[test]
    fn paving_snapshot_needs_no_live_plan_or_original_handle() {
        let site = {
            let plan=json::Owned::from_bytes(br#"{"settings":{"grade":-5},"paved":[
                {"shape":"line","id":"path","width":24,"raise":4,"pts":[{"x":0,"y":0},{"x":100,"y":0}]},
                {"kind":"pond","pts":[{"x":0,"y":0},{"x":40,"y":0},{"x":0,"y":50}],"raise":50}
            ]}"#).unwrap();
            let site = WalkSite::new(plan.view(), None);
            site.clone()
        };
        assert_eq!(site.height(v(50., 8.), 100.), -5. - 0.6 + 4.);
        assert_eq!(site.height(v(50., 8.), -2.), f64::NEG_INFINITY);
        assert_eq!(site.height(v(10., 30.), 100.), f64::NEG_INFINITY);
    }

    #[test]
    fn slab_openings_and_room_heights_belong_to_the_walk_level() {
        let floor = {
            let plan=json::Owned::from_bytes(br#"{
                "levels":[{"id":"L","elevation":48}],
                "slabs":[{"levelId":"L","top":12,"pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120}]},
                {"levelId":"L","hole":true,"pts":[{"x":20,"y":20},{"x":60,"y":20},{"x":60,"y":60},{"x":20,"y":60}]}]
            }"#).unwrap();
            let graph = DetectedFaces::new(plan.view(), c"L");
            WalkLevel::new(
                PlanRef::empty(),
                plan.view(),
                plan.view().field(c"levels").at(0),
                FaceView::detected(&graph),
            )
        };
        assert_eq!(floor.base(None, v(90., 20.)), 60.);
        assert_eq!(floor.base(None, v(30., 30.)), f64::NEG_INFINITY);
        assert_eq!(floor.base(None, v(20., 30.)), f64::NEG_INFINITY);
    }

    #[test]
    fn gate_displaces_regular_posts_and_preserves_length() {
        let data = br#"{"pts":[{"x":0,"y":0},{"x":192,"y":0}],"gates":[{"s":96,"width":36}]}"#;
        // SAFETY: this private tree and layout remain live through the checks.
        unsafe {
            let plan = parse(data.as_ptr().cast_mut().cast(), data.len());
            let mut layout = fence_layout(plan);
            assert_eq!(layout.length, 192.);
            assert_eq!(layout.n, 4);
            let posts = std::slice::from_raw_parts(layout.post, 4);
            assert_eq!(
                posts.iter().map(|p| p.s).collect::<Vec<_>>(),
                [0., 78., 114., 192.]
            );
            assert!(posts[1].gate && !posts[2].gate);
            free_fence(&mut layout);
            crate::drop(plan);
        }
    }
}
