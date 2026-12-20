//! Contour lines of the ground surface and their labels.
//!
//! Each level is traced through the elevation grid, clipped to the terrain
//! outline and smoothed. The field keeps the result until the settings change.
use crate::terrain::{ascending, terrain_heights, TerrainGrid};
use crate::*;
use std::ffi::{CStr, CString};
use std::rc::Rc;

const POINT_LIMIT: usize = 524288;
const PATH_LIMIT: usize = 65536;
const BOUNDARY_LIMIT: i32 = 8192;
/// Every caller of `contour_label` provides a buffer of this size.
const LABEL_BYTES: usize = 64;

#[derive(Copy, Clone)]
struct IsoLine {
    first: usize,
    n: usize,
    z: f64,
    major: bool,
}

/// The finished contours and the settings they were made with. Each path is a
/// range of the shared points.
struct ContourMap {
    points: Vec<V>,
    paths: Vec<IsoLine>,
    settings: ContourSettings,
}

#[derive(Copy, Clone, PartialEq)]
struct ContourSettings {
    primary: i32,
    passes: i32,
    base: f64,
    offset: f64,
}

impl ContourSettings {
    fn read(terrain: PlanRef<'_>, units: i32) -> Self {
        let every = terrain.number(c"primaryEvery", if units >= MM { 4. } else { 5. });
        let smoothing = terrain.number(c"contourSmoothing", 1.);
        Self {
            primary: clamp(round(every), 1., 1000.) as i32,
            passes: clamp(round(smoothing), 0., 6.) as i32,
            base: interval(terrain, units),
            offset: clamp(terrain.num(c"contourOffset"), -10000000., 10000000.),
        }
    }
}

/// # Safety
/// Release one detached native cache handle on the field's thread.
/// Active visitors each own a separate reference to the paths.
#[no_mangle]
pub unsafe extern "C" fn free_contours(map: *mut c_void) {
    if !map.is_null() {
        // SAFETY: contour_paths installs one boxed reference in the field.
        unsafe { std::mem::drop(Box::from_raw(map.cast::<Rc<ContourMap>>())) }
    }
}

fn interval(terrain: PlanRef<'_>, u: i32) -> f64 {
    let usual = if u >= MM { 250. / 25.4 } else { 12. };
    clamp(terrain.number(c"contourInterval", usual), 0.1, 1000000.)
}

/// # Safety
/// Terrain is null or readable for this lookup.
#[no_mangle]
pub unsafe extern "C" fn contour_interval(terrain: *mut Json, u: i32) -> f64 {
    interval(unsafe { PlanRef::from_raw(terrain) }, u)
}

/// How many decimals it takes to write multiples of `step`, up to four.
fn decimals_for(mut step: f64) -> usize {
    for i in 0..4 {
        if fabs(step - round(step)) < 1e-06 {
            return i;
        }
        step *= 10.0;
    }
    4
}

fn metric_or_feet(z: f64, interval: f64, metric: bool) -> String {
    let (factor, most, name) = if metric {
        (0.0254, 3, " m")
    } else {
        (1.0 / 12.0, 4, "'")
    };
    let places = decimals_for(interval * factor).min(most);
    let value = z * factor;
    let digits = format!("{value:.places$}");
    let digits = if places == 0 {
        digits.as_str()
    } else {
        digits.trim_end_matches('0').trim_end_matches('.')
    };
    let digits = if digits == "-0" { "0" } else { digits };
    format!("{digits}{name}")
}

#[derive(Copy, Clone)]
pub(crate) enum ContourFormat {
    Millimeters,
    Meters(f64),
    Feet(f64),
    Inches,
}
impl ContourFormat {
    pub(crate) fn read(terrain: PlanRef<'_>, units: i32) -> Self {
        match terrain.text(c"labelUnits").to_bytes() {
            b"mm" => Self::Millimeters,
            b"m" => Self::Meters(interval(terrain, units)),
            b"ft" => Self::Feet(interval(terrain, units)),
            b"" | b"auto" if units == MM => Self::Millimeters,
            b"" | b"auto" if units >= MM => Self::Meters(interval(terrain, units)),
            _ => Self::Inches,
        }
    }
    pub(crate) fn label(self, z: f64) -> CString {
        if !z.is_finite() || fabs(z) > 100000000. {
            return c"?".to_owned();
        }
        let text = match self {
            Self::Millimeters => format!("{:.0} mm", floor(z * 25.4 + 0.5)),
            Self::Meters(step) => metric_or_feet(z, step, true),
            Self::Feet(step) => metric_or_feet(z, step, false),
            Self::Inches => {
                let length = measurement_text(floor(z + 0.5), FEET, 1, -1);
                length
                    .strip_suffix(" 0\"")
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&length)
                    .to_owned()
            }
        };
        CString::new(text).expect("numeric contour label")
    }
}

