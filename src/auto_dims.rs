use crate::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString};

const MAX_AUTO_ROWS: usize = 4096;
const MAX_AUTO_EXTENSIONS: usize = 32768;

/// A batch borrows one immutable plan, the resolved style and the detected
/// graph. Only owned dimensions survive when the graph goes away.
struct DimFloor<'a> {
    p: PlanRef<'a>,
    style: PlanRef<'a>,
    loc: PlanRef<'a>,
    level: &'a CStr,
    faces: FaceView<'a>,
    walls: HashMap<*mut Json, PlanRef<'a>>,
    rows: Vec<json::Owned>,
    points: usize,
    limited: bool,
}

fn positive_axis(u: V) -> V {
    if u.x < -1e-9 || (u.x.abs() < 1e-9 && u.y < 0.) {
        mul(u, -1.)
    } else {
        u
    }
}

impl<'a> DimFloor<'a> {
    fn add_row(&mut self, mut row: json::Owned) {
        self.points = self
            .points
            .saturating_add(dimension_count(row.view()) as usize);
        if self.limited || self.rows.len() >= MAX_AUTO_ROWS || self.points > MAX_AUTO_EXTENSIONS {
            self.limited = true;
            return;
        }
        let mut edit = row.edit();
        edit.set_flag(c"auto", true);
        let exterior = edit.view().is(c"tool", c"auto-exterior");
        edit.set_text(c"autoKind", if exterior { c"exterior" } else { c"room" });
        self.rows.push(row);
    }
    fn wall(&self, edge: &Stretch) -> PlanRef<'a> {
        self.walls.get(&edge.wall).copied().unwrap_or_default()
    }
    fn corner(&self, q: V) -> Option<json::Owned> {
        let hit = dimension_snap(self.p, self.level, q, 0.75);
        hit.anchor.filter(|a| a.view().is(c"k", c"wend"))
    }
    fn opening_marks(&self, hits: &mut DimensionHits, edge: &Stretch, side: i32) {
        if !self.loc.flag(c"openings") {
            return;
        }
        let w = self.wall(edge);
        for o in self.p.field(c"openings").children() {
            if !o.is(c"wallId", w.id()) {
                continue;
            }
            let pos = w.along(o.num(c"offset"));
            if dist(pos, closest(pos, edge.a, edge.b)) > 0.1 {
                continue;
            }
            for j in -2i32..=2 {
                let key = match j.abs() {
                    2 => c"openRough",
                    1 => c"openSides",
                    _ => c"openCenters",
                };
                if !self.loc.flag(key) {
                    continue;
                }
                let allowance = if j.abs() == 2 { 1. } else { 0. };
                let anchor = opening_anchor(o, side, j.signum(), allowance);
                if let Some(point) = resolve_anchor(self.p, self.level, anchor.view(), None) {
                    hits.add(point, Some(anchor), j == 0)
                }
            }
        }
    }

    fn junctions(&self, hits: &mut DimensionHits, stretch: &Stretch, axis: V, normal: V) {
        let host = self.wall(stretch);
        let off = mul(normal, host.num(c"thickness") * 0.5);
        for (far, q) in [(false, stretch.a), (true, stretch.b)] {
            for e in self.faces.edges() {
                let wall = self.wall(e);
                if e.wall == stretch.wall || exterior_edge(wall, *e) != 0 {
                    continue;
                }
                let (end, other) = if dist(e.a, q) < 0.5 {
                    (false, e.b)
                } else if dist(e.b, q) < 0.5 {
                    (true, e.a)
                } else {
                    continue;
                };
                if dot(unit(sub(other, q)), normal) > -0.5 {
                    continue;
                }
                let (owner, b) = if dist(wall.point(if end { c"b" } else { c"a" }), q) < 0.5 {
                    (wall, end)
                } else {
                    (host, far)
                };
                for s in [-1., 0., 1.] {
                    let include = if s == 0. {
                        self.loc.flag(c"intCenters")
                    } else {
                        self.loc.flag(c"intPrimary") || self.loc.flag(c"intSecondary")
                    };
                    if !include {
                        continue;
                    }
                    let offset = add(off, mul(axis, s * wall.num(c"thickness") * 0.5));
                    let point = add(q, offset);
                    let mut anchor = wall_end_anchor(owner, b, 0);
                    anchor
                        .edit()
                        .set_point(c"off", sub(point, owner.point(if b { c"b" } else { c"a" })));
                    hits.add(point, Some(anchor), s == 0.);
                }
            }
        }
    }
    fn deck_offset(&self, u: V, n: V, lo: f64, hi: f64, outer: f64) -> f64 {
        let mut extra = 0.;
        for deck in self.p.field(c"decks").children() {
            let pts = deck.field(c"pts");
            if !deck.is(c"levelId", self.level) || pts.count() < 3 {
                continue;
            }
            let (mut a, mut b, mut c, mut d) = (1e12, -1e12, 1e12, -1e12);
            for point in pts.children() {
                let q = point.xy();
                let x = dot(q, u);
                let y = dot(q, n);
                a = fmin(a, x);
                b = fmax(b, x);
                c = fmin(c, y);
                d = fmax(d, y);
            }
            if b > lo + 1. && a < hi - 1. && c < outer + 24. && d > outer + 1. {
                extra = fmax(extra, d - outer)
            }
        }
        extra
    }
}

