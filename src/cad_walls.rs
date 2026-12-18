//! Converts CAD linework into walls.
//!
//! `trace_walls` pairs parallel faces, or reads lines as wall centerlines, then
//! joins corners and closes gaps. It works on slices and owned buffers. The
//! remaining unsafe code reads the live plan, or is part of the C ABI and
//! Win32 boundary.
use crate::*;
use std::cell::Cell;
use std::cmp::Ordering;
use std::ffi::CStr;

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

/// Frees an editable tree built for a conversion.
struct OwnedTree(*mut Json);

impl OwnedTree {
    fn new(kind: i32) -> Self {
        Self(node(kind))
    }
}

impl Drop for OwnedTree {
    fn drop(&mut self) {
        // SAFETY: this value owns the whole tree, and null is accepted.
        unsafe { crate::drop(self.0) };
    }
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

struct ImportedLines<'a> {
    include: &'a [bool],
    segments: &'a mut Segments,
}

/// # Safety
/// `ctx` must be the `ImportedLines` paired with this callback, and `e` a live
/// element with `n` points.
unsafe extern "C" fn imported_lines(ctx: *mut c_void, e: *mut ImportElement) -> bool {
    // SAFETY: the visitor passes its context and one element, both unshared.
    let (s, e) = unsafe { (&mut *ctx.cast::<ImportedLines>(), &*e) };
    if e.kind != IMPORT_PATH || e.hatch {
        return true;
    }
    // SAFETY: the element borrows its source from the unchanged drawing.
    let layer = unsafe { PlanRef::from_raw(e.source) }.num(c"l") as i32;
    let included = usize::try_from(layer).ok().and_then(|i| s.include.get(i));
    if included != Some(&true) || e.n <= 0 || e.points.is_null() {
        return true;
    }
    // SAFETY: a path has `n` points which live until this callback returns.
    let points = unsafe { std::slice::from_raw_parts(e.points, e.n as usize) };
    s.segments.add_path(points, e.closed)
}

/// # Safety
/// `o` must be null or belong to the current plan.
unsafe fn traceable(o: *mut Json) -> bool {
    let item = PlanRef::from_raw(o);
    here(o)
        && [c"line", c"polyline", c"rect", c"polygon"]
            .iter()
            .any(|kind| item.is(c"kind", kind))
        && item.field(c"hatchSpacing").is_null()
        && item.field(c"pts").count() >= 2
        && CStr::from_ptr(entity_group(plan(), o)) == c"cadShapes"
}

/// # Safety
/// The current plan must stay unchanged during the call.
unsafe fn selected_segments() -> Segments {
    let mut segments = Segments::default();
    for i in 0..selection_count() {
        let o = selected_at(i);
        if !traceable(o) {
            continue;
        }
        let item = PlanRef::from_raw(o);
        let points: Vec<V> = item.field(c"pts").children().map(PlanRef::xy).collect();
        if !segments.add_path(&points, item.flag(c"closed")) {
            break;
        }
    }
    segments
}