/// # Safety
/// Terrain is null or readable. A non-null output holds 64 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn contour_label(out: *mut i8, terrain: *mut Json, u: i32, z: f64) {
    if out.is_null() {
        return;
    }
    let text = ContourFormat::read(unsafe { PlanRef::from_raw(terrain) }, u).label(z);
    // SAFETY: only write the declared buffer, after reading all settings.
    unsafe { out.cast::<[i8; LABEL_BYTES]>().write(fixed_text(&text)) };
}

#[derive(Copy, Clone)]
struct CutEdge {
    a: V,
    b: V,
}

impl CutEdge {
    /// Where the edge crosses a horizontal line, if it does.
    fn crossing(&self, y: f64) -> Option<f64> {
        let (a, b) = (self.a, self.b);
        ((a.y > y) != (b.y > y)).then(|| a.x + ((y - a.y) * (b.x - a.x)) / (b.y - a.y))
    }
}

/// The one or two grid edges that a contour continues to from this one.
#[derive(Copy, Clone)]
struct TraceEdge {
    next: [u32; 2],
    n: u32,
}

const UNUSED: TraceEdge = TraceEdge { next: [0; 2], n: 0 };

/// A cell is clear of the terrain, covered by it, or crossed by its outline.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Zone {
    Outside,
    Inside,
    Boundary,
}

fn cell_at(pos: f64, start: f64, step: f64, count: usize) -> usize {
    clamp(floor((pos - start) / step), 0.0, (count - 1) as f64) as usize
}

/// Read the outlines as separate edges. There are none when the outlines are
/// empty or too detailed to clip.
fn ring_edges(rings: PlanRef<'_>) -> Vec<CutEdge> {
    let mut total = 0;
    for ring in rings.children() {
        if ring.count() > BOUNDARY_LIMIT - total {
            return Vec::new();
        }
        total += ring.count();
    }
    let mut edges = Vec::with_capacity(total as usize);
    for ring in rings.children() {
        let n = ring.count();
        for i in 0..n {
            edges.push(CutEdge {
                a: ring.at(i).xy(),
                b: ring.at((i + 1) % n).xy(),
            });
        }
    }
    edges
}

/// Classify the field just once. Only cells crossed by a perimeter or hole
/// need full segment clipping for each level.
fn classify(grid: &TerrainGrid, clip: &[CutEdge]) -> Vec<Zone> {
    let mut zones = vec![Zone::Outside; grid.nx * grid.ny];
    let row = |y| cell_at(y, grid.lo.y, grid.dy, grid.ny);
    let column = |x| cell_at(x, grid.lo.x, grid.dx, grid.nx);
    for &CutEdge { a, b } in clip {
        for j in row(fmin(a.y, b.y) - 1e-07)..=row(fmax(a.y, b.y) + 1e-07) {
            let lo = grid.lo.y + j as f64 * grid.dy;
            let hi = lo + grid.dy;
            let (t0, t1) = if fabs(b.y - a.y) < 1e-10 {
                (0.0, 1.0)
            } else {
                (
                    clamp((lo - a.y) / (b.y - a.y), 0.0, 1.0),
                    clamp((hi - a.y) / (b.y - a.y), 0.0, 1.0),
                )
            };
            let x0 = a.x + t0 * (b.x - a.x);
            let x1 = a.x + t1 * (b.x - a.x);
            let (left, right) = (column(fmin(x0, x1) - 1e-07), column(fmax(x0, x1) + 1e-07));
            if left <= right {
                zones[j * grid.nx + left..=j * grid.nx + right].fill(Zone::Boundary);
            }
        }
    }
    let mut hits = Vec::new();
    for (j, cells) in zones.chunks_exact_mut(grid.nx).enumerate() {
        let y = grid.lo.y + (j as f64 + 0.5) * grid.dy;
        hits.clear();
        hits.extend(clip.iter().filter_map(|e| e.crossing(y)));
        hits.sort_by(|a, b| ascending(*a, *b));
        let mut k = 0;
        for (i, zone) in cells.iter_mut().enumerate() {
            let x = grid.lo.x + (i as f64 + 0.5) * grid.dx;
            while k < hits.len() && hits[k] <= x {
                k += 1;
            }
            if k % 2 != 0 && *zone == Zone::Outside {
                *zone = Zone::Inside;
            }
        }
    }
    zones
}

