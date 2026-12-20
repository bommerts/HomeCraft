use crate::*;
use std::ffi::CStr;
const BASE_SEGMENTS: i32 = 8192;
const BASE_PIERS: i32 = 8192;
const OUTSIDE: i32 = 0;
const ROOM: i32 = 1;
const GARAGE: i32 = 2;
#[derive(Copy, Clone, Default)]
struct Support {
    pub a: V,
    pub b: V,
    pub dir: V,
    pub shift: V,
    pub ends: [V; 2],
    pub group: usize,
    pub exterior: bool,
    pub garage: bool,
    pub used: bool,
    pub through: [bool; 2],
}
fn rounded(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

fn precise(p: V) -> V {
    return v(rounded(p.x), rounded(p.y));
}

/// One room boundary, reduced to the facts the support layout needs.
/// Sides are OUTSIDE, ROOM or GARAGE.
#[derive(Copy, Clone)]
struct BoundaryEdge {
    a: V,
    b: V,
    left: i32,
    right: i32,
    bearing: bool,
    thickness: f64,
}

fn side_kind(profiles: RoomProfiles<'_>, tags: PlanRef<'_>, room: &Room) -> i32 {
    let kind = profiles.kind(tags.resolve_child(room.tag));
    if !building_kind(kind) {
        OUTSIDE
    } else if kind == c"garage" {
        GARAGE
    } else {
        ROOM
    }
}

/// Resolve opaque edge and room identities against this drawing. One room
/// classification serves every adjacent footing.
fn boundary_edges(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    faces: FaceView<'_>,
) -> Vec<BoundaryEdge> {
    let profiles = RoomProfiles::new(library, library, plan);
    let tags = plan.field(c"roomTags");
    let kinds: Vec<_> = faces
        .rooms()
        .iter()
        .map(|room| side_kind(profiles, tags, room))
        .collect();
    let side = |index: i32| kinds.get(index as usize).copied().unwrap_or(OUTSIDE);
    let walls = plan.field(c"walls");
    faces
        .edges()
        .iter()
        .filter_map(|e| {
            let wall = walls.resolve_child(e.wall);
            if wall.is_null() {
                return None;
            }
            let left = side(e.left);
            let right = side(e.right);
            Some(BoundaryEdge {
                a: e.a,
                b: e.b,
                left,
                right,
                bearing: left == ROOM && right == ROOM && wall.flag(c"bearingFooting"),
                thickness: if left == OUTSIDE || right == OUTSIDE {
                    wall.num(c"thickness")
                } else {
                    0.
                },
            })
        })
        .collect()
}

fn root_segment(lines: &mut [Support], mut i: usize) -> usize {
    while lines[i].group != i {
        lines[i].group = lines[lines[i].group].group;
        i = lines[i].group;
    }
    return i;
}

fn touch(a: V, b: V) -> bool {
    return dist(a, b) < 0.05f64;
}

/// Finds the lines ending near a point. Small sets skip the hash and list
/// every line, larger sets list the lines in the surrounding cells.
#[derive(Default)]
struct Endpoints {
    heads: Vec<i32>,
    next: Vec<i32>,
    items: Vec<usize>,
    seen: Vec<bool>,
    mask: u32,
}
fn endpoint_cell(value: f64) -> i32 {
    return floor(clamp(value, -1000000000.0f64, 1000000000.0f64)) as i32;
}

impl Endpoints {
    fn new(lines: &[Support]) -> Self {
        let n: usize = lines.len();
        if n < 32 {
            return Self {
                items: (0..n).collect(),
                ..Default::default()
            };
        }
        let mut bins: usize = 64;
        while bins < 4 * n {
            bins *= 2;
        }
        let mut e = Self {
            heads: vec![-1i32; bins],
            next: vec![-1i32; n * 2],
            items: Vec::with_capacity(n),
            seen: vec![false; n],
            mask: (bins - 1) as u32,
        };
        for (i, s) in lines.iter().enumerate() {
            e.link(i * 2, s.a);
            e.link(i * 2 + 1, s.b);
        }
        return e;
    }

    fn hashed(&self) -> bool {
        return !self.heads.is_empty();
    }

    fn bin(&self, x: i32, y: i32) -> usize {
        return (((x as u32).wrapping_mul(73856093u32) ^ (y as u32).wrapping_mul(19349663u32))
            & self.mask) as usize;
    }

    fn link(&mut self, slot: usize, q: V) {
        let key: usize = self.bin(endpoint_cell(q.x), endpoint_cell(q.y));
        self.next[slot] = self.heads[key];
        self.heads[key] = slot as i32;
    }

    /// Moves one end of a line (slot = line * 2 + end) to a new position.
    fn relink(&mut self, slot: usize, old: V, q: V) {
        if !self.hashed() {
            return;
        }
        let key: usize = self.bin(endpoint_cell(old.x), endpoint_cell(old.y));
        if self.heads[key] == slot as i32 {
            self.heads[key] = self.next[slot];
        } else {
            let mut k: i32 = self.heads[key];
            while k >= 0 {
                let following: i32 = self.next[k as usize];
                if following == slot as i32 {
                    self.next[k as usize] = self.next[slot];
                    break;
                }
                k = following;
            }
        }
        self.link(slot, q);
    }

    /// Leaves the candidate lines in `items`, in ascending order.
    fn near(&mut self, p: V, other: Option<V>) {
        if !self.hashed() {
            return;
        }
        for &i in &self.items {
            self.seen[i] = false;
        }
        self.items.clear();
        for q in std::iter::once(p).chain(other) {
            let x0: i32 = endpoint_cell(q.x - 0.051f64);
            let x1: i32 = endpoint_cell(q.x + 0.051f64);
            let y0: i32 = endpoint_cell(q.y - 0.051f64);
            let y1: i32 = endpoint_cell(q.y + 0.051f64);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    let mut k: i32 = self.heads[self.bin(x, y)];
                    while k >= 0 {
                        let i: usize = (k / 2) as usize;
                        if !self.seen[i] {
                            self.seen[i] = true;
                            self.items.push(i);
                        }
                        k = self.next[k as usize];
                    }
                }
            }
        }
        self.items.sort_unstable();
    }
}

fn connect(s: &Support, t: &Support) -> bool {
    return touch(s.a, t.a) || touch(s.a, t.b) || touch(s.b, t.a) || touch(s.b, t.b);
}

/// A generated wall. A straight run is not merged across one of its ends.
#[derive(Copy, Clone)]
struct Break {
    a: V,
    b: V,
    axis: V,
}

fn has_break(breaks: &[Break], q: V, axis: V) -> bool {
    return breaks
        .iter()
        .any(|w| fabs(cross(w.axis, axis)) < 0.001f64 && (touch(w.a, q) || touch(w.b, q)));
}

/// Every slot of a list in order. Empty slots read as missing nodes.
fn items<'a>(list: PlanRef<'a>) -> impl Iterator<Item = PlanRef<'a>> {
    return (0..list.count()).map(move |i| list.at(i));
}

fn ring_points(pts: PlanRef<'_>) -> Vec<V> {
    return items(pts).map(PlanRef::xy).collect();
}

fn level_breaks(p: PlanRef<'_>, level: PlanRef<'_>) -> Vec<Break> {
    return items(p.field(c"walls"))
        .filter(|w| w.is(c"levelId", level.id()) && w.flag(c"foundationAuto"))
        .map(|w| Break {
            a: w.point(c"a"),
            b: w.point(c"b"),
            axis: unit(w.direction()),
        })
        .collect();
}

// Plain joints are removed from the calculation itself. For generated walls
// only (`breaks` given), a straight line may also continue past branches on
// one side.

fn join_lines(lines: &mut Vec<Support>, breaks: Option<&[Break]>) {
    let mut ends: Endpoints = Endpoints::new(lines);
    for i in 0..lines.len() {
        if lines[i].used {
            continue;
        }
        for end in 0..2usize {
            loop {
                let s: Support = lines[i];
                let q: V = if end != 0 { s.b } else { s.a };
                let mut other_end: V = V::default();
                let mut continuation: Option<usize> = None;
                let mut sides: i32 = 0;
                ends.near(q, None);
                for k in 0..ends.items.len() {
                    let j: usize = ends.items[k];
                    let t: Support = lines[j];
                    if j == i || t.used || (!touch(t.a, q) && !touch(t.b, q)) {
                        continue;
                    }
                    let other: V = if touch(t.a, q) { t.b } else { t.a };
                    let side: f64 = cross(s.dir, sub(other, q));
                    if fabs(cross(s.dir, t.dir)) < 0.001f64 && fabs(side) < 0.01f64 {
                        if continuation.is_some()
                            || dot(sub(other, q), s.dir) * (if end != 0 { 1.0f64 } else { -1.0f64 })
                                <= 0.0f64
                        {
                            continuation = None;
                            break;
                        }
                        other_end = other;
                        continuation = Some(j);
                    } else {
                        sides |= if side > 0.0f64 { 1 } else { 2 };
                    }
                }
                let Some(j) = continuation else {
                    break;
                };
                if sides == 3
                    || (if breaks.is_some() {
                        sides == 0
                    } else {
                        sides != 0
                    })
                {
                    break;
                }
                let t: Support = lines[j];
                match breaks {
                    None if t.exterior != s.exterior => break,
                    Some(walls) if has_break(walls, q, s.dir) => break,
                    _ => {}
                }
                ends.relink(i * 2 + end, q, other_end);
                let s: &mut Support = &mut lines[i];
                if end != 0 {
                    s.b = other_end;
                } else {
                    s.a = other_end;
                }
                s.garage |= t.garage;
                s.exterior |= t.exterior;
                lines[j].used = true;
            }
        }
    }
    lines.retain(|s| !s.used && dist(s.a, s.b) >= 1.0f64);
}

fn support_lines_from(edges: &[BoundaryEdge], width: f64, perimeter: bool) -> Vec<Support> {
    let mut lines: Vec<Support> = Vec::with_capacity(edges.len());
    for e in edges {
        if e.left == e.right && !(e.left == ROOM && e.bearing) {
            continue;
        }
        if e.left != OUTSIDE && e.right != OUTSIDE && perimeter {
            continue;
        }
        let outside: bool = e.left == OUTSIDE || e.right == OUTSIDE;
        let (a, b): (V, V) = if e.left == OUTSIDE {
            (e.b, e.a)
        } else {
            (e.a, e.b)
        };
        let d: V = unit(sub(b, a));
        let group: usize = lines.len();
        lines.push(Support {
            a,
            b,
            dir: d,
            shift: if outside {
                mul(perp(d), (width - e.thickness) * 0.5f64)
            } else {
                v(0.0f64, 0.0f64)
            },
            group,
            exterior: outside,
            garage: e.left == GARAGE || e.right == GARAGE,
            ..Default::default()
        });
    }
    let mut ends: Endpoints = Endpoints::new(&lines);
    for i in 0..lines.len() {
        ends.near(lines[i].a, Some(lines[i].b));
        for k in 0..ends.items.len() {
            let j: usize = ends.items[k];
            if j >= i {
                break;
            }
            let s: Support = lines[i];
            let t: Support = lines[j];
            if fabs(cross(s.dir, t.dir)) > 0.001f64
                || !connect(&s, &t)
                || fabs(cross(s.dir, sub(t.a, s.a))) > 0.5f64
                || fabs(cross(s.dir, sub(t.b, s.a))) > 0.5f64
            {
                continue;
            }
            lines[i].through[(touch(s.b, t.a) || touch(s.b, t.b)) as usize] = true;
            lines[j].through[(touch(t.b, s.a) || touch(t.b, s.b)) as usize] = true;
            let a: usize = root_segment(&mut lines, i);
            let b: usize = root_segment(&mut lines, j);
            if a == b {
                continue;
            }
            let first: bool = if lines[a].exterior != lines[b].exterior {
                lines[a].exterior
            } else {
                dist(lines[a].a, lines[a].b) > dist(lines[b].a, lines[b].b)
            };
            let (keep, merged): (usize, usize) = if first { (a, b) } else { (b, a) };
            lines[merged].group = keep;
        }
    }
    for i in 0..lines.len() {
        let root: usize = root_segment(&mut lines, i);
        let reference: Support = lines[root];
        let normal: V = perp(lines[i].dir);
        lines[i].shift = mul(
            normal,
            dot(normal, sub(add(reference.a, reference.shift), lines[i].a)),
        );
    }
    for i in 0..lines.len() {
        for end in 0..2usize {
            let s: Support = lines[i];
            let q: V = if end != 0 { s.b } else { s.a };
            let origin: V = add(q, s.shift);
            let mut best: V = origin;
            let mut confidence: f64 = 0.0f64;
            ends.near(q, None);
            for k in 0..ends.items.len() {
                let j: usize = ends.items[k];
                let t: Support = lines[j];
                if i == j || (!touch(q, t.a) && !touch(q, t.b)) {
                    continue;
                }
                let det: f64 = cross(s.dir, t.dir);
                if fabs(det) < 0.001f64 {
                    continue;
                }
                let d: f64 = cross(sub(add(q, t.shift), origin), t.dir) / det;
                let score: f64 = fabs(det)
                    + if !s.through[end] && t.through[touch(q, t.b) as usize] {
                        2.0f64
                    } else {
                        0.0f64
                    };
                let limit: f64 =
                    4.0f64 * fmax(width, fmax(length(s.shift), length(t.shift))) + 2.0f64;
                if score > confidence && hypot(d, length(s.shift)) <= limit {
                    best = add(origin, mul(s.dir, d));
                    confidence = score;
                }
            }
            lines[i].ends[end] = precise(best);
        }
    }
    for s in &mut lines {
        s.a = s.ends[0];
        s.b = s.ends[1];
    }
    join_lines(&mut lines, None);
    return lines;
}

