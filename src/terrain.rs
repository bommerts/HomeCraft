//! The ground surface: survey interpolation, landforms, graded paths, the
//! building pad and the triangles drawn from them.
//!
//! Plans and scenes arrive as raw pointers through the C interface. Each entry
//! point copies the outlines it needs, and the solver works on owned buffers.
use crate::*;
use std::ffi::{CStr, CString};
use std::{cell::Cell, cmp::Ordering, rc::Rc};

const MAX_SAMPLES: usize = 320;
const DENSE_SAMPLES: usize = 6000;
const COORDINATE_LIMIT: f64 = 10000000.0;
const OUTLINE_LIMIT: usize = 8192;
const TRIANGLE_LIMIT: usize = 1500000;
const BAND_SAMPLE_LIMIT: i32 = 1048576;
const ORIGIN: V = V { x: 0.0, y: 0.0 };
const NO_BOUNDS: Bounds = Bounds {
    lo: ORIGIN,
    hi: ORIGIN,
    valid: false,
};

/// A graded road profile. The survey owns a vector in drawing order.
#[derive(Clone)]
struct TerrainBand {
    id: CString,
    points: Vec<V>,
    ds: f64,
    /// One more height than there are steps of `ds`.
    z: Vec<f64>,
}

#[derive(Copy, Clone)]
struct Sample {
    p: V,
    z: f64,
    t: f64,
}

/// Order numbers without separating the two zeros.
pub(crate) fn ascending(a: f64, b: f64) -> Ordering {
    (a + 0.0).total_cmp(&(b + 0.0))
}

fn nearest(p: V, a: V, b: V) -> V {
    closest(p, a, b)
}

fn extend(b: &mut Bounds, p: V) {
    crate::geometry::grow(b, p)
}

fn bounds_of(points: &[V]) -> Bounds {
    let mut b = NO_BOUNDS;
    for &p in points {
        extend(&mut b, p);
    }
    b
}

fn ring_label(ring: &[V]) -> V {
    crate::geometry::label_point(ring, outline_area(ring))
}

pub(crate) fn outline_points(ring: PlanRef<'_>) -> Vec<V> {
    ring.children().map(PlanRef::xy).collect()
}

fn outlines(rings: PlanRef<'_>) -> Vec<Vec<V>> {
    rings.children().map(outline_points).collect()
}

/// `in_outline` for points that have already been read from the plan.
fn in_ring(ring: &[V], q: V) -> bool {
    (3..=OUTLINE_LIMIT).contains(&ring.len()) && touches_ring(ring.iter().copied(), q)
}

pub(crate) fn first_site_floor(plan: PlanRef<'_>) -> PlanRef<'_> {
    let levels = plan.field(c"levels");
    levels
        .children()
        .find(|level| level.is(c"kind", c"floor"))
        .unwrap_or_else(|| levels.at(0))
}

#[no_mangle]
pub unsafe extern "C" fn site_floor(p: *mut Json) -> *mut Json {
    first_site_floor(unsafe { PlanRef::from_raw(p) })
        .as_ptr()
        .cast_mut()
}

fn building_bounds(plan: PlanRef<'_>, homes: &[Vec<V>]) -> Bounds {
    let mut b = NO_BOUNDS;
    for &p in homes.iter().flatten() {
        extend(&mut b, p);
    }
    if !b.valid {
        let floor = first_site_floor(plan);
        for wall in plan
            .field(c"walls")
            .children()
            .filter(|w| w.is(c"levelId", floor.id()))
        {
            extend(&mut b, wall.point(c"a"));
            extend(&mut b, wall.point(c"b"));
        }
    }
    b
}

pub(crate) fn site_home_bounds(library: PlanRef<'_>, plan: PlanRef<'_>) -> Bounds {
    building_bounds(plan, &building_footprints(library, plan))
}

/// # Safety
/// The drawing and scene catalog are readable for this query.
#[no_mangle]
pub unsafe extern "C" fn site_building_bounds(p: *mut Json) -> Bounds {
    let (library, plan) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    site_home_bounds(library, plan)
}

/// Enlarge small sites to a useful size and align them to whole feet.
fn align_perimeter(b: Bounds) -> Bounds {
    let center = mul(add(b.lo, b.hi), 0.5);
    let mut size = sub(b.hi, b.lo);
    let (width, height) = if size.x >= size.y {
        (1200.0, 600.0)
    } else {
        (600.0, 1200.0)
    };
    size.x = ceil(fmax(size.x, width) / 12.0) * 12.0;
    size.y = ceil(fmax(size.y, height) / 12.0) * 12.0;
    let mut lo = sub(center, mul(size, 0.5));
    lo = v(
        floor(lo.x / 12.0 + 0.5) * 12.0,
        floor(lo.y / 12.0 + 0.5) * 12.0,
    );
    if b.valid {
        if lo.x > b.lo.x {
            lo.x -= 12.0;
        }
        if lo.y > b.lo.y {
            lo.y -= 12.0;
        }
        if lo.x + size.x < b.hi.x {
            size.x += 12.0;
        }
        if lo.y + size.y < b.hi.y {
            size.y += 12.0;
        }
    }
    Bounds {
        lo,
        hi: add(lo, size),
        valid: true,
    }
}

fn auto_perimeter(plan: PlanRef<'_>, mut b: Bounds) -> Bounds {
    if b.valid {
        b.lo = sub(b.lo, v(300., 300.));
        b.hi = add(b.hi, v(300., 300.));
    }
    for set in [c"paved", c"fences", c"propertyLines", c"terrainWalls"] {
        for item in plan.field(set).children() {
            let margin = 60.
                + if item.is(c"shape", c"line") {
                    item.num(c"width") * 0.5
                } else {
                    0.
                };
            let delta = v(margin, margin);
            for point in item.field(c"pts").children() {
                extend(&mut b, sub(point.xy(), delta));
                extend(&mut b, add(point.xy(), delta));
            }
        }
    }
    align_perimeter(b)
}

fn perimeter_bounds(plan: PlanRef<'_>, building: impl FnOnce() -> Bounds) -> Bounds {
    let terrain = plan.field(c"terrain");
    if terrain.kind() != OBJECT {
        return NO_BOUNDS;
    }
    let outline = terrain.field(c"perimeter");
    if outline.count() < 3 {
        return auto_perimeter(plan, building());
    }
    let mut b = NO_BOUNDS;
    for p in outline.children() {
        extend(&mut b, p.xy());
    }
    b
}

pub(crate) fn site_extent(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    include_cleared: bool,
) -> Bounds {
    if !include_cleared && plan.field(c"terrain").flag(c"cleared") {
        return NO_BOUNDS;
    }
    perimeter_bounds(plan, || site_home_bounds(library, plan))
}

/// # Safety
/// The drawing and scene catalog are readable during the query.
#[no_mangle]
pub unsafe extern "C" fn site_bounds(p: *mut Json) -> Bounds {
    unsafe {
        site_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            false,
        )
    }
}

/// # Safety
/// The drawing and scene catalog are readable during the query.
#[no_mangle]
pub unsafe extern "C" fn site_perimeter_bounds(p: *mut Json) -> Bounds {
    unsafe {
        site_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            true,
        )
    }
}

pub(crate) fn box_ring(b: Bounds) -> json::Owned {
    owned_ring([b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)])
}

pub(crate) fn fit_boundary(library: PlanRef<'_>, mut plan: PlanEdit<'_>) -> bool {
    let per = plan.view().field(c"terrain").field(c"perimeter");
    if per.count() < 3 {
        return false;
    }
    let b = building_bounds(plan.view(), &building_footprints(library, plan.view()));
    if !b.valid {
        return false;
    }
    let perimeter = outline_points(per);
    let outside = [b.lo, b.hi, v(b.lo.x, b.hi.y), v(b.hi.x, b.lo.y)]
        .into_iter()
        .any(|corner| !in_ring(&perimeter, corner) && ring_distance(&perimeter, corner) > 0.0001);
    if outside {
        let mut grown = auto_perimeter(PlanRef::empty(), b);
        for q in perimeter {
            extend(&mut grown, q);
        }
        plan.field(c"terrain")
            .replace(c"perimeter", box_ring(grown));
    }
    outside
}

/// # Safety
/// The plan is editable and separate from the scene catalog.
#[no_mangle]
pub unsafe extern "C" fn fit_terrain(p: *mut Json) -> bool {
    unsafe {
        fit_boundary(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
        )
    }
}

fn basis(d: V) -> f64 {
    let r2 = dot(d, d);
    if r2 > 1e-20 {
        0.5 * r2 * log(r2)
    } else {
        0.0
    }
}

/// Solve a square system in place by elimination with partial pivoting. `a`
/// holds one row of `b.len()` coefficients for each equation.
fn solve(a: &mut [f64], b: &mut [f64]) -> bool {
    let n = b.len();
    for k in 0..n {
        let mut pivot = k;
        for j in k + 1..n {
            if fabs(a[j * n + k]) > fabs(a[pivot * n + k]) {
                pivot = j;
            }
        }
        if fabs(a[pivot * n + k]) < 1e-12 {
            return false;
        }
        let (solved, rest) = a.split_at_mut((k + 1) * n);
        let lead = &mut solved[k * n + k..];
        if pivot != k {
            let row = (pivot - k - 1) * n;
            lead.swap_with_slice(&mut rest[row + k..row + n]);
            b.swap(pivot, k);
        }
        let known = b[k];
        for (row, value) in rest.chunks_exact_mut(n).zip(&mut b[k + 1..]) {
            let coeff = row[k] / lead[0];
            for (x, y) in row[k..].iter_mut().zip(&*lead) {
                *x -= coeff * *y;
            }
            *value -= coeff * known;
        }
    }
    for k in (0..n).rev() {
        let row = &a[k * n..(k + 1) * n];
        let mut x = b[k];
        for j in k + 1..n {
            x -= row[j] * b[j];
        }
        b[k] = x / row[k];
    }
    true
}

/// How a fitted survey is evaluated between its samples.
enum Fit {
    /// Samples on a single survey line interpolate along that line.
    Line(V),
    /// Thin-plate weights, followed by the three plane coefficients.
    Spline(Vec<f64>),
    /// Inverse distance, when the spline has no solution.
    Distance,
}

struct Surface {
    sample: Vec<Sample>,
    center: V,
    scale: f64,
    fit: Fit,
}

impl Surface {
    fn new() -> Self {
        Self {
            sample: Vec::new(),
            center: ORIGIN,
            scale: 1.0,
            fit: Fit::Distance,
        }
    }

    fn add(&mut self, p: V, z: f64) {
        if self.sample.len() >= MAX_SAMPLES
            || fabs(p.x) > COORDINATE_LIMIT
            || fabs(p.y) > COORDINATE_LIMIT
            || fabs(z) > COORDINATE_LIMIT
        {
            return;
        }
        self.sample.push(Sample { p, z, t: 0.0 });
    }

