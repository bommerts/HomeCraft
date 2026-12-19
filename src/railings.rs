use crate::*;
use std::ffi::{CStr, CString};

/* Most rail breaks one edge considers. */
const SPAN_LIMIT: usize = 256;
/* Most runs one list holds. */
const RUN_LIMIT: i32 = 8192;

fn rail_style(owner: PlanRef<'_>) -> &CStr {
    [
        owner.text(c"railStyle"),
        owner.field(c"railing").text(c"style"),
        owner.text(c"railingStyle"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or(c"balusters")
}

/// # Safety
/// The owner must be null or readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn rail_post_width(o: *mut Json) -> f64 {
    post_width(PlanRef::from_raw(o))
}

pub(crate) fn post_width(o: PlanRef<'_>) -> f64 {
    let base = if o.is(c"kind", c"railing") {
        clamp(o.number(c"thickness", 3.5), 2.5, 5.5)
    } else if o.is(c"type", c"spiral") {
        2.0
    } else {
        3.5
    };
    clamp(o.number(c"newelWidth", base), 0.5, 24.0)
}

/* Sort the spans and join those within half an inch of each other. */
fn merge_spans(spans: &mut Vec<Range1>) {
    spans.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    spans.dedup_by(|next, last| {
        let joined = next.lo <= last.hi + 0.5;
        if joined {
            last.hi = fmax(last.hi, next.hi);
        }
        joined
    });
}

/* The part of edge ab that the parallel segment xy covers. */
fn covers(a: V, b: V, x: V, y: V, reach: f64, padding: f64) -> Option<Range1> {
    let u = unit(sub(b, a));
    if fabs(cross(unit(sub(y, x)), u)) > 0.05
        || fabs(cross(sub(x, a), u)) > reach
        || fabs(cross(sub(y, a), u)) > reach
    {
        return None;
    }
    let s = dot(sub(x, a), u);
    let t = dot(sub(y, a), u);
    let span = Range1 {
        lo: fmax(0.0, fmin(s, t) - padding),
        hi: fmin(dist(a, b), fmax(s, t) + padding),
    };
    (span.hi - span.lo > 0.01).then_some(span)
}

fn guarding_wall(w: PlanRef<'_>, level: &CStr) -> bool {
    w.is(c"levelId", level)
        && w.num(c"thickness") >= 2.5
        && !w.is(c"kind", c"divider")
        && !w.is(c"kind", c"slab-footing")
}

/* Parts of ab already guarded by a wall. A well edge has no outward side. */
fn wall_covers(walls: PlanRef<'_>, level: &CStr, a: V, b: V, outward: Option<V>) -> Vec<Range1> {
    let dir = unit(sub(b, a));
    walls
        .children()
        .filter(|w| guarding_wall(*w, level))
        .filter_map(|w| {
            let h = w.num(c"thickness") * 0.5;
            let x = w.point(c"a");
            let y = w.point(c"b");
            let Some(outward) = outward else {
                return covers(a, b, x, y, h + 2.0, h);
            };
            if dist(x, y) < 1e-06
                || fabs(cross(unit(sub(y, x)), dir)) > 0.02
                || fabs(dot(sub(x, a), outward) - h) > 2.0
            {
                return None;
            }
            let s = dot(sub(x, a), dir);
            let t = dot(sub(y, a), dir);
            let span = Range1 {
                lo: fmax(0.0, fmin(s, t)),
                hi: fmin(dist(a, b), fmax(s, t)),
            };
            (span.hi - span.lo > 0.5).then_some(span)
        })
        .take(SPAN_LIMIT)
        .collect()
}

#[derive(Copy, Clone, Default)]
struct Arrival {
    a: V,
    b: V,
    height: f64,
}
/* Most exits one spiral stair offers, leaving room for its bottom. */
const EXIT_LIMIT: usize = 11;
/* Where people step on and off one stair. The bottom is always last. */
struct Doors {
    e: Vec<Arrival>,
    center: V,
    size: f64,
    rotation: f64,
}
impl Doors {
    /* Sides of a spiral's landing that lie on its square well. */
    fn add_exits(&mut self, points: &[V], height: f64) {
        let size = self.size;
        let on_side = |s: f64, t: f64| fabs(s - t) < 1e-06 && fabs(fabs(s) - size) < 1e-06;
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            if self.e.len() >= EXIT_LIMIT {
                break;
            }
            let x = rotate(sub(a, self.center), -self.rotation);
            let y = rotate(sub(b, self.center), -self.rotation);
            if on_side(x.x, y.x) || on_side(x.y, y.y) {
                self.e.push(Arrival { a, b, height });
            }
        }
    }
}
fn passages(plan: PlanRef<'_>, stair: PlanRef<'_>) -> Vec<Arrival> {
    let spiral = stair.is(c"type", c"spiral");
    let mut d = Doors {
        e: Vec::new(),
        center: stair.xy(),
        size: spiral_radius(stair),
        rotation: stair.num(c"rotation"),
    };
    let layout = visit_stair(plan, stair, |t| {
        if spiral && t.landing {
            d.add_exits(t.points, t.top);
        }
    });
    if !spiral {
        d.e.push(Arrival {
            a: layout.top[0],
            b: layout.top[1],
            height: layout.base + layout.rise,
        });
    }
    d.e.push(Arrival {
        a: layout.bottom[0],
        b: layout.bottom[1],
        height: layout.base,
    });
    d.e
}

/// Guards open for every stair. Railings open only where requested.
fn plan_arrivals(plan: PlanRef<'_>, guards: bool) -> Vec<Arrival> {
    plan.field(c"stairs")
        .children()
        .filter(|s| !s.is(c"type", c"landing") && (guards || s.option(c"railOpenings", true)))
        .flat_map(|s| passages(plan, s))
        .collect()
}

/* Parts of ab at height z that the arrivals open. */
fn arrival_cuts<'a>(
    doors: &'a [Arrival],
    a: V,
    b: V,
    z: f64,
    reach: f64,
    pad: f64,
) -> impl Iterator<Item = Range1> + 'a {
    doors
        .iter()
        .filter(move |door| !(fabs(door.height - z) > 1.5))
        .filter_map(move |door| covers(a, b, door.a, door.b, reach, pad))
}

/* Gaps of at least six inches that the arrivals leave in a railing. */
fn railing_gaps(doors: &[Arrival], w: PlanRef<'_>, z: f64, cap: usize) -> Vec<Range1> {
    let reach = w.num(c"thickness") * 0.5 + 3.0;
    let mut gaps = arrival_cuts(doors, w.point(c"a"), w.point(c"b"), z, reach, 0.0)
        .filter(|span| span.hi - span.lo >= 6.0)
        .take(cap)
        .collect();
    merge_spans(&mut gaps);
    gaps
}

pub(crate) fn plan_gaps(p: PlanRef<'_>, wall: PlanRef<'_>, cap: usize) -> Vec<Range1> {
    let levels = p.field(c"levels");
    let level = levels.find_id(wall.text(c"levelId"));
    if level.is_null() || length(wall.direction()) < 6.0 {
        return Vec::new();
    }
    let doors = plan_arrivals(p, false);
    railing_gaps(&doors, wall, level.num(c"elevation"), cap)
}

/// # Safety
/// The two inputs are readable. The output is null or has room for cap spans
/// and does not overlap either input.
#[no_mangle]
pub unsafe extern "C" fn rail_gaps(p: *mut Json, w: *mut Json, out: *mut Range1, cap: i32) -> i32 {
    if out.is_null() || cap <= 0 {
        return 0;
    }
    let gaps = unsafe { plan_gaps(PlanRef::from_raw(p), PlanRef::from_raw(w), cap as usize) };
    // SAFETY: the caller's array holds `cap` spans and there are no more here.
    std::ptr::copy_nonoverlapping(gaps.as_ptr(), out, gaps.len());
    gaps.len() as i32
}

/* Drop a newel that an earlier run of the same owner already has, then count
the posts and pickets. `runs` are the runs listed so far. */
fn finish_run<'a>(
    runs: impl Iterator<Item = &'a RailRun>,
    mut r: RailRun,
    owner: PlanRef<'_>,
    style: &CStr,
) -> RailRun {
    let len = dist(r.a, r.b);
    let spacing = owner.number(c"newelSpacing", 72.0);
    let pitch = clamp(owner.number(c"balusterSpacing", 4.0), 1.0, 72.0);
    if r.wall || !owner.option(c"newels", true) {
        r.start = false;
        r.end = false;
    }
    if r.start || r.end {
        let meets = |q: V, z: f64| dist(q, r.a) < 0.01 && fabs(z - r.za) < 0.01;
        let shared = runs
            .take_while(|t| t.owner == r.owner)
            .any(|t| (t.end && meets(t.b, t.zb)) || (t.start && meets(t.a, t.za)));
        r.start &= !shared;
        r.posts = if spacing > 0.0 && r.step < 0.001 {
            clamp(ceil(len / spacing - 1e-09) - 1.0, 0.0, 1024.0) as i32
        } else {
            0
        };
    }
    if !r.wall && (style == c"balusters" || style == c"metal") {
        r.pickets = if r.step > 0.001 {
            let treads = fabs(r.zb - r.za) / r.step;
            let each = owner.number(c"balustersPerTread", 2.0);
            clamp(round(treads * each), 1.0, 4096.0) as i32
        } else {
            clamp(ceil(len / pitch - 1e-09) - 1.0, 0.0, 4096.0) as i32
        };
    }
    r
}

/// A rail borrows its owner and finish. Keep these separate from the ABI
/// fields so no safe caller needs to follow pointers copied out of a run.
#[derive(Clone, Copy)]
pub(crate) struct RailPiece<'a> {
    pub(crate) owner: PlanRef<'a>,
    pub(crate) style: &'a CStr,
    geometry: RailRun,
}

impl RailPiece<'_> {
    pub(crate) fn run(self) -> RailRun {
        RailRun {
            owner: self.owner.as_ptr().cast_mut(),
            style: self.style.as_ptr().cast_mut(),
            ..self.geometry
        }
    }
}

/// The prefix belongs to a native caller appending to an existing list.
/// Only its joint coordinates and opaque owner identities are used.
#[derive(Default)]
pub(crate) struct Rails<'a> {
    previous: &'a [RailRun],
    pieces: Vec<RailPiece<'a>>,
}

impl<'a> Rails<'a> {
    pub(crate) fn pieces(&self) -> &[RailPiece<'a>] {
        &self.pieces
    }
    pub(crate) fn add(
        &mut self,
        mut run: RailRun,
        owner: PlanRef<'a>,
        style: Option<&'a CStr>,
    ) -> Option<&mut RailRun> {
        if dist(run.a, run.b) < 0.05
            || self.previous.len() + self.pieces.len() >= RUN_LIMIT as usize
        {
            return None;
        }
        let style = style.unwrap_or_else(|| rail_style(owner));
        run.owner = owner.as_ptr().cast_mut();
        run.style = style.as_ptr().cast_mut();
        let earlier = self
            .pieces
            .iter()
            .rev()
            .map(|r| &r.geometry)
            .chain(self.previous.iter().rev());
        let geometry = finish_run(earlier, run, owner, style);
        self.pieces.push(RailPiece {
            owner,
            style,
            geometry,
        });
        self.pieces.last_mut().map(|r| &mut r.geometry)
    }

    /// Export only the new runs. Their owner and style still belong to the
    /// drawing, and the receiving C caller owns the CRT array.
    pub(crate) fn into_native(self) -> RailList {
        if self.pieces.is_empty() {
            return RailList::default();
        }
        let runs: Vec<_> = self.pieces.into_iter().map(RailPiece::run).collect();
        let capacity = runs.len().next_power_of_two().max(16);
        RailList {
            runs: json::crt_copy_with_capacity(&runs, capacity),
            n: runs.len() as i32,
            cap: capacity as i32,
        }
    }

    pub(crate) fn clip_at(&mut self, z: f64, above: bool) {
        self.pieces.retain_mut(|piece| {
            let r = &mut piece.geometry;
            if r.step > 0.001 && r.za < z && r.zb > z {
                let cut = add(r.a, mul(sub(r.b, r.a), (z - r.za) / (r.zb - r.za)));
                if above {
                    r.a = cut;
                    r.start = false;
                } else {
                    r.b = cut;
                    r.end = false;
                }
                true
            } else {
                (r.za >= z) == above
            }
        });
    }
}

impl RailList {
    /// # Safety
    /// Nonempty lists must own a live CRT buffer of at least cap runs.
    /// The first n must be initialized and immutable during the borrow.
    unsafe fn prefix(&self) -> Option<&[RailRun]> {
        if !(0..=RUN_LIMIT).contains(&self.n)
            || self.cap < self.n
            || self.cap > 0 && self.runs.is_null()
        {
            return None;
        }
        if self.n == 0 {
            return Some(&[]);
        }
        // SAFETY: the checked initialized length is bounded by RUN_LIMIT.
        Some(unsafe { std::slice::from_raw_parts(self.runs, self.n as usize) })
    }

    /// # Safety
    /// The list must be exclusively editable with a valid prefix as above.
    /// All sources lent to the builder must outlive native use of the result.
    unsafe fn append(list: *mut Self, build: impl for<'a> FnOnce(&mut Rails<'a>)) {
        let Some(list) = (unsafe { list.as_mut() }) else {
            return;
        };
        if list.n >= RUN_LIMIT {
            return;
        }
        let mut rails = Rails::default();
        let Some(previous) = (unsafe { list.prefix() }) else {
            return;
        };
        rails.previous = previous;
        build(&mut rails);
        if rails.pieces.is_empty() {
            return;
        }
        let runs: Vec<_> = rails.pieces.into_iter().map(RailPiece::run).collect();
        let start = list.n as usize;
        let end = start + runs.len();
        let mut cap = list.cap as usize;
        if cap < end {
            while cap < end {
                cap = if cap == 0 { 16 } else { cap * 2 };
            }
            // SAFETY: each growth starts below the limit. The prefix borrow
            // ends before reallocating. Only the numeric geometry and plan
            // references in the new pieces survive the resize.
            list.runs = unsafe { resize(list.runs.cast(), cap * size_of::<RailRun>()) }.cast();
            list.cap = cap as i32;
        }
        // SAFETY: runs owns a disjoint, initialized slice. The CRT list
        // now has space for all the new slots in [start, end).
        unsafe { std::ptr::copy_nonoverlapping(runs.as_ptr(), list.runs.add(start), runs.len()) };
        list.n = end as i32;
    }
}

/// # Safety
/// The editable list is null or initialized as required by RailList::append.
/// The owner and optional terminated style must outlive all uses of the run.
#[no_mangle]
pub unsafe extern "C" fn rail_add(list: *mut RailList, r: RailRun) {
    unsafe {
        RailList::append(list, |rails| {
            let style = (!r.style.is_null()).then(|| CStr::from_ptr(r.style));
            rails.add(r, PlanRef::from_raw(r.owner), style);
        })
    }
}

/* A rail of the flight below, with how far its owner moves it off the edge. */
struct LowerRail {
    run: RailRun,
    offset: f64,
}

fn rails_below(plan: PlanRef<'_>, index: i32, openings: bool) -> Vec<LowerRail> {
    let lower = plan.field(c"levels").at(index.saturating_sub(1));
    if lower.is_null() {
        return Vec::new();
    }
    let mut rails = Rails::default();
    for stair in plan.field(c"stairs").children() {
        if stair.is(c"type", c"landing") {
            continue;
        }
        let below = if openings {
            through_floor_for(plan, stair, index)
        } else {
            stair.is(c"levelId", lower.id())
        };
        if below {
            rails.stair(plan, stair);
        }
    }
    rails
        .pieces()
        .iter()
        .map(|r| LowerRail {
            run: r.run(),
            offset: r.owner.num(c"railOffset"),
        })
        .collect()
}

fn rail_top_at(r: &RailRun, q: V) -> f64 {
    let d = sub(r.b, r.a);
    let t = clamp(dot(sub(q, r.a), d) / fmax(1e-06, dot(d, d)), 0.0, 1.0);
    r.za + (r.zb - r.za) * t + r.height
}

/* A loft guard above a stair follows the handrail. Keep the upper rail level
and shorten the infill where the flight rises above the loft floor. */

