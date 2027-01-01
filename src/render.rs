use crate::effects::{active_processors, film_response, zero_buffer, SkyShade};
use crate::json::Owned;
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::slice::ChunksExactMut;
use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc, Mutex, MutexGuard, PoisonError, RwLock,
};
use std::thread::{self, JoinHandle};

const WHITE: V3 = V3 {
    x: 1.0,
    y: 1.0,
    z: 1.0,
};
const ZERO: V3 = V3 {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};
const SUNLIGHT: V3 = V3 {
    x: 1.0,
    y: 0.93,
    z: 0.81,
};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn diff(a: V3, b: V3) -> V3 {
    V3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

fn tint(a: V3, b: V3) -> V3 {
    V3 {
        x: a.x * b.x,
        y: a.y * b.y,
        z: a.z * b.z,
    }
}

pub(crate) fn vector3(j: PlanRef<'_>) -> V3 {
    V3 {
        x: j.num(c"x"),
        y: j.num(c"y"),
        z: j.num(c"z"),
    }
}

fn component(a: V3, k: i32) -> f64 {
    match k {
        0 => a.x,
        1 => a.y,
        _ => a.z,
    }
}

#[derive(Copy, Clone)]
struct Facet {
    p: V3,
    ab: V3,
    ac: V3,
    color: u32,
    map: i32,
    image: i32,
}
/// A leaf holds `count` faces from `first`. When `count` is zero, `first` and
/// `second` are the child nodes.
#[derive(Copy, Clone)]
struct Branch {
    lo: V3,
    hi: V3,
    first: i32,
    count: i32,
    second: i32,
    axis: i32,
}
#[derive(Copy, Clone)]
struct Lens {
    eye: V3,
    forward: V3,
    right: V3,
    up: V3,
    scale: f64,
    ortho: bool,
}

/// The size of an image with at least one pixel, whose whole buffer can be
/// addressed. Buffers and copies take their lengths from here.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct ImageSize {
    width: i32,
    height: i32,
    pixels: usize,
}
impl ImageSize {
    fn new(width: i32, height: i32) -> Option<Self> {
        let pixels = gl::pixel_count(width, height)?;
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// Columns and rows. Neither is zero.
    fn sides(self) -> (usize, usize) {
        (self.width as usize, self.height as usize)
    }
}

/// Progress and cancellation, shared by the interface and every worker.
#[derive(Default)]
struct Control {
    cancel: AtomicI32,
    completed: AtomicI32,
    frames: AtomicI32,
    published: AtomicI32,
}
impl Control {
    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::Acquire) != 0
    }

    fn stop(&self) {
        self.cancel.store(1, Ordering::SeqCst);
    }
}

/// Plain settings for one frame. Nothing here changes while rows are traced.
#[derive(Copy, Clone)]
struct TraceSettings {
    command: i32,
    width: i32,
    height: i32,
    samples: i32,
    sample: i32,
    bounces: i32,
    transmission: i32,
    tone: i32,
    environment: f64,
    lighting: f64,
    shadow: f64,
    aperture: f64,
    focus: f64,
    near_clip: f64,
    peak: f64,
    exposure: f64,
    day: f64,
    hue_sin: f64,
    hue_cos: f64,
    saturation: f64,
    brightness: f64,
    lamp_shadows: bool,
    reflect: bool,
    opaque: bool,
    only_backdrop: bool,
    sun: V3,
    lens: Lens,
}
impl TraceSettings {
    fn new(command: i32, width: i32, height: i32, samples: i32, bounces: i32) -> Self {
        TraceSettings {
            command,
            width,
            height,
            samples,
            sample: 0,
            bounces,
            transmission: 0,
            tone: 0,
            environment: 0.0,
            lighting: 0.0,
            shadow: 0.0,
            aperture: 0.0,
            focus: 0.0,
            near_clip: 0.0,
            peak: 0.0,
            exposure: 1.0,
            day: 0.0,
            hue_sin: 0.0,
            hue_cos: 0.0,
            saturation: 0.0,
            brightness: 0.0,
            lamp_shadows: false,
            reflect: false,
            opaque: false,
            only_backdrop: false,
            sun: ZERO,
            lens: Lens {
                eye: ZERO,
                forward: ZERO,
                right: ZERO,
                up: ZERO,
                scale: 0.0,
                ortho: false,
            },
        }
    }

    fn panorama(&self) -> bool {
        self.command == PANORAMA_FILE
    }

    fn primary(&self, x: f64, y: f64) -> Ray {
        primary(&self.lens, self.width, self.height, self.panorama(), x, y)
    }
}

/// Everything the tracer reads.
struct TraceData {
    set: TraceSettings,
    sky: SceneSky,
    lights: Lamps,
    book: SceneBook,
    faces: Vec<Facet>,
    tree: Vec<Branch>,
}
impl TraceData {
    fn mesh(&self) -> Mesh3<'_> {
        Mesh3 {
            faces: &self.faces,
            tree: &self.tree,
        }
    }

    /// # Safety
    /// Every material image used by a face must be loaded,
    /// and must stay allocated and unchanged while the tracer is in use.
    unsafe fn tracer<'a>(&'a self, varied: bool, control: &'a Control) -> Tracer<'a> {
        let lights = self.lights.count.clamp(0, self.lights.lamps.len() as i32);
        Tracer {
            set: self.set,
            sky: self.sky.shade(),
            sunlight: tint(self.sky.light().tint, SUNLIGHT),
            intensity: self.sky.light().intensity,
            lights: &self.lights.lamps[..lights as usize],
            maps: TraceMaps::new(self.book.table()),
            mesh: self.mesh(),
            varied,
            control,
        }
    }
}

/// Pixel buffers for the rows being traced.
struct FrameBuffers {
    first_row: i32,
    rows: i32,
    capacity_rows: i32,
    output_first: i32,
    output_end: i32,
    pixels: Vec<u32>,
    filtered: Vec<u32>,
    surfaces: Option<Vec<u32>>,
    radiance: Option<Vec<f32>>,
}

// Scene building also calls C-compatible helpers that have no explicit
// context argument. Give them a read-only view of the job for this call.
// The catalog is the frozen resource bank. No pointer into preferences,
// UI selections or the active plan crosses to the worker.
#[derive(Clone, Copy)]
struct SceneInputs {
    library: Library,
    view: i32,
    lighting: LightSettings,
}

thread_local! {
    static INPUTS: Cell<Option<SceneInputs>> = const { Cell::new(None) };
}

pub(crate) fn rendering_copy() -> bool {
    INPUTS.get().is_some()
}

pub(crate) fn scene_library() -> Library {
    INPUTS.get().map_or_else(|| app().lib.get(), |s| s.library)
}

pub(crate) fn scene_view() -> i32 {
    INPUTS.get().map_or_else(|| app().view.get(), |s| s.view)
}

pub(crate) fn scene_lighting() -> Option<LightSettings> {
    INPUTS.get().map(|s| s.lighting)
}

/// A still, movie or live preview. One thread owns it at a time.
struct Job {
    control: Arc<Control>,
    data: TraceData,
    frame: FrameBuffers,
    fps: i32,
    limit: i32,
    view: i32,
    level: i32,
    strips: bool,
    denoising: bool,
    path: DrawingPath,
    inputs: SceneInputs,
    options: Owned,
    walk: Option<Owned>,
    model: Owned,
    camera: Owned,
    render: Owned,
    ground: Option<RenderTerrain>,
}
// SAFETY: a job moves whole, and only one thread uses it at a time. These
// are the fields that are not Send by themselves:
// - options, walk, model, camera and render are detached trees with no
//   other owner. Nothing in the editor points into them.
// - data.book owns its images. Its finishes name rows of the job's own
//   model or of the frozen catalog.
// - data.sky keeps its picture in an Arc of immutable data. The native
//   image fields of its header stay null.
// - ground holds the only count of its terrain, including the caches.
// - inputs.library names the frozen catalog. Nobody writes to it, and the
//   desktop keeps it until all render workers are joined.
// No window, graphics context or editor state is reachable from a job.
// Job is deliberately not Sync. Tracing helpers borrow TraceMaps instead.
unsafe impl Send for Job {}

impl Job {
    /// Copy the view, light settings and terrain that go with the model.
    /// Nothing here dispatches messages, so they all describe one moment.
    ///
    /// # Safety
    /// Create on the editor thread with a live catalog and preferences.
    /// The desktop must join workers before releasing its catalog.
    unsafe fn new(set: TraceSettings, model: Owned, camera: Owned) -> Box<Job> {
        Box::new(Job {
            control: Arc::default(),
            data: TraceData {
                set,
                sky: SceneSky::default(),
                lights: Lamps::default(),
                book: SceneBook::default(),
                faces: Vec::new(),
                tree: Vec::new(),
            },
            frame: FrameBuffers {
                first_row: 0,
                rows: 0,
                capacity_rows: 0,
                output_first: 0,
                output_end: 0,
                pixels: Vec::new(),
                filtered: Vec::new(),
                surfaces: None,
                radiance: None,
            },
            fps: 0,
            limit: 0,
            view: app().view.get(),
            level: app().level.get(),
            strips: false,
            denoising: false,
            path: DrawingPath::default(),
            inputs: SceneInputs {
                library: app().lib.get(),
                view: app().view.get(),
                lighting: LightSettings::capture(),
            },
            options: Owned::empty_object(),
            walk: None,
            model,
            camera,
            render: Owned::empty_object(),
            ground: RenderTerrain::capture(plan()),
        })
    }
}

const TRI_LIMIT: usize = 1000000;
const GLASS_BIT: u32 = 16777216;

/// Receives the triangles of a view through the scene callbacks.
struct Collector<'a> {
    faces: Vec<Facet>,
    failed: bool,
    opaque: bool,
    model: *mut Json,
    book: *mut MaterialBook,
    control: &'a Control,
}

/// # Safety
/// `data` must be the Collector given to build_view, with nothing else using it
/// during the call. Its book must be the one that assigned the colors.
unsafe extern "C" fn collect(data: *mut c_void, a: V3, b: V3, c: V3, mut color0: u32) {
    let j = &mut *data.cast::<Collector>();
    if j.failed || j.control.canceled() {
        return;
    }
    let ab = diff(b, a);
    let ac = diff(c, a);
    let n = normal3(ab, ac);
    if dot3(n, n) < 1e-17 {
        return;
    }
    if j.faces.len() >= TRI_LIMIT || !(dot3(n, n) + dot3(a, a)).is_finite() {
        j.failed = true;
        return;
    }
    let mut map = -1;
    let mut image = 0;
    if (color0 & 536870912) != 0 {
        color0 = 3749427;
    }
    // SAFETY: the scene builder lends its book exclusively for this
    // callback. Do not retain a record across image preparation.
    let Some(book) = (unsafe { SceneBook::borrow(j.book) }) else {
        j.failed = true;
        return;
    };
    if let Some(finish) = book.table().finish(color0) {
        let owner = PlanRef::from_raw(finish.owner);
        let props = owner.field(c"props");
        if props.is(c"render", c"image")
            && props.option(c"facesCamera", true)
            && crate::plants::catalog_plant(owner)
        {
            image = (color0 & 0xffffff) as i32 + 1;
        }
        color0 = finish.rgb | (color0 & GLASS_BIT);
        if let Some(m) = book.table().map(finish.map) {
            map = finish.map;
            if m.opacity < 0.5 || m.transmission > 0.5 {
                color0 |= GLASS_BIT;
            } else if *surface_override(
                j.model,
                finish.owner,
                fixed_cstr(&finish.slot).as_ptr().cast_mut(),
            ) != 0
            {
                color0 &= !GLASS_BIT;
            }
            if !m.prepared {
                let asset = PlanRef::from_raw(m.def)
                    .text(c"texture")
                    .to_bytes()
                    .starts_with(b"asset:");
                book.prepare(map, j.model, if asset { 512 } else { 256 }, false);
            }
        }
    }
    if j.opaque {
        color0 &= !GLASS_BIT;
    }
    // Grow by a fixed step. Doubling would waste up to half of a large model.
    if j.faces.len() == j.faces.capacity() {
        j.faces.reserve_exact(8192);
    }
    j.faces.push(Facet {
        p: a,
        ab,
        ac,
        color: color0,
        map,
        image,
    });
}

unsafe extern "C" fn glass(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    collect(data, a, b, c, rgb | GLASS_BIT);
}

fn enclose(branch: &mut Branch, q: V3) {
    if q.x < branch.lo.x {
        branch.lo.x = q.x;
    }
    if q.y < branch.lo.y {
        branch.lo.y = q.y;
    }
    if q.z < branch.lo.z {
        branch.lo.z = q.z;
    }
    if q.x > branch.hi.x {
        branch.hi.x = q.x;
    }
    if q.y > branch.hi.y {
        branch.hi.y = q.y;
    }
    if q.z > branch.hi.z {
        branch.hi.z = q.z;
    }
}

/* Split the longest centroid range, falling back to an even split for coincident triangles. */

/// `faces` is the part of the mesh that begins at `start`, and is not empty.
fn build_tree(
    faces: &mut [Facet],
    start: i32,
    depth: i32,
    tree: &mut Vec<Branch>,
    control: &Control,
) -> i32 {
    let n = faces.len();
    let mut b = Branch {
        lo: faces[0].p,
        hi: faces[0].p,
        first: start,
        count: n as i32,
        second: 0,
        axis: 0,
    };
    let far = |x| V3 { x, y: x, z: x };
    let mut centers = Branch {
        lo: far(1e+30),
        hi: far(-1e+30),
        ..b
    };
    for t in faces.iter() {
        enclose(&mut b, t.p);
        enclose(&mut b, plus(t.p, t.ab));
        enclose(&mut b, plus(t.p, t.ac));
        enclose(&mut centers, plus(times(t.p, 3.0), plus(t.ab, t.ac)));
    }
    let node = tree.len();
    tree.push(b);
    if n <= 8 || depth >= MAX_DEPTH || control.canceled() {
        return node as i32;
    }
    let size = diff(centers.hi, centers.lo);
    let k = if size.x > size.y {
        if size.x > size.z {
            0
        } else {
            2
        }
    } else if size.y > size.z {
        1
    } else {
        2
    };
    let mid = component(plus(centers.lo, centers.hi), k) / 2.0;
    let mut left = 0;
    for i in 0..n {
        let t = &faces[i];
        if component(t.p, k) * 3.0 + component(t.ab, k) + component(t.ac, k) < mid {
            faces.swap(i, left);
            left += 1;
        }
    }
    if left < n / 16 + 1 || left >= n - n / 16 {
        left = n / 2;
    }
    let (low, high) = faces.split_at_mut(left);
    let first = build_tree(low, start, depth + 1, tree, control);
    let second = build_tree(high, start + left as i32, depth + 1, tree, control);
    tree[node] = Branch {
        count: 0,
        first,
        second,
        axis: k,
        ..b
    };
    node as i32
}

#[derive(Copy, Clone, Default)]
struct Ray {
    origin: V3,
    dir: V3,
}
fn slab_hit(a: f64, b: f64, inv: f64, lo: &mut f64, hi: &mut f64) -> bool {
    let mut x = a * inv;
    let mut y = b * inv;
    if x > y {
        (x, y) = (y, x);
    }
    if x > *lo {
        *lo = x;
    }
    if y < *hi {
        *hi = y;
    }
    *hi >= *lo
}

fn inverse(x: f64) -> f64 {
    if fabs(x) < 1e-18 {
        1e+18f64.copysign(x)
    } else {
        1.0 / x
    }
}

const MAX_DEPTH: i32 = 36;

/// Triangles in tree order.
#[derive(Copy, Clone)]
struct Mesh3<'a> {
    faces: &'a [Facet],
    tree: &'a [Branch],
}
impl<'a> Mesh3<'a> {
    /// The nearest face within `range` and its distance. Shadow rays skip glass
    /// and stop at the first face they meet.
    fn hit(&self, ray: Ray, mut range: f64, shadow: bool) -> Option<(&'a Facet, f64)> {
        // Each level leaves at most one sibling waiting.
        let mut stack = [0; MAX_DEPTH as usize + 4];
        let mut top = if self.tree.is_empty() { 0 } else { 1 };
        let dir = ray.dir;
        let o = ray.origin;
        let inv = V3 {
            x: inverse(dir.x),
            y: inverse(dir.y),
            z: inverse(dir.z),
        };
        let mut best = None;
        while top != 0 {
            top -= 1;
            let b = &self.tree[stack[top] as usize];
            let mut lo = 5e-05;
            let mut hi = range;
            if !slab_hit(b.lo.x - o.x, b.hi.x - o.x, inv.x, &mut lo, &mut hi)
                || !slab_hit(b.lo.y - o.y, b.hi.y - o.y, inv.y, &mut lo, &mut hi)
                || !slab_hit(b.lo.z - o.z, b.hi.z - o.z, inv.z, &mut lo, &mut hi)
            {
                continue;
            }
            if b.count == 0 {
                let back = component(dir, b.axis) < 0.0;
                let (far, near) = if back {
                    (b.first, b.second)
                } else {
                    (b.second, b.first)
                };
                stack[top] = far;
                stack[top + 1] = near;
                top += 2;
                continue;
            }
            let first = b.first as usize;
            for t in &self.faces[first..first + b.count as usize] {
                if shadow && (t.color & GLASS_BIT) != 0 {
                    continue;
                }
                let p = normal3(dir, t.ac);
                let det = dot3(t.ab, p);
                if fabs(det) < 1e-11 {
                    continue;
                }
                let r = diff(o, t.p);
                let u = dot3(r, p) / det;
                if u < 0.0 || u > 1.0 {
                    continue;
                }
                let q = normal3(r, t.ab);
                let v0 = dot3(dir, q) / det;
                if v0 < 0.0 || u + v0 > 1.0 {
                    continue;
                }
                let d = dot3(t.ac, q) / det;
                if d <= 5e-05 || d >= range {
                    continue;
                }
                best = Some((t, d));
                if shadow {
                    return best;
                }
                range = d;
            }
        }
        best
    }
}

fn random01(state: &mut u32) -> f64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f64) * (1.0 / 4294967296.0)
}

fn random_direction(state: &mut u32) -> V3 {
    let a = random01(state) * 2.0 * 3.141592653589793;
    let y = random01(state) * 2.0 - 1.0;
    let r = (1.0 - y * y).sqrt();
    V3 {
        x: r * a.cos(),
        y,
        z: r * a.sin(),
    }
}

fn rgb_vector(c: u32) -> V3 {
    V3 {
        x: (((c >> 16) & 255) as f64) / 255.0,
        y: (((c >> 8) & 255) as f64) / 255.0,
        z: ((c & 255) as f64) / 255.0,
    }
}

/// A render worker borrows only scalar material settings and bounded
/// image slices. The editable material book stays with the scene owner.
struct TraceMaps<'a>(Vec<MaterialSample<'a>>);

impl<'a> TraceMaps<'a> {
    /// # Safety
    /// The book owns n initialized maps and their complete pixel and
    /// relief buffers. They must stay allocated and unchanged for 'a.
    unsafe fn new(book: MaterialTable<'a>) -> Self {
        Self(
            book.maps
                .iter()
                .map(|m| unsafe { MaterialSample::borrow(m) })
                .collect(),
        )
    }

    fn get(&self, index: i32) -> Option<&MaterialSample<'a>> {
        self.0.get(usize::try_from(index).ok()?)
    }
}

fn raised_normal(map: &MaterialSample<'_>, n: V3, uv: V) -> V3 {
    let m = map;
    let du = 1.0 / (m.width as f64);
    let dv = 1.0 / (m.height as f64);
    let u = map.height(add(uv, v(du, 0.0))) - map.height(sub(uv, v(du, 0.0)));
    let t = map.height(add(uv, v(0.0, dv))) - map.height(sub(uv, v(0.0, dv)));
    let level = fabs(n.y) > 0.9999;
    let tx = if level {
        V3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    } else {
        normalized(V3 {
            x: n.z,
            y: 0.0,
            z: -n.x,
        })
    };
    let ty = if level {
        V3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        }
    } else {
        normal3(n, tx)
    };
    let gradient = rotate(v(-u, t), m.angle);
    normalized(plus(
        n,
        times(
            plus(times(tx, gradient.x), times(ty, gradient.y)),
            m.bump * 1.8,
        ),
    ))
}

/// A read-only view of a job that every render worker borrows.
struct Tracer<'a> {
    set: TraceSettings,
    sky: SkyShade<'a>,
    sunlight: V3,
    intensity: f64,
    lights: &'a [Lamp],
    maps: TraceMaps<'a>,
    mesh: Mesh3<'a>,
    /// More than one sample reaches each pixel, so rays may vary at random.
    varied: bool,
    control: &'a Control,
}

