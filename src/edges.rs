//! Feature edge extraction for the 3D views.
//!
//! The renderer owns its triangles in a DrawingMesh. The C entry points
//! accept the original CRT allocations. Both use the same crease detection,
//! boundary extraction and hand-drawn strokes.
use crate::*;
use std::cmp::Ordering;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FeatureFace {
    pub p: [V3; 3],
    pub normal: V3,
    pub group: u32,
}

/// One triangle edge, keyed by group, quantized direction and quantized
/// closest point to the origin. `index` is `3 * face + edge`.
#[derive(Copy, Clone)]
struct EdgeIndex {
    key: [i32; 7],
    index: i32,
}

#[derive(Copy, Clone)]
struct EndPoint {
    t: f64,
    index: i32,
    start: bool,
}

#[derive(Copy, Clone)]
struct Incident {
    pos: i32,
    normal: V3,
}

/// Scratch storage reused by every line sweep in one `feature_edges` call.
#[derive(Default)]
struct Sweep {
    events: Vec<EndPoint>,
    edges: Vec<Incident>,
    active: Vec<i32>,
}

const MAX_EDGE_FACES: i32 = 500000;
const TOLERANCE: f64 = 1.0 / 32.0;
/// cos(30 degrees): faces closer than this to parallel do not form a crease.
const CREASE_CUTOFF: f64 = 0.8660254037844386;
/// Normals closer than this to antiparallel are the two sides of one sheet.
const OPPOSITE: f64 = -0.9995;
/// Avoid an unbounded pair search on stacked or repeated imported faces.
const MAX_LIVE_NORMALS: usize = 96;
/// Base points beyond this are past the reach of the i32 key quantization.
const KEY_REACH: f64 = 66000000.0;
const MAX_SKETCH_PIECES: usize = 32;
const FNV_OFFSET: u32 = 2166136261;

fn hash_vertex(hash: u32, p: V3) -> u32 {
    [p.x, p.y, p.z].into_iter().fold(hash, |h, x| {
        (h ^ (x as f32).to_bits()).wrapping_mul(16777619)
    })
}

/// Unit normal of a triangle, or `None` when it is degenerate or not finite.
fn unit_normal(a: V3, b: V3, c: V3) -> Option<V3> {
    let n = normal3(plus(b, times(a, -1.0)), plus(c, times(a, -1.0)));
    let r = dot3(n, n);
    if !r.is_finite() || r < 1e-18 {
        return None;
    }
    Some(times(n, 1.0 / r.sqrt()))
}

fn grown_capacity(cap: i32) -> i32 {
    let cap = if cap != 0 { cap * 2 } else { 256 };
    cap.min(MAX_EDGE_FACES)
}

/// Temporary triangles for a single view. The renderer never lends the
/// allocation to the native scene builder or to its line callbacks.
#[derive(Default)]
pub(crate) struct DrawingMesh {
    faces: Vec<FeatureFace>,
    hash: u32,
    limited: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct SketchStyle {
    pub extend: f64,
    pub amplitude: f64,
    pub frequency: f64,
}

impl DrawingMesh {
    pub(crate) fn len(&self) -> usize {
        self.faces.len()
    }

    pub(crate) fn add(&mut self, [a, b, c]: [V3; 3], group: u32) {
        if self.len() >= MAX_EDGE_FACES as usize {
            self.limited = true;
            return;
        }
        let Some(normal) = unit_normal(a, b, c) else {
            return;
        };
        if self.faces.try_reserve(1).is_err() {
            self.limited = true;
            return;
        }
        let hash = if self.faces.is_empty() {
            FNV_OFFSET
        } else {
            self.hash
        };
        self.hash = hash_vertex(hash_vertex(hash_vertex(hash, a), b), c);
        self.faces.push(FeatureFace {
            p: [a, b, c],
            normal,
            group,
        });
    }