    /// Normalize the horizontal coordinates before solving the thin-plate
    /// spline. Samples on a single survey line use linear interpolation along
    /// that line.
    fn solve(&mut self) {
        let n = self.sample.len();
        if n < 2 {
            return;
        }
        for s in &self.sample {
            self.center = add(self.center, mul(s.p, 1.0 / n as f64));
        }
        for s in &self.sample {
            let d = sub(s.p, self.center);
            self.scale = fmax(self.scale, fmax(fabs(d.x), fabs(d.y)));
        }
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for s in &mut self.sample {
            let q = mul(sub(s.p, self.center), 1.0 / self.scale);
            s.p = q;
            xx += q.x * q.x;
            xy += q.x * q.y;
            yy += q.y * q.y;
        }
        let mid = (xx + yy) / 2.0;
        let disc = hypot((xx - yy) / 2.0, xy);
        if n == 2 || mid - disc < 1e-06 * (mid + disc) {
            let axis = if fabs(xy) > 1e-12 {
                unit(v((mid + disc) - yy, xy))
            } else if yy > xx {
                v(0.0, 1.0)
            } else {
                v(1.0, 0.0)
            };
            for s in &mut self.sample {
                s.t = dot(s.p, axis);
            }
            self.sample.sort_by(|a, b| ascending(a.t, b.t));
            self.fit = Fit::Line(axis);
            return;
        }
        let m = n + 3;
        let mut matrix = vec![0.0; m * m];
        let mut weights = vec![0.0; m];
        for (i, s) in self.sample.iter().enumerate() {
            for (j, other) in self.sample.iter().enumerate() {
                matrix[i * m + j] = basis(sub(s.p, other.p));
            }
            matrix[i * m + i] += 1e-10;
            for (j, value) in [1.0, s.p.x, s.p.y].into_iter().enumerate() {
                matrix[i * m + n + j] = value;
                matrix[(n + j) * m + i] = value;
            }
            weights[i] = s.z;
        }
        if solve(&mut matrix, &mut weights) {
            self.fit = Fit::Spline(weights);
        }
    }

    fn value(&self, p: V) -> f64 {
        let (first, last) = match self.sample.as_slice() {
            [] => return 0.0,
            [only] => return only.z,
            [first, .., last] => (first, last),
        };
        let q = mul(sub(p, self.center), 1.0 / self.scale);
        match &self.fit {
            Fit::Line(axis) => {
                let t = dot(q, *axis);
                if t <= first.t {
                    return first.z;
                }
                for pair in self.sample.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if t <= b.t {
                        return a.z + ((b.z - a.z) * (t - a.t)) / fmax(1e-12, b.t - a.t);
                    }
                }
                last.z
            }
            Fit::Spline(weights) => {
                let (weights, plane) = weights.split_at(self.sample.len());
                let mut z = plane[0] + plane[1] * q.x + plane[2] * q.y;
                for (s, w) in self.sample.iter().zip(weights) {
                    z += w * basis(sub(q, s.p));
                }
                z
            }
            Fit::Distance => {
                let (mut z, mut den) = (0.0, 0.0);
                for s in &self.sample {
                    let d = sub(q, s.p);
                    let k = 1.0 / fmax(1e-15, dot(d, d));
                    z += k * s.z;
                    den += k;
                }
                z / den
            }
        }
    }
}

/// Cut the corners of a path three times, or until it has enough points.
fn round_corners(mut a: Vec<V>, closed: bool) -> Vec<V> {
    for _ in 0..3 {
        if a.len() > 2048 {
            break;
        }
        let n = a.len();
        let mut b = Vec::with_capacity(2 * n);
        if !closed {
            b.extend(a.first());
        }
        for j in 0..if closed { n } else { n.saturating_sub(1) } {
            let p = a[j];
            let q = a[(j + 1) % n];
            b.push(add(mul(p, 0.75), mul(q, 0.25)));
            b.push(add(mul(p, 0.25), mul(q, 0.75)));
        }
        if !closed {
            b.extend(a.last());
        }
        a = b;
    }
    a
}

/// Smooth an outline without constructing a second JSON tree.
pub(crate) fn path_points(object: PlanRef<'_>, closed: bool) -> Vec<V> {
    let src = object.field(c"pts");
    if src.kind() != ARRAY {
        return Vec::new();
    }
    let points = outline_points(src);
    if object.flag(c"spline") && points.len() >= 3 {
        round_corners(points, closed)
    } else {
        points
    }
}

/// A stored path also preserves all attributes on the original end nodes.
pub(crate) fn terrain_path(object: PlanRef<'_>, closed: bool) -> json::Owned {
    let src = object.field(c"pts");
    if src.kind() != ARRAY {
        return json::Owned::empty_array();
    }
    if !object.flag(c"spline") || src.count() < 3 {
        return src.duplicate().unwrap_or_else(json::Owned::empty_array);
    }
    let line = path_points(object, closed);
    if closed {
        return owned_ring(line);
    }
    let mut path = json::Owned::empty_array();
    let mut rows = path.edit();
    if let Some(start) = src.at(0).duplicate() {
        rows.append_owned(start);
    }
    for &p in &line[1..line.len() - 1] {
        rows.append_owned(owned_point(p));
    }
    if let Some(end) = src.at(src.count() - 1).duplicate() {
        rows.append_owned(end);
    }
    path
}

/// # Safety
/// The source is readable and the caller owns the resulting path.
#[no_mangle]
pub unsafe extern "C" fn site_path(o: *mut Json, closed: bool) -> *mut Json {
    terrain_path(unsafe { PlanRef::from_raw(o) }, closed).into_raw()
}

// These walk a path of `n` points through a lookup, so plan nodes can be
// measured in place and the solver can use slices.

pub(crate) fn path_length(n: usize, closed: bool, point_at: impl Fn(usize) -> V) -> f64 {
    let mut s = 0.0;
    for i in 1..n + usize::from(closed) {
        s += dist(point_at(i - 1), point_at(i % n));
    }
    s
}

/// The point at distance `s` and the direction of travel there.
pub(crate) fn path_at(n: usize, closed: bool, mut s: f64, point_at: impl Fn(usize) -> V) -> (V, V) {
    let end = n + usize::from(closed);
    for i in 1..end {
        let a = point_at(i - 1);
        let d = sub(point_at(i % n), a);
        let len = length(d);
        if s <= len || i + 1 == end {
            let u = unit(d);
            return (add(a, mul(u, clamp(s, 0.0, len))), u);
        }
        s -= len;
    }
    let start = if n != 0 { point_at(0) } else { ORIGIN };
    (start, v(1.0, 0.0))
}

pub(crate) struct PathProjection {
    pub(crate) distance: f64,
    pub(crate) along: f64,
    pub(crate) on: V,
    pub(crate) segment: Option<usize>,
}

fn project(
    n: usize,
    closed: bool,
    p: V,
    measure: bool,
    point_at: impl Fn(usize) -> V,
) -> PathProjection {
    let mut a = if n != 0 { point_at(0) } else { ORIGIN };
    let mut found = PathProjection {
        distance: f64::INFINITY,
        along: 0.0,
        on: a,
        segment: None,
    };
    let mut best = f64::INFINITY;
    let mut before = 0.0;
    for i in 1..n + usize::from(closed) {
        let b = point_at(i % n);
        let q = nearest(p, a, b);
        let delta = sub(p, q);
        let d = dot(delta, delta);
        if d < best {
            best = d;
            found.on = q;
            found.segment = Some(i - 1);
            if measure {
                found.along = before + dist(a, q);
            }
        }
        if measure {
            before += dist(a, b);
        }
        a = b;
    }
    found.distance = sqrt(best);
    found
}

fn line_length(line: &[V]) -> f64 {
    path_length(line.len(), false, |i| line[i])
}

fn ring_distance(ring: &[V], p: V) -> f64 {
    project(ring.len(), true, p, false, |i| ring[i]).distance
}

/// Borrow points either from a drawing or from a computed path.
/// Length, interpolation and projection all use the same closure rule.
#[derive(Clone, Copy)]
pub(crate) enum SitePath<'a> {
    Saved(PlanRef<'a>),
    Points(&'a [V]),
}

impl SitePath<'_> {
    fn len(self) -> usize {
        match self {
            Self::Saved(pts) => pts.count() as usize,
            Self::Points(pts) => pts.len(),
        }
    }
    fn point(self, i: usize) -> V {
        match self {
            Self::Saved(pts) => pts.at(i as i32).xy(),
            Self::Points(pts) => pts[i],
        }
    }
    pub(crate) fn length(self, closed: bool) -> f64 {
        path_length(self.len(), closed, |i| self.point(i))
    }
    pub(crate) fn at(self, closed: bool, s: f64) -> (V, V) {
        path_at(self.len(), closed, s, |i| self.point(i))
    }
    pub(crate) fn project(self, closed: bool, p: V, measure: bool) -> PathProjection {
        project(self.len(), closed, p, measure, |i| self.point(i))
    }
}

/// # Safety
/// The supplied points are null or readable during this call.
#[no_mangle]
pub unsafe extern "C" fn site_path_length(pts: *mut Json, closed: bool) -> f64 {
    SitePath::Saved(unsafe { PlanRef::from_raw(pts) }).length(closed)
}

/// # Safety
/// Points are readable and a non-null direction is writable.
#[no_mangle]
pub unsafe extern "C" fn site_path_at(pts: *mut Json, closed: bool, s: f64, dir: *mut V) -> V {
    let (p, u) = SitePath::Saved(unsafe { PlanRef::from_raw(pts) }).at(closed, s);
    if !dir.is_null() {
        unsafe { dir.write(u) }
    }
    p
}

/// # Safety
/// The points are readable and each optional output is writable for its
/// type. Finish reading the path before touching the outputs.
#[no_mangle]
pub unsafe extern "C" fn site_project(
    pts: *mut Json,
    closed: bool,
    p: V,
    s: *mut f64,
    on: *mut V,
    seg: *mut i32,
) -> f64 {
    let found = SitePath::Saved(unsafe { PlanRef::from_raw(pts) }).project(closed, p, !s.is_null());
    if !s.is_null() {
        unsafe { s.write(found.along) }
    }
    if !on.is_null() {
        unsafe { on.write(found.on) }
    }
    if !seg.is_null() {
        unsafe { seg.write(found.segment.map_or(-1, |i| i as i32)) }
    }
    found.distance
}

/// The layout of the elevation grid. Heights are stored separately, one row of
/// `stride` values at a time.
#[derive(Copy, Clone)]
pub(crate) struct TerrainGrid {
    pub(crate) lo: V,
    pub(crate) dx: f64,
    pub(crate) dy: f64,
    pub(crate) nx: usize,
    pub(crate) ny: usize,
}

impl TerrainGrid {
    pub(crate) fn read(field: &TerrainField) -> Option<Self> {
        let nx = usize::try_from(field.nx).ok()?;
        let ny = usize::try_from(field.ny).ok()?;
        let nodes = nx.checked_add(1)?.checked_mul(ny.checked_add(1)?)?;
        if nx == 0 || ny == 0 || nodes > isize::MAX as usize / size_of::<f64>() {
            return None;
        }
        Some(Self {
            lo: field.box_.lo,
            dx: field.dx,
            dy: field.dy,
            nx,
            ny,
        })
    }

    pub(crate) fn stride(&self) -> usize {
        self.nx + 1
    }

    pub(crate) fn nodes(&self) -> usize {
        self.stride() * (self.ny + 1)
    }

    pub(crate) fn point(&self, index: usize) -> V {
        add(
            self.lo,
            v(
                self.dx * (index % self.stride()) as f64,
                self.dy * (index / self.stride()) as f64,
            ),
        )
    }

