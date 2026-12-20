//! Sun shadows: a height map seen from the sun, and the ground outlines in plans.
//!
//! The exported functions keep the C ABI. They pass bounded slices and owned
//! scratch buffers to safe functions that do the actual work.

use crate::*;
use std::ffi::CStr;

/// The most cells in one map, and the most along either side.
const CELL_LIMIT: f64 = 4000000.0;
const SIDE_LIMIT: f64 = 16384.0;
/// The most corners in one traced ring, and in all the saved rings of a plan.
const RING_LIMIT: usize = 65536;
const POINT_LIMIT: usize = 16384;

/// Bits of the outline mask.
const SOLID: u8 = 1;
const GROWN: u8 = 2;

/// How far a shadow moves per inch of height, and the ground it falls on.
#[derive(Copy, Clone, Default)]
struct Sun {
    offset: V,
    grade: f64,
}

impl Sun {
    fn project(self, q: V3) -> V {
        sub(v(q.x, q.z), mul(self.offset, fmax(0.0, q.y - self.grade)))
    }

    /// Ground positions, or None for a face that casts no usable shadow.
    fn project_face(self, face: [V3; 3]) -> Option<[V; 3]> {
        let [a, b, c] = face;
        if fmax(a.y, fmax(b.y, c.y)) <= self.grade + 0.01 {
            return None;
        }
        let p = face.map(|q| self.project(q));
        // NaN fails these comparisons as well.
        let usable = p.iter().all(|q| fabs(q.x) <= 1e9 && fabs(q.y) <= 1e9)
            && face.iter().all(|q| q.y.is_finite());
        usable.then_some(p)
    }
}

/// Where the cells of a map lie on the ground.
#[derive(Copy, Clone)]
struct Grid {
    origin: V,
    cell: f64,
    width: usize,
    height: usize,
}

impl Grid {
    /// Cover the bounds with a margin of two cells on each side.
    fn covering(bounds: &Bounds, plan_only: bool) -> Self {
        let size = sub(bounds.hi, bounds.lo);
        let longest = fmax(size.x, size.y);
        let mut cell = if plan_only {
            2.0
        } else {
            fmax(0.25, longest / 1800.0)
        };
        while (ceil(size.x / cell) + 4.0) * (ceil(size.y / cell) + 4.0) > CELL_LIMIT
            || longest / cell > SIDE_LIMIT
        {
            cell *= 1.5;
        }
        Grid {
            origin: sub(bounds.lo, v(2.0 * cell, 2.0 * cell)),
            cell,
            width: ceil(size.x / cell) as usize + 4,
            height: ceil(size.y / cell) as usize + 4,
        }
    }

    fn cells(self) -> usize {
        self.width * self.height
    }

    /// The same, or None for sizes that `covering` never makes.
    fn checked_cells(self) -> Option<usize> {
        let cells = self.width.checked_mul(self.height)?;
        let usable = cells > 0 && cells <= CELL_LIMIT as usize;
        (usable && self.cell.is_finite() && self.cell > 0.).then_some(cells)
    }

    /// Position in cells, with cell centers at one half.
    fn locate(self, p: V) -> V {
        mul(sub(p, self.origin), 1.0 / self.cell)
    }

    /// The corner of a cell nearest the origin.
    fn corner(self, i: usize) -> V {
        let cell = v((i % self.width) as f64, (i / self.width) as f64);
        add(self.origin, mul(cell, self.cell))
    }

    /// Every cell that has four neighbors.
    fn interior(self) -> impl Iterator<Item = usize> {
        let w = self.width;
        (1..self.height.saturating_sub(1)).flat_map(move |y| y * w + 1..y * w + w.saturating_sub(1))
    }
}

/// Raise every cell whose center the face covers to the height of the face.
fn draw_face(sun: Sun, grid: Grid, heights: &mut [f32], face: [V3; 3]) {
    let Some(p) = sun.project_face(face) else {
        return;
    };
    if heights.is_empty() {
        return;
    }
    let p = p.map(|q| sub(grid.locate(q), v(0.5, 0.5)));
    let h = face.map(|q| q.y);
    let u = sub(p[1], p[0]);
    let w = sub(p[2], p[0]);
    let det = cross(u, w);
    if fabs(det) < 1e-9 {
        return;
    }
    let dx = ((h[1] - h[0]) * w.y - (h[2] - h[0]) * u.y) / det;
    let dy = (u.x * (h[2] - h[0]) - w.x * (h[1] - h[0])) / det;
    let last_row = (grid.height - 1) as f64;
    let last_column = (grid.width - 1) as f64;
    let start = clamp(ceil(fmin(p[0].y, fmin(p[1].y, p[2].y))), 0.0, last_row) as usize;
    let end = clamp(floor(fmax(p[0].y, fmax(p[1].y, p[2].y))), 0.0, last_row) as usize;
    let sides = [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])];
    let rows = heights.chunks_exact_mut(grid.width).enumerate();
    for (y, row) in rows.take(end + 1).skip(start) {
        let y = y as f64;
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        for (a, b) in sides {
            if (a.y > y) != (b.y > y) {
                let x = a.x + ((y - a.y) * (b.x - a.x)) / (b.y - a.y);
                lo = fmin(lo, x);
                hi = fmax(hi, x);
            }
        }
        if lo > hi {
            continue;
        }
        let left = clamp(ceil(lo), 0.0, last_column) as usize;
        let right = clamp(floor(hi), 0.0, last_column) as usize;
        let mut z = h[0] + (left as f64 - p[0].x) * dx + (y - p[0].y) * dy;
        // A span between two centers covers no cell and leaves `right` behind.
        for cell in row.iter_mut().take(right + 1).skip(left) {
            if z > f64::from(*cell) {
                *cell = z as f32;
            }
            z += dx;
        }
    }
}

/// A finished map, borrowed for reading.
#[derive(Copy, Clone)]
struct HeightMap<'a> {
    sun: Sun,
    grid: Grid,
    heights: &'a [f32],
}

impl<'a> HeightMap<'a> {
    /// None unless the heights fill the grid exactly.
    fn new(sun: Sun, grid: Grid, heights: &'a [f32]) -> Option<Self> {
        (grid.checked_cells()? == heights.len()).then_some(HeightMap { sun, grid, heights })
    }

