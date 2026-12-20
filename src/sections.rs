//! Section views: clip planes, cut triangles and the filled caps on the cut.
//!
//! `slice_model` draws a scene through callbacks that clip every triangle.
//! Where the first plane passes through a solid, each triangle leaves one edge
//! in an `Outline`. Once the solid is finished its edges are welded into rings
//! and filled. Geometry below works on slices and owned buffers; raw pointers
//! remain only where the native interface hands over a plan or a scene, and
//! where `Output` and `Source` reach the caller's callbacks and the view.
use crate::*;
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    marker::PhantomData,
    ptr::NonNull,
};

/// A section has at most six planes of its own, and the sliders add three.
const MAX_PLANES: usize = 9;
/// `cut_triangle` callers pass six planes and room for ten points.
const MAX_TRIANGLE_PLANES: i32 = 6;
const MAX_TRIANGLE_POINTS: usize = 10;
const MAX_FACE_POINTS: usize = 13;
const MAX_CUT_EDGES: usize = 65536;
const MAX_CUT_WORK: usize = 4194304;
const MAX_EARTH_HOLES: usize = 4096;
const MAX_ROOM_SPANS: usize = 256;
const MAX_ROOM_CORNERS: usize = 8192;
/// A callback which answers every cap with another solid would never end.
const MAX_NESTED_CAPS: usize = 16;
const GROUND_RADIUS: f64 = 25000.0;
/// Outlines drawn over an x-ray view. They are not part of a solid.
const XRAY_OUTLINE: u32 = 0x08000000;
/// Marks a color as a section cap, and one that names its own poche finish.
const CAP_COLOR: u32 = 0x20000000;
const CAP_FINISH: u32 = 0x40000000;
const POCHE_COLOR: u32 = 0x393633;
const EARTH_COLOR: u32 = 0xb6a28a;

/// Ordered values compare as the C comparators did, with -0 equal to 0.
/// `total_cmp` also gives NaN a place, so a bad vertex cannot upset a sort.
fn ascending(a: f64, b: f64) -> Ordering {
    (a + 0.0).total_cmp(&(b + 0.0))
}

/// The clip planes of one view. A point is kept where `n . p + k >= 0`.
#[derive(Copy, Clone, Default)]
pub(crate) struct Cuts {
    planes: [CutPlane; MAX_PLANES],
    len: usize,
}

impl Cuts {
    fn push(&mut self, n: V3, k: f64) {
        self.planes[self.len] = CutPlane { n, k };
        self.len += 1;
    }

    /// Keep the side of `a` which `u` points at.
    fn push_vertical(&mut self, a: V, u: V) {
        self.push(axis(u.x, 0.0, u.y), -dot(a, u));
    }

    pub(crate) fn as_slice(&self) -> &[CutPlane] {
        &self.planes[..self.len]
    }
}

