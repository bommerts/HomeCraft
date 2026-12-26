use crate::*;
use core::cmp::Ordering;
use core::ffi::CStr;

/// The search tree keeps stable segment indices. After a merge the drawing
/// rows can shift, and the removed wall no longer has a row.
#[derive(Clone, Default)]
struct SegmentEdit {
    row: Option<i32>,
    id: Vec<u8>,
    level: Vec<u8>,
    curved: bool,
    was: [V; 2],
    requested: [V; 2],
    to: [V; 2],
    anchors: [V; 2],
    moving: bool,
    held: [bool; 2],
    followed: [bool; 2],
    first_cut: usize,
    after_cut: usize,
}

/// A node of the search tree over `order`. Leaves have no children, and the
/// root is node zero, so `left == 0` marks a leaf.
#[derive(Copy, Clone, Default)]
struct SearchBox {
    box_: Bounds,
    start: usize,
    end: usize,
    left: usize,
    right: usize,
}

/// A wall touching a point: at one of its ends, or along its run (`end < 0`).
#[derive(Copy, Clone)]
struct Contact {
    segment: usize,
    end: i32,
}

#[derive(Default)]
struct WallEdit {
    segments: Vec<SegmentEdit>,
    order: Vec<usize>,
    tree: Vec<SearchBox>,
    hits: Vec<Contact>,
    by_id: Vec<usize>,
    motion: Transform,
    stretch: bool,
    merge: bool,
    selection: bool,
}

/// Widths and offsets of one opening in a run sharing the same limits.
#[derive(Copy, Clone)]
struct Spaced {
    width: f64,
    saved: f64,
    wanted: f64,
}

#[derive(Copy, Clone)]
struct OpeningRange {
    row: i32,
    owner: usize,
    offset: f64,
    first: f64,
    last: f64,
}