    /// # Safety
    /// `m` must be a map whose `height_map` is null or holds
    /// `width * height` heights, unchanged for `'a`.
    unsafe fn from_raw(m: &'a SunMap) -> Option<Self> {
        if m.height_map.is_null() || !m.height_map.is_aligned() {
            return None;
        }
        let grid = Grid {
            origin: m.origin,
            cell: m.cell,
            width: usize::try_from(m.width).ok()?,
            height: usize::try_from(m.height).ok()?,
        };
        let cells = grid.checked_cells()?;
        // SAFETY: the pointer is aligned and not null. The caller provides a
        // height for each cell of these dimensions.
        let heights = unsafe { core::slice::from_raw_parts(m.height_map, cells) };
        let sun = Sun {
            offset: m.offset,
            grade: m.grade,
        };
        Self::new(sun, grid, heights)
    }

    /// Shadowed cells, with the inside of narrow gaps filled.
    fn mask(&self) -> Option<Vec<u8>> {
        let mut mask = zeroed_bytes(self.heights.len())?;
        for (cell, &height) in mask.iter_mut().zip(self.heights) {
            *cell = u8::from(f64::from(height) > self.sun.grade);
        }
        let w = self.grid.width;
        let around = |i: usize| [i, i - 1, i + 1, i - w, i + w];
        // Each pass tests one bit and sets the other, so it never sees its own
        // results.
        for i in self.grid.interior() {
            if around(i).iter().any(|&k| mask[k] & SOLID != 0) {
                mask[i] |= GROWN;
            }
        }
        for i in self.grid.interior() {
            if around(i).iter().all(|&k| mask[k] & GROWN != 0) {
                mask[i] |= SOLID;
            }
        }
        Some(mask)
    }

    /// Directed sides between shadow and light. Each bit is a side that leaves
    /// this corner: right, down, left, then up.
    fn boundary(&self) -> Option<Vec<u8>> {
        let mask = self.mask()?;
        let mut edges = zeroed_bytes(mask.len())?;
        let w = self.grid.width;
        let light = |i: usize| mask[i] & SOLID == 0;
        for i in self.grid.interior().filter(|&i| !light(i)) {
            if light(i - w) {
                edges[i] |= 1;
            }
            if light(i + 1) {
                edges[i + 1] |= 2;
            }
            if light(i + w) {
                edges[i + w + 1] |= 4;
            }
            if light(i - 1) {
                edges[i + w] |= 8;
            }
        }
        Some(edges)
    }

    /// The outer rings of the shadow, without specks. None when the outline is
    /// too detailed to save.
    fn outlines(&self) -> Option<Vec<Vec<V>>> {
        let cell = self.grid.cell;
        let mut edges = self.boundary()?;
        let mut ring = Vec::new();
        let mut rings = Vec::new();
        let mut total = 0;
        for start in 0..edges.len() {
            while edges[start] != 0 {
                trace_ring(&mut edges, self.grid, start, &mut ring)?;
                if ring.len() < 3 || outline_area(&ring) < cell * cell * 4.0 {
                    continue;
                }
                simplify_loop(&mut ring, cell * 0.8);
                if ring.len() < 3 {
                    continue;
                }
                total += ring.len();
                if total > POINT_LIMIT {
                    return None;
                }
                let hundredths = |x: f64| round(x * 100.0) / 100.0;
                rings.push(
                    ring.iter()
                        .map(|q| v(hundredths(q.x), hundredths(q.y)))
                        .collect(),
                );
            }
        }
        Some(rings)
    }
}

/// None when there is not enough memory.
fn zeroed_bytes(n: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(n).ok()?;
    bytes.resize(n, 0);
    Some(bytes)
}

/// Follow sides from `start` back to it, using up each one. The ring receives a
/// point at every turn. None if it does not close or has too many points.
fn trace_ring(edges: &mut [u8], grid: Grid, start: usize, ring: &mut Vec<V>) -> Option<()> {
    let w = grid.width as isize;
    let steps = [1, w, -1, -w];
    let mut dir = 0;
    let mut previous = None;
    let mut i = start;
    ring.clear();
    loop {
        if ring.len() >= RING_LIMIT {
            return None;
        }
        let sides = edges.get_mut(i)?;
        dir = [dir + 1, dir, dir + 3, dir + 2]
            .into_iter()
            .map(|d| d % 4)
            .find(|&d| *sides & (1 << d) != 0)?;
        *sides &= !(1 << dir);
        if previous != Some(dir) {
            ring.push(grid.corner(i));
        }
        previous = Some(dir);
        i = i.checked_add_signed(steps[dir])?;
        if i == start {
            return Some(());
        }
    }
}

/// Keep the first point and the one farthest from it, then simplify each half.
fn simplify_loop(ring: &mut Vec<V>, tolerance: f64) {
    let n = ring.len();
    if n < 5 {
        return;
    }
    let reach = |i: usize| dist(ring[0], ring[i]);
    let farthest = (2..n).fold(1, |best, i| if reach(i) > reach(best) { i } else { best });
    let mut keep = Vec::new();
    let mut spans = Vec::new();
    // Disjoint spans have at least one edge each. If storage runs short,
    // retain the original outline without simplification.
    if keep.try_reserve_exact(n).is_err() || spans.try_reserve_exact(n).is_err() {
        return;
    }
    keep.resize(n, false);
    keep[0] = true;
    keep[farthest] = true;
    spans.extend([(0, farthest), (farthest, n)]);
    while let Some((first, last)) = spans.pop() {
        let a = ring[first];
        let axis = unit(sub(ring[last % n], a));
        let mut score = tolerance;
        let mut best = None;
        for i in first + 1..last {
            let d = fabs(cross(sub(ring[i], a), axis));
            if d > score {
                score = d;
                best = Some(i);
            }
        }
        if let Some(best) = best {
            keep[best] = true;
            spans.push((first, best));
            spans.push((best, last));
        }
    }
    let mut keep = keep.into_iter();
    ring.retain(|_| keep.next() == Some(true));
}

extern "C" fn ignore_glass(_: *mut c_void, _: V3, _: V3, _: V3, _: u32) {}