fn follow_flight(r: &mut RailRun, lower: &[LowerRail], offset: f64) {
    let len = dist(r.a, r.b);
    let mut best = 1.0;
    let u = unit(sub(r.b, r.a));
    for LowerRail {
        run: f,
        offset: own,
    } in lower
    {
        if f.wall || fabs(cross(unit(sub(f.b, f.a)), u)) > 0.02 {
            continue;
        }
        let distance = fabs(cross(sub(f.a, r.a), u));
        if fabs(distance - offset) > 0.8 + fabs(*own) {
            continue;
        }
        let x = dot(sub(f.a, r.a), u);
        let y = dot(sub(f.b, r.a), u);
        let span = fmin(len, fmax(x, y)) - fmax(0.0, fmin(x, y));
        if span <= best || span < len * 0.45 {
            continue;
        }
        best = span;
        r.lower_a = rail_top_at(f, r.a);
        r.lower_b = rail_top_at(f, r.b);
        r.follows = fmax(r.lower_a, r.lower_b) > r.za;
    }
    if r.follows {
        if r.lower_a >= r.za + 1.0 {
            r.start = false;
        }
        if r.lower_b >= r.zb + 1.0 {
            r.end = false;
        }
    }
}

/* Where railings share a point, the one with the lowest ID draws the newel. */
fn owns_newel(walls: PlanRef<'_>, w: PlanRef<'_>, q: V) -> bool {
    !walls.children().any(|o| {
        !o.same_node(w)
            && o.is(c"kind", c"railing")
            && o.is(c"levelId", w.text(c"levelId"))
            && o.id().to_bytes() < w.id().to_bytes()
            && o.option(c"newels", true)
            && rail_style(o) != c"solid"
            && dist(q, closest(q, o.point(c"a"), o.point(c"b"))) < 0.05
    })
}

/* Distances along w where it starts, ends or meets the end of another wall. */
fn rail_breaks(walls: PlanRef<'_>, w: PlanRef<'_>, level: &CStr) -> Vec<f64> {
    let len = length(w.direction());
    let start = w.point(c"a");
    let dir = unit(w.direction());
    let mut cuts = vec![0.0, len];
    cuts.extend(
        walls
            .children()
            .filter(|other| !other.same_node(w) && other.is(c"levelId", level))
            .flat_map(|other| [other.point(c"a"), other.point(c"b")])
            .filter_map(|q| {
                let x = dot(sub(q, start), dir);
                (x > 1.0 && x < len - 1.0 && dist(q, w.along(x)) < 0.05).then_some(x)
            })
            .take(2 * SPAN_LIMIT),
    );
    cuts.sort_by(f64::total_cmp);
    cuts
}

/* What is left between the breaks once the gaps are taken out. */
fn rail_stretches(cuts: &[f64], gaps: &[Range1], len: f64) -> Vec<Range1> {
    let mut out = Vec::new();
    let mut lo = 0.0;
    for gap in gaps.iter().copied().chain([Range1 { lo: len, hi: len }]) {
        for pair in cuts.windows(2) {
            let part = Range1 {
                lo: fmax(lo, pair[0]),
                hi: fmin(gap.lo, pair[1]),
            };
            if !(part.hi - part.lo < 0.01) {
                out.push(part);
            }
        }
        lo = gap.hi;
    }
    out
}

impl<'a> Rails<'a> {
    pub(crate) fn wall(&mut self, p: PlanRef<'a>, wall: PlanRef<'a>) {
        let levels = p.field(c"levels");
        let walls = p.field(c"walls");
        let level = levels.find_id(wall.text(c"levelId"));
        let mut lower = Vec::new();
        for i in 0..levels.count() {
            if level.same_node(levels.at(i)) {
                lower.extend(rails_below(p, i, false));
            }
        }
        let z = level.num(c"elevation");
        let gaps = plan_gaps(p, wall, SPAN_LIMIT);
        let cuts = rail_breaks(walls, wall, level.id());
        for part in rail_stretches(&cuts, &gaps, length(wall.direction())) {
            let run = RailRun {
                a: wall.along(part.lo),
                b: wall.along(part.hi),
                za: z,
                zb: z,
                height: wall.number(c"height", 36.0),
                start: true,
                end: true,
                ..Default::default()
            };
            if let Some(run) = self.add(run, wall, None) {
                run.start = run.start && owns_newel(walls, wall, run.a);
                run.end = run.end && owns_newel(walls, wall, run.b);
                follow_flight(run, &lower, wall.num(c"thickness") * 0.5 + 1.75);
            }
        }
    }
}

/// # Safety
/// The plan and wall outlive the result. The output is null or an
/// editable CRT list as required by RailList::append.
#[no_mangle]
pub unsafe extern "C" fn railing_runs(p: *mut Json, w: *mut Json, out: *mut RailList) {
    unsafe {
        RailList::append(out, |rails| {
            rails.wall(PlanRef::from_raw(p), PlanRef::from_raw(w))
        })
    }
}

/* One edge of a stair that may carry a rail. A landing has no side. */
#[derive(Copy, Clone)]
struct Section {
    a: V,
    b: V,
    inward: V,
    za: f64,
    zb: f64,
    step: f64,
    side: Option<usize>,
    name: &'static CStr,
    first: bool,
    last: bool,
}
impl Section {
    fn level(a: V, b: V, inward: V, z: f64, side: Option<usize>, name: &'static CStr) -> Self {
        Section {
            a,
            b,
            inward,
            za: z,
            zb: z,
            step: 0.0,
            side,
            name,
            first: true,
            last: true,
        }
    }

    /* The rails this edge needs. Arrivals matter only beside a landing. */
    fn rails(
        &self,
        o: PlanRef<'_>,
        walls: PlanRef<'_>,
        arrivals: impl FnOnce() -> Vec<Arrival>,
    ) -> Vec<RailRun> {
        let &Section { a, b, za, zb, .. } = self;
        let mut out = Vec::new();
        let len = dist(a, b);
        if len < 0.1 {
            return out;
        }
        let edges = o.field(c"railEdges");
        let mode = match self.side {
            None => edges.text(self.name),
            Some(side) => {
                let prefix: &[u8] = if side != 0 { b"right:" } else { b"left:" };
                let key = CString::new([prefix, self.name.to_bytes()].concat());
                edges.text(&key.unwrap_or_default())
            }
        };
        let force = mode == c"on";
        let (on, wall) = match self.side {
            None => (o.flag(c"railLeft") || o.flag(c"railRight"), false),
            Some(0) => (o.option(c"railLeft", true), o.flag(c"wallRailLeft")),
            Some(_) => (o.option(c"railRight", true), o.flag(c"wallRailRight")),
        };
        let wall = wall && fabs(zb - za) > 0.01;
        let enabled = on && mode != c"off";
        if !force && !enabled && !wall {
            return out;
        }
        let inward = unit(self.inward);
        let mut cuts = Vec::new();
        if !force {
            cuts = wall_covers(walls, o.text(c"levelId"), a, b, Some(mul(inward, -1.0)));
            if self.side.is_none() {
                let room = SPAN_LIMIT - cuts.len();
                cuts.extend(arrival_cuts(&arrivals(), a, b, za, 3.0, 0.0).take(room));
            }
            merge_spans(&mut cuts);
        }
        let dir = unit(sub(b, a));
        let height = if fabs(za - zb) < 0.01 {
            c"landingRailHeight"
        } else {
            c"railHeight"
        };
        let height = o.number(height, 36.0);
        let mut add_part = |lo: f64, hi: f64, cover: bool| {
            if hi - lo < 0.1 || (!force && (cover || !cuts.is_empty()) && hi - lo < 6.0) {
                return;
            }
            let offset = if cover {
                2.75
            } else {
                1.75 + o.num(c"railOffset")
            };
            let origin = add(a, mul(inward, offset));
            out.push(RailRun {
                a: add(origin, mul(dir, lo)),
                b: add(origin, mul(dir, hi)),
                za: za + ((zb - za) * lo) / len,
                zb: za + ((zb - za) * hi) / len,
                height,
                step: self.step,
                start: self.first || lo > 0.01,
                end: self.last || hi < len - 0.01,
                wall: cover,
                ..Default::default()
            });
        };
        let mut lo = 0.0;
        for i in 0..=cuts.len() {
            let cut = cuts.get(i);
            if enabled || force {
                add_part(lo, cut.map_or(len, |c| c.lo), false);
            }
            if let Some(cut) = cut {
                if wall {
                    add_part(cut.lo, cut.hi, true);
                }
                lo = cut.hi;
            }
        }
        out
    }
}

/* What the edges of one stair need to know about its earlier treads. */
#[derive(Default)]
struct SideWalk {
    landings: i32,
    start: [V; 2],
    z0: f64,
}
impl SideWalk {
    /* The edges to rail once this tread is known. */
    fn sections(&mut self, o: PlanRef<'_>, t: StairStep<'_>) -> Vec<Section> {
        let q = t.points;
        let outer = usize::from(o.is(c"turn", c"left"));
        if t.landing {
            return self.landing_sections(o, t.top, q, outer);
        }
        if t.flight != 0 || t.ramp {
            if t.first_step || t.ramp {
                self.start = t.front;
                self.z0 = t.top - if t.ramp { t.step } else { 0.0 };
            }
            if !t.last_step && !t.ramp {
                return Vec::new();
            }
            let step = if t.ramp { 0.0 } else { t.step };
            return [0, 1]
                .map(|side| Section {
                    a: self.start[side],
                    b: t.back[side],
                    inward: sub(t.front[1 - side], t.front[side]),
                    za: self.z0,
                    zb: t.top + step,
                    step,
                    side: Some(side),
                    name: if t.flight == 2 { c"f2" } else { c"f1" },
                    first: true,
                    last: true,
                })
                .to_vec();
        }
        if o.is(c"type", c"winder") {
            let Some((&pivot, rim)) = q.split_first() else {
                return Vec::new();
            };
            if rim.len() < 2 {
                return Vec::new();
            }
            let step = t.step / (rim.len() - 1) as f64;
            return rim
                .windows(2)
                .enumerate()
                .map(|(i, pair)| {
                    let (a, b) = (pair[0], pair[1]);
                    let mut inward = perp(unit(sub(b, a)));
                    if dot(inward, sub(pivot, a)) < 0.0 {
                        inward = mul(inward, -1.0);
                    }
                    Section {
                        a,
                        b,
                        inward,
                        za: t.top + i as f64 * step,
                        zb: t.top + (i + 1) as f64 * step,
                        step: t.step,
                        side: Some(outer),
                        name: c"winders",
                        first: i == 0,
                        last: i + 2 == rim.len(),
                    }
                })
                .collect();
        }
        let spiral = o.is(c"type", c"spiral");
        (0..2)
            .filter(|&side| !spiral || side == outer)
            .map(|side| {
                let (a, b) = (t.front[side], t.back[side]);
                let inward = sub(o.xy(), mul(add(a, b), 0.5));
                Section {
                    a,
                    b,
                    inward: mul(inward, if side == outer { 1.0 } else { -1.0 }),
                    za: t.top,
                    zb: t.top + t.step,
                    step: t.step,
                    side: Some(side),
                    name: c"arc",
                    first: t.index == 0,
                    last: t.last,
                }
            })
            .collect()
    }

    fn landing_sections(&mut self, o: PlanRef<'_>, z: f64, q: &[V], outer: usize) -> Vec<Section> {
        let &[q0, q1, q2, q3, ..] = q else {
            return Vec::new();
        };
        if o.is(c"type", c"spiral") {
            return Vec::new();
        }
        if o.is(c"type", c"landing") {
            return [
                (q0, q1, c"edge:0"),
                (q1, q2, c"edge:1"),
                (q2, q3, c"edge:2"),
                (q3, q0, c"edge:3"),
            ]
            .map(|(a, b, name)| {
                let inward = sub(o.xy(), mul(add(a, b), 0.5));
                Section::level(a, b, inward, z, None, name)
            })
            .to_vec();
        }
        let u = o.is(c"type", c"u");
        let split = u && o.flag(c"splitLanding");
        let second = self.landings > 0;
        self.landings += 1;
        let across = unit(sub(q1, q0));
        let up = unit(sub(q3, q0));
        let gap = o.number(c"gap", 4.0);
        let side = Some(outer);
        let mut out = Vec::new();
        if !second {
            out.push(Section::level(q0, q3, across, z, side, c"land-side"));
        }
        let back = mul(up, -1.0);
        out.push(Section::level(q3, q2, back, z, side, c"land-back"));
        if !u {
            return out;
        }
        if !split || second {
            let inward = mul(across, -1.0);
            out.push(Section::level(q2, q1, inward, z, side, c"land-far"));
        }
        if gap > 0.5 {
            let start = if second {
                q0
            } else {
                add(q0, mul(across, o.num(c"width")))
            };
            let end = add(start, mul(across, if split { gap * 0.5 } else { gap }));
            out.push(Section::level(start, end, up, z, Some(1 - outer), c"gap"));
        }
        out
    }
}

impl<'a> Rails<'a> {
    pub(crate) fn stair(&mut self, plan: PlanRef<'a>, stair: PlanRef<'a>) {
        let mut walk = SideWalk::default();
        let walls = plan.field(c"walls");
        visit_stair(plan, stair, |step| {
            for section in walk.sections(stair, step) {
                for run in section.rails(stair, walls, || plan_arrivals(plan, true)) {
                    self.add(run, stair, None);
                }
            }
        });
    }
}

/// # Safety
/// The drawing, including the stair, is readable for the lifetime of the
/// result. Supply a null or editable CRT list as required by RailList::append.
#[no_mangle]
pub unsafe extern "C" fn stair_rails(p: *mut Json, o: *mut Json, out: *mut RailList) {
    unsafe {
        RailList::append(out, |rails| {
            rails.stair(PlanRef::from_raw(p), PlanRef::from_raw(o))
        })
    }
}

/* Index of the stair with the most outline inside the ring, or the nearest
one when none is. `within` tells whether a point lies in the ring. */
fn guard_owner(sources: &[WellSource], corner: V, within: impl Fn(V) -> bool) -> Option<i32> {
    let mut owner = None;
    let mut best = 0.0;
    let mut area = 0.0;
    let mut nearest = f64::INFINITY;
    let mut previous = -1;
    for item in sources {
        let k = item.index;
        if previous != k {
            area = 0.0;
        }
        previous = k;
        let d = dist(corner, item.point);
        if best == 0.0 && d < nearest {
            nearest = d;
            owner = Some(k);
        }
        if !within(item.point) {
            continue;
        }
        area += item.area;
        if area > best {
            best = area;
            owner = Some(k);
        }
    }
    owner
}

/* Halve the distance between a spot with floor and one without. */
fn floor_limit(floor_at: impl Fn(f64) -> bool, mut yes: f64, mut no: f64) -> f64 {
    for _ in 0..28 {
        let mid = (yes + no) * 0.5;
        if floor_at(mid) {
            yes = mid;
        } else {
            no = mid;
        }
    }
    yes
}

/* Parts of lo..hi, at least two inches long, that have floor beside them. */
fn floor_spans(lo: f64, hi: f64, steps: i32, floor_at: impl Fn(f64) -> bool) -> Vec<Range1> {
    let mut out = Vec::new();
    let place = |i: f64| lo + ((hi - lo) * i) / f64::from(steps);
    let radius = ((hi - lo) / f64::from(steps)) * 0.5;
    let mut first = None;
    for i in 0..=steps {
        if i < steps && floor_at(place(f64::from(i) + 0.5)) {
            first.get_or_insert(i);
            continue;
        }
        let Some(from) = first.take() else {
            continue;
        };
        let mut left = place(f64::from(from));
        let mut right = place(f64::from(i));
        if from != 0 {
            left = floor_limit(&floor_at, left + radius, left - radius);
        }
        if i < steps {
            right = floor_limit(&floor_at, right - radius, right + radius);
        }
        if !(right - left < 2.0) {
            out.push(Range1 {
                lo: left,
                hi: right,
            });
        }
    }
    out
}