/// Return Equal when neither comparison holds, including for NaN.
fn sign(above: bool, below: bool) -> Ordering {
    if above {
        Ordering::Greater
    } else if below {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

fn by_center(a: &SegmentEdit, b: &SegmentEdit, vertical: bool) -> Ordering {
    let p: V = add(a.was[0], a.was[1]);
    let q: V = add(b.was[0], b.was[1]);
    let delta: f64 = if vertical { p.y - q.y } else { p.x - q.x };
    sign(delta > 0.0, delta < 0.0)
}

fn opening_order(a: &OpeningRange, b: &OpeningRange) -> Ordering {
    a.owner
        .cmp(&b.owner)
        .then(sign(a.offset > b.offset, a.offset < b.offset))
}

fn make_tree(
    tree: &mut Vec<SearchBox>,
    order: &mut [usize],
    segments: &[SegmentEdit],
    begin: usize,
    end: usize,
) -> usize {
    let r = tree.len();
    let mut node = SearchBox {
        start: begin,
        end,
        ..Default::default()
    };
    for &i in &order[begin..end] {
        grow(&mut node.box_, segments[i].was[0]);
        grow(&mut node.box_, segments[i].was[1]);
    }
    tree.push(node);
    if end - begin > 8 {
        let size: V = sub(node.box_.hi, node.box_.lo);
        let vertical = !(size.x >= size.y);
        crt_sort(&mut order[begin..end], |&a, &b| {
            by_center(&segments[a], &segments[b], vertical)
        });
        let mid = begin + (end - begin) / 2;
        let left = make_tree(tree, order, segments, begin, mid);
        let right = make_tree(tree, order, segments, mid, end);
        tree[r].left = left;
        tree[r].right = right;
    }
    r
}

fn search(
    tree: &[SearchBox],
    order: &[usize],
    segments: &[SegmentEdit],
    hits: &mut Vec<Contact>,
    root: usize,
    owner: usize,
    at0: V,
) {
    let Some(b) = tree.get(root) else {
        return;
    };
    let a: V = b.box_.lo;
    let z: V = b.box_.hi;
    if at0.x < a.x - 0.5f64 || at0.y < a.y - 0.5f64 || at0.x > z.x + 0.5f64 || at0.y > z.y + 0.5f64
    {
        return;
    }
    if b.left != 0 {
        search(tree, order, segments, hits, b.left, owner, at0);
        search(tree, order, segments, hits, b.right, owner, at0);
        return;
    }
    for &i in &order[b.start..b.end] {
        let o = &segments[i];
        if o.row.is_none() || i == owner || o.level != segments[owner].level {
            continue;
        }
        let end: i32 = if dist(at0, o.was[0]) < 0.5f64 {
            0
        } else if dist(at0, o.was[1]) < 0.5f64 {
            1
        } else {
            -1
        };
        if end >= 0 || dist(at0, closest(at0, o.was[0], o.was[1])) < 0.5f64 {
            hits.push(Contact { segment: i, end });
        }
    }
}

fn precise_point(q: V) -> V {
    return v(
        round(q.x * 1000.0f64) / 1000.0f64,
        round(q.y * 1000.0f64) / 1000.0f64,
    );
}

fn set_target(segment: &mut SegmentEdit, end: usize, to: V) -> bool {
    if segment.followed[end] && dist(segment.to[end], to) > 0.01f64 {
        return false;
    }
    segment.to[end] = to;
    segment.followed[end] = true;
    true
}

fn line_direction(ends: &[V; 2]) -> V {
    unit(sub(ends[1], ends[0]))
}

fn affected(s: &SegmentEdit) -> bool {
    s.moving || s.followed[0] || s.followed[1]
}

fn station(s: &SegmentEdit, pos: f64) -> f64 {
    if dist(s.anchors[0], s.to[0]) < 1e-08f64 && dist(s.anchors[1], s.to[1]) < 1e-08f64 {
        return pos;
    }
    let at0: V = add(s.anchors[0], mul(line_direction(&s.anchors), pos));
    round(1000.0f64 * dot(sub(at0, s.to[0]), line_direction(&s.to))) / 1000.0f64
}

/// New centers for a run of openings pushed together by a moved limit. The
/// order and nominal widths stay; `None` leaves an opening where it is.
fn spaced_centers(first: f64, last: f64, thickness: f64, run: &[Spaced]) -> Vec<Option<f64>> {
    let mut moved: Vec<Option<f64>> = vec![None; run.len()];
    if run.len() < 2 {
        return moved;
    }
    let span: f64 = last - first;
    let margin: f64 = fmin(thickness * 0.5f64 + 1.0f64, span * 0.25f64);
    let mut required: f64 = ((2 * (run.len() - 1)) as f64) + margin * 2.0f64;
    let mut adjusted: bool = false;
    for c in run {
        required += c.width;
        adjusted |= fabs(c.wanted - c.saved) > 1e-06f64;
    }
    if !adjusted || required > span + 1e-06f64 {
        return moved;
    }
    let mut limit: f64 = first + margin;
    let mut centers: Vec<f64> = Vec::with_capacity(run.len());
    for c in run {
        let r: f64 = c.width * 0.5f64;
        let center: f64 = fmax(limit + r, c.saved);
        centers.push(center);
        limit = center + r + 2.0f64;
    }
    limit = last - margin;
    for i in (0..run.len()).rev() {
        let r: f64 = run[i].width * 0.5f64;
        let center: f64 = fmin(limit - r, centers[i]);
        if fabs(center - run[i].saved) > 1e-06f64 {
            moved[i] = Some(center);
        }
        limit = center - r - 2.0f64;
    }
    moved
}

impl WallEdit {
    /// Build the search tree and the id order over `segments`.
    fn build(&mut self) {
        let n = self.segments.len();
        self.order = (0..n).collect();
        self.tree = Vec::with_capacity(n * 2);
        self.hits = Vec::with_capacity(n);
        make_tree(&mut self.tree, &mut self.order, &self.segments, 0, n);
        self.by_id = (0..n).collect();
        let segments = &self.segments;
        crt_sort(&mut self.by_id, |&a, &b| {
            segments[a].id.cmp(&segments[b].id)
        });
    }

    /// Collect in `hits` the walls on the owner's level that touch `at0`.
    fn find_contacts(&mut self, owner: usize, at0: V) {
        self.hits.clear();
        search(
            &self.tree,
            &self.order,
            &self.segments,
            &mut self.hits,
            0,
            owner,
            at0,
        );
    }

    fn host(&self, id: &[u8]) -> Option<usize> {
        let mut lo = 0;
        let mut hi = self.by_id.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let i = self.by_id[mid];
            match id.cmp(self.segments[i].id.as_slice()) {
                Ordering::Equal => return Some(i),
                Ordering::Less => hi = mid,
                Ordering::Greater => lo = mid + 1,
            }
        }
        None
    }

    fn affected_host(&self, id: &[u8]) -> Option<&SegmentEdit> {
        let s = &self.segments[self.host(id)?];
        affected(s).then_some(s)
    }

    /// Mark the walls in `items` as moving and set every requested end.
    /// Returns whether all ends are finite, and how many walls move.
    fn request(&mut self, items: &[i32], ends: Option<[V; 2]>) -> (bool, usize) {
        let mut sorted = items.to_vec();
        sorted.sort_unstable();
        let motion = self.motion;
        let mut moved = 0;
        let mut ok = true;
        for s in &mut self.segments {
            s.moving = s.row.is_some_and(|i| sorted.binary_search(&i).is_ok());
            if s.moving {
                moved += 1;
            }
            for j in 0..2 {
                let value: V = if !s.moving {
                    s.was[j]
                } else if let Some(ends) = ends {
                    ends[j]
                } else {
                    mapped(s.was[j], motion)
                };
                s.requested[j] = value;
                s.to[j] = value;
                if !(value.x + value.y).is_finite() {
                    ok = false;
                }
            }
        }
        (ok, moved)
    }

    fn place_corner(&mut self, own: usize, end: usize, slack: bool) -> bool {
        let from: V = self.segments[own].was[end];
        let requested: V = self.segments[own].requested[end];
        let mut q: V = requested;
        let u: V = line_direction(&self.segments[own].requested);
        let old: V = line_direction(&self.segments[own].was);
        self.find_contacts(own, from);
        let mut held: bool = self.stretch || self.motion.reflect || self.segments[own].curved;
        for c in &self.hits {
            let o = &self.segments[c.segment];
            if (c.end >= 0 && o.curved)
                || (o.moving
                    && (c.end < 0
                        || fabs(cross(line_direction(&o.was), old)) > 0.009f64
                        || self.motion.angle != 0.0f64))
            {
                held = true;
            }
        }
        if !held {
            let mut found: bool = false;
            let mut conflict: bool = false;
            let mut chosen: V = V::default();
            let normal: f64 = fabs(cross(u, sub(from, q)));
            for c in &self.hits {
                let o = &self.segments[c.segment];
                if o.moving {
                    continue;
                }
                let mut d: V = line_direction(&o.was);
                if c.end == 0 {
                    d = mul(d, -1.0f64);
                }
                let det: f64 = cross(d, u);
                if fabs(det) < 0.0871557f64 || fabs(cross(d, old)) < 0.0871557f64 {
                    continue;
                }
                let pivot0: V = o.was[if c.end == 0 { 1 } else { 0 }];
                let s: f64 = cross(sub(q, pivot0), u) / det;
                let candidate: V = add(pivot0, mul(d, s));
                if slack && dist(candidate, from) > 4.0f64 * normal + 0.01f64 {
                    continue;
                }
                if c.end < 0 {
                    if s < -0.001f64 || s > dist(o.was[0], o.was[1]) + 0.001f64 {
                        return false;
                    }
                } else if s < 1.0f64 {
                    return false;
                }
                if !found {
                    chosen = candidate;
                } else if dist(chosen, candidate) > 0.01f64 {
                    conflict = true;
                }
                found = true;
            }
            if found && !conflict {
                q = precise_point(chosen);
                self.segments[own].held[end] = dist(q, requested) > 0.001f64;
            }
        }
        self.segments[own].to[end] = q;
        for i in 0..self.hits.len() {
            let c = self.hits[i];
            let o = &mut self.segments[c.segment];
            if !o.moving && c.end >= 0 && !set_target(o, c.end as usize, q) {
                return false;
            }
        }
        true
    }

    fn place_branch(&mut self, branch: usize, end: usize, slack: bool) -> bool {
        if self.segments[branch].followed[end] {
            return true;
        }
        let from: V = self.segments[branch].was[end];
        let pivot0: V = self.segments[branch].was[1 - end];
        let d: V = unit(sub(from, pivot0));
        self.find_contacts(branch, from);
        for i in 0..self.hits.len() {
            let c = self.hits[i];
            let o = &self.segments[c.segment];
            if c.end >= 0 || (!o.moving && !o.followed[0] && !o.followed[1]) {
                continue;
            }
            let (was, to) = (o.was, o.to);
            let u: V = line_direction(&to);
            let den: f64 = cross(d, u);
            if fabs(den) < 0.0871557f64 || fabs(cross(d, line_direction(&was))) < 0.0871557f64 {
                continue;
            }
            let run: f64 = cross(sub(to[0], pivot0), u) / den;
            let mut x: V = add(pivot0, mul(d, run));
            let pos: f64 = dot(sub(x, to[0]), u);
            if pos < -0.5f64 || pos > dist(to[0], to[1]) + 0.5f64 {
                continue;
            }
            if slack && dist(x, from) > 4.0f64 * fabs(cross(u, sub(to[0], from))) + 0.01f64 {
                x = add(
                    to[0],
                    mul(
                        sub(to[1], to[0]),
                        dist(was[0], from) / fmax(0.001f64, dist(was[0], was[1])),
                    ),
                );
            } else if run < 1.0f64 {
                return false;
            }
            if !set_target(&mut self.segments[branch], end, precise_point(x)) {
                return false;
            }
        }
        true
    }

    fn resolve_joints(&mut self, slack: bool) -> bool {
        let stretch = self.stretch;
        let motion = self.motion;
        for s in &mut self.segments {
            for k in 0..2 {
                s.to[k] = s.requested[k];
                s.held[k] = false;
                s.followed[k] = false;
                s.anchors[k] = if s.moving && !stretch {
                    s.requested[k]
                } else {
                    s.was[k]
                };
            }
        }
        for i in 0..self.segments.len() {
            if !self.segments[i].moving {
                continue;
            }
            if !self.place_corner(i, 0, slack) || !self.place_corner(i, 1, slack) {
                return false;
            }
            let s = &mut self.segments[i];
            if dot(sub(s.to[1], s.to[0]), line_direction(&s.requested)) < 1.0f64 - 1e-06f64 {
                return false;
            }
            if s.held[0] && s.held[1] && motion.angle == 0.0f64 {
                let n: V = perp(line_direction(&s.was));
                let delta: V = mul(n, dot(n, motion.delta));
                for k in 0..2 {
                    s.anchors[k] = add(s.was[k], delta);
                }
            }
        }
        for i in 0..self.segments.len() {
            if self.segments[i].moving {
                continue;
            }
            if !self.place_branch(i, 0, slack) || !self.place_branch(i, 1, slack) {
                return false;
            }
            let s = &self.segments[i];
            if (s.followed[0] || s.followed[1]) && dist(s.to[0], s.to[1]) < 1.0f64 - 1e-06f64 {
                return false;
            }
        }
        true
    }

    /// Sort the openings along their walls and narrow each range to the
    /// stretch between the T joints around it. The sorted openings just
    /// before and after each T inherit its station, and two linear passes
    /// carry those limits along each wall.
    fn limit_openings(&mut self, cuts: &mut [OpeningRange]) {
        crt_sort(cuts, opening_order);
        for (i, c) in cuts.iter().enumerate() {
            let s = &mut self.segments[c.owner];
            if s.after_cut == 0 {
                s.first_cut = i;
            }
            s.after_cut = i + 1;
        }
        for i in 0..self.segments.len() {
            for j in 0..2 {
                let q: V = self.segments[i].was[j];
                self.find_contacts(i, q);
                for c in &self.hits {
                    let s = &self.segments[c.segment];
                    if c.end >= 0 || s.after_cut == 0 {
                        continue;
                    }
                    let offset: f64 = dot(sub(q, s.was[0]), line_direction(&s.was));
                    if offset <= 0.5f64 || offset >= dist(s.was[0], s.was[1]) - 0.5f64 {
                        continue;
                    }
                    let mut lo = s.first_cut;
                    let mut hi = s.after_cut;
                    while lo < hi {
                        let mid = lo + (hi - lo) / 2;
                        if cuts[mid].offset <= offset {
                            lo = mid + 1;
                        } else {
                            hi = mid;
                        }
                    }
                    if lo > s.first_cut {
                        cuts[lo - 1].last = fmin(cuts[lo - 1].last, offset);
                    }
                    if lo < s.after_cut {
                        cuts[lo].first = fmax(cuts[lo].first, offset);
                    }
                }
            }
        }
        for i in (1..cuts.len()).rev() {
            if cuts[i].owner == cuts[i - 1].owner {
                cuts[i - 1].last = fmin(cuts[i - 1].last, cuts[i].last);
            }
        }
        for i in 1..cuts.len() {
            if cuts[i - 1].owner == cuts[i].owner {
                cuts[i].first = fmax(cuts[i].first, cuts[i - 1].first);
            }
        }
    }
}

/// Check the entire set before applying any offsets. A rejected move leaves
/// the document untouched and can still draw the original walls.
fn opening_moves(edit: &WallEdit, openings: PlanRef<'_>) -> Option<Vec<(i32, f64)>> {
    let mut moves = Vec::new();
    for (i, opening) in openings.children().enumerate() {
        let Some(s) = edit.affected_host(opening.text(c"wallId").to_bytes()) else {
            continue;
        };
        let old = opening.num(c"offset");
        let pos = station(s, old);
        let r = opening.num(c"width") * 0.5;
        if pos < r - 0.01 || pos + r > dist(s.to[0], s.to[1]) + 0.01 {
            return None;
        }
        if (old - pos).abs() > 1e-8 {
            moves.push((i as i32, pos));
        }
    }
    Some(moves)
}

fn shift_stops(edit: &WallEdit, drawing: &mut PlanEdit<'_>) {
    let mut regions = drawing.field(c"wallRegions");
    for i in 0..regions.view().count() {
        let mut region = regions.at(i);
        let Some(s) = edit.affected_host(region.view().text(c"wallId").to_bytes()) else {
            continue;
        };
        for (key, limit) in [(c"s0", c"from"), (c"s1", c"to")] {
            if !region.view().flag(c"full") || region.view().has(limit) {
                region.set_number(key, station(s, region.view().num(key)));
            }
        }
    }
    let mut dims = drawing.field(c"dimensions");
    for i in 0..dims.view().count() {
        let mut anchors = dims.at(i).into_field(c"anchors");
        for j in 0..anchors.view().count() {
            let mut anchor = anchors.at(j);
            if anchor.view().is(c"k", c"wpt") {
                if let Some(s) = edit.affected_host(anchor.view().text(c"w").to_bytes()) {
                    anchor.set_number(c"s", station(s, anchor.view().num(c"s")));
                }
            }
        }
    }
}

fn merge_ends(edit: &mut WallEdit, drawing: &mut PlanEdit<'_>, paste: bool) {
    if !edit.merge
        || !drawing
            .view()
            .settings()
            .option(c"autoMergeCollinearWalls", true)
    {
        return;
    }
    for i in 0..edit.segments.len() {
        let s = &edit.segments[i];
        let Some(mut wall) = s.row else { continue };
        if !s.moving || drawing.view().field(c"walls").at(wall).has(c"curve") {
            continue;
        }
        for end in 0..2 {
            let s = &edit.segments[i];
            let to = s.to[end];
            if !paste && dist(s.was[end], to) < 0.001 {
                continue;
            }
            edit.find_contacts(i, to);
            for c in &edit.hits {
                let o = &edit.segments[c.segment];
                let Some(other) = o.row else { continue };
                if affected(o) || c.end < 0 {
                    continue;
                }
                if let Some(kept) = join_wall_rows(drawing, wall, other) {
                    wall = kept;
                    for segment in &mut edit.segments {
                        segment.row = segment
                            .row
                            .filter(|&r| r != other)
                            .map(|r| r - i32::from(r > other));
                    }
                    break;
                }
            }
        }
    }
}

/// A partition can slide along a wall split at its joint. A rectangular
/// finish should stay in place when the underlying wall changes. Only
/// follow an unambiguous straight continuation of the same thickness.
fn next_segment<'a>(
    walls: PlanRef<'a>,
    wall: PlanRef<'_>,
    end: bool,
) -> Option<(PlanRef<'a>, bool)> {
    let joint = wall.point(if end { c"b" } else { c"a" });
    let u = mul(unit(wall.direction()), if end { 1. } else { -1. });
    let mut result = None;
    for other in walls.children() {
        if wall.same_node(other)
            || other.has(c"curve")
            || !other.is(c"levelId", wall.text(c"levelId"))
            || (other.num(c"thickness") - wall.num(c"thickness")).abs() > 0.01
            || !is_region_wall(other)
        {
            continue;
        }
        let first = dist(other.point(c"a"), joint) < 0.5;
        if !first && dist(other.point(c"b"), joint) >= 0.5 {
            continue;
        }
        let dir = sub(other.point(if first { c"b" } else { c"a" }), joint);
        if length(dir) < 0.01 || dot(u, unit(dir)) <= 0.99999 {
            continue;
        }
        if result.is_some() {
            return None;
        }
        result = Some((other, first));
    }
    result
}