/// Too many points or paths. The caller retries with less detail.
#[derive(Debug)]
struct TooDetailed;

type Traced = Result<(), TooDetailed>;

struct Tracer<'a> {
    grid: TerrainGrid,
    heights: &'a [f64],
    clip: Vec<CutEdge>,
    zones: Vec<Zone>,
    trace: Vec<TraceEdge>,
    cuts: Vec<f64>,
    /// The path in progress, and a spare buffer to smooth it with.
    piece: Vec<V>,
    spare: Vec<V>,
    passes: i32,
    level: f64,
    major: bool,
    points: Vec<V>,
    paths: Vec<IsoLine>,
}

impl<'a> Tracer<'a> {
    fn new(grid: TerrainGrid, heights: &'a [f64], clip: Vec<CutEdge>, passes: i32) -> Self {
        let edges = grid.nx * (grid.ny + 1) + grid.ny * (grid.nx + 1);
        Self {
            grid,
            heights,
            zones: classify(&grid, &clip),
            clip,
            trace: vec![UNUSED; edges],
            cuts: Vec::new(),
            piece: Vec::new(),
            spare: Vec::new(),
            passes,
            level: 0.0,
            major: false,
            points: Vec::new(),
            paths: Vec::new(),
        }
    }

    fn reset(&mut self) {
        self.piece.clear();
        self.points.clear();
        self.paths.clear();
    }

    /// Smooth the path in progress, add it to the result and start over.
    fn finish_piece(&mut self) -> Traced {
        let result = self.store_piece();
        self.piece.clear();
        result
    }

    fn store_piece(&mut self) -> Traced {
        let (first, last, n) = match self.piece.as_slice() {
            &[first, .., last] => (first, last, self.piece.len()),
            _ => return Ok(()),
        };
        let closed = dist(first, last) < 1e-06;
        let passes = if n >= 3 { self.passes } else { 0 };
        let mut target = n;
        for _ in 0..passes {
            target = target * 2 - usize::from(closed);
        }
        if self.paths.len() >= PATH_LIMIT || target > POINT_LIMIT - self.points.len() {
            return Err(TooDetailed);
        }
        for _ in 0..passes {
            smooth_path(&self.piece, closed, &mut self.spare);
            std::mem::swap(&mut self.piece, &mut self.spare);
        }
        self.paths.push(IsoLine {
            first: self.points.len(),
            n: self.piece.len(),
            z: self.level,
            major: self.major,
        });
        self.points.extend_from_slice(&self.piece);
        Ok(())
    }

    fn add_segment(&mut self, a: V, b: V) -> Traced {
        if dist(a, b) < 1e-08 {
            return Ok(());
        }
        if self.piece.last().is_some_and(|&last| dist(last, a) > 1e-05) {
            self.finish_piece()?;
        }
        if self.piece.len() + 2 > POINT_LIMIT {
            return Err(TooDetailed);
        }
        if self.piece.is_empty() {
            self.piece.push(a);
        }
        self.piece.push(b);
        Ok(())
    }

    fn inside(&self, q: V) -> bool {
        let passed = |e: &&CutEdge| e.crossing(q.y).is_some_and(|x| q.x < x);
        self.clip.iter().filter(passed).count() % 2 != 0
    }