/* One side of a floor opening, with the rail corners at both ends. */
struct WellSide {
    a: V,
    b: V,
    axis: V,
    normal: V,
    start: V,
    end: V,
}
impl WellSide {
    /* Guards for the parts of `open` that have floor. Without `floor` the
    whole surrounding level counts as floor. */
    fn guards(
        &self,
        o: PlanRef<'_>,
        lower: &[LowerRail],
        floor: Option<&dyn Fn(V) -> bool>,
        open: Range1,
        z: f64,
    ) -> Vec<RailRun> {
        let Range1 { lo, hi } = open;
        if hi - lo < 2.0 {
            return Vec::new();
        }
        let len = dist(self.a, self.b);
        let outside = sub(self.a, mul(self.normal, 4.0));
        let spans = match floor {
            Some(floor) => {
                let steps = clamp(ceil((hi - lo) / 2.0), 1.0, 8192.0) as i32;
                floor_spans(lo, hi, steps, |t| floor(add(outside, mul(self.axis, t))))
            }
            None => floor_spans(lo, hi, 1, |_| true),
        };
        let rail = |t: f64| add(add(self.a, mul(self.axis, t)), mul(self.normal, 1.75));
        let height = o.number(c"landingRailHeight", o.number(c"railHeight", 36.0));
        let guard = |span: Range1| {
            let mut r = RailRun {
                a: if span.lo < 0.01 {
                    self.start
                } else {
                    rail(span.lo)
                },
                b: if span.hi > len - 0.01 {
                    self.end
                } else {
                    rail(span.hi)
                },
                za: z,
                zb: z,
                height,
                start: true,
                end: true,
                guard: true,
                ..Default::default()
            };
            follow_flight(&mut r, lower, 0.0);
            r
        };
        spans.into_iter().map(guard).collect()
    }
}

/* The sides of an opening. `inner` is the ring moved in by the rail offset,
if that worked. `sign` is negative for a clockwise ring. */
fn well_sides(q: &[V], inner: Option<&[V]>, sign: f64) -> Vec<WellSide> {
    let side = |j: usize| {
        let next = (j + 1) % q.len();
        let (a, b) = (q[j], q[next]);
        let axis = unit(sub(b, a));
        let normal = mul(perp(axis), sign);
        let corner = |i: usize| {
            inner
                .and_then(|ring| ring.get(i).copied())
                .filter(|&c| dist(c, q[i]) < 6.0)
                .unwrap_or_else(|| add(q[i], mul(normal, 1.75)))
        };
        WellSide {
            a,
            b,
            axis,
            normal,
            start: corner(j),
            end: corner(next),
        }
    };
    (0..q.len())
        .map(side)
        .filter(|s| !(dist(s.a, s.b) < 2.0))
        .collect()
}

/* What is left of 0..len between merged cuts. */
fn open_spans(cuts: &[Range1], len: f64) -> impl Iterator<Item = Range1> + '_ {
    let starts = [0.0].into_iter().chain(cuts.iter().map(|c| c.hi));
    let ends = cuts.iter().map(|c| c.lo).chain([len]);
    starts.zip(ends).map(|(lo, hi)| Range1 { lo, hi })
}

impl<'a> Rails<'a> {
    pub(crate) fn guards(
        &mut self,
        lib: PlanRef<'_>,
        plan: PlanRef<'a>,
        index: i32,
        faces: Option<FaceView<'_>>,
    ) {
        let mut sources = Vec::new();
        let Some(open) = floor_stair_cuts(plan, index, Some(&mut sources)) else {
            return;
        };
        if open.view().count() == 0 {
            return;
        }
        let level = plan.field(c"levels").at(index);
        let z = level.num(c"elevation");
        let lower = rails_below(plan, index, true);
        let doors = plan_arrivals(plan, true);
        let walls = plan.field(c"walls");
        let stairs = plan.field(c"stairs");
        let tags = plan.field(c"roomTags");
        let profiles = RoomProfiles::new(lib, lib, plan);
        let floor_at = |q: V| {
            let Some(f) = faces else {
                return true;
            };
            f.room(f.room_at(q))
                .is_some_and(|r| profiles.kind(tags.resolve_child(r.tag)) != c"open-below")
        };
        let floor = faces.map(|_| &floor_at as &dyn Fn(V) -> bool);
        for outline in open.view().children() {
            if !(3..=4096).contains(&outline.count()) {
                continue;
            }
            let q = outline_points(outline);
            let Some(k) = guard_owner(&sources, q[0], |p| inside_ring(outline, p)) else {
                continue;
            };
            let stair = stairs.at(k);
            if stair.is_null() {
                continue;
            }
            let clockwise = ring_signed_area(outline) < 0.;
            let mut inner = vec![V::default(); q.len()];
            let inner = offset_outline(&q, 1.75, &mut inner).then_some(inner.as_slice());
            let first = self.pieces.len();
            for side in well_sides(&q, inner, if clockwise { -1. } else { 1. }) {
                let (a, b) = (side.a, side.b);
                let mut cuts = wall_covers(walls, level.id(), a, b, None);
                let room = SPAN_LIMIT - cuts.len();
                cuts.extend(arrival_cuts(&doors, a, b, z, 1., 0.5).take(room));
                merge_spans(&mut cuts);
                for span in open_spans(&cuts, dist(a, b)) {
                    for r in side.guards(stair, &lower, floor, span, z) {
                        self.add(r, stair, None);
                    }
                }
            }
            // A closed guard needs only one post where the ends meet.
            if let [head, .., tail] = &mut self.pieces[first..] {
                if head.geometry.start && dist(head.geometry.a, tail.geometry.b) < 0.01 {
                    tail.geometry.end = false;
                }
            }
        }
    }
}

/// # Safety
/// The plan outlives its guards. Faces must be null or a live graph from
/// detect. The editable output follows the contract of RailList::append.
#[no_mangle]
pub unsafe extern "C" fn well_guards(
    p: *mut Json,
    index: i32,
    floor0: *mut Faces,
    out: *mut RailList,
) {
    unsafe {
        RailList::append(out, |rails| {
            let faces = (!floor0.is_null()).then(|| FaceView::from_raw(floor0));
            rails.guards(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(p),
                index,
                faces,
            );
        })
    }
}

fn railing_style_override(preset: Option<&WallPreset>) -> Option<&CStr> {
    preset
        .map(|p| fixed_cstr(&p.style))
        .filter(|s| !s.is_empty())
}

pub(crate) fn railing_draft(drawing: PlanRef<'_>, level: i32, tool: WallTool) -> json::Owned {
    let name = railing_style_override(tool.preset.as_ref())
        .unwrap_or_else(|| rail_style(drawing.settings().field(c"stairs")));
    let mut draft = json::Owned::empty_object();
    draft
        .edit()
        .set_number(c"height", tool.height(drawing, level));
    draft.edit().set_number(c"thickness", tool.width(drawing));
    draft.edit().set_text(c"railStyle", name);
    draft
}

/// # Safety
/// The editor thread owns a readable plan. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn railing_options() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    railing_draft(
        unsafe { PlanRef::from_raw(plan()) },
        app().level.get(),
        WallTool::read(HALF_WALL, DRAW_RAILING),
    )
    .into_raw()
}

/// # Safety
/// The active editor must remain installed through the modal command.
#[no_mangle]
pub unsafe extern "C" fn edit_railing_preset(reset: bool) {
    let tool = WallTool::read(HALF_WALL, DRAW_RAILING);
    let (Some(mut next), Some(edit)) = (tool.preset, WallPresetEdit::begin(tool)) else {
        return;
    };
    let _guard = EditorGuard::enter();
    if reset {
        next = WallPreset::default();
    } else {
        let mut draft = railing_draft(
            unsafe { PlanRef::from_raw(plan()) },
            app().level.get(),
            tool,
        );
        let page = wide_str!("New railing");
        let mut fields = InspectorFields::default();
        fields
            .add(page, c"railStyle", wide_str!("Style"), CHOICE)
            .options(
            c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable",
        );
        fields
            .add(page, c"height", wide_str!("Height"), POSITIVE)
            .range(36., 24., 72.);
        fields
            .add(page, c"thickness", wide_str!("Thickness"), POSITIVE)
            .range(3.5, 1.5, 8.);
        if !unsafe { fields.edit(wide_str!("New Railings"), &mut draft) } {
            return;
        }
        next.width = draft.view().num(c"thickness");
        next.height = draft.view().num(c"height");
        next.style = fixed_text(draft.view().text(c"railStyle"));
    }
    if edit.commit(next) {
        unsafe {
            update_ui();
            redraw();
        }
    }
}

fn railing_parameters(
    drawing: PlanRef<'_>,
    level: i32,
    deck: bool,
    tool: Option<WallTool>,
) -> (json::Owned, f64) {
    let stairs = drawing.settings().field(c"stairs");
    let width = tool.map_or(3.5, |t| t.width(drawing));
    let height = tool.map_or_else(
        || {
            if deck {
                36.
            } else {
                stairs.number(c"railHeight", 36.)
            }
        },
        |t| t.height(drawing, level),
    );
    let mut options = json::Owned::empty_object();
    options.edit().set_number(c"height", height);
    if deck {
        options.edit().ensure_object(c"deckRail");
    } else {
        let preset = tool.and_then(|t| t.preset);
        let style = railing_style_override(preset.as_ref())
            .or_else(|| Some(stairs.text(c"railStyle")).filter(|s| !s.is_empty()))
            .unwrap_or(c"balusters");
        options.edit().set_text(c"railStyle", style);
    }
    (options, width)
}

/// # Safety
/// The editor thread has exclusive access to p. The level must be
/// readable on entry and may be part of that drawing.
#[no_mangle]
pub unsafe extern "C" fn draw_railing(
    p: *mut Json,
    level: *mut Json,
    a: V,
    b: V,
    deck: bool,
) -> *mut Json {
    if !editor_available() || p.is_null() || level.is_null() {
        return null_mut();
    }
    let variant = if deck { DECK_RAIL } else { DRAW_RAILING };
    let tool = (p == unsafe { plan() } && app().variant.get() == variant).then(WallTool::current);
    let level_id = unsafe { PlanRef::from_raw(level) }.id().to_owned();
    let (mut options, width) = railing_parameters(
        unsafe { PlanRef::from_raw(p) },
        app().level.get(),
        deck,
        tool,
    );
    let kind = if deck { c"deck-railing" } else { c"railing" };
    // The strings and options are independent of the plan being modified.
    unsafe {
        wall_with(
            p,
            level_id.as_ptr().cast_mut(),
            a,
            b,
            width,
            kind.as_ptr().cast_mut(),
            options.as_mut_ptr(),
        )
    }
}

#[test]
fn rail_style_requires_a_terminator_inside_its_slot() {
    let mut preset = WallPreset {
        style: [65; 32],
        ..WallPreset::default()
    };
    assert!(railing_style_override(Some(&preset)).is_none());
    preset.style = fixed_text(c"cable");
    assert_eq!(railing_style_override(Some(&preset)), Some(c"cable"));
    preset.style = [0; 32];
    assert!(railing_style_override(Some(&preset)).is_none());
}

#[no_mangle]
pub unsafe extern "C" fn stair_draw(a: V, b: V) -> bool {
    if app().variant.get() != DRAW_RAILING {
        return false;
    }
    let w: *mut Json = draw_railing(plan(), floor_data(), a, b, false);
    if !w.is_null() {
        select_one(w);
        changed(true);
    }
    return true;
}

/* What a stairwell edge becomes. */
#[derive(Copy, Clone, Debug, PartialEq)]
enum WellKind {
    /* An existing wall already closes it. */
    Wall,
    Railing,
    /* The stair arrives here, so it stays open. */
    Passage,
}
#[derive(Copy, Clone)]
struct WellEdge {
    p: V,
    dir: V,
    kind: WellKind,
}

/* Plan each side of a counterclockwise ring. `doors` are the upper arrivals. */
fn well_edges(walls: PlanRef<'_>, level: &CStr, q: &[V], doors: &[Arrival]) -> Vec<WellEdge> {
    let edge = |(&a, &b): (&V, &V)| {
        let dir = unit(sub(b, a));
        let out = mul(perp(dir), -1.0);
        let len = dist(a, b);
        let closes = |w: &PlanRef<'_>| {
            let reach = w.num(c"thickness") * 0.5 + 2.0;
            w.is(c"levelId", level)
                && !w.is(c"kind", c"slab-footing")
                && !w.is(c"kind", c"divider")
                && !w.flag(c"noRoomDef")
                && covers(a, b, w.point(c"a"), w.point(c"b"), reach, 1.0)
                    .is_some_and(|span| span.hi - span.lo > len * 0.8)
        };
        let arrives = |door: &Arrival| {
            covers(a, b, door.a, door.b, 1.0, 0.5)
                .is_some_and(|span| span.hi - span.lo >= len * 0.49)
        };
        let (p, kind) = if let Some(w) = walls.children().find(closes) {
            let shift = dot(sub(w.point(c"a"), a), out);
            (add(a, mul(out, shift)), WellKind::Wall)
        } else if doors.iter().any(arrives) {
            (a, WellKind::Passage)
        } else {
            (add(a, mul(out, 1.75)), WellKind::Railing)
        };
        WellEdge { p, dir, kind }
    };
    q.iter().zip(q.iter().cycle().skip(1)).map(edge).collect()
}

/* Where the moved edges meet, kept within 48 inches of the old corners. */
fn well_corners(q: &[V], edges: &[WellEdge]) -> Vec<V> {
    let before = edges.iter().cycle().skip(edges.len().saturating_sub(1));
    q.iter()
        .zip(edges)
        .zip(before)
        .map(|((&old, cur), prev)| {
            let det = cross(prev.dir, cur.dir);
            if fabs(det) < 1e-09 {
                return cur.p;
            }
            let t = cross(sub(cur.p, prev.p), cur.dir) / det;
            let corner = add(prev.p, mul(prev.dir, t));
            if dist(corner, old) > 48.0 {
                cur.p
            } else {
                corner
            }
        })
        .collect()
}

/* A free-standing well needs a line to the nearest of the first `limit` walls
to become a room of its own. None when a wall touches it or none is near. */
fn well_link(walls: PlanRef<'_>, limit: i32, level: &CStr, q: &[V]) -> Option<(V, V)> {
    let mut nearest = f64::INFINITY;
    let mut link = None;
    for &a in q {
        for w in (0..limit.min(walls.count())).map(|j| walls.at(j)) {
            if !w.is(c"levelId", level)
                || w.flag(c"noRoomDef")
                || !w.field(c"stairwellOf").is_null()
            {
                continue;
            }
            let b = closest(a, w.point(c"a"), w.point(c"b"));
            let d = dist(a, b);
            if d < 0.5 {
                return None;
            }
            if d < nearest && d >= 1.0 && !within_ring(q, add(a, unit(sub(b, a)))) {
                nearest = d;
                link = Some((a, b));
            }
        }
    }
    link
}

fn within_ring(ring: &[V], p: V) -> bool {
    crate::geometry::contains(ring, p)
}

/* A copy of a detected room that outlives plan edits. */
struct RoomShape {
    points: Vec<V>,
    label: V,
    area: f64,
}
fn room_shapes(f: FaceView<'_>) -> Vec<RoomShape> {
    f.rooms()
        .iter()
        .enumerate()
        .map(|(i, r)| RoomShape {
            points: f.corners(i as i32).to_vec(),
            label: r.label,
            area: r.area,
        })
        .collect()
}

/* The largest room that passes the test, or the first of equals. */
fn largest_room(rooms: &[RoomShape], test: impl Fn(&RoomShape) -> bool) -> Option<&RoomShape> {
    rooms
        .iter()
        .filter(|r| test(r))
        .reduce(|best, r| if best.area < r.area { r } else { best })
}

/* Pick the tag the well takes over and move the rest out to what remains of
their rooms. `before` holds the old rooms and `room` finds one of them. */
fn well_tags(
    tags: PlanRef<'_>,
    level: &CStr,
    q: &[V],
    area: f64,
    before: &[RoomShape],
    after: &[RoomShape],
    room: impl Fn(V) -> i32,
) -> (Option<i32>, Vec<(i32, V)>) {
    let mut chosen = None;
    let mut moves = Vec::new();
    for i in 0..tags.count() {
        let t = tags.at(i);
        let spot = t.point(c"at");
        if !t.is(c"levelId", level) || !within_ring(q, spot) {
            continue;
        }
        let old = usize::try_from(room(spot)).ok().and_then(|k| before.get(k));
        if chosen.is_none() && old.map_or(true, |r| r.area <= area * 1.5) {
            chosen = Some(i);
            continue;
        }
        let rest = old.and_then(|old| {
            largest_room(after, |r| {
                !within_ring(q, r.label) && within_ring(&old.points, r.label)
            })
        });
        if let Some(rest) = rest {
            moves.push((i, rest.label));
        }
    }
    (chosen, moves)
}