fn axis(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

/// `heights` is the clipY pair of the camera's section, if it has one.
fn section_cuts(p: PlanRef, camera: PlanRef, heights: Option<[f64; 2]>, cuts: &mut Cuts) {
    let s = camera.field(c"section");
    let clip = camera.field(c"clip");
    if camera.is(c"view", c"floor-overview") {
        let level = p.field(c"levels").find_id(camera.text(c"levelId"));
        if level.is_null() {
            return;
        }
        let y = level.num(c"elevation");
        cuts.push(axis(0.0, -1.0, 0.0), (y + level.num(c"height")) - 0.25);
        if !camera.option(c"showLowerFloors", true) {
            cuts.push(
                axis(0.0, 1.0, 0.0),
                (-y) + level.num(c"floorThickness") + 0.5,
            );
        }
    } else if !s.is_null() && length(s.direction()) > 1e-6 {
        let u = unit(s.direction());
        let d = mul(perp(u), if s.num(c"look") == -1.0 { -1.0 } else { 1.0 });
        let a = s.point(c"a");
        cuts.push_vertical(a, d);
        let back = s.num(c"backClip");
        if back > 0.0 {
            cuts.push_vertical(add(a, mul(d, back)), mul(d, -1.0));
        }
        if s.flag(c"clipSides") {
            cuts.push_vertical(a, u);
            cuts.push_vertical(s.point(c"b"), mul(u, -1.0));
        }
        if let Some([low, high]) = heights {
            cuts.push(axis(0.0, 1.0, 0.0), -low);
            cuts.push(axis(0.0, -1.0, 0.0), high);
        }
    } else if !clip.is_null() {
        let normal = clip.field(c"normal");
        let d = axis(normal.num(c"x"), normal.num(c"y"), normal.num(c"z"));
        let m = dot3(d, d).sqrt();
        if m > 1e-5 {
            cuts.push(times(d, 1.0 / m), clip.num(c"constant") / m);
        }
    }
}

/// Planes set by the view sliders, measured from the sides of the model.
fn slider_cuts(sliders: PlanRef, b: Bounds, top: f64, cuts: &mut Cuts) {
    if sliders.flag(c"sliceX") {
        let offset = sliders.num(c"sliceXPos");
        if sliders.num(c"sliceXFrom") < 0.0 {
            cuts.push(axis(-1.0, 0.0, 0.0), b.hi.x - offset);
        } else {
            cuts.push(axis(1.0, 0.0, 0.0), (-b.lo.x) - offset);
        }
    }
    if sliders.flag(c"sliceY") {
        let offset = sliders.num(c"sliceYPos");
        if sliders.num(c"sliceYFrom") < 0.0 {
            cuts.push(axis(0.0, 0.0, -1.0), b.hi.y - offset);
        } else {
            cuts.push(axis(0.0, 0.0, 1.0), (-b.lo.y) - offset);
        }
    }
    if sliders.flag(c"sliceZ") {
        cuts.push(axis(0.0, -1.0, 0.0), top - sliders.num(c"sliceZPos"));
    }
}

fn read_section_cuts(plan: PlanRef<'_>, camera: PlanRef<'_>) -> Cuts {
    let ys = camera.field(c"section").field(c"clipY");
    let heights = (ys.count() == 2).then(|| [ys.at(0).scalar_number(), ys.at(1).scalar_number()]);
    let mut cuts = Cuts::default();
    section_cuts(plan, camera, heights, &mut cuts);
    cuts
}

pub(crate) fn read_camera_cuts(lib: PlanRef<'_>, plan: PlanRef<'_>, camera: PlanRef<'_>) -> Cuts {
    let mut cuts = read_section_cuts(plan, camera);
    let sliders = camera.field(c"_slices");
    if !sliders.is_null() {
        let size = model_extent(lib, plan);
        if size.bounds.valid {
            slider_cuts(sliders, size.bounds, size.high, &mut cuts);
        }
    }
    cuts
}

/// Copy to a C buffer. Only the planes in use are written.
///
/// # Safety
/// `planes` must have room for every plane in `cuts`.
unsafe fn store_cuts(cuts: &Cuts, planes: *mut CutPlane) -> i32 {
    let used = cuts.as_slice();
    if !used.is_empty() {
        // SAFETY: the caller provides the room, apart from this local list.
        unsafe { planes.copy_from(used.as_ptr(), used.len()) };
    }
    used.len() as i32
}

/// Write the planes of a section camera and return their number, at most six.
///
/// # Safety
/// Both trees must be null or live, and `planes` must have room for six.
#[no_mangle]
pub unsafe extern "C" fn section_planes(
    p: *mut Json,
    camera: *mut Json,
    planes: *mut CutPlane,
) -> i32 {
    // SAFETY: the trees stay live while they are read.
    let cuts = unsafe { read_section_cuts(PlanRef::from_raw(p), PlanRef::from_raw(camera)) };
    // SAFETY: a camera has at most six planes without its sliders.
    unsafe { store_cuts(&cuts, planes) }
}

fn side_of(p: CutPlane, q: V3) -> f64 {
    dot3(p.n, q) + p.k
}

fn intersection3(a: V3, b: V3, da: f64, db: f64) -> V3 {
    let t = da / (da - db);
    plus(times(a, 1.0 - t), times(b, t))
}

/// The points of one clipped face.
#[derive(Default)]
struct Polygon {
    points: [V3; MAX_FACE_POINTS],
    len: usize,
}

impl Polygon {
    /// None once the polygon is full.
    fn push(&mut self, p: V3) -> Option<()> {
        *self.points.get_mut(self.len)? = p;
        self.len += 1;
        Some(())
    }

    fn as_slice(&self) -> &[V3] {
        &self.points[..self.len]
    }

    /// Keep the part of `face` in front of the plane.
    fn clip(&mut self, face: &[V3], plane: CutPlane) -> Option<()> {
        // A point on the plane counts as neither side.
        let side = |q| {
            let d = side_of(plane, q);
            if d.abs() < 1e-7 {
                0.0
            } else {
                d
            }
        };
        self.len = 0;
        let mut prev = *face.last()?;
        let mut dp = side(prev);
        for &q in face {
            let d = side(q);
            if (d < 0.0 && dp > 0.0) || (d > 0.0 && dp < 0.0) {
                self.push(intersection3(prev, q, dp, d))?;
            }
            if d >= 0.0 {
                self.push(q)?;
            }
            dp = d;
            prev = q;
        }
        (self.len >= 3).then_some(())
    }
}

/// Clip a triangle by every plane. None if nothing is left of it.
/// One convex polygon gains at most one vertex per clip plane.
fn clip_face(planes: &[CutPlane], face: [V3; 3]) -> Option<Polygon> {
    if planes.len() > MAX_PLANES {
        return None;
    }
    let mut kept = Polygon::default();
    kept.points[..3].copy_from_slice(&face);
    kept.len = 3;
    let mut next = Polygon::default();
    for &plane in planes {
        next.clip(kept.as_slice(), plane)?;
        std::mem::swap(&mut kept, &mut next);
    }
    Some(kept)
}

/// Clip one triangle and return the number of points left, or 0.
///
/// # Safety
/// `planes` must hold `n` planes and `out` must have room for ten points.
#[no_mangle]
pub unsafe extern "C" fn cut_triangle(
    planes: *mut CutPlane,
    n: i32,
    a: V3,
    b: V3,
    c: V3,
    out: *mut V3,
) -> i32 {
    if !(0..=MAX_TRIANGLE_PLANES).contains(&n) {
        return 0;
    }
    let planes = if n == 0 {
        &[]
    } else {
        // SAFETY: the caller supplies `n` planes, now known to be 1 to 6.
        unsafe { std::slice::from_raw_parts(planes, n as usize) }
    };
    match clip_face(planes, [a, b, c]) {
        Some(face) if face.len <= MAX_TRIANGLE_POINTS => {
            // SAFETY: the caller has room for ten points.
            unsafe { out.copy_from(face.points.as_ptr(), face.len) };
            face.len as i32
        }
        _ => 0,
    }
}

/// Copy only the cut controls. A legacy caller can supply options from
/// inside the camera, even from the _slices object about to be replaced.
struct CameraSlices {
    hide: Option<bool>,
    cuts: Option<json::Owned>,
}

impl CameraSlices {
    fn read(options: PlanRef<'_>) -> Self {
        let hide = options
            .has(c"hideFacingWalls")
            .then(|| options.flag(c"hideFacingWalls"));
        let active = [c"sliceX", c"sliceY", c"sliceZ"]
            .into_iter()
            .any(|key| options.flag(key));
        let cuts = active.then(|| {
            let mut cuts = json::Owned::empty_object();
            for key in [
                c"sliceX",
                c"sliceY",
                c"sliceZ",
                c"sliceXPos",
                c"sliceYPos",
                c"sliceZPos",
                c"sliceXFrom",
                c"sliceYFrom",
            ] {
                cuts.edit().copy_field(options, key);
            }
            cuts
        });
        Self { hide, cuts }
    }

    fn apply(self, mut camera: PlanEdit<'_>, level: Option<&std::ffi::CStr>) {
        if let Some(hide) = self.hide {
            camera.set_flag(c"hideFacing", hide);
        }
        camera.unset(c"_topLevel");
        camera.unset(c"_slices");
        if let Some(cuts) = self.cuts {
            camera.replace(c"_slices", cuts);
        }
        if let Some(level) = level.filter(|_| {
            !camera.view().has(c"section") && !camera.view().is(c"view", c"floor-overview")
        }) {
            camera.set_text(c"_topLevel", level);
        }
    }
}

/// Saved poses, sheet drawings and model exports are independent of the
/// floor visibility setting currently selected in the editor.
pub(crate) fn apply_render_slices(options: PlanRef<'_>, camera: PlanEdit<'_>) {
    CameraSlices::read(options).apply(camera, None);
}

/// # Safety
/// Only called with a live drawing on its owning thread. Read the floor
/// identifier before editing any camera that may belong to that drawing.
unsafe fn display_limit() -> Option<std::ffi::CString> {
    if !editor_available() {
        return None;
    }
    let editor = app();
    if !editor.hide_above.get()
        || !editor.preview_hosts.get().is_null()
        || (editor.printing.get() && !editor.image_output.get())
        || walker_view()
        || walk_playing()
    {
        return None;
    }
    let level = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .at(editor.level.get());
    (!level.is_null()).then(|| level.id().to_owned())
}

/// # Safety
/// The editor owns its current plan. The target is a private camera draft.
pub(crate) unsafe fn apply_display_slices(options: PlanRef<'_>, camera: PlanEdit<'_>) {
    let level = unsafe { display_limit() };
    CameraSlices::read(options).apply(camera, level.as_deref());
}

/// # Safety
/// Run on the editor thread with a live plan. The camera is writable
/// and the options are readable until copied. Both may be null.
#[no_mangle]
pub unsafe extern "C" fn display_slices(options: *mut Json, camera: *mut Json) {
    if camera.is_null() {
        return;
    }
    let level = unsafe { display_limit() };
    let settings = CameraSlices::read(unsafe { PlanRef::from_raw(options) });
    settings.apply(unsafe { PlanEdit::from_raw(camera) }, level.as_deref());
}

/// # Safety
/// The options are null or readable until copied. A non-null camera is
/// writable with exclusive access for the rest of this call.
#[no_mangle]
pub unsafe extern "C" fn render_slices(options: *mut Json, camera: *mut Json) {
    if camera.is_null() {
        return;
    }
    let settings = CameraSlices::read(unsafe { PlanRef::from_raw(options) });
    settings.apply(unsafe { PlanEdit::from_raw(camera) }, None);
}

#[test]
fn slice_options_can_come_from_the_camera_being_updated() {
    let mut camera=json::Owned::from_bytes(br#"{"_topLevel":"old","_slices":{"sliceX":true,"sliceXPos":17.25,"other":4,"hideFacingWalls":false}}"#).unwrap();
    let source = camera.view().field(c"_slices").as_ptr().cast_mut();
    // SAFETY: this owner remains private during the call. Source is
    // readable until the old cuts are removed.
    unsafe { render_slices(source, camera.as_mut_ptr()) };
    assert_eq!(camera.view().field(c"_slices").num(c"sliceXPos"), 17.25);
    assert!(!camera.view().field(c"_slices").has(c"other"));
    assert!(!camera.view().has(c"_topLevel"));
    assert!(!camera.view().option(c"hideFacing", true));
    apply_render_slices(PlanRef::empty(), camera.edit());
    assert!(!camera.view().has(c"_slices"));
}

#[test]
fn floor_limit_applies_only_to_eligible_temporary_views() {
    let mut camera = json::Owned::empty_object();
    let apply = |camera: &mut json::Owned| {
        CameraSlices::read(PlanRef::empty()).apply(camera.edit(), Some(c"ground"))
    };
    apply(&mut camera);
    assert!(camera.view().is(c"_topLevel", c"ground"));
    camera.edit().set_text(c"view", c"floor-overview");
    apply(&mut camera);
    assert!(!camera.view().has(c"_topLevel"));
    camera.edit().unset(c"view");
    camera.edit().replace_object(c"section");
    apply(&mut camera);
    assert!(!camera.view().has(c"_topLevel"));
}

/// One triangle's trace on the cut plane, running left to right.
#[derive(Copy, Clone)]
struct SliceEdge {
    a: V,
    b: V,
    rgb: u32,
}

/// An edge over one strip: its height in the middle and at both sides.
#[derive(Copy, Clone, Default)]
struct Crossing {
    y: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
}

#[derive(Copy, Clone)]
struct SliceEnd {
    p: V,
    /// None once the end has been bridged to another.
    edge: Option<usize>,
}

/// Connected edges, as a forest of parent indices.
struct Components(Vec<usize>);

impl Components {
    fn root(&mut self, mut index: usize) -> usize {
        while self.0[index] != index {
            self.0[index] = self.0[self.0[index]];
            index = self.0[index];
        }
        index
    }

    fn join(&mut self, a: usize, b: usize) {
        let root = self.root(b);
        let a = self.root(a);
        self.0[a] = root;
    }
}

/// Edges left on the cut plane by one solid.
#[derive(Default)]
struct Outline {
    edges: Vec<SliceEdge>,
    /// Set when the solid is over a limit. It is then left without a cap.
    overflow: bool,
}

impl Outline {
    fn clear(&mut self) {
        self.edges.clear();
        self.overflow = false;
    }

    fn append(&mut self, a: V, b: V, rgb: u32) {
        if self.edges.len() >= MAX_CUT_EDGES {
            self.overflow = true;
            return;
        }
        let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
        self.edges.push(SliceEdge { a, b, rgb });
    }

    /// The cut of a closed mesh consists of rings. Weld shared triangle ends,
    /// bridge small seams in roof panels and discard only the open components.
    fn close_rings(&mut self) {
        let mut parts = Components((0..self.edges.len()).collect());
        let mut ends: Vec<SliceEnd> = Vec::with_capacity(self.edges.len() * 2);
        for (i, e) in self.edges.iter().enumerate() {
            let edge = Some(i);
            ends.extend([SliceEnd { p: e.a, edge }, SliceEnd { p: e.b, edge }]);
        }
        ends.sort_by(|l, r| ascending(l.p.x, r.p.x).then(ascending(l.p.y, r.p.y)));

        // An odd number of ends at one place leaves one of them loose.
        let mut loose: Vec<SliceEnd> = Vec::new();
        let mut rest = ends.as_slice();
        while let Some((&first, others)) = rest.split_first() {
            let shared = others
                .iter()
                .take_while(|end| dist(first.p, end.p) < 1e-6)
                .count();
            for end in &others[..shared] {
                if let (Some(a), Some(b)) = (first.edge, end.edge) {
                    parts.join(a, b);
                }
            }
            if shared % 2 == 0 {
                loose.push(first);
            }
            rest = &others[shared..];
        }

        // Bridge each loose end to the closest one within an inch.
        let mut work = 0;
        for i in 0..loose.len() {
            let SliceEnd { p, edge: Some(a) } = loose[i] else {
                continue;
            };
            let mut best = None;
            let mut gap = 1.000001;
            for (j, end) in loose.iter().enumerate().skip(i + 1) {
                // Not `>`, so that a NaN ends the search.
                if !(end.p.x - p.x <= gap) {
                    break;
                }
                work += 1;
                if work > MAX_CUT_WORK {
                    self.overflow = true;
                    return;
                }
                let Some(b) = end.edge else {
                    continue;
                };
                let delta = dist(end.p, p);
                if delta < gap {
                    best = Some((j, b));
                    gap = delta;
                }
            }
            let Some((j, b)) = best else {
                continue;
            };
            parts.join(a, b);
            parts.0.push(a);
            self.append(p, loose[j].p, self.edges[a].rgb);
            if self.overflow {
                return;
            }
            loose[i].edge = None;
            loose[j].edge = None;
        }
        if loose.is_empty() {
            return;
        }

        let mut open = vec![false; self.edges.len()];
        for k in loose.iter().filter_map(|end| end.edge) {
            open[parts.root(k)] = true;
        }
        let mut index = 0;
        self.edges.retain(|_| {
            let keep = !open[parts.root(index)];
            index += 1;
            keep
        });
    }

    /// Close the rings and fill them with quads between two crossings, each
    /// spanning the given strip from left to right.
    ///
    /// Sweep active edges so a large section does not rescan the whole mesh
    /// for each strip. The even-odd fill keeps holes in walls and floor slabs
    /// open.
    fn fill(&mut self, mut quad: impl FnMut(f64, f64, [Crossing; 2], u32)) {
        if self.edges.len() < 2 || self.overflow {
            return;
        }
        self.close_rings();
        if self.edges.len() < 2 || self.overflow {
            return;
        }
        self.edges.sort_by(|l, r| ascending(l.a.x, r.a.x));
        let mut xs: Vec<f64> = self.edges.iter().flat_map(|e| [e.a.x, e.b.x]).collect();
        xs.sort_unstable_by(|a, b| ascending(*a, *b));

        let mut waiting = self.edges.as_slice();
        let mut active: Vec<SliceEdge> = Vec::new();
        let mut row: Vec<Crossing> = Vec::new();
        let mut work = 0;
        for strip in xs.windows(2) {
            let (x, z) = (strip[0], strip[1]);
            let mid = (x + z) * 0.5;
            if z - x < 1e-6 {
                continue;
            }
            while let Some((&e, later)) = waiting.split_first() {
                if !(e.a.x < mid) {
                    break;
                }
                active.push(e);
                waiting = later;
            }
            work += active.len();
            if work > MAX_CUT_WORK {
                return;
            }
            active.retain(|e| !(e.b.x <= mid));
            if active.len() % 2 != 0 {
                continue;
            }
            row.clear();
            row.extend(active.iter().map(|e| {
                let slope = (e.b.y - e.a.y) / (e.b.x - e.a.x);
                Crossing {
                    y: e.a.y + slope * (mid - e.a.x),
                    lo: e.a.y + slope * (x - e.a.x),
                    hi: e.a.y + slope * (z - e.a.x),
                    rgb: e.rgb,
                }
            }));
            row.sort_by(|l, r| ascending(l.y, r.y));
            for pair in row.chunks_exact(2) {
                let (below, above) = (pair[0], pair[1]);
                if above.y - below.y > 1e-5 {
                    let code = if above.rgb & CAP_FINISH != 0 {
                        above.rgb
                    } else {
                        below.rgb
                    };
                    let finish = if code & CAP_FINISH != 0 {
                        code
                    } else {
                        POCHE_COLOR
                    };
                    quad(x, z, [below, above], CAP_COLOR | finish);
                }
            }
        }
    }
}

/// Axes of the cut plane, with `x` along `u` and `y` along `v`.
#[derive(Copy, Clone, Default)]
struct CutFrame {
    u: V3,
    v: V3,
    origin: V3,
}

impl CutFrame {
    fn new(cut: CutPlane) -> Self {
        let up = if cut.n.y.abs() > 0.9999 {
            axis(0.0, 0.0, 1.0)
        } else {
            axis(0.0, 1.0, 0.0)
        };
        let u = normalized(normal3(cut.n, up));
        Self {
            u,
            v: normal3(u, cut.n),
            origin: times(cut.n, -cut.k),
        }
    }

    fn lift(&self, x: f64, y: f64) -> V3 {
        plus(self.origin, plus(times(self.u, x), times(self.v, y)))
    }

    /// Two triangles over the strip between a lower and an upper crossing.
    fn quad(&self, x0: f64, x1: f64, [a, b]: [Crossing; 2]) -> [[V3; 3]; 2] {
        let p = self.lift(x0, a.lo);
        let q = self.lift(x1, a.hi);
        let r = self.lift(x1, b.hi);
        let t = self.lift(x0, b.lo);
        [[p, q, r], [p, r, t]]
    }

    /// The line where a triangle passes through the plane.
    fn trace(&self, plane: CutPlane, face: [V3; 3]) -> Option<(V, V)> {
        let mut q = [V3::default(); 2];
        let mut m = 0;
        for (i, &p) in face.iter().enumerate() {
            let r = face[(i + 1) % 3];
            let dp = side_of(plane, p);
            let dr = side_of(plane, r);
            if (dp > 0.0) != (dr > 0.0) && m < 2 {
                q[m] = intersection3(p, r, dp, dr);
                m += 1;
            }
        }
        if m != 2 {
            return None;
        }
        let [x, y] = q.map(|p| v(dot3(p, self.u), dot3(p, self.v)));
        (dist(x, y) > 1e-7).then_some((x, y))
    }
}

type PartSink = unsafe extern "C" fn(*mut c_void, *mut Json, *mut Json, *mut i8);

/// The caller's callback that takes a clipped face.
#[derive(Copy, Clone)]
enum Channel {
    Solid,
    Glass,
    CutOnly,
}

/// The caller's callbacks with the one context they all expect. They are only
/// reached through this type, so they can never be paired with another one.
struct Output<'a> {
    solid: Triangle,
    glass: Triangle,
    cut_only: Triangle,
    part: Option<PartSink>,
    user: *mut c_void,
    /// Set while one of the callbacks is running.
    busy: Cell<bool>,
    pass: PhantomData<&'a Scene>,
}

impl<'a> Output<'a> {
    /// # Safety
    /// Each callback of the scene must accept the scene's context for as long
    /// as this value is used, including while another of them is running.
    unsafe fn bind(scene: &'a Scene) -> Self {
        Self {
            solid: scene.triangle,
            glass: scene.glass,
            cut_only: scene.cut_only,
            part: scene.part,
            user: scene.user,
            busy: Cell::new(false),
            pass: PhantomData,
        }
    }

    /// Run callbacks, which may draw through this section again.
    fn call(&self, run: impl FnOnce(*mut c_void)) {
        let nested = self.busy.replace(true);
        run(self.user);
        self.busy.set(nested);
    }

    /// Send the part of a face which every plane keeps.
    fn clipped(&self, channel: Channel, cuts: &Cuts, face: [V3; 3], rgb: u32) {
        let draw = match channel {
            Channel::Solid => self.solid,
            Channel::Glass => self.glass,
            Channel::CutOnly => self.cut_only,
        };
        if draw.is_null() {
            return;
        }
        let Some(kept) = clip_face(cuts.as_slice(), face) else {
            return;
        };
        let (first, rest) = (kept.points[0], &kept.as_slice()[1..]);
        self.call(|user| {
            for side in rest.windows(2) {
                // SAFETY: `bind` pairs the callback with its context. It gets
                // copies only, so nothing here is borrowed while it runs.
                unsafe { draw.emit(user, first, side[0], side[1], rgb) };
            }
        });
    }

    /// Announce the part which the next faces belong to.
    ///
    /// # Safety
    /// The level and owner are null or readable, and the layer is null or
    /// terminated, as the caller's callback expects.
    unsafe fn start_part(&self, level: *mut Json, owner: *mut Json, layer: *mut i8) {
        if let Some(part) = self.part {
            // SAFETY: `bind` pairs the callback with its context, and the
            // caller of this function vouches for the rest.
            self.call(|user| unsafe { part(user, level, owner, layer) });
        }
    }
}

/// The private scene which the builder draws. The builder changes it between
/// callbacks, so copy single fields and never keep a reference to it.
struct Source<'a> {
    scene: NonNull<Scene>,
    pass: PhantomData<&'a Scene>,
}