    /// Add the parts of a segment that lie on the terrain.
    fn clipped(&mut self, a: V, b: V) -> Traced {
        let mid = mul(add(a, b), 0.5);
        let x = cell_at(mid.x, self.grid.lo.x, self.grid.dx, self.grid.nx);
        let y = cell_at(mid.y, self.grid.lo.y, self.grid.dy, self.grid.ny);
        match self.zones[y * self.grid.nx + x] {
            Zone::Outside => return self.finish_piece(),
            Zone::Inside => return self.add_segment(a, b),
            Zone::Boundary => {}
        }
        let d = sub(b, a);
        self.cuts.clear();
        self.cuts.extend([0.0, 1.0]);
        for e in &self.clip {
            let g = sub(e.b, e.a);
            let h = sub(e.a, a);
            let den = cross(d, g);
            if fabs(den) < 1e-12 {
                continue;
            }
            let t = cross(h, g) / den;
            let u = cross(h, d) / den;
            if t > 1e-09 && t < 1.0 - 1e-09 && u >= -1e-09 && u <= 1.0 + 1e-09 {
                self.cuts.push(t);
            }
        }
        self.cuts.sort_by(|a, b| ascending(*a, *b));
        for j in 1..self.cuts.len() {
            let (t, u) = (self.cuts[j - 1], self.cuts[j]);
            if u - t < 1e-09 {
                continue;
            }
            if self.inside(add(a, mul(d, (t + u) * 0.5))) {
                self.add_segment(add(a, mul(d, t)), add(a, mul(d, u)))?;
            } else {
                self.finish_piece()?;
            }
        }
        Ok(())
    }

    fn connect(&mut self, a: usize, b: usize) {
        for (from, to) in [(a, b), (b, a)] {
            let edge = &mut self.trace[from];
            edge.next[edge.n as usize] = to as u32;
            edge.n += 1;
        }
    }

    /// Where the level crosses a grid edge. Edges along the rows are numbered
    /// first, then the edges between them.
    fn crossing(&self, edge: usize) -> V {
        let grid = &self.grid;
        let horizontal = grid.nx * (grid.ny + 1);
        let vertical = edge >= horizontal;
        let (e, w) = if vertical {
            (edge - horizontal, grid.stride())
        } else {
            (edge, grid.nx)
        };
        let (i, j) = (e % w, e / w);
        let k = j * grid.stride() + i;
        let za = self.heights[k];
        let zb = self.heights[k + if vertical { grid.stride() } else { 1 }];
        let t = if za == zb {
            0.5
        } else {
            clamp((self.level - za) / (zb - za), 0.0, 1.0)
        };
        let (x, y) = if vertical { (0.0, t) } else { (t, 0.0) };
        add(
            grid.lo,
            v((i as f64 + x) * grid.dx, (j as f64 + y) * grid.dy),
        )
    }

    /// Join the two sides of every cell that the level passes through.
    fn connect_cells(&mut self) {
        self.trace.fill(UNUSED);
        let TerrainGrid { nx, ny, .. } = self.grid;
        let w = self.grid.stride();
        let vertical = nx * (ny + 1);
        let heights = self.heights;
        for j in 0..ny {
            for i in 0..nx {
                let k = j * w + i;
                // Counterclockwise from the lower left.
                let z = [
                    heights[k],
                    heights[k + 1],
                    heights[k + w + 1],
                    heights[k + w],
                ];
                let above = z.map(|z| z >= self.level);
                let mask = above
                    .iter()
                    .rev()
                    .fold(0, |mask, &up| mask << 1 | i32::from(up));
                if mask == 0 || mask == 15 {
                    continue;
                }
                let bottom = j * nx + i;
                let top = bottom + nx;
                let left = vertical + j * w + i;
                let right = left + 1;
                match mask {
                    1 | 14 => self.connect(left, bottom),
                    2 | 13 => self.connect(bottom, right),
                    3 | 12 => self.connect(left, right),
                    4 | 11 => self.connect(right, top),
                    6 | 9 => self.connect(bottom, top),
                    7 | 8 => self.connect(left, top),
                    // Opposite corners match, so the center decides which of
                    // them are joined.
                    _ => {
                        let center = (z[0] + z[1] + z[3] + z[2]) * 0.25;
                        if (mask == 5) == (center >= self.level) {
                            self.connect(left, top);
                            self.connect(bottom, right);
                        } else {
                            self.connect(left, bottom);
                            self.connect(right, top);
                        }
                    }
                }
            }
        }
    }