    /// The node nearest to a point, which may lie outside the grid.
    fn index(&self, p: V) -> usize {
        let rel = sub(p, self.lo);
        let x = clamp(round(rel.x / self.dx), 0.0, self.nx as f64) as usize;
        let y = clamp(round(rel.y / self.dy), 0.0, self.ny as f64) as usize;
        x + self.stride() * y
    }

    fn value(&self, z: &[f64], p: V) -> f64 {
        let rel = sub(p, self.lo);
        let mut x = clamp(rel.x / self.dx, 0.0, self.nx as f64);
        let mut y = clamp(rel.y / self.dy, 0.0, self.ny as f64);
        let i = (x as usize).min(self.nx - 1);
        let j = (y as usize).min(self.ny - 1);
        let k = j * self.stride() + i;
        let (row, next) = (&z[k..k + 2], &z[k + self.stride()..][..2]);
        x -= i as f64;
        y -= j as f64;
        (row[0] * (1.0 - x) + row[1] * x) * (1.0 - y) + (next[0] * (1.0 - x) + next[1] * x) * y
    }
}

/// # Safety
/// A non-null height pointer addresses the row-major grid in this header.
/// Its allocation must remain readable throughout the returned borrow.
pub(crate) unsafe fn terrain_heights(field: &TerrainField) -> Option<(TerrainGrid, &[f64])> {
    let grid = TerrainGrid::read(field)?;
    if field.z.is_null() {
        return None;
    }
    // SAFETY: read checked the dimensions and byte length. The field
    // owns the indicated number of samples for the lifetime of this view.
    let heights = unsafe { std::slice::from_raw_parts(field.z, grid.nodes()) };
    Some((grid, heights))
}

fn smooth(x: f64) -> f64 {
    let x = clamp(x, 0., 1.);
    x * x * (3. - 2. * x)
}

/// Interpolate a profile with a height every ds along a path.
fn profile_height(z: &[f64], ds: f64, s: f64) -> f64 {
    let n = z.len() - 1;
    let t = clamp(s / ds, 0., n as f64);
    let k = (t as usize).min(n - 1);
    z[k] + (z[k + 1] - z[k]) * (t - k as f64)
}

/// Immutable survey data. A query does not borrow the mutable contour
/// cache or reference count in the native header.
#[derive(Clone, Copy)]
pub(crate) struct TerrainView<'a> {
    pub(crate) bounds: Bounds,
    pub(crate) grid: TerrainGrid,
    pub(crate) heights: &'a [f64],
    pub(crate) rings: PlanRef<'a>,
    pub(crate) perimeter: PlanRef<'a>,
    pub(crate) grade: f64,
    pub(crate) datum: f64,
    pub(crate) low: f64,
    pub(crate) high: f64,
    pub(crate) reference: V,
    bands: &'a [TerrainBand],
}

impl<'a> TerrainView<'a> {
    /// # Safety
    /// The field owns or borrows a valid grid and readable outlines.
    /// Its opaque bands are null or supplied by TerrainOwner. Keep the
    /// data alive and unchanged until all derived views have ended.
    pub(crate) unsafe fn read(field: &'a TerrainField) -> Option<Self> {
        let (grid, heights) = unsafe { terrain_heights(field) }?;
        let (rings, perimeter, bands) = unsafe {
            (
                PlanRef::from_raw(field.rings),
                PlanRef::from_raw(field.perimeter),
                field
                    .bands
                    .cast::<Vec<TerrainBand>>()
                    .as_ref()
                    .map_or(&[][..], Vec::as_slice),
            )
        };
        Some(Self {
            grid,
            heights,
            rings,
            perimeter,
            bands,
            bounds: field.box_,
            grade: field.grade,
            datum: field.datum,
            low: field.low,
            high: field.high,
            reference: field.reference,
        })
    }

    pub(crate) fn value(self, pos: V) -> f64 {
        self.grid.value(self.heights, pos)
    }
    pub(crate) fn site_height(self, pos: V) -> f64 {
        (self.value(pos) + self.grade) - self.datum
    }
    pub(crate) fn landscape(self, mut pos: V) -> f64 {
        if self.perimeter.count() >= 3 && !inside_ring(self.perimeter, pos) {
            let found = SitePath::Saved(self.perimeter).project(true, pos, false);
            if found.distance > 1e-7 {
                pos = add(found.on, mul(sub(found.on, pos), 0.5 / found.distance));
            }
        }
        self.site_height(pos) - 0.6
    }

    pub(crate) fn paving(self, line: Option<&CStr>, raise: f64, pos: V) -> f64 {
        // The most recently graded path wins when IDs are repeated.
        if let Some(b) =
            line.and_then(|name| self.bands.iter().rev().find(|b| b.id.as_c_str() == name))
        {
            let station = SitePath::Points(&b.points).project(false, pos, true).along;
            let z = profile_height(&b.z, b.ds, station);
            return (self.grade + z) - self.datum - 0.6 + raise;
        }
        self.landscape(pos) + raise
    }

    pub(crate) fn bottom(self, terrain: PlanRef<'_>) -> f64 {
        (self.low + self.grade) - self.datum - 0.6 - terrain.number(c"skirt", 24.) - 1.
    }

    pub(crate) fn inside(self, pos: V) -> bool {
        within_rings(self.rings, pos)
    }
}

fn within_rings(rings: PlanRef<'_>, pos: V) -> bool {
    rings
        .children()
        .fold(false, |hit, ring| hit ^ inside_ring(ring, pos))
}

pub(crate) fn paved_surface(
    field: Option<TerrainView<'_>>,
    item: PlanRef<'_>,
    pos: V,
    grade: f64,
) -> f64 {
    let raise = item.number(c"raise", 1.);
    let line = item.is(c"shape", c"line").then(|| item.id());
    field.map_or(grade - 0.6 + raise, |ground| {
        ground.paving(line, raise, pos)
    })
}

/// # Safety
/// A non-null field satisfies TerrainView::read for this query.
#[no_mangle]
pub unsafe extern "C" fn terrain_value(f: *mut TerrainField, pos: V) -> f64 {
    unsafe { f.as_ref().and_then(|h| TerrainView::read(h)) }.map_or(0., |g| g.value(pos))
}

/// # Safety
/// A non-null field satisfies TerrainView::read for this query.
#[no_mangle]
pub unsafe extern "C" fn site_height(f: *mut TerrainField, pos: V, fallback: f64) -> f64 {
    unsafe { f.as_ref().and_then(|h| TerrainView::read(h)) }
        .map_or(fallback, |g| g.site_height(pos))
}

/// # Safety
/// A non-null field satisfies TerrainView::read for this query.
#[no_mangle]
pub unsafe extern "C" fn landscape_height(f: *mut TerrainField, pos: V, grade: f64) -> f64 {
    unsafe { f.as_ref().and_then(|h| TerrainView::read(h)) }
        .map_or(grade - 0.6, |g| g.landscape(pos))
}

/// # Safety
/// Non-null inputs are a readable field and terrain settings.
#[no_mangle]
pub unsafe extern "C" fn terrain_bottom(f: *mut TerrainField, t: *mut Json) -> f64 {
    unsafe { f.as_ref().and_then(|h| TerrainView::read(h)) }
        .map_or(0., |g| g.bottom(unsafe { PlanRef::from_raw(t) }))
}

/// # Safety
/// A non-null field satisfies TerrainView::read and the paving is readable.
#[no_mangle]
pub unsafe extern "C" fn paving_height(
    field: *mut TerrainField,
    paved: *mut Json,
    pos: V,
    grade: f64,
) -> f64 {
    let (ground, item) = unsafe {
        (
            field.as_ref().and_then(|h| TerrainView::read(h)),
            PlanRef::from_raw(paved),
        )
    };
    paved_surface(ground, item, pos, grade)
}

/// # Safety
/// A non-null field supplies a readable collection of terrain rings.
#[no_mangle]
pub unsafe extern "C" fn terrain_inside(f: *mut TerrainField, pos: V) -> bool {
    let Some(field) = (unsafe { f.as_ref() }) else {
        return false;
    };
    within_rings(unsafe { PlanRef::from_raw(field.rings) }, pos)
}

/// The first field is the native ABI record. Cell allows the cache and
/// diagnostic reference count to change without borrowing the survey data.
/// The allocation stays at one address for every native and Rust owner.
#[repr(C)]
struct TerrainStorage {
    header: Cell<TerrainField>,
    grid: TerrainGrid,
    heights: Box<[f64]>,
    perimeter: json::Owned,
    rings: json::Owned,
    bands: Vec<TerrainBand>,
}

impl Drop for TerrainStorage {
    fn drop(&mut self) {
        // SAFETY: the field owns this cache slot. Visitors hold their
        // own references and do not borrow this header.
        unsafe { free_contours(self.header.get().contours) }
    }
}

/// One reference on the field's thread. Native callers release returned
/// references with terrain_free. Rust callers simply drop the owner.
pub(crate) struct TerrainOwner(Rc<TerrainStorage>);

impl TerrainOwner {
    pub(crate) fn compute(library: PlanRef<'_>, plan: PlanRef<'_>) -> Option<Self> {
        compute_ground(library, plan).map(Self::new)
    }

    fn new(model: GroundModel) -> Self {
        let GroundModel {
            mut header,
            perimeter,
            heights,
            rings,
            bands,
        } = model;
        let grid = TerrainGrid::read(&header).expect("computed grid within the survey limit");
        assert_eq!(heights.len(), grid.nodes());
        let heights = heights.into_boxed_slice();
        header.z = null_mut();
        header.perimeter = perimeter.as_ptr().cast_mut();
        header.rings = rings.as_ptr().cast_mut();
        header.bands = null_mut();
        header.contours = null_mut();
        header.refs = 1;
        let storage = Rc::new(TerrainStorage {
            header: Cell::new(header),
            grid,
            heights,
            perimeter,
            rings,
            bands,
        });
        header.z = storage.heights.as_ptr().cast_mut();
        if !storage.bands.is_empty() {
            header.bands = std::ptr::from_ref(&storage.bands).cast_mut().cast();
        }
        storage.header.set(header);
        Self(storage)
    }

    pub(crate) fn view(&self) -> TerrainView<'_> {
        let field = self.0.header.get();
        TerrainView {
            grid: self.0.grid,
            heights: &self.0.heights,
            bands: &self.0.bands,
            perimeter: self.0.perimeter.view(),
            rings: self.0.rings.view(),
            bounds: field.box_,
            grade: field.grade,
            datum: field.datum,
            low: field.low,
            high: field.high,
            reference: field.reference,
        }
    }

    pub(crate) fn retain(&self) -> Option<Self> {
        let refs = i32::try_from(Rc::strong_count(&self.0))
            .ok()?
            .checked_add(1)?;
        let held = Self(Rc::clone(&self.0));
        self.0.header.set(TerrainField {
            refs,
            ..self.0.header.get()
        });
        Some(held)
    }

    fn independent(&self) -> Self {
        // Build a new record so no pointer to an editor cache, survey
        // point, saved outline or profile crosses to the render worker.
        Self::new(GroundModel {
            header: self.0.header.get(),
            heights: self.0.heights.to_vec(),
            perimeter: self
                .0
                .perimeter
                .view()
                .duplicate()
                .expect("owned perimeter"),
            rings: self.0.rings.view().duplicate().expect("owned rings"),
            bands: self.0.bands.clone(),
        })
    }

    /// A borrowed native record. The recipient cannot release this reference.
    pub(crate) fn as_ptr(&self) -> *mut TerrainField {
        self.0.header.as_ptr()
    }

    pub(crate) fn into_raw(self) -> *mut TerrainField {
        // Transfer one strong reference to the ABI. Dropping self below
        // leaves exactly the count held before the transfer.
        Rc::into_raw(Rc::clone(&self.0)).cast_mut().cast()
    }
}