impl Tracer<'_> {
    fn sky(&self, ray: V3) -> V3 {
        let set = &self.set;
        let z = fmax(1e-08, dot3(set.lens.forward, ray));
        let k = 0.5 / (z * fmax(0.001, set.lens.scale));
        let u = 0.5 + (k * dot3(ray, set.lens.right) * (set.height as f64)) / (set.width as f64);
        let v0 = 0.5 - k * dot3(ray, set.lens.up);
        let c = self.sky.color(ray, u, v0);
        times(tint(c, c), set.environment)
    }

    fn radiance(&self, mut ray: Ray, seed: &mut u32, mut surface_id: Option<&mut u32>) -> V3 {
        let set = &self.set;
        let mut flux = WHITE;
        let mut sum = ZERO;
        let mut panes = 0;
        let mut bounce = 0;
        while bounce <= set.bounces {
            let Some((facet, d)) = self.mesh.hit(ray, 1000000000000.0, false) else {
                return plus(sum, tint(flux, self.sky(ray.dir)));
            };
            let material = self.maps.get(facet.map);
            let mut n = normalized(normal3(facet.ab, facet.ac));
            let surface = plus(ray.origin, times(ray.dir, d));
            let mut rgb = facet.color & 16777215;
            let mut opacity = material.map_or(1.0, |m| m.opacity);
            if let Some(map) = material.filter(|m| m.has_pixels()) {
                let m = map;
                let uv = if m.flame {
                    card_uv(
                        surface,
                        n,
                        facet.p,
                        plus(facet.p, facet.ab),
                        plus(facet.p, facet.ac),
                    )
                } else {
                    map.uv(surface, n)
                };
                let pixel = map.color(uv);
                rgb = pixel & 16777215;
                opacity *= ((pixel >> 24) as f64) / 255.0;
                if m.bump > 0.0 {
                    n = raised_normal(map, n, uv);
                }
            }
            if dot3(n, ray.dir) > 0.0 {
                n = times(n, -1.0);
            }
            let transmission = material.map_or(0.0, |m| m.transmission);
            let mut pass = 1.0 - opacity * (1.0 - transmission);
            if (facet.color & GLASS_BIT) != 0 && pass < 0.01 {
                pass = 1.0;
            }
            if set.opaque && transmission > 0.0 {
                pass = 0.0;
            }
            if pass > 0.0 && panes < set.transmission && (pass >= 1.0 || random01(seed) < pass) {
                panes += 1;
                let reflect = 0.04 + 0.9 * (1.0 + dot3(ray.dir, n)).powf(5.0);
                if set.reflect && opacity > 0.01 && self.varied && random01(seed) < reflect {
                    ray.dir = diff(ray.dir, times(n, 2.0 * dot3(n, ray.dir)));
                } else if opacity > 0.01 {
                    flux = tint(
                        flux,
                        plus(
                            V3 {
                                x: 0.8,
                                y: 0.8,
                                z: 0.8,
                            },
                            times(rgb_vector(rgb), 0.2),
                        ),
                    );
                }
                ray.origin = plus(surface, times(ray.dir, 0.0003));
                continue;
            }
            if let Some(m) = material.filter(|m| m.glow > 0.0) {
                sum = plus(sum, times(tint(flux, rgb_vector(m.light)), m.glow));
            }
            if bounce == 0 {
                if let Some(id) = surface_id.as_deref_mut() {
                    let step = |x: f64| ((x + 1.0) * 31.0).round() as u32;
                    let normal = step(n.x) | (step(n.y) << 6) | (step(n.z) << 12);
                    *id = (rgb.wrapping_mul(2654435761) ^ normal).wrapping_add(2);
                }
            }
            let mut albedo = rgb_vector(rgb);
            albedo = tint(albedo, albedo);
            let p = plus(surface, times(n, 0.0003));
            if let Some(m) = material.filter(|m| set.reflect && m.rough < 0.95) {
                let gloss = clamp((1.0 - m.rough) * (0.055 + m.metal * 0.945), 0.0, 1.0);
                let direction = diff(ray.dir, times(n, 2.0 * dot3(n, ray.dir)));
                if bounce < set.bounces && random01(seed) < gloss {
                    flux = tint(
                        flux,
                        plus(times(WHITE, 1.0 - m.metal), times(albedo, m.metal)),
                    );
                    ray = Ray {
                        origin: p,
                        dir: normalized(plus(
                            direction,
                            times(random_direction(seed), m.rough * m.rough),
                        )),
                    };
                    if dot3(ray.dir, n) <= 0.0 {
                        ray.dir = direction;
                    }
                    bounce += 1;
                    continue;
                }
                if bounce == set.bounces && gloss > 0.01 {
                    let specular =
                        fmax(0.0, dot3(set.sun, direction)).powf(4.0 + 124.0 * (1.0 - m.rough));
                    let environment =
                        plus(self.sky(direction), times(SUNLIGHT, specular * set.day));
                    sum = plus(sum, times(tint(flux, environment), gloss));
                    albedo = times(albedo, 1.0 - gloss);
                }
            }
            flux = tint(flux, albedo);
            for l in self.lights {
                let delta = diff(l.point, p);
                let d2 = dot3(delta, delta);
                if d2 < 1e-05 || d2 >= l.range * l.range {
                    continue;
                }
                let distance = d2.sqrt();
                let dir = times(delta, 1.0 / distance);
                let mut facing = dot3(n, dir);
                if facing <= 0.0 {
                    continue;
                }
                if l.spot {
                    let dot = -dot3(dir, l.dir);
                    if dot <= l.cosine {
                        continue;
                    }
                    let edge = clamp(
                        (dot - l.cosine) / fmax(1e-05, l.dropoff * (1.0 - l.cosine)),
                        0.0,
                        1.0,
                    );
                    facing *= edge * edge * (3.0 - 2.0 * edge);
                }
                if l.shadows
                    && set.lamp_shadows
                    && self
                        .mesh
                        .hit(Ray { origin: p, dir }, distance - 0.001, true)
                        .is_some()
                {
                    continue;
                }
                let a = d2 / (l.range * l.range);
                let t = 1.0 - a * a;
                let gain = (facing * t * t * l.gain) / fmax(9.0, d2);
                sum = plus(sum, times(tint(flux, l.rgb), gain));
            }
            let mut sun = set.sun;
            if self.varied {
                sun = normalized(plus(sun, times(random_direction(seed), 0.00465)));
            }
            let mut light = dot3(sun, n);
            if light > 0.0 && sun.y > 0.0 && !set.only_backdrop {
                let ray = Ray {
                    origin: p,
                    dir: sun,
                };
                if set.shadow > 0.0 && self.mesh.hit(ray, 1000000000000.0, true).is_some() {
                    light *= 1.0 - set.shadow;
                }
                let gain = (light * 1.85 * self.intensity) / 2.6;
                sum = plus(sum, times(tint(flux, self.sunlight), gain));
            }
            if bounce == set.bounces {
                let fill = (0.06 + 0.51 * set.day) * (0.8 + 0.2 * n.y) * set.lighting;
                return plus(sum, times(flux, fill));
            }
            bounce += 1;
            sum = plus(sum, times(flux, 0.065 * set.lighting));
            ray = Ray {
                origin: p,
                dir: normalized(plus(n, random_direction(seed))),
            };
        }
        sum
    }

    /// Measure a coarse grid. Returns the exposure gain and the sample clamp, or
    /// nothing when the job is canceled.
    fn meter(&self) -> Option<(f64, f64)> {
        let set = &self.set;
        let mut values = [0.0; 1024];
        let mut seed = 7879;
        for (i, value) in values.iter_mut().enumerate() {
            if self.control.canceled() {
                return None;
            }
            let mut ray = set.primary(
                ((((i % 32) as f64) + 0.5) * (set.width as f64)) / 32.0,
                ((((i / 32) as f64) + 0.5) * (set.height as f64)) / 32.0,
            );
            if set.near_clip > 0.0 && !set.panorama() {
                let front = fmax(0.001, dot3(ray.dir, set.lens.forward));
                ray.origin = plus(ray.origin, times(ray.dir, set.near_clip / front));
            }
            *value = luminance(self.radiance(ray, &mut seed, None));
        }
        Some(exposure_gain(&mut values))
    }

    /// Trace rows until the queue is empty or the job is canceled.
    fn scanlines(&self, rows: &Mutex<RowQueue>, strip: &Strip) {
        loop {
            let row = lock(rows).next();
            let Some(row) = row else {
                return;
            };
            let y = row.index + strip.first_row;
            if self.control.canceled() || !self.trace_row(y, row) {
                return;
            }
            if y >= strip.output_first && y < strip.output_end {
                self.control.completed.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    /// Returns false when the job is canceled partway.
    fn trace_row(&self, y: i32, row: PixelRow) -> bool {
        let set = &self.set;
        let PixelRow {
            pixels,
            mut surfaces,
            mut radiance,
            ..
        } = row;
        for (x, pixel) in pixels.iter_mut().enumerate() {
            let mut seed = (y.wrapping_mul(set.width).wrapping_add(x as i32) as u32)
                .wrapping_add(1)
                .wrapping_mul(2654435761)
                .wrapping_add((set.sample as u32).wrapping_mul(2246822519));
            let mut rgb = ZERO;
            for s in 0..set.samples {
                if (s & 15) == 0 && self.control.canceled() {
                    return false;
                }
                let (a, b) = if self.varied {
                    (random01(&mut seed), random01(&mut seed))
                } else {
                    (0.5, 0.5)
                };
                let mut ray = set.primary((x as f64) + a, (y as f64) + b);
                let mut front = fmax(0.001, dot3(ray.dir, set.lens.forward));
                if set.aperture > 0.0 && self.varied && !set.lens.ortho && !set.panorama() {
                    let focus = plus(ray.origin, times(ray.dir, set.focus / front));
                    let angle = random01(&mut seed) * 2.0 * 3.141592653589793;
                    let r = random01(&mut seed).sqrt() * set.aperture;
                    ray.origin = plus(
                        ray.origin,
                        plus(
                            times(set.lens.right, r * angle.cos()),
                            times(set.lens.up, r * angle.sin()),
                        ),
                    );
                    ray.dir = normalized(diff(focus, ray.origin));
                    front = fmax(0.001, dot3(ray.dir, set.lens.forward));
                }
                if set.near_clip > 0.0 && !set.panorama() {
                    ray.origin = plus(ray.origin, times(ray.dir, set.near_clip / front));
                }
                let id = if s == 0 {
                    surfaces.as_deref_mut().map(|ids| &mut ids[x])
                } else {
                    None
                };
                let mut c = self.radiance(ray, &mut seed, id);
                let energy = luminance(c);
                if set.peak > 0.0 && energy > set.peak {
                    c = times(c, set.peak / energy);
                }
                rgb = plus(rgb, c);
            }
            if let Some(total) = radiance.as_deref_mut() {
                let total = &mut total[x * 3..x * 3 + 3];
                total[0] += rgb.x as f32;
                total[1] += rgb.y as f32;
                total[2] += rgb.z as f32;
                rgb = times(
                    V3 {
                        x: total[0] as f64,
                        y: total[1] as f64,
                        z: total[2] as f64,
                    },
                    set.exposure / ((set.sample + 1) as f64),
                );
            } else {
                rgb = times(rgb, set.exposure / (set.samples as f64));
            }
            *pixel = display_color(set, rgb);
            if (x & 31) == 31 && self.control.canceled() {
                return false;
            }
        }
        true
    }
}

fn display_color(set: &TraceSettings, mut rgb: V3) -> u32 {
    if set.saturation != 1.0 || set.hue_sin != 0.0 || set.hue_cos != 1.0 {
        let val = dot3(
            rgb,
            V3 {
                x: 0.299,
                y: 0.587,
                z: 0.114,
            },
        );
        let a = (rgb.z - val) * 0.565;
        let b = (rgb.x - val) * 0.713;
        let u = set.saturation * (a * set.hue_cos - b * set.hue_sin);
        let v0 = set.saturation * (b * set.hue_cos + a * set.hue_sin);
        rgb = V3 {
            x: val + 1.403 * v0,
            y: val - 0.344 * u - 0.714 * v0,
            z: val + 1.77 * u,
        };
    }
    rgb = times(rgb, set.brightness);
    let channel = |x| (255.0 * film_response(x, set.tone).sqrt() + 0.5) as i32;
    ((channel(rgb.x) << 16) | (channel(rgb.y) << 8) | channel(rgb.z)) as u32
}

fn primary(l: &Lens, width: i32, height: i32, panorama: bool, x: f64, y: f64) -> Ray {
    let width = width as f64;
    let height = height as f64;
    if panorama {
        let a = ((2.0 * x) / width - 1.0) * 3.141592653589793;
        let p = (0.5 - y / height) * 3.141592653589793;
        let mut dir = plus(
            times(l.forward, a.cos() * p.cos()),
            times(l.right, a.sin() * p.cos()),
        );
        dir.y = p.sin();
        return Ray { origin: l.eye, dir };
    }
    let offset = plus(
        times(l.right, ((2.0 * x - width) * l.scale) / height),
        times(l.up, ((height - 2.0 * y) * l.scale) / height),
    );
    if l.ortho {
        Ray {
            origin: plus(l.eye, offset),
            dir: l.forward,
        }
    } else {
        Ray {
            origin: l.eye,
            dir: normalized(plus(l.forward, offset)),
        }
    }
}

// Take the geometric mean below the brightest two percent. The light
// meter and the sample clamp use the same scene brightness.

/// Returns the exposure gain and the sample clamp. Reorders `values`.
fn exposure_gain(values: &mut [f64]) -> (f64, f64) {
    let mut n = 0;
    for i in 0..values.len() {
        if values[i].is_finite() {
            values[n] = fmax(values[i], 1e-05);
            n += 1;
        }
    }
    if n == 0 {
        return (1.0, 8.0);
    }
    let values = &mut values[..n];
    values.sort_unstable_by(f64::total_cmp);
    let n = fmax(1.0, ((n as f64) * 0.98).floor()) as usize;
    let mut sum = 0.0;
    for x in &values[..n] {
        sum += x.ln();
    }
    let avg = (sum / (n as f64)).exp();
    let dim = if avg < 0.02 {
        (avg / 0.02).powf(0.25)
    } else {
        1.0
    };
    (
        clamp((0.2 * dim) / avg, 0.05, 24.0),
        clamp(avg * 12.0, 0.6, 16.0),
    )
}

/// # Safety
/// `values` must hold `count0` initialized numbers that nothing else is using,
/// and `limit` must be writable.
#[no_mangle]
pub unsafe extern "C" fn trace_exposure(values: *mut f64, count0: i32, limit: *mut f64) -> f64 {
    let values = if count0 > 0 && !values.is_null() {
        core::slice::from_raw_parts_mut(values, count0 as usize)
    } else {
        &mut []
    };
    let (gain, peak) = exposure_gain(values);
    *limit = peak;
    gain
}

fn luminance(v0: V3) -> f64 {
    dot3(
        v0,
        V3 {
            x: 0.2126,
            y: 0.7152,
            z: 0.0722,
        },
    )
}

/// # Safety
/// The scene must be collected, so that the job's material images are final.
unsafe fn meter_scene(job: &mut Job) {
    let varied = job.data.set.samples > 1 || job.frame.radiance.is_some();
    // SAFETY: the job owns the sky and materials, and is borrowed until this ends.
    let Some((gain, peak)) = job.data.tracer(varied, &job.control).meter() else {
        return;
    };
    job.data.set.peak = peak;
    if job.render.view().flag(c"autoExposure") {
        job.data.set.exposure *= gain;
    }
}

/// One image row with its optional side buffers.
struct PixelRow<'a> {
    index: i32,
    pixels: &'a mut [u32],
    surfaces: Option<&'a mut [u32]>,
    radiance: Option<&'a mut [f32]>,
}
/// Gives out each row once. A worker owns the rows it takes, so no two workers
/// can write the same pixel.
struct RowQueue<'a> {
    next: i32,
    pixels: ChunksExactMut<'a, u32>,
    surfaces: Option<ChunksExactMut<'a, u32>>,
    radiance: Option<ChunksExactMut<'a, f32>>,
}
impl<'a> RowQueue<'a> {
    /// Clears the surface numbers, which the denoiser reads after the pass.
    fn new(frame: &'a mut FrameBuffers, width: i32) -> Self {
        let width = width as usize;
        let size = width * frame.rows as usize;
        RowQueue {
            next: 0,
            pixels: frame.pixels[..size].chunks_exact_mut(width),
            surfaces: frame.surfaces.as_mut().map(|ids| {
                let ids = &mut ids[..size];
                ids.fill(0);
                ids.chunks_exact_mut(width)
            }),
            radiance: frame
                .radiance
                .as_mut()
                .map(|total| total[..size * 3].chunks_exact_mut(width * 3)),
        }
    }
}
impl<'a> Iterator for RowQueue<'a> {
    type Item = PixelRow<'a>;
    fn next(&mut self) -> Option<PixelRow<'a>> {
        let pixels = self.pixels.next()?;
        let index = self.next;
        self.next += 1;
        Some(PixelRow {
            index,
            pixels,
            surfaces: self.surfaces.as_mut().and_then(Iterator::next),
            radiance: self.radiance.as_mut().and_then(Iterator::next),
        })
    }
}

/// Where the traced rows lie in the image, and which of them count as progress.
struct Strip {
    first_row: i32,
    output_first: i32,
    output_end: i32,
}

/// # Safety
/// The scene must be collected, so that the job's material images are final.
unsafe fn render_frame(job: &mut Job) {
    let varied = job.data.set.samples > 1 || job.frame.radiance.is_some();
    // SAFETY: the job owns the sky and materials. It stays borrowed until the
    // scope below has joined every worker.
    let tracer = job.data.tracer(varied, &job.control);
    let strip = Strip {
        first_row: job.frame.first_row,
        output_first: job.frame.output_first,
        output_end: job.frame.output_end,
    };
    let rows = Mutex::new(RowQueue::new(&mut job.frame, tracer.set.width));
    let work = || tracer.scanlines(&rows, &strip);
    let helpers = active_processors().saturating_sub(1).min(15);
    thread::scope(|scope| {
        for _ in 0..helpers {
            if thread::Builder::new().spawn_scoped(scope, &work).is_err() {
                break;
            }
        }
        work();
    });
}

/* Smooth low-sample indirect light across coplanar surfaces. The material,
normal and local color difference keep silhouettes and shadow edges sharp. */

/// `keys` number the surface behind each pixel. Panoramas wrap sideways.
fn smooth_surfaces(
    width: usize,
    wrap: bool,
    pixels: &[u32],
    keys: &[u32],
    out: &mut [u32],
    control: &Control,
) {
    let split = |p: u32| {
        [
            ((p >> 16) & 255) as i32,
            ((p >> 8) & 255) as i32,
            (p & 255) as i32,
        ]
    };
    let w = width as i32;
    let rows = out.len() / width;
    for (y, out) in out.chunks_exact_mut(width).enumerate() {
        if control.canceled() {
            return;
        }
        for (x, out) in out.iter_mut().enumerate() {
            let i = y * width + x;
            let key = keys[i];
            let p = pixels[i];
            if key == 0 {
                *out = p;
                continue;
            }
            let [r, g, b] = split(p);
            let mut sum = [0; 3];
            let mut total = 0;
            for row in y.saturating_sub(2)..(y + 3).min(rows) {
                let dy = row.abs_diff(y) as i32;
                for dx in -2..=2i32 {
                    let mut col = x as i32 + dx;
                    if wrap {
                        col = (col + w) % w;
                    } else if col < 0 || col >= w {
                        continue;
                    }
                    let q = row * width + col as usize;
                    if keys[q] != key {
                        continue;
                    }
                    let [a, c, d] = split(pixels[q]);
                    let delta = (a - r).abs() + (c - g).abs() + (d - b).abs();
                    if delta > 140 {
                        continue;
                    }
                    let weight = (4 - dx.abs()) * (4 - dy) * (141 - delta);
                    sum[0] += weight * a;
                    sum[1] += weight * c;
                    sum[2] += weight * d;
                    total += weight;
                }
            }
            // The pixel itself always counts, so the total is never zero.
            *out = (((sum[0] / total) << 16) | ((sum[1] / total) << 8) | (sum[2] / total)) as u32;
        }
    }
}

fn denoise(job: &mut Job) {
    let set = &job.data.set;
    let frame = &mut job.frame;
    let Some(keys) = &frame.surfaces else {
        return;
    };
    if job.control.canceled() {
        return;
    }
    let width = set.width as usize;
    let size = width * frame.rows as usize;
    if frame.filtered.is_empty() {
        // Without room for a second image, this one is left unsmoothed.
        let Some(filtered) = zero_buffer(frame.pixels.len()) else {
            return;
        };
        frame.filtered = filtered;
    }
    smooth_surfaces(
        width,
        set.panorama(),
        &frame.pixels[..size],
        &keys[..size],
        &mut frame.filtered[..size],
        &job.control,
    );
    core::mem::swap(&mut frame.pixels, &mut frame.filtered);
}

