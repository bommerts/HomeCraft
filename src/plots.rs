use crate::*;
const MAX_PLOT_EDGES: i32 = 1800000;
const MAX_PLOT_SEGMENTS: i32 = 240000;
const MAX_PLOT_CACHE: usize = 8;
use std::sync::{Arc, Mutex, MutexGuard};
#[repr(C)]
#[derive(Copy, Clone, Default)]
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
#[derive(Copy, Clone, Default)]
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
#[derive(Default)]
struct Projection {
    pub camera: PlotCamera,
    pub box_: Bounds,
    pub view: Bounds,
    edges: Vec<Edge>,
    pub width: i32,
    pub height: i32,
    pub pixel: f64,
    z: Vec<f32>,
    surface: Vec<u32>,
    pub bounds_only: bool,
    pub limited: bool,
}
#[derive(Default)]
struct Plot {
    instance: u32,
    plan0: usize,
    stamp: u64,
    revision: u64,
    lines: Vec<Segment>,
    /// Automatic object labels, in the units of the lines.
    labels: Vec<view_labels::ViewLabel>,
    ext: Bounds,
    live: bool,
    valid: bool,
    pixels: Vec<u32>,
    w: i32,
    h: i32,
}

// Clone only the handle for drawing. Never hold the lock across a renderer
// or window call, which could reenter the editor and evict this plot.
#[derive(Default)]
struct PlotCache {
    generation: u64,
    slots: [Option<Arc<Plot>>; MAX_PLOT_CACHE],
    next: usize,
}
impl PlotCache {
    fn slot(&self, address: usize, stamp: u64) -> Option<usize> {
        self.slots.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|p| p.plan0 == address && p.stamp == stamp)
        })
    }
    fn find(&self, address: usize, stamp: u64) -> Option<Arc<Plot>> {
        self.slots[self.slot(address, stamp)?].clone()
    }
    fn store(&mut self, plot: Plot) -> Arc<Plot> {
        let index = self.slot(plot.plan0, plot.stamp).unwrap_or_else(|| {
            let i = self.next;
            self.next = (i + 1) % self.slots.len();
            i
        });
        let plot = Arc::new(plot);
        self.slots[index] = Some(plot.clone());
        plot
    }
    fn publish(&mut self, generation: u64, plot: Plot) -> Option<Arc<Plot>> {
        (generation == self.generation).then(|| self.store(plot))
    }
    fn remove(&mut self, address: usize, stamp: u64) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(index) = self.slot(address, stamp) {
            self.slots[index] = None;
        }
    }
    fn clear(&mut self, cmd: i32) {
        self.generation = self.generation.wrapping_add(1);
        for slot in &mut self.slots {
            if slot
                .as_ref()
                .is_some_and(|p| cmd == LY_UPDATE || p.live == (cmd == LY_LIVE))
            {
                *slot = None;
            }
        }
    }
}
fn plot_cache() -> MutexGuard<'static, PlotCache> {
    static CACHE: Mutex<PlotCache> = Mutex::new(PlotCache {
        generation: 0,
        slots: [const { None }; MAX_PLOT_CACHE],
        next: 0,
    });
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

#[no_mangle]
pub extern "C" fn clear_plots(cmd: i32) {
    plot_cache().clear(cmd);
}

#[no_mangle]
pub extern "C" fn dispose_plots() {
    let mut cache = plot_cache();
    cache.clear(LY_UPDATE);
    cache.next = 0;
}

/// Resolve a saved view through its owner. A deleted camera falls back
/// to the pose recorded on the sheet, as in older drawing files.
fn linked_camera<'a>(drawing: PlanRef<'a>, item: PlanRef<'a>) -> PlanRef<'a> {
    let id = item.text(c"cameraId");
    if !id.is_empty() {
        let saved = drawing.field(c"cameras").find_id(id);
        if !saved.is_null() {
            return saved;
        }
    }
    item.field(c"pose")
}

fn plot_stamp(item: PlanRef<'_>, camera: PlanRef<'_>) -> u64 {
    let fields = [
        c"id",
        c"kind",
        c"side",
        c"cameraId",
        c"pose",
        c"scale",
        c"w",
        c"h",
        c"style",
        c"cx",
        c"cy",
    ];
    let stamp = fields
        .into_iter()
        .fold(0, |s, key| item.field(key).stamp(s));
    camera.stamp(stamp)
}

fn minus3(a: V3, b: V3) -> V3 {
    plus(a, times(b, -1.))
}

fn aspect(item: PlanRef<'_>) -> f64 {
    clamp(item.num(c"w") / fmax(0.05, item.num(c"h")), 0.01, 100.)
}