fn matching_rectangle(
    drawing: PlanRef<'_>,
    region: PlanRef<'_>,
    wall: PlanRef<'_>,
    side: &CStr,
    a: f64,
    b: f64,
) -> Option<i32> {
    let layer = |item| {
        assigned_layer(drawing, c"wallRegions", item, Some(c"wall-regions"))
            .unwrap_or(c"wall-regions")
    };
    // A face override is local to this drawing. It has no library fallback.
    let surfaces = SurfaceLookup {
        plan: drawing,
        library: PlanRef::empty(),
        loaded: PlanRef::empty(),
    };
    let paint = |item| surfaces.override_for(item, c"face");
    let material = paint(region);
    let name = layer(region);
    for (index, other) in drawing.field(c"wallRegions").children().enumerate() {
        if other.same_node(region)
            || !other.is(c"wallId", wall.id())
            || other.flag(c"full")
            || !other.is(c"side", side)
            || other.num(c"s0") > b + 0.01
            || other.num(c"s1") < a - 0.01
            || other.num(c"s1") - other.num(c"s0") < 0.01
            || (other.num(c"y0") - region.num(c"y0")).abs() > 0.01
            || (other.num(c"y1") - region.num(c"y1")).abs() > 0.01
        {
            continue;
        }
        if material == paint(other) && name == layer(other) {
            return Some(index as i32);
        }
    }
    None
}

fn duplicate_region(drawing: &mut PlanEdit<'_>, source: i32) -> Option<i32> {
    let regions = drawing.view().field(c"wallRegions");
    let index = regions.count();
    let old = regions.at(source);
    let mut copy = old.duplicate()?;
    let from = old.id().to_owned();
    let layer = assigned_layer(drawing.view(), c"wallRegions", old, None).map(CStr::to_owned);
    let id = entity_name(b'w');
    copy.edit().set_text(c"id", &id);
    if !drawing.field(c"wallRegions").append_owned(copy) {
        return None;
    }
    if let Some(name) = layer {
        set_row_layer(drawing, c"wallRegions", index, Some(&name));
    }
    copy_paint(drawing.field(c"materials"), &from, &id);
    Some(index)
}

fn pass_rectangle(drawing: &mut PlanEdit<'_>, wall: i32, row: i32, end: bool) -> Option<i32> {
    let walls = drawing.view().field(c"walls");
    let regions = drawing.view().field(c"wallRegions");
    let r = regions.at(row);
    let w = walls.at(wall);
    let lo = r.num(c"s0");
    let hi = r.num(c"s1");
    let len = length(w.direction());
    if hi - lo < 0.01 || if end { hi <= len + 0.01 } else { lo >= -0.01 } {
        return None;
    }
    let (next, forward) = next_segment(walls, w, end)?;
    let (mut a, mut b) = if end {
        ((lo - len).max(0.), hi - len)
    } else {
        ((-hi).max(0.), -lo)
    };
    if !forward {
        let l = length(next.direction());
        (a, b) = (l - b, l - a);
    }
    a = round(a * 1000.) / 1000.;
    b = round(b * 1000.) / 1000.;
    let left = r.is(c"side", c"left") == (forward == end);
    let side = if left { c"left" } else { c"right" };
    let whole = if end { lo >= len - 0.01 } else { hi <= 0.01 };
    let host = next.id().to_owned();
    let target = if let Some(i) = matching_rectangle(drawing.view(), r, next, side, a, b) {
        a = a.min(regions.at(i).num(c"s0"));
        b = b.max(regions.at(i).num(c"s1"));
        i
    } else if whole {
        row
    } else {
        duplicate_region(drawing, row)?
    };
    let mut regions = drawing.field(c"wallRegions");
    if target != row {
        let mut original = regions.at(row);
        if whole {
            original.set_number(c"s1", lo);
        } else if end {
            original.set_number(c"s1", len);
        } else {
            original.set_number(c"s0", 0.);
        }
    }
    let mut target_row = regions.at(target);
    target_row.set_text(c"wallId", &host);
    target_row.set_text(c"side", side);
    target_row.set_number(c"s0", a);
    target_row.set_number(c"s1", b);
    Some(target)
}

fn carry_rectangles(edit: &WallEdit, drawing: &mut PlanEdit<'_>) {
    const LIMIT: usize = 1000;
    let mut queue = Vec::new();
    let n = drawing.view().field(c"wallRegions").count() as usize;
    let mut i = 0;
    // Transfers only append rows. Process original regions before following
    // overflow into further segments and bound work on cyclic input.
    while i < n + queue.len() && queue.len() < LIMIT {
        let fresh = i < n;
        let row = if fresh { i as i32 } else { queue[i - n] };
        i += 1;
        let region = drawing.view().field(c"wallRegions").at(row);
        if region.flag(c"full") {
            continue;
        }
        let Some(segment) = edit.host(region.text(c"wallId").to_bytes()) else {
            continue;
        };
        let s = &edit.segments[segment];
        let Some(wall) = s.row else { continue };
        if (fresh && !affected(s)) || drawing.view().field(c"walls").at(wall).has(c"curve") {
            continue;
        }
        for end in [false, true] {
            if queue.len() >= LIMIT {
                break;
            }
            if let Some(next) = pass_rectangle(drawing, wall, row, end) {
                queue.push(next);
                if next == row {
                    break;
                }
            }
        }
    }
}