unsafe fn outline_stairwell(
    p: *mut Json,
    o: *mut Json,
    level: *mut Json,
    ring: *mut Json,
    layout: StairLayout,
) -> bool {
    let outline = PlanRef::from_raw(ring);
    let n = outline.count();
    if !(3..=512).contains(&n) {
        return false;
    }
    let area = polygon_signed_area(ring);
    let mut q: Vec<V> = (0..n).map(|i| outline.at(i).xy()).collect();
    if area < 0.0 {
        q.reverse();
    }
    let area = fabs(area);
    let walls = get(p, c"walls".as_ptr().cast_mut());
    let tags = get(p, c"roomTags".as_ptr().cast_mut());
    let wall_count = count(walls);
    let level_name = PlanRef::from_raw(level).id().to_owned();
    // The last arrival is the bottom of the stair, which is below this floor.
    let mut doors = passages(PlanRef::from_raw(p), PlanRef::from_raw(o));
    doors.pop();
    if !layout.reaches_above {
        doors.clear();
    }
    let edges = well_edges(PlanRef::from_raw(walls), &level_name, &q, &doors);
    let q = well_corners(&q, &edges);
    let mut before = detect(p, id(level));
    // Every plan view below ends before the next edit.
    let divider = |a: V, b: V| unsafe {
        let w = wall_add(p, id(level), a, b, 2.0, c"divider".as_ptr().cast_mut());
        if !w.is_null() {
            PlanEdit::from_raw(w).set_text(c"stairwellOf", PlanRef::from_raw(o).id());
        }
    };
    for (edge, (&a, &b)) in edges.iter().zip(q.iter().zip(q.iter().cycle().skip(1))) {
        if edge.kind == WellKind::Wall || dist(a, b) < 1.0 {
            continue;
        }
        if edge.kind == WellKind::Passage {
            divider(a, b);
            continue;
        }
        let w = draw_railing(p, level, a, b, false);
        if !w.is_null() {
            let stair = PlanRef::from_raw(o);
            let mut w = PlanEdit::from_raw(w);
            w.set_text(c"railStyle", rail_style(stair));
            w.set_number(c"height", stair.number(c"landingRailHeight", 36.0));
            w.set_text(c"stairwellOf", stair.id());
        }
    }
    if edges.iter().all(|e| e.kind != WellKind::Wall) {
        let link = well_link(PlanRef::from_raw(walls), wall_count, &level_name, &q);
        if let Some((a, b)) = link {
            divider(a, b);
        }
    }
    let mut after = detect(p, id(level));
    let rooms = room_shapes(FaceView::from_raw(&after));
    let target = largest_room(&rooms, |r| within_ring(&q, r.label) && r.area < area * 1.5);
    if let Some(target) = target {
        let faces = FaceView::from_raw(&before);
        let old_rooms = room_shapes(faces);
        let (chosen, moves) = well_tags(
            PlanRef::from_raw(tags),
            &level_name,
            &q,
            area,
            &old_rooms,
            &rooms,
            |spot| faces.room_at(spot),
        );
        for (i, spot) in moves {
            PlanEdit::from_raw(tags).at(i).set_point(c"at", spot);
        }
        let tag = match chosen {
            Some(i) => at(tags, i),
            None => create(p, c"roomTags".as_ptr().cast_mut(), id(level)),
        };
        let mut tag = PlanEdit::from_raw(tag);
        tag.set_point(c"at", target.label);
        tag.set_text(c"name", c"Stairwell");
        tag.set_text(c"type", c"open-below");
        tag.set_text(c"stairwellOf", PlanRef::from_raw(o).id());
        for stair in [o, layout.bottom_landing, layout.top_landing] {
            if !stair.is_null() {
                PlanEdit::from_raw(stair).set_flag(c"autoStairwell", false);
            }
        }
    }
    free_faces(&raw mut before);
    free_faces(&raw mut after);
    target.is_some()
}

/* Only stairs that climb through a floor get a stairwell. */
fn opens_floor(o: PlanRef<'_>) -> bool {
    !o.is_null() && !o.flag(c"down") && !o.is(c"type", c"landing") && !o.is(c"type", c"ramp")
}

#[no_mangle]
pub unsafe extern "C" fn needs_stairwell(p: *mut Json, o: *mut Json, l: StairLayout) -> bool {
    let stair = PlanRef::from_raw(o);
    if !opens_floor(stair)
        || l.upper.is_null()
        || !stair.option(c"autoStairwell", true)
        || item_locked(o)
    {
        return false;
    }
    let rings = stair_well(p, o, l.upper);
    let needed = count(rings) > 0;
    drop(rings);
    needed
}

#[no_mangle]
pub unsafe extern "C" fn create_stairwell(p: *mut Json, o: *mut Json) -> bool {
    if !opens_floor(PlanRef::from_raw(o)) {
        return false;
    }
    let l = stair_layout(p, o, None, null_mut());
    if l.upper.is_null() {
        return false;
    }
    let rings = stair_well(p, o, l.upper);
    for land in [l.bottom_landing, l.top_landing] {
        if land.is_null() {
            continue;
        }
        let other = stair_well(p, land, l.upper);
        for j in 0..count(other) {
            push(rings, copy(at(other, j)));
        }
        drop(other);
    }
    let merged = shape_boolean(rings, null_mut(), SHAPE_UNION);
    let mut big = null_mut();
    let mut area = 0.0;
    for k in 0..count(merged) {
        let ring = at(merged, k);
        let size = polygon_signed_area(ring);
        if size > area {
            area = size;
            big = ring;
        }
    }
    let ok = !big.is_null() && outline_stairwell(p, o, l.upper, big, l);
    drop(rings);
    drop(merged);
    ok
}

/* Most wall faces considered when a stair looks for a corner. */
const FACE_LIMIT: usize = 64;
#[derive(Copy, Clone, Default)]
struct NearbyFace {
    toward: V,
    d: f64,
}
fn flight_angle(d: V) -> f64 {
    use std::f64::consts::PI;
    remainder(atan2(d.y, d.x) + PI / 2.0, 2.0 * PI)
}

fn set_stair_position(o: &mut PlanEdit<'_>, q: V) {
    o.set_xy(v(
        round(q.x * 1000.0) / 1000.0,
        round(q.y * 1000.0) / 1000.0,
    ));
}

/* Wall faces within range of q, the nearest ones when there are too many. */
fn nearby_faces(walls: PlanRef<'_>, level: &CStr, q: V, range: f64) -> Vec<NearbyFace> {
    let mut faces: Vec<NearbyFace> = Vec::new();
    for w in walls.children().filter(|w| guarding_wall(*w, level)) {
        let a = w.point(c"a");
        let u = unit(w.direction());
        let normal = perp(u);
        let len = dist(a, w.point(c"b"));
        let t = dot(sub(q, a), u);
        let sd = dot(sub(q, a), normal);
        let d = fabs(sd) - w.num(c"thickness") * 0.5;
        if len < 1.0 || t < -6.0 || t > len + 6.0 || d < 0.0 || d > range {
            continue;
        }
        let face = NearbyFace {
            toward: mul(normal, if sd >= 0.0 { -1.0 } else { 1.0 }),
            d,
        };
        if faces.len() < FACE_LIMIT {
            faces.push(face);
            continue;
        }
        let far = faces
            .iter_mut()
            .reduce(|far, f| if f.d > far.d { f } else { far });
        if let Some(far) = far.filter(|far| far.d > d) {
            *far = face;
        }
    }
    faces
}

/* The closest two faces that meet squarely: beside the stair, then ahead. */
fn nearest_corner(faces: &[NearbyFace], left: bool) -> Option<(NearbyFace, NearbyFace)> {
    let mut best = f64::INFINITY;
    let mut corner = None;
    for (i, &x) in faces.iter().enumerate() {
        for &y in &faces[i + 1..] {
            if fabs(dot(x.toward, y.toward)) > 0.02 || x.d + y.d >= best {
                continue;
            }
            best = x.d + y.d;
            let swap = (dot(perp(y.toward), x.toward) > 0.0) != left;
            corner = Some(if swap { (y, x) } else { (x, y) });
        }
    }
    corner
}

fn align_corner(drawing: PlanRef<'_>, level: &CStr, o: &mut PlanEdit<'_>, q: V) -> bool {
    let left = o.view().is(c"turn", c"left");
    let range = fmax(24., o.view().num(c"width"));
    let faces = nearby_faces(drawing.field(c"walls"), level, q, range);
    let Some((side, ahead)) = nearest_corner(&faces, left) else {
        return false;
    };
    let corner = add(q, add(mul(side.toward, side.d), mul(ahead.toward, ahead.d)));
    let rotation = flight_angle(ahead.toward);
    o.set_xy(v(0., 0.));
    o.set_number(c"rotation", 0.);
    let bounds = stair_profile(drawing, o.view()).box_;
    o.set_number(c"rotation", rotation);
    let near = v(if left { bounds.hi.x } else { bounds.lo.x }, bounds.lo.y);
    set_stair_position(o, sub(corner, rotate(near, rotation)));
    true
}

/* Where a flight meets the side of landing number `index`. */
#[derive(Copy, Clone)]
struct LandingSpot {
    index: i32,
    top: V,
    inward: V,
}
/* The landing side nearest to q, with room for a flight of this width. */
fn landing_spot(stairs: PlanRef<'_>, level: &CStr, width: f64, q: V) -> Option<LandingSpot> {
    let mut best = f64::INFINITY;
    let mut spot = None;
    for index in 0..stairs.count() {
        let l = stairs.at(index);
        if !l.is(c"levelId", level) || !l.is(c"type", c"landing") {
            continue;
        }
        let angle = l.num(c"rotation");
        let w = l.num(c"width") * 0.5;
        let h = l.number(c"length", w * 2.0) * 0.5;
        let local = rotate(sub(q, l.xy()), -angle);
        if fabs(local.x) <= w && fabs(local.y) <= h {
            continue;
        }
        for sideways in [false, true] {
            let (u, along, half, depth) = if sideways {
                (local.x, local.y, h, w)
            } else {
                (local.y, local.x, w, h)
            };
            let d = fabs(u) - depth;
            if d < 0.0 || d > 60.0 || d >= best || fabs(along) > half {
                continue;
            }
            best = d;
            let room = fmax(0.0, half - width * 0.5);
            let along = clamp(along, -room, room);
            let out = 1f64.copysign(u);
            let (normal, shift) = if sideways {
                (v(out, 0.0), v(0.0, along))
            } else {
                (v(0.0, out), v(along, 0.0))
            };
            spot = Some(LandingSpot {
                index,
                top: add(l.xy(), rotate(add(mul(normal, depth), shift), angle)),
                inward: rotate(mul(normal, -1.0), angle),
            });
        }
    }
    spot
}

fn follow_landing(drawing: PlanRef<'_>, level: &CStr, o: &mut PlanEdit<'_>, q: V) -> bool {
    let all = drawing.field(c"stairs");
    let Some(spot) = landing_spot(all, level, o.view().num(c"width"), q) else {
        return false;
    };
    o.set_number(c"rotation", flight_angle(spot.inward));
    o.set_number(c"rise", stair_profile(drawing, all.at(spot.index)).rise);
    let layout = stair_profile(drawing, o.view());
    o.unset(c"rise");
    let run = f64::from(layout.treads) * layout.tread;
    set_stair_position(o, sub(spot.top, mul(spot.inward, run)));
    true
}

/* The smallest move along each axis that puts a stair edge on a wall face. */
struct StairSnap<'a> {
    walls: PlanRef<'a>,
    level: &'a CStr,
    bottom: [V; 2],
    top: [V; 2],
    axis: [V; 2],
    center: V,
    start: [V; 2],
    best: [f64; 2],
    reach: f64,
    both: bool,
    spiral: bool,
}
fn on_cap(a: V, b: V, cap: [V; 2]) -> bool {
    let u = unit(sub(cap[1], cap[0]));
    fabs(cross(u, sub(a, cap[0]))) < 0.5 && fabs(cross(u, sub(b, cap[0]))) < 0.5
}

impl StairSnap<'_> {
    fn edge(&mut self, a: V, b: V) {
        if dist(a, b) < 6.0
            || (!self.spiral && (on_cap(a, b, self.bottom) || on_cap(a, b, self.top)))
        {
            return;
        }
        let u = unit(sub(b, a));
        let j = usize::from(!(fabs(dot(self.axis[0], perp(u))) > 0.98));
        if j != 0 && !self.both {
            return;
        }
        let level = self.level;
        for w in self.walls.children().filter(|w| guarding_wall(*w, level)) {
            let x = w.point(c"a");
            let dir = unit(w.direction());
            let normal = perp(dir);
            let local = dot(normal, self.axis[j]);
            if fabs(cross(dir, u)) > 0.01 || fabs(local) <= 0.99 {
                continue;
            }
            let side = if dot(sub(self.center, x), normal) >= 0.0 {
                0.5
            } else {
                -0.5
            };
            let off = side * w.num(c"thickness") - dot(sub(a, x), normal);
            if fabs(off) > self.reach || fabs(off * local) >= fabs(self.best[j]) {
                continue;
            }
            let start = dot(sub(a, x), dir);
            let end = dot(sub(b, x), dir);
            let len = dist(x, w.point(c"b"));
            if fmin(len, fmax(start, end)) - fmax(0.0, fmin(start, end)) >= 6.0 {
                self.best[j] = off * local;
            }
        }
    }

    fn piece(&mut self, t: StairStep<'_>) {
        let points = t.points;
        if t.flight == 0 {
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                self.edge(a, b);
            }
            return;
        }
        if t.first_step {
            self.start = t.front;
        }
        if t.last_step {
            let start = self.start;
            self.edge(start[0], start[1]);
            self.edge(start[0], t.back[0]);
            self.edge(start[1], t.back[1]);
            self.edge(t.back[0], t.back[1]);
        }
    }
}

fn align_stair_walls(drawing: PlanRef<'_>, level: &CStr, o: &mut PlanEdit<'_>, zoom: f64) {
    let walls = drawing.field(c"walls");
    if walls.count() == 0 {
        return;
    }
    let stair = o.view();
    let angle = stair.num(c"rotation");
    let layout = stair_profile(drawing, stair);
    let mut snap0 = StairSnap {
        walls,
        level,
        bottom: layout.bottom,
        top: layout.top,
        axis: [rotate(v(1.0, 0.0), angle), rotate(v(0.0, -1.0), angle)],
        center: mul(add(layout.box_.lo, layout.box_.hi), 0.5),
        start: [V::default(); 2],
        best: [f64::INFINITY; 2],
        reach: clamp(14.0 / fmax(zoom, 0.01), 2.0, 18.0),
        both: !stair.is(c"type", c"straight") && !stair.is(c"type", c"ramp"),
        spiral: stair.is(c"type", c"spiral"),
    };
    visit_stair(drawing, stair, |t| snap0.piece(t));
    let moves = snap0.axis.into_iter().zip(snap0.best);
    let q = moves
        .filter(|(_, d)| d.is_finite())
        .fold(stair.xy(), |q, (axis, d)| add(q, mul(axis, d)));
    set_stair_position(o, q);
}

fn rotate_preset(preset: &mut StairPreset, kind: i32, follow: bool, back: bool) -> bool {
    let Some(angle) = preset
        .rotation
        .get_mut(if follow { 8 } else { kind as usize })
    else {
        return false;
    };
    let turn = std::f64::consts::FRAC_PI_2;
    *angle = remainder(
        *angle + if back { -turn } else { turn },
        std::f64::consts::TAU,
    );
    true
}

/// # Safety
/// The editor is ready to redraw the current stair preview.
#[no_mangle]
pub unsafe extern "C" fn rotate_stair_tool(back: bool) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    if editor.tool.get() != STAIR || editor.drag.get() != 0 || editor.view.get() != PLAN_VIEW {
        return false;
    }
    let mut preset = editor.stair_preset.get();
    if !rotate_preset(
        &mut preset,
        editor.stair_kind.get(),
        editor.variant.get() == STAIR_KIND,
        back,
    ) {
        return false;
    }
    editor.stair_preset.set(preset);
    unsafe {
        redraw();
    }
    true
}

fn stair_kind(tool: i32, shape: PlanRef<'_>) -> i32 {
    if tool == 1 && shape.flag(c"winders") {
        3
    } else {
        tool
    }
}
fn stair_template(
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    preset: &StairPreset,
    k: i32,
    shape: PlanRef<'_>,
) -> Option<json::Owned> {
    let width = *preset.width.get(usize::try_from(k).ok()?)?;
    let mut draft = stair_seed_draft(drawing, level, k)?;
    let mut o = draft.edit();
    if width > 0. {
        o.set_number(c"width", width);
    }
    if k == 7 {
        o.set_number(c"length", o.view().num(c"width"));
    }
    if k < 6 && k != 4 && preset.tread > 0. {
        o.set_number(c"tread", preset.tread);
    }
    let style = fixed_cstr(&preset.style);
    if !style.is_empty() {
        o.set_text(c"railStyle", style);
    }
    if (1..=3).contains(&k) && shape.is(c"turn", c"left") {
        o.set_text(c"turn", c"left");
    }
    if k == 2 {
        o.set_number(c"gap", clamp(shape.number(c"gap", 4.), 0., 120.));
        if shape.flag(c"splitLanding") {
            o.set_flag(c"splitLanding", true);
        }
    }
    let rails = fixed_cstr(&preset.rails);
    if k != 7 && k != 4 && !rails.is_empty() {
        o.set_flag(c"railLeft", rails != c"none" && rails != c"right");
        o.set_flag(c"railRight", rails != c"none" && rails != c"left");
    }
    Some(draft)
}

