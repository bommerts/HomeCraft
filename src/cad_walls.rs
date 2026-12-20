//! Converts CAD linework into walls.
//!
//! `trace_walls` pairs parallel faces, or reads lines as wall centerlines, then
//! joins corners and closes gaps. It works on slices and owned buffers. The
//! remaining unsafe code reads the live plan, or is part of the C ABI and
//! Win32 boundary.
use crate::*;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::ffi::CStr;
use std::ffi::CString;
use std::rc::Rc;

const MAX_SEGMENTS: usize = 16384;
const MAX_TRACES: usize = 4096;
const MAX_PAIRS: usize = 200000;
/// Bounds the pair search on dense drawings.
const MAX_WORK: usize = 48000000;
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// An interval along a face, measured on that face's own axis.
#[derive(Copy, Clone)]
struct Range {
    start: f64,
    end: f64,
}

#[derive(Copy, Clone)]
struct FaceLine {
    a: V,
    b: V,
    u: V,
    normal: V,
    theta: f64,
    offset: f64,
    lo: f64,
    hi: f64,
    width: f64,
    /// Position in the source list. Breaks every tie while sorting.
    index: usize,
    group: usize,
}

#[derive(Copy, Clone)]
struct Gap {
    u: V,
    n: V,
    offset: f64,
    start: f64,
    end: f64,
    width: f64,
}

/// Normalize before evaluating lengths at a wall threshold.
fn trace_length(d: V) -> f64 {
    let x = d.x.abs();
    let y = d.y.abs();
    let longest = x.max(y);
    let t = if longest != 0.0 {
        x.min(y) / longest
    } else {
        0.0
    };
    longest * (1.0 + t * t).sqrt()
}

fn trace_distance(a: V, b: V) -> f64 {
    trace_length(sub(a, b))
}

fn precision(x: f64) -> f64 {
    (x * 100000000.0 + 0.5).floor() / 100000000.0
}

fn sixteenth(value: f64) -> f64 {
    (value * 16.0 + 0.5).floor() / 16.0
}

fn rounded(p: V) -> V {
    v(sixteenth(p.x), sixteenth(p.y))
}

/// Orders every value, including NaN, so a sort never sees an inconsistent
/// comparison. Both signs of zero are equal.
fn compare(x: f64, y: f64) -> Ordering {
    (x + 0.0).total_cmp(&(y + 0.0))
}

impl FaceLine {
    /// Returns `None` for a point or a line that is not finite.
    fn new(w: &WallTrace, index: usize) -> Option<Self> {
        let d = sub(w.b, w.a);
        let len = trace_length(d);
        if len < 1e-06 || !(len + w.thickness).is_finite() {
            return None;
        }
        let mut angle = d.y.atan2(d.x);
        if angle < 0.0 {
            angle += std::f64::consts::PI;
        }
        if angle >= std::f64::consts::PI - DEGREE - 1e-10 {
            angle -= std::f64::consts::PI;
        }
        let back = dot(v(angle.cos(), angle.sin()), d) < 0.0;
        let (a, b, len) = if back {
            (w.b, w.a, -len)
        } else {
            (w.a, w.b, len)
        };
        let u = v(d.x / len, d.y / len);
        let normal = perp(u);
        Some(Self {
            a,
            b,
            u,
            normal,
            theta: precision(angle),
            offset: dot(normal, a),
            lo: dot(u, a),
            hi: dot(u, b),
            width: w.thickness,
            index,
            group: 0,
        })
    }

    fn by_angle(&self, other: &Self) -> Ordering {
        compare(self.theta, other.theta).then(self.index.cmp(&other.index))
    }

    fn by_offset(&self, other: &Self) -> Ordering {
        compare(self.offset, other.offset).then(self.index.cmp(&other.index))
    }

    fn by_start(&self, other: &Self) -> Ordering {
        self.group
            .cmp(&other.group)
            .then(compare(self.lo, other.lo))
            .then(self.index.cmp(&other.index))
    }

    fn position(&self, t: f64) -> V {
        add(self.a, mul(self.u, t - self.lo))
    }

    /// Measure part of this face along another one.
    fn project(&self, onto: &Self, part: Range) -> Range {
        let a = dot(onto.u, self.position(part.start));
        let b = dot(onto.u, self.position(part.end));
        Range {
            start: a.min(b),
            end: a.max(b),
        }
    }

    /// The point halfway between this face and the opposite one.
    fn midpoint(&self, opposite: &Self, t: f64) -> V {
        let p = self.position(t);
        add(
            p,
            mul(self.normal, 0.5 * dot(self.normal, sub(opposite.a, p))),
        )
    }

    fn in_opening(&self, gaps: &[Gap]) -> bool {
        let mid = mul(add(self.a, self.b), 0.5);
        gaps.iter().any(|g| {
            if self.width >= g.width
                || (dot(g.n, mid) - g.offset).abs() > g.width * 0.5
                || (self.theta - g.u.y.atan2(g.u.x)).abs() > DEGREE
            {
                return false;
            }
            let a = dot(g.u, self.a);
            let b = dot(g.u, self.b);
            a.min(b) >= g.start - 1.0 && a.max(b) <= g.end + 1.0
        })
    }
}

/// Number the groups by quarter inch thickness in order of first appearance.
fn group_widths(lines: &mut [FaceLine]) {
    let mut first = [0; 257];
    for (i, line) in lines.iter_mut().enumerate() {
        let w = clamp((line.width * 4.0 + 0.5).floor(), 0.0, 256.0) as usize;
        if first[w] == 0 {
            first[w] = i + 1;
        }
        line.group = first[w];
    }
}

/// Merge collinear fragments first. When bridging known walls, do this only
/// for matching thicknesses and remove narrow trim spanning the closed gap.
fn merge_lines(walls: &mut Vec<WallTrace>, gap: f64, bridge: bool) {
    let mut lines: Vec<FaceLine> = walls
        .iter()
        .enumerate()
        .filter(|(_, w)| bridge || !(trace_distance(w.a, w.b) < 0.25))
        .filter_map(|(i, w)| FaceLine::new(w, i))
        .collect();
    let mut gaps: Vec<Gap> = Vec::new();
    let mut merged: Vec<WallTrace> = Vec::with_capacity(lines.len());
    let angle_step = DEGREE * if bridge { 0.5 } else { 0.25 };
    let offset_step = (if bridge { 0.5 } else { 0.1 }) - 1e-07;
    lines.sort_unstable_by(FaceLine::by_angle);
    for parallel in lines.chunk_by_mut(|a, b| b.theta - a.theta < angle_step) {
        // Measure the whole group along its first line.
        let FaceLine { u, normal, .. } = parallel[0];
        for l in parallel.iter_mut() {
            let p = if bridge { mul(add(l.a, l.b), 0.5) } else { l.a };
            l.offset = dot(normal, p);
            let s = dot(u, l.a);
            let t = dot(u, l.b);
            l.lo = s.min(t);
            l.hi = s.max(t);
        }
        parallel.sort_unstable_by(FaceLine::by_offset);
        for collinear in parallel.chunk_by_mut(|a, b| b.offset - a.offset < offset_step) {
            if bridge {
                group_widths(collinear);
            }
            collinear.sort_unstable_by(FaceLine::by_start);
            for run in collinear.chunk_by(|a, b| a.group == b.group) {
                let sum: f64 = run.iter().map(|l| l.offset).sum();
                let offset = sum / run.len() as f64;
                let width = run[0].width;
                let base = mul(normal, offset);
                let mut rest = run.iter().peekable();
                while let Some(line) = rest.next() {
                    let mut end = line.hi;
                    let mut joined = false;
                    while let Some(next) = rest.next_if(|l| l.lo <= end + gap + 1e-07) {
                        if bridge && next.lo > end {
                            gaps.push(Gap {
                                u,
                                n: normal,
                                offset,
                                start: end,
                                end: next.lo,
                                width,
                            });
                        }
                        end = end.max(next.hi);
                        joined = true;
                    }
                    merged.push(if bridge && !joined {
                        walls[line.index]
                    } else {
                        WallTrace {
                            a: add(mul(u, line.lo), base),
                            b: add(mul(u, end), base),
                            thickness: width,
                        }
                    });
                }
            }
        }
    }
    if !gaps.is_empty() {
        merged.retain(|w| FaceLine::new(w, 0).is_some_and(|l| !l.in_opening(&gaps)));
    }
    *walls = merged;
}