// Two rows on each side let the denoiser use the same neighborhood at a
// strip boundary. The encoder only sees the requested output, never padding.
struct TraceRows<'a>(&'a mut Job);

impl crate::webp::RowSource for TraceRows<'_> {
    fn rows(&mut self, first: usize, count: usize) -> Option<&[u8]> {
        let job = &mut *self.0;
        let height = usize::try_from(job.data.set.height).ok()?;
        let width = usize::try_from(job.data.set.width).ok()?;
        let last = first.checked_add(count)?;
        if job.control.canceled() || count == 0 || width == 0 || last > height {
            return None;
        }
        let frame = &mut job.frame;
        let pad = if frame.surfaces.is_some() { 2 } else { 0 };
        let start = first.saturating_sub(pad);
        let end = last.saturating_add(pad).min(height);
        let rows = i32::try_from(end - start).ok()?;
        if rows > frame.capacity_rows || (end - start).checked_mul(width)? > frame.pixels.len() {
            return None;
        }
        frame.output_first = first as i32;
        frame.output_end = last as i32;
        frame.first_row = start as i32;
        frame.rows = rows;
        // SAFETY: draw_sequence constructs this reader only after collection.
        // The scene is exclusively borrowed while its workers trace this strip.
        unsafe {
            render_frame(job);
        }
        denoise(job);
        if job.control.canceled() {
            return None;
        }
        let pixels = job
            .frame
            .pixels
            .get((first - start) * width..(last - start) * width)?;
        Some(bgra_bytes(pixels))
    }
}

fn aim(panorama: bool, pos: V3, target: V3, fov: f64, ortho: bool) -> Lens {
    let mut forward = diff(target, pos);
    if panorama {
        forward.y = 0.0;
    }
    forward = normalized(forward);
    if dot3(forward, forward) < 0.5 {
        forward = V3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
    }
    let mut right = normalized(normal3(
        forward,
        V3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        },
    ));
    if dot3(right, right) < 0.5 {
        right = V3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        };
    }
    Lens {
        eye: pos,
        forward,
        right,
        up: normal3(right, forward),
        scale: if ortho {
            fov / 2.0
        } else {
            ((clamp(fov, 10.0, 130.0) * (3.141592653589793 / 180.0)) / 2.0).tan()
        },
        ortho,
    }
}

#[derive(Copy, Clone, Default)]
struct PointerRay {
    ray: Ray,
    distance: f64,
    clip: f64,
    surface: u32,
    normal: V3,
    member: *mut Timber,
    nearest: Timber,
    wood: bool,
    far_clip: f64,
}

/// Distance along the ray to a triangle, and the triangle's edge vectors.
fn pointer_hit(ray: Ray, a: V3, b: V3, c: V3) -> Option<(f64, V3, V3)> {
    let ab = diff(b, a);
    let ac = diff(c, a);
    let p = normal3(ray.dir, ac);
    let det = dot3(ab, p);
    if fabs(det) < 1e-12 {
        return None;
    }
    let r = diff(ray.origin, a);
    let q = normal3(r, ab);
    let u = dot3(r, p) / det;
    let v0 = dot3(ray.dir, q) / det;
    if u < 0.0 || v0 < 0.0 || u + v0 > 1.0 {
        return None;
    }
    Some((dot3(ac, q) / det, ab, ac))
}

/// # Safety
/// `data` must be the PointerRay given to build_view, with nothing else using it
/// during the call. Its `member` must be null or the timber being drawn.
unsafe extern "C" fn closest_model(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let mouse = &mut *data.cast::<PointerRay>();
    if (rgb & 134217728) != 0 || ((mouse.surface & 268435456) != 0 && (rgb & 268435456) == 0) {
        return;
    }
    let Some((d, ab, ac)) = pointer_hit(mouse.ray, a, b, c) else {
        return;
    };
    let bound = if (rgb & 268435456) != 0 && (mouse.surface & 268435456) == 0 {
        mouse.far_clip
    } else {
        mouse.distance
    };
    if d > mouse.clip && d < bound {
        mouse.distance = d;
        mouse.surface = rgb;
        mouse.wood = !mouse.member.is_null();
        if mouse.wood {
            mouse.nearest = *mouse.member;
        }
        let normal = normalized(normal3(ab, ac));
        mouse.normal = if dot3(mouse.ray.dir, normal) > 0.0 {
            times(normal, -1.0)
        } else {
            normal
        };
    }
}

/// Finds nothing off the editor thread.
///
/// # Safety
/// The drawing, active scene and library must be live for the synchronous
/// triangle pass. No references to the ray or book escape that pass.
pub(crate) unsafe fn walk_target(start: V3, direction: V3) -> Option<V3> {
    if !editor_available() || dot3(direction, direction) < 1e-10 {
        return None;
    }
    let mut pick = PointerRay {
        ray: Ray {
            origin: start,
            dir: normalized(direction),
        },
        distance: 1200.,
        clip: 0.01,
        ..Default::default()
    };
    let mut book = SceneBook::default();
    let mut scene = Scene {
        lib: app().lib.get(),
        plan: plan(),
        triangle: Triangle::new(closest_model),
        user: (&raw mut pick).cast(),
        ceilings: true,
        glass: Triangle::new(closest_model),
        book: book.as_mut_ptr(),
        camera: v(start.x, start.z),
        camera_known: true,
        ..Default::default()
    };
    unsafe { build_view(&mut scene, null_mut()) };
    let ceiling = book
        .table()
        .finish(pick.surface)
        .is_some_and(|r| fixed_cstr(&r.slot) == c"ceiling");
    (pick.distance < 1200. && pick.normal.y >= 0.7 && !ceiling)
        .then(|| plus(start, times(pick.ray.dir, pick.distance)))
}

/// # Safety
/// The current view is live. A non-null output must accept a V3.
#[no_mangle]
pub unsafe extern "C" fn walk_surface(start: V3, direction: V3, hit: *mut V3) -> bool {
    if hit.is_null() {
        return false;
    }
    let Some(target) = (unsafe { walk_target(start, direction) }) else {
        return false;
    };
    unsafe { hit.write(target) };
    true
}

fn camera_lens(camera: PlanRef<'_>) -> Lens {
    aim(
        false,
        vector3(camera.field(c"position")),
        vector3(camera.field(c"target")),
        camera.num(c"fov"),
        camera.is(c"kind", c"orthographic"),
    )
}

/// Project a move handle with the same lens used for selection. The two
/// basis vectors span one screen pixel at the handle's depth.
pub(crate) unsafe fn project_grip(center: V3) -> Option<(V, V3, V3)> {
    let (w, h) = (app().width.get() as f64, app().height.get() as f64);
    if w <= 0. || h <= 0. || app().view.get() == PLAN_VIEW {
        return None;
    }
    let camera = unsafe { captured_camera() };
    let lens = camera_lens(camera.view());
    let p = diff(center, lens.eye);
    let depth = if lens.ortho {
        1.
    } else {
        dot3(p, lens.forward)
    };
    if depth <= 0.001 || lens.scale <= 0. {
        return None;
    }
    let scale = 2. * depth * lens.scale / h;
    let pixel = v(
        w * 0.5 + dot3(p, lens.right) / scale,
        h * 0.5 - dot3(p, lens.up) / scale,
    );
    Some((pixel, times(lens.right, scale), times(lens.up, scale)))
}

fn ray_for_pixel(camera: PlanRef<'_>, width: i32, height: i32, pixel: V) -> Option<(V3, V3)> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let lens = camera_lens(camera);
    let ray = primary(&lens, width, height, false, pixel.x + 0.5, pixel.y + 0.5);
    Some((ray.origin, ray.dir))
}

/// There is no ray in a plan view, or off the editor thread.
///
/// # Safety
/// On the editor thread, the drawing and lens must be live.
pub(crate) unsafe fn camera_ray(pixel: V) -> Option<(V3, V3)> {
    if !editor_available() {
        return None;
    }
    let (width, height) = (app().width.get(), app().height.get());
    if width <= 0 || height <= 0 || app().view.get() == PLAN_VIEW {
        return None;
    }
    let camera = unsafe { captured_camera() };
    ray_for_pixel(camera.view(), width, height, pixel)
}

/// # Safety
/// The editor view must be live. Non-null outputs are writable V3 records.
#[no_mangle]
pub unsafe extern "C" fn view_ray(pixel: V, position: *mut V3, direction: *mut V3) -> bool {
    if position.is_null() || direction.is_null() {
        return false;
    }
    let Some((eye, dir)) = (unsafe { camera_ray(pixel) }) else {
        return false;
    };
    unsafe {
        position.write(eye);
        direction.write(dir);
    }
    true
}

fn hit_room(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    owner: PlanRef<'_>,
    slot: &std::ffi::CStr,
    point: V,
) -> i32 {
    let faces = DetectedFaces::new(drawing, level.id());
    if matches!(slot.to_bytes(), b"left" | b"right") {
        nearest_room(
            faces.edges(),
            owner.as_ptr().cast_mut(),
            slot == c"left",
            point,
        )
    } else {
        let q = if owner.has(c"x") { owner.xy() } else { point };
        faces.room_at(q).map_or(-1, |i| i as i32)
    }
}

/// # Safety
/// The editor lends its active drawing, lens, preferences and catalog to
/// this pass. The returned identities are valid only in that same scene.
unsafe fn model_pick(x: i32, y: i32, select_member: bool) -> Option<PaintHit> {
    let mark = DrawingMark::capture()?;
    let editor = app();
    let (width, height, view) = (editor.width.get(), editor.height.get(), editor.view.get());
    if width <= 0 || height <= 0 || view == PLAN_VIEW || view == FRAME_VIEW && !select_member {
        return None;
    }
    let mut camera = unsafe { captured_camera() };
    let options = unsafe { active_render_settings() };
    unsafe { apply_display_slices(options.view(), camera.edit()) };
    let ortho = camera.view().is(c"kind", c"orthographic");
    let walk = view == WALK_VIEW;
    let overview = view == FLOOR_VIEW;
    let lens = camera_lens(camera.view());
    let ray = primary(
        &lens,
        width,
        height,
        false,
        f64::from(x) + 0.5,
        f64::from(y) + 0.5,
    );
    let factor = fmax(0.001, dot3(lens.forward, ray.dir));
    let distance = editor.distance.get();
    let far = fmax(1600., 4. * distance);
    let clip = if ortho {
        -far
    } else {
        near_clip(walk, distance, camera.view())
    };
    let mut pick = PointerRay {
        ray,
        distance: far / factor,
        far_clip: far / factor,
        clip: clip / factor,
        ..Default::default()
    };
    let mut book = SceneBook::default();
    let mut scene = Scene {
        lib: editor.lib.get(),
        plan: plan(),
        triangle: Triangle::new(closest_model),
        user: (&raw mut pick).cast(),
        framing: view == FRAME_VIEW,
        ceilings: walk,
        only_level: if overview {
            unsafe { level_id() }
        } else {
            null_mut()
        },
        omit_roofs: overview,
        glass: Triangle::new(closest_model),
        book: book.as_mut_ptr(),
        xray: editor.mep_xray.get() && view != FRAME_VIEW,
        camera: v(lens.eye.x, lens.eye.z),
        camera_known: true,
        ..Default::default()
    };
    if select_member {
        scene.drawing_member = &raw mut pick.member;
    }
    // The scene only calls closest_model with this stack-owned ray.
    unsafe {
        draw_ground(&mut scene, camera.as_mut_ptr(), editor.level.get(), walk);
        build_view(&mut scene, camera.as_mut_ptr());
    }
    if !mark.current() {
        return None;
    }
    let position = plus(ray.origin, times(ray.dir, pick.distance));
    let mut hit = PaintHit {
        at: v(position.x, position.z),
        room: -1,
        normal: pick.normal,
        elevation: position.y,
        distance: pick.distance,
        ..Default::default()
    };
    if pick.wood && select_member {
        hit.owner = unsafe { timber_pick(&mut pick.nearest) };
        hit.level = pick.nearest.level;
        return (!hit.owner.is_null() && mark.current()).then_some(hit);
    }
    let table = book.table();
    let finish = table.finish(pick.surface)?;
    if finish.level.is_null() {
        return None;
    }
    hit.owner = finish.owner;
    hit.level = finish.level;
    hit.room = finish.room;
    hit.molding = finish.molding;
    hit.source = table.definition(finish.map);
    hit.slot = finish.slot;
    let slot = fixed_cstr(&finish.slot);
    let ground = hit.owner.is_null() && slot == c"ground";
    if !ground && hit.room < 0 {
        // The finish owns a copy of its slot. Its identities point into
        // the live scene, never into the temporary face graph.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = unsafe { PlanRef::from_raw(hit.level) };
        let owner = unsafe { PlanRef::from_raw(hit.owner) };
        hit.room = hit_room(drawing, level, owner, slot, hit.at);
    }
    (!hit.owner.is_null() || hit.room >= 0 || ground).then_some(hit)
}

/// # Safety
/// Use the result only while the active drawing and catalog remain live.
pub(crate) unsafe fn surface_pick(x: i32, y: i32) -> Option<PaintHit> {
    unsafe { model_pick(x, y, false) }
}

/// # Safety
/// The scene must be live and picked null or writable for one full hit.
#[no_mangle]
pub unsafe extern "C" fn view_surface(x: i32, y: i32, picked: *mut PaintHit) -> bool {
    if picked.is_null() {
        return false;
    }
    let Some(hit) = (unsafe { surface_pick(x, y) }) else {
        return false;
    };
    unsafe { picked.write(hit) };
    true
}

/// Selects nothing off the editor thread.
///
/// # Safety
/// On the editor thread, the drawing, lens and catalog must be live.
#[no_mangle]
pub unsafe extern "C" fn model_selection(x: i32, y: i32, extend: bool) -> bool {
    if !editor_available() {
        return false;
    }
    let mut o: *mut Json = room_card_hit(x, y);
    let mut hit = PaintHit::default();
    if o.is_null() {
        if let Some(found) = model_pick(x, y, true) {
            hit = found;
            o = pick_porch_steps(hit.owner, hit.at);
        }
    }
    if !o.is_null()
        && o != app().preview_member.get()
        && ((*entity_group(plan(), o)) == 0 || (item_locked(o) as i32) != 0)
    {
        o = null_mut::<Json>();
    }
    if !o.is_null() && (extend as i32) != 0 {
        toggle_selection(o);
    } else if !extend {
        select_one(o);
    }
    crate::walls::remember_wall_face(o, hit, extend);
    app().picked_owner.set(o);
    app().picked_normal.set(v(hit.normal.x, hit.normal.z));
    update_ui();
    redraw();
    return (o != (null_mut::<c_void>() as *mut Json));
}

#[no_mangle]
pub unsafe extern "C" fn paint_model_hit(x: i32, y: i32) -> bool {
    crate::painter::paint_click_3d(x, y).is_some_and(|hit| paint_hit(hit))
}

fn walk_pose(job: &Job, route: &mut Playback, fraction: f64) -> Lens {
    let (eye, target) = route.at_time(fraction * route.duration(), 1.0 / f64::from(job.fps));
    let defaults = job.model.view().settings().field(c"cameraDefaults");
    let walk = job.walk.as_ref().map_or_else(PlanRef::empty, Owned::view);
    let fov = walk.number(c"fov", defaults.number(c"fov", 55.0));
    aim(
        job.data.set.panorama(),
        eye,
        target,
        clamp(fov, 10.0, 120.0),
        false,
    )
}

/// Copy the settings into the job and load its sky. Decoding the picture
/// can dispatch messages, so the editor is only read before that, and the
/// options must be the caller's own copy.
///
/// # Safety
/// Call on the editor thread with a live drawing.
unsafe fn trace_settings(job: &mut Job, options: &Owned) {
    let options = options.view();
    let distance = app().distance.get();
    job.render = options.duplicate().unwrap_or_else(Owned::empty_object);
    unsafe { apply_display_slices(job.render.view(), job.camera.edit()) };
    let eye = vector3(job.camera.view().field(c"position"));
    let target = vector3(job.camera.view().field(c"target"));
    // SAFETY: capture the active drawing while still on the editor thread
    // so the job follows the same solar study as its source view.
    let request = sky_request(
        unsafe { PlanRef::from_raw(plan()) },
        job.render.edit(),
        job.camera.view(),
        normalized(diff(target, eye)),
        true,
    );
    job.data.sky = request.load();
    apply_lighting(job, options);
    if !job.camera.view().is(c"kind", c"orthographic") {
        job.data.set.near_clip = near_clip(job.view == WALK_VIEW, distance, job.camera.view());
    }
}

fn apply_lighting(job: &mut Job, options: PlanRef<'_>) {
    let sky = job.data.sky.light();
    let set = &mut job.data.set;
    set.sun = sky.key;
    set.day = sky.day;
    set.transmission = clamp(options.number(c"ptTransBounces", 8.0), 1.0, 30.0) as i32;
    set.reflect = options.option(c"reflections", true);
    set.lamp_shadows = options.option(c"shadows", true);
    set.opaque = options.flag(c"opaqueGlass");
    set.shadow = if sky.casts {
        clamp(options.num(c"shadowIntensity") * 1.8, 0.0, 1.0)
    } else {
        0.0
    };
    set.only_backdrop = options.flag(c"ptOnlyBackdrop");
    let environment = if sky.night {
        c"ptNightEnvironment"
    } else {
        c"ptEnvironment"
    };
    set.environment = options.number(environment, 1.0) * 1.6;
    let ambient = if job.view == WALK_VIEW {
        c"interiorAmbient"
    } else if sky.night {
        c"nighttimeAmbient"
    } else {
        c"daytimeAmbient"
    };
    set.lighting = options.number(ambient, 1.0);
    set.tone = tone_mapping(options);
    set.exposure *= options.number(c"exposure", 1.0);
    let hue = options.num(c"hue") * (3.141592653589793 / 180.0);
    set.hue_sin = hue.sin();
    set.hue_cos = hue.cos();
    set.saturation = options.number(c"saturation", 1.0);
    set.brightness = options.number(c"brightness", 1.0);
    job.denoising = options.option(c"ptDenoise", true);
    if options.flag(c"dof") {
        let fov = clamp(job.camera.view().num(c"fov"), 5.0, 150.0);
        set.aperture = 0.23622
            / ((fov * 0.5 * (3.141592653589793 / 180.0)).tan() * fmax(0.5, options.num(c"fStop")));
    }
    set.focus = options.num(c"focusDistance");
}

/// What draw_sequence needs to know about a collected scene.
struct TracedScene {
    camera: V,
    framing: bool,
    turning_plants: bool,
}

unsafe fn trace_scene(job: &mut Job, eye: V3, walk: bool, movie: bool) -> Option<TracedScene> {
    let camera = if movie {
        null_mut()
    } else {
        job.camera.as_mut_ptr()
    };
    let overview = job.view == FLOOR_VIEW && !movie;
    let control = Arc::clone(&job.control);
    let book = job.data.book.as_mut_ptr();
    let mut collector = Collector {
        faces: Vec::new(),
        failed: false,
        opaque: job.data.set.opaque,
        model: job.model.as_mut_ptr(),
        book,
        control: &control,
    };
    let mut scene: Scene = Scene {
        lib: job.inputs.library,
        plan: job.model.as_mut_ptr(),
        triangle: Triangle::new(collect),
        user: (&raw mut collector).cast(),
        framing: job.view == FRAME_VIEW && !walk,
        ceilings: walk || job.view == WALK_VIEW,
        only_level: if overview {
            id(at(
                get(job.model.as_mut_ptr(), c"levels".as_ptr().cast_mut()),
                job.level,
            ))
        } else {
            null_mut()
        },
        omit_roofs: overview,
        glass: Triangle::new(glass),
        book,
        ..zeroed()
    };
    scene.ground = job
        .ground
        .as_ref()
        .map_or(null_mut(), RenderTerrain::as_ptr);
    scene.camera = v(eye.x, eye.z);
    scene.camera_known = true;
    if !job.data.set.only_backdrop {
        draw_ground(&raw mut scene, camera, job.level, scene.ceilings);
    }
    build_view(&raw mut scene, camera);
    let mut faces = collector.faces;
    if faces.is_empty() || control.canceled() || collector.failed {
        return None;
    }
    let mut tree = Vec::with_capacity(2 * faces.len());
    build_tree(&mut faces, 0, 0, &mut tree, &control);
    job.data.faces = faces;
    job.data.tree = tree;
    if control.canceled() {
        return None;
    }
    let set = &job.data.set;
    let live = set.command == R_PBR;
    job.strips = !movie
        && !live
        && !job.options.view().is(c"format", c"webp")
        && !job.options.view().flag(c"alpha");
    let frame = &mut job.frame;
    frame.rows = set.height;
    frame.output_end = set.height;
    frame.capacity_rows = if job.strips {
        (image_strip(set.width, set.height) + 4).min(set.height)
    } else {
        set.height
    };
    let capacity = ImageSize::new(set.width, frame.capacity_rows)?.pixels;
    frame.pixels = zero_buffer(capacity)?;
    if !movie && (set.samples > 1 || live) && set.bounces != 0 && job.denoising {
        // Without room for surface numbers, the image is only left unsmoothed.
        frame.surfaces = zero_buffer(capacity);
    }
    Some(TracedScene {
        camera: scene.camera,
        framing: scene.framing,
        turning_plants: scene.turning_plants,
    })
}