impl Drop for TerrainOwner {
    fn drop(&mut self) {
        // Only the Rust count governs lifetime. Mirror it in the native
        // record for callers that inspect how many references remain.
        let refs = (Rc::strong_count(&self.0) - 1) as i32;
        self.0.header.set(TerrainField {
            refs,
            ..self.0.header.get()
        });
    }
}

/// Only an independent, uniquely held terrain can enter a render job.
pub(crate) struct RenderTerrain(TerrainOwner);

impl RenderTerrain {
    /// # Safety
    /// Capture on the editor thread from its current, live plan.
    pub(crate) unsafe fn capture(plan: *mut Json) -> Option<Self> {
        let field = unsafe { acquire_terrain(PlanRef::from_raw(plan)) }?;
        Some(Self(if Rc::strong_count(&field.0) == 1 {
            field
        } else {
            field.independent()
        }))
    }

    pub(crate) fn as_ptr(&self) -> *mut TerrainField {
        self.0.as_ptr()
    }
}

/// # Safety
/// Release one owned reference from terrain_compute or terrain_field,
/// on its owning thread. Stack grid descriptors and borrowed pointers
/// do not own references.
#[no_mangle]
pub unsafe extern "C" fn terrain_free(field: *mut TerrainField) {
    if !field.is_null() {
        // SAFETY: into_raw transferred one Rc at this address. Storage
        // is repr(C) with the transparent native Cell at offset zero.
        let storage = unsafe { Rc::from_raw(field.cast::<TerrainStorage>()) };
        std::mem::drop(TerrainOwner(storage));
    }
}

/// Readings in the same one-inch cell contribute equally. The first location
/// is retained even when several repeated survey lines cross.
fn merge_samples(samples: &mut Vec<Sample>) {
    let n = samples.len();
    if n < 2 {
        return;
    }
    // Each slot holds one more than the index of a kept sample.
    let mut table = vec![0usize; (2 * n).next_power_of_two().max(8)];
    let mask = table.len() - 1;
    let mut used = 0;
    for i in 0..n {
        let item = samples[i];
        let p = item.p;
        if !(p.x + p.y + item.z).is_finite()
            || fabs(p.x) > COORDINATE_LIMIT
            || fabs(p.y) > COORDINATE_LIMIT
        {
            continue;
        }
        let (x, y) = (floor(p.x + 0.5), floor(p.y + 0.5));
        let hash =
            (x as i32 as u32).wrapping_mul(73856093) ^ (y as i32 as u32).wrapping_mul(19349663);
        let mut k = hash as usize & mask;
        loop {
            if table[k] == 0 {
                samples[used] = Sample { t: 1.0, ..item };
                used += 1;
                table[k] = used;
                break;
            }
            let s = &mut samples[table[k] - 1];
            if floor(s.p.x + 0.5) == x && floor(s.p.y + 0.5) == y {
                s.t += 1.0;
                s.z += (item.z - s.z) / s.t;
                break;
            }
            k = (k + 1) & mask;
        }
    }
    samples.truncate(used);
}

/// Places up to `cap` samples along the contour lines, `spacing` apart.
struct LineSampler {
    sample: Vec<Sample>,
    cap: usize,
    spacing: f64,
}

impl LineSampler {
    fn push(&mut self, p: V, z: f64) {
        if self.sample.len() < self.cap {
            self.sample.push(Sample { p, z, t: 0.0 });
        }
    }

    fn trace(&mut self, pts: &[V], closed: bool, z: f64) {
        let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else {
            return;
        };
        self.push(first, z);
        let mut d = self.spacing;
        for j in 1..pts.len() + usize::from(closed) {
            let a = pts[j - 1];
            let delta = sub(pts[j % pts.len()], a);
            let len = length(delta);
            if len < 1e-06 {
                continue;
            }
            while d < len - 1e-06 && self.sample.len() < self.cap {
                self.push(add(a, mul(delta, d / len)), z);
                d += self.spacing;
            }
            d -= len;
        }
        if !closed {
            self.push(last, z);
        }
    }
}

/// Survey samples are capped separately for smooth and linear interpolation.
/// Subsample the entire survey when either budget is exceeded.
fn collect_samples(t: PlanRef<'_>, max: usize) -> Vec<Sample> {
    let points = t.field(c"points");
    let lines = t.field(c"lines");
    let total = points.count() as usize;
    let mut point_limit = max;
    if lines.count() != 0 {
        point_limit -= (max / 4).min((lines.count() as usize * 2).max(8));
    }
    let used = total.min(point_limit);
    let mut samples = Vec::with_capacity(used);
    for i in 0..used {
        let index = if used == total {
            i
        } else {
            round(((total as f64 - 1.0) * i as f64) / (used - 1) as f64) as usize
        };
        let obj = points.at(index as i32);
        let p = obj.point(c"p");
        let z = obj.num(c"z");
        if fabs(p.x) <= COORDINATE_LIMIT
            && fabs(p.y) <= COORDINATE_LIMIT
            && fabs(z) <= COORDINATE_LIMIT
        {
            samples.push(Sample { p, z, t: 0.0 });
        }
    }
    let room = max - samples.len();
    if room != 0 && lines.count() != 0 {
        // Read each line twice. Holding every smoothed line could take far
        // more memory than the samples do.
        let mut length = 0.0;
        for o in lines.children() {
            let closed = o.flag(c"closed");
            let line = path_points(o, closed);
            length += path_length(line.len(), closed, |i| line[i]);
        }
        let mut sampler = LineSampler {
            sample: Vec::new(),
            cap: 2 * max + 2 * lines.count() as usize + 16,
            spacing: fmax(24.0, length / fmax(8.0, room as f64)),
        };
        for o in lines.children() {
            if sampler.sample.len() >= sampler.cap {
                break;
            }
            let closed = o.flag(c"closed");
            sampler.trace(&path_points(o, closed), closed, o.num(c"z"));
        }
        let m = sampler.sample.len();
        let kept = room.min(m);
        samples.extend((0..kept).map(|i| sampler.sample[i * m / kept]));
    }
    merge_samples(&mut samples);
    samples
}

/// Three sample indices and their circumscribed circle.
#[derive(Copy, Clone)]
struct SurveyTriangle {
    i: [usize; 3],
    c: V,
    r2: f64,
}

/// An edge between two samples. The lower index comes first.
type Pair = [usize; 2];

impl SurveyTriangle {
    fn new(pts: &[V], i: usize, j: usize, k: usize) -> Option<Self> {
        let a = pts[i];
        let b = sub(pts[j], a);
        let c = sub(pts[k], a);
        let twice = 2.0 * cross(b, c);
        if fabs(twice) < 1e-10 {
            return None;
        }
        let delta = mul(
            sub(mul(perp(b), dot(c, c)), mul(perp(c), dot(b, b))),
            1.0 / twice,
        );
        Some(Self {
            i: [i, j, k],
            c: add(a, delta),
            r2: dot(delta, delta),
        })
    }

    fn edges(&self) -> [Pair; 3] {
        let [a, b, c] = self.i;
        [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)])
    }
}

/// Keep the edges on the outside of a group of triangles, which appear an odd
/// number of times.
fn unique_edges(edges: &mut Vec<Pair>) {
    if edges.len() > 3 {
        edges.sort_unstable();
    }
    let mut kept = 0;
    let mut i = 0;
    while i < edges.len() {
        let edge = edges[i];
        let same = edges[i..].iter().take_while(|&&e| e == edge).count();
        if same % 2 != 0 {
            edges[kept] = edge;
            kept += 1;
        }
        i += same;
    }
    edges.truncate(kept);
}

/// Connect the samples into Delaunay triangles. Some triangles also use the
/// three outer corners, which are numbered after the samples.
fn triangulate(samples: &[Sample]) -> Option<Vec<SurveyTriangle>> {
    let n = samples.len();
    let mut pts: Vec<V> = samples.iter().map(|s| s.p).collect();
    let b = bounds_of(&pts);
    let mid = mul(add(b.lo, b.hi), 0.5);
    let span = sub(b.hi, b.lo);
    let r = 30.0 * fmax(1.0, fmax(span.x, span.y));
    pts.extend([v(-r, -r), v(r, -r), v(0.0, r)].map(|q| add(mid, q)));
    let cap = n * 3 + 16;
    let mut tris = vec![SurveyTriangle::new(&pts, n, n + 1, n + 2)?];
    let mut edges: Vec<Pair> = Vec::new();
    for i in 0..n {
        edges.clear();
        tris.retain(|t| {
            let delta = sub(pts[i], t.c);
            let replaced = dot(delta, delta) < t.r2 * (1.0 + 1e-12);
            if replaced {
                edges.extend(t.edges());
            }
            !replaced
        });
        unique_edges(&mut edges);
        for &[a, b] in &edges {
            if tris.len() >= cap {
                return None;
            }
            tris.extend(SurveyTriangle::new(&pts, a, b, i));
        }
    }
    Some(tris)
}

/// Rasterize each Delaunay triangle directly into the elevation grid. Outside
/// the survey hull, interpolate the closest boundary edge. A region limits the
/// change to the nodes that carry its number.
fn linear_grid(
    grid: &TerrainGrid,
    heights: &mut [f64],
    samples: &[Sample],
    fraction: f64,
    region: Option<(&[u32], u32)>,
) {
    let n = samples.len();
    if n < 3 {
        return;
    }
    let Some(tris) = triangulate(samples) else {
        return;
    };
    let stride = grid.stride();
    let mut linear = vec![f64::NAN; grid.nodes()];
    let mut edges: Vec<Pair> = Vec::new();
    for t in tris.iter().filter(|t| t.i.iter().all(|&i| i < n)) {
        edges.extend(t.edges());
        let [u, w, q] = t.i.map(|i| samples[i]);
        let b = bounds_of(&[u.p, w.p, q.p]);
        let lo = grid.index(b.lo);
        let hi = grid.index(b.hi);
        let ab = sub(w.p, u.p);
        let ac = sub(q.p, u.p);
        let det = cross(ab, ac);
        for y in lo / stride..=hi / stride {
            for x in lo % stride..=hi % stride {
                let index = y * stride + x;
                let d = sub(grid.point(index), u.p);
                let s = cross(d, ac) / det;
                let h = cross(ab, d) / det;
                if s >= -1e-09 && h >= -1e-09 && s + h <= 1.0 + 1e-09 {
                    linear[index] = u.z + (w.z - u.z) * s + (q.z - u.z) * h;
                }
            }
        }
    }
    unique_edges(&mut edges);
    if edges.is_empty() {
        return;
    }
    for (i, (height, mut z)) in heights.iter_mut().zip(linear).enumerate() {
        if region.is_some_and(|(region, target)| region[i] != target) {
            continue;
        }
        if !z.is_finite() {
            let p = grid.point(i);
            let mut best = f64::INFINITY;
            for &[a, c] in &edges {
                let (a, c) = (samples[a], samples[c]);
                let d = sub(c.p, a.p);
                let t = clamp(dot(sub(p, a.p), d) / fmax(1e-12, dot(d, d)), 0.0, 1.0);
                let delta = sub(add(a.p, mul(d, t)), p);
                let distance = dot(delta, delta);
                if distance < best {
                    best = distance;
                    z = a.z + t * (c.z - a.z);
                }
            }
        }
        if z.is_finite() {
            *height += fraction * (z - *height);
        }
    }
}