impl Source<'_> {
    /// # Safety
    /// The scene must stay live, on this thread, while this value is used. No
    /// exclusive reference to it may be in use when a section callback runs.
    unsafe fn bind(scene: NonNull<Scene>) -> Self {
        Self {
            scene,
            pass: PhantomData,
        }
    }

    /// The number of the solid which the current face belongs to.
    fn solid(&self) -> i32 {
        // SAFETY: `bind` keeps the scene live. This copies one integer.
        unsafe { (*self.scene.as_ptr()).cut_index }
    }

    /// True while the builder draws closed solids.
    fn closed(&self) -> bool {
        // SAFETY: as above, for one flag.
        unsafe { (*self.scene.as_ptr()).section_solid }
    }
}

/// The context of the cutting callbacks while a scene is drawn. Callbacks may
/// nest, so they share it, and no borrow of the outline lasts into a call to
/// the caller. Only the builder closes a solid. A face drawn from inside one
/// of the caller's callbacks joins the solid which is open.
struct Section<'a> {
    source: Source<'a>,
    out: Output<'a>,
    cuts: Cuts,
    frame: CutFrame,
    poche: bool,
    /// The solid which `outline` belongs to.
    group: Cell<i32>,
    outline: RefCell<Outline>,
}

impl<'a> Section<'a> {
    fn new(source: Source<'a>, out: Output<'a>, cuts: Cuts, poche: bool) -> Self {
        Self {
            source,
            out,
            frame: CutFrame::new(cuts.planes[0]),
            cuts,
            poche,
            group: Cell::default(),
            outline: RefCell::default(),
        }
    }