/// Walks the exterior lines into closed rings, always taking the sharpest
/// left turn. Marks the lines it visits as used.
fn ring_loops(lines: &mut [Support]) -> Vec<Vec<V>> {
    let mut ends: Endpoints = Endpoints::new(lines);
    let mut rings: Vec<Vec<V>> = Vec::new();
    for i in 0..lines.len() {
        if lines[i].used || !lines[i].exterior {
            continue;
        }
        let mut next: Option<usize> = Some(i);
        let mut ring: Vec<V> = Vec::new();
        let mut closed: bool = false;
        while let Some(k) = next.filter(|&k| !lines[k].used) {
            lines[k].used = true;
            let s: Support = lines[k];
            ring.push(s.a);
            if touch(s.b, lines[i].a) {
                closed = true;
                break;
            }
            next = None;
            let mut best: f64 = -1000000000.0f64;
            ends.near(s.b, None);
            for z in 0..ends.items.len() {
                let j: usize = ends.items[z];
                let t: Support = lines[j];
                if t.used || !t.exterior || !touch(s.b, t.a) {
                    continue;
                }
                let angle: f64 = atan2(cross(s.dir, t.dir), dot(s.dir, t.dir));
                if angle > best {
                    best = angle;
                    next = Some(j);
                }
            }
        }
        if closed {
            rings.push(ring);
        }
    }
    return rings;
}

fn building_loops(edges: &[BoundaryEdge]) -> Vec<Vec<V>> {
    let mut lines = support_lines_from(edges, 0., true);
    let mut rings = ring_loops(&mut lines);
    rings.retain_mut(|ring| {
        if !(3..=2048).contains(&ring.len()) {
            return false;
        }
        if outline_area(ring) < 0. {
            ring.reverse();
        }
        simple_outline(ring)
    });
    rings
}

fn saved_loops(rings: &[Vec<V>]) -> json::Owned {
    let mut output = json::Owned::empty_array();
    for ring in rings {
        output.edit().append_owned(owned_ring(ring.iter().copied()));
    }
    output
}

type Girder = [V; 2];

fn add_girder(beams: &mut Vec<Girder>, a: V, b: V) {
    if dist(a, b) < 1.0f64 || beams.len() >= BASE_SEGMENTS as usize {
        return;
    }
    beams.push([precise(a), precise(b)]);
}

/// Adds the interior girders across each ring and returns the pier spots
/// under every girder. `beams` already holds the perimeter girders.
fn pier_girders(beams: &mut Vec<Girder>, rings: &[Vec<V>], axis: V, spacing: f64) -> Vec<V> {
    let normal: V = perp(axis);
    let mut cuts: Vec<f64> = Vec::new();
    for ring in rings {
        let mut lo: f64 = 1e+20f64;
        let mut hi: f64 = -1e+20f64;
        for &q in ring {
            let d: f64 = dot(normal, q);
            lo = fmin(d, lo);
            hi = fmax(d, hi);
        }
        lo += 2.25f64;
        hi -= 2.25f64;
        let spans: i32 = clamp(
            ceil((hi - lo) / spacing - 1e-09f64),
            1.0f64,
            BASE_SEGMENTS as f64,
        ) as i32;
        for j in 1..spans {
            if beams.len() >= BASE_SEGMENTS as usize {
                break;
            }
            let d: f64 = lo + ((hi - lo) * (j as f64)) / (spans as f64);
            cuts.clear();
            for (i, &a) in ring.iter().enumerate() {
                let b: V = ring[(i + 1) % ring.len()];
                let h: f64 = dot(normal, a);
                let h1: f64 = dot(normal, b);
                if (h > d) == (h1 > d) {
                    continue;
                }
                cuts.push(dot(axis, add(a, mul(sub(b, a), (d - h) / (h1 - h)))));
            }
            cuts.sort_by(f64::total_cmp);
            for pair in cuts.chunks_exact(2) {
                let a: f64 = pair[0] + 2.25f64;
                let b: f64 = pair[1] - 2.25f64;
                if b - a <= 12.0f64 {
                    continue;
                }
                add_girder(
                    beams,
                    add(mul(axis, a), mul(normal, d)),
                    add(mul(axis, b), mul(normal, d)),
                );
            }
        }
    }
    let mut piers: Vec<V> = Vec::new();
    for &[a, b] in beams.iter() {
        let n: i32 = clamp(
            ceil(dist(a, b) / spacing - 1e-09f64),
            1.0f64,
            BASE_PIERS as f64,
        ) as i32;
        for j in 0..=n {
            if piers.len() >= BASE_PIERS as usize {
                return piers;
            }
            let q: V = precise(add(a, mul(sub(b, a), (j as f64) / (n as f64))));
            if !piers.iter().any(|&x| dist(q, x) < 12.0f64) {
                piers.push(q);
            }
        }
    }
    return piers;
}

fn put_girders(mut result: PlanEdit<'_>, key: &CStr, beams: &[Girder]) {
    let mut list = result.require_array(key);
    for &[a, b] in beams {
        let mut item = list.append_object();
        item.set_point(c"a", a);
        item.set_point(c"b", b);
    }
}

/// # Safety
/// The scene library, drawing and detected room arrays are readable.
/// The returned array belongs to the caller.
#[no_mangle]
pub unsafe extern "C" fn level_footprints(p: *mut Json, faces: *mut Faces) -> *mut Json {
    let Some(faces) = (unsafe { faces.as_ref() }) else {
        return null_mut();
    };
    if faces.limited {
        return null_mut();
    }
    let (library, plan, graph) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            FaceView::from_raw(faces),
        )
    };
    saved_loops(&floor_outlines(library, plan, graph)).into_raw()
}

pub(crate) fn floor_outlines(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    faces: FaceView<'_>,
) -> Vec<Vec<V>> {
    building_loops(&boundary_edges(library, plan, faces))
}

pub(crate) fn building_footprints(library: PlanRef<'_>, plan: PlanRef<'_>) -> Vec<Vec<V>> {
    let level = first_site_floor(plan);
    if level.is_null() {
        return Vec::new();
    }
    let faces = DetectedFaces::new(plan, level.id());
    level_boundaries(library, plan, &faces)
}

pub(crate) fn level_boundaries(
    library: PlanRef<'_>,
    plan: PlanRef<'_>,
    faces: &DetectedFaces,
) -> Vec<Vec<V>> {
    if faces.limited() {
        return Vec::new();
    }
    floor_outlines(library, plan, FaceView::detected(faces))
}

/// # Safety
/// The plan and scene library are readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn site_footprints(p: *mut Json) -> *mut Json {
    let (library, plan) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    saved_loops(&building_footprints(library, plan)).into_raw()
}

/// # Safety
/// The plan and scene library are readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn foundation_layout(p: *mut Json) -> *mut Json {
    let (library, plan) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    let layout = footing_layout(library, plan);
    let mut result = json::Owned::empty_object();
    let f = plan.field(c"foundation");
    if !first_site_floor(plan).is_null() && f.flag(c"built") {
        result
            .edit()
            .replace(c"loops", saved_loops(&layout.outlines));
        if f.is(c"type", c"slab") {
            put_girders(result.edit(), c"bearing", &layout.bearing);
        }
        if f.is(c"type", c"piers") {
            put_girders(result.edit(), c"beams", &layout.beams);
            result.edit().replace(c"piers", owned_ring(layout.posts));
        }
    }
    result.into_raw()
}

#[derive(Default)]
pub(crate) struct FootingLayout {
    pub(crate) outlines: Vec<Vec<V>>,
    pub(crate) bearing: Vec<Girder>,
    pub(crate) beams: Vec<Girder>,
    pub(crate) posts: Vec<V>,
}

pub(crate) fn footing_layout(library: PlanRef<'_>, plan: PlanRef<'_>) -> FootingLayout {
    let mut result = FootingLayout::default();
    let f = plan.field(c"foundation");
    let level = first_site_floor(plan);
    if level.is_null() || !f.flag(c"built") {
        return result;
    }
    let faces = DetectedFaces::new(plan, level.id());
    let edges = boundary_edges(library, plan, FaceView::detected(&faces));
    let outlines = building_loops(&edges);
    result.outlines = outlines;
    if f.is(c"type", c"slab") {
        let width = f.number(c"footingWidth", 16.);
        let mut bearing: Vec<Girder> = Vec::new();
        for s in support_lines_from(&edges, width, false) {
            if !s.exterior && !s.garage {
                add_girder(&mut bearing, s.a, s.b);
            }
        }
        result.bearing = bearing;
    }
    if f.is(c"type", c"piers") {
        let mut beams: Vec<Girder> = Vec::new();
        let mut axis: V = v(1.0f64, 0.0f64);
        let mut longest: f64 = 0.0f64;
        for s in support_lines_from(&edges, 4.5f64, false) {
            add_girder(&mut beams, s.a, s.b);
            if dist(s.a, s.b) > longest {
                longest = dist(s.a, s.b);
                axis = s.dir;
            }
        }
        let spacing = clamp(f.number(c"pierSpacing", 96.), 24., 12000.);
        result.posts = pier_girders(&mut beams, &result.outlines, axis, spacing);
        result.beams = beams;
    }
    result
}

pub(crate) fn site_grade(plan: PlanRef<'_>) -> f64 {
    let f = plan.field(c"foundation");
    if !f.option(c"gradeAuto", true) {
        return f.number(c"grade", -19.5);
    }
    if f.is(c"type", c"slab") {
        return -8.;
    }
    let thickness = first_site_floor(plan).num(c"floorThickness");
    if f.is(c"type", c"piers") {
        return -thickness - f.number(c"pierHeight", 36.) + 12.;
    }
    -thickness
        - if f.option(c"sillPlate", true) {
            1.5
        } else {
            0.
        }
        - 6.
}

/// # Safety
/// The supplied plan is null or readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn grade_height(p: *mut Json) -> f64 {
    site_grade(unsafe { PlanRef::from_raw(p) })
}

fn height_key(f: PlanRef<'_>) -> *mut i8 {
    return if (f.is(c"type", c"basement") as i32) != 0 {
        c"basementHeight".as_ptr().cast_mut()
    } else {
        (if (f.is(c"type", c"piers") as i32) != 0 {
            c"pierHeight".as_ptr().cast_mut()
        } else {
            c"stemHeight".as_ptr().cast_mut()
        })
    };
}