fn orientation(drawing: PlanRef<'_>, item: PlanRef<'_>, cam: PlanRef<'_>) -> Option<PlotCamera> {
    let mut c = PlotCamera::default();
    let forward = if cam.is_null() {
        if item.is(c"kind", c"view3d") || !item.text(c"cameraId").is_empty() {
            return None;
        }
        match item.text(c"side").to_bytes() {
            b"back" => V3 {
                x: 0.,
                y: 0.,
                z: 1.,
            },
            b"left" => V3 {
                x: 1.,
                y: 0.,
                z: 0.,
            },
            b"right" => V3 {
                x: -1.,
                y: 0.,
                z: 0.,
            },
            _ => V3 {
                x: 0.,
                y: 0.,
                z: -1.,
            },
        }
    } else {
        let pos = vector3(cam.field(c"position"));
        let target = vector3(cam.field(c"target"));
        let direction = normalized(minus3(target, pos));
        let len = dot3(direction, direction);
        if !len.is_finite() || len < 0.5 {
            return None;
        }
        if cam.is(c"kind", c"perspective") && !item.is(c"kind", c"elevation") {
            c.perspective = true;
            c.eye = pos;
            c.focal =
                1. / tan((clamp(cam.number(c"fov", 55.), 1., 175.) * std::f64::consts::PI) / 360.);
            c.aspect = aspect(item);
        }
        direction
    };
    let vertical = if forward.y.abs() > 0.999 {
        V3 {
            x: 0.,
            y: 0.,
            z: -1.,
        }
    } else {
        V3 {
            x: 0.,
            y: 1.,
            z: 0.,
        }
    };
    c.forward = forward;
    c.right = normalized(normal3(forward, vertical));
    c.up = normal3(c.right, forward);
    c.grade = site_grade(drawing);
    c.horizontal = !c.perspective && forward.y.abs() < 0.001;
    Some(c)
}

struct LineView {
    camera: PlotCamera,
    pose: Option<json::Owned>,
    aspect: f64,
    fixed: Option<Bounds>,
}

impl LineView {
    fn read(drawing: PlanRef<'_>, item: PlanRef<'_>, cam: PlanRef<'_>) -> Option<Self> {
        let camera = orientation(drawing, item, cam)?;
        let fixed = if camera.perspective {
            Some(Bounds {
                lo: v(-1., -1.),
                hi: v(1., 1.),
                valid: true,
            })
        } else if item.is(c"kind", c"elevation") {
            let center = v(item.num(c"cx"), item.num(c"cy"));
            let half = mul(
                v(fmax(0.05, item.num(c"w")), fmax(0.05, item.num(c"h"))),
                divisor_of(item) * 0.5,
            );
            Some(Bounds {
                lo: sub(center, half),
                hi: add(center, half),
                valid: true,
            })
        } else {
            None
        };
        let pose = if cam.is_null() {
            None
        } else {
            Some(cam.duplicate()?)
        };
        Some(Self {
            camera,
            pose,
            aspect: aspect(item),
            fixed,
        })
    }

    fn window(&self, extent: Bounds) -> Bounds {
        if let Some(fixed) = self.fixed {
            return fixed;
        }
        let size = sub(extent.hi, extent.lo);
        let center = mul(add(extent.lo, extent.hi), 0.5);
        let half = fmax(1., fmax(size.x / self.aspect, size.y) * 0.54);
        let radius = v(half * self.aspect, half);
        Bounds {
            lo: sub(center, radius),
            hi: add(center, radius),
            valid: true,
        }
    }

    fn pose(&self) -> PlanRef<'_> {
        self.pose.as_ref().map_or_else(PlanRef::empty, |p| p.view())
    }
}

fn project(c: &PlotCamera, q: V3) -> Projected {
    let p: V3 = minus3(q, c.eye);
    let mut d: f64 = dot3(p, c.forward);
    let mut x: f64 = dot3(p, c.right);
    let mut y: f64 = dot3(p, c.up);
    if c.perspective {
        d = 1.0f64 / fmax(2.0f64, d);
        x *= (c.focal * d) / c.aspect;
        y *= c.focal * d;
    } else {
        d = -d;
    }
    return Projected {
        x: x as f32,
        y: y as f32,
        d: d as f32,
    };
}

fn near_clip(c: &PlotCamera, q: [V3; 3], out: &mut [V3; 4]) -> usize {
    if !c.perspective {
        out[..3].copy_from_slice(&q);
        return 3;
    }
    let mut n = 0;
    for i in 0..3 {
        let a = q[i];
        let b = q[(i + 1) % 3];
        let da = dot3(minus3(a, c.eye), c.forward) - 2.;
        let db = dot3(minus3(b, c.eye), c.forward) - 2.;
        if da >= 0. {
            out[n] = a;
            n += 1;
        }
        if (da >= 0.) != (db >= 0.) {
            out[n] = plus(a, times(minus3(b, a), da / (da - db)));
            n += 1;
        }
    }
    n
}

fn raster_point(p: &Projection, a: Projected) -> V {
    return v(
        ((a.x as f64) - p.view.lo.x) / p.pixel,
        (p.view.hi.y - (a.y as f64)) / p.pixel,
    );
}

fn depth_triangle(p: &mut Projection, a: Projected, b: Projected, c: Projected, surface: u32) {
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
        p.width as f64,
    ) as i32;
    let y0: i32 = clamp(
        floor(y + fmin(0.0f64, fmin(u.y, v0.y))),
        0.0f64,
        p.height as f64,
    ) as i32;
    let x1: i32 = clamp(
        ceil(x + fmax(0.0f64, fmax(u.x, v0.x))),
        0.0f64,
        p.width as f64,
    ) as i32;
    let y1: i32 = clamp(
        ceil(y + fmax(0.0f64, fmax(u.y, v0.y))),
        0.0f64,
        p.height as f64,
    ) as i32;
    if x0 == x1 || y0 == y1 {
        return;
    }
    let inv: f64 = 1.0f64 / det;
    let width = p.width as usize;
    for j in y0..y1 {
        let pos = v((x0 as f64 + 0.5) - x, (j as f64 + 0.5) - y);
        let mut f = cross(pos, v0) * inv;
        let mut g = cross(u, pos) * inv;
        let start = j as usize * width;
        let range = start + x0 as usize..start + x1 as usize;
        for (depth, id) in p.z[range.clone()].iter_mut().zip(&mut p.surface[range]) {
            if f >= -1e-7 && g >= -1e-7 && f + g <= 1.0000001 {
                let d = (a.d as f64 + f * (b.d as f64 - a.d as f64) + g * (c.d as f64 - a.d as f64))
                    as f32;
                if d > *depth {
                    *depth = d;
                    *id = surface;
                }
            }
            f += v0.y * inv;
            g -= u.y * inv;
        }
    }
}