fn auto_focus(data: &mut TraceData) {
    let set = &data.set;
    if set.focus > 0.0 || set.aperture <= 0.0 {
        return;
    }
    let mid = set.primary((set.width as f64) * 0.5, (set.height as f64) * 0.5);
    data.set.focus = data
        .mesh()
        .hit(mid, 100000000.0, false)
        .map_or(180.0, |(_, distance)| distance);
}

fn turn_facet(f: &mut Facet, center: V, turn: f64) {
    let origin = v(0.0, 0.0);
    for (q, pivot) in [(&mut f.p, center), (&mut f.ab, origin), (&mut f.ac, origin)] {
        let turned = add(pivot, rotate(sub(v(q.x, q.z), pivot), turn));
        q.x = turned.x;
        q.z = turned.y;
    }
}

/// Turn plant pictures from the old camera position to the new one.
///
/// # Safety
/// The finish references in the job's material book must still be live.
unsafe fn turn_plants(data: &mut TraceData, from: V, to: V) {
    for f in data.faces.iter_mut().filter(|f| f.image != 0) {
        let Some(finish) = data
            .book
            .table()
            .finishes
            .get((f.image as usize).wrapping_sub(1))
        else {
            continue;
        };
        let owner = finish.owner;
        let center: V = xy(owner);
        let next_dir = sub(to, center);
        if length(next_dir) < 1e-05 {
            continue;
        }
        let old_dir = sub(from, center);
        let prior = if length(old_dir) > 1e-05 {
            (-old_dir.x).atan2(old_dir.y)
        } else {
            num(owner, c"rotation".as_ptr().cast_mut())
        };
        turn_facet(f, center, (-next_dir.x).atan2(next_dir.y) - prior);
    }
}

unsafe fn draw_sequence(job: &mut Job) -> bool {
    let command = job.data.set.command;
    let width = job.data.set.width;
    let height = job.data.set.height;
    let walk = command == WALK_FILE;
    let movie = walk || command == ORBIT_FILE;
    let mut route = if walk {
        let Some(path) = job.walk.as_ref() else {
            return false;
        };
        let Some(route) = Playback::prepare(job.model.view(), path.view(), 1., false) else {
            return false;
        };
        Some(route)
    } else {
        None
    };
    let opt = job.options.as_mut_ptr();
    let duration = route.as_ref().map_or_else(
        || job.options.view().number(c"duration", 10.),
        Playback::duration,
    );
    if movie && (!(duration > 0.0) || duration > 300.0 || duration * (job.fps as f64) > 18000.0) {
        return false;
    }
    let frames = if movie {
        let last = if route.as_ref().is_some_and(|r| !r.closed()) {
            1.0
        } else {
            0.0
        };
        (fmax(2.0, (duration * (job.fps as f64)).round() + last) as i32).min(18000)
    } else {
        1
    };
    job.control.frames.store(frames, Ordering::SeqCst);
    let camera = job.camera.view();
    let mut eye = vector3(camera.field(c"position"));
    let mut target = vector3(camera.field(c"target"));
    let ortho = camera.is(c"kind", c"orthographic");
    let fov = camera.num(c"fov");
    if command == ORBIT_FILE && job.view == WALK_VIEW {
        let b: Bounds = drawing_extent(
            PlanRef::from_raw(scene_library().data),
            job.model.view(),
            None,
        );
        let center = mul(add(b.lo, b.hi), 0.5);
        let size = fmax(180.0, dist(b.lo, b.hi));
        target = V3 {
            x: center.x,
            y: 45.0,
            z: center.y,
        };
        eye = plus(
            target,
            V3 {
                x: 0.0,
                y: size * 0.5,
                z: size * 1.2,
            },
        );
    }
    let Some(mut scene) = trace_scene(job, eye, walk, movie) else {
        return false;
    };
    let mut stream = if movie {
        let Some(encoder) = Encoder::open(
            &job.path,
            width,
            height,
            job.fps,
            PlanRef::from_raw(opt).text(c"quality"),
        ) else {
            return false;
        };
        Some(encoder)
    } else {
        None
    };
    let mut ok = true;
    for i in 0..frames {
        if job.control.canceled() || !ok {
            break;
        }
        job.data.set.lens = if let Some(route) = &mut route {
            let steps = if route.closed() {
                frames
            } else {
                (frames - 1).max(1)
            };
            walk_pose(job, route, (i as f64) / (steps as f64))
        } else {
            let mut pos = eye;
            if movie {
                let d = rotate(
                    v(eye.x - target.x, eye.z - target.z),
                    (2.0 * 3.141592653589793 * (i as f64)) / (frames as f64),
                );
                pos.x = target.x + d.x;
                pos.z = target.z + d.y;
            }
            aim(job.data.set.panorama(), pos, target, fov, ortho)
        };
        if movie && job.render.view().flag(c"sunFollowsCamera") {
            let light = sunlight(
                job.model.view(),
                job.render.view(),
                job.data.set.lens.forward,
                PlanRef::empty(),
            );
            light.apply(job.render.edit());
            job.data.set.sun = light.direction;
            job.data.sky.follow(light);
        }
        auto_focus(&mut job.data);
        let lens_eye = job.data.set.lens.eye;
        if scene.turning_plants && movie {
            let target_eye = v(lens_eye.x, lens_eye.z);
            if dist(scene.camera, target_eye) > 0.001 {
                turn_plants(&mut job.data, scene.camera, target_eye);
                scene.camera = target_eye;
                let data = &mut job.data;
                data.tree.clear();
                build_tree(&mut data.faces, 0, 0, &mut data.tree, &job.control);
                if job.control.canceled() {
                    break;
                }
            }
        }
        if !scene.framing
            && interior_lights(
                job.model.as_mut_ptr(),
                if walk { WALK_VIEW } else { job.view },
            )
        {
            job.data.lights = scene_lamps(
                job.model.as_mut_ptr(),
                lens_eye,
                light_limit(job.model.as_mut_ptr()),
            );
        }
        if !movie {
            meter_scene(job);
        }
        if job.strips {
            if job.control.canceled() {
                return false;
            }
            let Some(spec) = ImageSpec::new(width, height, job.options.view()) else {
                return false;
            };
            let path = job.path.clone();
            let control = Arc::clone(&job.control);
            return save_strips(&path, spec, &mut TraceRows(job), || control.canceled());
        }
        render_frame(job);
        if let Some(encoder) = &mut stream {
            ok = !job.control.canceled() && encoder.write(&job.frame.pixels);
        }
    }
    if let Some(encoder) = stream {
        return encoder.finish(ok && !job.control.canceled());
    }
    denoise(job);
    if job.control.canceled() {
        return false;
    }
    let Some(spec) = ImageSpec::new(width, height, job.options.view()) else {
        return false;
    };
    save_pixels(&job.path, spec, &job.frame.pixels, || {
        job.control.canceled()
    })
}

/// The part of a live preview that the interface reads while its worker runs.
struct PreviewImage {
    control: Arc<Control>,
    front: RwLock<Arc<[u32]>>,
    size: ImageSize,
    limit: i32,
    view: i32,
    level: i32,
    forward: V3,
}
impl PreviewImage {
    fn published(&self) -> i32 {
        self.control.published.load(Ordering::Acquire)
    }

    /// The newest whole image and the number of samples in it, or nothing
    /// before the first sample. The count changes only under the write lock,
    /// so the two always belong together.
    ///
    /// Never keep the read lock across a call to OpenGL. The driver can
    /// dispatch a stop request that joins a worker waiting to publish.
    fn latest(&self) -> Option<(Arc<[u32]>, i32)> {
        let front = self.front.read().unwrap_or_else(PoisonError::into_inner);
        let samples = self.published();
        (samples > 0).then(|| (Arc::clone(&front), samples))
    }

    /// Replace the visible image and count the sample as published. An image
    /// of another size changes nothing and returns false.
    fn publish(&self, pixels: &[u32], samples: i32) -> bool {
        let mut front = self.front.write().unwrap_or_else(PoisonError::into_inner);
        if pixels.len() != front.len() {
            return false;
        }
        for (shown, &pixel) in Arc::make_mut(&mut front).iter_mut().zip(pixels) {
            *shown = 0xff000000 | swap_channels(pixel);
        }
        // Still under the lock, so a reader never sees the count without its image.
        self.control.published.store(samples, Ordering::SeqCst);
        true
    }
}

fn swap_channels(p: u32) -> u32 {
    (p & 0xff00) | ((p >> 16) & 255) | ((p & 255) << 16)
}

/// A running preview. Dropping it cancels the worker, waits for it, and then
/// frees the job on this thread.
struct LivePreview {
    image: Arc<PreviewImage>,
    worker: Option<JoinHandle<Box<Job>>>,
}
impl LivePreview {
    /// Wait for the worker to reach its sample limit.
    fn finish(&mut self) -> Option<Box<Job>> {
        self.worker.take()?.join().ok()
    }

    /// No more samples will be published, for whatever reason.
    fn ended(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }
}
impl Drop for LivePreview {
    fn drop(&mut self) {
        self.image.control.stop();
        core::mem::drop(self.finish());
    }
}

/// One request for a live preview, from the first frame that asks for it
/// until the view changes or the preview stops. The id is never reused, so
/// restarting the same view at the same tick is still a different run.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct PreviewRun {
    id: u64,
    signature: u64,
    moved: u64,
}

struct LiveState {
    issued: u64,
    run: Option<PreviewRun>,
    /// Cancels the scene being loaded, which may be for an earlier run.
    building: Option<Arc<Control>>,
    /// The current run could not start, and is not tried again.
    failed: bool,
    preview: Option<LivePreview>,
    /// The sample count when the timer last refreshed the window.
    sample: i32,
}
impl LiveState {
    /// End the run and cancel any scene still loading. Returns whether
    /// there was a run. Dropping the preview joins its worker, so release
    /// the borrow of this state first.
    #[must_use]
    fn end(&mut self) -> (bool, Option<LivePreview>) {
        if let Some(control) = &self.building {
            control.stop();
        }
        self.failed = false;
        self.sample = 0;
        (self.run.take().is_some(), self.preview.take())
    }
}
// A worker only receives the Arc<PreviewImage>. The state of the desktop
// and responsibility for joining a worker stay on the thread that started it.
thread_local! {
    static LIVE: RefCell<LiveState> = const {RefCell::new(LiveState {
        issued: 0, run: None, building: None, failed: false, preview: None, sample: 0,
    })};
    /// Set while a single picture is traced for a printer or an image.
    static SINGLE: Cell<bool> = const { Cell::new(false) };
}

fn live_image() -> Option<Arc<PreviewImage>> {
    LIVE.with_borrow(|state| state.preview.as_ref().map(|p| Arc::clone(&p.image)))
}

fn current_run(run: PreviewRun) -> bool {
    LIVE.with_borrow(|state| state.run == Some(run))
}

/// Replace whatever is running with a run that waits for the view to settle.
fn restart_preview(signature: u64, moved: u64) -> PreviewRun {
    let (run, old) = LIVE.with_borrow_mut(|state| {
        let (_, old) = state.end();
        state.issued += 1;
        let run = PreviewRun {
            id: state.issued,
            signature,
            moved,
        };
        state.run = Some(run);
        (run, old)
    });
    // Join the old worker only after the borrow ends.
    core::mem::drop(old);
    run
}

/// The one scene being loaded for the live preview on this thread. Loading
/// can dispatch messages. Until this is dropped, however loading ends, no
/// nested frame can start a second scene, and commands that edit or close
/// the drawing are held back.
struct PreviewBuild {
    control: Arc<Control>,
    _busy: EditorGuard,
}
impl PreviewBuild {
    fn enter(run: PreviewRun) -> Option<Self> {
        let control = LIVE.with_borrow_mut(|state| {
            let free = state.building.is_none() && state.preview.is_none() && !state.failed;
            (free && state.run == Some(run))
                .then(|| Arc::clone(state.building.insert(Arc::default())))
        })?;
        Some(Self {
            control,
            _busy: EditorGuard::enter(),
        })
    }
}
impl Drop for PreviewBuild {
    fn drop(&mut self) {
        LIVE.with_borrow_mut(|state| state.building = None);
    }
}

/// Load a scene for the run, and keep it only if the same run is still
/// current afterwards. Returns true if that run failed to start, so that it
/// no longer needs its timer.
fn start_preview(run: PreviewRun, load: impl FnOnce(Arc<Control>) -> Option<LivePreview>) -> bool {
    let Some(build) = PreviewBuild::enter(run) else {
        return false;
    };
    let mut preview = load(Arc::clone(&build.control));
    core::mem::drop(build);
    let failed = LIVE.with_borrow_mut(|state| {
        if state.run != Some(run) {
            return false;
        }
        core::mem::swap(&mut state.preview, &mut preview);
        state.failed = state.preview.is_none();
        state.failed
    });
    // This is empty unless a message replaced the run while its scene was
    // loading. Cancel and join that worker only after the borrow ends.
    core::mem::drop(preview);
    failed
}

/// # Safety
/// The scene must be collected, so that the job's material images are final.
unsafe fn progressive(job: &mut Job, image: &PreviewImage) {
    meter_scene(job);
    for sample in 0..job.limit {
        if job.control.canceled() {
            return;
        }
        job.data.set.sample = sample;
        job.control.completed.store(0, Ordering::SeqCst);
        render_frame(job);
        if job.control.canceled() {
            return;
        }
        denoise(job);
        if job.control.canceled() {
            return;
        }
        if !image.publish(&job.frame.pixels, sample + 1) {
            return;
        }
    }
}

/// Stop the live preview and wait for its worker. A scene still being
/// loaded further up the stack is canceled, and its loader drops it.
/// Does nothing off the editor thread.
///
/// # Safety
/// On the editor thread, the main window must be live or null.
#[no_mangle]
pub unsafe extern "C" fn preview_stop() {
    if !editor_available() {
        return;
    }
    let (running, preview) = LIVE.with_borrow_mut(LiveState::end);
    if running {
        unsafe { stop_timer() };
    }
    core::mem::drop(preview);
}

/// # Safety
/// Call on the editor thread. Its main window must be live or null.
unsafe fn stop_timer() {
    let window = app().main.get();
    if !window.is_null() {
        unsafe { KillTimer(window, 7) };
    }
}

/// The size to trace for a window. A live preview is kept small enough to
/// refresh quickly. A single picture has more detail.
fn preview_size(window: ImageSize, single: bool) -> Option<ImageSize> {
    let limit = if single { 4194304.0 } else { 1600000.0 };
    let (width, height) = (f64::from(window.width), f64::from(window.height));
    let scale = fmin(1.0, (limit / (width * height)).sqrt());
    ImageSize::new(
        fmax(1.0, (width * scale).round()) as i32,
        fmax(1.0, (height * scale).round()) as i32,
    )
}

/// Settings and camera copied from the native caller, who may release or
/// change the originals while the scene is loading.
struct PreviewInputs {
    window: ImageSize,
    options: Owned,
    camera: Owned,
}
impl PreviewInputs {
    /// # Safety
    /// Both trees must be readable or null for this call.
    unsafe fn copy(window: ImageSize, o: *mut Json, camera: *mut Json) -> Option<Self> {
        Some(Self {
            window,
            options: unsafe { PlanRef::from_raw(o) }.duplicate()?,
            camera: unsafe { PlanRef::from_raw(camera) }.duplicate()?,
        })
    }
}

/// Collect a scene and start tracing it. Every early return drops the job,
/// which frees whatever it has so far.
///
/// # Safety
/// Call on the editor thread with a live drawing, preferences and catalog.
unsafe fn begin_preview(
    inputs: PreviewInputs,
    single: bool,
    control: Arc<Control>,
) -> Option<LivePreview> {
    let PreviewInputs {
        window,
        options,
        camera,
    } = inputs;
    let size = preview_size(window, single)?;
    let eye = vector3(camera.view().field(c"position"));
    let target = vector3(camera.view().field(c"target"));
    let lens = aim(false, eye, target, camera.view().num(c"fov"), false);
    let bounces = clamp(options.view().num(c"ptBounces"), 1.0, 20.0) as i32;
    let set = TraceSettings::new(R_PBR, size.width, size.height, 1, bounces);
    // SAFETY: the drawing is live. Finish reading it, and everything else in
    // the editor, before loading the sky or a texture can dispatch messages.
    let model = unsafe { PlanRef::from_raw(plan()) }.duplicate()?;
    let mut job = unsafe { Job::new(set, model, camera) };
    job.control = control;
    job.limit = clamp(
        options.view().num(c"ptMaxSamples"),
        1.0,
        if single { 4.0 } else { 100000.0 },
    ) as i32;
    let lit = job.view != FRAME_VIEW && unsafe { interior_lights(plan(), job.view) };
    unsafe { trace_settings(&mut job, &options) };
    if job.control.canceled() {
        return None;
    }
    unsafe { trace_scene(&mut job, eye, false, false) }?;
    job.data.set.lens = lens;
    auto_focus(&mut job.data);
    if lit {
        // SAFETY: the job owns its model. Like an exported image, use the
        // light settings it started with.
        job.data.lights = scoped_value(&INPUTS, Some(job.inputs), || unsafe {
            let model = job.model.as_mut_ptr();
            scene_lamps(model, eye, light_limit(model))
        });
    }
    job.frame.radiance = Some(zero_buffer(size.pixels.checked_mul(3)?)?);
    let image = Arc::new(PreviewImage {
        control: Arc::clone(&job.control),
        front: RwLock::new(zero_buffer::<u32>(size.pixels)?.into()),
        size,
        limit: job.limit,
        view: job.view,
        level: job.level,
        forward: lens.forward,
    });
    if job.control.canceled() {
        return None;
    }
    let shared = Arc::clone(&image);
    let worker = thread::Builder::new()
        .spawn(move || {
            // SAFETY: trace_scene finished above, and this thread now owns the job.
            unsafe { progressive(&mut job, &shared) };
            job
        })
        .ok()?;
    Some(LivePreview {
        image,
        worker: Some(worker),
    })
}

/// Show new samples as they arrive, and stop the timer when there will be
/// no more. Does nothing off the editor thread.
///
/// # Safety
/// On the editor thread, the main and drawing windows must be live or null.
#[no_mangle]
pub unsafe extern "C" fn preview_timer() {
    if !editor_available() || app().printing.get() {
        return;
    }
    let Some(run) = LIVE.with_borrow(|state| state.run) else {
        // A message posted before the timer stopped can still arrive.
        unsafe { stop_timer() };
        return;
    };
    if app().view.get() == PLAN_VIEW && !app().tiled.get() {
        unsafe { preview_stop() };
        return;
    }
    let (building, image, ended, seen) = LIVE.with_borrow(|state| {
        // Ask whether the worker has ended before reading its last count.
        let ended = match &state.preview {
            Some(preview) => preview.ended(),
            None => state.failed,
        };
        let image = state.preview.as_ref().map(|p| Arc::clone(&p.image));
        (state.building.is_some(), image, ended, state.sample)
    });
    if building {
        // There is nothing new to show until the scene has loaded.
        return;
    }
    let published = image.as_ref().map(|p| p.published());
    if published.is_none_or(|n| n != seen) {
        if let Some(n) = published {
            LIVE.with_borrow_mut(|state| state.sample = n);
        }
        if !app().gl.get().is_null() {
            unsafe { InvalidateRect(app().gl.get(), null_mut::<tagRECT>(), 0) };
        }
        if image.is_some() && app().view.get() != PLAN_VIEW {
            unsafe { status() };
        }
    }
    let complete = ended || image.is_some_and(|p| published >= Some(p.limit));
    // Refreshing can replace the run, and the new one still needs the timer.
    if complete && current_run(run) {
        unsafe { stop_timer() };
    }
}

