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

unsafe fn side_kind(p: *mut Json, f: &Faces, i: i32) -> i32 {
    if i < 0 || i >= f.n || f.room.is_null() {
        return OUTSIDE;
    }
    let room: *mut Room = f.room.offset(i as isize);
    if !building_room(p, room) {
        return OUTSIDE;
    }
    return if strcmp(
        room_kind(scene_library(), p, (*room).tag),
        c"garage".as_ptr().cast_mut(),
    ) == 0
    {
        GARAGE
    } else {
        ROOM
    };
}

/// Reads the detected room edges once so the layout itself needs no pointers.
unsafe fn boundary_edges(p: *mut Json, f: *mut Faces) -> Vec<BoundaryEdge> {
    let f: &Faces = &*f;
    let stretches: &[Stretch] = if f.edge.is_null() || f.edges <= 0 {
        &[]
    } else {
        // SAFETY: detect owns `edges` entries until free_faces.
        std::slice::from_raw_parts(f.edge, f.edges as usize)
    };
    let mut edges: Vec<BoundaryEdge> = Vec::with_capacity(stretches.len());
    for e in stretches {
        let left: i32 = side_kind(p, f, e.left);
        let right: i32 = side_kind(p, f, e.right);
        let outside: bool = left == OUTSIDE || right == OUTSIDE;
        edges.push(BoundaryEdge {
            a: e.a,
            b: e.b,
            left,
            right,
            bearing: left == ROOM
                && right == ROOM
                && flag(e.wall, c"bearingFooting".as_ptr().cast_mut()),
            thickness: if outside {
                num(e.wall, c"thickness".as_ptr().cast_mut())
            } else {
                0.0f64
            },
        });
    }
    return edges;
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

unsafe fn support_lines(p: *mut Json, f: *mut Faces, width: f64, perimeter: bool) -> Vec<Support> {
    return support_lines_from(&boundary_edges(p, f), width, perimeter);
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

unsafe fn loops_from_lines(lines: &mut [Support]) -> *mut Json {
    let rings: *mut Json = node(ARRAY);
    for points in ring_loops(lines) {
        let ring: *mut Json = node(ARRAY);
        for q in points {
            push(ring, point(q));
        }
        if normalize_outline(ring) {
            push(rings, ring);
        } else {
            drop(ring);
        }
    }
    return rings;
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

unsafe fn put_girders(result: *mut Json, key: &CStr, beams: &[Girder]) {
    let list: *mut Json = put(result, key.as_ptr().cast_mut(), node(ARRAY));
    // SAFETY: the list was just created and is only reachable from here.
    let mut list = PlanEdit::from_raw(list);
    for &[a, b] in beams {
        let mut item = list.append_object();
        item.set_point(c"a", a);
        item.set_point(c"b", b);
    }
}

#[no_mangle]
pub unsafe extern "C" fn level_footprints(p: *mut Json, faces: *mut Faces) -> *mut Json {
    if (*faces).limited {
        return null_mut::<Json>();
    }
    let mut lines: Vec<Support> = support_lines(p, faces, 0.0f64, true);
    return loops_from_lines(&mut lines);
}

#[no_mangle]
pub unsafe extern "C" fn site_footprints(p: *mut Json) -> *mut Json {
    let l: *mut Json = site_floor(p);
    if l.is_null() {
        return node(ARRAY);
    }
    let mut faces = DetectedFaces::new(PlanRef::from_raw(p), PlanRef::from_raw(l).id());
    let rings = level_footprints(p, faces.as_ptr_for_read());
    if rings.is_null() {
        node(ARRAY)
    } else {
        rings
    }
}

#[no_mangle]
pub unsafe extern "C" fn foundation_layout(p: *mut Json) -> *mut Json {
    let result: *mut Json = node(OBJECT);
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    if l.is_null() || !flag(f, c"built".as_ptr().cast_mut()) {
        return result;
    }
    let piers: bool = is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut());
    let edges = {
        let mut faces = DetectedFaces::new(PlanRef::from_raw(p), PlanRef::from_raw(l).id());
        boundary_edges(p, faces.as_ptr_for_read())
    };

    let mut outline: Vec<Support> = support_lines_from(&edges, 0.0f64, true);
    let rings: *mut Json = put(
        result,
        c"loops".as_ptr().cast_mut(),
        loops_from_lines(&mut outline),
    );
    if is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        let width: f64 = number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64);
        let mut bearing: Vec<Girder> = Vec::new();
        for s in support_lines_from(&edges, width, false) {
            if !s.exterior && !s.garage {
                add_girder(&mut bearing, s.a, s.b);
            }
        }
        put_girders(result, c"bearing", &bearing);
    }
    if piers {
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
        // SAFETY: the rings belong to `result` and are not edited while read.
        let outlines: Vec<Vec<V>> = items(PlanRef::from_raw(rings)).map(ring_points).collect();
        let spacing: f64 = clamp(
            number(f, c"pierSpacing".as_ptr().cast_mut(), 96.0f64),
            24.0f64,
            12000.0f64,
        );
        let posts: Vec<V> = pier_girders(&mut beams, &outlines, axis, spacing);
        put_girders(result, c"beams", &beams);
        let list: *mut Json = put(result, c"piers".as_ptr().cast_mut(), node(ARRAY));
        for q in posts {
            push(list, point(q));
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn grade_height(p: *mut Json) -> f64 {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let floor1: *mut Json = site_floor(p);
    if !option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
        return number(f, c"grade".as_ptr().cast_mut(), -19.5f64);
    }
    if is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        return -8i32 as f64;
    }
    if is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) {
        return ((-num(floor1, c"floorThickness".as_ptr().cast_mut()))
            - number(f, c"pierHeight".as_ptr().cast_mut(), 36.0f64))
            + 12.0f64;
    }
    return (-num(floor1, c"floorThickness".as_ptr().cast_mut()))
        - (if (option(f, c"sillPlate".as_ptr().cast_mut(), true) as i32) != 0 {
            1.5f64
        } else {
            0.0f64
        })
        - 6.0f64;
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

unsafe fn foundation_tags(p: *mut Json, level: *mut Json, above: *mut Faces) -> bool {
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
        let garage = side_kind(p, &*above, room_at(above, room.label)) == GARAGE;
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
unsafe fn layout_supports(p: *mut Json, level: *mut Json, lines: &mut Vec<Support>) -> bool {
    let manual: bool = {
        // SAFETY: nothing edits the plan while these views are in use.
        let plan = PlanRef::from_raw(p);
        let floor = PlanRef::from_raw(level);
        join_lines(lines, Some(&level_breaks(plan, floor)));
        items(plan.field(c"walls"))
            .any(|w| w.is(c"levelId", floor.id()) && !w.flag(c"foundationAuto"))
    };
    if !manual {
        return true;
    }
    let mut pieces: Vec<Support> = Vec::new();
    for s in lines.iter() {
        let mut size: i32 = 0;
        let spans: *mut FreeWallInterval = wall_spans(
            p,
            id(level),
            s.a,
            s.b,
            true,
            null_mut::<*mut Json>(),
            &raw mut size,
        );
        let open: Vec<FreeWallInterval> = if spans.is_null() || size <= 0 {
            Vec::new()
        } else {
            // SAFETY: wall_spans returns `size` entries which the caller frees.
            std::slice::from_raw_parts(spans, size as usize).to_vec()
        };
        free(spans as *mut c_void);
        if open.len() > BASE_SEGMENTS as usize - pieces.len() {
            return false;
        }
        let axis: V = unit(sub(s.b, s.a));
        for span in &open {
            pieces.push(Support {
                a: precise(add(s.a, mul(axis, span.start))),
                b: precise(add(s.a, mul(axis, span.end))),
                ..*s
            });
        }
    }
    *lines = pieces;
    return true;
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
        refit_openings(p);
    }
}

unsafe fn match_supports(p: *mut Json, level: *mut Json, lines: &mut Vec<Support>) -> bool {
    if !layout_supports(p, level, lines) {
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
    let mut flags: [*mut i8; 6] = [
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
    let mut keys: [*mut i8; 2] = [c"slabs".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()];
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
    let mut faces = DetectedFaces::new(PlanRef::from_raw(p), PlanRef::from_raw(l).id());
    if faces.limited() {
        return false;
    }
    let occupied = faces
        .rooms()
        .iter()
        .any(|room| building_room(p, std::ptr::from_ref(room).cast_mut()));
    let mut level: *mut Json = find_id(levels, text(f, c"levelId".as_ptr().cast_mut()));
    if !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && (!level.is_null() || (occupied as i32) != 0)
    {
        if level.is_null() {
            if count(levels) >= 256 {
                return false;
            }
            level = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
            // SAFETY: create appended the level, so `levels` owns count(levels)
            // child slots. Shift the others up and put the new level first.
            let slots: &mut [*mut Json] =
                std::slice::from_raw_parts_mut((*levels).child, count(levels) as usize);
            slots.copy_within(..slots.len() - 1, 1);
            slots[0] = level;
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
                support_lines(
                    p,
                    faces.as_ptr_for_read(),
                    number(f, c"wallThickness".as_ptr().cast_mut(), 8.0f64),
                    false,
                )
            };
        let ok: bool =
            lines.len() <= BASE_SEGMENTS as usize && match_supports(p, level, &mut lines);
        if !ok || !foundation_tags(p, level, faces.as_ptr_for_read()) {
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

unsafe fn unclaimed_basement(p: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let first: *mut Json = site_floor(p);
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if i != 0
                && at(levels, i) == first
                && (is(
                    at(levels, i - 1),
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                return at(levels, i - 1);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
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
                        if !delete_level(p, i) {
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
            level = unclaimed_basement(p);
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

fn sill_depth_for(p: PlanRef<'_>, w: PlanRef<'_>) -> f64 {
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

#[no_mangle]
pub unsafe extern "C" fn footing_corners(p: *mut Json, w: *mut Json, faces: *mut Faces, q: *mut V) {
    section_corners(p, w, WALL_FOOTING, 0.0f64, length(vec(w)), q);
    let amount: f64 = footing_offset(p, w);
    if fabs(amount) < 1e-05f64 {
        return;
    }
    let mut side: i32 = 1;
    let mut best: f64 = 0.0f64;
    {
        let mut j: i32 = 0;
        while !faces.is_null() && j < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(j as isize);
                if e.wall == w && outside_span(e) != 0 && dist(e.a, e.b) > best {
                    best = dist(e.a, e.b);
                    side = outside_span(e);
                }
            }
            j += 1;
        }
    }
    let shift: V = mul(perp(unit(vec(w))), (-amount) * (side as f64));
    {
        let mut i: i32 = 0;
        while i < 4 {
            (*q.offset(i as isize)) = add(*q.offset(i as isize), shift);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn foundation_vents(
    p: *mut Json,
    w: *mut Json,
    faces: *mut Faces,
    build: Option<VentBuilder>,
    ctx: *mut c_void,
) -> i32 {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    if faces.is_null()
        || !flag(w, c"foundationAuto".as_ptr().cast_mut())
        || !flag(f, c"built".as_ptr().cast_mut())
        || !is(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        )
        || !option(f, c"vents".as_ptr().cast_mut(), true)
    {
        return 0;
    }
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(w, c"levelId".as_ptr().cast_mut()),
    );
    let concrete: f64 = (num(level, c"elevation".as_ptr().cast_mut())
        + num(w, c"height".as_ptr().cast_mut()))
        - sill_depth(p, w);
    let exposure: f64 =
        concrete - number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    if exposure < 3.5f64 {
        return 0;
    }
    let axis: V = unit(vec(w));
    let mut total: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(j as isize);
                if e.wall != w || outside_span(e) == 0 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let len: f64 = dist(e.a, e.b);
                if len < 60.0f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let n: i32 = clamp(floor(len / 120.0f64), 1.0f64, 512.0f64) as i32;
                let normal: V = mul(perp(axis), outside_span(e) as f64);
                let s0: f64 = dot(sub(e.a, pt(w, c"a".as_ptr().cast_mut())), axis);
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < n {
                        {
                            let pos: f64 = s0 + (len * ((k as f64) + 0.5f64)) / (n as f64);
                            let mut clear: bool = true;
                            {
                                let mut i: i32 = 0;
                                'cycle3: while i < count(ops) {
                                    {
                                        let op: *mut Json = at(ops, i);
                                        if ((is(op, c"wallId".as_ptr().cast_mut(), id(w)) as i32)
                                            != 0
                                            && fabs(num(op, c"offset".as_ptr().cast_mut()) - pos)
                                                < num(op, c"width".as_ptr().cast_mut()) * 0.5f64
                                                    + 20.0f64)
                                        {
                                            clear = false;
                                            break 'cycle3;
                                        }
                                    }
                                    i += 1;
                                }
                            }
                            if !clear {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            total += 1;
                            let c: V = add(
                                along(w, pos),
                                mul(normal, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
                            );
                            if let Some(build) = build {
                                build(
                                    ctx,
                                    c,
                                    axis,
                                    normal,
                                    concrete - 0.75f64,
                                    fmin(6.0f64, exposure - 1.5f64),
                                );
                            }
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    return total;
}

#[no_mangle]
pub unsafe extern "C" fn pier_pad(f: *mut Json) -> f64 {
    let f = PlanRef::from_raw(f);

    return fmax(24.0f64, round(f.number(c"pierDiameter", 12.0f64) * 2.0f64));
}

#[no_mangle]
pub unsafe extern "C" fn pier_outline(pier: *mut Json, q: *mut V) -> i32 {
    let square: bool = is(
        pier,
        c"shape".as_ptr().cast_mut(),
        c"square".as_ptr().cast_mut(),
    );
    let width: f64 = clamp(
        number(
            pier,
            c"width".as_ptr().cast_mut(),
            (if (square as i32) != 0 { 24 } else { 12 }) as f64,
        ),
        0.1f64,
        12000.0f64,
    );
    if square {
        footprint(
            xy(pier),
            num(pier, c"rotation".as_ptr().cast_mut()),
            width,
            width,
            q,
        );
        return 4;
    }
    {
        let mut i: i32 = 0;
        while i < 32 {
            (*q.offset(i as isize)) = add(
                xy(pier),
                rotate(
                    v(width / 2.0f64, 0.0f64),
                    (2.0f64 * 3.141592653589793f64 * (i as f64)) / 32.0f64,
                ),
            );
            i += 1;
        }
    }
    return 32;
}

unsafe fn slab_anchor(pts: *mut Json) -> V {
    // SAFETY: the ring is only read here.
    let mut q: Vec<V> = ring_points(PlanRef::from_raw(pts));
    let n: i32 = q.len() as i32;
    return polygon_label(q.as_mut_ptr(), n, ring_area(q.as_mut_ptr(), n));
}

unsafe fn slab_target(pts: *mut Json, exclude: *mut Json) -> bool {
    let p: *mut Json = plan();
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if count(pts) < 3 || count(pts) > 2048 {
        return false;
    }
    let center: V = slab_anchor(pts);
    {
        let mut i: i32 = 0;
        while i < count(slabs) {
            {
                let o: *mut Json = at(slabs, i);
                if o != exclude
                    && (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0
                    && !flag(o, c"hole".as_ptr().cast_mut())
                    && (in_outline(get(o, c"pts".as_ptr().cast_mut()), center) as i32) != 0
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
        && (is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32) != 0
        && floor_data() == site_floor(p)
    {
        let rings: *mut Json = site_footprints(p);
        let mut hit: bool = false;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(rings) {
                if in_outline(at(rings, i), center) {
                    hit = true;
                    break 'cycle2;
                }
                i += 1;
            }
        }
        drop(rings);
        return hit;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn slab_cuts(p: *mut Json, slab: *mut Json) -> *mut Json {
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let rings: *mut Json = node(ARRAY);
    let poly: *mut Json = get(slab, c"pts".as_ptr().cast_mut());
    if ((flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0
        || count(poly) < 3
        || count(poly) > 2048)
    {
        return rings;
    }
    let mut vertices: i32 = count(poly);
    // SAFETY: the outline is only read here.
    let mut q: Vec<V> = ring_points(PlanRef::from_raw(poly));
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(slabs) {
            {
                let h: *mut Json = at(slabs, i);
                let pts: *mut Json = get(h, c"pts".as_ptr().cast_mut());
                if !flag(h, c"hole".as_ptr().cast_mut())
                    || !is(
                        h,
                        c"levelId".as_ptr().cast_mut(),
                        text(slab, c"levelId".as_ptr().cast_mut()),
                    )
                    || count(pts) < 3
                    || count(pts) + vertices > 2048
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if inside(slab_anchor(pts), q.as_mut_ptr(), count(poly)) {
                    push(rings, copy(pts));
                    vertices += count(pts);
                }
            }
            i += 1;
        }
    }
    return rings;
}

#[no_mangle]
pub unsafe extern "C" fn monolithic_slab(p: *mut Json, ring: *mut Json) -> *mut Json {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let s: *mut Json = node(OBJECT);
    let foot: *mut Json = put(s, c"footing".as_ptr().cast_mut(), node(OBJECT));
    setstr(s, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
    put(s, c"pts".as_ptr().cast_mut(), copy(ring));
    setnum(
        s,
        c"thickness".as_ptr().cast_mut(),
        number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64),
    );
    setnum(
        foot,
        c"width".as_ptr().cast_mut(),
        number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
    );
    setnum(
        foot,
        c"depth".as_ptr().cast_mut(),
        number(f, c"slabEdgeDepth".as_ptr().cast_mut(), 20.0f64),
    );
    if option(f, c"slabChamfer".as_ptr().cast_mut(), true) {
        setnum(
            foot,
            c"chamferWidth".as_ptr().cast_mut(),
            number(f, c"chamferWidth".as_ptr().cast_mut(), 8.0f64),
        );
        setnum(
            foot,
            c"chamferHeight".as_ptr().cast_mut(),
            number(f, c"chamferHeight".as_ptr().cast_mut(), 8.0f64),
        );
    }
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn slab_volume(p: *mut Json, slab: *mut Json) -> f64 {
    let pts: *mut Json = get(slab, c"pts".as_ptr().cast_mut());
    let f: *mut Json = get(slab, c"footing".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if ((flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0 || n < 3 || n > 2048) {
        return 0.0f64;
    }
    let t: f64 = number(slab, c"thickness".as_ptr().cast_mut(), 4.0f64);
    let depth: f64 = num(f, c"depth".as_ptr().cast_mut()) - t;
    let holes: *mut Json = slab_cuts(p, slab);
    let mut volume: f64 = t * sheet_area(pts, holes);
    drop(holes);
    if depth <= 0.0f64 || num(f, c"width".as_ptr().cast_mut()) <= 0.0f64 {
        return volume;
    }
    // SAFETY: the outline is only read here. Each ring below has n points.
    let mut q: Vec<V> = ring_points(PlanRef::from_raw(pts));
    let mut outer: Vec<V> = vec![V::default(); q.len()];
    let mut inner: Vec<V> = vec![V::default(); q.len()];
    if !offset_ring(
        q.as_mut_ptr(),
        n,
        -num(f, c"offset".as_ptr().cast_mut()),
        outer.as_mut_ptr(),
    ) {
        outer.copy_from_slice(&q);
    }
    let hollow: bool = offset_ring(
        q.as_mut_ptr(),
        n,
        num(f, c"width".as_ptr().cast_mut()) - num(f, c"offset".as_ptr().cast_mut()),
        inner.as_mut_ptr(),
    );
    let inside_area: f64 = if hollow {
        fabs(ring_area(inner.as_mut_ptr(), n))
    } else {
        0.0f64
    };
    volume += fmax(0.0f64, fabs(ring_area(outer.as_mut_ptr(), n)) - inside_area) * depth;
    if hollow {
        let run: f64 = fmax(0.0f64, num(f, c"chamferWidth".as_ptr().cast_mut()));
        let rise: f64 = clamp(num(f, c"chamferHeight".as_ptr().cast_mut()), 0.0f64, depth);
        for (i, &a) in inner.iter().enumerate() {
            volume += dist(a, inner[(i + 1) % inner.len()]) * run * rise * 0.5f64;
        }
    }
    return volume;
}

unsafe extern "C" fn place_slab(points: *mut Json) {
    if app().variant.get() == SLAB_CUT && !slab_target(points, null_mut::<Json>()) {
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

#[no_mangle]
pub unsafe extern "C" fn foundation_level(p: *mut Json) -> *mut Json {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(f, c"levelId".as_ptr().cast_mut()),
    );
    return if !l.is_null() && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        l
    } else {
        site_floor(p)
    };
}

#[no_mangle]
pub unsafe extern "C" fn foundation_switch_allowed(p: *mut Json, next: *mut Json) -> bool {
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let has_level: bool = (find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(prior, c"levelId".as_ptr().cast_mut()),
    ) != (null_mut::<c_void>() as *mut Json));
    if !is(
        next,
        c"type".as_ptr().cast_mut(),
        c"slab".as_ptr().cast_mut(),
    ) {
        if !has_level
            && (*text(next, c"type".as_ptr().cast_mut()) as i32) != 0
            && (option(
                next,
                c"built".as_ptr().cast_mut(),
                flag(prior, c"built".as_ptr().cast_mut()),
            ) as i32)
                != 0
            && !unclaimed_basement(p).is_null()
        {
            return  native_prompt( app().main.get(), wide_ptr!("Build on the existing floor below the first floor? Its height will change. Items on it will stay."), wide_ptr!("Build Foundation"),  ((4 | 48) | 256) as u32 ) == 6 ;
        }
        return true;
    }
    if !has_level {
        return true;
    }
    return native_prompt(
        app().main.get(),
        wide_ptr!("Switching to a slab removes the foundation floor and its contents. Continue?"),
        wide_ptr!("Build Foundation"),
        ((4 | 48) | 256) as u32,
    ) == 6;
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
            && !slab_target(get(o, c"pts".as_ptr().cast_mut()), o)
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

unsafe fn foundation_options(build: bool) {
    let p: *mut Json = plan();
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let temp: *mut Json = copy(prior);
    if option(prior, c"gradeAuto".as_ptr().cast_mut(), true) {
        setnum(temp, c"grade".as_ptr().cast_mut(), grade_height(p));
    }
    let mut f: [Setting; 20] = [Setting { page: wide_ptr!("Foundation"), path: c"type".as_ptr().cast_mut(), label: wide_ptr!("Type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"crawlspace=Crawlspace|basement=Basement|slab=Monolithic slab|piers=Piers and beams".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"auto".as_ptr().cast_mut(), label: wide_ptr!("Rebuild with first floor"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"stemHeight".as_ptr().cast_mut(), label: wide_ptr!("Crawlspace height"), type_: POSITIVE, initial: 30.0f64, min: 6.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"basementHeight".as_ptr().cast_mut(), label: wide_ptr!("Basement height"), type_: POSITIVE, initial: 97.125f64, min: 24.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"wallThickness".as_ptr().cast_mut(), label: wide_ptr!("Wall thickness"), type_: POSITIVE, initial: 8.0f64, min: 2.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"sillPlate".as_ptr().cast_mut(), label: wide_ptr!("Treated sill plate"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"vents".as_ptr().cast_mut(), label: wide_ptr!("Crawlspace vents"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"garageDrop".as_ptr().cast_mut(), label: wide_ptr!("Garage floor drop"), type_: DISTANCE, initial: 4.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"gradeAuto".as_ptr().cast_mut(), label: wide_ptr!("Automatic finished grade"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"grade".as_ptr().cast_mut(), label: wide_ptr!("Finished grade"), type_: DISTANCE, initial:  -19.5f64 , min:   -12000i32  as f64 , max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"footingWidth".as_ptr().cast_mut(), label: wide_ptr!("Footing width"), type_: POSITIVE, initial: 16.0f64, min: 2.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"footingDepth".as_ptr().cast_mut(), label: wide_ptr!("Footing depth"), type_: POSITIVE, initial: 8.0f64, min: 1.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabThickness".as_ptr().cast_mut(), label: wide_ptr!("Slab thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabEdgeDepth".as_ptr().cast_mut(), label: wide_ptr!("Slab edge depth"), type_: POSITIVE, initial: 20.0f64, min: 2.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabChamfer".as_ptr().cast_mut(), label: wide_ptr!("Chamfer slab edge"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"chamferWidth".as_ptr().cast_mut(), label: wide_ptr!("Chamfer width"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Footings and slab"), path: c"chamferHeight".as_ptr().cast_mut(), label: wide_ptr!("Chamfer height"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Piers"), path: c"pierHeight".as_ptr().cast_mut(), label: wide_ptr!("Height to floor"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Piers"), path: c"pierSpacing".as_ptr().cast_mut(), label: wide_ptr!("Maximum spacing"), type_: POSITIVE, initial: 96.0f64, min: 24.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Piers"), path: c"pierDiameter".as_ptr().cast_mut(), label: wide_ptr!("Diameter"), type_: POSITIVE, initial: 12.0f64, min: 4.0f64, max: 1200.0f64, ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: if (build as i32) != 0 {
            wide_ptr!("Build Foundation")
        } else {
            wide_ptr!("Foundation Defaults")
        },
        target: temp,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 20]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if build {
            setbool(temp, c"built".as_ptr().cast_mut(), true);
        }
        let remove: bool = (is(
            temp,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !find_id(
                get(p, c"levels".as_ptr().cast_mut()),
                text(prior, c"levelId".as_ptr().cast_mut()),
            )
            .is_null();
        let keep: bool = (build as i32) != 0 && (selected(prior) as i32) != 0;
        if (visiting_specs() as i32) != 0 || (foundation_switch_allowed(p, temp) as i32) != 0 {
            select_one(null_mut::<Json>());
            let ok: bool = apply_foundation(p, temp);
            if (ok as i32) != 0 && ((build as i32) != 0 || (remove as i32) != 0) {
                let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
                let l: *mut Json = foundation_level(p);
                {
                    let mut i: i32 = 0;
                    while i < count(levels) {
                        if at(levels, i) == l {
                            app().level.set(i);
                        }
                        i += 1;
                    }
                }
                if keep {
                    select_one(get(p, c"foundation".as_ptr().cast_mut()));
                }
            }
            changed(ok);
        }
    }
    drop(temp);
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
                start_sketch(RECT_TOOL, cmd, true, Some(place_slab), null_mut::<Json>());
            }
            ROUND_PIER | SQUARE_PAD => {
                start_variant(RECT_TOOL, cmd, null_mut::<Json>());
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
        // SAFETY: this is a private tree. All views end before release.
        unsafe {
            let p = parse(source.as_ptr().cast_mut().cast(), source.len());
            assert!(!p.is_null());
            let plan = PlanRef::from_raw(p);
            let walls = plan.field(c"walls");
            let (index, offset) = opening_host(walls, c"f", v(30., 2.)).unwrap();
            assert_eq!((index, offset), (2, 30.));
            assert!(opening_host(walls, c"f", v(30., 20.)).is_none());
            assert!(opening_host(walls, c"f", v(130., 5.)).is_none());
            let breaks = level_breaks(plan, walls.at(2));
            assert!(breaks.is_empty());
            assert_eq!(ring_points(walls).len(), 4);
            drop(p);
        }
    }
}