/// The wall sides around a room, sorted, with the tag that names it.
struct RoomBoundary {
    sides: Vec<i32>,
    tag: Option<i32>,
}

/// Shorter boundaries first, then the byte order `memcmp` gave the sides.
fn boundary_order(a: &RoomBoundary, b: &RoomBoundary) -> Ordering {
    fn bytes(sides: &[i32]) -> impl Iterator<Item = u8> + '_ {
        sides.iter().flat_map(|side| side.to_ne_bytes())
    }
    a.sides
        .len()
        .cmp(&b.sides.len())
        .then_with(|| bytes(&a.sides).cmp(bytes(&b.sides)))
}

/// Resolve the opaque identities from one detection pass while the exact
/// source lists are still live. The saved boundaries contain only indices.
struct RoomRows {
    walls: std::collections::HashMap<*mut Json, usize>,
    tags: std::collections::HashMap<*mut Json, i32>,
}

impl RoomRows {
    fn new(drawing: PlanRef<'_>) -> Self {
        Self {
            walls: drawing
                .field(c"walls")
                .children()
                .enumerate()
                .map(|(i, w)| (w.as_ptr().cast_mut(), i))
                .collect(),
            tags: drawing
                .field(c"roomTags")
                .children()
                .enumerate()
                .map(|(i, tag)| (tag.as_ptr().cast_mut(), i as i32))
                .collect(),
        }
    }

    fn boundary(
        &self,
        edit: &WallEdit,
        faces: &DetectedFaces,
        index: usize,
        prior: bool,
    ) -> Option<RoomBoundary> {
        let room = faces.rooms().get(index)?;
        let tag = self.tags.get(&room.tag).copied();
        if prior && (tag.is_none() || (edit.selection && selected(room.tag))) {
            return None;
        }
        let edges = faces.boundary(index);
        let mut sides = Vec::with_capacity(edges.len());
        let mut changed = false;
        let mut all_moving = true;
        for &edge in edges {
            let wall = faces.edges().get(usize::try_from(edge).ok()? / 2)?.wall;
            let i = *self.walls.get(&wall)?;
            let s = edit.segments.get(i)?;
            if edit.host(&s.id) != Some(i) {
                return None;
            }
            changed |= affected(s);
            all_moving &= s.moving;
            sides.push((i as i32).checked_mul(2)? + (edge & 1));
        }
        if !changed || (edit.selection && all_moving) {
            return None;
        }
        sides.sort_unstable();
        Some(RoomBoundary { sides, tag })
    }
}

/// Save only floors where a wall will cross a tag. Opening, wall and finish
/// edits leave the order of tags and floors intact until this pass completes.
fn affected_rooms(edit: &WallEdit, drawing: PlanRef<'_>) -> Vec<(i32, Vec<RoomBoundary>)> {
    let tags = drawing.field(c"roomTags");
    let mut changes = Vec::new();
    if tags.count() == 0 {
        return changes;
    }
    let mut rows = None;
    for (i, level) in drawing.field(c"levels").children().enumerate() {
        let crossed = edit.segments.iter().any(|s| {
            if !affected(s) || s.level != level.id().to_bytes() {
                return false;
            }
            let swept = [s.was[0], s.was[1], s.to[1], s.to[0]];
            tags.children().any(|tag| {
                if !tag.is(c"levelId", level.id()) {
                    return false;
                }
                let q = tag.point(c"at");
                contains(&swept, q) || dist(q, closest(q, s.to[0], s.to[1])) < 0.01
            })
        });
        if !crossed {
            continue;
        }
        let before = DetectedFaces::new(drawing, level.id());
        if before.limited() {
            continue;
        }
        let rows = rows.get_or_insert_with(|| RoomRows::new(drawing));
        let mut items: Vec<_> = (0..before.rooms().len())
            .filter_map(|k| rows.boundary(edit, &before, k, true))
            .collect();
        if !items.is_empty() {
            crt_sort(&mut items, boundary_order);
            changes.push((i as i32, items));
        }
    }
    changes
}

fn carry_room_tags(
    edit: &WallEdit,
    drawing: &mut PlanEdit<'_>,
    changes: Vec<(i32, Vec<RoomBoundary>)>,
) {
    if changes.is_empty() {
        return;
    }
    let rows = RoomRows::new(drawing.view());
    for (i, items) in changes {
        let level = drawing.view().field(c"levels").at(i);
        let after = DetectedFaces::new(drawing.view(), level.id());
        if after.limited() {
            continue;
        }
        for (k, room) in after.rooms().iter().enumerate() {
            let Some(boundary) = rows.boundary(edit, &after, k, false) else {
                continue;
            };
            let Some(index) = crt_search(&items, |item| boundary_order(&boundary, item)) else {
                continue;
            };
            if let Some(row) = items[index].tag {
                if Some(row) != boundary.tag && after.room_at(room.label) == Some(k) {
                    drawing
                        .field(c"roomTags")
                        .at(row)
                        .set_point(c"at", room.label);
                }
            }
        }
    }
}

fn apply_wall_changes(
    edit: &mut WallEdit,
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    moves: &[(i32, f64)],
) {
    let rooms = affected_rooms(edit, drawing.view());
    let mut openings = drawing.field(c"openings");
    for &(row, offset) in moves {
        openings.at(row).set_number(c"offset", offset);
    }
    shift_stops(edit, &mut drawing);
    for s in &edit.segments {
        if !affected(s) {
            continue;
        }
        let Some(i) = s.row else { continue };
        if s.moving && !edit.stretch {
            if edit.motion.reflect {
                let id = drawing.view().field(c"walls").at(i).id().to_owned();
                reflect_wall_finishes(drawing.reborrow(), &id);
            }
            let input = ItemTransform::resolve(
                library,
                drawing.view(),
                drawing.view().field(c"walls").at(i),
            );
            input.apply(drawing.field(c"walls").at(i), edit.motion);
        }
        let mut wall = drawing.field(c"walls").into_at(i);
        for (j, end) in [c"a", c"b"].into_iter().enumerate() {
            if dist(wall.view().point(end), s.to[j]) > 1e-8 {
                wall.set_point(end, s.to[j]);
            }
        }
        let curve = wall.view().field(c"curve");
        if !curve.is_null() {
            let c = v(curve.num(c"cx"), curve.num(c"cy"));
            if s.to
                .iter()
                .any(|&point| (dist(c, point) - curve.num(c"r")).abs() > 0.02)
            {
                wall.unset(c"curve");
            }
        }
    }
    carry_room_tags(edit, &mut drawing, rooms);
    carry_rectangles(edit, &mut drawing);
    merge_ends(edit, &mut drawing, false);
}

/// Copy what the edit needs from every wall, then build the search index.
fn index_walls(e: &mut WallEdit, walls: PlanRef<'_>) {
    e.segments = walls
        .children()
        .enumerate()
        .map(|(i, wall)| SegmentEdit {
            row: Some(i as i32),
            id: wall.id().to_bytes().to_vec(),
            level: wall.text(c"levelId").to_bytes().to_vec(),
            curved: wall.has(c"curve"),
            was: [wall.point(c"a"), wall.point(c"b")],
            ..Default::default()
        })
        .collect();
    e.build();
}

pub(crate) fn fit_wall_opening(
    wall: PlanRef<'_>,
    mut opening: PlanEdit<'_>,
    first: f64,
    last: f64,
) -> bool {
    let item = opening.view();
    let margin = (wall.num(c"thickness") * 0.5 + 1.).min((last - first) * 0.25);
    let width = item.num(c"width").min(last - first - 2. * margin);
    if width <= 0.01 {
        return false;
    }
    let center = clamp(
        item.num(c"offset"),
        first + margin + width * 0.5,
        last - margin - width * 0.5,
    );
    let top = (round(wall_height_at(wall, first) * 1000.) / 1000.)
        .min(wall_height_at(wall, center + width * 0.5));
    if top < 1. {
        return false;
    }
    let sill = clamp(item.num(c"sill"), 0., top - 1.);
    let height = clamp(item.num(c"height"), 1., top - sill);
    if item.has(c"mulled")
        && (width < item.num(c"width") - 0.001
            || height < item.num(c"height") - 0.001
            || sill < item.num(c"sill") - 0.001)
    {
        return false;
    }
    for (key, value) in [
        (c"offset", center),
        (c"width", width),
        (c"sill", sill),
        (c"height", height),
    ] {
        if (opening.view().num(key) - value).abs() > 1e-7 {
            opening.set_number(key, value);
        }
    }
    true
}

/// # Safety
/// The wall must be readable and the separate opening exclusively
/// writable. No drawing callbacks run during the adjustment.
#[no_mangle]
pub unsafe extern "C" fn clamp_opening(w: *mut Json, o: *mut Json, first: f64, last: f64) -> bool {
    unsafe { fit_wall_opening(PlanRef::from_raw(w), PlanEdit::from_raw(o), first, last) }
}