    fn trace_level(&mut self) -> Traced {
        self.connect_cells();
        // Follow the open contours from their ends, then the closed ones.
        for degree in 1..=2 {
            for i in 0..self.trace.len() {
                if self.trace[i].n != degree {
                    continue;
                }
                let mut prev = u32::MAX;
                let mut id = i;
                let mut a = self.crossing(id);
                while self.trace[id].n != 0 {
                    self.trace[id].n = 0;
                    let [first, second] = self.trace[id].next;
                    let next = if first != prev { first } else { second };
                    let b = self.crossing(next as usize);
                    self.clipped(a, b)?;
                    prev = id as u32;
                    id = next as usize;
                    a = b;
                    if id == i || self.trace[id].n == 1 {
                        self.trace[id].n = 0;
                        break;
                    }
                }
                self.finish_piece()?;
            }
        }
        Ok(())
    }

    fn trace_levels(
        &mut self,
        (low, high): (f64, f64),
        (offset, step): (f64, f64),
        (base, primary): (f64, i32),
    ) -> Traced {
        let last = floor((high - offset) / step + 1e-09);
        let mut k = ceil((low - offset) / step - 1e-09);
        while k <= last {
            self.level = offset + k * step;
            self.major = fmod(round((k * step) / base), primary as f64) == 0.0;
            self.trace_level()?;
            k += 1.0;
        }
        Ok(())
    }
}

/// Cut each corner of a path a quarter of the way along its sides. An open path
/// keeps its ends and a closed one returns to its new start.
fn smooth_path(path: &[V], closed: bool, out: &mut Vec<V>) {
    out.clear();
    if !closed {
        out.extend(path.first());
    }
    for pair in path.windows(2) {
        let d = sub(pair[1], pair[0]);
        out.push(add(pair[0], mul(d, 0.25)));
        out.push(add(pair[0], mul(d, 0.75)));
    }
    let end = if closed { out.first() } else { path.last() };
    if let Some(&end) = end {
        out.push(end);
    }
}

/// Trace every level, first with less smoothing and then with fewer levels
/// when the result would grow too large.
fn trace_contours(
    tracer: &mut Tracer,
    (low, high): (f64, f64),
    offset: f64,
    base: f64,
    primary: i32,
) {
    let mut step = base;
    while (high - low) / step > 250.0 {
        step *= 2.0;
    }
    for _ in 0..20 {
        tracer.reset();
        let traced = tracer.trace_levels((low, high), (offset, step), (base, primary));
        if traced.is_ok() {
            return;
        }
        if tracer.passes != 0 {
            tracer.passes -= 1;
        } else {
            step *= 2.0;
        }
    }
    tracer.reset();
}

impl ContourMap {
    fn trace(
        settings: ContourSettings,
        grid: TerrainGrid,
        heights: &[f64],
        bounds: (f64, f64),
        rings: PlanRef<'_>,
    ) -> Self {
        let clip = ring_edges(rings);
        let (mut points, mut paths) = (Vec::new(), Vec::new());
        if !clip.is_empty() {
            let mut tracer = Tracer::new(grid, heights, clip, settings.passes);
            trace_contours(
                &mut tracer,
                bounds,
                settings.offset,
                settings.base,
                settings.primary,
            );
            (points, paths) = (tracer.points, tracer.paths);
        }
        points.shrink_to_fit();
        paths.shrink_to_fit();
        Self {
            points,
            paths,
            settings,
        }
    }

    fn visit(&self, mut visit: impl FnMut(&[V], f64, bool)) -> i32 {
        let mut count = 0;
        for path in &self.paths {
            let Some(points) = self
                .points
                .get(path.first..)
                .and_then(|tail| tail.get(..path.n))
            else {
                continue;
            };
            visit(points, path.z, path.major);
            count += 1;
        }
        count
    }
}