/// # Safety
/// `imported` must be a drawing in the current plan, and `options` a live tree.
unsafe fn imported_segments(imported: *mut Json, options: *mut Json) -> Segments {
    let mut segments = Segments::default();
    let layers = PlanRef::from_raw(cad_source_data(plan(), imported)).field(c"layers");
    if layers.count() > IMPORT_LAYER_LIMIT {
        segments.too_many = true;
        return segments;
    }
    let include: Vec<bool> = (0..layers.count())
        .map(|i| !cad_layer_hidden(options, layers.at(i).text(c"name").as_ptr().cast_mut()))
        .collect();
    if include.is_empty() {
        return segments;
    }
    let mut lines = ImportedLines {
        include: &include,
        segments: &mut segments,
    };
    let complete = visit_import(
        plan(),
        imported,
        false,
        null_mut(),
        Some(imported_lines),
        (&raw mut lines).cast(),
    );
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

/// A drawing on the current floor, or the selected CAD objects when `imported`
/// is null. The drawing belongs to the plan.
struct LineSource {
    imported: *mut Json,
    layers: OwnedTree,
    options: OwnedTree,
    segments: Segments,
}

impl LineSource {
    /// A source with nothing collected yet.
    fn empty() -> Self {
        Self {
            imported: null_mut(),
            layers: OwnedTree(null_mut()),
            options: OwnedTree(null_mut()),
            segments: Segments::default(),
        }
    }

    /// # Safety
    /// `imported` must be null or a drawing in the current plan. It must outlive
    /// every use of this source.
    unsafe fn new(imported: *mut Json) -> Self {
        let mut source = Self::empty();
        if !imported.is_null() {
            source.imported = imported;
            source.layers = OwnedTree::new(ARRAY);
            source.options = OwnedTree::new(OBJECT);
            if !source.list_layers() {
                source.segments.too_many = true;
                return source;
            }
        }
        source.collect();
        source
    }

    /// Start with the visible layers, or only those named as walls if any.
    /// Returns false when the drawing has too many.
    ///
    /// # Safety
    /// The drawing must still belong to the current plan.
    unsafe fn list_layers(&mut self) -> bool {
        let data = cad_source_data(plan(), self.imported);
        let layers = get(data, c"layers".as_ptr().cast_mut());
        if count(layers) > IMPORT_LAYER_LIMIT {
            return false;
        }
        let counts = layer_paths(
            PlanRef::from_raw(layers),
            PlanRef::from_raw(data).field(c"shapes"),
        );
        let mut prefer = false;
        for (i, &n) in (0..).zip(&counts) {
            if n == 0 {
                continue;
            }
            let l = push(self.layers.0, copy(at(layers, i)));
            setnum(l, c"count".as_ptr().cast_mut(), f64::from(n));
            let name = PlanRef::from_raw(l).text(c"name");
            if wall_layer(name) && !cad_layer_hidden(self.imported, name.as_ptr().cast_mut()) {
                prefer = true;
            }
        }
        let hidden = put(self.options.0, c"hidden".as_ptr().cast_mut(), node(ARRAY));
        for layer in PlanRef::from_raw(self.layers.0).children() {
            let name = layer.text(c"name");
            let text = name.as_ptr().cast_mut();
            if cad_layer_hidden(self.imported, text) || (prefer && !wall_layer(name)) {
                push(hidden, string_value(text));
            }
        }
        true
    }

    /// # Safety
    /// The drawing must still belong to the current plan.
    unsafe fn collect(&mut self) {
        self.segments = if self.imported.is_null() {
            selected_segments()
        } else {
            imported_segments(self.imported, self.options.0)
        };
    }

    /// Hide the layers that were converted.
    ///
    /// # Safety
    /// The drawing must still belong to the current plan, with no borrow of it
    /// in use.
    unsafe fn hide_layers(&self) {
        if self.imported.is_null() {
            return;
        }
        let hidden = ensure(self.imported, c"hidden".as_ptr().cast_mut(), ARRAY);
        for layer in PlanRef::from_raw(self.layers.0).children() {
            let name = layer.text(c"name").as_ptr().cast_mut();
            if !cad_layer_hidden(self.options.0, name) && !cad_layer_hidden(self.imported, name) {
                push(hidden, string_value(name));
            }
        }
    }
}

/// Use the regular wall command so intersections split at crossings and
/// existing walls or openings aren't duplicated. Roll back excessive cuts.
/// Returns the number of walls added, or -1 when there are too many.
///
/// # Safety
/// No borrow of the current plan may be in use.
unsafe fn add_traces(walls: Option<&[WallTrace]>) -> i32 {
    let Some(walls) = walls else {
        return -1;
    };
    let mut added = 0;
    let p = plan();
    let existing = get(p, c"walls".as_ptr().cast_mut());
    let before = count(existing);
    let level = level_id();
    for w in walls {
        let mut free_count = 0;
        let mut cover = null_mut();
        let parts = wall_spans(p, level, w.a, w.b, false, &mut cover, &mut free_count);
        free(parts.cast());
        if free_count == 0 && !PlanRef::from_raw(cover).is(c"kind", c"divider") {
            continue;
        }
        if (count(existing) - before) + free_count > 8192 {
            travel(app().doc.as_ptr(), 0);
            select_one(null_mut());
            refresh();
            return -1;
        }
        let kind = c"wall".as_ptr().cast_mut();
        if !wall_add(p, level, w.a, w.b, w.thickness, kind).is_null() {
            added += 1;
        }
    }
    added
}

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
    let drawing = here(app().sel.get()) && !cad_source_data(plan(), app().sel.get()).is_null();
    let source = LineSource::new(if drawing { app().sel.get() } else { null_mut() });
    add_traces(source.segments.trace(&options).as_deref())
}