/// Two faces, as positions in the sorted list, and where they overlap.
#[derive(Copy, Clone)]
struct Match {
    i: usize,
    j: usize,
    d: f64,
    lo: f64,
    hi: f64,
}

impl Match {
    /// Prefer the thinnest wall, then the longest overlap.
    fn by_priority(&self, other: &Self) -> Ordering {
        let length = |m: &Self| precision(m.hi - m.lo);
        compare(self.d, other.d)
            .then_with(|| compare(length(other), length(self)))
            .then(self.i.cmp(&other.i))
            .then(self.j.cmp(&other.j))
    }
}

/// The distance between two opposing faces and their overlap along the first.
/// Returns `None` when they cannot form a wall.
fn match_faces(a: &FaceLine, b: &FaceLine, o: &TraceOptions) -> Option<(f64, Range)> {
    if b.theta == a.theta && b.offset - a.offset > o.maximum + 0.5 {
        return None;
    }
    let da = dot(a.normal, b.a) - a.offset;
    let db = dot(a.normal, b.b) - a.offset;
    if (da - db).abs() > 0.5 {
        return None;
    }
    let d = precision(((da + db) * 0.5).abs());
    if d < o.minimum - 0.01 || d > o.maximum + 0.01 {
        return None;
    }
    let s = dot(a.u, b.a);
    let t = dot(a.u, b.b);
    let start = a.lo.max(s.min(t));
    let end = a.hi.min(s.max(t));
    if (end - start) + 1e-07 < o.shortest.max(d) {
        return None;
    }
    Some((d, Range { start, end }))
}

/// Returns `None` when the drawing needs too much work or makes too many walls.
fn pair_faces(walls: &[WallTrace], o: &TraceOptions) -> Option<Vec<WallTrace>> {
    let shortest = o.minimum.min(o.shortest);
    let mut lines: Vec<FaceLine> = walls
        .iter()
        .enumerate()
        .filter_map(|(i, w)| FaceLine::new(w, i))
        .filter(|l| (l.hi - l.lo) + 1e-07 >= shortest)
        .collect();
    lines.sort_unstable_by(|a, b| compare(a.theta, b.theta).then_with(|| a.by_offset(b)));

    let mut work = MAX_WORK;
    let mut pairs: Vec<Match> = Vec::new();
    for (i, a) in lines.iter().enumerate() {
        for (j, b) in lines.iter().enumerate().skip(i + 1) {
            if !(b.theta - a.theta <= DEGREE) {
                break;
            }
            work = work.checked_sub(1)?;
            if let Some((d, overlap)) = match_faces(a, b, o) {
                if pairs.len() >= MAX_PAIRS {
                    return None;
                }
                pairs.push(Match {
                    i,
                    j,
                    d,
                    lo: overlap.start,
                    hi: overlap.end,
                });
            }
        }
    }
    pairs.sort_unstable_by(Match::by_priority);

    let mut traces: Vec<WallTrace> = Vec::new();
    // The parts of each face already assigned to a wall, on its own axis.
    let mut used: Vec<Vec<Range>> = vec![Vec::new(); lines.len()];
    let mut taken: Vec<Range> = Vec::new();
    for pair in &pairs {
        let a = &lines[pair.i];
        let b = &lines[pair.j];
        taken.clear();
        taken.extend_from_slice(&used[pair.i]);
        taken.extend(used[pair.j].iter().map(|&part| b.project(a, part)));
        work = work.checked_sub(taken.len())?;
        taken.sort_unstable_by(|p, q| compare(p.start, q.start));
        let mut start = pair.lo;
        // Visit the free space before each assigned part, then after the last.
        for k in 0..=taken.len() {
            if !(start < pair.hi) {
                break;
            }
            let end = taken.get(k).map_or(pair.hi, |t| t.start.min(pair.hi));
            if (end - start) + 1e-07 >= o.shortest.max(pair.d) {
                if traces.len() >= MAX_TRACES {
                    return None;
                }
                traces.push(WallTrace {
                    a: a.midpoint(b, start),
                    b: a.midpoint(b, end),
                    thickness: sixteenth(pair.d),
                });
                let part = Range { start, end };
                used[pair.i].push(part);
                used[pair.j].push(a.project(b, part));
            }
            if let Some(t) = taken.get(k) {
                start = start.max(t.end);
            }
        }
    }
    Some(traces)
}

/// Extend or trim each end to the nearest wall within reach. Every result is
/// measured from the original walls, not from ends that already moved.
fn extend_walls(walls: &mut [WallTrace], paired: bool, join: f64) {
    let original = walls.to_vec();
    let axes: Vec<(V, f64)> = original
        .iter()
        .map(|w| {
            let d = sub(w.b, w.a);
            let len = trace_length(d);
            let dir = if len >= 1e-06 {
                v(d.x / len, d.y / len)
            } else {
                v(0.0, 0.0)
            };
            (dir, len)
        })
        .collect();
    let reach = |w: &WallTrace| join + if paired { w.thickness * 0.5 } else { 0.0 };
    for (i, (wall, a)) in walls.iter_mut().zip(&original).enumerate() {
        let (u, len) = axes[i];
        let reach_a = reach(a);
        let mut best = [f64::INFINITY; 2];
        for (j, (b, &(dir, other_len))) in original.iter().zip(&axes).enumerate() {
            let den = cross(u, dir);
            if j == i || den.abs() < 0.2 {
                continue;
            }
            let reach_b = reach(b);
            let tips = [(a.a, 1.0, &mut wall.a), (a.b, -1.0, &mut wall.b)];
            for ((end, inward, tip), best) in tips.into_iter().zip(&mut best) {
                let t = cross(sub(b.a, end), dir) / den;
                if t.abs() > reach_b + 1e-07
                    || t.abs() >= *best - 1e-07
                    || t * inward > len * 0.5 + 1e-07
                {
                    continue;
                }
                let q = add(end, mul(u, t));
                let s = dot(sub(q, b.a), dir);
                if s < -reach_a - 1e-07 || s > other_len + reach_a + 1e-07 {
                    continue;
                }
                *best = t.abs();
                *tip = if *best > 1e-06 { q } else { end };
            }
        }
    }
}