/// Pass displacement through neighboring openings without changing their
/// order or nominal widths. All cuts in this run use the same wall and limits.
fn space_openings(wall: PlanRef<'_>, openings: &mut PlanEdit<'_>, cuts: &[OpeningRange]) {
    let [head, _, ..] = cuts else { return };
    let (first, last) = (head.first, head.last);
    let run: Vec<_> = cuts
        .iter()
        .map(|cut| {
            let opening = openings.view().at(cut.row);
            Spaced {
                width: opening.num(c"width"),
                saved: opening.num(c"offset"),
                wanted: cut.offset,
            }
        })
        .collect();
    let moved = spaced_centers(first, last, wall.num(c"thickness"), &run);
    for (cut, center) in cuts.iter().zip(moved).rev() {
        if let Some(center) = center {
            let mut opening = openings.at(cut.row);
            opening.set_number(c"offset", center);
            fit_wall_opening(wall, opening, first, last);
        }
    }
}

pub(crate) fn refit_wall_openings(mut drawing: PlanEdit<'_>) {
    let (mut openings, walls) = drawing.field_with(c"openings", c"walls");
    if openings.view().count() == 0 {
        return;
    }
    if walls.count() == 0 {
        openings.retain_indices([]);
        return;
    }
    let mut edit = WallEdit::default();
    index_walls(&mut edit, walls);
    let mut cuts = Vec::with_capacity(openings.view().count() as usize);
    openings.retain_rows(|opening| {
        let Some(owner) = edit.host(opening.text(c"wallId").to_bytes()) else {
            return false;
        };
        let [a, b] = edit.segments[owner].was;
        cuts.push(OpeningRange {
            row: cuts.len() as i32,
            owner,
            offset: opening.num(c"offset"),
            first: 0.,
            last: dist(a, b),
        });
        true
    });
    // Preserve the original reverse traversal for equal offsets. Row numbers
    // refer to the compacted list, which stays in document order.
    cuts.reverse();
    edit.limit_openings(&mut cuts);
    for cut in &cuts {
        fit_wall_opening(
            walls.at(cut.owner as i32),
            openings.at(cut.row),
            cut.first,
            cut.last,
        );
    }
    for run in cuts.chunk_by(|a, b| a.owner == b.owner && a.first == b.first) {
        space_openings(walls.at(run[0].owner as i32), &mut openings, run);
    }
}

/// # Safety
/// The caller must provide exclusive access to the drawing during the refit.
#[no_mangle]
pub unsafe extern "C" fn refit_openings(p: *mut Json) {
    refit_wall_openings(unsafe { PlanEdit::from_raw(p) });
}

/// The identities supplied by a selection or the C API are lookup keys
/// only. Resolve them to rows in this drawing before reading any geometry.
pub(crate) enum WallGroup {
    One(*mut Json),
    Selected,
    Many(Vec<*mut Json>),
}