/// Mark the grid edges that a break line crosses: bit 0 between a node and the
/// next one in its row, bit 1 between a node and the one in the next row.
fn cut_edges(grid: &TerrainGrid, pts: &[V], cuts: &mut [u8]) {
    let stride = grid.stride();
    let cell = |p: V| {
        let rel = sub(p, grid.lo);
        v(rel.x / grid.dx, rel.y / grid.dy)
    };
    for pair in pts.windows(2) {
        let mut a = cell(pair[0]);
        let mut b = cell(pair[1]);
        for (bit, nx, ny) in [(1, grid.nx, grid.ny), (2, grid.ny, grid.nx)] {
            if fabs(a.y - b.y) > 1e-09 {
                let row = |y: f64| clamp(ceil(y), 0.0, (ny + 1) as f64) as usize;
                for j in row(fmin(a.y, b.y))..row(fmax(a.y, b.y)) {
                    let t = (j as f64 - a.y) / (b.y - a.y);
                    let x = a.x + (b.x - a.x) * t;
                    if x < 0.0 || x >= nx as f64 {
                        continue;
                    }
                    let x = x as usize;
                    let index = if bit == 1 {
                        j * stride + x
                    } else {
                        x * stride + j
                    };
                    cuts[index] |= bit;
                }
            }
            a = v(a.y, a.x);
            b = v(b.y, b.x);
        }
    }
}

/// Number the areas that the cuts separate, starting from one.
fn flood_regions(grid: &TerrainGrid, cuts: &[u8]) -> (Vec<u32>, u32) {
    let stride = grid.stride();
    let mut region = vec![0u32; grid.nodes()];
    let mut queue = Vec::new();
    let mut groups = 0;
    for j in 0..region.len() {
        if region[j] != 0 {
            continue;
        }
        groups += 1;
        region[j] = groups;
        queue.clear();
        queue.push(j);
        let mut k = 0;
        while k < queue.len() {
            let q = queue[k];
            k += 1;
            let x = q % stride;
            let open = [
                (x < grid.nx && cuts[q] & 1 == 0).then_some(q + 1),
                (q / stride < grid.ny && cuts[q] & 2 == 0).then_some(q + stride),
                (x > 0 && cuts[q - 1] & 1 == 0).then(|| q - 1),
                (q >= stride && cuts[q - stride] & 2 == 0).then(|| q - stride),
            ];
            for next in open.into_iter().flatten() {
                if region[next] == 0 {
                    region[next] = groups;
                    queue.push(next);
                }
            }
        }
    }
    (region, groups)
}

/// Positive on one side of a line, negative on the other.
fn sample_side(line: &[V], q: V) -> f64 {
    let found = project(line.len(), false, q, false, |i| line[i]);
    found
        .segment
        .map_or(0.0, |i| cross(sub(line[i + 1], line[i]), sub(q, found.on)))
}

/// Fit each area between the break lines from the samples inside it.
fn split_regions(
    grid: &TerrainGrid,
    heights: &mut [f64],
    (region, groups): (&[u32], u32),
    samples: &[Sample],
    dense: &[Sample],
    fraction: f64,
) {
    let mut by_region: Vec<Option<usize>> = vec![None; groups as usize + 1];
    let mut local: Vec<Surface> = Vec::new();
    for s in samples {
        let slot = &mut by_region[region[grid.index(s.p)] as usize];
        let k = *slot.get_or_insert_with(|| {
            local.push(Surface::new());
            local.len() - 1
        });
        local[k].add(s.p, s.z);
    }
    for surface in &mut local {
        surface.solve();
    }
    for (i, height) in heights.iter_mut().enumerate() {
        if let Some(k) = by_region[region[i] as usize] {
            *height = local[k].value(grid.point(i));
        }
    }
    if dense.is_empty() {
        return;
    }
    let mut chosen = Vec::new();
    for k in 1..=groups {
        if by_region[k as usize].is_none() {
            continue;
        }
        chosen.clear();
        chosen.extend(dense.iter().filter(|s| region[grid.index(s.p)] == k));
        linear_grid(grid, heights, &chosen, fraction, Some((region, k)));
    }
}

/// Step the surface across a break line that ends inside its area. Each side
/// uses its own samples and blends out toward the ends of the line.
fn step_across(
    grid: &TerrainGrid,
    heights: &mut [f64],
    line: &[V],
    len: f64,
    samples: &[Sample],
    dense: &[Sample],
    fraction: f64,
) {
    const NEITHER: u32 = u32::MAX;
    let mut local = [Surface::new(), Surface::new()];
    for s in samples {
        let sign = sample_side(line, s.p);
        if sign >= 0.0 {
            local[0].add(s.p, s.z);
        }
        if sign <= 0.0 {
            local[1].add(s.p, s.z);
        }
    }
    for surface in &mut local {
        surface.solve();
    }
    let reach = fmax(120.0, len * 0.5);
    let blend = clamp(len / 4.0, 12.0, 120.0);
    let total = heights.len();
    let mut graded = vec![0.0; total];
    let mut sides = vec![NEITHER; total];
    let mut weights = vec![0.0; total];
    let extent = bounds_of(line);
    let mut used = [false; 2];
    for i in 0..total {
        let q = grid.point(i);
        if q.x < extent.lo.x - reach
            || q.y < extent.lo.y - reach
            || q.x > extent.hi.x + reach
            || q.y > extent.hi.y + reach
        {
            continue;
        }
        let found = project(line.len(), false, q, true, |i| line[i]);
        let (d, s) = (found.distance, found.along);
        let Some(seg) = found.segment else {
            continue;
        };
        if d >= reach || s <= 0.0 || s >= len {
            continue;
        }
        let w = smooth(fmin(s, len - s) / blend) * (1.0 - smooth((2.0 * d) / reach - 1.0));
        let right = cross(sub(line[seg + 1], line[seg]), sub(q, found.on)) < 0.0;
        let side = usize::from(right);
        if !local[side].sample.is_empty() {
            sides[i] = side as u32;
            used[side] = true;
            weights[i] = w;
            graded[i] = local[side].value(q);
        }
    }
    if !dense.is_empty() {
        let mut chosen = Vec::new();
        for side in 0..2 {
            if !used[side] {
                continue;
            }
            chosen.clear();
            chosen.extend(dense.iter().filter(|s| {
                let sign = sample_side(line, s.p);
                if side != 0 {
                    sign <= 0.0
                } else {
                    sign >= 0.0
                }
            }));
            let region = Some((sides.as_slice(), side as u32));
            linear_grid(grid, &mut graded, &chosen, fraction, region);
        }
    }
    for (i, height) in heights.iter_mut().enumerate() {
        if sides[i] != NEITHER {
            *height += weights[i] * (graded[i] - *height);
        }
    }
}

fn break_field(
    grid: &TerrainGrid,
    heights: &mut [f64],
    breaks: &[Vec<V>],
    samples: &[Sample],
    dense: &[Sample],
    fraction: f64,
) {
    if breaks.is_empty() || samples.len() < 2 {
        return;
    }
    let mut cuts = vec![0u8; grid.nodes()];
    for line in breaks {
        cut_edges(grid, line, &mut cuts);
    }
    let (region, groups) = flood_regions(grid, &cuts);
    if groups > 1 {
        let areas = (region.as_slice(), groups);
        split_regions(grid, heights, areas, samples, dense, fraction);
    }
    for line in breaks.iter().take(64) {
        let len = line_length(line);
        if len < 1.0 {
            continue;
        }
        let (mid, dir) = path_at(line.len(), false, len * 0.5, |i| line[i]);
        let off = mul(perp(dir), 1.5 * fmax(grid.dx, grid.dy));
        // A line that separates two areas has already been handled.
        if region[grid.index(add(mid, off))] == region[grid.index(sub(mid, off))] {
            step_across(grid, heights, line, len, samples, dense, fraction);
        }
    }
}

fn break_lines(p: PlanRef<'_>, t: PlanRef<'_>) -> Vec<Vec<V>> {
    let mut breaks = Vec::new();
    let sets = [
        (t.field(c"breaks"), false),
        (p.field(c"terrainWalls"), true),
    ];
    for (set, walls) in sets {
        for o in set.children() {
            if (!walls || o.is(c"kind", c"retaining")) && o.field(c"pts").count() >= 2 {
                breaks.push(path_points(o, false));
            }
        }
    }
    breaks
}

fn survey_grid(grid: &TerrainGrid, p: PlanRef<'_>, t: PlanRef<'_>) -> Vec<f64> {
    let samples = collect_samples(t, MAX_SAMPLES);
    let mut surface = Surface::new();
    for s in &samples {
        surface.add(s.p, s.z);
    }
    surface.solve();
    let mut heights: Vec<f64> = (0..grid.nodes())
        .map(|i| surface.value(grid.point(i)))
        .collect();
    let smoothing = t.text(c"smoothing");
    let fraction = match smoothing.to_bytes() {
        b"linear" => 1.0,
        b"low" => 0.8,
        b"medium" => 0.5,
        _ => 0.0,
    };
    let mut dense = Vec::new();
    if fraction > 0.0 {
        dense = collect_samples(t, DENSE_SAMPLES);
        linear_grid(grid, &mut heights, &dense, fraction, None);
    }
    let breaks = break_lines(p, t);
    break_field(grid, &mut heights, &breaks, &samples, &dense, fraction);
    let lines = t.field(c"lines");
    for l in lines.children() {
        if !l.flag(c"closed") {
            continue;
        }
        let ring = path_points(l, true);
        let z = l.num(c"z");
        for (j, height) in heights.iter_mut().enumerate() {
            if in_ring(&ring, grid.point(j)) {
                *height = z;
            }
        }
    }
    heights
}

fn modifier_ring(o: PlanRef<'_>) -> Vec<V> {
    let r = o.num(c"r");
    if o.field(c"c").is_null() || r <= 0.0 {
        return path_points(o, true);
    }
    let center = o.point(c"c");
    (0..48)
        .map(|i| {
            let angle = (2.0 * 3.141592653589793 * i as f64) / 48.0;
            add(center, rotate(v(r, 0.0), angle))
        })
        .collect()
}