fn show_preview(image: &PreviewImage) -> bool {
    let Some((front, _)) = image.latest() else {
        return false;
    };
    let ImageSize { width, height, .. } = image.size;
    show_image(
        &front,
        width,
        height,
        f64::from(app().width.get()) / f64::from(width),
        -f64::from(app().height.get()) / f64::from(height),
    )
}

#[no_mangle]
pub extern "C" fn tracing_view() -> bool {
    LIVE.with_borrow(|state| state.preview.is_some())
}

/// Identify everything on screen that a preview depends on. Never zero.
///
/// # Safety
/// Call on the editor thread with a live drawing and preferences.
unsafe fn preview_key(options: PlanRef<'_>, camera: PlanRef<'_>) -> u64 {
    let drawing = unsafe { drawing_revision(app().doc.as_ptr()) };
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let mut key = options.stamp(camera.stamp(drawing));
    key = prefs.field(c"lighting").stamp(key);
    key = (key ^ (app().doc.get().instance as u64)).wrapping_mul(1099511628211);
    for field in [
        app().width.get(),
        app().height.get(),
        app().view.get(),
        app().level.get(),
        app().lights_mode.get(),
    ] {
        key = (key ^ ((field as u32) as u64)).wrapping_mul(1099511628211);
    }
    if key != 0 {
        key
    } else {
        1
    }
}

/// Samples traced for this view and floor, or 0 off the editor thread.
#[no_mangle]
pub extern "C" fn trace_progress() -> i32 {
    if !editor_available() {
        return 0;
    }
    match live_image() {
        Some(image) if app().view.get() == image.view && app().level.get() == image.level => {
            image.published()
        }
        _ => 0,
    }
}

/// The live image, if it has samples and they still match the view on
/// screen. There is none off the editor thread.
///
/// # Safety
/// On the editor thread, the drawing, camera and preferences must be live.
unsafe fn matching_image() -> Option<Arc<PreviewImage>> {
    if !editor_available() {
        return None;
    }
    let (run, image) =
        LIVE.with_borrow(|state| Some((state.run?, Arc::clone(&state.preview.as_ref()?.image))))?;
    if image.published() == 0 || app().view.get() != image.view || app().level.get() != image.level
    {
        return None;
    }
    let mut options = unsafe { active_render_settings() };
    let mut camera = unsafe { captured_camera() };
    unsafe { apply_display_slices(options.view(), camera.edit()) };
    scene_sun(
        options.view(),
        unsafe { PlanRef::from_raw(plan()) },
        image.forward,
    )
    .apply(options.edit());
    let signature = unsafe { preview_key(options.view(), camera.view()) };
    (signature == run.signature && current_run(run)).then_some(image)
}

/// Samples that match the view on screen, or 0 off the editor thread.
///
/// # Safety
/// On the editor thread, the drawing, camera and preferences must be live.
#[no_mangle]
pub unsafe extern "C" fn trace_samples() -> i32 {
    unsafe { matching_image() }.map_or(0, |image| image.published())
}

/// Resize to the nearest pixels, swapping red and blue. Fails if the source
/// is not exactly the size it claims, or without room for the result.
fn resample(source: &[u32], from: ImageSize, to: ImageSize) -> Option<Vec<u32>> {
    if source.len() != from.pixels {
        return None;
    }
    let mut out = zero_buffer(to.pixels)?;
    let (columns, rows) = from.sides();
    let (width, height) = to.sides();
    for (y, line) in out.chunks_exact_mut(width).enumerate() {
        let start = ((2 * y + 1) * rows) / (2 * height) * columns;
        let row = &source[start..start + columns];
        for (x, pixel) in line.iter_mut().enumerate() {
            *pixel = swap_channels(row[((2 * x + 1) * columns) / (2 * width)]);
        }
    }
    Some(out)
}

/// Save the samples on screen at the size of the window. Fails if they no
/// longer match the view, and off the editor thread.
///
/// # Safety
/// Supply a terminated path and readable options, or null. Both are copied
/// before the view is checked. On the editor thread, the drawing, camera and
/// preferences must be live.
#[no_mangle]
pub unsafe extern "C" fn save_live_preview(path: *mut u16, options: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let size = ImageSize::new(app().width.get(), app().height.get())
        .filter(|s| s.width <= 8192 && s.height <= 8192 && s.pixels <= 16777216);
    let Some(size) = size else { return false };
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let options = unsafe { PlanRef::from_raw(options) };
    let Some(spec) = ImageSpec::new(size.width, size.height, options) else {
        return false;
    };
    // Save the same image that was just checked, even if the preview is
    // replaced before the file is written.
    let pixels = unsafe { matching_image() }
        .and_then(|image| resample(&image.latest()?.0, image.size, size));
    pixels.is_some_and(|pixels| save_pixels(&path, spec, &pixels, || false))
}

/// Show traced samples for this view, starting them once the view has been
/// still for a moment. Returns false when there is nothing to show yet, and
/// off the editor thread. A picture for a printer, or without a main window,
/// is finished before this returns.
///
/// # Safety
/// The settings and camera must be readable or null. They are copied before
/// a scene is loaded and are not used after that. On the editor thread, the
/// drawing, preferences, catalog and windows must be live.
#[no_mangle]
pub unsafe extern "C" fn preview_trace(o: *mut Json, camera: *mut Json, now: u64) -> bool {
    if !editor_available() || o.is_null() || camera.is_null() {
        return false;
    }
    let Some(window) = ImageSize::new(app().width.get(), app().height.get()) else {
        return false;
    };
    if app().printing.get() || app().main.get().is_null() {
        return single_picture(|| unsafe {
            let inputs = PreviewInputs::copy(window, o, camera)?;
            begin_preview(inputs, true, Arc::default())
        });
    }
    // SAFETY: nothing can release the trees while the key is computed.
    let signature = unsafe { preview_key(PlanRef::from_raw(o), PlanRef::from_raw(camera)) };
    let same = LIVE.with_borrow(|state| state.run.filter(|run| run.signature == signature));
    let Some(run) = same else {
        let run = restart_preview(signature, now);
        if unsafe { SetTimer(app().main.get(), 7, 90, None) } == 0 && current_run(run) {
            unsafe { preview_stop() };
        }
        return false;
    };
    if now.wrapping_sub(run.moved) >= 160 && app().drag.get() == 0 && app().spin.get() == 0.0 {
        let failed = start_preview(run, |control| unsafe {
            let inputs = PreviewInputs::copy(window, o, camera)?;
            begin_preview(inputs, false, control)
        });
        if failed {
            unsafe { stop_timer() };
        }
    }
    // Loading can change what is on screen. Only show this run's own image.
    let image = LIVE.with_borrow(|state| {
        let preview = state.preview.as_ref().filter(|_| state.run == Some(run))?;
        Some(Arc::clone(&preview.image))
    });
    image.is_some_and(|image| show_preview(&image))
}

/// Load one picture, trace it to the end and show it. A frame painted in the
/// middle of this shows nothing instead of loading another.
fn single_picture(load: impl FnOnce() -> Option<LivePreview>) -> bool {
    if SINGLE.get() {
        return false;
    }
    let _busy = EditorGuard::enter();
    scoped_value(&SINGLE, true, || {
        let Some(mut single) = load() else {
            return false;
        };
        // Free the job only after the picture is shown.
        let _job = single.finish();
        show_preview(&single.image)
    })
}

/// # Safety
/// The frozen catalog must stay live until the job returns.
unsafe fn run_job(job: &mut Job) -> bool {
    scoped_value(&INPUTS, Some(job.inputs), || draw_sequence(job))
}

/// One task owns the render until it transfers it to the worker. The
/// window and its caller share the task, never a pointer to a stack frame.
struct MediaTask {
    control: Arc<Control>,
    width: i32,
    height: i32,
    job: Cell<Option<Box<Job>>>,
    worker: RefCell<Option<JoinHandle<(Box<Job>, bool)>>>,
    updating: Cell<bool>,
}

impl MediaTask {
    fn new(job: Box<Job>) -> Self {
        Self {
            control: job.control.clone(),
            width: job.data.set.width,
            height: job.data.set.height,
            job: Cell::new(Some(job)),
            worker: RefCell::new(None),
            updating: Cell::new(false),
        }
    }

    /// Move the job to its worker. Returns whether there is a worker to wait
    /// for, so asking twice is harmless. A canceled task does not start.
    ///
    /// # Safety
    /// The frozen catalog remains live until the worker is joined.
    unsafe fn start(&self) -> bool {
        if self.control.canceled() {
            return false;
        }
        let Some(mut job) = self.job.take() else {
            return self.worker.borrow().is_some();
        };
        let worker = thread::Builder::new().spawn(move || {
            // SAFETY: the job moved to this thread. The dialog owner joins
            // on every exit before releasing the desktop's catalog.
            let ok = unsafe { run_job(&mut job) };
            (job, ok)
        });
        let Ok(worker) = worker else { return false };
        self.worker.replace(Some(worker));
        true
    }

    /// Wait for the worker, then release its job on this thread.
    fn finish(&self) -> bool {
        // The cell is free again before the wait.
        let worker = self.worker.take();
        worker.and_then(|w| w.join().ok()).is_some_and(|(_, ok)| ok)
    }

    fn percent(&self) -> Option<i32> {
        let completed = self.control.completed.load(Ordering::Acquire);
        if completed <= 0 || self.control.canceled() {
            return None;
        }
        let frames = self.control.frames.load(Ordering::Acquire);
        let total = (i64::from(frames) * i64::from(self.height)).max(1);
        Some((i64::from(completed) * 100 / total).min(100) as i32)
    }

    /// # Safety
    /// Handle messages for the rendering dialog on its owning thread.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64) -> i64 {
        let h = window.handle;
        if !window.is_live() {
            return 0;
        }
        if msg == 16 || (msg == 273 && wp & 65535 == 2) {
            if !self.control.canceled() {
                self.control.stop();
                let button = GetDlgItem(h, 2);
                if window.is_live() && !button.is_null() {
                    EnableWindow(button, 0);
                }
                if window.is_live() {
                    SetDlgItemTextW(h, 10, wide_ptr!("Stopping..."));
                }
            }
            return 1;
        }
        if self.updating.get() || !matches!(msg, 272 | 275) {
            return 0;
        }
        let _updating = TemporaryCell::new(&self.updating, true);
        if msg == 272 {
            let timer = SetTimer(h, 1, 100, None);
            if window.is_live() && (timer == 0 || !self.start()) {
                if timer != 0 {
                    KillTimer(h, 1);
                }
                if window.is_live() {
                    EndDialog(h, 0);
                }
            }
            return 1;
        }
        let finished = self
            .worker
            .borrow()
            .as_ref()
            .is_some_and(JoinHandle::is_finished);
        if finished {
            KillTimer(h, 1);
            if window.is_live() {
                EndDialog(h, 1);
            }
        } else if let Some(percent) = self.percent() {
            let mut label: Vec<u16> = format!(
                "{} x {} pixels, {percent}% complete",
                self.width, self.height
            )
            .encode_utf16()
            .chain([0])
            .collect();
            SetDlgItemTextW(h, 10, label.as_mut_ptr());
            if window.is_live() && !self.control.canceled() {
                SendDlgItemMessageW(h, 11, 1024 + 2, percent as u64, 0);
            }
        }
        1
    }
}

impl Drop for MediaTask {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.get_mut().take() {
            self.control.stop();
            let _ = worker.join();
        }
    }
}

fn whole(n: f64, lo: i32, hi: i32) -> bool {
    n >= (lo as f64) && n <= (hi as f64) && n == n.floor()
}

/// Check the size and quality of an image or movie. Also returns its frames
/// per second.
fn media_settings(options: PlanRef<'_>, command: i32) -> Option<(TraceSettings, i32)> {
    let movie = command == ORBIT_FILE || command == WALK_FILE;
    let pan = command == PANORAMA_FILE;
    let w = options.num(c"width");
    let h = if pan { w / 2.0 } else { options.num(c"height") };
    let samples = options.number(c"samples", 1.0);
    let bounces = options.number(c"bounces", 0.0);
    let fps = options.number(c"fps", 24.0);
    let ev = options.num(c"exposure");
    let minimum = if command == R_EXPORT { 16 } else { 64 };
    let (side, area) = if movie {
        (4096, 4096 * 2304)
    } else if pan {
        (8192, 8192 * 4096)
    } else {
        (8192, 16777216)
    };
    if !whole(w, minimum, side)
        || !whole(h, minimum, side)
        || w * h > f64::from(area)
        || !whole(samples, 1, if command == R_EXPORT { 100000 } else { 256 })
        || !whole(bounces, 0, 20)
        || !whole(fps, 1, 60)
        || fabs(ev) > 10.0
        || (movie && (((w as i32) | (h as i32)) & 1) != 0)
    {
        return None;
    }
    let mut set = TraceSettings::new(command, w as i32, h as i32, samples as i32, bounces as i32);
    set.exposure = ev.exp2();
    Some((set, fps as i32))
}

/// Trace a still or a movie to a file, with a progress window if there is a
/// main window. Also returns true when the user cancels. Fails off the
/// editor thread.
///
/// # Safety
/// Supply a terminated path, readable options, and a walk that is readable
/// or null. They are copied before anything else runs. On the editor thread,
/// the drawing, camera, preferences and catalog must be live.
#[no_mangle]
pub unsafe extern "C" fn render_media(
    path: *mut u16,
    command: i32,
    opt: *mut Json,
    walk: *mut Json,
) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: copy the native inputs and the drawing before loading the sky
    // or opening a window can dispatch messages. Only use the copies below.
    let Some(options) = (unsafe { PlanRef::from_raw(opt) }).duplicate() else {
        return false;
    };
    let Some((set, fps)) = media_settings(options.view(), command) else {
        return false;
    };
    let walk = unsafe { PlanRef::from_raw(walk) }.duplicate();
    let path = unsafe { DrawingPath::from_native(path) }.filter(|p| !p.is_empty());
    let model = unsafe { PlanRef::from_raw(plan()) }.duplicate();
    let (Some(path), Some(model)) = (path, model) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let mut job = unsafe { Job::new(set, model, Owned::empty_object()) };
    job.fps = fps;
    job.path = path;
    job.options = options;
    job.walk = walk;
    let snapshot = recent_camera();
    let recent = if command == PANORAMA_FILE && app().view.get() == PLAN_VIEW {
        snapshot.view()
    } else {
        PlanRef::empty()
    };
    if usable_camera(recent) && !recent.is(c"kind", c"orthographic") {
        job.camera.edit().merge_from(recent);
        job.view = view_for_camera(recent);
        for (i, level) in job.model.view().field(c"levels").children().enumerate() {
            if recent.is(c"levelId", level.id()) {
                job.level = i as i32;
            }
        }
    } else {
        unsafe { CapturedView::capture() }.write_to(job.camera.edit());
    }
    let settings = if !recent.is_null() {
        unsafe { render_settings_for(PlanRef::from_raw(plan()), job.camera.view()) }
    } else {
        unsafe { active_render_settings() }
    };
    unsafe { trace_settings(&mut job, &settings) };
    let control = Arc::clone(&job.control);
    let success = if app().main.get().is_null() {
        unsafe { run_job(&mut job) }
    } else {
        let task = Rc::new(MediaTask::new(job));
        let dialog = Rc::clone(&task);
        unsafe {
            run_dialog(app().main.get(), 204, move |window, msg, wp, _| {
                dialog.message(window, msg, wp)
            })
        };
        // A host may close the progress window before the last frame is
        // written. Join before releasing either the job or its catalog.
        task.finish()
    };
    success || control.canceled()
}

fn route_name(paths: PlanRef<'_>) -> std::ffi::CString {
    let mut used = vec![false; paths.count().max(0) as usize];
    for path in paths.children() {
        let Some(suffix) = path.text(c"name").to_bytes().strip_prefix(b"Path ") else {
            continue;
        };
        if !matches!(suffix.first(), Some(b'1'..=b'9')) {
            continue;
        }
        let Some(taken) = std::str::from_utf8(suffix)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
        else {
            continue;
        };
        if let Some(slot) = used.get_mut(taken - 1) {
            *slot = true;
        }
    }
    let index = used.iter().position(|&flag| !flag).unwrap_or(used.len()) + 1;
    std::ffi::CString::new(format!("Path {index}")).expect("numbered path")
}

fn new_route(drawing: PlanRef<'_>, level: i32, points: impl IntoIterator<Item = V>) -> json::Owned {
    let defaults = drawing.settings().field(c"cameraDefaults");
    let mut route = json::Owned::empty_object();
    let mut walk = route.edit();
    walk.replace(c"points", owned_ring(points));
    walk.set_text(c"name", &route_name(drawing.field(c"walkPaths")));
    walk.set_text(c"levelId", drawing.field(c"levels").at(level).id());
    walk.set_number(c"eyeHeight", defaults.number(c"pathEyeHeight", 60.));
    walk.set_number(c"speed", defaults.number(c"pathSpeed", 36.));
    walk.set_number(c"fov", defaults.number(c"fov", 55.));
    walk.set_number(c"pitch", 0.);
    route
}

enum WalkClick {
    Limit,
    Close,
    Continue,
}

fn add_walk_point(mut walk: PlanEdit<'_>, q: V, zoom: f64) -> WalkClick {
    let mut points = walk.field(c"points");
    let n = points.view().count();
    if n >= 4096 {
        return WalkClick::Limit;
    }
    if n >= 3 && dist(q, points.view().at(0).xy()) * zoom < 8. {
        walk.set_flag(c"closed", true);
        return WalkClick::Close;
    }
    if n == 0 || dist(q, points.view().at(n - 1).xy()) > 1. {
        points.append_owned(owned_point(q));
    }
    WalkClick::Continue
}

/// # Safety
/// The editor owns the draft root. Existing native callers may inspect
/// it between events, but must not keep views while the editor changes it.
#[no_mangle]
pub unsafe extern "C" fn walk_click(q: V) {
    if !editor_available() {
        return;
    }
    let editor = app();
    if editor.draft_path.get().is_null() {
        let draft = new_route(unsafe { PlanRef::from_raw(plan()) }, editor.level.get(), []);
        editor.draft_path.set(draft.into_raw());
    }
    let zoom = tool_zoom();
    let draft = unsafe { PlanEdit::from_raw(editor.draft_path.get()) };
    match add_walk_point(draft, q, zoom) {
        WalkClick::Limit => unsafe {
            notice(wide_ptr!("A walkthrough can have up to 4,096 points."));
        },
        WalkClick::Close => unsafe {
            media_command(WALK_PATH);
        },
        WalkClick::Continue => {
            editor.end.set(q);
            unsafe {
                redraw();
            }
        }
    }
}

/// # Safety
/// Take the editor's sole ownership of the draft root between gestures.
/// No preview or gesture may borrow it across this boundary.
pub(crate) unsafe fn take_walk_draft() -> Option<json::Owned> {
    let editor = app();
    editor.walk_click_valid.set(false);
    unsafe { json::Owned::take_root(editor.draft_path.take()) }
}

/// # Safety
/// The editor is cancelling a gesture or shutting down. No live
/// consumer may be reading the draft while it is released.
pub unsafe fn discard_walk_draft() {
    std::mem::drop(unsafe { take_walk_draft() });
}

/// # Safety
/// The editor draft, if present, must still be live.
pub(crate) unsafe fn draft_point_count() -> i32 {
    unsafe { PlanRef::from_raw(app().draft_path.get()) }
        .field(c"points")
        .count()
}

/// # Safety
/// Handle keys on the editor thread between draft preview calls.
#[no_mangle]
pub unsafe extern "C" fn walk_draft_key(key: i32) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    if editor.view.get() != PLAN_VIEW
        || editor.tool.get() != WALK_PATH
        || editor.draft_path.get().is_null()
    {
        return false;
    }
    match key {
        13 => unsafe {
            media_command(WALK_PATH);
        },
        27 | 8 => {
            let mut points =
                unsafe { PlanEdit::from_raw(editor.draft_path.get()) }.into_field(c"points");
            if key == 8 {
                let index = points.view().count() - 1;
                points.remove(index);
            }
            editor.walk_click_valid.set(false);
            if key == 27 || points.view().count() == 0 {
                unsafe {
                    cancel_drag();
                }
            } else {
                unsafe {
                    pointer_motion(editor.mouse.get(), 0);
                }
            }
            unsafe {
                redraw();
                status();
            }
        }
        _ => return false,
    }
    true
}

struct WalkSegment<'a> {
    points: PlanRef<'a>,
    first: V,
    last: V,
}