/// Find the root of a junction, shortening the path on the way.
fn connection(parents: &mut [usize], mut i: usize) -> usize {
    while i != parents[i] {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

/// Move wall ends that nearly touch to their average position.
fn join_tips(walls: &mut [WallTrace], tolerance: f64) {
    let tolerance = tolerance + 1e-07;
    let tips: Vec<V> = walls.iter().flat_map(|w| [w.a, w.b]).collect();
    let mut parents: Vec<usize> = (0..tips.len()).collect();
    for (i, &p) in tips.iter().enumerate() {
        // Skip the other end of the same wall.
        for (j, &q) in tips.iter().enumerate().skip((i / 2 + 1) * 2) {
            if (q.x - p.x).abs() > tolerance
                || (q.y - p.y).abs() > tolerance
                || trace_distance(p, q) > tolerance
            {
                continue;
            }
            let to = connection(&mut parents, j);
            let from = connection(&mut parents, i);
            parents[from] = to;
        }
    }
    let mut sums = vec![(V::default(), 0u32); tips.len()];
    for (i, &p) in tips.iter().enumerate() {
        let (sum, n) = &mut sums[connection(&mut parents, i)];
        *sum = add(*sum, p);
        *n += 1;
    }
    let ends = walls.iter_mut().flat_map(|w| [&mut w.a, &mut w.b]);
    for (i, end) in ends.enumerate() {
        let (sum, n) = sums[connection(&mut parents, i)];
        if n > 1 {
            *end = v(sum.x / f64::from(n), sum.y / f64::from(n));
        }
    }
}

fn valid_options(o: &TraceOptions) -> bool {
    let sum = o.minimum + o.maximum + o.thickness + o.join + o.shortest + o.gap;
    sum.is_finite()
        && o.minimum >= 0.1
        && o.maximum >= o.minimum
        && o.maximum <= 60.0
        && o.thickness > 0.0
        && o.thickness <= 60.0
        && o.join >= 0.0
        && o.shortest >= 1.0
        && o.gap >= 0.0
}

/// Returns `None` for invalid options or when the drawing is too large.
fn trace_walls(input: &[WallTrace], o: &TraceOptions) -> Option<Vec<WallTrace>> {
    if input.len() > MAX_SEGMENTS || !valid_options(o) {
        return None;
    }
    let Some(mut reference) = input.first() else {
        return Some(Vec::new());
    };
    // Align with the longest line so that small angles don't cost precision.
    let mut longest = 0.0;
    for w in input {
        let len = precision(trace_distance(w.a, w.b));
        if len > longest {
            longest = len;
            reference = w;
        }
    }
    let origin = reference.a;
    let axis = unit(sub(reference.b, origin));
    let normal = perp(axis);
    let local = |p: V| {
        let p = sub(p, origin);
        v(precision(dot(p, axis)), precision(dot(p, normal)))
    };
    let mut walls: Vec<WallTrace> = input
        .iter()
        .map(|w| WallTrace {
            a: local(w.a),
            b: local(w.b),
            thickness: 0.0,
        })
        .collect();
    merge_lines(&mut walls, o.join, false);
    if o.pairs {
        walls = pair_faces(&walls, o)?;
        merge_lines(&mut walls, o.maximum + o.join, true);
    } else {
        walls.retain(|w| trace_distance(w.a, w.b) + 1e-07 >= o.shortest);
        for w in &mut walls {
            w.thickness = o.thickness;
        }
    }
    if walls.len() > MAX_TRACES {
        return None;
    }
    extend_walls(&mut walls, o.pairs, o.join);
    join_tips(&mut walls, o.join);
    if o.gap > 0.0 {
        merge_lines(&mut walls, o.gap, true);
    }
    let world = |p: V| rounded(add(origin, add(mul(axis, p.x), mul(normal, p.y))));
    for w in &mut walls {
        w.a = world(w.a);
        w.b = world(w.b);
    }
    walls.retain(|w| trace_distance(w.a, w.b) >= 1.0);
    Some(walls)
}

/// Returns the number of walls, or -1 for invalid or excessive input. The
/// caller frees `*out` through the CRT. It is null when there are no walls.
///
/// # Safety
/// `input` must be null or hold `n` segments. `out` must be writable and must
/// not overlap the input.
#[no_mangle]
pub unsafe extern "C" fn trace_cad_walls(
    input: *mut WallTrace,
    n: i32,
    options: TraceOptions,
    out: *mut *mut WallTrace,
) -> i32 {
    // SAFETY: the caller provides a writable result.
    unsafe { out.write(null_mut()) };
    // Check the count before borrowing that many segments.
    let n = match usize::try_from(n) {
        Ok(n) if n <= MAX_SEGMENTS && (n == 0 || !input.is_null()) => n,
        _ => return -1,
    };
    let input = if n == 0 {
        &[]
    } else {
        // SAFETY: the pointer is not null and the caller passes `n` segments.
        unsafe { std::slice::from_raw_parts(input, n) }
    };
    let Some(walls) = trace_walls(input, &options) else {
        return -1;
    };
    if !walls.is_empty() {
        // SAFETY: `resize` returns a new CRT block of at least this many bytes
        // or ends the process. CRT blocks are aligned to 16 bytes.
        unsafe {
            let block = resize(null_mut(), size_of_val(walls.as_slice())).cast::<WallTrace>();
            std::ptr::copy_nonoverlapping(walls.as_ptr(), block, walls.len());
            out.write(block);
        }
    }
    walls.len() as i32
}

/// Lines collected for tracing. Collection stops at the first one over a limit.
#[derive(Default)]
struct Segments {
    lines: Vec<WallTrace>,
    too_many: bool,
}

impl Segments {
    /// Returns false once the source is over a limit.
    fn add(&mut self, a: V, b: V) -> bool {
        if dist(a, b) < 0.25 {
            return true;
        }
        if self.lines.len() >= MAX_SEGMENTS
            || !(a.x + a.y + b.x + b.y).is_finite()
            || length(a) > 100000000.0
            || length(b) > 100000000.0
        {
            self.too_many = true;
            return false;
        }
        self.lines.push(WallTrace {
            a,
            b,
            thickness: 0.0,
        });
        true
    }

    fn add_path(&mut self, points: &[V], closed: bool) -> bool {
        points.windows(2).all(|p| self.add(p[0], p[1]))
            && match points {
                [first, _, .., last] if closed => self.add(*last, *first),
                _ => true,
            }
    }

    fn trace(&self, o: &TraceOptions) -> Option<Vec<WallTrace>> {
        if self.too_many {
            None
        } else {
            trace_walls(&self.lines, o)
        }
    }
}

fn wall_layer(name: &CStr) -> bool {
    let name = name.to_bytes();
    let contains = |word: &[u8]| {
        name.windows(word.len())
            .any(|part| part.eq_ignore_ascii_case(word))
    };
    contains(b"wall") || contains(b"mur") || contains(b"wand")
}

fn collect_path(
    segments: &mut Segments,
    include: &[bool],
    layer: usize,
    geometry: ImportedGeometry<'_>,
    closed: bool,
) -> bool {
    let ImportedGeometry::Path {
        points,
        hatch: None,
    } = geometry
    else {
        return true;
    };
    include.get(layer) != Some(&true) || segments.add_path(points, closed)
}

fn on_level(row: PlanRef, drawing: PlanRef) -> bool {
    row.is(
        c"levelId",
        drawing.field(c"levels").at(app().level.get()).id(),
    )
}

fn traceable(item: PlanRef, drawing: PlanRef) -> bool {
    !item.is_null()
        && on_level(item, drawing)
        && [c"line", c"polyline", c"rect", c"polygon"]
            .iter()
            .any(|kind| item.is(c"kind", kind))
        && !item.has(c"hatchSpacing")
        && item.field(c"pts").count() >= 2
}

/// A selected address is only an identity. Recover the row from the
/// current plan before reading it, including after an undo or deletion.
fn selected_paths(drawing: PlanRef<'_>) -> impl Iterator<Item = PlanRef<'_>> {
    let rows = drawing.field(c"cadShapes");
    (0..selection_count())
        .map(move |i| rows.resolve_child(selected_at(i)))
        .filter(move |row| traceable(*row, drawing))
}

fn selected_segments(drawing: PlanRef) -> Segments {
    let mut segments = Segments::default();
    for row in selected_paths(drawing) {
        let mut points = row.field(c"pts").children().map(PlanRef::xy);
        let Some(first) = points.next() else {
            continue;
        };
        let mut last = first;
        let mut count = 1;
        for point in points {
            if !segments.add(last, point) {
                return segments;
            }
            last = point;
            count += 1;
        }
        if count >= 3 && row.flag(c"closed") && !segments.add(last, first) {
            break;
        }
    }
    segments
}

fn imported_segments(
    drawing: PlanRef<'_>,
    imported: PlanRef<'_>,
    options: PlanRef<'_>,
) -> Segments {
    let mut segments = Segments::default();
    let layers = imported_source(drawing, imported).field(c"layers");
    if layers.count() > IMPORT_LAYER_LIMIT {
        segments.too_many = true;
        return segments;
    }
    let include: Vec<bool> = (0..layers.count())
        .map(|i| !layer_hidden(options, layers.at(i).text(c"name")))
        .collect();
    if include.is_empty() {
        return segments;
    }
    let complete = visit_drawing(drawing, imported, false, None, |shape| {
        collect_path(
            &mut segments,
            &include,
            shape.source.num(c"l") as usize,
            shape.geometry,
            shape.closed,
        )
    });
    if !complete {
        segments.too_many = true;
    }
    segments
}

/// Count the outlines on each layer that could be wall lines.
fn layer_paths(layers: PlanRef, shapes: PlanRef) -> Vec<i32> {
    let mut counts = vec![0; usize::try_from(layers.count()).unwrap_or(0)];
    for shape in shapes.children() {
        let layer = shape.num(c"l");
        if shape.is(c"t", c"pl")
            && shape.field(c"h").is_null()
            && shape.field(c"p").count() >= 4
            && layer >= 0.0
        {
            if let Some(n) = counts.get_mut(layer as usize) {
                *n += 1;
            }
        }
    }
    counts
}

/// The options and source line segments survive nested dialogs. The
/// drawing itself stays in the plan and is recovered by identity on use.
struct WallLayers {
    rows: CadLayers,
    options: json::Owned,
}

impl WallLayers {
    fn read(drawing: PlanRef, imported: PlanRef) -> Option<Self> {
        let data = imported_source(drawing, imported);
        let layers = data.field(c"layers");
        if layers.count() > IMPORT_LAYER_LIMIT {
            return None;
        }
        let counts = layer_paths(layers, data.field(c"shapes"));
        let rows = CadLayers::wall_paths(layers, &counts);
        let prefer = rows
            .names()
            .any(|name| wall_layer(name) && !layer_hidden(imported, name));
        let mut options = json::Owned::empty_object();
        let mut list = options.edit();
        let mut hidden = list.ensure_array(c"hidden");
        for name in rows.names() {
            if layer_hidden(imported, name) || (prefer && !wall_layer(name)) {
                hidden.append_owned(json::Owned::text(name));
            }
        }
        Some(Self { rows, options })
    }

    fn hide_converted(&self, mut placed: PlanEdit) {
        placed.ensure_array(c"hidden");
        for name in self.rows.names() {
            if !layer_hidden(self.options.view(), name) && !layer_hidden(placed.view(), name) {
                placed
                    .field(c"hidden")
                    .append_owned(json::Owned::text(name));
            }
        }
    }
}

fn import_visible(drawing: PlanRef, placed: PlanRef) -> bool {
    !placed.is_null() && on_level(placed, drawing) && !imported_source(drawing, placed).is_null()
}

/// Split at crossings without duplicating covered walls or openings.
/// The caller rolls back the full command on excessive cuts.
fn place_traces(mut drawing: PlanEdit, level: i32, walls: &[WallTrace]) -> Option<i32> {
    let before = drawing.view().field(c"walls").count();
    let floor = drawing.view().field(c"levels").at(level);
    if floor.is_null() {
        return Some(0);
    }
    let id = floor.id().to_owned();
    let mut added = 0;
    for w in walls {
        let (spans, cover) = uncovered_spans(&mut drawing, &id, w.a, w.b, false);
        let existing = drawing.view().field(c"walls");
        if spans.is_empty() && !cover.is_some_and(|i| existing.at(i).is(c"kind", c"divider")) {
            continue;
        }
        if i64::from(existing.count() - before) + i64::try_from(spans.len()).ok()? > 8192 {
            return None;
        }
        if WallSpec::new(&id, c"wall", w.thickness)
            .insert(&mut drawing, w.a, w.b)
            .is_some()
        {
            added += 1;
        }
    }
    Some(added)
}

/// # Safety
/// The editor lends its plan for this command. No other reference
/// into the drawing may survive the rollback or refresh.
unsafe fn add_traces(walls: Option<&[WallTrace]>) -> i32 {
    let Some(walls) = walls else {
        return -1;
    };
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    if let Some(added) = place_traces(drawing, app().level.get(), walls) {
        return added;
    }
    // SAFETY: the drawing edit has ended before restoring the checkpoint.
    unsafe {
        travel(app().doc.as_ptr(), 0);
        select_one(null_mut());
        refresh();
    }
    -1
}

/// # Safety
/// Run as a single editor command with exclusive drawing access.
#[no_mangle]
pub unsafe extern "C" fn walls_from_cad(
    pairs: bool,
    thickness: f64,
    min_width: f64,
    max_width: f64,
    join: f64,
    min_length: f64,
    gap: f64,
) -> i32 {
    let options = TraceOptions {
        pairs,
        thickness,
        minimum: min_width,
        maximum: max_width,
        join,
        shortest: min_length,
        gap,
    };
    if !on_editor_thread() {
        return 0;
    }
    // SAFETY: collect all input without holding a row across any edits.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(c"cadImports").resolve_child(app().sel.get());
    let segments = if import_visible(drawing, row) {
        let Some(settings) = WallLayers::read(drawing, row) else {
            return -1;
        };
        imported_segments(drawing, row, settings.options.view())
    } else {
        selected_segments(drawing)
    };
    unsafe { add_traces(segments.trace(&options).as_deref()) }
}

struct TraceSources {
    selected: Vec<DrawingRow>,
    imports: Vec<(CString, DrawingRow)>,
}

impl TraceSources {
    fn read(drawing: PlanRef) -> Option<(Self, json::Owned, CString)> {
        let selected_rows = selected_paths(drawing)
            .filter_map(|row| DrawingRow::capture(drawing, c"cadShapes", row.as_ptr().cast_mut()))
            .collect::<Vec<_>>();
        let mut imports = Vec::new();
        let mut rows = json::Owned::empty_array();
        let mut add = |id: &CStr, name: &CStr| {
            let mut item = json::Owned::empty_object();
            item.edit().set_text(c"id", id);
            item.edit().set_text(c"name", name);
            rows.edit().append_owned(item);
        };
        let mut initial = None;
        if !selected_rows.is_empty() {
            add(c"_selection", c"Selected CAD objects");
            initial = Some(c"_selection".to_owned());
        }
        for row in drawing
            .field(c"cadImports")
            .children()
            .filter(|row| import_visible(drawing, *row))
        {
            let raw = row.as_ptr().cast_mut();
            let target = DrawingRow::capture(drawing, c"cadImports", raw)?;
            imports.push((row.id().to_owned(), target));
            add(row.id(), row.text(c"name"));
            if initial.is_none() || selected(raw) {
                initial = Some(row.id().to_owned());
            }
        }
        Some((
            Self {
                selected: selected_rows,
                imports,
            },
            rows,
            initial?,
        ))
    }

    fn selection_current(&self, plan: PlanRef) -> bool {
        let mut current = selected_paths(plan);
        let rows = plan.field(c"cadShapes");
        self.selected.iter().all(|record| {
            let Some(index) = record.locate(plan) else {
                return false;
            };
            current
                .next()
                .is_some_and(|row| row.same_node(rows.at(index)))
        }) && current.next().is_none()
    }

    fn source(&self, plan: PlanRef, key: &CStr) -> Option<LineSource> {
        let mut source = LineSource {
            key: key.to_owned(),
            placement: None,
            layers: None,
            segments: Rc::default(),
            cache: None,
        };
        if key == c"_selection" && !self.selected.is_empty() {
            if !self.selection_current(plan) {
                return None;
            }
            source.segments = Rc::new(selected_segments(plan));
        } else {
            let &(_, row) = self.imports.iter().find(|(id, _)| id.as_c_str() == key)?;
            let imported = plan.field(c"cadImports").at(row.locate(plan)?);
            if !import_visible(plan, imported) {
                return None;
            }
            source.placement = Some((row, imported_source(plan, imported).stamp(0)));
            source.layers = WallLayers::read(plan, imported);
            source.rebuild(plan, imported);
        }
        Some(source)
    }
}

type Traces = Option<Rc<[WallTrace]>>;

struct LineSource {
    key: CString,
    placement: Option<(DrawingRow, u64)>,
    layers: Option<WallLayers>,
    segments: Rc<Segments>,
    cache: Option<(u64, Traces)>,
}

impl LineSource {
    fn locate(&self, plan: PlanRef) -> Option<i32> {
        let (target, stamp) = self.placement?;
        let index = target.locate(plan)?;
        let row = plan.field(c"cadImports").at(index);
        (imported_source(plan, row).stamp(0) == stamp).then_some(index)
    }

    fn rebuild(&mut self, plan: PlanRef, row: PlanRef) {
        self.segments = Rc::new(match &self.layers {
            Some(layers) => imported_segments(plan, row, layers.options.view()),
            None => Segments {
                too_many: true,
                ..Default::default()
            },
        });
        self.cache = None;
    }

    fn compute(&mut self, options: PlanRef) -> Traces {
        let stamp = options.stamp(0);
        if let Some((key, result)) = &self.cache {
            if *key == stamp {
                return result.clone();
            }
        }
        let result = self.segments.trace(&trace_options(options)).map(Rc::from);
        self.cache = Some((stamp, result.clone()));
        result
    }
}

struct Conversion {
    mark: DrawingMark,
    view: ViewMark,
    initial: json::Owned,
    choices: TraceSources,
    source: RefCell<LineSource>,
    busy: Cell<bool>,
}

impl Conversion {
    fn current(&self) -> bool {
        self.mark.current() && self.view.current()
    }

    fn configure(&self, plan: PlanRef, key: &CStr) -> Option<()> {
        if !self.mark.matches(plan) {
            return None;
        }
        let mut source = self.source.try_borrow_mut().ok()?;
        if source.key.as_c_str() != key {
            *source = self.choices.source(plan, key)?;
        }
        Some(())
    }

    fn layer_form(&self) -> Option<LayerForm> {
        let source = self.source.try_borrow().ok()?;
        let layers = source.layers.as_ref()?;
        Some(layers.rows.form(CadMapping::Walls, layers.options.view()))
    }

    fn update_layers(&self, plan: PlanRef, key: &CStr, form: LayerForm) {
        let Ok(mut source) = self.source.try_borrow_mut() else {
            return;
        };
        if source.key.as_c_str() != key {
            return;
        }
        let Some(index) = source.locate(plan) else {
            return;
        };
        let Some(layers) = &mut source.layers else {
            return;
        };
        form.apply(layers.options.edit());
        source.rebuild(plan, plan.field(c"cadImports").at(index));
    }
}

fn centerlines(opts: PlanRef) -> bool {
    opts.is(c"mode", c"centerlines")
}

fn trace_options(opts: PlanRef) -> TraceOptions {
    let a = opts.num(c"min");
    let b = opts.num(c"max");
    TraceOptions {
        pairs: !centerlines(opts),
        thickness: opts.num(c"thickness"),
        minimum: a.min(b),
        maximum: a.max(b),
        join: opts.num(c"join"),
        shortest: opts.num(c"length"),
        gap: opts.num(c"gap"),
    }
}

/// The inspector checks the edit window and ticket before any changes.
/// Opening the layer dialog can repaint the preview on this same thread.
extern "C" fn trace_controls(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let Some(state) = InspectorContext::<Conversion>::lookup(ctx) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, ctx) else {
        return;
    };
    if !state.current() || state.busy.get() {
        return;
    }
    let _dispatch = TemporaryCell::new(&state.busy, true);
    let Some(draft) = ui.draft(state.initial.view()) else {
        return;
    };
    let options = draft.view();
    let key = options.text(c"source");
    let layers = ui
        .edit(|edit| edit.view().flag(c"_layers"))
        .unwrap_or(false);
    // SAFETY: the drawing belongs to this editor. Only owned linework
    // and layer choices escape the short read before running the child.
    if state
        .configure(unsafe { PlanRef::from_raw(plan()) }, key)
        .is_none()
    {
        return;
    }
    if layers && ui.active() && state.current() {
        if let Some(form) = state.layer_form() {
            // SAFETY: the parent inspector and its registration are active.
            if let Some(form) = unsafe { form.run(h) } {
                if state.current() && ui.active() {
                    // SAFETY: reacquire the drawing after modal callbacks.
                    state.update_layers(unsafe { PlanRef::from_raw(plan()) }, key, form);
                }
            }
        }
    }
    if !ui.on_page(wide_str!("Source")) || !state.current() {
        return;
    }
    let (layered, drawing) = {
        let Ok(source) = state.source.try_borrow() else {
            return;
        };
        (
            source
                .layers
                .as_ref()
                .is_some_and(|layers| layers.rows.names().next().is_some()),
            source.placement.is_some(),
        )
    };
    let pairs = !centerlines(options);
    ui.enable_input(c"_layers", layered);
    ui.enable_input(c"thickness", !pairs);
    ui.enable_input(c"min", pairs);
    ui.enable_input(c"max", pairs);
    ui.enable_input(c"hide", drawing);
}

fn preview_tip(pos: V, offset: V, zoom: f64) -> tagPOINT {
    let p = add(offset, mul(pos, zoom));
    tagPOINT {
        x: p.x.round() as i32,
        y: p.y.round() as i32,
    }
}

/// `n` is `None` when the conversion is too large.
fn trace_caption(n: Option<usize>, centerlines: bool, total: &str) -> String {
    match n {
        None => "Too many segments. Choose fewer layers.".into(),
        Some(0) if centerlines => "No lines long enough.".into(),
        Some(0) => "No wall pairs found. Check layers or spacing.".into(),
        Some(1) => format!("1 wall\n{total} in all"),
        Some(n) => format!("{n} walls\n{total} in all"),
    }
}

fn paint_traces(
    canvas: &mut SavedDc,
    mut rect: tagRECT,
    lines: &[WallTrace],
    walls: &[WallTrace],
    caption: &[u16],
) {
    canvas.clear_window(rect);
    let mut message = rect;
    rect.bottom = rect
        .bottom
        .saturating_sub(canvas.text_height().saturating_add(3).saturating_mul(3));
    message.top = rect.bottom;
    canvas.wrapped_caption(message, caption);
    let mut b = Bounds::default();
    for w in lines {
        grow(&mut b, w.a);
        grow(&mut b, w.b);
    }
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if !b.valid || width < 30 || height < 30 || !canvas.clip(rect) {
        return;
    }
    let size = sub(b.hi, b.lo);
    let zoom =
        (f64::from(width - 28) / size.x.max(1.)).min(f64::from(height - 28) / size.y.max(1.));
    let offset = sub(
        v(
            (f64::from(rect.right) + f64::from(rect.left)) * 0.5,
            (f64::from(rect.bottom) + f64::from(rect.top)) * 0.5,
        ),
        mul(add(b.hi, b.lo), zoom * 0.5),
    );
    let gray = canvas.gray_text();
    for w in lines {
        canvas.line(
            preview_tip(w.a, offset, zoom),
            preview_tip(w.b, offset, zoom),
            gray,
        );
    }
    for w in walls {
        let side = mul(perp(unit(sub(w.b, w.a))), w.thickness * 0.5);
        let q = [
            add(w.a, side),
            add(w.b, side),
            sub(w.b, side),
            sub(w.a, side),
        ]
        .map(|p| preview_tip(p, offset, zoom));
        canvas.polygon(
            &q,
            u32::from_le_bytes([47, 125, 225, 0]),
            u32::from_le_bytes([162, 197, 242, 0]),
        );
    }
}

/// # Safety
/// The inspector supplies a live preview DC and a read-only draft. Its
/// opaque ticket is checked before accessing any dialog state.
unsafe extern "C" fn trace_preview(
    dc: *mut c_void,
    rect: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let Some(state) = InspectorContext::<Conversion>::lookup(ctx) else {
        return;
    };
    if !state.current() {
        return;
    }
    // SAFETY: read the draft and live drawing synchronously. Neither
    // the drawing nor a borrow of the source cache crosses GDI calls.
    let (drawing, options) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(draft)) };
    if state.configure(drawing, options.text(c"source")).is_none() {
        return;
    }
    let (segments, traces) = {
        let Ok(mut source) = state.source.try_borrow_mut() else {
            return;
        };
        (source.segments.clone(), source.compute(options))
    };
    let walls = traces.as_deref().unwrap_or_default();
    let total = walls.iter().map(|wall| dist(wall.a, wall.b)).sum();
    let caption = trace_caption(
        traces.as_ref().map(|walls| walls.len()),
        centerlines(options),
        &plan_length_text(drawing, total),
    );
    let caption: Vec<u16> = caption.encode_utf16().chain([0]).collect();
    // SAFETY: the inspector retains the DC until we return. SaveDC
    // also protects early returns when clipping or drawing fails.
    let Some(mut canvas) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    paint_traces(&mut canvas, rect, &segments.lines, walls, &caption);
}