fn same_row(a: &DimensionHits, b: &DimensionHits, u: V) -> bool {
    a.items.len() == b.items.len()
        && a.items
            .iter()
            .zip(&b.items)
            .all(|(x, y)| dot(sub(x.p, y.p), u).abs() < 0.25)
}

#[derive(Copy, Clone, Default)]
struct Facade {
    a: V,
    b: V,
    n: V,
    ext: f64,
    used: bool,
}

fn on_facade(set: &[Facade], x: V) -> bool {
    set.iter().any(|e| dist(x, closest(x, e.a, e.b)) < 0.75)
}

impl DimFloor<'_> {
    fn exterior_row(&mut self, hits: &DimensionHits, u: V, n: V, base: f64) {
        if hits.limited {
            self.limited = true;
            return;
        }
        if let Some(row) = dimension_from_points(
            self.level,
            &hits.items,
            u,
            mul(n, base),
            c"auto-exterior",
            false,
            true,
        ) {
            self.add_row(row)
        }
    }

    fn exterior_side(&mut self, ring: PlanRef<'_>, set: &mut [Facade], n: V, principal: bool) {
        let u = positive_axis(perp(n));
        let mut lo = ring.at(0).xy();
        let mut hi = lo;
        let mut extent = -1e12;
        let reach = fmax(0., self.style.number(c"extReach", 120.));
        for point in ring.children() {
            let x = point.xy();
            extent = fmax(extent, dot(x, n));
            let a = dot(sub(x, lo), u);
            let b = dot(sub(x, hi), u);
            if a < -0.25 || (a.abs() < 0.25 && dot(sub(x, lo), n) > 0.) {
                lo = x
            }
            if b > 0.25 || (b.abs() < 0.25 && dot(sub(x, hi), n) > 0.) {
                hi = x
            }
        }
        let pushout = self.deck_offset(u, n, dot(lo, u), dot(hi, u), extent);
        crt_sort(set, |x, y| compare_measure(y.ext, x.ext));
        let mut i = 0;
        while i < set.len() && !self.limited {
            let mut end = i + 1;
            while end < set.len() && set[i].ext - set[end].ext <= reach + 0.5 {
                end += 1
            }
            let group = &set[i..end];
            let outer = if i > 0 {
                set[i].ext
            } else {
                fmax(extent, set[i].ext) + pushout
            };
            let mut base = outer + self.style.number(c"firstOffset", 40.);
            let overall = self.style.option(c"overall", true);
            let inner = self.style.option(c"inner", true);
            let mut corners = DimensionHits::default();
            let mut openings = DimensionHits::default();
            let mut all = DimensionHits::default();
            for edge in group {
                corners.add(edge.a, self.corner(edge.a), false);
                corners.add(edge.b, self.corner(edge.b), false);
            }
            for stretch in self.faces.edges() {
                let w = self.wall(stretch);
                let side = exterior_edge(w, *stretch);
                if side == 0 {
                    continue;
                }
                let outward = mul(perp(unit(w.direction())), side as f64);
                if dot(n, outward) < 0.9998 {
                    continue;
                }
                let face = add(
                    mul(add(stretch.a, stretch.b), 0.5),
                    mul(outward, w.num(c"thickness") * 0.5),
                );
                if !on_facade(group, face) {
                    continue;
                }
                self.junctions(&mut corners, stretch, u, n);
                self.opening_marks(&mut openings, stretch, side);
            }
            let origin = mul(n, base);
            corners.sort(origin, u, false);
            if !openings.items.is_empty() {
                for h in &corners.items {
                    openings.push(h.duplicate())
                }
                openings.sort(origin, u, false);
            }
            if i == 0 && principal && overall {
                all.add(lo, self.corner(lo), false);
                all.add(hi, self.corner(hi), false);
            }
            let sep = self.style.number(c"separation", 20.);
            if inner && !openings.items.is_empty() && !same_row(&openings, &corners, u) {
                self.exterior_row(&openings, u, n, base);
                base += sep;
            }
            if (inner && !same_row(&corners, &all, u))
                || (!inner && i == 0 && !principal && overall)
            {
                self.exterior_row(&corners, u, n, base);
                base += sep;
            }
            if !all.items.is_empty() {
                self.exterior_row(&all, u, n, base)
            }
            i = end;
        }
    }
}