fn modifier(grid: &TerrainGrid, heights: &mut [f64], o: PlanRef<'_>) {
    let kind = o.text(c"kind").to_bytes();
    let flat = kind == b"flat";
    let hill = matches!(kind, b"hill" | b"valley");
    let radius = o.num(c"r");
    let circular = !o.field(c"c").is_null() && radius > 0.0;
    let mut center = o.point(c"c");
    let ring = modifier_ring(o);
    if ring.len() < 3 {
        return;
    }
    let b = bounds_of(&ring);
    let mut depth = radius;
    if !circular {
        center = ring_label(&ring);
        depth = ring_distance(&ring, center);
        let cell = mul(sub(b.hi, b.lo), 1.0 / 14.0);
        for i in 0..=14 {
            for j in 0..=14 {
                let pos = add(b.lo, v(i as f64 * cell.x, j as f64 * cell.y));
                if contains(&ring, pos) {
                    depth = fmax(depth, ring_distance(&ring, pos));
                }
            }
        }
    }
    if depth <= 1e-09 {
        return;
    }
    // How far each node lies inside the outline. Nodes outside are not positive.
    let inner: Vec<f64> = (0..heights.len())
        .map(|i| {
            let q = grid.point(i);
            if !(q.x >= b.lo.x && q.x <= b.hi.x && q.y >= b.lo.y && q.y <= b.hi.y) {
                0.0
            } else if circular {
                radius - dist(center, q)
            } else if in_ring(&ring, q) {
                ring_distance(&ring, q)
            } else {
                0.0
            }
        })
        .collect();
    let mut sum = 0.0;
    let mut n = 0;
    for (z, &d) in heights.iter().zip(&inner) {
        if d > 0.0 {
            sum += z;
            n += 1;
        }
    }
    let average = if n != 0 {
        sum / n as f64
    } else {
        grid.value(heights, center)
    };
    let level = o.number(c"elevation", average);
    let sign = if matches!(kind, b"valley" | b"lowered") {
        -1.0
    } else {
        1.0
    };
    let change = fabs(o.num(c"height")) * sign;
    let band = fmin(depth, fmax(18.0, depth * 0.35));
    for (height, d) in heights.iter_mut().zip(inner) {
        if d > 0.0 {
            let w = if hill {
                (1.0 - cos(3.141592653589793 * fmin(1.0, d / depth))) * 0.5
            } else {
                smooth(d / band)
            };
            *height += (if flat { level - *height } else { change }) * w;
        }
    }
}

/// Level the ground across a path. Returns the spacing and heights of its
/// smoothed profile.
fn grade_line(
    grid: &TerrainGrid,
    heights: &mut [f64],
    line: &[V],
    len: f64,
    half: f64,
    margin: f64,
) -> (f64, Vec<f64>) {
    let ideal = clamp(fmin(grid.dx, grid.dy) * 0.5, 6.0, 24.0);
    let n = clamp(ceil(len / ideal), 1.0, 8192.0) as usize;
    let ds = len / n as f64;
    let mut sum = 0.0;
    let mut prefix = Vec::with_capacity(n + 2);
    prefix.push(sum);
    for i in 0..=n {
        let (p, _) = path_at(line.len(), false, ds * i as f64, |i| line[i]);
        sum += grid.value(heights, p);
        prefix.push(sum);
    }
    let radius = clamp(round(half / ds), 1.0, n as f64) as usize;
    let profile: Vec<f64> = (0..=n)
        .map(|i| {
            let lo = i.saturating_sub(radius);
            let end = (i + radius).min(n) + 1;
            (prefix[end] - prefix[lo]) / (end - lo) as f64
        })
        .collect();
    let mut b = bounds_of(line);
    let buffer = v(half + margin, half + margin);
    b.lo = sub(b.lo, buffer);
    b.hi = add(b.hi, buffer);
    for (i, height) in heights.iter_mut().enumerate() {
        let q = grid.point(i);
        if q.x < b.lo.x || q.y < b.lo.y || q.x > b.hi.x || q.y > b.hi.y {
            continue;
        }
        let found = project(line.len(), false, q, true, |i| line[i]);
        if found.distance > half + margin {
            continue;
        }
        let target = profile_height(&profile, ds, found.along);
        *height += (target - *height) * (1.0 - smooth((found.distance - half) / margin));
    }
    (ds, profile)
}

fn grade_path(grid: &TerrainGrid, heights: &mut [f64], o: PlanRef<'_>) -> Option<TerrainBand> {
    let points = path_points(o, false);
    let len = line_length(&points);
    if len < 1.0 {
        return None;
    }
    let width = o.num(c"width");
    let shoulders = if o.flag(c"curb") { 0.0 } else { 6.0 };
    let half = (width + shoulders) * 0.5;
    let margin = clamp(width * 0.3, 18.0, 60.0);
    let (ds, z) = grade_line(grid, heights, &points, len, half, margin);
    Some(TerrainBand {
        id: o.id().to_owned(),
        points,
        ds,
        z,
    })
}

fn building_pad(
    f: &mut TerrainField,
    grid: &TerrainGrid,
    heights: &mut [f64],
    perimeter: &[V],
    t: PlanRef<'_>,
    homes: &[Vec<V>],
) {
    let mut total = 0.0;
    let mut samples = 0usize;
    for pts in homes {
        for (i, &a) in pts.iter().enumerate() {
            let b = pts[(i + 1) % pts.len()];
            let steps = clamp(ceil(dist(a, b) / 24.0), 1.0, 4096.0) as i32;
            for k in 0..steps {
                let q = add(a, mul(sub(b, a), k as f64 / steps as f64));
                total += grid.value(heights, q);
                samples += 1;
            }
        }
    }
    f.reference = mul(add(f.box_.lo, f.box_.hi), 0.5);
    if samples == 0 && perimeter.len() >= 3 {
        f.reference = ring_label(perimeter);
    }
    f.datum = if samples != 0 {
        total / samples as f64
    } else {
        grid.value(heights, f.reference)
    };
    let mode = t.text(c"elevationMode").to_bytes();
    if mode == b"reference" && !t.field(c"refPoint").field(c"x").is_null() {
        f.reference = t.point(c"refPoint");
        f.datum = grid.value(heights, f.reference);
    } else if mode == b"contour0" {
        f.datum = 0.0;
    } else if mode == b"pad" {
        f.datum = t.number(c"datum", f.datum);
    } else if samples != 0 {
        let mut best = f64::INFINITY;
        for &q in homes.iter().flatten() {
            let d = fabs(grid.value(heights, q) - f.datum);
            if d < best {
                best = d;
                f.reference = q;
            }
        }
    }
    if !t.option(c"pad", true) || homes.is_empty() {
        return;
    }
    let margin = t.number(c"padMargin", 60.0);
    for (i, height) in heights.iter_mut().enumerate() {
        let q = grid.point(i);
        let mut d = f64::INFINITY;
        for ring in homes {
            if in_ring(ring, q) {
                d = 0.0;
                break;
            }
            d = fmin(d, ring_distance(ring, q));
        }
        *height = f.datum + (*height - f.datum) * smooth((d - margin) / 96.0);
    }
}

/// The perimeter with the house, ponds and drawn holes cut out of it.
fn terrain_rings(
    perimeter: PlanRef<'_>,
    plan: PlanRef<'_>,
    t: PlanRef<'_>,
    homes: &[Vec<V>],
) -> json::Owned {
    let mut outer = json::Owned::empty_array();
    if let Some(ring) = perimeter.duplicate() {
        outer.edit().append_owned(ring);
    }
    let mut holes = json::Owned::empty_array();
    if t.option(c"clipBuilding", true) {
        for home in homes {
            holes.edit().append_owned(owned_ring(home.iter().copied()));
        }
    }
    for m in t
        .field(c"modifiers")
        .children()
        .filter(|m| m.is(c"kind", c"hole"))
    {
        holes.edit().append_owned(owned_ring(modifier_ring(m)));
    }
    for pond in plan
        .field(c"paved")
        .children()
        .filter(|o| o.is(c"kind", c"pond"))
    {
        holes
            .edit()
            .append_owned(owned_ring(path_points(pond, true)));
    }
    if holes.view().count() == 0 {
        return outer;
    }
    combine_shapes(outer.view(), holes.view(), SHAPE_DIFFERENCE).unwrap_or(outer)
}

/// The survey keeps its Rust owners until the native handoff.
struct GroundModel {
    header: TerrainField,
    heights: Vec<f64>,
    perimeter: json::Owned,
    rings: json::Owned,
    bands: Vec<TerrainBand>,
}

fn compute_ground(library: PlanRef<'_>, p: PlanRef<'_>) -> Option<GroundModel> {
    let t = p.field(c"terrain");
    if t.kind() != OBJECT || t.flag(c"cleared") {
        return None;
    }
    let footprints = building_footprints(library, p);
    let b = perimeter_bounds(p, || building_bounds(p, &footprints));
    let size = sub(b.hi, b.lo);
    if !b.valid || size.x < 1.0 || size.y < 1.0 || !(size.x + size.y).is_finite() {
        return None;
    }
    let target = match t.text(c"quality").to_bytes() {
        b"custom" => clamp(t.number(c"triangles", 32000.) * 0.5, 100.0, 62000.0),
        b"low" => 6000.0,
        b"high" => 36000.0,
        _ => 16000.0,
    };
    let step = fmax(
        fmax(6.0, fmax(size.x, size.y) / 250.0),
        sqrt((size.x * size.y) / target),
    );
    let nx = clamp(ceil(size.x / step - 1e-09), 1.0, 250.0) as usize;
    let ny = clamp(ceil(size.y / step - 1e-09), 1.0, 250.0) as usize;
    let margin = mul(sub(v(step * nx as f64, step * ny as f64), size), 0.5);
    let grid = TerrainGrid {
        lo: sub(b.lo, margin),
        dx: step,
        dy: step,
        nx,
        ny,
    };
    let mut grade = p
        .settings()
        .number(c"grade", p.field(c"foundation").number(c"grade", -12.));
    if matches!(
        t.text(c"elevationMode").to_bytes(),
        b"reference" | b"contour0"
    ) {
        grade = t.number(c"surfaceAt", grade);
    }
    let per = t.field(c"perimeter");
    let boundary = if per.count() >= 3 {
        per.duplicate()?
    } else {
        box_ring(b)
    };
    let mut f = TerrainField {
        box_: Bounds {
            lo: grid.lo,
            hi: add(b.hi, margin),
            valid: true,
        },
        nx: nx as i32,
        ny: ny as i32,
        dx: step,
        dy: step,
        datum: 0.0,
        grade,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
        z: null_mut(),
        rings: null_mut(),
        reference: ORIGIN,
        refs: 1,
        perimeter: null_mut(),
        contours: null_mut(),
        bands: null_mut(),
        band_samples: 0,
    };
    let perimeter = outline_points(boundary.view());
    let mut heights = survey_grid(&grid, p, t);
    // Level areas go last so that hills cannot disturb them.
    let mods = t.field(c"modifiers");
    for flat in [false, true] {
        for m in mods.children() {
            if !m.is(c"kind", c"hole") && m.is(c"kind", c"flat") == flat {
                modifier(&grid, &mut heights, m);
            }
        }
    }
    building_pad(&mut f, &grid, &mut heights, &perimeter, t, &footprints);
    let mut bands = Vec::new();
    for o in p.field(c"paved").children() {
        if !o.is(c"shape", c"line")
            || !matches!(o.text(c"kind").to_bytes(), b"driveway" | b"sidewalk")
        {
            continue;
        }
        if let Some(band) = grade_path(&grid, &mut heights, o) {
            let cost = band
                .z
                .len()
                .saturating_add(band.points.len().saturating_mul(2))
                .saturating_add(16);
            if cost <= (BAND_SAMPLE_LIMIT - f.band_samples) as usize {
                f.band_samples += cost as i32;
                bands.push(band);
            }
        }
    }
    let rings = terrain_rings(boundary.view(), p, t, &footprints);

    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, height) in heights.iter_mut().enumerate() {
        let z = clamp(*height, -COORDINATE_LIMIT, COORDINATE_LIMIT);
        *height = z;
        low = fmin(low, z);
        high = fmax(high, z);
        if in_ring(&perimeter, grid.point(i)) {
            f.low = fmin(f.low, z);
            f.high = fmax(f.high, z);
        }
    }
    if !f.low.is_finite() {
        f.low = low;
        f.high = high;
    }
    Some(GroundModel {
        header: f,
        perimeter: boundary,
        heights,
        rings,
        bands,
    })
}