impl WallGroup {
    fn rows(self, walls: PlanRef<'_>) -> Vec<i32> {
        let selection = matches!(self, Self::Selected);
        let keys: std::collections::HashSet<_> = match self {
            Self::One(key) => return walls.child_index(key).into_iter().collect(),
            Self::Selected => (0..selection_count()).map(|i| selected_at(i)).collect(),
            Self::Many(keys) => keys.into_iter().collect(),
        };
        if keys.is_empty() {
            return Vec::new();
        }
        walls
            .children()
            .enumerate()
            .filter_map(|(i, wall)| {
                (keys.contains(&wall.as_ptr().cast_mut())
                    && !wall.is_null()
                    && (!selection || wall.has(c"a") && wall.has(c"thickness") && !wall.has(c"n")))
                .then_some(i as i32)
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum WallMotion {
    Transform(Transform),
    Stretch { ends: [V; 2], merge: bool },
    Paste,
}

/// A failed joint or opening check previews the original moving walls.
/// This result is private and consumed within a single drawing borrow.
struct WallTrial {
    edit: WallEdit,
    offsets: Option<Vec<(i32, f64)>>,
}

#[derive(Clone, Copy)]
pub(crate) struct WallGhost {
    pub(crate) ends: [V; 2],
    pub(crate) moving: bool,
    pub(crate) thickness: f64,
    pub(crate) original: [V; 2],
}

impl WallTrial {
    fn ghosts<'a>(&'a self, drawing: PlanRef<'a>) -> impl Iterator<Item = (i32, WallGhost)> + 'a {
        let valid = self.offsets.is_some();
        self.edit.segments.iter().filter_map(move |s| {
            if !(if valid { affected(s) } else { s.moving }) {
                return None;
            }
            let row = s.row?;
            Some((
                row,
                WallGhost {
                    ends: if valid { s.to } else { s.was },
                    moving: s.moving,
                    thickness: drawing.field(c"walls").at(row).num(c"thickness"),
                    original: s.was,
                },
            ))
        })
    }
}

impl WallMotion {
    fn prepare(self, drawing: PlanRef<'_>, group: WallGroup) -> Option<WallTrial> {
        let walls = drawing.field(c"walls");
        let selection = matches!(group, WallGroup::Selected);
        let rows = group.rows(walls);
        if rows.is_empty() {
            return None;
        }
        let (motion, ends, merge) = match self {
            Self::Transform(t) => (t, None, true),
            Self::Stretch { ends, merge } => {
                if !(dist(ends[0], ends[1]) >= 1.) {
                    return None;
                }
                (Transform::default(), Some(ends), merge)
            }
            Self::Paste => (Transform::default(), None, true),
        };
        let mut edit = WallEdit {
            motion,
            selection,
            stretch: ends.is_some(),
            merge,
            ..Default::default()
        };
        index_walls(&mut edit, walls);
        let (ok, moving) = edit.request(&rows, ends);
        if !ok || moving == 0 {
            return None;
        }
        let offsets = if matches!(self, Self::Paste) {
            Some(Vec::new())
        } else if edit.resolve_joints(false) || edit.resolve_joints(true) {
            opening_moves(&edit, drawing.field(c"openings"))
        } else {
            None
        };
        Some(WallTrial { edit, offsets })
    }

    pub(crate) fn preview(self, drawing: PlanRef<'_>, group: WallGroup) -> Vec<WallGhost> {
        let Some(trial) = self.prepare(drawing, group) else {
            return Vec::new();
        };
        trial.ghosts(drawing).map(|(_, ghost)| ghost).collect()
    }

    pub(crate) fn apply(
        self,
        mut drawing: PlanEdit<'_>,
        library: PlanRef<'_>,
        group: WallGroup,
    ) -> bool {
        let Some(WallTrial {
            mut edit,
            offsets: Some(moves),
        }) = self.prepare(drawing.view(), group)
        else {
            return false;
        };
        if matches!(self, Self::Paste) {
            merge_ends(&mut edit, &mut drawing, true);
        } else {
            apply_wall_changes(&mut edit, drawing, library, &moves);
        }
        true
    }
}

pub(crate) fn reposition_wall(
    drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    key: *mut Json,
    a: V,
    b: V,
) -> bool {
    let wall = drawing.view().field(c"walls").resolve_child(key);
    if wall.is_null() || dist(a, b) < 1. {
        return false;
    }
    let delta = sub(a, wall.point(c"a"));
    let motion = if dist(sub(b, wall.point(c"b")), delta) < 1e-7 {
        WallMotion::Transform(Transform {
            delta,
            ..Default::default()
        })
    } else {
        WallMotion::Stretch {
            ends: [a, b],
            merge: true,
        }
    };
    motion.apply(drawing, library, WallGroup::One(key))
}

struct PreviewCall {
    row: i32,
    identity: *mut Json,
    stamp: u64,
    ghost: WallGhost,
}

impl PreviewCall {
    fn collect(
        drawing: PlanRef<'_>,
        motion: WallMotion,
        group: WallGroup,
    ) -> Option<(bool, Vec<Self>)> {
        let trial = motion.prepare(drawing, group)?;
        let walls = drawing.field(c"walls");
        let calls = trial
            .ghosts(drawing)
            .map(|(row, ghost)| {
                let wall = walls.at(row);
                Self {
                    row,
                    identity: wall.as_ptr().cast_mut(),
                    stamp: wall.stamp(0),
                    ghost,
                }
            })
            .collect();
        Some((trial.offsets.is_some(), calls))
    }

    fn resolve(&self, drawing: PlanRef<'_>) -> Option<*mut Json> {
        let wall = drawing.field(c"walls").at(self.row);
        let key = wall.as_ptr().cast_mut();
        (key == self.identity && !key.is_null() && wall.stamp(0) == self.stamp).then_some(key)
    }
}

/// # Safety
/// Lend the plan exclusively for updates. For previews supply a valid callback
/// and context and keep detached roots live. The active document can change
/// during a callback, so check its identity before touching the plan again.
unsafe fn native_wall_motion(
    p: *mut Json,
    motion: WallMotion,
    group: WallGroup,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    if !on_editor_thread() || p.is_null() {
        return false;
    }
    let Some(callback) = preview else {
        // SAFETY: this branch never calls out and the editor owns the library.
        return unsafe {
            motion.apply(
                PlanEdit::from_raw(p),
                PlanRef::from_raw(scene_library().data),
                group,
            )
        };
    };
    let active = if p == plan() {
        let Some(mark) = DrawingMark::capture() else {
            return false;
        };
        Some(mark)
    } else {
        None
    };
    // SAFETY: all borrows end before dispatch. Only owned records survive.
    let Some((valid, calls)) = PreviewCall::collect(unsafe { PlanRef::from_raw(p) }, motion, group)
    else {
        return false;
    };
    for call in calls {
        // SAFETY: the root is pinned or it passed the previous generation check.
        let Some(wall) = call.resolve(unsafe { PlanRef::from_raw(p) }) else {
            return false;
        };
        let [a, b] = call.ghost.ends;
        // SAFETY: this is a live wall and the context belongs to the caller.
        unsafe { callback(ctx, wall, a, b, call.ghost.moving) };
        if active.is_some_and(|mark| !mark.current()) {
            return false;
        }
    }
    valid
}

/// # Safety
/// On the editor thread supply a writable plan or a preview callback and
/// context. Detached roots must outlive dispatch. A nonempty array must
/// contain the stated number of readable pointer slots until dispatch starts.
#[no_mangle]
pub unsafe extern "C" fn transform_walls(
    p: *mut Json,
    items: *mut *mut Json,
    count: i32,
    t: Transform,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    if !on_editor_thread() || items.is_null() || count <= 0 {
        return false;
    }
    // SAFETY: snapshot the caller's slots before any reentrant callback.
    let keys = unsafe { core::slice::from_raw_parts(items, count as usize) }.to_vec();
    unsafe {
        native_wall_motion(
            p,
            WallMotion::Transform(t),
            WallGroup::Many(keys),
            preview,
            ctx,
        )
    }
}

/// # Safety
/// Supply an editable drawing or a live preview callback and context on
/// the editor thread. A detached plan must outlive all callbacks.
#[no_mangle]
pub unsafe extern "C" fn stretch_wall(
    p: *mut Json,
    w: *mut Json,
    a: V,
    b: V,
    merge: bool,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    let motion = WallMotion::Stretch {
        ends: [a, b],
        merge,
    };
    unsafe { native_wall_motion(p, motion, WallGroup::One(w), preview, ctx) }
}

/// # Safety
/// Lend the plan exclusively for the edit. The wall is an identity only.
#[no_mangle]
pub unsafe extern "C" fn move_wall(p: *mut Json, w: *mut Json, a: V, b: V) -> bool {
    on_editor_thread()
        && !p.is_null()
        && unsafe {
            reposition_wall(
                PlanEdit::from_raw(p),
                PlanRef::from_raw(scene_library().data),
                w,
                a,
                b,
            )
        }
}

/// # Safety
/// Lend the active drawing for editing on its owner thread, or supply a
/// valid callback and context for the duration of a read-only preview.
#[no_mangle]
pub unsafe extern "C" fn shift_walls(
    t: Transform,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    unsafe {
        native_wall_motion(
            plan(),
            WallMotion::Transform(t),
            WallGroup::Selected,
            preview,
            ctx,
        )
    }
}

/// # Safety
/// Lend the active drawing exclusively after a paste.
#[no_mangle]
pub unsafe extern "C" fn merge_pasted_walls() {
    unsafe {
        native_wall_motion(
            plan(),
            WallMotion::Paste,
            WallGroup::Selected,
            None,
            null_mut(),
        )
    };
}

fn end_limit(wall: PlanRef<'_>, zoom: f64) -> f64 {
    (wall.num(c"thickness") * 0.5)
        .max(1.)
        .max(4. / zoom.max(0.01))
}

const JOINT_SINE: f64 = 0.00872654;

#[derive(Default)]
struct Slide {
    axis: V,
    lo: f64,
    hi: f64,
    found: bool,
    held: bool,
}

impl Slide {
    fn guide(&mut self, from: V, a: V, b: V, margin: f64) {
        let u = unit(sub(b, a));
        if !self.found {
            self.axis = u;
            self.lo = f64::NEG_INFINITY;
            self.hi = f64::INFINITY;
            self.found = true;
        }
        if cross(u, self.axis).abs() > JOINT_SINE {
            self.held = true;
        }
        let x = dot(sub(a, from), self.axis);
        let y = dot(sub(b, from), self.axis);
        self.lo = self.lo.max(x.min(y) + margin);
        self.hi = self.hi.min(x.max(y) - margin);
    }
}

pub(crate) fn wall_target(
    walls: PlanRef<'_>,
    wall: PlanRef<'_>,
    end: bool,
    mut target: V,
    ctrl: bool,
    zoom: f64,
) -> V {
    let from = wall.point(if end { c"b" } else { c"a" });
    let pivot = wall.point(if end { c"a" } else { c"b" });
    let level = wall.text(c"levelId");
    let mut slide = Slide::default();
    let mut connected = false;
    for other in walls.children() {
        if other.same_node(wall) || !other.is(c"levelId", level) {
            continue;
        }
        let a = other.point(c"a");
        let b = other.point(c"b");
        if dist(closest(from, a, b), from) > 0.5 {
            continue;
        }
        connected = true;
        let at_a = dist(a, from) < 0.5;
        if !at_a && dist(b, from) >= 0.5 {
            slide.guide(from, a, b, end_limit(other, zoom));
            continue;
        }
        let ray = if at_a { b } else { a };
        let u = unit(sub(ray, from));
        // A straight pair constrains a branch at a tee. Two collinear
        // walls on their own still share a freely movable endpoint.
        let neighbors = || {
            walls.children().filter_map(|item| {
                if item.same_node(other) || !item.is(c"levelId", level) {
                    return None;
                }
                let x = item.point(c"a");
                let y = item.point(c"b");
                let tip = if dist(from, x) < 0.5 {
                    y
                } else if dist(from, y) < 0.5 {
                    x
                } else {
                    return None;
                };
                Some((item, tip, unit(sub(tip, from))))
            })
        };
        if !neighbors().any(|(_, _, d)| cross(u, d).abs() >= JOINT_SINE) {
            continue;
        }
        for (item, tip, d) in neighbors() {
            if cross(u, d).abs() < JOINT_SINE && dot(u, d) < 0. {
                slide.guide(
                    from,
                    ray,
                    tip,
                    end_limit(item, zoom).max(end_limit(other, zoom)),
                );
            }
        }
    }
    if slide.held
        || slide.lo > slide.hi
        || (!ctrl && connected && dist(target, from) < wall.num(c"thickness").max(1.))
    {
        return from;
    }
    if slide.found {
        let d = sub(target, pivot);
        let den = cross(d, slide.axis);
        if !ctrl && den.abs() > 1e-6 && cross(sub(pivot, from), slide.axis).abs() > 0.01 {
            target = add(pivot, mul(d, cross(sub(from, pivot), slide.axis) / den));
        }
        let along = clamp(dot(sub(target, from), slide.axis), slide.lo, slide.hi);
        target = add(from, mul(slide.axis, along));
    }
    if dist(target, pivot) < end_limit(wall, zoom) {
        from
    } else {
        precise_point(target)
    }
}

pub(crate) struct WallSnap {
    threshold: f64,
    grid: f64,
    angle: Option<RotationSnap>,
    ctrl: bool,
}

impl WallSnap {
    pub(crate) fn new(
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
        zoom: f64,
        ctrl: bool,
        shift: bool,
    ) -> Self {
        let threshold = if !ctrl && prefs.option(c"objectSnaps", true) {
            clamp(prefs.number(c"snapRadius", 12.), 1., 80.) / zoom.max(0.01)
        } else {
            0.
        };
        let grid = if prefs.option(c"gridSnaps", true) {
            let default = if plan_units(drawing) >= MM {
                10. / 25.4
            } else {
                1.
            };
            clamp(prefs.number(c"grid", default), 0.001, 12000.)
        } else {
            0.0625
        };
        let angle = prefs
            .option(c"angleSnaps", true)
            .then(|| RotationSnap::new(prefs, ctrl, shift));
        Self {
            threshold,
            grid,
            angle,
            ctrl,
        }
    }

    pub(crate) fn delta(&self, wall: PlanRef<'_>, raw: V, alt: bool) -> V {
        let mut n = perp(unit(wall.direction()));
        let magnitude = if alt { length(raw) } else { dot(n, raw).abs() };
        if magnitude < self.threshold {
            return V::default();
        }
        let snapped = |distance| round(distance / self.grid) * self.grid;
        if alt {
            if self.ctrl {
                return raw;
            }
            if let Some(rotation) = self.angle {
                let angle = rotation.angle(atan2(raw.y, raw.x));
                return precise_point(rotate(v(snapped(magnitude), 0.), angle));
            }
            if cross(n, raw).abs() > dot(n, raw).abs() {
                n = perp(n);
            }
        }
        let amount = dot(n, raw);
        mul(n, if self.ctrl { amount } else { snapped(amount) })
    }
}

pub(crate) fn wall_rotation(wall: PlanRef<'_>, start: V, end: V, snap: RotationSnap) -> Transform {
    let center = mul(add(wall.point(c"a"), wall.point(c"b")), 0.5);
    let a = sub(start, center);
    let b = sub(end, center);
    let dir = wall.direction();
    let angle = if length(a) < 0.001 || length(b) < 0.001 {
        0.
    } else {
        let now = atan2(dir.y, dir.x);
        remainder(
            snap.angle(now + atan2(cross(a, b), dot(a, b))) - now,
            std::f64::consts::TAU,
        )
    };
    Transform {
        center,
        angle,
        ..Default::default()
    }
}

pub(crate) fn wall_corner<'a>(
    drawing: PlanRef<'a>,
    library: PlanRef<'_>,
    floor: i32,
    hit: *mut Json,
    pos: V,
    zoom: f64,
) -> Option<(PlanRef<'a>, i32)> {
    let walls = drawing.field(c"walls");
    let wall = walls.resolve_child(hit);
    let a = wall.point(c"a");
    let b = wall.point(c"b");
    let zoom = zoom.max(0.01);
    if !wall.has(c"thickness")
        || !wall.has(c"a")
        || !walls.find_id(wall.id()).same_node(wall)
        || group_locked(library, drawing, c"walls", wall)
        || dist(closest(pos, a, b), pos) > wall.num(c"thickness") * 0.5 + 1. / zoom
    {
        return None;
    }
    let level = drawing.field(c"levels").at(floor).id();
    let mut best = 8. / zoom;
    let mut result = None;
    for other in walls.children() {
        if !other.is(c"levelId", level)
            || other.has(c"curve")
            || group_locked(library, drawing, c"walls", other)
            || !item_visible(drawing, c"walls", other, c"walls", false)
        {
            continue;
        }
        for (grip, endpoint) in [(1, c"a"), (2, c"b")] {
            let q = other.point(endpoint);
            let d = dist(q, pos);
            if d > best
                || dist(q, closest(q, a, b)) > 0.5
                || (d == best && result.is_some() && !other.same_node(wall))
            {
                continue;
            }
            result = Some((other, grip));
            best = d;
        }
    }
    result
}

pub(crate) fn wall_drag_motion(wall: PlanRef<'_>, handle: i32, start: V, end: V) -> WallMotion {
    match handle {
        1 => WallMotion::Stretch {
            ends: [end, wall.point(c"b")],
            merge: true,
        },
        2 => WallMotion::Stretch {
            ends: [wall.point(c"a"), end],
            merge: true,
        },
        _ => WallMotion::Transform(Transform {
            delta: sub(end, start),
            ..Default::default()
        }),
    }
}

/// # Safety
/// The wall and active drawing must remain readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn wall_joint_target(w: *mut Json, end: i32, target: V, ctrl: bool) -> V {
    if !on_editor_thread() || w.is_null() {
        return target;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    wall_target(
        drawing.field(c"walls"),
        unsafe { PlanRef::from_raw(w) },
        end != 0,
        target,
        ctrl,
        tool_zoom(),
    )
}

/// # Safety
/// The wall, drawing and preferences must remain readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn wall_move_delta(
    w: *mut Json,
    raw: V,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> V {
    if !on_editor_thread() || w.is_null() {
        return V::default();
    }
    // SAFETY: these editor borrows end before returning the displacement.
    let (drawing, prefs, wall) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(w),
        )
    };
    WallSnap::new(drawing, prefs, tool_zoom(), ctrl, shift).delta(wall, raw, alt)
}

/// # Safety
/// The wall and preferences must remain readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn wall_grip_angle(
    w: *mut Json,
    start: V,
    end: V,
    ctrl: bool,
    shift: bool,
) -> f64 {
    if !on_editor_thread() || w.is_null() {
        return 0.;
    }
    let (prefs, wall) = unsafe { (PlanRef::from_raw(app().prefs.get()), PlanRef::from_raw(w)) };
    wall_rotation(wall, start, end, RotationSnap::new(prefs, ctrl, shift)).angle
}