/// # Safety
/// On the field's thread, supply a readable elevation grid with an
/// exclusively managed cache slot. This function makes no callbacks.
unsafe fn contour_paths(f: *mut TerrainField, settings: ContourSettings) -> Option<Rc<ContourMap>> {
    let field = unsafe { f.as_ref() }?;
    if !(1..=250).contains(&field.nx)
        || !(1..=250).contains(&field.ny)
        || field.z.is_null()
        || field.high - field.low < 1e-9
    {
        return None;
    }
    // SAFETY: the opaque cache pointer is null or one boxed reference
    // installed here. Copy the reference before any visitor can run.
    let old = field.contours;
    if let Some(current) = unsafe { old.cast::<Rc<ContourMap>>().as_ref() } {
        if current.settings == settings {
            return Some(Rc::clone(current));
        }
    }
    let (grid, heights) = unsafe { terrain_heights(field) }?;
    let rings = unsafe { PlanRef::from_raw(field.rings) };
    let map = Rc::new(ContourMap::trace(
        settings,
        grid,
        heights,
        (field.low, field.high),
        rings,
    ));
    // SAFETY: all borrows of the header have ended. The slot owns a
    // different reference from the one returned to this visitor.
    unsafe {
        (*f).contours = Box::into_raw(Box::new(Rc::clone(&map))).cast();
        free_contours(old);
    }
    Some(map)
}

impl TerrainOwner {
    /// Keep both the immutable elevation data and the current tracing alive
    /// while visiting paths. Nested requests can replace the cached map.
    pub(crate) fn visit_contours(
        &self,
        terrain: PlanRef<'_>,
        units: i32,
        visit: impl FnMut(&[V], f64, bool),
    ) -> i32 {
        let settings = ContourSettings::read(terrain, units);
        // SAFETY: this thread-bound owner retains the grid. Only the opaque
        // cache in its Cell header can change here, before callbacks start.
        let Some(map) = (unsafe { contour_paths(self.as_ptr(), settings) }) else {
            return 0;
        };
        map.visit(visit)
    }
}

/// # Safety
/// The field and settings are readable on entry, with the cache contract
/// of contour_paths. Callbacks may replace the field or retrace contours.
pub(crate) unsafe fn visit_contours(
    f: *mut TerrainField,
    terrain: *mut Json,
    u: i32,
    visit: impl FnMut(&[V], f64, bool),
) -> i32 {
    let settings = ContourSettings::read(unsafe { PlanRef::from_raw(terrain) }, u);
    let Some(map) = (unsafe { contour_paths(f, settings) }) else {
        return 0;
    };
    map.visit(visit)
}