fn straight_side(a: PlanRef<'_>, b: PlanRef<'_>, c: PlanRef<'_>) -> bool {
    let first: V = unit(sub(b.xy(), a.xy()));
    let next: V = unit(sub(c.xy(), b.xy()));
    return fabs(cross(first, next)) < 0.0001f64 && dot(first, next) > 0.0f64;
}

fn clean_boundary(mut ring: PlanEdit<'_>) {
    let vertices = ring.view();
    if vertices.kind() != ARRAY {
        return;
    }
    let mut kept = std::collections::VecDeque::new();
    for i in 0..vertices.count() {
        let q = vertices.at(i);
        if kept
            .back()
            .is_some_and(|&j| dist(vertices.at(j).xy(), q.xy()) < 0.05)
        {
            continue;
        }
        while kept.len() >= 2 {
            let n = kept.len();
            if !straight_side(vertices.at(kept[n - 2]), vertices.at(kept[n - 1]), q) {
                break;
            }
            kept.pop_back();
        }
        kept.push_back(i);
    }
    // Clean up the seam only while three vertices can still survive.
    while kept.len() > 3 {
        let n = kept.len();
        let last = vertices.at(kept[n - 1]);
        let first = vertices.at(kept[0]);
        if dist(last.xy(), first.xy()) < 0.05
            || straight_side(vertices.at(kept[n - 2]), last, first)
        {
            kept.pop_back();
        } else if straight_side(last, first, vertices.at(kept[1])) {
            kept.pop_front();
        } else {
            break;
        }
    }
    ring.retain_indices(kept);
}

fn facade_edges(ring: PlanRef<'_>) -> Option<(Vec<Facade>, V)> {
    let m = ring.count();
    let mut edges = Vec::new();
    edges.try_reserve_exact(m as usize).ok()?;
    let mut main_axis = V::default();
    let mut longest = 0.;
    for i in 0..m {
        let a = ring.at(i).xy();
        let b = ring.at((i + 1) % m).xy();
        let n = perp(unit(sub(a, b)));
        if dist(a, b) > longest {
            longest = dist(a, b);
            main_axis = n;
        }
        edges.push(Facade {
            a,
            b,
            n,
            ext: dot(a, n),
            used: false,
        });
    }
    Some((edges, main_axis))
}

fn group_facades(
    edges: &mut [Facade],
    axis: V,
    mut visit: impl FnMut(&mut [Facade], V, bool) -> bool,
) -> bool {
    let mut group = Vec::new();
    if group.try_reserve_exact(edges.len()).is_err() {
        return false;
    }
    for i in 0..edges.len() {
        if edges[i].used {
            continue;
        }
        let n = edges[i].n;
        group.clear();
        for e in &mut edges[i..] {
            if !e.used && dot(e.n, n) > 0.9998 {
                e.used = true;
                group.push(Facade {
                    ext: dot(e.a, n),
                    ..*e
                });
            }
        }
        let principal = cross(axis, n).abs() < 0.01 || dot(axis, n).abs() < 0.01;
        if !visit(&mut group, n, principal) {
            return false;
        }
    }
    true
}

fn exterior_polygon(floor: &mut DimFloor<'_>, mut boundary: json::Owned) {
    clean_boundary(boundary.edit());
    let ring = boundary.view();
    if floor.limited
        || ring.count() < 3
        || ring_signed_area(ring).abs() < floor.style.number(c"minArea", 144.)
    {
        return;
    }
    let Some((mut edges, axis)) = facade_edges(ring) else {
        floor.limited = true;
        return;
    };
    if !group_facades(&mut edges, axis, |group, n, principal| {
        floor.exterior_side(ring, group, n, principal);
        !floor.limited
    }) {
        floor.limited = true;
    }
}

fn room_hit<'a>(
    faces: FaceView<'_>,
    room: i32,
    q: V,
    dir: V,
    resolve: &impl Fn(*mut Json) -> PlanRef<'a>,
) -> Option<DimensionHit> {
    let points = faces.corners(room);
    let mut nearest = None;
    let mut best = 1e16;
    for (i, (&a, &b)) in points.iter().zip(points.iter().cycle().skip(1)).enumerate() {
        let d = sub(b, a);
        let det = cross(dir, d);
        if det.abs() < 1e-8 {
            continue;
        }
        let diff = sub(a, q);
        let t = cross(diff, d) / det;
        let s = cross(diff, dir) / det;
        if t > 1e-6 && t < best && (-1e-6..=1. + 1e-6).contains(&s) {
            best = t;
            nearest = Some(i);
        }
    }
    let key = *faces.boundary_edges(room).get(nearest?)?;
    let (edge, _, _) = faces.directed(key)?;
    let point = add(q, mul(dir, best));
    let side = if key & 1 != 0 { -1 } else { 1 };
    let wall = resolve(edge.wall);
    Some(DimensionHit::new(
        point,
        Some(wall_face_anchor(wall, point, side)),
        false,
    ))
}