/// # Safety
/// The drawing and scene catalog are readable. The caller releases
/// the returned field on this thread with terrain_free.
#[no_mangle]
pub unsafe extern "C" fn terrain_compute(p: *mut Json) -> *mut TerrainField {
    if !rendering_copy() && !editor_available() {
        return null_mut();
    }
    let (library, plan) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    TerrainOwner::compute(library, plan).map_or(null_mut(), TerrainOwner::into_raw)
}

/// Where an outline edge crosses the two sides of a strip.
#[derive(Copy, Clone)]
struct ScanEdge {
    x0: f64,
    x1: f64,
}

/// Keep the part of a polygon on one side of a vertical line.
fn slice_x(polygon: &[V], x: f64, right: bool, out: &mut Vec<V>) {
    out.clear();
    let keep = |p: V| if right { p.x >= x } else { p.x <= x };
    for (j, &a) in polygon.iter().enumerate() {
        let b = polygon[(j + 1) % polygon.len()];
        if keep(a) {
            out.push(a);
        }
        if keep(a) != keep(b) {
            out.push(v(x, a.y + ((x - a.x) * (b.y - a.y)) / (b.x - a.x)));
        }
    }
}

/// Divide outlines into triangles that stay within single grid cells. Without
/// a grid, the outlines are only divided into strips at their corners.
fn scan_triangles(grid: Option<&TerrainGrid>, rings: &[Vec<V>], mut emit: impl FnMut(V, V, V)) {
    let mut cuts: Vec<f64> = rings.iter().flatten().map(|q| q.y).collect();
    if cuts.len() < 3 {
        return;
    }
    if let Some(grid) = grid {
        let mut b = NO_BOUNDS;
        for &q in rings.iter().flatten() {
            extend(&mut b, q);
        }
        cuts.extend(
            (0..=grid.ny)
                .map(|i| grid.lo.y + i as f64 * grid.dy)
                .filter(|&y| y > b.lo.y && y < b.hi.y),
        );
    }
    cuts.sort_by(|a, b| ascending(*a, *b));
    let mut edges: Vec<ScanEdge> = Vec::new();
    let (mut tmp, mut out) = (Vec::with_capacity(10), Vec::with_capacity(10));
    let mut emitted = 0;
    for strip in cuts.windows(2) {
        if emitted >= TRIANGLE_LIMIT {
            break;
        }
        let (y0, y1) = (strip[0], strip[1]);
        let mid = (y0 + y1) * 0.5;
        if y1 - y0 < 1e-08 {
            continue;
        }
        edges.clear();
        for ring in rings {
            for (j, &a) in ring.iter().enumerate() {
                let b = ring[(j + 1) % ring.len()];
                if (a.y > mid) == (b.y > mid) {
                    continue;
                }
                let slope = (b.x - a.x) / (b.y - a.y);
                edges.push(ScanEdge {
                    x0: a.x + (y0 - a.y) * slope,
                    x1: a.x + (y1 - a.y) * slope,
                });
            }
        }
        edges.sort_by(|a, b| ascending(a.x0 + a.x1, b.x0 + b.x1));
        for pair in edges.chunks_exact(2) {
            let (a, b) = (pair[0], pair[1]);
            let quad = [v(a.x0, y0), v(b.x0, y0), v(b.x1, y1), v(a.x1, y1)];
            let mut low = fmin(a.x0, a.x1);
            let high = fmax(b.x0, b.x1);
            let mut k = grid.map_or(0, |g| {
                let column = floor((low - g.lo.x) / g.dx) + 1.0;
                clamp(column, 0.0, (g.nx + 1) as f64) as usize
            });
            while low < high - 1e-08 {
                let x = match grid {
                    Some(g) if k <= g.nx => fmin(high, g.lo.x + k as f64 * g.dx),
                    _ => high,
                };
                k += 1;
                if x <= low {
                    continue;
                }
                slice_x(&quad, low, true, &mut tmp);
                slice_x(&tmp, x, false, &mut out);
                for l in 1..out.len().saturating_sub(1) {
                    let (a, b, c) = (out[0], out[l], out[l + 1]);
                    if fabs(cross(sub(b, a), sub(c, a))) < 1e-08 {
                        continue;
                    }
                    emit(a, b, c);
                    emitted += 1;
                }
                low = x;
            }
        }
    }
}

// Validate the aggregate point limit before allocating. Only coordinates
// are used after the first callback, never a borrowed native path buffer.
pub(crate) fn surface_triangles(
    grid: Option<TerrainGrid>,
    rings: PlanRef<'_>,
    emit: impl FnMut(V, V, V),
) {
    let mut total = 0;
    for ring in rings.children() {
        let size = ring.count() as usize;
        if size > OUTLINE_LIMIT - total {
            return;
        }
        total += size;
    }
    if total >= 3 {
        scan_triangles(grid.as_ref(), &outlines(rings), emit);
    }
}

/// # Safety
/// Input descriptors and paths are readable through the initial copy.
/// Each invocation of visit must accept context and the copied vertices.
#[no_mangle]
pub unsafe extern "C" fn terrain_triangles(
    field: *mut TerrainField,
    rings: *mut Json,
    visit: Option<GroundTriangle>,
    context: *mut c_void,
) {
    let Some(visit) = visit else { return };
    let (grid, paths) = unsafe {
        (
            field.as_ref().and_then(TerrainGrid::read),
            PlanRef::from_raw(rings),
        )
    };
    surface_triangles(grid, paths, |a, b, c| unsafe { visit(context, a, b, c) });
}

/// A point on the finished ground, with height as the second coordinate.
fn ground_point(field: TerrainView<'_>, q: V) -> V3 {
    V3 {
        x: q.x,
        y: field.site_height(q) - 0.6,
        z: q.y,
    }
}

fn ground_surface(out: &mut SceneOutput<'_>, field: TerrainView<'_>) {
    let rgb = out.surface(c"surface", out.owner().text(c"material"), 9676396);
    surface_triangles(Some(field.grid), field.rings, |a, b, c| {
        let [a, b, c] = [a, b, c].map(|q| ground_point(field, q));
        out.triangle(a, c, b, rgb);
    });
}

/// # Safety
/// The drawing, optional scene and supplied ground stay live during callbacks.
/// The material book may retain the drawing owner. The optional contour
/// callback must accept context and the coordinates of each segment.
#[no_mangle]
pub unsafe extern "C" fn terrain_mesh(
    p: *mut Json,
    scene: *mut Scene,
    contour: Option<Contour>,
    context: *mut c_void,
) {
    let (drawing, borrowed) = unsafe {
        (
            PlanRef::from_raw(p),
            scene.as_ref().map_or(null_mut(), |s| s.ground),
        )
    };
    let held = if borrowed.is_null() {
        unsafe { acquire_terrain(drawing) }
    } else {
        None
    };
    let raw = held.as_ref().map_or(borrowed, TerrainOwner::as_ptr);
    if raw.is_null() {
        return;
    }
    let terrain = drawing.field(c"terrain").as_ptr().cast_mut();
    if !scene.is_null() {
        // Copy a caller's descriptor before drawing. Reentry can update
        // the contour slot or reference count in the original header.
        let header = unsafe { borrowed.as_ref().copied() };
        let field = held.as_ref().map(TerrainOwner::view).or_else(|| {
            header
                .as_ref()
                .and_then(|h| unsafe { TerrainView::read(h) })
        });
        if let Some(field) = field {
            let mut out = unsafe { SceneOutput::bind(scene, terrain) };
            ground_surface(&mut out, field);
        }
    }
    if let Some(visit) = contour {
        let mut segment = |path: &[V], z, primary| {
            for ends in path.windows(2) {
                unsafe { visit(context, ends[0], ends[1], z, primary) };
            }
        };
        unsafe { visit_contours(raw, terrain, plan_units(drawing), &mut segment) };
    }
}

fn skirt_surface(out: &mut SceneOutput<'_>, field: TerrainView<'_>) {
    let terrain = out.owner();
    let depth = terrain.number(c"skirt", 24.);
    if depth <= 0. {
        return;
    }
    let follow = terrain.is(c"skirtMode", c"follow");
    let rgb = out.surface(c"skirt", terrain.text(c"skirtMaterial"), 8808003);
    let bottom = ((field.low + field.grade) - field.datum) - 0.6 - depth;
    let spacing = fmin(field.grid.dx, field.grid.dy);
    for ring in field.rings.children() {
        let r = outline_points(ring);
        for (j, &a) in r.iter().enumerate() {
            let b = r[(j + 1) % r.len()];
            let steps = clamp(ceil(dist(a, b) / spacing), 1., 512.) as i32;
            let mut last = None;
            for k in 0..=steps {
                let q = add(a, mul(sub(b, a), k as f64 / steps as f64));
                let top = ground_point(field, q);
                let y = if follow { top.y - depth } else { bottom };
                let base = V3 { y, ..top };
                if let Some((last, below)) = last {
                    out.triangle(last, top, base, rgb);
                    out.triangle(last, base, below, rgb);
                }
                last = Some((top, base));
            }
        }
    }
}