/// # Safety
/// Supply a live grid and settings or null. The visitor may read each
/// path for that call only. Its context must live through every call.
#[no_mangle]
pub unsafe extern "C" fn terrain_contours(
    f: *mut TerrainField,
    terrain: *mut Json,
    u: i32,
    visit: Option<ContourPath>,
    context: *mut c_void,
) -> i32 {
    let Some(visit) = visit else {
        return 0;
    };
    // SAFETY: the map owns each read-only slice through the entire visit.
    unsafe {
        visit_contours(f, terrain, u, |path, z, major| {
            visit(context, path.as_ptr(), path.len() as i32, z, major)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: V = V { x: 0.0, y: 0.0 };

    fn grid(nx: usize, ny: usize) -> TerrainGrid {
        TerrainGrid {
            lo: ORIGIN,
            dx: 10.0,
            dy: 10.0,
            nx,
            ny,
        }
    }

    fn outline(ring: &[V]) -> Vec<CutEdge> {
        (0..ring.len())
            .map(|i| CutEdge {
                a: ring[i],
                b: ring[(i + 1) % ring.len()],
            })
            .collect()
    }

    fn rectangle(lo: V, hi: V) -> Vec<CutEdge> {
        outline(&[lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)])
    }

    fn heights(grid: &TerrainGrid, z: impl Fn(V) -> f64) -> Vec<f64> {
        (0..grid.nodes()).map(|i| z(grid.point(i))).collect()
    }

    #[test]
    fn classifies_cells_around_the_outline() {
        let g = grid(5, 5);
        let zones = classify(&g, &rectangle(v(12.0, 12.0), v(38.0, 38.0)));
        for (k, zone) in zones.into_iter().enumerate() {
            let (i, j) = (k % 5, k / 5);
            let expected = match (i.min(j), i.max(j)) {
                (0, _) | (_, 4) => Zone::Outside,
                (2, 2) => Zone::Inside,
                _ => Zone::Boundary,
            };
            assert_eq!(zone, expected);
        }
    }

    #[test]
    fn traces_and_clips_a_slope() {
        let g = grid(6, 6);
        let z = heights(&g, |p| p.x);
        let clip = rectangle(v(5.0, 15.0), v(55.0, 45.0));
        let mut tracer = Tracer::new(g, &z, clip, 0);
        trace_contours(&mut tracer, (0.0, 60.0), 0.0, 12.0, 2);
        // The levels at 0 and 60 lie outside the outline.
        let levels: Vec<_> = tracer.paths.iter().map(|p| (p.z, p.major)).collect();
        assert_eq!(
            levels,
            [(12.0, false), (24.0, true), (36.0, false), (48.0, true)]
        );
        for path in &tracer.paths {
            let points = &tracer.points[path.first..path.first + path.n];
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in points {
                assert!((p.x - path.z).abs() < 1e-9);
                low = low.min(p.y);
                high = high.max(p.y);
            }
            assert!((low - 15.0).abs() < 1e-9 && (high - 45.0).abs() < 1e-9);
        }
    }

    #[test]
    fn closes_contours_around_a_hill() {
        let g = grid(10, 10);
        let z = heights(&g, |p| 50.0 - dist(p, v(50.0, 50.0)));
        let clip = rectangle(ORIGIN, v(100.0, 100.0));
        for passes in 0..=3 {
            let mut tracer = Tracer::new(g, &z, clip.clone(), passes);
            trace_contours(&mut tracer, (20.0, 30.0), 0.0, 25.0, 1);
            assert_eq!(tracer.paths.len(), 1);
            assert_eq!(tracer.points.len(), tracer.paths[0].n);
            let (first, last) = (tracer.points[0], tracer.points[tracer.points.len() - 1]);
            assert!(dist(first, last) < 1e-9);
        }
    }

    #[test]
    fn smoothing_keeps_ends_and_closes_rings() {
        let path = [ORIGIN, v(8.0, 0.0), v(8.0, 8.0), ORIGIN];
        let mut out = Vec::new();
        let points = |out: &[V]| out.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>();
        smooth_path(&path[..3], false, &mut out);
        assert_eq!(
            points(&out),
            [
                (0.0, 0.0),
                (2.0, 0.0),
                (6.0, 0.0),
                (8.0, 2.0),
                (8.0, 6.0),
                (8.0, 8.0)
            ]
        );
        smooth_path(&path, true, &mut out);
        assert_eq!(out.len(), 2 * path.len() - 1);
        assert_eq!(points(&out[..1]), points(&out[6..]));
    }

    #[test]
    fn labels_contours_in_each_unit() {
        assert_eq!(decimals_for(1.0), 0);
        assert_eq!(decimals_for(0.25), 2);
        assert_eq!(decimals_for(1.0 / 3.0), 4);
        assert_eq!(metric_or_feet(30.0, 6.0, false), "2.5'");
        assert_eq!(metric_or_feet(24.0, 6.0, false), "2'");
        assert_eq!(metric_or_feet(-0.001, 6.0, false), "0'");
        assert_eq!(metric_or_feet(500.0 / 25.4, 250.0 / 25.4, true), "0.5 m");
        let label = |unit, z| unsafe {
            let mut out = [0x55i8; LABEL_BYTES];
            contour_label(out.as_mut_ptr(), null_mut(), unit, z);
            CStr::from_ptr(out.as_ptr()).to_str().unwrap().to_owned()
        };
        assert_eq!(label(FEET, 36.0), "3'");
        assert_eq!(label(FEET, 42.0), "3' 6\"");
        assert_eq!(label(FEET, 0.0), "0\"");
        assert_eq!(label(MM, 10.0), "254 mm");
        assert_eq!(label(FEET, f64::NAN), "?");
        assert_eq!(label(MM, 2e8), "?");
    }

    #[test]
    fn c_interface_accepts_missing_fields() {
        unsafe {
            free_contours(null_mut());
            let visit = null_mut();
            assert_eq!(
                terrain_contours(null_mut(), null_mut(), FEET, None, visit),
                0
            );
        }
    }
}