/// # Safety
/// `data` must be the visitor that `Casters::each` registered with this callback.
unsafe extern "C" fn send_face<F: FnMut([V3; 3])>(data: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
    // SAFETY: the visitor outlives the pass that calls this, and everyone
    // reaches it through a shared reference.
    let visitor = unsafe { &*data.cast_const().cast::<std::cell::RefCell<F>>() };
    // A face sent while the visitor is still running is left out.
    if let Ok(mut visit) = visitor.try_borrow_mut() {
        visit([a, b, c]);
    }
}

type DrawScene = unsafe extern "C" fn(*mut Scene);

/// Everything that blocks the sun. The record here never holds a visitor. Each
/// pass copies it, so no exit can leave a pointer to a visitor behind.
struct Casters<'a> {
    scene: Scene,
    camera: PlanRef<'a>,
    draw: DrawScene,
}

impl<'a> Casters<'a> {
    /// # Safety
    /// The drawing, camera and library must satisfy `draw`, and neither they nor
    /// anything they refer to may change for `'a`. `draw` must satisfy
    /// slice_model and keep no pointer from the scene it is given.
    unsafe fn bind(
        library: Library,
        drawing: PlanRef<'a>,
        camera: PlanRef<'a>,
        ceilings: bool,
        draw: DrawScene,
    ) -> Self {
        let mut scene = Scene {
            lib: library,
            plan: drawing.as_ptr().cast_mut(),
            ceilings,
            glass: Triangle::new(ignore_glass),
            skip_terrain: true,
            ..Default::default()
        };
        if !camera.field(c"position").is_null() {
            scene.camera = camera_plan_point(camera, c"position");
            scene.camera_known = true;
        }
        Self {
            scene,
            camera,
            draw,
        }
    }

    /// Pass each solid face to `visit`, in drawing order.
    fn each<F: FnMut([V3; 3])>(&self, visit: F) {
        let visitor = std::cell::RefCell::new(visit);
        let mut pass = Scene {
            triangle: Triangle::new(send_face::<F>),
            user: std::ptr::from_ref(&visitor).cast_mut().cast(),
            ..self.scene
        };
        // SAFETY: `bind` covers the trees and the library. This pass has a record
        // of its own, whose context matches its callback. Both outlive the call,
        // which keeps neither.
        unsafe {
            slice_model(&raw mut pass, self.camera.as_ptr().cast_mut(), self.draw);
        }
    }
}

/// Rust consumers own the storage while sampling a map or tracing its outline.
#[derive(Default)]
pub(crate) struct ShadowMap {
    sun: Sun,
    grid: Option<Grid>,
    heights: Vec<f32>,
}

impl ShadowMap {
    /// Measure the shadow, then draw the same faces into a map that covers it.
    fn cast(sun: Sun, casters: &Casters<'_>, plan_only: bool) -> Self {
        let mut bounds = Bounds::default();
        casters.each(|face| {
            for q in sun.project_face(face).into_iter().flatten() {
                grow(&mut bounds, q);
            }
        });
        if !bounds.valid {
            return Self {
                sun,
                ..Default::default()
            };
        }
        let grid = Grid::covering(&bounds, plan_only);
        let mut heights = vec![f32::MIN; grid.cells()];
        casters.each(|face| draw_face(sun, grid, &mut heights, face));
        Self {
            sun,
            grid: Some(grid),
            heights,
        }
    }

    fn view(&self) -> Option<HeightMap<'_>> {
        HeightMap::new(self.sun, self.grid?, &self.heights)
    }

    pub(crate) fn shade(&self) -> SunShade<'_> {
        SunShade::from_map(self.view())
    }

    // Only the native export needs a CRT allocation.
    fn into_native(self) -> SunMap {
        let mut out = SunMap {
            offset: self.sun.offset,
            grade: self.sun.grade,
            ..Default::default()
        };
        if let Some(grid) = self.grid {
            out.origin = grid.origin;
            out.width = grid.width as i32;
            out.height = grid.height as i32;
            out.cell = grid.cell;
            // SAFETY: resize returns a fresh block of the requested size or
            // aborts. The Rust vector stays live through this last copy.
            unsafe {
                out.height_map =
                    resize(null_mut(), std::mem::size_of_val(self.heights.as_slice())).cast();
                out.height_map
                    .copy_from_nonoverlapping(self.heights.as_ptr(), self.heights.len());
            }
        }
        out
    }
}

/// The editor thread has a scene library, and so does a render worker that is
/// drawing its own copy. No other thread can walk a scene.
fn scene_access() -> bool {
    editor_available() || rendering_copy()
}

/// None when the sun is too low for a useful map.
fn sun_over(drawing: PlanRef<'_>, direction: V3, plan_only: bool) -> Option<Sun> {
    let lowest = if plan_only { 3.0 } else { 1.0 };
    if direction.y <= sin((lowest * std::f64::consts::PI) / 180.0) {
        return None;
    }
    Some(Sun {
        offset: v(direction.x / direction.y, direction.z / direction.y),
        grade: site_grade(drawing),
    })
}

/// Needs `scene_access`.
///
/// # Safety
/// The drawing must satisfy scene_build. It, the camera and the scene library
/// must stay live and unchanged until this returns.
pub(crate) unsafe fn build_shadow_map(
    drawing: PlanRef<'_>,
    camera: PlanRef<'_>,
    direction: V3,
    plan_only: bool,
) -> ShadowMap {
    let Some(sun) = sun_over(drawing, direction, plan_only) else {
        return ShadowMap::default();
    };
    let ceilings = !plan_only && camera.is(c"view", c"camera");
    // SAFETY: the caller keeps all three live and unchanged. scene_build calls
    // back only during the pass, and keeps no pointer from its scene.
    let casters = unsafe { Casters::bind(scene_library(), drawing, camera, ceilings, scene_build) };
    ShadowMap::cast(sun, &casters, plan_only)
}