/// The state behind the conversion dialog. Its callbacks borrow it only
/// between calls that can run a message loop.
struct Conversion {
    draft: *mut Json,
    source: LineSource,
    /// `None` when the source or the result is too large.
    walls: Option<Vec<WallTrace>>,
    /// The options behind `walls`, or zero when they are out of date.
    stamp: u64,
}

impl Conversion {
    /// # Safety
    /// `key` must be terminated text, and the current plan must be unchanged
    /// since the source was read.
    unsafe fn configure_source(&mut self, key: *mut i8) {
        let o = find_id(get(plan(), c"cadImports".as_ptr().cast_mut()), key);
        let unread = o.is_null() && self.source.segments.lines.is_empty();
        if (o != self.source.imported || unread) && (o.is_null() || here(o)) {
            self.source = LineSource::new(o);
            self.stamp = 0;
        }
    }

    /// # Safety
    /// `opts` must be a live tree, with the plan as for `configure_source`.
    unsafe fn compute(&mut self, opts: *mut Json) {
        self.configure_source(text(opts, c"source".as_ptr().cast_mut()));
        let stamp = json_stamp(0, opts);
        if stamp != 0 && self.stamp == stamp {
            return;
        }
        self.stamp = stamp;
        let options = trace_options(PlanRef::from_raw(opts));
        self.walls = self.source.segments.trace(&options);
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

/// # Safety
/// `ctx` must be the `Conversion` paired with this callback.
unsafe extern "C" fn trace_controls(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let c = ctx.cast::<Conversion>();
    let draft = (*c).draft;
    let source = c"source".as_ptr().cast_mut();
    let key = if get(changes, source).is_null() {
        text(draft, source)
    } else {
        text(changes, source)
    };
    let (imported, layers, options) = {
        // SAFETY: the dialog runs on this thread and nothing else has a borrow.
        let c = &mut *c;
        c.configure_source(key);
        let s = &c.source;
        (s.imported, s.layers.0, s.options.0)
    };
    // The layer dialog runs a message loop, which can repaint the preview from
    // the same context. Borrow the conversion again only after it returns.
    if flag(changes, c"_layers".as_ptr().cast_mut())
        && !imported.is_null()
        && edit_import_layers(h, layers, null_mut(), options, CAD_MAP_WALLS)
    {
        let c = &mut *c;
        c.source.collect();
        c.stamp = 0;
    }
    let mut page = [0u16; 64];
    GetDlgItemTextW(h, 12, page.as_mut_ptr(), page.len() as i32);
    if !page.starts_with(&utf16::<7>("Source")) {
        return;
    }
    let changed_mode = !get(changes, c"mode".as_ptr().cast_mut()).is_null();
    let pairs = !centerlines(PlanRef::from_raw(if changed_mode {
        changes
    } else {
        draft
    }));
    let source = &(*c).source;
    let layered = count(source.layers.0) > 0;
    let drawing = !source.imported.is_null();
    EnableWindow(GetDlgItem(h, 301), i32::from(layered));
    EnableWindow(GetDlgItem(h, 303), i32::from(!pairs));
    EnableWindow(GetDlgItem(h, 304), i32::from(pairs));
    EnableWindow(GetDlgItem(h, 305), i32::from(pairs));
    EnableWindow(GetDlgItem(h, 307), i32::from(drawing));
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

/// # Safety
/// `ctx` must be the `Conversion` paired with this callback, and `dc` a device
/// context.
unsafe extern "C" fn trace_preview(
    dc: *mut c_void,
    mut rect: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    // SAFETY: painting runs on the dialog's thread, and nothing below sends a
    // message that could reach the other callback.
    let c = &mut *ctx.cast::<Conversion>();
    c.compute(draft);
    FillRect(dc, &mut rect, GetSysColorBrush(5));
    SetBkMode(dc, 1);
    SetTextColor(dc, GetSysColor(8));
    let mut tm = tagTEXTMETRICW::default();
    GetTextMetricsW(dc, &mut tm);
    let mut message = rect;
    rect.bottom -= 3 * (tm.tmHeight + 3);
    message.top = rect.bottom;
    let lines = &c.source.segments.lines;
    let walls = c.walls.as_deref().unwrap_or_default();
    let mut size = [0i8; 64];
    let total = walls.iter().map(|w| dist(w.a, w.b)).sum();
    plan_length(size.as_mut_ptr(), total, plan());
    let caption = trace_caption(
        c.walls.as_ref().map(Vec::len),
        centerlines(PlanRef::from_raw(draft)),
        &CStr::from_ptr(size.as_ptr()).to_string_lossy(),
    );
    let mut caption: Vec<u16> = caption.encode_utf16().chain([0]).collect();
    DrawTextW(dc, caption.as_mut_ptr(), -1, &mut message, (1 | 2048) | 16);
    let mut b = Bounds::default();
    for w in lines {
        include(&mut b, w.a);
        include(&mut b, w.b);
    }
    if !b.valid || rect.right - rect.left < 30 || rect.bottom - rect.top < 30 {
        return;
    }
    let save = SaveDC(dc);
    IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
    let size = sub(b.hi, b.lo);
    let zoom = (f64::from(rect.right - rect.left - 28) / size.x.max(1.0))
        .min(f64::from(rect.bottom - rect.top - 28) / size.y.max(1.0));
    let offset = sub(
        v(
            f64::from(rect.right + rect.left) * 0.5,
            f64::from(rect.bottom + rect.top) * 0.5,
        ),
        mul(add(b.hi, b.lo), zoom * 0.5),
    );
    SelectObject(dc, GetStockObject(19));
    SetDCPenColor(dc, GetSysColor(17));
    for w in lines {
        let a = preview_tip(w.a, offset, zoom);
        let end = preview_tip(w.b, offset, zoom);
        MoveToEx(dc, a.x, a.y, null_mut());
        LineTo(dc, end.x, end.y);
    }
    SelectObject(dc, GetStockObject(18));
    SetDCPenColor(dc, u32::from_le_bytes([47, 125, 225, 0]));
    SetDCBrushColor(dc, u32::from_le_bytes([162, 197, 242, 0]));
    for w in walls {
        let side = mul(perp(unit(sub(w.b, w.a))), w.thickness * 0.5);
        let mut q = [
            add(w.a, side),
            add(w.b, side),
            sub(w.b, side),
            sub(w.a, side),
        ]
        .map(|p| preview_tip(p, offset, zoom));
        Polygon(dc, q.as_mut_ptr(), q.len() as i32);
    }
    if save != 0 {
        RestoreDC(dc, save);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_walls_available() -> bool {
    let items = get(plan(), c"cadImports".as_ptr().cast_mut());
    (0..count(items)).any(|i| {
        let o = at(items, i);
        here(o) && !cad_source_data(plan(), o).is_null()
    }) || (0..selection_count()).any(|i| traceable(selected_at(i)))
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

#[no_mangle]
pub unsafe extern "C" fn convert_cad_walls() -> bool {
    let mut last = LAST.get();
    let items = get(plan(), c"cadImports".as_ptr().cast_mut());
    // Both trees outlive the dialog which borrows them.
    let sources_tree = OwnedTree::new(ARRAY);
    let sources = sources_tree.0;
    let mut initial: *mut i8 = null_mut();
    let add_source = |key: *mut i8, name: *mut i8| {
        let entry = push(sources, node(OBJECT));
        setstr(entry, c"id".as_ptr().cast_mut(), key);
        setstr(entry, c"name".as_ptr().cast_mut(), name);
        id(entry)
    };
    if (0..selection_count()).any(|i| traceable(selected_at(i))) {
        initial = add_source(
            c"_selection".as_ptr().cast_mut(),
            c"Selected CAD objects".as_ptr().cast_mut(),
        );
    }
    for i in 0..count(items) {
        let o = at(items, i);
        if !here(o) || cad_source_data(plan(), o).is_null() {
            continue;
        }
        add_source(id(o), text(o, c"name".as_ptr().cast_mut()));
        if initial.is_null() || selected(o) {
            initial = id(o);
        }
    }
    if initial.is_null() {
        notice(wide_ptr!(
            "Import a drawing on this floor or select CAD lines and polylines to convert."
        ));
        return false;
    }
    let draft_tree = OwnedTree::new(OBJECT);
    let draft = draft_tree.0;
    setstr(draft, c"source".as_ptr().cast_mut(), initial);
    setstr(
        draft,
        c"mode".as_ptr().cast_mut(),
        if (last.single as i32) != 0 {
            c"centerlines".as_ptr().cast_mut()
        } else {
            c"pairs".as_ptr().cast_mut()
        },
    );
    setnum(
        draft,
        c"thickness".as_ptr().cast_mut(),
        clamp(
            number(
                settings(plan()),
                c"exteriorWallThickness".as_ptr().cast_mut(),
                6.0f64,
            ),
            0.5f64,
            48.0f64,
        ),
    );
    setnum(draft, c"min".as_ptr().cast_mut(), last.minimum);
    setnum(draft, c"max".as_ptr().cast_mut(), last.maximum);
    setnum(draft, c"join".as_ptr().cast_mut(), 1.0f64);
    setnum(draft, c"length".as_ptr().cast_mut(), 6.0f64);
    setnum(draft, c"gap".as_ptr().cast_mut(), last.gap);
    setbool(draft, c"hide".as_ptr().cast_mut(), last.hide);
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Source"),
            path: c"source".as_ptr().cast_mut(),
            label: wide_ptr!("Drawing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: sources,
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_layers".as_ptr().cast_mut(),
            label: wide_ptr!("Layers with wall lines"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Select Layers...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"mode".as_ptr().cast_mut(),
            label: wide_ptr!("Lines are"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"pairs=Wall faces (double lines)|centerlines=Centerlines (single lines)"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Centerline wall thickness"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 0.5f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"min".as_ptr().cast_mut(),
            label: wide_ptr!("Thinnest wall"),
            type_: POSITIVE,
            initial: 2.0f64,
            min: 0.5f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"max".as_ptr().cast_mut(),
            label: wide_ptr!("Thickest wall"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 1.0f64,
            max: 60.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"gap".as_ptr().cast_mut(),
            label: wide_ptr!("Close gaps up to"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"hide".as_ptr().cast_mut(),
            label: wide_ptr!("Hide converted drawing layers"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"join".as_ptr().cast_mut(),
            label: wide_ptr!("Join tolerance"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Minimum wall length"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 1.0f64,
            max: 120000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"_note".as_ptr().cast_mut(),
            label: wide_ptr!("Door and window gaps"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Set the gap to zero to keep openings.".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Options"),
            path: c"_limit".as_ptr().cast_mut(),
            label: wide_ptr!("Limits"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"16,384 segments and 4,096 walls per conversion."
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
    ];
    let mut c = Conversion {
        draft,
        source: LineSource::empty(),
        walls: Some(Vec::new()),
        stamp: 0,
    };
    c.configure_source(initial);
    let context = &raw mut c;
    let mut ui = Inspector {
        title: wide_ptr!("Convert CAD to Walls"),
        target: draft,
        fields: fields.as_mut_ptr(),
        count: fields.len() as i32,
        owner: app().main.get(),
        context: context.cast(),
        on_edit: Some(trace_controls),
        diagram: Some(trace_preview),
        ..Default::default()
    };
    if !inspect_settings(&mut ui) {
        return false;
    }
    // SAFETY: the dialog has closed, so its callbacks no longer use this.
    let c = &mut *context;
    let options = PlanRef::from_raw(draft);
    last.single = centerlines(options);
    last.minimum = options.num(c"min");
    last.maximum = options.num(c"max");
    last.gap = options.num(c"gap");
    last.hide = options.flag(c"hide");
    LAST.set(last);
    c.compute(draft);
    let added = add_traces(c.walls.as_deref());
    if added > 0 {
        if last.hide {
            c.source.hide_layers();
        }
        select_one(null_mut());
    } else if added < 0 {
        notice(wide_ptr!(
            "This conversion is too large. Select fewer layers or lines."
        ));
    } else if c.walls.as_ref().is_some_and(|walls| !walls.is_empty()) {
        notice(wide_ptr!(
            "The selected lines are already covered by walls."
        ));
    } else {
        notice(wide_ptr!(
            "No walls found. Check the drawing, layers, line type and thickness range."
        ));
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
        let mut points = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0)];
        let mut e = ImportElement {
            kind: IMPORT_PATH,
            points: points.as_mut_ptr(),
            n: 3,
            closed: true,
            ..Default::default()
        };
        let visit = |e: &mut ImportElement, include: &[bool]| {
            let mut segments = Segments::default();
            let mut lines = ImportedLines {
                include,
                segments: &mut segments,
            };
            // SAFETY: the context and points outlive this call. A missing source
            // reads as layer zero.
            assert!(unsafe { imported_lines((&raw mut lines).cast(), e) });
            segments.lines.len()
        };
        assert_eq!(visit(&mut e, &[true]), 3);
        assert_eq!(visit(&mut e, &[false]), 0);
        assert_eq!(visit(&mut e, &[]), 0);
        e.closed = false;
        assert_eq!(visit(&mut e, &[true]), 2);
        e.hatch = true;
        assert_eq!(visit(&mut e, &[true]), 0);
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