impl WalkSegment<'_> {
    /// End matches win over start matches, in original selection order.
    /// For prepends the new points are visited from the join outwards.
    fn join(&self, chain: &std::collections::VecDeque<V>) -> Option<(bool, bool)> {
        if chain.is_empty() {
            return Some((false, false));
        }
        let start = *chain.front()?;
        let end = *chain.back()?;
        if dist(end, self.first) <= 0.5 {
            Some((false, false))
        } else if dist(end, self.last) <= 0.5 {
            Some((false, true))
        } else if dist(start, self.last) <= 0.5 {
            Some((true, true))
        } else if dist(start, self.first) <= 0.5 {
            Some((true, false))
        } else {
            None
        }
    }
}

/// Assemble the first connected chain without editing its source CAD
/// shapes. Check the whole size before allocating or reading the points.
fn route_from_shapes<'a>(
    drawing: PlanRef<'_>,
    level: i32,
    selection: impl IntoIterator<Item = PlanRef<'a>>,
) -> Option<json::Owned> {
    let floor = drawing.field(c"levels").at(level).id();
    let mut segments = Vec::new();
    let mut total = 1usize;
    let mut closed = false;
    for shape in selection {
        if !shape.is(c"levelId", floor)
            || !matches!(shape.text(c"kind").to_bytes(), b"line" | b"polyline")
        {
            return None;
        }
        let points = shape.field(c"pts");
        let n = points.count();
        if !(2..=4096).contains(&n) {
            return None;
        }
        total += n as usize - 1;
        closed |= shape.flag(c"closed");
        if total > 4096 || closed && !segments.is_empty() {
            return None;
        }
        segments.push(WalkSegment {
            points,
            first: points.at(0).xy(),
            last: points.at(n - 1).xy(),
        });
    }
    if segments.is_empty() {
        return None;
    }
    let mut chain = std::collections::VecDeque::with_capacity(total);
    while !segments.is_empty() {
        let (index, (prepend, reverse)) = segments
            .iter()
            .enumerate()
            .find_map(|(i, s)| Some((i, s.join(&chain)?)))?;
        let segment = segments.remove(index);
        let n = segment.points.count();
        for z in i32::from(!chain.is_empty())..n {
            let q = segment.points.at(if reverse { n - z - 1 } else { z }).xy();
            if prepend {
                chain.push_front(q);
            } else {
                chain.push_back(q);
            }
        }
    }
    if chain.len() > 2 && dist(*chain.front()?, *chain.back()?) <= 0.5 {
        closed = true;
        chain.pop_back();
    }
    let mut draft = new_route(drawing, level, chain);
    draft.edit().set_flag(c"closed", closed);
    Some(draft)
}

/// # Safety
/// The native host can also select detached CAD rows. It must lend
/// every selected row through this synchronous copy and owns the result.
#[no_mangle]
pub unsafe extern "C" fn selected_path() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let editor = app();
    if !(1..=4095).contains(&editor.selection_len()) {
        return null_mut();
    }
    let rows = (0..editor.selection_len())
        .map(|i| unsafe { PlanRef::from_raw(editor.selection_at(i as i32)) });
    route_from_shapes(
        unsafe { PlanRef::from_raw(plan()) },
        editor.level.get(),
        rows,
    )
    .map_or(null_mut(), json::Owned::into_raw)
}

fn remove_short_legs(mut walk: PlanEdit<'_>) -> bool {
    let mut points = walk.field(c"points");
    let mut previous = None;
    points.retain_rows(|point| {
        let q = point.xy();
        if previous.is_some_and(|p| dist(p, q) <= 2.) {
            return false;
        }
        previous = Some(q);
        true
    });
    points.view().count() >= 2
}

/// # Safety
/// Transfer the current editor draft or read selected drawing rows on
/// the UI thread. The settings dialog edits only this private route.
unsafe fn finish_walk(drafted: bool) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let editor = app();
    let view = ViewMark::capture();
    let mut walk = if drafted {
        let Some(mut draft) = (unsafe { take_walk_draft() }) else {
            unsafe {
                redraw();
            }
            return;
        };
        if !remove_short_legs(draft.edit()) {
            unsafe {
                redraw();
            }
            return;
        }
        draft
    } else {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let shapes = drawing.field(c"cadShapes");
        let rows = (0..editor.selection_len())
            .map(|i| shapes.resolve_child(editor.selection_at(i as i32)));
        let Some(draft) = route_from_shapes(drawing, editor.level.get(), rows) else {
            unsafe {
                notice(wide_ptr!(
                    "Select one CAD polyline or a connected chain of CAD lines on this floor."
                ));
            }
            return;
        };
        draft
    };
    if !valid_walk(walk.view()) {
        unsafe {
            notice(wide_ptr!(
                "The path is too short or too long. Choose another route."
            ));
        }
    } else if drafted || unsafe { edit_walk_path(editor.main.get(), &mut walk, None) } {
        if !mark.current() || !view.current() {
            return;
        }
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let floor = drawing
            .view()
            .field(c"levels")
            .at(editor.level.get())
            .id()
            .to_owned();
        let mut entry = drawing.append_entity(c"walkPaths", Some(&floor));
        entry.merge(walk);
        let target = entry.as_mut_ptr();
        if !target.is_null() {
            unsafe {
                select_one(target);
                changed(true);
            }
        }
    }
    if drafted && mark.same_drawing() && view.current() {
        unsafe {
            set_tool(SELECT_TOOL);
        }
    }
}

#[test]
fn route_names_use_only_canonical_positive_numbers() {
    let paths=json::Owned::from_bytes(br#"[{"name":"Path 1"},{"name":"Path 02"},{"name":"Path 2 "},{"name":"Path +2"},{"name":"Path 3"},{"name":"Path 9999999999999999999999999999999"}]"#).unwrap();
    assert_eq!(route_name(paths.view()).as_c_str(), c"Path 2");
}

#[test]
fn a_walk_accepts_either_end_of_each_segment_and_detects_closure() {
    let drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"f"}],"cadShapes":[{"levelId":"f","kind":"line","pts":[{"x":5},{"x":12}]},{"levelId":"f","kind":"polyline","pts":[{"x":5},{"y":10},{"x":-4}]},{"levelId":"f","kind":"line","pts":[{"x":-4},{"x":12}]}]}"#).unwrap();
    let rows = drawing.view().field(c"cadShapes");
    let walk = route_from_shapes(drawing.view(), 0, rows.children()).unwrap();
    assert!(walk.view().flag(c"closed"));
    let points = walk.view().field(c"points");
    assert_eq!(points.count(), 4);
    assert_eq!(points.at(0).xy().x, -4.);
    assert_eq!(points.at(1).xy().y, 10.);
    assert_eq!(points.at(3).xy().x, 12.);
    assert_eq!(rows.at(0).field(c"pts").count(), 2);
    assert!(route_from_shapes(drawing.view(), 1, rows.children()).is_none());
}

#[test]
fn a_draft_keeps_the_last_accepted_point_as_the_short_leg_anchor() {
    let mut walk = new_route(
        PlanRef::empty(),
        0,
        [v(0., 0.), v(1., 0.), v(2., 0.), v(3., 0.)],
    );
    assert!(remove_short_legs(walk.edit()));
    assert_eq!(walk.view().field(c"points").count(), 2);
    assert_eq!(walk.view().field(c"points").at(1).xy().x, 3.);
    add_walk_point(walk.edit(), v(8., 0.), 1.);
    assert!(matches!(
        add_walk_point(walk.edit(), v(0., 0.), 1.),
        WalkClick::Close
    ));
    assert!(walk.view().flag(c"closed"));
}

/// A dialog owns each editable path and all samples for the active row.
/// An edit can replace the whole row without invalidating the other rows.
struct PathForm {
    layout: DialogFrame,
    paths: Vec<Owned>,
    index: Option<usize>,
    generation: u32,
    route: Option<Playback>,
    record: bool,
    changed: bool,
    playing: Option<(u64, f64)>,
    elapsed: f64,
    document: DrawingMark,
    view: ViewMark,
}

impl PathForm {
    fn current(&self) -> bool {
        self.document.current() && self.view.current()
    }
    fn selected(&self) -> Option<&Owned> {
        self.paths.get(self.index?)
    }
    fn track(&self) -> Option<&WalkTrack> {
        self.route.as_ref().map(Playback::track)
    }
    fn duration(&self) -> f64 {
        self.track().map_or(0., WalkTrack::duration)
    }
    fn pause(&mut self, window: DialogWindow<'_>) {
        self.playing = None;
        window.stop_timer(1);
        window.child_text(17, wide_str!("Preview"));
    }
    fn seek(&mut self, window: DialogWindow<'_>, seconds: f64) {
        self.elapsed = clamp(seconds, 0., self.duration());
        let (position, label) = if let Some(track) = self.track() {
            let key = track.nearest_key(self.elapsed);
            (
                track.tick_at(self.elapsed),
                format!("Point {}    {:.2} s\0", key + 1, self.elapsed)
                    .encode_utf16()
                    .collect::<Vec<_>>(),
            )
        } else {
            (0, vec![0])
        };
        // SAFETY: resource 205 has a standard trackbar at ID 15.
        if let Some(slider) = unsafe { DialogSlider::attach(window, 15) } {
            slider.set(position);
        }
        window.child_text(23, &label);
        window.invalidate_child(14);
    }

    /// # Safety
    /// Invoked from the path form with the active editor scene available.
    unsafe fn preview(&mut self, window: DialogWindow<'_>, index: Option<usize>) {
        self.pause(window);
        if !window.is_live() || !self.current() {
            return;
        }
        self.index = index.filter(|&i| i < self.paths.len());
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let walk = self.selected().map_or(PlanRef::empty(), Owned::view);
        let source = drawing.field(c"walkPaths").find_id(walk.id());
        let editable = !source.is_null()
            && !group_locked(
                unsafe { PlanRef::from_raw(scene_library().data) },
                drawing,
                c"walkPaths",
                source,
            );
        self.route = unsafe { Playback::prepare(drawing, walk, 1., false) };
        let ready = self.route.is_some();
        let label = if let Some(track) = self.track() {
            let warning = if track.duration() > 300. {
                "\nVideo limit is 5 minutes."
            } else {
                ""
            };
            format!(
                "{:.2} seconds, {}{}\0",
                track.duration(),
                plan_length_text(drawing, track.length()),
                warning
            )
            .encode_utf16()
            .collect::<Vec<_>>()
        } else {
            wide_str!("No usable path").to_vec()
        };
        window.child_text(16, &label);
        for id in [12, 13, 15, 17, 18, 19, 20, 21, 22] {
            let enabled = match id {
                12 | 13 => editable,
                18 => ready && self.duration() <= 300.,
                19 => ready && editable,
                _ => ready,
            };
            window.enable_child(id, enabled);
        }
        // SAFETY: the slider is tied to this dispatch and reads only scalars.
        if let Some(slider) = unsafe { DialogSlider::attach(window, 15) } {
            if let (Some(track), Some(walk)) = (self.track(), self.selected()) {
                let marks = track.markers(walk.view()).filter_map(|(index, time, key)| {
                    (key && index > 0 && track.key(index + 1).is_some())
                        .then(|| track.tick_at(time))
                });
                slider.timeline(track.ticks(), marks);
            } else {
                slider.timeline(1000, []);
            }
        }
        let preferred = if self.record { 18 } else { 20 };
        window.default_button(if window.child_enabled(preferred) {
            preferred as u16
        } else {
            1
        });
        self.seek(window, 0.);
    }

    fn labels(&self, levels: PlanRef<'_>) -> Vec<Vec<u16>> {
        self.paths
            .iter()
            .map(|path| {
                let path = path.view();
                let mut name = [0; 512];
                let mut floor = [0; 256];
                write_wide(&mut name, path.text(c"name"));
                write_wide(
                    &mut floor,
                    levels.find_id(path.text(c"levelId")).text(c"name"),
                );
                let mut label = wide_content(&name).to_vec();
                if floor[0] != 0 {
                    label.extend("   /   ".encode_utf16());
                    label.extend_from_slice(wide_content(&floor));
                }
                label.push(0);
                label
            })
            .collect()
    }

    unsafe fn list(&mut self, window: DialogWindow<'_>) {
        self.index = self
            .paths
            .len()
            .checked_sub(1)
            .map(|last| self.index.unwrap_or(0).min(last));
        let labels = self.labels(unsafe { PlanRef::from_raw(plan()) }.field(c"levels"));
        self.generation = self.generation.wrapping_add(1);
        // SAFETY: control 10 is a standard string list box.
        let filled = unsafe { TextList::attach(window, 10) }.and_then(|list| {
            list.refill(
                labels.iter().map(Vec::as_slice),
                self.generation,
                self.index,
            )
        });
        if filled.is_none() {
            window.end(false);
            return;
        }
        unsafe {
            self.preview(window, self.index);
        }
    }

    unsafe fn edit(&mut self, window: DialogWindow<'_>, key: bool) {
        self.pause(window);
        if !window.is_live() || !self.current() {
            return;
        }
        let Some(index) = self.index else { return };
        let Some(mut draft) = self.selected().and_then(|p| p.view().duplicate()) else {
            return;
        };
        if key {
            let Some(track) = self.track() else { return };
            let nearest = track.nearest_key(self.elapsed);
            if !unsafe { edit_walk_frame(window.handle, &mut draft, track, nearest) }
                || !window.is_live()
                || !self.current()
            {
                return;
            }
            self.paths[index] = draft;
            self.changed = true;
            unsafe {
                self.preview(window, Some(index));
            }
            if let Some(sample) = self.track().and_then(|t| t.key(nearest)) {
                self.seek(window, sample.arrival);
            }
        } else if unsafe { edit_walk_path(window.handle, &mut draft, None) }
            && window.is_live()
            && self.current()
        {
            self.paths[index] = draft;
            self.changed = true;
            unsafe {
                self.list(window);
            }
        }
    }

    /// # Safety
    /// Only for resource 205. WM_DRAWITEM and WM_GETMINMAXINFO have
    /// their native, synchronous payloads. All other inputs are scalars.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        static ANCHORS: [DialogAnchor; 15] = [
            DialogAnchor {
                id: 10,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 15,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 23,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        if msg == 16 || msg == 273 && (wp as u16) == 2 {
            window.stop_timer(1);
            window.end(false);
            return 1;
        }
        if msg == 272 {
            self.layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
            if window.is_live() {
                unsafe {
                    self.list(window);
                }
            }
            return 1;
        }
        if unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) } {
            return 1;
        }
        if !matches!(msg, 43 | 273 | 275 | 276) {
            return 0;
        }
        if !self.current() {
            window.stop_timer(1);
            window.end(false);
            return 1;
        }
        match msg {
            43 if wp == 14 && lp != 0 => {
                // SAFETY: Windows lends this control's DRAWITEMSTRUCT and DC
                // through the synchronous paint. Copy it before drawing.
                let mut draw = unsafe { *(lp as *const tagDRAWITEMSTRUCT) };
                if draw.hDC.is_null() {
                    return 0;
                }
                unsafe {
                    theme_fill(draw.hDC, &mut draw.rcItem, ui_colors().field);
                }
                if let (Some(route), Some(walk)) = (&self.route, self.selected()) {
                    let camera = route.frame(
                        unsafe { PlanRef::from_raw(plan()) },
                        walk.view(),
                        self.elapsed,
                    );
                    unsafe {
                        CameraRequest::detached(camera).paint(draw.hDC, draw.rcItem);
                    }
                }
            }
            275 if wp == 1 => {
                let Some((start, offset)) = self.playing else {
                    return 0;
                };
                let time = offset + GetTickCount64().saturating_sub(start) as f64 * 0.001;
                self.seek(window, time);
                if time >= self.duration() {
                    self.pause(window);
                }
            }
            276 => {
                let Some(position) = unsafe { DialogSlider::attach(window, 15) }
                    .and_then(|bar| bar.position_from(lp))
                else {
                    return 0;
                };
                self.pause(window);
                let time = self.track().map_or(0., |track| {
                    f64::from(position) * track.duration() / f64::from(track.ticks())
                });
                self.seek(window, time);
            }
            273 => {
                let mut command = i32::from(wp as u16);
                if command == 10 {
                    match (wp >> 16) as u16 {
                        1 => {
                            let selection = unsafe { TextList::attach(window, 10) }
                                .and_then(|list| list.selected(self.generation, self.paths.len()));
                            unsafe {
                                self.preview(window, selection);
                            }
                            return 1;
                        }
                        2 => command = 12,
                        _ => return 0,
                    }
                }
                if matches!(command, 12 | 13 | 17..=22) && !window.child_enabled(command) {
                    return 1;
                }
                match command {
                    12 | 19 => unsafe { self.edit(window, command == 19) },
                    13 => {
                        if let Some(i) = self.index.filter(|&i| i < self.paths.len()) {
                            self.pause(window);
                            self.paths.remove(i);
                            self.changed = true;
                            if window.is_live() {
                                unsafe {
                                    self.list(window);
                                }
                            }
                        }
                    }
                    17 => {
                        if self.playing.is_some() {
                            self.pause(window);
                        } else if self.duration() > 0. && window.restart_timer(1, 33) {
                            if self.elapsed >= self.duration() {
                                self.seek(window, 0.);
                            }
                            self.playing = Some((GetTickCount64(), self.elapsed));
                            window.child_text(17, wide_str!("Pause"));
                        }
                    }
                    21 | 22 => {
                        self.pause(window);
                        if let (Some(track), Some(walk)) = (self.track(), self.selected()) {
                            self.seek(
                                window,
                                track.adjacent(walk.view(), self.elapsed, command == 21),
                            );
                        }
                    }
                    1 | 18 | 20 => {
                        window.stop_timer(1);
                        window.end_with(i64::from(command));
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Called from an editor command. Keep all path data private until
/// the modal form has closed and its document has been rechecked.
unsafe fn choose_path(cmd: i32) -> Option<Owned> {
    let document = DrawingMark::capture()?;
    let view = ViewMark::capture();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let paths = drawing.field(c"walkPaths");
    if paths.count() == 0 {
        if unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("There are no walkthrough paths. Draw a path on the floor plan now?"),
                wide_ptr!("Walkthrough Paths"),
                4 | 32,
            )
        } == 6
            && document.current()
            && view.current()
        {
            unsafe {
                show_view(PLAN_VIEW);
            }
            if document.current() && app().view.get() == PLAN_VIEW {
                unsafe {
                    set_tool(WALK_PATH);
                }
            }
        }
        return None;
    }
    let revision = (paths.as_ptr(), paths.stamp(0));
    let selection = paths.child_index(app().sel.get());
    let panel = paths.child_index(unsafe { walk_panel_path() });
    let preferred = if cmd == WALK_FILE {
        panel.or(selection)
    } else {
        selection.or(panel)
    };
    let floor = drawing.field(c"levels").at(app().level.get()).id();
    let index = preferred
        .map(|i| i as usize)
        .or_else(|| paths.children().position(|p| p.is(c"levelId", floor)))
        .or(Some(0));
    let form = PathForm {
        layout: DialogFrame::default(),
        paths: paths
            .children()
            .map(PlanRef::duplicate)
            .collect::<Option<_>>()?,
        index,
        generation: 0,
        route: None,
        record: cmd != WALK_PLAY
            || unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"recordPath"),
        changed: false,
        playing: None,
        elapsed: 0.,
        document,
        view,
    };
    let (answer, form) = unsafe { run_form(app().main.get(), 205, form, PathForm::message) };
    if !matches!(answer, 1 | 18 | 20) || !form.current() {
        return None;
    }
    let live = unsafe { PlanRef::from_raw(plan()) }.field(c"walkPaths");
    if (live.as_ptr(), live.stamp(0)) != revision {
        return None;
    }
    let chosen = if matches!(answer, 18 | 20) {
        if form.track().is_none() || answer == 18 && form.duration() > 300. {
            return None;
        }
        form.selected()?.view().duplicate()
    } else {
        None
    };
    if form.changed {
        let mut replacements = Owned::empty_array();
        for row in form.paths {
            if !replacements.edit().append_owned(row) {
                return None;
            }
        }
        // The replacement array has no property name until insertion.
        // Compare rows so the parent key cannot turn a no-op into an edit.
        if !live
            .children()
            .map(|row| row.stamp(0))
            .eq(replacements.view().children().map(|row| row.stamp(0)))
        {
            unsafe {
                select_one(null_mut());
            }
            unsafe { PlanEdit::from_raw(plan()) }.replace(c"walkPaths", replacements);
            unsafe {
                changed(true);
            }
        }
    }
    let mut walk = chosen?;
    if !document.same_drawing() || !form.view.current() {
        return None;
    }
    let next = DrawingMark::capture()?;
    if cmd == WALK_PLAY && !app().prefs.get().is_null() {
        unsafe { PlanEdit::from_raw(app().prefs.get()) }.set_flag(c"recordPath", answer == 18);
        unsafe {
            preferences_save();
        }
        if !next.current() || !form.view.current() {
            return None;
        }
    }
    if answer == 20 {
        let repeat = walk.view().flag(c"closed");
        let mut options = Owned::empty_object();
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("Playback"),
                c"loop",
                wide_str!("Repeat"),
                CHECK_BOX,
            )
            .initial(f64::from(repeat));
        fields
            .add(
                wide_str!("Playback"),
                c"speed",
                wide_str!("Playback speed"),
                REAL_VALUE,
            )
            .range(1., 0.1, 16.);
        if unsafe { fields.edit(wide_str!("Play Walkthrough"), &mut options) }
            && next.current()
            && form.view.current()
            && !unsafe {
                walk_play(
                    walk.as_mut_ptr(),
                    options.view().option(c"loop", repeat),
                    options.view().number(c"speed", 1.),
                )
            }
        {
            unsafe {
                notice(wide_ptr!(
                    "The route could not be played. Check the path length and speed."
                ));
            }
        }
        return None;
    }
    Some(walk)
}