struct StairPlacement {
    tool: i32,
    preset: StairPreset,
    follow: bool,
    down: bool,
    zoom: f64,
}

impl StairPlacement {
    fn draft(
        &self,
        drawing: PlanRef<'_>,
        level: PlanRef<'_>,
        shape: PlanRef<'_>,
        a: V,
        b: V,
        freehand: bool,
    ) -> Option<json::Owned> {
        let k = stair_kind(self.tool, shape);
        let mut draft = stair_template(drawing, level, &self.preset, k, shape)?;
        let mut o = draft.edit();
        let mut angle =
            *self
                .preset
                .rotation
                .get(if self.follow { 8 } else { self.tool as usize })?;
        let distance = dist(a, b);
        let dragged = distance >= 12.;
        let run = !self.follow && matches!(k, 0 | 6);
        let descending = run && self.down;
        if dragged && (run || (1..=5).contains(&k)) {
            angle = flight_angle(if descending { sub(a, b) } else { sub(b, a) });
        }
        o.set_number(c"rotation", angle);
        let right = rotate(v(1., 0.), angle);
        let forward = rotate(v(0., -1.), angle);
        let mut origin = if (1..=5).contains(&k) { a } else { b };
        if k == 7 && dragged {
            o.set_number(
                c"width",
                clamp(round(fabs(dot(sub(b, a), right))), 12., 240.),
            );
            o.set_number(
                c"length",
                clamp(round(fabs(dot(sub(b, a), forward))), 12., 1200.),
            );
            origin = mul(add(a, b), 0.5);
        } else if k == 5 {
            let r = o.view().num(c"innerRadius")
                + clamp(
                    o.view().number(c"walkline", 12.),
                    1.,
                    o.view().num(c"width"),
                );
            origin = add(
                origin,
                mul(right, if o.view().is(c"turn", c"left") { -r } else { r }),
            );
        } else if run && dragged && !descending {
            origin = a;
        }
        set_stair_position(&mut o, origin);
        if descending {
            o.set_flag(c"down", true);
        }
        if run && dragged {
            if k == 6 {
                o.set_number(c"length", clamp(round(distance), 12., 1200.));
            } else {
                let (key, value) = fitted_stair(drawing, o.view(), round(distance), true);
                o.set_number(key, value);
            }
        }
        if descending {
            let layout = stair_profile(drawing, o.view());
            let run = if k == 6 {
                layout.tread
            } else {
                layout.tread * f64::from(layout.treads)
            };
            set_stair_position(&mut o, sub(if dragged { a } else { b }, mul(forward, run)));
        }
        if !freehand
            && k != 7
            && !(self.follow && follow_landing(drawing, level.id(), &mut o, b))
            && !(!dragged && (1..=3).contains(&k) && align_corner(drawing, level.id(), &mut o, a))
        {
            align_stair_walls(drawing, level.id(), &mut o, self.zoom);
        }
        Some(draft)
    }
}

/// # Safety
/// The editor lends the drawing and preferences for the synchronous
/// placement calculation. The returned preview is independent of both.
pub(crate) unsafe fn editor_stair_draft(
    a: V,
    b: V,
    freehand: bool,
    down: bool,
) -> Option<json::Owned> {
    if !editor_available() {
        return None;
    }
    let editor = app();
    let options = StairPlacement {
        tool: editor.stair_kind.get(),
        preset: editor.stair_preset.get(),
        follow: editor.variant.get() == STAIR_KIND,
        down: down || editor.stair_down.get(),
        zoom: tool_zoom(),
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let shape = unsafe { PlanRef::from_raw(editor.prefs.get()) }.field(c"stairs.newShaped");
    options.draft(
        drawing,
        drawing.field(c"levels").at(editor.level.get()),
        shape,
        a,
        b,
        freehand,
    )
}

/// # Safety
/// Called with a live drawing on the editor thread. The caller takes
/// ownership of the detached stair, if any.
#[no_mangle]
pub unsafe extern "C" fn stair_draft(a: V, b: V, freehand: bool, down: bool) -> *mut Json {
    unsafe { editor_stair_draft(a, b, freehand, down) }.map_or(null_mut(), json::Owned::into_raw)
}

pub(crate) fn describe_stair(
    drawing: PlanRef<'_>,
    stair: PlanRef<'_>,
    layout: StairLayout,
) -> CString {
    let rise = plan_length_text(
        drawing,
        if layout.risers != 0 {
            layout.riser
        } else {
            layout.rise
        },
    );
    let tread = plan_length_text(drawing, layout.tread);
    let down = if layout.down { "Down, " } else { "" };
    let text = if layout.risers != 0 {
        let warning = if layout.high_riser {
            " (high risers)"
        } else if layout.short_tread {
            " (short treads)"
        } else {
            ""
        };
        format!(
            "{down}{} risers at {rise}, tread {tread}{warning}",
            layout.risers
        )
    } else if stair.is(c"type", c"ramp") {
        let slope = layout.tread / fmax(layout.rise, 0.001);
        format!("{down}Rise {rise}, run {tread} (1 in {slope:.1})")
    } else {
        let width = plan_length_text(drawing, stair.num(c"width"));
        format!("{width} x {tread}, height {rise}")
    };
    let value = CString::new(text).unwrap_or_default();
    bounded_label(&[&value], 255)
}

/// # Safety
/// The editor lends a readable stair and the caller provides the
/// 256-byte result buffer declared in the native header.
#[no_mangle]
pub unsafe extern "C" fn stair_summary(o: *mut Json, summary: *mut i8) {
    if summary.is_null() || !editor_available() {
        return;
    }
    let (drawing, stair) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(o)) };
    let label = describe_stair(drawing, stair, stair_profile(drawing, stair));
    // SAFETY: the independent label includes its terminator and is at
    // most 256 bytes long. The output need not be initialized.
    unsafe {
        std::ptr::copy_nonoverlapping(label.as_ptr(), summary, label.as_bytes_with_nul().len());
    }
}

#[test]
fn stair_tool_checks_preset_slots_and_keeps_the_landing_rotation_separate() {
    let mut preset = StairPreset::default();
    for k in [-1, i32::MAX, i32::MIN, 9] {
        assert!(!rotate_preset(&mut preset, k, false, true));
        assert!(stair_template(
            PlanRef::empty(),
            PlanRef::empty(),
            &preset,
            k,
            PlanRef::empty()
        )
        .is_none());
    }
    assert!(rotate_preset(&mut preset, 3, true, false));
    assert_eq!(preset.rotation[3], 0.);
    assert_eq!(preset.rotation[8], std::f64::consts::FRAC_PI_2);
}

unsafe extern "C" fn stair_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let tool: i32 = *(context as *mut i32);
    let sample: *mut Json = node(OBJECT);
    let levels: *mut Json = put(sample, c"levels".as_ptr().cast_mut(), node(ARRAY));
    let cfg: *mut Json = put(sample, c"settings".as_ptr().cast_mut(), node(OBJECT));
    put(
        cfg,
        c"stairs".as_ptr().cast_mut(),
        copy(get(settings(plan()), c"stairs".as_ptr().cast_mut())),
    );
    setnum(
        cfg,
        c"floorThickness".as_ptr().cast_mut(),
        number(
            settings(plan()),
            c"floorThickness".as_ptr().cast_mut(),
            12.0f64,
        ),
    );
    setnum(
        cfg,
        c"grade".as_ptr().cast_mut(),
        number(
            settings(plan()),
            c"grade".as_ptr().cast_mut(),
            grade_height(plan()),
        ),
    );
    let all: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(all) {
            {
                let level: *mut Json = at(all, i);
                let l: *mut Json = push(levels, node(OBJECT));
                setstr(l, c"id".as_ptr().cast_mut(), id(level));
                setstr(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    text(level, c"kind".as_ptr().cast_mut()),
                );
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(level, c"elevation".as_ptr().cast_mut()),
                );
                setnum(
                    l,
                    c"height".as_ptr().cast_mut(),
                    number(level, c"height".as_ptr().cast_mut(), 96.0f64),
                );
            }
            i += 1;
        }
    }
    if tool == 1 {
        setstr(
            draft,
            c"type".as_ptr().cast_mut(),
            if (flag(draft, c"winders".as_ptr().cast_mut()) as i32) != 0 {
                c"winder".as_ptr().cast_mut()
            } else {
                c"l".as_ptr().cast_mut()
            },
        );
    }
    if tool == 7 {
        setnum(
            draft,
            c"length".as_ptr().cast_mut(),
            num(draft, c"width".as_ptr().cast_mut()),
        );
    }
    if tool != 4 && tool != 7 {
        setbool(
            draft,
            c"railLeft".as_ptr().cast_mut(),
            !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) && !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"right".as_ptr().cast_mut(),
            ),
        );
        setbool(
            draft,
            c"railRight".as_ptr().cast_mut(),
            !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) && !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ),
        );
    }
    if ((tool == 0 && app().variant.get() != STAIR_KIND) || tool == 6)
        && (app().stair_down.get() as i32) != 0
    {
        setbool(draft, c"down".as_ptr().cast_mut(), true);
    }
    let layout: StairLayout = stair_layout(sample, draft, None, null_mut::<c_void>());
    theme_fill(dc, &raw mut r, ui_colors().field);
    let state: i32 = SaveDC(dc);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_colors().text);
    let label = describe_stair(PlanRef::from_raw(plan()), PlanRef::from_raw(draft), layout);
    let mut line = [0u16; 256];
    write_wide(&mut line, &label);
    let mut text0: tagRECT = r;
    InflateRect(&raw mut text0, -8i32, -8i32);
    let h: i32 = DrawTextW(
        dc,
        &raw mut line as *mut u16,
        -1i32,
        &raw mut text0,
        (((1024 | 16) | 1) | 2048) as u32,
    );
    text0.bottom = r.bottom - 8;
    text0.top = text0.bottom - h;
    text0.right = r.right - 8;
    DrawTextW(
        dc,
        &raw mut line as *mut u16,
        -1i32,
        &raw mut text0,
        ((16 | 1) | 2048) as u32,
    );
    r.bottom = text0.top - 8;
    draw_stair_example(dc, r, sample, draft, layout);
    RestoreDC(dc, state);
    drop(sample);
}

unsafe fn stair_options_for(
    owner: *mut c_void,
    mut tool: i32,
    shape_only: bool,
    staged: *mut Json,
) -> bool {
    let preset: *mut StairPreset = app().stair_preset.as_ptr();
    let shape: *mut Json = if !staged.is_null() {
        staged
    } else {
        get(app().prefs.get(), c"stairs.newShaped".as_ptr().cast_mut())
    };
    let k: i32 = if tool == 1 && (flag(shape, c"winders".as_ptr().cast_mut()) as i32) != 0 {
        3
    } else {
        tool
    };
    let o = stair_template(
        PlanRef::from_raw(plan()),
        PlanRef::from_raw(floor_data()),
        &app().stair_preset.get(),
        k,
        PlanRef::from_raw(shape),
    )
    .map_or(null_mut(), json::Owned::into_raw);
    if o.is_null() {
        return false;
    }
    setstr(
        o,
        c"rails".as_ptr().cast_mut(),
        if (*(&raw mut (*preset).rails as *mut i8) as i32) != 0 {
            (&raw mut (*preset).rails as *mut i8)
        } else {
            c"both".as_ptr().cast_mut()
        },
    );
    setbool(
        o,
        c"onlyOnDoubleClick".as_ptr().cast_mut(),
        flag(shape, c"onlyOnDoubleClick".as_ptr().cast_mut()),
    );
    setbool(
        o,
        c"winders".as_ptr().cast_mut(),
        flag(shape, c"winders".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 12] = [Setting::default(); 12];
    let mut n: i32 = 0;
    if k >= 1 && k <= 3 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Shape"),
            path: c"turn".as_ptr().cast_mut(),
            label: wide_ptr!("Default direction"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"right=Clockwise|left=Counterclockwise".as_ptr().cast_mut(),
            ..Default::default()
        };
        if tool == 1 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Shape"),
                path: c"winders".as_ptr().cast_mut(),
                label: wide_ptr!("Make winders"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
        if k == 2 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Shape"),
                path: c"gap".as_ptr().cast_mut(),
                label: wide_ptr!("Gap"),
                type_: DISTANCE,
                initial: 4.0f64,
                min: 0.0f64,
                max: 120.0f64,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Shape"),
                path: c"splitLanding".as_ptr().cast_mut(),
                label: wide_ptr!("Split landing"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Shape"),
            path: c"onlyOnDoubleClick".as_ptr().cast_mut(),
            label: wide_ptr!("Show only on double-click"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if !shape_only {
        if k != 4 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Size"),
                path: c"width".as_ptr().cast_mut(),
                label: if k == 7 {
                    wide_ptr!("Size on click")
                } else {
                    wide_ptr!("Width")
                },
                type_: POSITIVE,
                initial: 36.0f64,
                min: 12.0f64,
                max: 240.0f64,
                ..Default::default()
            };
        }
        if k < 6 && k != 4 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Size"),
                path: c"tread".as_ptr().cast_mut(),
                label: wide_ptr!("Tread depth"),
                type_: POSITIVE,
                initial: 10.5f64,
                min: 6.0f64,
                max: 20.0f64,
                ..Default::default()
            };
        }
        if k != 7 && k != 4 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Size"),
                path: c"rails".as_ptr().cast_mut(),
                label: wide_ptr!("Railings"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"both=Both sides|left=Left|right=Right|none=None"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            };
        }
        if k != 7 {
            (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Size"), path: c"railStyle".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..Default::default() };
        }
    }
    let before: *mut Json = copy(o);
    let mut ui: Inspector = Inspector {
        title: if (shape_only as i32) != 0 {
            wide_ptr!("New Shaped Staircase")
        } else {
            (if k == 7 {
                wide_ptr!("New Landing")
            } else {
                (if k == 6 {
                    wide_ptr!("New Ramp")
                } else {
                    wide_ptr!("New Staircase")
                })
            })
        },
        target: o,
        fields: &raw mut f as *mut Setting,
        count: n,
        owner: owner,
        diagram: Some(stair_diagram),
        context: &raw mut tool as *mut c_void,
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if k >= 1 && k <= 3 {
            let changed_shape: *mut Json = if !shape.is_null() && (*shape).kind == OBJECT {
                copy(shape)
            } else {
                node(OBJECT)
            };
            setstr(
                changed_shape,
                c"turn".as_ptr().cast_mut(),
                text(o, c"turn".as_ptr().cast_mut()),
            );
            setbool(
                changed_shape,
                c"winders".as_ptr().cast_mut(),
                flag(o, c"winders".as_ptr().cast_mut()),
            );
            setbool(
                changed_shape,
                c"onlyOnDoubleClick".as_ptr().cast_mut(),
                flag(o, c"onlyOnDoubleClick".as_ptr().cast_mut()),
            );
            if k == 2 {
                setnum(
                    changed_shape,
                    c"gap".as_ptr().cast_mut(),
                    num(o, c"gap".as_ptr().cast_mut()),
                );
                setbool(
                    changed_shape,
                    c"splitLanding".as_ptr().cast_mut(),
                    flag(o, c"splitLanding".as_ptr().cast_mut()),
                );
            }
            if !staged.is_null() {
                merge_fields(staged, changed_shape);
                drop(changed_shape);
            } else if json_stamp(0u64, shape) != json_stamp(0u64, changed_shape) {
                put(
                    app().prefs.get(),
                    c"stairs.newShaped".as_ptr().cast_mut(),
                    changed_shape,
                );
                preferences_save();
            } else {
                drop(changed_shape);
            }
        }
        if !shape_only {
            if k != 4
                && num(o, c"width".as_ptr().cast_mut()) != num(before, c"width".as_ptr().cast_mut())
            {
                let index = stair_kind(
                    app().stair_kind.get(),
                    PlanRef::from_raw(app().prefs.get()).field(c"stairs.newShaped"),
                );
                let mut current = app().stair_preset.get();
                if let Some(width) = current.width.get_mut(index as usize) {
                    *width = PlanRef::from_raw(o).num(c"width");
                    app().stair_preset.set(current);
                }
            }
            if k != 4
                && k < 6
                && num(o, c"tread".as_ptr().cast_mut()) != num(before, c"tread".as_ptr().cast_mut())
            {
                (*preset).tread = num(o, c"tread".as_ptr().cast_mut());
            }
            if k != 7
                && k != 4
                && !is(
                    before,
                    c"rails".as_ptr().cast_mut(),
                    text(o, c"rails".as_ptr().cast_mut()),
                )
            {
                snprintf(
                    &raw mut (*preset).rails as *mut i8,
                    size_of::<[i8; 8]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"rails".as_ptr().cast_mut()),
                );
            }
            if k != 7
                && !is(
                    before,
                    c"railStyle".as_ptr().cast_mut(),
                    text(o, c"railStyle".as_ptr().cast_mut()),
                )
            {
                snprintf(
                    &raw mut (*preset).style as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"railStyle".as_ptr().cast_mut()),
                );
            }
        }
        if staged.is_null() {
            update_ui();
            redraw();
        }
    }
    drop(before);
    drop(o);
    return ok;
}