fn position_order(p: Projected, q: Projected) -> i32 {
    if p.x != q.x {
        return if p.x < q.x { (-1i32) } else { 1 };
    }
    if p.y != q.y {
        return if p.y < q.y { (-1i32) } else { 1 };
    }
    return (((p.d > q.d) as i32) - ((p.d < q.d) as i32));
}

fn edge_order(a: &Edge, b: &Edge) -> std::cmp::Ordering {
    position_order(a.a, b.a)
        .cmp(&0)
        .then_with(|| position_order(a.b, b.b).cmp(&0))
}

fn add_edge(p: &mut Projection, mut a: Projected, mut b: Projected, normal: V3, cut: bool) {
    if a.x == b.x && a.y == b.y {
        return;
    }
    if (((a.x as f64) < p.view.lo.x && (b.x as f64) < p.view.lo.x)
        || ((a.x as f64) > p.view.hi.x && (b.x as f64) > p.view.hi.x)
        || ((a.y as f64) < p.view.lo.y && (b.y as f64) < p.view.lo.y)
        || ((a.y as f64) > p.view.hi.y && (b.y as f64) > p.view.hi.y))
    {
        return;
    }
    if p.edges.len() >= MAX_PLOT_EDGES as usize {
        p.limited = true;
        return;
    }
    if p.edges.len() == p.edges.capacity() {
        let more = p
            .edges
            .len()
            .max(8192)
            .min(MAX_PLOT_EDGES as usize - p.edges.len());
        if p.edges.try_reserve_exact(more).is_err() {
            p.limited = true;
            return;
        }
    }
    if position_order(a, b) > 0 {
        std::mem::swap(&mut a, &mut b);
    }
    p.edges.push(Edge {
        a,
        b,
        nx: normal.x as f32,
        ny: normal.y as f32,
        nz: normal.z as f32,
        cut: cut as u32,
    });
}

unsafe extern "C" fn project_face(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: LineView::project lends the projection only to these
    // synchronous, non-reentrant callbacks.
    if let Some(p) = unsafe { arg.cast::<Projection>().as_mut() } {
        project_triangle(p, [a, b, c], rgb);
    }
}