    /// Point every callback of the view at this section, as they all share
    /// one context. A callback which the caller left out stays null, except
    /// for `cut_only`, which a section with caps needs for itself.
    fn attach(&self, view: &mut Scene, sectioned: bool) {
        view.user = std::ptr::from_ref(self).cast_mut().cast();
        view.triangle = Triangle::new(cut_mesh);
        if !self.out.glass.is_null() {
            view.glass = Triangle::new(cut_glass);
        }
        if self.poche && sectioned {
            view.cut_only = Triangle::new(cut_only);
        } else if !self.out.cut_only.is_null() {
            view.cut_only = Triangle::new(clip_cut_only);
        }
        view.part = self.out.part.map(|_| cut_part as PartSink);
    }

    /// Send the part of a cap strip which the other planes keep.
    fn cap_strip(&self, frame: &CutFrame, [x0, x1]: [f64; 2], sides: [Crossing; 2], rgb: u32) {
        for face in frame.quad(x0, x1, sides) {
            self.out.clipped(Channel::Solid, &self.cuts, face, rgb);
        }
    }

    /// Fill the finished outline. Take it out first: the callback that gets
    /// the cap may draw through this section, which adds to the next outline.
    fn cap_solid(&self) {
        let mut done = self.outline.take();
        done.fill(|x, z, sides, rgb| self.cap_strip(&self.frame, [x, z], sides, rgb));
        done.clear();
        let mut next = self.outline.borrow_mut();
        if next.edges.is_empty() {
            // Keep the buffer for the next solid.
            *next = done;
        }
    }

    /// Cap the last solid, and then any solid drawn from inside that cap.
    fn finish(&self) {
        for _ in 0..MAX_NESTED_CAPS {
            if self.outline.borrow().edges.is_empty() {
                return;
            }
            self.cap_solid();
        }
        self.outline.borrow_mut().clear();
    }

    /// Add the line which a face of a solid leaves on the cut plane. The first
    /// face of another solid caps the one before it.
    fn slice_face(&self, face: [V3; 3], rgb: u32) {
        let solid = self.source.solid();
        if !self.out.busy.get() && self.group.replace(solid) != solid {
            self.cap_solid();
        }
        if let Some((a, b)) = self.frame.trace(self.cuts.planes[0], face) {
            self.outline.borrow_mut().append(a, b, rgb);
        }
    }

    /// Soil on the cut plane, up to the ground and around excavated rooms.
    fn draw_earth(&self, library: PlanRef<'_>, drawing: PlanRef<'_>) {
        let cut = self.cuts.planes[0];
        let Some(soil) = Soil::read(library, drawing, cut, self.frame.u) else {
            return;
        };
        // Keep the soil just behind the caps.
        let frame = CutFrame {
            origin: plus(self.frame.origin, times(cut.n, 0.08)),
            ..self.frame
        };
        let level_at = |y| Crossing {
            y,
            lo: y,
            hi: y,
            rgb: 0,
        };
        let Range1 { lo, hi } = soil.span;
        earth_strips(lo, hi, soil.grade, &soil.holes, |x, z, top| {
            let sides = [level_at(soil.low), level_at(top)];
            self.cap_strip(&frame, [x, z], sides, EARTH_COLOR);
        });
    }
}

/// Faces which are never shown. They only take part in the caps.
///
/// # Safety
/// `arg` must be the section attached to the scene which is being drawn.
unsafe extern "C" fn cut_only(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: the section outlives the pass and is only ever shared.
    let s = unsafe { &*arg.cast::<Section>() };
    s.slice_face([a, b, c], rgb);
}

/// Hidden faces for a caller who makes the caps. This view has none.
///
/// # Safety
/// As for `cut_only`.
unsafe extern "C" fn clip_cut_only(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: as in `cut_only`.
    let s = unsafe { &*arg.cast::<Section>() };
    s.out.clipped(Channel::CutOnly, &s.cuts, [a, b, c], rgb);
}

/// # Safety
/// As for `cut_only`.
unsafe extern "C" fn cut_mesh(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: as in `cut_only`.
    let s = unsafe { &*arg.cast::<Section>() };
    if s.poche && s.source.closed() && rgb & XRAY_OUTLINE == 0 {
        s.slice_face([a, b, c], rgb);
    }
    s.out.clipped(Channel::Solid, &s.cuts, [a, b, c], rgb);
}

/// # Safety
/// As for `cut_only`.
unsafe extern "C" fn cut_glass(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    // SAFETY: as in `cut_only`.
    let s = unsafe { &*arg.cast::<Section>() };
    s.out.clipped(Channel::Glass, &s.cuts, [a, b, c], rgb);
}

/// The builder starts parts between solids. Cap the last solid before the
/// caller hears of the next part, so the cap counts toward its own part.
///
/// # Safety
/// As for `cut_only`. The other arguments must suit the caller's callback.
unsafe extern "C" fn cut_part(
    arg: *mut c_void,
    level: *mut Json,
    owner: *mut Json,
    layer: *mut i8,
) {
    // SAFETY: as in `cut_only`.
    let s = unsafe { &*arg.cast::<Section>() };
    if !s.out.busy.get() {
        s.finish();
    }
    // SAFETY: these come straight from the builder.
    unsafe { s.out.start_part(level, owner, layer) };
}

/// Part of the cut line inside an excavated room, dug down to `top`.
#[derive(Copy, Clone)]
struct Hole {
    range: Range1,
    top: f64,
}

/// Report the strips of soil between `lo` and `hi` with the top of each.
fn earth_strips(
    lo: f64,
    hi: f64,
    grade: f64,
    holes: &[Hole],
    mut strip: impl FnMut(f64, f64, f64),
) {
    let mut xs = vec![lo, hi];
    xs.extend(holes.iter().flat_map(|h| [h.range.lo, h.range.hi]));
    xs.sort_unstable_by(|a, b| ascending(*a, *b));
    for side in xs.windows(2) {
        let (x, z) = (side[0], side[1]);
        if z - x < 0.001 {
            continue;
        }
        let mid = (z + x) * 0.5;
        let top = holes
            .iter()
            .filter(|h| mid > h.range.lo && mid < h.range.hi)
            .fold(grade, |top, h| top.min(h.top));
        strip(x, z, top);
    }
}

/// The soil which a section passes through.
struct Soil {
    /// Extent along the cut line.
    span: Range1,
    low: f64,
    grade: f64,
    holes: Vec<Hole>,
}

impl Soil {
    /// Soil on the cut plane stops at excavated rooms. Include room outlines
    /// from every basement to preserve stepped foundations and deep pits.
    /// None for an empty drawing.
    fn read(library: PlanRef<'_>, drawing: PlanRef<'_>, cut: CutPlane, along: V3) -> Option<Self> {
        let b = model_extent(library, drawing).bounds;
        if !b.valid {
            return None;
        }
        let u = v(along.x, along.z);
        let dir = v(cut.n.x, cut.n.z);
        let t = -cut.k;
        let grade = site_grade(drawing);
        let mut lo: f64 = 1e10;
        let mut hi: f64 = -1e10;
        for x in [b.lo.x, b.hi.x] {
            for y in [b.lo.y, b.hi.y] {
                let x = dot(u, v(x, y));
                lo = lo.min(x - 250.0);
                hi = hi.max(x + 250.0);
            }
        }
        let mut low = grade - 60.0;
        let mut holes: Vec<Hole> = Vec::new();
        for level in drawing.field(c"levels").children() {
            if level.num(c"elevation") >= grade - 12.0 {
                continue;
            }
            let top = level.num(c"elevation") - level.num(c"floorThickness") - 1.0;
            low = low.min(top - 36.0);
            let faces = DetectedFaces::new(drawing, level.id());
            for room in 0..faces.rooms().len() {
                let ring = faces.corners(room);
                if !(3..=MAX_ROOM_CORNERS).contains(&ring.len()) {
                    continue;
                }
                let limit = (holes.len() + MAX_ROOM_SPANS).min(MAX_EARTH_HOLES);
                scan_intervals(ring, u, dir, t, |range| {
                    if holes.len() < limit {
                        holes.push(Hole { range, top });
                    }
                });
            }
        }
        Some(Self {
            span: Range1 { lo, hi },
            low,
            grade,
            holes,
        })
    }
}

/// The height of the distant ground, or None if this view leaves it out.
/// `level` is the floor being shown, and `walk` is set when standing on it.
fn ground_elevation(
    scene: &Scene,
    drawing: PlanRef<'_>,
    camera: PlanRef<'_>,
    level: i32,
    walk: bool,
) -> Option<f64> {
    let levels = drawing.field(c"levels");
    let floor = levels.at(level);
    let mut z = drawing.settings().number(c"grade", site_grade(drawing));
    if scene.xray {
        for level in levels.children() {
            z = fmin(
                z,
                level.num(c"elevation") - level.num(c"floorThickness") - 6.0,
            );
        }
    }
    let left_out = scene.triangle.is_null()
        || scene.framing
        || scene.skip_terrain
        || scene.omit_roofs
        || [c"section", c"clip", c"_slices"]
            .into_iter()
            .any(|key| camera.has(key))
        || !layer_visible(drawing, c"ground", true)
        || (!walk && !floor.is_null() && floor.num(c"elevation") < z - 1.0);
    (!left_out).then_some(z)
}