pub(crate) fn room_span<'a>(
    level: &std::ffi::CStr,
    faces: FaceView<'_>,
    room: i32,
    q: V,
    axis: V,
    resolve: impl Fn(*mut Json) -> PlanRef<'a>,
) -> Option<json::Owned> {
    if !contains(faces.corners(room), q) {
        return None;
    }
    let hits = [
        room_hit(faces, room, q, mul(axis, -1.), &resolve)?,
        room_hit(faces, room, q, axis, &resolve)?,
    ];
    dimension_from_points(level, &hits, axis, q, c"interior", false, false)
}

/// # Safety
/// The caller lends a terminated name, the detected room arrays and
/// all referenced walls. The returned row is independently owned.
#[no_mangle]
pub unsafe extern "C" fn room_span_dim(
    level: *mut i8,
    faces: *mut Faces,
    room: i32,
    q: V,
    u: V,
) -> *mut Json {
    if level.is_null() {
        return null_mut();
    }
    let faces = unsafe { FaceView::from_raw(faces) };
    let level = unsafe { std::ffi::CStr::from_ptr(level) };
    room_span(level, faces, room, q, u, |wall| unsafe {
        PlanRef::from_raw(wall)
    })
    .map_or(null_mut(), json::Owned::into_raw)
}

// Keep the byte limits used by older drawings and drop a partial UTF-8
// character at the cut, preserving the separator and suffix that follow it.
fn prefix(value: &CStr, bytes: usize) -> String {
    let data = value.to_bytes();
    data[..bytes.min(data.len())]
        .utf8_chunks()
        .map(|c| c.valid())
        .collect()
}

fn room_key(level: &CStr, label: V) -> CString {
    let key = format!(
        "auto:{}:{:.0},{:.0}",
        prefix(level, 200),
        floor(label.x + 0.5),
        floor(label.y + 0.5)
    );
    CString::new(&key.as_bytes()[..key.len().min(255)]).unwrap_or_default()
}

fn duplicate_room_row(rows: &[json::Owned], hits: &DimensionHits, u: V) -> bool {
    rows.iter().any(|row| {
        let d = row.view();
        dimension_count(d) as usize == hits.items.len()
            && dot(dimension_axis(d), u).abs() >= 0.9999
            && hits
                .items
                .iter()
                .enumerate()
                .all(|(k, hit)| dot(sub(dimension_point(d, k as i32), hit.p), u).abs() <= 0.05)
    })
}

impl<'a> DimFloor<'a> {
    fn room_anchor(&self, run: &[(&Stretch, i32)], q: V) -> Option<json::Owned> {
        let near = |anchor: &json::Owned| {
            resolve_anchor(self.p, self.level, anchor.view(), None)
                .is_some_and(|x| dist(q, x) < 0.75)
        };
        for &(edge, side) in run {
            let wall = self.wall(edge);
            for end in [false, true] {
                let anchor = wall_end_anchor(wall, end, side);
                if near(&anchor) {
                    return Some(anchor);
                }
            }
        }
        for &(edge, _) in run {
            let host = self.wall(edge);
            let a = host.point(c"a");
            let b = host.point(c"b");
            for w in self.p.field(c"walls").children() {
                if w.same_node(host) || !w.is(c"levelId", self.level) {
                    continue;
                }
                for (end, point) in [(false, w.point(c"a")), (true, w.point(c"b"))] {
                    if dist(point, a) <= 0.5
                        || dist(point, b) <= 0.5
                        || dist(point, closest(point, a, b)) > 0.5
                        || dist(q, point)
                            > 8. * fmax(w.num(c"thickness"), host.num(c"thickness")) + 0.75
                    {
                        continue;
                    }
                    for side in [1, -1] {
                        let anchor = wall_end_anchor(w, end, side);
                        if near(&anchor) {
                            return Some(anchor);
                        }
                    }
                }
            }
        }
        let &(edge, side) = run.first()?;
        Some(wall_face_anchor(self.wall(edge), q, side))
    }