/// Returns false with an empty map if there is no shadow, or on a thread that is
/// neither the editor's nor a render worker's.
///
/// # Safety
/// The plan must be live, the camera live or null, and the output writable.
/// This overwrites the output without releasing an older allocation.
#[no_mangle]
pub unsafe extern "C" fn sun_map(
    p: *mut Json,
    camera: *mut Json,
    direction: V3,
    plan_only: bool,
    out: *mut SunMap,
) -> bool {
    if out.is_null() {
        return false;
    }
    if !scene_access() {
        // SAFETY: the output is writable.
        unsafe { out.write(SunMap::default()) };
        return false;
    }
    // SAFETY: the caller keeps both trees live, and nothing edits them here.
    let map = unsafe {
        build_shadow_map(
            PlanRef::from_raw(p),
            PlanRef::from_raw(camera),
            direction,
            plan_only,
        )
    };
    let result = map.into_native();
    // SAFETY: the output is writable, and no view of either tree remains.
    unsafe {
        out.write(result);
    }
    !result.height_map.is_null()
}

/// # Safety
/// `m` must be a map from `sun_map` or an empty one.
#[no_mangle]
pub unsafe extern "C" fn sun_map_drop(m: *mut SunMap) {
    // SAFETY: the caller lends its map for this call.
    if let Some(map) = unsafe { m.as_mut() } {
        let previous = std::mem::take(map);
        // SAFETY: the heights are null or a CRT block from `into_native`. The
        // record no longer refers to them.
        unsafe {
            free(previous.height_map.cast());
        }
    }
}

/// Workers share only a read-only slice and values fixed for the frame.
/// An absent height map still produces full visibility for the alpha channel.
pub(crate) struct SunShade<'a> {
    map: Option<HeightMap<'a>>,
    scale: f64,
    bias: f64,
}

impl<'a> SunShade<'a> {
    fn from_map(map: Option<HeightMap<'a>>) -> Self {
        let cell = map.map_or(1., |view| view.grid.cell);
        Self {
            map,
            scale: 1. / cell,
            bias: fmax(0.35, cell * 1.45),
        }
    }

    /// The lit fraction at a point, blended between the four nearest cells.
    #[inline]
    pub(crate) fn visibility(&self, point: V3) -> f64 {
        let Some(map) = &self.map else {
            return 1.0;
        };
        let Grid {
            width,
            height,
            origin,
            ..
        } = map.grid;
        let p = mul(sub(map.sun.project(point), origin), self.scale);
        if !(p.x >= 0.5 && p.y >= 0.5 && p.x < width as f64 - 0.5 && p.y < height as f64 - 0.5) {
            return 1.0;
        }
        let x = (p.x - 0.5) as i32;
        let y = (p.y - 0.5) as i32;
        let u = p.x - 0.5 - x as f64;
        let t = p.y - 0.5 - y as f64;
        let threshold = point.y + self.bias;
        let i = y as usize * width + x as usize;
        let lit = |z: f32| f64::from(u8::from(f64::from(z) <= threshold));
        let row = |i: usize| {
            let pair = &map.heights[i..i + 2];
            (1.0 - u) * lit(pair[0]) + u * lit(pair[1])
        };
        (1.0 - t) * row(i) + t * row(i + width)
    }
}

/// # Safety
/// `m` must be null or a map from `sun_map` that nothing is changing.
#[no_mangle]
pub unsafe extern "C" fn sun_visibility(m: *mut SunMap, point: V3) -> f64 {
    // SAFETY: the caller keeps the map and its heights unchanged for this call.
    let map = unsafe { m.as_ref().and_then(|map| HeightMap::from_raw(map)) };
    SunShade::from_map(map).visibility(point)
}

fn ring_list(rings: Vec<Vec<V>>) -> json::Owned {
    let mut list = json::Owned::empty_array();
    for ring in rings {
        list.edit().append_owned(owned_ring(ring));
    }
    list
}

/// Snapshot the light direction and key. The angle may itself be in
/// the drawing whose outlines will be replaced.
pub(crate) struct ShadowSource {
    key: std::ffi::CString,
    direction: V3,
}

impl ShadowSource {
    pub(crate) fn read(drawing: PlanRef<'_>, angle: PlanRef<'_>) -> Self {
        let site = drawing.settings();
        Self {
            key: angle.id().to_owned(),
            direction: sun_vector(solar_position(site, angle), site.num(c"northAngle")),
        }
    }
    pub(crate) fn key(&self) -> &std::ffi::CStr {
        &self.key
    }
    /// None when the outline is too detailed to save.
    ///
    /// # Safety
    /// As for `build_shadow_map`. This keeps no reference to the angle.
    unsafe fn project(&self, drawing: PlanRef<'_>) -> Option<Vec<Vec<V>>> {
        // SAFETY: forwarded from the caller.
        let map = unsafe { build_shadow_map(drawing, PlanRef::empty(), self.direction, true) };
        map.view()
            .map_or_else(|| Some(Vec::new()), |view| view.outlines())
    }
    /// # Safety
    /// The editor lends its live scene exclusively for the projection.
    pub(crate) unsafe fn prepare(self, p: *mut Json, make: bool) -> Option<ShadowChange> {
        if self.key.is_empty() {
            return None;
        }
        let rings = if make {
            // SAFETY: the editor lends the scene, so nothing changes it while
            // this view exists.
            Some(unsafe { self.project(PlanRef::from_raw(p)) }?)
        } else {
            None
        };
        Some(ShadowChange {
            key: self.key,
            rings,
        })
    }
}

/// Keep projections as Rust geometry until every angle succeeds and the
/// whole selection fits the point budget. An early return drops the batch.
pub(crate) struct ShadowChange {
    key: std::ffi::CString,
    rings: Option<Vec<Vec<V>>>,
}

impl ShadowChange {
    pub(crate) fn within(&self, remaining: &mut usize) -> bool {
        let Some(rings) = &self.rings else {
            return true;
        };
        let Some(left) = rings
            .iter()
            .try_fold(*remaining, |n, r| n.checked_sub(r.len()))
        else {
            return false;
        };
        *remaining = left;
        true
    }
    pub(crate) fn apply(self, mut drawing: PlanEdit<'_>) -> i32 {
        let Some(rings) = self.rings else {
            drawing.field(c"sunShadows").unset(&self.key);
            return 0;
        };
        let mut shadows = drawing.ensure_object(c"sunShadows");
        let loops = ring_list(rings);
        if shadows.view().has(&self.key) {
            // Existing selections can refer to the shadow root. Preserve
            // both the row's address and its key while swapping its points.
            shadows.field(&self.key).replace_contents(loops);
        } else {
            shadows.replace(&self.key, loops);
        }
        shadows.view().field(&self.key).count()
    }
}