pub(crate) fn has_wall_sources(drawing: PlanRef<'_>) -> bool {
    drawing
        .field(c"cadImports")
        .children()
        .any(|row| import_visible(drawing, row))
        || selected_paths(drawing).next().is_some()
}

/// # Safety
/// The editor's current drawing must be readable during this query.
#[no_mangle]
pub unsafe extern "C" fn cad_walls_available() -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: no UI calls or drawing changes during this scan.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    has_wall_sources(drawing)
}

/// Dialog choices kept for the next conversion in this session.
#[derive(Copy, Clone)]
struct LastChoices {
    single: bool,
    hide: bool,
    minimum: f64,
    maximum: f64,
    gap: f64,
}

// The dialog only runs on the interface thread.
thread_local! {
    static LAST: Cell<LastChoices> = const {
        Cell::new(LastChoices {
            single: false,
            hide: false,
            minimum: 2.0,
            maximum: 16.0,
            gap: 0.0,
        })
    };
}

fn conversion_controls(sources: json::Owned) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Source"), c"source", wide_str!("Drawing"), CHOICE)
        .items(sources);
    fields
        .add(
            wide_str!("Source"),
            c"_layers",
            wide_str!("Layers with wall lines"),
            ACTION_FIELD,
        )
        .options(c"Select Layers...");
    fields
        .add(wide_str!("Source"), c"mode", wide_str!("Lines are"), CHOICE)
        .options(c"pairs=Wall faces (double lines)|centerlines=Centerlines (single lines)");
    fields
        .add(
            wide_str!("Source"),
            c"thickness",
            wide_str!("Centerline wall thickness"),
            POSITIVE,
        )
        .range(6., 0.5f64, 48.);
    fields
        .add(
            wide_str!("Source"),
            c"min",
            wide_str!("Thinnest wall"),
            POSITIVE,
        )
        .range(2., 0.5f64, 48.);
    fields
        .add(
            wide_str!("Source"),
            c"max",
            wide_str!("Thickest wall"),
            POSITIVE,
        )
        .range(16., 1., 60.);
    fields
        .add(
            wide_str!("Source"),
            c"gap",
            wide_str!("Close gaps up to"),
            DISTANCE,
        )
        .range(0., 0., 1200.);
    fields.add(
        wide_str!("Source"),
        c"hide",
        wide_str!("Hide converted drawing layers"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Options"),
            c"join",
            wide_str!("Join tolerance"),
            DISTANCE,
        )
        .range(1., 0., 120.);
    fields
        .add(
            wide_str!("Options"),
            c"length",
            wide_str!("Minimum wall length"),
            POSITIVE,
        )
        .range(6., 1., 120000.);
    fields
        .add(
            wide_str!("Options"),
            c"_note",
            wide_str!("Door and window gaps"),
            READ_FIELD,
        )
        .options(c"Set the gap to zero to keep openings.");
    fields
        .add(
            wide_str!("Options"),
            c"_limit",
            wide_str!("Limits"),
            READ_FIELD,
        )
        .options(c"16,384 segments and 4,096 walls per conversion.");
    fields
}