fn project_triangle(p: &mut Projection, src: [V3; 3], rgb: u32) {
    if p.limited {
        return;
    }
    let [a, b, c] = src;
    let mut q = [V3::default(); 4];
    let n = near_clip(&p.camera, src, &mut q);
    if n < 3 {
        return;
    }
    let mut pts = [Projected::default(); 4];
    for i in 0..n {
        let pt = project(&p.camera, q[i]);
        if !pt.x.is_finite() || !pt.y.is_finite() || !pt.d.is_finite() {
            return;
        }
        pts[i] = pt;
        if p.bounds_only {
            grow(&mut p.box_, v(pt.x as f64, pt.y as f64));
        }
    }
    if p.bounds_only {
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
    let values: [f64; 4] = [
        canonical.x * 10000.0f64,
        canonical.y * 10000.0f64,
        canonical.z * 10000.0f64,
        dot3(a, canonical) * 100.0f64,
    ];
    for value in values {
        let coordinate = value.round().clamp(-2e9, 2e9) as i32;
        surface = (surface ^ coordinate as u32).wrapping_mul(16777619);
    }
    if surface == 0 {
        surface = 1u32;
    }
    for i in 1..n - 1 {
        depth_triangle(p, pts[0], pts[i], pts[i + 1], surface);
    }
    for i in 0..n {
        add_edge(p, pts[i], pts[(i + 1) % n], normal, rgb & 536870912 != 0);
    }
}

impl LineView {
    /// # Safety
    /// The editor owns its current drawing and library. Keep both
    /// unchanged during this synchronous scene traversal.
    unsafe fn project(&self, projection: &mut Projection) -> bool {
        let cam = self.pose();
        let mut book = SceneBook::default();
        let mut scene = Scene {
            lib: scene_library(),
            plan: plan(),
            triangle: Triangle::new(project_face),
            glass: Triangle::new(project_face),
            user: std::ptr::from_mut(projection).cast(),
            framing: cam.is(c"view", c"framing"),
            ceilings: cam.flag(c"showCeilings"),
            skip_terrain: true,
            ..Default::default()
        };
        if !cam.is_null() {
            scene.camera = camera_plan_point(cam, c"position");
            scene.camera_known = true;
        }
        if !projection.bounds_only && cam.has(c"section") {
            scene.book = book.as_mut_ptr();
        }
        let mut pose = if cam.is_null() {
            None
        } else {
            // SAFETY: take a fresh copy for each traversal. The section
            // builder can attach transient limits to this pose.
            let options = unsafe { render_settings_for(PlanRef::from_raw(scene.plan), cam) };
            let Some(mut pose) = cam.duplicate() else {
                return false;
            };
            apply_render_slices(options.view(), pose.edit());
            Some(pose)
        };
        let camera = pose.as_mut().map_or(null_mut(), json::Owned::as_mut_ptr);
        // SAFETY: projection and book are exclusively lent to this call.
        // Neither callback is retained. Both callbacks only project faces
        // and never dispatch a window message or enter the scene again.
        unsafe { build_view(&mut scene, camera) };
        !projection.limited
    }

    /// # Safety
    /// Keep the current editor scene unchanged throughout the traversal.
    unsafe fn extent(&self) -> Bounds {
        let mut p = Projection {
            bounds_only: true,
            camera: self.camera,
            ..Default::default()
        };
        if unsafe { self.project(&mut p) } {
            p.box_
        } else {
            Bounds::default()
        }
    }
}

/// # Safety
/// The current drawing and scene resources are readable on this thread.
pub(crate) unsafe fn sheet_view_extent(item: PlanRef<'_>) -> Bounds {
    if !on_editor_thread() {
        return Bounds::default();
    }
    let _guard = EditorGuard::enter();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(view) = LineView::read(drawing, item, linked_camera(drawing, item)) else {
        return Bounds::default();
    };
    unsafe { view.extent() }
}

/// # Safety
/// Supply a readable sheet item in a live editor scene, or null.
#[no_mangle]
pub unsafe extern "C" fn plot_extent(o: *mut Json) -> Bounds {
    if !on_editor_thread() || o.is_null() {
        return Bounds::default();
    }
    unsafe { sheet_view_extent(PlanRef::from_raw(o)) }
}

fn clip_axis(val: f64, delta: f64, lo: f64, hi: f64, start: &mut f64, end: &mut f64) -> bool {
    if fabs(delta) < 1e-12f64 {
        return val >= lo && val <= hi;
    }
    let a: f64 = (lo - val) / delta;
    let b: f64 = (hi - val) / delta;
    (*start) = fmax(*start, fmin(a, b));
    (*end) = fmin(*end, fmax(a, b));
    return (*end) > (*start);
}

fn visible_sample(p: &Projection, x: f64, y: f64, d: f64, cut: bool) -> bool {
    let i: i32 = floor(x) as i32;
    let j: i32 = floor(y) as i32;
    if i < 1 || j < 1 || i >= p.width - 1 || j >= p.height - 1 {
        return true;
    }
    let z: f64 = if (p.camera.perspective as i32) != 0 {
        (1.0f64 / fmax(1.0f64, 0.996f64 / fmax(1e-14f64, d) - 0.75f64))
    } else {
        (d + fmax(0.75f64, p.pixel * 1.5f64))
    };
    let width = p.width as usize;
    let center = j as usize * width + i as usize;
    let surface = p.surface[center];
    let mut seam = !cut && surface != 0;
    let mut visible = false;
    for mid in [center - width, center, center + width] {
        for k in mid - 1..=mid + 1 {
            visible |= z >= p.z[k] as f64;
            seam &= p.surface[k] == surface;
        }
        if visible && !seam {
            return true;
        }
    }
    if !visible {
        return false;
    }
    let sample = p.z[center] as f64
        + (p.z[center + 1] - p.z[center - 1]) as f64 * (x - i as f64 - 0.5) * 0.5
        + (p.z[center + width] - p.z[center - width]) as f64 * (y - j as f64 - 0.5) * 0.5;
    d > sample + if p.camera.perspective { d * 2e-5 } else { 0.02 }
}

fn append_segment(plot: &mut Plot, a: V, b: V, style: i32) {
    let limit = MAX_PLOT_SEGMENTS as usize;
    if plot.lines.len() == limit {
        plot.valid = false;
        return;
    }
    let len = plot.lines.len();
    if len == plot.lines.capacity()
        && plot
            .lines
            .try_reserve_exact(len.max(2048).min(limit - len))
            .is_err()
    {
        plot.valid = false;
        return;
    }
    plot.lines.push(Segment {
        x: a.x as f32,
        y: a.y as f32,
        u: b.x as f32,
        v: b.y as f32,
        style,
    });
}

fn emit_segment(plot: &mut Plot, p: &Projection, e: &Edge, t0: f64, t1: f64) {
    let first: V = v(e.a.x as f64, e.a.y as f64);
    let delta: V = sub(v(e.b.x as f64, e.b.y as f64), first);
    let a: V = add(first, mul(delta, t0));
    let b: V = add(first, mul(delta, t1));
    if dist(a, b) < p.pixel * 0.35f64 {
        return;
    }
    if e.cut != 0 {
        append_segment(plot, a, b, 2);
        return;
    }
    if !p.camera.horizontal {
        append_segment(plot, a, b, 0);
        return;
    }
    let grade: f64 = p.camera.grade;
    if (((a.y < grade) as i32) != ((b.y < grade) as i32)) {
        let m: V = add(a, mul(sub(b, a), (grade - a.y) / (b.y - a.y)));
        append_segment(plot, a, m, ((a.y < grade) as i32));
        append_segment(plot, m, b, ((b.y < grade) as i32));
    } else {
        append_segment(plot, a, b, ((a.y < grade) as i32));
    }
}

fn visible_edge(plot: &mut Plot, p: &Projection, e: &Edge) {
    let a: V = raster_point(p, e.a);
    let b: V = raster_point(p, e.b);
    let delta: V = sub(b, a);
    let mut t0: f64 = 0.0f64;
    let mut t1: f64 = 1.0f64;
    if !clip_axis(a.x, delta.x, 0.0f64, p.width as f64, &mut t0, &mut t1)
        || !clip_axis(a.y, delta.y, 0.0f64, p.height as f64, &mut t0, &mut t1)
    {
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
                    (e.a.d as f64) + ((e.b.d - e.a.d) as f64) * t,
                    e.cut != 0u32,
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
fn merge_lines(lines: &[Segment], pixel: f64) -> Option<Vec<PlotRun>> {
    let mut runs = Vec::new();
    runs.try_reserve_exact(lines.len()).ok()?;
    let eps = 0.02f64.min(pixel * 0.25);
    for s in lines {
        let mut a = v(s.x as f64, s.y as f64);
        let mut b = v(s.u as f64, s.v as f64);
        if dist(a, b) < eps * 0.1 {
            continue;
        }
        if a.x > b.x || (a.x == b.x && a.y > b.y) {
            std::mem::swap(&mut a, &mut b);
        }
        let u = unit(sub(b, a));
        runs.push(PlotRun {
            style: s.style,
            angle: (atan2(u.y, u.x) / 0.0001).round() as i32,
            offset: (cross(u, a) / eps).round(),
            start: dot(a, u),
            end: dot(b, u),
            a,
            b,
        });
    }
    crt_sort(&mut runs, |a, b| {
        a.style
            .cmp(&b.style)
            .then(a.angle.cmp(&b.angle))
            .then_with(|| compare_measure(a.offset, b.offset))
            .then_with(|| compare_measure(a.start, b.start))
    });
    runs.dedup_by(|next, prev| {
        if next.style != prev.style
            || next.angle != prev.angle
            || next.offset != prev.offset
            || next.start > prev.end + pixel * 0.5
        {
            return false;
        }
        if next.end > prev.end {
            prev.end = next.end;
            prev.b = next.b;
        }
        true
    });
    Some(runs)
}

/* Join adjacent spans while retaining exact endpoints. Work in projected
units so changing the sheet scale does not move the edges of a wall. */

fn merge_plot(plot: &mut Plot, pixel: f64) {
    if !plot.valid || plot.lines.len() < 2 {
        return;
    }
    let Some(runs) = merge_lines(&plot.lines, pixel) else {
        return;
    };
    plot.lines.clear();
    for r in runs {
        append_segment(plot, r.a, r.b, r.style);
    }
}

fn edge_facing(point: &Projected, edge: &Edge, cam: &PlotCamera) -> f64 {
    let mut direction: V3 = cam.forward;
    if cam.perspective {
        direction = plus(
            direction,
            times(cam.right, ((point.x as f64) * cam.aspect) / cam.focal),
        );
        direction = plus(direction, times(cam.up, (point.y as f64) / cam.focal));
    }
    return dot3(
        direction,
        V3 {
            x: edge.nx as f64,
            y: edge.ny as f64,
            z: edge.nz as f64,
        },
    );
}

/// # Safety
/// Keep the editor's scene and source document alive during both passes.
unsafe fn calculate_plot(plot: &mut Plot, view: LineView) -> bool {
    let extent = unsafe { view.extent() };
    if !extent.valid {
        return false;
    }
    let mut p = Projection {
        camera: view.camera,
        view: view.window(extent),
        ..Default::default()
    };
    plot.ext = p.view;
    let size = sub(p.view.hi, p.view.lo);
    if !size.x.is_finite() || !size.y.is_finite() || size.x <= 0. || size.y <= 0. {
        return false;
    }
    p.pixel = fmax(
        fmax(size.x, size.y) / 2400.,
        sqrt((size.x * size.y) / 4000000.),
    );
    if !p.pixel.is_finite() || p.pixel < 1e-10 {
        return false;
    }
    p.width = clamp(ceil(size.x / p.pixel), 1., 2400.) as i32;
    p.height = clamp(ceil(size.y / p.pixel), 1., 2400.) as i32;
    let Some(size) = (p.width as usize).checked_mul(p.height as usize) else {
        return false;
    };
    if p.z.try_reserve_exact(size).is_err() || p.surface.try_reserve_exact(size).is_err() {
        return false;
    }
    p.z.resize(size, f32::MIN);
    p.surface.resize(size, 0);
    if !unsafe { view.project(&mut p) } {
        return false;
    }
    if view.camera.horizontal {
        let right = v(view.camera.right.x, view.camera.right.z);
        // SAFETY: the caller keeps the drawing alive and unchanged.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        plot.labels = view_labels::sight_labels(drawing, view.pose(), right, &[], Some(plot.ext));
    }
    finish_projection(plot, p, extent)
}

fn finish_projection(plot: &mut Plot, mut p: Projection, extent: Bounds) -> bool {
    plot.valid = true;
    {
        crt_sort(&mut p.edges, edge_order);
        let mut i = 0;
        while i < p.edges.len() && plot.valid {
            let mut a = p.edges[i];
            let mut j = i + 1;
            let mut sharp = false;
            while j < p.edges.len() && edge_order(&a, &p.edges[j]).is_eq() {
                let b = &p.edges[j];
                let dot = (a.nx * b.nx + a.ny * b.ny + a.nz * b.nz) as f64;
                sharp |= dot.abs() < 0.8829476
                    || a.cut != b.cut
                    || (dot > 0.88
                        && edge_facing(&a.a, &a, &p.camera) * edge_facing(&a.a, b, &p.camera) < 0.);
                a.cut |= b.cut;
                j += 1;
            }
            if sharp || j == i + 1 {
                visible_edge(plot, &p, &a);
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
    let pixel = p.pixel;
    std::mem::drop(p);
    merge_plot(plot, pixel);
    return plot.valid;
}

/// # Safety
/// The current drawing and renderer are available to this editor thread.
/// Only the detached camera and private surface are used during the blit.
unsafe fn render_live(plot: &mut Plot, request: CameraRequest, aspect: f64) -> bool {
    let dimension = |n: f64| clamp(round(n), 1., 1600.) as i32;
    let w = dimension(1600. * aspect);
    let h = dimension(1600. / aspect);
    let Some(count) = gl::pixel_count(w, h) else {
        return false;
    };
    let Some(mut surface) = MemorySurface::dib(w, -h) else {
        return false;
    };
    if plot.pixels.try_reserve_exact(count).is_err() {
        return false;
    }
    let r = tagRECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    if !unsafe { request.paint(surface.dc(), r) } {
        return false;
    }
    // SAFETY: all GL and GDI commands on this private DC have completed.
    // The borrow ends before surface drop restores the original bitmap.
    let Some(pixels) = (unsafe { surface.pixels_mut() }) else {
        return false;
    };
    if pixels.len() != count {
        return false;
    }
    plot.pixels.extend_from_slice(pixels);
    plot.w = w;
    plot.h = h;
    true
}

fn sheet_plot(item: PlanRef<'_>) -> bool {
    matches!(item.text(c"kind").to_bytes(), b"view3d" | b"elevation")
}

fn live_plot(item: PlanRef<'_>) -> bool {
    item.is(c"kind", c"view3d") && !item.is(c"style", c"lines")
}

/// # Safety
/// Read the initialized document history on the editor thread.
unsafe fn plot_revision() -> u64 {
    unsafe { drawing_revision(app().doc.as_ptr()) }
}

/// # Safety
/// The drawing and its history are readable on the editor thread.
pub(crate) unsafe fn sheet_plot_stale(item: PlanRef<'_>) -> bool {
    if !on_editor_thread() || !sheet_plot(item) {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let stamp = plot_stamp(item, linked_camera(drawing, item));
    let previous = plot_cache().find(drawing.as_ptr() as usize, stamp);
    match previous.filter(|plot| plot.instance == app().doc.get().instance) {
        Some(plot) => plot.revision != unsafe { plot_revision() },
        None => !item.text(c"imageId").is_empty(),
    }
}

/// # Safety
/// Supply a live sheet item or null on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn plot_stale(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { sheet_plot_stale(PlanRef::from_raw(o)) }
}

enum PlotInput {
    Live(CameraRequest, f64),
    Lines(LineView),
}

impl PlotInput {
    fn read(drawing: PlanRef<'_>, item: PlanRef<'_>, camera: PlanRef<'_>) -> Option<Self> {
        if live_plot(item) {
            if camera.is_null() {
                return None;
            }
            Some(Self::Live(CameraRequest::capture(camera)?, aspect(item)))
        } else {
            Some(Self::Lines(LineView::read(drawing, item, camera)?))
        }
    }
}

/// # Safety
/// Run on the editor thread with a readable drawing and history. Copy
/// all inputs before entering GDI or OpenGL. No cache lock, sheet item
/// or camera reference is used across a drawing callback.
unsafe fn cached_plot(item: PlanRef<'_>, output: bool, refresh: bool) -> Option<Arc<Plot>> {
    if !sheet_plot(item) {
        return None;
    }
    let mark = DrawingMark::capture()?;
    let _guard = EditorGuard::enter();
    let revision = unsafe { plot_revision() };
    let instance = app().doc.get().instance;
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let camera = linked_camera(drawing, item);
    let stamp = plot_stamp(item, camera);
    let plan0 = drawing.as_ptr() as usize;
    let generation = {
        let mut cache = plot_cache();
        if refresh {
            cache.remove(plan0, stamp);
        } else if let Some(plot) = cache.find(plan0, stamp).filter(|p| p.instance == instance) {
            let always = item.is(c"kind", c"view3d") && item.flag(c"always");
            if plot.revision == revision || (!output && !always) {
                return Some(plot);
            }
        }
        cache.generation
    };
    let input = PlotInput::read(drawing, item, camera)?;
    let mut plot = Plot {
        plan0,
        instance,
        stamp,
        revision,
        live: matches!(input, PlotInput::Live(..)),
        ..Default::default()
    };
    // SAFETY: both inputs own their poses. The drawing guard keeps the
    // scene alive, including while the native context is being switched.
    let ok = match input {
        PlotInput::Live(request, ratio) => unsafe { render_live(&mut plot, request, ratio) },
        PlotInput::Lines(view) => unsafe { calculate_plot(&mut plot, view) },
    };
    if !ok || !mark.current() {
        return None;
    }
    let mut cache = plot_cache();
    cache.publish(generation, plot)
}

/// # Safety
/// The active drawing and its scene are live on the editor thread.
pub(crate) unsafe fn refresh_sheet_plot(item: PlanRef<'_>) -> bool {
    unsafe { cached_plot(item, true, true) }.is_some()
}

/// # Safety
/// Supply a readable sheet item or null on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn refresh_plot(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { refresh_sheet_plot(PlanRef::from_raw(o)) }
}

/// # Safety
/// Supply a readable sheet item or null on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn plot_segments(o: *mut Json, style: i32) -> i32 {
    if !on_editor_thread() {
        return -1;
    }
    let Some(plot) = (unsafe { cached_plot(PlanRef::from_raw(o), true, false) }) else {
        return -1;
    };
    plot.lines
        .iter()
        .filter(|s| style < 0 || s.style == style)
        .count() as i32
}

impl Plot {
    fn paint(&self, dc: &mut SavedDc, r: tagRECT, dpi: f64) -> bool {
        let Some((w, h)) = r.positive_extent() else {
            return false;
        };
        if !dc.clip(r) {
            return false;
        }
        if self.live {
            let Some(image) = Dib32::top_down(self.w, self.h, &self.pixels) else {
                return false;
            };
            return dc.stretch(r, image);
        }
        let size = sub(self.ext.hi, self.ext.lo);
        if !self.ext.valid || size.x <= 0. || size.y <= 0. || !dpi.is_finite() {
            return false;
        }
        let sx = f64::from(w) / size.x;
        let sy = f64::from(h) / size.y;
        let point = |x, y| {
            let bound = |v: f64| v.round().clamp(-8_000_000., 8_000_000.) as i32;
            tagPOINT {
                x: bound(f64::from(r.left) + (f64::from(x) - self.ext.lo.x) * sx),
                y: bound(f64::from(r.top) + (self.ext.hi.y - f64::from(y)) * sy),
            }
        };
        for style in 0..4 {
            let pen = if style == 1 {
                Pen::dashed(false, 0x666666)
            } else {
                let mm = if style >= 2 { 0.5 } else { 0.2 };
                let width = (dpi * mm / 25.4).round().max(1.) as i32;
                Pen::solid(width, 0x181b1c)
            };
            let Some(pen) = pen else {
                return false;
            };
            let Some(stroke) = dc.pen(&pen) else {
                return false;
            };
            for line in self.lines.iter().filter(|line| line.style == style) {
                let start = point(line.x, line.y);
                let end = point(line.u, line.v);
                if (start.x != end.x || start.y != end.y) && !stroke.segment(start, end) {
                    return false;
                }
            }
        }
        self.paint_labels(dc, &point, sy, dpi)
    }

    /// Text stands on its base line and covers the lines behind it.
    fn paint_labels(
        &self,
        dc: &mut SavedDc,
        point: &dyn Fn(f32, f32) -> tagPOINT,
        scale: f64,
        dpi: f64,
    ) -> bool {
        const INK: u32 = 0x181b1c;
        let width = (dpi * 0.13 / 25.4).round().max(1.) as i32;
        let Some(pen) = Pen::solid(width, INK) else {
            return false;
        };
        for label in &self.labels {
            let height = label.size * scale;
            if height < 1.5 {
                continue;
            }
            if let Some(ends) = label.lead {
                let [a, b] = ends.map(|p| point(p.x as f32, p.y as f32));
                let Some(stroke) = dc.pen(&pen) else {
                    return false;
                };
                if !stroke.segment(a, b) {
                    return false;
                }
            }
            let size = height.round().clamp(1., 4096.) as i32;
            let Some(font) = UiFont::new(-size, 0, 400, false, false, 4) else {
                return false;
            };
            let Some(mut run) = dc.font(&font) else {
                return false;
            };
            run.style(INK, 6 | 24, Some(0xffffff));
            for (at, line) in label.rows(-1.) {
                let mut at = point(at.x as f32, at.y as f32);
                at.y = at.y.saturating_add((height * 0.35).round() as i32);
                let text: Vec<u16> = line.to_string_lossy().encode_utf16().collect();
                if !text.is_empty() && !run.draw(at, &text) {
                    return false;
                }
            }
        }
        true
    }
}

/// # Safety
/// The destination is a live DC on the editor thread. The drawing
/// and scene are available until the requested plot has been rendered.
pub(crate) unsafe fn draw_sheet_plot(
    dc: *mut c_void,
    r: tagRECT,
    item: PlanRef<'_>,
    dpi: f64,
    output: bool,
) -> bool {
    if r.positive_extent().is_none() {
        return false;
    }
    let Some(plot) = (unsafe { cached_plot(item, output, false) }) else {
        return false;
    };
    // SAFETY: the plot is pinned independently of the cache until the
    // final stroke. Restore the original mapping and clipping on exit.
    let Some(mut target) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    plot.paint(&mut target, r, dpi) && target.restore()
}

/// # Safety
/// Supply a live DC and readable sheet item on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn draw_plot(
    dc: *mut c_void,
    r: tagRECT,
    o: *mut Json,
    dpi: f64,
    output: bool,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { draw_sheet_plot(dc, r, PlanRef::from_raw(o), dpi, output) }
}

fn sheet_plot_items(layout: PlanRef<'_>, cmd: i32) -> impl Iterator<Item = PlanRef<'_>> {
    std::iter::once(layout.field(c"master"))
        .chain(
            layout
                .field(c"sheets")
                .children()
                .map(|page| page.field(c"items")),
        )
        .flat_map(|list| list.children())
        .filter(move |&row| {
            sheet_plot(row)
                && match cmd {
                    LY_LIVE => live_plot(row),
                    LY_PLOTS => !live_plot(row),
                    _ => true,
                }
        })
}

/// # Safety
/// Run on the editor thread. The layout must remain readable until its
/// view list is copied. Later callbacks can replace sheets or their rows.
pub(crate) unsafe fn update_sheet_plots(layout: PlanRef<'_>, cmd: i32) -> bool {
    clear_plots(cmd);
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    // Copy only views requested by this command. Images, schedules and
    // other large sheet resources don't belong in the update list.
    let Some(items) = sheet_plot_items(layout, cmd)
        .map(PlanRef::duplicate)
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let mut ok = true;
    for item in items {
        if !mark.current() {
            return false;
        }
        // SAFETY: independent input. One missing camera must not prevent
        // the remaining views from updating.
        ok &= unsafe { cached_plot(item.view(), true, false) }.is_some();
    }
    ok
}

/// # Safety
/// Supply the editor's live layout or null on its owning thread.
#[no_mangle]
pub unsafe extern "C" fn update_plots(layout: *mut Json, cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { update_sheet_plots(PlanRef::from_raw(layout), cmd) }
}

#[test]
fn sheet_updates_keep_master_first_and_skip_embedded_images() {
    let source=json::Owned::from_bytes(br#"{"master":[{"id":"m","kind":"elevation"}],"sheets":[{"items":[{"id":"a","kind":"view3d"},{"id":"b","kind":"image"}]},{"items":[{"id":"c","kind":"view3d","style":"lines"},{"id":"d","kind":"elevation"}]}]}"#).unwrap();
    let ids = |cmd| {
        sheet_plot_items(source.view(), cmd)
            .map(|item| item.id())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(LY_UPDATE), [c"m", c"a", c"c", c"d"]);
    assert_eq!(ids(LY_LIVE), [c"a"]);
    assert_eq!(ids(LY_PLOTS), [c"m", c"c", c"d"]);
}

#[test]
fn a_retired_render_cannot_overwrite_the_current_sheet() {
    let mut cache = PlotCache::default();
    let first = cache.generation;
    cache.remove(4, 5);
    assert!(cache.publish(first, Plot::default()).is_none());
    let next = cache.generation;
    cache.clear(LY_LIVE);
    assert!(cache.publish(next, Plot::default()).is_none());
    assert!(cache.publish(cache.generation, Plot::default()).is_some());
}

#[cfg(test)]
mod plot_tests {
    use super::*;
    #[test]
    fn plot_inputs_resolve_saved_cameras_and_keep_an_independent_pose() {
        let mut drawing = json::Owned::from_bytes(
            br#"{"cameras":[{"id":"front","position":{"z":11},"target":{"z":3}}]}"#,
        )
        .unwrap();
        let mut sheet=json::Owned::from_bytes(br#"{"kind":"view3d","cameraId":"front","pose":{"position":{"z":12},"target":{"z":1}}}"#).unwrap();
        let request = {
            let plan = drawing.view();
            let item = sheet.view();
            LineView::read(plan, item, linked_camera(plan, item)).unwrap()
        };
        drawing.edit().unset(c"cameras");
        assert_eq!(request.pose().field(c"position").num(c"z"), 11.);
        assert_eq!(
            linked_camera(drawing.view(), sheet.view())
                .field(c"position")
                .num(c"z"),
            12.
        );
        sheet.edit().unset(c"pose");
        assert!(LineView::read(drawing.view(), sheet.view(), PlanRef::empty()).is_none());
    }

    #[test]
    fn cache_keeps_active_draws_alive_across_replacement_and_eviction() {
        let mut cache = PlotCache::default();
        let make = |stamp| Plot {
            plan0: 7,
            stamp,
            ..Default::default()
        };
        let first = cache.store(Plot {
            pixels: vec![45],
            ..make(0)
        });
        assert!(cache.find(8, 0).is_none());
        cache.store(make(0));
        assert_eq!(cache.next, 1);
        assert!(cache.find(7, 0).unwrap().pixels.is_empty());
        for i in 1..=MAX_PLOT_CACHE {
            cache.store(make(i as u64));
        }
        assert!(cache.find(7, 0).is_none());
        assert_eq!(first.pixels, [45]);
        cache.store(Plot {
            live: true,
            ..make(3)
        });
        cache.clear(LY_PLOTS);
        assert!(cache.find(7, 3).is_some());
        assert!(cache.find(7, 4).is_none());
        cache.clear(LY_LIVE);
        assert!(cache.find(7, 3).is_none());
    }

    #[test]
    fn overlapping_plot_lines_join_only_within_a_style() {
        let line = |x, u, style| Segment {
            x,
            y: 0.,
            u,
            v: 0.,
            style,
        };
        let lines = [
            line(10., 0., 1),
            line(3., 12., 1),
            line(0., 2., 2),
            line(12.4, 14., 1),
            line(14.6, 15., 1),
        ];
        let runs = merge_lines(&lines, 1.).unwrap();
        assert_eq!(runs.len(), 3);
        assert_eq!((runs[0].start, runs[0].end), (0., 14.));
    }
    #[test]
    fn clip_one_camera_corner() {
        let camera = PlotCamera {
            perspective: true,
            forward: V3 {
                x: 0.,
                y: 0.,
                z: 1.,
            },
            ..Default::default()
        };
        let mut clipped = [V3::default(); 4];
        let triangle = [
            V3::default(),
            V3 {
                x: 1.,
                y: 0.,
                z: 4.,
            },
            V3 {
                x: 0.,
                y: 1.,
                z: 4.,
            },
        ];
        assert_eq!(near_clip(&camera, triangle, &mut clipped), 4);
        assert!(clipped.iter().all(|v| v.z >= 2.));
    }
    #[test]
    fn hide_interior_seams_but_keep_cuts_and_silhouettes() {
        let mut projection = Projection {
            pixel: 1.,
            width: 5,
            height: 5,
            z: vec![1.; 25],
            surface: vec![7; 25],
            ..Default::default()
        };
        assert!(!visible_sample(&projection, 2., 2., 1., false));
        assert!(visible_sample(&projection, 2., 2., 1., true));
        projection.surface[6] = 3;
        assert!(visible_sample(&projection, 2., 2., 1., false));
        assert!(!visible_sample(&projection, 2., 2., -1., false));
    }
}