/// # Safety
/// The scene, ground data and drawing satisfy the terrain_mesh contract.
#[no_mangle]
pub unsafe extern "C" fn terrain_skirt(s: *mut Scene) {
    let Some(scene) = (unsafe { s.as_ref() }) else {
        return;
    };
    let Some(header) = (unsafe { scene.ground.as_ref().copied() }) else {
        return;
    };
    let Some(field) = (unsafe { TerrainView::read(&header) }) else {
        return;
    };
    let terrain = unsafe { PlanRef::from_raw(scene.plan) }.field(c"terrain");
    let mut out = unsafe { SceneOutput::bind(s, terrain.as_ptr().cast_mut()) };
    skirt_surface(&mut out, field);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn sample(x: f64, y: f64, z: f64) -> Sample {
        Sample {
            p: v(x, y),
            z,
            t: 0.0,
        }
    }

    fn grid(nx: usize, ny: usize, step: f64) -> TerrainGrid {
        TerrainGrid {
            lo: ORIGIN,
            dx: step,
            dy: step,
            nx,
            ny,
        }
    }

    fn square(size: f64) -> Vec<V> {
        vec![ORIGIN, v(size, 0.0), v(size, size), v(0.0, size)]
    }

    #[test]
    fn solves_systems_that_need_pivoting() {
        let mut a = [0.0, 2.0, 1.0, 1.0, 0.0, 3.0, 4.0, 1.0, 0.0];
        let mut b = [7.0, 10.0, 6.0];
        assert!(solve(&mut a, &mut b));
        for (x, expected) in b.into_iter().zip([1.0, 2.0, 3.0]) {
            assert!(close(x, expected));
        }
        assert!(!solve(&mut [1.0, 2.0, 2.0, 4.0], &mut [1.0, 2.0]));
        assert!(solve(&mut [], &mut []));
    }

    #[test]
    fn surface_passes_through_its_samples() {
        let readings = [
            (v(0.0, 0.0), 4.0),
            (v(100.0, 10.0), -2.0),
            (v(30.0, 90.0), 12.0),
            (v(80.0, 70.0), 5.0),
            (v(45.0, 40.0), 0.0),
        ];
        // Two samples always lie on a line. The full set needs a spline.
        for n in [2, readings.len()] {
            let mut s = Surface::new();
            for &(p, z) in &readings[..n] {
                s.add(p, z);
            }
            s.solve();
            assert_eq!(matches!(s.fit, Fit::Spline(_)), n > 2);
            for &(p, z) in &readings[..n] {
                assert!((s.value(p) - z).abs() < 1e-4);
            }
        }
        let mut s = Surface::new();
        s.solve();
        assert_eq!(s.value(v(5.0, 5.0)), 0.0);
        s.add(v(COORDINATE_LIMIT * 2.0, 0.0), 1.0);
        assert!(s.sample.is_empty());
        s.add(ORIGIN, 9.0);
        s.solve();
        assert_eq!(s.value(v(5.0, 5.0)), 9.0);
        for i in 0..2 * MAX_SAMPLES {
            s.add(v(i as f64, 0.0), 0.0);
        }
        assert_eq!(s.sample.len(), MAX_SAMPLES);
    }

    #[test]
    fn averages_repeated_readings() {
        let mut s = vec![
            sample(10.0, 20.0, 1.0),
            sample(f64::NAN, 0.0, 50.0),
            sample(-40.0, 20.0, 7.0),
            sample(10.2, 19.9, 3.0),
            sample(10.0, 20.0, 5.0),
        ];
        merge_samples(&mut s);
        let kept: Vec<_> = s.iter().map(|s| (s.p.x, s.p.y, s.z, s.t)).collect();
        assert_eq!(kept, [(10.0, 20.0, 3.0, 3.0), (-40.0, 20.0, 7.0, 1.0)]);
    }

    #[test]
    fn projects_onto_open_and_closed_paths() {
        let path = square(10.0);
        let on = |closed, p| project(path.len(), closed, p, true, |i| path[i]);
        let open = on(false, v(-2.0, 5.0));
        assert_eq!(open.segment, Some(0));
        assert!(close(open.distance, 29f64.sqrt()));
        let ring = on(true, v(-2.0, 5.0));
        assert_eq!(ring.segment, Some(3));
        assert!(close(ring.distance, 2.0) && close(ring.along, 35.0));
        let nothing = project(0, true, ORIGIN, true, |_| unreachable!());
        assert!(nothing.segment.is_none());
        assert_eq!(path_length(4, true, |i| path[i]), 40.0);
        let (p, dir) = path_at(4, true, 35.0, |i| path[i]);
        assert_eq!((p.x, p.y, dir.x, dir.y), (0.0, 5.0, 0.0, -1.0));
    }

    #[test]
    fn site_path_keeps_endpoint_metadata_and_smooths_only_coordinates() {
        let shape = json::Owned::from_bytes(
            br#"{"spline":true,"pts":[
            {"x":1,"y":2,"id":"A","z":9},
            {"x":7,"y":3,"id":"M"},
            {"x":7,"y":9,"id":"B","z":7}
        ]}"#,
        )
        .unwrap();
        let path = terrain_path(shape.view(), false);
        let points = path_points(shape.view(), false);
        std::mem::drop(shape);
        let saved = path.view();
        assert_eq!(points.len(), 24);
        assert_eq!(saved.at(0).id(), c"A");
        assert_eq!(saved.at(0).num(c"z"), 9.);
        assert_eq!(saved.at(23).id(), c"B");
        assert_eq!(saved.at(23).num(c"z"), 7.);
        assert!(saved.children().skip(1).take(22).all(|p| p.id().is_empty()));
        assert_eq!(
            SitePath::Saved(saved).length(false),
            SitePath::Points(&points).length(false)
        );
        let a = SitePath::Saved(saved).project(false, v(8., 6.), true);
        let b = SitePath::Points(&points).project(false, v(8., 6.), true);
        assert_eq!(
            (a.segment, a.along, a.on.x, a.on.y),
            (b.segment, b.along, b.on.x, b.on.y)
        );
    }

    #[test]
    fn rounding_keeps_the_ends_of_open_paths() {
        let path = square(10.0);
        let open = round_corners(path.clone(), false);
        assert_eq!(open.len(), 32);
        assert_eq!((open[0].x, open[0].y), (0.0, 0.0));
        assert_eq!((open[31].x, open[31].y), (0.0, 10.0));
        assert_eq!(round_corners(path, true).len(), 32);
        assert!(round_corners(Vec::new(), false).is_empty());
    }

    #[test]
    fn grid_interpolates_and_clamps() {
        let g = grid(3, 2, 10.0);
        let z: Vec<f64> = (0..g.nodes())
            .map(|i| {
                let p = g.point(i);
                assert_eq!(g.index(p), i);
                2.0 * p.x - p.y
            })
            .collect();
        assert!(close(g.value(&z, v(12.0, 7.0)), 17.0));
        assert!(close(g.value(&z, v(30.0, 20.0)), 40.0));
        assert!(close(g.value(&z, v(999.0, -5.0)), 60.0));
        assert_eq!(g.index(v(f64::NAN, -1e30)), 0);
        assert!(g.value(&z, v(f64::NAN, 0.0)).is_finite());
    }

    #[test]
    fn linear_interpolation_reproduces_a_plane() {
        let g = grid(8, 8, 10.0);
        let plane = |p: V| 3.0 + 0.25 * p.x - 0.5 * p.y;
        let samples = [
            v(0.0, 0.0),
            v(80.0, 0.0),
            v(80.0, 80.0),
            v(0.0, 80.0),
            v(33.0, 41.0),
            v(57.0, 22.0),
        ]
        .map(|p| sample(p.x, p.y, plane(p)));
        let mut z = vec![0.0; g.nodes()];
        linear_grid(&g, &mut z, &samples, 1.0, None);
        for (i, &z) in z.iter().enumerate() {
            assert!(close(z, plane(g.point(i))));
        }
        // Two samples cannot form a triangle, so they leave the surface alone.
        let before = z.clone();
        linear_grid(&g, &mut z, &samples[..2], 1.0, None);
        assert_eq!(z, before);
    }

    #[test]
    fn break_lines_separate_the_grid() {
        let g = grid(4, 4, 10.0);
        let mut cuts = vec![0; g.nodes()];
        cut_edges(&g, &[v(15.0, -5.0), v(15.0, 45.0)], &mut cuts);
        let (region, groups) = flood_regions(&g, &cuts);
        assert_eq!(groups, 2);
        for (i, &k) in region.iter().enumerate() {
            assert_eq!(k, if g.point(i).x < 15.0 { 1 } else { 2 });
        }
        let mut cuts = vec![0; g.nodes()];
        cut_edges(&g, &[v(15.0, 5.0), v(15.0, 45.0)], &mut cuts);
        assert_eq!(flood_regions(&g, &cuts).1, 1);
    }

    #[test]
    fn triangles_cover_outlines_with_holes() {
        let hole = [v(20.0, 20.0), v(45.0, 25.0), v(30.0, 60.0)];
        let rings = [square(100.0), hole.to_vec()];
        let g = grid(5, 5, 22.0);
        for grid in [None, Some(&g)] {
            let mut area = 0.0;
            scan_triangles(grid, &rings, |a, b, c| {
                area += cross(sub(b, a), sub(c, a)).abs() / 2.0;
            });
            let cut = cross(sub(hole[1], hole[0]), sub(hole[2], hole[0])) / 2.0;
            assert!(close(area, 10000.0 - cut));
        }
    }

    #[test]
    fn c_interface_accepts_missing_objects() {
        unsafe {
            terrain_free(null_mut());
            terrain_triangles(null_mut(), null_mut(), None, null_mut());
            assert_eq!(terrain_value(null_mut(), ORIGIN), 0.0);
            assert_eq!(site_height(null_mut(), ORIGIN, 4.0), 4.0);
            assert!(!terrain_inside(null_mut(), ORIGIN));
            assert_eq!(site_path_length(null_mut(), true), 0.0);
            let (mut s, mut on, mut seg) = (5.0, v(5.0, 5.0), 5);
            let d = site_project(null_mut(), true, ORIGIN, &mut s, &mut on, &mut seg);
            assert_eq!((d, s, on.x, on.y, seg), (f64::INFINITY, 0.0, 0.0, 0.0, -1));
        }
    }

    #[test]
    fn released_fields_take_long_band_lists_with_them() {
        let sample = TerrainBand {
            id: CString::default(),
            points: Vec::new(),
            ds: 1.,
            z: vec![0., 0.],
        };
        let bands = vec![sample; 100000];
        let header = TerrainField {
            box_: NO_BOUNDS,
            nx: 1,
            ny: 1,
            dx: 10.,
            dy: 10.,
            datum: 0.,
            grade: 0.,
            low: 0.,
            high: 0.,
            z: null_mut(),
            rings: null_mut(),
            reference: ORIGIN,
            refs: 1,
            perimeter: null_mut(),
            contours: null_mut(),
            bands: null_mut(),
            band_samples: 0,
        };
        let held = TerrainOwner::new(GroundModel {
            header,
            heights: vec![2.5; 4],
            perimeter: json::Owned::empty_array(),
            rings: json::Owned::empty_array(),
            bands,
        });
        let snapshot = held.independent();
        let field = held.retain().unwrap().into_raw();
        // SAFETY: each pointer is backed by a live owner. Only the
        // reference given out by into_raw is handed to terrain_free.
        unsafe {
            assert_eq!((*field).refs, 2);
            assert_eq!((*snapshot.as_ptr()).refs, 1);
            assert_ne!((*snapshot.as_ptr()).bands, (*field).bands);
            assert_ne!((*snapshot.as_ptr()).z, (*field).z);
            assert_ne!((*snapshot.as_ptr()).perimeter, (*field).perimeter);
            assert_ne!((*snapshot.as_ptr()).rings, (*field).rings);
            std::mem::drop(held);
            assert_eq!((*field).refs, 1);
            assert_eq!(terrain_value(field, v(3., 3.)), 2.5);
            terrain_free(field);
            assert_eq!(terrain_value(snapshot.as_ptr(), v(3., 3.)), 2.5);
        }
        let mut invalid = header;
        assert!(unsafe { terrain_heights(&invalid) }.is_none());
        for (nx, ny) in [(0, 1), (1, -1), (i32::MAX, i32::MAX)] {
            (invalid.nx, invalid.ny) = (nx, ny);
            assert!(TerrainGrid::read(&invalid).is_none());
        }
    }
}