/// Null if the outline is too detailed to save, or on a thread that is neither
/// the editor's nor a render worker's.
///
/// # Safety
/// Borrow a live scene and an optional angle. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn shadow_loops(p: *mut Json, angle: *mut Json) -> *mut Json {
    if !scene_access() {
        return null_mut();
    }
    // SAFETY: the caller lends both trees, and nothing edits them here.
    let rings = unsafe {
        let drawing = PlanRef::from_raw(p);
        ShadowSource::read(drawing, PlanRef::from_raw(angle)).project(drawing)
    };
    rings
        .map(ring_list)
        .map_or(null_mut(), json::Owned::into_raw)
}

/// The number of rings stored. On failure, and on a thread that is neither the
/// editor's nor a render worker's, this returns -1 and leaves the plan alone.
///
/// # Safety
/// The plan must be live and editable. The angle may be a child and
/// need only stay readable for the initial snapshot.
#[no_mangle]
pub unsafe extern "C" fn shadow_set(p: *mut Json, angle: *mut Json, enabled: bool) -> i32 {
    if !scene_access() {
        return -1;
    }
    let source = ShadowSource::read(unsafe { PlanRef::from_raw(p) }, unsafe {
        PlanRef::from_raw(angle)
    });
    let Some(update) = (unsafe { source.prepare(p, enabled) }) else {
        return -1;
    };
    update.apply(unsafe { PlanEdit::from_raw(p) })
}

/// Parts of a plan that cast no shadow.
const SHADOWLESS: [&CStr; 13] = [
    c"sunShadows",
    c"cameras",
    c"renderViews",
    c"walkPaths",
    c"layout",
    c"textures",
    c"renderBackdrops",
    c"annotations",
    c"dimensions",
    c"cadShapes",
    c"cadBlocks",
    c"cadImports",
    c"cadData",
];

pub(crate) fn shadow_stamp(drawing: PlanRef<'_>) -> u64 {
    if drawing.field(c"sunShadows").count() == 0 {
        return 0;
    }
    drawing
        .children()
        .filter(|row| !row.key().is_some_and(|key| SHADOWLESS.contains(&key)))
        .fold(0, |hash, row| row.stamp(hash))
}

/// # Safety
/// The plan must be null or readable for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn shadow_revision(p: *mut Json) -> u64 {
    shadow_stamp(unsafe { PlanRef::from_raw(p) })
}

/// Does nothing on a thread that is neither the editor's nor a render worker's.
/// The old stamp stays, so the outlines still count as out of date.
///
/// # Safety
/// The document must have exclusive use of the plan through all scene
/// visits. Rebuild one outline at a time to limit temporary storage.
#[no_mangle]
pub unsafe extern "C" fn update_shadows(d: *mut Document) {
    if d.is_null() || !scene_access() {
        return;
    }
    // SAFETY: copy the fields before projection. Never borrow the document
    // or a child of its plan across a call into the scene renderer.
    let (p, before) = unsafe { ((*d).plan, (*d).shadow_stamp) };
    // SAFETY: the plan stays unchanged until this view has been read.
    let (stamp, sources) = outdated_shadows(unsafe { PlanRef::from_raw(p) }, before);
    for source in sources {
        // SAFETY: the document owns the plan exclusively. Each projection ends
        // before its outline is stored.
        unsafe {
            if let Some(change) = source.prepare(p, true) {
                change.apply(PlanEdit::from_raw(p));
            }
        }
    }
    // SAFETY: the caller's document is live and writable.
    unsafe {
        (*d).shadow_stamp = stamp;
    }
}

