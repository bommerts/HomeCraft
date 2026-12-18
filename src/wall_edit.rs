use crate::*;
use core::cmp::Ordering;
use core::ffi::CStr;

/// One wall in the edit index. `wall` is a handle for plan calls; the search
/// and joint code reads only the values copied here when the index is built.
#[derive(Clone, Default)]
struct SegmentEdit {
    wall: *mut Json,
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
    p: *mut Json,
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
    o: *mut Json,
    owner: usize,
    offset: f64,
    first: f64,
    last: f64,
}

fn key(name: &'static CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

/// Bytes of a plan string. Missing values read as empty, never null.
unsafe fn name<'a>(s: *mut i8) -> &'a [u8] {
    CStr::from_ptr(s).to_bytes()
}

/// Three-way result of a C comparison, where NaN compares equal.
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
        if o.wall.is_null() || i == owner || o.level != segments[owner].level {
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

/// The probe order of the Windows CRT `bsearch`, which picks the match among
/// equal keys. `compare` orders the key against an item.
fn crt_search<T>(items: &[T], compare: impl Fn(&T) -> Ordering) -> Option<&T> {
    let mut lo = 0;
    let mut num = items.len();
    while num != 0 {
        let half = num / 2;
        if half == 0 {
            return compare(&items[lo]).is_eq().then(|| &items[lo]);
        }
        let below = if num & 1 != 0 { half } else { half - 1 };
        let mid = lo + below;
        match compare(&items[mid]) {
            Ordering::Equal => return Some(&items[mid]),
            Ordering::Less => num = below,
            Ordering::Greater => {
                lo = mid + 1;
                num = half;
            }
        }
    }
    None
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
    fn request(&mut self, items: &[*mut Json], ends: Option<[V; 2]>) -> (bool, usize) {
        let mut sorted: Vec<usize> = items.iter().map(|&w| w as usize).collect();
        sorted.sort_unstable();
        let motion = self.motion;
        let mut moved = 0;
        let mut ok = true;
        for s in &mut self.segments {
            s.moving = sorted.binary_search(&(s.wall as usize)).is_ok();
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

unsafe fn openings_fit(edit: &WallEdit, apply: bool) -> bool {
    let ops: *mut Json = get(edit.p, key(c"openings"));
    for i in 0..count(ops) {
        let o: *mut Json = at(ops, i);
        let Some(s) = edit.affected_host(name(text(o, key(c"wallId")))) else {
            continue;
        };
        let pos: f64 = station(s, num(o, key(c"offset")));
        let r: f64 = num(o, key(c"width")) * 0.5f64;
        if pos < r - 0.01f64 || pos + r > dist(s.to[0], s.to[1]) + 0.01f64 {
            return false;
        }
        if apply && fabs(num(o, key(c"offset")) - pos) > 1e-08f64 {
            setnum(o, key(c"offset"), pos);
        }
    }
    true
}

unsafe fn shift_stops(edit: &WallEdit) {
    let regions: *mut Json = get(edit.p, key(c"wallRegions"));
    for i in 0..count(regions) {
        let r: *mut Json = at(regions, i);
        let Some(s) = edit.affected_host(name(text(r, key(c"wallId")))) else {
            continue;
        };
        if !flag(r, key(c"full")) || !get(r, key(c"from")).is_null() {
            setnum(r, key(c"s0"), station(s, num(r, key(c"s0"))));
        }
        if !flag(r, key(c"full")) || !get(r, key(c"to")).is_null() {
            setnum(r, key(c"s1"), station(s, num(r, key(c"s1"))));
        }
    }
    let dims: *mut Json = get(edit.p, key(c"dimensions"));
    for i in 0..count(dims) {
        let anchors: *mut Json = get(at(dims, i), key(c"anchors"));
        for j in 0..count(anchors) {
            let a: *mut Json = at(anchors, j);
            if !is(a, key(c"k"), key(c"wpt")) {
                continue;
            }
            if let Some(s) = edit.affected_host(name(text(a, key(c"w")))) {
                setnum(a, key(c"s"), station(s, num(a, key(c"s"))));
            }
        }
    }
}

unsafe fn merge_ends(edit: &mut WallEdit, paste: bool) {
    if !edit.merge || !option(settings(edit.p), key(c"autoMergeCollinearWalls"), true) {
        return;
    }
    for i in 0..edit.segments.len() {
        let s = &edit.segments[i];
        let wall: *mut Json = s.wall;
        if !s.moving || !get(wall, key(c"curve")).is_null() {
            continue;
        }
        for end in 0..2 {
            let s = &edit.segments[i];
            let to: V = s.to[end];
            if !paste && dist(s.was[end], to) < 0.001f64 {
                continue;
            }
            edit.find_contacts(i, to);
            for k in 0..edit.hits.len() {
                let c = edit.hits[k];
                let o = &mut edit.segments[c.segment];
                if o.wall.is_null() || affected(o) || c.end < 0 {
                    continue;
                }
                if join_wall(edit.p, wall, o.wall) {
                    o.wall = null_mut::<Json>();
                    break;
                }
            }
        }
    }
}

/* A partition can slide along a wall that was split at its joint.
A rectangular finish stays at its world position even when the
wall segment under it changes. */

unsafe fn next_segment(p: *mut Json, w: *mut Json, end: i32, forward: &mut bool) -> *mut Json {
    let mut result: *mut Json = null_mut::<Json>();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let joint: V = pt(
        w,
        if end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    let u: V = mul(unit(vec(w)), (if end != 0 { 1 } else { (-1i32) }) as f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if w == o
                    || !get(o, c"curve".as_ptr().cast_mut()).is_null()
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || fabs(
                        num(o, c"thickness".as_ptr().cast_mut())
                            - num(w, c"thickness".as_ptr().cast_mut()),
                    ) > 0.01f64
                    || !carries_region(o)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let first: bool = dist(pt(o, c"a".as_ptr().cast_mut()), joint) < 0.5f64;
                if !first && dist(pt(o, c"b".as_ptr().cast_mut()), joint) >= 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let dir: V = sub(
                    pt(
                        o,
                        if (first as i32) != 0 {
                            c"b".as_ptr().cast_mut()
                        } else {
                            c"a".as_ptr().cast_mut()
                        },
                    ),
                    joint,
                );
                if length(dir) < 0.01f64 || dot(u, unit(dir)) <= 0.99999f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !result.is_null() {
                    return null_mut::<Json>();
                }
                result = o;
                *forward = first;
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn matching_rectangle(
    p: *mut Json,
    r: *mut Json,
    wall: *mut Json,
    side: *mut i8,
    a: f64,
    b: f64,
) -> *mut Json {
    let material: *mut i8 = surface_override(p, r, c"face".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, r, c"wall-regions".as_ptr().cast_mut());
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(regions) {
            {
                let other: *mut Json = at(regions, i);
                if (other == r
                    || !is(other, c"wallId".as_ptr().cast_mut(), id(wall))
                    || (flag(other, c"full".as_ptr().cast_mut()) as i32) != 0
                    || !is(other, c"side".as_ptr().cast_mut(), side)
                    || num(other, c"s0".as_ptr().cast_mut()) > b + 0.01f64
                    || num(other, c"s1".as_ptr().cast_mut()) < a - 0.01f64
                    || num(other, c"s1".as_ptr().cast_mut())
                        - num(other, c"s0".as_ptr().cast_mut())
                        < 0.01f64
                    || fabs(
                        num(other, c"y0".as_ptr().cast_mut()) - num(r, c"y0".as_ptr().cast_mut()),
                    ) > 0.01f64
                    || fabs(
                        num(other, c"y1".as_ptr().cast_mut()) - num(r, c"y1".as_ptr().cast_mut()),
                    ) > 0.01f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(
                    material,
                    surface_override(p, other, c"face".as_ptr().cast_mut()),
                ) == 0
                    && strcmp(
                        layer,
                        object_layer(p, other, c"wall-regions".as_ptr().cast_mut()),
                    ) == 0
                {
                    return other;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn pass_rectangle(p: *mut Json, w: *mut Json, r: *mut Json, end: i32) -> *mut Json {
    let lo: f64 = num(r, c"s0".as_ptr().cast_mut());
    let hi: f64 = num(r, c"s1".as_ptr().cast_mut());
    let len: f64 = length(vec(w));
    if (hi - lo < 0.01f64
        || (if end != 0 {
            ((hi <= len + 0.01f64) as i32)
        } else {
            ((lo >= (-0.01f64)) as i32)
        }) != 0)
    {
        return null_mut::<Json>();
    }
    let mut forward: bool = false;
    let next: *mut Json = next_segment(p, w, end, &mut forward);
    if next.is_null() {
        return null_mut::<Json>();
    }
    let mut a: f64 = if end != 0 {
        fmax(0.0f64, lo - len)
    } else {
        fmax(0.0f64, -hi)
    };
    let mut b: f64 = if end != 0 { (hi - len) } else { (-lo) };
    if !forward {
        let l: f64 = length(vec(next));
        let t: f64 = a;
        a = l - b;
        b = l - t;
    }
    a = round(a * 1000.0f64) / 1000.0f64;
    b = round(b * 1000.0f64) / 1000.0f64;
    let left: bool = (is(r, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32)
        == (((forward as i32) == ((end == 1) as i32)) as i32);
    let side: *mut i8 = if (left as i32) != 0 {
        c"left".as_ptr().cast_mut()
    } else {
        c"right".as_ptr().cast_mut()
    };
    let whole: bool = ((if end != 0 {
        ((lo >= len - 0.01f64) as i32)
    } else {
        ((hi <= 0.01f64) as i32)
    }) != 0);
    let mut target: *mut Json = matching_rectangle(p, r, next, side, a, b);
    if !target.is_null() {
        a = fmin(a, num(target, c"s0".as_ptr().cast_mut()));
        b = fmax(b, num(target, c"s1".as_ptr().cast_mut()));
    } else if whole {
        target = r;
    } else {
        target = push(get(p, c"wallRegions".as_ptr().cast_mut()), copy(r));
        assign_entity_id(target, c"wallRegions".as_ptr().cast_mut());
        let layer: *mut i8 = object_layer(p, r, null_mut::<i8>());
        if !layer.is_null() {
            set_object_layer(p, target, layer);
        }
        copy_finishes(p, r, target);
    }
    if target != r {
        if whole {
            setnum(
                r,
                c"s1".as_ptr().cast_mut(),
                num(r, c"s0".as_ptr().cast_mut()),
            );
        } else {
            setnum(
                r,
                if end != 0 {
                    c"s1".as_ptr().cast_mut()
                } else {
                    c"s0".as_ptr().cast_mut()
                },
                if end != 0 { len } else { 0.0f64 },
            );
        }
    }
    setstr(target, c"wallId".as_ptr().cast_mut(), id(next));
    setstr(target, c"side".as_ptr().cast_mut(), side);
    setnum(target, c"s0".as_ptr().cast_mut(), a);
    setnum(target, c"s1".as_ptr().cast_mut(), b);
    return target;
}

unsafe fn carry_rectangles(edit: &WallEdit) {
    const LIMIT: usize = 1000;
    let p: *mut Json = edit.p;
    let regions: *mut Json = get(p, key(c"wallRegions"));
    let mut queue: Vec<*mut Json> = Vec::new();
    let n = count(regions) as usize;
    let mut i = 0;
    while i < n + queue.len() && queue.len() < LIMIT {
        let r: *mut Json = if i < n {
            at(regions, i as i32)
        } else {
            queue[i - n]
        };
        let fresh = i < n;
        i += 1;
        if flag(r, key(c"full")) {
            continue;
        }
        let Some(s) = edit.host(name(text(r, key(c"wallId")))) else {
            continue;
        };
        let s = &edit.segments[s];
        if (fresh && !affected(s)) || !get(s.wall, key(c"curve")).is_null() {
            continue;
        }
        for end in 0..2 {
            if queue.len() >= LIMIT {
                break;
            }
            let next: *mut Json = pass_rectangle(p, s.wall, r, end);
            if !next.is_null() {
                queue.push(next);
            }
            if next == r {
                break;
            }
        }
    }
}

/// The wall sides around a room, sorted, with the tag that names it.
struct RoomBoundary {
    sides: Vec<i32>,
    tag: *mut Json,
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

unsafe fn room_boundary(
    edit: &WallEdit,
    faces: &DetectedFaces,
    index: usize,
    prior: bool,
) -> Option<RoomBoundary> {
    let r = faces.rooms().get(index)?;
    if prior && (r.tag.is_null() || (edit.selection && selected(r.tag))) {
        return None;
    }
    let edges = faces.boundary(index);
    if edges.is_empty() {
        return None;
    }
    let mut sides: Vec<i32> = Vec::with_capacity(edges.len());
    let mut changed: bool = false;
    let mut all_moving: bool = true;
    for &edge in edges {
        let w = faces.edges().get(usize::try_from(edge).ok()? / 2)?.wall;
        let i = edit.host(name(id(w)))?;
        let s = &edit.segments[i];
        if s.wall != w {
            return None;
        }
        changed |= affected(s);
        all_moving &= s.moving;
        sides.push(2 * (i as i32) + (edge & 1));
    }
    if !changed || (edit.selection && all_moving) {
        return None;
    }
    sides.sort_unstable();
    Some(RoomBoundary { sides, tag: r.tag })
}

/// Per level, the tagged rooms whose walls are about to change. Empty when
/// no tag lies in the path of a wall.
unsafe fn affected_rooms(edit: &WallEdit) -> Vec<Vec<RoomBoundary>> {
    let tags: *mut Json = get(edit.p, key(c"roomTags"));
    let levels: *mut Json = get(edit.p, key(c"levels"));
    let mut changes: Vec<Vec<RoomBoundary>> = Vec::new();
    if count(tags) == 0 || count(levels) == 0 {
        return changes;
    }
    for i in 0..count(levels) {
        let level: *mut i8 = id(at(levels, i));
        let mut items: Vec<RoomBoundary> = Vec::new();
        let mut crossed: bool = false;
        for s in &edit.segments {
            if crossed {
                break;
            }
            if !affected(s) || !is(s.wall, key(c"levelId"), level) {
                continue;
            }
            let mut swept: [V; 4] = [s.was[0], s.was[1], s.to[1], s.to[0]];
            for j in 0..count(tags) {
                let tag: *mut Json = at(tags, j);
                if !is(tag, key(c"levelId"), level) {
                    continue;
                }
                let q: V = pt(tag, key(c"at"));
                if inside(q, swept.as_mut_ptr(), 4)
                    || dist(q, closest(q, s.to[0], s.to[1])) < 0.01f64
                {
                    crossed = true;
                    break;
                }
            }
        }
        if crossed {
            let before = DetectedFaces::new(edit.p, level);
            if !before.limited() {
                for k in 0..before.rooms().len() {
                    items.extend(room_boundary(edit, &before, k, true));
                }
                crt_sort(&mut items, boundary_order);
            }
        }
        changes.push(items);
    }
    changes
}

unsafe fn carry_room_tags(edit: &WallEdit, changes: &[Vec<RoomBoundary>]) {
    let levels: *mut Json = get(edit.p, key(c"levels"));
    for (i, items) in changes.iter().enumerate() {
        if i as i32 >= count(levels) {
            break;
        }
        if items.is_empty() {
            continue;
        }
        let after = DetectedFaces::new(edit.p, id(at(levels, i as i32)));
        if after.limited() {
            continue;
        }
        for (k, room) in after.rooms().iter().enumerate() {
            let Some(boundary) = room_boundary(edit, &after, k, false) else {
                continue;
            };
            if let Some(found) = crt_search(items, |item| boundary_order(&boundary, item)) {
                if found.tag != room.tag && after.room_at(room.label) == Some(k) {
                    setpt(found.tag, key(c"at"), room.label);
                }
            }
        }
    }
}

unsafe fn apply_wall_changes(edit: &mut WallEdit) {
    let rooms = affected_rooms(edit);
    openings_fit(edit, true);
    shift_stops(edit);
    for s in &edit.segments {
        if !affected(s) {
            continue;
        }
        if s.moving && !edit.stretch {
            if edit.motion.reflect {
                reflect_finishes(edit.p, s.wall);
            }
            transform_item(s.wall, edit.motion);
        }
        for (j, end) in [c"a", c"b"].into_iter().enumerate() {
            if dist(pt(s.wall, key(end)), s.to[j]) > 1e-08f64 {
                setpt(s.wall, key(end), s.to[j]);
            }
        }
        let curve: *mut Json = get(s.wall, key(c"curve"));
        if !curve.is_null() {
            let c: V = v(num(curve, key(c"cx")), num(curve, key(c"cy")));
            if fabs(dist(c, s.to[0]) - num(curve, key(c"r"))) > 0.02f64
                || fabs(dist(c, s.to[1]) - num(curve, key(c"r"))) > 0.02f64
            {
                unset(s.wall, key(c"curve"));
            }
        }
    }
    carry_room_tags(edit, &rooms);
    carry_rectangles(edit);
    merge_ends(edit, false);
}

/// Copy what the edit needs from every wall, then build the search index.
unsafe fn index_walls(e: &mut WallEdit) {
    let walls: *mut Json = get(e.p, key(c"walls"));
    let n = count(walls);
    e.segments = Vec::with_capacity(n as usize);
    for i in 0..n {
        let w: *mut Json = at(walls, i);
        e.segments.push(SegmentEdit {
            wall: w,
            id: name(id(w)).to_vec(),
            level: name(text(w, key(c"levelId"))).to_vec(),
            curved: !get(w, key(c"curve")).is_null(),
            was: [pt(w, key(c"a")), pt(w, key(c"b"))],
            ..Default::default()
        });
    }
    e.build();
}

#[no_mangle]
pub unsafe extern "C" fn clamp_opening(w: *mut Json, o: *mut Json, first: f64, last: f64) -> bool {
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
        (last - first) * 0.25f64,
    );
    let width: f64 = fmin(
        num(o, c"width".as_ptr().cast_mut()),
        last - first - 2.0f64 * margin,
    );
    if width <= 0.01f64 {
        return false;
    }
    let center: f64 = clamp(
        num(o, c"offset".as_ptr().cast_mut()),
        first + margin + width * 0.5f64,
        last - margin - width * 0.5f64,
    );
    let mut top: f64 = round(wall_top(w, first) * 1000.0f64) / 1000.0f64;
    top = fmin(top, wall_top(w, center + width * 0.5f64));
    if top < 1.0f64 {
        return false;
    }
    let sill: f64 = clamp(num(o, c"sill".as_ptr().cast_mut()), 0.0f64, top - 1.0f64);
    let height: f64 = clamp(num(o, c"height".as_ptr().cast_mut()), 1.0f64, top - sill);
    if !get(o, c"mulled".as_ptr().cast_mut()).is_null()
        && (width < num(o, c"width".as_ptr().cast_mut()) - 0.001f64
            || height < num(o, c"height".as_ptr().cast_mut()) - 0.001f64
            || sill < num(o, c"sill".as_ptr().cast_mut()) - 0.001f64)
    {
        return false;
    }
    if fabs(num(o, c"offset".as_ptr().cast_mut()) - center) > 1e-07f64 {
        setnum(o, c"offset".as_ptr().cast_mut(), center);
    }
    if fabs(num(o, c"width".as_ptr().cast_mut()) - width) > 1e-07f64 {
        setnum(o, c"width".as_ptr().cast_mut(), width);
    }
    if fabs(num(o, c"sill".as_ptr().cast_mut()) - sill) > 1e-07f64 {
        setnum(o, c"sill".as_ptr().cast_mut(), sill);
    }
    if fabs(num(o, c"height".as_ptr().cast_mut()) - height) > 1e-07f64 {
        setnum(o, c"height".as_ptr().cast_mut(), height);
    }
    return true;
}

/* If one end moved into the group, pass the displacement through the
neighboring openings without changing their order or nominal widths. */

unsafe fn space_openings(e: &WallEdit, cuts: &[OpeningRange]) {
    if cuts.len() < 2 {
        return;
    }
    let (first, last) = (cuts[0].first, cuts[0].last);
    let w: *mut Json = e.segments[cuts[0].owner].wall;
    let mut run: Vec<Spaced> = Vec::with_capacity(cuts.len());
    for c in cuts {
        run.push(Spaced {
            width: num(c.o, key(c"width")),
            saved: num(c.o, key(c"offset")),
            wanted: c.offset,
        });
    }
    let moved = spaced_centers(first, last, num(w, key(c"thickness")), &run);
    for (c, center) in cuts.iter().zip(moved).rev() {
        if let Some(center) = center {
            setnum(c.o, key(c"offset"), center);
            clamp_opening(w, c.o, first, last);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn refit_openings(p: *mut Json) {
    let ops: *mut Json = get(p, key(c"openings"));
    if count(ops) == 0 {
        return;
    }
    if count(get(p, key(c"walls"))) == 0 {
        while count(ops) != 0 {
            remove_at(ops, count(ops) - 1);
        }
        return;
    }
    let mut e: WallEdit = WallEdit {
        p: p,
        ..Default::default()
    };
    index_walls(&mut e);
    let mut cuts: Vec<OpeningRange> = Vec::with_capacity(count(ops) as usize);
    for i in (0..count(ops)).rev() {
        let o: *mut Json = at(ops, i);
        let Some(owner) = e.host(name(text(o, key(c"wallId")))) else {
            remove_at(ops, i);
            continue;
        };
        let s = &e.segments[owner];
        cuts.push(OpeningRange {
            o: o,
            owner: owner,
            offset: num(o, key(c"offset")),
            first: 0.0f64,
            last: dist(s.was[0], s.was[1]),
        });
    }
    e.limit_openings(&mut cuts);
    for r in &cuts {
        clamp_opening(e.segments[r.owner].wall, r.o, r.first, r.last);
    }
    let mut i = 0;
    while i < cuts.len() {
        let mut j = i + 1;
        while j < cuts.len() && cuts[j].owner == cuts[i].owner && cuts[j].first == cuts[i].first {
            j += 1;
        }
        space_openings(&e, &cuts[i..j]);
        i = j;
    }
}

unsafe fn wall_operation(
    e: &mut WallEdit,
    items: &[*mut Json],
    ends: Option<[V; 2]>,
    paste: bool,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    let walls: *mut Json = get(e.p, key(c"walls"));
    if count(walls) == 0 || items.is_empty() {
        return false;
    }
    index_walls(e);
    let (mut ok, moved) = e.request(items, ends);
    if ok && moved != 0 {
        if paste {
            merge_ends(e, true);
        } else {
            ok = (e.resolve_joints(false) || e.resolve_joints(true)) && openings_fit(e, false);
            if let Some(preview) = preview {
                for s in &e.segments {
                    if if ok { affected(s) } else { s.moving } {
                        let ends: [V; 2] = if ok { s.to } else { s.was };
                        preview(ctx, s.wall, ends[0], ends[1], s.moving);
                    }
                }
            } else if ok {
                apply_wall_changes(e);
            }
        }
    }
    ok && moved > 0
}

#[no_mangle]
pub unsafe extern "C" fn transform_walls(
    p: *mut Json,
    items: *mut *mut Json,
    count0: i32,
    t: Transform,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    let mut edit: WallEdit = WallEdit {
        p: p,
        motion: t,
        merge: true,
        ..Default::default()
    };
    let items: &[*mut Json] = if items.is_null() || count0 <= 0 {
        &[]
    } else {
        core::slice::from_raw_parts(items, count0 as usize)
    };
    return wall_operation(&mut edit, items, None, false, preview, ctx);
}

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
    let mut edit: WallEdit = WallEdit {
        p: p,
        stretch: true,
        merge: merge,
        ..Default::default()
    };
    return !w.is_null()
        && dist(a, b) >= 1.0f64
        && wall_operation(&mut edit, &[w], Some([a, b]), false, preview, ctx);
}

#[no_mangle]
pub unsafe extern "C" fn move_wall(p: *mut Json, mut w: *mut Json, a: V, b: V) -> bool {
    if w.is_null() || dist(a, b) < 1.0f64 {
        return false;
    }
    let delta: V = sub(a, pt(w, c"a".as_ptr().cast_mut()));
    if dist(sub(b, pt(w, c"b".as_ptr().cast_mut())), delta) < 1e-07f64 {
        return transform_walls(
            p,
            &raw mut w,
            1,
            Transform {
                delta: delta,
                ..Default::default()
            },
            None,
            null_mut::<c_void>(),
        );
    }
    return stretch_wall(p, w, a, b, true, None, null_mut::<c_void>());
}

unsafe fn wall_selection(
    t: Transform,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
    paste: bool,
) -> bool {
    let mut items: Vec<*mut Json> = Vec::new();
    for i in 0..selection_count() {
        let w: *mut Json = selected_at(i);
        if !get(w, key(c"a")).is_null()
            && !get(w, key(c"thickness")).is_null()
            && get(w, key(c"n")).is_null()
        {
            items.push(w);
        }
    }
    let mut edit: WallEdit = WallEdit {
        p: plan(),
        motion: t,
        merge: true,
        selection: true,
        ..Default::default()
    };
    return wall_operation(&mut edit, &items, None, paste, preview, ctx);
}

#[no_mangle]
pub unsafe extern "C" fn shift_walls(
    t: Transform,
    preview: Option<WallPreview>,
    ctx: *mut c_void,
) -> bool {
    return wall_selection(t, preview, ctx, false);
}

#[no_mangle]
pub unsafe extern "C" fn merge_pasted_walls() {
    wall_selection(Transform::default(), None, null_mut::<c_void>(), true);
}

unsafe fn end_limit(w: *mut Json) -> f64 {
    return fmax(
        fmax(1.0f64, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
        4.0f64 / fmax(tool_zoom(), 0.01f64),
    );
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Slide {
    pub axis: V,
    pub lo: f64,
    pub hi: f64,
    pub found: bool,
    pub held: bool,
}
fn guide(s: &mut Slide, from: V, a: V, b: V, margin: f64) {
    let u: V = unit(sub(b, a));
    if !s.found {
        s.axis = u;
        s.lo = -(1e+300f64 as f32) as f64;
        s.hi = f64::INFINITY;
        s.found = true;
    }
    if fabs(cross(u, s.axis)) > 0.00872654f64 {
        s.held = true;
    }
    let x: f64 = dot(sub(a, from), s.axis);
    let y: f64 = dot(sub(b, from), s.axis);
    s.lo = fmax(s.lo, fmin(x, y) + margin);
    s.hi = fmin(s.hi, fmax(x, y) - margin);
}

#[no_mangle]
pub unsafe extern "C" fn wall_joint_target(w: *mut Json, end: i32, mut target: V, ctrl: bool) -> V {
    let from: V = pt(
        w,
        if end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    let pivot0: V = pt(
        w,
        if end != 0 {
            c"a".as_ptr().cast_mut()
        } else {
            c"b".as_ptr().cast_mut()
        },
    );
    let mut slide: Slide = Slide::default();
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let mut connected: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if other == w
                    || !is(
                        other,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(other, c"a".as_ptr().cast_mut());
                let b: V = pt(other, c"b".as_ptr().cast_mut());
                if dist(closest(from, a, b), from) > 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let at_a: bool = dist(a, from) < 0.5f64;
                let at_b: bool = dist(b, from) < 0.5f64;
                if !at_a && !at_b {
                    guide(&mut slide, from, a, b, end_limit(other));
                    connected = true;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ray: V = if (at_a as i32) != 0 { b } else { a };
                if !connected {
                    connected = true;
                }
                let mut branch: bool = false;
                let u: V = unit(sub(ray, from));
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        {
                            let t: *mut Json = at(walls, j);
                            if t == other
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: V = pt(t, c"a".as_ptr().cast_mut());
                            let y: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(from, x) >= 0.5f64 && dist(from, y) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let tip: V = if dist(from, x) < 0.5f64 { y } else { x };
                            let d: V = unit(sub(tip, from));
                            if fabs(cross(u, d)) >= 0.00872654f64 {
                                branch = true;
                            }
                        }
                        j += 1;
                    }
                }
                if !branch {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(walls) {
                        {
                            let t: *mut Json = at(walls, j);
                            if t == other
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let x: V = pt(t, c"a".as_ptr().cast_mut());
                            let y: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(from, x) >= 0.5f64 && dist(from, y) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let tip: V = if dist(from, x) < 0.5f64 { y } else { x };
                            let d: V = unit(sub(tip, from));
                            if fabs(cross(u, d)) < 0.00872654f64 && dot(u, d) < 0.0f64 {
                                guide(
                                    &mut slide,
                                    from,
                                    ray,
                                    tip,
                                    fmax(end_limit(t), end_limit(other)),
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if ((slide.held as i32) != 0
        || slide.lo > slide.hi
        || (!ctrl
            && (connected as i32) != 0
            && dist(target, from) < fmax(1.0f64, num(w, c"thickness".as_ptr().cast_mut()))))
    {
        return from;
    }
    if slide.found {
        let d: V = sub(target, pivot0);
        let den: f64 = cross(d, slide.axis);
        if !ctrl && fabs(den) > 1e-06f64 && fabs(cross(sub(pivot0, from), slide.axis)) > 0.01f64 {
            target = add(pivot0, mul(d, cross(sub(from, pivot0), slide.axis) / den));
        }
        let along0: f64 = clamp(dot(sub(target, from), slide.axis), slide.lo, slide.hi);
        target = add(from, mul(slide.axis, along0));
    }
    if dist(target, pivot0) < end_limit(w) {
        return from;
    }
    return precise_point(target);
}

#[no_mangle]
pub unsafe extern "C" fn wall_move_delta(
    w: *mut Json,
    raw: V,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> V {
    let mut n: V = perp(unit(vec(w)));
    let magnitude: f64 = if (alt as i32) != 0 {
        length(raw)
    } else {
        fabs(dot(n, raw))
    };
    if (!ctrl
        && (option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true) as i32) != 0
        && magnitude
            < clamp(
                number(app.prefs, c"snapRadius".as_ptr().cast_mut(), 12.0f64),
                1.0f64,
                80.0f64,
            ) / fmax(0.01f64, tool_zoom()))
    {
        return v(0.0f64, 0.0f64);
    }
    let grid: f64 = if (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
        clamp(
            number(
                app.prefs,
                c"grid".as_ptr().cast_mut(),
                if units(plan()) >= MM {
                    (10.0f64 / 25.4f64)
                } else {
                    1.0f64
                },
            ),
            0.001f64,
            12000.0f64,
        )
    } else {
        0.0625f64
    };
    if alt {
        if ctrl {
            return raw;
        }
        if option(app.prefs, c"angleSnaps".as_ptr().cast_mut(), true) {
            let angle: f64 = snap_rotation(atan2(raw.y, raw.x), false, shift);
            return precise_point(rotate(v(round(length(raw) / grid) * grid, 0.0f64), angle));
        }
        if fabs(cross(n, raw)) > fabs(dot(n, raw)) {
            n = perp(n);
        }
    }
    let amount: f64 = dot(n, raw);
    return mul(
        n,
        if (ctrl as i32) != 0 {
            amount
        } else {
            (round(amount / grid) * grid)
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn wall_grip_angle(
    w: *mut Json,
    start: V,
    end: V,
    ctrl: bool,
    shift: bool,
) -> f64 {
    let mid: V = mul(
        add(
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        ),
        0.5f64,
    );
    let a: V = sub(start, mid);
    let b: V = sub(end, mid);
    let dir: V = vec(w);
    if length(a) < 0.001f64 || length(b) < 0.001f64 {
        return 0.0f64;
    }
    let now: f64 = atan2(dir.y, dir.x);
    return remainder(
        snap_rotation(now + atan2(cross(a, b), dot(a, b)), ctrl, shift) - now,
        2.0f64 * 3.141592653589793f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn near_corner(hit: *mut *mut Json, pos: V) -> i32 {
    let w: *mut Json = *hit;
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    if w.is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || get(w, c"a".as_ptr().cast_mut()).is_null()
        || find_id(walls, id(w)) != w
        || (item_locked(w) as i32) != 0
        || dist(
            closest(
                pos,
                pt(w, c"a".as_ptr().cast_mut()),
                pt(w, c"b".as_ptr().cast_mut()),
            ),
            pos,
        ) > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
            + 1.0f64 / fmax(0.01f64, tool_zoom())
    {
        return 0;
    }
    let mut best: f64 = 8.0f64 / fmax(0.01f64, tool_zoom());
    let mut grip: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if !here(o)
                    || !get(o, c"curve".as_ptr().cast_mut()).is_null()
                    || (item_locked(o) as i32) != 0
                    || !object_visible(plan(), o, c"walls".as_ptr().cast_mut(), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            let q: V = pt(
                                o,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let d: f64 = dist(q, pos);
                            if d > best
                                || dist(
                                    q,
                                    closest(
                                        q,
                                        pt(w, c"a".as_ptr().cast_mut()),
                                        pt(w, c"b".as_ptr().cast_mut()),
                                    ),
                                ) > 0.5f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if d == best && grip != 0 && o != w {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*hit) = o;
                            grip = k + 1;
                            best = d;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return grip;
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
    }

    impl Drop for Plan {
        fn drop(&mut self) {
            unsafe { crate::drop(self.0) }
        }
    }

    /// A distinct wall handle. The index code never reads through it.
    fn handle(i: usize) -> *mut Json {
        (0x1000 + i * 0x10) as *mut Json
    }

    fn edit(lines: &[[f64; 4]]) -> WallEdit {
        let mut e = WallEdit::default();
        for (i, l) in lines.iter().enumerate() {
            e.segments.push(SegmentEdit {
                wall: handle(i),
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
        e.segments[0].wall = null_mut();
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
        assert_eq!(e.request(&[handle(0)], None), (true, 1));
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
        assert_eq!(e.request(&[handle(0)], Some(ends)), (false, 1));
        assert_eq!(e.request(&[handle(7)], Some(ends)), (true, 0));
    }

    #[test]
    fn tee_limits_the_openings_beside_it() {
        let mut e = edit(&[[0.0, 0.0, 200.0, 0.0], [100.0, 0.0, 100.0, 80.0]]);
        let mut cuts: Vec<OpeningRange> = [150.0, 30.0, 60.0]
            .iter()
            .map(|&offset| OpeningRange {
                o: null_mut(),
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
            assert_eq!(crt_search(&odd, |item| key.cmp(item)), Some(&key));
        }
        assert_eq!(crt_search(&odd, |item| 4.cmp(item)), None);
        assert_eq!(crt_search(&[] as &[i32], |item| 4.cmp(item)), None);
        let same = [(1, 'a'), (1, 'b'), (1, 'c'), (1, 'd')];
        assert_eq!(crt_search(&same, |item| 1.cmp(&item.0)), Some(&(1, 'b')));
        assert_eq!(
            crt_search(&same[..3], |item| 1.cmp(&item.0)),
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
    fn refit_keeps_an_opening_clear_of_a_tee() {
        let plan = Plan::new(&format!(
            r#"{{"walls":[{},{}],"openings":[{},{}]}}"#,
            wall("w1", (0.0, 0.0), (200.0, 0.0)),
            wall("w2", (100.0, 0.0), (100.0, 80.0)),
            opening("o1", "w1", 95.0),
            opening("o2", "gone", 10.0),
        ));
        unsafe {
            refit_openings(plan.0);
            let ops = get(plan.0, key(c"openings"));
            assert_eq!(count(ops), 1);
            assert_eq!(name(id(at(ops, 0))), b"o1");
            assert!((num(at(ops, 0), key(c"offset")) - 81.0).abs() < 1e-9);
            assert!((num(at(ops, 0), key(c"width")) - 30.0).abs() < 1e-9);
        }
    }

    #[test]
    fn refit_drops_openings_when_no_wall_is_left() {
        let plan = Plan::new(&format!(
            r#"{{"walls":[],"openings":[{},{}]}}"#,
            opening("o1", "w1", 95.0),
            opening("o2", "w1", 10.0),
        ));
        unsafe {
            refit_openings(plan.0);
            assert_eq!(count(get(plan.0, key(c"openings"))), 0);
        }
    }
}
