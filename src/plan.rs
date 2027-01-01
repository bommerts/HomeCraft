use crate::*;
use std::ffi::{CStr, CString};
thread_local! {
    static PALETTE: std::cell::Cell<PlanPalette> = std::cell::Cell::new(PlanPalette {
        line: 0xff640a,
        ..Default::default()
    });
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct MarqueeEntry {
    pub object: *mut Json,
    pub box_: Bounds,
    pub next: i32,
    pub change: i32,
    pub touch: bool,
}
struct Draw<'out> {
    pub dc: *mut c_void,
    writer: Option<&'out mut DxfWriter>,
    capture: Option<&'out mut PasteTrace>,
    pub trace_attached: bool,
    samples: Option<PlanEdit<'out>>,
    sample: Option<i32>,
    pub test: V,
    pub hit: *mut Json,
    pub owner: *mut Json,
    switches: Option<std::rc::Rc<json::Owned>>,
    pub selected: bool,
    pub selecting: bool,
    pub measuring: bool,
    pub fitting: bool,
    pub selection_only: bool,
    pub skip_owner: bool,
    pub overflow: bool,
    pub overlay: bool,
    pub dash: i32,
    entries: Vec<MarqueeEntry>,
    buckets: Vec<i32>,
    pub crossing: bool,
    pub centers: bool,
    pub candidates: [*mut Json; 128],
    pub scores: [f64; 128],
    pub hits: i32,
    pub region: Bounds,
    pub extent: Bounds,
    obstacles: Vec<FrameLabelBox>,
    pub note_budget: i32,
    pub hatch_budget: i32,
    pub collect: bool,
    pub openings: bool,
    pub has_roof: bool,
    pub roof_start: i32,
    pub roof_end: i32,
    pub spans: [i32; 4],
    pub icon_scale: f64,
    pub icon_origin: V,
}
impl Default for Draw<'_> {
    fn default() -> Self {
        Self {
            dc: Default::default(),
            writer: Default::default(),
            capture: Default::default(),
            trace_attached: Default::default(),
            samples: Default::default(),
            sample: Default::default(),
            test: Default::default(),
            hit: Default::default(),
            owner: Default::default(),
            switches: Default::default(),
            selected: Default::default(),
            selecting: Default::default(),
            measuring: Default::default(),
            fitting: Default::default(),
            selection_only: Default::default(),
            skip_owner: Default::default(),
            overflow: Default::default(),
            overlay: Default::default(),
            dash: Default::default(),
            entries: Default::default(),
            buckets: Default::default(),
            crossing: Default::default(),
            centers: Default::default(),
            candidates: [null_mut(); 128],
            scores: [0.0; 128],
            hits: Default::default(),
            region: Default::default(),
            extent: Default::default(),
            obstacles: Default::default(),
            note_budget: Default::default(),
            hatch_budget: Default::default(),
            collect: Default::default(),
            openings: Default::default(),
            has_roof: Default::default(),
            roof_start: Default::default(),
            roof_end: Default::default(),
            spans: Default::default(),
            icon_scale: Default::default(),
            icon_origin: Default::default(),
        }
    }
}

/// Views a C-owned buffer as a slice. A null pointer or a count below one
/// gives an empty slice, so empty tables need no special case.
///
/// # Safety
/// When `n > 0`, `p` must point to `n` initialized values that no one writes
/// while the slice is alive.
unsafe fn raw_slice<'a, T>(p: *const T, n: i32) -> &'a [T] {
    match usize::try_from(n) {
        // SAFETY: the caller guarantees `n` live values at `p`.
        Ok(len) if len > 0 && !p.is_null() => unsafe { std::slice::from_raw_parts(p, len) },
        _ => &[],
    }
}

/// Mutable form of [`raw_slice`].
///
/// # Safety
/// As for [`raw_slice`], and no other reference may reach the values while
/// the slice is alive.
unsafe fn raw_slice_mut<'a, T>(p: *mut T, n: i32) -> &'a mut [T] {
    match usize::try_from(n) {
        // SAFETY: the caller guarantees `n` live, unaliased values at `p`.
        Ok(len) if len > 0 && !p.is_null() => unsafe { std::slice::from_raw_parts_mut(p, len) },
        _ => &mut [],
    }
}

/// Every side of a closed ring in order, ending with the side from the last
/// point back to the first. An empty ring has no sides.
fn ring_sides(points: &[V]) -> impl Iterator<Item = (V, V)> + '_ {
    points
        .iter()
        .enumerate()
        .map(|(i, &a)| (a, points[(i + 1) % points.len()]))
}

/// Mean of a ring's points, added in order with one shared scale.
fn ring_mean(points: &[V]) -> V {
    let scale = 1.0 / points.len() as f64;
    points
        .iter()
        .fold(V::default(), |c, &p| add(c, mul(p, scale)))
}

/// First centroid of three consecutive ring points that `accept` takes. A
/// concave ring whose mean falls outside still gets an interior anchor.
fn ring_ear_anchor(points: &[V], mut accept: impl FnMut(V) -> bool) -> Option<V> {
    let n = points.len();
    (0..n)
        .map(|i| {
            mul(
                add(add(points[i], points[(i + 1) % n]), points[(i + 2) % n]),
                1.0 / 3.0,
            )
        })
        .find(|&p| accept(p))
}

/// Distance a ray from `c` along `u` travels before it leaves the ring, capped
/// at `limit`. Sides parallel to the ray are skipped.
fn ring_ray_reach(points: &[V], c: V, u: V, limit: f64) -> f64 {
    let mut span = limit;
    for (a, b) in ring_sides(points) {
        let dir = sub(b, a);
        let det = cross(u, dir);
        if fabs(det) < 1e-07 {
            continue;
        }
        let t = cross(sub(a, c), dir) / det;
        let w = cross(sub(a, c), u) / det;
        if t > 0.0 && w >= 0.0 && w <= 1.0 {
            span = fmin(span, t);
        }
    }
    span
}

/// Smaller of `best` and the distance from `pos` to the nearest ring side.
fn ring_clearance(points: &[V], pos: V, best: f64) -> f64 {
    ring_sides(points).fold(best, |best, (a, b)| {
        fmin(best, dist(pos, closest(pos, a, b)))
    })
}

/// Lowest and highest projection of the points on `axis`. No points gives an
/// inverted, infinite range.
fn axis_extent(points: &[V], axis: V) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &p| {
            let t = dot(p, axis);
            (fmin(lo, t), fmax(hi, t))
        })
}

/// Scales every point toward or away from `center`, in place.
fn scale_about(points: &mut [V], center: V, scale: f64) {
    for p in points {
        *p = add(center, mul(sub(*p, center), scale));
    }
}

/// Total length of an open polyline.
fn polyline_length(points: &[V]) -> f64 {
    points
        .windows(2)
        .fold(0.0, |sum, pair| sum + dist(pair[0], pair[1]))
}

/// Most points one stroke call receives.
const STROKE_RUN: usize = 4096;

/// Splits a long polyline into runs of at most [`STROKE_RUN`] points. Each run
/// starts on the last point of the one before, so the stroke has no gaps.
fn stroke_runs(points: &[V]) -> impl Iterator<Item = &[V]> {
    (0..points.len().saturating_sub(1))
        .step_by(STROKE_RUN - 1)
        .map(move |i| &points[i..points.len().min(i + STROKE_RUN)])
}

/// Forward-only cursor that finds stations at growing distances along an open
/// polyline without rescanning it.
struct PolylineWalk {
    /// End index of the segment under the cursor.
    j: usize,
    /// Path length up to the start of that segment.
    start: f64,
}

impl PolylineWalk {
    fn new() -> Self {
        Self { j: 1, start: 0.0 }
    }

    /// Point at path distance `wanted` and the unit direction of its segment.
    /// A polyline with fewer than two points has no stations.
    fn station(&mut self, points: &[V], wanted: f64) -> Option<(V, V)> {
        if points.len() < 2 {
            return None;
        }
        while self.j < points.len() - 1 {
            let step = dist(points[self.j - 1], points[self.j]);
            // Written as a negated less-than so a NaN step stops the walk,
            // as the drawing loop always did.
            if !(self.start + step < wanted) {
                break;
            }
            self.start += step;
            self.j += 1;
        }
        let u = unit(sub(points[self.j], points[self.j - 1]));
        Some((add(points[self.j - 1], mul(u, wanted - self.start)), u))
    }
}

/// Most label boxes one drawing pass records for collision tests.
const OBSTACLE_LIMIT: i32 = 8192;
/// Most objects one marquee pass tracks before asking for a smaller area.
const MARQUEE_LIMIT: i32 = 262_144;
/// Most objects a selection may hold.
const SELECTION_LIMIT: i32 = 4096;

impl Draw<'_> {
    fn select_sample(&mut self, layer: Option<&CStr>) {
        self.sample = None;
        let (Some(root), Some(name)) =
            (self.samples.as_mut(), layer.filter(|name| !name.is_empty()))
        else {
            return;
        };
        if root.ensure_object(name).view().is_null() {
            return;
        }
        // Appending another layer can move the child array. Keep a slot,
        // then borrow that sample afresh for a single stroke or label.
        self.sample = root
            .view()
            .children()
            .position(|row| row.key() == Some(name))
            .and_then(|i| i32::try_from(i).ok());
    }

    fn current_sample(&mut self) -> Option<PlanEdit<'_>> {
        let index = self.sample?;
        Some(self.samples.as_mut()?.at(index))
    }

    fn obstacles(&self) -> &[FrameLabelBox] {
        &self.obstacles
    }

    /// Boxes recorded between two saved counts, clamped to those present.
    fn obstacle_span(&self, lo: i32, hi: i32) -> &[FrameLabelBox] {
        let all = self.obstacles();
        let hi = usize::try_from(hi).unwrap_or(0).min(all.len());
        let lo = usize::try_from(lo).unwrap_or(0).min(hi);
        &all[lo..hi]
    }

    /// Recorded boxes with the label search budget, borrowed together so a
    /// search can spend budget while it scans.
    fn obstacle_budget(&mut self) -> (&[FrameLabelBox], &mut i32) {
        (&self.obstacles, &mut self.note_budget)
    }

    fn add_obstacle(&mut self, item: FrameLabelBox) {
        if (!self.collect && !self.openings) || self.obstacles.len() >= OBSTACLE_LIMIT as usize {
            return;
        }
        if self.obstacles.capacity() == 0 {
            self.obstacles.reserve_exact(64);
        }
        self.obstacles.push(item);
    }

    fn entry(&mut self, object: *mut Json) -> Option<&mut MarqueeEntry> {
        if object.is_null() || self.overflow {
            return None;
        }
        if let Some(i) = marquee_find(&self.entries, &self.buckets, object) {
            return self.entries.get_mut(i);
        }
        let i = self.entries.len();
        if i == self.buckets.len() {
            if i >= MARQUEE_LIMIT as usize {
                self.overflow = true;
                return None;
            }
            let capacity = (2 * i).max(64);
            self.entries.reserve_exact(capacity - i);
            self.buckets.resize(capacity, 0);
            marquee_relink(&mut self.entries, &mut self.buckets);
        }
        let slot = marquee_bucket(object, self.buckets.len());
        self.entries.push(MarqueeEntry {
            object,
            next: self.buckets[slot],
            ..Default::default()
        });
        self.buckets[slot] = i as i32 + 1;
        self.entries.last_mut()
    }

    /// Hit candidates, nearest first.
    fn ranked(&self) -> &[*mut Json] {
        let n = usize::try_from(self.hits).unwrap_or(0);
        &self.candidates[..n.min(self.candidates.len())]
    }
}

fn rgb(c: u32) -> u32 {
    return ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8)) as u32)
        | (((c as u8) as u32) << 16));
}

fn display_color(d: &Draw, mut ink: u32) -> u32 {
    if ink == 4294967295u32 || d.overlay {
        return ink;
    }
    if app().monochrome.get() {
        ink = grayscale(ink);
    }
    palette_ink(ink, &PALETTE.get())
}

fn px(x: f64) -> i32 {
    return clamp(round(x), -8000000i32 as f64, 8000000.0f64) as i32;
}

fn pixel(q: V) -> tagPOINT {
    let a: V = screen(q);
    return tagPOINT {
        x: px(a.x),
        y: px(a.y),
    };
}

/// Inserts `owner` into the first `n` ranked hits, nearest first, keeping
/// each owner once. A repeated owner moves only when it comes closer. When
/// the list is full the farthest hit drops off. Returns the new count, or
/// `None` when nothing changed.
fn rank_hit(
    candidates: &mut [*mut Json],
    scores: &mut [f64],
    n: usize,
    owner: *mut Json,
    distance: f64,
) -> Option<usize> {
    let cap = candidates.len().min(scores.len());
    let mut n = n.min(cap);
    if let Some(i) = candidates[..n].iter().position(|&c| c == owner) {
        if distance >= scores[i] {
            return None;
        }
        candidates.copy_within(i + 1..n, i);
        scores.copy_within(i + 1..n, i);
        n -= 1;
    }
    // A new hit goes ahead of equal distances, and NaN stops the scan.
    let i = scores[..n]
        .iter()
        .position(|s| s.partial_cmp(&distance) != Some(std::cmp::Ordering::Less))
        .unwrap_or(n);
    if i >= cap {
        return None;
    }
    if n < cap {
        n += 1;
    }
    candidates.copy_within(i..n - 1, i + 1);
    scores.copy_within(i..n - 1, i + 1);
    candidates[i] = owner;
    scores[i] = distance;
    Some(n)
}

fn hit_score(d: &mut Draw, distance: f64) {
    if d.owner.is_null() {
        return;
    }
    let n = usize::try_from(d.hits).unwrap_or(0);
    if let Some(n) = rank_hit(&mut d.candidates, &mut d.scores, n, d.owner, distance) {
        d.hits = n as i32;
        d.hit = d.candidates[0];
    }
}

/* Measure the same primitives the plan view uses. Colors are sampled
before display theme conversion. Weights and text heights use their
most frequent value so a single outline need not define a layer. */

fn sample_ink(sample: &mut PlanEdit<'_>, key: &CStr, ink: u32) {
    if ink == u32::MAX || !sample.view().field(key).is_null() {
        return;
    }
    let color = CString::new(format!("#{:06x}", rgb(ink))).unwrap_or_default();
    sample.set_text(key, &color);
}

#[test]
fn layer_samples_borrow_the_current_slot_after_growth() {
    let mut tree = json::Owned::empty_object();
    {
        let mut draw = Draw {
            samples: Some(tree.edit()),
            ..Default::default()
        };
        draw.select_sample(Some(c"walls"));
        draw.current_sample().unwrap().set_flag(c"hatched", true);
        for i in 0..130 {
            let name = CString::new(format!("extra{i}")).unwrap();
            draw.select_sample(Some(&name));
            draw.current_sample()
                .unwrap()
                .set_number(c"value", f64::from(i));
        }
        draw.select_sample(None);
        assert!(draw.current_sample().is_none());
        draw.select_sample(Some(c"walls"));
        let sample = draw.current_sample().unwrap();
        assert!(sample.view().flag(c"hatched"));
        assert!(!sample.view().has(c"value"));
    }
    assert_eq!(tree.view().field(c"extra129").num(c"value"), 129.);
}

fn sample_mode(sample: &mut PlanEdit<'_>, field: &CStr, histogram: &CStr, n: i32) {
    let key = decimal_key(f64::from(n));
    let mut counts = sample.ensure_object(histogram);
    let count = counts.view().num(&key) + 1.;
    counts.set_number(&key, count);
    if count > counts.view().num(c"peak") {
        counts.set_number(c"peak", count);
        sample.set_number(field, f64::from(n));
    }
}

fn sample_stroke(mut sample: PlanEdit<'_>, dash: i32, ink: u32, fill: u32, width: i32) {
    const STYLES: [&CStr; 5] = [c"Solid", c"Dashed", c"Dotted", c"Center", c"Hidden"];
    sample_ink(&mut sample, c"color", ink);
    sample_ink(&mut sample, c"fill", fill);
    if ink == u32::MAX || width <= 0 {
        return;
    }
    if sample.view().field(c"lineStyle").is_null() {
        sample.set_text(c"lineStyle", STYLES[dash.clamp(0, 4) as usize]);
    }
    sample_mode(&mut sample, c"weight", c"weights", width.min(128));
}

/* Collect the geometry for each object before applying a selection modifier.
Its drawing, label and callout can arrive in separate passes. */

fn marquee_hash(o: *mut Json) -> u32 {
    let key: usize = o as usize;
    (((key >> 4) ^ (key >> 17)) as u32).wrapping_mul(2654435761)
}

/// Chain for `o` in a table of `heads` buckets, a power of two.
fn marquee_bucket(o: *mut Json, heads: usize) -> usize {
    marquee_hash(o) as usize & (heads - 1)
}

/// Finds `o` in the chained table. Links are 1-based and 0 ends a chain.
fn marquee_find(entries: &[MarqueeEntry], buckets: &[i32], o: *mut Json) -> Option<usize> {
    if buckets.is_empty() {
        return None;
    }
    let mut link = buckets[marquee_bucket(o, buckets.len())];
    while link > 0 {
        let i = (link - 1) as usize;
        let e = entries.get(i)?;
        if e.object == o {
            return Some(i);
        }
        link = e.next;
    }
    None
}

/// Rebuilds every chain after the bucket array changes size.
fn marquee_relink(entries: &mut [MarqueeEntry], buckets: &mut [i32]) {
    buckets.fill(0);
    if buckets.is_empty() {
        return;
    }
    let heads = buckets.len();
    for (i, e) in entries.iter_mut().enumerate() {
        let head = &mut buckets[marquee_bucket(e.object, heads)];
        e.next = *head;
        *head = i as i32 + 1;
    }
}

fn overlaps_axis(origin: f64, delta: f64, lo: f64, hi: f64, range: &mut Range1) -> bool {
    if delta.abs() < 1e-12 {
        return origin >= lo && origin <= hi;
    }
    let a = (lo - origin) / delta;
    let b = (hi - origin) / delta;
    range.lo = range.lo.max(a.min(b));
    range.hi = range.hi.min(a.max(b));
    range.lo <= range.hi
}

fn touches_box(r: Bounds, points: &[V], closed: bool) -> bool {
    let Some(&last) = points.last() else {
        return false;
    };
    let mut a = last;
    for (i, &b) in points.iter().enumerate() {
        if closed || i != 0 {
            let delta = sub(b, a);
            let mut range = Range1 { lo: 0.0, hi: 1.0 };
            if overlaps_axis(a.x, delta.x, r.lo.x, r.hi.x, &mut range)
                && overlaps_axis(a.y, delta.y, r.lo.y, r.hi.y, &mut range)
            {
                return true;
            }
        }
        a = b;
    }
    closed && points.len() >= 3 && crate::geometry::contains(points, r.lo)
}

fn marquee_geometry(d: &mut Draw, points: &[V], closed: bool) {
    let (crossing, region) = (d.crossing, d.region);
    let Some(e) = d.entry(d.owner) else {
        return;
    };
    if crossing {
        e.touch |= touches_box(region, points, closed);
    } else {
        for &p in points {
            grow(&mut e.box_, p);
        }
    }
}

// A paste keeps at most 1 MiB of linework. No native pointer is retained
// while measuring, even when another caller asks to extend a previous trace.
#[derive(Default)]
struct PasteTrace {
    segments: Vec<[V; 2]>,
    prior: usize,
    limited: bool,
    links: PasteLinks,
}

impl PasteTrace {
    const LIMIT: usize = 65_536;

    fn start(outline: &PasteOutline) -> Option<Self> {
        let prior = usize::try_from(outline.n).ok()?;
        (prior <= Self::LIMIT
            && prior % 2 == 0
            && outline.n <= outline.capacity
            && (outline.capacity == 0 || !outline.points.is_null()))
        .then_some(Self {
            prior,
            limited: outline.limited,
            ..Default::default()
        })
    }

    fn path(&mut self, points: &[V], closed: bool) {
        if self.limited || points.len() < 2 {
            return;
        }
        let count = points.len() - 1 + usize::from(closed);
        let available = (Self::LIMIT - self.prior) / 2 - self.segments.len();
        if count > available {
            self.limited = true;
            return;
        }
        self.segments
            .extend(points.windows(2).map(|pair| [pair[0], pair[1]]));
        if closed {
            self.segments.push([points[points.len() - 1], points[0]]);
        }
    }

    /// # Safety
    /// The destination is still the exclusively owned CRT buffer supplied
    /// to start, or an empty outline for a newly captured selection.
    unsafe fn finish(self, outline: &mut PasteOutline) {
        outline.limited = self.limited;
        let points = self.segments.as_flattened();
        if points.is_empty() {
            return;
        }
        let end = self.prior + points.len();
        let grow = end.next_power_of_two().max(64);
        if outline.points.is_null() {
            outline.points = json::crt_copy_with_capacity(points, grow);
            outline.capacity = grow as i32;
        } else {
            if end > outline.capacity as usize {
                // SAFETY: the caller owns the prefix and grow is bounded by LIMIT.
                outline.points =
                    unsafe { resize(outline.points.cast(), grow * size_of::<V>()) }.cast();
                outline.capacity = grow as i32;
            }
            // SAFETY: the buffer has space for end points and cannot overlap
            // the fresh vector. Publish the new count only after this copy.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    points.as_ptr(),
                    outline.points.add(self.prior),
                    points.len(),
                )
            };
        }
        outline.n = end as i32;
    }

    /// # Safety
    /// The editor still owns the stated initialized prefix. Copy it before
    /// calling Windows so that a replacement cannot free an active borrow.
    unsafe fn snapshot(outline: &PasteOutline) -> Vec<[V; 2]> {
        if outline.limited || outline.n == 0 || Self::start(outline).is_none() {
            return Vec::new();
        }
        // SAFETY: non-null, even count within capacity and the trace limit.
        unsafe { raw_slice(outline.points, outline.n) }
            .as_chunks::<2>()
            .0
            .to_vec()
    }
}

/// Some shapes fill only part of a fixed array. Reject a corrupt count
/// before it can be passed to a native drawing or export function.
fn vertex_prefix(points: &[V], count: i32) -> &[V] {
    points.get(..count as usize).unwrap_or_default()
}

#[derive(Clone, Copy)]
struct PlanPick {
    at: V,
    zoom: f64,
    radius: f64,
}

impl PlanPick {
    fn new(at: V, zoom: f64, prefs: PlanRef<'_>) -> Self {
        Self {
            at,
            zoom,
            radius: clamp(prefs.number(c"snapRadius", 12.), 1., 80.),
        }
    }

    fn distances(
        self,
        points: &[V],
        closed: bool,
        filled: bool,
        width: i32,
        mut hit: impl FnMut(f64),
    ) {
        let [first, .., last] = points else {
            return;
        };
        if closed && filled && geometry::contains(points, self.at) {
            hit(0.);
        }
        let tolerance = self.radius.max(f64::from(width) * 0.5);
        let mut test = |a: V, b: V| {
            let c = closest(self.at, a, b);
            let distance = dist(c, self.at) * self.zoom;
            if distance <= tolerance {
                hit(distance);
            }
        };
        if closed {
            test(*first, *last);
        }
        for pair in points.windows(2) {
            test(pair[1], pair[0]);
        }
    }
}

#[test]
fn path_picking_counts_fills_closing_edges_and_stroke_width() {
    let pick = PlanPick {
        at: v(0., 0.),
        radius: 1.,
        zoom: 2.,
    };
    let path = [v(-10., 0.), v(0., 10.), v(10., 0.)];
    let mut hits = Vec::new();
    pick.distances(&path, false, false, 1, |d| hits.push(d));
    pick.distances(&path[..1], true, true, 1, |d| hits.push(d));
    assert!(hits.is_empty());
    pick.distances(&path, true, false, 1, |d| hits.push(d));
    assert_eq!(hits, [0.]);
    let inside = PlanPick {
        at: v(0., 2.),
        ..pick
    };
    inside.distances(&path, true, true, 1, |d| hits.push(d));
    inside.distances(&path, true, false, 8, |d| hits.push(d));
    assert_eq!(hits, [0., 0., 4.]);
}

/// # Safety
/// The editor exclusively lends a live draw pass for this call.
unsafe fn path(d: *mut Draw, points: &[V], closed: bool, ink: u32, fill: u32, width: i32) {
    unsafe { PlanCanvas::bind(&mut *d) }.path(points, closed, ink, fill, width);
}

fn path_pen(ink: u32, width: i32, dash: i32, selected: bool) -> Option<Pen> {
    if selected {
        return Pen::solid(ui_px(2), PALETTE.get().line);
    }
    let mut pattern = match dash {
        1 => [9, 5, 0, 0],
        2 => [2, 3, 0, 0],
        3 => [16, 4, 3, 4],
        4 => [5, 4, 0, 0],
        _ => [0; 4],
    };
    if pattern[0] != 0 {
        let lengths = &mut pattern[..if dash == 3 { 4 } else { 2 }];
        if !app().printing.get() {
            for n in lengths.iter_mut() {
                *n = ui_px(*n as i32) as u32;
            }
        }
        if let Some(pen) = Pen::pattern(width, ink, lengths) {
            return Some(pen);
        }
    }
    if ink == u32::MAX {
        Pen::invisible(width)
    } else {
        Pen::solid(width, ink)
    }
}

unsafe fn segment(d: *mut Draw, a: V, b: V, ink: u32, width: i32) {
    let q: [V; 2] = [a, b];
    path(d, &q, false, ink, 4294967295u32, width);
}

// The new clipboard is private until capture succeeds. Index the IDs once
// so that tracing a selection need not read the previous editor clipboard.
#[derive(Default)]
struct PasteLinks {
    groups: std::collections::HashMap<&'static CStr, std::collections::HashSet<CString>>,
    external: std::collections::HashSet<CString>,
}

impl PasteLinks {
    fn read(clip: PlanRef<'_>) -> Self {
        let groups = [c"walls", c"objects", c"skylights", c"dormers", c"wires"]
            .into_iter()
            .map(|name| {
                (
                    name,
                    clip.field(name)
                        .children()
                        .map(|row| row.id().to_owned())
                        .collect(),
                )
            })
            .collect();
        let flags = clip.field(c"externalDevices");
        let external = flags
            .children()
            .filter_map(|row| row.key())
            .filter(|name| flags.flag(name))
            .map(CStr::to_owned)
            .collect();
        Self { groups, external }
    }
}

/// Find attachments that travel with a copied object. A wire connected
/// to an external device does not travel with the selected geometry.
fn trace_attachment(
    drawing: PlanRef<'_>,
    clipboard: &PasteLinks,
    item: PlanRef<'_>,
    chosen: impl Fn(PlanRef<'_>) -> bool,
) -> bool {
    if item.is_null() {
        return false;
    }
    let copied = |group: &CStr, id: &CStr| {
        clipboard
            .groups
            .get(group)
            .is_some_and(|rows| rows.contains(id))
    };
    let id = item.id();
    if item.has(c"wallId") && copied(c"walls", item.text(c"wallId"))
        || item.has(c"a") && item.has(c"thickness") && copied(c"walls", id)
        || item.has(c"elecWall") && copied(c"objects", id)
        || item.has(c"planeId") && (copied(c"skylights", id) || copied(c"dormers", id))
    {
        return true;
    }
    if item.has(c"from") && item.has(c"to") && copied(c"wires", id) {
        let external = &clipboard.external;
        if !external.contains(item.text(c"from")) && !external.contains(item.text(c"to")) {
            return true;
        }
    }
    let host = item.field(c"host").id();
    !host.is_empty() && chosen(drawing.field(c"objects").find_id(host))
}

#[derive(Default)]
struct DrawingLayer<'a> {
    key: Option<&'a CStr>,
    locked: bool,
}

impl<'a> DrawingLayer<'a> {
    fn resolve(
        lib: PlanRef<'a>,
        drawing: PlanRef<'a>,
        references: PlanRef<'a>,
        item: PlanRef<'a>,
        preview: bool,
        explicit: Option<&'a CStr>,
    ) -> Self {
        if item.is_null() && explicit.is_none() {
            return Self::default();
        }
        let group = entity_location(drawing, item)
            .map(|(group, _)| group)
            .unwrap_or_else(|| {
                if !item.is_null()
                    && references
                        .field(c"roomTags")
                        .child_index(item.as_ptr().cast_mut())
                        .is_some()
                {
                    c"roomTags"
                } else {
                    c""
                }
            });
        let primary = if preview {
            c"framing"
        } else {
            group_layer_name(lib, drawing, group, item)
        };
        let effective =
            |base: &'a CStr| assigned_layer(drawing, group, item, Some(base)).unwrap_or(base);
        let key = effective(explicit.unwrap_or(primary));
        let locks = drawing.field(c"layerLocks");
        let locked = |key: &CStr| !key.is_empty() && locks.flag(key);
        // A label or other secondary layer may be locked independently
        // of the object that owns it. Either lock suppresses a hit.
        let blocked =
            locked(key) || explicit.is_some() && !item.is_null() && locked(effective(primary));
        Self {
            key: Some(key),
            locked: blocked,
        }
    }
}

/// # Safety
/// The drawing pass exclusively owns the sample tree and writer, separate
/// from the read-only plan and clipboard. An item identity borrowed here
/// must remain valid until the caller consumes the resulting hits.
unsafe fn owner_layer(d: *mut Draw, o: *mut Json, layer: Option<&CStr>) {
    let editor = app();
    let (d, item, drawing) = unsafe { (&mut *d, PlanRef::from_raw(o), PlanRef::from_raw(plan())) };
    let hit = d.dc.is_null() && !d.measuring;
    let details = d.samples.is_some() || d.writer.is_some();
    let needs_layer = details || hit && drawing.field(c"layerLocks").count() != 0;
    let library = if needs_layer {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    let resolved = if needs_layer {
        let references = unsafe { PlanRef::from_raw(editor.room_refs.get()) };
        DrawingLayer::resolve(
            library,
            drawing,
            references,
            item,
            !o.is_null() && o == editor.preview_member.get(),
            layer,
        )
    } else {
        DrawingLayer::default()
    };
    d.owner = if hit && resolved.locked {
        null_mut()
    } else {
        o
    };
    d.select_sample(resolved.key);
    if let Some(writer) = d.writer.as_deref_mut() {
        let source = item.text(c"dxfLayer");
        if source.is_empty() {
            writer.plan_layer(library, drawing, resolved.key.unwrap_or(c"0"))
        } else {
            writer.select_layer(source)
        }
    }
    let chosen = |row: PlanRef<'_>| editor.contains_item(row.as_ptr().cast_mut());
    let primary = chosen(item);
    if d.selection_only {
        d.skip_owner = !primary;
        d.trace_attached = d.skip_owner
            && d.capture
                .as_ref()
                .is_some_and(|trace| trace_attachment(drawing, &trace.links, item, chosen));
    }
    d.selected = !d.selecting
        && !editor.printing.get()
        && (primary
            || item.flag(c"foundationAuto")
                && item.is(c"kind", c"foundation")
                && chosen(drawing.field(c"foundation")));
}

/// # Safety
/// Same active pass and item lifetime as owner_layer.
unsafe fn owner(d: *mut Draw, o: *mut Json) {
    unsafe { owner_layer(d, o, None) }
}

#[test]
fn copied_attachments_distinguish_hosts_and_external_endpoints() {
    let drawing = json::Owned::from_bytes(br#"{"objects":[{"id":"host"}]}"#).unwrap();
    let clip=json::Owned::from_bytes(br#"{"walls":[{"id":"W"}],"wires":[{"id":"wire"}],"externalDevices":{"B":true},"skylights":[{"id":"sky"}]}"#).unwrap();
    let traced = |s: &str| {
        let item = json::Owned::from_bytes(s.as_bytes()).unwrap();
        trace_attachment(
            drawing.view(),
            &PasteLinks::read(clip.view()),
            item.view(),
            |row| row.id() == c"host",
        )
    };
    assert!(traced(r#"{"wallId":"W"}"#));
    assert!(!traced(r#"{"wallId":"gone"}"#));
    assert!(traced(r#"{"id":"sky","planeId":"P"}"#));
    assert!(traced(r#"{"host":{"id":"host"}}"#));
    assert!(!traced(r#"{"host":{"id":"retired"}}"#));
    assert!(traced(r#"{"id":"wire","from":"A","to":"C"}"#));
    assert!(!traced(r#"{"id":"wire","from":"A","to":"B"}"#));
}

#[test]
fn hit_testing_honors_both_the_primary_and_the_label_layer() {
    let mut drawing =
        json::Owned::from_bytes(br#"{"walls":[{"id":"w"}],"layerLocks":{"labels":true}}"#).unwrap();
    let resolve = |plan: PlanRef<'_>, explicit: &CStr| {
        let row = plan.field(c"walls").at(0);
        DrawingLayer::resolve(
            PlanRef::empty(),
            plan,
            PlanRef::empty(),
            row,
            false,
            Some(explicit),
        )
        .locked
    };
    assert!(resolve(drawing.view(), c"labels"));
    assert!(!resolve(drawing.view(), c"details"));
    drawing.edit().field(c"layerLocks").set_flag(c"walls", true);
    assert!(resolve(drawing.view(), c"details"));
}

fn preview_ring(q: &mut Vec<V>, handle: i32, a: V, b: V) {
    if handle < 100 {
        for point in q {
            *point = add(*point, sub(b, a));
        }
    } else {
        let i = ((handle - 100) / 2) as usize;
        if i < q.len() {
            if handle % 2 != 0 {
                q.insert(i + 1, b);
            } else {
                q[i] = b;
            }
        }
    }
}

/// Composite catalog RGBA colors over white paper before packing the
/// three channels in Windows order. Hex colors use the shared parser.
fn symbol_color(s: &CStr, fallback: u32) -> u32 {
    fn rgba(s: &[u8]) -> Option<u32> {
        let mut channels = s.strip_prefix(b"rgba(")?.splitn(4, |&b| b == b',');
        let mut rgb = [0; 3];
        for component in &mut rgb {
            *component = std::str::from_utf8(channels.next()?)
                .ok()?
                .trim_start()
                .parse::<i32>()
                .ok()?;
        }
        let opacity = std::str::from_utf8(channels.next()?).ok()?.trim_start();
        let end = opacity
            .find(|c: char| !matches!(c, '+' | '-' | '.' | 'e' | 'E' | '0'..='9'))
            .unwrap_or(opacity.len());
        let alpha = opacity.get(..end)?.parse::<f64>().ok()?.clamp(0., 1.);
        let [red, green, blue] = rgb.map(|v| (255. - (255. - f64::from(v)) * alpha).round() as u8);
        Some(u32::from_le_bytes([red, green, blue, 0]))
    }
    rgba(s.to_bytes()).unwrap_or_else(|| rgb(parse_color(s.to_bytes(), true).unwrap_or(fallback)))
}

#[test]
fn catalog_colors_keep_alpha_channel_order_and_clamp_extreme_inputs() {
    assert_eq!(symbol_color(c"rgba(240, 40, 20, .5)", 0), 0x8a94f8);
    assert_eq!(symbol_color(c"rgba(1,2,3,1e1)", 0), 0x030201);
    assert_eq!(symbol_color(c"rgba(3,4,5,-1)", 0), 0xffffff);
    assert_eq!(symbol_color(c"rgba(-2147483648,260,0,1)", 0), 0x00ff00);
    assert_eq!(symbol_color(c"rgba(1,,3,.1)", 0x0024ee), 0xee2400);
    assert_eq!(symbol_color(c"#abc", 0), 0xccbbaa);
}

struct Canopy {
    center: V,
    x: V,
    y: V,
    radius: f64,
    rot: f64,
    seed: u32,
}

impl Canopy {
    fn new(item: PlanRef<'_>, species: PlanRef<'_>) -> Option<Self> {
        let rx = item.num(c"width") * 0.5;
        let ry = item.num(c"depth") * 0.5;
        if rx <= 0. || ry <= 0. {
            return None;
        }
        let axis = rotate(v(1., 0.), item.num(c"rotation"));
        let key = match item.id().to_bytes() {
            b"" | b"thumb" | b"preview" => species.id(),
            _ => item.id(),
        };
        let seed = seed_for_plant(key) ^ 1540483477;
        Some(Self {
            center: item.xy(),
            x: mul(axis, if item.flag(c"mirrored") { -rx } else { rx }),
            y: mul(perp(axis), ry),
            radius: rx.min(ry),
            rot: 0.,
            seed: if seed == 0 { 2654435769 } else { seed },
        })
    }

    fn point(&self, angle: f64, r: f64) -> V {
        add(
            self.center,
            add(mul(self.x, cos(angle) * r), mul(self.y, sin(angle) * r)),
        )
    }

    fn random(&mut self) -> f64 {
        mulberry_next(&mut self.seed)
    }

    fn flowers(
        &mut self,
        canvas: &mut PlanCanvas<'_, '_>,
        ink: u32,
        n: usize,
        reach: f64,
        size: f64,
    ) {
        if ink == u32::MAX {
            return;
        }
        for _ in 0..n {
            let a = self.random() * 2. * std::f64::consts::PI;
            let r = sqrt(self.random()) * reach;
            canvas.disk(self.point(a, r), size * self.radius, 0xbfbfbf, ink, 1);
        }
    }

    /// The largest crown has sixteen lobes with eight samples each.
    fn outline(
        &mut self,
        canvas: &mut PlanCanvas<'_, '_>,
        n: usize,
        ink: u32,
        fill: u32,
        mut radius: impl FnMut(&mut Self, usize, f64) -> f64,
    ) {
        let mut points = [V::default(); 128];
        let Some(points) = points.get_mut(..n) else {
            return;
        };
        for (i, point) in points.iter_mut().enumerate() {
            let a = plant_angle(i, n);
            let r = radius(self, i, a);
            *point = self.point(self.rot + a, r);
        }
        canvas.closed(points, ink, fill, 1);
    }

    fn fronds(
        &self,
        canvas: &mut PlanCanvas<'_, '_>,
        palm: bool,
        form: &CStr,
        edge: u32,
        fill: u32,
        detail: u32,
    ) {
        let fan = form == c"palm-fan";
        let (n, steps, width) = match (palm, form.to_bytes()) {
            (true, b"palm-fan") => (11, 7, 0.32),
            (true, _) => (9, 7, 0.16),
            (_, b"fern") => (9, 8, 0.18),
            _ => (7, 8, 0.35),
        };
        let reach = if palm { 1. } else { 0.98 };
        for i in 0..n {
            let a = self.rot + plant_angle(i, n);
            let mut points = [V::default(); 16];
            let leaf = &mut points[..2 * steps];
            let (front, back) = leaf.split_at_mut(steps);
            front[0] = self.point(a, if palm { 0.08 } else { 0.05 });
            back[0] = self.point(a, reach);
            for (k, (left, right)) in front[1..]
                .iter_mut()
                .zip(back[1..].iter_mut().rev())
                .enumerate()
            {
                let t = (k + 1) as f64 / steps as f64;
                let delta = width * sin(std::f64::consts::PI * t) * if fan { t } else { 1. };
                *left = self.point(a + delta, t * reach);
                *right = self.point(a - delta, t * reach);
            }
            canvas.closed(leaf, edge, fill, 1);
            if palm {
                canvas.line(leaf[0], leaf[steps], detail, 1);
            }
        }
    }
}

fn plant_angle(i: usize, n: usize) -> f64 {
    (i as f64 / n as f64) * 2. * std::f64::consts::PI
}

fn plant_fill(props: PlanRef<'_>, base: u32, opacity: f64) -> u32 {
    match props.text(c"fill").to_bytes() {
        b"none" => u32::MAX,
        hex @ [b'#', ..] => blend_color(
            0xffffff,
            rgb(parse_color(hex, true).unwrap_or(8037212)),
            0.32,
        ),
        _ => blend_color(0xffffff, base, opacity),
    }
}

fn flower_ink(species: PlanRef<'_>) -> u32 {
    rgb(match species.text(c"flower").to_bytes() {
        b"flower-white" => 15921127,
        b"flower-pink" => 14978993,
        b"flower-red" => 13117498,
        b"flower-purple" => 9200826,
        b"flower-blue" => 7114712,
        b"flower-yellow" => 15711788,
        b"flower-orange" => 15501868,
        b"grass-plume" => 13480831,
        _ => return u32::MAX,
    })
}

fn plant_shape<'a>(kind: &CStr, species: PlanRef<'a>) -> (&'a CStr, &'a CStr) {
    match kind.to_bytes() {
        b"deciduous" => (c"deciduous-tree", c"round"),
        b"conifer" => (c"evergreen-tree", c"conical"),
        b"palm" => (c"palm", c"palm-fan"),
        b"shrub" => (c"shrub", c"mound"),
        b"perennial" => (c"perennial", c"hosta"),
        b"grass" => (c"grass", c"grass"),
        b"groundcover" => (c"groundcover", c"mat"),
        _ => (species.text(c"type"), species.text(c"form")),
    }
}

fn plant_symbol(canvas: &mut PlanCanvas<'_, '_>, item: PlanRef<'_>, species: PlanRef<'_>) {
    use std::f64::consts::PI;
    let Some(mut c) = Canopy::new(item, species) else {
        return;
    };
    let props = item.field(c"props");
    let kind = props.text(c"symbol");
    let (group, form) = plant_shape(kind, species);
    let center = c.center;
    let r = c.radius;
    let tree = rgb(4944692);
    let conifer = rgb(3103290);
    let shrub = rgb(5405242);
    let trunk = rgb(5981750);
    let detail = blend_color(0xffffff, 0x2d5a3c, 0.55);
    let green = rgb(8037212);
    let fill = plant_fill(props, green, 0.2);

    if kind == c"circle" {
        canvas.disk(center, r, tree, fill, 1);
        for dir in [c.x, c.y] {
            let arm = mul(dir, 0.15);
            canvas.line(sub(center, arm), add(center, arm), tree, 1);
        }
        return;
    }
    if !canvas.on_dc() {
        let edge: [V; 48] = std::array::from_fn(|i| c.point(2. * PI * i as f64 / 48., 1.));
        canvas.closed(&edge, tree, green, 1);
        return;
    }
    // The placement seed and draw order determine each plant's appearance.
    c.rot = c.random() * PI * 2.;
    let needle = plant_fill(props, 0x4e704a, 0.24);
    let bush = plant_fill(props, green, 0.3);
    let flower = flower_ink(species);
    let evergreen = group == c"evergreen-tree";
    if group == c"deciduous-tree" || (evergreen && form == c"oval") {
        let spread = item.num(c"width").max(item.num(c"depth")) * 0.5;
        let n = if evergreen {
            12
        } else {
            clamp(round(9. + spread / 60.), 9., 16.) as usize
        };
        let (edge, wash, base, lobe) = if evergreen {
            (conifer, needle, 0.84, 0.16)
        } else {
            (tree, fill, 0.86, 0.14)
        };
        c.outline(canvas, 8 * n, edge, wash, |_, _, a| {
            base + lobe * sin(n as f64 * a * 0.5).abs()
        });
        if !evergreen {
            let arms = 5 + (c.random() * 3.) as usize;
            for i in 0..arms {
                let a = c.rot + plant_angle(i, arms) + (c.random() - 0.5) * 0.5;
                let mid = a + (c.random() - 0.5) * 0.35;
                let tip = a + (c.random() - 0.5) * 0.3;
                canvas.polyline(&[center, c.point(mid, 0.3), c.point(tip, 0.58)], detail, 1);
            }
        }
        canvas.disk(center, 1.5_f64.max(r * 0.05), trunk, trunk, 1);
        if evergreen {
            c.flowers(canvas, flower, 8, 0.75, 0.06);
        } else {
            c.flowers(
                canvas,
                flower,
                clamp(round(10. + r / 12.), 10., 256.) as usize,
                0.8,
                0.045,
            );
        }
    } else if evergreen && form == c"columnar" {
        c.outline(canvas, 48, conifer, needle, |_, _, a| {
            0.9 + 0.1 * sin(4. * a).abs()
        });
        for i in 0..6 {
            let a = c.rot + plant_angle(i, 6);
            canvas.line(c.point(a, 0.15), c.point(a + 0.3, 0.75), detail, 1);
        }
    } else if evergreen || (group == c"shrub" && form == c"conical") {
        let n = if !evergreen {
            12
        } else if form == c"pine" {
            14
        } else {
            18
        };
        c.outline(canvas, 2 * n, conifer, needle, |c, i, _| {
            if i % 2 == 0 {
                1.
            } else if evergreen {
                0.68 + c.random() * 0.06
            } else {
                0.72
            }
        });
        let (inner, outer) = if evergreen { (0.08, 0.92) } else { (0.1, 0.9) };
        for i in 0..n {
            let a = c.rot + plant_angle(i, n);
            canvas.line(c.point(a, inner), c.point(a, outer), detail, 1);
        }
        if evergreen {
            canvas.disk(center, 1.5_f64.max(r * 0.05), trunk, trunk, 1);
        }
    } else if group == c"shrub" {
        let n = 7 + (c.random() * 3.) as usize;
        let mut offsets = [0.; 9];
        let jitter = &mut offsets[..n];
        for scale in jitter.iter_mut() {
            *scale = 0.9 + c.random() * 0.1;
        }
        c.outline(canvas, n * 9, shrub, bush, |_, _, a| {
            let count = n as f64;
            let k = fmod(a / (2. * PI) * count + count, count) as usize;
            jitter[k % jitter.len()] * (0.84 + 0.16 * sin(count * a * 0.5).abs())
        });
        canvas.disk(center, 0.8_f64.max(r * 0.06), detail, detail, 1);
        if species.is(c"id", c"hydrangea") {
            c.flowers(canvas, flower, 6, 0.7, 0.13);
        } else {
            c.flowers(canvas, flower, 9, 0.7, 0.07);
        }
    } else if group == c"grass" || matches!(form.to_bytes(), b"strappy" | b"spiky") {
        canvas.disk(center, r, shrub, plant_fill(props, green, 0.16), 1);
        for i in 0..16 {
            // Rotation alone can produce the same 16-fold silhouette after
            // pixel rounding. Vary each leaf using the stable placement seed.
            let a = c.rot + plant_angle(i, 16) + (c.random() - 0.5) * 0.12;
            let reach = 0.84 + c.random() * 0.15;
            let blade = [
                c.point(a, 0.06),
                c.point(a + 0.15, reach * 0.58),
                c.point(a + 0.05, reach),
            ];
            canvas.polyline(&blade, shrub, 1);
        }
        c.flowers(canvas, flower, 6, 0.65, 0.08);
    } else if group == c"palm" {
        canvas.with_dash(4, |canvas| {
            canvas.disk(center, r, blend_color(0xffffff, tree, 0.35), u32::MAX, 1)
        });
        c.fronds(canvas, true, form, tree, fill, detail);
        canvas.disk(center, 2_f64.max(r * 0.08), trunk, trunk, 1);
    } else if group == c"perennial" {
        c.fronds(canvas, false, form, shrub, bush, detail);
        c.flowers(canvas, flower, 5, 0.6, 0.1);
    } else {
        canvas.with_dash(4, |canvas| {
            c.outline(
                canvas,
                60,
                shrub,
                plant_fill(props, green, 0.24),
                |c, _, a| 0.82 + 0.12 * sin(5. * a).abs() + 0.06 * sin(3. * a + c.rot),
            )
        });
        let flower = if flower == u32::MAX {
            blend_color(0xffffff, 0x376e46, 0.6)
        } else {
            flower
        };
        c.flowers(canvas, flower, 12, 0.75, 0.035);
    }
}

/// Paint into a borrowed Windows drawing state. The nested level restores
/// the original clipping region before the card description is painted.
pub(crate) fn paint_plant_icon(
    target: &mut SavedDc,
    r: tagRECT,
    item: PlanRef<'_>,
    species: PlanRef<'_>,
) {
    if !on_editor_thread() || item.is_null() || species.is_null() {
        return;
    }
    let center = v(
        (f64::from(r.left) + f64::from(r.right)) * 0.5,
        (f64::from(r.top) + f64::from(r.bottom)) * 0.5,
    );
    let width = f64::from(r.right) - f64::from(r.left);
    let height = f64::from(r.bottom) - f64::from(r.top);
    let size = 1_f64.max(item.num(c"width").max(item.num(c"depth")));
    let scale = (width.min(height) - 4.).max(1.) / size;
    // SAFETY: the outer state holds the live DC for this draw pass.
    let Some(mut clipped) = (unsafe { SavedDc::save(target.dc()) }) else {
        return;
    };
    if !clipped.clip(r) {
        return;
    }
    let mut draw = Draw {
        dc: clipped.dc(),
        overlay: true,
        icon_scale: scale,
        icon_origin: sub(center, mul(item.xy(), scale)),
        ..Default::default()
    };
    // SAFETY: only the borrowed icon DC is active. No selections, plan
    // edits or sample outputs are produced by this private canvas.
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    plant_symbol(&mut canvas, item, species);
}

/// # Safety
/// Supply a live DC and readable item and species on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn plant_icon(dc: *mut c_void, r: tagRECT, o: *mut Json, sp: *mut Json) {
    if !on_editor_thread() {
        return;
    }
    let Some(mut target) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    let (item, species) = unsafe { (PlanRef::from_raw(o), PlanRef::from_raw(sp)) };
    paint_plant_icon(&mut target, r, item, species);
}

#[test]
fn canopy_previews_share_species_seeds_and_preserve_reflection() {
    let sp = json::Owned::from_bytes(br#"{"id":"test-plant","type":"shrub"}"#).unwrap();
    let mut item = json::Owned::from_bytes(br#"{"id":"thumb","width":40,"depth":12}"#).unwrap();
    let first = Canopy::new(item.view(), sp.view()).unwrap();
    item.edit().set_text(c"id", c"preview");
    item.edit().set_flag(c"mirrored", true);
    let second = Canopy::new(item.view(), sp.view()).unwrap();
    assert_eq!(first.seed, second.seed);
    assert_eq!(second.x.x, -first.x.x);
    assert_eq!(second.y.y, first.y.y);
    item.edit().set_text(c"id", c"placed");
    assert_ne!(
        Canopy::new(item.view(), sp.view()).unwrap().seed,
        first.seed
    );
    item.edit().set_number(c"width", 0.);
    assert!(Canopy::new(item.view(), sp.view()).is_none());
}

const GLASS_EDGE: u32 = 0xa68d54;

fn panel_mark(canvas: &mut PlanCanvas<'_, '_>, a: V, b: V, width: f64, fill: u32) {
    let u = sub(b, a);
    let span = length(u);
    if span < 0.001 {
        return;
    }
    let q = footprint_points(mul(add(a, b), 0.5), atan2(u.y, u.x), span, width);
    canvas.closed(&q, OPENING_INK, fill, 1);
}

fn swing_path(hinge: V, closed: V, sweep: f64) -> [V; 25] {
    let arm = sub(closed, hinge);
    std::array::from_fn(|i| add(hinge, rotate(arm, sweep * i as f64 / 24.)))
}

fn swing_mark(canvas: &mut PlanCanvas<'_, '_>, hinge: V, closed: V, sweep: f64, hidden: bool) {
    if sweep.abs() < 1e-6 {
        return;
    }
    let arc = swing_path(hinge, closed, sweep);
    let end = arc[24];
    if canvas.collecting_obstacles() {
        for section in arc.windows(5).step_by(4) {
            let (x, y) = (section[0], section[4]);
            canvas.obstacle(FrameLabelBox {
                center: mul(add(x, y), 0.5),
                axis: unit(sub(y, x)),
                half_width: dist(x, y) * 0.5 + 1.,
                half_height: 2.,
                wall: false,
            });
        }
        canvas.obstacle(FrameLabelBox {
            center: mul(add(hinge, end), 0.5),
            axis: unit(sub(end, hinge)),
            half_width: length(sub(closed, hinge)) * 0.5,
            half_height: 1.5,
            wall: false,
        });
    }
    if hidden {
        canvas.with_dash(4, |canvas| {
            canvas.line(hinge, end, OPENING_INK, 1);
            canvas.polyline(&arc, OPENING_INK, 1);
        });
    } else {
        canvas.polyline(&arc, OPENING_INK, 1);
    }
}

fn bay_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    r: PlanRef<'_>,
    profile: &BayProfile,
    center: V,
    axis: V,
    out: V,
) {
    let garden = r.is(c"family", c"garden");
    let stations = profile.stations();
    let mut edge = [V::default(); 13];
    let Some(edge) = edge.get_mut(..stations.len()) else {
        return;
    };
    let mut roof = [V::default(); 13];
    let roof = &mut roof[..edge.len()];
    for (point, station) in edge.iter_mut().zip(stations) {
        *point = add(center, add(mul(axis, station.x), mul(out, station.y)));
    }
    let sign = if cross(axis, out) < 0. { -1. } else { 1. };
    let n = profile.sections();
    for (i, section) in edge.windows(2).enumerate() {
        let (a, b) = (section[0], section[1]);
        let u = unit(sub(b, a));
        let normal = mul(perp(u), sign);
        let style = bay_section_style(r, i as i32, n);
        panel_mark(canvas, a, b, if garden { 2. } else { 3.5 }, 0xffffff);
        roof[i] = if i == 0 {
            sub(a, mul(axis, 3.))
        } else {
            let previous = perp(unit(sub(a, edge[i - 1])));
            add(add(a, mul(normal, 3.25)), mul(previous, 1.35 * sign))
        };
        let right = i + 2 == edge.len();
        if right {
            roof[i + 1] = add(b, mul(axis, 3.));
        }
        if dist(a, b) < 4. {
            continue;
        }
        let first = add(a, mul(u, 2.));
        let end = sub(b, mul(u, 2.));
        let offsets: &[f64] = if matches!(style.to_bytes(), b"double-hung" | b"window-single-hung")
        {
            &[-0.7, 0.7]
        } else {
            &[0.]
        };
        for &offset in offsets {
            let shift = mul(normal, offset);
            canvas.line(add(first, shift), add(end, shift), GLASS_EDGE, 1);
        }
        if style == c"window-casement" && r.flag(c"showOpen2d") {
            let start = add(a, mul(u, if i == 0 { 0.5 } else { 1.75 }));
            let finish = sub(b, mul(u, if right { 0.5 } else { 1.75 }));
            let sweep = clamp(r.num(c"openAngle"), 5., 90.) * std::f64::consts::PI / 180. * sign;
            if right {
                swing_mark(canvas, finish, start, -sweep, true);
            } else {
                swing_mark(canvas, start, finish, sweep, true);
            }
        }
    }
    for section in edge.windows(3) {
        let s = if garden { 0.9 } else { 1.6 };
        let post = section[1];
        panel_mark(
            canvas,
            sub(post, mul(axis, s)),
            add(post, mul(axis, s)),
            2. * s,
            0xffffff,
        );
    }
    if !garden {
        canvas.with_dash(4, |canvas| canvas.polyline(roof, OPENING_INK, 1));
    }
}

struct PlanOpening<'a> {
    source: FloorPlan<'a>,
    item: PlanRef<'a>,
    wall: PlanRef<'a>,
    style: PlanRef<'a>,
    details: PlanRef<'a>,
    position: OpeningSides,
    window: bool,
    thickness: f64,
    width: f64,
    jamb: f64,
    axis: V,
    out: V,
    center: V,
    a: V,
    b: V,
}

impl<'a> PlanOpening<'a> {
    fn read(
        source: FloorPlan<'a>,
        item: PlanRef<'a>,
        wall: PlanRef<'a>,
        style: PlanRef<'a>,
        details: PlanRef<'a>,
    ) -> Self {
        let window = item.is(c"kind", c"window");
        let position = source.facing(wall, item);
        let width = item.num(c"width");
        let offset = item.num(c"offset");
        let thickness = wall.num(c"thickness");
        let center = wall.along(offset);
        let axis = unit(wall.direction());
        let out = mul(perp(axis), f64::from(position.direction));
        let a = wall.along(offset - width * 0.5);
        let b = wall.along(offset + width * 0.5);
        let jamb = if window {
            details.num(c"frameWidth")
        } else if details.is(c"family", c"sliding") {
            1.5
        } else {
            0.75
        };
        Self {
            source,
            item,
            wall,
            style,
            details,
            position,
            window,
            thickness,
            width,
            jamb: clamp(jamb, 0.05, width * 0.24),
            axis,
            out,
            center,
            a,
            b,
        }
    }

    fn trim(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let (a, b) = (self.a, self.b);
        if !matches!(
            self.details.text(c"family").to_bytes(),
            b"wrapped" | b"niche"
        ) {
            let shift = mul(self.axis, self.jamb);
            panel_mark(canvas, a, add(a, shift), self.thickness, 0xc6cfd2);
            panel_mark(canvas, sub(b, shift), b, self.thickness, 0xc6cfd2);
        }
        let casing = self.details.field(c"casing");
        for outside in [false, true] {
            let (shown, style, width) = if outside && self.position.exterior {
                (c"exterior", c"extStyle", c"extWidth")
            } else {
                (c"interior", c"style", c"width")
            };
            if !casing.flag(shown) || casing.is(style, c"none") {
                continue;
            }
            let span = mul(self.axis, clamp(casing.num(width), 0., 16.));
            let sign = if outside { 1. } else { -1. };
            let shift = mul(self.out, sign * (self.thickness * 0.5 + 0.45));
            if !self.item.flag(c"mullL") {
                let start = add(a, shift);
                panel_mark(canvas, start, sub(start, span), 0.9, 0xffffff);
            }
            if !self.item.flag(c"mullR") {
                let start = add(b, shift);
                panel_mark(canvas, start, add(start, span), 0.9, 0xffffff);
            }
        }
    }

    fn sketch(&self, canvas: &mut PlanCanvas<'_, '_>) {
        self.trim(canvas);
        let half = self.thickness * 0.5;
        if let Some(profile) = BayProfile::read(self.item, self.details) {
            let center = add(self.center, mul(self.out, half));
            bay_plan(canvas, self.details, &profile, center, self.axis, self.out);
        } else if self.details.is(c"family", c"niche") {
            let depth = clamp(
                self.details.num(c"nicheDepth"),
                0.,
                (self.thickness - 1.).max(0.),
            );
            let shift = mul(self.out, depth * 0.5);
            panel_mark(
                canvas,
                add(self.a, shift),
                add(self.b, shift),
                self.thickness - depth,
                0xc8cdd0,
            );
        } else if self.details.is(c"family", c"pass-through") {
            let lip = mul(self.axis, 4.);
            panel_mark(
                canvas,
                sub(self.a, lip),
                add(self.b, lip),
                self.thickness + 6.,
                0xffffff,
            );
            canvas.with_dash(4, |canvas| canvas.line(self.a, self.b, OPENING_INK, 1));
        } else {
            self.panels(canvas);
        }
        if self.details.flag(c"topEdge") {
            canvas.with_dash(4, |canvas| {
                for depth in [-half, half] {
                    let shift = mul(self.out, depth);
                    canvas.line(add(self.a, shift), add(self.b, shift), OPENING_INK, 1);
                }
            });
        }
    }

    fn pocket(&self, canvas: &mut PlanCanvas<'_, '_>, count: usize, index: usize, thickness: f64) {
        let right = if count == 1 {
            self.item.flag(c"hingeAtB")
        } else {
            index != 0
        };
        let (sign, start) = if right { (1, self.b) } else { (-1, self.a) };
        let gap = opening_space(self.source.stored.view(), self.wall, self.item, sign);
        let free = (self.width / count as f64).min((gap - 1.).max(0.));
        let end = add(start, mul(self.axis, f64::from(sign) * free));
        canvas.with_dash(4, |canvas| {
            panel_mark(canvas, start, end, thickness + 0.6, 0xffffff)
        });
    }

    fn panels(&self, canvas: &mut PlanCanvas<'_, '_>) {
        const GLASS: u32 = 0xebe1c9;
        let panels = OpeningPanels::read(
            self.source.stored.view(),
            self.style,
            self.wall,
            self.item,
            self.details,
            self.position.direction,
            false,
        );
        let leaves = panels.as_slice();
        let family = self.details.text(c"family").to_bytes();
        if let [leaf] = leaves {
            if family == b"entry" && self.width - 1.5 >= 52. {
                let delta = (self.width - 1.5 - dist(leaf.a, leaf.b)) * 0.5;
                for (edge, dir) in [(self.a, self.axis), (self.b, mul(self.axis, -1.))] {
                    let start = add(edge, mul(dir, 0.75));
                    let end = add(start, mul(dir, delta));
                    panel_mark(canvas, start, end, 1.8, GLASS);
                    panel_mark(
                        canvas,
                        sub(end, mul(dir, 2.5)),
                        end,
                        self.thickness,
                        0xffffff,
                    );
                }
            }
        }
        if self.window && leaves.is_empty() {
            let shift = mul(self.axis, self.jamb);
            panel_mark(
                canvas,
                add(self.a, shift),
                sub(self.b, shift),
                self.thickness.min(3.5),
                0xffffff,
            );
            canvas.line(self.a, self.b, GLASS_EDGE, 1);
        }
        let thickness = if self.window {
            1.5
        } else {
            clamp(self.details.num(c"thickness"), 0.25, 4.)
        };
        for (index, leaf) in leaves.iter().enumerate() {
            if family == b"pocket" {
                self.pocket(canvas, leaves.len(), index, thickness);
            }
            let end = if family == b"casement" {
                leaf.closed
            } else {
                leaf.b
            };
            panel_mark(
                canvas,
                leaf.a,
                end,
                thickness,
                if leaf.glass { GLASS } else { 0xffffff },
            );
            if leaf.glass {
                canvas.line(leaf.a, end, GLASS_EDGE, 1);
            }
            swing_mark(
                canvas,
                leaf.a,
                leaf.closed,
                leaf.sweep,
                matches!(family, b"casement" | b"shower"),
            );
            if self.details.flag(c"swingBoth") && !self.window && leaf.sweep.abs() > 0. {
                let width = if self.item.flag(c"swingRight") {
                    self.thickness
                } else {
                    -self.thickness
                };
                let shift = mul(perp(self.axis), width);
                swing_mark(
                    canvas,
                    add(leaf.a, shift),
                    add(leaf.closed, shift),
                    -leaf.sweep,
                    true,
                );
            }
        }
        if matches!(family, b"barn" | b"garage" | b"bifold") {
            canvas.with_dash(4, |canvas| canvas.line(self.a, self.b, OPENING_INK, 1));
        }
    }
}

fn opening_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    source: FloorPlan<'_>,
    item: PlanRef<'_>,
    wall: PlanRef<'_>,
    style: PlanRef<'_>,
) {
    let rules = OpeningRules::new(source.library, source.stored.view());
    let draw = |canvas: &mut PlanCanvas<'_, '_>, opening: PlanRef<'_>, style: PlanRef<'_>| {
        let details = rules.details(opening);
        PlanOpening::read(source, opening, wall, style, details.view()).sketch(canvas);
    };
    if let Some(parts) = joined_openings(item) {
        for (i, part) in parts.view().children().enumerate() {
            draw(canvas, part, catalog_definition(source.library, part));
            if i != 0 {
                let x = part.num(c"offset") - part.num(c"width") * 0.5;
                panel_mark(
                    canvas,
                    wall.along(x - 2.),
                    wall.along(x),
                    wall.num(c"thickness"),
                    0xc2cace,
                );
            }
        }
    } else {
        draw(canvas, item, style);
    }
}

fn symbol_style<'a>(definition: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    let variant = catalog_variant(definition, item);
    if variant.has(c"symbol") {
        variant
    } else {
        definition
    }
}

fn symbol_arc(primitive: PlanRef<'_>) -> [V; 33] {
    use std::f64::consts::TAU;
    let from = primitive.num(c"a0");
    let mut sweep = primitive.num(c"a1") - from;
    if sweep.abs() < TAU - 1e-5 {
        if primitive.flag(c"ccw") && sweep < 0. {
            sweep += TAU;
        }
        if !primitive.flag(c"ccw") && sweep > 0. {
            sweep -= TAU;
        }
    }
    let center = primitive.point(c"c");
    let radius = v(primitive.num(c"r"), 0.);
    std::array::from_fn(|i| add(center, rotate(radius, from + sweep * i as f64 / 32.)))
}

fn catalog_symbol(canvas: &mut PlanCanvas<'_, '_>, library: PlanRef<'_>, item: PlanRef<'_>) {
    let definition = catalog_definition(library, item);
    let plant = definition.field(c"plant");
    if !plant.is_null() {
        plant_symbol(canvas, item, plant);
        return;
    }
    let style = symbol_style(definition, item);
    let primitives = style.field(c"symbol");
    let SymbolTransform {
        center,
        rotation,
        sx,
        sy,
    } = SymbolTransform::read(PlanRef::empty(), item, style);
    if !canvas.on_dc() || primitives.count() == 0 {
        let q = footprint_points(center, rotation, item.num(c"width"), item.num(c"depth"));
        canvas.closed(&q, OPENING_INK, 0xffffff, 1);
    }
    if !canvas.on_dc() {
        if style.has(c"electrical") {
            let at = connection_anchor(library, item);
            canvas.closed(
                &footprint_points(at, 0., 8., 8.),
                OPENING_INK,
                OPENING_INK,
                1,
            );
        }
        return;
    }
    let axis = rotate(v(1., 0.), rotation);
    let normal = perp(axis);
    let place = |p: V| add(center, add(mul(axis, p.x * sx), mul(normal, p.y * sy)));
    for primitive in primitives.children() {
        if primitive.is(c"k", c"text") {
            let label = canvas
                .switch_label(item.id())
                .unwrap_or_else(|| primitive.text(c"text").to_owned());
            canvas.label(place(primitive.point(c"at")), &label, 11, OPENING_INK);
            continue;
        }
        let color = primitive.text(c"fill");
        let fill = if color.is_empty() {
            u32::MAX
        } else {
            symbol_color(color, 0xffffff)
        };
        let stroke = primitive.field(c"stroke");
        let line = if stroke.is_null() {
            fill
        } else {
            symbol_color(stroke.text(c"color"), 0x2b2a26)
        };
        let closed = primitive.flag(c"closed") || fill != u32::MAX;
        match primitive.text(c"k").to_bytes() {
            b"arc" => canvas.path(&symbol_arc(primitive).map(place), closed, line, fill, 1),
            b"poly" => {
                let points: Vec<_> = primitive
                    .field(c"pts")
                    .children()
                    .map(|p| place(p.xy()))
                    .collect();
                canvas.path(&points, closed, line, fill, 1);
            }
            _ => {}
        }
    }
    let custom = item.text(c"labelText");
    if !custom.is_empty() {
        canvas.label(
            add(center, mul(normal, -18. / tool_zoom())),
            custom,
            12,
            OPENING_INK,
        );
    } else if !item.text(c"label").is_empty() {
        canvas.label(center, item.text(c"label"), 12, OPENING_INK);
    }
}

fn opening_symbol(
    canvas: &mut PlanCanvas<'_, '_>,
    source: FloorPlan<'_>,
    wall: PlanRef<'_>,
    item: PlanRef<'_>,
) {
    if wall.is_null() {
        catalog_symbol(canvas, source.library, item);
        return;
    }
    let style = symbol_style(catalog_definition(source.library, item), item);
    let placement = SymbolTransform::read(wall, item, style);
    let width = item.num(c"width");
    let thickness = wall.num(c"thickness") + 1. / tool_zoom();
    let q = footprint_points(placement.center, placement.rotation, width, thickness);
    canvas.closed(&q, 0xffffff, 0xffffff, 1);
    if canvas.on_dc()
        || canvas.selecting()
        || dist(canvas.test_position(), placement.center)
            < width * 1.75 + 120. + 16. / tool_zoom().max(0.05)
    {
        opening_plan(canvas, source, item, wall, style);
    }
}

fn center_mark(canvas: &mut PlanCanvas<'_, '_>, a: V, size: f64, angle: f64, ink: u32) {
    let r = size * 0.42;
    let points: [V; 15] = std::array::from_fn(|i| {
        add(
            a,
            rotate(
                v(r, 0.),
                angle - std::f64::consts::PI * (0.28 + i as f64 * 1.44 / 14.),
            ),
        )
    });
    canvas.polyline(&points, ink, 1);
    let b = add(a, rotate(v(-0.05 * r, 1.05 * r), angle));
    canvas.line(add(a, rotate(v(-0.05 * r, -1.05 * r), angle)), b, ink, 1);
    canvas.line(b, add(b, rotate(v(0.8 * r, 0.), angle)), ink, 1);
}

fn draw_dimension(canvas: &mut PlanCanvas<'_, '_>, layout: &DimensionLayout, temporary: bool) {
    use std::f64::consts::PI;
    let [first, .., last] = layout.feet.as_slice() else {
        return;
    };
    let style = layout.style();
    let color = |key: &CStr| rgb(parse_color(style.text(key).to_bytes(), true).unwrap_or(0x22211e));
    let ink = if temporary {
        PALETTE.get().line
    } else {
        color(c"color")
    };
    let fg = if !temporary && !style.text(c"textColor").is_empty() {
        color(c"textColor")
    } else {
        ink
    };
    let weight = clamp(round(style.number(c"weight", 0.75)), 1., 24.) as i32;
    let mark = style.text(c"arrow");
    let tick = mark == c"tick";

    for foot in &layout.feet {
        if !foot.extension {
            continue;
        }
        canvas.extension(foot, ink, weight);
        if foot.center {
            let at = add(
                foot.end,
                mul(
                    unit(sub(foot.end, foot.start)),
                    style.number(c"centerOffset", 2.) + layout.size * 0.45,
                ),
            );
            let angle = if style.flag(c"centerSameAngle") {
                layout.angle
            } else {
                0.
            };
            center_mark(canvas, at, layout.size, angle, ink);
        }
    }
    if layout.angular {
        let arc: [V; 97] = std::array::from_fn(|i| {
            add(
                layout.center,
                rotate(
                    v(layout.radius, 0.),
                    layout.start + layout.sweep * i as f64 / 96.,
                ),
            )
        });
        canvas.polyline(&arc, ink, weight);
    } else {
        let extra = mul(layout.u, if tick { layout.size * 0.45 } else { 0. });
        canvas.line(sub(first.foot, extra), add(last.foot, extra), ink, weight);
    }
    for (k, f) in layout.feet.iter().enumerate() {
        let a = f.foot;
        if layout.running && k == 0 {
            let ring: [V; 24] = std::array::from_fn(|i| {
                add(
                    a,
                    rotate(v(fmax(1., layout.mark * 0.4), 0.), i as f64 * PI / 12.),
                )
            });
            canvas.closed(&ring, ink, u32::MAX, weight);
        } else if tick {
            let axis = if layout.angular {
                unit(sub(a, layout.center))
            } else {
                layout.u
            };
            let slash = rotate(
                mul(axis, layout.mark * 0.5),
                if layout.angular { PI / 4. } else { -PI / 4. },
            );
            canvas.line(sub(a, slash), add(a, slash), ink, weight);
        } else if layout.angular {
            canvas.head(a, sub(a, f.dir), mark, layout.mark, ink, weight);
        } else {
            if k != 0 {
                canvas.head(a, sub(a, layout.u), mark, layout.mark, ink, weight);
            }
            if k + 1 < layout.feet.len() && (k == 0 || mark != c"dot") {
                canvas.head(a, add(a, layout.u), mark, layout.mark, ink, weight);
            }
        }
    }
    let font = px(clamp(layout.size * tool_zoom(), 3., 1024.));
    for text in &layout.texts {
        if text.leader {
            let mut bend = text.line_end;
            if style.is(c"leader", c"square") {
                bend = add(
                    text.line_start,
                    mul(
                        layout.normal,
                        dot(sub(text.line_end, text.line_start), layout.normal),
                    ),
                );
                canvas.line(bend, text.line_end, ink, weight);
            }
            canvas.line(text.line_start, bend, ink, weight);
            if style.flag(c"leaderArrow") {
                canvas.head(
                    text.line_start,
                    bend,
                    c"arrow",
                    layout.mark * 0.65,
                    ink,
                    weight,
                );
            }
        }
        canvas.caption(
            text.center,
            text.caption(),
            font,
            fg,
            text.angle,
            style.flag(c"textBold"),
            style.flag(c"textItalic"),
            style.option(c"textFill", true),
            6,
        );
    }
}

fn draw_cad_shape(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, shape: PlanRef<'_>) {
    let construction = shape.flag(c"construction");
    if app().printing.get() && construction {
        return;
    }
    let exact = canvas.exact_shape(shape);
    let label = shape.text(c"label");
    if exact
        && label.is_empty()
        && shape.text(c"arrowStart").is_empty()
        && shape.text(c"arrowEnd").is_empty()
    {
        return;
    }
    let mut geometry = cad_polyline(shape, if canvas.exporting() { 256 } else { 96 });
    let q = geometry.points.as_mut_slice();
    let weight = clamp(round(shape.number(c"weight", 1.)), 1., 24.) as i32;
    let color =
        |key: &CStr, default| rgb(parse_color(shape.text(key).to_bytes(), true).unwrap_or(default));
    let ink = color(c"color", if construction { 6586793 } else { 2828838 });
    let fill = if shape.text(c"fill").is_empty() {
        u32::MAX
    } else {
        color(c"fill", 0xffffff)
    };
    let picture = shape.text(c"imageId");
    if !canvas.exporting() && !canvas.measuring() && !picture.is_empty() {
        if let [a, b, _, d] = q {
            let image = drawing.field(c"textures").find_id(picture);
            if !image.is_null() {
                if !canvas.on_dc() {
                    canvas.closed(q, ink, 0xffffff, weight);
                    return;
                }
                if canvas.picture(image, [*a, *b, *d]) {
                    if canvas.selected() {
                        canvas.closed(q, PALETTE.get().line, u32::MAX, 2);
                    }
                    return;
                }
            }
        }
    }
    if let [p] = q {
        if !exact && shape.is(c"kind", c"point") {
            for angle in [0., std::f64::consts::FRAC_PI_2] {
                let a = rotate(v(5. / tool_zoom(), 0.), angle);
                canvas.line(sub(*p, a), add(*p, a), ink, weight);
            }
        }
    } else if q.len() >= 2 {
        if shape.flag(c"infinite") && !canvas.selecting() && !canvas.exporting() {
            if let [first, last] = q {
                let u = unit(sub(*last, *first));
                let p = canvas.test_position();
                let c = add(*first, mul(u, dot(sub(p, *first), u)));
                let extent = f64::from(app().width.get()) + f64::from(app().height.get()) + 64.;
                let e = mul(u, extent / app().zoom.get());
                *first = sub(c, e);
                *last = add(c, e);
            }
        }
        let dash = match shape.text(c"dash").to_bytes() {
            b"center" => 3,
            b"dotted" => 2,
            b"hidden" => 4,
            b"dashed" => 1,
            _ if construction => 1,
            _ => 0,
        };
        canvas.with_dash(dash, |canvas| {
            if geometry.closed && shape.num(c"hatchSpacing") > 0. && fill == u32::MAX {
                canvas.hatch(q, shape.num(c"hatchAngle"), shape.num(c"hatchSpacing"), ink);
            } else if !exact {
                canvas.path(q, geometry.closed, ink, fill, weight);
            }
        });
        if !geometry.closed && !canvas.centerlines() {
            let size = clamp(
                drawing
                    .settings()
                    .field(c"cadDefaults")
                    .number(c"arrowSize", 9.),
                1.,
                120.,
            );
            let head = if shape.is(c"kind", c"arrow") {
                let name = shape.text(c"head");
                if name.is_empty() {
                    c"arrow"
                } else {
                    name
                }
            } else {
                shape.text(c"arrowStart")
            };
            canvas.head(q[0], q[1], head, size, ink, weight);
            canvas.head(
                q[q.len() - 1],
                q[q.len() - 2],
                shape.text(c"arrowEnd"),
                size,
                ink,
                weight,
            );
        }
    }
    if let Some(&p) = q.first().filter(|_| !label.is_empty()) {
        canvas.label(add(p, v(0., -12. / tool_zoom())), label, 12, ink);
    }
}

struct CadOverlay<'a> {
    drawing: PlanRef<'a>,
    track: PlanRef<'a>,
    mode: i32,
    freehand: bool,
    dimensions: bool,
    start: V,
    end: V,
    variant: i32,
}

impl CadOverlay<'_> {
    fn size(&self, canvas: &mut PlanCanvas<'_, '_>, at: V, prefix: &str, value: f64) {
        let title = CString::new(format!(
            "{prefix} {}",
            plan_length_text(self.drawing, value)
        ))
        .unwrap_or_default();
        canvas.caption(at, &title, 12, PALETTE.get().line, 0., true, false, true, 6);
    }
    fn arc(&self, canvas: &mut PlanCanvas<'_, '_>, draft: Option<&json::Owned>) {
        let n = self.track.count();
        let center = matches!(self.mode, CAD_ARC_CENTER | CAD_ARC_ABOUT);
        let ink = PALETTE.get().line;
        let a = self.track.at(0).xy();
        let b = if n > 1 {
            self.track.at(1).xy()
        } else {
            self.end
        };
        let mut radius = 0.;
        canvas.with_dash(1, |canvas| {
            if n == 1 || self.freehand && draft.is_none() {
                canvas.line(a, self.end, ink, 1);
                if center && (self.mode != CAD_ARC_ABOUT || app().drag.get() == DRAG_CAD) {
                    radius = dist(a, self.end);
                    if radius > 0.05 {
                        canvas.disk(a, radius, ink, u32::MAX, 1);
                    }
                }
            } else if !self.freehand && (center || self.mode == CAD_ARC_TANGENT || draft.is_none())
            {
                canvas.line(a, b, ink, 1);
            }
        });
        if let Some(draft) = draft {
            let pts = draft.view().field(c"pts");
            let start = pts.at(0).xy();
            if let Some((c, _)) = arc_through(start, pts.at(1).xy(), pts.at(2).xy()) {
                radius = dist(c, start);
            }
        }
        if radius > 0.05 && self.dimensions {
            self.size(
                canvas,
                add(self.end, v(0., -15. / tool_zoom())),
                "R",
                radius,
            );
        }
    }
    fn measure(&self, canvas: &mut PlanCanvas<'_, '_>, row: PlanRef<'_>) {
        let (a, b) = (self.start, self.end);
        if row.is(c"kind", c"circle") {
            canvas.with_dash(4, |canvas| canvas.polyline(&[a, b], PALETTE.get().line, 1));
            let prefix = if self.variant == CAD_CIRCLE_RAD {
                "R"
            } else {
                "\u{2300}"
            };
            self.size(canvas, mul(add(a, b), 0.5), prefix, dist(a, b));
        } else if row.is(c"kind", c"ellipse") || row.flag(c"box") || row.flag(c"rect") {
            canvas.box_dimensions(self.drawing, a, b);
        } else if dist(a, b) > 0.05 {
            canvas.dimension(self.drawing, a, b, -18. / tool_zoom());
        }
    }
    fn draw(
        &self,
        canvas: &mut PlanCanvas<'_, '_>,
        draft: Option<json::Owned>,
        sketch: PlanRef<'_>,
    ) {
        let ink = PALETTE.get().line;
        if self.variant == ARC_TOOL {
            self.arc(canvas, draft.as_ref());
        }
        if let Some(mut draft) = draft {
            let color = CString::new(format!("#{:06x}", rgb(ink))).unwrap_or_default();
            draft.edit().set_text(c"color", &color);
            if draft.view().flag(c"construction") {
                draft.edit().unset(c"infinite");
            }
            draw_cad_shape(canvas, self.drawing, draft.view());
            if self.variant != ARC_TOOL && self.dimensions {
                self.measure(canvas, draft.view());
            }
        }
        if self.variant == ARC_TOOL && self.freehand {
            return;
        }
        let track = if sketch.is_null() { self.track } else { sketch };
        let size = 7. / tool_zoom();
        for (i, point) in track.children().enumerate() {
            let square = footprint_points(point.xy(), 0., size, size);
            canvas.polygon(&square, ink, if i == 0 { ink } else { 0xffffff });
        }
    }
}

/// # Safety
/// The active drawing and the independent sketch and preference trees
/// must be readable throughout the paint. All outputs belong to the pass.
unsafe fn cad_overlay(canvas: &mut PlanCanvas<'_, '_>) {
    let mode = unsafe { cad_arc_mode() };
    let (drawing, track, sketch, prefs, options) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().arc_track.get()),
            PlanRef::from_raw(app().sketch.get()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(app().tool_options.get()),
        )
    };
    let overlay = CadOverlay {
        drawing,
        track,
        mode,
        freehand: mode == CAD_ARC_FREE && !options.flag(c"clicks"),
        dimensions: prefs.option(c"temporaryDimensions", true),
        start: app().start.get(),
        end: app().end.get(),
        variant: app().variant.get(),
    };
    overlay.draw(canvas, unsafe { active_cad_draft() }, sketch);
}

fn draw_note(canvas: &mut PlanCanvas<'_, '_>, note: PlanRef<'_>, b: &NoteLayout<'_>) {
    let ink = rgb(parse_color(b.ink.to_bytes(), true).unwrap_or(0x22211e));
    let border = note.flag(c"border");
    if !canvas.on_dc() || canvas.measuring() || canvas.selected() || border || !b.fill.is_empty() {
        let fill = if b.fill.is_empty() {
            u32::MAX
        } else {
            rgb(parse_color(b.fill.to_bytes(), true).unwrap_or(0xffffff))
        };
        canvas.polygon(
            &b.corners(),
            if border { ink } else { fill },
            if canvas.on_dc() { fill } else { 0xffffff },
        );
    }
    canvas.note_lines(b, ink);
    for leader in note.field(c"leaders").children() {
        let points = leader.field(c"pts");
        if points.count() == 0 {
            continue;
        }
        let start = b.leader(points.at(0).xy());
        let mut draft = json::Owned::empty_object();
        let mut shape = draft.edit();
        if leader.flag(c"curved") {
            shape.set_text(c"kind", c"spline");
        }
        let mut ring = json::Owned::empty_array();
        ring.edit().append_owned(owned_point(start));
        for point in points.children() {
            if let Some(copy) = point.duplicate() {
                ring.edit().append_owned(copy);
            }
        }
        shape.replace(c"pts", ring);
        let line = cad_polyline(shape.view(), 96);
        canvas.polyline(&line.points, ink, 1);
        if let [.., previous, tip] = line.points.as_slice() {
            let head = leader.text(c"head");
            canvas.head(
                *tip,
                *previous,
                if head.is_empty() { c"arrow" } else { head },
                b.size * 1.3,
                ink,
                1,
            );
        }
    }
}

/// Members are temporary. The selected owner stays the original block.
fn draw_block(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    desktop: PlanRef<'_>,
    drawing: PlanRef<'_>,
    block: PlanRef<'_>,
) {
    for member in block_members(drawing, block) {
        let item = member.view();
        if block.flag(c"detailFrame") && !layer_visible(drawing, item.text(c"layer"), false) {
            continue;
        }
        if item.is(c"kind", c"text") {
            draw_note(canvas, item, &NoteLayout::new(desktop, drawing, item));
        } else {
            draw_cad_shape(canvas, drawing, item);
        }
    }
    if canvas.on_dc() && canvas.selected() {
        if let Some(outline) = block_outline(lib, drawing, block) {
            canvas.selection_outline(&outline);
        }
    }
}

/// # Safety
/// The editor thread owns the pass and all its drawing targets.
unsafe fn disk_plan(d: *mut Draw, c: V, radius: f64, ink: u32, fill: u32, width: i32) {
    unsafe { PlanCanvas::bind(&mut *d) }.disk(c, radius, ink, fill, width);
}

fn outline_exit(center: V, target: V, points: &[V]) -> V {
    let dir = unit(sub(target, center));
    let mut best = 1e30_f64;
    for (&start, &end) in points.iter().zip(points.iter().cycle().skip(1)) {
        let u = sub(end, start);
        let v0 = sub(start, center);
        let det = cross(dir, u);
        if det.abs() < 1e-8 {
            continue;
        }
        let t = cross(v0, u) / det;
        let s = cross(v0, dir) / det;
        if t >= 0.0 && (-1e-8..=1.0 + 1e-8).contains(&s) {
            best = best.min(t);
        }
    }
    if best < 1e30 {
        add(center, mul(dir, best))
    } else {
        center
    }
}

struct Annotation<'a> {
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    item: PlanRef<'a>,
    numbers: PlanRef<'a>,
    ink: u32,
    size: f64,
}

impl<'a> Annotation<'a> {
    fn new(
        lib: PlanRef<'a>,
        drawing: PlanRef<'a>,
        item: PlanRef<'a>,
        numbers: PlanRef<'a>,
    ) -> Self {
        let ink = rgb(parse_color(item.text(c"color").to_bytes(), true).unwrap_or(0x22211e));
        Self {
            lib,
            drawing,
            item,
            numbers,
            ink,
            size: clamp(item.number(c"size", 6.), 0.1, 10000.),
        }
    }
    fn label(&self) -> CString {
        note_content(self.lib, self.drawing, self.item)
    }
    fn field(&self, key: &CStr, default: &'static CStr) -> &'a CStr {
        let text = self.item.text(key);
        if text.is_empty() {
            default
        } else {
            text
        }
    }
    fn expand(&self, key: &CStr, default: &'static CStr) -> CString {
        expanded_for(
            self.drawing,
            self.item.text(c"levelId"),
            self.field(key, default),
            self.drawing.settings().field(c"textMacros"),
            self.item,
        )
    }
    fn weight(&self) -> i32 {
        clamp(self.item.number(c"weight", 1.), 1., 24.) as i32
    }
    fn font(&self) -> i32 {
        px(clamp(self.size * tool_zoom(), 3., 512.))
    }

    fn cloud(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let pts = self.item.field(c"pts");
        let n = pts.count();
        if n < 2 {
            return;
        }
        let sign = if ring_signed_area(pts) > 0. { -1. } else { 1. };
        let step = fmax(2., self.item.number(c"arc", 15.));
        let mut budget = 8192;
        let weight = self.weight();
        for i in 0..n {
            let (p, q) = (pts.at(i).xy(), pts.at((i + 1) % n).xy());
            let len = dist(p, q);
            if len < 0.05 {
                continue;
            }
            if budget <= 0 {
                canvas.line(p, q, self.ink, weight);
                continue;
            }
            let count = clamp(round(len / step), 1., f64::from(budget)) as i32;
            if count == 0 {
                continue;
            }
            budget -= count;
            let chord = mul(sub(q, p), 1. / f64::from(count));
            let normal = mul(perp(unit(chord)), sign);
            for k in 0..count {
                let a = add(p, mul(chord, f64::from(k)));
                let b = add(a, chord);
                let mid = add(mul(add(a, b), 0.5), mul(normal, length(chord) * 0.32));
                let Some((center, sweep)) = arc_through(a, mid, b) else {
                    continue;
                };
                let curve: [V; 9] = std::array::from_fn(|j| {
                    add(center, rotate(sub(a, center), sweep * j as f64 / 8.))
                });
                canvas.polyline(&curve, self.ink, weight);
            }
        }
        if !self.item.text(c"tag").is_empty() {
            let font = px(clamp(step * 0.6 * tool_zoom(), 5., 200.));
            canvas.label(
                add(pts.at(0).xy(), v(0., -step)),
                &self.expand(c"tag", c""),
                font,
                self.ink,
            );
        }
    }

    fn north(&self, canvas: &mut PlanCanvas<'_, '_>) {
        use std::f64::consts::PI;
        let r = clamp(self.item.number(c"size", 48.) * 0.5, 1., 1200.);
        let angle = self
            .item
            .number(c"_north", self.drawing.settings().num(c"northAngle"))
            * PI
            / 180.;
        let c = self.item.point(c"at");
        let n = rotate(v(0., -r), angle);
        let ink = self.ink;
        let white = 0xffffff;
        if !self.item.is(c"style", c"simple") {
            canvas.disk(c, r * 0.72, ink, u32::MAX, 1);
        }
        if self.item.is(c"style", c"compass") {
            for (i, name) in [c"N", c"E", c"S", c"W"].into_iter().enumerate() {
                let axis = rotate(n, i as f64 * PI / 2.);
                let side = mul(perp(axis), 0.16);
                let tip = add(c, mul(axis, 0.95));
                canvas.polygon(
                    &[c, tip, sub(c, side)],
                    ink,
                    if i != 0 { white } else { ink },
                );
                canvas.polygon(
                    &[c, tip, add(c, side)],
                    ink,
                    if i != 0 { ink } else { white },
                );
                let font = px(clamp(
                    r * tool_zoom() * if i != 0 { 0.29 } else { 0.42 },
                    4.,
                    300.,
                ));
                canvas.label(add(c, mul(axis, 1.22)), name, font, ink);
            }
        } else {
            let tip = add(c, n);
            let e = perp(n);
            canvas.line(sub(c, n), tip, ink, 1);
            canvas.polygon(
                &[tip, sub(c, mul(e, 0.26)), c, add(c, mul(e, 0.26))],
                ink,
                ink,
            );
            canvas.label(
                add(c, mul(n, 1.3)),
                c"N",
                px(clamp(r * 0.42 * tool_zoom(), 4., 300.)),
                ink,
            );
        }
    }

    fn marker(&self, canvas: &mut PlanCanvas<'_, '_>) {
        use std::f64::consts::PI;
        let (c, size, ink) = (self.item.point(c"at"), self.size, self.ink);
        let r = size / 2.;
        let style = self.item.text(c"style");
        if style == c"level" {
            let half = v(self.item.number(c"length", size * 4.) * 0.5, 0.);
            canvas.polygon(&[c, add(c, v(-r, -size)), add(c, v(r, -size))], ink, ink);
            canvas.line(sub(c, half), add(c, half), ink, 1);
        } else {
            if style != c"point" {
                canvas.disk(c, r, ink, 0xffffff, 1);
            }
            if style == c"target" {
                canvas.disk(c, r * 0.42, ink, u32::MAX, 1);
            }
            if style == c"boring" {
                for side in [0., PI] {
                    let mut wedge = [c; 14];
                    for (i, point) in wedge[1..].iter_mut().enumerate() {
                        *point = add(c, rotate(v(r, 0.), side + i as f64 * PI / 24.));
                    }
                    canvas.polygon(&wedge, ink, ink);
                }
            }
            let axis = v(1.4 * r, 0.);
            for axis in [axis, perp(axis)] {
                canvas.line(sub(c, axis), add(c, axis), ink, 1);
            }
        }
        let font = px(clamp(size * 0.48 * tool_zoom(), 5., 220.));
        canvas.label(add(c, v(0., -size * 1.4)), &self.label(), font, ink);
        canvas.label(add(c, v(0., size)), &self.expand(c"lower", c""), font, ink);
    }

    fn titles(&self) -> (&'a CStr, CString, CString) {
        if self.item.is(c"kind", c"note") {
            let def = note_choices_for(self.lib, self.drawing).find_id(self.item.text(c"type"));
            let kind = if def.is_null() {
                c"hexagon"
            } else {
                def.text(c"shape")
            };
            return (
                kind,
                note_number(self.numbers.num(self.item.id())),
                CString::default(),
            );
        }
        let (upper, lower) = callout_reference(self.drawing, self.item)
            .unwrap_or_else(|| (CString::default(), self.expand(c"lower", c"")));
        let upper = if upper.is_empty() { self.label() } else { upper };
        (self.item.text(c"shape"), upper, lower)
    }

    fn callout(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let (size, ink) = (self.size, self.ink);
        let (kind, upper, lower) = self.titles();
        let len = windows_units(&upper)
            .count()
            .max(windows_units(&lower).count());
        let w = size * (0.5 + 0.3 * len.max(1) as f64);
        let h = size * if lower.is_empty() { 0.9 } else { 1.5 };
        let center = self.item.point(c"at");
        let tip = self.item.point(c"tip");
        let (w, outline) = callout_outline(kind, center, w, h);
        if !self.item.field(c"hat").is_null() {
            let hat = self.item.num(c"hat");
            let exit =
                |angle| outline_exit(center, add(center, rotate(v(1., 0.), angle)), &outline);
            let point = add(center, rotate(v(fmax(w, h) * 1.75, 0.), hat));
            canvas.polygon(&[exit(hat - 0.62), point, exit(hat + 0.62)], ink, ink);
        }
        canvas.polygon(&outline, ink, 0xffffff);
        let font = self.font();
        if lower.is_empty() {
            canvas.label(center, &upper, font, ink);
        } else {
            canvas.line(sub(center, v(w, 0.)), add(center, v(w, 0.)), ink, 1);
            canvas.label(add(center, v(0., -size * 0.7)), &upper, font, ink);
            canvas.label(add(center, v(0., size * 0.7)), &lower, font, ink);
        }
        if !self.item.field(c"tip").is_null()
            && dist(center, tip) > 1.
            && !geometry::contains(&outline, tip)
        {
            let start = outline_exit(center, tip, &outline);
            canvas.line(start, tip, ink, 1);
            canvas.head(
                tip,
                start,
                self.field(c"arrow", c"arrow"),
                size * 1.3,
                ink,
                1,
            );
        }
    }

    fn table(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let (size, ink) = (self.size, self.ink);
        let rows = annotation_rows(self.drawing, self.item, self.numbers);
        let longest = rows
            .view()
            .children()
            .map(|r| r.text(c"text").to_bytes().len())
            .max()
            .unwrap_or(0)
            .clamp(12, 56);
        let number_width = 4. * size;
        let text_width = (0.6 * longest as f64 + 1.2) * size;
        let width = number_width + text_width;
        let a = self.item.point(c"at");
        let right = add(a, v(width, 0.));
        let font = self.font();
        let title = self.expand(c"title", c"Notes");
        canvas.label(add(a, v(width * 0.5, size * 1.2)), &title, font, ink);
        canvas.line(a, right, ink, 1);
        let mut y = 2.4 * size;
        let rule = |c: &mut PlanCanvas<'_, '_>, offset| {
            c.line(add(a, v(0., offset)), add(right, v(0., offset)), ink, 1)
        };
        rule(canvas, y);
        canvas.label(add(a, v(number_width * 0.5, y + size)), c"No.", font, ink);
        canvas.label(
            add(a, v(number_width + text_width * 0.5, y + size)),
            c"Description",
            font,
            ink,
        );
        y += 2. * size;
        rule(canvas, y);
        let mut draft = json::Owned::empty_object();
        let mut cell = draft.edit();
        cell.set_flag(c"rich", true);
        cell.set_number(c"size", size);
        cell.set_number(c"width", text_width - size * 1.2);
        cell.set_text(c"color", self.field(c"color", c"#22211e"));
        for row in rows.view().children() {
            cell.set_point(c"at", add(a, v(number_width + size * 0.6, y + size * 0.4)));
            cell.set_text(c"text", row.text(c"text"));
            let layout = NoteLayout::new(self.lib, self.drawing, cell.view());
            let height = layout.height + 0.8 * size;
            canvas.label(
                add(a, v(number_width * 0.5, y + height * 0.5)),
                &note_number(row.num(c"num")),
                font,
                ink,
            );
            draw_note(canvas, cell.view(), &layout);
            y += height;
            rule(canvas, y);
        }
        canvas.line(
            add(a, v(number_width, 2.4 * size)),
            add(a, v(number_width, y)),
            ink,
            1,
        );
        canvas.line(a, add(a, v(0., y)), ink, 1);
        canvas.line(right, add(right, v(0., y)), ink, 1);
    }

    fn linked_label(&self, canvas: &mut PlanCanvas<'_, '_>, faces: Option<FaceView<'_>>) {
        let a = self.item.point(c"at");
        let tip = linked_tip(self.drawing, self.item, faces);
        if dist(a, tip) > self.size {
            let start = add(a, mul(unit(sub(tip, a)), self.size * 0.7));
            canvas.line(start, tip, self.ink, 1);
            canvas.head(
                tip,
                start,
                self.field(c"arrow", c"arrow"),
                self.size,
                self.ink,
                1,
            );
        }
        canvas.label(a, &self.label(), self.font(), self.ink);
    }

    fn arrow(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let mut draft = if self.item.flag(c"curved") {
            self.item.duplicate()
        } else {
            None
        };
        if let Some(copy) = &mut draft {
            copy.edit().set_text(c"kind", c"spline");
        }
        let line = cad_polyline(draft.as_ref().map_or(self.item, |o| o.view()), 96);
        let weight = self.weight();
        canvas.polyline(&line.points, self.ink, weight);
        if let [tip, next, ..] = line.points.as_slice() {
            canvas.head(
                *tip,
                *next,
                self.field(c"head", c"arrow"),
                self.size,
                self.ink,
                weight,
            );
        }
        if let [.., previous, end] = line.points.as_slice() {
            canvas.head(
                *end,
                *previous,
                self.item.text(c"tail"),
                self.size,
                self.ink,
                weight,
            );
        }
    }

    fn draw(&self, canvas: &mut PlanCanvas<'_, '_>, faces: Option<FaceView<'_>>) -> bool {
        match self.item.text(c"kind").to_bytes() {
            b"text" => draw_note(
                canvas,
                self.item,
                &NoteLayout::new(self.lib, self.drawing, self.item),
            ),
            b"marker" => self.marker(canvas),
            b"north" => self.north(canvas),
            b"note-schedule" => self.table(canvas),
            b"callout" | b"note" => self.callout(canvas),
            b"cloud" => self.cloud(canvas),
            b"label" => self.linked_label(canvas, faces),
            b"arrow" => self.arrow(canvas),
            _ if !self.item.field(c"at").is_null() => canvas.label(
                self.item.point(c"at"),
                self.item.text(c"text"),
                self.font(),
                self.ink,
            ),
            _ => return false,
        }
        true
    }
}

fn note_number(value: f64) -> CString {
    let mut text = format!("{value:.0}");
    text.truncate(63);
    CString::new(text).unwrap_or_default()
}

fn callout_outline(kind: &CStr, center: V, w: f64, h: f64) -> (f64, Vec<V>) {
    use std::f64::consts::PI;
    match kind.to_bytes() {
        b"box" => (w, footprint_points(center, 0., w * 2., h * 2.).to_vec()),
        b"hexagon" => {
            let sides = [
                v(-w - h * 0.6, 0.),
                v(-w, -h),
                v(w, -h),
                v(w + h * 0.6, 0.),
                v(w, h),
                v(-w, h),
            ];
            (w, sides.map(|p| add(center, p)).to_vec())
        }
        b"bubble" => {
            let r = 0.9 * fmin(w, h);
            let mut q = Vec::with_capacity(28);
            for j in 0..4 {
                let corner = v(
                    if j == 0 || j == 3 { w - r } else { -(w - r) },
                    if j < 2 { h - r } else { -(h - r) },
                );
                for k in 0..=6 {
                    let angle = (f64::from(j) + f64::from(k) / 6.) * PI * 0.5;
                    q.push(add(center, add(corner, rotate(v(r, 0.), angle))));
                }
            }
            (w, q)
        }
        _ => {
            let radius = fmax(w, h) * 1.02;
            (
                radius,
                (0..40)
                    .map(|i| add(center, rotate(v(radius, 0.), f64::from(i) * PI / 20.)))
                    .collect(),
            )
        }
    }
}

fn annotation_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    numbers: PlanRef<'_>,
    faces: FaceView<'_>,
) {
    let annotation = Annotation::new(lib, drawing, item, numbers);
    if !annotation.draw(canvas, item.is(c"kind", c"label").then_some(faces)) {
        // Older records without an anchor store a CAD shape.
        draw_cad_shape(canvas, drawing, item);
    }
}

/// # Safety
/// The editor exclusively lends a live draw pass for this call.
unsafe fn dashed(d: *mut Draw, a: V, b: V, ink: u32) {
    unsafe { PlanCanvas::bind(&mut *d) }.dash(a, b, ink);
}

/// A short borrow of the current drawing pass. The output mode can be
/// a DC, a DXF stream, a selection test, a measurement or a sample.
mod canvas {
    use super::*;

    /// All rows used as hit targets must come from the displayed plan.
    /// A private roof draft or a temporary preview can supply coordinates,
    /// but cannot be turned into a stored row by a drawing helper.
    #[derive(Clone, Copy)]
    pub(super) struct StoredPlan<'a>(PlanRef<'a>);

    #[derive(Clone, Copy)]
    pub(super) struct StoredRow<'a> {
        drawing: StoredPlan<'a>,
        group: &'static CStr,
        row: PlanRef<'a>,
    }

    impl<'a> StoredPlan<'a> {
        /// # Safety
        /// The active editor keeps this plan unchanged and all its hit
        /// targets alive through drawing, selection and hit consumption.
        pub(super) unsafe fn active(drawing: PlanRef<'a>) -> Self {
            Self(drawing)
        }

        pub(super) fn view(self) -> PlanRef<'a> {
            self.0
        }

        pub(super) fn rows(self, group: &'static CStr) -> impl Iterator<Item = StoredRow<'a>> + 'a {
            self.0.field(group).children().map(move |row| StoredRow {
                drawing: self,
                group,
                row,
            })
        }

        pub(super) fn field(self, group: &'static CStr) -> StoredRow<'a> {
            StoredRow {
                drawing: self,
                group,
                row: self.0.field(group),
            }
        }

        pub(super) fn member(self, group: &'static CStr, key: &CStr) -> StoredRow<'a> {
            StoredRow {
                drawing: self,
                group,
                row: self.0.field(group).field(key),
            }
        }

        pub(super) fn stored(self, group: &'static CStr, item: PlanRef<'_>) -> StoredRow<'a> {
            self.resolve(group, item.as_ptr().cast_mut())
        }

        /// A stale face index must not put its former tag into a new hit.
        /// An absent or detached tag behaves like an untagged room.
        pub(super) fn resolve(self, group: &'static CStr, identity: *mut Json) -> StoredRow<'a> {
            StoredRow {
                drawing: self,
                group,
                row: self.0.field(group).resolve_child(identity),
            }
        }

        pub(super) fn roof_edges(
            self,
            level: PlanRef<'_>,
        ) -> impl Iterator<Item = (RoofSegment<'a>, StoredRow<'a>, StoredRow<'a>)> + 'a {
            let owner = move |row| {
                StoredRow {
                    drawing: self,
                    group: c"roofPlanes",
                    row,
                }
                .roof_owner()
            };
            roof_segments(self.0, level)
                .into_iter()
                .map(move |edge| (edge, owner(edge.plane), owner(edge.other)))
        }
    }

    impl<'a> StoredRow<'a> {
        pub(super) fn view(self) -> PlanRef<'a> {
            self.row
        }
        pub(super) fn rows(self, group: &'static CStr) -> impl Iterator<Item = Self> + 'a {
            self.row.field(group).children().map(move |row| Self {
                drawing: self.drawing,
                group,
                row,
            })
        }

        pub(super) fn visible(self, fallback: &CStr) -> bool {
            item_visible(self.drawing.0, self.group, self.row, fallback, false)
        }

        pub(super) fn selected(self) -> bool {
            app().contains_item(self.row.as_ptr().cast_mut())
        }

        pub(super) fn roof_owner(self) -> Self {
            if self.row.has(c"dormerId") {
                let row = self
                    .drawing
                    .0
                    .field(c"dormers")
                    .find_id(self.row.text(c"dormerId"));
                if !row.is_null() {
                    return Self {
                        drawing: self.drawing,
                        group: c"dormers",
                        row,
                    };
                }
            }
            self
        }
    }

    /// The editor keeps one selected generated member separately from
    /// the drawing. This is the only transient member allowed to own hits.
    #[derive(Clone, Copy)]
    pub(super) struct FrameProxy<'a>(PlanRef<'a>);

    impl<'a> FrameProxy<'a> {
        /// # Safety
        /// The editor holds the selected proxy through hit consumption.
        pub(super) unsafe fn selected() -> Option<Self> {
            let item = app().preview_member.get();
            if item.is_null() || !selected(item) {
                return None;
            }
            // SAFETY: membership and lifetime are guaranteed by the pass.
            Some(Self(unsafe { PlanRef::from_raw(item) }))
        }

        pub(super) fn view(self) -> PlanRef<'a> {
            self.0
        }
    }

    pub(super) struct PlanCanvas<'a, 'out>(&'a mut Draw<'out>);
    impl<'a, 'out> PlanCanvas<'a, 'out> {
        /// # Safety
        /// The editor thread owns this pass. All selected destinations
        /// and the drawing must stay live until the borrow ends. Samples
        /// and other editable outputs are separate from the input plan.
        pub(super) unsafe fn bind(draw: &'a mut Draw<'out>) -> Self {
            Self(draw)
        }

        pub(super) fn own(&mut self, row: StoredRow<'a>, layer: Option<&CStr>) {
            // SAFETY: only StoredPlan can yield this identity. Its active
            // drawing outlives the output pass and the resulting selection.
            unsafe { owner_layer(self.0, row.row.as_ptr().cast_mut(), layer) }
        }

        pub(super) fn clear_owner(&mut self, layer: Option<&CStr>) {
            // SAFETY: the pass consumes the layer name now and retains no target.
            unsafe { owner_layer(self.0, null_mut(), layer) }
        }

        pub(super) fn opening_obstacles(
            &mut self,
            pass: OpeningPass,
            draw: impl FnOnce(&mut Self),
        ) {
            let start = match pass {
                OpeningPass::Symbols => 0,
                OpeningPass::Labels => 2,
            };
            let previous = std::mem::replace(&mut self.0.openings, true);
            self.0.spans[start] = self.0.obstacles.len() as i32;
            draw(self);
            self.0.spans[start + 1] = self.0.obstacles.len() as i32;
            self.0.openings = previous;
        }

        pub(super) fn generated_frame(
            &mut self,
            source: FloorPlan<'a>,
            proxy: Option<FrameProxy<'a>>,
        ) {
            if let Some(selected) = proxy {
                // SAFETY: the editor holds this selected proxy through hit consumption.
                unsafe {
                    owner_layer(
                        self.0,
                        selected.view().as_ptr().cast_mut(),
                        Some(c"framing"),
                    )
                }
            } else {
                self.clear_owner(Some(c"framing"));
            }
            if let Some(writer) = self.writer() {
                writer.plan_layer(source.library, source.stored.view(), c"framing");
            }
        }

        pub(super) fn note_clear(&mut self, bounds: FrameLabelBox) -> bool {
            note_clear(self.0, bounds)
        }

        pub(super) fn frame_note(&mut self, note: &FrameNote, ring: &[V]) -> V {
            let (obstacles, budget) = self.0.obstacle_budget();
            let (pos, boxes) = frame_position(note, ring, obstacles, tool_zoom(), budget);
            self.obstacle(boxes[0]);
            pos
        }

        pub(super) fn begin_roof_edges(&mut self) {
            self.0.roof_start = self.0.obstacles.len() as i32;
        }

        pub(super) fn end_roof_edges(&mut self) {
            self.0.roof_end = self.0.obstacles.len() as i32;
        }

        pub(super) fn has_roof(&self) -> bool {
            self.0.has_roof
        }

        pub(super) fn mark_roof(&mut self) {
            self.0.has_roof = true;
        }

        pub(super) fn pitch_position(&mut self, c: V, u: V, ring: &[V], size: f64, span: f64) -> V {
            super::pitch_position(self.0, c, u, ring, size, span)
        }

        pub(super) fn exporting(&self) -> bool {
            self.0.writer.is_some()
        }
        pub(super) fn selecting(&self) -> bool {
            self.0.selecting
        }
        pub(super) fn test_position(&self) -> V {
            if self.on_dc() {
                app().center.get()
            } else {
                self.0.test
            }
        }
        pub(super) fn switch_label(&self, key: &CStr) -> Option<CString> {
            let label = self.0.switches.as_ref()?.view().text(key);
            (!label.is_empty()).then(|| label.to_owned())
        }

        pub(super) fn with_selection(&mut self, selected: bool, paint: impl FnOnce(&mut Self)) {
            let old = std::mem::replace(&mut self.0.selected, selected);
            paint(self);
            self.0.selected = old;
        }

        pub(super) fn with_dash(&mut self, dash: i32, paint: impl FnOnce(&mut Self)) {
            let previous = std::mem::replace(&mut self.0.dash, dash);
            paint(self);
            self.0.dash = previous;
        }
        pub(super) fn sample_layer(&mut self, layer: &CStr) {
            if !layer.is_empty() {
                self.0.select_sample(Some(layer));
            }
        }

        pub(super) fn place_room<'text>(
            &self,
            ring: &[V],
            label: &'text CaptionText,
            spec: PlanRef<'_>,
        ) -> Option<PlacedCaption<'text>> {
            layout_caption(self.0, ring, label, spec)
        }

        pub(super) fn over_roof(&self, bounds: FrameLabelBox) -> bool {
            let draw = &*self.0;
            draw.has_roof
                && self.on_dc()
                && draw
                    .obstacle_span(draw.roof_start, draw.roof_end)
                    .iter()
                    .any(|&o| note_overlap(bounds, o))
        }

        pub(super) fn score(&mut self, distance: f64) {
            hit_score(self.0, distance);
        }

        pub(super) fn collecting_obstacles(&self) -> bool {
            self.0.collect || self.0.openings
        }

        pub(super) fn obstacles(&self) -> &[FrameLabelBox] {
            self.0.obstacles()
        }

        pub(super) fn obstacle(&mut self, bounds: FrameLabelBox) {
            self.0.add_obstacle(bounds);
        }

        pub(super) fn schedule(&mut self, table: PlanSchedule<'_>) {
            const INK: u32 = 0x262a2b;
            let corners = table.corners();
            self.closed(&corners, INK, 0xffffff, 1);
            if let Some(writer) = self.writer() {
                table.export(writer, INK);
            } else if self.on_dc() && !self.measuring() {
                let ink = if self.selected() {
                    PALETTE.get().line
                } else if app().monochrome.get() {
                    0
                } else {
                    INK
                };
                let a = pixel(corners[0]);
                let b = pixel(corners[2]);
                // SAFETY: this canvas owns the live destination until the
                // pass finishes. A separate saved level scopes the clip.
                if let Some(mut saved) = unsafe { SavedDc::save(self.0.dc) } {
                    table.paint(
                        &mut saved,
                        tagRECT {
                            left: a.x,
                            top: a.y,
                            right: b.x,
                            bottom: b.y,
                        },
                        ink,
                    );
                }
            }
        }

        pub(super) fn connection(&mut self, points: &[V], ink: u32, style: i32) {
            if let Some(writer) = self.writer() {
                writer.path(points, false, ink, u32::MAX, 1., style);
            } else if !self.on_dc() || self.selected() || self.measuring() || style == 0 {
                self.polyline(points, ink, 1);
            } else if let Some(pen) = Pen::dashed(style == 2, display_color(self.0, ink)) {
                // SAFETY: the canvas keeps this DC live and the guard restores
                // its background mode and pen before either can be released.
                if let Some(mut stroke) = unsafe { pen.select(self.0.dc) } {
                    stroke.transparent();
                    let pixels: Vec<_> = points.iter().copied().map(pixel).collect();
                    stroke.line(&pixels);
                }
            }
        }

        pub(super) fn selection_outline(&mut self, points: &[V]) {
            let previous = std::mem::replace(&mut self.0.selected, false);
            self.with_dash(1, |canvas| {
                canvas.closed(points, PALETTE.get().line, u32::MAX, 1)
            });
            self.0.selected = previous;
        }

        pub(super) fn writer(&mut self) -> Option<&mut DxfWriter> {
            self.0.writer.as_deref_mut()
        }
        pub(super) fn centerlines(&self) -> bool {
            self.0.writer.as_deref().is_some_and(DxfWriter::centerlines)
        }
        pub(super) fn exact_shape(&mut self, shape: PlanRef<'_>) -> bool {
            self.writer().is_some_and(|writer| writer.shape(shape))
        }
        pub(super) fn picture(&mut self, image: PlanRef<'_>, corners: [V; 3]) -> bool {
            let [a, b, d] = corners.map(|p| screen(p));
            // SAFETY: this pass owns the destination DC for the entire draw.
            unsafe { paint_plan_picture(self.0.dc, image, a, b, d, app().monochrome.get()) }
        }
        pub(super) fn path(
            &mut self,
            points: &[V],
            closed: bool,
            mut ink: u32,
            mut fill: u32,
            mut width: i32,
        ) {
            let Ok(n) = i32::try_from(points.len()) else {
                return;
            };
            if n < 2 {
                return;
            }
            let draw = &mut *self.0;
            let dash = draw.dash;
            if let Some(sample) = draw.current_sample() {
                sample_stroke(sample, dash, ink, fill, width);
            }
            if draw.measuring {
                if !draw.skip_owner || draw.trace_attached {
                    if let Some(trace) = &mut draw.capture {
                        trace.path(points, closed);
                    }
                }
                if draw.skip_owner {
                    return;
                }
                for &point in points {
                    crate::geometry::grow(&mut draw.extent, point);
                }
                return;
            }
            if let Some(writer) = draw.writer.as_deref_mut() {
                writer.path(points, closed, ink, fill, width as f64, draw.dash);
                return;
            }
            if draw.dc.is_null() {
                if draw.owner.is_null() {
                    return;
                }
                if draw.selecting {
                    marquee_geometry(draw, points, closed);
                    return;
                }
                // SAFETY: these preferences are read once before scoring the path.
                let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
                let pick = PlanPick::new(draw.test, tool_zoom(), prefs);
                pick.distances(points, closed, fill != u32::MAX, width, |score| {
                    hit_score(draw, score)
                });
                return;
            }
            let mut small = [tagPOINT::default(); 96];
            let mut large;
            let screen_points = if points.len() <= small.len() {
                &mut small[..points.len()]
            } else {
                large = vec![tagPOINT::default(); points.len()];
                &mut large[..]
            };
            for (out, &point) in screen_points.iter_mut().zip(points) {
                *out = if draw.icon_scale > 0.0 {
                    let z = add(draw.icon_origin, mul(point, draw.icon_scale));
                    tagPOINT {
                        x: px(z.x),
                        y: px(z.y),
                    }
                } else {
                    pixel(point)
                };
            }
            let selected = draw.selected;
            ink = display_color(draw, ink);
            fill = display_color(draw, fill);
            if selected && fill != u32::MAX {
                fill = blend_color(fill, PALETTE.get().fill, PALETTE.get().fill_alpha);
            }
            if !app().printing.get() && draw.icon_scale == 0. {
                width = ui_px(width);
            }
            if app().thin_lines.get() && !app().printing.get() {
                width = 1;
            }
            let Some(pen) = path_pen(ink, width, dash, selected) else {
                return;
            };
            // SAFETY: this pass keeps the destination DC live. The guard
            // restores the selected objects before the temporary pen drops.
            let Some(stroke) = (unsafe { pen.select(draw.dc) }) else {
                return;
            };
            if closed {
                stroke.polygon(screen_points, (fill != u32::MAX).then_some(fill));
            } else {
                stroke.line(screen_points);
            }
        }

        /// Some layers supply their own sample or DXF name while their
        /// strokes still belong to the wall or molding that supplied them.
        pub(super) fn geometry_owner(&mut self, row: StoredRow<'a>) {
            if self.on_dc() {
                self.0.owner = row.view().as_ptr().cast_mut();
            }
        }

        pub(super) fn fill_layer(&mut self, q: &[V; 4], color: u32) {
            if self.exporting() || self.measuring() {
                self.closed(q, u32::MAX, color, 1);
                return;
            }
            if !self.on_dc() {
                return;
            }
            let fill = PolygonFill::Solid(display_color(self.0, color));
            self.fill_pixels(&q.map(pixel), fill);
        }

        fn fill_pixels(&mut self, pixels: &[tagPOINT], fill: PolygonFill) {
            // SAFETY: this is the active drawing DC. The saved level is
            // consumed now and restores all settings before returning.
            if let Some(state) = unsafe { SavedDc::save(self.0.dc) } {
                state.fill_polygon(pixels, fill);
            }
        }

        pub(super) fn layer_pattern(&mut self, q: &[V; 4], dir: V, spacing: f64) {
            let ink = rgb(11381151);
            if self.measuring() {
                let dash = self.0.dash;
                if let Some(mut sample) = self.0.current_sample() {
                    sample.set_flag(c"hatch", true);
                    sample_stroke(sample, dash, ink, u32::MAX, 1);
                }
                return;
            }
            if let Some(writer) = self.writer() {
                writer.pattern(q, ink, atan2(dir.y, dir.x), spacing, false);
                return;
            }
            if !self.on_dc() {
                return;
            }
            let Some(pen) = Pen::solid(1, display_color(self.0, ink)) else {
                return;
            };
            // SAFETY: the stroke guard restores the pass's DC before the
            // local pen is released. Scanning only visits borrowed points.
            let Some(stroke) = (unsafe { pen.select(self.0.dc) }) else {
                return;
            };
            scan_wall_layer(q, dir, spacing, |line| {
                stroke.line(&line.map(pixel));
            });
        }

        pub(super) fn hatch_polygon(&mut self, vertices: &[V], pattern: i32, ink: u32) {
            if self.0.sample.is_some() {
                self.mark_hatch();
                return;
            }
            if vertices.len() < 3 || !self.on_dc() {
                return;
            }
            if let Some(writer) = self.writer() {
                let angle = match pattern {
                    0 | 4 => 0.,
                    1 => std::f64::consts::FRAC_PI_2,
                    2 => std::f64::consts::FRAC_PI_4,
                    _ => -std::f64::consts::FRAC_PI_4,
                };
                writer.pattern(
                    vertices,
                    ink,
                    angle,
                    8. / tool_zoom(),
                    matches!(pattern, 4 | 5),
                );
                return;
            }
            self.hatch_pixels(vertices, pattern, display_color(self.0, ink), false);
        }

        fn hatch_pixels(&mut self, vertices: &[V], pattern: i32, ink: u32, transparent: bool) {
            let mut small = [tagPOINT::default(); 96];
            let mut large;
            let pixels = if vertices.len() <= small.len() {
                &mut small[..vertices.len()]
            } else {
                large = vec![tagPOINT::default(); vertices.len()];
                &mut large[..]
            };
            for (slot, &p) in pixels.iter_mut().zip(vertices) {
                *slot = pixel(p);
            }
            self.fill_pixels(
                pixels,
                PolygonFill::Hatch {
                    pattern,
                    ink,
                    transparent,
                },
            );
        }

        pub(super) fn mark_hatch(&mut self) {
            if let Some(mut sample) = self.0.current_sample() {
                sample.set_flag(c"hatch", true);
            }
        }

        pub(super) fn shadow_hatch(&mut self, outline: &[V], shade: u32) {
            if let Some(writer) = self.writer() {
                writer.pattern(
                    outline,
                    shade,
                    -std::f64::consts::FRAC_PI_4,
                    8. / tool_zoom(),
                    false,
                );
            } else if self.on_dc() && !self.measuring() && !self.selected() {
                let ink = if app().monochrome.get() {
                    0x969696
                } else {
                    shade
                };
                self.hatch_pixels(outline, 3, ink, true);
            }
        }

        pub(super) fn duct_hatch(
            &mut self,
            corners: &[V; 4],
            u: V,
            spacing: f64,
            supply: bool,
            col: u32,
        ) {
            if !self.exporting() && spacing * tool_zoom() < 2.5 {
                return;
            }
            let normal = rotate(
                u,
                if supply {
                    std::f64::consts::FRAC_PI_4
                } else {
                    -std::f64::consts::FRAC_PI_4
                },
            );
            if let Some(writer) = self.writer() {
                writer.pattern(
                    corners,
                    col,
                    atan2(normal.y, normal.x) + std::f64::consts::FRAC_PI_2,
                    spacing,
                    false,
                );
                return;
            }
            let ink = blend_color(PALETTE.get().background, display_color(self.0, col), 0.45);
            let Some(pen) = Pen::solid(1, ink) else {
                return;
            };
            // SAFETY: the canvas keeps its destination alive. The selected
            // pen is restored before either the pen or the canvas can be released.
            if !self.on_dc() {
                return;
            }
            let Some(stroke) = (unsafe { pen.select(self.0.dc) }) else {
                return;
            };
            hatch_segments(corners, normal, spacing, |edge| {
                stroke.line(&edge.map(pixel));
            });
        }

        pub(super) fn hatch(&mut self, points: &[V], angle: f64, spacing: f64, ink: u32) {
            self.mark_hatch();
            if let Some(writer) = self.writer() {
                writer.pattern(points, ink, angle, spacing, false);
                return;
            }
            if !self.on_dc() || self.measuring() || points.len() < 3 {
                self.closed(points, ink, u32::MAX, 1);
                return;
            }
            let mut budget = self.0.hatch_budget;
            if !hatch_lines(points, angle, spacing, tool_zoom(), &mut budget, |a, b| {
                self.line(a, b, ink, 1)
            }) {
                self.closed(points, ink, u32::MAX, 1);
            }
            self.0.hatch_budget = budget;
        }
        pub(super) fn dimension(&mut self, drawing: PlanRef<'_>, a: V, b: V, offset: f64) {
            const INK: u32 = 43 | (42 << 8) | (38 << 16);
            let n = perp(unit(sub(b, a)));
            let q = mul(n, offset);
            let (x, y) = (add(a, q), add(b, q));
            self.line(a, x, INK, 1);
            self.line(b, y, INK, 1);
            self.line(x, y, INK, 1);
            let tick = mul(rotate(n, std::f64::consts::FRAC_PI_4), 4. / tool_zoom());
            for p in [x, y] {
                self.line(sub(p, tick), add(p, tick), INK, 1);
            }
            let label =
                CString::new(plan_length_text(drawing, dist(a, b)).as_bytes()).unwrap_or_default();
            self.label(
                add(mul(add(x, y), 0.5), mul(n, -10. / tool_zoom())),
                &label,
                13,
                INK,
            );
        }
        pub(super) fn box_dimensions(&mut self, drawing: PlanRef<'_>, a: V, b: V) {
            let z = v(b.x, a.y);
            let gap = 18. / tool_zoom();
            if fabs(a.x - b.x) >= 1. {
                let side = if b.y > a.y { -1. } else { 1. };
                self.dimension(drawing, a, z, side * copysign(gap, b.x - a.x));
            }
            if fabs(a.y - b.y) >= 1. {
                let side = if b.x > a.x { -1. } else { 1. };
                self.dimension(drawing, z, b, side * copysign(gap, b.y - a.y));
            }
        }

        pub(super) fn fitting(&self) -> bool {
            self.0.fitting
        }

        pub(super) fn overlay(&mut self, paint: impl FnOnce(&mut PlanCanvas<'_, '_>)) {
            if !self.on_dc() {
                return;
            }
            let mut faded = Draw {
                dc: self.0.dc,
                overlay: true,
                ..Default::default()
            };
            // Reborrow only the live DC for this call. No hit destinations
            // or mutable samples are shared with the outer pass.
            paint(&mut PlanCanvas(&mut faded));
        }

        pub(super) fn device_rings(&mut self, targets: &[(V, f64)]) {
            let Some(pen) = Pen::dashed(false, display_color(self.0, 0x0677d9)) else {
                return;
            };
            // SAFETY: the canvas borrows the DC until the stroke restores
            // both the previous background mode and the previous pen.
            let Some(mut stroke) = (unsafe { pen.select(self.0.dc) }) else {
                return;
            };
            stroke.transparent();
            for &(pos, radius) in targets {
                let diagonal = v(radius, radius);
                stroke.ellipse(pixel(sub(pos, diagonal)), pixel(add(pos, diagonal)), None);
            }
        }

        // The transparent band leaves doors, grid lines and intersections
        // visible through the preview. Fall back to a solid tint without a DC.
        pub(super) fn wall_band(&mut self, band: &[V]) {
            if !(3..=722).contains(&band.len()) {
                return;
            }
            let line = PALETTE.get().line;
            let pixels: Vec<_> = band.iter().copied().map(pixel).collect();
            // SAFETY: restore the canvas clip before the outline is stroked,
            // including when Windows cannot allocate the translucent fill.
            let filled = unsafe { SavedDc::save(self.0.dc) }
                .is_some_and(|mut dc| dc.blend_polygon(&pixels, line, 89));
            let fill = if filled {
                u32::MAX
            } else {
                blend_color(PALETTE.get().background, line, 0.35)
            };
            self.closed(band, line, fill, 1);
        }

        pub(super) fn paste_strokes(&mut self, segments: &[[V; 2]], delta: V, color: u32) {
            let Some(pen) = Pen::solid(1, color) else {
                return;
            };
            // SAFETY: the canvas owns this DC until the stroke is restored.
            let Some(stroke) = (unsafe { pen.select(self.0.dc) }) else {
                return;
            };
            let mut lines = [[tagPOINT::default(); 2]; 256];
            for chunk in segments.chunks(lines.len()) {
                for (line, pair) in lines.iter_mut().zip(chunk) {
                    *line = pair.map(|point| pixel(add(point, delta)));
                }
                stroke.segments(&lines[..chunk.len()]);
            }
        }
        pub(super) fn sampling(&self) -> bool {
            self.0.samples.is_some()
        }
        pub(super) fn on_dc(&self) -> bool {
            !self.0.dc.is_null()
        }
        pub(super) fn polygon(&mut self, points: &[V], ink: u32, fill: u32) {
            self.closed(points, ink, fill, 1);
        }
        pub(super) fn line(&mut self, a: V, b: V, ink: u32, width: i32) {
            self.polyline(&[a, b], ink, width);
        }

        pub(super) fn dash(&mut self, a: V, b: V, ink: u32) {
            if self.0.sample.is_some() {
                self.with_dash(1, |canvas| canvas.line(a, b, ink, 1));
                return;
            }
            if let Some(writer) = self.writer() {
                writer.path(&[a, b], false, ink, u32::MAX, 1., 1);
                return;
            }
            if !self.on_dc() || self.selected() || self.measuring() {
                self.line(a, b, ink, 1);
                return;
            }
            let Some(pen) = Pen::dashed(false, display_color(self.0, ink)) else {
                return;
            };
            // SAFETY: the canvas keeps its DC live through the scoped stroke.
            let Some(stroke) = (unsafe { pen.select(self.0.dc) }) else {
                return;
            };
            stroke.line(&[pixel(a), pixel(b)]);
        }

        pub(super) fn label(&mut self, at: V, text: &CStr, size: i32, ink: u32) {
            self.caption(at, text, size, ink, 0., false, false, false, 6);
        }
        pub(super) fn measuring(&self) -> bool {
            self.0.measuring
        }
        pub(super) fn selected(&self) -> bool {
            self.0.selected
        }
        pub(super) fn polyline(&mut self, points: &[V], ink: u32, width: i32) {
            self.path(points, false, ink, u32::MAX, width);
        }

        pub(super) fn unselected_disk(
            &mut self,
            c: V,
            radius: f64,
            ink: u32,
            fill: u32,
            width: i32,
        ) {
            let previous = std::mem::replace(&mut self.0.selected, false);
            self.disk(c, radius, ink, fill, width);
            self.0.selected = previous;
        }

        pub(super) fn disk(&mut self, c: V, radius: f64, ink: u32, fill: u32, width: i32) {
            use std::f64::consts::PI;
            let dash = self.0.dash;
            if let Some(writer) = self.writer() {
                writer.circle(c, radius, 0., 2. * PI, ink, fill, f64::from(width), dash);
                return;
            }
            let points: [V; 40] =
                std::array::from_fn(|i| add(c, rotate(v(radius, 0.), (i * 2) as f64 * PI / 40.)));
            self.closed(&points, ink, fill, width);
        }
        pub(super) fn extension(&mut self, foot: &DimFoot, ink: u32, weight: i32) {
            self.0.dash = if foot.center { 3 } else { 0 };
            self.line(foot.start, foot.end, ink, weight);
            self.0.dash = 0;
        }
        pub(super) fn closed(&mut self, points: &[V], ink: u32, fill: u32, width: i32) {
            self.path(points, true, ink, fill, width);
        }
        pub(super) fn head(
            &mut self,
            tip: V,
            previous: V,
            kind: &CStr,
            scale: f64,
            ink: u32,
            weight: i32,
        ) {
            use std::f64::consts::PI;
            if kind.is_empty() || kind == c"none" || dist(tip, previous) < 1e-8 {
                return;
            }
            let delta = mul(unit(sub(previous, tip)), scale);
            match kind.to_bytes() {
                b"dot" => {
                    let dot: [V; 16] = std::array::from_fn(|i| {
                        add(tip, rotate(mul(delta, 0.22), i as f64 * PI / 8.))
                    });
                    self.polygon(&dot, ink, ink);
                }
                b"tick" | b"slash" => {
                    let axis = rotate(mul(delta, 0.52), PI / 4.);
                    self.line(sub(tip, axis), add(tip, axis), ink, weight);
                }
                _ => {
                    let arrow = [
                        add(tip, rotate(delta, 0.34)),
                        tip,
                        add(tip, rotate(delta, -0.34)),
                    ];
                    if kind == c"open" {
                        self.polyline(&arrow, ink, weight);
                    } else {
                        self.closed(&arrow, ink, ink, weight);
                    }
                }
            }
        }
        fn ink(&self, color: u32) -> u32 {
            if self.selected() {
                PALETTE.get().line
            } else {
                display_color(self.0, color)
            }
        }
        fn font(
            height: i32,
            rotation: i32,
            bold: bool,
            italic: bool,
            underline: bool,
        ) -> Option<UiFont> {
            UiFont::new(
                height.saturating_neg(),
                rotation,
                if bold { 700 } else { 400 },
                italic,
                underline,
                if app().printing.get() { 4 } else { 5 },
            )
        }

        pub(super) fn note_lines(&mut self, note: &NoteLayout<'_>, ink: u32) {
            if let Some(writer) = self.writer() {
                let mut label = String::new();
                for (i, line) in note.lines().enumerate() {
                    if i != 0 {
                        label.push('\n');
                    }
                    label.push_str(&String::from_utf16_lossy(line));
                }
                let text = CString::new(label).unwrap_or_default();
                writer.caption(note.at, &text, note.size, note.angle, ink, note.align, 2);
                return;
            }
            if !self.on_dc() || self.measuring() {
                return;
            }
            let height = px(clamp(note.size * app().zoom.get(), 2., 1024.));
            let angle = px(-note.angle * 1800. / std::f64::consts::PI);
            let Some(font) = Self::font(height, angle, note.bold, note.italic, note.underline)
            else {
                return;
            };
            // SAFETY: all text operations finish before the font or DC
            // is released. The guard also owns the saved drawing state.
            let Some(mut run) = (unsafe { font.select(self.0.dc) }) else {
                return;
            };
            run.style(self.ink(ink), note.align, None);
            for (index, line) in note.lines().enumerate() {
                let at = pixel(note.location(0., index as f64 * 1.2 * note.size));
                run.draw(at, line);
            }
        }

        pub(super) fn caption(
            &mut self,
            at: V,
            text: &CStr,
            mut size: i32,
            ink: u32,
            angle: f64,
            bold: bool,
            italic: bool,
            fill: bool,
            align: u32,
        ) {
            let d = &mut *self.0;
            if text.is_empty() || d.fitting {
                return;
            }
            if let Some(mut sample) = d.current_sample() {
                sample_ink(&mut sample, c"color", ink);
                sample_mode(&mut sample, c"textSize", c"textSizes", size.clamp(1, 512));
            }
            if d.selecting && !d.measuring && d.centers {
                marquee_geometry(d, &[at], false);
                return;
            }
            let span = text.to_bytes().len() as f64 * f64::from(size);
            if d.measuring || d.selecting {
                if !d.dc.is_null() || !d.measuring {
                    let w = fmax(f64::from(size), span * 0.59) / tool_zoom();
                    let h = f64::from(size) * 1.25 / tool_zoom();
                    let x = match align {
                        0 => w * 0.5,
                        2 => -w * 0.5,
                        _ => 0.,
                    };
                    let center = add(at, rotate(v(x, 0.), angle));
                    let corners = footprint_points(center, angle, w, h);
                    if d.measuring {
                        for p in corners {
                            grow(&mut d.extent, p);
                        }
                    } else {
                        marquee_geometry(d, &corners, true);
                    }
                }
                return;
            }
            let obstacle = |half_width, half_height| FrameLabelBox {
                center: at,
                axis: rotate(v(1., 0.), angle),
                half_width,
                half_height,
                wall: false,
            };
            if let Some(writer) = d.writer.as_deref_mut() {
                writer.caption(
                    at,
                    text,
                    f64::from(size) * 0.72 / tool_zoom(),
                    angle,
                    ink,
                    align,
                    1,
                );
                if d.collect && !d.openings {
                    d.add_obstacle(obstacle(
                        span * 0.3 / tool_zoom(),
                        f64::from(size) * 0.55 / tool_zoom(),
                    ));
                }
                return;
            }
            if d.dc.is_null() {
                let mut diff = rotate(mul(sub(at, d.test), tool_zoom()), -angle);
                let half = fmax(10., span * 0.3);
                if align != 6 {
                    diff.x += if align == 0 { -half } else { half };
                }
                if !d.owner.is_null()
                    && fabs(diff.y) < f64::from(size) * 0.75
                    && fabs(diff.x) < half
                {
                    // SAFETY: the pass keeps its current drawable alive.
                    let owner = unsafe { PlanRef::from_raw(d.owner) };
                    let room = !owner.field(c"name").is_null() && !owner.field(c"at").is_null();
                    hit_score(d, if room { 100000. } else { 0. });
                }
                return;
            }
            let mut buf = [0u16; 1024];
            write_wide(&mut buf, text);
            let units = wide_content(&buf);
            if !app().printing.get() {
                size = ui_px(size);
            }
            let zoom = app().zoom.get();
            let start = pixel(add(
                at,
                rotate(v(0., -f64::from(size) / (2. * zoom)), angle),
            ));
            let rotation =
                round(-fmod(angle, std::f64::consts::TAU) * 1800. / std::f64::consts::PI) as i32;
            let Some(font) = Self::font(size, rotation, bold, italic, false) else {
                return;
            };
            // SAFETY: this thread owns the DC for the pass. The selection
            // ends before the local font and all text is borrowed by slice.
            let Some(mut run) = (unsafe { font.select(d.dc) }) else {
                return;
            };
            if d.collect && !d.openings {
                if let Some(measure) = run.measure(units) {
                    d.add_obstacle(obstacle(
                        f64::from(measure.cx) * 0.5 / zoom + 1.5,
                        f64::from(measure.cy) * 0.5 / zoom + 1.5,
                    ));
                }
            }
            run.style(self.ink(ink), align, fill.then(|| PALETTE.get().background));
            run.draw(start, units);
        }
    }
}
use canvas::{FrameProxy, PlanCanvas, StoredPlan, StoredRow};

fn plan_rails(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    rails: &Rails<'_>,
    ghost: bool,
) {
    let ink = rgb(if ghost { 0x71747a } else { 0x2b2a26 });
    for piece in rails.pieces() {
        let r = piece.run();
        let owner = piece.owner;
        if r.guard && !item_visible(drawing, c"stairs", owner, c"stairs", false) {
            continue;
        }
        let angle = atan2(r.b.y - r.a.y, r.b.x - r.a.x);
        let width = if piece.style == c"solid" {
            owner.number(c"thickness", 4.5)
        } else {
            owner.number(c"handrailWidth", 2.5)
        };
        let q = footprint_points(mul(add(r.a, r.b), 0.5), angle, dist(r.a, r.b), width);
        canvas.polygon(&q, ink, rgb(0xf5f4ef));
        if !canvas.on_dc() {
            continue;
        }
        let size = post_width(owner);
        let last = r.posts + 1;
        for j in 0..=last {
            if j == 0 && !r.start || j == last && !r.end {
                continue;
            }
            let pos = add(r.a, mul(sub(r.b, r.a), f64::from(j) / f64::from(last)));
            let post = footprint_points(pos, angle, size, size);
            canvas.polygon(&post, ink, rgb(0xd7d4cc));
        }
    }
}

struct StairPlan<'a> {
    stair: PlanRef<'a>,
    layout: StairLayout,
    ghost: bool,
    start: Option<[V; 2]>,
    end: [V; 2],
}
impl StairPlan<'_> {
    fn mode(&self, after: bool) -> &std::ffi::CStr {
        if !self.layout.has_break || self.ghost == after {
            return c"normal";
        }
        let value = self
            .stair
            .text(if after { c"breakAfter" } else { c"breakBefore" });
        if !value.is_empty() {
            value
        } else if after {
            c"outline"
        } else {
            c"nothing"
        }
    }
    fn tread(&mut self, canvas: &mut PlanCanvas<'_, '_>, step: StairStep<'_>) {
        let layout = self.layout;
        let ink = rgb(0x2b2a26);
        let mut a = mul(add(step.front[0], step.front[1]), 0.5);
        let mut b = mul(add(step.back[0], step.back[1]), 0.5);
        let mut normal = perp(unit(sub(layout.break_b, layout.break_a)));
        if dot(normal, sub(b, a)) < 0. {
            normal = mul(normal, -1.);
        }
        let cut = layout.has_break && step.flight != 0 && step.flight == layout.break_flight;
        for i in 0..if cut { 2 } else { 1 } {
            let after = if cut {
                i != 0
            } else {
                step.index >= layout.break_index
            };
            let mode = self.mode(after);
            if mode == c"nothing" {
                continue;
            }
            let mut clipped = [V::default(); 36];
            let points = if cut {
                let norm = mul(normal, if after { 1. } else { -1. });
                let n = clip_into(step.points, norm, dot(layout.break_a, norm), &mut clipped);
                &clipped[..n]
            } else {
                step.points
            };
            if points.len() < 3 {
                continue;
            }
            if mode == c"outline" && canvas.on_dc() {
                for (a, b) in ring_sides(points) {
                    canvas.dash(a, b, rgb(0x77756e));
                }
            } else {
                canvas.polygon(points, ink, rgb(0xffffff));
            }
        }
        if step.ramp {
            canvas.line(step.front[0], b, ink, 1);
            canvas.line(step.front[1], b, ink, 1);
        }
        if !canvas.on_dc() || step.landing {
            return;
        }
        let after = layout.has_break && step.start >= layout.break_at;
        if self.mode(after) == c"nothing" && (!layout.has_break || step.end <= layout.break_at) {
            return;
        }
        if layout.has_break && layout.break_at > step.start && layout.break_at < step.end {
            let cut = add(
                a,
                mul(
                    sub(b, a),
                    (layout.break_at - step.start) / (step.end - step.start),
                ),
            );
            if self.mode(true) == c"nothing" {
                b = cut;
            }
            if self.mode(false) == c"nothing" {
                a = cut;
            }
        }
        self.start.get_or_insert([a, b]);
        self.end = [a, b];
        if self.mode(after) != c"outline" {
            canvas.line(a, b, ink, 1);
        }
        if self.stair.flag(c"showWalkline") {
            let off = clamp(
                self.stair.number(c"walkline", 12.) / fmax(1., self.stair.num(c"width")),
                0.,
                1.,
            );
            let inner = usize::from(!self.stair.is(c"turn", c"left"));
            let position =
                |pair: [V; 2]| add(pair[inner], mul(sub(pair[1 - inner], pair[inner]), off));
            canvas.dash(position(step.front), position(step.back), rgb(0x5b6778));
        }
    }
    fn caption(&self, canvas: &mut PlanCanvas<'_, '_>) {
        let ink = rgb(0x2b2a26);
        let down = self.ghost || self.stair.flag(c"down");
        let mut pos = self.layout.label;
        if let Some(first) = self.start {
            let [tip, tail] = if down {
                first
            } else {
                [self.end[1], self.end[0]]
            };
            let back = unit(sub(tail, tip));
            let dir = mul(back, clamp(10. / tool_zoom(), 2., 12.));
            let head = [add(tip, rotate(dir, 0.4)), tip, add(tip, rotate(dir, -0.4))];
            canvas.polygon(&head, ink, ink);
            let [x, y] = if down {
                [self.end[1], self.end[0]]
            } else {
                first
            };
            pos = add(x, mul(unit(sub(y, x)), clamp(12. / tool_zoom(), 3., 18.)));
        }
        let label = self.stair.text(c"label");
        let label = if !label.is_empty() {
            label
        } else if self.stair.is(c"type", c"landing") {
            c"LANDING"
        } else if down {
            c"DN"
        } else {
            c"UP"
        };
        canvas.label(pos, label, 12, ink);
    }
}

fn draw_stair_layout(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    stair: PlanRef<'_>,
    above: bool,
    mut layout: StairLayout,
) {
    if stair.is(c"type", c"spiral") || stair.flag(c"down") {
        layout.has_break = false;
    }
    let mut marks = StairPlan {
        stair,
        layout,
        ghost: above,
        start: None,
        end: [V::default(); 2],
    };
    visit_stair(drawing, stair, |step| marks.tread(canvas, step));
    if !canvas.on_dc() {
        return;
    }
    let mut rails = Rails::default();
    rails.stair(drawing, stair);
    if layout.has_break {
        rails.clip_at(
            layout.base + layout.riser * (f64::from(layout.break_index) + 1.5),
            above,
        );
    }
    plan_rails(canvas, drawing, &rails, above);
    if layout.has_break {
        canvas.line(layout.break_a, layout.break_b, rgb(0x2b2a26), 2);
    }
    marks.caption(canvas);
}

/// A temporary viewport for a stair, roof or utility preview. Nested
/// previews restore the surrounding viewport, including the palette.
struct PlanExample {
    _dc: SavedDc,
    width: i32,
    height: i32,
    center: V,
    zoom: f64,
    colors: PlanPalette,
}

impl PlanExample {
    /// # Safety
    /// The editor thread owns this DC and its preferences for the preview.
    /// End nested drawings before dropping the outer guard.
    unsafe fn begin(dc: *mut c_void, r: tagRECT, bounds: Bounds) -> Option<Self> {
        let width = r.right.checked_sub(r.left)?;
        let height = r.bottom.checked_sub(r.top)?;
        if !bounds.valid || width < 32 || height < 32 || !on_editor_thread() {
            return None;
        }
        // SAFETY: the guard and saved DC stay on this thread.
        let previous = Self {
            _dc: unsafe { SavedDc::save(dc) }?,
            width: app().width.get(),
            height: app().height.get(),
            center: app().center.get(),
            zoom: app().zoom.get(),
            colors: PALETTE.get(),
        };
        // SAFETY: the DC is live and saved. Any setup failure unwinds the
        // selections and clipping region with the guard.
        if unsafe {
            IntersectClipRect(dc, r.left, r.top, r.right, r.bottom) == 0
                || SetViewportOrgEx(dc, r.left, r.top, null_mut()) == 0
                || SetBkMode(dc, 1) == 0
        } {
            return None;
        }
        app().width.set(width);
        app().height.set(height);
        app().center.set(mul(add(bounds.lo, bounds.hi), 0.5));
        app().zoom.set(fmin(
            (width as f64 - 28.) / fmax(1., bounds.hi.x - bounds.lo.x),
            (height as f64 - 28.) / fmax(1., bounds.hi.y - bounds.lo.y),
        ));
        // SAFETY: read the preferences into a value before calling GDI.
        PALETTE.set(plan_palette(unsafe {
            PlanRef::from_raw(app().prefs.get())
        }));
        let mut area = tagRECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        unsafe { theme_fill(dc, &mut area, PALETTE.get().background) };
        Some(previous)
    }
}

impl Drop for PlanExample {
    fn drop(&mut self) {
        app().width.set(self.width);
        app().height.set(self.height);
        app().center.set(self.center);
        app().zoom.set(self.zoom);
        PALETTE.set(self.colors);
    }
}

fn example_walls(plan: PlanRef<'_>, level: &std::ffi::CStr) -> Vec<(V, V, f64)> {
    plan.field(c"walls")
        .children()
        .filter(|w| w.is(c"levelId", level))
        .map(|w| (w.point(c"a"), w.point(c"b"), w.num(c"thickness")))
        .collect()
}

fn draw_example_walls(canvas: &mut PlanCanvas<'_, '_>, walls: &[(V, V, f64)]) {
    let zoom = tool_zoom();
    for &(a, b, thickness) in walls {
        canvas.line(
            a,
            b,
            0xc2c2c2,
            clamp(round(thickness * zoom), 1., 12.) as i32,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn draw_stair_example(
    dc: *mut c_void,
    r: tagRECT,
    p: *mut Json,
    o: *mut Json,
    layout: StairLayout,
) {
    let Some(_viewport) = (unsafe { PlanExample::begin(dc, r, layout.box_) }) else {
        return;
    };
    let mut d: Draw = Draw {
        dc: dc,
        ..Default::default()
    };
    // SAFETY: the local pass and its saved DC are valid until this preview ends.
    unsafe {
        draw_stair_layout(
            &mut PlanCanvas::bind(&mut d),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            false,
            layout,
        )
    };
}

fn lower_stairs(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    index: i32,
    graph: FaceView<'_>,
) {
    let below = drawing.field(c"levels").at(index.saturating_sub(1));
    for stair in drawing.field(c"stairs").children() {
        if !stair.is(c"levelId", below.id())
            || stair.flag(c"down")
            || !stair.option(c"displayAbove", true)
            || !item_visible(drawing, c"stairs", stair, c"stairs", false)
        {
            continue;
        }
        let layout = stair_profile(drawing, stair);
        if !stair.is(c"displayAbove", c"always") {
            let x = mul(add(layout.top[0], layout.top[1]), 0.5);
            if graph.room_at(x) < 0 && graph.room_at(layout.label) < 0 {
                continue;
            }
        }
        draw_stair_layout(canvas, drawing, stair, true, layout);
    }
    let mut guards = Rails::default();
    guards.guards(lib, drawing, index, Some(graph));
    plan_rails(canvas, drawing, &guards, true);
}

fn pitch_position(d: &mut Draw, c: V, u: V, ring: &[V], size: f64, span: f64) -> V {
    const SHIFTS: [i32; 13] = [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6];
    let points = i32::try_from(ring.len()).unwrap_or(i32::MAX);
    let work = points.saturating_mul(2).saturating_add(1);
    for (i, &a) in SHIFTS.iter().enumerate() {
        for &b in &SHIFTS[..=i] {
            for (x, y) in [(b, a), (a, b)]
                .into_iter()
                .take(if a == b { 1 } else { 2 })
            {
                let at = add(
                    c,
                    add(mul(u, f64::from(x * 16)), mul(perp(u), f64::from(y * 16))),
                );
                let label = FrameLabelBox {
                    center: at,
                    axis: v(1., 0.),
                    half_width: size * 1.65 + 1.5,
                    half_height: size * 0.75 + 1.,
                    wall: false,
                };
                let arrow = FrameLabelBox {
                    center: add(at, mul(u, span * 0.5)),
                    axis: u,
                    half_width: span * 0.5,
                    half_height: 3.5,
                    wall: false,
                };
                d.note_budget = d.note_budget.saturating_sub(work);
                if d.note_budget < 0 {
                    return c;
                }
                if !note_inside(label, ring) || (span != 0. && !note_inside(arrow, ring)) {
                    continue;
                }
                let (obstacles, budget) = d.obstacle_budget();
                let mut hit = false;
                for &other in obstacles {
                    *budget -= 1;
                    if *budget <= 0 {
                        return c;
                    }
                    if note_overlap(label, other) || (span != 0. && note_overlap(arrow, other)) {
                        hit = true;
                        break;
                    }
                }
                if !hit {
                    if span != 0. {
                        d.add_obstacle(arrow);
                    }
                    return at;
                }
            }
        }
    }
    c
}

struct PitchArrow {
    center: V,
    up: V,
    flat: bool,
    label: std::ffi::CString,
}

fn pitch_label(pitch: f64, degrees: bool) -> std::ffi::CString {
    if pitch < 0.01 {
        return c"FLAT".to_owned();
    }
    if degrees {
        let angle = atan(pitch / 12.) * 180. / std::f64::consts::PI;
        std::ffi::CString::new(format!("{angle:.1}°")).unwrap()
    } else {
        bounded_label(&[&four_digits(pitch), c" : 12"], 63)
    }
}

fn roof_arrow(r: PlanRef<'_>, ring: &[V], degrees: bool) -> Option<PitchArrow> {
    if ring.len() < 3 || outline_area(ring).abs() < 16. * 144. || !r.field(c"dormerId").is_null() {
        return None;
    }
    let mut center = ring_mean(ring);
    if !contains(ring, center) {
        center = ring_ear_anchor(ring, |p| contains(ring, p))?;
    }
    let pitch = r.num(c"pitch");
    Some(PitchArrow {
        center,
        up: unit(r.point(c"up")),
        flat: pitch < 0.01,
        label: pitch_label(pitch, degrees),
    })
}

fn pitch_arrow(canvas: &mut PlanCanvas<'_, '_>, arrow: &PitchArrow, ring: &[V], ink: u32) {
    let mut c = arrow.center;
    let u = arrow.up;
    let px_height: i32 = px(clamp(7.0f64 * tool_zoom(), 8.0f64, 48.0f64));
    c = canvas.pitch_position(
        c,
        u,
        ring,
        (px_height as f64) / fmax(0.001f64, tool_zoom()),
        ((if arrow.flat { 0 } else { 33 }) as f64),
    );
    canvas.label(c, &arrow.label, px_height, ink);
    if arrow.flat {
        return;
    }
    let span: f64 = ring_ray_reach(ring, c, u, 38.0f64);
    let font: f64 = (px_height as f64) / fmax(0.001f64, tool_zoom());
    let gap: f64 = fmax(
        7.0f64,
        font * (fabs(u.x) * paper_width(&arrow.label, false, false) * 0.53f64
            + fabs(u.y) * 0.65f64)
            + 1.5f64,
    );
    if span < fmax(20.0f64, gap + 12.0f64) {
        return;
    }
    let end: V = add(c, mul(u, span - 5.0f64));
    let base: V = sub(end, mul(u, 6.0f64));
    let side: V = mul(perp(u), 2.8f64);
    let a: [V; 3] = [end, add(base, side), sub(base, side)];
    canvas.line(add(c, mul(u, gap)), end, ink, 1);
    canvas.path(&a, true, ink, ink, 1);
}

struct RoofExample {
    ring: Vec<V>,
    holes: Vec<Vec<V>>,
    arrow: Option<PitchArrow>,
}

fn example_planes(plan: PlanRef<'_>, level: &std::ffi::CStr) -> (Bounds, Vec<RoofExample>) {
    let mut bounds = Bounds::default();
    let degrees = plan.settings().flag(c"roofPitchDegrees");
    let all = plan.field(c"roofPlanes");
    let mut planes = Vec::new();
    for plane in all.children().filter(|r| r.is(c"levelId", level)) {
        let ring: Vec<_> = plane
            .field(c"outline")
            .children()
            .map(PlanRef::xy)
            .collect();
        for &point in &ring {
            crate::geometry::grow(&mut bounds, point);
        }
        let holes = plane_openings(plane)
            .children()
            .map(|ring| ring.children().map(PlanRef::xy).collect())
            .collect();
        let arrow = if ring.len() < 256 && all.count() < 256 {
            roof_arrow(plane, &ring, degrees)
        } else {
            None
        };
        planes.push(RoofExample { ring, holes, arrow });
    }
    (bounds, planes)
}

/// # Safety
/// The editor owns the DC for this preview. The plan and terminated
/// level name must be readable while the geometry is copied.
#[no_mangle]
pub unsafe extern "C" fn draw_roof_example(
    dc: *mut c_void,
    r: tagRECT,
    p: *mut Json,
    level: *mut i8,
) {
    if level.is_null() || dc.is_null() || !on_editor_thread() {
        return;
    }

    // SAFETY: the caller lends the plan, DC and terminated level ID.
    let Some(mut state) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    unsafe {
        paint_roof_sample(
            &mut state,
            r,
            PlanRef::from_raw(p),
            std::ffi::CStr::from_ptr(level),
        )
    };
}

pub(crate) fn paint_roof_sample(state: &mut SavedDc, r: tagRECT, plan: PlanRef<'_>, level: &CStr) {
    let (bounds, planes) = example_planes(plan, level);
    let walls = example_walls(plan, level);
    let dc = state.dc();
    // SAFETY: the saved DC stays alive until the viewport is restored.
    let Some(_viewport) = (unsafe { PlanExample::begin(dc, r, bounds) }) else {
        return;
    };
    let mut draw = Draw {
        dc,
        ..Default::default()
    };
    let ink = 0x785b4d;

    // SAFETY: the viewport keeps its DC live for this entire example.
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    draw_example_walls(&mut canvas, &walls);
    for plane in planes {
        canvas.path(&plane.ring, true, ink, u32::MAX, 1);
        if let Some(arrow) = plane.arrow {
            pitch_arrow(&mut canvas, &arrow, &plane.ring, ink);
        }
        for hole in plane.holes {
            canvas.path(&hole, true, ink, u32::MAX, 1);
        }
    }
}

fn roof_opening_preview(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    draft: OpeningDraft<'_>,
    a: V,
    ink: u32,
) {
    let Some(item) = draft.item else {
        return;
    };
    let host = draft.host;
    if item.view().has(c"at") {
        if let Some(model) = build_dormer(drawing, item.view(), host) {
            for plane in model.view().field(c"planes").children() {
                let outline = plane.field(c"outline");
                let n = outline.count();
                for j in 0..n {
                    canvas.dash(outline.at(j).xy(), outline.at((j + 1) % n).xy(), ink);
                }
            }
        }
        let half = mul(perp(host.point(c"up")), item.view().num(c"width") * 0.5);
        canvas.line(add(a, half), sub(a, half), ink, 2);
    } else {
        let outline = SkyOutline::read(item.view(), host);
        canvas.path(outline.points(), true, ink, u32::MAX, 2);
    }
}

const ROOF_INK: u32 = 0x785b4d;
const ROOF_TRIM: u32 = 0x634a3d;
const DORMER_WALL: u32 = 0x80706d;
const ROOF_WARNING: u32 = 0x2b39c0;

fn roof_plane_plan(canvas: &mut PlanCanvas<'_, '_>, plane: PlanRef<'_>) {
    if !canvas.on_dc() {
        let ring: Vec<_> = plane
            .field(c"outline")
            .children()
            .map(PlanRef::xy)
            .collect();
        canvas.path(&ring, true, ROOF_INK, u32::MAX, 1);
    } else {
        canvas.mark_roof();
        if canvas.selected() {
            let a = plane.point(c"baseA");
            let b = plane.point(c"baseB");
            let center = mul(add(a, b), 0.5);
            let tip = add(center, mul(plane.point(c"up"), 14. / tool_zoom()));
            let color = PALETTE.get().line;
            canvas.line(a, b, color, 2);
            canvas.line(center, tip, color, 2);
        }
    }
    let holes = if plane.has(c"childCuts") {
        plane.field(c"cutouts")
    } else {
        plane_openings(plane)
    };
    for hole in holes.children() {
        let ring: Vec<_> = hole.children().map(PlanRef::xy).collect();
        canvas.path(&ring, true, ROOF_INK, u32::MAX, 1);
    }
}

fn skylight_plan(canvas: &mut PlanCanvas<'_, '_>, opening: PlanRef<'_>, host: PlanRef<'_>) {
    let outline = SkyOutline::read(opening, host);
    let hole = opening.flag(c"hole");
    let ink = if host.is_null() {
        ROOF_WARNING
    } else {
        ROOF_TRIM
    };
    let fill = if hole { 0xf5f5f5 } else { 0xf8ebda };
    canvas.path(outline.points(), true, ink, fill, 1);
    if !hole {
        for (a, b) in outline.crossbars() {
            canvas.line(a, b, ink, 1);
        }
    }
}

fn dormer_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    host: PlanRef<'_>,
) {
    let at = item.point(c"at");
    let Some(model) = build_dormer(drawing, item, host) else {
        let warning = footprint_points(at, std::f64::consts::FRAC_PI_4, 12., 12.);
        canvas.path(&warning, true, ROOF_WARNING, u32::MAX, 2);
        return;
    };
    let up = host.point(c"up");
    let across = perp(up);
    let width = fmax(12., item.number(c"width", 66.));
    let angle = atan2(across.y, across.x);
    let span = model.view().num(c"cheek");
    let front = add(at, mul(up, 2.25));
    canvas.path(
        &footprint_points(front, angle, width, 4.5),
        true,
        DORMER_WALL,
        DORMER_WALL,
        1,
    );
    for sign in [-1., 1.] {
        let offset = mul(across, (width - 4.5) * 0.5 * sign);
        let center = add(add(at, offset), mul(up, span * 0.5));
        canvas.path(
            &footprint_points(center, angle, 4.5, span),
            true,
            DORMER_WALL,
            DORMER_WALL,
            1,
        );
    }
    let window = model.view().num(c"windowWidth");
    if window > 0. {
        canvas.path(
            &footprint_points(front, angle, window, 4.5),
            true,
            ROOF_TRIM,
            0xffffff,
            1,
        );
        let offset = mul(across, window * 0.5);
        canvas.line(add(front, offset), sub(front, offset), ROOF_TRIM, 1);
    }
}

fn roof_plan<'p>(canvas: &mut PlanCanvas<'p, '_>, plan: StoredPlan<'p>, level: PlanRef<'_>) {
    let drawing = plan.view();
    if canvas.on_dc() {
        canvas.begin_roof_edges();
        for (edge, a, b) in plan.roof_edges(level) {
            if !a.visible(c"roof") && (b.view().is_null() || !b.visible(c"roof")) {
                continue;
            }
            let chosen = if !b.view().is_null() && b.selected() {
                b
            } else {
                a
            };
            canvas.own(chosen, Some(c"roof"));
            canvas.mark_roof();
            canvas.obstacle(FrameLabelBox {
                center: mul(add(edge.a, edge.b), 0.5),
                axis: unit(sub(edge.b, edge.a)),
                half_width: dist(edge.a, edge.b) * 0.5,
                half_height: 0.5,
                wall: false,
            });
            if edge.kind.perimeter() || edge.kind == RoofBoundary::Wall {
                canvas.dash(edge.a, edge.b, ROOF_INK);
            } else {
                canvas.line(edge.a, edge.b, ROOF_INK, 1);
            }
        }
        canvas.end_roof_edges();
    }
    let here = |item: &canvas::StoredRow<'_>| item.view().is(c"levelId", level.id());
    for plane in plan.rows(c"roofPlanes").filter(here) {
        let owner = plane.roof_owner();
        if !owner.visible(c"roof") {
            continue;
        }
        canvas.own(owner, None);
        roof_plane_plan(canvas, plane.view());
    }
    for line in plan.rows(c"gableLines").filter(here) {
        if !line.visible(c"roof-gable-lines") {
            continue;
        }
        canvas.own(line, None);
        let a = line.view().point(c"a");
        let b = line.view().point(c"b");
        let side = mul(perp(unit(line.view().direction())), 5.);
        canvas.dash(a, b, ROOF_INK);
        for pos in [a, b] {
            canvas.line(sub(pos, side), add(pos, side), ROOF_INK, 1);
        }
    }
    for (group, point) in [(c"skylights", c"center"), (c"dormers", c"at")] {
        for opening in plan.rows(group).filter(here) {
            if !opening.visible(c"roof") {
                continue;
            }
            let item = opening.view();
            let host = roof_above(
                drawing,
                level.id(),
                item.point(point),
                Some(item.text(c"planeId")),
            );
            canvas.own(opening, None);
            if group == c"skylights" {
                skylight_plan(canvas, item, host);
            } else {
                dormer_plan(canvas, drawing, item, host);
            }
        }
    }
}

fn roof_labels<'p>(canvas: &mut PlanCanvas<'p, '_>, plan: StoredPlan<'p>, level: &CStr) {
    let degrees = plan.view().settings().flag(c"roofPitchDegrees");
    for plane in plan.rows(c"roofPlanes") {
        let item = plane.view();
        if !item.is(c"levelId", level) {
            continue;
        }
        let owner = plane.roof_owner();
        if !owner.visible(c"roof") {
            continue;
        }
        canvas.own(owner, Some(c"roof"));
        let ring: Vec<_> = item.field(c"outline").children().map(PlanRef::xy).collect();
        if let Some(arrow) = roof_arrow(item, &ring, degrees) {
            pitch_arrow(canvas, &arrow, &ring, ROOF_INK);
        }
    }
}

fn deck_plan(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, layout: &DeckLayout<'_>) {
    let edge = rgb(0x877156);
    let rail = rgb(0x6a5744);
    let ink = rgb(0x2b2a26);
    if !layout.outline.is_empty() {
        canvas.polygon(
            &layout.outline,
            ink,
            rgb(if layout.deck.slab { 0xdddbd7 } else { 0xede0cf }),
        );
    } else if layout.rails.pieces().is_empty() && layout.parts.is_empty() && !layout.owner.is_null()
    {
        canvas.dash(layout.owner.point(c"a"), layout.owner.point(c"b"), rail);
    }
    for part in &layout.parts {
        let q = &part.q;
        match part.type_ {
            DK_PLANK | DK_BORDER if canvas.on_dc() && tool_zoom() > 0.32 => {
                canvas.polygon(q, edge, u32::MAX)
            }
            DK_JOINT => canvas.line(q[0], q[3], edge, 1),
            DK_STEP | DK_STEP_BLOCK | DK_PAD => canvas.polygon(
                q,
                ink,
                rgb(if part.type_ == DK_STEP {
                    0xf3ede1
                } else {
                    0xe1dfdb
                }),
            ),
            DK_COLUMN => canvas.polygon(q, ink, rgb(0xfcf9f2)),
            DK_LINTEL => {
                canvas.dash(q[0], q[1], rail);
                canvas.dash(q[2], q[3], rail);
            }
            DK_GATE => {
                let (leaves, n) = gate_openings(q);
                for (k, (hinge, latch)) in leaves.into_iter().take(n).enumerate() {
                    let arm = sub(latch, hinge);
                    let mut a = latch;
                    for j in 1..=18 {
                        let turn = if k == 0 { j } else { -j };
                        let b = add(
                            hinge,
                            rotate(arm, f64::from(turn) * std::f64::consts::PI / 36.),
                        );
                        canvas.line(a, b, rail, 1);
                        a = b;
                    }
                    canvas.line(hinge, a, rail, 2);
                }
            }
            _ => {}
        }
    }
    plan_rails(canvas, drawing, &layout.rails, false);
}

fn offset_sides(points: &[V], half: f64, mut output: impl FnMut(usize, V, V)) {
    for (i, &point) in points.iter().enumerate() {
        let off = if points.len() > 1 {
            let normal = |j: usize| perp(unit(sub(points[j + 1], points[j])));
            let a = normal(i.saturating_sub(1));
            let b = normal(i.min(points.len() - 2));
            let sum = add(a, b);
            if length(sum) < 1e-6 {
                mul(a, half)
            } else {
                let m = unit(sum);
                mul(m, half / dot(a, m).max(0.25))
            }
        } else {
            V::default()
        };
        output(i, add(point, off), sub(point, off));
    }
}

#[no_mangle]
pub unsafe extern "C" fn run_offsets(q: *mut V, n: i32, half: f64, left: *mut V, right: *mut V) {
    if left.is_null() || right.is_null() {
        return;
    }
    // SAFETY: the native caller supplies n points and two distinct outputs
    // with n writable slots each. The inputs are never overwritten.
    offset_sides(raw_slice(q, n), half, |i, l, r| {
        left.add(i).write(l);
        right.add(i).write(r);
    });
}

fn flex_curve(a: V, b: V, width: f64, zoom: f64) -> Option<Vec<V>> {
    let len = dist(a, b);
    if len * zoom < 6. || zoom < 0.25 {
        return None;
    }
    let steps = (round(len / clamp(width * 0.45, 2., 6.)).clamp(1., 256.) as usize) * 8;
    let amplitude = clamp(width * 0.07, 0.3, 1.2);
    let dir = sub(b, a);
    let normal = perp(unit(dir));
    Some(
        (0..=steps)
            .map(|i| {
                add(
                    add(a, mul(dir, i as f64 / steps as f64)),
                    mul(
                        normal,
                        amplitude * sin(i as f64 * std::f64::consts::PI * 0.25),
                    ),
                )
            })
            .collect(),
    )
}

/// Clip the hatch to this duct segment. A scan through a corner counts
/// the intersection only once. Degenerate segments produce no strokes.
fn hatch_segments(corners: &[V; 4], normal: V, spacing: f64, mut draw: impl FnMut([V; 2])) {
    let distances = corners.map(|corner| dot(sub(corner, corners[0]), normal));
    let lo = distances.into_iter().fold(f64::INFINITY, f64::min);
    let hi = distances.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let spacing = spacing.max((hi - lo) / 512.);
    for step in 0..512 {
        let mark = lo + (step as f64 + 0.5) * spacing;
        if mark >= hi {
            break;
        }
        let mut intersections = (0..4).filter_map(|i| {
            let next = (i + 1) % 4;
            let (a, b) = (distances[i], distances[next]);
            if (a > mark) == (b > mark) {
                return None;
            }
            Some(add(
                corners[i],
                mul(sub(corners[next], corners[i]), (mark - a) / (b - a)),
            ))
        });
        if let (Some(a), Some(b), None) = (
            intersections.next(),
            intersections.next(),
            intersections.next(),
        ) {
            draw([a, b]);
        }
    }
}

#[derive(Clone, Copy)]
struct DuctStyle {
    flex: bool,
    supply: bool,
    rectangular: bool,
}

fn duct_plan(canvas: &mut PlanCanvas<'_, '_>, style: DuctStyle, q: &[V], width: f64, col: u32) {
    let n = q.len();
    if n < 2 {
        return;
    }
    let mut sides = vec![V::default(); 2 * n];
    let (left, right) = sides.split_at_mut(n);
    offset_sides(q, width * 0.5, |i, l, r| {
        left[i] = l;
        right[i] = r;
    });
    let on_screen = canvas.on_dc();
    for i in 1..n {
        let corners = [left[i - 1], left[i], right[i], right[i - 1]];
        if !on_screen {
            canvas.polygon(&corners, col, col);
        } else if style.flex {
            for (a, b) in [(left[i - 1], left[i]), (right[i - 1], right[i])] {
                if let Some(edge) = flex_curve(a, b, width, tool_zoom()) {
                    canvas.polyline(&edge, col, 1);
                } else {
                    canvas.line(a, b, col, 1);
                }
            }
        } else {
            canvas.duct_hatch(
                &corners,
                unit(sub(q[i], q[i - 1])),
                clamp(width * 0.45, 2.5, 8.),
                style.supply,
                col,
            );
        }
    }
    if !style.flex && on_screen {
        canvas.polyline(left, col, 1);
        canvas.polyline(right, col, 1);
        if !style.rectangular {
            canvas.with_dash(3, |c| c.polyline(q, col, 1));
        }
    }
    for i in [0, n - 1] {
        canvas.line(left[i], right[i], col, 1);
    }
}

struct RunAppearance {
    points: Vec<V>,
    duct: Option<DuctStyle>,
    color: u32,
    width: f64,
    dash: Option<i32>,
    line_width: i32,
    rises: [Option<bool>; 2],
    label: std::ffi::CString,
    preview: bool,
    length_label: Option<std::ffi::CString>,
    label_position: Option<(V, i32, f64)>,
}

fn run_label_position(
    points: &[V],
    fraction: f64,
    size: f64,
    duct: bool,
    zoom: f64,
    bytes: usize,
) -> (Option<(V, i32, f64)>, f64) {
    let mut total = 0.;
    let mut longest = None;
    let mut length = 0.;
    for pair in points.windows(2) {
        let len = dist(pair[0], pair[1]);
        total += len;
        if len > length {
            length = len;
            longest = Some((pair[0], pair[1]));
        }
    }
    let height = px(clamp(size * zoom, 8., 128.));
    let margin =
        (bytes * height as usize) as f64 * 0.31 / zoom.max(0.01) + if duct { 3. } else { 5. };
    let position = longest.filter(|_| length > 2. * margin).map(|(a, b)| {
        let mut u = unit(sub(b, a));
        let center = add(a, mul(u, clamp(fraction * length, margin, length - margin)));
        if u.x < 0. {
            u = mul(u, -1.);
        }
        (center, height, atan2(u.y, u.x))
    });
    (position, total)
}

impl RunAppearance {
    fn read(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        item: PlanRef<'_>,
        preview: bool,
        zoom: f64,
    ) -> Option<Self> {
        let points: Vec<_> = item.field(c"pts").children().map(PlanRef::xy).collect();
        if points.len() < 2 {
            return None;
        }
        let info = run_definition(lib, item);
        let kind = item.text(c"kind");
        let duct = info.is(c"family", c"duct").then(|| DuctStyle {
            flex: kind == c"flex-duct",
            supply: kind == c"supply-duct",
            rectangular: kind != c"flex-duct" && item.is(c"shape", c"rect"),
        });
        let color = rgb(parse_color(info.text(c"color").to_bytes(), true).unwrap_or(2254506));
        let dash = (!info.field(c"dash").is_null()).then(|| match kind.to_bytes() {
            b"gas" => 3,
            b"vent" => 4,
            _ => 1,
        });
        let width = outside_width(lib, item);
        let rises = [c"riseStart", c"riseEnd"].map(|key| {
            (!item.field(key).is_null()).then(|| item.num(key) > run_height_for(plan, item))
        });
        let label = run_caption(lib, plan, item);
        let fraction = match kind.to_bytes() {
            b"hot" => 0.3,
            b"gas" => 0.7,
            b"drain" => 0.4,
            b"vent" => 0.62,
            _ => 0.5,
        };
        let size = if duct.is_some() {
            clamp(width * 0.42, 3., 5.5)
        } else {
            4.5
        };
        let (label_position, total) = run_label_position(
            &points,
            fraction,
            size,
            duct.is_some(),
            zoom,
            label.count_bytes(),
        );
        Some(Self {
            points,
            duct,
            width,
            dash,
            rises,
            color,
            preview,
            label,
            label_position,
            line_width: clamp(round(info.num(c"width")), 1., 6.) as i32,
            length_label: preview
                .then(|| std::ffi::CString::new(plan_length_text(plan, total).as_bytes()).unwrap()),
        })
    }
}

fn run_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    run: PlanRef<'_>,
    tees: i32,
    preview: bool,
) {
    if let Some(run) = RunAppearance::read(lib, drawing, run, preview, tool_zoom()) {
        draw_run(canvas, &run, tees);
    }
}

fn draw_run(canvas: &mut PlanCanvas<'_, '_>, run: &RunAppearance, tees: i32) {
    let q = &run.points;
    let (Some(&start), Some(&end)) = (q.first(), q.last()) else {
        return;
    };
    let col = if run.preview {
        PALETTE.get().line
    } else {
        run.color
    };
    let duct = run.duct.is_some();
    if let Some(style) = run.duct {
        duct_plan(canvas, style, q, run.width, col);
    } else {
        if let Some(dash) = run.dash {
            canvas.with_dash(dash, |c| c.polyline(q, col, run.line_width));
        } else {
            canvas.polyline(q, col, run.line_width);
        }
        if canvas.on_dc() {
            let radius = clamp(2.2 / fmax(tool_zoom(), 0.01), 0.6, 3.);
            for turn in q.windows(3) {
                canvas.disk(turn[1], radius, col, col, 1);
            }
            for (i, point) in [start, end].into_iter().enumerate() {
                if tees & (1 << i) != 0 {
                    canvas.disk(point, radius * 1.15, col, col, 1);
                }
            }
        }
    }
    for (point, up) in [start, end].into_iter().zip(run.rises) {
        let Some(up) = up else { continue };
        let radius = if duct {
            run.width * 0.5
        } else {
            fmax(1.5, run.width * 0.62)
        };
        let rect = run.duct.is_some_and(|s| s.rectangular);
        let bg = PALETTE.get().background;
        if rect {
            let corners = footprint_points(point, 0., radius * 2., radius * 2.);
            canvas.polygon(&corners, col, bg);
        } else {
            canvas.disk(point, radius, col, bg, 1);
        }
        let k = if rect { radius } else { radius * 0.7071 };
        if duct {
            canvas.line(sub(point, v(k, k)), add(point, v(k, k)), col, 1);
        }
        if !duct && up {
            canvas.disk(point, radius * 0.38, col, col, 1);
        } else if !duct || up {
            canvas.line(sub(point, v(k, -k)), add(point, v(k, -k)), col, 1);
        }
    }
    if let Some((center, height, angle)) = run.label_position {
        canvas.caption(
            center,
            &run.label,
            height,
            col,
            angle,
            !duct,
            false,
            !run.preview,
            6,
        );
    }
    if let Some(label) = &run.length_label {
        canvas.label(
            add(end, v(20. / tool_zoom(), -16. / tool_zoom())),
            label,
            12,
            PALETTE.get().line,
        );
    }
}

/// # Safety
/// The editor owns the drawing, catalog and run list. The supplied DC
/// remains live on this thread throughout the preview.
#[no_mangle]
pub unsafe extern "C" fn draw_run_example(dc: *mut c_void, r: tagRECT, runs: *mut Json) {
    if dc.is_null() || !on_editor_thread() {
        return;
    }
    // SAFETY: take the outline and wall geometry from the current document
    // before changing the example viewport.
    let (lib, plan, runs, level) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(runs),
            PlanRef::from_raw(floor_data()).id(),
        )
    };
    let mut bounds = Bounds::default();
    for row in runs.children().flat_map(|run| run.field(c"pts").children()) {
        crate::geometry::grow(&mut bounds, row.xy());
    }
    if bounds.valid {
        bounds.lo = sub(bounds.lo, v(12., 12.));
        bounds.hi = add(bounds.hi, v(12., 12.));
    }
    let walls = example_walls(plan, level);
    let Some(_viewport) = (unsafe { PlanExample::begin(dc, r, bounds) }) else {
        return;
    };
    let zoom = tool_zoom();
    let items: Vec<_> = runs
        .children()
        .filter_map(|o| RunAppearance::read(lib, plan, o, false, zoom))
        .collect();
    let mut draw = Draw {
        dc,
        ..Default::default()
    };
    // SAFETY: this example owns the DC until the viewport guard drops.
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    draw_example_walls(&mut canvas, &walls);
    for run in &items {
        draw_run(&mut canvas, run, 0);
    }
}

fn connection_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    item: PlanRef<'_>,
) {
    let Some(shape) = WireShape::read(lib, plan, item) else {
        return;
    };
    let prefs = plan.settings().field(c"electrical");
    let ink = rgb(parse_color(prefs.text(c"lineColor").to_bytes(), true).unwrap_or(3815218));
    let style = match prefs.text(c"lineStyle").to_bytes() {
        b"solid" => 0,
        b"dotted" => 2,
        _ => 1,
    };
    canvas.connection(shape.trimmed(), ink, style);
    let label = item.text(c"label");
    if canvas.on_dc() && prefs.option(c"showLabels", true) && !label.is_empty() {
        canvas.label(
            shape.midpoint(),
            label,
            clamp(4.5 * tool_zoom(), 9., 128.) as i32,
            ink,
        );
    }
}

fn circuit_overlay(
    canvas: &mut PlanCanvas<'_, '_>,
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    selected: PlanRef<'_>,
) {
    let mut item = plan
        .field(c"objects")
        .resolve_child(selected.as_ptr().cast_mut());
    if item.is_null() {
        item = plan
            .field(c"wires")
            .resolve_child(selected.as_ptr().cast_mut());
    }
    if item.is_null() {
        return;
    }
    let wire = item.has(c"from") && item.has(c"to");
    let targets: Vec<_> = related_devices(lib, plan, item)
        .into_iter()
        .filter_map(|device| {
            let layer = group_layer_name(lib, plan, c"objects", device);
            item_visible(plan, c"objects", device, layer, false).then(|| {
                (
                    connection_anchor(lib, device),
                    symbol_radius(lib, device) + 2.5 / fmax(tool_zoom(), 0.05),
                )
            })
        })
        .collect();
    if wire {
        for (pos, radius) in targets {
            canvas.disk(pos, radius, PALETTE.get().line, u32::MAX, 2);
        }
    } else if !targets.is_empty() {
        canvas.device_rings(&targets);
    }
}

fn beam_plan(canvas: &mut PlanCanvas<'_, '_>, beam: PlanRef<'_>, preview: bool) {
    let direction = beam.direction();
    if length(direction) < 0.5 {
        return;
    }
    let a = beam.point(c"a");
    let b = beam.point(c"b");
    let u = unit(direction);
    let half = beam.num(c"width") * 0.5;
    let n = mul(perp(u), half);
    let corners = [add(a, n), add(b, n), sub(b, n), sub(a, n)];
    let ink = if preview {
        PALETTE.get().line
    } else {
        125 | (89 << 8) | (58 << 16)
    };
    if !canvas.on_dc() {
        canvas.polygon(&corners, ink, ink);
        return;
    }
    for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        canvas.dash(a, b, ink);
    }
    let mut angle = atan2(u.y, u.x);
    if angle.abs() > std::f64::consts::FRAC_PI_2 {
        angle += std::f64::consts::PI
    }
    let position = add(
        mul(add(a, b), 0.5),
        mul(v(sin(angle), -cos(angle)), half + 5.),
    );
    canvas.caption(
        position,
        &beam_description(beam, true),
        px(clamp(6. * tool_zoom(), 8., 60.)),
        ink,
        angle,
        false,
        false,
        false,
        6,
    );
}

// Half-open edge crossings prevent counting a shared vertex twice.
fn hatch_lines(
    points: &[V],
    angle: f64,
    spacing: f64,
    zoom: f64,
    budget: &mut i32,
    mut draw: impl FnMut(V, V),
) -> bool {
    let Some(&last) = points.last() else {
        return false;
    };
    let limit = (*budget / points.len() as i32).min(8192);
    if limit <= 0 {
        return false;
    }
    let axis = rotate(v(1.0, 0.0), angle);
    let normal = perp(axis);
    let mut lo = dot(points[0], normal);
    let mut hi = lo;
    for &p in &points[1..] {
        let y = dot(p, normal);
        lo = lo.min(y);
        hi = hi.max(y);
    }
    let step = (1.0 / zoom.max(0.001))
        .max(spacing)
        .max((hi - lo) / limit as f64);
    let start = (lo / step).ceil() * step;
    let mut cuts = Vec::with_capacity(points.len());
    for k in 0..limit {
        let y = start + k as f64 * step;
        if y >= hi {
            break;
        }
        *budget -= points.len() as i32;
        cuts.clear();
        let mut b = last;
        for &a in points {
            let da = dot(a, normal);
            let db = dot(b, normal);
            if (da <= y) != (db <= y) {
                cuts.push(dot(a, axis) + (y - da) / (db - da) * dot(sub(b, a), axis));
            }
            b = a;
        }
        cuts.sort_unstable_by(f64::total_cmp);
        let origin = mul(normal, y);
        for pair in cuts.chunks_exact(2) {
            draw(
                add(origin, mul(axis, pair[0])),
                add(origin, mul(axis, pair[1])),
            );
        }
    }
    true
}

fn imported_primitive(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    shape: ImportedShape<'_>,
) -> bool {
    if let Some(writer) = canvas.writer() {
        return writer.primitive(shape);
    }
    canvas.sample_layer(shape.mapped);
    if !canvas.on_dc()
        && !canvas.measuring()
        && !shape.mapped.is_empty()
        && drawing.field(c"layerLocks").flag(shape.mapped)
    {
        return true;
    }
    let ink = rgb(cad_paper_color(
        shape.color,
        shape.fill,
        shape.owner.flag(c"mono"),
    ));
    let weight = clamp(round(shape.weight / 25.), 1., 3.) as i32;
    let (edge, fill) = if shape.fill {
        (u32::MAX, ink)
    } else {
        (ink, u32::MAX)
    };
    let dash = if shape.fill {
        0
    } else {
        cad_stroke(shape.dash)
    };
    canvas.with_dash(dash, |canvas| match shape.geometry {
        ImportedGeometry::Path {
            points,
            hatch: Some((angle, spacing)),
        } => canvas.hatch(points, angle, spacing, ink),
        ImportedGeometry::Path {
            points,
            hatch: None,
        } => canvas.path(points, shape.closed || shape.fill, edge, fill, weight),
        ImportedGeometry::Curve {
            center,
            radius,
            angle,
            sweep,
            full,
        } => {
            let sweep = if full { std::f64::consts::TAU } else { sweep };
            let mut n = clamp(
                (sweep.abs() * (radius * app().zoom.get() * 0.5).sqrt()).ceil(),
                if full { 24. } else { 4. },
                256.,
            ) as usize;
            if full {
                n = (n + 3) & !3;
            }
            let mut q = [V::default(); 257];
            let points = &mut q[..n + usize::from(!full)];
            for (i, point) in points.iter_mut().enumerate() {
                *point = add(
                    center,
                    rotate(v(radius, 0.), angle + sweep * i as f64 / n as f64),
                );
            }
            canvas.path(points, full, edge, fill, weight);
        }
        ImportedGeometry::Label {
            anchor,
            height,
            angle,
        } => {
            let height = height / 0.72;
            if (height * tool_zoom() < 2.5 && !app().printing.get()) || height <= 0.0 {
                return;
            }
            let (align, base) = cad_alignment(shape.source);
            let offset = (f64::from(base) - 1.0) * 0.5;
            let size = clamp(round(height * tool_zoom()), 1.0, 4096.0) as i32;
            for (line, bytes) in label_lines(shape.source.text(c"s")).enumerate() {
                let label = CString::new(bytes).unwrap_or_default();
                let delta = v(0.0, (line as f64 * 1.2 + offset) * height);
                let pos = add(anchor, rotate(delta, angle));
                canvas.caption(pos, &label, size, ink, angle, false, false, false, align);
            }
        }
        ImportedGeometry::Point { center, radius } => canvas.disk(center, radius, ink, ink, 1),
    });
    true
}

fn draw_import(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    item: PlanRef<'_>,
    remaining: Option<&mut i32>,
) -> bool {
    let complete = visit_drawing(drawing, item, true, remaining, |shape| {
        imported_primitive(canvas, drawing, shape)
    });
    if canvas.on_dc() && canvas.selected() {
        if let Some(outline) = imported_outline(drawing, item) {
            canvas.selection_outline(&outline);
        }
    }
    complete
}

/// Read-only inputs for one floor. Desktop note styles and symbols from
/// the active scene may come from different libraries.
struct Linework<'a> {
    drawing: PlanRef<'a>,
    lib: PlanRef<'a>,
    desktop: PlanRef<'a>,
    faces: FaceView<'a>,
    level: &'a CStr,
    numbers: json::Owned,
    stretch: Option<CadStretch>,
}

fn row_layer<'a>(
    desktop: PlanRef<'a>,
    drawing: PlanRef<'a>,
    item: PlanRef<'a>,
    group: &CStr,
    fallback: &'a CStr,
) -> &'a CStr {
    let explicit = item.text(c"layer");
    if !explicit.is_empty() {
        return explicit;
    }
    if item.has(c"dxfLayer") {
        return c"cad-import";
    }
    match group.to_bytes() {
        b"annotations" => annotation_layer(desktop, item),
        b"dimensions" => dimension_layer(drawing, item),
        b"cadShapes" if item.flag(c"construction") => c"cad-construction",
        _ => fallback,
    }
}

#[test]
fn drawing_layers_prefer_explicit_then_import_then_construction() {
    let mut item = json::Owned::empty_object();
    let layer = |item: &json::Owned| {
        row_layer(
            PlanRef::empty(),
            PlanRef::empty(),
            item.view(),
            c"cadShapes",
            c"cad",
        )
        .to_owned()
    };
    assert_eq!(layer(&item).as_c_str(), c"cad");
    item.edit().set_flag(c"construction", true);
    assert_eq!(layer(&item).as_c_str(), c"cad-construction");
    item.edit().set_text(c"dxfLayer", c"wall_lines");
    assert_eq!(layer(&item).as_c_str(), c"cad-import");
    item.edit().set_text(c"layer", c"user:doors");
    assert_eq!(layer(&item).as_c_str(), c"user:doors");
}

impl Linework<'_> {
    fn draw_row(&self, canvas: &mut PlanCanvas<'_, '_>, group: &CStr, row: PlanRef<'_>) {
        let (lib, drawing) = (self.lib, self.drawing);
        match group.to_bytes() {
            b"decks" => {
                let deck = deck_shape(lib, drawing, row, None, -1, false);
                deck_plan(canvas, drawing, &deck);
            }
            b"beams" => beam_plan(canvas, row, false),
            b"stairs" => {
                draw_stair_layout(canvas, drawing, row, false, stair_profile(drawing, row))
            }
            b"wires" => connection_plan(canvas, lib, drawing, row),
            b"dimensions" => {
                draw_dimension(canvas, &DimensionLayout::new(lib, drawing, row), false)
            }
            b"cadBlocks" | b"cadShapes" | b"annotations" => {
                // Hit testing keeps the stored row. Only geometry borrows a preview.
                let draft = self
                    .stretch
                    .and_then(|s| s.preview(lib, drawing, self.level, group, row));
                let item = draft.as_ref().map_or(row, json::Owned::view);
                match group.to_bytes() {
                    b"cadBlocks" => draw_block(canvas, lib, self.desktop, drawing, item),
                    b"annotations" => annotation_plan(
                        canvas,
                        self.desktop,
                        drawing,
                        item,
                        self.numbers.view(),
                        self.faces,
                    ),
                    _ => draw_cad_shape(canvas, drawing, item),
                }
            }
            _ => {}
        }
    }
}

fn plan_details<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    desktop: PlanRef<'_>,
    options: PlanRef<'_>,
) {
    let FloorPlan {
        stored,
        library: lib,
        faces,
        level_index,
    } = source;
    let drawing = stored.view();
    let editor = app();
    let level = source.level().id();
    foundation_plan(canvas, source);
    ceiling_guides(canvas, stored, lib, faces, source.level());
    let stretch = if canvas.on_dc()
        && !editor.printing.get()
        && editor.variant.get() == CAD_STRETCH
        && editor.drag.get() == DRAG_CAD
    {
        CadStretch::from_box(options, sub(editor.end.get(), editor.start.get()))
    } else {
        None
    };
    let pass = Linework {
        drawing,
        lib,
        desktop,
        faces,
        level,
        numbers: annotation_numbers(drawing),
        stretch,
    };
    let mut remaining = IMPORT_DRAW_LIMIT;
    for row in stored
        .rows(c"cadImports")
        .filter(|r| r.view().is(c"levelId", level))
    {
        canvas.own(row, None);
        let item = row.view();
        let budget = (!editor.printing.get()).then_some(&mut remaining);
        if !draw_import(canvas, drawing, item, budget) {
            break;
        }
    }
    for row in stored
        .rows(c"cadBlocks")
        .filter(|r| r.view().is(c"levelId", level))
    {
        let block = row.view();
        let name = block.text(c"layer");
        let layer = if name.is_empty() { c"cad" } else { name };
        if !row.visible(layer) {
            continue;
        }
        canvas.own(row, None);
        pass.draw_row(canvas, c"cadBlocks", block);
    }
    for (index, room) in faces.rooms().iter().enumerate() {
        let row = stored.resolve(c"roomTags", room.tag);
        let tag = row.view();
        if room_platform_kind(lib, drawing, tag).is_none() || !row.visible(c"decks") {
            continue;
        }
        canvas.own(row, None);
        let deck = deck_shape(lib, drawing, tag, Some(faces), index as i32, false);
        deck_plan(canvas, drawing, &deck);
    }
    // Preserve drawing order for hits, printed output and exports.
    for (group, fallback) in [
        (c"decks", c"decks"),
        (c"roofPlanes", c"roof"),
        (c"beams", c"beams"),
        (c"mepRuns", c"plumbing"),
        (c"stairs", c"stairs"),
        (c"wires", c"electrical-wiring"),
        (c"cadShapes", c"cad"),
        (c"dimensions", c"dimensions"),
        (c"annotations", c"text"),
    ] {
        match group.to_bytes() {
            b"stairs" if canvas.on_dc() && level_index > 0 => {
                canvas.clear_owner(None);
                lower_stairs(canvas, lib, drawing, level_index, faces);
            }
            b"roofPlanes" => {
                roof_plan(canvas, stored, drawing.field(c"levels").at(level_index));
                continue;
            }
            b"mepRuns" => {
                let tees = if canvas.on_dc() {
                    run_connections(lib, drawing, Some(level), PlanRef::empty()).0
                } else {
                    Vec::new()
                };
                for pipes in [false, true] {
                    for (index, row) in stored.rows(group).enumerate() {
                        let item = row.view();
                        let info = run_definition(lib, item);
                        if !item.is(c"levelId", level)
                            || info.is(c"family", c"pipe") != pipes
                            || !row.visible(info.text(c"layer"))
                        {
                            continue;
                        }
                        canvas.own(row, None);
                        let shape = i32::from(tees.get(index).copied().unwrap_or_default());
                        run_plan(canvas, lib, drawing, item, shape, false);
                    }
                }
                continue;
            }
            _ => {}
        }
        for row in stored.rows(group) {
            let item = row.view();
            if !item.is(c"levelId", level)
                && !(group == c"annotations" && item.is(c"kind", c"north"))
            {
                continue;
            }
            let layer = row_layer(desktop, drawing, item, group, fallback);
            if !row.visible(layer) {
                continue;
            }
            canvas.own(row, Some(layer));
            pass.draw_row(canvas, group, item);
        }
    }
    ceiling_lines(canvas, stored, level);
}

struct ContourLabels {
    format: ContourFormat,
    primary: bool,
    secondary: bool,
    negative: bool,
    positions: Vec<V>,
}

impl ContourLabels {
    fn new(terrain: PlanRef<'_>, units: i32) -> Self {
        Self {
            format: ContourFormat::read(terrain, units),
            primary: terrain.option(c"labelContours", true),
            secondary: terrain.flag(c"labelSecondary"),
            negative: terrain.flag(c"highlightNegative"),
            positions: Vec::new(),
        }
    }

    fn place(
        &mut self,
        line: &[V],
        z: f64,
        primary: bool,
        ink: u32,
        mut caption: impl FnMut(V, &std::ffi::CStr, i32, u32, f64),
    ) {
        const LIMIT: usize = 128;
        let show = if primary {
            self.primary
        } else {
            self.secondary
        };
        if !show || self.positions.len() >= LIMIT {
            return;
        }
        let length = polyline_length(line);
        let zoom = tool_zoom();
        let pxs = 1. / fmax(0.02, zoom);
        let size = fmax(7., (if primary { 9. } else { 7.5 }) * pxs);
        if length < size * 6. {
            return;
        }
        let count = clamp(floor(length / fmax(480., 260. * pxs)), 1., 2048.) as i32;
        let label = self.format.label(z);
        let color = if z < -1e-6 && self.negative {
            0x2f2fd3
        } else {
            ink
        };
        let gap = if primary { 70. } else { 52. };
        let mut walk = PolylineWalk::new();
        for k in 0..count {
            if self.positions.len() >= LIMIT {
                break;
            }
            let wanted = length * (f64::from(k) + 0.5) / f64::from(count);
            let Some((mid, mut u)) = walk.station(line, wanted) else {
                break;
            };
            let p = screen(mid);
            if p.x < 24.
                || p.y < 12.
                || p.x > f64::from(app().width.get()) - 24.
                || p.y > f64::from(app().height.get()) - 12.
                || self.positions.iter().any(|&other| dist(other, p) < gap)
            {
                continue;
            }
            self.positions.push(p);
            if u.x < 0. {
                u = mul(u, -1.);
            }
            caption(
                mid,
                &label,
                clamp(round(size * zoom), 8., 96.) as i32,
                color,
                atan2(u.y, u.x),
            );
        }
    }
}

fn contour_line(
    canvas: &mut PlanCanvas<'_, '_>,
    labels: &mut ContourLabels,
    line: &[V],
    z: f64,
    primary: bool,
) {
    let (ink, width) = if primary {
        (0x4e727d, 2)
    } else {
        (0x95abb3, 1)
    };
    for run in stroke_runs(line) {
        canvas.path(run, false, ink, u32::MAX, width);
    }
    labels.place(line, z, primary, ink, |p, text, size, color, angle| {
        canvas.caption(p, text, size, color, angle, false, false, false, 6);
    });
}

fn elevation_mark(canvas: &mut PlanCanvas<'_, '_>, p: V, radius: f64, ink: u32, reference: bool) {
    let ring = site_marker::<16>(p, radius);
    let fill = if reference {
        u32::MAX
    } else {
        PALETTE.get().background
    };
    canvas.closed(&ring, ink, fill, if reference { 2 } else { 1 });
    let axis = v(radius * 1.7, 0.);
    for u in [axis, perp(axis)] {
        canvas.line(sub(p, u), add(p, u), ink, 1);
    }
}

fn modifier_caption(drawing: PlanRef<'_>, item: PlanRef<'_>) -> CString {
    let caption = match item.text(c"kind").to_bytes() {
        b"hole" => return c"Terrain Hole".to_owned(),
        b"flat" if item.field(c"elevation").kind() == NUMBER => {
            format!("Flat {}", plan_length_text(drawing, item.num(c"elevation")))
        }
        b"flat" => return c"Flat".to_owned(),
        kind => {
            let prefix = match kind {
                b"hill" => "Hill +",
                b"valley" => "Valley -",
                b"raised" => "Raised +",
                _ => "Lowered -",
            };
            format!(
                "{prefix}{}",
                plan_length_text(drawing, item.num(c"height").abs())
            )
        }
    };
    CString::new(caption).unwrap_or_default()
}

fn terrain_label_size() -> i32 {
    px(clamp(6. * tool_zoom(), 10., 96.))
}

fn modifier_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
    path: &mut [V],
) {
    if path.len() < 3 {
        return;
    }
    let hole = row.is(c"kind", c"hole");
    let ink = rgb(9069104);
    let center = if row.has(c"c") {
        row.point(c"c")
    } else {
        crate::geometry::label_point(path, outline_area(path))
    };
    let background = PALETTE.get().background;
    let fill = blend_color(background, ink, if hole { 0.1 } else { 0.06 });
    canvas.with_dash(if hole { 0 } else { 4 }, |c| c.polygon(path, ink, fill));
    if hole {
        canvas.hatch_polygon(path, 3, blend_color(background, ink, 0.4));
    } else if canvas.on_dc() && matches!(row.text(c"kind").to_bytes(), b"hill" | b"valley") {
        for scale in [0.66, 0.5] {
            scale_about(path, center, scale);
            canvas.polygon(path, ink, u32::MAX);
        }
    }
    canvas.caption(
        center,
        &modifier_caption(drawing, row),
        terrain_label_size(),
        ink,
        0.,
        false,
        true,
        true,
        6,
    );
}

fn terrain_outline(canvas: &mut PlanCanvas<'_, '_>, terrain: PlanRef<'_>, bounds: Bounds) {
    let saved = terrain.field(c"perimeter");
    let outline;
    let vertices = if saved.count() >= 3 {
        outline = outline_points(saved);
        outline.as_slice()
    } else if bounds.valid {
        &[
            bounds.lo,
            v(bounds.hi.x, bounds.lo.y),
            bounds.hi,
            v(bounds.lo.x, bounds.hi.y),
        ]
    } else {
        return;
    };
    let color = |key: &CStr, fallback| {
        rgb(parse_color(terrain.text(key).to_bytes(), true).unwrap_or(fallback))
    };
    let ink = color(c"lineColor", 6387527);
    let fill = if canvas.on_dc() && terrain.option(c"fill", true) {
        blend_color(PALETTE.get().background, color(c"fillColor", 6391611), 0.12)
    } else {
        u32::MAX
    };
    let weight = clamp(terrain.number(c"lineWeight", 2.), 1., 12.) as i32;
    let dash = match terrain.text(c"linePattern").to_bytes() {
        b"solid" => 0,
        b"dashed" => 1,
        _ => 3,
    };
    canvas.with_dash(dash, |c| c.closed(vertices, ink, fill, weight));
    if terrain.flag(c"showLabel") {
        let offset = 24. + 12. / tool_zoom();
        let label = terrain.text(c"labelText");
        canvas.label(
            add(bounds.lo, v(offset, offset)),
            if label.is_empty() { c"Terrain" } else { label },
            13,
            ink,
        );
    }
}

fn terrain_feature_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    group: &CStr,
    row: PlanRef<'_>,
) {
    let modifier = group == c"modifiers";
    let closed = modifier || row.flag(c"closed");
    let mut points = path_points(row, closed);
    let radius = row.num(c"r");
    if row.has(c"c") && radius > 0. {
        points.extend(site_marker::<48>(row.point(c"c"), radius));
    }
    if modifier {
        modifier_plan(canvas, drawing, row, &mut points);
        return;
    }
    if points.len() < 2 {
        return;
    }
    let ink = rgb(7031334);
    let path = SitePath::Points(&points);
    let total = path.length(closed);
    let fill = if closed {
        blend_color(PALETTE.get().background, ink, 0.06)
    } else {
        u32::MAX
    };
    let split = group == c"breaks";
    canvas.with_dash(if split { 2 } else { 3 }, |c| {
        c.path(&points, closed, ink, fill, if split { 2 } else { 1 })
    });
    if !split {
        let (pos, mut u) = path.at(closed, total / 2.);
        if u.x < 0. {
            u = mul(u, -1.);
        }
        let caption =
            CString::new(plan_length_text(drawing, row.num(c"z")).as_bytes()).unwrap_or_default();
        canvas.caption(
            pos,
            &caption,
            terrain_label_size(),
            ink,
            atan2(u.y, u.x),
            true,
            false,
            true,
            6,
        );
    } else if canvas.on_dc() {
        let marks = clamp(floor(total / fmax(36., 30. / tool_zoom())), 1., 2048.) as i32;
        for j in 0..=marks {
            let (pos, dir) = path.at(false, total * f64::from(j) / f64::from(marks));
            let u = mul(perp(dir), 4. / tool_zoom());
            canvas.line(sub(pos, u), add(pos, u), ink, 1);
        }
    }
}

/// This draw pass pins the editor's plan, catalog and face graph. Picking
/// and export keep the original owner for each mark, never its preview.
fn terrain_plan<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    stored: StoredPlan<'a>,
    library: PlanRef<'_>,
    mut acquire: impl FnMut() -> Option<TerrainOwner>,
) {
    let drawing = stored.view();
    let site = stored.field(c"terrain");
    let terrain = site.view();
    if terrain.kind() != OBJECT {
        return;
    }
    let cleared = terrain.flag(c"cleared");
    let show = site.visible(c"terrain");
    if show {
        let bounds = site_extent(library, drawing, true);
        if terrain.field(c"perimeter").count() >= 3 || bounds.valid {
            canvas.own(site, None);
            terrain_outline(canvas, terrain, bounds);
        }
    }
    if !cleared
        && canvas.on_dc()
        && terrain.option(c"showContours", true)
        && layer_visible(drawing, c"contours", false)
    {
        canvas.clear_owner(Some(c"contours"));
        let units = plan_units(drawing);
        let mut labels = ContourLabels::new(terrain, units);
        if let Some(field) = acquire() {
            canvas.with_selection(false, |c| {
                c.with_dash(0, |c| {
                    field.visit_contours(terrain, units, |path, z, major| {
                        contour_line(c, &mut labels, path, z, major)
                    });
                })
            });
        }
    }
    if !show {
        return;
    }
    for group in [c"modifiers", c"lines", c"breaks"] {
        for row in site.rows(group) {
            if !row.visible(c"terrain") {
                continue;
            }
            canvas.own(row, None);
            terrain_feature_plan(canvas, drawing, group, row.view());
        }
    }
    let samples = terrain.field(c"points");
    let ink = rgb(7031334);
    let zoom = tool_zoom();
    for row in site.rows(c"points") {
        let sample = row.view();
        let pos = sample.point(c"p");
        if canvas.on_dc() {
            let p = screen(pos);
            if p.x < -100.
                || p.y < -30.
                || p.x > f64::from(app().width.get()) + 100.
                || p.y > f64::from(app().height.get()) + 30.
            {
                continue;
            }
        }
        canvas.own(row, None);
        elevation_mark(canvas, pos, 5. / zoom, ink, false);
        if samples.count() < 800 || canvas.selected() || zoom > 4. {
            let label = CString::new(plan_length_text(drawing, sample.num(c"z")).as_bytes())
                .unwrap_or_default();
            canvas.label(add(pos, v(0., -13. / zoom)), &label, 12, ink);
        }
    }
    if canvas.on_dc() && site.selected() && !cleared && !app().printing.get() {
        let manual = terrain.has(c"refPoint");
        let reference = if manual {
            Some(terrain.point(c"refPoint"))
        } else {
            acquire().map(|field| field.view().reference)
        };
        if let Some(pos) = reference {
            let radius = 6. / zoom;
            let ink = rgb(12730636);
            let text = if manual {
                c"Reference Point"
            } else {
                c"Reference Point (automatic)"
            };
            canvas.with_selection(false, |c| {
                elevation_mark(c, pos, radius, ink, true);
                c.caption(
                    add(pos, v(0., -3.1 * radius)),
                    text,
                    11,
                    ink,
                    0.,
                    false,
                    false,
                    true,
                    6,
                );
            });
        }
    }
}

fn parcel_clearance(points: &[V], homes: &[&[V]], pos: V) -> f64 {
    if !contains(points, pos) {
        return f64::NEG_INFINITY;
    }
    let mut best = ring_clearance(points, pos, f64::INFINITY);
    for &room in homes {
        if contains(room, pos) {
            return -1.;
        }
        best = ring_clearance(room, pos, best);
    }
    best
}

fn parcel_label(points: &[V], homes: &[&[V]], area: f64, space: f64) -> V {
    let mut center = crate::geometry::label_point(points, area);
    let mut best = parcel_clearance(points, homes, center);
    if best > 4. * space {
        return center;
    }
    let bounds = ring_bounds(points);
    let step = mul(sub(bounds.hi, bounds.lo), 1. / 14.);
    for i in 1..14 {
        for j in 1..14 {
            let p = add(bounds.lo, v(f64::from(i) * step.x, f64::from(j) * step.y));
            let score = parcel_clearance(points, homes, p);
            if score > best + 1e-6 {
                best = score;
                center = p;
            }
        }
    }
    center
}

fn site_marker<const N: usize>(center: V, radius: f64) -> [V; N] {
    std::array::from_fn(|i| {
        add(
            center,
            rotate(v(radius, 0.), std::f64::consts::TAU * i as f64 / N as f64),
        )
    })
}

fn setback_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    points: &[V],
    setback: f64,
    area: f64,
    space: f64,
    size: i32,
) {
    let sign = if area < 0. { -1. } else { 1. };
    let inner = offset_path(points, setback * sign, true);
    if outline_area(&inner) * sign <= 1. {
        return;
    }
    let ink = rgb(9405818);
    let mut longest = 0.;
    let mut side = None;
    for (a, b) in ring_sides(&inner) {
        let length = dist(a, b);
        if length > longest {
            longest = length;
            side = Some((a, b));
        }
        canvas.dash(a, b, ink);
    }
    if let Some((a, b)) = side.filter(|_| longest > space * 6.) {
        let mut u = unit(sub(b, a));
        let pos = add(mul(add(a, b), 0.5), mul(perp(u), sign * 0.9 * space));
        let label = CString::new(format!("{} SETBACK", plan_length_text(drawing, setback)))
            .unwrap_or_default();
        if u.x < 0. {
            u = mul(u, -1.);
        }
        canvas.caption(
            pos,
            &label,
            px(f64::from(size) * 0.85),
            ink,
            atan2(u.y, u.x),
            false,
            true,
            true,
            6,
        );
    }
}

fn property_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
    homes: &[&[V]],
) {
    let points = outline_points(row.field(c"pts"));
    if points.len() < 2 {
        return;
    }
    let closed = row.flag(c"closed") && points.len() >= 3;
    let ink = rgb(9190186);
    canvas.with_dash(3, |c| c.path(&points, closed, ink, u32::MAX, 2));
    let area = if closed { outline_area(&points) } else { 0. };
    let zoom = tool_zoom();
    let size = px(clamp(7. * zoom, 10., 96.));
    let space = f64::from(size) / zoom;
    let metric = plan_units(drawing) >= MM;
    let north = drawing.settings().num(c"northAngle");
    let setback = row.num(c"setback");
    if closed && setback > 0. {
        setback_plan(canvas, drawing, &points, setback, area, space, size);
    }
    let (scale, suffix) = parcel_units(metric);
    for (i, (a, b)) in ring_sides(&points).enumerate() {
        canvas.polygon(
            &site_marker::<12>(a, 3.2 / zoom),
            ink,
            PALETTE.get().background,
        );
        if i + 1 == points.len() && !closed {
            break;
        }
        let len = dist(a, b);
        if !row.option(c"showBearings", true) || len < 1. {
            continue;
        }
        let bearing = bearing_text(sub(b, a), north);
        if len * zoom < (bearing.len() * 4) as f64 {
            continue;
        }
        let mut u = unit(sub(b, a));
        let normal = mul(
            perp(u),
            if area > 0. {
                -space * 0.95
            } else {
                space * 0.95
            },
        );
        let mid = mul(add(a, b), 0.5);
        if u.x < 0. {
            u = mul(u, -1.);
        }
        let angle = atan2(u.y, u.x);
        let distance = format!("{:.2} {suffix}", len * scale);
        for (pos, text) in [(add(mid, normal), bearing), (sub(mid, normal), distance)] {
            let text = CString::new(text).unwrap_or_default();
            canvas.caption(pos, &text, size, ink, angle, false, false, false, 6);
        }
    }
    canvas.caption(
        add(points[0], v(space * 2., -space * 1.1)),
        c"P.O.B.",
        px(f64::from(size) * 0.85),
        ink,
        0.,
        true,
        false,
        false,
        6,
    );
    let label = row.text(c"label");
    if closed {
        let center = parcel_label(&points, homes, area, space);
        let area_label = CString::new(area_text(area.abs(), metric).as_bytes()).unwrap_or_default();
        let land = CString::new(parcel_area_text(area, metric)).unwrap_or_default();
        let title = if label.is_empty() { c"Parcel" } else { label };
        for (i, text) in [title, &area_label, &land].into_iter().enumerate() {
            canvas.caption(
                add(center, v(0., (i as f64 - 1.) * space * 1.35)),
                text,
                px(f64::from(size) * 1.1),
                ink,
                0.,
                true,
                false,
                true,
                6,
            );
        }
    } else if !label.is_empty() {
        let path = SitePath::Points(&points);
        let (pos, _) = path.at(false, path.length(false) * 0.5);
        canvas.caption(pos, label, size, ink, 0., true, false, true, 6);
    }
}

fn site_preview_plan(
    canvas: &mut PlanCanvas<'_, '_>,
    lookup: SurfaceLookup<'_>,
    points: PlanRef<'_>,
    cmd: i32,
) {
    let outline = preview_outline(lookup.plan, lookup.library, points, cmd);
    let path = outline_points(outline.view());
    let closed = site_shape_tool(cmd)
        || matches!(
            cmd,
            DRIVE | SIDEWALK | SITE_PATH | SITE_DRIVE_CURVE | SITE_WALK_CURVE
        );
    let colors = PALETTE.get();
    let fill = if closed {
        blend_color(colors.background, colors.line, 0.1)
    } else {
        u32::MAX
    };
    canvas.with_dash(4, |c| c.path(&path, closed, colors.line, fill, 1));
}

fn fence_gate(canvas: &mut PlanCanvas<'_, '_>, a: V, span: V, ink: u32) {
    let swing: [V; 17] = std::array::from_fn(|k| {
        add(
            a,
            rotate(span, std::f64::consts::FRAC_PI_2 * k as f64 / 16.),
        )
    });
    canvas.line(a, swing[16], ink, 2);
    canvas.with_dash(4, |c| c.path(&swing, false, ink, u32::MAX, 1));
}

fn fence_mesh(canvas: &mut PlanCanvas<'_, '_>, a: V, span: V, ink: u32) {
    let marks = clamp(floor(length(span) / 48.), 1., 32.) as i32;
    let u = mul(unit(span), fmax(2., 3.5 / tool_zoom()));
    let normal = perp(u);
    for k in 0..marks {
        let mid = add(a, mul(span, (f64::from(k) + 0.5) / f64::from(marks)));
        for side in [add(u, normal), sub(u, normal)] {
            canvas.line(sub(mid, side), add(mid, side), ink, 1);
        }
    }
}

fn fence_plan(canvas: &mut PlanCanvas<'_, '_>, item: PlanRef<'_>) {
    let path = FencePath::new(item);
    let ink = rgb(4143924);
    let split = item.is(c"style", c"split-rail");
    let chain = item.is(c"style", c"chain-link");
    let width = match item.text(c"style").to_bytes() {
        b"split-rail" => 7.,
        b"chain-link" => 2.4,
        b"wrought-iron" => 2.,
        b"horizontal" => 2.5,
        _ => 3.5,
    };
    if path.posts.is_empty() {
        let points = outline_points(item.field(c"pts"));
        canvas.path(&points, item.flag(c"closed"), ink, u32::MAX, 1);
        return;
    }
    for (i, post) in path.posts.iter().enumerate() {
        let a = post.p;
        if i + 1 < path.posts.len() || path.closed {
            let b = path.posts[(i + 1) % path.posts.len()].p;
            let span = sub(b, a);
            if post.gate {
                fence_gate(canvas, a, span, ink);
            } else if split {
                let w = px(clamp(tool_zoom() * 2., 1., 150.));
                canvas.line(a, b, ink, w * 2);
                if canvas.on_dc() && !canvas.selected() {
                    canvas.line(a, b, PALETTE.get().background, w);
                }
            } else {
                canvas.line(a, b, ink, if chain { 1 } else { 2 });
                if chain && canvas.on_dc() {
                    fence_mesh(canvas, a, span, ink);
                }
            }
        }
        let size = fmax(
            width * if post.end && chain { 1.25 } else { 1. },
            2.2 / tool_zoom(),
        );
        if chain || split {
            canvas.polygon(&site_marker::<12>(a, size / 2.), ink, ink);
        } else {
            let post = footprint_points(a, atan2(post.dir.y, post.dir.x), size, size);
            canvas.polygon(&post, ink, ink);
        }
    }
}

fn site_wall_plan(canvas: &mut PlanCanvas<'_, '_>, wall: PlanRef<'_>) {
    let line = path_points(wall, false);
    let thickness = wall.num(c"thickness");
    let width = px(clamp(thickness * tool_zoom(), 1., 512.));
    canvas.path(&line, false, 0x445562, u32::MAX, width + 2);
    if canvas.on_dc() {
        canvas.path(&line, false, 0xc9d3d8, u32::MAX, width);
    }
    if wall.is(c"kind", c"retaining") {
        let path = SitePath::Points(&line);
        let length = path.length(false);
        let marks = clamp(floor(length / 24.), 1., 2048.) as i32;
        for i in 0..=marks {
            let (p, dir) = path.at(false, length * f64::from(i) / f64::from(marks));
            let end = add(p, mul(perp(dir), thickness * 0.5));
            canvas.line(end, add(end, mul(perp(dir), 5.)), 0x262a2b, 1);
        }
    }
}

fn paving_plan(canvas: &mut PlanCanvas<'_, '_>, lookup: SurfaceLookup<'_>, row: PlanRef<'_>) {
    let points = paving_points(row);
    let definition = material_named(lookup.library, lookup.plan, site_material(lookup, row));
    let base = base_color(definition, 13289924);
    let fill = rgb(((base >> 1) & 0x7f7f7f) + 0x7f7f7f);
    canvas.path(
        &points,
        true,
        0x59686f,
        fill,
        if row.flag(c"curb") { 3 } else { 1 },
    );
    if let Some(&first) = points.first() {
        canvas.label(first, row.text(c"label"), 12, 0x262a2b);
    }
}

fn site_plan<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    acquire: impl FnMut() -> Option<TerrainOwner>,
) {
    let stored = source.stored;
    let drawing = stored.view();
    if !source.level().same_node(first_site_floor(drawing)) {
        return;
    }
    let lookup = source.surfaces();
    let faces = source.faces;
    terrain_plan(canvas, stored, lookup.library, acquire);
    let profiles = RoomProfiles::new(lookup.library, lookup.loaded, drawing);
    let homes: Vec<_> = if drawing.field(c"propertyLines").count() > 0 {
        faces
            .rooms()
            .iter()
            .enumerate()
            .filter_map(|(i, room)| {
                let tag = stored.resolve(c"roomTags", room.tag).view();
                building_kind(profiles.kind(tag)).then(|| faces.corners(i as i32))
            })
            .collect()
    } else {
        Vec::new()
    };
    for group in [c"paved", c"terrainWalls", c"propertyLines", c"fences"] {
        for target in stored.rows(group) {
            if !target.visible(c"site") {
                continue;
            }
            canvas.own(target, None);
            let row = target.view();
            match group.to_bytes() {
                b"paved" => paving_plan(canvas, lookup, row),
                b"terrainWalls" => site_wall_plan(canvas, row),
                b"fences" => fence_plan(canvas, row),
                _ => property_plan(canvas, drawing, row, &homes),
            }
        }
    }
    canvas.clear_owner(None);
}

fn living_spot(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    faces: FaceView<'_>,
    openings: impl FnOnce() -> Draw<'static>,
) -> Option<V> {
    // Keep the first ring when areas tie, as in the saved footprint list.
    let mut largest = Vec::new();
    let mut area = 0.;
    for ring in floor_outlines(library, drawing, faces) {
        let signed = outline_area(&ring);
        if fabs(signed) > fabs(area) {
            largest = ring;
            area = signed;
        }
    }
    if !(fabs(area) > 1e-6) {
        return None;
    }
    let center = label_point(&largest, area);
    let mut obstacles = openings();
    obstacles.collect = true;
    let walls = drawing.field(c"walls");
    for edge in faces.edges() {
        let wall = walls.resolve_child(edge.wall);
        obstacles.add_obstacle(FrameLabelBox {
            center: mul(add(edge.a, edge.b), 0.5),
            axis: unit(sub(edge.b, edge.a)),
            half_width: dist(edge.a, edge.b) * 0.5,
            half_height: wall.num(c"thickness") * 0.5 + 1.,
            wall: true,
        });
    }
    let tags = drawing.field(c"roomTags");
    let labels: Vec<_> = faces
        .rooms()
        .iter()
        .map(|room| {
            let spec = tags.resolve_child(room.tag).field(c"labelSpec");
            if spec.flag(c"absolute") {
                spec.xy()
            } else {
                add(room.label, spec.xy())
            }
        })
        .collect();
    let mut best = f64::NEG_INFINITY;
    let mut spot = center;
    for dy in [0., 30., -30., 60., -60., 90., -90.] {
        for dx in [0., 48., -48., 96., -96.] {
            let p = add(center, v(dx, dy));
            if !contains(&largest, p) {
                continue;
            }
            let clear = labels.iter().fold(40., |available, other| {
                fmin(available, hypot((p.x - other.x) / 2., p.y - other.y))
            });
            let candidate = FrameLabelBox {
                center: p,
                axis: v(1., 0.),
                half_width: 30.,
                half_height: 12.,
                wall: false,
            };
            let overlap = obstacles
                .obstacles()
                .iter()
                .any(|&o| note_overlap(candidate, o));
            let score = clear - 0.05 * dist(p, center) - if overlap { 80. } else { 0. };
            if score > best {
                best = score;
                spot = p;
            }
        }
    }
    Some(spot)
}

pub(crate) struct LivingArea {
    pub(crate) position: Option<V>,
    area: f64,
}

/// # Safety
/// Called on the editor thread with a live floor, library and face graph.
/// No edits or changes of view may occur while measuring opening captions.
pub(crate) unsafe fn active_living_area() -> LivingArea {
    let editor = app();
    let mut cache = editor.faces.get();
    // SAFETY: the graph arrays and input trees remain pinned by the editor.
    let (drawing, library, faces) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            FaceView::from_raw(&cache),
        )
    };
    let level = drawing.field(c"levels").at(editor.level.get());
    let profiles = RoomProfiles::new(library, library, drawing);
    let mut result = LivingArea {
        position: None,
        area: 0.,
    };
    for (index, room) in faces.rooms().iter().enumerate() {
        if profiles.living(drawing, faces, index as i32, level) {
            result.area += room.standard_area;
        }
    }
    if !(result.area > 0.) {
        return result;
    }
    if !cache.living_ready {
        // A nested measurement must not try to build the same cache again.
        cache.living_ready = true;
        cache.living_valid = false;
        editor.faces.set(cache);
        if !cache.limited {
            // SAFETY: this measurement uses the same pinned inputs and a private pass.
            if let Some(spot) =
                living_spot(library, drawing, faces, || unsafe { caption_obstacles() })
            {
                cache.living_valid = true;
                cache.living_spot = spot;
                editor.faces.set(cache);
            }
        }
    }
    if cache.living_valid {
        let label = drawing.field(c"livingAreaLabels").field(level.id());
        result.position = Some(add(
            cache.living_spot,
            v(label.num(c"dx"), label.num(c"dy")),
        ));
    }
    result
}

/// # Safety
/// The active floor must be ready for measurement. Non-null outputs
/// must be writable for one position and one area respectively.
#[no_mangle]
pub unsafe extern "C" fn living_area(pos: *mut V, area: *mut f64) -> bool {
    if area.is_null() {
        return false;
    }
    // SAFETY: the caller pins the editor's floor and provides writable outputs.
    let measured = unsafe { active_living_area() };
    unsafe { area.write(measured.area) };
    let Some(position) = measured.position else {
        return false;
    };
    if pos.is_null() {
        return false;
    }
    unsafe { pos.write(position) };
    true
}

fn living_caption<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    stored: StoredPlan<'a>,
    level: &CStr,
    measure: impl FnOnce() -> LivingArea,
) {
    let row = stored.member(c"livingAreaLabels", level);
    if !row.visible(c"living-area") || row.view().flag(c"hidden") {
        return;
    }
    let measured = measure();
    let Some(pos) = measured.position else { return };
    canvas.own(row, None);
    let area = area_text(measured.area, plan_units(stored.view()) >= MM);
    let line = CString::new(area.as_bytes()).unwrap_or_default();
    let size = px(clamp(9. * tool_zoom(), 3., 512.));
    for (at, text) in [
        (sub(pos, v(0., 5.25)), c"Living Area"),
        (add(pos, v(0., 5.25)), line.as_c_str()),
    ] {
        canvas.caption(at, text, size, rgb(4143664), 0., true, false, true, 6);
    }
}

fn header_lines(canvas: &mut PlanCanvas<'_, '_>, source: FloorPlan<'_>) {
    if !canvas.on_dc() || !layer_visible(source.stored.view(), c"opening-headers", false) {
        return;
    }
    canvas.clear_owner(Some(c"opening-headers"));
    for (row, wall) in source.items() {
        let item = row.view();
        let axis = unit(wall.direction());
        let offset = mul(perp(axis), wall.num(c"thickness") * 0.5);
        let center = wall.along(item.num(c"offset"));
        let arm = mul(axis, item.num(c"width") * 0.5);
        let (a, b) = (sub(center, arm), add(center, arm));
        canvas.dash(add(a, offset), add(b, offset), 0);
        canvas.dash(sub(a, offset), sub(b, offset), 0);
    }
}

// Use the same axes, insets and spacing as the 3D ceiling.
fn ceiling_span(
    canvas: &mut PlanCanvas<'_, '_>,
    points: &[V],
    normal: V,
    offset: f64,
    half_width: f64,
) {
    if !(3..=8192).contains(&points.len()) {
        return;
    }
    let dir = perp(normal);
    let origin = mul(normal, offset);
    let spans = geometry::line_spans(
        points.iter().copied(),
        origin,
        unit(dir),
        Range1 { lo: -1e9, hi: 1e9 },
        points.len(),
    );
    let off = mul(normal, half_width);
    canvas.with_dash(if half_width > 0. { 1 } else { 3 }, |canvas| {
        for span in spans {
            let a = add(origin, mul(dir, span.lo));
            let b = add(origin, mul(dir, span.hi));
            canvas.line(add(a, off), add(b, off), rgb(7104347), 1);
            if half_width > 0. {
                canvas.line(sub(a, off), sub(b, off), rgb(7104347), 1);
            }
        }
    });
}

fn ceiling_grid(canvas: &mut PlanCanvas<'_, '_>, outline: &[V], spec: PlanRef<'_>, tray: bool) {
    if outline.len() < 3 {
        return;
    }
    let width = if tray {
        spec.number(c"trayInset", 18.)
    } else {
        spec.number(c"beamWidth", 6.)
    };
    let width = clamp(width, 0.1, 1200.);
    let mut inset = vec![V::default(); outline.len()];
    if !offset_outline(outline, width, &mut inset) {
        return;
    }
    let ink = rgb(7104347);
    canvas.with_dash(1, |c| c.path(&inset, true, ink, u32::MAX, 1));
    if tray {
        if spec.is(c"traySides", c"sloped") {
            let mut top = vec![V::default(); outline.len()];
            let rise = clamp(spec.number(c"trayRise", 12.), 0.1, 1200.);
            if offset_outline(outline, width + rise, &mut top) {
                canvas.with_dash(1, |c| c.path(&top, true, ink, u32::MAX, 1));
                for (a, b) in inset.into_iter().zip(top) {
                    canvas.line(a, b, ink, 1);
                }
            }
        }
        return;
    }
    let axis = ceiling_axis(outline, spec);
    let spacing = clamp(spec.number(c"cofferSpacing", 48.), 4., 1200.);
    for dir in [axis, perp(axis)] {
        let (lo, hi) = axis_span(outline, dir);
        let divisions = clamp(round((hi - lo) / spacing), 1., 40.) as i32;
        for j in 1..divisions {
            let offset = lo + (hi - lo) * f64::from(j) / f64::from(divisions);
            ceiling_span(canvas, &inset, dir, offset, width * 0.5);
        }
    }
}

fn ceiling_arrow(canvas: &mut PlanCanvas<'_, '_>, outline: &[V], a: V, b: V, head: f64) {
    if dist(a, b) < head * 2. || !contains(outline, a) || !contains(outline, b) {
        return;
    }
    let u = unit(sub(b, a));
    let base = sub(b, mul(u, head));
    let side = mul(perp(u), head * 0.35);
    let tri = [b, add(base, side), sub(base, side)];
    let ink = rgb(7104347);
    canvas.line(a, base, ink, 1);
    canvas.path(&tri, true, ink, ink, 1);
}

fn ceiling_angle(axis: V) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    let angle = atan2(axis.y, axis.x);
    if angle > FRAC_PI_2 + 1e-6 {
        angle - PI
    } else if angle <= -FRAC_PI_2 + 1e-6 {
        angle + PI
    } else {
        angle
    }
}

fn vault_guides(
    canvas: &mut PlanCanvas<'_, '_>,
    outline: &[V],
    axis: V,
    vaulted: bool,
    pitch: &CStr,
) {
    let mut u = perp(axis);
    if u.x + u.y < 0. {
        u = mul(u, -1.);
    }
    let (a, b) = axis_span(outline, u);
    let (lo, hi) = axis_span(outline, axis);
    let t = hi - lo;
    let head = fmin(9., t * 0.08);
    if b - a < 24. || t < 24. {
        return;
    }
    let mid = add(mul(u, a + (b - a) * 0.22), mul(axis, lo + t * 0.5));
    if vaulted {
        let p = sub(mid, mul(axis, t * 0.3));
        let q = add(mid, mul(axis, t * 0.3));
        if !contains(outline, p) || !contains(outline, q) {
            return;
        }
        ceiling_arrow(canvas, outline, p, q, head);
        canvas.caption(
            add(mid, mul(u, 6.)),
            pitch,
            px(clamp(5. * tool_zoom(), 3., 512.)),
            rgb(6051659),
            ceiling_angle(axis),
            false,
            true,
            false,
            6,
        );
    } else {
        ceiling_span(canvas, outline, axis, lo + t * 0.5, 0.);
        for sign in [-1., 1.] {
            ceiling_arrow(
                canvas,
                outline,
                add(mid, mul(axis, sign * t * 0.38)),
                add(mid, mul(axis, sign * t * 0.08)),
                head,
            );
        }
    }
}

fn ceiling_source(
    drawing: PlanRef<'_>,
    level: &CStr,
    label: V,
    corners: &[V],
) -> Option<&'static str> {
    for plane in drawing
        .field(c"ceilingPlanes")
        .children()
        .filter(|o| o.is(c"levelId", level))
    {
        if rings_overlap(label, corners, &plane_outline(plane)) {
            return Some("VAULTED CLG (CLG PLANES)");
        }
    }
    for roof in drawing
        .field(c"roofPlanes")
        .children()
        .filter(|o| o.is(c"levelId", level))
    {
        let ring = roof.field(c"outline");
        if (3..=2048).contains(&ring.count())
            && roof.has(c"baseA")
            && roof.has(c"up")
            && rings_overlap(label, corners, &outline_points(ring))
        {
            return Some("CATHEDRAL CLG (ROOF)");
        }
    }
    None
}

fn ceiling_pitch(pitch: f64) -> String {
    format!("{}/12", significant_text(round(pitch * 100.) / 100., 6))
}

fn ceiling_guides<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    stored: StoredPlan<'a>,
    library: PlanRef<'_>,
    faces: FaceView<'_>,
    level: PlanRef<'_>,
) {
    let drawing = stored.view();
    if !canvas.on_dc() || !layer_visible(drawing, c"ceiling-lines", false) {
        return;
    }
    canvas.clear_owner(Some(c"ceiling-lines"));
    let profiles = RoomProfiles::new(library, library, drawing);
    let height = level.num(c"height");
    for (i, room) in faces.rooms().iter().enumerate() {
        let i = i as i32;
        let tag = stored.resolve(c"roomTags", room.tag).view();
        let spec = tag.field(c"ceiling");
        let outline = faces.corners(i);
        if spec.is_null()
            || outline.len() < 3
            || matches!(profiles.kind(tag).to_bytes(), b"exterior" | b"attic")
        {
            continue;
        }

        let base = ceiling_for_room(drawing, faces, i, height);
        let elevation = if fabs(base - height) > 0.01 {
            format!(" {}", plan_length_text(drawing, base))
        } else {
            String::new()
        };
        let note = match spec.text(c"type").to_bytes() {
            b"tray" | b"coffered" => {
                let tray = spec.is(c"type", c"tray");
                ceiling_grid(canvas, outline, spec, tray);
                let kind = if tray { "TRAY" } else { "COFFERED" };
                format!("{kind} CLG{elevation}")
            }
            b"vaulted" | b"cathedral" => {
                let vaulted = spec.is(c"type", c"vaulted");
                let follow = if !vaulted && spec.option(c"followRoof", true) {
                    ceiling_source(drawing, level.id(), room.label, outline)
                } else {
                    None
                };
                if let Some(source) = follow {
                    source.to_owned()
                } else {
                    let pitch = ceiling_pitch(clamp(spec.number(c"pitch", 6.), 0., 120.));
                    let axis = room_slope_axis(drawing, faces, i, spec, vaulted);
                    let text = CString::new(pitch.as_bytes()).unwrap_or_default();
                    vault_guides(canvas, outline, axis, vaulted, &text);
                    let kind = if vaulted { "VAULTED" } else { "CATHEDRAL" };
                    format!("{kind} CLG {pitch}")
                }
            }
            b"none" => "NO CEILING".to_owned(),
            _ if !elevation.is_empty() => format!("CLG{elevation}"),
            _ => continue,
        };
        if room.area >= 576. {
            canvas.caption(
                add(room.label, v(0., 16.)),
                &CString::new(note).unwrap_or_default(),
                px(clamp(5.5 * tool_zoom(), 3., 512.)),
                rgb(6051659),
                0.,
                false,
                true,
                false,
                6,
            );
        }
    }
}

fn draw_ceiling_slope(canvas: &mut PlanCanvas<'_, '_>, quad: &[V; 4], pitch: f64, ink: u32) {
    canvas.line(quad[0], quad[1], ink, 2);
    for (a, b) in ring_sides(quad).skip(1) {
        canvas.dash(a, b, ink);
    }
    let span = dist(quad[0], quad[1]);
    let depth = dist(quad[0], quad[3]);
    if span < 12. || depth < 12. {
        return;
    }
    let up = unit(sub(quad[3], quad[0]));
    let n = perp(up);
    let start = add(
        quad[0],
        mul(unit(sub(quad[1], quad[0])), fmin(48., span * 0.5)),
    );
    let a = add(start, mul(up, depth * 0.18));
    let tip = add(a, mul(up, depth * 0.6));
    let head = fmin(9., depth * 0.08);
    let base = sub(tip, mul(up, head));
    let wing = mul(n, head * 0.35);
    let arrow = [tip, add(base, wing), sub(base, wing)];
    canvas.line(a, base, ink, 1);
    canvas.path(&arrow, true, ink, ink, 1);
    let label = CString::new(format!("CLG {}", ceiling_pitch(pitch))).unwrap_or_default();
    canvas.caption(
        add(mul(add(a, tip), 0.5), mul(n, 7.)),
        &label,
        px(clamp(5. * tool_zoom(), 3., 512.)),
        ink,
        ceiling_angle(up),
        false,
        true,
        false,
        6,
    );
}

fn ceiling_lines<'a>(canvas: &mut PlanCanvas<'a, '_>, stored: StoredPlan<'a>, level: &CStr) {
    for row in stored.rows(c"ceilingPlanes") {
        let plane = row.view();
        if !plane.is(c"levelId", level) || !row.visible(c"ceiling-planes") {
            continue;
        }
        canvas.own(row, None);
        draw_ceiling_slope(canvas, &plane_outline(plane), plane.num(c"pitch"), 0x8f6267);
    }
}

fn object_symbols<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let floor = source.level().id();
    let library = source.library;
    for row in source.stored.rows(c"objects") {
        let item = row.view();
        if !item.is(c"levelId", floor) {
            continue;
        }
        let layer = catalog_definition(library, item).text(c"layer");
        let fallback = if layer.is_empty() { c"objects" } else { layer };
        if !row.visible(fallback) {
            continue;
        }
        canvas.own(row, None);
        if !cabinet_spec(library, item).is_null() {
            cabinet_plan(canvas, row, CabinetUnit::read(source.surfaces(), item));
        } else {
            catalog_symbol(canvas, library, item);
        }
    }
    // Paint labels last so a neighboring symbol cannot obscure the text.
    for row in source.stored.rows(c"objects") {
        let item = row.view();
        let props = item.field(c"props");
        if !item.is(c"levelId", floor) || !props.flag(c"label") || !row.visible(c"plant-labels") {
            continue;
        }
        let species = catalog_definition(library, item).field(c"plant");
        if species.is_null() {
            continue;
        }
        canvas.own(row, Some(c"plant-labels"));
        let height = clamp(round(6. * tool_zoom()), 9., 1024.) as i32;
        let offset = item.num(c"width").max(item.num(c"depth")) * 0.5
            + (9. + f64::from(height) * 0.5) / tool_zoom().max(0.02);
        let at = add(item.xy(), v(0., offset));
        let custom = props.text(c"labelText");
        let label = if custom.is_empty() {
            species.text(c"name")
        } else {
            custom
        };
        canvas.caption(at, label, height, rgb(3103272), 0., false, false, true, 6);
    }
}

enum OpeningPass {
    Symbols,
    Labels,
}

fn opening_symbols<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    canvas.opening_obstacles(OpeningPass::Symbols, |canvas| {
        for (row, wall) in source.items() {
            let item = row.view();
            let layer = if item.is(c"kind", c"window") {
                c"windows"
            } else {
                c"doors"
            };
            if row.visible(layer) {
                canvas.own(row, Some(layer));
                opening_symbol(canvas, source, wall, item);
            }
        }
    });
}

fn note_inside(box_: FrameLabelBox, ring: &[V]) -> bool {
    if ring.is_empty() {
        return true;
    }
    let u = mul(box_.axis, box_.half_width);
    let n = mul(perp(box_.axis), box_.half_height);
    [sub(box_.center, u), add(box_.center, u)]
        .into_iter()
        .all(|end| contains(ring, add(end, n)) && contains(ring, sub(end, n)))
}

// Only move automatic labels. Use the same swing arcs and schedule marks
// for printing, picking and dragging. No coordinates are saved on redraw.
fn place_caption(
    d: &Draw,
    ring: &[V],
    anchor: &mut V,
    angle: f64,
    width: f64,
    height: f64,
    fixed_size: bool,
) -> f64 {
    let b = ring_bounds(ring);
    let half = mul(sub(b.hi, b.lo), 0.5);
    let center = mul(add(b.lo, b.hi), 0.5);
    let bounds = FrameLabelBox {
        center,
        axis: v(1., 0.),
        half_width: half.x,
        half_height: half.y,
        wall: false,
    };
    // Spans 0..1 and 2..3 bound the two label passes tested here.
    let mut nearby = [FrameLabelBox::default(); 128];
    let mut n = 0;
    for k in [0, 2] {
        for &other in d.obstacle_span(d.spans[k], d.spans[k + 1]) {
            if n == nearby.len() {
                break;
            }
            if note_overlap(bounds, other) {
                nearby[n] = other;
                n += 1;
            }
        }
    }
    let nearby = &nearby[..n];
    let clear = |label| note_inside(label, ring) && !nearby.iter().any(|&o| note_overlap(label, o));
    let mut label = FrameLabelBox {
        center: *anchor,
        axis: rotate(v(1., 0.), angle),
        half_width: width * 0.5 + 1.5,
        half_height: height * 0.5 + 1.,
        wall: false,
    };
    if clear(label) {
        return 1.;
    }
    let mut chosen = *anchor;
    let mut best = f64::INFINITY;
    let mut scale = 1.;
    let mut budget = 500_000usize;
    let cost_per_check = ring.len().saturating_mul(4).saturating_add(n);
    'sizes: for k in 0..=if fixed_size { 0 } else { 7 } {
        let factor = 1. - f64::from(k) * 0.065;
        let loss = (1. - factor) * width.max(24.);
        if loss >= best {
            break;
        }
        label.half_width = width * factor * 0.5 + 1.5;
        label.half_height = height * factor * 0.5 + 1.;
        for i in -6..=6 {
            for j in -6..=6 {
                let point = add(
                    center,
                    v(half.x * f64::from(j) / 7., half.y * f64::from(i) / 7.),
                );
                let cost = loss + dist(point, *anchor);
                if cost >= best {
                    continue;
                }
                let Some(left) = budget.checked_sub(cost_per_check) else {
                    break 'sizes;
                };
                budget = left;
                label.center = point;
                if clear(label) {
                    best = cost;
                    chosen = point;
                    scale = factor;
                }
            }
        }
    }
    *anchor = chosen;
    scale
}

struct PlacedCaption<'a> {
    lines: Vec<(CaptionLine<'a>, f64)>,
    anchor: V,
    angle: f64,
    scale: f64,
    width: f64,
    height: f64,
    automatic: bool,
}

fn layout_caption<'a>(
    d: &Draw,
    ring: &[V],
    label: &'a CaptionText,
    spec: PlanRef<'_>,
) -> Option<PlacedCaption<'a>> {
    let mut lines: Vec<_> = label
        .lines()
        .map(|line| {
            let height = if line.part == CaptionPart::Name {
                label.height
            } else {
                label.height * 0.72
            };
            (line, height)
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let size = ring_dimensions(ring);
    let automatic = spec.field(c"x").is_null() && spec.field(c"y").is_null();
    let fixed_size = !spec.field(c"size").is_null();
    let angle = (spec.num(c"angle") % 360.) * std::f64::consts::PI / 180.;
    let mut anchor = label.anchor;
    let (width, height, mut scale) = loop {
        let mut height = 0.;
        let mut width = 0_f64;
        for &(line, size) in &lines {
            height += size * 1.35;
            let bold = line.part == CaptionPart::Name;
            width = width.max(paper_width(line.text, bold, false) * size * 1.04);
        }
        let fit = if automatic && !fixed_size {
            1_f64.min((size.x * 0.92 / width.max(1.)).min(size.y * 0.9 / height))
        } else {
            1.
        };
        if fit >= 0.55 || lines.len() == 1 {
            break (width, height, fit.max(0.55));
        }
        lines.pop();
    };
    if automatic && ring.len() >= 3 {
        scale *= place_caption(
            d,
            ring,
            &mut anchor,
            angle,
            width * scale,
            height * scale,
            fixed_size,
        );
    }
    Some(PlacedCaption {
        lines,
        anchor,
        angle,
        scale,
        width: width * scale,
        height: height * scale,
        automatic,
    })
}

fn room_color(plan: PlanRef<'_>, tag: PlanRef<'_>) -> u32 {
    let source = if tag.field(c"fill").is_null() {
        plan.field(c"roomTypeEdits").field(tag.text(c"type"))
    } else {
        tag
    };
    parse_color(source.text(c"fill").to_bytes(), true).unwrap_or(16513783)
}

#[derive(Clone, Copy)]
struct CaptionRoom<'a> {
    source: FloorPlan<'a>,
    row: StoredRow<'a>,
    room: &'a Room,
    ring: &'a [V],
}

impl<'a> FloorPlan<'a> {
    fn room(self, index: i32) -> Option<CaptionRoom<'a>> {
        let room = self.faces.room(index)?;
        Some(CaptionRoom {
            source: self,
            row: self.stored.resolve(c"roomTags", room.tag),
            room,
            ring: self.faces.corners(index),
        })
    }

    fn room_fills(
        self,
        canvas: &mut PlanCanvas<'a, '_>,
        prefs: PlanRef<'_>,
        temporary: PlanRef<'_>,
    ) {
        if !canvas.on_dc() {
            return;
        }
        let drawing = self.stored.view();
        let lookup = self.surfaces();
        let editor = app();
        let printing = editor.printing.get();
        let picks = RoomSelection {
            faces: self.faces,
            temporary,
            level: self.level().id(),
        };
        let slot = if prefs.field(c"materials").is(c"roomSlot", c"ceiling") {
            c"ceiling"
        } else {
            c"floor"
        };
        for (index, room) in self.faces.rooms().iter().enumerate() {
            let row = self.stored.resolve(c"roomTags", room.tag);
            if !row.visible(c"rooms") {
                continue;
            }
            canvas.own(row, Some(c"rooms"));
            let tag = row.view();
            let mut shade = room_color(drawing, tag);
            if !printing && editor.tool.get() == PAINT_TOOL {
                let name = lookup.override_for(tag, slot);
                let name = if name.is_empty() {
                    lookup.default_for(tag, slot)
                } else {
                    name
                };
                shade = base_color(material_named(self.library, drawing, name), shade);
            }
            let highlight = !printing && picks.picked(index as i32);
            let points = self.faces.corners(index as i32);
            if highlight {
                let line = PALETTE.get().line;
                canvas.closed(points, line, blend_color(rgb(shade), line, 0.13), 2);
            } else {
                canvas.closed(points, 0xe9eef0, rgb(shade), 1);
            }
        }
    }

    fn room_labels(self, canvas: &mut PlanCanvas<'a, '_>) {
        for i in 0..self.faces.rooms().len() {
            let Some(room) = self.room(i as i32) else {
                continue;
            };
            let row = room.row;
            let visible = row.visible(c"rooms");
            if !visible && !row.visible(c"room-labels") && !row.visible(c"room-dims") {
                continue;
            }
            if !canvas.on_dc()
                && !canvas.selecting()
                && !row.view().is_null()
                && visible
                && contains(room.ring, canvas.test_position())
            {
                canvas.own(row, Some(c"rooms"));
                canvas.score(1_000_000.);
            }
            room.draw(canvas, None);
        }
    }
}

impl<'a> CaptionRoom<'a> {
    fn text(self, tag: PlanRef<'_>) -> CaptionText {
        room_caption_text(
            self.source.library,
            self.source.stored.view(),
            tag,
            self.room,
            self.ring,
            false,
        )
    }

    fn draw(self, canvas: &mut PlanCanvas<'a, '_>, preview: Option<PlanRef<'_>>) {
        if self.room.area < 288. {
            return;
        }
        let tag = preview.unwrap_or_else(|| self.row.view());
        let label = self.text(tag);
        let spec = tag.field(c"labelSpec");
        let Some(placed) = canvas.place_room(self.ring, &label, spec) else {
            return;
        };
        let PlacedCaption {
            lines,
            anchor,
            angle,
            scale,
            width,
            height,
            automatic,
        } = placed;
        let border = spec.flag(c"border");
        let fill = spec.text(c"fill");
        let has_fill = !fill.is_empty();
        let bounds = FrameLabelBox {
            center: anchor,
            axis: rotate(v(1., 0.), angle),
            half_width: width * 0.5,
            half_height: height * 0.5,
            wall: false,
        };
        let mask = automatic && !has_fill && canvas.over_roof(bounds);
        let drawing = self.source.stored.view();
        // Preview text and geometry can come from a private draft. Its
        // address must never be published by a hit or a selection.
        let owner = |canvas: &mut PlanCanvas<'a, '_>, layer: &CStr| {
            if preview.is_some() {
                canvas.clear_owner(Some(layer));
            } else {
                canvas.own(self.row, Some(layer));
            }
        };
        owner(canvas, c"room-labels");
        if border || has_fill || mask {
            let back = if has_fill {
                rgb(parse_color(fill.to_bytes(), true).unwrap_or(0xffffff))
            } else if !mask {
                u32::MAX
            } else if layer_visible(drawing, c"rooms", false) {
                rgb(room_color(drawing, tag))
            } else {
                PALETTE.get().background
            };
            let corners = footprint_points(anchor, angle, width + 6., height + 3.);
            canvas.path(
                &corners,
                true,
                if border { rgb(0x2b2a26) } else { u32::MAX },
                back,
                1,
            );
        }
        let mut y = -height * 0.5;
        for (line, size) in lines {
            let layer = if line.part == CaptionPart::Dimensions {
                c"room-dims"
            } else {
                c"room-labels"
            };
            let bold = line.part == CaptionPart::Name;
            let h = size * scale;
            let pos = add(anchor, rotate(v(0., y + h * 0.675), angle));
            let ink = rgb(if bold { 2959908 } else { 5985350 });
            owner(canvas, layer);
            canvas.caption(
                pos,
                line.text,
                px(clamp(h * tool_zoom(), 3., 512.)),
                ink,
                angle,
                bold,
                false,
                false,
                6,
            );
            y += h * 1.35;
        }
    }
}

/// # Safety
/// The current editor pass pins its plan, graph, catalog and settings.
/// No other caller may have a native borrow of the schedule cache.
unsafe fn caption_obstacles() -> Draw<'static> {
    let mut d: Draw = Draw {
        selecting: true,
        measuring: true,
        ..Default::default()
    };
    // SAFETY: this pass measures the active floor without publishing
    // any of its hit records or keeping borrows of the schedule cache.
    let source = unsafe { FloorPlan::current(PlanRef::from_raw(plan())) };
    let mut canvas = unsafe { PlanCanvas::bind(&mut d) };
    opening_symbols(&mut canvas, source);
    unsafe { opening_labels(&mut canvas, source) };
    d.selecting = false;
    d.measuring = false;
    d
}

pub(crate) struct RoomLabelMove {
    offset: V,
    size: Option<f64>,
}

impl RoomLabelMove {
    fn read(tag: PlanRef<'_>, delta: V, measure: impl FnOnce() -> Option<(V, f64, f64)>) -> Self {
        let spec = tag.field(c"labelSpec");
        let mut start = spec.xy();
        let mut size = None;
        if !spec.has(c"x") && !spec.has(c"y") {
            if let Some((relative, actual, standard)) = measure() {
                if actual > 0. {
                    start = relative;
                    if actual + 1e-6 < standard && !spec.has(c"size") {
                        size = Some(actual);
                    }
                }
            }
        }
        Self {
            offset: add(start, delta),
            size,
        }
    }

    pub(crate) fn apply(self, mut target: PlanEdit<'_>) {
        let mut dest = target.ensure_object(c"labelSpec");
        if let Some(size) = self.size {
            dest.set_number(c"size", size);
        }
        dest.set_xy(self.offset);
    }
}

/// # Safety
/// The editor keeps the active floor, graph and schedule cache available
/// for an automatic measurement. The returned move owns all its values.
pub(crate) unsafe fn room_label_move(tag: PlanRef<'_>, delta: V) -> RoomLabelMove {
    RoomLabelMove::read(tag, delta, || {
        // SAFETY: room_index compares identities. The source keeps the
        // same floor throughout measurement and has no editable outputs.
        let index = unsafe { room_index(tag.as_ptr().cast_mut()) };
        let source = unsafe { FloorPlan::current(PlanRef::from_raw(plan())) };
        let room = source.room(index)?;
        if room.room.area < 288. {
            return None;
        }
        let obstacles = unsafe { caption_obstacles() };
        let actual = room.row.view();
        let label = room.text(actual);
        let placed = layout_caption(&obstacles, room.ring, &label, actual.field(c"labelSpec"))?;
        let standard = source
            .stored
            .view()
            .settings()
            .field(c"roomLabels")
            .number(c"size", 9.);
        Some((
            sub(placed.anchor, room.room.label),
            label.height * placed.scale,
            standard,
        ))
    })
}

/// # Safety
/// The source tag and active plan are readable, and the destination is
/// writable after measurement. The source and destination may coincide.
#[no_mangle]
pub unsafe extern "C" fn move_room_label(tag: *mut Json, target: *mut Json, delta: V) {
    // SAFETY: no borrowed label contents survive into the write.
    let change = unsafe { room_label_move(PlanRef::from_raw(tag), delta) };
    change.apply(unsafe { PlanEdit::from_raw(target) });
}

/// # Safety
/// The editor owns the active graph, scene and schedule cache until the
/// private hit test finishes. The tag is compared by identity only.
pub(crate) unsafe fn hit_room_label(tag: *mut Json, pos: V) -> bool {
    if tag.is_null() {
        return false;
    }
    // SAFETY: no edits run during this local measurement.
    let (source, index) = unsafe {
        (
            FloorPlan::current(PlanRef::from_raw(plan())),
            room_index(tag),
        )
    };
    let Some(room) = source.room(index) else {
        return false;
    };
    if room.row.view().as_ptr().cast_mut() != tag {
        return false;
    }
    let mut d = unsafe { caption_obstacles() };
    d.test = pos;
    room.draw(&mut unsafe { PlanCanvas::bind(&mut d) }, None);
    d.hit == tag
}

/// # Safety
/// The editor owns the floor, library and schedule cache during the hit test.
#[no_mangle]
pub unsafe extern "C" fn room_label_hit(tag: *mut Json, pos: V) -> bool {
    unsafe { hit_room_label(tag, pos) }
}

fn foundation_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let stored = source.stored;
    let drawing = stored.view();
    let level = source.level();
    let base = stored.field(c"foundation");
    let foundation = base.view();
    let slab = foundation.is(c"type", c"slab");
    let show_footings = layer_visible(drawing, c"footings", false);
    let here = |item: PlanRef<'_>| item.is(c"levelId", level.id());
    if foundation.flag(c"built")
        && base.visible(c"foundation")
        && ((foundation.is(c"type", c"piers") && here(foundation))
            || (slab && first_site_floor(drawing).same_node(level)))
    {
        let layout = footing_layout(source.library, drawing);
        let width = foundation.number(c"footingWidth", 16.);
        let pads = pad_width(foundation);
        let diameter = foundation.number(c"pierDiameter", 12.);
        canvas.own(base, None);
        for ring in &layout.outlines {
            canvas.closed(ring, 0x767f83, u32::MAX, 1);
            if slab && show_footings {
                let mut inner = vec![V::default(); ring.len()];
                if offset_outline(ring, width, &mut inner) {
                    canvas.closed(&inner, 0x879194, u32::MAX, 1);
                }
            }
        }
        if show_footings {
            for [a, b] in layout.bearing {
                let points = footprint_points(
                    mul(add(a, b), 0.5),
                    atan2(b.y - a.y, b.x - a.x),
                    dist(a, b),
                    width,
                );
                canvas.closed(&points, 0x879194, u32::MAX, 1);
            }
        }
        for [a, b] in layout.beams {
            canvas.line(a, b, 0x5b7890, px(clamp(4.5 * tool_zoom(), 1., 256.)));
        }
        for pad in layout.posts {
            let corners = footprint_points(pad, 0., pads, pads);
            canvas.closed(&corners, 0x262a2b, 0xd8e2e7, 1);
            canvas.closed(
                PierOutline::round(pad, diameter).points(),
                0x262a2b,
                0xacb2b5,
                1,
            );
        }
    }
    if show_footings {
        for row in stored.rows(c"walls") {
            let wall = row.view();
            if !here(wall) || !has_wall_footing(drawing, wall) {
                continue;
            }
            let corners = footing_points(drawing, wall, source.faces);
            canvas.own(row, None);
            canvas.closed(&corners, 0x879194, u32::MAX, 1);
        }
    }
    // Fill the solid slabs first so holes always show on top.
    for hole in [false, true] {
        for row in stored.rows(c"slabs") {
            let slab = row.view();
            let pts = slab.field(c"pts");
            if !here(slab)
                || !row.visible(c"slabs")
                || slab.flag(c"hole") != hole
                || pts.count() < 3
            {
                continue;
            }
            canvas.own(row, None);
            let q = outline_points(pts);
            canvas.closed(&q, 0x262a2b, if hole { 0xffffff } else { 0xd6e0e4 }, 1);
            let foot = slab.field(c"footing");
            if !hole && !foot.is_null() && show_footings {
                let mut edge = vec![V::default(); q.len()];
                let offset = foot.num(c"offset");
                if offset_outline(&q, foot.num(c"width") - offset, &mut edge) {
                    canvas.closed(&edge, 0x7a8489, u32::MAX, 1);
                }
                if offset != 0. && offset_outline(&q, -offset, &mut edge) {
                    canvas.closed(&edge, 0x7a8489, u32::MAX, 1);
                }
            }
        }
    }
    for row in stored.rows(c"piers") {
        let pier = row.view();
        if here(pier) && row.visible(c"footings") {
            canvas.own(row, None);
            canvas.closed(PierOutline::read(pier).points(), 0x262a2b, 0xd6e0e4, 1);
        }
    }
    canvas.clear_owner(None);
}

fn arrow_head(canvas: &mut PlanCanvas<'_, '_>, tip: V, dir: V, size: f64, ink: u32) {
    let back = sub(tip, mul(dir, size));
    let off = mul(perp(dir), size * 0.36);
    canvas.closed(&[tip, add(back, off), sub(back, off)], ink, ink, 1);
}

fn upright_angle(dir: V) -> f64 {
    let mut r: f64 = atan2(dir.y, dir.x);
    if r > 3.141592653589793f64 * 0.5f64 {
        r -= 3.141592653589793f64;
    }
    if r < (-3.141592653589793f64) * 0.5f64 {
        r += 3.141592653589793f64;
    }
    return r;
}

fn note_axis_gap(a: FrameLabelBox, b: FrameLabelBox, u: V) -> bool {
    let sa: f64 = fabs(dot(a.axis, u)) * a.half_width + fabs(cross(a.axis, u)) * a.half_height;
    let sb: f64 = fabs(dot(b.axis, u)) * b.half_width + fabs(cross(b.axis, u)) * b.half_height;
    return fabs(dot(sub(a.center, b.center), u)) >= sa + sb;
}

#[no_mangle]
pub extern "C" fn note_overlap(a: FrameLabelBox, b: FrameLabelBox) -> bool {
    return !note_axis_gap(a, b, a.axis)
        && !note_axis_gap(a, b, perp(a.axis))
        && !note_axis_gap(a, b, b.axis)
        && !note_axis_gap(a, b, perp(b.axis));
}

fn note_offset(zoom: f64) -> f64 {
    return 6.0f64 + (round(clamp(5.5f64 * zoom, 10.0f64, 32.0f64)) * 0.65f64) / zoom;
}

fn note_boxes(note: &FrameNote, at: V, zoom: f64) -> [FrameLabelBox; 2] {
    let u = unit(note.u);
    let axis = rotate(v(1., 0.), upright_angle(u));
    let size = round(clamp(5.5 * zoom, 10., 32.)) / zoom;
    [
        FrameLabelBox {
            center: at,
            axis: u,
            half_width: note.length * 0.5,
            half_height: 4.,
            wall: false,
        },
        FrameLabelBox {
            center: sub(at, mul(perp(axis), note_offset(zoom))),
            axis,
            half_width: fixed_cstr(&note.label).count_bytes() as f64 * size * 0.28 + 1.5,
            half_height: size * 0.68 + 1.5,
            wall: false,
        },
    ]
}

fn frame_position(
    note: &FrameNote,
    ring: &[V],
    obstacles: &[FrameLabelBox],
    zoom: f64,
    budget: &mut i32,
) -> (V, [FrameLabelBox; 2]) {
    let axis = unit(note.u);
    let zoom = zoom.max(0.001);
    let mut fallback = None;
    let work = i32::try_from(ring.len())
        .unwrap_or(i32::MAX)
        .saturating_add(1);
    'search: for along in [0., 0.3, -0.3, 0.6, -0.6] {
        for step in [0, 1, -1, 2, -2, 3, -3, 4, -4] {
            if *budget <= 0 {
                break 'search;
            }
            let pos = add(
                note.pos,
                add(
                    mul(axis, along * note.length),
                    mul(perp(axis), f64::from(step * 16)),
                ),
            );
            let [line, label] = note_boxes(note, pos, zoom);
            *budget = budget.saturating_sub(work);
            if !note_inside(line, ring) || !note_inside(label, ring) {
                continue;
            }
            fallback.get_or_insert(pos);
            let mut hit = false;
            for &other in obstacles {
                *budget -= 1;
                if *budget <= 0 {
                    break 'search;
                }
                if note_overlap(other, label) || (!other.wall && note_overlap(other, line)) {
                    hit = true;
                    break;
                }
            }
            if !hit {
                return (pos, [line, label]);
            }
        }
    }
    let pos = fallback.unwrap_or(note.pos);
    (pos, note_boxes(note, pos, zoom))
}

/// # Safety
/// The note and counted arrays must remain readable. Supply a writable
/// budget and two output boxes, separate from the inputs and each other.
#[no_mangle]
pub unsafe extern "C" fn frame_note_position(
    note: *mut FrameNote,
    obstacles: *mut FrameLabelBox,
    count: i32,
    zoom: f64,
    budget: *mut i32,
    boxes: *mut FrameLabelBox,
) -> V {
    if note.is_null() || budget.is_null() || boxes.is_null() {
        return V::default();
    }
    // SAFETY: borrow both arrays for the calculation only. The pair is
    // completely initialized before the caller's output is written.
    unsafe {
        let note = &*note;
        let (pos, pair) = frame_position(
            note,
            raw_slice(note.region, note.points),
            raw_slice(obstacles, count),
            zoom,
            &mut *budget,
        );
        boxes.cast::<[FrameLabelBox; 2]>().write(pair);
        pos
    }
}

fn framing_arrow(canvas: &mut PlanCanvas<'_, '_>, a: V, b: V, label: &CStr, group: i32, ink: u32) {
    let u = unit(sub(b, a));
    let angle = upright_angle(u);
    if group == FRAME_CEILING {
        canvas.dash(a, b, ink);
    } else {
        canvas.line(a, b, ink, 1);
    }
    let size = fmin(dist(a, b) * 0.25, clamp(9. / tool_zoom(), 3., 9.));
    arrow_head(canvas, b, u, size, ink);
    if group != FRAME_ROOF {
        arrow_head(canvas, a, mul(u, -1.), size, ink);
    }
    let font = px(clamp(5.5 * tool_zoom(), 10., 32.));
    let pos = add(
        mul(add(a, b), 0.5),
        rotate(v(0., -note_offset(tool_zoom())), angle),
    );
    canvas.caption(pos, label, font, ink, angle, false, false, true, 6);
}

enum FrameSymbol {
    Reference,
    Direction(std::ffi::CString),
    Line(&'static std::ffi::CStr),
}

impl FrameSymbol {
    fn read(kind: &std::ffi::CStr, line: PlanRef<'_>, defaults: JoistDefaults) -> Self {
        match kind.to_bytes() {
            b"reference-marker" => Self::Reference,
            b"joist-direction" => Self::Direction(defaults.label(line)),
            b"bearing-line" => Self::Line(c"BEARING LINE"),
            b"floor-truss" => Self::Line(c"FLOOR TRUSS"),
            b"roof-truss" => Self::Line(c"ROOF TRUSS"),
            b"girder-truss" => Self::Line(c"GIRDER TRUSS"),
            _ => Self::Line(c"BLOCKING"),
        }
    }
}

fn frame_line_plan(canvas: &mut PlanCanvas<'_, '_>, symbol: FrameSymbol, a: V, b: V, labels: bool) {
    let mut ink = rgb(3108767);
    let title = match symbol {
        FrameSymbol::Reference => {
            let radius = fmax(5., 4. / tool_zoom());
            let q: [V; 18] = std::array::from_fn(|i| {
                add(
                    a,
                    rotate(v(radius, 0.), (i * 2) as f64 * std::f64::consts::PI / 18.),
                )
            });
            canvas.closed(&q, ink, rgb(15068660), 1);
            for axis in [v(1.6 * radius, 0.), v(0., 1.6 * radius)] {
                canvas.line(sub(a, axis), add(a, axis), ink, 1);
            }
            let pos = add(a, v(radius + 9. / tool_zoom(), -radius - 5. / tool_zoom()));
            canvas.label(pos, c"FR", px(clamp(5. * tool_zoom(), 10., 32.)), ink);
            return;
        }
        _ if dist(a, b) < 0.5 => return,
        FrameSymbol::Direction(label) => {
            framing_arrow(
                canvas,
                a,
                b,
                if labels { &label } else { c"" },
                FRAME_FLOOR,
                ink,
            );
            return;
        }
        FrameSymbol::Line(title) => title,
    };
    if title != c"BEARING LINE" {
        ink = rgb(7226144);
    }
    canvas.dash(a, b, ink);
    if labels {
        let angle = upright_angle(sub(b, a));
        let size = px(clamp(5. * tool_zoom(), 10., 32.));
        let pos = add(
            mul(add(a, b), 0.5),
            rotate(v(0., -f64::from(size) / tool_zoom()), angle),
        );
        canvas.caption(pos, title, size, ink, angle, false, false, false, 6);
    }
}

/// Spends one unit of budget per box tested. Wall boxes block arrows only,
/// so they never stop a label. An exhausted budget counts as clear.
fn label_clear(obstacles: &[FrameLabelBox], budget: &mut i32, box_: FrameLabelBox) -> bool {
    for &other in obstacles {
        if *budget <= 0 {
            break;
        }
        *budget -= 1;
        if !other.wall && note_overlap(box_, other) {
            return false;
        }
    }
    true
}

fn note_clear(d: &mut Draw, box_: FrameLabelBox) -> bool {
    let (obstacles, budget) = d.obstacle_budget();
    label_clear(obstacles, budget, box_)
}

fn member_label(canvas: &mut PlanCanvas<'_, '_>, member: BuiltMember<'_>) {
    let m = member.timber;
    let label = fixed_cstr(&m.label);
    let a: V = v(m.a.x, m.a.z);
    let b: V = v(m.b.x, m.b.z);
    let angle: f64 = upright_angle(sub(b, a));
    let axis: V = rotate(v(1.0f64, 0.0f64), angle);
    let mut at0: V = mul(add(a, b), 0.5f64);
    let size: i32 = px(clamp(4.5f64 * tool_zoom(), 9.0f64, 32.0f64));
    let height: f64 = (size as f64) / tool_zoom();
    let mut half: f64 = m.width * 0.5f64;
    if !member.parent.is_null() && member.role == c"header" {
        at0 = closest(
            at0,
            member.parent.field(c"a").xy(),
            member.parent.field(c"b").xy(),
        );
        half = member.parent.num(c"thickness") * 0.5f64;
    }
    let delta: V = mul(perp(axis), half + 1.5f64 + height * 0.65f64);
    let mut box_: FrameLabelBox = FrameLabelBox {
        center: sub(at0, delta),
        axis: axis,
        half_width: (label.to_bytes().len() as f64) * height * 0.28f64 + 1.5f64,
        half_height: height * 0.68f64 + 1.5f64,
        wall: false,
    };
    let mut center: V = box_.center;
    if !canvas.note_clear(box_) {
        box_.center = add(at0, delta);
        if canvas.note_clear(box_) {
            center = box_.center;
        }
    }
    canvas.caption(
        center,
        label,
        size,
        rgb(6044188),
        angle,
        false,
        false,
        true,
        6,
    );
}

fn framing_member(canvas: &mut PlanCanvas<'_, '_>, member: BuiltMember<'_>) {
    let m = member.timber;
    let outline = TimberOutline::project(m);
    let q = outline.points();
    if q.len() < 3 {
        return;
    }
    let header = member.role == c"header";
    let stud = m.group == FRAME_WALL && fabs(m.b.y - m.a.y) > 1. && !m.plumb;
    let ink = rgb(if header || stud {
        7226144
    } else if m.group == FRAME_ROOF {
        9065776
    } else {
        10118452
    });
    if canvas.on_dc() && !canvas.selected() && (header || member.role == c"ceiling-joist") {
        for (a, b) in ring_sides(q) {
            canvas.dash(a, b, ink);
        }
    } else {
        let fill = if canvas.selected() {
            rgb(11784191)
        } else if stud {
            rgb(16052976)
        } else if canvas.on_dc() {
            u32::MAX
        } else {
            ink
        };
        canvas.closed(q, ink, fill, 1);
    }
    if stud && tool_zoom() * m.width > 2.5 {
        if let [a, b, c, d] = q {
            canvas.line(*a, *c, ink, 1);
            canvas.line(*b, *d, ink, 1);
        }
    }
}

fn drawn_members<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    frame: &FrameParts<'_>,
    selected: Option<FrameProxy<'a>>,
    labels: bool,
) {
    let stored = source.stored;
    let plan = stored.view();
    // Member records identify either a retained board or its drawing line.
    // Keep only the identities from these two active lists. Reuse this
    // lookup across all boards generated from the same line.
    let targets: std::collections::HashMap<_, _> = [c"framingMembers", c"framingLines"]
        .into_iter()
        .flat_map(|group| stored.rows(group))
        .filter(|row| !row.view().is_null())
        .map(|row| (row.view().as_ptr(), row))
        .collect();
    let current = selected.and_then(|p| FrameMember::read(plan, p.view()));
    for member in frame.members() {
        let generated = member.source.is_null();
        let live = generated && current.as_ref().is_some_and(|item| member.matches(item));
        if !canvas.on_dc() && ((generated && !live) || member.source.has(c"a")) {
            continue;
        }
        if !member.on_plan() || !member.visible(plan, true) {
            continue;
        }
        if generated {
            canvas.generated_frame(source, selected.filter(|_| live));
        } else if let Some(&row) = targets.get(&member.source.as_ptr()) {
            canvas.own(row, None);
        } else {
            continue;
        }
        framing_member(canvas, member);
    }
    canvas.clear_owner(None);
    if !canvas.on_dc() || !labels {
        return;
    }
    canvas.clear_owner(Some(c"framing-labels"));
    for member in frame.members() {
        let timber = member.timber;
        if timber.label[0] != 0 && timber.span <= 0. && member.on_plan() {
            member_label(canvas, member);
        }
    }
    for roof in [true, false] {
        for (note, ring) in frame.notes() {
            if (note.group == FRAME_ROOF) != roof {
                continue;
            }
            let arm = mul(note.u, note.length * 0.5);
            let pos = canvas.frame_note(note, ring);
            framing_arrow(
                canvas,
                sub(pos, arm),
                add(pos, arm),
                fixed_cstr(&note.label),
                note.group,
                rgb(6044188),
            );
        }
    }
}

fn framing_plan<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    assemble: impl FnOnce() -> (FrameParts<'a>, Option<FrameProxy<'a>>),
) {
    let plan = source.stored.view();
    let labels = layer_visible(plan, c"framing-labels", false);
    let framing = layer_visible(plan, c"framing", false);
    if framing || labels || plan.field(c"framingMembers").count() != 0 {
        let (frame, selected) = assemble();
        drawn_members(canvas, source, &frame, selected, labels);
    }
    let defaults = JoistDefaults::read(plan, source.level_index);
    let level = source.level().id();
    for row in source.stored.rows(c"framingLines") {
        let line = row.view();
        if !line.is(c"levelId", level) || !row.visible(framing_layer_for(line)) {
            continue;
        }
        let symbol = FrameSymbol::read(line.text(c"kind"), line, defaults);
        canvas.own(row, None);
        frame_line_plan(
            canvas,
            symbol,
            line.point(c"a"),
            line.point(c"b"),
            labels || !framing,
        );
    }
    canvas.clear_owner(None);
}

fn cabinet_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, row: StoredRow<'a>, cab: CabinetUnit<'a>) {
    fn circle<const N: usize>(center: V, radius: f64) -> [V; N] {
        std::array::from_fn(|i| {
            add(
                center,
                rotate(
                    v(radius, 0.),
                    2. * std::f64::consts::PI * i as f64 / N as f64,
                ),
            )
        })
    }
    let c = cab.body;
    let fp = cab.outline(false);
    let ink = rgb(0x49433b);
    let fill = if !canvas.on_dc() {
        rgb(0xffffff)
    } else if c.wall {
        u32::MAX
    } else if c.filler {
        rgb(0xd6cbb9)
    } else {
        rgb(0xf3efe7)
    };
    let corners = fp.corners();
    canvas.polygon(corners, ink, fill);
    for ((&a, &b), edge) in corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .zip(fp.edge)
    {
        if edge == CAB_FRONT {
            let off = mul(perp(unit(sub(b, a))), 0.8);
            canvas.line(add(a, off), add(b, off), ink, 1);
        }
    }
    if cab.kind == c"corner" && cab.props.is(c"cornerType", c"lazy-susan") {
        canvas.polygon(
            &circle::<28>(c.center, 0.37 * fmin(c.width, c.depth)),
            rgb(0x998e7d),
            u32::MAX,
        );
    }
    if c.island && c.seat > 0. {
        let y = c.seat - c.depth * 0.5;
        canvas.line(
            cabinet_xy(c, -c.width * 0.5, y),
            cabinet_xy(c, c.width * 0.5, y),
            ink,
            1,
        );
    }
    let layout = cab.basins();
    let bowls = layout.as_slice();
    for &b in bowls {
        let ring = basin_ring(c, b, 0.);
        canvas.polygon(&outline_points(ring.view()), ink, rgb(0xdce2e3));
        if b.show_faucet {
            let tap = cabinet_xy(c, b.faucet.x, b.faucet.y);
            canvas.line(
                tap,
                add(tap, mul(c.d, if c.vanity { 4. } else { 6. })),
                ink,
                2,
            );
        }
        for k in 0..if b.cooktop { 4 } else { 1 } {
            let (dx, dy, radius) = if b.cooktop {
                (
                    (if k & 1 != 0 { 1. } else { -1. }) * b.w * 0.25,
                    (if k & 2 != 0 { 1. } else { -1. }) * b.d * 0.24,
                    b.d * 0.16,
                )
            } else {
                (0., 0., 0.7)
            };
            let center = cabinet_xy(c, b.center.x + dx, b.center.y + dy);
            canvas.polygon(&circle::<18>(center, radius), ink, u32::MAX);
        }
    }
    let doors = cab.props.flag(c"openDoors");
    let drawers = cab.props.flag(c"openDrawers");
    let closed = cab
        .lookup
        .plan
        .settings()
        .field(c"cabinets")
        .flag(c"showClosedFronts");
    if doors || drawers || closed {
        let mut sign = if cross(c.u, c.d) < 0. { -1. } else { 1. };
        if cab.kind == c"wall-corner"
            || cab.kind == c"end"
            || cab.kind == c"corner" && !cab.props.is(c"cornerType", c"blind")
        {
            sign = 1.;
        }
        for face in cab.panels() {
            let (a, b) = (face.a, face.b);
            if closed {
                canvas.line(a, b, ink, 2);
            }
            if doors && face.kind == c"door" {
                let (hinge, far) = if face.left { (a, b) } else { (b, a) };
                let arm = sub(far, hinge);
                let angle = clamp(cab.props.number(c"swingAngle", 90.), 0., 180.)
                    * std::f64::consts::PI
                    / 180.
                    * (if face.left { 1. } else { -1. })
                    * sign;
                let sweep: [V; 17] =
                    std::array::from_fn(|j| add(hinge, rotate(arm, j as f64 * angle / 16.)));
                canvas.line(hinge, sweep[16], ink, 2);
                canvas.polyline(&sweep, rgb(0x817c77), 1);
            }
            if drawers && face.kind == c"drawer" {
                let reach = mul(perp(unit(sub(b, a))), sign * fmax(1., c.depth - 4.) * 0.75);
                canvas.polygon(&[a, b, add(b, reach), add(a, reach)], ink, u32::MAX);
            }
        }
    }
    if row.visible(c"cabinet-labels") && (canvas.sampling() || tool_zoom() * c.width > 22.) {
        canvas.own(row, Some(c"cabinet-labels"));
        let angle = remainder(cab.item.num(c"rotation"), std::f64::consts::PI);
        let at = cabinet_xy(
            c,
            0.,
            if bowls.is_empty() {
                0.
            } else {
                -c.depth * 0.35
            },
        );
        canvas.caption(
            at,
            &cab.label(),
            clamp(3. * tool_zoom(), 9., 22.) as i32,
            ink,
            angle,
            false,
            false,
            false,
            6,
        );
    }
}

fn kitchen_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let drawing = source.stored;
    let kitchen = kitchen_layout(source.surfaces(), source.level());
    let edge = rgb(0x695f51);
    for f in &kitchen.fill {
        let row = drawing.stored(c"objects", f.owner);
        if !row.visible(c"cabinets") {
            continue;
        }
        if canvas.selecting() {
            canvas.clear_owner(None);
        } else {
            canvas.own(row, None);
        }
        canvas.polygon(&f.pts, edge, rgb(0xd6cdbf));
    }
    for t in &kitchen.tops {
        let automatic = !cabinet_spec(source.library, t.owner).is_null();
        let group = if automatic {
            c"objects"
        } else {
            c"countertops"
        };
        let row = drawing.stored(group, t.owner);
        if !row.visible(c"cabinets") {
            continue;
        }
        if automatic {
            canvas.clear_owner(None);
        } else {
            canvas.own(row, None);
        }
        let pts = outline_points(t.outline.view());
        let fill = if !canvas.on_dc() && !automatic {
            rgb(0xfaf6ee)
        } else {
            u32::MAX
        };
        canvas.polygon(&pts, edge, fill);
        for (a, b) in t.drops() {
            canvas.line(a, b, edge, 3);
        }
        let label = t.owner.text(c"label");
        if !automatic && !label.is_empty() {
            let mut bounds = Bounds::default();
            for &pt in &pts {
                grow(&mut bounds, pt);
            }
            canvas.caption(
                mul(add(bounds.lo, bounds.hi), 0.5),
                label,
                12,
                edge,
                0.,
                false,
                false,
                false,
                6,
            );
        }
    }
    for row in drawing.rows(c"countertops") {
        let o = row.view();
        if !o.is(c"levelId", source.level().id()) || !o.flag(c"hole") || !row.visible(c"cabinets") {
            continue;
        }
        canvas.own(row, None);
        canvas.polygon(&outline_points(o.field(c"pts")), edge, rgb(0xffffff));
    }
    for sp in &kitchen.splash {
        let automatic = !cabinet_spec(source.library, sp.owner).is_null();
        let group = if automatic {
            c"objects"
        } else {
            c"backsplashes"
        };
        let row = drawing.stored(group, sp.owner);
        if !row.visible(c"cabinets") {
            continue;
        }
        if automatic {
            canvas.clear_owner(None);
        } else {
            canvas.own(row, None);
        }
        let shift = mul(sp.n, -sp.thickness);
        canvas.polygon(
            &[sp.a, sp.b, add(sp.b, shift), add(sp.a, shift)],
            edge,
            rgb(0xd6d0c4),
        );
    }
}

fn molding_outline(edge: &MoldingEdge, depth: f64) -> [V; 4] {
    let offset = mul(edge.normal, depth);
    [edge.a, edge.b, add(edge.b, offset), add(edge.a, offset)]
}

fn draw_molding_path(canvas: &mut PlanCanvas<'_, '_>, line: PlanRef, depth: f64) {
    let fill = blend_color(PALETTE.get().background, 0x588ab0, 0.28);
    for edge in molding_edges(line) {
        if edge.hidden {
            if canvas.selected() {
                canvas.dash(edge.a, edge.b, PALETTE.get().line);
            }
        } else {
            canvas.closed(&molding_outline(&edge, depth), u32::MAX, fill, 1);
            canvas.line(edge.a, edge.b, 0x2e4f6b, 2);
        }
    }
}

/// Replacement reports locked paths to the caller. Ties go to the last
/// path as they do for a normal pick. The base stroke is already a side
/// of the closed strip and both tolerances are at least one pixel.
pub(crate) fn molding_at(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    prefs: PlanRef<'_>,
    pos: V,
    zoom: f64,
) -> Option<i32> {
    let pick = PlanPick::new(pos, zoom, prefs);
    let mut best = None;
    let mut distance = f64::INFINITY;
    let group = c"moldingPolylines";
    for (i, line) in drawing.field(group).children().enumerate() {
        if !line.is(c"levelId", level.id())
            || !item_visible(drawing, group, line, c"moldings", false)
        {
            continue;
        }
        let depth = trim_depth(library, drawing, line);
        for edge in molding_edges(line).filter(|edge| !edge.hidden) {
            pick.distances(&molding_outline(&edge, depth), true, true, 1, |d| {
                if d <= distance {
                    best = Some(i as i32);
                    distance = d;
                }
            });
        }
    }
    best
}

/// # Safety
/// The editor keeps its active drawing and settings readable. The
/// returned path belongs to that drawing and expires on replacement.
#[no_mangle]
pub unsafe extern "C" fn pick_molding(pos: V) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let editor = app();
    // SAFETY: these editor inputs remain stable through the hit test.
    let (library, drawing, prefs) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.prefs.get()),
        )
    };
    let level = drawing.field(c"levels").at(editor.level.get());
    molding_at(library, drawing, level, prefs, pos, tool_zoom()).map_or(null_mut(), |i| {
        drawing.field(c"moldingPolylines").at(i).as_ptr().cast_mut()
    })
}

fn molding_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let drawing = source.stored.view();
    let floor = source.level().id();
    for row in source.stored.rows(c"moldingPolylines") {
        let line = row.view();
        if line.is(c"levelId", floor) && row.visible(c"moldings") {
            canvas.own(row, None);
            draw_molding_path(canvas, line, trim_depth(source.library, drawing, line));
        }
    }
    if drawing.field(c"cornerTrims").count() == 0 {
        return;
    }
    let graph = CornerGraph::new(drawing, source.faces);
    for row in source.stored.rows(c"cornerTrims") {
        let trim = row.view();
        if !trim.is(c"levelId", floor) || !row.visible(c"corner-trim") {
            continue;
        }
        let Some(points) = graph.outline(drawing, trim) else {
            continue;
        };
        let fill = if trim.is(c"kind", c"quoin") {
            0xadbdc3
        } else {
            0xeef6f8
        };
        canvas.own(row, None);
        canvas.closed(&points, 0x262a2b, fill, 1);
    }
}

fn camera_marker(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    camera: PlanRef<'_>,
    live: bool,
) {
    let section = camera.field(c"section");
    let ink = if live { PALETTE.get().line } else { 0x7e5630 };
    let scale = camera_scale();
    let zoom = tool_zoom();
    let name = camera.text(c"name");
    let show_name = !camera.flag(c"noLabel") && !name.is_empty();
    if !section.is_null() {
        let a = section.point(c"a");
        let b = section.point(c"b");
        let u = unit(sub(b, a));
        let n = mul(perp(u), if section.num(c"look") == -1. { -1. } else { 1. });
        let elevation = camera.is(c"view", c"wall-elevation");
        let mid = mul(add(a, b), 0.5);
        if !elevation || canvas.selected() {
            canvas.dash(a, b, ink);
        }
        let ends = if elevation { [mid, mid] } else { [a, b] };
        let count = if dist(ends[0], ends[1]) < 0.01 { 1 } else { 2 };
        for &q in &ends[..count] {
            let arrow = [
                add(q, mul(n, 17. * scale)),
                add(q, mul(u, 6. * scale)),
                sub(q, mul(u, 6. * scale)),
            ];
            canvas.polygon(&arrow, ink, ink);
            let label = camera.text(c"label");
            if !label.is_empty() {
                let center = sub(q, mul(n, 10. * scale));
                let ring: [V; 24] = std::array::from_fn(|i| {
                    add(
                        center,
                        rotate(v(10. * scale, 0.), i as f64 * std::f64::consts::PI / 12.),
                    )
                });
                canvas.polygon(&ring, ink, 0xffffff);
                canvas.label(center, label, px(clamp(11. * scale * zoom, 7., 25.)), ink);
            }
        }
        if show_name {
            let offset = if elevation { 27. } else { 10. };
            canvas.caption(
                sub(mid, mul(n, offset * scale)),
                name,
                px(clamp(6. * scale * zoom, 9., 24.)),
                ink,
                0.,
                false,
                false,
                true,
                6,
            );
        }
        let depth = section.num(c"backClip");
        if canvas.selected() && depth > 0. {
            let z = mul(n, depth);
            canvas.dash(add(a, z), add(b, z), ink);
            canvas.dash(a, add(a, z), ink);
            canvas.dash(b, add(b, z), ink);
        }
        return;
    }
    let a = camera_plan_point(camera, c"position");
    let b = camera_plan_point(camera, c"target");
    let u = unit(sub(b, a));
    let fov = camera.number(c"fov", 55.);
    let focal = clamp(fov, 5., 140.) * std::f64::consts::PI / 360.;
    let reach = fmin(dist(a, b), scale * 45.);
    let fan = [
        add(a, mul(rotate(u, focal), reach)),
        a,
        add(a, mul(rotate(u, -focal), reach)),
    ];
    canvas.polyline(&fan, ink, 1);
    let body = footprint_points(a, atan2(u.y, u.x), 14. * scale, 10. * scale);
    canvas.polygon(&body, ink, ink);
    canvas.dash(a, b, ink);
    if show_name {
        canvas.label(add(a, v(0., -16. * scale)), name, 12, ink);
    }
    if canvas.selected() && !live && !app().printing.get() {
        let height = plan_length_text(drawing, camera.num(c"eyeHeight"));
        let label = CString::new(format!("Eye {height}   FOV {fov:.0}°")).unwrap();
        let label = bounded_label(&[&label], 127);
        canvas.caption(
            add(b, v(0., 17. / fmax(0.02, zoom))),
            &label,
            11,
            PALETTE.get().line,
            0.,
            true,
            false,
            true,
            6,
        );
    }
}

fn walker_marker(canvas: &mut PlanCanvas<'_, '_>, q: V, yaw: f64, zoom: f64) {
    let ink = 0x2f55e0;
    let u = rotate(v(0., -1. / zoom), -yaw);
    let n = perp(u);
    let tips = [
        add(q, mul(u, 10.)),
        add(q, mul(sub(n, u), 6.)),
        sub(q, mul(add(u, n), 6.)),
    ];
    let mut sector = [q; 26];
    for (point, angle) in sector[1..].iter_mut().zip(-12..=12) {
        *point = add(q, mul(rotate(u, f64::from(angle) / 24.), 60.));
    }
    canvas.polygon(
        &sector,
        u32::MAX,
        blend_color(PALETTE.get().background, ink, 0.18),
    );
    canvas.polygon(&tips, ink, ink);
}

fn camera_plan<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    tool: PlanRef<'_>,
    panel: impl FnOnce() -> Option<std::rc::Rc<json::Owned>>,
    capture: impl FnOnce() -> json::Owned,
) {
    let editor = app();
    let drawing = source.stored.view();
    let floor = source.level();
    for row in source.stored.rows(c"cameras") {
        let camera = row.view();
        if !camera_on_level(camera, floor) {
            continue;
        }
        let section = camera.has(c"section");
        if !section
            && (!camera.is(c"view", c"camera")
                || editor.printing.get()
                || camera.is(c"kind", c"orthographic"))
        {
            continue;
        }
        let layer = if section {
            c"section-markers"
        } else {
            c"cameras"
        };
        if row.visible(layer) {
            canvas.own(row, None);
            camera_marker(canvas, drawing, camera, false);
        }
    }
    for row in source.stored.rows(c"walkPaths") {
        let path = row.view();
        if path.is(c"levelId", floor.id()) && row.visible(c"walk-paths") {
            canvas.own(row, None);
            draw_walk(canvas, drawing, path, false, tool);
        }
    }
    canvas.clear_owner(None);
    if canvas.fitting() || !canvas.on_dc() || editor.printing.get() {
        return;
    }
    if let Some(frame) = panel() {
        if frame.view().is(c"levelId", floor.id()) {
            camera_marker(canvas, drawing, frame.view(), true);
        }
    }
    if !editor.tiled.get() || editor.lens.get().is_null() {
        return;
    }
    let _mode = (editor.view.get() == PLAN_VIEW)
        .then(|| TemporaryCell::new(&editor.view, editor.tiled_view.get()));
    if walker_view() {
        walker_marker(canvas, editor.target.get(), editor.yaw.get(), tool_zoom());
    } else if drawing
        .settings()
        .field(c"cameraDefaults")
        .option(c"alwaysShowActive", true)
    {
        let camera = capture();
        if camera.view().is(c"view", c"camera") || camera.view().has(c"section") {
            camera_marker(canvas, drawing, camera.view(), true);
        }
    }
}

fn sun_label(sun: PlanRef<'_>, metric: bool) -> CString {
    let minutes = sun.num(c"minutes") as i32;
    let hour = minutes / 60;
    let (display, suffix) = if metric {
        (hour, "")
    } else {
        ((hour + 11) % 12 + 1, if hour < 12 { " AM" } else { " PM" })
    };
    let time = format!("  {display}:{:02}{suffix}", minutes % 60);
    // Preserve the native caption's 95-byte payload including both spaces.
    let bytes = sun
        .text(c"date")
        .to_bytes()
        .iter()
        .chain(time.as_bytes())
        .take(95)
        .copied()
        .collect::<Vec<_>>();
    CString::new(bytes).unwrap_or_default()
}

fn sun_marker(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, sun: PlanRef<'_>) {
    use std::f64::consts::PI;
    let settings = drawing.settings();
    let angle = solar_position(settings, sun);
    let a = sun.point(c"at");
    let rad = (settings.num(c"northAngle") + angle.x) * PI / 180.;
    let len = sun.num(c"length");
    let zoom = fmax(0.01, tool_zoom());
    let size = fmax(4., fmin(len * 0.22, 14. / zoom));
    let radius = size * 0.38;
    let u = v(sin(rad), -cos(rad));
    let head = add(a, mul(u, len));
    let foot = sub(head, mul(u, size));
    let center = add(head, mul(u, radius * 2.4));
    let side = mul(perp(u), size * 0.45);
    let ink = rgb(parse_color(sun.text(c"lineColor").to_bytes(), true).unwrap_or(13073674));
    if angle.y <= 0. {
        canvas.dash(a, foot, ink);
    } else {
        canvas.line(a, foot, ink, 2);
    }
    let tip = [head, add(foot, side), sub(foot, side)];
    canvas.closed(&tip, ink, ink, 1);
    canvas.disk(a, size * 0.12, ink, ink, 1);
    let fill = if angle.y > 0. { 0x42c5f5 } else { 0xffffff };
    canvas.disk(center, radius, ink, fill, 1);
    for k in 0..8 {
        let dir = rotate(v(radius, 0.), f64::from(k) * PI / 4.);
        canvas.line(
            add(center, mul(dir, 1.35)),
            add(center, mul(dir, 1.9)),
            ink,
            1,
        );
    }
    if sun.flag(c"showDate") {
        let label = sun_label(sun, plan_units(drawing) >= MM);
        let font = px(clamp(8. * sqrt(zoom), 9., 96.));
        let mut at = add(center, mul(u, radius * 2.4));
        if fabs(u.x) > 0.35 {
            at.x += copysign(
                (label.count_bytes() * font as usize) as f64 * 0.27 / zoom,
                u.x,
            );
        }
        if fabs(u.y) > 0.35 {
            at.y += copysign(f64::from(font) * 0.65 / zoom, u.y);
        }
        canvas.label(at, &label, font, ink);
    }
}

fn sun_shadow(canvas: &mut PlanCanvas<'_, '_>, sun: PlanRef<'_>, outlines: PlanRef<'_>) {
    canvas.mark_hatch();
    let shade = rgb(parse_color(sun.text(c"fillColor").to_bytes(), true).unwrap_or(7042694));
    let [red, green, blue, _] = shade.to_le_bytes();
    let fill = u32::from_le_bytes([224 + red / 9, 224 + green / 9, 224 + blue / 9, 0]);
    for ring in outlines
        .children()
        .filter(|r| (3..=65536).contains(&r.count()))
    {
        let q = outline_points(ring);
        canvas.closed(&q, shade, fill, 1);
        canvas.shadow_hatch(&q, shade);
    }
}

enum SunPass {
    Shadows,
    Markers,
}

fn solar_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>, pass: SunPass) {
    let level = source.level().id();
    for row in source
        .stored
        .rows(c"sunAngles")
        .filter(|r| r.view().is(c"levelId", level))
    {
        let sun = row.view();
        match pass {
            SunPass::Shadows => {
                let outlines = source.stored.member(c"sunShadows", sun.id());
                if outlines.view().count() == 0 || !outlines.visible(c"sun-angles") {
                    continue;
                }
                canvas.own(outlines, None);
                sun_shadow(canvas, sun, outlines.view());
            }
            SunPass::Markers if row.visible(c"sun-angles") => {
                canvas.own(row, None);
                sun_marker(canvas, source.stored.view(), sun);
            }
            SunPass::Markers => {}
        }
    }
    canvas.clear_owner(None);
}

#[test]
fn sun_labels_keep_the_clock_format_and_native_length() {
    let mut sun = json::Owned::empty_object();
    sun.edit().set_text(c"date", c"2001-06-15");
    sun.edit().set_number(c"minutes", 3.);
    assert_eq!(
        sun_label(sun.view(), false).as_c_str(),
        c"2001-06-15  12:03 AM"
    );
    sun.edit().set_number(c"minutes", 781.);
    assert_eq!(
        sun_label(sun.view(), false).as_c_str(),
        c"2001-06-15  1:01 PM"
    );
    assert_eq!(sun_label(sun.view(), true).as_c_str(), c"2001-06-15  13:01");
    sun.edit()
        .set_text(c"date", &CString::new(vec![b'x'; 140]).unwrap());
    assert_eq!(sun_label(sun.view(), true).count_bytes(), 95);
}

fn window_abbr(library: PlanRef<'_>, item: PlanRef<'_>) -> &'static std::ffi::CStr {
    if !item.is(c"kind", c"window") {
        return c"";
    }
    let parts = item.field(c"mulled").field(c"components");
    let family = |o| catalog_definition(library, o).text(c"family");
    let key = if parts.count() > 1 {
        let first = family(parts.at(0));
        if !parts.children().all(|part| family(part) == first) {
            return c"";
        }
        first
    } else {
        family(item)
    };
    match key.to_bytes() {
        b"win-fixed" => c"FX",
        b"shaped" => c"FX",
        b"single-hung" => c"SH",
        b"double-hung" => c"DH",
        b"casement" => c"CS",
        b"awning" => c"AW",
        b"hopper" => c"HP",
        b"win-sliding" => c"SL",
        b"bay" => c"BAY",
        b"box" => c"BOX",
        b"bow" => c"BOW",
        b"garden" => c"GDN",
        b"pass-through" => c"PT",
        b"niche" => c"NICHE",
        _ => c"",
    }
}

fn opening_title(library: PlanRef<'_>, item: PlanRef<'_>, unit: i32) -> std::ffi::CString {
    let custom = item.text(c"labelText");
    if !custom.is_empty() {
        return custom.into();
    }
    let code = opening_size_text(item, unit);
    let abbr = window_abbr(library, item);
    if abbr.is_empty() {
        code
    } else {
        bounded_label(&[&code, c" ", abbr], 159)
    }
}

const OPENING_INK: u32 = 0x262a2b;

fn opening_angle(axis: V) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    let angle = atan2(axis.y, axis.x);
    if angle >= FRAC_PI_2 - 1e-6 {
        angle - PI
    } else if angle < -FRAC_PI_2 - 1e-6 {
        angle + PI
    } else {
        angle
    }
}

fn opening_callout(canvas: &mut PlanCanvas<'_, '_>, item: PlanRef<'_>, pos: V, marks: PlanRef<'_>) {
    let text = marks.text(item.id());
    if text.is_empty() {
        return;
    }
    let radius = 6.5_f64.max(2.4 + text.to_bytes().len() as f64 * 2.1);
    canvas.obstacle(FrameLabelBox {
        center: pos,
        axis: v(1., 0.),
        half_width: radius + 1.,
        half_height: radius + 1.,
        wall: false,
    });
    let sides = if item.is(c"kind", c"window") { 6 } else { 32 };
    let mut ring = [V::default(); 32];
    let outline = &mut ring[..sides];
    for (i, vertex) in outline.iter_mut().enumerate() {
        let angle = std::f64::consts::TAU * i as f64 / sides as f64;
        *vertex = add(pos, mul(v(cos(angle), sin(angle)), radius));
    }
    canvas.closed(outline, OPENING_INK, 0xffffff, 1);
    canvas.caption(
        pos,
        text,
        px(clamp(4.6 * tool_zoom(), 3., 512.)),
        OPENING_INK,
        0.,
        true,
        false,
        false,
        6,
    );
}

#[derive(Clone, Copy)]
struct FloorPlan<'a> {
    stored: StoredPlan<'a>,
    library: PlanRef<'a>,
    faces: FaceView<'a>,
    level_index: i32,
}

impl<'a> FloorPlan<'a> {
    /// # Safety
    /// The supplied drawing, room graph and scene catalog are the active,
    /// read-only sources for this entire plan pass on the editor thread.
    unsafe fn current(drawing: PlanRef<'a>) -> Self {
        let (library, faces) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        Self {
            // SAFETY: even while previewing a draft, this is the active
            // drawing. Only its persistent rows can be used as targets.
            stored: unsafe { StoredPlan::active(drawing) },
            library,
            faces,
            level_index: app().level.get(),
        }
    }

    fn level(self) -> PlanRef<'a> {
        self.stored.view().field(c"levels").at(self.level_index)
    }

    fn surfaces(self) -> SurfaceLookup<'a> {
        SurfaceLookup {
            plan: self.stored.view(),
            library: self.library,
            loaded: self.library,
        }
    }

    fn items(self) -> impl Iterator<Item = (StoredRow<'a>, PlanRef<'a>)> {
        let walls = self.stored.view().field(c"walls");
        let level = self.level().id();
        self.stored.rows(c"openings").filter_map(move |row| {
            let wall = walls.find_id(row.view().text(c"wallId"));
            (!wall.is_null() && wall.is(c"levelId", level)).then_some((row, wall))
        })
    }

    fn facing(self, wall: PlanRef<'_>, item: PlanRef<'_>) -> OpeningSides {
        plan_opening_sides(self.library, self.stored.view(), self.faces, wall, item)
    }

    fn code(self, canvas: &mut PlanCanvas<'_, '_>, item: PlanRef<'_>, pos: V, axis: V, size: f64) {
        let code = opening_title(self.library, item, plan_units(self.stored.view()));
        canvas.obstacle(FrameLabelBox {
            center: pos,
            axis,
            half_width: paper_width(&code, false, false) * size * 0.53 + 1.5,
            half_height: size * 0.67 + 1.5,
            wall: false,
        });
        canvas.caption(
            pos,
            &code,
            px(clamp(size * tool_zoom(), 3., 512.)),
            OPENING_INK,
            opening_angle(axis),
            false,
            false,
            true,
            6,
        );
    }

    fn marks<'b>(self, mut cache: PlanEdit<'b>, sum: bool) -> PlanRef<'b> {
        if cache.view().field(c"marks").is_null() || cache.view().flag(c"sum") != sum {
            cache.replace(
                c"marks",
                opening_mark_table(self.library, self.stored.view(), sum),
            );
            cache.set_flag(c"sum", sum);
        }
        cache.into_view().field(c"marks")
    }

    fn label(self, row: StoredRow<'a>, wall: PlanRef<'a>) -> Option<OpeningLabel<'a>> {
        let item = row.view();
        let layer = opening_label_key(self.library, item);
        if !row.visible(layer) {
            return None;
        }
        let spec = catalog_definition(self.library, item);
        let window = item.is(c"kind", c"window");
        let group = if window { c"window" } else { c"door" };
        let style = self
            .stored
            .view()
            .settings()
            .field(c"scheduleLabels")
            .field(group);
        let projects = matches!(spec.text(c"family").to_bytes(), b"bay" | b"bow" | b"box");
        let details = (projects || spec.is(c"family", c"garden"))
            .then(|| resolved_opening(self.stored.view().settings(), spec, item));
        if projects
            && details
                .as_ref()
                .is_some_and(|o| o.view().is(c"bayLabel", c"none"))
        {
            return None;
        }
        Some(OpeningLabel {
            source: self,
            row,
            wall,
            layer,
            spec,
            window,
            details,
            label: !style.is(c"format", c"callout"),
            callout: !style.is(c"format", c"label"),
        })
    }
}

struct OpeningLabel<'a> {
    source: FloorPlan<'a>,
    row: StoredRow<'a>,
    wall: PlanRef<'a>,
    layer: &'static CStr,
    spec: PlanRef<'a>,
    window: bool,
    details: Option<json::Owned>,
    label: bool,
    callout: bool,
}

impl<'a> OpeningLabel<'a> {
    fn draw(&self, canvas: &mut PlanCanvas<'a, '_>, marks: PlanRef<'_>) {
        canvas.own(self.row, Some(self.layer));
        let item = self.row.view();
        let center = self.wall.along(item.num(c"offset"));
        let axis = unit(self.wall.direction());
        let normal = perp(axis);
        let exterior = f64::from(self.source.facing(self.wall, item).direction);
        let half = self.wall.num(c"thickness") * 0.5;
        let resolved = self
            .details
            .as_ref()
            .map(json::Owned::view)
            .unwrap_or_default();
        let parts = projected_windows(self.spec, item, resolved);
        if let Some(parts) = parts.filter(|rows| rows.view().count() != 0) {
            let n = mul(normal, exterior);
            for part in parts.view().children() {
                let a = part.point(c"a");
                let b = part.point(c"b");
                let mid = mul(add(a, b), 0.5);
                let u = unit(sub(b, a));
                let dir = add(mul(axis, u.x), mul(n, u.y));
                let out = mul(perp(dir), exterior);
                let at = add(center, add(mul(axis, mid.x), mul(n, half + mid.y)));
                if self.label {
                    self.source
                        .code(canvas, part, add(at, mul(out, 9.)), dir, 5.);
                }
                if self.callout {
                    let space = if self.label { 21. } else { 9. };
                    opening_callout(canvas, part, add(at, mul(out, space)), marks);
                }
            }
            return;
        }
        let side =
            if self.window || item.is(c"kind", c"opening") || self.spec.is(c"family", c"garage") {
                -exterior
            } else if item.flag(c"swingRight") {
                1.
            } else {
                -1.
            };
        if self.label {
            self.source.code(
                canvas,
                item,
                add(center, mul(normal, side * (half + 8.))),
                axis,
                5.5,
            );
        }
        if self.callout {
            let extra = if self.details.is_some() {
                resolved.num(c"bayDepth") + 4.
            } else {
                0.
            };
            let distance = if self.window {
                exterior * (half + 12. + extra)
            } else {
                side * (half + if self.label { 23. } else { 10. })
            };
            opening_callout(canvas, item, add(center, mul(normal, distance)), marks);
        }
    }
}

/// # Safety
/// The editor owns the schedule cache and preferences during this pass.
/// No native code may retain a borrow of its table or marks.
unsafe fn opening_labels<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let sum = sum_openings(unsafe { PlanRef::from_raw(app().prefs.get()) });
    canvas.opening_obstacles(OpeningPass::Labels, |canvas| {
        let mut labels = source
            .items()
            .filter_map(|(row, wall)| source.label(row, wall))
            .peekable();
        if labels.peek().is_none() {
            return;
        }
        let paint = |cache: PlanEdit<'_>| {
            let mut available = Some(cache);
            let mut marks = PlanRef::empty();
            for label in labels {
                if label.callout {
                    if let Some(cache) = available.take() {
                        marks = source.marks(cache, sum);
                    }
                }
                label.draw(canvas, marks);
            }
        };
        // SAFETY: the private cache is returned after the last label. The
        // pass keeps only stored opening identities, never a mark or a draft.
        unsafe { with_drawing_cache(paint) };
    });
}

/// # Safety
/// This editor pass has exclusive access to the schedule cache while rendering.
unsafe fn plan_tables<'a>(canvas: &mut PlanCanvas<'a, '_>, stored: StoredPlan<'a>, floor: &CStr) {
    for row in stored.rows(c"planSchedules") {
        let item = row.view();
        if !item.is(c"levelId", floor) || !row.visible(c"schedules") {
            continue;
        }
        canvas.own(row, None);
        // SAFETY: the table is privately held until the draw callback returns.
        unsafe { render_plan_schedule(stored.view(), item, |table| canvas.schedule(table)) };
    }
}

fn scan_wall_layer(q: &[V; 4], dir: V, spacing: f64, mut line: impl FnMut([V; 2])) {
    let axis = perp(dir);
    let (mut lo, mut hi) = axis_extent(q, axis);
    let editor = app();
    let width = f64::from(editor.width.get());
    let height = f64::from(editor.height.get());
    if !editor.printing.get() && width > 0. && height > 0. {
        let mid = world(v(width * 0.5, height * 0.5));
        let extent =
            (fabs(axis.x) * width + fabs(axis.y) * height) * 0.5 / fmax(0.0001, editor.zoom.get());
        lo = fmax(lo, dot(mid, axis) - extent - 1.);
        hi = fmin(hi, dot(mid, axis) + extent + 1.);
    }
    let spacing = fmax(
        spacing,
        fmax(3. / fmax(0.0001, tool_zoom()), (hi - lo) / 4096.),
    );
    let mut t = ceil(lo / spacing) * spacing;
    for _ in 0..=4096 {
        if !(t < hi) {
            break;
        }
        let c = mul(axis, t);
        scan_intervals(q, dir, axis, t, |span| {
            line([add(c, mul(dir, span.lo)), add(c, mul(dir, span.hi))]);
        });
        t += spacing;
    }
}

fn region_linework(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    wall: PlanRef<'_>,
    region: PlanRef<'_>,
    ink: u32,
) {
    let spans = region_on_wall(drawing.field(c"walls"), wall, region);
    let shift = mul(
        perp(unit(wall.direction())),
        f64::from(region_side(region)) * (wall.num(c"thickness") * 0.5 + 1. / tool_zoom()),
    );
    for span in spans {
        canvas.line(
            add(wall.along(span.lo), shift),
            add(wall.along(span.hi), shift),
            ink,
            3,
        );
    }
}

fn preview_region_move(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    selected: PlanRef<'_>,
    start: V,
    end: V,
) {
    let wall = drawing.field(c"walls").find_id(selected.text(c"wallId"));
    if wall.is_null() {
        return;
    }
    let Some(change) = ItemShift::resolve(drawing, selected, sub(end, start), 0, end) else {
        return;
    };
    let Some(mut draft) = selected.duplicate() else {
        return;
    };
    if change.apply(draft.edit()) {
        region_linework(canvas, drawing, wall, draft.view(), PALETTE.get().line);
    }
}

struct WallPaint<'a> {
    source: FloorPlan<'a>,
    solid: bool,
    layers: bool,
    hatch: bool,
    framing: bool,
}

impl<'a> WallPaint<'a> {
    const INK: u32 = 0x262a2b;

    fn strip(
        &self,
        canvas: &mut PlanCanvas<'a, '_>,
        q: &[V; 4],
        axis: V,
        layer: Option<PlanRef<'_>>,
        line: bool,
    ) {
        let Some(layer) = layer.filter(|l| !l.is_null()) else {
            if line {
                canvas.dash(q[0], q[1], rgb(7892313));
            }
            return;
        };
        let material = layer.text(c"material");
        if self.solid {
            let finish = material_named(self.source.library, self.source.stored.view(), material);
            canvas.fill_layer(q, rgb(base_color(finish, 14868438)));
        }
        if !layer.is(c"role", c"air") {
            let hatch = layer_hatching(material);
            if hatch != 0. {
                let angle = std::f64::consts::FRAC_PI_4;
                canvas.layer_pattern(
                    q,
                    rotate(axis, if hatch < 0. { angle } else { -angle }),
                    fabs(hatch),
                );
                if hatch == 3. {
                    canvas.layer_pattern(q, rotate(axis, angle), 3.);
                }
            }
        }
        if line {
            canvas.line(q[0], q[1], rgb(6512730), 1);
        }
    }

    fn faces(
        &self,
        canvas: &mut PlanCanvas<'a, '_>,
        row: StoredRow<'a>,
        neighbors: WallSet<'_>,
        q: &[V; 4],
    ) {
        let wall = row.view();
        let drawing = self.source.stored.view();
        let axis = unit(wall.direction());
        canvas.clear_owner(Some(c"wall-layers"));
        canvas.geometry_owner(row);
        let spacing = 1.4 / fmax(0.001, tool_zoom());
        let upper = wall.num(c"thickness") >= spacing * 2.;
        for (section, show) in [(WALL_UPPER, upper), (WALL_LOWER, wall.has(c"pony"))] {
            if show {
                layer_strips(
                    drawing,
                    neighbors,
                    wall,
                    section,
                    spacing,
                    |strip, layer, line| self.strip(canvas, &strip, axis, layer, line),
                );
            }
        }
        canvas.own(row, Some(c"walls"));
        if self.solid && upper {
            canvas.closed(q, Self::INK, u32::MAX, 1);
        }
    }

    fn body(
        &self,
        canvas: &mut PlanCanvas<'a, '_>,
        row: StoredRow<'a>,
        neighbors: WallSet<'_>,
        frame: bool,
    ) {
        let wall = row.view();
        let drawing = self.source.stored.view();
        let (a, b) = (wall.point(c"a"), wall.point(c"b"));
        let q = if canvas.on_dc() {
            neighbors.outline(wall)
        } else {
            let dir = wall.direction();
            footprint_points(
                mul(add(a, b), 0.5),
                atan2(dir.y, dir.x),
                length(dir),
                wall.num(c"thickness"),
            )
        };
        if frame {
            canvas.closed(&q, u32::MAX, rgb(16052976), 1);
            frame_segments(drawing, neighbors, wall, &q, |a, b| {
                canvas.line(a, b, rgb(3881526), 1)
            });
            if wall.flag(c"bearing") {
                canvas.with_dash(3, |c| c.line(a, b, rgb(7226144), 1));
            }
            return;
        }
        canvas.closed(
            &q,
            Self::INK,
            if self.solid { 0x717678 } else { 0xffffff },
            1,
        );
        if self.framing && wall.flag(c"bearing") {
            canvas.dash(a, b, rgb(7226144));
        }
        if self.layers && !canvas.selected() {
            self.faces(canvas, row, neighbors, &q);
        }
        let hatch = wall.text(c"hatch");
        if self.hatch && !hatch.is_empty() {
            let pattern = match hatch.to_bytes() {
                b"cross" => 5,
                b"dense" => 4,
                _ => 3,
            };
            canvas.clear_owner(Some(c"wall-hatching"));
            canvas.hatch_polygon(&q, pattern, Self::INK);
            canvas.own(row, Some(c"walls"));
        }
    }

    fn draw(&self, canvas: &mut PlanCanvas<'a, '_>, index: &mut WallSearch<'_>) {
        let source = self.source;
        let drawing = source.stored.view();
        let level = source.level();
        let basement = level.is(c"kind", c"basement");
        for row in source.stored.rows(c"walls") {
            let wall = row.view();
            if !wall.is(c"levelId", level.id()) {
                continue;
            }
            let (a, b) = (wall.point(c"a"), wall.point(c"b"));
            let dir = wall.direction();
            if canvas.collecting_obstacles() && length(dir) > 0.01 {
                canvas.obstacle(FrameLabelBox {
                    center: mul(add(a, b), 0.5),
                    axis: unit(dir),
                    half_width: length(dir) * 0.5,
                    half_height: wall.num(c"thickness") * 0.5,
                    wall: true,
                });
            }
            let kind = wall.text(c"kind");
            if kind == c"deck-railing" {
                if row.visible(c"decks") {
                    canvas.own(row, None);
                    let deck = deck_rails(source.library, drawing, wall, Some(source.faces));
                    deck_plan(canvas, drawing, &deck);
                }
                continue;
            }
            let layer = if kind == c"slab-footing" {
                c"foundation"
            } else {
                c"walls"
            };
            let show_frame = self.framing && has_wall_frame(drawing, wall);
            if !show_frame && !row.visible(layer) {
                continue;
            }
            canvas.own(row, Some(layer));
            if canvas.centerlines() {
                canvas.line(a, b, Self::INK, 1);
                continue;
            }
            let neighbors = index.nearby(wall);
            match kind.to_bytes() {
                b"slab-footing" => {
                    let q = neighbors.outline(wall);
                    if basement {
                        canvas.closed(&q, rgb(5591627), rgb(14999766), 1);
                        if canvas.on_dc() {
                            canvas.layer_pattern(
                                &q,
                                rotate(unit(dir), -std::f64::consts::FRAC_PI_4),
                                4.,
                            );
                        }
                    } else {
                        canvas.with_dash(1, |c| c.closed(&q, rgb(5591627), rgb(15790060), 1));
                    }
                }
                b"railing" => {
                    let mut rails = Rails::default();
                    rails.wall(drawing, wall);
                    plan_rails(canvas, drawing, &rails, false);
                }
                b"divider" => canvas.line(a, b, 0xb69468, 1),
                _ => self.body(canvas, row, neighbors, show_frame),
            }
        }
        let lookup = source.surfaces();
        for row in source.stored.rows(c"wallRegions") {
            let region = row.view();
            let wall = index.walls().find_id(region.text(c"wallId"));
            if wall.is_null() || !wall.is(c"levelId", level.id()) || !row.visible(c"wall-regions") {
                continue;
            }
            canvas.own(row, None);
            let name = lookup.override_for(region, c"face");
            let finish = material_named(
                source.library,
                drawing,
                if name.is_empty() {
                    c"stone-ledgestone"
                } else {
                    name
                },
            );
            region_linework(
                canvas,
                drawing,
                wall,
                region,
                rgb(base_color(finish, 11377024)),
            );
        }
    }
}

fn reference_walls(
    d: &mut PlanCanvas<'_, '_>,
    index: &mut WallSearch<'_>,
    level: PlanRef<'_>,
    ink: u32,
) {
    if level.is_null() {
        return;
    }
    for w in index
        .walls()
        .children()
        .filter(|w| w.is(c"levelId", level.id()))
    {
        if w.is(c"kind", c"divider") {
            d.with_dash(1, |d| d.line(w.point(c"a"), w.point(c"b"), ink, 1));
        } else {
            let q = index.nearby(w).outline(w);
            if matches!(w.text(c"kind").to_bytes(), b"railing" | b"deck-railing") {
                d.line(q[0], q[1], ink, 1);
                d.line(q[3], q[2], ink, 1);
            } else {
                d.path(&q, true, ink, u32::MAX, 1);
            }
        }
    }
}

fn walls_and_openings<'a>(
    canvas: &mut PlanCanvas<'a, '_>,
    source: FloorPlan<'a>,
    desktop: PlanRef<'_>,
    prefs: PlanRef<'_>,
    options: PlanRef<'_>,
) {
    let editor = app();
    let drawing = source.stored.view();
    let wall_list = drawing.field(c"walls");
    let mut index = if canvas.on_dc() {
        WallSearch::new(wall_list)
    } else {
        WallSearch::direct(wall_list)
    };
    if canvas.on_dc()
        && !editor.printing.get()
        && !canvas.fitting()
        && (editor.ghost.get() || editor.above.get())
        && layer_visible(drawing, c"walls-ghost", false)
    {
        let (reference, higher) = reference_levels(drawing, &editor);
        canvas.overlay(|overlay| {
            reference_walls(overlay, &mut index, reference, PALETTE.get().reference);
            if !higher.same_node(reference) {
                reference_walls(
                    overlay,
                    &mut index,
                    higher,
                    blend_color(PALETTE.get().background, PALETTE.get().extension, 0.55),
                );
            }
        });
    }
    plan_details(canvas, source, desktop, options);
    let show = |layer: &CStr| canvas.on_dc() && layer_visible(drawing, layer, false);
    let paint = WallPaint {
        source,
        solid: prefs.is(c"wallFill", c"solid"),
        layers: show(c"wall-layers"),
        hatch: show(c"wall-hatching"),
        framing: show(c"framing"),
    };
    paint.draw(canvas, &mut index);
    opening_symbols(canvas, source);
    header_lines(canvas, source);
}

fn chimney_plan<'a>(canvas: &mut PlanCanvas<'a, '_>, source: FloorPlan<'a>) {
    let level = source.level();
    let elevation = level.num(c"elevation");
    let plan = source.stored.view();
    let lib = source.library;
    for row in source.stored.rows(c"objects") {
        let item = row.view();
        if catalog_definition(lib, item)
            .field(c"fx")
            .field(c"chimney")
            .is_null()
            || !row.visible(c"fireplaces")
        {
            continue;
        }
        let Some(stack) = chimney_shape(lib, plan, item) else {
            continue;
        };
        if item.is(c"levelId", level.id()) {
            if !stack.exterior {
                continue;
            }
            canvas.own(row, None);
        } else if stack.base < elevation - 0.5 && stack.top > elevation + 0.5 {
            canvas.clear_owner(None);
        } else {
            continue;
        }
        let edge = 0x262a2b;
        canvas.closed(stack.outline(), edge, 0xc3ccd5, 1);
        if let [a, b, c, d] = stack.outline() {
            canvas.line(*a, *c, edge, 1);
            canvas.line(*b, *d, edge, 1);
        }
    }
}

/// Automatic object labels. They follow their objects and cannot be picked.
fn object_labels(canvas: &mut PlanCanvas<'_, '_>, source: FloorPlan<'_>) {
    let drawing = source.stored.view();
    let output = canvas.exporting() || app().printing.get();
    // Fitting a view or tracing a selection reads the objects themselves.
    if canvas.fitting() {
        return;
    }
    if !(canvas.on_dc() || canvas.exporting()) || !view_labels::shows_plan_labels(drawing) {
        return;
    }
    let least = view_labels::LEAST_PIXELS / fmax(1e-9, tool_zoom());
    if !output && view_labels::plan_label_size(drawing) < least {
        return;
    }
    let labels = view_labels::plan_labels(drawing, source.level(), canvas.obstacles());
    let ink = rgb(0x2b2a26);
    // Light text needs a dark box over the pale fill of a room.
    // All boxes go first, so that none covers the text of another line.
    let boxed = PALETTE.get().dark && canvas.on_dc();
    canvas.clear_owner(Some(c"text"));
    for [a, b] in labels.iter().filter_map(|label| label.lead) {
        canvas.line(a, b, ink, 1);
    }
    let mut write = |ink: u32, fill: bool| {
        for label in &labels {
            let size = px(clamp(label.size * tool_zoom(), 3., 512.));
            for (at, line) in label.rows(1.) {
                canvas.caption(at, line, size, ink, label.angle, false, false, fill, 6);
            }
        }
    };
    if boxed {
        // The dark theme turns white into the background color.
        write(rgb(0xffffff), true);
    }
    write(ink, false);
}

/// # Safety
/// The drawing, face graph, scene and editor inputs stay live and unchanged
/// for this pass and consumption of hit identities. The pass exclusively owns
/// its outputs and may borrow the terrain and schedule caches synchronously.
unsafe fn draw_all(draw: &mut Draw) {
    let editor = app();
    let p = plan();
    // SAFETY: capture the active sources once. No input is an editable
    // output or part of a scratch cache used during rendering.
    let (source, prefs, temporary, desktop, options) = unsafe {
        (
            FloorPlan::current(PlanRef::from_raw(p)),
            PlanRef::from_raw(editor.prefs.get()),
            PlanRef::from_raw(editor.room_refs.get()),
            PlanRef::from_raw(editor.lib.get().data),
            PlanRef::from_raw(editor.tool_options.get()),
        )
    };
    let drawing = source.stored.view();
    {
        draw.collect = !draw.dc.is_null()
            && (layer_visible(drawing, c"framing-labels", false)
                || drawing.field(c"roofPlanes").count() != 0);
        // Automatic labels keep clear of every caption drawn before them.
        let by_view = view_labels::shows_plan_labels(drawing);
        draw.collect |= by_view && (!draw.dc.is_null() || draw.writer.is_some());
        draw.note_budget = 4_000_000;
        draw.hatch_budget = 4_000_000;
        if !draw.dc.is_null() && drawing.field(c"wires").count() != 0 {
            draw.switches = Some(std::rc::Rc::new(labels_for_switches(
                source.library,
                drawing,
                Some(source.level().id()),
            )));
        }
        let mut canvas = unsafe { PlanCanvas::bind(draw) };
        // SAFETY: cache refresh is synchronous. Contours hold an independent
        // reference to the computed field through the complete visit.
        site_plan(&mut canvas, source, || unsafe { acquire_terrain(drawing) });
        solar_plan(&mut canvas, source, SunPass::Shadows);
        source.room_fills(&mut canvas, prefs, temporary);
        walls_and_openings(&mut canvas, source, desktop, prefs, options);
        object_symbols(&mut canvas, source);
        kitchen_plan(&mut canvas, source);
    }
    let stored = source.stored;
    let level = source.level().id();
    {
        // SAFETY: the current drawing, room graph and cache stay live while
        // laying out the labels. Hits only retain active row identities.
        let mut canvas = unsafe { PlanCanvas::bind(draw) };
        molding_plan(&mut canvas, source);
        chimney_plan(&mut canvas, source);
        unsafe { opening_labels(&mut canvas, source) };
        source.room_labels(&mut canvas);
        living_caption(&mut canvas, stored, level, || unsafe {
            active_living_area()
        });
        if canvas.on_dc() && canvas.has_roof() {
            roof_labels(&mut canvas, stored, level);
        }
        // SAFETY: assembly borrows the pinned scene and plan. The editor
        // retains its selected framing proxy through hit consumption.
        framing_plan(&mut canvas, source, || unsafe {
            (
                FrameParts::for_level(drawing, level),
                FrameProxy::selected(),
            )
        });
        object_labels(&mut canvas, source);
    }
    draw.collect = false;
    draw.obstacles = Vec::new();
    draw.has_roof = false;
    draw.spans.fill(0);
    {
        // SAFETY: the editor owns the schedule cache and lens. Preview
        // frames are retained independently of panel and view changes.
        let mut canvas = unsafe { PlanCanvas::bind(draw) };
        unsafe { plan_tables(&mut canvas, stored, level) };
        camera_plan(
            &mut canvas,
            source,
            options,
            || unsafe { panel_camera_frame() },
            || unsafe { captured_camera() },
        );
        solar_plan(&mut canvas, source, SunPass::Markers);
    }
    draw.switches = None;
}

/// Own a temporary value without replacing the property node. Its name and
/// address remain stable for other readers in the drawing pass.
struct TemporaryField {
    slot: *mut Json,
    previous: json::Owned,
}
impl TemporaryField {
    /// # Safety
    /// The node must stay alive and not be changed by other code until
    /// this guard drops. Nested substitutions finish in reverse order.
    unsafe fn install(mut slot: PlanEdit<'_>, mut replacement: json::Owned) -> Option<Self> {
        slot.swap_contents(&mut replacement).then(|| Self {
            slot: slot.as_mut_ptr(),
            previous: replacement,
        })
    }
    /// Transfer a saved string to the native PlanWindow record. Only the
    /// previous text goes across this ABI, never a pointer into options.
    fn into_native_text(mut self) -> (*mut Json, *mut i8) {
        debug_assert_eq!(self.previous.view().kind(), STRING);
        let slot = std::mem::take(&mut self.slot);
        // SAFETY: this detached, editable node owns the old string. Clearing
        // its value lets the native snapshot take over ownership of the text.
        let text = unsafe { std::mem::take(&mut (*self.previous.as_mut_ptr()).value) };
        (slot, text)
    }
}
impl Drop for TemporaryField {
    fn drop(&mut self) {
        if self.slot.is_null() {
            return;
        }
        // SAFETY: the guard was created for a stable property and no drawing
        // operation is using it during restoration.
        unsafe { PlanEdit::from_raw(self.slot) }.swap_contents(&mut self.previous);
    }
}

/// The layer choice and monochrome flag are independent of the tree from
/// which they were read. No caller needs to keep the options alive.
#[derive(Default)]
pub(crate) struct PlanOutputOptions {
    layer: Option<json::Owned>,
    monochrome: bool,
    detail: bool,
}
impl PlanOutputOptions {
    pub(crate) fn read(options: PlanRef<'_>) -> Self {
        let layer = options.field(c"layerSetId");
        Self {
            layer: (layer.kind() == STRING).then(|| json::Owned::text(layer.as_text())),
            monochrome: options.flag(c"mono"),
            detail: is_detail(options),
        }
    }
    fn selected(self, drawing: PlanRef<'_>) -> Option<json::Owned> {
        let layer = self.layer?;
        if drawing.field(c"activeLayerSet").kind() != STRING
            || drawing
                .field(c"layerSets")
                .find_id(layer.view().as_text())
                .is_null()
        {
            return None;
        }
        Some(layer)
    }
}

/// Own the temporary plan view until a strip, sheet or preview is finished.
/// Restore the layer and faces before allowing desktop edits again.
#[must_use]
pub(crate) struct PlanOutput {
    state: Option<PlanWindow>,
    layer: Option<TemporaryField>,
    _guard: EditorGuard,
}

impl PlanOutput {
    /// # Safety
    /// The UI thread must keep the drawing alive and unchanged until drop.
    /// Nested views must finish in reverse order.
    pub(crate) unsafe fn begin(
        level: i32,
        options: PlanOutputOptions,
        center: V,
        zoom: f64,
        width: i32,
        height: i32,
    ) -> Self {
        let guard = EditorGuard::enter();
        let state = PlanWindow {
            faces: app().faces.get(),
            colors: PALETTE.get(),
            center: app().center.get(),
            zoom: app().zoom.get(),
            level: app().level.get(),
            width: app().width.get(),
            height: app().height.get(),
            printing: app().printing.get(),
            ghost: app().ghost.get(),
            above: app().above.get(),
            monochrome: app().monochrome.get(),
            ..Default::default()
        };
        let mono = options.monochrome;
        let detail = options.detail;
        let root = plan();
        let layer = options
            .selected(unsafe { PlanRef::from_raw(root) })
            .and_then(|replacement| {
                // SAFETY: the guard keeps editor commands out while this layer
                // is installed. Only this field changes before rendering starts.
                unsafe {
                    TemporaryField::install(
                        PlanEdit::from_raw(root).into_field(c"activeLayerSet"),
                        replacement,
                    )
                }
            });
        app().level.set(level);
        app().center.set(center);
        app().zoom.set(zoom);
        app().width.set(width);
        app().height.set(height);
        app().printing.set(true);
        app().ghost.set(false);
        app().above.set(false);
        app().monochrome.set(mono);
        // SAFETY: both native lookups read the current editor on this thread.
        unsafe {
            PALETTE.set(drawing_colors(null_mut()));
            // A grid of details needs no room geometry. Leave the saved
            // faces with the guard and restore them when this frame ends.
            app().faces.set(if detail {
                Faces::default()
            } else {
                detect(root, level_id())
            });
        }
        Self {
            state: Some(state),
            layer,
            _guard: guard,
        }
    }

    /// The native caller takes responsibility for the entire snapshot and
    /// must exclude editor commands until it calls end_plan_output.
    unsafe fn into_native(mut self) -> PlanWindow {
        let mut state = self.state.take().expect("view is only transferred once");
        if let Some(layer) = self.layer.take() {
            (state.active, state.value) = layer.into_native_text();
        } else {
            // SAFETY: the native record also exposes the original pointer
            // when the caller did not request a different layer.
            state.active = unsafe { get(plan(), c"activeLayerSet".as_ptr().cast_mut()) };
            if let Some(active) = unsafe { state.active.as_ref() } {
                state.value = active.value;
            }
        }
        state
    }
}

impl Drop for PlanOutput {
    fn drop(&mut self) {
        // SAFETY: this owner restores its snapshot once, on the same thread.
        if let Some(state) = self.state.take() {
            unsafe {
                restore_plan_view(state);
            }
        }
        // The layer guard restores its old contents before _guard drops.
    }
}

/// # Safety
/// The native caller owns the editor on this thread. Supply null or
/// readable options. Pair calls in reverse order with end_plan_output,
/// keeping the drawing live and excluding edits until restoration.
#[no_mangle]
pub unsafe extern "C" fn begin_plan_output(
    level: i32,
    options: *mut Json,
    center: V,
    zoom: f64,
    width: i32,
    height: i32,
) -> PlanWindow {
    let settings = PlanOutputOptions::read(unsafe { PlanRef::from_raw(options) });
    unsafe { PlanOutput::begin(level, settings, center, zoom, width, height).into_native() }
}

unsafe fn restore_plan_view(state: PlanWindow) {
    // SAFETY: the temporary faces belong to the innermost output view.
    unsafe {
        free_faces(app().faces.as_ptr());
    }
    app().faces.set(state.faces);
    PALETTE.set(state.colors);
    app().level.set(state.level);
    app().center.set(state.center);
    app().zoom.set(state.zoom);
    app().width.set(state.width);
    app().height.set(state.height);
    app().printing.set(state.printing);
    app().ghost.set(state.ghost);
    app().above.set(state.above);
    app().monochrome.set(state.monochrome);
}

/// # Safety
/// Return the innermost, unmodified native snapshot exactly once on the
/// same thread. The drawing and its active layer field must still be live.
#[no_mangle]
pub unsafe extern "C" fn end_plan_output(state: PlanWindow) {
    unsafe {
        restore_plan_view(state);
    }
    if let Some(active) = unsafe { state.active.as_mut() } {
        if active.value != state.value {
            // SAFETY: the selected string was allocated for the temporary
            // view. The original allocation transfers back to the drawing.
            let temporary = std::mem::replace(&mut active.value, state.value);
            unsafe {
                free(temporary.cast());
            }
        }
    }
}

/// # Safety
/// Lend an exclusive writer and readable options on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn dxf_floor_plan(
    writer: *mut DxfWriter,
    index: i32,
    options: *mut Json,
) -> bool {
    let Some(writer) = (unsafe { writer.as_mut() }) else {
        return false;
    };
    let options = unsafe { PlanRef::from_raw(options) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    unsafe { draw_dxf_floor(writer, index, options.view()) }
}

/// # Safety
/// Own the active editor and lend private options for this draw pass.
pub(crate) unsafe fn draw_dxf_floor(
    writer: &mut DxfWriter,
    index: i32,
    options: PlanRef<'_>,
) -> bool {
    let Some(dc) = MemoryDc::screen() else {
        return false;
    };
    let zoom = clamp(options.number(c"zoom", 2.), 0.01, 256.);
    let _state = unsafe {
        PlanOutput::begin(
            index,
            PlanOutputOptions::read(options),
            V::default(),
            zoom,
            0,
            0,
        )
    };
    let mut draw = Draw {
        dc: dc.raw(),
        writer: Some(writer),
        ..Default::default()
    };
    // SAFETY: the view, writer and DC remain live until drawing returns.
    unsafe {
        draw_all(&mut draw);
    }
    writer.ready()
}

fn sampling_overrides(users: PlanRef<'_>) -> json::Owned {
    let mut overrides = json::Owned::empty_object();
    let mut edit = overrides.edit();
    for key in [c"framing", c"framing-labels", c"opening-headers"] {
        edit.set_flag(key, true);
    }
    for user in users.children() {
        let mut name = b"user:".to_vec();
        let id = user.id().to_bytes();
        name.extend_from_slice(&id[..id.len().min(511 - name.len())]);
        if let Ok(name) = CString::new(name) {
            edit.set_flag(&name, true);
        }
    }
    overrides
}

/// # Safety
/// The editor owns the drawing, faces and catalog for this pass. Room
/// statistics must be separate from the plan and are not used by drawing.
pub(crate) unsafe fn sample_layer_styles(mut room_uses: PlanEdit<'_>) -> json::Owned {
    let mut samples = json::Owned::empty_object();
    let _guard = EditorGuard::enter();
    let root = plan();
    let drawing = unsafe { PlanRef::from_raw(root) };
    let floors = drawing.field(c"levels").count();
    let Some(index) = drawing
        .field(c"layerSets")
        .id_index(drawing.text(c"activeLayerSet"))
    else {
        return samples;
    };
    if floors == 0 || view_layers(drawing, false).is_null() {
        return samples;
    }
    let Some(dc) = MemoryDc::screen() else {
        return samples;
    };
    let all = sampling_overrides(drawing.field(c"userLayers"));
    let slot = unsafe { PlanEdit::from_raw(root) }
        .into_field(c"layerSets")
        .into_at(index)
        .into_field(c"overrides");
    // SAFETY: the editor guard excludes document changes, including while
    // native drawing calls process messages. Restore the original overrides
    // even if sampling stops early.
    let Some(_layer) = (unsafe { TemporaryField::install(slot, all) }) else {
        return samples;
    };
    for i in 0..floors {
        let _view =
            unsafe { PlanOutput::begin(i, PlanOutputOptions::default(), V::default(), 1., 0, 0) };
        if !room_uses.view().is_null() {
            let id = unsafe { PlanRef::from_raw(root) }
                .field(c"levels")
                .at(i)
                .id();
            room_uses.replace(id, unsafe { floor_layer_stats() });
        }
        let mut draw = Draw {
            dc: dc.raw(),
            samples: Some(samples.edit()),
            selecting: true,
            measuring: true,
            ..Default::default()
        };
        unsafe {
            draw_all(&mut draw);
        }
    }
    let mut values = samples.edit();
    for i in 0..values.view().count() {
        let mut row = values.at(i);
        row.unset(c"weights");
        row.unset(c"textSizes");
    }
    samples
}

/// # Safety
/// The optional room statistics must be independently writable. The
/// caller owns the returned sample tree.
#[no_mangle]
pub unsafe extern "C" fn plan_layer_styles(room_uses: *mut Json) -> *mut Json {
    unsafe { sample_layer_styles(PlanEdit::from_raw(room_uses)) }.into_raw()
}

/// # Safety
/// The editor thread owns a stable drawing and its detected faces.
unsafe fn measure_current_plan(dc: Option<&MemoryDc>) -> Bounds {
    let _guard = EditorGuard::enter();
    let mut draw = Draw {
        dc: dc.map_or(null_mut(), MemoryDc::raw),
        selecting: true,
        measuring: true,
        ..Default::default()
    };
    unsafe {
        draw_all(&mut draw);
    }
    draw.extent
}

/// # Safety
/// The editor thread owns the drawing and its detected faces.
#[no_mangle]
pub unsafe extern "C" fn measure_output() -> Bounds {
    let dc = MemoryDc::screen();
    unsafe { measure_current_plan(dc.as_ref()) }
}

/// # Safety
/// The editor thread owns the drawing and its detected faces.
#[no_mangle]
pub unsafe extern "C" fn measure_plan() -> Bounds {
    unsafe { measure_current_plan(None) }
}

/// Build a synthetic unit-scale block at the origin for rendering or
/// measuring a CAD detail definition on a sheet.
pub(crate) fn detail_block(detail_id: &CStr, level_id: &CStr) -> json::Owned {
    let mut block = json::Owned::empty_object();
    let mut edit = block.edit();
    edit.set_flag(c"detailFrame", true);
    edit.set_text(c"def", detail_id);
    edit.set_point(c"at", v(0., 0.));
    edit.set_number(c"sx", 1.);
    edit.set_number(c"sy", 1.);
    edit.set_number(c"angle", 0.);
    edit.set_text(c"levelId", level_id);
    block
}

/// Draw just the selected definition in a private control, with the same
/// text, dimensions and line treatment as the sheet renderer.
///
/// # Safety
/// The DC belongs to the owner-drawn control. The source is either a
/// detached package or the live drawing, protected from edits by the guard.
pub(crate) unsafe fn preview_detail(
    dc: *mut c_void,
    rect: tagRECT,
    drawing: PlanRef<'_>,
    def: PlanRef<'_>,
) {
    let Some(mut saved) = (unsafe { gdi::SavedDc::save(dc) }) else {
        return;
    };
    saved.fill(rect, 0xffffff);
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if def.id().is_empty() || width <= 12 || height <= 12 || !saved.clip(rect) {
        return;
    }
    let _guard = EditorGuard::enter();
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let level = drawing.field(c"levels").at(app().level.get()).id();
    let mut block = detail_block(def.id(), level);
    block.edit().unset(c"detailFrame");
    let bounds = block_extent(lib, drawing, block.view());
    if !bounds.valid {
        return;
    }
    let size = sub(bounds.hi, bounds.lo);
    let scale =
        ((width - 12) as f64 / size.x.max(0.01)).min((height - 12) as f64 / size.y.max(0.01));
    let view = PlanOutputOptions {
        detail: true,
        ..Default::default()
    };
    let _state = unsafe {
        PlanOutput::begin(
            app().level.get(),
            view,
            mul(add(bounds.lo, bounds.hi), 0.5),
            scale.clamp(0.00001, 256.),
            width,
            height,
        )
    };
    unsafe {
        SetBkMode(dc, 1);
        OffsetWindowOrgEx(dc, -rect.left, -rect.top, null_mut());
    }
    let mut draw = Draw {
        dc,
        note_budget: 400_000,
        hatch_budget: 400_000,
        ..Default::default()
    };
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    let desktop = unsafe { PlanRef::from_raw(app().lib.get().data) };
    draw_block(&mut canvas, lib, desktop, drawing, block.view());
}

/// Write exactly one definition. No floor geometry, visibility overrides or
/// selection highlights are included. The same note and shape renderers
/// handle leaders, text and CAD curves for both sheet and DXF output.
///
/// # Safety
/// The editor thread owns the active view and both catalogs. The private
/// detail package remains alive throughout this synchronous pass.
pub(crate) unsafe fn write_detail_dxf(path: &DrawingPath, pack: PlanRef<'_>) -> bool {
    let def = pack.field(c"cadBlockDefs").at(0);
    if def.id().is_empty() {
        return false;
    }
    let Some(dc) = MemoryDc::screen() else {
        return false;
    };
    let Some(output) = StagedFile::create(path) else {
        return false;
    };
    let mut options = json::Owned::empty_object();
    options.edit().set_text(c"units", c"in");
    options.edit().set_flag(c"aci", false);
    let Some(mut writer) = DxfWriter::new(options.view()) else {
        return false;
    };
    let _guard = EditorGuard::enter();
    let _state = unsafe {
        PlanOutput::begin(
            app().level.get(),
            PlanOutputOptions {
                detail: true,
                ..Default::default()
            },
            V::default(),
            2.,
            0,
            0,
        )
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let desktop = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let block = detail_block(def.id(), c"");
    let mut draw = Draw {
        dc: dc.raw(),
        writer: Some(&mut writer),
        note_budget: 4_000_000,
        hatch_budget: 4_000_000,
        ..Default::default()
    };
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    for member in block_members(pack, block.view()) {
        let item = member.view();
        if let Some(out) = canvas.writer() {
            let layer = item.text(c"dxfLayer");
            if !layer.is_empty() {
                out.select_layer(layer);
            } else {
                out.plan_layer(lib, pack, item.text(c"layer"));
            }
        }
        if item.is(c"kind", c"text") {
            draw_note(&mut canvas, item, &NoteLayout::new(desktop, pack, item));
        } else {
            draw_cad_shape(&mut canvas, pack, item);
        }
    }
    let written = writer.ready() && unsafe { writer.finish(output.stream()) };
    output.finish(written)
}

/// Render only one `cadBlockDefs` definition at origin with unit scale
/// inside an active `PlanOutput` scope, without any floor geometry.
///
/// # Safety
/// The editor thread supplies a live DC and owns the active drawing and
/// catalog through the draw pass.
pub(crate) unsafe fn render_detail(
    dc: *mut c_void,
    detail_id: &CStr,
    level_id: &CStr,
    overlay: bool,
) -> bool {
    if dc.is_null() || !editor_available() || detail_id.is_empty() {
        return false;
    }
    let _guard = EditorGuard::enter();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.field(c"cadBlockDefs").find_id(detail_id).is_null() {
        return false;
    }
    let mut rect = tagRECT {
        left: 0,
        top: 0,
        right: app().width.get(),
        bottom: app().height.get(),
    };
    // Stacked section frames overlap at their anchors. Keep the previous
    // section visible through the empty parts of this frame.
    if !overlay {
        let previous_bg = unsafe { SetDCBrushColor(dc, PALETTE.get().background) };
        unsafe {
            FillRect(dc, &raw mut rect, GetStockObject(18));
            SetDCBrushColor(dc, previous_bg);
        }
    }
    unsafe {
        SetBkMode(dc, 1);
    }
    let block = detail_block(detail_id, level_id);
    let mut draw = Draw {
        dc,
        note_budget: 4_000_000,
        hatch_budget: 4_000_000,
        ..Default::default()
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let desktop = unsafe { PlanRef::from_raw(app().lib.get().data) };
    // SAFETY: the guard keeps the drawing, catalog and DC live through draw_block.
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    draw_block(&mut canvas, lib, desktop, drawing, block.view());
    true
}

#[test]
fn detail_block_uses_origin_unit_scale_and_frame_level() {
    let block = detail_block(c"d1", c"L2");
    let view = block.view();
    assert!(view.is(c"def", c"d1") && view.is(c"levelId", c"L2"));
    let at = view.point(c"at");
    assert_eq!(
        (
            at.x,
            at.y,
            view.num(c"sx"),
            view.num(c"sy"),
            view.num(c"angle")
        ),
        (0., 0., 1., 1., 0.)
    );
    let drawing = json::Owned::from_bytes(
        br#"{"levels":[{"id":"L1"},{"id":"L2"}],"cadBlockDefs":[{"id":"d1","shapes":[{"kind":"line","pts":[{"x":-4,"y":3},{"x":12,"y":15}]}],"texts":[{"kind":"text","at":{"x":2,"y":5},"text":"Detail","size":6}]}]}"#,
    )
    .unwrap();
    let members: Vec<_> = block_members(drawing.view(), view).collect();
    assert_eq!(members.len(), 2);
    assert!(members[0].view().is(c"levelId", c"L2"));
    let pts = members[0].view().field(c"pts");
    assert_eq!((pts.at(0).xy().x, pts.at(0).xy().y), (-4., 3.));
    assert_eq!((pts.at(1).xy().x, pts.at(1).xy().y), (12., 15.));
    assert!(members[1].view().is(c"kind", c"text") && members[1].view().is(c"levelId", c"L2"));
    let text_at = members[1].view().point(c"at");
    assert_eq!((text_at.x, text_at.y, members[1].view().num(c"size")), (2., 5., 6.));
    let bounds = block_extent(PlanRef::empty(), drawing.view(), view);
    assert!(
        bounds.valid
            && bounds.lo.x <= -4.
            && bounds.hi.x >= 12.
            && bounds.lo.y <= 3.
            && bounds.hi.y >= 15.
    );
    let missing = detail_block(c"missing", c"L2");
    assert_eq!(block_members(drawing.view(), missing.view()).count(), 0);
    assert!(!block_extent(PlanRef::empty(), drawing.view(), missing.view()).valid);
}

#[test]
fn output_settings_own_the_selected_layer_and_restore_nested_overrides() {
    let mut drawing=json::Owned::from_bytes(br#"{"activeLayerSet":"start","layerSets":[{"id":"start","overrides":{"labels":false}},{"id":"end"}]}"#).unwrap();
    let original = drawing.view().stamp(0);
    let settings = {
        let options = json::Owned::from_bytes(br#"{"layerSetId":"end","mono":true}"#).unwrap();
        PlanOutputOptions::read(options.view())
    };
    assert!(settings.monochrome);
    let replacement = settings.selected(drawing.view()).unwrap();
    {
        // SAFETY: the local tree outlives both guards and is only read
        // between the two substitutions.
        let _outer = unsafe {
            TemporaryField::install(drawing.edit().field(c"activeLayerSet"), replacement)
        }
        .unwrap();
        assert!(drawing.view().is(c"activeLayerSet", c"end"));
        {
            let _inner = unsafe {
                TemporaryField::install(
                    drawing.edit().field(c"activeLayerSet"),
                    json::Owned::text(c"start"),
                )
            }
            .unwrap();
            assert_eq!(drawing.view().stamp(0), original);
        }
        assert!(drawing.view().is(c"activeLayerSet", c"end"));
    }
    assert_eq!(drawing.view().stamp(0), original);
    let missing = json::Owned::from_bytes(br#"{"layerSetId":"deleted"}"#).unwrap();
    assert!(PlanOutputOptions::read(missing.view())
        .selected(drawing.view())
        .is_none());
}

// The landing is painted as part of its room. A dimension through the
// landing can score the same hit and would otherwise hide its move grip.
// Keep the annotation and room in the list for Select Next Object.
unsafe fn rank_stair_assembly(d: &mut Draw<'_>) {
    if app().tool.get() != SELECT_TOOL || d.ranked().is_empty() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let tags = drawing.field(c"roomTags");
    let first = d.ranked()[0];
    if tags.child_index(first).is_none()
        && drawing.field(c"dimensions").child_index(first).is_none()
    {
        return;
    }
    let matched = d.ranked().iter().copied().find_map(|item| {
        let owner = unsafe { pick_porch_steps(item, d.test) };
        (owner != item).then_some(owner)
    });
    if let Some(stairs) = matched {
        let old = d.owner;
        d.owner = stairs;
        hit_score(d, -1.);
        d.owner = old;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pick_plan(pos: V, walls_only: bool, foreground: bool) -> *mut Json {
    let mut d: Draw = Draw::default();
    d.test = pos;
    draw_all(&mut d);
    if !walls_only {
        rank_stair_assembly(&mut d);
    }
    for (&o, &score) in d.ranked().iter().zip(&d.scores) {
        // Scores of 100000 and up are background hits.
        if foreground && score >= 100000.0 {
            break;
        }
        if !walls_only || strcmp(entity_group(plan(), o), c"walls".as_ptr().cast_mut()) == 0 {
            return o;
        }
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn cad_target(p: V) -> *mut Json {
    let mut d: Draw = Draw {
        test: p,
        ..Default::default()
    };
    let items: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    let boundaries: *mut Json = get(app().tool_options.get(), c"boundaries".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !here(o)
                    || (is(
                        app().tool_options.get(),
                        c"first".as_ptr().cast_mut(),
                        id(o),
                    ) as i32)
                        != 0
                    || !find_id(boundaries, id(o)).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let layer: *mut i8 = if (*text(o, c"layer".as_ptr().cast_mut()) as i32) != 0 {
                    text(o, c"layer".as_ptr().cast_mut())
                } else {
                    (if !get(o, c"dxfLayer".as_ptr().cast_mut()).is_null() {
                        c"cad-import".as_ptr().cast_mut()
                    } else {
                        (if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                            c"cad-construction".as_ptr().cast_mut()
                        } else {
                            c"cad".as_ptr().cast_mut()
                        })
                    })
                };
                if !object_visible(plan(), o, layer, false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                owner(&raw mut d, o);
                if !d.owner.is_null() {
                    draw_cad_shape(
                        &mut PlanCanvas::bind(&mut d),
                        PlanRef::from_raw(plan()),
                        PlanRef::from_raw(o),
                    );
                }
            }
            i += 1;
        }
    }
    return d.hit;
}

#[no_mangle]
pub unsafe extern "C" fn pick(pos: V) -> *mut Json {
    return pick_plan(pos, false, false);
}

#[no_mangle]
pub unsafe extern "C" fn pick_next(pos: V, previous: *mut Json) -> *mut Json {
    let mut d: Draw = Draw {
        test: pos,
        ..Default::default()
    };
    draw_all(&mut d);
    rank_stair_assembly(&mut d);
    next_candidate(d.ranked(), previous).unwrap_or(d.hit)
}

/// The hit after `previous`, wrapping to the nearest, so repeated clicks
/// cycle through stacked objects.
fn next_candidate(ranked: &[*mut Json], previous: *mut Json) -> Option<*mut Json> {
    let i = ranked.iter().position(|&c| c == previous)?;
    Some(ranked[(i + 1) % ranked.len()])
}

/// Marks entries the marquee picks. Mode 0 replaces the selection, mode 1
/// adds, and mode 2 toggles. Returns how many objects are added and removed.
fn marquee_changes(
    entries: &mut [MarqueeEntry],
    mode: i32,
    picked: impl Fn(&MarqueeEntry) -> bool,
    is_selected: impl Fn(*mut Json) -> bool,
) -> (i32, i32) {
    let mut added = 0;
    let mut removed = 0;
    for e in entries.iter_mut().filter(|e| picked(e)) {
        if mode != 0 && is_selected(e.object) {
            if mode == 2 {
                e.change = -1;
                removed += 1;
            }
        } else {
            e.change = 1;
            added += 1;
        }
    }
    (added, removed)
}

#[no_mangle]
pub unsafe extern "C" fn select_region(a: V, b: V) {
    marquee_select(a, b, 0);
}

#[no_mangle]
pub unsafe extern "C" fn marquee_select(a: V, b: V, mode: i32) {
    let pref: *mut i8 = text(app().prefs.get(), c"marquee".as_ptr().cast_mut());
    let mut d: Draw = Draw {
        selecting: true,
        crossing: strcmp(pref, c"intersected".as_ptr().cast_mut()) == 0,
        centers: strcmp(pref, c"center".as_ptr().cast_mut()) == 0,
        ..Default::default()
    };
    include(&raw mut d.region, a);
    include(&raw mut d.region, b);
    draw_all(&mut d);
    // SAFETY: selecting never rebuilds the room faces, so the list stays put.
    let rooms = unsafe { raw_slice(app().faces.get().room, app().faces.get().n) };
    for (i, r) in rooms.iter().enumerate() {
        if d.overflow {
            break;
        }
        if !object_visible(plan(), r.tag, c"rooms".as_ptr().cast_mut(), false)
            || item_locked(r.tag)
            || layer_locked(object_layer(plan(), r.tag, c"rooms".as_ptr().cast_mut()))
        {
            continue;
        }
        let mut box_: Bounds = Bounds::default();
        // SAFETY: each face owns `n` outline points.
        for &p in unsafe { raw_slice(r.p, r.n) } {
            include(&raw mut box_, p);
        }
        if marquee_match(d.region, box_, c"contained".as_ptr().cast_mut()) {
            if let Some(e) = d.entry(room_reference(i as i32)) {
                e.touch = true;
            }
        }
    }
    let (region, crossing) = (d.region, d.crossing);
    let (added, removed) = marquee_changes(
        &mut d.entries,
        mode,
        |e| e.touch || (!crossing && marquee_match(region, e.box_, pref)),
        |o| selected(o),
    );
    let kept = if mode != 0 { selection_count() } else { 0 };
    if d.overflow || kept - removed + added > SELECTION_LIMIT {
        notice(wide_ptr!("Select a smaller area, up to 4,096 objects."));
    } else {
        if mode == 0 {
            select_one(null_mut());
        }
        // Removals run before additions, matching the original order.
        for pass in [-1, 1] {
            for e in d.entries.iter().filter(|e| e.change == pass) {
                toggle_selection(e.object);
            }
        }
    }
    update_ui();
    redraw();
}

/// The first wall wins ties, and a point exactly at the tolerance does
/// not hit. Skip is a row number, never a borrowed or detached pointer.
pub(crate) fn nearest_wall_slot(
    drawing: PlanRef,
    level: &CStr,
    three: bool,
    pos: V,
    mut tolerance: f64,
    skip: Option<i32>,
) -> Option<i32> {
    let walls = drawing.field(c"walls");
    let mut hit = None;
    for i in 0..walls.count() {
        let row = walls.at(i);
        if Some(i) == skip
            || !row.is(c"levelId", level)
            || !item_visible(drawing, c"walls", row, c"walls", three)
        {
            continue;
        }
        let delta = dist(pos, closest(pos, row.point(c"a"), row.point(c"b")));
        if delta < tolerance {
            tolerance = delta;
            hit = Some(i);
        }
    }
    hit
}

pub(crate) fn editor_wall_slot(drawing: PlanRef, pos: V, tolerance: f64) -> Option<i32> {
    let editor = app();
    nearest_wall_slot(
        drawing,
        drawing.field(c"levels").at(editor.level.get()).id(),
        editor.view.get() != PLAN_VIEW,
        pos,
        tolerance,
        None,
    )
}

/// # Safety
/// The active drawing stays readable during the scan. The optional
/// skip address is used only for comparison. The result borrows the plan.
#[no_mangle]
pub unsafe extern "C" fn nearest_wall(pos: V, tolerance: f64, skip: *mut Json) -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let walls = drawing.field(c"walls");
    let level = drawing.field(c"levels").at(app().level.get()).id();
    nearest_wall_slot(
        drawing,
        level,
        app().view.get() != PLAN_VIEW,
        pos,
        tolerance,
        walls.child_index(skip),
    )
    .map_or(null_mut(), |i| walls.at(i).as_ptr().cast_mut())
}

#[test]
fn nearest_visible_wall_checks_floor_ties_skip_and_view_layers() {
    let plan=json::Owned::from_bytes(br#"{
        "walls":[
            {"id":"hidden","levelId":"a","a":{"x":0,"y":0},"b":{"x":100,"y":0}},
            {"id":"other","levelId":"b","a":{"x":0,"y":0},"b":{"x":100,"y":0}},
            {"id":"first","levelId":"a","a":{"x":0,"y":2},"b":{"x":100,"y":2}},
            {"id":"tie","levelId":"a","a":{"x":0,"y":-2},"b":{"x":100,"y":-2}}
        ],"objectLayers":{"wall:hidden":"special"},"layerSets":[{"id":"set","overrides":{"special":false}}],
        "activeLayerSet":"set","layers3d":{"special":true}
    }"#).unwrap();
    let hit = |three, tol, skip| nearest_wall_slot(plan.view(), c"a", three, v(40., 0.), tol, skip);
    assert_eq!(hit(false, 2., None), None);
    assert_eq!(hit(false, 3., None), Some(2));
    assert_eq!(hit(false, 3., Some(2)), Some(3));
    assert_eq!(hit(true, 3., None), Some(0));
}

fn walk_arrow(
    canvas: &mut PlanCanvas<'_, '_>,
    route: &WalkTrack,
    at: f64,
    end: bool,
    scale: f64,
    ink: u32,
) {
    let (p, tangent) = route.position(at);
    let back = sub(p, mul(tangent, if end { 9. } else { 4.5 } * scale));
    let half = mul(perp(tangent), if end { 4. } else { 4.5 } * scale);
    let head = [add(back, half), p, sub(back, half)];
    canvas.path(&head, end, ink, if end { ink } else { u32::MAX }, 1);
}

fn key_marker(
    canvas: &mut PlanCanvas<'_, '_>,
    track: &WalkTrack,
    point: V,
    index: i32,
    scale: f64,
    ink: u32,
) {
    let Some(key) = track.key(index) else {
        return;
    };
    let (_, tangent) = track.position((key.distance + 0.5).min(track.length()));
    let u = mul(
        rotate(
            tangent,
            -key.value[HEADING as usize] * std::f64::consts::PI / 180.,
        ),
        scale,
    );
    let n = perp(u);
    let back = sub(point, mul(u, 11.));
    let end = add(point, mul(u, 5.));
    let body = [
        sub(back, mul(n, 5.)),
        sub(point, mul(n, 5.)),
        add(point, mul(n, 5.)),
        add(back, mul(n, 5.)),
    ];
    let lens = [
        sub(point, mul(n, 2.)),
        sub(end, mul(n, 4.5)),
        add(end, mul(n, 4.5)),
        add(point, mul(n, 2.)),
    ];
    canvas.path(&body, true, ink, 0xffffff, 1);
    canvas.path(&lens, true, ink, ink, 1);
    let label = CString::new((index + 1).to_string()).expect("point number");
    canvas.caption(
        sub(point, mul(u, 5.5)),
        &label,
        px(clamp(6. * scale * tool_zoom(), 7., 26.)),
        ink,
        0.,
        true,
        false,
        false,
        6,
    );
}

fn draw_walk(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    walk: PlanRef<'_>,
    draft: bool,
    tool: PlanRef<'_>,
) {
    let editor = app();
    let level = drawing.field(c"levels").at(editor.level.get()).id();
    let points = walk.field(c"points");
    if !walk.is(c"levelId", level) || !(1..=4096).contains(&points.count()) {
        return;
    }
    let route = WalkTrack::build(walk);
    let scale = camera_scale();
    let pixel = 1. / tool_zoom().max(0.02);
    let ink = if draft { PALETTE.get().line } else { 0x9b7728 };
    if let Some(track) = &route {
        if draft {
            canvas.with_dash(4, |canvas| canvas.polyline(track.points(), ink, 2));
        } else {
            canvas.polyline(track.points(), ink, 2);
        }
        if canvas.on_dc() {
            let spacing = (60. * scale).max(48.);
            let mut at = spacing;
            while at < track.length() - 0.4 * spacing {
                walk_arrow(canvas, track, at, false, scale, ink);
                at += spacing;
            }
            if !track.closed() {
                walk_arrow(canvas, track, track.length(), true, scale, ink);
            }
        }
    } else {
        for i in 1..points.count() {
            canvas.line(points.at(i - 1).xy(), points.at(i).xy(), ink, 2);
        }
    }
    let details = canvas.on_dc() && canvas.selected() && !editor.printing.get() && !draft;
    for (i, point) in points.children().enumerate() {
        let c = point.xy();
        if i == 0 {
            canvas.disk(c, 3.5 * scale, 0xffffff, ink, 1);
        } else {
            canvas.disk(c, 1.8 * scale, ink, 0xffffff, 1);
        }
        if details && i != 0 && !point.has(c"key") {
            let label = CString::new((i + 1).to_string()).expect("walk stop");
            canvas.caption(
                add(c, v(10. * pixel, -10. * pixel)),
                &label,
                10,
                PALETTE.get().line,
                0.,
                false,
                false,
                true,
                6,
            );
        }
    }
    if let Some(track) = route.as_ref().filter(|_| !walk.has(c"focus")) {
        for i in 0..track.control_count() as i32 {
            let Some(row) = track.control(i) else {
                continue;
            };
            let point = points.at(row);
            if point.field(c"key").count() != 0 {
                key_marker(canvas, track, point.xy(), i, scale, ink);
            }
        }
    }
    let start = points.at(0).xy();
    if canvas.on_dc() && !draft {
        canvas.caption(
            sub(start, v(0., 9. * scale)),
            walk.text(c"name"),
            px(clamp(6. * scale * tool_zoom(), 9., 24.)),
            ink,
            0.,
            false,
            false,
            true,
            6,
        );
    }
    let Some(track) = route.filter(|_| details) else {
        return;
    };
    let label = CString::new(format!(
        "{}    {:.1} s",
        plan_length_text(drawing, track.length()),
        track.duration()
    ))
    .expect("walk measurement");
    canvas.caption(
        add(start, v(0., 15. * pixel)),
        &label,
        11,
        PALETTE.get().line,
        0.,
        true,
        false,
        true,
        6,
    );
    if walk.as_ptr() != editor.sel.get() {
        return;
    }
    if editor.variant.get() == WALK_KEY_ADD && tool.is(c"id", walk.id()) {
        if let Some(hover) = track.hover(editor.mouse.get(), key_tolerance()) {
            canvas.unselected_disk(hover, 5. * pixel, 0x2f55e0, 0xcbd5f8, 2);
        }
    }
    let picked = points.at(editor.picked_frame.get());
    if !picked.is_null() {
        canvas.unselected_disk(picked.xy(), 8. * pixel, 0x008cff, u32::MAX, 2);
    }
}

fn draft_walk(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, walk: PlanRef<'_>, end: V) {
    let points = walk.field(c"points");
    let count = points.count();
    if !(1..4096).contains(&count) || dist(points.at(count - 1).xy(), end) <= 1. {
        draw_walk(canvas, drawing, walk, true, PlanRef::empty());
        return;
    }
    if let Some(placed) = WalkTrack::build(walk) {
        canvas.polyline(placed.points(), 0x9b7728, 1);
    }
    let Some(mut draft) = walk.duplicate() else {
        return;
    };
    draft.edit().field(c"points").append_owned(owned_point(end));
    draw_walk(canvas, drawing, draft.view(), true, PlanRef::empty());
}

fn plan_axes(canvas: &mut PlanCanvas<'_, '_>, base: V) {
    let step = 1. / tool_zoom();
    for (axis, ink, name) in [
        (v(step, 0.), rgb(0xd8392b), c"X"),
        (v(0., step), rgb(0x2e9a3a), c"Y"),
    ] {
        let tip = add(base, mul(axis, 40.));
        let back = sub(tip, mul(axis, 7.));
        let n = mul(perp(axis), 3.5);
        canvas.line(base, tip, ink, 2);
        canvas.polygon(&[tip, add(back, n), sub(back, n)], ink, ink);
        canvas.caption(
            add(tip, mul(axis, 10.)),
            name,
            11,
            ink,
            0.,
            true,
            false,
            false,
            6,
        );
    }
}

fn snap_marker(canvas: &mut PlanCanvas<'_, '_>, at: V, kind: i32) {
    let r = 5. / tool_zoom();
    let ink = PALETTE.get().snap;
    let point = |x, y| add(at, v(x * r, y * r));
    match kind {
        SNAP_MID => canvas.closed(
            &[point(0., -1.2), point(1.1, 0.8), point(-1.1, 0.8)],
            ink,
            u32::MAX,
            2,
        ),
        SNAP_CENTER => canvas.disk(at, r, ink, u32::MAX, 2),
        SNAP_QUAD => canvas.closed(
            &footprint_points(at, std::f64::consts::FRAC_PI_4, 1.7 * r, 1.7 * r),
            ink,
            u32::MAX,
            2,
        ),
        SNAP_CROSS => {
            for x in [-1., 1.] {
                canvas.line(point(-x, -1.), point(x, 1.), ink, 2);
            }
        }
        SNAP_PERP => {
            canvas.line(point(-1., 1.), point(1., 1.), ink, 2);
            canvas.line(point(0., -1.), point(0., 1.), ink, 2);
        }
        _ => {
            if kind == SNAP_NEAR {
                canvas.disk(at, 0.45 * r, ink, ink, 1);
            }
            canvas.closed(&footprint_points(at, 0., 2. * r, 2. * r), ink, u32::MAX, 2);
        }
    }
}

fn plan_guides(canvas: &mut PlanCanvas<'_, '_>, prefs: PlanRef<'_>) {
    let editor = app();
    if prefs.option(c"axesFloating", true) {
        plan_axes(
            canvas,
            world(v(16.5, f64::from(editor.height.get()) - 58.5)),
        );
    }
    if prefs.flag(c"axesFixed") {
        plan_axes(canvas, V::default());
    }
    if prefs.flag(c"axesOrigin") {
        let arm = 10. / tool_zoom();
        for axis in [v(arm, 0.), v(0., arm)] {
            canvas.line(mul(axis, -1.), axis, PALETTE.get().line, 1);
        }
    }
    if editor.crosshairs.get() {
        let size = clamp(prefs.number(c"crosshairSize", 100.), 1., 100.) / 100.;
        let arm = |n: i32| f64::from(n) * size / editor.zoom.get();
        let mouse = editor.mouse.get();
        for axis in [
            v(arm(editor.width.get()), 0.),
            v(0., arm(editor.height.get())),
        ] {
            canvas.line(
                sub(mouse, axis),
                add(mouse, axis),
                PALETTE.get().crosshair,
                1,
            );
        }
    }
    if editor.snap_active.get() {
        snap_marker(canvas, editor.snapped.get(), editor.snap_kind.get());
    }
}

fn draw_sheet_outline(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, prefs: PlanRef<'_>) {
    if app().printing.get()
        || !prefs.flag(c"layoutDrawingSheet")
        || !layer_visible(drawing, c"drawing-sheet", false)
    {
        return;
    }
    let level = drawing.field(c"levels").at(app().level.get());
    let Some((outer, printable, name)) = sheet_guide(drawing, level.id()) else {
        return;
    };
    let ink = rgb(0x2f6fd6);
    for (bounds, dash, width) in [(outer, 0, 2), (printable, 1, 1)] {
        let lo = bounds.lo;
        let hi = bounds.hi;
        let ring = [lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)];
        canvas.with_dash(dash, |canvas| canvas.closed(&ring, ink, u32::MAX, width));
    }
    let at = v(
        (outer.lo.x + outer.hi.x) * 0.5,
        outer.lo.y - 11. / tool_zoom(),
    );
    canvas.label(at, &name, 11, ink);
}

/// # Safety
/// The editor thread lends a live drawing DC, preferences and current plan.
#[no_mangle]
pub unsafe extern "C" fn sheet_outline(dc: *mut c_void) {
    if dc.is_null() || !editor_available() {
        return;
    }
    let _guard = EditorGuard::enter();
    let mut draw = Draw {
        dc,
        ..Default::default()
    };
    // SAFETY: the canvas cannot outlive this draw pass.
    let mut canvas = unsafe { PlanCanvas::bind(&mut draw) };
    let (drawing, prefs) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    draw_sheet_outline(&mut canvas, drawing, prefs);
}

fn ghost_wall(canvas: &mut PlanCanvas<'_, '_>, ghost: WallGhost) {
    let [a, b] = ghost.ends;
    if !ghost.moving && dist(a, ghost.original[0]) < 0.001 && dist(b, ghost.original[1]) < 0.001 {
        return;
    }
    let n = mul(perp(unit(sub(b, a))), ghost.thickness * 0.5);
    let q = [add(a, n), add(b, n), sub(b, n), sub(a, n)];
    canvas.path(
        &q,
        true,
        PALETTE.get().line,
        u32::MAX,
        if ghost.moving { 2 } else { 1 },
    );
}

fn wall_preview(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    prefs: PlanRef<'_>,
    a: V,
    b: V,
) {
    let key = app().sel.get();
    let wall = drawing.field(c"walls").resolve_child(key);
    if wall.is_null() {
        return;
    }
    let handle = app().handle.get();
    if !matches!(handle, 1 | 2) && app().drag_copy.get() {
        let original = [wall.point(c"a"), wall.point(c"b")];
        ghost_wall(
            canvas,
            WallGhost {
                original,
                ends: original.map(|point| add(point, sub(b, a))),
                moving: true,
                thickness: wall.num(c"thickness"),
            },
        );
        return;
    }
    let motion = if handle == GRIP_ROTATE {
        let snap = RotationSnap::new(prefs, app().drag_ctrl.get(), app().drag_shift.get());
        let rotation = wall_rotation(wall, a, b, snap);
        canvas.dash(rotation.center, b, PALETTE.get().line);
        WallMotion::Transform(rotation)
    } else {
        wall_drag_motion(wall, handle, a, b)
    };
    for ghost in motion.preview(drawing, WallGroup::One(key)) {
        ghost_wall(canvas, ghost);
    }
}

fn preview_supported_items(
    canvas: &mut PlanCanvas<'_, '_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    parent: PlanRef<'_>,
) {
    if parent.id().is_empty() || !parent.has(c"catalogId") {
        return;
    }
    let lookup = SurfaceLookup {
        library,
        loaded: library,
        plan: drawing,
    };
    for item in drawing.field(c"objects").children() {
        if !item.field(c"host").is(c"id", parent.id()) {
            continue;
        }
        let layer = group_layer_name(library, drawing, c"objects", item);
        if !item_visible(drawing, c"objects", item, layer, false) {
            continue;
        }
        if let Some(draft) = preview_on_support(lookup, parent, item) {
            canvas.with_selection(true, |canvas| catalog_symbol(canvas, library, draft.view()));
        }
    }
}

fn preview_opening_move(
    canvas: &mut PlanCanvas<'_, '_>,
    source: FloorPlan<'_>,
    item: PlanRef<'_>,
    start: V,
    end: V,
    copy: bool,
) {
    let Some(mut draft) = item.duplicate() else {
        return;
    };
    let walls = source.stored.view().field(c"walls");
    let target = if copy {
        let wall = walls.find_id(item.text(c"wallId"));
        draft.edit().unset(c"id");
        add(wall.along(item.num(c"offset")), sub(end, start))
    } else {
        end
    };
    if let Some(position) = dragged_opening(
        source.stored.view(),
        draft.view(),
        source.level().id(),
        target,
        copy,
    ) {
        position.apply(draft.edit());
        let wall = walls.find_id(draft.view().text(c"wallId"));
        canvas.with_selection(true, |canvas| {
            opening_symbol(canvas, source, wall, draft.view())
        });
    }
}

enum GroupShape {
    Wall(WallGhost),
    Line([V; 2]),
    Area([V; 4]),
}

fn group_shapes<'a>(
    drawing: PlanRef<'a>,
    rows: impl Iterator<Item = SelectedRow<'a>>,
    motion: Transform,
    copy: bool,
    mut extent: impl FnMut(PlanRef<'a>) -> Bounds,
) -> Vec<GroupShape> {
    let mut shapes = Vec::new();
    let mut walls = false;
    let transform = |point| mapped(point, motion);
    for selected in rows {
        let row = selected.row;
        if !copy
            && selected.group == c"walls"
            && row.has(c"thickness")
            && row.has(c"a")
            && drawing.field(c"walls").find_id(row.id()).same_node(row)
        {
            if !walls {
                let ghosts = WallMotion::Transform(motion).preview(drawing, WallGroup::Selected);
                shapes.extend(ghosts.into_iter().map(GroupShape::Wall));
                walls = true;
            }
            continue;
        }
        let corners = if row.has(c"catalogId") {
            footprint_points(
                row.xy(),
                row.num(c"rotation"),
                row.num(c"width"),
                row.num(c"depth"),
            )
        } else if row.has(c"a") && row.has(c"b") {
            shapes.push(GroupShape::Line(
                [row.point(c"a"), row.point(c"b")].map(transform),
            ));
            continue;
        } else {
            let bounds = extent(row);
            if !bounds.valid {
                continue;
            }
            let size = sub(bounds.hi, bounds.lo);
            footprint_points(mul(add(bounds.lo, bounds.hi), 0.5), 0., size.x, size.y)
        };
        shapes.push(GroupShape::Area(corners.map(transform)));
    }
    shapes
}

fn group_preview(
    canvas: &mut PlanCanvas<'_, '_>,
    center: V,
    start: V,
    end: V,
    prefs: PlanRef<'_>,
    assemble: impl FnOnce(Transform, bool) -> Vec<GroupShape>,
) {
    let editor = app();
    let turn = editor.handle.get() == GRIP_ROTATE;
    let angle = if turn {
        RotationSnap::new(prefs, editor.drag_ctrl.get(), editor.drag_shift.get())
            .delta(center, start, end)
    } else {
        0.
    };
    let delta = if turn { V::default() } else { sub(end, start) };
    let motion = Transform {
        delta,
        center,
        angle,
        reflect: false,
    };
    let ink = PALETTE.get().line;
    for shape in assemble(motion, editor.drag_copy.get()) {
        match shape {
            GroupShape::Wall(ghost) => ghost_wall(canvas, ghost),
            GroupShape::Line(line) => canvas.polyline(&line, ink, 2),
            GroupShape::Area(ring) => canvas.closed(&ring, ink, u32::MAX, 2),
        }
    }
    if turn {
        canvas.dash(center, end, ink);
    }
}

#[test]
fn a_mixed_group_ignores_missing_targets_and_transforms_each_outline_once() {
    let plan=json::Owned::from_bytes(br#"{"annotations":[{"id":"label"}],"objects":[{"id":"chair","catalogId":"seat","width":24,"depth":12}],"walls":[{"id":"wall","a":{"x":3},"b":{"y":6},"thickness":4}]}"#).unwrap();
    let drawing = plan.view();
    let rows = [c"walls", c"objects", c"annotations"]
        .map(|group| drawing.field(group).at(0).as_ptr().cast_mut());
    let ids = [rows[0], null_mut(), rows[1], rows[2]];
    let slots = resolve_selection(drawing, PlanRef::empty(), PlanRef::empty(), &ids);
    let mut measured = 0;
    let shapes = group_shapes(
        drawing,
        slots.into_iter().flatten(),
        Transform {
            delta: v(2., 3.),
            ..Default::default()
        },
        true,
        |item| {
            assert_eq!(item.id(), c"label");
            measured += 1;
            Bounds {
                lo: v(8., 8.),
                hi: v(12., 13.),
                valid: true,
            }
        },
    );
    assert_eq!(measured, 1);
    let [GroupShape::Line([a, b]), GroupShape::Area(chair), GroupShape::Area(label)] =
        shapes.as_slice()
    else {
        panic!("unexpected group outlines")
    };
    assert_eq!((a.x, a.y, b.x, b.y), (5., 3., 2., 9.));
    assert!(chair.iter().all(|point| (point.x - 2.).abs() == 12.));
    assert!(label.iter().all(|point| (point.x - 12.).abs() == 2.));
}

fn arc_label(format: LengthFormat, radius: f64, sweep: f64) -> CString {
    let r = format.text(radius);
    let length = format.text(radius * fabs(sweep));
    CString::new(format!("R {r}   Arc {length}")).unwrap_or_default()
}

fn arc_readout(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    center: V,
    first: V,
    sweep: f64,
    width: f64,
) {
    let radius = dist(first, center);
    if radius <= 0. || fabs(sweep) < 1e-6 {
        return;
    }
    let spacing = 1. / fmax(0.02, tool_zoom());
    let axis = rotate(unit(sub(first, center)), sweep * 0.5);
    let on = add(center, mul(axis, radius));
    let ink = PALETTE.get().line;
    for arm in [v(6. * spacing, 0.), v(0., 6. * spacing)] {
        canvas.line(sub(center, arm), add(center, arm), ink, 1);
    }
    canvas.dash(center, on, ink);
    let label = arc_label(LengthFormat::of(drawing), radius, sweep);
    canvas.caption(
        add(on, mul(axis, width * 0.5 + 22. * spacing)),
        &label,
        12,
        ink,
        0.,
        true,
        false,
        true,
        6,
    );
}

#[test]
fn wall_arc_labels_measure_the_same_length_in_both_directions() {
    let plan = json::Owned::from_bytes(br#"{"settings":{"unitDisplay":{"units":"mm"}}}"#).unwrap();
    let format = LengthFormat::of(plan.view());
    let label = arc_label(format, 30., -1.25);
    assert_eq!(label, arc_label(format, 30., 1.25));
    assert_eq!(
        label.to_str().unwrap(),
        format!("R {}   Arc {}", format.text(30.), format.text(37.5))
    );
}

fn pending_wall(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>, a: V, b: V, chord: bool) {
    let len = dist(a, b);
    if len < 0.5 {
        return;
    }
    let tool = WallTool::current();
    let width = tool.width(drawing);
    if chord || tool.kind() == DIVIDER {
        canvas.dash(a, b, PALETTE.get().line);
    } else {
        let n = mul(perp(unit(sub(b, a))), width / 2.);
        canvas.wall_band(&[add(a, n), add(b, n), sub(b, n), sub(a, n)]);
    }
    if len >= 1. {
        canvas.dimension(drawing, a, b, width / 2. + 18. / fmax(0.02, tool_zoom()));
    }
}

fn bending_wall(canvas: &mut PlanCanvas<'_, '_>, drawing: PlanRef<'_>) {
    let a = app().bend_a.get();
    let b = app().bend_b.get();
    let Some(arc) =
        WallArc::through(a, b, app().mouse.get(), 2.).filter(|arc| dist(a, arc.center) <= 100_000.)
    else {
        pending_wall(canvas, drawing, a, b, false);
        return;
    };
    let width = WallTool::current().width(drawing);
    canvas.wall_band(&arc.band(width));
    arc_readout(canvas, drawing, arc.center, a, arc.sweep, width);
}

fn stair_label(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    stair: PlanRef<'_>,
    layout: StairLayout,
    y: f64,
) {
    let ink = if layout.short_tread || layout.high_riser {
        0x2d41c2
    } else {
        PALETTE.get().line
    };
    let center = v((layout.box_.lo.x + layout.box_.hi.x) * 0.5, y);
    canvas.label(center, &describe_stair(drawing, stair, layout), 11, ink);
}
fn stair_dimensions(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    stair: PlanRef<'_>,
    layout: StairLayout,
) {
    let zoom = tool_zoom();
    let point = |local| add(stair.xy(), rotate(local, stair.num(c"rotation")));
    let lo = layout.local.lo;
    let hi = layout.local.hi;
    let corner = point(hi);
    canvas.dimension(drawing, point(v(lo.x, hi.y)), corner, 16. / zoom);
    canvas.dimension(drawing, corner, point(v(hi.x, lo.y)), 16. / zoom);
    let grip = point(v((lo.x + hi.x) / 2., hi.y + 24.));
    stair_label(
        canvas,
        drawing,
        stair,
        layout,
        fmax(layout.box_.hi.y + 38. / zoom, grip.y + 22. / zoom),
    );
}

fn draw_dim_handle(canvas: &mut PlanCanvas<'_, '_>, code: i32, p: V) {
    let palette = PALETTE.get();
    let mut size = f64::from(2 * palette.handle_size + 1) / tool_zoom();
    if (DIM_ROTATE_GRIP..DIM_GAP_GRIP).contains(&code) {
        canvas.disk(p, size * 0.52, palette.line, palette.secondary, 1);
        return;
    }
    let point = code < DIM_LABEL_GRIP;
    let label = (DIM_LABEL_GRIP..DIM_ROTATE_GRIP).contains(&code);
    if !point {
        size *= if label { 0.7 } else { 0.85 };
    }
    let angle = if point || code == DIM_ADD_GRIP {
        0.
    } else {
        std::f64::consts::PI / 4.
    };
    let fill = if point {
        palette.handle
    } else if label {
        palette.selected_edge
    } else {
        palette.secondary
    };
    canvas.polygon(&footprint_points(p, angle, size, size), palette.line, fill);
    if code == DIM_ADD_GRIP {
        let u = v(size * 0.38, 0.);
        canvas.line(sub(p, u), add(p, u), palette.line, 1);
        canvas.line(sub(p, perp(u)), add(p, perp(u)), palette.line, 1);
    }
}

fn draw_path_handles(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    lib: PlanRef<'_>,
    row: PlanRef<'_>,
    handles: &PathHandles,
    cad: bool,
    dimensions: bool,
    size: f64,
    zoom: f64,
) {
    let points = &handles.points;
    let palette = PALETTE.get();
    if cad && dimensions && row.is(c"kind", c"line") {
        if let [a, b] = points.as_slice() {
            canvas.dimension(drawing, *a, *b, -18. / zoom)
        }
    }
    let midpoints = !cad || row.is(c"kind", c"polyline");
    let offset = if !dimensions {
        None
    } else if handles.run {
        let half = if run_definition(lib, row).is(c"family", c"duct") {
            outside_width(lib, row) / 2.
        } else {
            0.
        };
        Some(half + 20. / zoom)
    } else if handles.site {
        Some(row.num(c"width") * 0.5 + 18. / zoom)
    } else {
        None
    };
    for (i, &a) in points.iter().enumerate() {
        canvas.polygon(
            &footprint_points(a, 0., size, size),
            palette.line,
            palette.handle,
        );
        if !midpoints {
            continue;
        }
        let next = points
            .get(i + 1)
            .or_else(|| (!handles.open).then_some(&points[0]));
        let Some(&b) = next else { continue };
        if dist(a, b) * zoom >= handles.spacing() {
            let diamond = footprint_points(
                mul(add(a, b), 0.5),
                std::f64::consts::FRAC_PI_4,
                size * 0.8,
                size * 0.8,
            );
            canvas.polygon(&diamond, palette.line, palette.secondary);
            if let Some(gap) = offset {
                canvas.dimension(drawing, a, b, gap)
            }
        }
    }
}

fn draw_grips(canvas: &mut PlanCanvas<'_, '_>, view: GripView<'_>, size: f64, zoom: f64) {
    let palette = PALETTE.get();
    let g = &view.grips;
    if g.box_.valid {
        let span = sub(g.box_.hi, g.box_.lo);
        let corners = footprint_points(g.center, 0., span.x, span.y);
        for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            canvas.dash(a, b, palette.line);
        }
    }
    for point in view.leader_points() {
        canvas.polygon(
            &footprint_points(point, 0., size, size),
            palette.line,
            palette.handle,
        );
    }
    for (code, p) in view.handles() {
        if code == GRIP_ROTATE {
            let start = if g.box_.valid {
                v(p.x, g.box_.lo.y)
            } else {
                sub(p, mul(unit(sub(p, g.center)), 6. + 18. / fmax(zoom, 0.05)))
            };
            canvas.line(start, p, palette.line, 1);
            let ring: [V; 16] = std::array::from_fn(|j| {
                add(
                    p,
                    rotate(v(size * 0.66, 0.), std::f64::consts::TAU * j as f64 / 16.),
                )
            });
            canvas.polygon(&ring, palette.line, palette.secondary);
            continue;
        }
        let wire = code == GRIP_MOVE && view.wire;
        let moving =
            (code == GRIP_MOVE && !wire) || matches!(code, GRIP_SITE_REFERENCE | GRIP_SITE_GATE);
        let special = matches!(code, GRIP_SWING | GRIP_CONNECT);
        let angle = if wire || special {
            std::f64::consts::FRAC_PI_4
        } else {
            0.
        };
        let fill = if moving {
            palette.selected_edge
        } else if special {
            palette.secondary
        } else {
            palette.handle
        };
        canvas.polygon(&footprint_points(p, angle, size, size), palette.line, fill);
        if moving {
            let u = v(size * 0.4, 0.);
            canvas.line(sub(p, u), add(p, u), palette.line, 1);
            canvas.line(sub(p, perp(u)), add(p, perp(u)), palette.line, 1);
        }
    }
}

/// Match hover identities to their live plan owners once per redraw. A
/// component inside a block can be reached only by walking its parent tree.
/// Missing identities never become references, even for a retired selection.
fn paint_owners<'a>(
    drawing: PlanRef<'a>,
    level: PlanRef<'a>,
    hits: &[PaintHit],
) -> std::collections::HashMap<*mut Json, PlanRef<'a>> {
    let mut pending: std::collections::HashSet<_> = hits
        .iter()
        .filter(|hit| hit.level == level.as_ptr().cast_mut() && !hit.owner.is_null())
        .map(|hit| hit.owner)
        .collect();
    let mut owners = std::collections::HashMap::with_capacity(pending.len());
    if pending.is_empty() {
        return owners;
    }
    visit_stored_rows(drawing, |_, _, row| {
        let id = row.as_ptr().cast_mut();
        if pending.remove(&id) {
            owners.insert(id, row);
        }
        pending.is_empty()
    });
    if !pending.is_empty() {
        for row in drawing.subtree() {
            let id = row.as_ptr().cast_mut();
            if pending.remove(&id) {
                owners.insert(id, row);
                if pending.is_empty() {
                    break;
                }
            }
        }
    }
    owners
}

#[test]
fn hover_owners_must_belong_to_the_active_level_and_drawing() {
    let source=json::Owned::from_bytes(br#"{"levels":[{"id":"A"},{"id":"B"}],"objects":[{"id":"x","block":[{"id":"part"}]},{"id":"y"}]}"#).unwrap();
    let retired = source.view().duplicate().unwrap();
    let drawing = source.view();
    let level = drawing.field(c"levels").at(0);
    let objects = drawing.field(c"objects");
    let hit = |index, row: PlanRef<'_>| PaintHit {
        level: drawing.field(c"levels").at(index).as_ptr().cast_mut(),
        owner: row.as_ptr().cast_mut(),
        ..Default::default()
    };
    let mut hits = [
        hit(0, objects.at(0)),
        hit(0, objects.at(0).field(c"block").at(0)),
        hit(1, objects.at(1)),
        hit(0, retired.view().field(c"objects").at(0)),
        PaintHit::default(),
    ];
    std::mem::drop(retired);
    hits[4].level = level.as_ptr().cast_mut();
    let owners = paint_owners(drawing, level, &hits);
    assert_eq!(owners.len(), 2);
    assert_eq!(owners[&hits[0].owner].id(), c"x");
    assert_eq!(owners[&hits[1].owner].id(), c"part");
}

fn paint_overlay(
    canvas: &mut PlanCanvas<'_, '_>,
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    faces: FaceView<'_>,
    mut extent: impl FnMut(PlanRef<'_>) -> Bounds,
) {
    let Some(set) = active_paint_preview() else {
        return;
    };
    if set.items().is_empty() || set.limited() {
        return;
    }
    let readout = paint_label();
    let floor = drawing.field(c"levels").at(app().level.get());
    let level = floor.as_ptr().cast_mut();
    let owners = paint_owners(drawing, floor, set.items());
    let ink = PALETTE.get().line;
    for edge in faces.edges() {
        let Some(&wall) = owners.get(&edge.wall) else {
            continue;
        };
        let half = mul(perp(unit(wall.direction())), wall.num(c"thickness") * 0.5);
        for (slot, room, sign) in [(c"left", edge.left, 1.), (c"right", edge.right, -1.)] {
            let hit = PaintHit {
                owner: edge.wall,
                level,
                room,
                slot: fixed_text(slot),
                ..Default::default()
            };
            if set.contains(&hit) {
                let off = mul(half, sign);
                canvas.line(add(edge.a, off), add(edge.b, off), ink, 4);
            }
        }
    }
    let mut last = null_mut();
    for hit in set.items() {
        let owner = hit.owner;
        if hit.level != level || (!owner.is_null() && owner == last) {
            continue;
        }
        let object = owners.get(&owner).copied().unwrap_or_else(PlanRef::empty);
        let slot = fixed_cstr(&hit.slot).to_bytes();
        if (slot.starts_with(b"left") || slot.starts_with(b"right")) && object.has(c"thickness") {
            continue;
        }
        if faces
            .room(hit.room)
            .is_some_and(|r| owner.is_null() || r.tag == owner)
        {
            canvas.closed(faces.corners(hit.room), ink, u32::MAX, 3);
        } else if object.is_null() {
            continue;
        } else if object.has(c"pts") && !run_definition(library, object).is_null() {
            let mut points = object.field(c"pts").children().map(|p| p.xy());
            if let Some(mut start) = points.next() {
                for end in points {
                    canvas.line(start, end, ink, 4);
                    start = end;
                }
            }
        } else if object.has(c"catalogId") {
            let ring = footprint_points(
                object.xy(),
                object.num(c"rotation"),
                object.num(c"width"),
                object.num(c"depth"),
            );
            canvas.closed(&ring, ink, u32::MAX, 3);
        } else {
            let bounds = extent(object);
            if bounds.valid {
                let (lo, hi) = (bounds.lo, bounds.hi);
                canvas.closed(&[lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)], ink, u32::MAX, 3);
            }
        }
        last = owner;
    }
    let text = fixed_cstr(&readout);
    let width = f64::from(app().width.get());
    let half = fmin(width / 2., text.count_bytes() as f64 * 3.2 + 6.);
    let mouse = pixel(app().mouse.get());
    let pos = world(v(
        clamp(f64::from(mouse.x) + half + 16., half, width - half),
        clamp(
            f64::from(mouse.y) + 22.,
            10.,
            f64::from(app().height.get()) - 10.,
        ),
    ));
    canvas.caption(pos, text, 12, rgb(0x2b2a26), 0., false, false, true, 6);
}

fn draw_paste(canvas: &mut PlanCanvas<'_, '_>, bounds: Bounds, delta: V, segments: &[[V; 2]]) {
    let color = PALETTE.get().line;
    if segments.is_empty() {
        let size = sub(bounds.hi, bounds.lo);
        let center = add(mul(add(bounds.lo, bounds.hi), 0.5), delta);
        let corners = footprint_points(center, 0., size.x, size.y);
        for (i, &a) in corners.iter().enumerate() {
            canvas.dash(a, corners[(i + 1) % 4], color);
        }
    } else {
        canvas.paste_strokes(segments, delta, color);
    }
}

/// # Safety
/// The editor thread supplies a live DC and owns its current plan, library
/// and drawing caches. Hold off nested editor commands through the last stroke.
#[no_mangle]
pub unsafe extern "C" fn render_plan(dc: *mut c_void) {
    if dc.is_null() || !editor_available() {
        return;
    }
    let _guard = EditorGuard::enter();
    let mut rect: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: app().width.get(),
        bottom: app().height.get(),
    };
    PALETTE.set(drawing_colors(
        (if (app().printing.get() as i32) != 0 {
            null_mut::<Json>()
        } else {
            app().prefs.get()
        }),
    ));
    let previous_bg: u32 = SetDCBrushColor(dc, PALETTE.get().background);
    FillRect(dc, &raw mut rect, GetStockObject(18));
    SetDCBrushColor(dc, previous_bg);
    SetBkMode(dc, 1);
    let mut d: Draw = Draw::default();
    d.dc = dc;
    d.overlay = true;
    if (app().grid.get() as i32) != 0 && !app().printing.get() {
        let mut step: f64 = clamp(
            number(
                app().prefs.get(),
                c"displayGrid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (1000.0f64 / 25.4f64)
                } else {
                    48.0f64
                },
            ),
            0.01f64,
            12000.0f64,
        );
        while step * tool_zoom() < 16.0f64 {
            step *= 2.0f64;
        }
        let a: V = world(v(0.0f64, 0.0f64));
        let b: V = world(v(app().width.get() as f64, app().height.get() as f64));
        {
            let mut x: f64 = ceil(a.x / step) * step;
            while x <= b.x && x + step > x {
                segment(
                    &raw mut d,
                    v(x, a.y),
                    v(x, b.y),
                    if fmod(fabs(round(x / step)), 4.0f64) < 0.1f64 {
                        PALETTE.get().grid_major
                    } else {
                        PALETTE.get().grid
                    },
                    1,
                );
                x += step;
            }
        }
        {
            let mut y: f64 = ceil(a.y / step) * step;
            while y <= b.y && y + step > y {
                segment(
                    &raw mut d,
                    v(a.x, y),
                    v(b.x, y),
                    if fmod(fabs(round(y / step)), 4.0f64) < 0.1f64 {
                        PALETTE.get().grid_major
                    } else {
                        PALETTE.get().grid
                    },
                    1,
                );
                y += step;
            }
        }
    }
    d.overlay = false;
    sheet_outline(dc);
    crate::renovation::draw_floor(|| unsafe { draw_all(&mut d) });
    d.overlay = true;
    crate::renovation::draw_on_plan(dc);
    crate::redlines::draw_on_plan(dc);
    if app().printing.get() {
        return;
    }
    d.selected = false;
    if app().tool.get() == PAINT_TOOL {
        // SAFETY: the guard holds the active drawing, graph and catalog
        // through the hover pass. Only matched owners can request extents.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
        paint_overlay(
            &mut PlanCanvas::bind(&mut d),
            drawing,
            library,
            faces,
            |item| unsafe { active_extent(library, drawing, item) },
        );
    }
    if (app().corner_hover.get() as i32) != 0 && app().drag.get() == 0 {
        if let Some(q) = preview_corner(
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
            app().variant.get() == TRIM_QUOIN,
            app().mouse.get(),
        ) {
            d.dash = 1;
            path(&raw mut d, &q, true, PALETTE.get().line, 4294967295u32, 1);
            d.dash = 0;
            disk_plan(
                &raw mut d,
                q[1],
                fmax(2.0f64, 5.0f64 / tool_zoom()),
                PALETTE.get().line,
                4294967295u32,
                2,
            );
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(app().cad_points.get()) {
            {
                let o: *mut Json = at(app().cad_points.get(), i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let c: V = xy(o);
                let mut a: V = v(4.0f64 / tool_zoom(), 4.0f64 / tool_zoom());
                segment(&raw mut d, sub(c, a), add(c, a), PALETTE.get().line, 1);
                a.x = -a.x;
                segment(&raw mut d, sub(c, a), add(c, a), PALETTE.get().line, 1);
            }
            i += 1;
        }
    }
    if dim_tool(app().variant.get()) {
        let opts: *mut Json = app().tool_options.get();
        let q: V = if app().drag.get() == 1 {
            app().end.get()
        } else {
            (if !get(opts, c"b".as_ptr().cast_mut()).is_null()
                || get(opts, c"cursor".as_ptr().cast_mut()).is_null()
            {
                app().mouse.get()
            } else {
                pt(opts, c"cursor".as_ptr().cast_mut())
            })
        };
        if let Some(rows) = unsafe { preview_dimensions(q) } {
            let lib = unsafe { PlanRef::from_raw(scene_library().data) };
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let mut canvas = unsafe { PlanCanvas::bind(&mut d) };
            for row in rows {
                let layout = DimensionLayout::new(lib, drawing, row.view());
                draw_dimension(&mut canvas, &layout, true);
            }
        }
    }
    if ((note_sketch() as i32) != 0
        || (note_body(app().variant.get()) as i32) != 0
        || app().variant.get() == NOTE_POINT
        || app().variant.get() == NOTE_MARK
        || app().variant.get() == NOTE_LIST)
        && app().edit_mode.get() == 0
    {
        if let Some(draft) = preview_annotation() {
            let mut numbers = json::Owned::empty_object();
            numbers.edit().set_number(draft.view().id(), 1.);
            d.selected = true;
            annotation_plan(
                &mut PlanCanvas::bind(&mut d),
                PlanRef::from_raw(app().lib.get().data),
                PlanRef::from_raw(plan()),
                draft.view(),
                numbers.view(),
                FaceView::from_raw(app().faces.as_ptr()),
            );
            d.selected = false;
        }
    }
    if cad_picking() {
        let options = PlanRef::from_raw(app().tool_options.get());
        if options.has(c"hover") {
            let drawing = PlanRef::from_raw(plan());
            let lib = PlanRef::from_raw(scene_library().data);
            let target = drawing.field(c"cadShapes").find_id(options.text(c"hover"));
            let level = drawing.field(c"levels").at(app().level.get()).id();
            if target.is(c"levelId", level) && !group_locked(lib, drawing, c"cadShapes", target) {
                if let Some(mut preview) = target.duplicate() {
                    let mut edit = preview.edit();
                    edit.set_text(c"color", c"#d97706");
                    edit.set_text(c"dash", c"dashed");
                    edit.set_number(c"weight", fmax(2., target.number(c"weight", 1.) + 1.));
                    edit.unset(c"fill");
                    edit.unset(c"imageId");
                    draw_cad_shape(&mut PlanCanvas::bind(&mut d), drawing, preview.view());
                }
            }
        }
    }
    if (cad_drawing() as i32) != 0
        && (!app().sketch.get().is_null() || !app().arc_track.get().is_null())
    {
        cad_overlay(&mut PlanCanvas::bind(&mut d));
    }
    if app().variant.get() == CAD_STRETCH
        && (!get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
            || app().drag.get() == DRAG_CAD)
    {
        let box_: bool = (get(app().tool_options.get(), c"a".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        let delta: V = if app().drag.get() == DRAG_CAD {
            sub(app().end.get(), app().start.get())
        } else {
            v(0.0f64, 0.0f64)
        };
        let a: V = if (box_ as i32) != 0 {
            add(
                pt(app().tool_options.get(), c"a".as_ptr().cast_mut()),
                delta,
            )
        } else {
            app().start.get()
        };
        let b: V = if (box_ as i32) != 0 {
            add(
                pt(app().tool_options.get(), c"b".as_ptr().cast_mut()),
                delta,
            )
        } else {
            app().end.get()
        };
        let mut q: [V; 4] = [a, v(a.x, b.y), b, v(b.x, a.y)];
        d.dash = 1;
        path(&raw mut d, &q, true, PALETTE.get().line, 4294967295u32, 1);
        d.dash = 0;
        if box_ {
            let c: V = mul(add(a, b), 0.5f64);
            let step: f64 = 1.0f64 / tool_zoom();
            footprint(
                c,
                0.0f64,
                11.0f64 * step,
                11.0f64 * step,
                &raw mut q as *mut V,
            );
            path(
                &raw mut d,
                &q,
                true,
                PALETTE.get().line,
                ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16)),
                1,
            );
            {
                let mut i: i32 = 0;
                while i < 2 {
                    {
                        let u: V = if i != 0 {
                            v(0.0f64, 3.0f64 * step)
                        } else {
                            v(3.0f64 * step, 0.0f64)
                        };
                        segment(&raw mut d, sub(c, u), add(c, u), PALETTE.get().line, 1);
                    }
                    i += 1;
                }
            }
            if length(delta) > 0.05f64
                && (option(
                    app().prefs.get(),
                    c"temporaryDimensions".as_ptr().cast_mut(),
                    true,
                ) as i32)
                    != 0
            {
                PlanCanvas::bind(&mut d).dimension(
                    PlanRef::from_raw(plan()),
                    app().start.get(),
                    app().end.get(),
                    (-18i32 as f64) * step,
                );
            }
        }
    }
    if app().variant.get() == CAD_INSERT_BLOCK {
        if let Some(mut draft) = PlanRef::from_raw(app().tool_options.get()).duplicate() {
            let position = if app().snap_active.get() {
                app().snapped.get()
            } else {
                app().mouse.get()
            };
            draft.edit().set_point(c"at", position);
            d.selected = true;
            draw_block(
                &mut PlanCanvas::bind(&mut d),
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().lib.get().data),
                PlanRef::from_raw(plan()),
                draft.view(),
            );
            d.selected = false;
        }
    }
    plan_guides(
        &mut PlanCanvas::bind(&mut d),
        PlanRef::from_raw(app().prefs.get()),
    );
    if (app().drag.get() == 1 || app().variant.get() == CAM_WALL)
        && app().variant.get() >= CAM_PLACE
        && app().variant.get() <= CAM_WALL
    {
        let a: V = if app().drag.get() == 1 {
            app().start.get()
        } else {
            app().mouse.get()
        };
        let b: V = if app().drag.get() == 1 {
            app().end.get()
        } else {
            a
        };
        if let Some(preview) = preview_camera(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(floor_data()),
            FaceView::from_raw(app().faces.as_ptr()),
            app().variant.get(),
            a,
            b,
        ) {
            if let Some([a, b]) = preview.edge {
                segment(&raw mut d, a, b, PALETTE.get().line, 4);
            }
            d.selected = true;
            camera_marker(
                &mut PlanCanvas::bind(&mut d),
                PlanRef::from_raw(plan()),
                preview.row.view(),
                true,
            );
            d.selected = false;
        }
    }
    if (plane_pending() as i32) != 0
        && !get(app().tool_options.get(), c"firstPt".as_ptr().cast_mut()).is_null()
    {
        let x: V = pt(app().tool_options.get(), c"firstPt".as_ptr().cast_mut());
        let mut y: V = if (app().snap_active.get() as i32) != 0 {
            app().snapped.get()
        } else {
            app().mouse.get()
        };
        if app().variant.get() == GABLE_LINE {
            y = gable_target(x, y, keydown(17));
        }
        segment(&raw mut d, x, y, PALETTE.get().line, 2);
    } else if plane_pending() {
        let a: V = pt(app().tool_options.get(), c"a".as_ptr().cast_mut());
        let b: V = pt(app().tool_options.get(), c"b".as_ptr().cast_mut());
        let mut u: V = perp(unit(sub(b, a)));
        let mut h: f64 = dot(
            sub(
                if (app().snap_active.get() as i32) != 0 {
                    app().snapped.get()
                } else {
                    app().mouse.get()
                },
                a,
            ),
            u,
        );
        if h < 0.0f64 {
            u = mul(u, -1i32 as f64);
            h = -h;
        }
        let over: f64 = if app().variant.get() == CEILING_PLANE {
            0.0f64
        } else {
            plane_overhang_for(PlanRef::from_raw(plan()), app().roof_preset.get())
        };
        let q = [
            sub(a, mul(u, over)),
            sub(b, mul(u, over)),
            add(b, mul(u, h)),
            add(a, mul(u, h)),
        ];
        if app().variant.get() == CEILING_PLANE && h >= 6.0f64 {
            draw_ceiling_slope(
                &mut PlanCanvas::bind(&mut d),
                &q,
                plane_pitch_for(PlanRef::from_raw(plan()), app().roof_preset.get(), true),
                PALETTE.get().line,
            );
        } else {
            path(&raw mut d, &q, true, PALETTE.get().line, 4294967295u32, 2);
            dashed(&raw mut d, a, b, PALETTE.get().line);
        }
    }
    if !app().sketch.get().is_null() && run_drawing() {
        let sketch = PlanRef::from_raw(app().sketch.get());
        let drawing = PlanRef::from_raw(plan());
        let lib = PlanRef::from_raw(scene_library().data);
        let level = drawing.field(c"levels").at(app().level.get()).id();
        let mut canvas = PlanCanvas::bind(&mut d);
        if let Some(preview) = draft_run(
            lib,
            drawing,
            level,
            run_kind(app().variant.get()),
            sketch,
            app().end.get(),
            app().drag_shift.get(),
            app().drag_ctrl.get(),
        ) {
            run_plan(&mut canvas, lib, drawing, preview.view(), 0, true);
        }
        if sketch.count() > 0 {
            let width = 7. / tool_zoom();
            let mark = footprint_points(sketch.at(0).xy(), 0., width, width);
            let ink = PALETTE.get().line;
            canvas.polygon(&mark, ink, ink);
        }
    } else if count(app().sketch.get()) != 0 && !cad_drawing() && !note_sketch() {
        let mut q: [V; 1025] = [V::default(); 1025];
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count(app().sketch.get()) {
                if n < 1024 {
                    q[{
                        let old = n;
                        n += 1;
                        old
                    } as usize] = xy(at(app().sketch.get(), i));
                }
                i += 1;
            }
        }
        let site_drawing: bool = site_sketch();
        q[{
            let old = n;
            n += 1;
            old
        } as usize] = if (site_drawing as i32) != 0 {
            app().end.get()
        } else {
            (if (app().snap_active.get() as i32) != 0 {
                app().snapped.get()
            } else {
                app().mouse.get()
            })
        };
        if site_drawing {
            if let Some(mut points) = PlanRef::from_raw(app().sketch.get()).duplicate() {
                let last = q[(n - 1) as usize];
                if dist(last, q[(n - 2) as usize]) > 0.01 {
                    points.edit().append_owned(owned_point(last));
                }
                if points.view().count() >= 2 {
                    site_preview_plan(
                        &mut PlanCanvas::bind(&mut d),
                        SurfaceLookup::active(plan()),
                        points.view(),
                        app().variant.get(),
                    );
                }
            }
            if (app().sketch_closed.get() as i32) != 0 && n >= 3 {
                dashed(&raw mut d, q[(n - 1) as usize], q[0], PALETTE.get().line);
            }
            if (n > 3
                && (site_closes() as i32) != 0
                && dist(q[(n - 1) as usize], q[0]) * tool_zoom() < 10.0f64)
            {
                let mut ring0: [V; 16] = [V::default(); 16];
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[V; 16]>() / size_of::<V>()) as i32)) {
                        ring0[i as usize] = add(
                            q[0],
                            rotate(
                                v(8.0f64 / tool_zoom(), 0.0f64),
                                ((2.0f64 * 3.141592653589793f64 * (i as f64))
                                    / (((size_of::<[V; 16]>() / size_of::<V>()) as i32) as f64)),
                            ),
                        );
                        i += 1;
                    }
                }
                path(&raw mut d, &ring0, true, rgb(1483594u32), 4294967295u32, 2);
            }
            if dist(q[(n - 1) as usize], q[(n - 2) as usize]) > 1.0f64
                && (option(
                    app().prefs.get(),
                    c"temporaryDimensions".as_ptr().cast_mut(),
                    true,
                ) as i32)
                    != 0
            {
                PlanCanvas::bind(&mut d).dimension(
                    PlanRef::from_raw(plan()),
                    q[(n - 2) as usize],
                    q[(n - 1) as usize],
                    (-15i32 as f64) / tool_zoom(),
                );
            }
        }
        path(
            &raw mut d,
            vertex_prefix(&q, n),
            !site_drawing && (app().sketch_closed.get() as i32) != 0 && n >= 3,
            PALETTE.get().line,
            4294967295u32,
            2,
        );
        {
            let mut i: i32 = 0;
            while i < n - 1 {
                {
                    let mut box_: [V; 4] = [V::default(); 4];
                    footprint(
                        q[i as usize],
                        0.0f64,
                        7.0f64 / tool_zoom(),
                        7.0f64 / tool_zoom(),
                        &raw mut box_ as *mut V,
                    );
                    path(
                        &raw mut d,
                        &box_,
                        true,
                        PALETTE.get().line,
                        (if i != 0 {
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16))
                        } else {
                            PALETTE.get().line
                        }),
                        1,
                    );
                }
                i += 1;
            }
        }
    }
    if !app().draft_path.get().is_null() {
        draft_walk(
            &mut PlanCanvas::bind(&mut d),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().draft_path.get()),
            app().end.get(),
        );
    }
    let zoom = tool_zoom();
    let grip = (2. * f64::from(PALETTE.get().handle_size) + 1.) / zoom;
    let drawing = PlanRef::from_raw(plan());
    let library = PlanRef::from_raw(scene_library().data);
    let selected_item = live_selection(
        drawing,
        PlanRef::from_raw(app().room_refs.get()),
        PlanRef::from_raw(app().preview_member.get()),
        app().sel.get(),
    );
    let prefs = PlanRef::from_raw(app().prefs.get());
    let single = app().tool.get() == SELECT_TOOL && selection_count() == 1;
    let dimensions = prefs.option(c"temporaryDimensions", true);
    // Copy vertices before drawing so a site preview can refresh its cache.
    let mut handles = if single && !app().printing.get() {
        selected_handles(selected_item)
    } else {
        PathHandles::default()
    };
    let cad_item =
        selection_count() == 1 && selected_cad(drawing, app().level.get(), selected_item);
    draw_path_handles(
        &mut PlanCanvas::bind(&mut d),
        drawing,
        library,
        selected_item,
        &handles,
        cad_item,
        dimensions,
        grip,
        zoom,
    );
    if single && dimensions {
        let gaps = dimension_clearances(drawing, app().sel.get(), zoom);
        let ink = PALETTE.get().line;
        let mut canvas = unsafe { PlanCanvas::bind(&mut d) };
        for gap in gaps {
            let a = add(gap.a, gap.shift);
            let b = add(gap.b, gap.shift);
            let size = fmin(7. / zoom, gap.value / 3.);
            canvas.line(a, b, ink, 1);
            canvas.head(a, b, c"arrow", size, ink, 1);
            canvas.head(b, a, c"arrow", size, ink, 1);
            if length(gap.shift) > 0.001 {
                canvas.line(gap.a, a, ink, 1);
                canvas.line(gap.b, b, ink, 1);
            }
            canvas.caption(
                mul(add(a, b), 0.5),
                fixed_cstr(&gap.label),
                13,
                ink,
                0.,
                true,
                false,
                true,
                6,
            );
        }
    }
    let selected_dim = selection_count() == 1
        && drawing
            .field(c"dimensions")
            .child_index(app().sel.get())
            .is_some();
    let porch_steps = unsafe { current_steps() };
    let grips = grip_ends(selected_item)
        .filter(|_| !selected_dim && porch_steps.is_none() && selection_count() == 1);
    let (grip_a, grip_b) =
        grips.unwrap_or_else(|| (selected_item.point(c"a"), selected_item.point(c"b")));
    if selected_dim {
        if !app().printing.get() {
            let handles = dimension_handles(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                selected_item,
                app().dim_extensions.get(),
            );
            let mut canvas = PlanCanvas::bind(&mut d);
            for (code, point) in handles {
                draw_dim_handle(&mut canvas, code, point);
            }
        }
    } else if let Some((a, b)) = grips {
        let indicators = PlanRef::from_raw(app().prefs.get()).option(c"startEndIndicators", true);
        let palette = PALETTE.get();
        let mut canvas = PlanCanvas::bind(&mut d);
        for (point, indicator) in [(b, palette.selected_edge), (a, palette.secondary)] {
            let fill = if indicators {
                indicator
            } else {
                palette.handle
            };
            canvas.polygon(&footprint_points(point, 0., grip, grip), palette.line, fill);
        }
        if selected_item.has(c"thickness") {
            PlanCanvas::bind(&mut d).dimension(drawing, a, b, -20. / tool_zoom());
        }
    }
    let stair_selected = selection_count() == 1
        && selected_item.has(c"type")
        && drawing
            .field(c"stairs")
            .find_id(selected_item.id())
            .same_node(selected_item);
    if !app().printing.get() && app().drag.get() == 0 && stair_selected {
        stair_dimensions(
            &mut PlanCanvas::bind(&mut d),
            drawing,
            selected_item,
            stair_profile(drawing, selected_item),
        );
    }
    if !app().printing.get() && app().drag.get() == 0 {
        let walls = PlanRef::from_raw(plan()).field(c"walls");
        let wall = walls.resolve_child(app().sel.get());
        if let Some(curve) = WallChain::read(walls, wall) {
            arc_readout(
                &mut PlanCanvas::bind(&mut d),
                drawing,
                curve.center,
                curve.points[0],
                curve.sweep,
                wall.num(c"thickness"),
            );
        }
    }
    if !app().printing.get()
        && selection_count() == 1
        && (selected_item.has(c"from") || selected_item.has(c"catalogId"))
    {
        circuit_overlay(
            &mut PlanCanvas::bind(&mut d),
            library,
            drawing,
            selected_item,
        );
    }
    let mut canvas = PlanCanvas::bind(&mut d);
    if let Some(steps) = porch_steps {
        steps.lines(|a, b| canvas.line(v(a.x, a.z), v(b.x, b.z), PALETTE.get().selected_edge, 2));
    }
    let group_center = with_grips(|view, _| {
        let center = view.grips.box_.valid.then_some(view.grips.center);
        draw_grips(&mut canvas, view, grip, tool_zoom());
        center
    });
    if selection_count() == 1
        && !app().printing.get()
        && catalog_definition(library, selected_item)
            .field(c"electrical")
            .is(c"mount", c"wall")
    {
        let height = selected_item.num(c"elevation") + 0.5 * selected_item.num(c"height");
        let value = plan_length_text(drawing, height);
        let label = CString::new(format!("{value} AFF")).unwrap_or_default();
        let pos = sub(
            connection_anchor(library, selected_item),
            rotate(v(0., 4. + 8. / tool_zoom()), selected_item.num(c"rotation")),
        );
        canvas.label(pos, &label, 10, PALETTE.get().line);
    }
    if app().bending.get() {
        bending_wall(&mut PlanCanvas::bind(&mut d), drawing);
    }
    if app().edit_mode.get() == POSITION_PASTE {
        let outline = app().paste.get();
        if outline.placed && outline.box_.valid && app().drag.get() == 0 && !app().chorded.get() {
            // SAFETY: the editor owns the trace until the next clipboard change.
            let segments = unsafe { PasteTrace::snapshot(&outline) };
            draw_paste(
                &mut PlanCanvas::bind(&mut d),
                outline.box_,
                outline.delta,
                &segments,
            );
        }
    } else if app().variant.get() == FRAME_REF
        && app().drag.get() == 0
        && app().edit_mode.get() == 0
    {
        let point = snap_position(app().mouse.get(), false, keydown(17), keydown(83), false);
        d.selected = true;
        frame_line_plan(
            &mut PlanCanvas::bind(&mut d),
            FrameSymbol::Reference,
            point,
            point,
            true,
        );
        d.selected = false;
    } else if app().variant.get() == WALL_REGION
        && app().edit_mode.get() == 0
        && !app().chorded.get()
        && (app().drag.get() == 0 || app().drag.get() == 1)
    {
        let a: V = if app().drag.get() != 0 {
            app().start.get()
        } else {
            app().mouse.get()
        };
        let b: V = if app().drag.get() != 0 {
            app().end.get()
        } else {
            a
        };
        let drawing = PlanRef::from_raw(plan());
        let lib = PlanRef::from_raw(app().lib.get().data);
        let wall = region_host(lib, drawing, app().level.get(), a, tool_zoom());
        if let Some(draft) = covered_face(lib, drawing, wall, a, b, dist(a, b) * tool_zoom() < 4.) {
            let mut canvas = PlanCanvas::bind(&mut d);
            let region = draft.view();
            region_linework(&mut canvas, drawing, wall, region, PALETTE.get().line);
            if !region.flag(c"full") {
                let [start, end] = [c"s0", c"s1"].map(|key| wall.along(region.num(key)));
                canvas.dimension(drawing, start, end, -18. / tool_zoom());
            }
        }
    } else if (roof_placement() as i32) != 0
        && app().variant.get() != CEILING_PLANE
        && app().variant.get() != ROOF_PLANE
        && app().edit_mode.get() == 0
        && !app().chorded.get()
        && (app().drag.get() == 0 || app().drag.get() == 1)
    {
        let a: V = if app().drag.get() != 0 {
            app().start.get()
        } else {
            snap_position(app().mouse.get(), false, keydown(17), keydown(83), false)
        };
        let b: V = if app().drag.get() != 0 {
            app().end.get()
        } else {
            a
        };

        let drawing = PlanRef::from_raw(plan());
        let draft = opening_draft(
            drawing,
            app().level.get(),
            app().variant.get(),
            app().roof_preset.get(),
            a,
            b,
        );
        roof_opening_preview(
            &mut PlanCanvas::bind(&mut d),
            drawing,
            draft,
            a,
            PALETTE.get().line,
        );
    } else if (opening_tool() as i32) != 0
        && app().edit_mode.get() == 0
        && !app().chorded.get()
        && (app().drag.get() == 0 || app().drag.get() == 1)
    {
        let dragging = app().drag.get() != 0;
        let pos = if dragging {
            app().start.get()
        } else {
            app().mouse.get()
        };
        let candidate =
            OpeningTool::active().plan_candidate(pos, dragging.then(|| app().end.get()));
        let draft = candidate.preview();
        if !draft.is_null() {
            let wall = candidate.wall;
            let axis = unit(wall.direction());
            let bounds = footprint_points(
                wall.along(draft.num(c"offset")),
                atan2(axis.y, axis.x),
                draft.num(c"width"),
                wall.num(c"thickness") + 2.,
            );
            let mut canvas = PlanCanvas::bind(&mut d);
            if candidate.can_drag() {
                let source = FloorPlan::current(drawing);
                canvas.with_selection(true, |canvas| opening_symbol(canvas, source, wall, draft));
            }
            let ink = if candidate.fit {
                PALETTE.get().line
            } else {
                194 | 65 << 8 | 45 << 16
            };
            canvas.path(&bounds, true, ink, u32::MAX, 2);
        }
    } else if app().tool.get() == STAIR
        && app().edit_mode.get() == 0
        && !app().chorded.get()
        && (app().drag.get() == 0 || app().drag.get() == 1)
    {
        let a: V = if app().drag.get() != 0 {
            app().start.get()
        } else {
            (if (app().snap_active.get() as i32) != 0 {
                app().snapped.get()
            } else {
                app().mouse.get()
            })
        };
        let b: V = if app().drag.get() != 0 {
            app().end.get()
        } else {
            a
        };
        let dragging = app().drag.get() != 0;
        let freehand = if dragging {
            app().drag_ctrl.get()
        } else {
            keydown(17)
        };
        if let Some(draft) = editor_stair_draft(a, b, freehand, dragging && app().press_alt.get()) {
            let stair = draft.view();
            let layout = stair_profile(drawing, stair);
            d.selected = true;
            draw_stair_layout(&mut PlanCanvas::bind(&mut d), drawing, stair, false, layout);
            d.selected = false;
            let mut canvas = PlanCanvas::bind(&mut d);
            stair_label(
                &mut canvas,
                drawing,
                stair,
                layout,
                layout.box_.hi.y + 32. / tool_zoom(),
            );
            if dragging
                && dist(a, b) >= 12.
                && app().variant.get() != STAIR_KIND
                && matches!(app().stair_kind.get(), 0 | 6)
            {
                canvas.dimension(
                    drawing,
                    mul(add(layout.bottom[0], layout.bottom[1]), 0.5),
                    mul(add(layout.top[0], layout.top[1]), 0.5),
                    stair.num(c"width") * 0.5 + 10. / tool_zoom(),
                );
            }
        }
    } else if app().drag.get() == 1 || (app().chain.get() as i32) != 0 {
        let a: V = app().start.get();
        let b: V = app().end.get();
        if app().tool.get() == SELECT_TOOL
            && (app().sel.get().is_null()
                || app().marquee.get() != 0
                || app().edit_mode.get() == ZOOM_REGION)
        {
            let rect0: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            path(
                &raw mut d,
                &rect0,
                true,
                PALETTE.get().line,
                4294967295u32,
                1,
            );
        } else if app().tool.get() == SELECT_TOOL && !selected_item.is_null() {
            let drag = ShapeDrag::active(b);
            if let Some(center) = group_center {
                group_preview(
                    &mut PlanCanvas::bind(&mut d),
                    center,
                    a,
                    b,
                    prefs,
                    |motion, copy| {
                        // SAFETY: this guarded pass owns the temporary selection
                        // and layout caches. Only copied vertices reach Windows.
                        let editor = app();
                        let slots = unsafe { selection_slots(drawing, &editor) };
                        group_shapes(
                            drawing,
                            slots.into_iter().flatten(),
                            motion,
                            copy,
                            |row| unsafe { active_extent(library, drawing, row) },
                        )
                    },
                );
            } else if selection_count() == 1
                && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                && find_id(
                    get(plan(), c"walls".as_ptr().cast_mut()),
                    id(app().sel.get()),
                ) == app().sel.get()
            {
                wall_preview(
                    &mut PlanCanvas::bind(&mut d),
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(app().prefs.get()),
                    a,
                    b,
                );
            } else if selection_count() == 1 && solar_source(app().sel.get()) == app().sel.get() {
                let draft: *mut Json = copy(app().sel.get());
                solar_move(draft, a, b, app().handle.get());
                let start: V = pt(draft, c"at".as_ptr().cast_mut());
                let head: V = solar_head(draft);
                segment(&raw mut d, start, head, PALETTE.get().line, 2);
                disk_plan(
                    &raw mut d,
                    head,
                    5.0f64 / fmax(0.01f64, tool_zoom()),
                    PALETTE.get().line,
                    PALETTE.get().handle,
                    1,
                );
                drop(draft);
            } else if selection_count() == 1
                && !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"target".as_ptr().cast_mut()).is_null()
            {
                let camera = PlanRef::from_raw(app().sel.get());
                if let Some(change) =
                    CameraMove::between(camera, app().handle.get(), a, b, app().drag_shift.get())
                {
                    if let Some(mut draft) = camera.duplicate() {
                        change.preview(draft.edit());
                        d.selected = true;
                        camera_marker(
                            &mut PlanCanvas::bind(&mut d),
                            PlanRef::from_raw(plan()),
                            draft.view(),
                            true,
                        );
                        d.selected = false;
                    }
                }
            } else if selection_count() == 1
                && movable_annotation(PlanRef::from_raw(plan()), app().sel.get()).is_some()
            {
                let drawing = PlanRef::from_raw(plan());
                if let Some(draft) = note_drag_preview(
                    drawing,
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_shift.get(),
                ) {
                    let nums = annotation_numbers(drawing);
                    d.selected = true;
                    annotation_plan(
                        &mut PlanCanvas::bind(&mut d),
                        PlanRef::from_raw(app().lib.get().data),
                        drawing,
                        draft.view(),
                        nums.view(),
                        FaceView::from_raw(app().faces.as_ptr()),
                    );
                    d.selected = false;
                }
            } else if stair_selected {
                if let Some(mut draft) = selected_item.duplicate() {
                    if drag.handle > GRIP_MOVE && drag.handle < GRIP_END {
                        if let Some(change) = drag.prepare(library, drawing, prefs, selected_item) {
                            change.apply(draft.edit());
                        }
                    } else {
                        draft.edit().set_xy(add(selected_item.xy(), sub(b, a)));
                    }
                    d.selected = true;
                    let layout = stair_profile(drawing, draft.view());
                    draw_stair_layout(
                        &mut PlanCanvas::bind(&mut d),
                        drawing,
                        draft.view(),
                        false,
                        layout,
                    );
                    d.selected = false;
                    stair_dimensions(&mut PlanCanvas::bind(&mut d), drawing, draft.view(), layout);
                }
            } else if selected_item.has(c"src")
                && !imported_source(drawing, selected_item).is_null()
            {
                if let Some(mut draft) = selected_item.duplicate() {
                    if matches!(drag.handle, GRIP_ROTATE | GRIP_EDGE) {
                        if let Some(change) = drag.prepare(library, drawing, prefs, selected_item) {
                            change.apply(draft.edit());
                        }
                    } else {
                        ItemTransform::resolve(library, drawing, selected_item).apply(
                            draft.edit(),
                            Transform {
                                delta: sub(b, a),
                                ..Default::default()
                            },
                        );
                    }
                    d.selected = true;
                    let mut remaining = IMPORT_DRAW_LIMIT;
                    draw_import(
                        &mut PlanCanvas::bind(&mut d),
                        drawing,
                        draft.view(),
                        Some(&mut remaining),
                    );
                    d.selected = false;
                }
            } else if selected_item.has(c"def") && selected_item.has(c"at") {
                if let Some(mut draft) = selected_item.duplicate() {
                    if drag.handle == GRIP_ROTATE {
                        if let Some(change) = drag.prepare(library, drawing, prefs, selected_item) {
                            change.apply(draft.edit());
                        }
                    } else {
                        ItemTransform::resolve(library, drawing, selected_item).apply(
                            draft.edit(),
                            Transform {
                                delta: sub(b, a),
                                ..Default::default()
                            },
                        );
                    }
                    d.selected = true;
                    draw_block(
                        &mut PlanCanvas::bind(&mut d),
                        library,
                        PlanRef::from_raw(app().lib.get().data),
                        drawing,
                        draft.view(),
                    );
                    d.selected = false;
                }
            } else if cad_item {
                if let Some(mut draft) = selected_item.duplicate() {
                    let change = CadDrag::new(library, drawing, prefs, selected_item, drag);
                    if change.apply(draft.edit()) {
                        d.selected = true;
                        draw_cad_shape(&mut PlanCanvas::bind(&mut d), drawing, draft.view());
                        d.selected = false;
                        if prefs.option(c"temporaryDimensions", true) {
                            let row = draft.view();
                            let points = row.field(c"pts");
                            let c = points.at(0).xy();
                            let offset = -18. / tool_zoom();
                            if row.is(c"kind", c"line") {
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    c,
                                    points.at(1).xy(),
                                    offset,
                                );
                            } else if row.flag(c"box") || row.flag(c"rect") {
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    c,
                                    points.at(1).xy(),
                                    offset,
                                );
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    points.at(1).xy(),
                                    points.at(2).xy(),
                                    offset,
                                );
                            } else if (GRIP_EDGE..GRIP_END).contains(&drag.handle) {
                                let axis = if drag.handle == GRIP_EDGE {
                                    v(row.number(c"rx", row.num(c"r")), 0.)
                                } else {
                                    v(0., row.num(c"ry"))
                                };
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    c,
                                    add(c, rotate(axis, row.num(c"rot"))),
                                    0.,
                                );
                            }
                        }
                    }
                }
            } else if app().handle.get() == GRIP_SITE_GATE {
                let radius = gate_radius(PlanRef::from_raw(app().prefs.get()), tool_zoom());
                if let Some(mut draft) = PlanRef::from_raw(app().sel.get()).duplicate() {
                    if let Some(index) = relocate_gate(draft.edit(), a, b, radius) {
                        d.selected = true;
                        fence_plan(&mut PlanCanvas::bind(&mut d), draft.view());
                        d.selected = false;
                        dashed(
                            &raw mut d,
                            b,
                            gate_point(draft.view(), index),
                            PALETTE.get().line,
                        );
                    }
                }
            } else if app().handle.get() == GRIP_SITE_REFERENCE {
                dashed(&raw mut d, a, b, PALETTE.get().line);
                elevation_mark(
                    &mut PlanCanvas::bind(&mut d),
                    b,
                    6.0f64 / tool_zoom(),
                    PALETTE.get().line,
                    true,
                );
            } else if app().handle.get() == GRIP_SITE_RADIUS {
                let center = selected_item.point(c"c");
                let radius = clamp(round(dist(b, center)), 6., 1000000.);
                let path = site_marker::<48>(center, radius);
                let mut canvas = PlanCanvas::bind(&mut d);
                canvas.closed(&path, PALETTE.get().line, u32::MAX, 2);
                canvas.dimension(drawing, center, path[0], 0.);
            } else if drag.handle > GRIP_MOVE && drag.handle < GRIP_END {
                if let Some(mut draft) = selected_item.duplicate() {
                    if drag
                        .prepare(library, drawing, prefs, selected_item)
                        .is_some_and(|change| change.apply(draft.edit()))
                    {
                        let wall = drawing
                            .field(c"walls")
                            .find_id(draft.view().text(c"wallId"));
                        if !wall.is_null() {
                            opening_symbol(
                                &mut PlanCanvas::bind(&mut d),
                                FloorPlan::current(drawing),
                                wall,
                                draft.view(),
                            );
                        } else {
                            let row = draft.view();
                            let pos = row.xy();
                            let q = footprint_points(
                                pos,
                                row.num(c"rotation"),
                                row.num(c"width"),
                                row.num(c"depth"),
                            );
                            path(&mut d, &q, true, PALETTE.get().line, u32::MAX, 2);
                            preview_supported_items(
                                &mut PlanCanvas::bind(&mut d),
                                library,
                                drawing,
                                draft.view(),
                            );
                            if drag.handle == GRIP_ROTATE {
                                dashed(&mut d, pos, b, PALETTE.get().line);
                            } else {
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    q[0],
                                    q[1],
                                    -14. / tool_zoom(),
                                );
                                PlanCanvas::bind(&mut d).dimension(
                                    drawing,
                                    q[1],
                                    q[2],
                                    -14. / tool_zoom(),
                                );
                            }
                        }
                    }
                }
            } else if !app().drag_copy.get()
                && selected_item.has(c"from")
                && selected_item.has(c"to")
                && entity_location(drawing, selected_item)
                    .is_some_and(|(group, _)| group == c"wires")
            {
                if let (Some(bow), Some(mut draft)) = (
                    wire_bow(library, drawing, selected_item, b),
                    selected_item.duplicate(),
                ) {
                    draft.edit().set_number(c"bow", bow);
                    d.selected = true;
                    connection_plan(
                        &mut PlanCanvas::bind(&mut d),
                        library,
                        drawing,
                        draft.view(),
                    );
                    d.selected = false;
                }
            } else if !app().drag_copy.get()
                && !app().drag_ctrl.get()
                && (is(
                    device_meta(app().sel.get()),
                    c"mount".as_ptr().cast_mut(),
                    c"wall".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                let item = PlanRef::from_raw(app().sel.get());
                if let Some(mount) = device_move(item, b) {
                    if let Some(mut draft) = item.duplicate() {
                        mount.apply(draft.edit());
                        d.selected = true;
                        catalog_symbol(&mut PlanCanvas::bind(&mut d), library, draft.view());
                        d.selected = false;
                    }
                }
            } else if selected_item.has(c"wallId") && selected_item.has(c"s0") {
                preview_region_move(&mut PlanCanvas::bind(&mut d), drawing, selected_item, a, b);
            } else if selected_item.has(c"wallId")
                && !selected_item.is_null()
                && drawing
                    .field(c"openings")
                    .find_id(selected_item.id())
                    .same_node(selected_item)
            {
                preview_opening_move(
                    &mut PlanCanvas::bind(&mut d),
                    FloorPlan::current(drawing),
                    selected_item,
                    a,
                    b,
                    app().drag_copy.get(),
                );
            } else if !get(app().sel.get(), c"at".as_ptr().cast_mut()).is_null()
                && room_index(app().sel.get()) >= 0
                && !automatic_room(app().sel.get())
            {
                let source = FloorPlan::current(drawing);
                if let Some(room) = source.room(room_index(app().sel.get())) {
                    if let Some(mut draft) = room.row.view().duplicate() {
                        let change = room_label_move(room.row.view(), sub(b, a));
                        change.apply(draft.edit());
                        room.draw(&mut PlanCanvas::bind(&mut d), Some(draft.view()));
                    }
                }
            } else if selected_dim {
                if let Some(layout) = unsafe { drag_preview(app().handle.get(), sub(b, a), b) } {
                    let mut canvas = unsafe { PlanCanvas::bind(&mut d) };
                    draw_dimension(&mut canvas, &layout, true);
                }
            } else if !handles.points.is_empty() && handles.run {
                if let Some(draft) = RunDrawing::new(library, drawing, prefs).dragged(
                    selected_item,
                    drag,
                    keydown(83),
                ) {
                    run_plan(
                        &mut PlanCanvas::bind(&mut d),
                        library,
                        drawing,
                        draft.view(),
                        0,
                        true,
                    );
                }
            } else if !handles.points.is_empty()
                && selected_item.has(c"speed")
                && selected_item.has(c"points")
            {
                let selected = drawing.field(c"walkPaths").resolve_child(app().sel.get());
                if let Some(draft) = dragged_walk(library, drawing, selected, drag) {
                    draw_walk(
                        &mut PlanCanvas::bind(&mut d),
                        drawing,
                        draft.view(),
                        true,
                        PlanRef::empty(),
                    );
                }
            } else if !handles.points.is_empty() {
                preview_ring(&mut handles.points, drag.handle, a, b);
                PlanCanvas::bind(&mut d).path(
                    &handles.points,
                    !handles.open,
                    PALETTE.get().line,
                    u32::MAX,
                    2,
                );
            } else if !app().drag_copy.get() && kitchen_object(library, selected_item) {
                let lookup = SurfaceLookup {
                    plan: drawing,
                    loaded: library,
                    library,
                };
                let mut unit = CabinetUnit::read(lookup, selected_item);
                let moved = unit.dragged(
                    prefs,
                    sub(b, a),
                    app().drag_ctrl.get(),
                    app().drag_shift.get(),
                    tool_zoom(),
                );
                unit.body.center = moved.position;
                let ink = if moved.fits {
                    PALETTE.get().line
                } else {
                    rgb(0xbc2d1f)
                };
                let mut canvas = PlanCanvas::bind(&mut d);
                canvas.closed(unit.outline(false).corners(), ink, u32::MAX, 2);
                if moved.fits {
                    if let Some(mut draft) = selected_item.duplicate() {
                        draft.edit().set_xy(moved.position);
                        preview_supported_items(&mut canvas, library, drawing, draft.view());
                    }
                }
            } else if selected_item.has(c"width") && selected_item.has(c"x") {
                let at = add(selected_item.xy(), sub(b, a));
                let q = footprint_points(
                    at,
                    selected_item.num(c"rotation"),
                    selected_item.num(c"width"),
                    selected_item.num(c"depth"),
                );
                let mut canvas = PlanCanvas::bind(&mut d);
                canvas.closed(&q, PALETTE.get().line, u32::MAX, 2);
                if !app().drag_copy.get() && selected_item.has(c"catalogId") {
                    if let Some(mut draft) = selected_item.duplicate() {
                        draft.edit().set_xy(at);
                        preview_supported_items(&mut canvas, library, drawing, draft.view());
                    }
                }
            } else if !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                || !get(app().sel.get(), c"g".as_ptr().cast_mut()).is_null()
            {
                let mut x: V = grip_a;
                let mut y: V = grip_b;
                if app().handle.get() == 1 {
                    x = b;
                } else if app().handle.get() == 2 {
                    y = b;
                } else {
                    x = add(x, sub(b, a));
                    y = add(y, sub(b, a));
                }
                segment(&raw mut d, x, y, PALETTE.get().line, 2);
            } else {
                segment(&raw mut d, a, b, PALETTE.get().line, 2);
            }
        } else if app().variant.get() >= CAM_PLACE && app().variant.get() <= CAM_WALL {
        } else if note_body(app().variant.get()) {
            if app().variant.get() == NOTE_RICH {
                let outline0: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
                path(
                    &raw mut d,
                    &outline0,
                    true,
                    PALETTE.get().line,
                    4294967295u32,
                    1,
                );
            }
        } else if dim_tool(app().variant.get()) {
            if dist(a, b) * tool_zoom() < 4.0f64 {
                segment(&raw mut d, a, b, PALETTE.get().line, 1);
            }
        } else if frame_tool() {
            if let Some(kind) = framing_line_name(app().variant.get()) {
                let defaults = JoistDefaults::read(PlanRef::from_raw(plan()), app().level.get());
                let symbol = FrameSymbol::read(kind, PlanRef::empty(), defaults);
                d.selected = true;
                frame_line_plan(&mut PlanCanvas::bind(&mut d), symbol, a, b, true);
                d.selected = false;
            } else if dist(a, b) > 0.01f64 {
                let width = if app().variant.get() == FRAME_BEAM {
                    1.5 * PlanRef::from_raw(plan())
                        .settings()
                        .number(c"roofBeamPlies", 2.)
                } else {
                    1.5
                };
                let q = footprint_points(
                    mul(add(a, b), 0.5),
                    atan2(b.y - a.y, b.x - a.x),
                    dist(a, b),
                    width,
                );
                path(
                    &raw mut d,
                    &q,
                    true,
                    PALETTE.get().line,
                    PALETTE.get().fill,
                    1,
                );
            }
        } else if app().variant.get() == DRAW_RAILING {
            let drawing = PlanRef::from_raw(plan());
            let mut rail = railing_draft(
                drawing,
                app().level.get(),
                WallTool::read(HALF_WALL, DRAW_RAILING),
            );
            rail.edit().set_text(c"kind", c"railing");
            rail.edit().set_text(
                c"levelId",
                drawing.field(c"levels").at(app().level.get()).id(),
            );
            rail.edit().set_point(c"a", a);
            rail.edit().set_point(c"b", b);
            let mut rails = Rails::default();
            rails.wall(drawing, rail.view());
            d.selected = true;
            plan_rails(&mut PlanCanvas::bind(&mut d), drawing, &rails, false);
            d.selected = false;
        } else if app().tool.get() >= EXTERIOR && app().tool.get() <= FOUNDATION {
            pending_wall(
                &mut PlanCanvas::bind(&mut d),
                drawing,
                a,
                b,
                app().variant.get() >= CURVE_EXT && app().variant.get() <= CURVE_PONY,
            );
        } else if app().tool.get() == BEAM {
            let mut draft = json::Owned::empty_object();
            apply_beam_preset(draft.edit(), app().beam_preset.get(), a, b);
            beam_plan(&mut PlanCanvas::bind(&mut d), draft.view(), true);
        } else if site_shape_tool(app().variant.get()) {
            let cmd = app().variant.get();
            let points = site_shape_points(cmd, a, b, plan_units(drawing) >= MM, tool_zoom());
            let mut canvas = PlanCanvas::bind(&mut d);
            site_preview_plan(
                &mut canvas,
                SurfaceLookup::active(plan()),
                points.view(),
                cmd,
            );
            let prefs = PlanRef::from_raw(app().prefs.get());
            if !site_spline(cmd) && prefs.option(c"temporaryDimensions", true) {
                for i in 0..2 {
                    canvas.dimension(
                        drawing,
                        points.view().at(i).xy(),
                        points.view().at(i + 1).xy(),
                        -18. / tool_zoom(),
                    );
                }
            }
        } else if app().tool.get() == ROOM
            || app().tool.get() == RECT_TOOL
            || app().tool.get() == PATIO
            || app().tool.get() == DECK
            || app().tool.get() == SITE_BOUNDARY
        {
            let box_: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            path(
                &raw mut d,
                &box_,
                true,
                PALETTE.get().line,
                4294967295u32,
                2,
            );
            if app().tool.get() == ROOM && app().variant.get() == 0 {
                PlanCanvas::bind(&mut d).box_dimensions(drawing, a, b);
            }
        } else if app().tool.get() == CIRCLE_TOOL {
            let ellipse: bool =
                app().variant.get() == CAD_OVAL || app().variant.get() == CAD_ELLIPSE;
            let center: V = if app().variant.get() == CAD_CIRCLE_RAD {
                a
            } else {
                mul(add(a, b), 0.5f64)
            };
            let r: f64 = dist(center, b);
            let mut draft = json::Owned::empty_object();
            let mut shape = draft.edit();
            shape.replace(c"pts", owned_ring([center]));
            shape.set_text(c"kind", if ellipse { c"ellipse" } else { c"circle" });
            shape.set_number(c"r", r);
            if ellipse {
                shape.set_number(c"rx", fabs(a.x - b.x) / 2.);
                shape.set_number(c"ry", fabs(a.y - b.y) / 2.);
                shape.set_flag(c"oval", app().variant.get() == CAD_OVAL);
            }
            d.selected = true;
            draw_cad_shape(&mut PlanCanvas::bind(&mut d), drawing, draft.view());
            d.selected = false;
        } else if app().tool.get() == SITE_HILL || app().tool.get() == SITE_VALLEY {
            let mut q: [V; 64] = [V::default(); 64];
            {
                let mut i: i32 = 0;
                while i < 64 {
                    q[i as usize] = add(
                        a,
                        rotate(
                            sub(b, a),
                            (2.0f64 * 3.141592653589793f64 * (i as f64)) / 64.0f64,
                        ),
                    );
                    i += 1;
                }
            }
            path(&raw mut d, &q, true, PALETTE.get().line, 4294967295u32, 2);
        } else {
            segment(&raw mut d, a, b, PALETTE.get().line, 2);
        }
        if (app().tool.get() != SELECT_TOOL
            && !dim_tool(app().variant.get())
            && !note_body(app().variant.get())
            && !site_shape_tool(app().variant.get())
            && (!(app().tool.get() >= EXTERIOR && app().tool.get() <= FOUNDATION)
                || app().variant.get() == DRAW_RAILING
                || (frame_tool() as i32) != 0))
        {
            PlanCanvas::bind(&mut d).dimension(drawing, a, b, (-18i32 as f64) / tool_zoom());
        }
        let mut q: [V; 4] = [V::default(); 4];
        footprint(
            b,
            0.0f64,
            7.0f64 / tool_zoom(),
            7.0f64 / tool_zoom(),
            &raw mut q as *mut V,
        );
        path(
            &raw mut d,
            &q,
            true,
            ((((255u8 as i32) | (((0u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
            4294967295u32,
            2,
        );
    }
    if (app().tool.get() == WIRE || app().drag.get() == DRAG_CONNECTION) && !app().printing.get() {
        let to = wire_target(app().mouse.get());
        let first = app().wire_first.get();
        let source = if (app().wire_star.get() || keydown(16)) && !first.is_null() {
            first
        } else {
            app().wire.get()
        };
        let lib = PlanRef::from_raw(scene_library().data);
        let drawing = PlanRef::from_raw(plan());
        let objects = drawing.field(c"objects");
        let symbol = |identity| {
            let item = objects.resolve_child(identity);
            (!item.is_null()).then(|| {
                (
                    connection_anchor(lib, item),
                    symbol_radius(lib, item) + 2. / tool_zoom(),
                )
            })
        };
        let target = symbol(to);
        let from = symbol(source);
        let bow = drawing
            .settings()
            .field(c"electrical")
            .number(c"curvature", 0.2);
        PlanCanvas::bind(&mut d).overlay(|overlay| {
            if let Some((pos, r)) = target.filter(|_| to != source) {
                overlay.disk(pos, r, PALETTE.get().secondary, u32::MAX, 2);
            }
            if let Some((a, r)) = from {
                let b = target.map_or_else(|| app().mouse.get(), |(p, _)| p);
                overlay.disk(a, r, PALETTE.get().line, u32::MAX, 2);
                overlay.with_dash(4, |canvas| {
                    canvas.polyline(&wire_path(a, b, bow), PALETTE.get().line, 1)
                });
            }
        });
    }
    if app().variant.get() == EL_AUTO_OUTLET
        && !app().printing.get()
        && !layer_locked(c"electrical".as_ptr().cast_mut())
    {
        let faces = FaceView::from_raw(app().faces.as_ptr());
        let i = faces.room_at(app().mouse.get());
        if i >= 0 {
            PlanCanvas::bind(&mut d).overlay(|overlay| {
                overlay.with_dash(4, |canvas| {
                    canvas.closed(faces.corners(i), PALETTE.get().line, u32::MAX, 2)
                });
            });
        }
    }
    if app().tool.get() == PLACE && !app().item.get().is_null() {
        let item = PlanRef::from_raw(app().item.get());
        let mouse = app().mouse.get();
        let mut canvas = PlanCanvas::bind(&mut d);
        if (EL_OUTLET..=EL_ADD_LIGHT).contains(&app().variant.get()) || item.has(c"electrical") {
            if let Some(preview) = editor_device(mouse, true) {
                canvas.with_selection(true, |canvas| {
                    catalog_symbol(canvas, library, preview.view())
                });
            }
        } else if let Some(preview) = placement_draft(mouse) {
            let color = if preview.fits {
                PALETTE.get().line
            } else {
                rgb(0xbc2d1f)
            };
            let row = preview.row.view();
            if !cabinet_spec(library, row).is_null() {
                let lookup = SurfaceLookup {
                    plan: drawing,
                    library,
                    loaded: library,
                };
                canvas.closed(
                    cabinet_boundary(lookup, row, false).corners(),
                    color,
                    u32::MAX,
                    2,
                );
            } else {
                let q = footprint_points(
                    row.xy(),
                    row.num(c"rotation"),
                    row.num(c"width"),
                    row.num(c"depth"),
                );
                canvas.closed(&q, color, u32::MAX, 1);
            }
        }
    }
}

fn fit_region(b: Bounds, padding: f64, minimum: f64) {
    app().center.set(mul(add(b.lo, b.hi), 0.5f64));
    let extent: V = sub(b.hi, b.lo);
    let pad: f64 = fmin(
        padding
            * (if (app().printing.get() as i32) != 0 {
                1.0f64
            } else {
                ((ui_dpi() as f64) / 96.0f64)
            }),
        0.12f64 * fmin(app().width.get() as f64, app().height.get() as f64),
    );
    app().zoom.set(clamp(
        fmin(
            ((app().width.get() as f64) - 2.0f64 * pad) / fmax(extent.x, minimum),
            ((app().height.get() as f64) - 2.0f64 * pad) / fmax(extent.y, minimum),
        ),
        0.002f64,
        10.0f64,
    ));
}

/// # Safety
/// The editor thread owns the active plan and its selection for this pass.
unsafe fn fit_geometry(selection_only: bool, capture: Option<&mut PasteTrace>) -> Bounds {
    let editor = app();
    let scale = if editor.printing.get() {
        1.
    } else {
        f64::from(ui_dpi()) / 96.
    };
    let _zoom = TemporaryCell::new(&editor.zoom, scale);
    let _center = TemporaryCell::new(&editor.center, V::default());
    let dc = MemoryDc::screen();
    let mut draw = Draw {
        dc: dc.as_ref().map_or(null_mut(), MemoryDc::raw),
        capture,
        selecting: true,
        measuring: true,
        fitting: true,
        selection_only,
        skip_owner: selection_only,
        ..Default::default()
    };
    // SAFETY: the memory DC remains owned here through measurement.
    unsafe { draw_all(&mut draw) };
    draw.extent
}

/// # Safety
/// The current drawing, selection and destination allocation stay live and
/// unchanged during measurement. The caller owns the resulting CRT buffer.
#[no_mangle]
pub unsafe extern "C" fn trace_clipboard(outline: *mut PasteOutline) {
    // SAFETY: read the initial sizes without holding a mutable borrow
    // through measurement. An invalid prefix cannot be safely extended.
    let Some(mut trace) = (unsafe { outline.as_ref() }).and_then(PasteTrace::start) else {
        return;
    };
    // SAFETY: snapshot the published clipboard before measuring the drawing.
    trace.links = PasteLinks::read(unsafe { PlanRef::from_raw(app().clipboard.get()) });
    let bounds = unsafe { measure_selection(&mut trace) };
    // SAFETY: the same native caller still owns this buffer exclusively.
    let out = unsafe { &mut *outline };
    out.box_ = bounds;
    unsafe { trace.finish(out) };
}

/// # Safety
/// The editor thread owns a live drawing and selection.
unsafe fn measure_selection(trace: &mut PasteTrace) -> Bounds {
    // SAFETY: both passes read the same active selection.
    let bounds = unsafe { fit_geometry(true, Some(trace)) };
    if bounds.valid {
        bounds
    } else {
        unsafe { selection_bounds() }
    }
}

/// # Safety
/// The editor thread owns a live drawing and selection. The caller must
/// transfer the resulting buffer to the editor or free it with the CRT.
pub(crate) unsafe fn traced_selection(clip: PlanRef<'_>) -> PasteOutline {
    // SAFETY: the trace starts empty and is private until the pass returns.
    let mut trace = PasteTrace {
        links: PasteLinks::read(clip),
        ..Default::default()
    };
    let box_ = unsafe { measure_selection(&mut trace) };
    let mut outline = PasteOutline {
        box_,
        ..Default::default()
    };
    unsafe { trace.finish(&mut outline) };
    outline
}

fn wall_limits(drawing: PlanRef<'_>, level: Option<&CStr>) -> Bounds {
    let mut bounds = Bounds::default();
    for wall in drawing.field(c"walls").children() {
        if level.is_some_and(|id| !wall.is(c"levelId", id)) {
            continue;
        }
        for end in [c"a", c"b"] {
            crate::geometry::grow(&mut bounds, wall.point(end));
        }
    }
    bounds
}

#[no_mangle]
pub unsafe extern "C" fn fit_plan() {
    if app().width.get() <= 0 || app().height.get() <= 0 {
        return;
    }
    let mut b: Bounds = fit_geometry(false, None);
    if !b.valid {
        b = wall_limits(PlanRef::from_raw(plan()), None);
    }
    let drawing = PlanRef::from_raw(plan());
    if b.valid && view_labels::shows_plan_labels(drawing) {
        // Leave room for the labels around the building.
        let room = view_labels::plan_label_size(drawing) * 6.;
        b.lo = sub(b.lo, v(room, room));
        b.hi = add(b.hi, v(room, room));
    }
    if b.valid {
        fit_region(b, 48.0f64, 60.0f64);
    } else {
        app().center.set(v(0.0f64, 0.0f64));
        app().zoom.set(clamp(
            0.86f64
                * fmin(
                    (app().width.get() as f64) / 600.0f64,
                    (app().height.get() as f64) / 420.0f64,
                ),
            0.002f64,
            30.0f64,
        ));
    }
}

#[no_mangle]
pub unsafe extern "C" fn fit_building() {
    let drawing = PlanRef::from_raw(plan());
    let b = wall_limits(
        drawing,
        Some(drawing.field(c"levels").at(app().level.get()).id()),
    );
    if (b.valid as i32) != 0 && app().width.get() > 0 && app().height.get() > 0 {
        fit_region(b, 40.0f64, 60.0f64);
    } else {
        fit_plan();
    }
}

#[no_mangle]
pub unsafe extern "C" fn remember_zoom() {
    let editor = app();
    if editor.remember_zoom() && !editor.main.get().is_null() {
        EnableMenuItem(GetMenu(editor.main.get()), ZOOM_BACK as u32, 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn previous_zoom() -> bool {
    let editor = app();
    let had_zoom = !editor.zoom_entries().is_empty();
    let moved = editor.previous_zoom();
    if had_zoom && editor.zoom_entries().is_empty() && !editor.main.get().is_null() {
        EnableMenuItem(GetMenu(editor.main.get()), ZOOM_BACK as u32, 1);
    }
    moved
}

#[no_mangle]
pub unsafe extern "C" fn zoom_to_selection() {
    if app().sel.get().is_null() || app().width.get() <= 0 || app().height.get() <= 0 {
        return;
    }
    let mut b: Bounds = fit_geometry(true, None);
    if !b.valid {
        b = selection_bounds();
    }
    if !b.valid {
        return;
    }
    remember_zoom();
    fit_region(b, 48.0f64, 24.0f64);
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn paste_trace_accepts_only_complete_paths_up_to_one_mib() {
        let mut trace = PasteTrace::default();
        let p = [v(1., 2.), v(3., 4.), v(-1., 0.)];
        trace.path(&[], true);
        trace.path(&p[..1], true);
        trace.path(&p, true);
        assert_eq!(trace.segments.len(), 3);
        assert_eq!(trace.segments[2].map(|a| a.x), [-1., 1.]);
        trace.path(&vec![p[0]; PasteTrace::LIMIT / 2 - 2], false);
        assert_eq!(trace.segments.len(), PasteTrace::LIMIT / 2);
        assert!(!trace.limited);
        trace.path(&p, false);
        assert!(trace.limited);
        assert_eq!(trace.segments.len(), PasteTrace::LIMIT / 2);
        let mut partial = PasteTrace {
            prior: PasteTrace::LIMIT - 2,
            ..Default::default()
        };
        partial.path(&p, false);
        partial.path(&p[..2], false);
        assert!(partial.limited && partial.segments.is_empty());
    }

    #[test]
    fn native_paste_prefix_is_checked_and_an_append_preserves_old_points() {
        let mut out = PasteOutline::default();
        for (n, capacity) in [(-1, 0), (0, -1), (1, 1), (4, 2), (2, 2), (0, 64)] {
            assert!(PasteTrace::start(&PasteOutline {
                n,
                capacity,
                ..Default::default()
            })
            .is_none());
        }
        for i in 0..34 {
            let mut trace = PasteTrace::start(&out).unwrap();
            trace.path(&[v(i as f64, 7.), v(0., 2.)], false);
            // SAFETY: this test exclusively owns the allocation throughout.
            unsafe { trace.finish(&mut out) };
            assert_eq!(out.n, (i + 1) * 2);
        }
        assert_eq!(out.capacity, 128);
        // SAFETY: finish initialized every segment. The snapshot owns a copy.
        let segments = unsafe { PasteTrace::snapshot(&out) };
        unsafe { free(out.points.cast()) };
        assert_eq!(segments.len(), 34);
        for (i, [a, b]) in segments.iter().enumerate() {
            assert_eq!((a.x, a.y, b.x, b.y), (i as f64, 7., 0., 2.));
        }
    }

    #[test]
    fn fit_bounds_can_target_one_floor_or_every_wall() {
        let plan=json::Owned::from_bytes(br#"{"walls":[{"levelId":"A","a":{"x":3,"y":6},"b":{"x":1,"y":7}},{"levelId":"B","a":{"x":12,"y":43},"b":{"x":-1,"y":5}}]}"#).unwrap();
        let all = wall_limits(plan.view(), None);
        let floor = wall_limits(plan.view(), Some(c"A"));
        assert_eq!(
            (all.lo.x, all.lo.y, all.hi.x, all.hi.y),
            (-1., 5., 12., 43.)
        );
        assert_eq!(
            (floor.lo.x, floor.lo.y, floor.hi.x, floor.hi.y),
            (1., 6., 3., 7.)
        );
        assert!(!wall_limits(plan.view(), Some(c"C")).valid);
    }

    #[test]
    fn roof_preview_filters_the_level_and_preserves_legacy_openings() {
        let plan = json::Owned::from_bytes(
            br#"{"roofPlanes":[{"levelId":"L","pitch":3,
          "outline":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":80},{"x":0,"y":80}],
          "holes":[],"cutouts":[[{"x":2,"y":3}]]},
          {"levelId":"U","outline":[{"x":800,"y":900}]}]}"#,
        )
        .unwrap();
        let (bounds, planes) = example_planes(plan.view(), c"L");
        std::mem::drop(plan);
        assert_eq!(planes.len(), 1);
        assert_eq!((bounds.hi.x, bounds.hi.y), (120., 80.));
        assert_eq!(planes[0].holes[0][0].x, 2.);
        assert_eq!(
            planes[0].arrow.as_ref().unwrap().label.as_c_str(),
            c"3 : 12"
        );
        assert_eq!(pitch_label(12., true).as_c_str(), c"45.0°");
        assert_eq!(pitch_label(0., false).as_c_str(), c"FLAT");
    }

    #[test]
    fn hatch_is_clipped_at_the_edges_and_limits_dense_patterns() {
        let corners = footprint_points(v(0., 0.), 0., 100., 20.);
        let mut strokes = Vec::new();
        hatch_segments(&corners, v(1., 0.), 0.001, |edge| strokes.push(edge));
        assert_eq!(strokes.len(), 512);
        for [a, b] in strokes {
            assert!(a.x.abs() < 50. && (a.x - b.x).abs() < 1e-8);
            assert!((a.y.abs() - 10.).abs() < 1e-8 && (a.y + b.y).abs() < 1e-8);
        }
        hatch_segments(&[v(1., 2.); 4], v(1., 0.), 2., |_| {
            panic!("degenerate duct")
        });
        let curve = flex_curve(v(0., 0.), v(10000., 0.), 5., 1.).unwrap();
        assert_eq!(curve.len(), 2049);
        assert!(flex_curve(v(0., 0.), v(500., 0.), 4., 0.1).is_none());
    }

    #[test]
    fn room_label_move_owns_automatic_offset_before_changing_the_same_tag() {
        let mut tag = json::Owned::empty_object();
        let change = RoomLabelMove::read(tag.view(), v(4., -3.), || Some((v(-9., 12.), 6., 9.)));
        change.apply(tag.edit());
        let spec = tag.view().field(c"labelSpec");
        assert_eq!((spec.xy().x, spec.xy().y, spec.num(c"size")), (-5., 9., 6.));
        let change = RoomLabelMove::read(tag.view(), v(1., 1.), || {
            panic!("explicit label was measured")
        });
        let mut draft = tag.view().duplicate().unwrap();
        change.apply(draft.edit());
        let spec = draft.view().field(c"labelSpec");
        assert_eq!(
            (spec.xy().x, spec.xy().y, spec.num(c"size")),
            (-4., 10., 6.)
        );
        assert_eq!(tag.view().field(c"labelSpec").xy().x, -5.);
    }

    #[test]
    fn hit_targets_resolve_only_in_their_own_drawing_and_group() {
        let model = json::Owned::from_bytes(
            br#"{"roomTags":[{"id":"a"}],
            "walls":[{"id":"a"}],"terrain":{"points":[{"z":14}]}}"#,
        )
        .unwrap();
        let other = model.view().duplicate().unwrap();
        // SAFETY: this isolated pass does not publish hits. Both trees
        // remain intact until after the last check.
        let stored = unsafe { StoredPlan::active(model.view()) };
        let tag = model.view().field(c"roomTags").at(0);
        let live = tag.as_ptr().cast_mut();
        assert!(stored.resolve(c"roomTags", live).view().same_node(tag));
        for identity in [
            null_mut(),
            other.view().field(c"roomTags").at(0).as_ptr().cast_mut(),
            model.view().field(c"walls").at(0).as_ptr().cast_mut(),
        ] {
            assert!(stored.resolve(c"roomTags", identity).view().is_null());
        }
        let site = stored.field(c"terrain");
        assert_eq!(site.rows(c"points").next().unwrap().view().num(c"z"), 14.);
        assert_eq!(site.rows(c"breaks").count(), 0);
    }

    #[test]
    fn swing_paths_keep_the_hinge_radius_and_both_endpoints() {
        let hinge = v(37., -12.);
        let closed = v(37., 26.);
        for sweep in [0., -1.7, std::f64::consts::PI, 0.04] {
            let arc = swing_path(hinge, closed, sweep);
            assert_eq!(arc.len(), 25);
            assert!(dist(arc[0], closed) < 1e-9);
            assert!(dist(arc[24], add(hinge, rotate(sub(closed, hinge), sweep))) < 1e-9);
            assert!(arc.into_iter().all(|p| (dist(p, hinge) - 38.).abs() < 1e-9));
        }
    }

    #[test]
    fn opening_angles_follow_the_existing_vertical_label_tolerance() {
        use std::f64::consts::{FRAC_PI_2, PI};
        let angle = |a: f64| opening_angle(v(cos(a), sin(a)));
        assert_eq!(angle(FRAC_PI_2), -FRAC_PI_2);
        assert_eq!(angle(-FRAC_PI_2), -FRAC_PI_2);
        assert!(angle(FRAC_PI_2 - 2e-6) > 0.);
        assert!(angle(FRAC_PI_2 - 0.5e-6) < 0.);
        assert!(angle(-FRAC_PI_2 - 2e-6) > 0.);
        assert!(angle(-FRAC_PI_2 - 0.5e-6) < 0.);
        assert!(angle(PI).abs() < 1e-9);
    }

    #[test]
    fn callout_frames_keep_outline_vertices_and_linked_sheet_text() {
        let drawing = json::Owned::from_bytes(
            br#"{"layout":{"sheets":[{"id":"sheet1"},{"id":"sheet2"}]},
            "call":{"kind":"callout","text":"Entry","lower":"Default","linkPage":"sheet2","shape":"bubble"}}"#,
        )
        .unwrap();
        let p = drawing.view();
        let a = Annotation::new(PlanRef::empty(), p, p.field(c"call"), PlanRef::empty());
        let (style, upper, lower) = a.titles();
        assert_eq!(
            (style, upper.as_c_str(), lower.as_c_str()),
            (c"bubble", c"Entry", c"2")
        );
        let center = v(10., 20.);
        for (kind, vertices) in [(c"box", 4), (c"hexagon", 6), (style, 28), (c"circle", 40)] {
            let (_, outline) = callout_outline(kind, center, 6., 5.);
            assert_eq!(outline.len(), vertices);
            assert!(geometry::contains(&outline, center));
            let exit = outline_exit(center, v(100., 20.), &outline);
            assert!(exit.x >= 16. && exit.x <= 19.01 && (exit.y - 20.).abs() < 1e-7);
        }
    }

    #[test]
    fn drawing_samples_preserve_first_ink_and_most_frequent_weight() {
        let mut sample = json::Owned::empty_object();
        sample_stroke(sample.edit(), 1, 0x563412, u32::MAX, 4);
        sample_stroke(sample.edit(), 2, 0, 0x0f0000, 8);
        assert_eq!(sample.view().num(c"weight"), 4.);
        sample_stroke(sample.edit(), 2, 0, 0, 8);
        assert_eq!(sample.view().num(c"weight"), 8.);
        assert_eq!(sample.view().text(c"color"), c"#123456");
        assert_eq!(sample.view().text(c"fill"), c"#00000f");
        assert_eq!(sample.view().text(c"lineStyle"), c"Dashed");
    }

    #[test]
    fn run_caption_uses_first_longest_segment_and_total_path_length() {
        let vertices = [v(100., 1.), v(0., 1.), v(0., 101.)];
        let (label, total) = run_label_position(&vertices, 0.3, 4.5, false, 3., 5);
        let (center, _, angle) = label.unwrap();
        assert!(dist(center, v(70., 1.)) < 1e-8 && angle.abs() < 1e-8);
        assert_eq!(total, 200.);
        assert!(run_label_position(&vertices, 0.3, 4.5, false, 1., 159)
            .0
            .is_none());
        assert!(run_label_position(&[], 0.3, 4.5, false, 1., 2).0.is_none());
    }

    #[test]
    fn marquee_tests_the_closing_edge_only_for_polygons() {
        let b = Bounds {
            lo: v(-0.1, -0.1),
            hi: v(0.1, 0.1),
            valid: true,
        };
        let q = [v(-2.0, 0.0), v(0.0, 2.0), v(2.0, 0.0)];
        assert!(!touches_box(b, &q, false));
        assert!(touches_box(b, &q, true));
        assert!(!touches_box(b, &[], true));
        let square = footprint_points(v(0.0, 0.0), 0.0, 4.0, 4.0);
        assert!(touches_box(b, &square, true));
        assert_eq!(outline_exit(v(0.0, 0.0), v(3.0, 0.0), &square).x, 2.0);
    }

    fn fake(i: usize) -> *mut Json {
        // Only compared and hashed, never dereferenced.
        std::ptr::null_mut::<Json>().wrapping_byte_add(16 * (i + 1))
    }

    fn label(x: f64, wall: bool) -> FrameLabelBox {
        FrameLabelBox {
            center: v(x, 0.0),
            axis: v(1.0, 0.0),
            half_width: 1.0,
            half_height: 1.0,
            wall,
        }
    }

    #[test]
    fn raw_slices_treat_null_and_negative_counts_as_empty() {
        let empty: &[V] = unsafe { raw_slice(null_mut::<V>(), 4) };
        assert!(empty.is_empty());
        let q = [v(1.0, 2.0)];
        assert!(unsafe { raw_slice(q.as_ptr(), -1) }.is_empty());
        assert_eq!(unsafe { raw_slice(q.as_ptr(), 1) }[0].y, 2.0);
        assert!(unsafe { raw_slice_mut(null_mut::<V>(), 3) }.is_empty());
    }

    #[test]
    fn hits_stay_sorted_unique_and_bounded() {
        let mut c = [null_mut::<Json>(); 4];
        let mut s = [0.0; 4];
        let mut n = 0;
        for (i, distance) in [5.0, 2.0, 8.0, 2.0].into_iter().enumerate() {
            n = rank_hit(&mut c, &mut s, n, fake(i), distance).unwrap();
        }
        assert_eq!(n, 4);
        assert_eq!(c, [fake(3), fake(1), fake(0), fake(2)]);
        // A repeated owner only moves closer.
        assert_eq!(rank_hit(&mut c, &mut s, n, fake(2), 9.0), None);
        assert_eq!(rank_hit(&mut c, &mut s, n, fake(2), 1.0), Some(4));
        assert_eq!(c, [fake(2), fake(3), fake(1), fake(0)]);
        // A full list drops its farthest hit and rejects farther ones.
        assert_eq!(rank_hit(&mut c, &mut s, n, fake(9), 3.0), Some(4));
        assert_eq!(c, [fake(2), fake(3), fake(1), fake(9)]);
        assert_eq!(rank_hit(&mut c, &mut s, n, fake(8), 50.0), None);
        assert_eq!(s, [1.0, 2.0, 2.0, 3.0]);
    }

    #[test]
    fn hit_score_updates_the_nearest_hit() {
        let mut d = Draw::default();
        d.owner = fake(0);
        hit_score(&mut d, 4.0);
        d.owner = fake(1);
        hit_score(&mut d, 1.0);
        assert_eq!(d.hit, fake(1));
        assert_eq!(d.ranked(), &[fake(1), fake(0)]);
        d.owner = null_mut();
        hit_score(&mut d, 0.0);
        assert_eq!(d.hits, 2);
    }

    #[test]
    fn repeated_clicks_cycle_through_hits() {
        let ranked = [fake(0), fake(1), fake(2)];
        assert_eq!(next_candidate(&ranked, fake(1)), Some(fake(2)));
        assert_eq!(next_candidate(&ranked, fake(2)), Some(fake(0)));
        assert_eq!(next_candidate(&ranked, fake(7)), None);
        assert_eq!(next_candidate(&[], fake(0)), None);
    }

    #[test]
    fn marquee_table_finds_entries_across_growth() {
        let mut d = Draw::default();
        let mut first = Vec::new();
        for i in 0..300 {
            first.push(d.entry(fake(i)).unwrap().object);
        }
        assert_eq!(d.entries.len(), 300);
        assert_eq!(d.buckets.len(), 512);
        for i in 0..300 {
            assert_eq!(d.entry(fake(i)).unwrap().object, fake(i));
            assert_eq!(marquee_find(&d.entries, &d.buckets, fake(i)), Some(i));
        }
        assert_eq!(d.entries.len(), 300);
        assert!(d.entry(null_mut()).is_none());
        assert_eq!(first, (0..300).map(fake).collect::<Vec<_>>());
    }

    #[test]
    fn marquee_relink_rebuilds_chains() {
        let mut entries: Vec<MarqueeEntry> = (0..10)
            .map(|i| MarqueeEntry {
                object: fake(i),
                next: 99,
                ..Default::default()
            })
            .collect();
        let mut buckets = [7; 4];
        marquee_relink(&mut entries, &mut buckets);
        for i in 0..10 {
            assert_eq!(marquee_find(&entries, &buckets, fake(i)), Some(i));
        }
        assert_eq!(marquee_find(&entries, &buckets, fake(10)), None);
        assert_eq!(marquee_find(&entries, &[], fake(0)), None);
    }

    #[test]
    fn marquee_modes_add_replace_and_toggle() {
        let mut entries: Vec<MarqueeEntry> = (0..3)
            .map(|i| MarqueeEntry {
                object: fake(i),
                touch: i != 2,
                ..Default::default()
            })
            .collect();
        let chosen = |e: &MarqueeEntry| e.touch;
        let first_selected = |o: *mut Json| o == fake(0);
        assert_eq!(
            marquee_changes(&mut entries, 1, chosen, first_selected),
            (1, 0)
        );
        assert_eq!(
            entries.iter().map(|e| e.change).collect::<Vec<_>>(),
            [0, 1, 0]
        );
        entries.iter_mut().for_each(|e| e.change = 0);
        assert_eq!(
            marquee_changes(&mut entries, 2, chosen, first_selected),
            (1, 1)
        );
        assert_eq!(entries[0].change, -1);
        entries.iter_mut().for_each(|e| e.change = 0);
        assert_eq!(
            marquee_changes(&mut entries, 0, chosen, first_selected),
            (2, 0)
        );
    }

    #[test]
    fn obstacles_grow_clamp_and_spend_budget() {
        let mut d = Draw::default();
        d.add_obstacle(label(0.0, false));
        assert!(d.obstacles().is_empty(), "ignored unless collecting");
        d.collect = true;
        for i in 0..100 {
            d.add_obstacle(label(f64::from(i) * 10.0, i == 0));
        }
        assert_eq!(d.obstacles().len(), 100);
        assert!(d.obstacles.capacity() >= 100);
        assert_eq!(d.obstacle_span(98, 500).len(), 2);
        assert!(d.obstacle_span(-3, -1).is_empty());
        assert!(d.obstacle_span(50, 10).is_empty());
        // The wall box at x = 0 never blocks a label.
        d.note_budget = 10;
        assert!(note_clear(&mut d, label(0.5, false)));
        assert_eq!(d.note_budget, 0);
        let (boxes, budget) = d.obstacle_budget();
        let mut more = 5;
        assert!(!label_clear(boxes, &mut more, label(10.5, false)));
        assert_eq!(more, 3);
        assert_eq!(*budget, 0);
    }
}

#[cfg(test)]
mod outline_tests {
    use super::*;
    #[test]
    fn drag_inserts_after_last_vertex_and_ignores_stale_handles() {
        let mut q = vec![v(0., 0.), v(2., 0.)];
        preview_ring(&mut q, 103, V::default(), v(3., 4.));
        preview_ring(&mut q, 102, V::default(), v(4., 5.));
        preview_ring(&mut q, i32::MAX, V::default(), V::default());
        preview_ring(&mut q, 0, v(1., 1.), v(2., 0.));
        assert_eq!(
            q.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            [(1., -1.), (5., 4.), (4., 3.)]
        );
    }

    #[test]
    fn duct_offsets_include_corners_and_reversals() {
        let mut left = Vec::new();
        let mut right = Vec::new();
        offset_sides(
            &[v(0., 0.), v(4., 0.), v(4., 8.), v(4., 0.)],
            1.,
            |_, a, b| {
                left.push(a);
                right.push(b)
            },
        );
        assert!(dist(left[1], v(3., 1.)) < 1e-9);
        assert!(dist(right[1], v(5., -1.)) < 1e-9);
        assert!(dist(left[2], v(3., 8.)) < 1e-9);
        assert!(dist(right[3], v(3., 0.)) < 1e-9);
    }

    #[test]
    fn concave_hatch_pairs_edges_and_obeys_work_limit() {
        let q = [
            v(0., 0.),
            v(6., 0.),
            v(6., 4.),
            v(4., 4.),
            v(4., 2.),
            v(2., 2.),
            v(2., 4.),
            v(0., 4.),
        ];
        let mut budget = 16;
        let mut rows = Vec::new();
        assert!(hatch_lines(&q, 0., 1., 1., &mut budget, |a, b| rows
            .push((a.x, b.x, a.y))));
        assert_eq!(rows, [(0., 6., 0.), (0., 2., 2.), (4., 6., 2.)]);
        assert_eq!(budget, 0);
        assert!(!hatch_lines(&q, 0., 1., 1., &mut budget, |_, _| panic!()));
    }
}

#[cfg(test)]
mod ring_tests {
    use super::*;

    fn xy(p: V) -> (f64, f64) {
        (p.x, p.y)
    }

    fn square(size: f64) -> Vec<V> {
        vec![v(0., 0.), v(size, 0.), v(size, size), v(0., size)]
    }

    #[test]
    fn ring_sides_close_the_ring_and_tolerate_empty_input() {
        let sides: Vec<_> = ring_sides(&[v(0., 0.), v(1., 0.), v(1., 1.)])
            .map(|(a, b)| (xy(a), xy(b)))
            .collect();
        assert_eq!(
            sides,
            [
                ((0., 0.), (1., 0.)),
                ((1., 0.), (1., 1.)),
                ((1., 1.), (0., 0.))
            ]
        );
        assert_eq!(ring_sides(&[]).count(), 0);
        assert_eq!(ring_sides(&square(2.)).skip(1).count(), 3);
    }

    #[test]
    fn mean_and_ear_anchor_find_an_interior_point() {
        assert_eq!(xy(ring_mean(&square(4.))), (2., 2.));
        let ring = [v(0., 0.), v(6., 0.), v(6., 3.), v(0., 3.)];
        let mut asked = 0;
        let found = ring_ear_anchor(&ring, |p| {
            asked += 1;
            p.x < 3.
        });
        // Ears 0 and 1 lean right; ear 2 wraps to the first point and leans left.
        assert_eq!(asked, 3);
        let found = found.unwrap();
        assert!((found.x - 2.).abs() < 1e-12 && (found.y - 2.).abs() < 1e-12);
        assert!(ring_ear_anchor(&ring, |_| false).is_none());
        assert!(ring_ear_anchor(&[], |_| true).is_none());
    }

    #[test]
    fn ray_reach_stops_at_the_ring_or_the_limit() {
        let ring = square(20.);
        assert_eq!(ring_ray_reach(&ring, v(10., 10.), v(1., 0.), 38.), 10.);
        assert_eq!(ring_ray_reach(&ring, v(4., 10.), v(0., -1.), 38.), 10.);
        assert_eq!(
            ring_ray_reach(&square(200.), v(100., 100.), v(1., 0.), 38.),
            38.
        );
        assert_eq!(ring_ray_reach(&[], v(0., 0.), v(1., 0.), 38.), 38.);
    }

    #[test]
    fn clearance_keeps_the_nearest_side_or_the_running_best() {
        let ring = square(10.);
        assert_eq!(ring_clearance(&ring, v(3., 5.), f64::INFINITY), 3.);
        assert_eq!(ring_clearance(&ring, v(3., 5.), 1.), 1.);
        assert_eq!(ring_clearance(&[], v(3., 5.), 7.), 7.);
    }

    #[test]
    fn extent_and_scale_work_on_plain_slices() {
        let mut ring = square(4.);
        assert_eq!(axis_extent(&ring, v(0., 1.)), (0., 4.));
        assert_eq!(axis_extent(&ring, v(-1., 0.)), (-4., 0.));
        assert_eq!(
            axis_extent(&[], v(1., 0.)),
            (f64::INFINITY, f64::NEG_INFINITY)
        );
        scale_about(&mut ring, v(2., 2.), 0.5);
        assert_eq!(
            ring.iter().map(|&p| xy(p)).collect::<Vec<_>>(),
            [(1., 1.), (3., 1.), (3., 3.), (1., 3.)]
        );
        scale_about(&mut [], v(2., 2.), 0.5);
    }

    #[test]
    fn stroke_runs_overlap_by_one_point_and_cover_the_line() {
        let line = |n: usize| (0..n).map(|i| v(i as f64, 0.)).collect::<Vec<_>>();
        let lens = |n: usize| stroke_runs(&line(n)).map(|r| r.len()).collect::<Vec<_>>();
        assert_eq!(lens(0), []);
        assert_eq!(lens(1), []);
        assert_eq!(lens(2), [2]);
        assert_eq!(lens(4096), [4096]);
        assert_eq!(lens(4097), [4096, 2]);
        assert_eq!(lens(8191), [4096, 4096]);
        assert_eq!(lens(8192), [4096, 4096, 2]);
        let long = line(8192);
        let runs: Vec<_> = stroke_runs(&long).collect();
        assert_eq!(runs[0][4095].x, runs[1][0].x);
        assert_eq!(runs[2][1].x, 8191.);
    }

    #[test]
    fn walk_places_stations_in_order_along_the_polyline() {
        let line = [v(0., 0.), v(10., 0.), v(10., 10.)];
        assert_eq!(polyline_length(&line), 20.);
        assert_eq!(polyline_length(&line[..1]), 0.);
        let mut walk = PolylineWalk::new();
        let (p, u) = walk.station(&line, 5.).unwrap();
        assert_eq!((xy(p), xy(u)), ((5., 0.), (1., 0.)));
        let (p, u) = walk.station(&line, 15.).unwrap();
        assert_eq!((xy(p), xy(u)), ((10., 5.), (0., 1.)));
        // Past the end the last segment is extended, never indexed past.
        let (p, _) = walk.station(&line, 25.).unwrap();
        assert_eq!(xy(p), (10., 15.));
        assert!(PolylineWalk::new().station(&line[..1], 1.).is_none());
        assert!(PolylineWalk::new().station(&[], 1.).is_none());
    }
}