    fn room_run(&mut self, index: i32, first: usize, len: usize, prior: usize) {
        let Some(room) = self.faces.room(index) else {
            return;
        };
        let corners = self.faces.corners(index);
        let boundary = self.faces.boundary_edges(index);
        if corners.is_empty()
            || corners.len() != boundary.len()
            || first >= corners.len()
            || len > corners.len()
        {
            self.limited = true;
            return;
        }
        let a = corners[first];
        let b = corners[(first + len) % corners.len()];
        if dist(a, b) < 24. {
            return;
        }
        let dir = unit(sub(b, a));
        let u = positive_axis(dir);
        let mut inward = perp(dir);
        let mid = mul(add(a, b), 0.5);
        if !contains(corners, add(mid, inward)) {
            inward = mul(inward, -1.)
        }
        let depth = corners
            .iter()
            .fold(0., |d, &q| fmax(d, dot(sub(q, a), inward)));
        let offset = self.style.number(c"roomOffset", 18.);
        let mut off = fmin(offset, depth * 0.25);
        let size = self.style.number(c"textSize", 6.);
        let outside = self.style.is(c"roomLinePos", c"outside");
        let tag = self.p.field(c"roomTags").resolve_child(room.tag);
        let name = tag.text(c"name");
        let hw = fmax(15. * 3.6, name.count_bytes() as f64 * 5.4) * 0.5 + 2.;
        let hh = if name.is_empty() { 12. } else { 21. } * 0.675 + 1.;
        let along = u.x.abs() * hw + u.y.abs() * hh;
        let across = inward.x.abs() * hw + inward.y.abs() * hh;
        if !outside && dot(sub(room.label, mid), u).abs() < dist(a, b) * 0.5 + along {
            let available = dot(sub(room.label, a), inward) - across - 3.;
            off = fmin(off, fmax(size * 1.5, available))
        }
        let line = add(a, mul(inward, if outside { -offset } else { off }));
        let mut run = Vec::with_capacity(len);
        for &key in boundary.iter().cycle().skip(first).take(len) {
            let Some((edge, _, _)) = self.faces.directed(key) else {
                self.limited = true;
                return;
            };
            run.push((edge, if key & 1 != 0 { -1 } else { 1 }));
        }
        let mut hits = DimensionHits::default();
        for (i, &(edge, side)) in run.iter().enumerate() {
            if i == 0 {
                hits.add(a, self.room_anchor(&run, a), false)
            }
            if i + 1 == len {
                hits.add(b, self.room_anchor(&run, b), false)
            }
            self.opening_marks(&mut hits, edge, side);
        }
        hits.sort(line, u, false);
        if hits.limited {
            self.limited = true;
            return;
        }
        if hits.items.len() < 2 || duplicate_room_row(&self.rows[prior..], &hits, u) {
            return;
        }
        let Some(mut row) =
            dimension_from_points(self.level, &hits.items, u, line, c"auto-room", false, false)
        else {
            return;
        };
        let mut d = row.edit();
        d.set_point(c"autoAt", room.label);
        if tag.id().is_empty() {
            d.set_text(c"autoRoom", &room_key(self.level, room.label));
        } else {
            d.set_text(c"autoRoom", tag.id())
        }
        if !self.style.is(c"textPos", c"centered") {
            let up = mul(perp(u), if u.x.abs() < 1e-9 { 1. } else { -1. });
            d.set_text(
                c"textPos",
                if dot(up, inward) < 0. {
                    c"above"
                } else {
                    c"below"
                },
            );
        }
        self.add_row(row);
    }

    fn room_rows(&mut self, index: i32) {
        let points = self.faces.corners(index);
        let n = points.len();
        if n < 3 {
            return;
        }
        let prior = self.rows.len();
        let direction = |i: usize| unit(sub(points[(i + 1) % n], points[i % n]));
        let mut i = 0;
        while i < n && !self.limited {
            let u = direction(i);
            if dot(u, direction(i + n - 1)) > 0.999999 {
                i += 1;
                continue;
            }
            let mut len = 1;
            while len < n && dot(u, direction(i + len)) > 0.999999 {
                len += 1
            }
            self.room_run(index, i, len, prior);
            i += len;
        }
    }

    fn requested_rooms(&self, locations: PlanRef<'_>) -> Option<Vec<bool>> {
        if locations.is_null() {
            return None;
        }
        let rooms = self.faces.rooms();
        let mut active = vec![false; rooms.len()];
        let tags = self.p.field(c"roomTags");
        for point in locations.children() {
            let tag = point.text(c"room");
            let index = if tag.is_empty() {
                None
            } else {
                rooms
                    .iter()
                    .position(|r| tags.resolve_child(r.tag).id() == tag)
            };
            let index = index.or_else(|| usize::try_from(self.faces.room_at(point.xy())).ok());
            if let Some(slot) = index.and_then(|i| active.get_mut(i)) {
                *slot = true
            }
        }
        Some(active)
    }
}