    /// Consume the faces once. The return value reports whether any geometry
    /// was too large to include in the drawing.
    pub(crate) fn draw(mut self, style: Option<SketchStyle>, mut line: impl FnMut(V3, V3)) -> bool {
        let mut emit = |a, b| {
            if let Some(style) = style {
                if let Some(strokes) = sketch_strokes(
                    style.extend,
                    style.amplitude,
                    style.frequency,
                    &mut self.hash,
                    a,
                    b,
                ) {
                    draw_strokes(&strokes, &mut line);
                }
            } else {
                line(a, b);
            }
        };
        feature_segments(&self.faces, &mut self.limited, &mut emit);
        self.limited
    }
}

fn draw_strokes(strokes: &[Stroke], mut line: impl FnMut(V3, V3)) {
    for stroke in strokes {
        for pair in stroke.points[..stroke.len].windows(2) {
            line(pair[0], pair[1]);
        }
    }
}

/// # Safety
/// `mesh` must point to a valid `FeatureMesh` whose `faces` is null or a CRT
/// allocation with room for `cap` faces, of which the first `n` are set.
#[no_mangle]
pub unsafe extern "C" fn edge_triangle(mesh: *mut FeatureMesh, a: V3, b: V3, c: V3, group: u32) {
    if mesh.is_null() {
        return;
    }
    // SAFETY: the caller passes a valid, exclusively borrowed mesh.
    let mesh = unsafe { &mut *mesh };
    if mesh.n < 0
        || mesh.n > mesh.cap
        || mesh.n >= MAX_EDGE_FACES
        || (mesh.cap > 0 && (mesh.faces.is_null() || !mesh.faces.is_aligned()))
    {
        mesh.limited = true;
        return;
    }
    let Some(normal) = unit_normal(a, b, c) else {
        return;
    };
    if mesh.n == mesh.cap {
        mesh.cap = grown_capacity(mesh.cap);
        let bytes = mesh.cap as usize * size_of::<FeatureFace>();
        // SAFETY: `faces` is null or a CRT allocation; `resize` aborts on
        // failure, so the result always has room for `cap` faces.
        mesh.faces = unsafe { resize(mesh.faces.cast(), bytes) }.cast();
    }
    if mesh.n == 0 {
        mesh.hash = FNV_OFFSET;
    }
    mesh.hash = hash_vertex(hash_vertex(hash_vertex(mesh.hash, a), b), c);
    let face = FeatureFace {
        p: [a, b, c],
        normal,
        group,
    };
    // SAFETY: `n < cap` here, so slot `n` is inside the allocation.
    unsafe { mesh.faces.add(mesh.n as usize).write(face) };
    mesh.n += 1;
}

/// Matches `memcmp` over the key's native bytes, then the edge index.
fn compare_edge(a: &EdgeIndex, b: &EdgeIndex) -> Ordering {
    let bytes = |e: &EdgeIndex| e.key.map(i32::to_ne_bytes);
    bytes(a).cmp(&bytes(b)).then(a.index.cmp(&b.index))
}

/// Orders by position, then edge. Adding zero folds -0.0 into 0.0 so the two
/// compare equal, as they did with `<` and `!=`.
fn compare_end(a: &EndPoint, b: &EndPoint) -> Ordering {
    (a.t + 0.0)
        .total_cmp(&(b.t + 0.0))
        .then(a.index.cmp(&b.index))
}

/// Unit direction of a line with a canonical sign, or zero when too short.
fn line_direction(a: V3, b: V3) -> V3 {
    let mut v0 = plus(b, times(a, -1.0));
    let len = dot3(v0, v0).sqrt();
    if len < TOLERANCE || !len.is_finite() {
        return V3::default();
    }
    v0 = times(v0, 1.0 / len);
    let eps = 1e-06;
    if v0.x < -eps || (v0.x.abs() <= eps && (v0.y < -eps || (v0.y.abs() <= eps && v0.z < 0.0))) {
        v0 = times(v0, -1.0);
    }
    v0
}

fn quantize(x: f64, scale: f64) -> i32 {
    (x * scale + 0.5).floor() as i32
}

/// Key every usable triangle edge and sort so collinear edges are adjacent.
fn index_mesh(faces: &[FeatureFace], limited: &mut bool) -> Vec<EdgeIndex> {
    let mut out = Vec::with_capacity(3 * faces.len());
    for (i, f) in faces.iter().enumerate() {
        for j in 0..3 {
            let a = f.p[j];
            let b = f.p[(j + 1) % 3];
            let d = line_direction(a, b);
            if dot3(d, d) < 0.5 {
                continue;
            }
            let p = plus(a, times(d, -dot3(a, d)));
            if !(p.x.abs() < KEY_REACH && p.y.abs() < KEY_REACH && p.z.abs() < KEY_REACH) {
                *limited = true;
                continue;
            }
            out.push(EdgeIndex {
                key: [
                    f.group as i32,
                    quantize(d.x, 2000.0),
                    quantize(d.y, 2000.0),
                    quantize(d.z, 2000.0),
                    quantize(p.x, 32.0),
                    quantize(p.y, 32.0),
                    quantize(p.z, 32.0),
                ],
                index: (3 * i + j) as i32,
            });
        }
    }
    // Keys with their index are unique, so an unstable sort is deterministic.
    out.sort_unstable_by(compare_edge);
    out
}

fn at_distance(origin: V3, dir: V3, t: f64) -> V3 {
    plus(origin, times(dir, t))
}

/// Whether the faces meeting along a stretch of line show an edge there.
fn crease(edges: &[Incident], active: &[i32]) -> bool {
    if active.len() <= 1 {
        return active.len() == 1;
    }
    let mut live = [V3::default(); MAX_LIVE_NORMALS];
    let mut copies = [0i32; MAX_LIVE_NORMALS];
    let mut n = 0usize;
    for &k in active {
        let v0 = edges[k as usize].normal;
        let mut same = None;
        let mut opposite = None;
        for (j, &w) in live[..n].iter().enumerate() {
            let d = dot3(v0, w);
            if d < OPPOSITE {
                opposite = Some(j);
                break;
            }
            if d > 0.999999999 {
                same = Some(j);
            }
        }
        if let Some(j) = opposite {
            copies[j] -= 1;
            if copies[j] == 0 {
                n -= 1;
                live[j] = live[n];
                copies[j] = copies[n];
            }
        } else if let Some(j) = same {
            copies[j] += 1;
        } else if n < MAX_LIVE_NORMALS {
            live[n] = v0;
            copies[n] = 1;
            n += 1;
        } else {
            return true;
        }
    }
    if n <= 1 {
        return n != 0 && copies[0] == 1;
    }
    (0..n).any(|i| (0..i).any(|j| dot3(live[i], live[j]) < CREASE_CUTOFF))
}

/// Draw the visible stretches of one line, given the sorted, non-empty group
/// of triangle edges that lie on it. Returns the number of segments drawn.
fn sweep_line(
    s: &mut Sweep,
    faces: &[FeatureFace],
    group: &[EdgeIndex],
    draw: &mut dyn FnMut(V3, V3),
) -> i32 {
    let face_edge = |k: i32| (&faces[(k / 3) as usize], (k % 3) as usize);
    let (f, j) = face_edge(group[0].index);
    let a = f.p[j];
    let b = f.p[(j + 1) % 3];
    if group.len() == 1 {
        draw(a, b);
        return 1;
    }
    let dir = line_direction(a, b);
    let base = plus(a, times(dir, -dot3(a, dir)));
    s.events.clear();
    s.edges.clear();
    s.active.clear();
    for (i, e) in group.iter().enumerate() {
        let (face, k) = face_edge(e.index);
        let t = dot3(face.p[k], dir);
        let u = dot3(face.p[(k + 1) % 3], dir);
        s.edges.push(Incident {
            pos: -1,
            normal: face.normal,
        });
        let index = i as i32;
        s.events.push(EndPoint {
            t: t.min(u),
            index,
            start: true,
        });
        s.events.push(EndPoint {
            t: t.max(u),
            index,
            start: false,
        });
    }
    let ev = &s.events;
    if group.len() == 2
        && (ev[0].t - ev[2].t).abs() <= TOLERANCE
        && (ev[1].t - ev[3].t).abs() <= TOLERANCE
    {
        let d = dot3(f.normal, s.edges[1].normal);
        if d < OPPOSITE || d >= CREASE_CUTOFF {
            return 0;
        }
        draw(a, b);
        return 1;
    }
    // Stable, so a zero-length edge still starts before it ends.
    s.events.sort_by(compare_end);
    let mut segments = 0;
    let mut drawing = false;
    let mut start = 0.0;
    let mut i = 0;
    while i < s.events.len() {
        let here = s.events[i].t;
        while i < s.events.len() && s.events[i].t <= here + TOLERANCE {
            let e = s.events[i];
            i += 1;
            let k = e.index as usize;
            let pos = s.edges[k].pos;
            if e.start {
                s.edges[k].pos = s.active.len() as i32;
                s.active.push(e.index);
            } else if pos >= 0 {
                let pos = pos as usize;
                s.active.swap_remove(pos);
                if let Some(&last) = s.active.get(pos) {
                    s.edges[last as usize].pos = pos as i32;
                }
                s.edges[k].pos = -1;
            }
        }
        let show = i < s.events.len() && crease(&s.edges, &s.active);
        if show && !drawing {
            start = here;
        } else if !show && drawing {
            draw(at_distance(base, dir, start), at_distance(base, dir, here));
            segments += 1;
        }
        drawing = show;
    }
    segments
}

/// Draw every feature edge of `faces`, in key order. Sets `limited` when an
/// edge lies too far out to key.
fn feature_segments(
    faces: &[FeatureFace],
    limited: &mut bool,
    draw: &mut dyn FnMut(V3, V3),
) -> i32 {
    let index = index_mesh(faces, limited);
    let mut s = Sweep::default();
    let mut segments = 0;
    let mut rest = &index[..];
    while let Some(first) = rest.first() {
        let n = rest
            .iter()
            .position(|e| e.key != first.key)
            .unwrap_or(rest.len());
        segments += sweep_line(&mut s, faces, &rest[..n], draw);
        rest = &rest[n..];
    }
    segments
}

/// Draw and release the current batch. Faces added by a callback belong to
/// the next batch.
///
/// # Safety
/// Pass a live mesh with null or CRT-allocated face storage and a compatible
/// function and context. The mesh must remain live through the last callback.
/// Do not retain or access pointers to the detached face buffer.
#[no_mangle]
pub unsafe extern "C" fn feature_edges(
    mesh: *mut FeatureMesh,
    draw: Option<EdgeFn>,
    context: *mut c_void,
) -> i32 {
    if mesh.is_null() {
        return 0;
    }
    // SAFETY: detach the allocation before the first callback. A callback
    // can build or flush another batch on the original mesh. No Rust borrow
    // of that mesh or write to its new allocation spans a callback.
    let mut batch = unsafe { std::mem::take(&mut *mesh) };
    let mut segments = 0;
    let valid = batch.n >= 0
        && batch.n <= batch.cap
        && batch.n <= MAX_EDGE_FACES
        && (batch.n == 0 || (!batch.faces.is_null() && batch.faces.is_aligned()));
    if !valid {
        batch.limited = true;
    } else if let Some(draw) = draw.filter(|_| batch.n > 0) {
        // SAFETY: the detached CRT allocation holds n initialized faces and
        // stays private to this invocation until all calls have returned.
        let faces = unsafe { std::slice::from_raw_parts(batch.faces, batch.n as usize) };
        // SAFETY: the C caller supplies a compatible function and context.
        let mut emit = |a: V3, b: V3| unsafe { draw(context, a, b) };
        segments = feature_segments(faces, &mut batch.limited, &mut emit);
    }
    // SAFETY: the caller keeps the mesh alive. Only the detached allocation
    // belongs to us. Any new faces accumulated by the callback stay intact.
    unsafe {
        free(batch.faces.cast());
        (*mesh).limited |= batch.limited;
    }
    segments
}

/// One hand-drawn stroke: `points[..len]` joined in order.
#[derive(Copy, Clone)]
struct Stroke {
    points: [V3; MAX_SKETCH_PIECES + 1],
    len: usize,
}

/// The two strokes that sketch segment `a`-`b`, advancing `seed` by ten
/// random draws, or `None` (leaving `seed` alone) for a tiny segment.
fn sketch_strokes(
    extend: f64,
    amplitude: f64,
    frequency: f64,
    seed: &mut u32,
    a: V3,
    b: V3,
) -> Option<[Stroke; 2]> {
    use std::f64::consts::PI;
    let mut d = plus(b, times(a, -1.0));
    let len = dot3(d, d).sqrt();
    if len < 1e-06 {
        return None;
    }
    d = times(d, 1.0 / len);
    let p = if d.y.abs() > 0.9 {
        V3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    } else {
        normalized(V3 {
            x: -d.z,
            y: 0.0,
            z: d.x,
        })
    };
    let q = normal3(d, p);
    // `clamp` maps NaN to one piece.
    let pieces = clamp(
        (len * frequency / 40.0).ceil(),
        1.0,
        MAX_SKETCH_PIECES as f64,
    ) as usize;
    let mut strokes = [Stroke {
        points: [V3::default(); MAX_SKETCH_PIECES + 1],
        len: pieces + 1,
    }; 2];
    for (pass, stroke) in strokes.iter_mut().enumerate() {
        let pass = pass as f64;
        let over = extend * (if pass != 0.0 { 0.6 } else { 1.0 });
        let t0 = -(len * 0.25).min(over * (0.4 + 0.8 * mulberry_next(seed)));
        let t1 = len + (len * 0.25).min(over * (0.4 + 0.8 * mulberry_next(seed)));
        let amp = amplitude * (if pass != 0.0 { 1.3 } else { 1.0 });
        let phase = mulberry_next(seed) * PI * 2.0;
        let phase2 = mulberry_next(seed) * PI * 2.0;
        let drift = (mulberry_next(seed) - 0.5) * amplitude * 0.8 * pass;
        for (j, point) in stroke.points[..=pieces].iter_mut().enumerate() {
            let f = j as f64 / pieces as f64;
            let wobble = if frequency > 0.0 {
                amp * (PI * f).sin()
            } else {
                0.0
            };
            let u = wobble * (phase + f * PI * 2.0 * (0.5f64).max(len / 120.0 * frequency)).sin()
                + drift;
            let v0 = wobble * 0.5 * (phase2 + f * PI * 3.0).sin();
            *point = plus(
                at_distance(a, d, t0 + (t1 - t0) * f),
                plus(times(p, u), times(q, v0)),
            );
        }
    }
    Some(strokes)
}

/// Edge callback that sketches each segment as two wobbly strokes.
///
/// # Safety
/// `context` must point to a valid `EdgeSketch` whose `draw` is null or an
/// `extern "C" fn(*mut c_void, V3, V3)` that accepts its `context`.
#[no_mangle]
pub unsafe extern "C" fn sketch_edge(context: *mut c_void, a: V3, b: V3) {
    let s = context as *mut EdgeSketch;
    // SAFETY: the caller passes a valid `EdgeSketch`; it is read and the seed
    // written back before any callback runs.
    let pen = unsafe { *s };
    let mut seed = pen.seed;
    let Some(strokes) = sketch_strokes(pen.extend, pen.amplitude, pen.frequency, &mut seed, a, b)
    else {
        return;
    };
    // SAFETY: as above.
    unsafe { (*s).seed = seed };
    let Some(draw) = pen.draw else {
        return;
    };
    // SAFETY: the caller vouches that draw accepts the supplied context.
    draw_strokes(&strokes, |p, q| unsafe { draw(pen.context, p, q) });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }

    fn same(a: V3, b: V3) -> bool {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && (a.z - b.z).abs() < 1e-9
    }

    fn face(a: V3, b: V3, c: V3) -> FeatureFace {
        FeatureFace {
            p: [a, b, c],
            normal: unit_normal(a, b, c).unwrap(),
            group: 0,
        }
    }

    fn segments(faces: &[FeatureFace]) -> (Vec<(V3, V3)>, bool) {
        let mut out = Vec::new();
        let mut limited = false;
        let n = feature_segments(faces, &mut limited, &mut |a, b| out.push((a, b)));
        assert_eq!(n as usize, out.len());
        (out, limited)
    }

    fn on_x_axis(out: &[(V3, V3)]) -> Vec<(f64, f64)> {
        let axis = |p: V3| p.y.abs() < 1e-9 && p.z.abs() < 1e-9;
        let mut spans: Vec<(f64, f64)> = out
            .iter()
            .filter(|(a, b)| axis(*a) && axis(*b))
            .map(|(a, b)| (a.x.min(b.x), a.x.max(b.x)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans
    }

    fn cube(size: f64) -> Vec<FeatureFace> {
        let c = |i: usize| {
            v(
                (i & 1) as f64 * size,
                ((i >> 1) & 1) as f64 * size,
                ((i >> 2) & 1) as f64 * size,
            )
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        quads
            .iter()
            .flat_map(|q| {
                [
                    face(c(q[0]), c(q[1]), c(q[2])),
                    face(c(q[0]), c(q[2]), c(q[3])),
                ]
            })
            .collect()
    }

    unsafe extern "C" fn collect(context: *mut c_void, a: V3, b: V3) {
        unsafe { (*(context as *mut Vec<(V3, V3)>)).push((a, b)) };
    }

    #[test]
    fn edge_triangle_skips_degenerate_and_hashes_from_fnv_offset() {
        let mut mesh = FeatureMesh::default();
        mesh.hash = 12345;
        unsafe {
            edge_triangle(
                &mut mesh,
                v(0.0, 0.0, 0.0),
                v(1.0, 0.0, 0.0),
                v(2.0, 0.0, 0.0),
                0,
            );
            edge_triangle(
                &mut mesh,
                v(f64::NAN, 0.0, 0.0),
                v(1.0, 0.0, 0.0),
                v(0.0, 1.0, 0.0),
                0,
            );
        }
        assert_eq!(mesh.n, 0);
        assert_eq!(mesh.hash, 12345);
        let (a, b, c) = (v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), v(0.0, 2.0, 0.0));
        unsafe { edge_triangle(&mut mesh, a, b, c, 7) };
        assert_eq!(mesh.n, 1);
        assert_eq!(mesh.cap, 256);
        assert_eq!(
            mesh.hash,
            hash_vertex(hash_vertex(hash_vertex(FNV_OFFSET, a), b), c)
        );
        let f = unsafe { *mesh.faces };
        assert_eq!(f.group, 7);
        assert!(same(f.normal, v(0.0, 0.0, 1.0)));
        unsafe { feature_edges(&mut mesh, None, null_mut()) };
        assert!(mesh.faces.is_null());
        assert_eq!(
            (mesh.n, mesh.cap, mesh.hash, mesh.limited),
            (0, 0, 0, false)
        );
    }

    #[test]
    fn edge_triangle_grows_and_stops_at_the_face_limit() {
        let mut mesh = FeatureMesh::default();
        for i in 0..300 {
            let x = i as f64;
            unsafe {
                edge_triangle(
                    &mut mesh,
                    v(x, 0.0, 0.0),
                    v(x + 1.0, 0.0, 0.0),
                    v(x, 1.0, 0.0),
                    0,
                )
            };
        }
        assert_eq!((mesh.n, mesh.cap), (300, 512));
        unsafe { feature_edges(&mut mesh, None, null_mut()) };
        assert_eq!(grown_capacity(400000), MAX_EDGE_FACES);
        // At the limit the faces are never touched, so none are needed.
        let mut full = FeatureMesh {
            n: MAX_EDGE_FACES,
            cap: MAX_EDGE_FACES,
            ..Default::default()
        };
        unsafe {
            edge_triangle(
                &mut full,
                v(0.0, 0.0, 0.0),
                v(1.0, 0.0, 0.0),
                v(0.0, 1.0, 0.0),
                0,
            )
        };
        assert!(full.limited);
        assert_eq!(full.n, MAX_EDGE_FACES);
    }

    #[test]
    fn edge_keys_sort_like_memcmp() {
        let mut seed = 99u32;
        let mut keys: Vec<EdgeIndex> = (0..200)
            .map(|i| EdgeIndex {
                key: std::array::from_fn(|_| (mulberry_next(&mut seed) * 1024.0) as i32 - 512),
                index: i,
            })
            .collect();
        keys[1].key = keys[0].key;
        for a in &keys {
            for b in &keys {
                let order = unsafe {
                    memcmp(
                        a.key.as_ptr().cast(),
                        b.key.as_ptr().cast(),
                        size_of::<[i32; 7]>(),
                    )
                };
                let expected = order.cmp(&0).then(a.index.cmp(&b.index));
                assert_eq!(compare_edge(a, b), expected);
            }
        }
        // Native byte order, not numeric order, on little-endian targets.
        let small = EdgeIndex {
            key: [1, 0, 0, 0, 0, 0, 0],
            index: 0,
        };
        let large = EdgeIndex {
            key: [256, 0, 0, 0, 0, 0, 0],
            index: 0,
        };
        if cfg!(target_endian = "little") {
            assert_eq!(compare_edge(&large, &small), Ordering::Less);
        }
    }

    #[test]
    fn end_points_treat_signed_zeros_as_equal() {
        let end = |t: f64, index: i32| EndPoint {
            t,
            index,
            start: true,
        };
        assert_eq!(compare_end(&end(-0.0, 2), &end(0.0, 1)), Ordering::Greater);
        assert_eq!(compare_end(&end(-1.0, 2), &end(0.0, 1)), Ordering::Less);
        assert_eq!(compare_end(&end(3.0, 1), &end(3.0, 1)), Ordering::Equal);
    }

    #[test]
    fn line_direction_is_canonical() {
        assert!(same(
            line_direction(v(5.0, 0.0, 0.0), v(1.0, 0.0, 0.0)),
            v(1.0, 0.0, 0.0)
        ));
        assert!(same(
            line_direction(v(0.0, 3.0, 0.0), v(0.0, 1.0, 0.0)),
            v(0.0, 1.0, 0.0)
        ));
        assert!(same(
            line_direction(v(0.0, 0.0, 3.0), v(0.0, 0.0, 1.0)),
            v(0.0, 0.0, 1.0)
        ));
        assert!(same(
            line_direction(v(0.0, 0.0, 0.0), v(0.01, 0.0, 0.0)),
            V3::default()
        ));
    }

    #[test]
    fn crease_cancels_opposite_sides_and_caps_live_normals() {
        let incident = |normal: V3| Incident { pos: 0, normal };
        let up = incident(v(0.0, 0.0, 1.0));
        let down = incident(v(0.0, 0.0, -1.0));
        let side = incident(v(0.0, 1.0, 0.0));
        let tilt = incident(normalized(v(0.0, 0.2, 1.0)));
        let edges = [up, down, side, tilt, up];
        assert!(!crease(&edges, &[]));
        assert!(crease(&edges, &[0]));
        assert!(!crease(&edges, &[0, 1]));
        assert!(crease(&edges, &[0, 2]));
        assert!(!crease(&edges, &[0, 3]));
        assert!(!crease(&edges, &[0, 4]));
        assert!(crease(&edges, &[0, 4, 1]));
        let many: Vec<Incident> = (0..=MAX_LIVE_NORMALS)
            .map(|i| incident(normalized(v(1.0, i as f64 * 1e-3, 0.0))))
            .collect();
        let all: Vec<i32> = (0..many.len() as i32).collect();
        assert!(!crease(&many, &all[..MAX_LIVE_NORMALS]));
        assert!(crease(&many, &all));
    }

    #[test]
    fn reentrant_native_draw_keeps_the_next_batch() {
        unsafe extern "C" fn enqueue(ctx: *mut c_void, a: V3, b: V3) {
            // SAFETY: the test gives each callback the same live header
            // after feature_edges detached the preceding batch.
            unsafe {
                edge_triangle(ctx.cast(), a, b, v(0., 0., 1.), 7);
            }
        }
        let mut mesh = FeatureMesh::default();
        let ptr = &raw mut mesh;
        // SAFETY: all callbacks complete before this local is reused.
        unsafe {
            edge_triangle(ptr, v(0., 0., 0.), v(1., 0., 0.), v(0., 1., 0.), 0);
            assert_eq!(feature_edges(ptr, Some(enqueue), ptr.cast()), 3);
            assert_eq!(mesh.n, 3);
            assert!(!mesh.faces.is_null());
            feature_edges(ptr, None, null_mut());
        }
        assert!(mesh.faces.is_null());
    }

    #[test]
    fn rust_and_native_sketch_paths_emit_identical_coordinates() {
        fn bits(a: V3, b: V3) -> [u64; 6] {
            [a.x, a.y, a.z, b.x, b.y, b.z].map(f64::to_bits)
        }
        let mut drawing = DrawingMesh::default();
        let mut native = FeatureMesh::default();
        for f in cube(10.) {
            drawing.add(f.p, f.group);
            let [a, b, c] = f.p;
            // SAFETY: this test owns the ABI mesh until feature_edges.
            unsafe {
                edge_triangle(&mut native, a, b, c, f.group);
            }
        }
        assert_eq!(drawing.hash, native.hash);
        let style = SketchStyle {
            extend: 1.,
            amplitude: 3.,
            frequency: 7.,
        };
        let mut rust_lines = Vec::new();
        assert!(!drawing.draw(Some(style), |a, b| rust_lines.push(bits(a, b))));
        let mut lines = Vec::<(V3, V3)>::new();
        let mut pen = EdgeSketch {
            extend: style.extend,
            amplitude: style.amplitude,
            frequency: style.frequency,
            seed: native.hash,
            draw: Some(collect),
            context: (&raw mut lines).cast(),
        };
        // SAFETY: the callback contexts are live for this synchronous draw.
        unsafe {
            feature_edges(&mut native, Some(sketch_edge), (&raw mut pen).cast());
        }
        assert!(!rust_lines.is_empty());
        assert_eq!(
            rust_lines,
            lines
                .into_iter()
                .map(|(a, b)| bits(a, b))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn single_triangle_draws_its_three_edges() {
        let (a, b, c) = (v(0.0, 0.0, 0.0), v(4.0, 0.0, 0.0), v(0.0, 4.0, 0.0));
        let (out, limited) = segments(&[face(a, b, c)]);
        assert!(!limited);
        assert_eq!(out.len(), 3);
        for (a, b) in &out {
            let ends = [*a, *b];
            assert!(ends.iter().all(|p| same(*p, v(0.0, 0.0, 0.0))
                || same(*p, v(4.0, 0.0, 0.0))
                || same(*p, v(0.0, 4.0, 0.0))));
        }
    }

    #[test]
    fn cube_shows_twelve_edges_and_no_diagonals() {
        let (out, limited) = segments(&cube(10.0));
        assert!(!limited);
        assert_eq!(out.len(), 12);
        for (a, b) in &out {
            let d = plus(*b, times(*a, -1.0));
            assert!((dot3(d, d).sqrt() - 10.0).abs() < 1e-9);
        }
    }

    #[test]
    fn overlapping_edges_merge_or_cancel_along_the_line() {
        let a = face(v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0), v(0.0, 10.0, 0.0));
        let crossing = face(v(5.0, 0.0, 0.0), v(15.0, 0.0, 0.0), v(5.0, 0.0, -10.0));
        assert!(same(crossing.normal, v(0.0, 1.0, 0.0)));
        let (out, _) = segments(&[a, crossing]);
        assert_eq!(on_x_axis(&out), vec![(0.0, 15.0)]);
        let flipped = face(v(5.0, 0.0, 0.0), v(5.0, 10.0, 0.0), v(15.0, 0.0, 0.0));
        assert!(same(flipped.normal, v(0.0, 0.0, -1.0)));
        let (out, _) = segments(&[a, flipped]);
        assert_eq!(on_x_axis(&out), vec![(0.0, 5.0), (10.0, 15.0)]);
    }

    #[test]
    fn shared_edges_draw_only_at_creases() {
        let a = face(v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0), v(0.0, 10.0, 0.0));
        let flat = face(v(10.0, 0.0, 0.0), v(0.0, 0.0, 0.0), v(0.0, -10.0, 0.0));
        let fold = face(v(10.0, 0.0, 0.0), v(0.0, 0.0, 0.0), v(0.0, 0.0, 10.0));
        assert!(on_x_axis(&segments(&[a, flat]).0).is_empty());
        let (out, _) = segments(&[a, fold]);
        assert_eq!(on_x_axis(&out), vec![(0.0, 10.0)]);
        // An exact overlap draws the first face's own edge.
        let hit = out
            .iter()
            .find(|(p, q)| {
                p.y.abs() < 1e-9 && q.y.abs() < 1e-9 && p.z.abs() < 1e-9 && q.z.abs() < 1e-9
            })
            .unwrap();
        assert!(same(hit.0, v(0.0, 0.0, 0.0)) && same(hit.1, v(10.0, 0.0, 0.0)));
    }

    #[test]
    fn distant_edges_set_limited_instead_of_drawing() {
        let far = 1e8;
        let (out, limited) =
            segments(&[face(v(0.0, far, 0.0), v(1.0, far, 0.0), v(0.0, far, 1.0))]);
        assert!(limited);
        assert!(out.is_empty());
    }

    #[test]
    fn feature_edges_draws_then_clears_the_mesh() {
        let mut mesh = FeatureMesh::default();
        for f in cube(10.0) {
            unsafe { edge_triangle(&mut mesh, f.p[0], f.p[1], f.p[2], 0) };
        }
        let mut out: Vec<(V3, V3)> = Vec::new();
        let drawn = unsafe {
            feature_edges(
                &mut mesh,
                Some(collect),
                (&mut out as *mut Vec<(V3, V3)>).cast(),
            )
        };
        assert_eq!((drawn, out.len()), (12, 12));
        assert!(mesh.faces.is_null());
        assert_eq!((mesh.n, mesh.cap), (0, 0));
    }

    #[test]
    fn sketch_uses_ten_mulberry_draws_per_segment() {
        let mut out: Vec<(V3, V3)> = Vec::new();
        let mut pen = EdgeSketch {
            extend: 4.0,
            amplitude: 0.0,
            frequency: 0.0,
            seed: 42,
            draw: Some(collect),
            context: (&mut out as *mut Vec<(V3, V3)>).cast(),
        };
        let (a, b) = (v(1.0, 2.0, 3.0), v(101.0, 2.0, 3.0));
        unsafe { sketch_edge((&mut pen as *mut EdgeSketch).cast(), a, b) };
        let mut expected = 42u32;
        let draws: Vec<f64> = (0..10).map(|_| mulberry_next(&mut expected)).collect();
        assert_eq!(pen.seed, expected);
        // Zero frequency means one straight piece per pass, along the edge.
        assert_eq!(out.len(), 2);
        let t0 = -(4.0 * (0.4 + 0.8 * draws[0]));
        let t1 = 100.0 + 4.0 * (0.4 + 0.8 * draws[1]);
        assert!(same(out[0].0, v(1.0 + t0, 2.0, 3.0)));
        assert!(same(out[0].1, v(1.0 + t1, 2.0, 3.0)));
        for (p, q) in &out {
            assert!((p.y - 2.0).abs() < 1e-9 && (q.z - 3.0).abs() < 1e-9);
        }
        // A tiny segment draws nothing and leaves the seed alone.
        unsafe { sketch_edge((&mut pen as *mut EdgeSketch).cast(), a, a) };
        assert_eq!((pen.seed, out.len()), (expected, 2));
    }

    #[test]
    fn sketch_wobble_uses_up_to_thirty_two_pieces() {
        let mut seed = 7u32;
        let (a, b) = (v(0.0, 0.0, 0.0), v(0.0, 0.0, 400.0));
        let strokes = sketch_strokes(2.0, 1.5, 1.0, &mut seed, a, b).unwrap();
        assert_eq!(strokes.map(|s| s.len), [11, 11]);
        let long = sketch_strokes(2.0, 1.5, 100.0, &mut seed, a, b).unwrap();
        assert_eq!(long.map(|s| s.len), [33, 33]);
        let flat = sketch_strokes(2.0, 1.5, f64::NAN, &mut seed, a, b).unwrap();
        assert_eq!(flat.map(|s| s.len), [2, 2]);
        // The wobble vanishes at both ends of the first pass.
        let first = strokes[0].points;
        assert!(first[0].x.abs() < 1e-9 && first[10].x.abs() < 1e-9);
        assert!(first[5].x.abs() > 0.0 || first[5].y.abs() > 0.0);
    }
}
