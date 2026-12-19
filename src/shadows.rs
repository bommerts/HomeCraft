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
    /// # Safety
    /// `m` must be a map whose `height_map` is null or holds
    /// `width * height` heights, unchanged for `'a`.
    unsafe fn from_raw(m: &'a SunMap) -> Option<Self> {
        if m.height_map.is_null() {
            return None;
        }
        let grid = Grid {
            origin: m.origin,
            cell: m.cell,
            width: usize::try_from(m.width).ok()?,
            height: usize::try_from(m.height).ok()?,
        };
        let len = grid.width.checked_mul(grid.height)?;
        if len == 0
            || len > CELL_LIMIT as usize
            || !grid.cell.is_finite()
            || grid.cell <= 0.
            || !m.height_map.is_aligned()
        {
            return None;
        }
        Some(HeightMap {
            sun: Sun {
                offset: m.offset,
                grade: m.grade,
            },
            grid,
            heights: core::slice::from_raw_parts(m.height_map, len),
        })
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

unsafe extern "C" fn send_face<F: FnMut([V3; 3])>(data: *mut c_void, a: V3, b: V3, c: V3, _: u32) {
    // SAFETY: `each_face` pairs this callback with an exclusive `F`.
    (*data.cast::<F>())([a, b, c]);
}

/// Build the view and pass each solid face to `visit`.
///
/// # Safety
/// The scene and camera must be valid for `build_view`.
unsafe fn each_face<F: FnMut([V3; 3])>(scene: &mut Scene, camera: *mut Json, mut visit: F) {
    scene.triangle = Triangle::new(send_face::<F>);
    scene.user = (&raw mut visit).cast();
    build_view(scene, camera);
    scene.triangle = Triangle::default();
    scene.user = null_mut();
}

/// Rust consumers own the storage while sampling a map or tracing its outline.
#[derive(Default)]
pub(crate) struct ShadowMap {
    sun: Sun,
    grid: Option<Grid>,
    heights: Vec<f32>,
}

impl ShadowMap {
    fn view(&self) -> Option<HeightMap<'_>> {
        Some(HeightMap {
            sun: self.sun,
            grid: self.grid?,
            heights: &self.heights,
        })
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

/// # Safety
/// The drawing and camera (if present) must remain live for both scene visits.
pub(crate) unsafe fn build_shadow_map(
    p: *mut Json,
    camera: *mut Json,
    direction: V3,
    plan_only: bool,
) -> ShadowMap {
    let lowest = if plan_only { 3.0 } else { 1.0 };
    if direction.y <= sin((lowest * std::f64::consts::PI) / 180.0) {
        return ShadowMap::default();
    }
    let sun = Sun {
        offset: v(direction.x / direction.y, direction.z / direction.y),
        grade: grade_height(p),
    };
    let view = PlanRef::from_raw(camera);
    let mut scene = Scene {
        lib: scene_library(),
        plan: p,
        ceilings: !plan_only && view.is(c"view", c"camera"),
        glass: Triangle::new(ignore_glass),
        skip_terrain: true,
        ..Default::default()
    };
    if !view.field(c"position").is_null() {
        scene.camera = camera_xz(camera, c"position".as_ptr().cast_mut());
        scene.camera_known = true;
    }
    let mut bounds = Bounds::default();
    each_face(&mut scene, camera, |face| {
        for q in sun.project_face(face).into_iter().flatten() {
            grow(&mut bounds, q);
        }
    });
    if !bounds.valid {
        return ShadowMap {
            sun,
            ..Default::default()
        };
    }
    let grid = Grid::covering(&bounds, plan_only);
    let mut heights = vec![f32::MIN; grid.cells()];
    each_face(&mut scene, camera, |face| {
        draw_face(sun, grid, &mut heights, face)
    });
    ShadowMap {
        sun,
        grid: Some(grid),
        heights,
    }
}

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
    let result = unsafe { build_shadow_map(p, camera, direction, plan_only) }.into_native();
    unsafe {
        out.write(result);
    }
    !result.height_map.is_null()
}

/// # Safety
/// `m` must be a map from `sun_map` or an empty one.
#[no_mangle]
pub unsafe extern "C" fn sun_map_drop(m: *mut SunMap) {
    free((*m).height_map.cast());
    m.write(SunMap::default());
}

/// Workers share only a read-only slice and values fixed for the frame.
/// An absent height map still produces full visibility for the alpha channel.
pub(crate) struct SunShade<'a> {
    map: Option<HeightMap<'a>>,
    scale: f64,
    bias: f64,
}

impl<'a> SunShade<'a> {
    /// # Safety
    /// The height buffer must be absent or initialized for the map dimensions
    /// and remain allocated and unchanged for the whole borrow.
    pub(crate) unsafe fn new(source: &'a SunMap) -> Self {
        Self::from_map(unsafe { HeightMap::from_raw(source) })
    }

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
    m.as_ref()
        .map_or(1.0, |source| SunShade::new(source).visibility(point))
}