unsafe fn foundation_height(f: *mut Json) -> f64 {
    return number(
        f,
        height_key(PlanRef::from_raw(f)),
        if (is(
            f,
            c"type".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            97.125f64
        } else {
            ((if (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0 {
                36
            } else {
                30
            }) as f64)
        },
    );
}

unsafe fn foundation_tags(p: *mut Json, level: *mut Json, above: FaceView<'_>) -> bool {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let m: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let rooms = DetectedFaces::new(PlanRef::from_raw(p), PlanRef::from_raw(level).id());
    if rooms.limited() {
        return false;
    }
    for i in (0..count(tags)).rev() {
        let tag = at(tags, i);
        let view = PlanRef::from_raw(tag);
        if view.is(c"levelId", PlanRef::from_raw(level).id())
            && view.flag(c"foundationAuto")
            && !rooms.rooms().iter().any(|r| r.tag == tag)
        {
            erase(p, tag);
        }
    }
    let basement = PlanRef::from_raw(f).is(c"type", c"basement");
    for room in rooms.rooms() {
        let mut tag = room.tag;
        if tag.is_null() {
            tag = create(p, c"roomTags".as_ptr().cast_mut(), id(level));
            PlanEdit::from_raw(tag).set_flag(c"foundationAuto", true);
        } else if !PlanRef::from_raw(tag).flag(c"foundationAuto") {
            continue;
        }
        let garage = above.room(above.room_at(room.label)).is_some_and(|found| {
            let (library, drawing) = unsafe {
                (
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(p),
                )
            };
            side_kind(
                RoomProfiles::new(library, library, drawing),
                drawing.field(c"roomTags"),
                found,
            ) == GARAGE
        });
        let mut tag = PlanEdit::from_raw(tag);
        tag.set_point(
            c"at",
            v(
                (room.label.x * 100.0).round() / 100.0,
                (room.label.y * 100.0).round() / 100.0,
            ),
        );
        if garage || basement {
            tag.set_text(c"name", if garage { c"Garage Slab" } else { c"Basement" });
            tag.unset(c"type");
        } else {
            tag.unset(c"name");
            tag.set_text(c"type", c"crawlspace");
        }
        let key = tag.view().id();
        // Include the suffix and terminator in the original 512-byte limit.
        if key.to_bytes().len() > 505 {
            continue;
        }
        let mut slot = key.to_bytes().to_vec();
        slot.extend_from_slice(b":floor\0");
        let slot = std::ffi::CStr::from_bytes_with_nul(&slot).expect("terminated floor key");
        let mut materials = PlanEdit::from_raw(m);
        let prior = materials.view().text(slot);
        if prior.is_empty() || prior == c"gravel" || prior == c"concrete" {
            materials.set_text(
                slot,
                if !garage && basement {
                    c"concrete"
                } else {
                    c"gravel"
                },
            );
        }
    }
    return true;
}

/// Joins the lines for a foundation level, then cuts them around walls the
/// user drew by hand. Returns false when the pieces exceed the segment limit.
fn layout_supports(mut plan: PlanEdit, level: &CStr, lines: &mut Vec<Support>) -> bool {
    let floor = plan.view().field(c"levels").find_id(level);
    if floor.is_null() {
        return false;
    }
    join_lines(lines, Some(&level_breaks(plan.view(), floor)));
    if !items(plan.view().field(c"walls"))
        .any(|w| w.is(c"levelId", level) && !w.flag(c"foundationAuto"))
    {
        return true;
    }
    let mut pieces = Vec::new();
    for s in lines.iter() {
        let (open, _) = uncovered_spans(&mut plan, level, s.a, s.b, true);
        if open.len() > BASE_SEGMENTS as usize - pieces.len() {
            return false;
        }
        let axis = unit(sub(s.b, s.a));
        for span in open {
            pieces.push(Support {
                a: precise(add(s.a, mul(axis, span.start))),
                b: precise(add(s.a, mul(axis, span.end))),
                ..*s
            });
        }
    }
    *lines = pieces;
    true
}

#[derive(Copy, Clone)]
struct OldSupport {
    pub wall: *mut Json,
    pub a: V,
    pub b: V,
    pub axis: V,
    pub used: bool,
}
#[derive(Copy, Clone)]
struct SupportedOpening {
    pub opening: *mut Json,
    pub center: V,
    pub axis: V,
}

/// The nearest parallel old wall alongside `mid`, within 60 inches.
fn footing_source(old: &[OldSupport], axis: V, mid: V) -> Option<usize> {
    let mut best: f64 = 60.0f64;
    let mut src: Option<usize> = None;
    for (j, x) in old.iter().enumerate() {
        if fabs(cross(axis, x.axis)) > 0.001f64 {
            continue;
        }
        let t: f64 = dot(sub(mid, x.a), x.axis);
        let off: f64 = fabs(cross(sub(mid, x.a), x.axis));
        if t < (-0.5f64) || t > dist(x.a, x.b) + 0.5f64 || off >= best {
            continue;
        }
        best = off;
        src = Some(j);
    }
    return src;
}

unsafe fn inherit_footing(w: *mut Json, old: &[OldSupport], axis: V, mid: V) {
    const KEYS: [&CStr; 9] = [
        c"footing",
        c"footingWidth",
        c"footingDepth",
        c"footingOffset",
        c"footingAlign",
        c"sillPlate",
        c"sillWidth",
        c"sillHeight",
        c"sillCount",
    ];
    let Some(j) = footing_source(old, axis, mid) else {
        return;
    };
    let src: *mut Json = old[j].wall;
    for key in KEYS {
        let value: *mut Json = get(src, key.as_ptr().cast_mut());
        if !value.is_null() {
            put(w, key.as_ptr().cast_mut(), copy(value));
        }
    }
}

/// The unused old wall this line replaces: one with the same ends, or (unless
/// `exact`) the collinear one sharing the most length, over one inch.
fn support_match(old: &[OldSupport], s: &Support, exact: bool) -> Option<usize> {
    let mut found: Option<usize> = None;
    let mut best: f64 = 1.0f64;
    for (j, x) in old.iter().enumerate() {
        if x.used {
            continue;
        }
        if (touch(x.a, s.a) && touch(x.b, s.b)) || (touch(x.a, s.b) && touch(x.b, s.a)) {
            return Some(j);
        }
        if exact || fabs(cross(s.dir, x.axis)) > 0.001f64 {
            continue;
        }
        let off: f64 = fabs(cross(s.dir, sub(x.a, s.a)));
        if off > 0.05f64 || fabs(cross(s.dir, sub(x.b, s.a))) > 0.05f64 {
            continue;
        }
        let a: f64 = dot(s.dir, sub(x.a, s.a));
        let b: f64 = dot(s.dir, sub(x.b, s.a));
        let common: f64 = fmin(fmax(a, b), dist(s.a, s.b)) - fmax(0.0f64, fmin(a, b));
        if common > best {
            best = common;
            found = Some(j);
        }
    }
    return found;
}

/// The wall on the level nearest to `center` (within 12 inches of its line),
/// as an index into `walls` and a distance along the wall.
fn opening_host(walls: PlanRef<'_>, level: &CStr, center: V) -> Option<(i32, f64)> {
    let mut to: Option<(i32, f64)> = None;
    let mut best: f64 = 12.0f64;
    for (j, w) in items(walls).enumerate() {
        if !w.is(c"levelId", level) || w.is(c"kind", c"divider") {
            continue;
        }
        let u: V = unit(w.direction());
        let rel: V = sub(center, w.point(c"a"));
        let x: f64 = dot(rel, u);
        let off: f64 = fabs(cross(rel, u));
        if x < 0.0f64 || x > length(w.direction()) || off >= best {
            continue;
        }
        to = Some((j as i32, x));
        best = off;
    }
    return to;
}

unsafe fn restore_openings(p: *mut Json, level: *mut Json, open: &[SupportedOpening]) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    for item in open {
        let op: *mut Json = item.opening;
        // SAFETY: the views end before the plan is edited below.
        let found: Option<(i32, f64)> = opening_host(
            PlanRef::from_raw(walls),
            PlanRef::from_raw(level).id(),
            item.center,
        );
        let Some((index, offset)) = found else {
            erase(p, op);
            continue;
        };
        let to: *mut Json = at(walls, index);
        if dot(item.axis, vec(to)) < 0.0f64 {
            turn_opening(p, op);
        }
        if !is(op, c"wallId".as_ptr().cast_mut(), id(to)) {
            setstr(op, c"wallId".as_ptr().cast_mut(), id(to));
        }
        if fabs(num(op, c"offset".as_ptr().cast_mut()) - offset) > 1e-06f64 {
            setnum(op, c"offset".as_ptr().cast_mut(), offset);
        }
    }
    if !open.is_empty() {
        refit_wall_openings(PlanEdit::from_raw(p));
    }
}

unsafe fn match_supports(p: *mut Json, level: *mut Json, lines: &mut Vec<Support>) -> bool {
    let floor = PlanRef::from_raw(level).id().to_owned();
    if !layout_supports(PlanEdit::from_raw(p), &floor, lines) {
        return false;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut old: Vec<OldSupport> = Vec::new();
    for i in 0..count(walls) {
        let w: *mut Json = at(walls, i);
        if is(w, c"levelId".as_ptr().cast_mut(), id(level))
            && flag(w, c"foundationAuto".as_ptr().cast_mut())
        {
            old.push(OldSupport {
                wall: w,
                a: pt(w, c"a".as_ptr().cast_mut()),
                b: pt(w, c"b".as_ptr().cast_mut()),
                axis: unit(vec(w)),
                used: false,
            });
        }
    }
    let mut matches: Vec<Option<usize>> = vec![None; lines.len()];
    for exact in [true, false] {
        for (i, s) in lines.iter().enumerate() {
            if !exact && matches[i].is_some() {
                continue;
            }
            matches[i] = support_match(&old, s, exact);
            if let Some(j) = matches[i] {
                old[j].used = true;
            }
        }
    }
    let mut pending: Vec<SupportedOpening> = Vec::new();
    if !old.is_empty() {
        for k in 0..count(ops) {
            let o: *mut Json = at(ops, k);
            let w: *mut Json = host(p, o);
            if is(w, c"levelId".as_ptr().cast_mut(), id(level))
                && flag(w, c"foundationAuto".as_ptr().cast_mut())
            {
                pending.push(SupportedOpening {
                    opening: o,
                    center: along(w, num(o, c"offset".as_ptr().cast_mut())),
                    axis: unit(vec(w)),
                });
            }
        }
    }
    let width: f64 = number(f, c"wallThickness".as_ptr().cast_mut(), 8.0f64);
    for (s, found) in lines.iter().zip(&matches) {
        let prior: Option<OldSupport> = found.map(|j| old[j]);
        let w: *mut Json = match prior {
            Some(x) => x.wall,
            None => {
                let w: *mut Json = create(p, c"walls".as_ptr().cast_mut(), id(level));
                setbool(w, c"foundationAuto".as_ptr().cast_mut(), true);
                inherit_footing(w, &old, s.dir, mul(add(s.a, s.b), 0.5f64));
                w
            }
        };
        let rev: bool = prior.is_some_and(|x| dot(x.axis, s.dir) < 0.0f64);
        let a: V = if rev { s.b } else { s.a };
        let b: V = if rev { s.a } else { s.b };
        if prior.is_some_and(|x| dist(x.a, a) > 1e-05f64) {
            slide_wall_references(p, w, a, b);
        }
        if !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) {
            setstr(
                w,
                c"kind".as_ptr().cast_mut(),
                c"foundation".as_ptr().cast_mut(),
            );
        }
        if prior.map_or(true, |x| dist(x.a, a) > 1e-05f64) {
            setpt(w, c"a".as_ptr().cast_mut(), a);
        }
        if prior.map_or(true, |x| dist(x.b, b) > 1e-05f64) {
            setpt(w, c"b".as_ptr().cast_mut(), b);
        }
        if num(w, c"height".as_ptr().cast_mut()) != num(level, c"height".as_ptr().cast_mut()) {
            setnum(
                w,
                c"height".as_ptr().cast_mut(),
                num(level, c"height".as_ptr().cast_mut()),
            );
        }
        if num(w, c"thickness".as_ptr().cast_mut()) != width {
            setnum(w, c"thickness".as_ptr().cast_mut(), width);
        }
        if s.exterior && rev {
            setbool(w, c"reverseLayers".as_ptr().cast_mut(), true);
        }
    }
    for x in &old {
        if !x.used {
            unset(x.wall, c"levelId".as_ptr().cast_mut());
        }
    }
    restore_openings(p, level, &pending);
    for x in &old {
        if !x.used {
            erase(p, x.wall);
        }
    }
    return true;
}

unsafe fn foundation_defaults(f: *mut Json) {
    if (*id(f)) == 0 {
        setstr(
            f,
            c"id".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        );
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct FoundationsRecord687 {
        pub name: *mut i8,
        pub def: f64,
        pub lo: f64,
        pub hi: f64,
    }
    const VALUES: [FoundationsRecord687; 14] = [
        FoundationsRecord687 {
            name: c"stemHeight".as_ptr().cast_mut(),
            def: 30.0f64,
            lo: 6.0f64,
            hi: 12000.0f64,
        },
        FoundationsRecord687 {
            name: c"basementHeight".as_ptr().cast_mut(),
            def: 97.125f64,
            lo: 24.0f64,
            hi: 12000.0f64,
        },
        FoundationsRecord687 {
            name: c"pierHeight".as_ptr().cast_mut(),
            def: 36.0f64,
            lo: 12.0f64,
            hi: 12000.0f64,
        },
        FoundationsRecord687 {
            name: c"wallThickness".as_ptr().cast_mut(),
            def: 8.0f64,
            lo: 2.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"footingWidth".as_ptr().cast_mut(),
            def: 16.0f64,
            lo: 2.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"footingDepth".as_ptr().cast_mut(),
            def: 8.0f64,
            lo: 1.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"slabThickness".as_ptr().cast_mut(),
            def: 4.0f64,
            lo: 1.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"slabEdgeDepth".as_ptr().cast_mut(),
            def: 20.0f64,
            lo: 2.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"chamferWidth".as_ptr().cast_mut(),
            def: 8.0f64,
            lo: 0.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"chamferHeight".as_ptr().cast_mut(),
            def: 8.0f64,
            lo: 0.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"garageDrop".as_ptr().cast_mut(),
            def: 4.0f64,
            lo: 0.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"pierSpacing".as_ptr().cast_mut(),
            def: 96.0f64,
            lo: 24.0f64,
            hi: 12000.0f64,
        },
        FoundationsRecord687 {
            name: c"pierDiameter".as_ptr().cast_mut(),
            def: 12.0f64,
            lo: 4.0f64,
            hi: 1200.0f64,
        },
        FoundationsRecord687 {
            name: c"grade".as_ptr().cast_mut(),
            def: -19.5f64,
            lo: -120000i32 as f64,
            hi: 120000.0f64,
        },
    ];
    let flags: [*mut i8; 6] = [
        c"auto".as_ptr().cast_mut(),
        c"built".as_ptr().cast_mut(),
        c"sillPlate".as_ptr().cast_mut(),
        c"vents".as_ptr().cast_mut(),
        c"gradeAuto".as_ptr().cast_mut(),
        c"slabChamfer".as_ptr().cast_mut(),
    ];
    if !is(
        f,
        c"type".as_ptr().cast_mut(),
        c"basement".as_ptr().cast_mut(),
    ) && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && !is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut())
        && !is(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        )
    {
        setstr(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[FoundationsRecord687; 14]>() / size_of::<FoundationsRecord687>())
                as i32))
        {
            {
                let x: f64 = number(f, VALUES[i as usize].name, VALUES[i as usize].def);
                setnum(
                    f,
                    VALUES[i as usize].name,
                    clamp(x, VALUES[i as usize].lo, VALUES[i as usize].hi),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            setbool(f, flags[i as usize], option(f, flags[i as usize], true));
            i += 1;
        }
    }
    if (*text(f, c"levelId".as_ptr().cast_mut())) == 0 {
        unset(f, c"levelId".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_foundation(p: *mut Json, old: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    let mut f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if f.is_null() || (*f).kind != OBJECT {
        f = put(p, c"foundation".as_ptr().cast_mut(), node(OBJECT));
        let automatic: bool = !old && l == at(levels, 0);
        setbool(f, c"built".as_ptr().cast_mut(), automatic);
        setbool(f, c"auto".as_ptr().cast_mut(), automatic);
    }
    foundation_defaults(f);
    let keys: [*mut i8; 2] = [c"slabs".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let items: *mut Json = get(p, keys[k as usize]);
                {
                    let mut i: i32 = 0;
                    while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if (*id(o)) == 0 {
                                assign_entity_id(o, keys[k as usize]);
                            }
                            if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                                setstr(o, c"levelId".as_ptr().cast_mut(), id(l));
                            }
                            if k != 0
                                && !is(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"square".as_ptr().cast_mut(),
                                )
                                && !is(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"round".as_ptr().cast_mut(),
                                )
                            {
                                setstr(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"round".as_ptr().cast_mut(),
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn normalize_slabs(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let piers: *mut Json = get(p, c"piers".as_ptr().cast_mut());
    {
        let mut j: i32 = count(piers) - 1;
        while j >= 0 {
            {
                let o: *mut Json = at(piers, j);
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                    erase(p, o);
                }
            }
            j -= 1;
        }
    }
    {
        let mut j: i32 = count(slabs) - 1;
        'cycle2: while j >= 0 {
            {
                let o: *mut Json = at(slabs, j);
                let a: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                    || a.is_null()
                    || (*a).kind != ARRAY
                    || count(a) > 2048
                {
                    erase(p, o);
                    {
                        j -= 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut i: i32 = count(a) - 1;
                    while i > 0 {
                        if dist(xy(at(a, i)), xy(at(a, i - 1))) <= 0.25f64 {
                            remove_at(a, i);
                        }
                        i -= 1;
                    }
                }
                while count(a) > 1 && dist(xy(at(a, 0)), xy(at(a, count(a) - 1))) <= 0.25f64 {
                    remove_at(a, count(a) - 1);
                }
                if !normalize_outline(a) {
                    erase(p, o);
                }
            }
            j -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sync_foundation(p: *mut Json, mut force: bool) -> bool {
    normalize_slabs(p);
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    if f.is_null() || l.is_null() {
        return true;
    }
    if !force && !flag(f, c"auto".as_ptr().cast_mut()) {
        if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
            && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
            && (*text(f, c"levelId".as_ptr().cast_mut()) as i32) != 0
            && find_id(levels, text(f, c"levelId".as_ptr().cast_mut())).is_null()
        {
            setbool(f, c"built".as_ptr().cast_mut(), false);
            unset(f, c"levelId".as_ptr().cast_mut());
            if option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
                unset(settings(p), c"grade".as_ptr().cast_mut());
            }
        }
        return true;
    }
    if !force
        && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && find_id(levels, text(f, c"levelId".as_ptr().cast_mut())).is_null()
        && ((*text(f, c"levelId".as_ptr().cast_mut()) as i32) != 0 || l != at(levels, 0))
    {
        unset(f, c"levelId".as_ptr().cast_mut());
        setbool(f, c"built".as_ptr().cast_mut(), false);
    }
    if !flag(f, c"built".as_ptr().cast_mut()) {
        if !option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
            setnum(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
        } else {
            unset(settings(p), c"grade".as_ptr().cast_mut());
        }
        return true;
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    let faces = DetectedFaces::new(drawing, first_site_floor(drawing).id());
    if faces.limited() {
        return false;
    }
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags = drawing.field(c"roomTags");
    let occupied = faces
        .rooms()
        .iter()
        .any(|room| side_kind(profiles, tags, room) != OUTSIDE);
    let mut level: *mut Json = find_id(levels, text(f, c"levelId".as_ptr().cast_mut()));
    if !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && (!level.is_null() || (occupied as i32) != 0)
    {
        if level.is_null() {
            if count(levels) >= 256 {
                return false;
            }
            level = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
            // Rotate only a successfully appended level. The array owns
            // its child slots throughout the move.
            let mut rows = unsafe { PlanEdit::from_raw(levels) };
            let last = rows.view().count() - 1;
            if level.is_null() || rows.view().at(last).as_ptr() != level || !rows.move_slot(last, 0)
            {
                return false;
            }
            setstr(
                level,
                c"name".as_ptr().cast_mut(),
                c"Foundation".as_ptr().cast_mut(),
            );
            setstr(
                level,
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            );
            setstr(f, c"levelId".as_ptr().cast_mut(), id(level));
            force = true;
        }
        if !force && num(level, c"height".as_ptr().cast_mut()) > 0.0f64 {
            setnum(
                f,
                height_key(PlanRef::from_raw(f)),
                num(level, c"height".as_ptr().cast_mut()),
            );
        }
        setnum(level, c"height".as_ptr().cast_mut(), foundation_height(f));
        setnum(
            level,
            c"floorThickness".as_ptr().cast_mut(),
            number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64),
        );
        restack(p);
        let mut lines: Vec<Support> =
            if is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) {
                Vec::new()
            } else {
                let edges = boundary_edges(
                    library,
                    unsafe { PlanRef::from_raw(p) },
                    FaceView::detected(&faces),
                );
                support_lines_from(
                    &edges,
                    number(f, c"wallThickness".as_ptr().cast_mut(), 8.0f64),
                    false,
                )
            };
        let ok: bool =
            lines.len() <= BASE_SEGMENTS as usize && match_supports(p, level, &mut lines);
        if !ok || !foundation_tags(p, level, FaceView::detected(&faces)) {
            return false;
        }
    }
    if (occupied as i32) != 0
        || !level.is_null()
        || !option(f, c"gradeAuto".as_ptr().cast_mut(), true)
    {
        setnum(
            settings(p),
            c"grade".as_ptr().cast_mut(),
            rounded(grade_height(p)),
        );
    } else {
        unset(settings(p), c"grade".as_ptr().cast_mut());
    }
    return true;
}

fn spare_basement(plan: PlanRef<'_>) -> PlanRef<'_> {
    let levels = plan.field(c"levels");
    if let Some(index) = levels.child_index(first_site_floor(plan).as_ptr().cast_mut()) {
        let prior = levels.at(index - 1);
        if prior.is(c"kind", c"basement") {
            return prior;
        }
    }
    PlanRef::empty()
}

#[no_mangle]
pub unsafe extern "C" fn apply_foundation(p: *mut Json, options: *mut Json) -> bool {
    let next: *mut Json = copy(options);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if next.is_null() || (*next).kind != OBJECT {
        drop(next);
        return false;
    }
    foundation_defaults(next);
    let mut level: *mut Json = find_id(levels, text(prior, c"levelId".as_ptr().cast_mut()));
    if !flag(next, c"built".as_ptr().cast_mut())
        || (is(
            next,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if !level.is_null()
            && (is(
                level,
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(levels) {
                    if at(levels, i) == level {
                        if !remove_floor(
                            PlanRef::from_raw(scene_library().data),
                            PlanEdit::from_raw(p),
                            i,
                        ) {
                            drop(next);
                            return false;
                        }
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
        }
        unset(next, c"levelId".as_ptr().cast_mut());
    } else {
        if level.is_null() {
            level = spare_basement(PlanRef::from_raw(p)).as_ptr().cast_mut();
        }
        if !level.is_null() {
            setstr(next, c"levelId".as_ptr().cast_mut(), id(level));
        } else {
            unset(next, c"levelId".as_ptr().cast_mut());
        }
    }
    put(p, c"foundation".as_ptr().cast_mut(), next);
    return sync_foundation(p, true);
}

#[no_mangle]
pub unsafe extern "C" fn sill_depth(p: *mut Json, w: *mut Json) -> f64 {
    sill_depth_for(PlanRef::from_raw(p), PlanRef::from_raw(w))
}

pub(crate) fn sill_depth_for(p: PlanRef<'_>, w: PlanRef<'_>) -> f64 {
    if !w.is(c"kind", c"foundation")
        || !w.option(
            c"sillPlate",
            p.field(c"foundation").option(c"sillPlate", true),
        )
    {
        return 0.0f64;
    }
    let levels: PlanRef<'_> = p.field(c"levels");
    let l: PlanRef<'_> = levels.find_id(w.text(c"levelId"));
    if l.is_null()
        || l.same_node(levels.at(levels.count() - 1))
        || w.num(c"height") < l.num(c"height") - 0.01f64
    {
        return 0.0f64;
    }
    return clamp(
        clamp(w.number(c"sillHeight", 1.5f64), 0.0f64, 12.0f64)
            * clamp(round(w.number(c"sillCount", 1.0f64)), 1.0f64, 4.0f64),
        0.0f64,
        fmax(w.num(c"height") - 1.0f64, 0.0f64),
    );
}

#[no_mangle]
pub unsafe extern "C" fn footing_offset(p: *mut Json, w: *mut Json) -> f64 {
    footing_offset_for(PlanRef::from_raw(p), PlanRef::from_raw(w))
}

fn footing_offset_for(p: PlanRef<'_>, w: PlanRef<'_>) -> f64 {
    if w.is(c"footingAlign", c"outside") {
        let width = p.field(c"foundation").number(c"footingWidth", 16.0);
        return (w.number(c"footingWidth", width) - w.num(c"thickness")) * 0.5;
    }
    if !w.is(c"footingAlign", c"main") {
        return w.num(c"footingOffset");
    }
    let kind = p.field(c"wallTypes").find_id(w.text(c"typeId"));
    let layers = kind.field(c"layers");
    let main = clamp(kind.number(c"main", -1.0), -1.0, layers.count() as f64) as i32;
    if !(0..layers.count()).contains(&main) {
        return 0.0;
    }
    let mut offset = 0.0;
    for (i, layer) in layers.children().enumerate() {
        let half = fmax(0.0, layer.num(c"thickness")) * 0.5;
        if i < main as usize {
            offset += half;
        }
        if i > main as usize {
            offset -= half;
        }
    }
    offset
}

/// # Safety
/// The plan and wall must be null or readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn has_footing(p: *mut Json, w: *mut Json) -> bool {
    has_wall_footing(PlanRef::from_raw(p), PlanRef::from_raw(w))
}

pub(crate) fn has_wall_footing(p: PlanRef<'_>, w: PlanRef<'_>) -> bool {
    let f = p.field(c"foundation");
    w.is(c"kind", c"foundation")
        && w.option(c"footing", true)
        && w.number(c"footingWidth", f.number(c"footingWidth", 16.0)) > 0.0
        && w.number(c"footingDepth", f.number(c"footingDepth", 8.0)) > 0.0
}

#[no_mangle]
pub extern "C" fn outside_span(e: Stretch) -> i32 {
    return (if (((e.left < 0) as i32) == ((e.right < 0) as i32)) {
        0
    } else {
        (if e.left < 0 { 1 } else { (-1i32) })
    });
}

pub(crate) fn footing_points(plan: PlanRef<'_>, wall: PlanRef<'_>, graph: FaceView<'_>) -> [V; 4] {
    let mut points = section_shape(
        plan,
        WallSet::all(plan.field(c"walls")),
        wall,
        WALL_FOOTING,
        0.,
        length(wall.direction()),
    );
    let amount = footing_offset_for(plan, wall);
    if amount.abs() < 1e-5 {
        return points;
    }
    let mut side = 1;
    let mut best = 0.;
    for &edge in graph.edges() {
        if edge.wall == wall.as_ptr().cast_mut()
            && outside_span(edge) != 0
            && dist(edge.a, edge.b) > best
        {
            best = dist(edge.a, edge.b);
            side = outside_span(edge);
        }
    }
    let shift = mul(perp(unit(wall.direction())), -amount * f64::from(side));
    for point in &mut points {
        *point = add(*point, shift);
    }
    points
}

/// # Safety
/// The plan, wall and optional graph are readable. A non-null output
/// must hold four writable points.
#[no_mangle]
pub unsafe extern "C" fn footing_corners(p: *mut Json, w: *mut Json, faces: *mut Faces, q: *mut V) {
    if q.is_null() {
        return;
    }
    let points = unsafe {
        footing_points(
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
            FaceView::from_raw(faces),
        )
    };
    unsafe { q.cast::<[V; 4]>().write(points) };
}

struct VentSpan {
    normal: V,
    start: f64,
    length: f64,
    count: i32,
}

/// Native builders may reenter the editor. Snapshot only the wall's
/// exterior spans and opening clearances before invoking any callback.
pub(crate) struct VentLayout {
    origin: V,
    axis: V,
    radius: f64,
    top: f64,
    height: f64,
    spans: Vec<VentSpan>,
    openings: Vec<(f64, f64)>,
}

impl VentLayout {
    pub(crate) fn new(plan: PlanRef<'_>, wall: PlanRef<'_>, graph: FaceView<'_>) -> Option<Self> {
        let f = plan.field(c"foundation");
        if !wall.flag(c"foundationAuto")
            || !f.flag(c"built")
            || !f.is(c"type", c"crawlspace")
            || !f.option(c"vents", true)
        {
            return None;
        }
        let level = plan.field(c"levels").find_id(wall.text(c"levelId"));
        let concrete = level.num(c"elevation") + wall.num(c"height") - sill_depth_for(plan, wall);
        let exposure = concrete - plan.settings().number(c"grade", site_grade(plan));
        if exposure < 3.5 {
            return None;
        }
        let axis = unit(wall.direction());
        let origin = wall.point(c"a");
        let spans = graph
            .edges()
            .iter()
            .filter_map(|&e| {
                if e.wall != wall.as_ptr().cast_mut() || outside_span(e) == 0 {
                    return None;
                }
                let length = dist(e.a, e.b);
                if length < 60. {
                    return None;
                }
                Some(VentSpan {
                    normal: mul(perp(axis), f64::from(outside_span(e))),
                    start: dot(sub(e.a, origin), axis),
                    length,
                    count: clamp(floor(length / 120.), 1., 512.) as i32,
                })
            })
            .collect();
        let openings = plan
            .field(c"openings")
            .children()
            .filter(|op| op.is(c"wallId", wall.id()))
            .map(|op| (op.num(c"offset"), op.num(c"width") * 0.5 + 20.))
            .collect();
        Some(Self {
            origin,
            axis,
            radius: wall.num(c"thickness") * 0.5,
            top: concrete - 0.75,
            height: fmin(6., exposure - 1.5),
            spans,
            openings,
        })
    }

    pub(crate) fn visit(&self, mut build: impl FnMut(V, V, V, f64, f64)) -> i32 {
        let mut total = 0;
        for span in &self.spans {
            for i in 0..span.count {
                let pos = span.start + span.length * (f64::from(i) + 0.5) / f64::from(span.count);
                if self
                    .openings
                    .iter()
                    .any(|&(center, radius)| (center - pos).abs() < radius)
                {
                    continue;
                }
                let center = add(
                    add(self.origin, mul(self.axis, pos)),
                    mul(span.normal, self.radius),
                );
                build(center, self.axis, span.normal, self.top, self.height);
                total += 1;
            }
        }
        total
    }
}

/// # Safety
/// The plan, wall and optional detected edges are readable on entry.
/// The caller supplies a valid callback context for each invocation.
#[no_mangle]
pub unsafe extern "C" fn foundation_vents(
    p: *mut Json,
    w: *mut Json,
    faces: *mut Faces,
    build: Option<VentBuilder>,
    ctx: *mut c_void,
) -> i32 {
    if faces.is_null() {
        return 0;
    }
    let Some(layout) = (unsafe {
        VentLayout::new(
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
            FaceView::from_raw(faces),
        )
    }) else {
        return 0;
    };
    layout.visit(|center, axis, normal, top, height| {
        if let Some(build) = build {
            // SAFETY: only copied values and the supplied context cross the ABI.
            unsafe { build(ctx, center, axis, normal, top, height) }
        }
    })
}

pub(crate) fn pad_width(f: PlanRef<'_>) -> f64 {
    fmax(24., round(f.number(c"pierDiameter", 12.) * 2.))
}

/// # Safety
/// The foundation node is readable or null.
#[no_mangle]
pub unsafe extern "C" fn pier_pad(f: *mut Json) -> f64 {
    pad_width(unsafe { PlanRef::from_raw(f) })
}

pub(crate) enum PierOutline {
    Square([V; 4]),
    Round([V; 32]),
}

impl PierOutline {
    pub(crate) fn read(pier: PlanRef<'_>) -> Self {
        let square = pier.is(c"shape", c"square");
        let width = clamp(
            pier.number(c"width", if square { 24. } else { 12. }),
            0.1,
            12000.,
        );
        if square {
            Self::Square(footprint_points(
                pier.xy(),
                pier.num(c"rotation"),
                width,
                width,
            ))
        } else {
            Self::round(pier.xy(), width)
        }
    }
    pub(crate) fn round(center: V, width: f64) -> Self {
        let radius = v(clamp(width, 0.1, 12000.) * 0.5, 0.);
        Self::Round(std::array::from_fn(|i| {
            add(
                center,
                rotate(radius, (2. * std::f64::consts::PI * i as f64) / 32.),
            )
        }))
    }
    pub(crate) fn points(&self) -> &[V] {
        match self {
            Self::Square(points) => points,
            Self::Round(points) => points,
        }
    }
}

/// # Safety
/// The pier is readable. The destination fits four points for a square
/// or 32 for a round pier. The source is consumed before writing.
#[no_mangle]
pub unsafe extern "C" fn pier_outline(pier: *mut Json, q: *mut V) -> i32 {
    if q.is_null() {
        return 0;
    }
    let shape = PierOutline::read(unsafe { PlanRef::from_raw(pier) });
    let points = shape.points();
    unsafe { q.copy_from_nonoverlapping(points.as_ptr(), points.len()) };
    points.len() as i32
}

fn slab_anchor(pts: PlanRef<'_>) -> V {
    let q = ring_points(pts);
    label_point(&q, outline_area(&q))
}

fn slab_target(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    pts: PlanRef<'_>,
    exclude: *const Json,
) -> bool {
    if !(3..=2048).contains(&pts.count()) {
        return false;
    }
    let center = slab_anchor(pts);
    if drawing.field(c"slabs").children().any(|slab| {
        slab.as_ptr() != exclude
            && slab.is(c"levelId", level.id())
            && !slab.flag(c"hole")
            && inside_ring(slab.field(c"pts"), center)
    }) {
        return true;
    }
    let foundation = drawing.field(c"foundation");
    foundation.flag(c"built")
        && foundation.is(c"type", c"slab")
        && level.same_node(first_site_floor(drawing))
        && building_footprints(library, drawing)
            .iter()
            .any(|ring| touches_ring(ring.iter().copied(), center))
}

/// Slab holes share a 2048-vertex budget with the slab itself. Only an
/// accepted hole consumes space. The returned rings borrow the drawing.
pub(crate) fn slab_openings<'a>(
    plan: PlanRef<'a>,
    slab: PlanRef<'a>,
) -> impl Iterator<Item = PlanRef<'a>> {
    let poly = slab.field(c"pts");
    let mut remaining = if !slab.flag(c"hole") && (3..=2048).contains(&poly.count()) {
        2048 - poly.count()
    } else {
        0
    };
    let mut corners = None;
    plan.field(c"slabs")
        .children()
        .filter_map(move |candidate| {
            let ring = candidate.field(c"pts");
            if !candidate.flag(c"hole")
                || !candidate.is(c"levelId", slab.text(c"levelId"))
                || !(3..=remaining).contains(&ring.count())
            {
                return None;
            }
            let points = corners.get_or_insert_with(|| ring_points(poly));
            if !contains(points, slab_anchor(ring)) {
                return None;
            }
            remaining -= ring.count();
            Some(ring)
        })
}

pub(crate) fn slab_holes(plan: PlanRef<'_>, slab: PlanRef<'_>) -> json::Owned {
    let mut rings = json::Owned::empty_array();
    for ring in slab_openings(plan, slab) {
        if let Some(points) = ring.duplicate() {
            rings.edit().append_owned(points);
        }
    }
    rings
}

/// # Safety
/// Plan and slab are readable. The caller owns the returned array.
#[no_mangle]
pub unsafe extern "C" fn slab_cuts(p: *mut Json, slab: *mut Json) -> *mut Json {
    unsafe { slab_holes(PlanRef::from_raw(p), PlanRef::from_raw(slab)) }.into_raw()
}

pub(crate) fn foundation_slab(plan: PlanRef<'_>, ring: PlanRef<'_>) -> json::Owned {
    let f = plan.field(c"foundation");
    let mut s = json::Owned::empty_object();
    let mut slab = s.edit();
    slab.ensure_object(c"footing");
    slab.set_text(c"levelId", first_site_floor(plan).id());
    slab.copy_value(c"pts", ring);
    slab.set_number(c"thickness", f.number(c"slabThickness", 4.));
    let mut foot = slab.field(c"footing");
    foot.set_number(c"width", f.number(c"footingWidth", 16.));
    foot.set_number(c"depth", f.number(c"slabEdgeDepth", 20.));
    if f.option(c"slabChamfer", true) {
        foot.set_number(c"chamferWidth", f.number(c"chamferWidth", 8.));
        foot.set_number(c"chamferHeight", f.number(c"chamferHeight", 8.));
    }
    s
}

/// # Safety
/// Plan and ring are readable. The caller owns the returned slab.
#[no_mangle]
pub unsafe extern "C" fn monolithic_slab(p: *mut Json, ring: *mut Json) -> *mut Json {
    unsafe { foundation_slab(PlanRef::from_raw(p), PlanRef::from_raw(ring)) }.into_raw()
}

#[derive(Default)]
pub(crate) struct SlabMeasures {
    pub(crate) area: f64,
    pub(crate) volume: f64,
}

pub(crate) fn slab_measures(plan: PlanRef<'_>, slab: PlanRef<'_>) -> SlabMeasures {
    let pts = slab.field(c"pts");
    if slab.flag(c"hole") || !(3..=2048).contains(&pts.count()) {
        return SlabMeasures::default();
    }
    let footing = slab.field(c"footing");
    let thickness = slab.number(c"thickness", 4.);
    let depth = footing.num(c"depth") - thickness;
    let width = footing.num(c"width");
    let points = ring_points(pts);
    let area = SheetProfile::new(&points)
        .openings(slab_openings(plan, slab))
        .area();
    let mut volume = thickness * area;
    if depth <= 0. || width <= 0. {
        return SlabMeasures { area, volume };
    }
    let offset = footing.num(c"offset");
    let mut outer = vec![V::default(); points.len()];
    let mut inner = vec![V::default(); points.len()];
    if !offset_outline(&points, -offset, &mut outer) {
        outer.copy_from_slice(&points);
    }
    let hollow = offset_outline(&points, width - offset, &mut inner);
    let inside = if hollow {
        outline_area(&inner).abs()
    } else {
        0.
    };
    volume += fmax(0., outline_area(&outer).abs() - inside) * depth;
    if hollow {
        let run = fmax(0., footing.num(c"chamferWidth"));
        let rise = clamp(footing.num(c"chamferHeight"), 0., depth);
        for (&a, &b) in inner.iter().zip(inner.iter().cycle().skip(1)) {
            volume += dist(a, b) * run * rise * 0.5;
        }
    }
    SlabMeasures { area, volume }
}

/// # Safety
/// Both nodes are readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn slab_volume(p: *mut Json, slab: *mut Json) -> f64 {
    unsafe { slab_measures(PlanRef::from_raw(p), PlanRef::from_raw(slab)) }.volume
}

unsafe extern "C" fn place_slab(points: *mut Json) {
    if app().variant.get() == SLAB_CUT
        && !slab_target(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(floor_data()),
            PlanRef::from_raw(points),
            null_mut(),
        )
    {
        notice(wide_ptr!("Draw the hole inside a slab on this floor."));
        return;
    }
    let o: *mut Json = create(plan(), c"slabs".as_ptr().cast_mut(), level_id());
    put(o, c"pts".as_ptr().cast_mut(), copy(points));
    if app().variant.get() == SLAB_CUT {
        setbool(o, c"hole".as_ptr().cast_mut(), true);
    } else {
        setnum(o, c"top".as_ptr().cast_mut(), 0.0f64);
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            number(
                get(plan(), c"foundation".as_ptr().cast_mut()),
                c"slabThickness".as_ptr().cast_mut(),
                4.0f64,
            ),
        );
        if app().variant.get() == SLAB_EDGE {
            let edge: *mut Json = put(o, c"footing".as_ptr().cast_mut(), node(OBJECT));
            setnum(edge, c"width".as_ptr().cast_mut(), 12.0f64);
            setnum(edge, c"depth".as_ptr().cast_mut(), 16.0f64);
        }
    }
    select_one(o);
    changed(true);
}

#[no_mangle]
pub unsafe extern "C" fn foundation_click(pos: V) -> bool {
    if app().variant.get() != ROUND_PIER && app().variant.get() != SQUARE_PAD {
        return false;
    }
    let round0: bool = app().variant.get() == ROUND_PIER;
    let o: *mut Json = create(plan(), c"piers".as_ptr().cast_mut(), level_id());
    setxy(
        o,
        snap_position(pos, false, keydown(17), keydown(83), false),
    );
    setstr(
        o,
        c"shape".as_ptr().cast_mut(),
        if (round0 as i32) != 0 {
            c"round".as_ptr().cast_mut()
        } else {
            c"square".as_ptr().cast_mut()
        },
    );
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        (if (round0 as i32) != 0 { 12 } else { 24 }) as f64,
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        (if (round0 as i32) != 0 { 24 } else { 8 }) as f64,
    );
    setnum(o, c"top".as_ptr().cast_mut(), 0.0f64);
    select_one(o);
    changed(true);
    return true;
}

pub(crate) fn support_level(drawing: PlanRef) -> PlanRef {
    let foundation = drawing.field(c"foundation");
    let level = drawing
        .field(c"levels")
        .find_id(foundation.text(c"levelId"));
    if !level.is_null() && !foundation.is(c"type", c"slab") {
        level
    } else {
        first_site_floor(drawing)
    }
}

/// # Safety
/// Supply a readable plan. The floor belongs to that plan.
#[no_mangle]
pub unsafe extern "C" fn foundation_level(p: *mut Json) -> *mut Json {
    support_level(unsafe { PlanRef::from_raw(p) })
        .as_ptr()
        .cast_mut()
}

pub(crate) fn support_level_index(drawing: PlanRef<'_>) -> Option<i32> {
    drawing
        .field(c"levels")
        .child_index(support_level(drawing).as_ptr().cast_mut())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundationSwitch {
    Direct,
    UseBasement,
    RemoveFloor,
}

impl FoundationSwitch {
    pub(crate) fn check(drawing: PlanRef<'_>, next: PlanRef<'_>) -> Self {
        let prior = drawing.field(c"foundation");
        let current = drawing.field(c"levels").find_id(prior.text(c"levelId"));
        if next.is(c"type", c"slab") {
            if !current.is_null() {
                return Self::RemoveFloor;
            }
        } else if current.is_null()
            && !next.text(c"type").is_empty()
            && next.option(c"built", prior.flag(c"built"))
            && !spare_basement(drawing).is_null()
        {
            return Self::UseBasement;
        }
        Self::Direct
    }

    /// # Safety
    /// Run on the editor thread with a valid main window. A modal prompt
    /// can dispatch commands. Revalidate the drawing before editing it.
    pub(crate) unsafe fn confirm(self) -> bool {
        let question = match self {
            Self::Direct => return true,
            Self::UseBasement => wide_ptr!("Build on the existing floor below the first floor? Its height will change. Items on it will stay."),
            Self::RemoveFloor => wide_ptr!("Switching to a slab removes the foundation floor and its contents. Continue?"),
        };
        // SAFETY: static text and the editor window outlive the call. No
        // references to the plan are needed while waiting for an answer.
        unsafe {
            native_prompt(
                app().main.get(),
                question,
                wide_ptr!("Build Foundation"),
                4 | 48 | 256,
            ) == 6
        }
    }
}

/// # Safety
/// Both inputs are readable through the initial check. The main editor
/// owns the confirmation window. The caller must recheck after dispatch.
#[no_mangle]
pub unsafe extern "C" fn foundation_switch_allowed(p: *mut Json, next: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the plan and settings are borrowed only to select the prompt.
    let switch = unsafe { FoundationSwitch::check(PlanRef::from_raw(p), PlanRef::from_raw(next)) };
    unsafe { switch.confirm() }
}

#[no_mangle]
pub unsafe extern "C" fn foundation_specification(o: *mut Json) -> bool {
    if !o.is_null()
        && o == get(plan(), c"foundation".as_ptr().cast_mut())
        && (flag(o, c"built".as_ptr().cast_mut()) as i32) != 0
    {
        foundation_options(true);
        return true;
    }
    let slab: bool = find_id(get(plan(), c"slabs".as_ptr().cast_mut()), id(o)) == o;
    if o.is_null() || (!slab && find_id(get(plan(), c"piers".as_ptr().cast_mut()), id(o)) != o) {
        return false;
    }
    let temp: *mut Json = copy(o);
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let m: *mut Json = get(plan(), c"materials".as_ptr().cast_mut());
    let mut slot: [i8; 512] = [0; 512];
    snprintf(
        &raw mut slot as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(o),
        if (slab as i32) != 0 {
            c"surface".as_ptr().cast_mut()
        } else {
            c"body".as_ptr().cast_mut()
        },
    );
    setstr(
        temp,
        c"material".as_ptr().cast_mut(),
        if !get(m, &raw mut slot as *mut i8).is_null() {
            text(m, &raw mut slot as *mut i8)
        } else {
            c"concrete".as_ptr().cast_mut()
        },
    );
    setbool(
        temp,
        c"edge".as_ptr().cast_mut(),
        (get(o, c"footing".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    let mut f: [Setting; 10] = [
        Setting {
            page: wide_ptr!("Slab"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 4.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Slab"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Slab"),
            path: c"hole".as_ptr().cast_mut(),
            label: wide_ptr!("Cut a hole in slabs"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Slab"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"edge".as_ptr().cast_mut(),
            label: wide_ptr!("Thickened edge"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth below top"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.width".as_ptr().cast_mut(),
            label: wide_ptr!("Footing width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.offset".as_ptr().cast_mut(),
            label: wide_ptr!("Extension past edge"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1200i32 as f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.chamferWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer width"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.chamferHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
    ];
    let mut g: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Pier"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"round=Round pier|square=Square pad".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Diameter or width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (slab as i32) != 0 {
            wide_ptr!("Slab Specification")
        } else {
            wide_ptr!("Pier Specification")
        },
        target: temp,
        fields: if (slab as i32) != 0 {
            (&raw mut f as *mut Setting)
        } else {
            (&raw mut g as *mut Setting)
        },
        count: (if (slab as i32) != 0 {
            ((size_of::<[Setting; 10]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
        }),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if (slab as i32) != 0
            && (flag(temp, c"hole".as_ptr().cast_mut()) as i32) != 0
            && !flag(o, c"hole".as_ptr().cast_mut())
            && !slab_target(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(floor_data()),
                PlanRef::from_raw(o).field(c"pts"),
                o,
            )
        {
            drop(temp);
            release_finish_choices(materials);
            notice(wide_ptr!("A slab hole needs another slab on this floor."));
            return true;
        }
        if (*text(temp, c"material".as_ptr().cast_mut())) != 0 {
            setstr(
                m,
                &raw mut slot as *mut i8,
                text(temp, c"material".as_ptr().cast_mut()),
            );
        }
        if slab {
            if (flag(temp, c"edge".as_ptr().cast_mut()) as i32) != 0
                && !flag(temp, c"hole".as_ptr().cast_mut())
            {
                let foot: *mut Json = ensure(temp, c"footing".as_ptr().cast_mut(), OBJECT);
                if get(foot, c"depth".as_ptr().cast_mut()).is_null() {
                    setnum(foot, c"depth".as_ptr().cast_mut(), 16.0f64);
                }
                if get(foot, c"width".as_ptr().cast_mut()).is_null() {
                    setnum(foot, c"width".as_ptr().cast_mut(), 12.0f64);
                }
            } else {
                unset(temp, c"footing".as_ptr().cast_mut());
                unset(o, c"footing".as_ptr().cast_mut());
            }
        }
        unset(temp, c"edge".as_ptr().cast_mut());
        unset(temp, c"material".as_ptr().cast_mut());
        merge_fields(o, temp);
        changed(true);
    }
    drop(temp);
    release_finish_choices(materials);
    return true;
}

fn foundation_form() -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Foundation"), c"type", wide_str!("Type"), CHOICE)
        .options(
            c"crawlspace=Crawlspace|basement=Basement|slab=Monolithic slab|piers=Piers and beams",
        );
    fields.add(
        wide_str!("Foundation"),
        c"auto",
        wide_str!("Rebuild with first floor"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Foundation"),
            c"stemHeight",
            wide_str!("Crawlspace height"),
            POSITIVE,
        )
        .range(30., 6., 12000.);
    fields
        .add(
            wide_str!("Foundation"),
            c"basementHeight",
            wide_str!("Basement height"),
            POSITIVE,
        )
        .range(97.125, 24., 12000.);
    fields
        .add(
            wide_str!("Foundation"),
            c"wallThickness",
            wide_str!("Wall thickness"),
            POSITIVE,
        )
        .range(8., 2., 120.);
    fields
        .add(
            wide_str!("Foundation"),
            c"sillPlate",
            wide_str!("Treated sill plate"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Foundation"),
            c"vents",
            wide_str!("Crawlspace vents"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Foundation"),
            c"garageDrop",
            wide_str!("Garage floor drop"),
            DISTANCE,
        )
        .range(4., 0., 120.);
    fields
        .add(
            wide_str!("Foundation"),
            c"gradeAuto",
            wide_str!("Automatic finished grade"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Foundation"),
            c"grade",
            wide_str!("Finished grade"),
            DISTANCE,
        )
        .range(-19.5, -12000., 12000.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"footingWidth",
            wide_str!("Footing width"),
            POSITIVE,
        )
        .range(16., 2., 1200.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"footingDepth",
            wide_str!("Footing depth"),
            POSITIVE,
        )
        .range(8., 1., 1200.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"slabThickness",
            wide_str!("Slab thickness"),
            POSITIVE,
        )
        .range(4., 1., 1200.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"slabEdgeDepth",
            wide_str!("Slab edge depth"),
            POSITIVE,
        )
        .range(20., 2., 1200.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"slabChamfer",
            wide_str!("Chamfer slab edge"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"chamferWidth",
            wide_str!("Chamfer width"),
            DISTANCE,
        )
        .range(8., 0., 1200.);
    fields
        .add(
            wide_str!("Footings and slab"),
            c"chamferHeight",
            wide_str!("Chamfer height"),
            DISTANCE,
        )
        .range(8., 0., 1200.);
    fields
        .add(
            wide_str!("Piers"),
            c"pierHeight",
            wide_str!("Height to floor"),
            POSITIVE,
        )
        .range(36., 12., 12000.);
    fields
        .add(
            wide_str!("Piers"),
            c"pierSpacing",
            wide_str!("Maximum spacing"),
            POSITIVE,
        )
        .range(96., 24., 12000.);
    fields
        .add(
            wide_str!("Piers"),
            c"pierDiameter",
            wide_str!("Diameter"),
            POSITIVE,
        )
        .range(12., 4., 1200.);
    fields
}

/// # Safety
/// Only the active editor can edit the drawing and present the prompts.
/// Callers running a trial or default visit own its synchronous target.
unsafe fn foundation_options(build: bool) {
    if !editor_available() {
        return;
    }
    let visit = visiting_specs();
    let mark = if visit {
        None
    } else {
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        Some(mark)
    };
    // SAFETY: the original foundation is read only to construct a private
    // draft. Its storage may disappear while the form is open.
    let (mut draft, keep) = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let prior = drawing.field(c"foundation");
        let Some(mut draft) = prior.duplicate() else {
            return;
        };
        if prior.option(c"gradeAuto", true) {
            draft.edit().set_number(c"grade", site_grade(drawing));
        }
        (
            draft,
            build && app().contains_item(prior.as_ptr().cast_mut()),
        )
    };
    let title: &[u16] = if build {
        wide_str!("Build Foundation")
    } else {
        wide_str!("Foundation Defaults")
    };
    // SAFETY: the descriptors and draft are owned by this call.
    if !unsafe { foundation_form().edit(title, &mut draft) } {
        return;
    }
    if build {
        draft.edit().set_flag(c"built", true);
    }
    if mark
        .as_ref()
        .is_some_and(|target| !unsafe { target.current() })
    {
        return;
    }
    let switch = FoundationSwitch::check(unsafe { PlanRef::from_raw(plan()) }, draft.view());
    if let Some(target) = &mark {
        if !unsafe { switch.confirm() } || !unsafe { target.current() } {
            return;
        }
    }
    // SAFETY: both modal boundaries are closed. Acquire the live plan
    // again, and never reuse a floor pointer from before the rebuild.
    unsafe { select_one(null_mut()) };
    let ok = unsafe { apply_foundation(plan(), draft.as_mut_ptr()) };
    if ok && (build || switch == FoundationSwitch::RemoveFloor) {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if let Some(i) = support_level_index(drawing) {
            app().level.set(i);
        }
        if keep {
            unsafe { select_one(drawing.field(c"foundation").as_ptr().cast_mut()) };
        }
    }
    unsafe { changed(ok) };
}

#[no_mangle]
pub unsafe extern "C" fn delete_foundation(erase_selected: bool) {
    let p: *mut Json = plan();
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if !flag(f, c"built".as_ptr().cast_mut()) || (item_locked(f) as i32) != 0 {
        return;
    }
    let has_floor: bool = (find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(f, c"levelId".as_ptr().cast_mut()),
    ) != (null_mut::<c_void>() as *mut Json));
    let mixed: bool = (erase_selected as i32) != 0 && selection_count() > 1;
    let message: *mut u16 = if (has_floor as i32) != 0 {
        (if (mixed as i32) != 0 {
            wide_ptr!("Remove the selected items, the foundation and all items on its floor?")
        } else {
            wide_ptr!("Remove the foundation and all items on its floor?")
        })
    } else {
        (if (mixed as i32) != 0 {
            wide_ptr!("Remove the selected items and the foundation?")
        } else {
            wide_ptr!("Remove the foundation?")
        })
    };
    if native_prompt(
        app().main.get(),
        message,
        wide_ptr!("Delete Foundation"),
        ((4 | 48) | 256) as u32,
    ) != 6
    {
        return;
    }
    let opts: *mut Json = copy(f);
    setbool(opts, c"auto".as_ptr().cast_mut(), false);
    setbool(opts, c"built".as_ptr().cast_mut(), false);
    if mixed {
        erase_selection();
    } else {
        select_one(null_mut::<Json>());
    }
    clear_entity_bindings(p, f);
    let ok: bool = apply_foundation(p, opts);
    drop(opts);
    if (ok as i32) != 0 && (has_floor as i32) != 0 && app().level.get() > 0 {
        app().level.update(|old| old - (1));
    }
    changed(ok);
}

#[no_mangle]
pub unsafe extern "C" fn foundation_command(cmd: i32) -> bool {
    let p: *mut Json = plan();
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if (cmd == FOUNDATION_AUTO || cmd == FOUNDATION_SELECT || cmd == FOUNDATION_REMOVE)
        && (!flag(f, c"built".as_ptr().cast_mut()) || (item_locked(f) as i32) != 0)
    {
        return true;
    }
    'cases1: {
        match cmd {
            BASEMENT | FOUNDATION_DEFAULTS => {
                foundation_options(cmd == BASEMENT);
            }
            FOUNDATION_AUTO => {
                let keep: bool = selected(f);
                let opts: *mut Json = copy(f);
                setbool(
                    opts,
                    c"auto".as_ptr().cast_mut(),
                    !flag(f, c"auto".as_ptr().cast_mut()),
                );
                select_one(null_mut::<Json>());
                let ok: bool = apply_foundation(p, opts);
                drop(opts);
                if (ok as i32) != 0 && (keep as i32) != 0 {
                    select_one(get(p, c"foundation".as_ptr().cast_mut()));
                }
                changed(ok);
                break 'cases1;
            }
            FOUNDATION_SELECT => {
                let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
                let l: *mut Json = foundation_level(p);
                set_tool(SELECT_TOOL);
                {
                    let mut i: i32 = 0;
                    while i < count(levels) {
                        if at(levels, i) == l && app().level.get() != i {
                            change_floor(i);
                        }
                        i += 1;
                    }
                }
                select_one(f);
                panel(P_PROPERTIES);
                update_ui();
                redraw();
                break 'cases1;
            }
            FOUNDATION_REMOVE => {
                delete_foundation(false);
            }
            SLAB_DRAW | SLAB_EDGE | SLAB_CUT => {
                begin_sketch(RECT_TOOL, cmd, true, Some(place_slab), None);
            }
            ROUND_PIER | SQUARE_PAD => {
                begin_variant(RECT_TOOL, cmd, None);
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[cfg(test)]
mod support_tests {
    use super::*;

    fn same(a: V, b: V) -> bool {
        dist(a, b) < 1e-9
    }

    fn edge(a: (f64, f64), b: (f64, f64), left: i32, right: i32) -> BoundaryEdge {
        BoundaryEdge {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            left,
            right,
            bearing: left == ROOM && right == ROOM,
            thickness: 6.0,
        }
    }

    /// A counter-clockwise room outline, with the room on the left of each edge.
    fn outline(corners: &[(f64, f64)]) -> Vec<BoundaryEdge> {
        (0..corners.len())
            .map(|i| edge(corners[i], corners[(i + 1) % corners.len()], ROOM, OUTSIDE))
            .collect()
    }

    const SQUARE: [(f64, f64); 4] = [(0., 0.), (100., 0.), (100., 100.), (0., 100.)];

    #[test]
    fn exterior_lines_move_to_the_support_centre_and_meet_at_corners() {
        let lines = support_lines_from(&outline(&SQUARE), 8.0, false);
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|s| s.exterior && !s.garage));
        assert!(same(lines[0].a, v(1., 1.)) && same(lines[0].b, v(99., 1.)));
        assert!(same(lines[2].a, v(99., 99.)) && same(lines[2].b, v(1., 99.)));
    }

    #[test]
    fn split_walls_join_into_one_closed_ring() {
        let corners = [
            (0., 0.),
            (50., 0.),
            (100., 0.),
            (100., 100.),
            (50., 100.),
            (0., 100.),
        ];
        let mut lines = support_lines_from(&outline(&corners), 6.0, true);
        assert_eq!(lines.len(), 4);
        assert!(same(lines[0].a, v(0., 0.)) && same(lines[0].b, v(100., 0.)));
        let rings = ring_loops(&mut lines);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 4);
        assert!(lines.iter().all(|s| s.used));
    }

    #[test]
    fn a_bearing_wall_stops_the_join_and_is_left_out_of_the_perimeter() {
        let corners = [
            (0., 0.),
            (50., 0.),
            (100., 0.),
            (100., 100.),
            (50., 100.),
            (0., 100.),
        ];
        let mut edges = outline(&corners);
        edges.push(edge((50., 0.), (50., 100.), ROOM, ROOM));
        let all = support_lines_from(&edges, 6.0, false);
        assert_eq!(all.len(), 7);
        assert_eq!(all.iter().filter(|s| !s.exterior).count(), 1);
        assert_eq!(support_lines_from(&edges, 6.0, true).len(), 4);
        edges[6].bearing = false;
        assert_eq!(support_lines_from(&edges, 6.0, false).len(), 4);
    }

    #[test]
    fn garage_sides_are_kept_through_a_join() {
        let mut edges = outline(&[(0., 0.), (50., 0.), (100., 0.), (100., 100.), (0., 100.)]);
        edges[1].left = GARAGE;
        let lines = support_lines_from(&edges, 6.0, true);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines.iter().filter(|s| s.garage).count(), 1);
        assert!(lines[0].garage && same(lines[0].b, v(100., 0.)));
    }

    #[test]
    fn large_outlines_use_the_hashed_index_with_the_same_result() {
        let mut corners: Vec<(f64, f64)> = (0..40).map(|i| (i as f64 * 10.0, 0.0)).collect();
        corners.extend([(400., 0.), (400., 100.), (0., 100.)]);
        let edges = outline(&corners);
        assert!(edges.len() >= 32);
        let mut lines = support_lines_from(&edges, 6.0, true);
        assert_eq!(lines.len(), 4);
        assert!(same(lines[0].a, v(0., 0.)) && same(lines[0].b, v(400., 0.)));
        let rings = ring_loops(&mut lines);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 4);
    }

    #[test]
    fn the_index_finds_moved_ends_and_lists_lines_in_order() {
        // Cells may collide, so a lookup can list extra lines. It must never
        // miss one, and callers rely on ascending order without repeats.
        let lines: Vec<Support> = (0..40)
            .map(|i| Support {
                a: v(i as f64 * 10.0, 0.0),
                b: v(i as f64 * 10.0 + 10.0, 0.0),
                ..Default::default()
            })
            .collect();
        let mut ends = Endpoints::new(&lines);
        assert!(ends.hashed());
        ends.near(v(100., 0.), Some(v(200., 0.)));
        assert!([9, 10, 19, 20].iter().all(|i| ends.items.contains(i)));
        assert!(ends.items.windows(2).all(|pair| pair[0] < pair[1]));
        let moved = v(-500.5, 7.5);
        ends.near(moved, None);
        assert!(!ends.items.contains(&10));
        ends.relink(10 * 2, v(100., 0.), moved);
        ends.near(moved, None);
        assert!(ends.items.contains(&10));
        ends.near(v(110., 0.), None);
        assert!(ends.items.contains(&10) && ends.items.contains(&11));
        let mut few = Endpoints::new(&lines[..3]);
        assert!(!few.hashed());
        few.near(v(900., 900.), None);
        assert_eq!(few.items, [0, 1, 2]);
    }

    #[test]
    fn open_runs_make_no_ring() {
        let mut edges = outline(&SQUARE);
        edges.pop();
        let mut lines = support_lines_from(&edges, 6.0, true);
        assert!(ring_loops(&mut lines).is_empty());
    }

    #[test]
    fn generated_wall_ends_keep_a_run_split() {
        let run = |a: f64, b: f64| Support {
            a: v(a, 0.),
            b: v(b, 0.),
            dir: v(1., 0.),
            ..Default::default()
        };
        let branch = Support {
            a: v(50., 0.),
            b: v(50., 40.),
            dir: v(0., 1.),
            ..Default::default()
        };
        let mut joined = vec![run(0., 50.), run(50., 100.), branch];
        join_lines(&mut joined, Some(&[]));
        assert_eq!(joined.len(), 2);
        assert!(same(joined[0].b, v(100., 0.)));
        let wall = Break {
            a: v(0., 0.),
            b: v(50., 0.),
            axis: v(1., 0.),
        };
        let mut kept = vec![run(0., 50.), run(50., 100.), branch];
        join_lines(&mut kept, Some(&[wall]));
        assert_eq!(kept.len(), 3);
        let mut plain = vec![run(0., 50.), run(50., 100.), branch];
        join_lines(&mut plain, None);
        assert_eq!(plain.len(), 3);
    }

    #[test]
    fn girders_cross_the_ring_and_piers_share_their_ends() {
        let ring = vec![v(0., 0.), v(200., 0.), v(200., 100.), v(0., 100.)];
        let mut beams: Vec<Girder> = Vec::new();
        add_girder(&mut beams, v(0., 0.), v(0.5, 0.));
        assert!(beams.is_empty());
        let piers = pier_girders(&mut beams, &[ring], v(1., 0.), 48.0);
        assert_eq!(beams.len(), 1);
        assert!(same(beams[0][0], v(2.25, 50.)) && same(beams[0][1], v(197.75, 50.)));
        assert_eq!(piers.len(), 6);
        assert!(same(piers[0], v(2.25, 50.)) && same(piers[5], v(197.75, 50.)));
    }

    #[test]
    fn girders_stop_at_the_segment_limit() {
        let mut beams: Vec<Girder> = vec![[v(0., 0.), v(10., 0.)]; BASE_SEGMENTS as usize];
        add_girder(&mut beams, v(0., 0.), v(10., 0.));
        assert_eq!(beams.len(), BASE_SEGMENTS as usize);
    }

    #[test]
    fn old_walls_match_by_ends_first_and_then_by_overlap() {
        let wall = |a: f64, b: f64, used: bool| OldSupport {
            wall: null_mut(),
            a: v(a, 0.),
            b: v(b, 0.),
            axis: v(1., 0.),
            used,
        };
        let s = Support {
            a: v(0., 0.),
            b: v(100., 0.),
            dir: v(1., 0.),
            ..Default::default()
        };
        let old = [wall(0., 60., false), wall(100., 0., false)];
        assert_eq!(support_match(&old, &s, true), Some(1));
        let old = [
            wall(0., 30., false),
            wall(20., 90., false),
            wall(100., 0., true),
        ];
        assert_eq!(support_match(&old, &s, true), None);
        assert_eq!(support_match(&old, &s, false), Some(1));
        assert_eq!(footing_source(&old, v(1., 0.), v(25., 10.)), Some(0));
        assert_eq!(footing_source(&old, v(1., 0.), v(25., 70.)), None);
        assert_eq!(footing_source(&old, v(0., 1.), v(25., 10.)), None);
    }

    #[test]
    fn openings_return_to_the_nearest_wall_on_the_level() {
        let source = br#"{"walls":[{"levelId":"b","a":{"x":0,"y":0},"b":{"x":100,"y":0}},{"levelId":"f","kind":"divider","a":{"x":0,"y":3},"b":{"x":100,"y":3}},{"levelId":"f","a":{"x":0,"y":5},"b":{"x":100,"y":5}},{"levelId":"f","a":{"x":0,"y":40},"b":{"x":100,"y":40}}]}"#;
        let drawing = json::Owned::from_bytes(source).unwrap();
        let plan = drawing.view();
        let walls = plan.field(c"walls");
        let (index, offset) = opening_host(walls, c"f", v(30., 2.)).unwrap();
        assert_eq!((index, offset), (2, 30.));
        assert!(opening_host(walls, c"f", v(30., 20.)).is_none());
        assert!(opening_host(walls, c"f", v(130., 5.)).is_none());
        let breaks = level_breaks(plan, walls.at(2));
        assert!(breaks.is_empty());
        assert_eq!(ring_points(walls).len(), 4);
    }

    #[test]
    fn vent_callback_can_replace_its_source() {
        struct Rebuild {
            plan: json::Owned,
            centers: Vec<f64>,
        }
        unsafe extern "C" fn change(context: *mut c_void, center: V, _: V, _: V, _: f64, _: f64) {
            // SAFETY: the test supplies this context for the whole visit.
            let current = unsafe { &mut *context.cast::<Rebuild>() };
            current.centers.push(center.x);
            if current.centers.len() == 1 {
                current.plan = json::Owned::empty_object();
            }
        }
        let mut current = Rebuild {
            plan: json::Owned::from_bytes(
                br#"{
              "foundation":{"built":true,"type":"crawlspace"},
              "walls":[{"id":"w","foundationAuto":true,"height":42,"thickness":8,
                        "a":{"x":0,"y":0},"b":{"x":480,"y":0}}],
              "openings":[{"wallId":"w","offset":180,"width":20}]
            }"#,
            )
            .unwrap(),
            centers: Vec::new(),
        };
        let source = current.plan.as_mut_ptr();
        let wall = current
            .plan
            .view()
            .field(c"walls")
            .at(0)
            .as_ptr()
            .cast_mut();
        let mut edge = Stretch {
            a: v(0., 0.),
            b: v(480., 0.),
            left: 0,
            right: -1,
            wall,
        };
        let mut faces = Faces {
            edge: &raw mut edge,
            edges: 1,
            ..Default::default()
        };
        // SAFETY: all geometry is live on entry. The callback owns the
        // drawing after the initial layout is copied, and only replaces it once.
        let count = unsafe {
            foundation_vents(
                source,
                wall,
                &raw mut faces,
                Some(change),
                (&raw mut current).cast(),
            )
        };
        assert_eq!(count, 3);
        assert_eq!(current.centers, [60., 300., 420.]);
        assert!(current.plan.view().field(c"walls").is_null());
    }

    #[test]
    fn slab_budget_only_counts_accepted_cuts() {
        let mut drawing = json::Owned::empty_object();
        let mut root = drawing.edit();
        let mut slabs = root.require_array(c"slabs");
        let mut slab = slabs.append_object();
        slab.set_text(c"levelId", c"L");
        slab.replace(
            c"pts",
            owned_ring(footprint_points(v(0., 0.), 0., 100., 100.)),
        );
        for (level, x, n) in [
            (c"upper", 0., 4),
            (c"L", 120., 4),
            (c"L", 0., 2),
            (c"L", 0., 2045),
            (c"L", 0., 2041),
            (c"L", 0., 4),
            (c"L", 20., 3),
        ] {
            let mut hole = slabs.append_object();
            hole.set_text(c"levelId", level);
            hole.set_flag(c"hole", true);
            hole.replace(
                c"pts",
                owned_ring((0..n).map(|i| {
                    add(
                        v(x, 0.),
                        rotate(v(5., 0.), std::f64::consts::TAU * i as f64 / n as f64),
                    )
                })),
            );
        }
        let plan = root.view();
        let slab = plan.field(c"slabs").at(0);
        let counts: Vec<_> = slab_openings(plan, slab).map(PlanRef::count).collect();
        assert_eq!(counts, [2041, 3]);
        let cut = plan.field(c"slabs").at(1);
        assert_eq!(slab_openings(plan, cut).count(), 0);
        assert_eq!(slab_measures(plan, cut).volume, 0.);
    }

    #[test]
    fn pier_outlines_respect_the_native_output_length() {
        let square =
            json::Owned::from_bytes(br#"{"shape":"square","width":10,"x":15,"y":12}"#).unwrap();
        let outline = PierOutline::read(square.view());
        assert_eq!(outline.points().len(), 4);
        assert_eq!(outline_area(outline.points()).abs(), 100.);
        let mut output = [v(99., 99.); 5];
        // SAFETY: the square branch writes four points to this five point array.
        let n = unsafe { pier_outline(square.as_ptr().cast_mut(), output.as_mut_ptr()) };
        assert_eq!(n, 4);
        assert!(same(output[4], v(99., 99.)));
        let round = PierOutline::round(v(-1., 12.), 8.);
        assert_eq!(round.points().len(), 32);
        assert!(round
            .points()
            .iter()
            .all(|&p| (dist(p, v(-1., 12.)) - 4.).abs() < 1e-9));
    }
}