/// # Safety
/// Supply a writable pointer slot separate from the plan. The initial
/// contents are an identity only. The result belongs to the active plan.
#[no_mangle]
pub unsafe extern "C" fn near_corner(hit: *mut *mut Json, pos: V) -> i32 {
    if !on_editor_thread() || hit.is_null() {
        return 0;
    }
    // SAFETY: the editor owns both trees and no callbacks run during lookup.
    let (drawing, library, key) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            *hit,
        )
    };
    let Some((wall, grip)) =
        wall_corner(drawing, library, app().level.get(), key, pos, tool_zoom())
    else {
        return 0;
    };
    unsafe { *hit = wall.as_ptr().cast_mut() };
    grip
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_plan(source: &str) -> json::Owned {
        json::Owned::from_bytes(source.as_bytes()).unwrap()
    }

    fn edit(lines: &[[f64; 4]]) -> WallEdit {
        let mut e = WallEdit::default();
        for (i, l) in lines.iter().enumerate() {
            e.segments.push(SegmentEdit {
                row: Some(i as i32),
                id: format!("w{i}").into_bytes(),
                was: [v(l[0], l[1]), v(l[2], l[3])],
                ..Default::default()
            });
        }
        e.build();
        e
    }

    fn near(a: V, b: V) -> bool {
        dist(a, b) < 1e-9
    }

    fn contacts(e: &mut WallEdit, owner: usize, q: V) -> Vec<(usize, i32)> {
        e.find_contacts(owner, q);
        let mut found: Vec<(usize, i32)> = e.hits.iter().map(|c| (c.segment, c.end)).collect();
        found.sort();
        found
    }

    fn comb() -> Vec<[f64; 4]> {
        let mut lines = vec![[-10.0, 0.0, 600.0, 0.0]];
        for i in 0..30 {
            let x = 20.0 * i as f64;
            lines.push([x, 0.0, x, 100.0 + i as f64]);
        }
        lines.push([-10.0, 0.0, -10.0, -50.0]);
        lines
    }

    #[test]
    fn tree_search_matches_a_scan() {
        let mut e = edit(&comb());
        assert!(e.tree.len() > 1 && e.tree.len() <= 2 * e.segments.len());
        for owner in 0..e.segments.len() {
            for end in 0..2 {
                let q = e.segments[owner].was[end];
                let mut expected = Vec::new();
                for (i, o) in e.segments.iter().enumerate() {
                    let at_end = o.was.iter().position(|&p| dist(q, p) < 0.5);
                    if i != owner
                        && (at_end.is_some() || dist(q, closest(q, o.was[0], o.was[1])) < 0.5)
                    {
                        expected.push((i, at_end.map_or(-1, |end| end as i32)));
                    }
                }
                assert_eq!(contacts(&mut e, owner, q), expected);
            }
        }
        assert_eq!(contacts(&mut e, 1, v(0.0, 0.0)), [(0, -1)]);
        assert_eq!(contacts(&mut e, 0, v(-10.0, 0.0)), [(31, 0)]);
    }

    #[test]
    fn contacts_skip_other_levels_and_merged_walls() {
        let mut e = edit(&comb());
        e.segments[0].level = b"upper".to_vec();
        assert!(contacts(&mut e, 1, v(0.0, 0.0)).is_empty());
        e.segments[0].level.clear();
        e.segments[0].row = None;
        assert!(contacts(&mut e, 1, v(0.0, 0.0)).is_empty());
    }

    #[test]
    fn host_finds_walls_by_id() {
        let e = edit(&comb());
        assert_eq!(e.host(b"w10"), Some(10));
        assert_eq!(e.host(b"w2"), Some(2));
        assert_eq!(e.host(b"w31"), Some(31));
        assert_eq!(e.host(b"w"), None);
        assert_eq!(e.host(b"w32"), None);
    }

    #[test]
    fn moving_a_wall_drags_its_corner() {
        let mut e = edit(&[[0.0, 0.0, 100.0, 0.0], [100.0, 0.0, 100.0, 100.0]]);
        e.motion = Transform {
            delta: v(0.0, 10.0),
            ..Default::default()
        };
        assert_eq!(e.request(&[0], None), (true, 1));
        assert!(e.resolve_joints(false));
        assert!(near(e.segments[0].to[0], v(0.0, 10.0)));
        assert!(near(e.segments[0].to[1], v(100.0, 10.0)));
        assert!(near(e.segments[1].to[0], v(100.0, 10.0)));
        assert!(near(e.segments[1].to[1], v(100.0, 100.0)));
        assert!(affected(&e.segments[1]) && !e.segments[1].moving);
    }

    #[test]
    fn request_rejects_ends_that_are_not_finite() {
        let mut e = edit(&[[0.0, 0.0, 100.0, 0.0]]);
        let ends = [v(0.0, f64::NAN), v(100.0, 0.0)];
        assert_eq!(e.request(&[0], Some(ends)), (false, 1));
        assert_eq!(e.request(&[7], Some(ends)), (true, 0));
    }

    #[test]
    fn tee_limits_the_openings_beside_it() {
        let mut e = edit(&[[0.0, 0.0, 200.0, 0.0], [100.0, 0.0, 100.0, 80.0]]);
        let mut cuts: Vec<OpeningRange> = [150.0, 30.0, 60.0]
            .iter()
            .map(|&offset| OpeningRange {
                row: 0,
                owner: 0,
                offset,
                first: 0.0,
                last: 200.0,
            })
            .collect();
        e.limit_openings(&mut cuts);
        let ranges: Vec<[f64; 3]> = cuts.iter().map(|c| [c.offset, c.first, c.last]).collect();
        assert_eq!(
            ranges,
            [
                [30.0, 0.0, 100.0],
                [60.0, 0.0, 100.0],
                [150.0, 100.0, 200.0]
            ]
        );
    }

    #[test]
    fn crowded_openings_keep_their_order() {
        let run = |wanted: f64| {
            [
                Spaced {
                    width: 30.0,
                    saved: 100.0,
                    wanted: 100.0,
                },
                Spaced {
                    width: 30.0,
                    saved: 110.0,
                    wanted,
                },
            ]
        };
        assert_eq!(
            spaced_centers(0.0, 200.0, 6.0, &run(140.0)),
            [None, Some(132.0)]
        );
        assert_eq!(spaced_centers(0.0, 200.0, 6.0, &run(110.0)), [None, None]);
        assert_eq!(spaced_centers(0.0, 60.0, 6.0, &run(140.0)), [None, None]);
        assert_eq!(spaced_centers(0.0, 200.0, 6.0, &run(140.0)[..1]), [None]);
    }

    #[test]
    fn search_probes_like_the_crt() {
        let odd = [1, 3, 5, 7, 9, 11];
        for key in odd {
            assert_eq!(
                crt_search(&odd, |item| key.cmp(item)).map(|i| odd[i]),
                Some(key)
            );
        }
        assert_eq!(crt_search(&odd, |item| 4.cmp(item)), None);
        assert_eq!(crt_search(&[] as &[i32], |item| 4.cmp(item)), None);
        let same = [(1, 'a'), (1, 'b'), (1, 'c'), (1, 'd')];
        assert_eq!(crt_search(&same, |item| 1.cmp(&item.0)), Some(1));
        assert_eq!(
            crt_search(&same[..3], |item| 1.cmp(&item.0)).map(|i| &same[i]),
            Some(&(1, 'b'))
        );
    }

    fn wall(id: &str, a: (f64, f64), b: (f64, f64)) -> String {
        format!(
            r#"{{"id":"{id}","levelId":"L","thickness":6,"height":96,"a":{{"x":{},"y":{}}},"b":{{"x":{},"y":{}}}}}"#,
            a.0, a.1, b.0, b.1
        )
    }

    fn opening(id: &str, wall: &str, offset: f64) -> String {
        format!(
            r#"{{"id":"{id}","wallId":"{wall}","offset":{offset},"width":30,"sill":0,"height":80}}"#
        )
    }

    #[test]
    fn rejected_stretch_previews_the_original_and_leaves_openings_intact() {
        let mut drawing = parse_plan(&format!(
            r#"{{"walls":[{}],"openings":[{},{}]}}"#,
            wall("w", (0., 0.), (180., 0.)),
            opening("a", "w", 32.),
            opening("b", "w", 146.)
        ));
        let item = drawing.view().field(c"walls").at(0);
        let key = item.as_ptr().cast_mut();
        let before = drawing.view().stamp(0);
        let motion = wall_drag_motion(item, 2, V::default(), v(90., 0.));
        let preview = motion.preview(drawing.view(), WallGroup::One(key));
        assert_eq!(preview.len(), 1);
        assert!(near(preview[0].ends[1], v(180., 0.)));
        assert!(!motion.apply(drawing.edit(), PlanRef::empty(), WallGroup::One(key)));
        assert_eq!(drawing.view().stamp(0), before);
    }

    #[test]
    fn preview_records_own_the_geometry_and_require_a_live_row() {
        let mut drawing = parse_plan(&format!(
            r#"{{"walls":[{}]}}"#,
            wall("w", (0., 0.), (180., 0.))
        ));
        let key = drawing.view().field(c"walls").at(0).as_ptr().cast_mut();
        let motion = WallMotion::Transform(Transform {
            delta: v(0., 24.),
            ..Default::default()
        });
        let (ok, calls) = PreviewCall::collect(
            drawing.view(),
            motion,
            WallGroup::Many(vec![key, key, null_mut()]),
        )
        .unwrap();
        assert!(ok);
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert_eq!(call.resolve(drawing.view()), Some(key));
        drawing
            .edit()
            .field(c"walls")
            .at(0)
            .set_number(c"thickness", 10.);
        assert!(call.resolve(drawing.view()).is_none());
        drawing.edit().field(c"walls").remove(0);
        assert!(call.resolve(drawing.view()).is_none());
        assert!(!motion.apply(drawing.edit(), PlanRef::empty(), WallGroup::One(key)));
        assert_eq!(call.ghost.thickness, 6.);
        assert!(near(call.ghost.ends[1], v(180., 24.)));
    }

    #[test]
    fn corner_selection_skips_hidden_locked_and_foreign_walls() {
        let mut drawing = parse_plan(&format!(
            r#"{{"levels":[{{"id":"L"}}],"walls":[{},{}],"activeLayerSet":"main","layerSets":[{{"id":"main","overrides":{{}}}}]}}"#,
            wall("w", (0., 0.), (180., 0.)),
            wall("t", (90., 0.), (90., 96.))
        ));
        let walls = drawing.view().field(c"walls");
        let key = walls.at(0).as_ptr().cast_mut();
        let corner = |plan: PlanRef<'_>, key| {
            wall_corner(plan, PlanRef::empty(), 0, key, v(90., 0.), 1.)
                .map(|(item, grip)| (item.id().to_owned(), grip))
        };
        assert_eq!(corner(drawing.view(), key), Some((c"t".to_owned(), 1)));
        let foreign = drawing.view().duplicate().unwrap();
        assert!(corner(foreign.view(), key).is_none());
        let layer = c"partitions";
        set_row_layer(&mut drawing.edit(), c"walls", 1, Some(layer));
        drawing
            .edit()
            .ensure_object(c"layerLocks")
            .set_flag(layer, true);
        assert!(corner(drawing.view(), key).is_none());
        drawing.edit().field(c"layerLocks").set_flag(layer, false);
        set_layer_visibility(drawing.edit(), layer, false, false);
        assert!(!layer_visible(drawing.view(), layer, false));
        assert!(corner(drawing.view(), key).is_none());
    }

    #[test]
    fn wall_snapping_uses_the_requested_axis_grid_and_modifiers() {
        let drawing = parse_plan(&format!(
            r#"{{"walls":[{}]}}"#,
            wall("w", (0., 0.), (180., 0.))
        ));
        let wall = drawing.view().field(c"walls").at(0);
        let prefs = parse_plan(r#"{"grid":4,"snapRadius":10,"angleSnaps":false}"#);
        let snap = WallSnap::new(drawing.view(), prefs.view(), 2., false, false);
        let raw = v(21.5, 2.);
        assert!(near(snap.delta(wall, raw, false), V::default()));
        assert!(near(snap.delta(wall, raw, true), v(20., 0.)));
        let free = WallSnap::new(drawing.view(), prefs.view(), 2., true, false);
        assert!(near(free.delta(wall, raw, true), raw));
        assert!(near(free.delta(wall, raw, false), v(0., 2.)));
    }

    #[test]
    fn refit_keeps_an_opening_clear_of_a_tee() {
        let mut plan = parse_plan(&format!(
            r#"{{"walls":[{},{}],"openings":[{},{}]}}"#,
            wall("w1", (0.0, 0.0), (200.0, 0.0)),
            wall("w2", (100.0, 0.0), (100.0, 80.0)),
            opening("o1", "w1", 95.0),
            opening("o2", "gone", 10.0),
        ));
        refit_wall_openings(plan.edit());
        let ops = plan.view().field(c"openings");
        assert_eq!(ops.count(), 1);
        assert_eq!(ops.at(0).id(), c"o1");
        assert!((ops.at(0).num(c"offset") - 81.).abs() < 1e-9);
        assert!((ops.at(0).num(c"width") - 30.).abs() < 1e-9);
    }

    #[test]
    fn refit_drops_openings_when_no_wall_is_left() {
        let mut plan = parse_plan(&format!(
            r#"{{"walls":[],"openings":[{},{}]}}"#,
            opening("o1", "w1", 95.0),
            opening("o2", "w1", 10.0),
        ));
        refit_wall_openings(plan.edit());
        assert_eq!(plan.view().field(c"openings").count(), 0);
    }
}