/// Triangles of a wide disc at height `z`, facing up.
fn ground_disc(z: f64) -> impl Iterator<Item = [V3; 3]> {
    let center = axis(0.0, z, 0.0);
    let mut previous = axis(GROUND_RADIUS, z, 0.0);
    (1..=64).map(move |i| {
        let angle = (f64::from(i * 2) * 3.141592653589793) / 64.0;
        let q = axis(GROUND_RADIUS * cos(angle), z, GROUND_RADIUS * sin(angle));
        [center, q, std::mem::replace(&mut previous, q)]
    })
}

/// The distant ground is a view surface. It never enters building bounds,
/// takeoffs, section cuts, or model exports.
///
/// # Safety
/// The scene is null or live, with a plan, book and callbacks that satisfy
/// scene_build. The camera is null or readable. Neither tree may change
/// before this returns.
#[no_mangle]
pub unsafe extern "C" fn draw_ground(
    s: *mut Scene,
    camera: *mut Json,
    level: i32,
    walk: bool,
) -> bool {
    if s.is_null() {
        return false;
    }
    // SAFETY: the caller keeps the scene and both trees live. Work on a copy
    // of the scene, which shares its book.
    let (mut ground, drawing, camera) = unsafe {
        let scene = *s;
        (
            scene,
            PlanRef::from_raw(scene.plan),
            PlanRef::from_raw(camera),
        )
    };
    let Some(grade) = ground_elevation(&ground, drawing, camera, level, walk) else {
        return false;
    };
    ground.level = first_site_floor(drawing).as_ptr().cast_mut();
    ground.room = -1;
    ground.proxy = null_mut();
    // SAFETY: only this call updates the book. There is no owner to retain.
    let material = unsafe { SceneOutput::local(&mut ground, null_mut()) }.surface(
        c"ground",
        c"ground-grass",
        8231514,
    );
    let mut z = grade - 0.6;
    let terrain = drawing.field(c"terrain");
    if layer_visible(drawing, c"terrain", true) && !terrain.flag(c"cleared") {
        // SAFETY: a scene with a field of its own keeps it live and unchanged.
        // The plan and catalog stay readable while one is computed.
        let (held, shared) = unsafe {
            match ground.ground.as_ref() {
                Some(field) => (None, TerrainView::read(field)),
                None => (acquire_terrain(drawing), None),
            }
        };
        if let Some(field) = held.as_ref().map(TerrainOwner::view).or(shared) {
            z = fmin(z, field.bottom(terrain));
        }
    }
    // SAFETY: the caller's scene and context stay live, and no reference to
    // the scene is held while a callback runs.
    let mut out = unsafe { SceneOutput::bind(s, null_mut()) };
    for [a, b, c] in ground_disc(z) {
        out.triangle(a, b, c, material);
    }
    true
}

/// Write every plane of a camera and return their number, at most nine.
///
/// # Safety
/// Both trees must be null or live, and `planes` must have room for nine.
#[no_mangle]
pub unsafe extern "C" fn camera_cuts(
    p: *mut Json,
    camera: *mut Json,
    planes: *mut CutPlane,
) -> i32 {
    // SAFETY: the trees, and the catalog of the scene, stay live while read.
    let cuts = unsafe {
        read_camera_cuts(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(camera),
        )
    };
    // SAFETY: the buffer holds nine planes.
    unsafe { store_cuts(&cuts, planes) }
}

/// True if the eye is in a room, at a height between its floor and ceiling.
fn inside_room(drawing: PlanRef<'_>, eye: V, height: f64) -> bool {
    drawing.field(c"levels").children().any(|level| {
        let floor = level.num(c"elevation");
        let outside = height < floor - 1.0 || height > floor + level.number(c"height", 96.0) + 1.0;
        !outside
            && DetectedFaces::new(drawing, level.id())
                .room_at(eye)
                .is_some()
    })
}

/// Choose the floors, ceilings and walls to draw. The scene borrows the names
/// and levels it is given from the two trees.
fn apply_camera(view: &mut Scene, drawing: PlanRef<'_>, camera: PlanRef<'_>) {
    let levels = drawing.field(c"levels");
    let sectioned = camera.has(c"section");
    // Walls that face the camera are hidden only from outside the house.
    view.hide_facing = camera.flag(c"hideFacing")
        && view.camera_known
        && !inside_room(drawing, view.camera, camera.field(c"position").num(c"y"));
    if sectioned || camera.is(c"kind", c"orthographic") {
        view.ceilings = true;
    }
    if camera.has(c"_topLevel") && !sectioned {
        let top = levels.find_id(camera.text(c"_topLevel"));
        view.top_level = top.as_ptr().cast_mut();
    }
    let floor = camera.text(c"levelId");
    if camera.is(c"view", c"floor-overview") && !levels.find_id(floor).is_null() {
        view.cut_floor = floor.as_ptr().cast_mut();
        view.only_level = if camera.option(c"showLowerFloors", true) {
            null_mut()
        } else {
            view.cut_floor
        };
        view.ceilings = false;
        view.omit_roofs = true;
    }
}

/// Draw a scene as a camera shows it. `draw` gets a private copy of the scene,
/// and whatever it draws is clipped before it reaches the caller's callbacks.
/// Those always get the caller's own context.
///
/// # Safety
/// The scene is null or satisfies scene_build, and `draw` must treat its copy
/// the same way. The camera is null or readable. Neither tree may change
/// before this returns. A callback may draw this scene or another one again,
/// but each nested pass needs a scene record of its own.
#[no_mangle]
pub unsafe extern "C" fn slice_model(
    s: *mut Scene,
    camera: *mut Json,
    draw: unsafe extern "C" fn(*mut Scene),
) {
    if s.is_null() {
        return;
    }
    // SAFETY: the caller keeps the scene, both trees and the catalog live.
    // Copy the scene, as `draw` may reach the original through a callback.
    let (scene, library, drawing, pose) = unsafe {
        let scene = *s;
        (
            scene,
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(scene.plan),
            PlanRef::from_raw(camera),
        )
    };
    let mut view = scene;
    apply_camera(&mut view, drawing, pose);
    let cuts = read_camera_cuts(library, drawing, pose);
    let view = NonNull::from(&mut view);
    if cuts.len == 0 {
        // SAFETY: with no planes the copy keeps the caller's callbacks and
        // context. No reference to either scene is held during the call.
        unsafe {
            draw(view.as_ptr());
            (*s).turning_plants = (*view.as_ptr()).turning_plants;
        }
        return;
    }
    let sectioned = pose.has(c"section");
    let earth = sectioned && !pose.is(c"view", c"wall-elevation");
    // SAFETY: the view outlives the section on this stack, and the caller's
    // callbacks accept the caller's context until this returns.
    let section = unsafe {
        Section::new(
            Source::bind(view),
            Output::bind(&scene),
            cuts,
            pose.option(c"poche", true),
        )
    };
    // SAFETY: the reference used to attach the section ends before `draw`
    // gets the view. From there the view and the section reach each other
    // only through pointers and shared references.
    unsafe {
        section.attach(&mut *view.as_ptr(), sectioned);
        draw(view.as_ptr());
        (*s).turning_plants = (*view.as_ptr()).turning_plants;
    }
    section.finish();
    if earth {
        // SAFETY: as above. Borrow again, now that the callbacks are done.
        let (library, drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(scene.plan),
            )
        };
        section.draw_earth(library, drawing);
        section.finish();
    }
}

