//! Section views: clip planes, cut triangles and the filled caps on the cut.
//!
//! `slice_model` draws a scene through callbacks that clip every triangle.
//! Where the first plane passes through a solid, each triangle leaves one edge
//! in an `Outline`. Once the solid is finished its edges are welded into rings
//! and filled. Geometry below works on slices and owned buffers; raw pointers
//! remain only for the plan, the scene and the caller's draw callbacks.
use crate::*;
use std::cmp::Ordering;

/// A section has at most six planes of its own, and the sliders add three.
const MAX_PLANES: usize = 9;
/// `cut_triangle` callers pass six planes and room for ten points.
const MAX_TRIANGLE_PLANES: i32 = 6;
const MAX_TRIANGLE_POINTS: usize = 10;
const MAX_FACE_POINTS: usize = 13;
const MAX_CUT_EDGES: usize = 65536;
const MAX_CUT_WORK: usize = 4194304;
const MAX_EARTH_HOLES: usize = 4096;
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
unsafe fn store_cuts(cuts: &Cuts, planes: *mut CutPlane) -> i32 {
    let used = cuts.as_slice();
    if !used.is_empty() {
        planes.copy_from(used.as_ptr(), used.len());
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
    store_cuts(
        &read_section_cuts(PlanRef::from_raw(p), PlanRef::from_raw(camera)),
        planes,
    )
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
        std::slice::from_raw_parts(planes, n as usize)
    };
    match clip_face(planes, [a, b, c]) {
        Some(face) if face.len <= MAX_TRIANGLE_POINTS => {
            out.copy_from(face.points.as_ptr(), face.len);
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

/// Where the clipped triangles go.
#[derive(Copy, Clone, Default)]
struct Output {
    solid: Triangle,
    glass: Triangle,
    user: *mut c_void,
}

/// The context of the cutting callbacks while a scene is drawn.
#[derive(Default)]
struct Section {
    source: *mut Scene,
    out: Output,
    cuts: Cuts,
    frame: CutFrame,
    poche: bool,
    /// The solid which `outline` belongs to.
    group: i32,
    outline: Outline,
}

/// # Safety
/// `draw` must be null or accept `user` as its context.
unsafe fn emit_cut(cuts: &Cuts, draw: Triangle, user: *mut c_void, face: [V3; 3], rgb: u32) {
    if draw.is_null() {
        return;
    }
    if let Some(kept) = clip_face(cuts.as_slice(), face) {
        let (first, rest) = (kept.points[0], &kept.as_slice()[1..]);
        for side in rest.windows(2) {
            draw.emit(user, first, side[0], side[1], rgb);
        }
    }
}

impl Section {
    /// # Safety
    /// The output callbacks must accept their context.
    unsafe fn cut_quad(&self, x0: f64, x1: f64, sides: [Crossing; 2], rgb: u32) {
        for face in self.frame.quad(x0, x1, sides) {
            emit_cut(&self.cuts, self.out.solid, self.out.user, face, rgb);
        }
    }

    /// Fill the finished outline and start a new one.
    ///
    /// # Safety
    /// The output callbacks must accept their context.
    unsafe fn cap_solid(&mut self) {
        let mut outline = std::mem::take(&mut self.outline);
        outline.fill(|x, z, sides, rgb| self.cut_quad(x, z, sides, rgb));
        outline.clear();
        self.outline = outline;
    }

    /// # Safety
    /// The source scene must be live and the output must accept its context.
    unsafe fn slice_face(&mut self, face: [V3; 3], rgb: u32) {
        let group = (*self.source).cut_index;
        if self.group != group {
            self.cap_solid();
            self.group = group;
        }
        if let Some((a, b)) = self.frame.trace(self.cuts.planes[0], face) {
            self.outline.append(a, b, rgb);
        }
    }
}

unsafe extern "C" fn cut_only(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    (*arg.cast::<Section>()).slice_face([a, b, c], rgb);
}

unsafe extern "C" fn cut_mesh(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let s = &mut *arg.cast::<Section>();
    if s.poche && (*s.source).section_solid && (rgb & 134217728u32) == 0 {
        s.slice_face([a, b, c], rgb);
    }
    emit_cut(&s.cuts, s.out.solid, s.out.user, [a, b, c], rgb);
}

unsafe extern "C" fn cut_glass(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let s = &*arg.cast::<Section>();
    emit_cut(&s.cuts, s.out.glass, s.out.user, [a, b, c], rgb);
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

/// Soil on the cut plane stops at excavated rooms. Include room outlines
/// from every basement to preserve stepped foundations and deep pits.
///
/// # Safety
/// The source scene and its plan must be live, and the output callbacks must
/// accept their context.
unsafe fn cut_earth(s: &mut Section) {
    let p: *mut Json = (*s.source).plan;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let b = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(p),
    )
    .bounds;
    if !b.valid {
        return;
    }
    let cut = s.cuts.planes[0];
    let u = v(s.frame.u.x, s.frame.u.z);
    let dir = v(cut.n.x, cut.n.z);
    let t = -cut.k;
    let grade = grade_height(p);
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
    for i in 0..count(levels) {
        let l = at(levels, i);
        let level = PlanRef::from_raw(l);
        if level.num(c"elevation") >= grade - 12.0 {
            continue;
        }
        let top = level.num(c"elevation") - level.num(c"floorThickness") - 1.0;
        low = low.min(top - 36.0);
        let mut f: Faces = detect(p, id(l));
        let rooms = if f.room.is_null() || f.n <= 0 {
            &[]
        } else {
            std::slice::from_raw_parts(f.room, f.n as usize)
        };
        for room in rooms {
            if holes.len() >= MAX_EARTH_HOLES {
                break;
            }
            let mut ranges = [Range1::default(); 256];
            let n = line_intervals(
                room.p,
                room.n,
                u,
                dir,
                t,
                ranges.as_mut_ptr(),
                ranges.len() as i32,
            );
            let space = MAX_EARTH_HOLES - holes.len();
            let found = ranges.iter().take((n.max(0) as usize).min(space));
            holes.extend(found.map(|&range| Hole { range, top }));
        }
        free_faces(&mut f);
    }
    // Keep the soil just behind the caps.
    s.frame.origin = plus(s.frame.origin, times(cut.n, 0.08));
    let level_at = |y| Crossing {
        y,
        lo: y,
        hi: y,
        rgb: 0,
    };
    let s = &*s;
    earth_strips(lo, hi, grade, &holes, |x, z, top| {
        s.cut_quad(x, z, [level_at(low), level_at(top)], EARTH_COLOR)
    });
}

/// The distant ground is a view surface. It never enters building bounds,
/// takeoffs, section cuts, or model exports.
#[no_mangle]
pub unsafe extern "C" fn draw_ground(
    s: *mut Scene,
    camera: *mut Json,
    level: i32,
    walk: bool,
) -> bool {
    let p: *mut Json = (*s).plan;
    let floor0: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level);
    let mut z: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    if (*s).xray {
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                z = fmin(
                    z,
                    num(at(levels, i), c"elevation".as_ptr().cast_mut())
                        - num(at(levels, i), c"floorThickness".as_ptr().cast_mut())
                        - 6.0f64,
                );
                i += 1;
            }
        }
    }
    if ((*s).triangle.is_null()
        || ((*s).framing as i32) != 0
        || ((*s).skip_terrain as i32) != 0
        || ((*s).omit_roofs as i32) != 0
        || !get(camera, c"section".as_ptr().cast_mut()).is_null()
        || !get(camera, c"clip".as_ptr().cast_mut()).is_null()
        || !get(camera, c"_slices".as_ptr().cast_mut()).is_null()
        || !visible(p, c"ground".as_ptr().cast_mut(), true)
        || (!walk
            && !floor0.is_null()
            && num(floor0, c"elevation".as_ptr().cast_mut()) < z - 1.0f64))
    {
        return false;
    }
    let mut ground: Scene = *s;
    ground.level = site_floor(p);
    ground.room = -1i32;
    ground.proxy = null_mut::<Json>();
    let material: u32 = surface_finish(
        &raw mut ground,
        null_mut::<Json>(),
        c"ground".as_ptr().cast_mut(),
        c"ground-grass".as_ptr().cast_mut(),
        8231514u32,
    );
    z -= 0.6f64;
    if (visible(p, c"terrain".as_ptr().cast_mut(), true) as i32) != 0
        && !flag(
            get(p, c"terrain".as_ptr().cast_mut()),
            c"cleared".as_ptr().cast_mut(),
        )
    {
        let drawing = PlanRef::from_raw(p);
        let held = if (*s).ground.is_null() {
            acquire_terrain(drawing)
        } else {
            None
        };
        let ground = held
            .as_ref()
            .map(TerrainOwner::view)
            .or_else(|| (*s).ground.as_ref().and_then(|h| TerrainView::read(h)));
        if let Some(field) = ground {
            z = fmin(z, field.bottom(drawing.field(c"terrain")));
        }
    }
    let center: V3 = V3 {
        x: 0.0f64,
        y: z,
        z: 0.0f64,
    };
    let mut previous: V3 = V3 {
        x: 25000.0f64,
        y: z,
        z: 0.0f64,
    };
    {
        let mut i: i32 = 1;
        while i <= 64 {
            {
                let angle: f64 = (((i * 2) as f64) * 3.141592653589793f64) / 64.0f64;
                let q: V3 = V3 {
                    x: 25000.0f64 * cos(angle),
                    y: z,
                    z: 25000.0f64 * sin(angle),
                };
                (*s).triangle.emit((*s).user, center, q, previous, material);
                previous = q;
            }
            i += 1;
        }
    }
    return true;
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
    store_cuts(
        &read_camera_cuts(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(camera),
        ),
        planes,
    )
}