fn room_target(d: PlanRef<'_>, where_: PlanRef<'_>, generated: PlanRef<'_>) -> bool {
    !generated.field(d.text(c"autoRoom")).is_null() || {
        let at = d.field(c"autoAt");
        !at.is_null() && where_.children().any(|p| dist(p.xy(), at.xy()) < 1.0)
    }
}

fn locate_style(rooms: bool) -> &'static CStr {
    if rooms {
        c"locate.autoRoom"
    } else {
        c"locate.autoExterior"
    }
}

fn signature(p: PlanRef<'_>, level: &CStr, rooms: bool) -> (CString, CString) {
    let key = format!(
        "{}:{}",
        prefix(level, 240),
        if rooms { "room" } else { "ext" }
    );
    let mut h = 0;
    let walls = p.field(c"walls");
    for group in [c"walls", c"openings", c"decks", c"roomTags"] {
        for row in p.field(group).children() {
            let owner = if group == c"openings" {
                walls.find_id(row.text(c"wallId"))
            } else {
                row
            };
            if !owner.is(c"levelId", level) {
                continue;
            }
            for key in [
                c"id",
                c"a",
                c"b",
                c"thickness",
                c"noRoomDef",
                c"kind",
                c"wallId",
                c"offset",
                c"width",
                c"pts",
                c"name",
                c"type",
                c"at",
            ] {
                h = row.field(key).stamp(h);
            }
        }
    }
    let style = p.settings().field(c"dimStyle");
    for key in [
        c"firstOffset",
        c"separation",
        c"extReach",
        c"overall",
        c"inner",
        c"minArea",
        c"roomOffset",
        c"roomLinePos",
        c"roomMinArea",
        c"textSize",
        c"textPos",
    ] {
        h = style.field(key).stamp(h);
    }
    h = style.property(locate_style(rooms)).stamp(h);
    (
        CString::new(key).unwrap_or_default(),
        CString::new(format!("{h:x}")).unwrap_or_default(),
    )
}

/// These rows and indices are prepared in one pass. A drawing that exceeds
/// the supported limits keeps its previous dimensions and refresh signature.
struct AutomaticDimensions {
    rows: Vec<json::Owned>,
    remove: Vec<i32>,
    level: CString,
    key: CString,
    stamp: CString,
}

impl AutomaticDimensions {
    fn prepare(
        lib: PlanRef<'_>,
        p: PlanRef<'_>,
        level: &CStr,
        rooms: bool,
        locations: PlanRef<'_>,
        replace_all: bool,
    ) -> Option<Self> {
        if p.field(c"levels").find_id(level).is_null() {
            return None;
        }
        let (graph, boundaries) = detect_rooms(p, level);
        if graph.limited() {
            return None;
        }
        let style = dimension_defaults(lib, p);
        let mut floor = DimFloor {
            p,
            level,
            style: style.view(),
            loc: style.view().property(locate_style(rooms)),
            faces: FaceView::detected(&graph),
            walls: p
                .field(c"walls")
                .children()
                .map(|w| (w.as_ptr().cast_mut(), w))
                .collect(),
            rows: Vec::new(),
            points: 0,
            limited: false,
        };
        if rooms {
            let active = floor.requested_rooms(locations);
            let min_area = floor.style.number(c"roomMinArea", 2880.);
            for (i, room) in graph.rooms().iter().enumerate() {
                if active.as_ref().map_or(room.area >= min_area, |a| a[i]) {
                    floor.room_rows(i as i32);
                    if floor.limited {
                        return None;
                    }
                }
            }
        } else {
            for ring in boundaries {
                exterior_polygon(&mut floor, owned_ring(ring));
                if floor.limited {
                    return None;
                }
            }
        }
        let mut generated = json::Owned::empty_object();
        if rooms && !replace_all {
            for row in &floor.rows {
                generated
                    .edit()
                    .set_flag(row.view().text(c"autoRoom"), true);
            }
        }
        let list = p.field(c"dimensions");
        let remove = (0..list.count())
            .rev()
            .filter(|&index| {
                let d = list.at(index);
                if !d.flag(c"auto") || !d.is(c"levelId", level) {
                    return false;
                }
                if !rooms {
                    return d.is(c"autoKind", c"exterior") || d.is(c"tool", c"auto-exterior");
                }
                let interior =
                    (!replace_all || locations.is_null()) && d.is(c"autoKind", c"interior");
                (d.is(c"autoKind", c"room") || interior)
                    && (replace_all || room_target(d, locations, generated.view()))
            })
            .collect();
        let (key, stamp) = signature(p, level, rooms);
        Some(Self {
            remove,
            rows: floor.rows,
            level: level.to_owned(),
            key,
            stamp,
        })
    }