/// The stamp of the drawing as it is now, and the outlines that have to follow
/// a change since `before`.
fn outdated_shadows(drawing: PlanRef<'_>, before: u64) -> (u64, Vec<ShadowSource>) {
    let stamp = shadow_stamp(drawing);
    if stamp == 0 || before == 0 || stamp == before {
        return (stamp, Vec::new());
    }
    let shadows = drawing.field(c"sunShadows");
    let sources = drawing
        .field(c"sunAngles")
        .children()
        .filter(|angle| angle.flag(c"alwaysUpdate") && shadows.has(angle.id()))
        .map(|angle| ShadowSource::read(drawing, angle))
        .collect();
    (stamp, sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERHEAD: Sun = Sun {
        offset: V { x: 0.0, y: 0.0 },
        grade: 0.0,
    };

    fn grid(width: usize, height: usize) -> Grid {
        Grid {
            origin: v(0.0, 0.0),
            cell: 1.0,
            width,
            height,
        }
    }

    const ZERO: V3 = V3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    fn at_height(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }

    /// Heights from rows of text, with `#` in shadow.
    fn cells(rows: &[&str]) -> (Grid, Vec<f32>) {
        let heights = rows
            .iter()
            .flat_map(|row| row.bytes())
            .map(|c| if c == b'#' { 10.0 } else { f32::MIN })
            .collect();
        (grid(rows[0].len(), rows.len()), heights)
    }

    fn outlines(rows: &[&str]) -> Vec<Vec<(f64, f64)>> {
        let (grid, heights) = cells(rows);
        let map = HeightMap {
            sun: OVERHEAD,
            grid,
            heights: &heights,
        };
        let rings = map.outlines().unwrap();
        let pairs = |ring: Vec<V>| ring.iter().map(|q| (q.x, q.y)).collect();
        rings.into_iter().map(pairs).collect()
    }

    #[test]
    fn low_distant_and_invalid_faces_cast_nothing() {
        let sun = Sun {
            offset: v(1.0, -2.0),
            grade: 5.0,
        };
        let p = sun.project(at_height(10.0, 8.0, 20.0));
        assert_eq!((p.x, p.y), (7.0, 26.0));
        let below = sun.project(at_height(10.0, 2.0, 20.0));
        assert_eq!((below.x, below.y), (10.0, 20.0));

        let face = |y: f64, x: f64| [at_height(x, y, 0.0), at_height(1.0, 0.0, 0.0), ZERO];
        assert!(sun.project_face(face(8.0, 0.0)).is_some());
        assert!(sun.project_face(face(5.01, 0.0)).is_none());
        assert!(sun.project_face(face(8.0, 2e9)).is_none());
        assert!(sun.project_face(face(8.0, f64::NAN)).is_none());
        assert!(sun.project_face(face(f64::INFINITY, 0.0)).is_none());
    }

    #[test]
    fn large_sites_stay_within_the_cell_limits() {
        for size in [v(1.0, 1.0), v(90000.0, 90000.0), v(2e8, 1.0), v(1.0, 2e8)] {
            for plan_only in [false, true] {
                let bounds = Bounds {
                    lo: v(0.0, 0.0),
                    hi: size,
                    valid: true,
                };
                let g = Grid::covering(&bounds, plan_only);
                assert!(g.cells() as f64 <= CELL_LIMIT);
                assert!(g.width.max(g.height) as f64 <= SIDE_LIMIT + 5.0);
                assert!((g.width - 2) as f64 * g.cell >= size.x);
                assert!((g.height - 2) as f64 * g.cell >= size.y);
            }
        }
    }

    #[test]
    fn faces_fill_centers_and_keep_the_highest_surface() {
        let g = grid(6, 5);
        let mut heights = vec![f32::MIN; g.cells()];
        let slope = [
            at_height(1.0, 11.0, 1.0),
            at_height(5.0, 15.0, 1.0),
            at_height(1.0, 11.0, 5.0),
        ];
        draw_face(OVERHEAD, g, &mut heights, slope);
        assert_eq!(heights[6 + 1], 11.5);
        assert_eq!(heights[6 + 3], 13.5);
        assert_eq!(heights[0], f32::MIN);
        assert_eq!(heights[6 + 5], f32::MIN);

        let drawn = heights.clone();
        draw_face(OVERHEAD, g, &mut heights, slope.map(|q| V3 { y: 2.0, ..q }));
        assert_eq!(heights, drawn);

        // Larger than the map on every side, then too thin to reach a center.
        let cover = [
            at_height(-99.0, 20.0, -99.0),
            at_height(99.0, 20.0, -99.0),
            at_height(0.0, 20.0, 99.0),
        ];
        draw_face(OVERHEAD, g, &mut heights, cover);
        assert!(heights.iter().all(|&h| h == 20.0));
        let sliver = [
            at_height(2.6, 30.0, 0.0),
            at_height(2.9, 30.0, 0.0),
            at_height(2.6, 30.0, 5.0),
        ];
        draw_face(OVERHEAD, g, &mut heights, sliver);
        assert!(heights.iter().all(|&h| h == 20.0));
    }

    #[test]
    fn visibility_blends_cells_and_ignores_missing_maps() {
        let (_, mut heights) = cells(&["..##", "..##", "..##", "..##"]);
        let mut map = SunMap {
            cell: 1.0,
            width: 4,
            height: 4,
            height_map: heights.as_mut_ptr(),
            ..Default::default()
        };
        let shared = SunShade::from_map(unsafe { HeightMap::from_raw(&map) });
        std::thread::scope(|scope| {
            for x in [1.0, 1.75, 3.0] {
                let shade = &shared;
                scope.spawn(move || {
                    assert_eq!(
                        shade.visibility(at_height(x, 0., 2.)),
                        (2.5_f64 - x).clamp(0., 1.)
                    );
                });
            }
        });
        let mut look =
            |x: f64, y: f64, z: f64| unsafe { sun_visibility(&raw mut map, at_height(x, y, z)) };
        assert_eq!(look(1.0, 0.0, 2.0), 1.0);
        assert_eq!(look(1.75, 0.0, 2.0), 0.75);
        assert_eq!(look(3.0, 0.0, 2.0), 0.0);
        assert_eq!(look(3.0, 9.0, 2.0), 1.0);
        assert_eq!(look(3.4999, 0.0, 3.4999), 0.0);
        assert_eq!(look(3.5, 0.0, 2.0), 1.0);
        assert_eq!(look(-50.0, 0.0, 2.0), 1.0);
        let mut empty = SunMap::default();
        unsafe {
            assert_eq!(sun_visibility(null_mut(), ZERO), 1.0);
            assert_eq!(sun_visibility(&raw mut empty, ZERO), 1.0);
        }
    }

    #[test]
    fn outlines_fill_narrow_gaps_and_skip_specks() {
        let square = vec![vec![(2.0, 2.0), (8.0, 2.0), (8.0, 5.0), (2.0, 5.0)]];
        let solid = [
            "..........",
            "..........",
            "..######..",
            "..######..",
            "..######..",
            "..........",
            "..........",
        ];
        assert_eq!(outlines(&solid), square);
        // The gap closes where shadow surrounds it, and stays open at its ends.
        let mut split = solid;
        for row in &mut split[2..5] {
            *row = "..##.###..";
        }
        let (grid, heights) = cells(&split);
        let map = HeightMap {
            sun: OVERHEAD,
            grid,
            heights: &heights,
        };
        let mask = map.mask().unwrap();
        let closed = [2, 3, 4].map(|y| mask[y * grid.width + 4] & SOLID != 0);
        assert_eq!(closed, [false, true, false]);
        assert_eq!(outlines(&split).len(), 1);
        assert!(outlines(&[".....", ".....", "..#..", ".....", "....."]).is_empty());
        assert!(outlines(&["....", "....", "....", "...."]).is_empty());
    }

    #[test]
    fn broken_or_oversized_outlines_are_rejected() {
        let mut ring = Vec::new();
        assert!(trace_ring(&mut [1, 0, 0, 0], grid(2, 2), 0, &mut ring).is_none());
        assert!(trace_ring(&mut [8, 0, 0, 0], grid(2, 2), 0, &mut ring).is_none());

        // Separate squares of four corners each, one too many to save.
        let across = 65;
        let g = grid(across * 6 + 2, across * 6 + 2);
        let mut heights = vec![f32::MIN; g.cells()];
        for i in 0..g.cells() {
            let (x, y) = (i % g.width, i / g.width);
            if (2..4).contains(&(x % 6)) && (2..4).contains(&(y % 6)) {
                heights[i] = 10.0;
            }
        }
        let map = HeightMap {
            sun: OVERHEAD,
            grid: g,
            heights: &heights,
        };
        assert!(across * across * 4 > POINT_LIMIT);
        assert!(map.outlines().is_none());
    }

    #[test]
    fn simplifying_keeps_corners_in_order() {
        let mut ring: Vec<V> = [
            (0.0, 0.0),
            (5.0, 0.1),
            (10.0, 0.0),
            (10.0, 10.0),
            (5.0, 9.9),
            (0.0, 10.0),
            (0.1, 5.0),
        ]
        .map(|(x, y)| v(x, y))
        .to_vec();
        simplify_loop(&mut ring, 0.8);
        let corners: Vec<_> = ring.iter().map(|q| (q.x, q.y)).collect();
        assert_eq!(
            corners,
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
        );

        let mut same = vec![v(3.0, 3.0); 6];
        simplify_loop(&mut same, 0.8);
        assert_eq!(same.len(), 2);
    }

    #[test]
    fn revision_ignores_parts_without_shadows() {
        let mut drawing = json::Owned::empty_object();
        drawing.edit().set_number(c"walls", 1.);
        assert_eq!(shadow_stamp(drawing.view()), 0);
        drawing.edit().ensure_object(c"sunShadows");
        assert_eq!(shadow_stamp(drawing.view()), 0);
        drawing
            .edit()
            .field(c"sunShadows")
            .replace(c"noon", json::Owned::empty_array());
        let before = shadow_stamp(drawing.view());
        assert_ne!(before, 0);
        for key in SHADOWLESS.into_iter().skip(1) {
            drawing.edit().set_number(key, 2.);
        }
        assert_eq!(shadow_stamp(drawing.view()), before);
        drawing.edit().set_number(c"walls", 2.);
        assert_ne!(shadow_stamp(drawing.view()), before);
    }

    #[test]
    fn replacing_a_shadow_keeps_its_place_and_key() {
        let mut drawing = json::Owned::from_bytes(br#"{"sunShadows":{"noon":[]}}"#).unwrap();
        let old = drawing.view().property(c"sunShadows.noon").as_ptr();
        assert!(!old.is_null());
        let square = [v(0., 0.), v(4., 0.), v(4., 4.)];
        let change = ShadowChange {
            key: c"noon".to_owned(),
            rings: Some(vec![square.to_vec(), square.to_vec()]),
        };
        let mut remaining = 5;
        assert!(!change.within(&mut remaining));
        assert_eq!(remaining, 5);
        remaining = 6;
        assert!(change.within(&mut remaining));
        assert_eq!(remaining, 0);
        assert_eq!(change.apply(drawing.edit()), 2);
        let row = drawing.view().property(c"sunShadows.noon");
        assert_eq!(row.as_ptr(), old);
        assert_eq!(row.key(), Some(c"noon"));
        assert_eq!(row.at(1).at(2).num(c"y"), 4.);
    }

    #[test]
    fn empty_projection_and_removal_are_distinct() {
        let mut drawing = json::Owned::empty_object();
        let change = |rings| ShadowChange {
            key: c"a".to_owned(),
            rings,
        };
        change(None).apply(drawing.edit());
        assert!(!drawing.view().has(c"sunShadows"));
        change(Some(vec![])).apply(drawing.edit());
        assert_eq!(drawing.view().property(c"sunShadows.a").kind(), ARRAY);
        change(None).apply(drawing.edit());
        assert!(!drawing.view().field(c"sunShadows").has(c"a"));
    }

    /// Everything a map holds, for exact comparison.
    fn contents(map: &ShadowMap) -> (Option<[f64; 3]>, [usize; 2], &[f32]) {
        let grid = map.grid;
        (
            grid.map(|g| [g.origin.x, g.origin.y, g.cell]),
            grid.map_or([0, 0], |g| [g.width, g.height]),
            &map.heights,
        )
    }

    thread_local! {
        static PASS: std::cell::Cell<*mut Scene> = const { std::cell::Cell::new(null_mut()) };
        static PASSES: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    }

    const TABLE: [[V3; 3]; 2] = [
        [
            V3 {
                x: 0.,
                y: 10.,
                z: 0.,
            },
            V3 {
                x: 20.,
                y: 10.,
                z: 0.,
            },
            V3 {
                x: 20.,
                y: 10.,
                z: 30.,
            },
        ],
        [
            V3 {
                x: 20.,
                y: 10.,
                z: 30.,
            },
            V3 {
                x: 0.,
                y: 10.,
                z: 30.,
            },
            V3 {
                x: 0.,
                y: 10.,
                z: 0.,
            },
        ],
    ];

    /// A table top under a much larger pane.
    unsafe extern "C" fn draw_table(s: *mut Scene) {
        PASS.set(s);
        PASSES.set(PASSES.get() + 1);
        for [a, b, c] in TABLE {
            ((*s).triangle).emit((*s).user, a, b, c, 7);
            let far = |q| times(q, 50.);
            ((*s).glass).emit((*s).user, far(a), far(b), far(c), 7);
        }
        PASS.set(null_mut());
    }

    /// The casters of `draw_table`, or of any other test scene.
    fn casters(draw: DrawScene) -> Casters<'static> {
        // SAFETY: there are no trees, and the test scenes read none.
        unsafe {
            Casters::bind(
                Library::default(),
                PlanRef::empty(),
                PlanRef::empty(),
                false,
                draw,
            )
        }
    }

    #[test]
    fn maps_measure_then_draw_the_solid_faces() {
        PASSES.set(0);
        let map = ShadowMap::cast(OVERHEAD, &casters(draw_table), true);
        assert_eq!(PASSES.get(), 2);
        // Two-inch cells with a margin of two. The pane adds nothing.
        let (origin, size, heights) = contents(&map);
        assert_eq!((origin, size), (Some([-4., -4., 2.]), [14, 19]));
        assert_eq!(heights.iter().filter(|&&h| h == 10.).count(), 10 * 15);
        let shade = map.shade();
        assert_eq!(shade.visibility(at_height(10., 0., 15.)), 0.);
        assert_eq!(shade.visibility(at_height(10., 10., 15.)), 1.);
        assert_eq!(shade.visibility(at_height(40., 0., 15.)), 1.);
    }

    #[test]
    fn nested_passes_keep_their_own_visitor() {
        let table = casters(draw_table);
        let mut faces = Vec::new();
        let mut nested = Vec::new();
        table.each(|face| {
            let outer = PASS.get();
            table.each(|inner| nested.push(inner[0].x));
            PASS.set(outer);
            faces.push(face[0].x);
        });
        assert_eq!(faces, [0., 20.]);
        assert_eq!(nested, [0., 20., 0., 20.]);
        // Only the copy made for a pass ever pointed to a visitor.
        assert!(table.scene.triangle.is_null() && table.scene.user.is_null());
    }

    #[test]
    fn faces_sent_to_a_running_visitor_are_left_out() {
        let mut faces = 0;
        casters(draw_table).each(|[a, b, c]| {
            faces += 1;
            let s = PASS.get();
            // SAFETY: the pass that is calling this visitor owns the scene.
            unsafe { (*s).triangle.emit((*s).user, a, b, c, 7) };
        });
        assert_eq!(faces, 2);
    }

    #[test]
    fn empty_scenes_and_low_suns_have_no_map() {
        unsafe extern "C" fn nothing(_: *mut Scene) {}
        let map = ShadowMap::cast(OVERHEAD, &casters(nothing), false);
        assert!(map.view().is_none() && map.heights.is_empty());
        assert_eq!(map.shade().visibility(ZERO), 1.);
        for (degrees, scene, plan) in [(0.5, false, false), (2., true, false), (4., true, true)] {
            let high = f64::to_radians(degrees);
            let sun = |plan_only| {
                let direction = at_height(high.cos(), high.sin(), 0.);
                sun_over(PlanRef::empty(), direction, plan_only).is_some()
            };
            assert_eq!([sun(false), sun(true)], [scene, plan]);
        }
    }

    #[test]
    fn native_maps_match_the_owned_map() {
        let mut house = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L1","elevation":0,"height":96}],"walls":[
            {"id":"a","levelId":"L1","a":{"x":0,"y":0},"b":{"x":240,"y":0},"thickness":6,"height":96},
            {"id":"b","levelId":"L1","a":{"x":240,"y":0},"b":{"x":240,"y":120},"thickness":6,"height":96}]}"#,
        )
        .unwrap();
        let mut camera =
            json::Owned::from_bytes(br#"{"view":"camera","position":{"x":50,"y":60,"z":70}}"#)
                .unwrap();
        let sun = at_height(0.36, 0.8, -0.48);
        for plan_only in [true, false] {
            let mut native = SunMap::default();
            let made = unsafe {
                sun_map(
                    house.as_mut_ptr(),
                    camera.as_mut_ptr(),
                    sun,
                    plan_only,
                    &mut native,
                )
            };
            let owned = unsafe { build_shadow_map(house.view(), camera.view(), sun, plan_only) };
            let view = unsafe { HeightMap::from_raw(&native) }.unwrap();
            assert!(made && view.heights.iter().any(|&h| h > 90.));
            let copy = ShadowMap {
                sun: view.sun,
                grid: Some(view.grid),
                heights: view.heights.to_vec(),
            };
            assert!(contents(&copy) == contents(&owned));
            let shade = owned.shade();
            for i in 0..200 {
                let p = at_height(f64::from(i * 3 - 150), f64::from(i % 5 * 20), 40.);
                assert_eq!(shade.visibility(p), unsafe {
                    sun_visibility(&raw mut native, p)
                });
            }
            unsafe { sun_map_drop(&raw mut native) };
            assert!(native.height_map.is_null() && native.width == 0);
        }
        // Nothing is written for a sun below the horizon.
        let mut native = SunMap::default();
        let down = at_height(0., -1., 0.);
        assert!(!unsafe { sun_map(house.as_mut_ptr(), null_mut(), down, true, &mut native) });
        assert!(native.height_map.is_null());
    }

    #[test]
    fn malformed_maps_are_ignored() {
        let mut heights = [10f32; 16];
        let valid = SunMap {
            cell: 1.0,
            width: 4,
            height: 4,
            height_map: heights.as_mut_ptr(),
            ..Default::default()
        };
        let look = |mut map: SunMap| unsafe { sun_visibility(&raw mut map, at_height(2., 0., 2.)) };
        assert_eq!(look(valid), 0.);
        for (width, height) in [
            (0, 4),
            (4, 0),
            (-4, 4),
            (4, -4),
            (-4, -4),
            (4_000_001, 1),
            (2001, 2000),
            (i32::MAX, i32::MAX),
            (i32::MIN, i32::MIN),
        ] {
            assert_eq!(
                look(SunMap {
                    width,
                    height,
                    ..valid
                }),
                1.
            );
        }
        for cell in [0., -1., f64::NAN, f64::INFINITY] {
            let map = SunMap { cell, ..valid };
            assert!(unsafe { HeightMap::from_raw(&map) }.is_none());
            assert_eq!(look(map), 1.);
        }
        let height_map = heights.as_mut_ptr().cast::<u8>().wrapping_add(1).cast();
        assert_eq!(
            look(SunMap {
                height_map,
                ..valid
            }),
            1.
        );
        for count in [0, 15, 17] {
            let map = ShadowMap {
                sun: OVERHEAD,
                grid: Some(grid(4, 4)),
                heights: vec![10.; count],
            };
            assert!(map.view().is_none());
            assert_eq!(map.shade().visibility(at_height(2., 0., 2.)), 1.);
        }
    }

    #[test]
    fn only_outlines_that_follow_the_drawing_are_outdated() {
        let drawing = json::Owned::from_bytes(
            br#"{"sunShadows":{"a":[],"b":[]},"walls":[],"sunAngles":[
            {"id":"a","alwaysUpdate":true},{"id":"b"},{"id":"c","alwaysUpdate":true}]}"#,
        )
        .unwrap();
        let now = shadow_stamp(drawing.view());
        assert_ne!(now, 0);
        for (before, keys) in [(0, vec![]), (now, vec![]), (now ^ 1, vec![c"a"])] {
            let (stamp, sources) = outdated_shadows(drawing.view(), before);
            assert_eq!(stamp, now);
            let found: Vec<_> = sources.iter().map(ShadowSource::key).collect();
            assert_eq!(found, keys);
        }
        let (stamp, sources) = outdated_shadows(PlanRef::empty(), 5);
        assert!(stamp == 0 && sources.is_empty());
    }
}