#[no_mangle]
pub unsafe extern "C" fn slice_model(
    s: *mut Scene,
    camera: *mut Json,
    draw: unsafe extern "C" fn(*mut Scene),
) {
    let mut view: Scene = *s;
    view.hide_facing = (flag(camera, c"hideFacing".as_ptr().cast_mut()) as i32) != 0
        && (view.camera_known as i32) != 0;
    if view.hide_facing {
        let height: f64 = num(
            get(camera, c"position".as_ptr().cast_mut()),
            c"y".as_ptr().cast_mut(),
        );
        let levels: *mut Json = get((*s).plan, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                {
                    let l: *mut Json = at(levels, i);
                    let floor0: f64 = num(l, c"elevation".as_ptr().cast_mut());
                    if height < floor0 - 1.0f64
                        || height
                            > floor0 + number(l, c"height".as_ptr().cast_mut(), 96.0f64) + 1.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut f: Faces = detect((*s).plan, id(l));
                    let inside0: bool = room_at(&raw mut f, view.camera) >= 0;
                    free_faces(&raw mut f);
                    if inside0 {
                        view.hide_facing = false;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if !get(camera, c"section".as_ptr().cast_mut()).is_null()
        || (is(
            camera,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        view.ceilings = true;
    }
    if !get(camera, c"_topLevel".as_ptr().cast_mut()).is_null()
        && get(camera, c"section".as_ptr().cast_mut()).is_null()
    {
        view.top_level = find_id(
            get((*s).plan, c"levels".as_ptr().cast_mut()),
            text(camera, c"_topLevel".as_ptr().cast_mut()),
        );
    }
    if (is(
        camera,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !find_id(
            get((*s).plan, c"levels".as_ptr().cast_mut()),
            text(camera, c"levelId".as_ptr().cast_mut()),
        )
        .is_null()
    {
        view.cut_floor = text(camera, c"levelId".as_ptr().cast_mut());
        view.only_level =
            (if (option(camera, c"showLowerFloors".as_ptr().cast_mut(), true) as i32) != 0 {
                null_mut::<i8>()
            } else {
                view.cut_floor
            });
        view.ceilings = false;
        view.omit_roofs = true;
    }
    let cuts = read_camera_cuts(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw((*s).plan),
        PlanRef::from_raw(camera),
    );
    if cuts.len == 0 {
        draw(&raw mut view);
        (*s).turning_plants = view.turning_plants;
        return;
    }
    let sectioned = !get(camera, c"section".as_ptr().cast_mut()).is_null();
    let mut sec = Section {
        out: Output {
            solid: (*s).triangle,
            glass: (*s).glass,
            user: (*s).user,
        },
        frame: CutFrame::new(cuts.planes[0]),
        cuts,
        poche: option(camera, c"poche".as_ptr().cast_mut(), true),
        ..Default::default()
    };
    // The scene and the section point at each other while drawing. Each is
    // reached through one pointer until the scene is done with its callbacks.
    let context = &raw mut sec;
    if sec.poche && sectioned {
        view.cut_only = Triangle::new(cut_only);
    }
    view.user = context.cast();
    view.triangle = Triangle::new(cut_mesh);
    if !(*s).glass.is_null() {
        view.glass = Triangle::new(cut_glass);
    }
    let source = &raw mut view;
    (*context).source = source;
    draw(source);
    (*s).turning_plants = (*source).turning_plants;
    let sec = &mut *context;
    sec.cap_solid();
    if sectioned
        && !is(
            camera,
            c"view".as_ptr().cast_mut(),
            c"wall-elevation".as_ptr().cast_mut(),
        )
    {
        cut_earth(sec);
    }
}

#[no_mangle]
pub unsafe extern "C" fn build_view(s: *mut Scene, camera: *mut Json) {
    slice_model(s, camera, scene_build);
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

    unsafe extern "C" fn count_faces(user: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
        assert!([a, b, c].iter().all(|p| p.x >= 5.0 - 1e-6));
        *user.cast::<usize>() += 1;
    }

    #[test]
    fn callbacks_cap_each_solid_once() {
        let cut = plane(1.0, 0.0, 0.0, -5.0);
        let mut faces = 0usize;
        let mut scene = Scene {
            section_solid: true,
            ..Default::default()
        };
        let source = &raw mut scene;
        let mut cuts = Cuts::default();
        cuts.push(cut.n, cut.k);
        let mut sec = Section {
            source,
            out: Output {
                solid: Triangle::new(count_faces),
                user: (&raw mut faces).cast(),
                ..Default::default()
            },
            frame: CutFrame::new(cut),
            cuts,
            poche: true,
            ..Default::default()
        };
        let context: *mut c_void = (&raw mut sec).cast();
        // The four sides of a beam which crosses the plane.
        let ring = [(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 0.0)];
        for solid in 1..=2 {
            unsafe { (*source).cut_index = solid };
            for (i, p) in ring.iter().enumerate() {
                let q = ring[(i + 1) % 4];
                let at = |x, r: (f64, f64)| axis(x, r.0, r.1);
                unsafe {
                    cut_only(context, at(0.0, *p), at(10.0, *p), at(10.0, q), 0);
                    cut_only(context, at(0.0, *p), at(10.0, q), at(0.0, q), 0);
                }
            }
        }
        // Starting the second solid filled the first.
        let first = unsafe { *(*context.cast::<Section>()).out.user.cast::<usize>() };
        assert!(first > 0);
        unsafe { (*context.cast::<Section>()).cap_solid() };
        assert_eq!(faces, first * 2);
    }
}