    fn apply(self, plan: &mut PlanEdit<'_>) -> i32 {
        let count = self.rows.len() as i32;
        for index in self.remove {
            clear_row_layer(plan, c"dimensions", index);
            plan.field(c"dimensions").remove(index);
        }
        for row in self.rows {
            plan.append_entity(c"dimensions", Some(&self.level))
                .merge(row)
        }
        plan.field(c"settings")
            .ensure_object(c"autoDimSig")
            .set_text(&self.key, &self.stamp);
        count
    }
}

pub(crate) fn automatic_dimensions(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    floor: i32,
    rooms: bool,
    locations: PlanRef<'_>,
) -> i32 {
    let p = drawing.view();
    let level = p.field(c"levels").at(floor);
    if level.is_null() {
        return -1;
    }
    let Some(batch) =
        AutomaticDimensions::prepare(lib, p, level.id(), rooms, locations, locations.is_null())
    else {
        return -1;
    };
    batch.apply(&mut drawing)
}

/// # Safety
/// The editor lends a readable catalog, drawing, level name and optional
/// location list. The drawing must be exclusively editable on success.
/// The level and locations may be borrowed from the drawing itself.
#[no_mangle]
pub unsafe extern "C" fn auto_dimensions(
    p: *mut Json,
    level: *mut i8,
    rooms: bool,
    locations: *mut Json,
) -> i32 {
    if level.is_null() || (!editor_available() && !rendering_copy()) {
        return -1;
    }
    let Some(batch) = (unsafe {
        AutomaticDimensions::prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            CStr::from_ptr(level),
            rooms,
            PlanRef::from_raw(locations),
            locations.is_null(),
        )
    }) else {
        return -1;
    };
    batch.apply(&mut unsafe { PlanEdit::from_raw(p) })
}

enum RefreshTargets {
    Exterior,
    Rooms(json::Owned),
}

fn refresh_locations(p: PlanRef<'_>, level: &CStr, rooms: bool) -> Option<RefreshTargets> {
    let kind = if rooms { c"room" } else { c"exterior" };
    let mut points = Vec::<V>::new();
    let mut locations = json::Owned::empty_array();
    for row in p.field(c"dimensions").children() {
        if !row.flag(c"auto") || !row.is(c"levelId", level) || !row.is(c"autoKind", kind) {
            continue;
        }
        if !rooms {
            return Some(RefreshTargets::Exterior);
        }
        if !row.has(c"autoAt") {
            continue;
        }
        let pt = row.point(c"autoAt");
        if points.len() >= MAX_AUTO_ROWS {
            break;
        }
        if points.iter().any(|&q| dist(q, pt) < 1.) {
            continue;
        }
        points.push(pt);
        let mut target = owned_point(pt);
        target.edit().set_text(c"room", row.text(c"autoRoom"));
        locations.edit().append_owned(target);
    }
    (!points.is_empty()).then_some(RefreshTargets::Rooms(locations))
}

pub(crate) fn refresh_automatic(lib: PlanRef<'_>, plan: &mut PlanEdit<'_>) {
    let p = plan.view();
    let stamps = p.settings().field(c"autoDimSig");
    if p.field(c"dimensions").count() == 0 && stamps.count() == 0 {
        return;
    }
    let levels: Vec<_> = p
        .field(c"levels")
        .children()
        .map(|level| level.id().to_owned())
        .collect();
    let prefixes: Vec<_> = levels
        .iter()
        .map(|s| format!("{}:", prefix(s, 240)))
        .collect();
    let mut stamps = plan.field(c"settings").into_field(c"autoDimSig");
    for i in (0..stamps.view().count()).rev() {
        let keep = stamps.view().at(i).key().is_some_and(|key| {
            prefixes
                .iter()
                .any(|s| key.to_bytes().starts_with(s.as_bytes()))
        });
        if !keep {
            stamps.remove(i)
        }
    }
    for level in levels {
        for (rooms, enabled) in [(false, c"autoRefresh"), (true, c"roomAutoRefresh")] {
            let p = plan.view();
            if !p.settings().field(c"dimStyle").option(enabled, true) {
                continue;
            }
            let Some(targets) = refresh_locations(p, &level, rooms) else {
                continue;
            };
            let (key, stamp) = signature(p, &level, rooms);
            if p.settings().field(c"autoDimSig").is(&key, &stamp) {
                continue;
            }
            let locations = match &targets {
                RefreshTargets::Exterior => PlanRef::empty(),
                RefreshTargets::Rooms(points) => points.view(),
            };
            if let Some(batch) =
                AutomaticDimensions::prepare(lib, p, &level, rooms, locations, true)
            {
                batch.apply(plan);
            }
        }
    }
}