unsafe fn stair_options(shape_only: bool) -> bool {
    return stair_options_for(
        null_mut::<c_void>(),
        app().stair_kind.get(),
        shape_only,
        null_mut::<Json>(),
    );
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct StairDefaults {
    pub shape: *mut Json,
    pub edited: bool,
    pub reset: bool,
}
const stair_fields: &[Setting; 12] = &[
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.width".as_ptr().cast_mut(),
        label: wide_ptr!("Width"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 12.0f64,
        max: 240.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.tread".as_ptr().cast_mut(),
        label: wide_ptr!("Tread depth"),
        type_: POSITIVE,
        initial: 10.5f64,
        min: 4.0f64,
        max: 30.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.nosing".as_ptr().cast_mut(),
        label: wide_ptr!("Nosing"),
        type_: DISTANCE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 3.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.stringers".as_ptr().cast_mut(),
        label: wide_ptr!("Stringers"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"closed=Closed|open=Open|center=Center".as_ptr().cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.railHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Railing height"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 24.0f64,
        max: 60.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"stairs.railStyle".as_ptr().cast_mut(),
        label: wide_ptr!("Railing style"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options:
            c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable"
                .as_ptr()
                .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"_shape".as_ptr().cast_mut(),
        label: wide_ptr!("Direction and landing"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"New Shaped Staircase...".as_ptr().cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Stairs"),
        path: c"_resetStairs".as_ptr().cast_mut(),
        label: wide_ptr!("Stairs and ramps"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Reset Stair Defaults".as_ptr().cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Fit"),
        path: c"stairs.targetRiser".as_ptr().cast_mut(),
        label: wide_ptr!("Preferred riser"),
        type_: POSITIVE,
        initial: 6.75f64,
        min: 1.0f64,
        max: 30.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Fit"),
        path: c"stairs.maxRiser".as_ptr().cast_mut(),
        label: wide_ptr!("Maximum riser"),
        type_: POSITIVE,
        initial: 7.75f64,
        min: 1.0f64,
        max: 30.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Fit"),
        path: c"stairs.minTread".as_ptr().cast_mut(),
        label: wide_ptr!("Minimum tread"),
        type_: POSITIVE,
        initial: 10.0f64,
        min: 4.0f64,
        max: 30.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Fit"),
        path: c"stairs.headroom".as_ptr().cast_mut(),
        label: wide_ptr!("Headroom"),
        type_: POSITIVE,
        initial: 80.0f64,
        min: 1.0f64,
        max: 300.0f64,
        ..Setting::EMPTY
    },
];
unsafe fn stair_choice(field0: &Setting) -> *mut i8 {
    return if strcmp(field0.path, c"stairs.stringers".as_ptr().cast_mut()) == 0 {
        c"closed".as_ptr().cast_mut()
    } else {
        c"balusters".as_ptr().cast_mut()
    };
}

unsafe extern "C" fn edit_stair_defaults(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut StairDefaults = context as *mut StairDefaults;
    if (flag(changes, c"_shape".as_ptr().cast_mut()) as i32) != 0
        && (stair_options_for(h, 2, true, (*d).shape) as i32) != 0
    {
        (*d).edited = true;
    }
    if !flag(changes, c"_resetStairs".as_ptr().cast_mut()) {
        return;
    }
    (*d).reset = true;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
            {
                let f = &stair_fields[i as usize];
                if f.type_ == ACTION_FIELD {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if f.type_ == CHOICE {
                    setstr(changes, f.path, stair_choice(f));
                } else {
                    setnum(changes, f.path, f.initial);
                }
                refresh_inspector_field(h, f.path);
            }
            i += 1;
        }
    }
}

unsafe fn stair_defaults() {
    let settings0: *mut Json = settings(plan());
    let draft: *mut Json = node(OBJECT);
    let shape: *mut Json = get(app().prefs.get(), c"stairs.newShaped".as_ptr().cast_mut());
    put(
        draft,
        c"stairs".as_ptr().cast_mut(),
        copy(get(settings0, c"stairs".as_ptr().cast_mut())),
    );
    let mut context: StairDefaults = StairDefaults {
        shape: if !shape.is_null() && (*shape).kind == OBJECT {
            copy(shape)
        } else {
            node(OBJECT)
        },
        ..Default::default()
    };
    let mut fields = *stair_fields;
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Stair and Ramp Defaults"),
        target: draft,
        fields: fields.as_mut_ptr(),
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        context: &raw mut context as *mut c_void,
        on_edit: Some(edit_stair_defaults),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let stairs: *mut Json = get(draft, c"stairs".as_ptr().cast_mut());
        if context.reset {
            {
                let mut i: i32 = 0;
                'cycle1: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                    {
                        let f = &stair_fields[i as usize];
                        let value: *mut Json = property(draft, f.path);
                        if value.is_null() || f.type_ == ACTION_FIELD {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        if (if f.type_ == CHOICE {
                            ((strcmp(str(value), stair_choice(f)) == 0) as i32)
                        } else {
                            (((*value).number == f.initial) as i32)
                        }) != 0
                        {
                            unset(stairs, (*value).key);
                        }
                    }
                    i += 1;
                }
            }
        }
        if count(stairs) != 0 {
            put(settings0, c"stairs".as_ptr().cast_mut(), copy(stairs));
        } else {
            unset(settings0, c"stairs".as_ptr().cast_mut());
        }
        if context.edited {
            put(
                app().prefs.get(),
                c"stairs.newShaped".as_ptr().cast_mut(),
                copy(context.shape),
            );
            preferences_save();
        }
        changed(true);
    }
    drop(context.shape);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn stair_command(cmd: i32) -> bool {
    if (cmd >= STAIR_KIND
        && cmd < STAIR_KIND + ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32))
    {
        start_variant(STAIR, cmd, null_mut::<Json>());
        app().stair_kind.set(cmd - STAIR_KIND);
        if (app().stair_kind.get() == 1 || app().stair_kind.get() == 2)
            && !flag(
                get(app().prefs.get(), c"stairs.newShaped".as_ptr().cast_mut()),
                c"onlyOnDoubleClick".as_ptr().cast_mut(),
            )
            && !app().main.get().is_null()
            && !stair_options(true)
        {
            set_tool(SELECT_TOOL);
        }
        update_ui();
        redraw();
        return true;
    }
    if cmd == NEW_SHAPED_STAIR {
        if app().tool.get() == STAIR && (app().stair_kind.get() == 1 || app().stair_kind.get() == 2)
        {
            stair_options(true);
        }
        return true;
    }
    if cmd == NEW_STAIR_OPTIONS || cmd == RESET_STAIR_OPTIONS {
        if app().tool.get() == STAIR {
            if cmd == NEW_STAIR_OPTIONS {
                stair_options(false);
            } else {
                let mut defaults: StairPreset = StairPreset::default();
                memcpy(
                    (&raw mut defaults.rotation as *mut f64) as *mut c_void,
                    (&raw mut (*app().stair_preset.as_ptr()).rotation as *mut f64) as *mut c_void,
                    size_of::<[f64; 9]>(),
                );
                app().stair_preset.set(defaults);
                update_ui();
                redraw();
            }
        }
        return true;
    }
    if cmd == STAIR_DEFAULTS {
        stair_defaults();
        return true;
    }
    if cmd == DRAW_RAILING {
        start_variant(HALF_WALL, DRAW_RAILING, null_mut::<Json>());
        return true;
    }
    if cmd == STAIR_DOWN {
        app().stair_down.set(!app().stair_down.get());
        update_ui();
        redraw();
        return true;
    }
    if cmd != MAKE_WELL && cmd != ADD_STAIR_BREAK && cmd != REMOVE_STAIR_BREAK {
        return false;
    }
    let p: *mut Json = plan();
    let o: *mut Json = app().sel.get();
    if o.is_null()
        || find_id(get(p, c"stairs".as_ptr().cast_mut()), id(o)) != o
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        notice(wide_ptr!("Select a flight of stairs first."));
        return true;
    }
    if cmd == MAKE_WELL {
        let layout: StairLayout = stair_layout(p, o, None, null_mut::<c_void>());
        if layout.upper.is_null() || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0 {
            notice(wide_ptr!("Choose stairs that rise toward an upper floor."));
            return true;
        }
        if !option(o, c"autoStairwell".as_ptr().cast_mut(), true) {
            notice(wide_ptr!("This stair already has a manual stairwell."));
            return true;
        }
        if !needs_stairwell(p, o, layout) {
            if !item_locked(o) {
                notice(wide_ptr!(
                    "This stair does not need an opening in the floor above."
                ));
            }
            return true;
        }
        changed(create_stairwell(p, o));
        return true;
    }
    let mut edited: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let st: *mut Json = selected_at(i);
                if (item_locked(st) as i32) != 0
                    || !(strcmp(entity_group(p, st), c"stairs".as_ptr().cast_mut()) == 0)
                    || (is(
                        st,
                        c"type".as_ptr().cast_mut(),
                        c"landing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(st, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if cmd == REMOVE_STAIR_BREAK {
                    setbool(st, c"breakline".as_ptr().cast_mut(), false);
                } else {
                    unset(st, c"breakline".as_ptr().cast_mut());
                }
                edited = true;
            }
            i += 1;
        }
    }
    if edited {
        changed(true);
    }
    return true;
}