unsafe extern "C" fn panorama_width(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let initial: *mut Json = context as *mut Json;
    let custom: bool = is(
        if !get(edits, c"size".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            initial
        },
        c"size".as_ptr().cast_mut(),
        c"custom".as_ptr().cast_mut(),
    );
    enable_inspector_field(h, c"width".as_ptr().cast_mut(), custom);
}

unsafe fn still_options(opt: *mut Json, panorama: bool) -> bool {
    let snapshot = recent_camera();
    let pose: *mut Json = if panorama && app().view.get() == PLAN_VIEW {
        snapshot.as_ptr()
    } else {
        app().lens.get()
    };
    if (panorama as i32) != 0
        && ((orthographic_view() as i32) != 0
            || (is(
                pose,
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        notice(wide_ptr!(
            "Use a perspective camera or Walkthrough view to export a 360 degree panorama."
        ));
        return false;
    }
    let mut width: f64 = number(
        app().prefs.get(),
        c"panoSize".as_ptr().cast_mut(),
        4096.0f64,
    );
    if !whole(width, 128, 8192) || ((width as i32) & 1) != 0 {
        width = 4096.0f64;
    }
    let defaults = render_settings_for(PlanRef::from_raw(plan()), PlanRef::from_raw(pose));
    let mut output = PlanEdit::from_raw(opt);
    output.set_number(
        c"samples",
        if panorama {
            1.
        } else {
            clamp(defaults.view().num(c"ptMaxSamples"), 1., 8.)
        },
    );
    output.set_number(
        c"bounces",
        if panorama {
            0.
        } else {
            clamp(defaults.view().number(c"ptBounces", 2.), 0., 20.)
        },
    );
    output.set_text(c"format", c"png");
    let mut fields: [Setting; 7] = [zeroed::<Setting>(); 7];
    let mut n: i32 = 0;
    if panorama {
        setstr(
            opt,
            c"size".as_ptr().cast_mut(),
            if width == 2048.0f64 {
                c"2048".as_ptr().cast_mut()
            } else {
                (if width == 4096.0f64 {
                    c"4096".as_ptr().cast_mut()
                } else {
                    (if width == 8192.0f64 {
                        c"8192".as_ptr().cast_mut()
                    } else {
                        c"custom".as_ptr().cast_mut()
                    })
                })
            },
        );
        setnum(opt, c"width".as_ptr().cast_mut(), width);
        (*(( &raw mut fields  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Image"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Panorama size"), type_: CHOICE, initial: 1.0f64, min: 0.0f64, max: 0.0f64, options: c"2048=2048 x 1024 (preview)|4096=4096 x 2048 (recommended)|8192=8192 x 4096 (maximum)|custom=Custom size".as_ptr().cast_mut(), ..zeroed() };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Custom width (even)"),
            type_: INTEGER,
            initial: 4096.0f64,
            min: 128.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"_format".as_ptr().cast_mut(),
            label: wide_ptr!("Output"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Spherical PNG, 2:1 for 360 degree viewers"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    } else {
        setnum(opt, c"width".as_ptr().cast_mut(), 1280.0f64);
        setnum(opt, c"height".as_ptr().cast_mut(), 720.0f64);
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width in pixels"),
            type_: INTEGER,
            initial: 1280.0f64,
            min: 64.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Image"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height in pixels"),
            type_: INTEGER,
            initial: 720.0f64,
            min: 64.0f64,
            max: 8192.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"samples".as_ptr().cast_mut(),
        label: wide_ptr!("Samples per pixel"),
        type_: INTEGER,
        initial: 1.0f64,
        min: 1.0f64,
        max: 256.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"bounces".as_ptr().cast_mut(),
        label: wide_ptr!("Light bounces"),
        type_: INTEGER,
        initial: 0.0f64,
        min: 0.0f64,
        max: 20.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Image"),
        path: c"exposure".as_ptr().cast_mut(),
        label: wide_ptr!("Exposure"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: -10i32 as f64,
        max: 10.0f64,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: if (panorama as i32) != 0 {
            wide_ptr!("Export 360 Panorama")
        } else {
            wide_ptr!("Path Traced Image")
        },
        target: opt,
        fields: &raw mut fields as *mut Setting,
        count: n,
        context: opt as *mut c_void,
        on_edit: (if (panorama as i32) != 0 {
            Some(panorama_width)
        } else {
            None
        }),
        ..zeroed()
    };
    'cycle1: while inspect_settings(&raw mut ui) {
        if panorama {
            if !is(
                opt,
                c"size".as_ptr().cast_mut(),
                c"custom".as_ptr().cast_mut(),
            ) {
                setnum(
                    opt,
                    c"width".as_ptr().cast_mut(),
                    atoi(text(opt, c"size".as_ptr().cast_mut())) as f64,
                );
            }
            if ((num(opt, c"width".as_ptr().cast_mut()) as i32) & 1) != 0 {
                notice(wide_ptr!(
                    "Enter an even panorama width so the height is exactly half the width."
                ));
                {
                    continue 'cycle1;
                }
            }
            if !app().prefs.get().is_null() {
                setnum(
                    app().prefs.get(),
                    c"panoSize".as_ptr().cast_mut(),
                    num(opt, c"width".as_ptr().cast_mut()),
                );
                preferences_save();
            }
        } else if num(opt, c"width".as_ptr().cast_mut()) * num(opt, c"height".as_ptr().cast_mut())
            > 16777216.0f64
        {
            notice(wide_ptr!("Choose a size up to 16 megapixels."));
            {
                continue 'cycle1;
            }
        }
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn media_command(mut cmd: i32) {
    if matches!(cmd, PATH_FROM_CAD | WALK_PATH) {
        unsafe {
            finish_walk(cmd == WALK_PATH);
        }
        return;
    }
    let walk = if matches!(cmd, WALK_FILE | WALK_SELECTED_FILE | WALK_PLAY) {
        let Some(path) = (unsafe { choose_path(cmd) }) else {
            return;
        };
        cmd = WALK_FILE;
        Some(path)
    } else {
        None
    };
    let Some(document) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let current = || document.current() && view.current();
    let mut options = Owned::empty_object();
    if cmd == WALK_FILE || cmd == ORBIT_FILE {
        let mut title = clip_title(&DrawingPath::current(&app()), cmd == ORBIT_FILE);
        if let Some(route) = &walk {
            let name = route.view().text(c"name");
            if !name.is_empty() {
                title = name.to_owned();
            }
        }
        if !video_options(options.as_mut_ptr(), cmd) || !current() {
            return;
        }
        if let Some(file) = choose_video(options.view().is(c"format", c"webm"), &title) {
            if !current() {
                return;
            }
            let route = walk
                .as_ref()
                .map_or(null_mut(), |owner| owner.as_ptr().cast_mut());
            if !render_media(file.as_ptr(), cmd, options.as_mut_ptr(), route) {
                notice(wide_ptr!("Could not save the video. Check the Windows encoder, file location and path. Videos are limited to 5 minutes or 512 MB."));
            }
        }
    } else {
        let pan = cmd == PANORAMA_FILE;
        if !still_options(options.as_mut_ptr(), pan) || !current() {
            return;
        }
        let suffix = if pan {
            c"Panorama"
        } else {
            c"Path Traced Image"
        };
        let request =
            PictureRequest::new(&DrawingPath::current(&app()), options.view(), None, suffix);
        if let Some(file) = request.and_then(|request| request.choose()) {
            if !current() {
                return;
            }
            if !render_media(file.as_ptr(), cmd, options.as_mut_ptr(), null_mut()) {
                notice(wide_ptr!(
                    "Could not save the image. Check the file location, model size and settings."
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec3(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }

    fn close(a: V3, b: V3) -> bool {
        let d = diff(a, b);
        dot3(d, d) < 1e-20
    }

    fn random_mesh(n: usize) -> Vec<Facet> {
        let mut seed = 12345;
        (0..n)
            .map(|i| Facet {
                p: times(random_direction(&mut seed), 40.0),
                ab: times(random_direction(&mut seed), 6.0),
                ac: times(random_direction(&mut seed), 6.0),
                color: if i % 3 == 0 { GLASS_BIT } else { i as u32 },
                map: -1,
                image: 0,
            })
            .collect()
    }

    fn settings_for(width: i32, height: i32) -> TraceSettings {
        let mut set = TraceSettings::new(R_EXPORT, width, height, 1, 0);
        set.lens = aim(false, ZERO, vec3(0.0, 0.0, -1.0), 60.0, false);
        set.saturation = 1.0;
        set.hue_cos = 1.0;
        set.brightness = 1.0;
        set.environment = 1.0;
        set.lighting = 1.0;
        set
    }

    fn buffers(width: usize, rows: usize) -> FrameBuffers {
        FrameBuffers {
            first_row: 0,
            rows: rows as i32,
            capacity_rows: rows as i32,
            output_first: 0,
            output_end: rows as i32,
            pixels: vec![7; width * rows],
            filtered: Vec::new(),
            surfaces: Some(vec![7; width * rows]),
            radiance: Some(vec![0.0; width * rows * 3]),
        }
    }

    #[test]
    fn tree_finds_the_same_faces_as_a_full_search() {
        let mut faces = random_mesh(3000);
        let mut tree = Vec::new();
        build_tree(&mut faces, 0, 0, &mut tree, &Control::default());
        assert!(tree.len() < 2 * faces.len());
        let mut covered = vec![0; faces.len()];
        for b in tree.iter().filter(|b| b.count > 0) {
            for n in &mut covered[b.first as usize..(b.first + b.count) as usize] {
                *n += 1;
            }
        }
        assert!(covered.iter().all(|&n| n == 1));
        // A one-leaf tree with unlimited bounds tests every face.
        let far = 1e+30;
        let flat = [Branch {
            lo: vec3(-far, -far, -far),
            hi: vec3(far, far, far),
            first: 0,
            count: faces.len() as i32,
            second: 0,
            axis: 0,
        }];
        let fast = Mesh3 {
            faces: &faces,
            tree: &tree,
        };
        let slow = Mesh3 {
            faces: &faces,
            tree: &flat,
        };
        let mut seed = 99;
        let mut hits = 0;
        for _ in 0..2000 {
            let ray = Ray {
                origin: times(random_direction(&mut seed), 60.0),
                dir: random_direction(&mut seed),
            };
            let a = fast.hit(ray, 1e+12, false).map(|(_, d)| d);
            let b = slow.hit(ray, 1e+12, false).map(|(_, d)| d);
            assert_eq!(a, b);
            hits += a.is_some() as i32;
            let a = fast.hit(ray, 1e+12, true);
            assert_eq!(a.is_some(), slow.hit(ray, 1e+12, true).is_some());
            assert!(a.is_none_or(|(f, _)| f.color & GLASS_BIT == 0));
        }
        assert!(hits > 100);
    }

    #[test]
    fn tree_handles_coincident_faces_and_empty_meshes() {
        let mut faces = vec![random_mesh(1)[0]; 500];
        let mut tree = Vec::new();
        build_tree(&mut faces, 0, 0, &mut tree, &Control::default());
        assert!(tree.iter().all(|b| b.count <= 8));
        let empty = Mesh3 {
            faces: &[],
            tree: &[],
        };
        let ray = Ray {
            origin: ZERO,
            dir: WHITE,
        };
        assert!(empty.hit(ray, 1e+12, false).is_none());
    }

    #[test]
    fn row_queue_gives_out_matching_disjoint_rows() {
        let mut frame = buffers(5, 4);
        frame.rows = 3;
        for row in RowQueue::new(&mut frame, 5) {
            assert_eq!(row.surfaces.unwrap(), [0; 5]);
            row.pixels.fill(row.index as u32);
            row.radiance.unwrap().fill(row.index as f32);
        }
        // The unused fourth row is left alone.
        assert_eq!(frame.pixels[4..6], [0, 1]);
        assert_eq!(frame.pixels[14..], [2, 7, 7, 7, 7, 7]);
        assert_eq!(frame.radiance.unwrap()[29..31], [1.0, 2.0]);
        assert_eq!(frame.surfaces.unwrap()[14..], [0, 7, 7, 7, 7, 7]);
    }

    #[test]
    fn render_workers_borrow_textures_without_editor_or_gl_handles() {
        fn shareable<T: Send + Sync>() {}
        shareable::<TraceMaps<'_>>();
        let mut pixels = [0xff102030, 0xffeeddcc];
        let mut relief = [255, 0];
        let mut materials = [MaterialMap {
            pixels: pixels.as_mut_ptr(),
            relief: relief.as_mut_ptr(),
            width: 2,
            height: 1,
            ..Default::default()
        }];
        let book = MaterialBook {
            maps: materials.as_mut_ptr(),
            n: 1,
            cap: 1,
            ..Default::default()
        };
        // SAFETY: the complete initialized arrays stay put through both joins.
        let maps = unsafe { TraceMaps::new(MaterialTable::read(&book)) };
        assert!(maps.get(-1).is_none());
        assert!(maps.get(1).is_none());
        thread::scope(|scope| {
            let first = scope.spawn(|| maps.get(0).unwrap().color(v(0.25, 0.5)));
            let second = scope.spawn(|| maps.get(0).unwrap().height(v(0.75, 0.5)));
            assert_eq!(first.join().unwrap(), 0xff102030);
            assert_eq!(second.join().unwrap(), 0.);
        });
    }

    #[test]
    fn workers_match_a_single_thread() {
        let (width, height) = (37, 23);
        let mut data = TraceData {
            set: settings_for(width, height),
            sky: SceneSky::plain(0x406080),
            lights: Lamps::default(),
            book: SceneBook::default(),
            faces: random_mesh(800),
            tree: Vec::new(),
        };
        data.set.bounces = 2;
        data.set.samples = 2;
        let control = Control::default();
        build_tree(&mut data.faces, 0, 0, &mut data.tree, &control);
        let strip = Strip {
            first_row: 0,
            output_first: 1,
            output_end: 5,
        };
        // SAFETY: as above.
        let tracer = unsafe { data.tracer(true, &control) };
        let run = |helpers| {
            let mut frame = buffers(width as usize, height as usize);
            let rows = Mutex::new(RowQueue::new(&mut frame, width));
            thread::scope(|scope| {
                for _ in 0..helpers {
                    scope.spawn(|| tracer.scanlines(&rows, &strip));
                }
                tracer.scanlines(&rows, &strip);
            });
            core::mem::drop(rows);
            (frame.pixels, frame.surfaces, frame.radiance)
        };
        let one = run(0);
        assert_eq!(control.completed.load(Ordering::SeqCst), 4);
        assert!(one == run(6));
        assert!(one.1.unwrap().iter().any(|&id| id != 0));
        // A canceled job leaves the image alone.
        control.stop();
        assert!(run(2).0.iter().all(|&p| p == 7));
    }

    #[test]
    fn camera_rays_point_where_the_lens_does() {
        let set = settings_for(200, 100);
        let ray = set.primary(100.0, 50.0);
        assert!(close(ray.dir, vec3(0.0, 0.0, -1.0)));
        assert!(set.primary(200.0, 50.0).dir.x > 0.0);
        assert!(set.primary(100.0, 0.0).dir.y > 0.0);
        // A panorama's edges look backward and its top looks up.
        let lens = &set.lens;
        let ray = primary(lens, 200, 100, true, 200.0, 50.0);
        assert!(close(ray.dir, vec3(0.0, 0.0, 1.0)));
        let ray = primary(lens, 200, 100, true, 100.0, 0.0);
        assert!(close(ray.dir, vec3(0.0, 1.0, 0.0)));
        // Looking straight down still gives a usable frame.
        let down = aim(false, ZERO, vec3(0.0, -5.0, 0.0), 60.0, true);
        assert_eq!(down.scale, 30.0);
        assert_eq!(dot3(down.right, down.forward), 0.0);
        assert_eq!(dot3(down.up, down.up), 1.0);
    }

    #[test]
    fn exposure_skips_bad_values_and_handles_empty_input() {
        assert_eq!(exposure_gain(&mut []), (1.0, 8.0));
        assert_eq!(exposure_gain(&mut [f64::NAN, f64::INFINITY]), (1.0, 8.0));
        let (gain, peak) = exposure_gain(&mut [f64::NAN, 0.2, 0.2]);
        assert!((gain - 1.0).abs() < 1e-12 && (peak - 2.4).abs() < 1e-12);
        let mut limit = 0.0;
        // SAFETY: a zero count reads no values.
        let gain = unsafe { trace_exposure(null_mut(), 0, &raw mut limit) };
        assert_eq!((gain, limit), (1.0, 8.0));
    }

    #[test]
    fn smoothing_stays_on_one_surface() {
        let control = Control::default();
        let keys = [1, 1, 2, 2, 0, 1];
        let pixels = [0x101010, 0x202020, 0xff0000, 0xff0000, 0x123456, 0x101010];
        let mut out = [0; 6];
        smooth_surfaces(6, false, &pixels, &keys, &mut out, &control);
        assert_eq!(out[2..5], [0xff0000, 0xff0000, 0x123456]);
        assert!(out[0] > 0x101010 && out[0] < 0x202020);
        assert_eq!(out[5], 0x101010);
        // A panorama also smooths across its left and right edges.
        smooth_surfaces(6, true, &pixels, &keys, &mut out, &control);
        assert!(out[5] > 0x101010);
    }

    fn size(width: i32, height: i32) -> ImageSize {
        ImageSize::new(width, height).unwrap()
    }

    #[test]
    fn image_sizes_are_positive_and_countable() {
        assert_eq!(size(3, 5).pixels, 15);
        assert_eq!(size(3, 5).sides(), (3, 5));
        for (w, h) in [(0, 5), (5, 0), (-3, -5), (i32::MIN, 1), (i32::MAX, 1)] {
            assert_eq!(ImageSize::new(w, h), None);
        }
        // A count past 32 bits is still exact.
        let wide = size(i32::MAX / 4, i32::MAX);
        assert_eq!(wide.pixels as u128, 536870911 * 2147483647);
    }

    #[test]
    fn preview_sizes_stay_within_their_budget() {
        for single in [false, true] {
            assert_eq!(preview_size(size(640, 480), single), Some(size(640, 480)));
        }
        assert_eq!(preview_size(size(1920, 1080), false), Some(size(1687, 949)));
        assert_eq!(preview_size(size(3840, 2160), true), Some(size(2731, 1536)));
        // The short side of an extreme window never rounds to nothing.
        let strip = preview_size(size(32767, 1), false).unwrap();
        assert_eq!(strip, size(32767, 1));
        let strip = preview_size(size(100_000_000, 1), false).unwrap();
        assert_eq!((strip.width, strip.height), (12649111, 1));
    }

    #[test]
    fn resampling_covers_both_sizes() {
        let source = [0x010203, 0x040506, 0x070809, 0x0a0b0c];
        let out = resample(&source, size(2, 2), size(4, 2)).unwrap();
        assert_eq!(out.len(), 8);
        assert_eq!(out[..4], [0x030201, 0x030201, 0x060504, 0x060504]);
        let out = resample(&source, size(2, 2), size(1, 1)).unwrap();
        assert_eq!(out, [0x0c0b0a]);
        // The source must hold exactly the size it claims.
        for claimed in [size(1, 1), size(3, 1), size(3, 2)] {
            assert!(resample(&source, claimed, size(4, 2)).is_none());
        }
        assert!(resample(&[], size(1, 1), size(1, 1)).is_none());
    }

    fn preview_image(control: Arc<Control>, size: ImageSize, limit: i32) -> PreviewImage {
        PreviewImage {
            control,
            front: RwLock::new(vec![0; size.pixels].into()),
            size,
            limit,
            view: 0,
            level: 0,
            forward: ZERO,
        }
    }

    #[test]
    fn published_images_swap_channels_and_count_samples() {
        let image = preview_image(Arc::default(), size(2, 1), 4);
        assert!(image.latest().is_none());
        assert!(image.publish(&[0x112233, 0xff0000], 3));
        assert_eq!(image.published(), 3);
        let (shown, samples) = image.latest().unwrap();
        assert_eq!((&*shown, samples), (&[0xff332211, 0xff0000ff][..], 3));
        assert!(image.front.try_write().is_ok());
        assert!(image.publish(&[0xabcdef, 0x0], 4));
        assert_eq!(*shown, [0xff332211, 0xff0000ff]);
        assert_eq!(*image.latest().unwrap().0, [0xffefcdab, 0xff000000]);
        // Another size changes neither the picture nor the count.
        assert!(!image.publish(&[0x111111], 5));
        let (shown, samples) = image.latest().unwrap();
        assert_eq!((&*shown, samples), (&[0xffefcdab, 0xff000000][..], 4));
    }

    #[test]
    fn a_sample_count_is_read_together_with_its_pixels() {
        const LAST: i32 = 400;
        let image = preview_image(Arc::default(), size(64, 32), LAST);
        thread::scope(|scope| {
            scope.spawn(|| {
                for n in 1..=LAST {
                    assert!(image.publish(&[n as u32; 64 * 32], n));
                }
            });
            let mut seen = 0;
            while seen < LAST {
                let Some((front, samples)) = image.latest() else {
                    continue;
                };
                assert!(samples >= seen);
                seen = samples;
                let expected = 0xff000000 | swap_channels(samples as u32);
                assert!(front.iter().all(|&pixel| pixel == expected));
            }
        });
    }

    fn test_job() -> Box<Job> {
        // SAFETY: the editor of this test is empty and stays on this thread.
        unsafe {
            Job::new(
                settings_for(8, 4),
                Owned::empty_object(),
                Owned::empty_object(),
            )
        }
    }

    /// A preview that publishes one sample, then runs until it is canceled
    /// and counts itself as ended.
    fn waiting_preview(control: Arc<Control>, ended: &Arc<AtomicI32>) -> LivePreview {
        let image = Arc::new(preview_image(Arc::clone(&control), size(2, 1), 4));
        assert!(image.publish(&[0, 0], 1));
        let (job, ended) = (test_job(), Arc::clone(ended));
        let worker = thread::spawn(move || {
            while !control.canceled() {
                thread::yield_now();
            }
            ended.fetch_add(1, Ordering::SeqCst);
            job
        });
        LivePreview {
            image,
            worker: Some(worker),
        }
    }

    #[test]
    fn a_restart_at_the_same_tick_does_not_adopt_the_old_scene() {
        let ended = Arc::default();
        let count = || AtomicI32::load(&ended, Ordering::SeqCst);
        let first = restart_preview(42, 7);
        let failed = start_preview(first, |control| {
            assert!(editor_busy() && !control.canceled());
            let preview = waiting_preview(Arc::clone(&control), &ended);
            // While the scene loads, a message stops this view and then asks
            // for the same one again at the same tick.
            unsafe { preview_stop() };
            assert!(control.canceled());
            let second = restart_preview(42, 7);
            assert_eq!((second.signature, second.moved), (42, 7));
            assert_ne!(first, second);
            for run in [first, second] {
                assert!(!start_preview(run, |_| panic!("loaded two scenes at once")));
            }
            assert!(live_image().is_none());
            Some(preview)
        });
        // The old worker is joined, not shown, and the new run is unharmed.
        assert_eq!((failed, count()), (false, 1));
        assert!(!tracing_view() && !editor_busy());
        let second = LIVE.with_borrow(|state| state.run).unwrap();
        assert!(!start_preview(first, |_| panic!("loaded a stale scene")));
        assert!(!start_preview(second, |control| Some(waiting_preview(
            control, &ended
        ))));
        assert!(tracing_view() && count() == 1);
        // Only one preview can run at a time.
        assert!(!start_preview(second, |_| panic!(
            "replaced a live preview"
        )));
        unsafe { preview_stop() };
        assert!(!tracing_view() && count() == 2);
        assert!(!start_preview(second, |_| panic!("started after a stop")));
    }

    #[test]
    fn restarting_a_preview_joins_the_one_it_replaces() {
        let ended = Arc::default();
        let run = restart_preview(1, 0);
        assert!(!start_preview(run, |control| Some(waiting_preview(
            control, &ended
        ))));
        LIVE.with_borrow_mut(|state| state.sample = 1);
        let next = restart_preview(2, 0);
        assert_eq!(AtomicI32::load(&ended, Ordering::SeqCst), 1);
        LIVE.with_borrow(|state| {
            assert_eq!((state.run, state.sample), (Some(next), 0));
            assert!(state.preview.is_none());
        });
        unsafe { preview_stop() };
    }

    #[test]
    fn a_failed_load_is_not_repeated_and_always_frees_the_slot() {
        let run = restart_preview(1, 0);
        let panicked = std::panic::catch_unwind(|| start_preview(run, |_| panic!("no scene")));
        assert!(panicked.is_err() && !editor_busy());
        LIVE.with_borrow(|state| assert!(state.building.is_none() && !state.failed));
        assert!(start_preview(run, |_| None));
        assert!(!editor_busy());
        assert!(!start_preview(run, |_| panic!(
            "loaded a failed scene again"
        )));
        // A failure after a nested stop belongs to nobody.
        let run = restart_preview(1, 0);
        assert!(!start_preview(run, |_| {
            unsafe { preview_stop() };
            None
        }));
        LIVE.with_borrow(|state| assert!(state.run.is_none() && !state.failed));
        // The same view can be tried again as a new run.
        let ended = Arc::default();
        let run = restart_preview(1, 0);
        assert!(!start_preview(run, |control| Some(waiting_preview(
            control, &ended
        ))));
        assert!(tracing_view());
        unsafe { preview_stop() };
    }

    #[test]
    fn a_dead_worker_counts_as_ended() {
        let mut preview = LivePreview {
            image: Arc::new(preview_image(Arc::default(), size(2, 1), 4)),
            worker: Some(thread::spawn(|| panic!("worker failed"))),
        };
        while !preview.ended() {
            thread::yield_now();
        }
        assert!(preview.finish().is_none() && preview.ended());
        assert_eq!(preview.image.published(), 0);
    }

    struct TestWindow(*mut c_void);
    impl TestWindow {
        fn new() -> Self {
            const MESSAGE_ONLY: isize = -3;
            // SAFETY: an invisible window of a system class, without context.
            let handle = unsafe {
                CreateWindowExW(
                    0,
                    wide_ptr!("STATIC"),
                    wide_ptr!(""),
                    0,
                    0,
                    0,
                    0,
                    0,
                    MESSAGE_ONLY as *mut c_void,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            assert!(!handle.is_null());
            Self(handle)
        }

        /// Stopping a timer that is not running fails.
        fn stop_timer(&self) -> bool {
            // SAFETY: the window is live and belongs to this thread.
            unsafe { KillTimer(self.0, 7) != 0 }
        }
    }
    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: created on this thread and destroyed once.
            unsafe { DestroyWindow(self.0) };
        }
    }

    /// Show one wall in a walkthrough view of this test's own editor.
    fn with_wall_on_screen(run: impl FnOnce(&TestWindow)) {
        let mut drawing = Owned::from_bytes(
            br#"{"levels":[{"id":"f","elevation":0,"height":96}],
                "walls":[{"id":"w","levelId":"f","a":{"x":0,"y":0},"b":{"x":200,"y":0},"thickness":6,"height":96}],
                "rendering":{"ptMaxSamples":2,"ptBounces":1,"shadows":true,"reflections":true}}"#,
        )
        .unwrap();
        let mut library = Owned::empty_object();
        let window = TestWindow::new();
        with_test_editor(|| {
            let editor = app();
            let document = Document {
                plan: drawing.as_mut_ptr(),
                ..editor.doc.get()
            };
            let catalog = Library {
                data: library.as_mut_ptr(),
                ..editor.lib.get()
            };
            let _drawing = TemporaryCell::new(&editor.doc, document);
            let _library = TemporaryCell::new(&editor.lib, catalog);
            let _window = TemporaryCell::new(&editor.main, window.0);
            editor.view.set(WALK_VIEW);
            editor.width.set(40);
            editor.height.set(24);
            editor.target.set(v(100.0, 150.0));
            editor.eye.set(60.0);
            editor.fov.set(60.0);
            run(&window);
            unsafe { preview_stop() };
        });
    }

    /// The settings and camera that the view passes for the current frame.
    fn frame_inputs() -> (Owned, Owned) {
        // SAFETY: the test editor owns a live drawing.
        unsafe {
            let mut options = active_render_settings();
            let mut camera = captured_camera();
            apply_display_slices(options.view(), camera.edit());
            let forward = camera_lens(camera.view()).forward;
            let sun = scene_sun(options.view(), PlanRef::from_raw(plan()), forward);
            sun.apply(options.edit());
            (options, camera)
        }
    }

    /// Ask for a preview as a frame at this tick does, then free the inputs.
    fn paint_at(now: u64) {
        let (mut options, mut camera) = frame_inputs();
        // Nothing is shown without a graphics context.
        assert!(!unsafe { preview_trace(options.as_mut_ptr(), camera.as_mut_ptr(), now) });
    }

    fn wait_for_samples() {
        while !LIVE.with_borrow(|state| state.preview.as_ref().unwrap().ended()) {
            thread::yield_now();
        }
    }

    #[test]
    fn a_live_preview_owns_its_inputs_and_only_serves_its_own_view() {
        with_wall_on_screen(|window| {
            paint_at(100);
            paint_at(259);
            assert!(!tracing_view());
            paint_at(260);
            assert!(tracing_view() && !editor_busy());
            wait_for_samples();
            assert_eq!((trace_progress(), unsafe { trace_samples() }), (2, 2));
            let (front, _) = live_image().unwrap().latest().unwrap();
            assert!(front.iter().any(|&pixel| pixel != front[0]));

            // The timer refreshes once more, then stops itself.
            unsafe { preview_timer() };
            assert_eq!(LIVE.with_borrow(|state| state.sample), 2);
            assert!(!window.stop_timer());
            assert!(tracing_view());

            let mut name = std::env::temp_dir();
            name.push(format!("oa-preview-{}.png", std::process::id()));
            let units: Vec<u16> = name.to_str().unwrap().encode_utf16().collect();
            let path = DrawingPath::new(&units).unwrap();
            let mut options = Owned::empty_object();
            let mut save = || unsafe { save_live_preview(path.as_ptr(), options.as_mut_ptr()) };
            assert!(save());
            assert!(std::fs::read(&name).unwrap().starts_with(b"\x89PNG"));
            std::fs::remove_file(&name).unwrap();

            // Another camera, floor or light setting does not match.
            let editor = app();
            let yaw = editor.yaw.replace(0.4);
            assert!(unsafe { trace_samples() } == 0 && !save());
            editor.yaw.set(yaw);
            editor.level.set(1);
            assert!(unsafe { trace_samples() } == 0 && trace_progress() == 0);
            editor.level.set(0);
            let mode = editor.lights_mode.replace(1);
            assert_eq!(unsafe { trace_samples() }, 0);
            editor.lights_mode.set(mode);
            assert_eq!(unsafe { trace_samples() }, 2);
            assert!(unsafe { save_live_preview(null_mut(), null_mut()) } == false);
            editor.width.set(8193);
            assert!(!save() && !name.exists());
            editor.width.set(40);

            // The same view at the same tick is a new run after a stop.
            unsafe { preview_stop() };
            paint_at(100);
            assert!(!tracing_view() && unsafe { trace_samples() } == 0);
            paint_at(260);
            assert!(tracing_view());
            unsafe { preview_stop() };
            assert!(!window.stop_timer() && !tracing_view());
        });
    }

    #[test]
    fn preview_timers_run_only_while_a_run_needs_them() {
        with_wall_on_screen(|window| {
            paint_at(100);
            unsafe { preview_timer() };
            assert!(window.stop_timer());
            // Printing leaves the live preview alone. A plan view ends it.
            unsafe { preview_stop() };
            paint_at(100);
            let editor = app();
            editor.view.set(PLAN_VIEW);
            editor.printing.set(true);
            unsafe { preview_timer() };
            assert!(LIVE.with_borrow(|state| state.run.is_some()));
            editor.printing.set(false);
            unsafe { preview_timer() };
            assert!(LIVE.with_borrow(|state| state.run.is_none()) && !window.stop_timer());
            editor.view.set(WALK_VIEW);

            // A scene without faces fails once, without a timer or a retry.
            let full = editor.doc.get();
            let mut empty = Owned::from_bytes(br#"{"rendering":{"ptOnlyBackdrop":true}}"#).unwrap();
            let bare = Document {
                plan: empty.as_mut_ptr(),
                ..full
            };
            editor.doc.set(bare);
            paint_at(100);
            paint_at(260);
            assert!(LIVE.with_borrow(|state| state.failed) && !tracing_view());
            assert!(!window.stop_timer());
            paint_at(500);
            assert!(LIVE.with_borrow(|state| state.failed));
            editor.doc.set(full);
            paint_at(600);
            paint_at(760);
            assert!(tracing_view());

            // A late timer message without a run cannot leave one behind.
            unsafe { preview_stop() };
            assert_ne!(unsafe { SetTimer(window.0, 7, 10000, None) }, 0);
            unsafe { preview_timer() };
            assert!(!window.stop_timer());
        });
    }

    #[test]
    fn a_canceled_scene_never_reaches_a_worker() {
        with_wall_on_screen(|_| {
            let begin = |control| {
                let (mut options, mut camera) = frame_inputs();
                // SAFETY: both trees are live for the copy.
                unsafe {
                    let inputs = PreviewInputs::copy(
                        size(40, 24),
                        options.as_mut_ptr(),
                        camera.as_mut_ptr(),
                    );
                    begin_preview(inputs.unwrap(), false, control)
                }
            };
            let control = Arc::<Control>::default();
            control.stop();
            assert!(begin(Arc::clone(&control)).is_none());
            // Nothing that was started still holds the control.
            assert_eq!(Arc::strong_count(&control), 1);
            assert!(begin(Arc::default()).is_some());
            // Missing inputs are refused before anything is read.
            assert!(unsafe { PreviewInputs::copy(size(1, 1), null_mut(), null_mut()) }.is_none());
        });
    }

    #[test]
    fn single_pictures_do_not_nest_or_disturb_the_live_preview() {
        with_wall_on_screen(|_| {
            paint_at(100);
            let run = LIVE.with_borrow(|state| state.run);
            let editor = app();
            let _printing = TemporaryCell::new(&editor.printing, true);
            paint_at(100);
            assert!(!SINGLE.get() && !editor_busy());
            let mut loaded = 0;
            assert!(!single_picture(|| {
                loaded += 1;
                assert!(editor_busy());
                // A frame painted while this scene loads is refused.
                assert!(!single_picture(|| panic!("loaded a second picture")));
                paint_at(100);
                None
            }));
            assert!(!single_picture(|| {
                loaded += 1;
                None
            }));
            assert!(loaded == 2 && !SINGLE.get() && !editor_busy());
            assert!(LIVE.with_borrow(|state| state.run) == run && !tracing_view());
        });
    }

    fn task_for(job: Box<Job>) -> MediaTask {
        MediaTask::new(job)
    }

    #[test]
    fn media_progress_is_bounded_and_cancellation_is_idempotent() {
        let mut job = test_job();
        job.data.set.height = 480;
        let task = task_for(job);
        assert_eq!(task.percent(), None);
        task.control.frames.store(10, Ordering::Release);
        task.control.completed.store(2400, Ordering::Release);
        assert_eq!(task.percent(), Some(50));
        task.control.completed.store(i32::MAX, Ordering::Release);
        assert_eq!(task.percent(), Some(100));
        task.control.stop();
        task.control.stop();
        assert_eq!(task.percent(), None);
        // A canceled task keeps its job instead of starting a worker.
        assert!(!unsafe { task.start() });
        assert!(task.worker.borrow().is_none());
        assert!(task.job.take().is_some());
        assert!(!task.finish());
        assert!(!task.finish());
    }

    #[test]
    fn a_media_task_starts_once_and_is_joined_when_dropped() {
        let task = task_for(test_job());
        // SAFETY: the job has no catalog, and the worker is joined below.
        assert!(unsafe { task.start() });
        assert!(unsafe { task.start() });
        assert!(task.job.take().is_none());
        // An empty model has nothing to draw.
        assert!(!task.finish());
        assert!(!unsafe { task.start() });

        let task = task_for(test_job());
        let (control, job) = (Arc::clone(&task.control), task.job.take().unwrap());
        let ended = Arc::new(AtomicI32::new(0));
        let counter = Arc::clone(&ended);
        task.worker.replace(Some(thread::spawn(move || {
            while !control.canceled() {
                thread::yield_now();
            }
            counter.store(1, Ordering::SeqCst);
            (job, false)
        })));
        core::mem::drop(task);
        assert_eq!(ended.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn media_settings_reject_sizes_the_renderer_cannot_hold() {
        let check = |json: &str, command| {
            let options = Owned::from_bytes(json.as_bytes()).unwrap();
            media_settings(options.view(), command).map(|(set, fps)| (set.width, set.height, fps))
        };
        let still = r#"{"width":8192,"height":2048}"#;
        assert_eq!(check(still, R_EXPORT), Some((8192, 2048, 24)));
        assert_eq!(check(still, PANORAMA_FILE), Some((8192, 4096, 24)));
        assert_eq!(check(still, ORBIT_FILE), None);
        for bad in [
            r#"{}"#,
            r#"{"width":8192,"height":2049}"#,
            r#"{"width":-64,"height":-64}"#,
            r#"{"width":64.5,"height":64}"#,
            r#"{"width":1e300,"height":1e300}"#,
            r#"{"width":64,"height":64,"samples":0}"#,
            r#"{"width":64,"height":64,"bounces":21}"#,
            r#"{"width":64,"height":64,"fps":61}"#,
            r#"{"width":64,"height":64,"exposure":-11}"#,
        ] {
            assert_eq!(check(bad, R_EXPORT), None, "{bad}");
        }
        assert_eq!(check(r#"{"width":65,"height":64}"#, WALK_FILE), None);
        // No options at all are refused before the drawing is read.
        assert!(!unsafe { render_media(null_mut(), R_EXPORT, null_mut(), null_mut()) });
    }

    /// Every field of a job is named here. One that is not sendable by itself
    /// must be explained where Job promises that it can move.
    #[test]
    fn the_promise_to_move_a_job_covers_only_known_fields() {
        fn sendable<T: Send>(_: &T) {}
        let job = test_job();
        let Job {
            control,
            data:
                TraceData {
                    set,
                    sky: _,
                    lights,
                    book: _,
                    faces,
                    tree,
                },
            frame,
            fps,
            limit,
            view,
            level,
            strips,
            denoising,
            path,
            inputs:
                SceneInputs {
                    library: _,
                    view: scene,
                    lighting,
                },
            options: _,
            walk: _,
            model: _,
            camera: _,
            render: _,
            ground: _,
        } = &*job;
        sendable(control);
        sendable(set);
        sendable(lights);
        sendable(faces);
        sendable(tree);
        sendable(frame);
        sendable(&[fps, limit, view, level, scene]);
        sendable(&[strips, denoising]);
        sendable(path);
        sendable(lighting);
        // The sky's picture is shared with the editor, but never changes.
        fn shareable<T: Send + Sync>() {}
        shareable::<Arc<Backdrop>>();
        shareable::<Arc<PreviewImage>>();
    }

    #[test]
    fn live_previews_are_confined_to_their_desktop_thread() {
        let run = restart_preview(123, 5);
        thread::spawn(move || {
            assert!(!current_run(run));
            assert!(!tracing_view());
            assert_eq!(trace_progress(), 0);
            // Nothing done here reaches the preview of the other thread.
            assert!(!start_preview(run, |_| panic!("started on another thread")));
            unsafe { preview_stop() };
        })
        .join()
        .unwrap();
        assert!(current_run(run));
        unsafe { preview_stop() };
        assert!(!current_run(run));
    }

    #[test]
    fn pictures_turn_about_their_plant() {
        let mut f = Facet {
            p: vec3(3.0, 5.0, 2.0),
            ab: vec3(1.0, 0.0, 0.0),
            ac: vec3(0.0, 1.0, 0.0),
            color: 0,
            map: -1,
            image: 1,
        };
        turn_facet(&mut f, v(2.0, 2.0), 3.141592653589793 / 2.0);
        assert!(close(f.p, vec3(2.0, 5.0, 3.0)));
        assert!(close(f.ab, vec3(0.0, 0.0, 1.0)));
        assert!(close(f.ac, vec3(0.0, 1.0, 0.0)));
    }
}