impl LastChoices {
    fn draft(self, initial: &CStr, drawing: PlanRef) -> json::Owned {
        let mut draft = json::Owned::empty_object();
        let mut row = draft.edit();
        row.set_text(c"source", initial);
        row.set_text(
            c"mode",
            if self.single {
                c"centerlines"
            } else {
                c"pairs"
            },
        );
        row.set_number(
            c"thickness",
            clamp(
                drawing.settings().number(c"exteriorWallThickness", 6.),
                0.5,
                48.,
            ),
        );
        row.set_number(c"min", self.minimum);
        row.set_number(c"max", self.maximum);
        row.set_number(c"join", 1.);
        row.set_number(c"length", 6.);
        row.set_number(c"gap", self.gap);
        row.set_flag(c"hide", self.hide);
        draft
    }
    fn read(options: PlanRef) -> Self {
        Self {
            single: centerlines(options),
            minimum: options.num(c"min"),
            maximum: options.num(c"max"),
            gap: options.num(c"gap"),
            hide: options.flag(c"hide"),
        }
    }
}

/// # Safety
/// Called by the editor with no outstanding references into the live
/// drawing. The command may open nested windows or roll back a change.
#[no_mangle]
pub unsafe extern "C" fn convert_cad_walls() -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    // SAFETY: gather only owned choices, linework and identities before
    // dispatching messages. No reference into a CAD file stays live.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some((choices, sources, key)) = TraceSources::read(drawing) else {
        unsafe {
            notice(wide_ptr!(
                "Import a drawing on this floor or select CAD lines and polylines to convert."
            ))
        };
        return false;
    };
    let Some(source) = choices.source(drawing, &key) else {
        return false;
    };
    let initial = LAST.get().draft(&key, drawing);
    let Some(mut draft) = initial.view().duplicate() else {
        return false;
    };
    let state = Rc::new(Conversion {
        mark,
        view: ViewMark::capture(),
        initial,
        choices,
        source: RefCell::new(source),
        busy: Cell::new(false),
    });
    let Some(registration) = InspectorContext::register(state.clone()) else {
        return false;
    };
    let ui = Inspector {
        owner: app().main.get(),
        context: registration.token(),
        on_edit: Some(trace_controls),
        diagram: Some(trace_preview),
        ..Default::default()
    };
    let mut fields = conversion_controls(sources);
    // SAFETY: fields, draft and registration outlive both callbacks.
    let accepted = unsafe { fields.edit_using(wide_str!("Convert CAD to Walls"), &mut draft, ui) };
    std::mem::drop(registration);
    if !accepted || !state.current() {
        return false;
    }
    let options = draft.view();
    // SAFETY: reacquire only after confirming the document, view and floor.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if state.configure(drawing, options.text(c"source")).is_none() {
        return false;
    }
    let Ok(state) = Rc::try_unwrap(state) else {
        return false;
    };
    let mut source = state.source.into_inner();
    if source.placement.is_some() {
        if source.locate(drawing).is_none() {
            return false;
        }
    } else if !state.choices.selection_current(drawing) {
        return false;
    }
    let last = LastChoices::read(options);
    LAST.set(last);
    let walls = source.compute(options);
    // SAFETY: only the detached traces are used while changing the plan.
    let added = unsafe { add_traces(walls.as_deref()) };
    if added > 0 {
        if !mark.current() || !state.view.current() {
            return true;
        }
        if last.hide {
            if let Some(layers) = &source.layers {
                // SAFETY: resolve the placement again and end the shared
                // read before applying its selected layers, without callbacks.
                if let Some(index) = source.locate(unsafe { PlanRef::from_raw(plan()) }) {
                    let drawing = unsafe { PlanEdit::from_raw(plan()) };
                    layers.hide_converted(drawing.into_field(c"cadImports").into_at(index));
                }
            }
        }
        unsafe { select_one(null_mut()) };
    } else {
        let message = if added < 0 {
            wide_ptr!("This conversion is too large. Select fewer layers or lines.")
        } else if walls.as_ref().is_some_and(|walls| !walls.is_empty()) {
            wide_ptr!("The selected lines are already covered by walls.")
        } else {
            wide_ptr!("No walls found. Check the drawing, layers, line type and thickness range.")
        };
        // SAFETY: the message is static and no plan references remain.
        unsafe { notice(message) };
    }
    added > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: TraceOptions = TraceOptions {
        pairs: true,
        thickness: 6.0,
        minimum: 2.0,
        maximum: 16.0,
        join: 1.0,
        shortest: 6.0,
        gap: 0.0,
    };

    fn line(ax: f64, ay: f64, bx: f64, by: f64) -> WallTrace {
        WallTrace {
            a: v(ax, ay),
            b: v(bx, by),
            thickness: 0.0,
        }
    }

    /// Both ends with the leftmost first. Their order follows the source line.
    fn ends(w: &WallTrace) -> [f64; 4] {
        let (a, b) = if w.a.x <= w.b.x {
            (w.a, w.b)
        } else {
            (w.b, w.a)
        };
        [a.x, a.y, b.x, b.y]
    }

    #[test]
    fn faces_become_a_joined_room() {
        let outer = [v(0.0, 0.0), v(240.0, 0.0), v(240.0, 120.0), v(0.0, 120.0)];
        let inner = [v(6.0, 6.0), v(234.0, 6.0), v(234.0, 114.0), v(6.0, 114.0)];
        let mut source = Segments::default();
        assert!(source.add_path(&outer, true) && source.add_path(&inner, true));
        assert_eq!(source.lines.len(), 8);
        let walls = source.trace(&OPTIONS).unwrap();
        assert_eq!(walls.len(), 4);
        assert!(walls.iter().all(|w| w.thickness == 6.0));
        // Every corner is shared by exactly two walls.
        for corner in [v(3.0, 3.0), v(237.0, 3.0), v(237.0, 117.0), v(3.0, 117.0)] {
            let tips = walls.iter().flat_map(|w| [w.a, w.b]);
            assert_eq!(tips.filter(|&p| dist(p, corner) < 1e-9).count(), 2);
        }
    }

    #[test]
    fn gaps_close_only_when_requested() {
        let faces = [
            line(0.0, 0.0, 240.0, 0.0),
            line(0.0, 6.0, 100.0, 6.0),
            line(136.0, 6.0, 240.0, 6.0),
        ];
        assert_eq!(trace_walls(&faces, &OPTIONS).unwrap().len(), 2);
        let closed = TraceOptions {
            gap: 36.0,
            ..OPTIONS
        };
        let walls = trace_walls(&faces, &closed).unwrap();
        assert_eq!(walls.len(), 1);
        assert_eq!(ends(&walls[0]), [0.0, 3.0, 240.0, 3.0]);
    }

    #[test]
    fn centerlines_merge_fragments_and_drop_short_lines() {
        let single = TraceOptions {
            pairs: false,
            thickness: 4.5,
            ..OPTIONS
        };
        let lines = [
            line(50.0, 0.0, 120.0, 0.0),
            line(60.0, 0.0, 0.0, 0.0),
            line(0.0, 40.0, 3.0, 40.0),
        ];
        let walls = trace_walls(&lines, &single).unwrap();
        assert_eq!(walls.len(), 1);
        assert_eq!(ends(&walls[0]), [0.0, 0.0, 120.0, 0.0]);
        assert_eq!(walls[0].thickness, 4.5);
    }

    #[test]
    fn unusable_lines_are_ignored() {
        let lines = [
            line(f64::NAN, 0.0, 10.0, 0.0),
            line(5.0, 5.0, 5.0, 5.0),
            line(0.0, 0.0, 100.0, 0.0),
            line(0.0, 4.0, 100.0, 4.0),
        ];
        let walls = trace_walls(&lines, &OPTIONS).unwrap();
        assert_eq!(walls.len(), 1);
        assert_eq!(walls[0].thickness, 4.0);
        // An infinite line becomes the origin, which leaves nothing to trace.
        let lines = [line(f64::INFINITY, 0.0, 0.0, 0.0), lines[2]];
        assert!(trace_walls(&lines, &OPTIONS).unwrap().is_empty());
    }

    #[test]
    fn limits_and_options_are_checked() {
        let rows = |n: usize| -> Vec<WallTrace> {
            let row = |i| line(0.0, i as f64 * 20.0, 100.0, i as f64 * 20.0);
            (0..n).map(row).collect()
        };
        let single = TraceOptions {
            pairs: false,
            ..OPTIONS
        };
        let traced = trace_walls(&rows(MAX_TRACES), &single).unwrap();
        assert_eq!(traced.len(), MAX_TRACES);
        assert!(trace_walls(&rows(MAX_TRACES + 1), &single).is_none());
        assert!(trace_walls(&rows(MAX_SEGMENTS + 1), &OPTIONS).is_none());
        assert!(trace_walls(&[], &OPTIONS).unwrap().is_empty());
        for (minimum, maximum, gap) in [
            (0.0, 16.0, 0.0),
            (8.0, 4.0, 0.0),
            (2.0, 61.0, 0.0),
            (2.0, 16.0, -1.0),
            (f64::NAN, 16.0, 0.0),
            (2.0, 16.0, f64::INFINITY),
        ] {
            let bad = TraceOptions {
                minimum,
                maximum,
                gap,
                ..OPTIONS
            };
            assert!(trace_walls(&[], &bad).is_none());
        }
    }

    #[test]
    fn exported_results_use_crt_memory() {
        let mut faces = [line(0.0, 0.0, 100.0, 0.0), line(0.0, 6.0, 100.0, 6.0)];
        let mut out = std::ptr::dangling_mut();
        // SAFETY: each count matches the array, or is rejected before any read.
        unsafe {
            let input = faces.as_mut_ptr();
            assert_eq!(trace_cad_walls(input, 2, OPTIONS, &mut out), 1);
            assert_eq!(ends(&*out), [0.0, 3.0, 100.0, 3.0]);
            free(out.cast());
            for (input, n, expected) in [
                (input, -1, -1),
                (input, MAX_SEGMENTS as i32 + 1, -1),
                (null_mut(), 1, -1),
                (null_mut(), 0, 0),
                (input, 1, 0),
            ] {
                out = std::ptr::dangling_mut();
                assert_eq!(trace_cad_walls(input, n, OPTIONS, &mut out), expected);
                assert!(out.is_null());
            }
        }
    }

    #[test]
    fn segments_stop_at_the_limits() {
        let mut s = Segments::default();
        assert!(s.add_path(&[], true) && s.add_path(&[v(1.0, 1.0)], true));
        assert!(s.add_path(&[v(0.0, 0.0), v(9.0, 0.0)], true));
        assert_eq!(s.lines.len(), 1);
        assert!(s.add(v(0.0, 0.0), v(0.2, 0.0)));
        assert_eq!(s.lines.len(), 1);
        assert!(!s.add(v(0.0, 0.0), v(2e8, 0.0)));
        assert!(s.too_many && s.trace(&OPTIONS).is_none());

        let mut s = Segments::default();
        assert!((0..MAX_SEGMENTS).all(|_| s.add(v(0.0, 0.0), v(9.0, 0.0))));
        assert!(!s.too_many);
        assert!(!s.add(v(0.0, 0.0), v(9.0, 0.0)) && s.too_many);
    }

    #[test]
    fn imported_paths_follow_their_layer() {
        let points = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0)];
        let visit = |closed, hatch, include: &[bool]| {
            let mut segments = Segments::default();
            let geometry = ImportedGeometry::Path {
                points: &points,
                hatch,
            };
            assert!(collect_path(&mut segments, include, 0, geometry, closed));
            segments.lines.len()
        };
        assert_eq!(visit(true, None, &[true]), 3);
        assert_eq!(visit(true, None, &[false]), 0);
        assert_eq!(visit(true, None, &[]), 0);
        assert_eq!(visit(false, None, &[true]), 2);
        assert_eq!(visit(false, Some((0., 1.)), &[true]), 0);
    }

    #[test]
    fn wall_layers_match_anywhere_in_any_case() {
        for name in [c"A-WALL", c"Drywalls", c"murs", c"AussenWand", c"wawall"] {
            assert!(wall_layer(name), "{name:?}");
        }
        for name in [c"", c"wa", c"Furniture", c"WAL", c"mu-r"] {
            assert!(!wall_layer(name), "{name:?}");
        }
    }

    #[test]
    fn captions_describe_the_result() {
        assert_eq!(trace_caption(Some(1), false, "10'"), "1 wall\n10' in all");
        assert_eq!(trace_caption(Some(2), true, "20'"), "2 walls\n20' in all");
        assert_eq!(trace_caption(Some(0), true, ""), "No lines long enough.");
        assert!(trace_caption(Some(0), false, "").starts_with("No wall pairs"));
        assert!(trace_caption(None, true, "").starts_with("Too many"));
    }
}