/// # Safety
/// As for `slice_model`.
#[no_mangle]
pub unsafe extern "C" fn build_view(s: *mut Scene, camera: *mut Json) {
    // SAFETY: the caller gives the same guarantees.
    unsafe { slice_model(s, camera, scene_build) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(x: f64, y: f64, z: f64, k: f64) -> CutPlane {
        CutPlane {
            n: axis(x, y, z),
            k,
        }
    }

    fn outline(rings: &[&[(f64, f64)]], rgb: u32) -> Outline {
        let mut out = Outline::default();
        for ring in rings {
            for (i, a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                out.append(v(a.0, a.1), v(b.0, b.1), rgb);
            }
        }
        out
    }

    /// Filled area and the colors used.
    fn filled(mut out: Outline) -> (f64, Vec<u32>) {
        let (mut area, mut colors) = (0.0, Vec::new());
        out.fill(|x, z, [a, b], rgb| {
            area += (z - x) * ((b.lo - a.lo) + (b.hi - a.hi)) * 0.5;
            colors.push(rgb);
        });
        colors.dedup();
        (area, colors)
    }

    const SQUARE: [(f64, f64); 4] = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];

    #[test]
    fn clipping_keeps_the_front_and_rejects_the_rest() {
        let face = [
            axis(0.0, 0.0, 0.0),
            axis(10.0, 0.0, 0.0),
            axis(0.0, 10.0, 0.0),
        ];
        assert_eq!(clip_face(&[], face).unwrap().len, 3);
        let kept = clip_face(&[plane(-1.0, 0.0, 0.0, 5.0)], face).unwrap();
        assert_eq!(kept.len, 4);
        assert!(kept.as_slice().iter().all(|p| p.x <= 5.0));
        assert!(clip_face(&[plane(1.0, 0.0, 0.0, -20.0)], face).is_none());
        // Touching the plane at one corner leaves no face.
        assert!(clip_face(&[plane(1.0, 0.0, 0.0, -10.0)], face).is_none());
        // A face on the plane survives whole.
        assert_eq!(
            clip_face(&[plane(0.0, 0.0, 1.0, 0.0)], face).unwrap().len,
            3
        );
        assert!(clip_face(&[plane(0.0, 0.0, 1.0, 0.0); 10], face).is_none());
    }

    #[test]
    fn cut_triangle_checks_the_plane_count() {
        let mut planes = [plane(1.0, 0.0, 0.0, -2.75); 7];
        let (a, b, c) = (
            axis(-5.0, 20.0, 22.0),
            axis(10.0, 20.0, 22.0),
            axis(10.0, 30.0, 22.0),
        );
        let mut out = [V3::default(); MAX_TRIANGLE_POINTS];
        let mut cut =
            |p: *mut CutPlane, n| unsafe { cut_triangle(p, n, a, b, c, out.as_mut_ptr()) };
        assert_eq!(cut(null_mut(), 0), 3);
        assert_eq!(cut(planes.as_mut_ptr(), -1), 0);
        assert_eq!(cut(planes.as_mut_ptr(), 7), 0);
        assert_eq!(cut(planes.as_mut_ptr(), 6), 4);
        assert!(out[..4].iter().all(|p| p.x >= 2.74999));
    }

    #[test]
    fn caps_fill_rings_and_leave_holes_open() {
        let hole = [(2.0, 2.0), (5.0, 2.0), (5.0, 6.0), (2.0, 6.0)];
        let (area, colors) = filled(outline(&[&SQUARE, &hole], 1));
        assert!((area - 88.0).abs() < 1e-9);
        assert_eq!(colors, [CAP_COLOR | POCHE_COLOR]);
        let (_, colors) = filled(outline(&[&SQUARE], CAP_FINISH | 7));
        assert_eq!(colors, [CAP_COLOR | CAP_FINISH | 7]);
    }

    #[test]
    fn small_seams_are_bridged_and_open_parts_dropped() {
        // The last corner stops half an inch short of the first.
        let mut out = Outline::default();
        let seam = [
            (0.0, 0.5),
            (0.0, 10.0),
            (10.0, 10.0),
            (10.0, 0.0),
            (0.0, 0.0),
        ];
        for side in seam.windows(2) {
            out.append(v(side[0].0, side[0].1), v(side[1].0, side[1].1), 0);
        }
        // This line belongs to no ring.
        out.append(v(20.0, 0.0), v(40.0, 5.0), 0);
        out.close_rings();
        assert_eq!(out.edges.len(), 5);
        assert!((filled(out).0 - 100.0).abs() < 1e-9);
    }

    #[test]
    fn large_outlines_stop_at_the_edge_limit() {
        let mut out = Outline::default();
        for _ in 0..=MAX_CUT_EDGES {
            out.append(v(0.0, 0.0), v(1.0, 0.0), 0);
        }
        assert_eq!(out.edges.len(), MAX_CUT_EDGES);
        assert!(out.overflow);
        out.fill(|_, _, _, _| panic!("an outline over the limit has no cap"));
        out.clear();
        assert!(out.edges.is_empty() && !out.overflow);
    }

    #[test]
    fn damaged_vertices_do_not_stop_the_sort() {
        let mut out = outline(&[&SQUARE], 0);
        for i in 0..200 {
            let bad = [f64::NAN, f64::INFINITY, -f64::NAN, i as f64][i % 4];
            out.append(v(bad, i as f64), v(i as f64, bad), 0);
        }
        out.fill(|_, _, _, _| {});
    }

    #[test]
    fn traces_run_along_the_cut_plane() {
        let cut = plane(1.0, 0.0, 0.0, -4.0);
        let frame = CutFrame::new(cut);
        let face = [
            axis(0.0, 0.0, 0.0),
            axis(8.0, 0.0, 0.0),
            axis(8.0, 8.0, 0.0),
        ];
        let (a, b) = frame.trace(cut, face).unwrap();
        assert!((dist(a, b) - 4.0).abs() < 1e-9);
        for p in [a, b] {
            assert!(side_of(cut, frame.lift(p.x, p.y)).abs() < 1e-9);
        }
        assert!(frame.trace(plane(1.0, 0.0, 0.0, 4.0), face).is_none());
    }

    #[test]
    fn soil_stops_at_the_deepest_room() {
        let hole = |lo, hi, top| Hole {
            range: Range1 { lo, hi },
            top,
        };
        let holes = [hole(10.0, 30.0, -50.0), hole(20.0, 40.0, -90.0)];
        let mut strips = Vec::new();
        earth_strips(0.0, 100.0, -2.0, &holes, |x, z, top| {
            strips.push((x, z, top))
        });
        let expected = [
            (0.0, 10.0, -2.0),
            (10.0, 20.0, -50.0),
            (20.0, 30.0, -90.0),
            (30.0, 40.0, -90.0),
            (40.0, 100.0, -2.0),
        ];
        assert_eq!(strips, expected);
    }

    const CLIPPED: &[u8] = br#"{"clip":{"normal":{"x":1},"constant":-5}}"#;
    /// Both cameras keep what lies beyond x = 5. An elevation has no soil.
    const CUT: &[u8] = br#"{"view":"wall-elevation",
        "section":{"a":{"x":5,"y":0},"b":{"x":5,"y":100},"look":-1}}"#;
    const CUT_PLAIN: &[u8] = br#"{"view":"wall-elevation","poche":false,
        "section":{"a":{"x":5,"y":0},"b":{"x":5,"y":100},"look":-1}}"#;

    fn tree(text: &[u8]) -> json::Owned {
        json::Owned::from_bytes(text).expect("test tree")
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Event {
        Solid,
        Cap,
        Glass,
        Hidden,
        Part(*mut Json, *mut Json, *mut i8),
    }

    /// What a callback does in the middle of the pass, with the view that is
    /// being drawn.
    type Nested = Box<dyn Fn(&Caller, *mut Scene, Event)>;

    /// The context of the callbacks below. Finding the mark proves that they
    /// were given this one and not the one of a section.
    struct Caller {
        mark: u64,
        events: RefCell<Vec<Event>>,
        cap_area: Cell<f64>,
        low: Cell<f64>,
        nested: Option<Nested>,
    }

    const MARK: u64 = 0x5ec7_1095_ca11_e700;

    thread_local! {
        static VIEW: Cell<*mut Scene> = const { Cell::new(null_mut()) };
    }

    impl Caller {
        fn new() -> Self {
            Self {
                mark: MARK,
                events: RefCell::default(),
                cap_area: Cell::new(0.0),
                low: Cell::new(f64::INFINITY),
                nested: None,
            }
        }

        fn reenter(nested: impl Fn(&Caller, *mut Scene, Event) + 'static) -> Self {
            Self {
                nested: Some(Box::new(nested)),
                ..Self::new()
            }
        }

        /// A scene which sends everything here.
        fn scene(&self, plan: *mut Json) -> Scene {
            Scene {
                plan,
                triangle: Triangle::new(take_solid),
                glass: Triangle::new(take_glass),
                cut_only: Triangle::new(take_hidden),
                part: Some(take_part),
                user: std::ptr::from_ref(self).cast_mut().cast(),
                ..Default::default()
            }
        }

        unsafe fn note(arg: *mut c_void, event: Event) {
            let caller = &*arg.cast::<Caller>();
            assert_eq!(caller.mark, MARK, "a callback got a foreign context");
            caller.events.borrow_mut().push(event);
            if let Some(nested) = &caller.nested {
                nested(caller, VIEW.get(), event);
            }
        }

        unsafe fn face(arg: *mut c_void, event: Event, face: [V3; 3]) {
            let caller = &*arg.cast::<Caller>();
            assert_eq!(caller.mark, MARK, "a callback got a foreign context");
            for p in face {
                caller.low.set(caller.low.get().min(p.x));
            }
            if event == Event::Cap {
                let [a, b, c] = face.map(|p| v(p.z, p.y));
                let area = cross(sub(b, a), sub(c, a)).abs() * 0.5;
                caller.cap_area.set(caller.cap_area.get() + area);
            }
            Self::note(arg, event);
        }

        fn count(&self, event: Event) -> usize {
            self.events.borrow().iter().filter(|&&e| e == event).count()
        }

        fn parts(&self) -> Vec<Event> {
            let mut parts = self.events.borrow().clone();
            parts.retain(|e| matches!(e, Event::Part(..)));
            parts
        }

        fn assert_area(&self, area: f64) {
            let found = self.cap_area.get();
            assert!((found - area).abs() < 1e-6, "{found} is not {area}");
        }
    }

    unsafe extern "C" fn take_solid(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
        let event = if rgb & CAP_COLOR != 0 {
            Event::Cap
        } else {
            Event::Solid
        };
        Caller::face(arg, event, [a, b, c]);
    }

    unsafe extern "C" fn take_glass(arg: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
        Caller::face(arg, Event::Glass, [a, b, c]);
    }

    unsafe extern "C" fn take_hidden(arg: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
        Caller::face(arg, Event::Hidden, [a, b, c]);
    }

    unsafe extern "C" fn take_part(
        arg: *mut c_void,
        level: *mut Json,
        owner: *mut Json,
        layer: *mut i8,
    ) {
        Caller::note(arg, Event::Part(level, owner, layer));
    }

    /// Send a closed box from x = 0 to 10 and from y = 0 to `high`.
    unsafe fn send_box(s: *mut Scene, sink: Triangle, high: f64, [z0, z1]: [f64; 2]) {
        let corners = [(0.0, z0), (0.0, z1), (10.0, z1), (10.0, z0)];
        let at = |i: usize, y| axis(corners[i % 4].0, y, corners[i % 4].1);
        let mut quads = vec![
            [0, 1, 2, 3].map(|i| at(i, 0.0)),
            [3, 2, 1, 0].map(|i| at(i, high)),
        ];
        quads.extend((0..4).map(|i| [at(i, 0.0), at(i + 1, 0.0), at(i + 1, high), at(i, high)]));
        for [a, b, c, d] in quads {
            sink.emit((*s).user, a, b, c, 7);
            sink.emit((*s).user, c, d, a, 7);
        }
    }

    /// Two parts. The first has a solid of 24 and the second one of 12, with a
    /// pane and a hidden solid of 50.
    unsafe extern "C" fn two_parts(s: *mut Scene) {
        VIEW.set(s);
        let drawing = PlanRef::from_raw((*s).plan);
        let owner = |i| drawing.field(c"walls").at(i).as_ptr().cast_mut();
        (*s).level = drawing.field(c"levels").at(0).as_ptr().cast_mut();
        (*s).section_solid = true;
        scene_part(s, owner(0), c"walls".as_ptr().cast_mut());
        (*s).cut_index += 1;
        send_box(s, (*s).triangle, 4.0, [0.0, 6.0]);
        scene_part(s, owner(1), c"floors".as_ptr().cast_mut());
        (*s).cut_index += 1;
        send_box(s, (*s).triangle, 4.0, [20.0, 23.0]);
        (*s).section_solid = false;
        send_box(s, (*s).glass, 4.0, [30.0, 33.0]);
        if !(*s).cut_only.is_null() {
            (*s).section_solid = true;
            (*s).cut_index += 1;
            send_box(s, (*s).cut_only, 5.0, [40.0, 50.0]);
            (*s).section_solid = false;
        }
        (*s).turning_plants = true;
    }

    /// One solid of 24.
    unsafe extern "C" fn one_box(s: *mut Scene) {
        VIEW.set(s);
        (*s).section_solid = true;
        (*s).cut_index += 1;
        send_box(s, (*s).triangle, 4.0, [0.0, 6.0]);
    }

    fn house() -> json::Owned {
        tree(br#"{"levels":[{"id":"L1"}],"walls":[{"id":"a"},{"id":"b"}]}"#)
    }

    fn slice(caller: &Caller, plan: &mut json::Owned, camera: &[u8], draw: DrawScene) -> Scene {
        let mut camera = tree(camera);
        let mut scene = caller.scene(plan.as_mut_ptr());
        unsafe { slice_model(&mut scene, camera.as_mut_ptr(), draw) };
        VIEW.set(null_mut());
        // The caller's record changes in this one field only.
        assert!(scene.part.is_some());
        assert_eq!(scene.user, std::ptr::from_ref(caller).cast_mut().cast());
        assert_eq!(scene.cut_index, 0);
        scene
    }

    type DrawScene = unsafe extern "C" fn(*mut Scene);

    #[test]
    fn every_callback_keeps_the_callers_context() {
        let mut plan = house();
        let part = |plan: &json::Owned, i, layer: &'static std::ffi::CStr| {
            let drawing = plan.view();
            Event::Part(
                drawing.field(c"levels").at(0).as_ptr().cast_mut(),
                drawing.field(c"walls").at(i).as_ptr().cast_mut(),
                layer.as_ptr().cast_mut(),
            )
        };
        // Hidden solids go to the caller unless this view makes the caps.
        for (camera, hidden, area) in [
            (CLIPPED, true, 36.0),
            (CUT_PLAIN, true, 0.0),
            (CUT, false, 86.0),
        ] {
            let caller = Caller::new();
            assert!(slice(&caller, &mut plan, camera, two_parts).turning_plants);
            assert!((caller.low.get() - 5.0).abs() < 1e-9);
            caller.assert_area(area);
            assert_eq!(caller.count(Event::Hidden) > 0, hidden);
            assert!(caller.count(Event::Glass) > 0 && caller.count(Event::Solid) > 0);
            let expected = [part(&plan, 0, c"walls"), part(&plan, 1, c"floors")];
            assert_eq!(caller.parts(), expected);
            let events = caller.events.borrow();
            // The first solid has its cap before the second part begins.
            let second = events.iter().position(|e| *e == expected[1]).unwrap();
            assert_eq!(events[..second].contains(&Event::Cap), area > 0.0);
        }
    }

    #[test]
    fn views_without_planes_pass_callbacks_through() {
        let caller = Caller::new();
        assert!(slice(&caller, &mut house(), b"{}", two_parts).turning_plants);
        assert_eq!(caller.low.get(), 0.0);
        let solid = [Event::Solid, Event::Glass, Event::Hidden].map(|e| caller.count(e));
        assert_eq!(solid, [24, 12, 12]);
    }

    #[test]
    fn missing_callbacks_stay_missing() {
        unsafe extern "C" fn check(s: *mut Scene) {
            assert!((*s).part.is_none() && (*s).glass.is_null());
            assert!((*s).cut_only.is_null());
            one_box(s);
        }
        let caller = Caller::new();
        let mut plan = house();
        let mut camera = tree(CLIPPED);
        let mut scene = Scene {
            part: None,
            glass: Triangle::default(),
            cut_only: Triangle::default(),
            ..caller.scene(plan.as_mut_ptr())
        };
        unsafe {
            slice_model(&mut scene, camera.as_mut_ptr(), check);
            slice_model(null_mut(), camera.as_mut_ptr(), check);
        }
        caller.assert_area(24.0);
        // A missing solid callback drops the faces and the caps.
        scene.triangle = Triangle::default();
        unsafe { slice_model(&mut scene, camera.as_mut_ptr(), check) };
        caller.assert_area(24.0);
    }

    /// Draw another part, a box of 6 by 4, through the active section. As in
    /// any nested pass, the scene record is a separate one.
    fn draw_again(view: *mut Scene, z: f64) {
        unsafe {
            let mut own = *view;
            own.section_solid = true;
            own.cut_index += 1;
            scene_part(&mut own, null_mut(), c"walls".as_ptr().cast_mut());
            send_box(&mut own, own.triangle, 4.0, [z, z + 6.0]);
        }
    }

    #[test]
    fn callbacks_can_draw_through_the_same_section() {
        // From a plain face, from the cap of a solid with another to follow,
        // and from the last cap.
        for (event, draw, area, parts) in [
            (Event::Solid, one_box as DrawScene, 48.0, 1),
            (Event::Cap, two_parts, 110.0, 3),
            (Event::Cap, one_box, 48.0, 1),
        ] {
            let done = Cell::new(false);
            let caller = Caller::reenter(move |_, view, now| {
                if now == event && !done.replace(true) {
                    draw_again(view, 100.0);
                }
            });
            slice(&caller, &mut house(), CUT, draw);
            assert!((caller.low.get() - 5.0).abs() < 1e-9);
            caller.assert_area(area);
            assert_eq!(caller.parts().len(), parts);
        }
    }

    #[test]
    fn endless_nested_caps_stop() {
        // The cap of this box is four triangles. Answer each first one with
        // another box.
        let caller = Caller::reenter(|caller, view, event| {
            if event == Event::Cap && caller.count(event) % 4 == 1 {
                draw_again(view, 100.0);
            }
        });
        slice(&caller, &mut house(), CUT, one_box);
        assert_eq!(caller.count(Event::Cap), 4 * MAX_NESTED_CAPS);
        caller.assert_area(24.0 * MAX_NESTED_CAPS as f64);
    }

    #[test]
    fn nested_scenes_have_their_own_section() {
        // Draw another scene with another plane from inside a face and a cap.
        for event in [Event::Solid, Event::Cap] {
            let done = Cell::new(false);
            let inner = std::rc::Rc::new(Caller::new());
            let shared = std::rc::Rc::clone(&inner);
            let caller = Caller::reenter(move |_, _, now| {
                if now == event && !done.replace(true) {
                    let camera = br#"{"clip":{"normal":{"x":1},"constant":-8}}"#;
                    slice(&shared, &mut house(), camera, two_parts);
                }
            });
            slice(&caller, &mut house(), CUT, two_parts);
            caller.assert_area(86.0);
            inner.assert_area(36.0);
            assert!((caller.low.get() - 5.0).abs() < 1e-9);
            assert!((inner.low.get() - 8.0).abs() < 1e-9);
            assert!(inner.count(Event::Hidden) > 0 && caller.count(Event::Hidden) == 0);
        }
    }

    #[test]
    fn a_sliced_view_can_be_sliced_again() {
        unsafe extern "C" fn again(s: *mut Scene) {
            let mut camera = tree(br#"{"clip":{"normal":{"x":-1},"constant":8}}"#);
            slice_model(s, camera.as_mut_ptr(), two_parts);
        }
        unsafe extern "C" fn take_wedge(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
            assert!([a, b, c].iter().all(|p| p.x <= 8.0 + 1e-9));
            take_hidden(arg, a, b, c, rgb);
        }
        // Both sections pass everything on to the one original context.
        let caller = Caller::new();
        let mut plan = house();
        let mut camera = tree(CLIPPED);
        let mut scene = caller.scene(plan.as_mut_ptr());
        scene.cut_only = Triangle::new(take_wedge);
        unsafe { slice_model(&mut scene, camera.as_mut_ptr(), again) };
        assert!(scene.turning_plants);
        assert!((caller.low.get() - 5.0).abs() < 1e-9);
        assert!(caller.count(Event::Hidden) > 0 && caller.count(Event::Glass) > 0);
        assert_eq!(caller.parts().len(), 2);
    }

    const ROOMS: &[u8] = br#"{"foundation":{"gradeAuto":false,"grade":-10},
        "settings":{"autoRoof":false},
        "levels":[{"id":"B","elevation":-100,"floorThickness":4,"height":90},
            {"id":"L1","kind":"floor","elevation":0,"floorThickness":10,"height":96}],
        "walls":[
            {"id":"a","levelId":"B","a":{"x":0,"y":0},"b":{"x":200,"y":0},"thickness":4,"height":90},
            {"id":"b","levelId":"B","a":{"x":200,"y":0},"b":{"x":200,"y":100},"thickness":4,"height":90},
            {"id":"c","levelId":"B","a":{"x":200,"y":100},"b":{"x":0,"y":100},"thickness":4,"height":90},
            {"id":"d","levelId":"B","a":{"x":0,"y":100},"b":{"x":0,"y":0},"thickness":4,"height":90}]}"#;

    #[test]
    fn soil_is_dug_out_of_basement_rooms() {
        let plan = tree(ROOMS);
        let cut = plane(0.0, 0.0, 1.0, -50.0);
        let frame = CutFrame::new(cut);
        let soil = Soil::read(PlanRef::empty(), plan.view(), cut, frame.u).unwrap();
        assert_eq!((soil.grade, soil.low), (-10.0, -141.0));
        let [hole] = soil.holes[..] else {
            panic!("one room, crossed once");
        };
        assert_eq!(hole.top, -105.0);
        let (lo, hi) = (hole.range.lo, hole.range.hi);
        assert!((hi - lo - 196.0).abs() < 1e-9);
        let Range1 {
            lo: left,
            hi: right,
        } = soil.span;
        assert!((right - left - 704.0).abs() < 1e-9);
        assert!(left < lo && hi < right);
        // Beyond the room there is only soil.
        let beside = plane(0.0, 0.0, 1.0, -150.0);
        let soil = Soil::read(PlanRef::empty(), plan.view(), beside, frame.u).unwrap();
        assert!(soil.holes.is_empty());
        let empty = tree(b"{}");
        assert!(Soil::read(PlanRef::empty(), empty.view(), cut, frame.u).is_none());
    }

    #[test]
    fn walls_are_hidden_only_from_outside() {
        let plan = tree(ROOMS);
        let hides = |x, z, y: f64, known| {
            let camera =
                tree(format!(r#"{{"hideFacing":true,"position":{{"y":{y}}}}}"#).as_bytes());
            let mut view = Scene {
                camera: v(x, z),
                camera_known: known,
                ..Default::default()
            };
            apply_camera(&mut view, plan.view(), camera.view());
            view.hide_facing
        };
        assert!(!hides(100.0, 50.0, -50.0, true));
        assert!(hides(100.0, 50.0, 50.0, true));
        assert!(hides(-100.0, 50.0, -50.0, true));
        assert!(!hides(-100.0, 50.0, -50.0, false));
    }

    #[test]
    fn cameras_choose_floors_from_the_drawing() {
        let plan = tree(ROOMS);
        let show = |text: &[u8]| {
            let camera = tree(text);
            let mut view = Scene {
                // The overview keeps this floor only when it says so.
                only_level: c"other".as_ptr().cast_mut(),
                ..Default::default()
            };
            apply_camera(&mut view, plan.view(), camera.view());
            let cut = camera.view().text(c"levelId").as_ptr().cast_mut();
            (view, view.cut_floor == cut, view.only_level == cut)
        };
        let (view, cut, only) = show(br#"{"view":"floor-overview","levelId":"L1"}"#);
        assert!(cut && !only && view.only_level.is_null() && view.omit_roofs);
        let (_, cut, only) =
            show(br#"{"view":"floor-overview","levelId":"L1","showLowerFloors":false}"#);
        assert!(cut && only);
        let (view, cut, _) = show(br#"{"view":"floor-overview","levelId":"gone"}"#);
        assert!(!cut && !view.only_level.is_null() && !view.omit_roofs);
        let (view, ..) = show(br#"{"_topLevel":"B"}"#);
        let basement = plan.view().field(c"levels").at(0);
        assert_eq!(view.top_level.cast_const(), basement.as_ptr());
        assert!(!view.ceilings);
        let (view, ..) = show(br#"{"_topLevel":"B","section":{}}"#);
        assert!(view.top_level.is_null() && view.ceilings);
        assert!(show(br#"{"kind":"orthographic"}"#).0.ceilings);
    }

    #[test]
    fn ground_is_drawn_for_open_views_only() {
        let plan = tree(ROOMS);
        let height = |scene: &Scene, camera: &[u8], level, walk| {
            ground_elevation(scene, plan.view(), tree(camera).view(), level, walk)
        };
        let scene = Scene {
            triangle: Triangle::new(take_solid),
            ..Default::default()
        };
        assert_eq!(height(&scene, b"{}", 1, false), Some(-10.0));
        // Below ground it is drawn only while walking.
        assert_eq!(height(&scene, b"{}", 0, false), None);
        assert_eq!(height(&scene, b"{}", 0, true), Some(-10.0));
        for camera in [
            &b"{\"section\":{}}"[..],
            b"{\"clip\":{}}",
            b"{\"_slices\":{}}",
        ] {
            assert_eq!(height(&scene, camera, 1, false), None);
        }
        let xray = Scene {
            xray: true,
            ..scene
        };
        assert_eq!(height(&xray, b"{}", 1, false), Some(-110.0));
        for hidden in [
            Scene::default(),
            Scene {
                framing: true,
                ..scene
            },
            Scene {
                skip_terrain: true,
                ..scene
            },
            Scene {
                omit_roofs: true,
                ..scene
            },
        ] {
            assert_eq!(height(&hidden, b"{}", 1, false), None);
        }
    }

    #[test]
    fn ground_forms_a_closed_disc() {
        let disc: Vec<_> = ground_disc(-3.0).collect();
        assert_eq!(disc.len(), 64);
        for (i, [center, q, previous]) in disc.iter().enumerate() {
            assert_eq!((center.x, center.y, center.z), (0.0, -3.0, 0.0));
            let before = disc[(i + 63) % 64][1];
            assert!((before.x - previous.x).hypot(before.z - previous.z) < 1e-6);
            assert!((q.x.hypot(q.z) - GROUND_RADIUS).abs() < 1e-6);
            assert!(
                normal3(
                    plus(*q, times(*center, -1.0)),
                    plus(*previous, times(*center, -1.0))
                )
                .y > 0.0
            );
        }
        let caller = Caller::new();
        let mut plan = tree(ROOMS);
        let mut scene = caller.scene(plan.as_mut_ptr());
        unsafe {
            assert!(draw_ground(&mut scene, null_mut(), 1, false));
            assert!(!draw_ground(&mut scene, null_mut(), 0, false));
            assert!(!draw_ground(null_mut(), null_mut(), 1, false));
        }
        assert_eq!(caller.events.borrow().len(), 64);
        assert!(scene.level.is_null() && scene.room == 0);
    }

    /// A room with a door, a beam and joists, as in the native section test.
    const HOUSE: &[u8] = br#"{"version":2,"foundation":{"built":false,"auto":false},
        "settings":{"autoRoof":false,"ceilingJoistSize":"2x8"},
        "levels":[{"id":"L1","kind":"floor","elevation":0,"floorThickness":12,"height":96}],
        "walls":[
            {"id":"a","levelId":"L1","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":6,"height":96},
            {"id":"b","levelId":"L1","a":{"x":240,"y":0},"b":{"x":240,"y":216},"thickness":6,"height":96},
            {"id":"c","levelId":"L1","a":{"x":240,"y":216},"b":{"x":0,"y":216},"thickness":6,"height":96},
            {"id":"d","levelId":"L1","a":{"x":0,"y":216},"b":{"x":0,"y":0},"thickness":6,"height":96}],
        "openings":[{"id":"o","wallId":"a","kind":"door","offset":120,"width":32,"height":80,"sill":0}],
        "beams":[{"id":"m","levelId":"L1","a":{"x":40,"y":65},"b":{"x":188,"y":65},
            "width":6,"depth":9,"top":78}]}"#;

    #[test]
    fn parts_do_not_change_the_caps_of_a_house() {
        for (plan, x) in [(HOUSE, 120), (ROOMS, 100)] {
            let cut = |part| {
                let caller = Caller::new();
                let mut plan = tree(plan);
                let camera =
                    format!(r#"{{"section":{{"a":{{"x":{x},"y":-20}},"b":{{"x":{x},"y":235}}}}}}"#);
                let mut camera = tree(camera.as_bytes());
                let mut scene = Scene {
                    part,
                    cut_only: Triangle::default(),
                    ..caller.scene(plan.as_mut_ptr())
                };
                unsafe { build_view(&mut scene, camera.as_mut_ptr()) };
                let caps = caller.count(Event::Cap);
                (caller.cap_area.get(), caps, caller.parts().len())
            };
            let (area, caps, parts) = cut(None);
            assert!(area > 0.0 && caps > 0 && parts == 0);
            let (with_parts, count, parts) = cut(Some(take_part as PartSink));
            assert!((area - with_parts).abs() < 1e-6 && caps == count && parts > 0);
        }
    }
}