/// # Safety
/// The caller owns the result.
unsafe fn ring_list(rings: &[Vec<V>]) -> *mut Json {
    let list = node(ARRAY);
    for ring in rings {
        let points = push(list, node(ARRAY));
        for &q in ring {
            push(points, point(q));
        }
    }
    list
}

/// # Safety
/// The plan must be live, and the angle live or null.
#[no_mangle]
pub unsafe extern "C" fn shadow_loops(p: *mut Json, angle: *mut Json) -> *mut Json {
    let site = PlanRef::from_raw(p).settings();
    let direction = sun_vector(
        solar_position(site, PlanRef::from_raw(angle)),
        site.num(c"northAngle"),
    );
    let map = build_shadow_map(p, null_mut(), direction, true);
    let Some(view) = map.view() else {
        return node(ARRAY);
    };
    let rings = view.outlines();
    rings.map_or(null_mut(), |rings| ring_list(&rings))
}

/// # Safety
/// The plan must be live and editable, and the angle live or null.
#[no_mangle]
pub unsafe extern "C" fn shadow_set(p: *mut Json, angle: *mut Json, enabled: bool) -> i32 {
    if PlanRef::from_raw(angle).id().is_empty() {
        return -1;
    }
    if !enabled {
        unset(get(p, c"sunShadows".as_ptr().cast_mut()), id(angle));
        return 0;
    }
    let loops = shadow_loops(p, angle);
    if loops.is_null() {
        return -1;
    }
    let shadows = ensure(p, c"sunShadows".as_ptr().cast_mut(), OBJECT);
    let previous = get(shadows, id(angle));
    if previous.is_null() {
        return count(put(shadows, id(angle), loops));
    }
    replace_contents(&mut *previous, &mut *loops);
    drop(loops);
    count(previous)
}

/// Swap everything except the keys, so pointers to `target` stay valid.
fn replace_contents(target: &mut Json, source: &mut Json) {
    core::mem::swap(target, source);
    core::mem::swap(&mut target.key, &mut source.key);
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

/// # Safety
/// The plan must be null or live.
#[no_mangle]
pub unsafe extern "C" fn shadow_revision(p: *mut Json) -> u64 {
    if PlanRef::from_raw(p).field(c"sunShadows").count() == 0 {
        return 0;
    }
    (0..count(p))
        .map(|i| at(p, i))
        .filter(|&o| {
            let key = PlanRef::from_raw(o).key();
            !key.is_some_and(|key| SHADOWLESS.contains(&key))
        })
        .fold(0, |hash, o| json_stamp(hash, o))
}

/// # Safety
/// The document must be live, with an editable plan.
#[no_mangle]
pub unsafe extern "C" fn update_shadows(d: *mut Document) {
    let p = (*d).plan;
    let stamp = shadow_revision(p);
    let before = (*d).shadow_stamp;
    if stamp != 0 && before != 0 && stamp != before {
        let angles = get(p, c"sunAngles".as_ptr().cast_mut());
        let shadows = get(p, c"sunShadows".as_ptr().cast_mut());
        for i in 0..count(angles) {
            let angle = at(angles, i);
            let automatic = PlanRef::from_raw(angle).flag(c"alwaysUpdate");
            if automatic && !get(shadows, id(angle)).is_null() {
                shadow_set(p, angle, true);
            }
        }
    }
    (*d).shadow_stamp = stamp;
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
        let shared = unsafe { SunShade::new(&map) };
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
        unsafe {
            let name = |s: &CStr| s.as_ptr().cast_mut();
            let plan = node(OBJECT);
            setnum(plan, name(c"walls"), 1.0);
            assert_eq!(shadow_revision(plan), 0);
            let shadows = put(plan, name(c"sunShadows"), node(OBJECT));
            assert_eq!(shadow_revision(plan), 0);
            put(shadows, name(c"noon"), node(ARRAY));
            let before = shadow_revision(plan);
            assert_ne!(before, 0);
            for key in SHADOWLESS.into_iter().skip(1) {
                setnum(plan, name(key), 2.0);
            }
            assert_eq!(shadow_revision(plan), before);
            setnum(plan, name(c"walls"), 2.0);
            assert_ne!(shadow_revision(plan), before);
            drop(plan);
        }
    }

    #[test]
    fn replacing_a_shadow_keeps_its_place_and_key() {
        unsafe {
            let name = c"noon".as_ptr().cast_mut();
            let shadows = node(OBJECT);
            let old = put(shadows, name, node(ARRAY));
            let square = [v(0.0, 0.0), v(4.0, 0.0), v(4.0, 4.0)];
            let new = ring_list(&[square.to_vec(), square.to_vec()]);
            replace_contents(&mut *old, &mut *new);
            assert!((*new).key.is_null());
            assert_eq!(count(new), 0);
            drop(new);
            assert_eq!(get(shadows, name), old);
            assert_eq!(count(old), 2);
            assert_eq!(num(at(at(old, 1), 2), c"y".as_ptr().cast_mut()), 4.0);
            drop(shadows);
        }
    }
}