/// # Safety
/// The active catalog remains readable and the drawing is exclusively
/// editable for the whole refresh.
#[no_mangle]
pub unsafe extern "C" fn refresh_dimensions(p: *mut Json) {
    if !editor_available() && !rendering_copy() {
        return;
    }
    unsafe {
        refresh_automatic(
            PlanRef::from_raw(scene_library().data),
            &mut PlanEdit::from_raw(p),
        )
    }
}

#[cfg(test)]
mod facade_tests {
    use super::*;
    #[test]
    fn limits_preserve_the_previous_dimensions_and_signatures() {
        let mut plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L"}],
            "settings":{"autoDimSig":{"L:room":"keep"}},
            "dimensions":[{"id":"existing","levelId":"L","auto":true,"autoKind":"room"}],
            "walls":[]}"#,
        )
        .unwrap();
        let wall = json::Owned::from_bytes(br#"{"levelId":"L","a":{},"b":{"x":42}}"#).unwrap();
        let mut walls = plan.edit().into_field(c"walls");
        for _ in 0..8193 {
            assert!(walls.append_owned(wall.view().duplicate().unwrap()));
        }
        let stamp = plan.view().stamp(0);
        for index in [-1, 0, 1] {
            assert_eq!(
                automatic_dimensions(PlanRef::empty(), plan.edit(), index, true, PlanRef::empty()),
                -1
            );
            assert_eq!(plan.view().stamp(0), stamp);
        }
    }

    #[test]
    fn selection_and_refresh_only_replace_their_own_rows() {
        let plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L"}],"settings":{},"dimensions":[
            {"levelId":"L","auto":true,"autoKind":"room","autoAt":{"x":10}},
            {"levelId":"L","auto":true,"autoKind":"room","autoAt":{"x":40}},
            {"levelId":"L","auto":true,"autoKind":"interior","autoAt":{"x":10}},
            {"levelId":"L","auto":true,"autoKind":"exterior"},
            {"levelId":"other","auto":true,"autoKind":"room","autoAt":{"x":10}},
            {"levelId":"L","autoAt":{"x":10}}]}"#,
        )
        .unwrap();
        let target = json::Owned::from_bytes(br#"[{"x":10}]"#).unwrap();
        let prepare = |where_, replace| {
            AutomaticDimensions::prepare(PlanRef::empty(), plan.view(), c"L", true, where_, replace)
                .unwrap()
                .remove
        };
        assert_eq!(prepare(target.view(), false), [2, 0]);
        assert_eq!(prepare(target.view(), true), [1, 0]);
        assert_eq!(prepare(PlanRef::empty(), true), [2, 1, 0]);
    }

    #[test]
    fn long_level_keys_keep_utf8_boundaries_and_suffixes() {
        let long = CString::new(format!("{}{}", "x".repeat(199), "山".repeat(20))).unwrap();
        let key = room_key(&long, v(11.9, -3.5));
        assert!(key.to_str().unwrap().ends_with(":12,-3"));
        assert_eq!(key.count_bytes(), 5 + 199 + 6);
        let (signature_key, _) = signature(PlanRef::empty(), &long, true);
        assert!(signature_key.to_str().unwrap().ends_with(":room"));
        assert!(signature_key.count_bytes() <= 245);
    }

    #[test]
    fn boundary_reduces_straights_across_the_seam_without_replacing_corners() {
        let mut ring = json::Owned::from_bytes(
            br#"[
            {"x":1,"y":0},{"x":2,"y":0,"id":"corner"},{"x":2,"y":0.02},
            {"x":2,"y":1},{"x":2,"y":2},{"x":0,"y":2},
            {"x":0,"y":0},{"x":1,"y":0}]"#,
        )
        .unwrap();
        let corner = ring.view().at(1).as_ptr();
        clean_boundary(ring.edit());
        assert_eq!(ring.view().count(), 4);
        assert_eq!(ring.view().at(0).as_ptr(), corner);
        assert_eq!(ring.view().at(0).id(), c"corner");
        let stamp = ring.view().stamp(0);
        clean_boundary(ring.edit());
        assert_eq!(ring.view().stamp(0), stamp);
    }

    #[test]
    fn parallel_walls_group_by_outward_direction() {
        let mut edges = [v(0., 1.), v(1., 0.), v(0., 1.), v(0., -1.)].map(|n| Facade {
            n,
            ..Default::default()
        });
        let mut sizes = Vec::new();
        assert!(group_facades(
            &mut edges,
            v(0., 1.),
            |group, _, principal| {
                assert!(principal);
                sizes.push(group.len());
                true
            }
        ));
        assert_eq!(sizes, [2, 1, 1]);
    }
}