const rail_finishes: &[Setting; 5] = &[
    Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.rail".as_ptr().cast_mut(),
        label: wide_ptr!("Handrail"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.baluster".as_ptr().cast_mut(),
        label: wide_ptr!("Balusters or cables"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.newel".as_ptr().cast_mut(),
        label: wide_ptr!("Newel posts"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.panel".as_ptr().cast_mut(),
        label: wide_ptr!("Panels or half-wall"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"_clear".as_ptr().cast_mut(),
        label: wide_ptr!("Restore original materials"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
];
unsafe fn railing_dialog(o: *mut Json) {
    let mut f: [Setting; 12] = [Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 36.0f64, min: 1.0f64, max: 300.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 3.5f64, min: 0.5f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"railStyle".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"newelSpacing".as_ptr().cast_mut(), label: wide_ptr!("Post spacing (0 for ends)"), type_: DISTANCE, initial: 72.0f64, min: 0.0f64, max: 480.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"balusterSpacing".as_ptr().cast_mut(), label: wide_ptr!("Baluster spacing"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 72.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"noRoomDef".as_ptr().cast_mut(), label: wide_ptr!("Ignore for room detection"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"newels".as_ptr().cast_mut(), label: wide_ptr!("Newel posts"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"newelWidth".as_ptr().cast_mut(), label: wide_ptr!("Newel width"), type_: POSITIVE, initial: rail_post_width(o), min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"balusterWidth".as_ptr().cast_mut(), label: wide_ptr!("Baluster width"), type_: POSITIVE, initial: 1.25f64, min: 0.5f64, max: 6.0f64, ..Default::default() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"handrailWidth".as_ptr().cast_mut(), label: wide_ptr!("Handrail width"), type_: POSITIVE, initial: 2.5f64, min: 1.0f64, max: 8.0f64, ..Default::default() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"handrailHeight".as_ptr().cast_mut(), label: wide_ptr!("Handrail height"), type_: POSITIVE, initial: 1.75f64, min: 0.75f64, max: 8.0f64, ..Default::default() }];
    let t: *mut Json = copy(o);
    setstr(
        t,
        c"railStyle".as_ptr().cast_mut(),
        rail_style(PlanRef::from_raw(o)).as_ptr().cast_mut(),
    );
    let mut fields: [Setting; 18] = [Setting::default(); 18];
    memcpy(
        (&raw mut fields as *mut Setting) as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        size_of::<[Setting; 12]>(),
    );
    let mut n: i32 = ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32);
    let mut gaps: [Range1; 256] = [Range1::default(); 256];
    let total: i32 = rail_gaps(
        plan(),
        o,
        &raw mut gaps as *mut Range1,
        ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
    );
    let mut info: [i8; 512] = [0; 512];
    if total != 0 {
        {
            let mut j: i32 = 0;
            'cycle1: while j < total {
                {
                    let used: usize = strlen(&raw mut info as *mut i8);
                    if used + 70usize > size_of::<[i8; 512]>() {
                        strcat(&raw mut info as *mut i8, c", ...".as_ptr().cast_mut());
                        break 'cycle1;
                    }
                    let mut length0: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut length0 as *mut i8,
                        gaps[j as usize].hi - gaps[j as usize].lo,
                        plan(),
                    );
                    snprintf(
                        (&raw mut info as *mut i8).offset(used as isize),
                        size_of::<[i8; 512]>() - used,
                        c"%s%s".as_ptr().cast_mut(),
                        if j != 0 {
                            c", ".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        &raw mut length0 as *mut i8,
                    );
                }
                j += 1;
            }
        }
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Posts and Rails"),
            path: c"_railGaps".as_ptr().cast_mut(),
            label: wide_ptr!("Stair openings"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..Default::default()
        };
    }
    fields[n as usize..][..rail_finishes.len()].copy_from_slice(rail_finishes);
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Railing Specification"),
        target: t,
        fields: &raw mut fields as *mut Setting,
        count: (n + ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32)),
        ..Default::default()
    };
    if inspect_finishes(&raw mut ui, o) {
        merge_fields(o, t);
        changed(true);
    }
    drop(t);
}

#[no_mangle]
pub unsafe extern "C" fn stair_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) {
        railing_dialog(o);
        return true;
    }
    if find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    let mut l: StairLayout = stair_layout(plan(), o, None, null_mut::<c_void>());
    let ramp: bool = is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut());
    let platform: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    );
    let regular: bool = !ramp && !platform;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let arc: bool = (spiral as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"curved".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
    let winder: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"winder".as_ptr().cast_mut(),
    );
    let split: bool = (u as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
        || (winder as i32) != 0;
    let t: *mut Json = copy(o);
    let mut key: [*mut i8; 5] = [
        c"bottom".as_ptr().cast_mut(),
        c"rise".as_ptr().cast_mut(),
        c"risers".as_ptr().cast_mut(),
        c"split".as_ptr().cast_mut(),
        c"breakAt".as_ptr().cast_mut(),
    ];
    let mut automatic: [*mut i8; 5] = [
        c"autoBottom".as_ptr().cast_mut(),
        c"autoRise".as_ptr().cast_mut(),
        c"autoCount".as_ptr().cast_mut(),
        c"autoSplit".as_ptr().cast_mut(),
        c"autoBreak".as_ptr().cast_mut(),
    ];
    let mut initial: [f64; 5] = [
        l.base,
        l.rise,
        l.risers as f64,
        fmax(1.0f64, floor((l.risers as f64) * 0.5f64)),
        if (l.has_break as i32) != 0 {
            l.break_at
        } else {
            (l.path * 0.5f64)
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let missing: bool = get(o, key[i as usize]).is_null();
                setbool(t, automatic[i as usize], missing);
                if missing {
                    setnum(t, key[i as usize], initial[i as usize]);
                }
            }
            i += 1;
        }
    }
    setstr(
        t,
        c"above".as_ptr().cast_mut(),
        if (is(
            o,
            c"displayAbove".as_ptr().cast_mut(),
            c"always".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"always".as_ptr().cast_mut()
        } else {
            (if (option(o, c"displayAbove".as_ptr().cast_mut(), true) as i32) != 0 {
                c"auto".as_ptr().cast_mut()
            } else {
                c"never".as_ptr().cast_mut()
            })
        },
    );
    let mut f: [Setting; 101] = [Setting::default(); 101];
    let mut n: i32 = 0;
    if regular {
        setstr(
            t,
            c"_shape".as_ptr().cast_mut(),
            text(o, c"type".as_ptr().cast_mut()),
        );
        (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("General"), path: c"_shape".as_ptr().cast_mut(), label: wide_ptr!("Shape"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"straight=Straight|l=L-shaped (landing)|winder=L-shaped (winders)|u=U-shaped|spiral=Spiral|curved=Curved".as_ptr().cast_mut(), ..Default::default() };
    }
    if !platform {
        setbool(t, c"_lock".as_ptr().cast_mut(), app().stair_lock_top.get());
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_lock".as_ptr().cast_mut(),
            label: wide_ptr!("Lock top position"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_reverse".as_ptr().cast_mut(),
            label: wide_ptr!("Reverse direction"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"width".as_ptr().cast_mut(),
        label: wide_ptr!("Width"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 12.0f64,
        max: 240.0f64,
        ..Default::default()
    };
    if !regular {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: (if (platform as i32) != 0 { 39 } else { 360 }) as f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..Default::default()
        };
    }
    if !platform {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"down".as_ptr().cast_mut(),
            label: wide_ptr!("Down from this floor"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if (split as i32) != 0 || (arc as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"turn".as_ptr().cast_mut(),
            label: wide_ptr!("Turn"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"right=Right|left=Left".as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"x".as_ptr().cast_mut(),
        label: wide_ptr!("X"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"y".as_ptr().cast_mut(),
        label: wide_ptr!("Y"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"rotation".as_ptr().cast_mut(),
        label: wide_ptr!("Rotation (degrees)"),
        type_: DEGREES,
        initial: 0.0f64,
        min: -360i32 as f64,
        max: 360.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Heights"),
        path: c"autoBottom".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic bottom"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Heights"),
        path: c"bottom".as_ptr().cast_mut(),
        label: wide_ptr!("Bottom elevation"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Heights"),
        path: c"autoRise".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic rise"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Heights"),
        path: c"rise".as_ptr().cast_mut(),
        label: wide_ptr!("Total rise"),
        type_: POSITIVE,
        initial: 0.0f64,
        min: 1.0f64,
        max: 600.0f64,
        ..Default::default()
    };
    if regular {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Heights"),
            path: c"autoCount".as_ptr().cast_mut(),
            label: wide_ptr!("Best fit"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Heights"),
            path: c"risers".as_ptr().cast_mut(),
            label: wide_ptr!("Number of risers"),
            type_: INTEGER,
            initial: 0.0f64,
            min: (if (winder as i32) != 0 {
                5
            } else {
                (if (split as i32) != 0 { 3 } else { 2 })
            }) as f64,
            max: 80.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Heights"),
            path: c"treadLock".as_ptr().cast_mut(),
            label: wide_ptr!("When resizing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic treads|depth=Keep tread depth|count=Keep tread count"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"tread".as_ptr().cast_mut(),
            label: wide_ptr!("Tread depth"),
            type_: POSITIVE,
            initial: 10.5f64,
            min: 4.0f64,
            max: 30.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"nosing".as_ptr().cast_mut(),
            label: wide_ptr!("Nosing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"treadThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Tread thickness"),
            type_: POSITIVE,
            initial: 1.0f64,
            min: 0.5f64,
            max: 4.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"nosingAtTop".as_ptr().cast_mut(),
            label: wide_ptr!("Nosing at top"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"riserAtTop".as_ptr().cast_mut(),
            label: wide_ptr!("Riser at top"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Treads"),
            path: c"openRisers".as_ptr().cast_mut(),
            label: wide_ptr!("Open risers"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        if arc {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Treads"),
                path: c"innerRadius".as_ptr().cast_mut(),
                label: wide_ptr!("Inner radius"),
                type_: POSITIVE,
                initial: if (spiral as i32) != 0 {
                    2.25f64
                } else {
                    48.0f64
                },
                min: (if (spiral as i32) != 0 { 1 } else { 6 }) as f64,
                max: 600.0f64,
                ..Default::default()
            };
        }
        if spiral {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Treads"),
                path: c"treadAngle".as_ptr().cast_mut(),
                label: wide_ptr!("Degrees per tread"),
                type_: REAL_VALUE,
                initial: 30.0f64,
                min: 10.0f64,
                max: 60.0f64,
                ..Default::default()
            };
        }
        if split {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Landing"),
                path: c"autoSplit".as_ptr().cast_mut(),
                label: wide_ptr!("Balance flights"),
                type_: CHECK_BOX,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Landing"),
                path: c"split".as_ptr().cast_mut(),
                label: wide_ptr!("First flight risers"),
                type_: INTEGER,
                initial: 0.0f64,
                min: 1.0f64,
                max: 80.0f64,
                ..Default::default()
            };
            if u {
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: wide_ptr!("Landing"),
                    path: c"gap".as_ptr().cast_mut(),
                    label: wide_ptr!("Gap"),
                    type_: DISTANCE,
                    initial: 4.0f64,
                    min: 0.0f64,
                    max: 120.0f64,
                    ..Default::default()
                };
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: wide_ptr!("Landing"),
                    path: c"splitLanding".as_ptr().cast_mut(),
                    label: wide_ptr!("Split landing"),
                    type_: CHECK_BOX,
                    ..Default::default()
                };
            }
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Style"),
            path: c"stringers".as_ptr().cast_mut(),
            label: wide_ptr!("Stringers"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"closed=Closed|open=Open|center=Center".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Style"),
            path: c"stringerAbove".as_ptr().cast_mut(),
            label: wide_ptr!("Above nosing"),
            type_: DISTANCE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 12.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Style"),
            path: c"stringerBelow".as_ptr().cast_mut(),
            label: wide_ptr!("Below tread"),
            type_: POSITIVE,
            initial: 11.0f64,
            min: 1.0f64,
            max: 24.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Style"),
            path: c"runnerWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Runner width (0 for none)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 240.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Style"),
            path: c"runnerTucked".as_ptr().cast_mut(),
            label: wide_ptr!("Tuck runner"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Style"),
        path: c"openUnderneath".as_ptr().cast_mut(),
        label: wide_ptr!("Open underneath"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Style"),
        path: c"skirtInset".as_ptr().cast_mut(),
        label: wide_ptr!("Skirt inset"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -6i32 as f64,
        max: 119.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Railing"),
        path: c"railLeft".as_ptr().cast_mut(),
        label: if (platform as i32) != 0 {
            wide_ptr!("Rail open edges")
        } else {
            wide_ptr!("Left railing")
        },
        type_: CHECK_BOX,
        initial: (!platform as i32) as f64,
        ..Default::default()
    };
    if !platform {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Railing"),
            path: c"railRight".as_ptr().cast_mut(),
            label: wide_ptr!("Right railing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Railing"),
            path: c"wallRailLeft".as_ptr().cast_mut(),
            label: wide_ptr!("Left wall handrail"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Railing"),
            path: c"wallRailRight".as_ptr().cast_mut(),
            label: wide_ptr!("Right wall handrail"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Railing"),
            path: c"railHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Rail height"),
            type_: POSITIVE,
            initial: 36.0f64,
            min: 24.0f64,
            max: 60.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Railing"),
            path: c"railOpenings".as_ptr().cast_mut(),
            label: wide_ptr!("Open intersecting rails"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Railing"),
        path: c"railStyle".as_ptr().cast_mut(),
        label: wide_ptr!("Infill"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options:
            c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable"
                .as_ptr()
                .cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Railing"),
        path: c"landingRailHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Landing rail height"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 24.0f64,
        max: 60.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Railing"),
        path: c"railOffset".as_ptr().cast_mut(),
        label: wide_ptr!("Rail offset"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -6i32 as f64,
        max: 12.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"newels".as_ptr().cast_mut(),
        label: wide_ptr!("Newels"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"newelWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Newel width"),
        type_: POSITIVE,
        initial: 3.5f64,
        min: 1.0f64,
        max: 12.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"balusterWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Baluster width"),
        type_: POSITIVE,
        initial: 1.25f64,
        min: 0.5f64,
        max: 6.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"balustersPerTread".as_ptr().cast_mut(),
        label: wide_ptr!("Balusters per tread"),
        type_: INTEGER,
        initial: 2.0f64,
        min: 1.0f64,
        max: 4.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"handrailWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Handrail width"),
        type_: POSITIVE,
        initial: 2.5f64,
        min: 1.0f64,
        max: 8.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"handrailHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Handrail height"),
        type_: POSITIVE,
        initial: 1.75f64,
        min: 0.75f64,
        max: 8.0f64,
        ..Default::default()
    };
    if platform {
        let mut edges: [*mut i8; 4] = [
            c"railEdges.edge:0".as_ptr().cast_mut(),
            c"railEdges.edge:1".as_ptr().cast_mut(),
            c"railEdges.edge:2".as_ptr().cast_mut(),
            c"railEdges.edge:3".as_ptr().cast_mut(),
        ];
        let mut names: [*mut u16; 4] = [
            wide_ptr!("Front"),
            wide_ptr!("Right"),
            wide_ptr!("Back"),
            wide_ptr!("Left"),
        ];
        {
            let mut i: i32 = 0;
            while i < 4 {
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: wide_ptr!("Edges"),
                    path: edges[i as usize],
                    label: names[i as usize],
                    type_: CHOICE,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: c"auto=Automatic|on=On|off=Off".as_ptr().cast_mut(),
                    ..Default::default()
                };
                i += 1;
            }
        }
    } else {
        let mut keys: [[*mut i8; 2]; 8] = [
            [
                c"railEdges.left:f1".as_ptr().cast_mut(),
                c"railEdges.right:f1".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:f2".as_ptr().cast_mut(),
                c"railEdges.right:f2".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-side".as_ptr().cast_mut(),
                c"railEdges.right:land-side".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-back".as_ptr().cast_mut(),
                c"railEdges.right:land-back".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-far".as_ptr().cast_mut(),
                c"railEdges.right:land-far".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:gap".as_ptr().cast_mut(),
                c"railEdges.right:gap".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:winders".as_ptr().cast_mut(),
                c"railEdges.right:winders".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:arc".as_ptr().cast_mut(),
                c"railEdges.right:arc".as_ptr().cast_mut(),
            ],
        ];
        let mut names: [*mut u16; 8] = [
            wide_ptr!("First flight"),
            wide_ptr!("Second flight"),
            wide_ptr!("Landing side"),
            wide_ptr!("Landing back"),
            wide_ptr!("Landing far side"),
            wide_ptr!("Gap"),
            wide_ptr!("Winders"),
            wide_ptr!("Arc"),
        ];
        let mut shown: [bool; 8] = [
            !arc,
            split,
            (split as i32) != 0 && !winder,
            (split as i32) != 0 && !winder,
            u,
            u,
            winder,
            arc,
        ];
        {
            let mut j: i32 = 0;
            while j < 2 {
                {
                    let mut i: i32 = 0;
                    while (i
                        < ((size_of::<[[*mut i8; 2]; 8]>() / size_of::<[*mut i8; 2]>()) as i32))
                    {
                        if shown[i as usize] {
                            f[{
                                let old = n;
                                n += 1;
                                old
                            } as usize] = Setting {
                                page: if j != 0 {
                                    wide_ptr!("Right Edges")
                                } else {
                                    wide_ptr!("Left Edges")
                                },
                                path: *((&raw mut keys as *mut [*mut i8; 2]).offset(i as isize)
                                    as *mut *mut i8)
                                    .offset(j as isize),
                                label: names[i as usize],
                                type_: CHOICE,
                                initial: 0.0f64,
                                min: 0.0f64,
                                max: 0.0f64,
                                options: c"auto=Automatic|on=On|off=Off".as_ptr().cast_mut(),
                                ..Default::default()
                            };
                        }
                        i += 1;
                    }
                }
                j += 1;
            }
        }
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Plan Display"),
        path: c"above".as_ptr().cast_mut(),
        label: wide_ptr!("Floor above"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"auto=Automatic|always=Always|never=Never"
            .as_ptr()
            .cast_mut(),
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Plan Display"),
        path: c"autoStairwell".as_ptr().cast_mut(),
        label: wide_ptr!("Cut stairwell"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    if regular {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"showWalkline".as_ptr().cast_mut(),
            label: wide_ptr!("Show walkline"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"walkline".as_ptr().cast_mut(),
            label: wide_ptr!("Walkline inset"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 1.0f64,
            max: 240.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakline".as_ptr().cast_mut(),
            label: wide_ptr!("Breakline"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"autoBreak".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic break"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakAt".as_ptr().cast_mut(),
            label: wide_ptr!("Distance from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakAfter".as_ptr().cast_mut(),
            label: wide_ptr!("After break"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"normal=Normal|outline=Outline|nothing=Nothing"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakBefore".as_ptr().cast_mut(),
            label: wide_ptr!("Before on floor above"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"normal=Normal|outline=Outline|nothing=Nothing"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.tread".as_ptr().cast_mut(),
        label: if (ramp as i32) != 0 {
            wide_ptr!("Ramp surface")
        } else {
            (if (platform as i32) != 0 {
                wide_ptr!("Landing surface")
            } else {
                wide_ptr!("Treads")
            })
        },
        type_: CHOICE,
        ..Default::default()
    };
    if !ramp {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.riser".as_ptr().cast_mut(),
            label: wide_ptr!("Risers"),
            type_: CHOICE,
            ..Default::default()
        };
    }
    if !platform && !spiral {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.stringer".as_ptr().cast_mut(),
            label: wide_ptr!("Stringers and skirts"),
            type_: CHOICE,
            ..Default::default()
        };
    }
    if regular {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.runner".as_ptr().cast_mut(),
            label: wide_ptr!("Runner"),
            type_: CHOICE,
            ..Default::default()
        };
    }
    f[n as usize..][..rail_finishes.len()].copy_from_slice(rail_finishes);
    n += ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32);
    let mut title: [u16; 180] = [0; 180];
    if regular {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Stair Specification (%d risers, %.2f in each)%ls"),
            l.risers,
            l.riser,
            if (l.high_riser as i32) != 0 {
                wide_ptr!(" - High risers")
            } else {
                (if (l.short_tread as i32) != 0 {
                    wide_ptr!(" - Short treads")
                } else {
                    wide_ptr!("")
                })
            },
        );
    } else {
        wcscpy(
            &raw mut title as *mut u16,
            if (platform as i32) != 0 {
                wide_ptr!("Landing Specification")
            } else {
                wide_ptr!("Ramp Specification")
            },
        );
    }
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: t,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    if inspect_finishes(&raw mut ui, o) {
        if platform {
            setbool(
                t,
                c"railRight".as_ptr().cast_mut(),
                flag(t, c"railLeft".as_ptr().cast_mut()),
            );
        }
        if is(
            t,
            c"above".as_ptr().cast_mut(),
            c"always".as_ptr().cast_mut(),
        ) {
            setstr(
                t,
                c"displayAbove".as_ptr().cast_mut(),
                c"always".as_ptr().cast_mut(),
            );
        } else if is(
            t,
            c"above".as_ptr().cast_mut(),
            c"never".as_ptr().cast_mut(),
        ) {
            setbool(t, c"displayAbove".as_ptr().cast_mut(), false);
        } else {
            unset(t, c"displayAbove".as_ptr().cast_mut());
            unset(o, c"displayAbove".as_ptr().cast_mut());
        }
        unset(t, c"above".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if ((flag(t, automatic[i as usize]) as i32) != 0
                        && fabs(
                            num(t, key[i as usize])
                                - number(o, key[i as usize], initial[i as usize]),
                        ) < 0.0001f64)
                    {
                        unset(t, key[i as usize]);
                        unset(o, key[i as usize]);
                    }
                    unset(t, automatic[i as usize]);
                }
                i += 1;
            }
        }
        if is(
            t,
            c"treadLock".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        ) {
            unset(t, c"treadLock".as_ptr().cast_mut());
            unset(o, c"treadLock".as_ptr().cast_mut());
        }
        let edges: *mut Json = get(t, c"railEdges".as_ptr().cast_mut());
        {
            let mut i: i32 = count(edges) - 1;
            while i >= 0 {
                if strcmp(str(at(edges, i)), c"auto".as_ptr().cast_mut()) == 0 {
                    remove_at(edges, i);
                }
                i -= 1;
            }
        }
        if count(edges) == 0 {
            unset(o, c"railEdges".as_ptr().cast_mut());
            unset(t, c"railEdges".as_ptr().cast_mut());
        }
        if num(t, c"runnerWidth".as_ptr().cast_mut()) > num(t, c"width".as_ptr().cast_mut()) {
            setnum(
                t,
                c"runnerWidth".as_ptr().cast_mut(),
                num(t, c"width".as_ptr().cast_mut()),
            );
        }
        if num(t, c"skirtInset".as_ptr().cast_mut())
            > num(t, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64
        {
            setnum(
                t,
                c"skirtInset".as_ptr().cast_mut(),
                num(t, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64,
            );
        }
        let lock_top: bool = !platform && (flag(t, c"_lock".as_ptr().cast_mut()) as i32) != 0;
        if !platform {
            app().stair_lock_top.set(lock_top);
        }
        let moved: bool = dist(xy(t), xy(o)) > 0.0001f64;
        if regular {
            convert_stair(plan(), t, text(t, c"_shape".as_ptr().cast_mut()));
        }
        if flag(t, c"_reverse".as_ptr().cast_mut()) {
            reverse_stair(plan(), t);
        }
        if (lock_top as i32) != 0 && !moved {
            let mut after: StairLayout = stair_layout(plan(), t, None, null_mut::<c_void>());
            let delta: V = mul(
                sub(add(l.top[0], l.top[1]), add(after.top[0], after.top[1])),
                0.5f64,
            );
            let position = add(PlanRef::from_raw(t).xy(), delta);
            set_stair_position(&mut PlanEdit::from_raw(t), position);
        }
        unset(t, c"_reverse".as_ptr().cast_mut());
        unset(t, c"_shape".as_ptr().cast_mut());
        unset(t, c"_lock".as_ptr().cast_mut());
        let old: Json = *o;
        (*o) = *t;
        (*t) = old;
        changed(true);
    }
    drop(t);
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plan(*mut Json);

    impl Plan {
        fn new(source: &str) -> Self {
            let root = unsafe { parse(source.as_ptr().cast_mut().cast(), source.len()) };
            assert!(!root.is_null());
            Self(root)
        }

        fn view(&self) -> PlanRef<'_> {
            unsafe { PlanRef::from_raw(self.0) }
        }
    }

    impl Drop for Plan {
        fn drop(&mut self) {
            unsafe { crate::drop(self.0) }
        }
    }

    fn wall(id: &str, kind: &str, a: (f64, f64), b: (f64, f64)) -> String {
        format!(
            r#"{{"id":"{id}","levelId":"L","kind":"{kind}","thickness":4,"a":{{"x":{},"y":{}}},"b":{{"x":{},"y":{}}}}}"#,
            a.0, a.1, b.0, b.1
        )
    }

    fn list(items: &[String]) -> Plan {
        Plan::new(&format!("[{}]", items.join(",")))
    }

    fn pairs(spans: impl IntoIterator<Item = Range1>) -> Vec<(f64, f64)> {
        spans.into_iter().map(|r| (r.lo, r.hi)).collect()
    }

    fn span(lo: f64, hi: f64) -> Range1 {
        Range1 { lo, hi }
    }

    fn near(a: V, b: V) -> bool {
        dist(a, b) < 1e-6
    }

    const SQUARE: [V; 4] = [
        V { x: 0.0, y: 0.0 },
        V { x: 100.0, y: 0.0 },
        V { x: 100.0, y: 50.0 },
        V { x: 0.0, y: 50.0 },
    ];

    #[test]
    fn spans_merge_and_leave_the_rest_open() {
        let mut spans = vec![
            span(50.0, 60.0),
            span(0.0, 10.0),
            span(10.5, 12.0),
            span(2.0, 4.0),
        ];
        merge_spans(&mut spans);
        assert_eq!(pairs(spans.clone()), [(0.0, 12.0), (50.0, 60.0)]);
        assert_eq!(
            pairs(open_spans(&spans, 100.0)),
            [(0.0, 0.0), (12.0, 50.0), (60.0, 100.0)]
        );
        assert_eq!(
            pairs(rail_stretches(&[0.0, 80.0, 100.0], &spans, 100.0)),
            [(12.0, 50.0), (60.0, 80.0), (80.0, 100.0)]
        );
    }

    #[test]
    fn only_guarding_walls_cover_a_well_edge() {
        let walls = list(&[
            wall("w", "", (20.0, 1.0), (60.0, 1.0)),
            wall("d", "divider", (0.0, 0.0), (100.0, 0.0)),
            wall("x", "", (0.0, -50.0), (0.0, 50.0)),
        ]);
        let (a, b) = (v(0.0, 0.0), v(100.0, 0.0));
        let found = wall_covers(walls.view(), c"L", a, b, None);
        assert_eq!(pairs(found), [(18.0, 62.0)]);
        assert!(wall_covers(walls.view(), c"M", a, b, None).is_empty());

        let many = vec![wall("w", "", (0.0, 0.0), (9.0, 0.0)); SPAN_LIMIT + 4];
        let found = wall_covers(list(&many).view(), c"L", a, b, None);
        assert_eq!(found.len(), SPAN_LIMIT);
    }

    #[test]
    fn gaps_need_matching_height_and_width() {
        let rail = Plan::new(&wall("r", "railing", (0.0, 0.0), (100.0, 0.0)));
        let door = |lo, hi, height| Arrival {
            a: v(lo, 2.0),
            b: v(hi, 2.0),
            height,
        };
        let doors = [
            door(10.0, 46.0, 109.0),
            door(60.0, 64.0, 108.0),
            door(70.0, 90.0, 0.0),
        ];
        let gaps = railing_gaps(&doors, rail.view(), 108.0, 8);
        assert_eq!(pairs(gaps), [(10.0, 46.0)]);
        assert!(railing_gaps(&doors, rail.view(), 108.0, 0).is_empty());
    }

    #[test]
    fn spiral_exits_stop_at_the_limit() {
        let mut doors = Doors {
            e: Vec::new(),
            center: v(0.0, 0.0),
            size: 10.0,
            rotation: 0.0,
        };
        let q = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0)];
        doors.add_exits(&q, 5.0);
        assert_eq!(doors.e.len(), 1);
        for _ in 0..20 {
            doors.add_exits(&q, 5.0);
        }
        assert_eq!(doors.e.len(), EXIT_LIMIT);
    }

    #[test]
    fn invalid_native_lengths_are_rejected_before_building() {
        for (n, cap) in [
            (-1, 1),
            (0, -1),
            (2, 1),
            (1, 1),
            (0, 1),
            (i32::MAX, i32::MAX),
        ] {
            let mut list = RailList {
                n,
                cap,
                runs: null_mut(),
            };
            let mut called = false;
            // No live buffer is supplied. Inconsistent headers must be
            // rejected before dereferencing or attempting to resize it.
            unsafe { RailList::append(&mut list, |_| called = true) };
            assert!(!called);
            assert_eq!((list.n, list.cap), (n, cap));
            assert!(list.runs.is_null());
        }
    }

    #[test]
    fn clipping_preserves_style_and_drops_the_post_at_the_cut() {
        let stair = json::Owned::from_bytes(br#"{"railStyle":"glass"}"#).unwrap();
        for above in [true, false] {
            let mut rails = Rails::default();
            rails.add(
                RailRun {
                    a: v(10., 0.),
                    b: v(20., 0.),
                    za: 0.,
                    zb: 10.,
                    step: 1.,
                    start: true,
                    end: true,
                    ..Default::default()
                },
                stair.view(),
                None,
            );
            rails.clip_at(4., above);
            let piece = rails.pieces()[0];
            let run = piece.run();
            assert_eq!(piece.style, c"glass");
            assert!(piece.owner.same_node(stair.view()));
            assert_eq!((run.start, run.end), (!above, above));
            assert_eq!(if above { run.a.x } else { run.b.x }, 14.);
        }
    }

    #[test]
    fn rail_list_shares_newels_and_stops_at_its_limit() {
        let owner = Plan::new(r#"{"newelSpacing":40,"balusterSpacing":5}"#);
        let mut list = RailList::default();
        let run = |lo: f64, hi: f64| RailRun {
            a: v(lo, 0.0),
            b: v(hi, 0.0),
            owner: owner.0,
            start: true,
            end: true,
            ..Default::default()
        };
        unsafe {
            rail_add(&raw mut list, run(0.0, 0.01));
            assert_eq!(list.n, 0);
            rail_add(&raw mut list, run(0.0, 100.0));
            rail_add(&raw mut list, run(100.0, 150.0));
            for _ in 0..RUN_LIMIT {
                rail_add(&raw mut list, run(200.0, 210.0));
            }
            let runs = list.prefix().unwrap();
            assert_eq!(runs.len(), RUN_LIMIT as usize);
            assert_eq!(
                (runs[0].start, runs[0].posts, runs[0].pickets),
                (true, 2, 19)
            );
            assert_eq!(
                (runs[1].start, runs[1].end, runs[1].posts),
                (false, true, 1)
            );
            assert_eq!(CStr::from_ptr(runs[0].style), c"balusters");
            free(list.runs.cast());
        }
    }

    #[test]
    fn railings_break_at_walls_and_share_one_newel() {
        let walls = list(&[
            wall("b", "railing", (0.0, 0.0), (100.0, 0.0)),
            wall("a", "railing", (40.0, 0.0), (40.0, 60.0)),
        ]);
        let (first, second) = (walls.view().at(0), walls.view().at(1));
        assert_eq!(rail_breaks(walls.view(), first, c"L"), [0.0, 40.0, 100.0]);
        assert!(!owns_newel(walls.view(), first, v(40.0, 0.0)));
        assert!(owns_newel(walls.view(), second, v(40.0, 0.0)));
    }

    #[test]
    fn upper_guard_follows_the_flight_below() {
        let mut upper = RailRun {
            b: v(100.0, 0.0),
            za: 100.0,
            zb: 100.0,
            height: 36.0,
            start: true,
            end: true,
            ..Default::default()
        };
        let flight = |offset| LowerRail {
            run: RailRun {
                a: v(0.0, 3.0),
                b: v(100.0, 3.0),
                zb: 100.0,
                height: 36.0,
                ..Default::default()
            },
            offset,
        };
        follow_flight(&mut upper, &[flight(0.0)], 0.0);
        assert!(!upper.follows);
        follow_flight(&mut upper, &[flight(3.0)], 0.0);
        assert!(upper.follows && upper.start && !upper.end);
        assert_eq!((upper.lower_a, upper.lower_b), (36.0, 136.0));
    }

    #[test]
    fn edge_settings_override_walls_and_sides() {
        let walls = list(&[wall("w", "", (0.0, -2.0), (50.0, -2.0))]);
        let edge = Section::level(v(0.0, 0.0), v(100.0, 0.0), v(0.0, 1.0), 9.0, Some(1), c"f1");
        let rails = |stair: &str| {
            let o = Plan::new(stair);
            edge.rails(o.view(), walls.view(), Vec::new)
                .iter()
                .map(|r| (r.a.x, r.b.x))
                .collect::<Vec<_>>()
        };
        assert_eq!(rails(r#"{"levelId":"L"}"#), [(50.0, 100.0)]);
        assert!(rails(r#"{"levelId":"L","railRight":false}"#).is_empty());
        assert!(rails(r#"{"levelId":"L","railEdges":{"right:f1":"off"}}"#).is_empty());
        assert_eq!(
            rails(r#"{"levelId":"L","railRight":false,"railEdges":{"right:f1":"on"}}"#),
            [(0.0, 100.0)]
        );
    }

    #[test]
    fn guards_stop_where_the_floor_does() {
        let found = floor_spans(0.0, 100.0, 50, |t| t < 30.5 || t > 70.25);
        assert_eq!(found.len(), 2);
        assert!(found[0].lo == 0.0 && (found[0].hi - 30.5).abs() < 1e-6);
        assert!((found[1].lo - 70.25).abs() < 1e-6 && found[1].hi == 100.0);

        let o = Plan::new(r#"{"railHeight":40}"#);
        let sides = well_sides(&SQUARE, None, 1.0);
        assert_eq!(sides.len(), 4);
        let guards = sides[0].guards(o.view(), &[], None, span(10.0, 100.0), 9.0);
        assert_eq!(guards.len(), 1);
        assert!(near(guards[0].a, v(10.0, 1.75)) && near(guards[0].b, v(100.0, 1.75)));
        assert_eq!((guards[0].height, guards[0].guard), (40.0, true));
        let short = sides[0].guards(o.view(), &[], None, span(0.0, 1.9), 9.0);
        assert!(short.is_empty());
    }

    #[test]
    fn guard_belongs_to_the_largest_stair_inside() {
        let sources = [
            (0, 1., 1., 5.),
            (1, 9., 9., 4.),
            (1, 8., 8., 4.),
            (2, 99., 9., 50.),
        ]
        .map(|(index, x, y, area)| WellSource {
            index,
            point: v(x, y),
            area,
        });
        let corner = v(0., 0.);
        assert_eq!(guard_owner(&sources, corner, |q| q.x < 10.), Some(1));
        assert_eq!(guard_owner(&sources, corner, |_| false), Some(0));
    }

    #[test]
    fn stairwell_reuses_walls_and_leaves_the_arrival_open() {
        let walls = list(&[wall("w", "", (0.0, -3.0), (100.0, -3.0))]);
        let door = Arrival {
            a: SQUARE[1],
            b: SQUARE[2],
            height: 0.0,
        };
        let edges = well_edges(walls.view(), c"L", &SQUARE, &[door]);
        let kinds: Vec<_> = edges.iter().map(|e| e.kind).collect();
        use WellKind::*;
        assert_eq!(kinds, [Wall, Passage, Railing, Railing]);
        let want = [
            v(-1.75, -3.0),
            v(100.0, -3.0),
            v(100.0, 51.75),
            v(-1.75, 51.75),
        ];
        let corners = well_corners(&SQUARE, &edges);
        assert!(corners.iter().zip(want).all(|(&a, b)| near(a, b)));
    }

    #[test]
    fn free_standing_well_links_to_the_nearest_wall() {
        let walls = list(&[
            wall("far", "", (-90.0, -50.0), (-90.0, 90.0)),
            wall("near", "", (130.0, -50.0), (130.0, 90.0)),
        ]);
        let link = well_link(walls.view(), 2, c"L", &SQUARE).unwrap();
        assert!(near(link.0, SQUARE[1]) && near(link.1, v(130.0, 0.0)));
        let link = well_link(walls.view(), 1, c"L", &SQUARE).unwrap();
        assert!(near(link.1, v(-90.0, 0.0)));
        let touching = list(&[wall("t", "", (100.2, -50.0), (100.2, 90.0))]);
        assert!(well_link(touching.view(), 1, c"L", &SQUARE).is_none());
    }

    #[test]
    fn corner_search_keeps_the_nearest_faces() {
        let mut items: Vec<_> = (0..FACE_LIMIT + 6)
            .map(|i| {
                wall(
                    "w",
                    "",
                    (0.0, 30.0 - i as f64 * 0.25),
                    (99.0, 30.0 - i as f64 * 0.25),
                )
            })
            .collect();
        items.push(wall("s", "", (-5.0, -50.0), (-5.0, 90.0)));
        let faces = nearby_faces(list(&items).view(), c"L", v(0.0, 0.0), 60.0);
        assert_eq!(faces.len(), FACE_LIMIT);
        let (right, ahead) = nearest_corner(&faces, false).unwrap();
        let (left_side, left_ahead) = nearest_corner(&faces, true).unwrap();
        assert!(near(right.toward, left_ahead.toward) && near(ahead.toward, left_side.toward));
        assert!((right.d + ahead.d - 13.75).abs() < 1e-9);
    }

    #[test]
    fn flight_lands_on_the_nearest_landing_side() {
        let stairs = Plan::new(
            r#"[{"type":"straight","levelId":"L"},
                {"type":"landing","levelId":"L","x":0,"y":0,"width":80,"length":40}]"#,
        );
        let find = |q| landing_spot(stairs.view(), c"L", 36.0, q);
        let spot = find(v(35.0, 30.0)).unwrap();
        assert_eq!(spot.index, 1);
        assert!(near(spot.top, v(22.0, 20.0)) && near(spot.inward, v(0.0, -1.0)));
        assert!(find(v(5.0, 5.0)).is_none() && find(v(0.0, 90.0)).is_none());
    }
}
