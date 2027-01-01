use crate::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::{cell::RefCell, rc::Rc};
mod drainage;
pub(crate) use drainage::legacy_pipe;
mod entry;
mod porch;
pub(crate) use entry::remove_entry_slopes;
pub(crate) use porch::{review_shed, ShedDecision};
#[derive(Copy, Clone, Default)]
struct Border {
    pub a: V,
    pub b: V,
    wall: Option<i32>,
    line: Option<i32>,
    pub upper: bool,
    pub gable: bool,
    pub used: bool,
    pub line_depth: f64,
    pub bearing: f64,
    thickness: f64,
    forward: bool,
}
/* Most edges one boundary holds. */
const BOUNDARY_LIMIT: usize = 1024;

#[derive(Default)]
struct Boundary {
    edge: Vec<Border>,
    overflow: bool,
}

impl Boundary {
    fn new() -> Self {
        Self::default()
    }

    // Follow a single loop. Each edge is used at most once, including
    // on malformed input where the loop never comes back to its start.
    fn take_loop(&mut self, start: usize, limit: usize) -> Option<Vec<Border>> {
        let mut ring = Vec::new();
        let mut current = start;
        while ring.len() < limit.min(ROOF_EDGES as usize) {
            let entry = self.edge.get_mut(current)?;
            if entry.used {
                return None;
            }
            let edge = *entry;
            entry.used = true;
            ring.push(edge);
            if dist(edge.b, ring[0].a) < 0.02 {
                return Some(ring);
            }
            let direction = edge_dir(edge);
            let mut next = None;
            let mut best = -10.;
            for (j, &candidate) in self.edge.iter().enumerate() {
                if candidate.used || dist(edge.b, candidate.a) > 0.02 {
                    continue;
                }
                let d = edge_dir(candidate);
                let angle = atan2(cross(direction, d), dot(direction, d));
                if angle > best {
                    best = angle;
                    next = Some(j);
                }
            }
            current = next?;
        }
        None
    }
}

fn rounded_point(p: V) -> V {
    return v(
        round(p.x * 10000.0f64) / 10000.0f64,
        round(p.y * 10000.0f64) / 10000.0f64,
    );
}

fn center_of(a: V, b: V) -> V {
    return mul(add(a, b), 0.5f64);
}

fn edge_dir(e: Border) -> V {
    return unit(sub(e.b, e.a));
}

/* Crossing of lines p + t u and q + s d, or None when they are parallel or
the crossing is not finite. */
fn line_cross(p: V, u: V, q: V, d: V) -> Option<V> {
    let det: f64 = cross(u, d);
    if fabs(det) < 1e-09f64 {
        return None;
    }
    let result = add(p, mul(u, cross(sub(q, p), d) / det));
    (result.x + result.y).is_finite().then_some(result)
}

fn add_edge(set: &mut Boundary, edge: Border) {
    if dist(edge.a, edge.b) < 0.001 {
        return;
    }
    if set.edge.len() >= BOUNDARY_LIMIT {
        set.overflow = true;
    } else {
        set.edge.push(edge);
    }
}

// Resolve graph identities against this drawing before reading a tag or wall.
// A face can survive a wall replacement between editor events.
fn plan_borders(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    graph: FaceView<'_>,
    upper: bool,
) -> Vec<Border> {
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags: HashMap<_, _> = drawing
        .field(c"roomTags")
        .children()
        .map(|tag| (tag.as_ptr().cast_mut(), tag))
        .collect();
    let covered: Vec<bool> = graph
        .rooms()
        .iter()
        .map(|room| {
            let tag = tags.get(&room.tag).copied().unwrap_or_else(PlanRef::empty);
            upper || tag.option(c"roofOver", profiles.kind(tag) != c"exterior")
        })
        .collect();
    let inside = |index: i32| covered.get(index as usize).copied().unwrap_or(false);
    // Room detection also labels the sides of dead-end partitions for
    // finishes. Only edges actually walked by a room can bound a roof.
    let mut boundary = vec![false; graph.edges().len()];
    for i in 0..graph.rooms().len() {
        for &half in graph.boundary_edges(i as i32) {
            if let Some(member) = boundary.get_mut(half as usize / 2) {
                *member = true;
            }
        }
    }
    let walls: HashMap<_, _> = drawing
        .field(c"walls")
        .children()
        .enumerate()
        .map(|(i, wall)| (wall.as_ptr().cast_mut(), (i as i32, wall)))
        .collect();
    graph
        .edges()
        .iter()
        .zip(boundary)
        .filter_map(|(edge, member)| {
            let left = inside(edge.left);
            if !member || left == inside(edge.right) {
                return None;
            }
            let (index, wall) = *walls.get(&edge.wall)?;
            let (a, b) = if left {
                (edge.a, edge.b)
            } else {
                (edge.b, edge.a)
            };
            // Bearing is sampled at the original wall cut, before reversing the edge.
            let h = wall_height_at(wall, dist(wall.point(c"a"), edge.a));
            Some(Border {
                a,
                b,
                wall: Some(index),
                upper,
                bearing: round(h * 1000.) / 1000.,
                forward: dot(unit(sub(b, a)), wall.direction()) > 0.,
                thickness: wall.num(c"thickness"),
                ..Border::default()
            })
        })
        .collect()
}

fn border_corner(prev: Border, cur: Border) -> V {
    let d = edge_dir(prev);
    let e = edge_dir(cur);
    let a = sub(prev.b, mul(perp(d), prev.thickness * 0.5));
    let b = sub(cur.a, mul(perp(e), cur.thickness * 0.5));
    match line_cross(a, d, b, e) {
        Some(out) if dist(out, b) < 1200. => out,
        _ => b,
    }
}

fn footprint_borders(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    upper: bool,
    all: &mut Boundary,
) -> bool {
    if level.is_null() {
        return true;
    }
    let faces = DetectedFaces::new(drawing, level.id());
    if faces.limited() {
        return false;
    }
    let mut raw = Boundary::new();
    for edge in plan_borders(library, drawing, FaceView::detected(&faces), upper) {
        add_edge(&mut raw, edge);
        if raw.overflow {
            return false;
        }
    }

    for i in 0..raw.edge.len() {
        if raw.edge[i].used {
            continue;
        }
        let Some(ring) = raw.take_loop(i, ROOF_EDGES as usize) else {
            return false;
        };
        let n = ring.len();
        if n < 3 {
            return false;
        }
        let first = usize::from(ring[0].forward);
        for k in 0..n {
            let j = (k + first) % n;
            let e = ring[j];
            add_edge(
                all,
                Border {
                    a: border_corner(ring[(j + n - 1) % n], e),
                    b: border_corner(e, ring[(j + 1) % n]),
                    ..e
                },
            );
        }
    }
    !all.overflow
}

fn gable_bumps(drawing: PlanRef<'_>, level: PlanRef<'_>, all: &mut Boundary) {
    // Added gables can share the original bearing wall, but never each other.
    let original = all.edge.len();
    for (index, line) in drawing.field(c"gableLines").children().enumerate() {
        if !line.is(c"levelId", level.id()) || line.has(c"entryHost") {
            continue;
        }
        let a = line.point(c"a");
        let b = line.point(c"b");
        if dist(a, b) < 12. {
            continue;
        }
        let center = center_of(a, b);
        let u = unit(sub(b, a));
        let mut hit = None;
        let mut best = 120.01;
        let mut alcove = false;
        for &e in &all.edge[..original] {
            let d = edge_dir(e);
            if e.upper || fabs(cross(d, u)) > 0.02 {
                continue;
            }
            let x = dot(sub(a, e.a), d);
            let y = dot(sub(b, e.a), d);
            let height = -dot(sub(center, e.a), perp(d));
            let overlap = fmin(dist(e.a, e.b), fmax(x, y)) - fmax(0., fmin(x, y));
            if fabs(height) <= 0.5 && overlap > -1. {
                alcove = true;
            }
            if overlap < 6. || height <= 0.5 || height > 120. || height >= best {
                continue;
            }
            best = height;
            hit = Some(e);
        }
        let Some(hit) = hit else {
            continue;
        };
        let d = edge_dir(hit);
        let shift = mul(perp(d), best);
        let (left, right) = if dot(d, u) > 0. { (a, b) } else { (b, a) };
        let q = [add(left, shift), left, right, add(right, shift)];
        let bearing = if hit.bearing > 0. {
            hit.bearing
        } else {
            level.num(c"height")
        };
        for k in 0..q.len() {
            add_edge(
                all,
                Border {
                    a: q[k],
                    b: q[(k + 1) % q.len()],
                    line: (k != 3).then_some(index as i32),
                    gable: k == 1 && !alcove,
                    line_depth: best,
                    bearing,
                    ..Default::default()
                },
            );
        }
        if all.overflow {
            return;
        }
    }
}

fn region_inside(all: &Boundary, q: V) -> bool {
    let mut winding: [i32; 2] = [0; 2];
    for e in &all.edge {
        if (e.a.y > q.y) == (e.b.y > q.y) {
            continue;
        }
        if e.a.x + ((q.y - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y) > q.x {
            winding[e.upper as usize] += if e.b.y > e.a.y { 1 } else { -1i32 };
        }
    }
    winding[0] > 0 && winding[1] == 0
}

// Split a lower footprint at every contact with the story above. Only
// intervals with room for a roof on exactly one side remain.

fn difference(all: &Boundary, result: &mut Boundary) -> bool {
    if all.overflow {
        return false;
    }
    let edges = &all.edge;
    let mut cuts: Vec<f64> = Vec::with_capacity(2 + 2 * edges.len());
    for (i, &e) in edges.iter().enumerate() {
        let axis: V = edge_dir(e);
        let len: f64 = dist(e.a, e.b);
        cuts.clear();
        cuts.push(0.0f64);
        cuts.push(len);
        for (j, t) in edges.iter().enumerate() {
            if i == j {
                continue;
            }
            let u: V = sub(t.b, t.a);
            let delta: V = sub(t.a, e.a);
            let det: f64 = cross(axis, u);
            if fabs(det) < 1e-08f64 {
                if fabs(cross(delta, axis)) > 0.01f64 {
                    continue;
                }
                cuts.push(clamp(dot(delta, axis), 0.0f64, len));
                cuts.push(clamp(dot(sub(t.b, e.a), axis), 0.0f64, len));
            } else {
                let x: f64 = cross(delta, u) / det;
                let y: f64 = cross(delta, axis) / det;
                if y >= (-1e-05f64) && y <= 1.00001f64 && x > 0.0f64 && x < len {
                    cuts.push(x);
                }
            }
        }
        cuts.sort_unstable_by(f64::total_cmp);
        for j in 1..cuts.len() {
            if cuts[j] - cuts[j - 1] < 0.005f64 {
                continue;
            }
            let a: V = add(e.a, mul(axis, cuts[j - 1]));
            let b: V = add(e.a, mul(axis, cuts[j]));
            let mid: V = center_of(a, b);
            let shift: V = mul(perp(axis), 0.01f64);
            let left: bool = region_inside(all, add(mid, shift));
            let right: bool = region_inside(all, sub(mid, shift));
            if left == right {
                continue;
            }
            let mut item: Border = e;
            item.a = if left { a } else { b };
            item.b = if left { b } else { a };
            match result
                .edge
                .iter_mut()
                .find(|prev| dist(prev.a, item.a) < 0.01f64 && dist(prev.b, item.b) < 0.01f64)
            {
                Some(prev) => {
                    if item.upper {
                        *prev = item;
                    }
                }
                None => add_edge(result, item),
            }
            if result.overflow {
                return false;
            }
        }
    }
    true
}

impl Border {
    // Only wall options can change as we build the rings. The wall and
    // gable arrays keep their order throughout a level.
    fn wall(self, drawing: PlanRef<'_>) -> PlanRef<'_> {
        self.wall
            .map_or_else(PlanRef::empty, |i| drawing.field(c"walls").at(i))
    }
    fn line(self, drawing: PlanRef<'_>) -> PlanRef<'_> {
        self.line
            .map_or_else(PlanRef::empty, |i| drawing.field(c"gableLines").at(i))
    }
    fn joined(self, last: Self) -> Self {
        let longer = if dist(self.a, self.b) >= dist(last.a, last.b) {
            self
        } else {
            last
        };
        Self {
            a: self.a,
            b: last.b,
            ..longer
        }
    }
}

fn clean_loop(ring: &mut Vec<Border>, drawing: PlanRef<'_>) {
    let mut i = 0;
    while ring.len() > 3 && i < ring.len() {
        let j = (i + 1) % ring.len();
        let (a, b) = (ring[i], ring[j]);
        if dot(edge_dir(a), edge_dir(b)) > 0.999999 && a.upper == b.upper && a.gable == b.gable {
            ring[i] = a.joined(b);
            ring.remove(j);
            i = 0;
        } else {
            i += 1;
        }
    }
    let settings = drawing.settings();
    if settings.is_null() {
        return;
    }
    let min_size = settings.number(c"roofMinAlcove", 24.);
    let overhang = |edge| build_edge(edge, drawing, PlanRef::empty(), false).overhang;
    i = 0;
    while ring.len() >= 8 && i < ring.len() {
        let n = ring.len();
        let [a, b, c, d, e] = std::array::from_fn(|j| ring[(i + j) % n]);
        if a.upper
            || b.upper
            || c.upper
            || d.upper
            || e.upper
            || b.line.is_some()
            || c.line.is_some()
            || d.line.is_some()
            || cross(edge_dir(a), edge_dir(b)) < 0.99
            || dot(edge_dir(a), edge_dir(c)) < 0.99999
            || dot(edge_dir(b), edge_dir(d)) > -0.99999
            || dot(edge_dir(a), edge_dir(e)) < 0.99999
            || fabs(cross(edge_dir(a), sub(e.a, a.a))) > 0.5
        {
            i += 1;
            continue;
        }
        let width = dist(c.a, c.b);
        let small = width < min_size && fmax(dist(b.a, b.b), dist(d.a, d.b)) < min_size;
        if !small && width >= overhang(b) + overhang(d) + 1. {
            i += 1;
            continue;
        }
        ring.rotate_left(i);
        ring[0] = a.joined(e);
        ring.drain(1..5);
        i = 0;
    }
}

fn rise_allowance(s: PlanRef<'_>) -> f64 {
    return s.num(c"roofRaiseLower")
        + (if (s.is(c"roofFraming", c"trusses") as i32) != 0 {
            s.num(c"roofHeelHeight")
        } else {
            s.num(c"roofRaiseOffPlate")
        });
}

fn square_depth(s: PlanRef<'_>, pitch: f64) -> f64 {
    return clamp(s.number(c"roofThickness", 8.75f64), 0.01f64, 1200.0f64)
        * hypot(1.0f64, pitch / 12.0f64);
}

fn roof_cover(settings: PlanRef<'_>, pitch: f64) -> &CStr {
    let (key, default) = if pitch < 2. {
        (c"roofLowSlopeMaterial", c"roof-membrane-white")
    } else {
        (c"roofMaterial", c"roof-shingle-charcoal")
    };
    let material = settings.text(key);
    if material.is_empty() {
        default
    } else {
        material
    }
}

struct RoofStyle<'a> {
    name: &'a CStr,
    high: V,
    half: f64,
    pitch: f64,
    depth: f64,
}

impl<'a> RoofStyle<'a> {
    fn new(ring: &[Border], name: &'a CStr, settings: PlanRef<'_>) -> Option<Self> {
        if name == c"keep" {
            return None;
        }
        let mut high = *ring.first()?;
        let mut longest = 0.;
        let mut bounds = Bounds::default();
        for &edge in ring {
            grow(&mut bounds, edge.a);
            if edge.upper || edge.wall.is_none() {
                continue;
            }
            let score = dist(edge.a, edge.b) * if edge_dir(edge).x > 0.7 { 2. } else { 1. };
            if score > longest {
                longest = score;
                high = edge;
            }
        }
        let span = sub(bounds.hi, bounds.lo);
        let pitch = settings.number(c"roofPitch", 6.);
        Some(Self {
            name,
            high: edge_dir(high),
            half: fmin(span.x, span.y) * 0.5,
            pitch,
            depth: square_depth(settings, pitch),
        })
    }

    fn gable_ends(&self, ring: &[Border]) -> Vec<bool> {
        let n = ring.len();
        let ends = |use_eave: bool| {
            ring.iter()
                .enumerate()
                .map(|(i, &edge)| {
                    let prev = ring[(i + n - 1) % n];
                    let next = ring[(i + 1) % n];
                    let d = edge_dir(edge);
                    let before = edge_dir(prev);
                    let after = edge_dir(next);
                    let length = dist(edge.a, edge.b);
                    let other = fmax(dist(prev.a, prev.b), dist(next.a, next.b));
                    !edge.upper
                        && edge.wall.is_some()
                        && cross(before, d) > 0.5
                        && cross(d, after) > 0.5
                        && dot(before, after) < -0.95
                        && if use_eave {
                            dot(d, self.high).abs() < 0.1
                        } else {
                            length < other - 0.5
                                || (fabs(length - other) <= 0.5 && fabs(d.y) > fabs(d.x))
                        }
                })
                .collect::<Vec<_>>()
        };
        let candidates = ends(false);
        // Short returns on stepped walls can hide every gable end. In that
        // case use the convex ends across the main eave direction.
        if self.name == c"gable" && !candidates.contains(&true) {
            ends(true)
        } else {
            candidates
        }
    }

    fn options(&self, edge: Border, end: bool, wall: PlanRef<'_>) -> json::Owned {
        let d = edge_dir(edge);
        let h = if edge.bearing > 0. {
            edge.bearing
        } else {
            wall.num(c"height")
        } + self.depth;
        let mut options = json::Owned::empty_object();
        let mut r = options.edit();
        let pitch = self.pitch;
        match self.name.to_bytes() {
            b"flat" => r.set_number(c"pitch", 0.),
            b"shed" => {
                if fabs(cross(d, self.high)) >= 0.1 {
                    r.set_flag(c"gable", true);
                } else if dot(d, self.high) > 0.9 {
                    r.set_flag(c"shedHigh", true);
                } else {
                    r.set_number(c"pitch", pitch);
                }
            }
            b"dutch" if end => {
                r.set_flag(c"dutch", true);
                r.set_number(
                    c"upperStart",
                    round(h + fmin(self.half * 0.4, 72.) * pitch / 12.),
                );
            }
            b"gable" | b"saltbox" | b"gambrel" if end => r.set_flag(c"gable", true),
            b"gambrel" | b"mansard" => {
                let mansard = self.name == c"mansard";
                let lower = if mansard {
                    24.
                } else {
                    clamp(pitch * 3., 16., 24.)
                };
                let run = if mansard {
                    clamp(self.half * 0.2, 18., 48.)
                } else {
                    fmax(24., self.half * 0.3)
                };
                r.set_number(c"pitch", lower);
                r.set_number(c"upperPitch", if mansard { fmin(4., pitch) } else { pitch });
                r.set_number(c"upperStart", round(h + run * lower / 12.));
            }
            b"saltbox" => r.set_number(
                c"pitch",
                if d.x < -0.5 {
                    fmin(24., pitch * 2.)
                } else {
                    pitch
                },
            ),
            _ => {}
        }
        options
    }
}

fn set_style(mut drawing: PlanEdit<'_>, ring: &[Border], name: &CStr, source: &Boundary) {
    let (mut walls, settings) = drawing.field_with(c"walls", c"settings");
    let Some(style) = RoofStyle::new(ring, name, settings) else {
        return;
    };
    for (&edge, end) in ring.iter().zip(style.gable_ends(ring)) {
        let Some(index) = edge.wall.filter(|_| !edge.upper) else {
            continue;
        };
        let options = style.options(edge, end, walls.view().at(index));
        let d = edge_dir(edge);
        let length = dist(edge.a, edge.b);
        // One simplified edge may cover several original wall segments.
        for &part in &source.edge {
            let Some(index) = part.wall else {
                continue;
            };
            if part.upper
                || fabs(cross(edge_dir(part), d)) > 0.002
                || fabs(cross(d, sub(part.a, edge.a))) > 0.5
            {
                continue;
            }
            let a = dot(d, sub(part.a, edge.a));
            let b = dot(d, sub(part.b, edge.a));
            if fmin(length, fmax(a, b)) - fmax(0., fmin(a, b)) < 0.01 {
                continue;
            }
            let mut wall = walls.at(index);
            let knee = wall.view().field(c"roof").flag(c"knee");
            if options.view().count() != 0 || knee {
                if let Some(mut value) = options.view().duplicate() {
                    if knee {
                        value.edit().set_flag(c"knee", true);
                    }
                    // Preserve settings that already match, even if their
                    // fields were originally entered in another order.
                    let current = wall.view().field(c"roof");
                    if current.count() != value.view().count()
                        || value.view().children().any(|item| {
                            item.key()
                                .is_some_and(|key| !current.field(key).same_value(item))
                        })
                    {
                        wall.replace(c"roof", value);
                    }
                }
            } else if wall.view().field(c"roof").count() > 0 {
                wall.unset(c"roof");
            }
        }
    }
}

fn build_edge(edge: Border, drawing: PlanRef<'_>, level: PlanRef<'_>, plain: bool) -> RoofEdge {
    let s = drawing.settings();
    let wall = edge.wall(drawing);
    let line = edge.line(drawing);
    let options = if plain {
        PlanRef::empty()
    } else if line.is_null() {
        wall.field(c"roof")
    } else {
        line
    };
    let pitch = clamp(s.number(c"roofPitch", 6.), 0., 120.);
    let rail = wall.is(c"kind", c"deck-railing") || wall.is(c"kind", c"railing");
    let height = if rail || edge.upper {
        level.num(c"height")
    } else if edge.bearing > 0. {
        edge.bearing
    } else {
        wall.number(c"height", level.num(c"height"))
    };
    let gable = !plain && (options.flag(c"gable") || edge.gable);
    let elevation = level.num(c"elevation");
    let mut result = RoofEdge {
        a: edge.a,
        b: edge.b,
        base: elevation + height + square_depth(s, pitch) + rise_allowance(s),
        pitch: clamp(options.number(c"pitch", pitch), 0., 120.),
        fixed: edge.upper || gable || options.flag(c"shedHigh"),
        abut: edge.upper,
        ..Default::default()
    };
    let eave = s.number(c"eaveOverhang", 18.);
    let gable_overhang = s.number(c"gableOverhang", 12.);
    let overhang = |value| {
        if line.is_null() {
            options.number(c"overhang", value)
        } else {
            value
        }
    };
    if result.fixed {
        result.overhang = if edge.upper {
            0.
        } else {
            options.number(c"overhang", if gable { gable_overhang } else { eave })
        };
    } else if !s.flag(c"roofSameEaves") && s.option(c"roofSameHeight", true) {
        let factor = if result.pitch > 0.01 && pitch > 0.01 {
            clamp(pitch / result.pitch, 0.25, 2.)
        } else {
            1.
        };
        result.overhang = overhang(eave * factor);
    } else {
        result.overhang = overhang(eave);
        result.base += (result.pitch * result.overhang - pitch * eave) / 12.;
    }
    if !plain && !line.is_null() && edge.gable {
        result.overhang = line.number(c"overhang", fmax(gable_overhang, eave - edge.line_depth));
    }
    let dutch = options.flag(c"dutch");
    if !edge.upper && (dutch || options.num(c"upperPitch") > 0.) {
        result.change = elevation + options.number(c"upperStart", height + 36.);
        result.upper = if dutch {
            0.
        } else {
            clamp(options.num(c"upperPitch"), 0., 120.)
        };
    }
    result
}

// Sources borrow the drawing. Only geometric values enter the solver.
// All output goes to a separate list that can be discarded on failure.
struct Draft<'a> {
    drawing: PlanRef<'a>,
    level: PlanRef<'a>,
    edges: Vec<RoofEdge>,
    sources: Vec<PlanRef<'a>>,
}

fn plane_id(
    planes: PlanRef<'_>,
    level: &CStr,
    wall: &CStr,
    edge: RoofEdge,
    stage: i32,
) -> std::ffi::CString {
    let suffix = if stage != 0 { "_u1" } else { "" };
    let mut key = if wall.is_empty() {
        let center = center_of(edge.a, edge.b);
        format!(
            "rf_{}_{:.0}_{:.0}{suffix}",
            utf8_prefix(level, 400),
            center.x,
            center.y
        )
    } else {
        format!("rf_{}{suffix}", utf8_prefix(wall, 460))
    };
    // The original 512-byte buffer included the terminator.
    if key.len() > 511 {
        key.truncate(511);
    }
    let mut name = std::ffi::CString::new(key.as_str()).unwrap_or_default();
    let mut k = 2usize;
    while !planes.find_id(&name).is_null() {
        name = std::ffi::CString::new(format!("{key}_{k}")).unwrap_or_default();
        k += 1;
    }
    name
}

struct RoofSurface {
    a: V,
    b: V,
    normal: V,
    base: f64,
    pitch: f64,
}

impl RoofSurface {
    fn plane(self, settings: PlanRef<'_>, level: &CStr, outline: json::Owned) -> json::Owned {
        let mut row = json::Owned::empty_object();
        let mut value = row.edit();
        value.set_text(c"levelId", level);
        value.set_point(c"baseA", rounded_point(self.a));
        value.set_point(c"baseB", rounded_point(self.b));
        value.set_point(c"up", self.normal);
        value.set_number(c"baseHeight", round(self.base * 10000.) / 10000.);
        value.set_number(c"pitch", round(self.pitch * 1000000.) / 1000000.);
        value.set_number(
            c"thickness",
            round(square_depth(settings, self.pitch) * 10000.) / 10000.,
        );
        value.set_number(c"rafterDepth", settings.number(c"rafterDepth", 7.25));
        value.set_text(
            c"framing",
            if settings.is(c"roofFraming", c"trusses") {
                c"trusses"
            } else {
                c"rafters"
            },
        );
        value.set_text(c"material", roof_cover(settings, self.pitch));
        value.replace(c"outline", outline);
        row
    }
}

fn on_line(a: V, b: V, normal: V, c: f64) -> bool {
    return fabs(dot(a, normal) - c) < 0.01f64 && fabs(dot(b, normal) - c) < 0.01f64;
}

/* Drop duplicate and collinear points from the first `n` of `q`. Returns the
new count. Needs `n <= q.len()`. */
fn simplify(q: &mut [V], mut n: i32) -> i32 {
    let mut i: i32 = 0;
    while i < n && n >= 3 {
        let a: V = q[((i + n - 1) % n) as usize];
        let b: V = q[i as usize];
        let c: V = q[((i + 1) % n) as usize];
        if dist(a, b) < 0.0001f64 || dist(closest(b, a, c), b) < 0.0001f64 {
            q.copy_within((i + 1) as usize..n as usize, i as usize);
            n -= 1;
            i = 0;
        } else {
            i += 1;
        }
    }
    n
}

/* Move each side of ring `q` outward by its own `shift` and return the new
corners. Corners that land on the previous one are dropped. Needs one shift
per point; extra shifts are ignored. */
fn offset_ring(q: &[V], shift: &[f64]) -> Vec<V> {
    let n = q.len();
    let mut poly: Vec<V> = Vec::with_capacity(n);
    for i in 0..n {
        let j = (i + n - 1) % n;
        let a: V = unit(sub(q[i], q[j]));
        let b: V = unit(sub(q[(i + 1) % n], q[i]));
        let first: V = add(q[i], mul(perp(a), shift[j]));
        let second: V = add(q[i], mul(perp(b), shift[i]));
        let result: V = match line_cross(first, a, second, b) {
            Some(x) if !(dist(x, q[i]) > 100000.0f64) => x,
            _ => second,
        };
        let result = rounded_point(result);
        if poly
            .last()
            .map_or(true, |&last| dist(last, result) >= 0.01f64)
        {
            poly.push(result);
        }
    }
    if poly.len() > 1 && dist(poly[0], poly[poly.len() - 1]) < 0.01f64 {
        poly.pop();
    }
    poly
}

fn edge_offset(q: &[V], shift: &[f64]) -> Option<json::Owned> {
    if shift.len() != q.len() {
        return None;
    }
    let mut ring = owned_ring(offset_ring(q, shift));
    normalize_ring(ring.edit()).then_some(ring)
}

/* How far each side of face ring `q` moves out to form the overhang. A side
on the face's own eave uses that edge's overhang; a side along a fixed edge
uses the first matching fixed edge. All other sides stay put. */
fn face_shifts(face: &RoofFace, e: &RoofEdge, q: &[V], edges: &[RoofEdge]) -> Vec<f64> {
    let n = q.len();
    let mut shift: Vec<f64> = vec![0.0f64; n];
    for i in 0..n {
        let a: V = q[i];
        let b: V = q[(i + 1) % n];
        if face.stage == 0 && on_line(a, b, face.normal, face.offset) {
            shift[i] = (dot(e.a, face.normal) - e.overhang - face.offset)
                * dot(face.normal, perp(unit(sub(b, a))));
            continue;
        }
        for t in edges {
            if !t.fixed || t.overhang <= 0.0f64 {
                continue;
            }
            let dir: V = unit(sub(t.b, t.a));
            let normal: V = perp(dir);
            let d: f64 = dot(sub(center_of(a, b), t.a), dir);
            if d < -1.0f64
                || d > dist(t.a, t.b) + 1.0f64
                || !on_line(a, b, normal, dot(t.a, normal))
            {
                continue;
            }
            shift[i] = (-t.overhang) * dot(dir, unit(sub(b, a)));
            break;
        }
    }
    shift
}

impl Draft<'_> {
    fn append(
        &self,
        planes: &mut PlanEdit<'_>,
        mut plane: json::Owned,
        index: usize,
        stage: i32,
    ) -> bool {
        let (Some(&edge), Some(source)) = (self.edges.get(index), self.sources.get(index)) else {
            return false;
        };
        let id = plane_id(planes.view(), self.level.id(), source.id(), edge, stage);
        plane.edit().set_text(c"id", &id);
        plane.edit().set_flag(c"auto", true);
        planes.append_owned(plane)
    }

    fn make_face(
        &self,
        planes: &mut PlanEdit<'_>,
        face: RoofFace,
        q: &mut [V],
        upper: &[RoofEdge],
    ) -> bool {
        if q.len() > 2048 || planes.view().count() >= 4096 {
            return false;
        }
        let n = simplify(q, q.len() as i32);
        let q = &q[..n as usize];
        if n < 3 || fabs(outline_area(q)) < 1. {
            return true;
        }
        let index = face.edge as usize;
        let Some(&edge) = self.edges.get(index) else {
            return false;
        };
        let shift = face_shifts(&face, &edge, q, &self.edges);
        let Some(outline) = edge_offset(q, &shift) else {
            return false;
        };
        let mut surface = RoofSurface {
            a: edge.a,
            b: edge.b,
            base: edge.base,
            normal: face.normal,
            pitch: face.pitch,
        };
        if face.stage != 0 {
            let project = |p| add(p, mul(face.normal, face.offset - dot(p, face.normal)));
            surface.a = project(edge.a);
            surface.b = project(edge.b);
            surface.base = face.start;
        }
        let plane = surface.plane(self.drawing.settings(), self.level.id(), outline);
        if upper.is_empty() {
            return self.append(planes, plane, index, face.stage);
        }
        let Some(parts) = trim_to_upper_floor(plane, upper) else {
            return false;
        };
        parts.into_iter().all(|part| {
            planes.view().count() < 4096 && self.append(planes, part, index, face.stage)
        })
    }
}

// Subtract enclosed storeys from a sloped face. A recess can split the
// face into several islands or leave a closed opening inside one island.
fn trim_to_upper_floor(plane: json::Owned, upper: &[RoofEdge]) -> Option<Vec<json::Owned>> {
    let mut all = Boundary::new();
    let ring = plane.view().field(c"outline");
    let mut bounds = Bounds::default();
    for point in ring.children() {
        grow(&mut bounds, point.xy());
    }
    // Most slopes are clear of the upper walls. Avoid re-cutting or rounding
    // their outlines when the upper storey is entirely off to one side.
    if upper.iter().all(|e| e.a.x <= bounds.lo.x)
        || upper.iter().all(|e| e.a.x >= bounds.hi.x)
        || upper.iter().all(|e| e.a.y <= bounds.lo.y)
        || upper.iter().all(|e| e.a.y >= bounds.hi.y)
    {
        return Some(vec![plane]);
    }
    for i in 0..ring.count() {
        add_edge(
            &mut all,
            Border {
                a: ring.at(i).xy(),
                b: ring.at((i + 1) % ring.count()).xy(),
                ..Default::default()
            },
        );
    }
    for e in upper {
        add_edge(
            &mut all,
            Border {
                a: e.a,
                b: e.b,
                upper: true,
                ..Default::default()
            },
        );
    }
    let mut remaining = Boundary::new();
    if !difference(&all, &mut remaining) {
        return None;
    }
    let mut parts = Vec::new();
    let mut holes = Vec::new();
    for i in 0..remaining.edge.len() {
        if remaining.edge[i].used {
            continue;
        }
        let mut q: Vec<_> = remaining
            .take_loop(i, ROOF_EDGES as usize)?
            .iter()
            .map(|e| rounded_point(e.a))
            .collect();
        let n = q.len();
        let size = simplify(&mut q, n as i32) as usize;
        q.truncate(size);
        let area = outline_area(&q);
        if area.abs() < 1. {
            continue;
        }
        let mut outline = owned_ring(q);
        if !normalize_ring(outline.edit()) {
            return None;
        }
        if area < 0. {
            holes.push(outline);
        } else {
            let mut part = plane.view().duplicate()?;
            part.edit().replace(c"outline", outline);
            parts.push(part);
        }
    }
    for hole in holes {
        let point = hole.view().at(0).xy();
        let part = parts
            .iter_mut()
            .find(|part| inside_ring(part.view().field(c"outline"), point))?;
        part.edit().ensure_array(c"cutouts").append_owned(hole);
    }
    Some(parts)
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RegionRing {
    pub start: i32,
    pub n: i32,
    pub parent: i32,
    pub area: f64,
}

/* Split the draft edges into rings, each as (first edge, corners, shifts). A
ring ends at the edge that points back to its first edge. */
fn flat_rings(edges: &[RoofEdge]) -> Vec<(usize, Vec<V>, Vec<f64>)> {
    let mut rings = Vec::new();
    let mut i = 0usize;
    while i < edges.len() {
        let start = i;
        let mut q: Vec<V> = Vec::new();
        let mut shift: Vec<f64> = Vec::new();
        loop {
            let edge = edges[i];
            i += 1;
            q.push(edge.a);
            shift.push(-edge.overhang);
            if edge.next == start as i32 || i >= edges.len() {
                break;
            }
        }
        rings.push((start, q, shift));
    }
    rings
}

impl Draft<'_> {
    fn flat_region(&self, planes: &mut PlanEdit<'_>) -> bool {
        let Some(&edge) = self.edges.first() else {
            return false;
        };
        let mut holes = json::Owned::empty_array();
        let mut outline = None;
        for (start, q, shift) in flat_rings(&self.edges) {
            let Some(ring) = edge_offset(&q, &shift) else {
                return false;
            };
            if start == 0 {
                outline = Some(ring);
            } else {
                holes.edit().append_owned(ring);
            }
        }
        let Some(outline) = outline else {
            return false;
        };
        let s = self.drawing.settings();
        let surface = RoofSurface {
            a: edge.a,
            b: edge.b,
            normal: perp(unit(sub(edge.b, edge.a))),
            base: edge.base - square_depth(s, s.number(c"roofPitch", 6.))
                + s.number(c"roofThickness", 8.75),
            pitch: 0.,
        };
        let mut plane = surface.plane(s, self.level.id(), outline);
        if holes.view().count() != 0 {
            plane.edit().replace(c"cutouts", holes);
        }
        self.append(planes, plane, 0, 0)
    }

    fn make_returns(&self, planes: &mut PlanEdit<'_>, n: usize) {
        let (Some(edges), Some(sources)) = (self.edges.get(..n), self.sources.get(..n)) else {
            return;
        };
        for (i, &g) in edges.iter().enumerate() {
            let wall = sources[i];
            let roof = wall.field(c"roof");
            let ret = roof.field(c"roofReturn");
            if !g.fixed || ret.is_null() || ret.is(c"style", c"none") || !roof.flag(c"gable") {
                continue;
            }
            let tangent = unit(sub(g.b, g.a));
            let out = mul(perp(tangent), -1.);
            let length = dist(g.a, g.b);
            let depth = fmax(1., g.overhang + fmax(0., ret.num(c"extend")));
            let full = ret.is(c"style", c"full");
            let next = edges[(i + 1) % n];
            for end in [false, true] {
                if end && full {
                    break;
                }
                let close = if end { next } else { edges[(i + n - 1) % n] };
                if close.fixed || close.pitch < 0.5 || (full && next.fixed) {
                    continue;
                }
                let corner = if end { g.b } else { g.a };
                let dir = if end { mul(tangent, -1.) } else { tangent };
                let extent = if full {
                    length + next.overhang
                } else {
                    clamp(ret.number(c"length", 24.), 6., length * 0.5)
                };
                let base = close.base - (close.pitch / 12.) * close.overhang;
                let pitch = if ret.option(c"sloping", true) {
                    close.pitch
                } else {
                    0.
                };
                let hip = (!ret.has(c"style") || ret.is(c"style", c"hip"))
                    && pitch > 0.
                    && extent - depth > -close.overhang;
                let a = sub(corner, mul(dir, close.overhang));
                let b = add(corner, mul(dir, extent));
                let c = add(a, mul(out, depth));
                let e = add(b, mul(out, depth));
                let x = sub(b, mul(dir, if hip { depth } else { 0. }));
                for cap in [false, true] {
                    if cap && !hip {
                        break;
                    }
                    if planes.view().count() >= 4096 {
                        return;
                    }
                    let (corners, start, finish, normal): (&[V], _, _, _) = if cap {
                        (&[e, b, x], e, b, dir)
                    } else {
                        (&[a, c, e, x], c, e, out)
                    };
                    let mut ring = owned_ring(corners.iter().copied().map(rounded_point));
                    if !normalize_ring(ring.edit()) {
                        continue;
                    }
                    let side = if full {
                        ""
                    } else if end {
                        "b"
                    } else {
                        "a"
                    };
                    let suffix = if cap { "_h" } else { "" };
                    let name = format!("rf_{}_ret{side}{suffix}", utf8_prefix(wall.id(), 450));
                    let id = std::ffi::CString::new(name).unwrap_or_default();
                    if !planes.view().find_id(&id).is_null() {
                        continue;
                    }
                    let s = self.drawing.settings();
                    let mut row = RoofSurface {
                        a: start,
                        b: finish,
                        normal: mul(normal, -1.),
                        base,
                        pitch,
                    }
                    .plane(s, self.level.id(), ring);
                    let mut value = row.edit();
                    if pitch == 0. {
                        value.set_number(c"thickness", s.number(c"fasciaHeight", 7.25) + 1.5);
                    }
                    value.set_text(c"returnOf", wall.id());
                    value.set_flag(c"auto", true);
                    value.set_text(c"id", &id);
                    let mut options = value.ensure_object(c"options");
                    options.set_flag(c"gutters", ret.flag(c"gutters"));
                    for key in [c"shadowBoards", c"ridgeCaps"] {
                        if ret.has(key) {
                            options.set_flag(key, ret.flag(key));
                        }
                    }
                    planes.append_owned(row);
                }
            }
        }
    }
}

struct Extension {
    run: Vec<Border>,
    keep: bool,
}

// Find and flatten a bay, recording the original walls for the plane
// that will be extended. A rectangular substitute never grows the ring.
fn collapse_bay(
    drawing: PlanRef<'_>,
    ring: &mut Vec<Border>,
    extensions: &mut Vec<Extension>,
) -> bool {
    let n = ring.len();
    if n < 6 {
        return false;
    }
    let roof = |edge: Border| edge.wall(drawing).field(c"roof");
    let bay = |edge| roof(edge).text(c"bayRoof");
    for i in 0..n {
        let before = ring[(i + n - 1) % n];
        let at = |j: usize| ring[(i + j) % n];
        let mode = bay(at(0));
        let dir = edge_dir(before);
        let mut count = 0;
        if !mode.is_empty() && bay(before).is_empty() {
            while count < n - 2 && !bay(at(count)).is_empty() {
                count += 1;
            }
        } else if roof(at(1)).flag(c"extendDown")
            && cross(dir, edge_dir(at(0))) < -0.99
            && dot(dir, edge_dir(at(1))) > 0.99
        {
            count = 3;
        }
        if count < 2 || n - count < 3 {
            continue;
        }
        let after = at(count);
        let outward = mul(perp(dir), -1.);
        if before.upper
            || after.upper
            || dot(dir, edge_dir(after)) < 0.999
            || fabs(dot(sub(after.a, before.b), outward)) > 0.5
            || dot(sub(after.a, before.b), dir) < 1.
        {
            continue;
        }
        let mut depth = 0.;
        let mut longest = 0.;
        let mut front = at(0);
        let mut outside = true;
        for j in 0..count {
            let edge = at(j);
            let h = dot(sub(edge.b, before.b), outward);
            if (j + 1 < count && h < 0.5) || edge.upper {
                outside = false;
                break;
            }
            let length = dist(edge.a, edge.b);
            if length > longest {
                front = edge;
                longest = length;
            }
            depth = fmax(depth, h);
        }
        if !outside || (mode == c"rect" && count < 3) {
            continue;
        }
        ring.rotate_left(i);
        if mode == c"rect" {
            let shift = mul(outward, depth);
            let q = [before.b, add(before.b, shift), add(after.a, shift), after.a];
            ring.splice(
                ..count,
                q.windows(2).map(|pair| Border {
                    a: pair[0],
                    b: pair[1],
                    ..front
                }),
            );
        } else {
            let bridge = Border {
                a: before.b,
                b: after.a,
                ..before
            };
            extensions.push(Extension {
                run: ring.splice(..count, [bridge]).collect(),
                keep: mode == c"existing",
            });
        }
        clean_loop(ring, PlanRef::empty());
        return true;
    }
    false
}

fn collapse_bays(drawing: PlanRef<'_>, ring: &mut Vec<Border>) -> Vec<Extension> {
    let mut extensions = Vec::new();
    for _ in 0..24 {
        if !collapse_bay(drawing, ring, &mut extensions) {
            break;
        }
    }
    extensions
}

impl Extension {
    fn extend_plane(
        &self,
        drawing: PlanRef<'_>,
        level: PlanRef<'_>,
        mut planes: PlanEdit<'_>,
        start: i32,
    ) -> Option<()> {
        let a = self.run.first()?.a;
        let b = self.run.last()?.b;
        let dir = unit(sub(b, a));
        let u = perp(dir);
        let mid = center_of(a, b);
        let probe = add(mid, u);
        let index = (start..planes.view().count()).find(|&i| {
            let plane = planes.view().at(i);
            dot(plane.point(c"up"), u) > 0.999 && inside_ring(plane.field(c"outline"), probe)
        })?;
        let mut target = planes.at(index);
        let mut clip = target.ensure_array(c"clipWalls");
        for &edge in &self.run {
            let id = edge.wall(drawing).id();
            if !id.is_empty() && !clip.view().children().any(|child| child.as_text() == id) {
                clip.append_owned(json::Owned::text(id));
            }
        }
        if self.keep {
            return Some(());
        }
        let ring = target.view().field(c"outline");
        let mut best = 1e30;
        let mut hit = None;
        let n = ring.count();
        for j in 0..n {
            let p = ring.at(j).xy();
            let q = ring.at((j + 1) % n).xy();
            if dot(unit(sub(q, p)), dir) < 0.9999 {
                continue;
            }
            let distance = dist(closest(mid, p, q), mid);
            if distance < best {
                best = distance;
                hit = Some((j, p, q));
            }
        }
        let (edge, first, last) = hit?;
        let mut result = json::Owned::empty_array();
        for i in 0..=edge {
            result.edit().append_owned(ring.at(i).duplicate()?);
        }
        let mut prev = first;
        let mut direction = dir;
        for j in 0..=self.run.len() {
            let (line, next) = if let Some(&e) = self.run.get(j) {
                let next = edge_dir(e);
                let offset = build_edge(e, drawing, level, false).overhang;
                (sub(e.a, mul(perp(next), offset)), next)
            } else {
                (first, dir)
            };
            let corner = line_cross(prev, direction, line, next)?;
            if dist(corner, a) > 1000000.
                || (j == 0 && dot(sub(corner, first), dir) < -0.01)
                || (j == self.run.len() && dot(sub(corner, last), dir) > 0.01)
            {
                return None;
            }
            result
                .edit()
                .append_owned(owned_point(rounded_point(corner)));
            prev = line;
            direction = next;
        }
        for i in edge + 1..n {
            result.edit().append_owned(ring.at(i).duplicate()?);
        }
        if !normalize_ring(result.edit()) {
            return None;
        }
        target.replace(c"outline", result);
        Some(())
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Seam {
    pub a: V,
    pub b: V,
    pub lo: V,
    pub hi: V,
    pub owner: i32,
    pub group: i32,
    pub reverse: bool,
    pub internal: bool,
}
fn roof_point_order(a: V, b: V) -> i32 {
    return (if a.x != b.x {
        (((a.x > b.x) as i32) - ((a.x < b.x) as i32))
    } else {
        (((a.y > b.y) as i32) - ((a.y < b.y) as i32))
    });
}

fn seam_order(a: &Seam, b: &Seam) -> i32 {
    let c: i32 = roof_point_order(a.lo, b.lo);
    return if c != 0 {
        c
    } else {
        roof_point_order(a.hi, b.hi)
    };
}

// The order of ties picks the first corner in each merged outline.
fn sort_seams(edges: &mut [Seam]) {
    crt_sort(edges, |a, b| seam_order(a, b).cmp(&0));
}

/* Union-find root with path halving. Every entry must be a valid index. */
fn primary_plane(groups: &mut [i32], mut i: i32) -> i32 {
    while i != groups[i as usize] {
        groups[i as usize] = groups[groups[i as usize] as usize];
        i = groups[i as usize];
    }
    return i;
}

fn same_surface(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    if a.has(c"cutouts") || b.has(c"cutouts") || fabs(a.num(c"pitch") - b.num(c"pitch")) > 1e-6 {
        return false;
    }
    if a.num(c"pitch") < 1e-6 {
        return fabs(a.num(c"baseHeight") - b.num(c"baseHeight")) < 0.001;
    }
    dot(a.point(c"up"), b.point(c"up")) > 1. - 1e-9
        && fabs(roof_elevation(a, b.point(c"baseA")) - b.num(c"baseHeight")) < 0.001
}

fn seam_point(p: V) -> V {
    return v(
        floor(p.x * 100.0f64 + 0.5f64),
        floor(p.y * 100.0f64 + 0.5f64),
    );
}

/* The outline side from `a` to `b` of plane `owner`, keyed by its rounded
ends in a fixed order so both planes on a shared side get the same key. */
fn seam_of(a: V, b: V, owner: i32) -> Seam {
    let x: V = seam_point(a);
    let y: V = seam_point(b);
    let reverse: bool = roof_point_order(x, y) > 0;
    Seam {
        a: a,
        b: b,
        lo: if reverse { y } else { x },
        hi: if reverse { x } else { y },
        owner: owner,
        group: owner,
        reverse: reverse,
        internal: false,
    }
}

/* Sorted seams come in runs with equal keys. Returns the end of the run that
starts at `i`. */
fn seam_run_end(edges: &[Seam], i: usize) -> usize {
    let mut j = i + 1;
    while j < edges.len() && seam_order(&edges[i], &edges[j]) == 0 {
        j += 1;
    }
    j
}

/* Chain the outer seams of one merged group into a single simplified ring.
None when they do not form exactly one closed loop within the limits. */
fn merged_outline(seams: &[Seam], loops: &mut Boundary, points: &mut [V]) -> Option<usize> {
    loops.edge.clear();
    loops.overflow = false;
    let mut joined: bool = false;
    for edge in seams {
        if edge.internal {
            joined = true;
        } else {
            add_edge(
                loops,
                Border {
                    a: edge.a,
                    b: edge.b,
                    ..Default::default()
                },
            );
        }
    }

    let n = loops.edge.len();
    if !joined || loops.overflow || n < 3 || n > points.len() {
        return None;
    }
    let chain = loops.take_loop(0, points.len())?;
    if chain.len() != n {
        return None;
    }
    for (point, edge) in points.iter_mut().zip(chain) {
        *point = edge.a;
    }
    let size = simplify(points, n as i32);
    if size >= 3 && outline_area(&points[..size as usize]) > 0.0f64 {
        Some(size as usize)
    } else {
        None
    }
}

fn merge_slopes(mut out: PlanEdit<'_>, start: i32) {
    let planes = out.view();
    if start < 0 || start > planes.count() {
        return;
    }
    let n = planes.count() - start;
    if n < 2 {
        return;
    }
    let plane = |i| planes.at(start + i);
    let mut total = 0;
    for i in 0..n {
        let corners = plane(i).field(c"outline").count();
        if corners > 65536 - total {
            return;
        }
        total += corners;
    }
    if total == 0 {
        return;
    }
    let mut groups: Vec<i32> = (0..n).collect();
    let mut edges = Vec::with_capacity(total as usize);
    for i in 0..n {
        let ring = plane(i).field(c"outline");
        let size = ring.count();
        for j in 0..size {
            edges.push(seam_of(ring.at(j).xy(), ring.at((j + 1) % size).xy(), i));
        }
    }
    sort_seams(&mut edges);
    let mut joined = false;
    let mut i = 0;
    while i < edges.len() {
        let j = seam_run_end(&edges, i);
        if j - i == 2 && edges[i].reverse != edges[i + 1].reverse {
            let a = edges[i].owner;
            let b = edges[i + 1].owner;
            if a != b && same_surface(plane(a), plane(b)) {
                let x = primary_plane(&mut groups, a);
                let y = primary_plane(&mut groups, b);
                if x != y {
                    if plane(x).id() < plane(y).id() {
                        groups[y as usize] = x;
                    } else {
                        groups[x as usize] = y;
                    }
                    joined = true;
                }
                edges[i].internal = true;
                edges[i + 1].internal = true;
            }
        }
        i = j;
    }
    if !joined {
        return;
    }
    for edge in &mut edges {
        edge.group = primary_plane(&mut groups, edge.owner);
    }
    crt_sort(&mut edges, |a, b| a.group.cmp(&b.group));
    let mut loops = Boundary::new();
    let mut points = vec![V::default(); ROOF_EDGES as usize];
    for batch in edges.chunk_by(|a, b| a.group == b.group) {
        let group = batch[0].group;
        let Some(size) = merged_outline(batch, &mut loops, &mut points) else {
            continue;
        };
        let mut ring = owned_ring(points[..size].iter().copied());
        if normalize_ring(ring.edit()) {
            out.at(start + group).replace(c"outline", ring);
            for edge in batch {
                if edge.owner != group {
                    groups[edge.owner as usize] = -1;
                }
            }
        }
    }
    for i in (0..n).rev() {
        if groups[i as usize] < 0 {
            out.remove(start + i);
        }
    }
}

fn generate_region(
    d: &mut Draft<'_>,
    mut planes: PlanEdit<'_>,
    ordered: &[Border],
    rings: &[RegionRing],
    k: usize,
    plain: bool,
) -> bool {
    let Some(outer) = rings.get(k) else {
        return false;
    };
    d.edges.clear();
    d.sources.clear();
    let mut moving = false;
    let mut flat = true;
    for ring in std::iter::once(outer).chain(rings.iter().filter(|r| r.parent == k as i32)) {
        let start = d.edges.len();
        if ring.n < 3 || start + ring.n as usize > ROOF_EDGES as usize {
            return false;
        }
        let Some(borders) = ordered
            .get(ring.start as usize..)
            .and_then(|rows| rows.get(..ring.n as usize))
        else {
            return false;
        };
        for (i, &border) in borders.iter().enumerate() {
            let mut edge = build_edge(border, d.drawing, d.level, plain);
            edge.next = if i + 1 == borders.len() {
                start as i32
            } else {
                d.edges.len() as i32 + 1
            };
            d.edges.push(edge);
            let wall = border.wall(d.drawing);
            d.sources.push(if wall.is_null() {
                border.line(d.drawing)
            } else {
                wall
            });
            if !edge.fixed {
                moving = true;
                if edge.pitch > 0.01 || edge.change > 0. {
                    flat = false;
                }
            }
        }
    }
    if !moving {
        return true;
    }
    if flat {
        return d.flat_region(&mut planes);
    }
    let first = planes.view().count();
    if !skeleton_faces(&d.edges, &mut |face, q| {
        d.make_face(&mut planes, face, q, &[])
    }) {
        // A stationary, recessed upper outline can cause the shrinking
        // front to double back on itself. Solve the full slopes first,
        // then cut them at those walls without changing any pitch or style.
        let n = outer.n as usize;
        if d.edges.len() <= n || !d.edges[n..].iter().all(|edge| edge.abut) {
            return false;
        }
        while planes.view().count() > first {
            planes.remove(planes.view().count() - 1);
        }
        let upper = d.edges.split_off(n);
        if !skeleton_faces(&d.edges, &mut |face, q| {
            d.make_face(&mut planes, face, q, &upper)
        }) {
            return false;
        }
    }
    merge_slopes(planes.reborrow(), first);
    if !plain {
        d.make_returns(&mut planes, outer.n as usize);
    }
    true
}

/* For each hole (negative area), find the smallest outer ring that holds its
first corner. `q` is scratch space of at least the longest ring. */
fn nest_rings(rings: &mut [RegionRing], ordered: &[Border], q: &mut [V]) {
    for i in 0..rings.len() {
        if rings[i].area >= 0.0f64 {
            continue;
        }
        let mut best: f64 = 1e+30f64;
        for j in 0..rings.len() {
            let o: RegionRing = rings[j];
            if o.area <= 0.0f64 || o.area >= best {
                continue;
            }
            let (start, n) = (o.start as usize, o.n as usize);
            for (corner, edge) in q[..n].iter_mut().zip(&ordered[start..start + n]) {
                *corner = edge.a;
            }
            if contains(&q[..n], ordered[rings[i].start as usize].a) {
                rings[i].parent = j as i32;
                best = o.area;
            }
        }
    }
}

fn build_level_roofs(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    index: i32,
    has_above: bool,
    mut out: PlanEdit<'_>,
    style: &CStr,
    fallback: &mut bool,
) -> bool {
    let mut all = Boundary::new();
    let mut result = Boundary::new();

    let mut ok = true;
    {
        // The graph is local and retired before any wall settings change.
        let drawing = drawing.view();
        let levels = drawing.field(c"levels");
        let level = levels.at(index);
        let above = if has_above {
            levels.at(index + 1)
        } else {
            PlanRef::empty()
        };
        if !footprint_borders(library, drawing, level, false, &mut all) {
            return false;
        }
        gable_bumps(drawing, level, &mut all);
        if !footprint_borders(library, drawing, above, true, &mut all)
            || !difference(&all, &mut result)
        {
            return false;
        }
    }
    let mut rings: Vec<RegionRing> = Vec::new();
    /* Every boundary edge lands in at most one ring, so this never grows past
    BOUNDARY_LIMIT. */
    let mut ordered: Vec<Border> = Vec::new();
    let mut q: Vec<V> = vec![V::default(); ROOF_EDGES as usize];

    for i in 0..result.edge.len() {
        if result.edge[i].used {
            continue;
        }
        let Some(mut ring) = result.take_loop(i, ROOF_EDGES as usize) else {
            return false;
        };
        if ring.len() < 3 || rings.len() >= ROOF_EDGES as usize {
            return false;
        }
        clean_loop(&mut ring, drawing.view());
        let n = ring.len() as i32;
        for (p, e) in q.iter_mut().zip(&ring) {
            *p = e.a;
        }
        let area = outline_area(&q[..ring.len()]);
        if fabs(area) < 1. {
            continue;
        }

        if area > 0. && style != c"keep" {
            set_style(drawing.reborrow(), &ring, style, &all);
        }
        rings.push(RegionRing {
            start: ordered.len() as i32,
            n,
            parent: -1,
            area,
        });
        ordered.extend(ring);
    }
    nest_rings(&mut rings, &ordered, &mut q);
    let level = drawing.view().field(c"levels").at(index);
    let mut d = Draft {
        drawing: drawing.view(),
        level,
        edges: Vec::with_capacity(ROOF_EDGES as usize),
        sources: Vec::with_capacity(ROOF_EDGES as usize),
    };

    for i in 0..rings.len() {
        if !ok {
            break;
        }
        if rings[i].area <= 0. {
            continue;
        }
        let before = out.view().count();
        let start = rings[i].start as usize;
        let n = rings[i].n as usize;
        let original = ordered[start..start + n].to_vec();
        let mut collapsed = original.clone();
        let extensions = collapse_bays(d.drawing, &mut collapsed);
        ordered[start..start + collapsed.len()].copy_from_slice(&collapsed);
        rings[i].n = collapsed.len() as i32;
        ok = generate_region(&mut d, out.reborrow(), &ordered, &rings, i, false);
        if ok {
            ok = extensions.iter().all(|x| {
                x.extend_plane(d.drawing, level, out.reborrow(), before)
                    .is_some()
            });
        }
        rings[i].n = n as i32;
        ordered[start..start + n].copy_from_slice(&original);
        if !ok {
            while out.view().count() > before {
                out.remove(out.view().count() - 1);
            }
            *fallback = true;
            ok = generate_region(&mut d, out.reborrow(), &ordered, &rings, i, true);
        }
    }
    return ok;
}

/// # Safety
/// The drawing and any non-null strings must be readable for this query.
/// The result belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn roof_at(
    p: *mut Json,
    level: *mut i8,
    at0: V,
    preferred: *mut i8,
) -> *mut Json {
    if level.is_null() {
        return null_mut();
    }
    // SAFETY: the caller supplies a live drawing and terminated identifiers.
    let (plan, level, preferred) = unsafe {
        (
            PlanRef::from_raw(p),
            std::ffi::CStr::from_ptr(level),
            (!preferred.is_null()).then(|| std::ffi::CStr::from_ptr(preferred)),
        )
    };
    roof_above(plan, level, at0, preferred).as_ptr().cast_mut()
}

pub(crate) fn roof_above<'a>(
    plan: PlanRef<'a>,
    level: &std::ffi::CStr,
    point: V,
    preferred: Option<&std::ffi::CStr>,
) -> PlanRef<'a> {
    let mut result = PlanRef::empty();
    let mut height = -1e30;
    for plane in plan.field(c"roofPlanes").children() {
        if !plane.is(c"levelId", level)
            || !plane.field(c"dormerId").is_null()
            || !plane.field(c"returnOf").is_null()
            || !inside_ring(plane.field(c"outline"), point)
            || plane
                .field(c"cutouts")
                .children()
                .any(|hole| inside_ring(hole, point))
        {
            continue;
        }
        if preferred == Some(plane.id()) {
            return plane;
        }
        let z = roof_elevation(plane, point);
        if z > height {
            height = z;
            result = plane;
        }
    }
    result
}

fn same_plane(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    if !a.is(c"levelId", b.text(c"levelId"))
        || fabs(a.num(c"pitch") - b.num(c"pitch")) > 1e-06f64
        || fabs(a.num(c"baseHeight") - b.num(c"baseHeight")) > 0.01f64
        || dist(a.point(c"up"), b.point(c"up")) > 1e-06f64
    {
        return false;
    }
    let ring = a.field(c"outline");
    let other = b.field(c"outline");
    let n = ring.count();
    // The same boundary can start at any vertex.
    n == other.count()
        && (0..n).any(|i| (0..n).all(|j| dist(ring.at(j).xy(), other.at((i + j) % n).xy()) < 0.01))
}

fn retained(s: PlanRef<'_>, r: PlanRef<'_>) -> bool {
    let key = if r.flag(c"edited") {
        c"roofRetainEdited"
    } else {
        c"roofRetainManual"
    };
    !r.flag(c"auto") && (!r.field(c"dormerId").is_null() || s.option(key, true))
}

fn masked(settings: PlanRef<'_>, draft: PlanRef<'_>, planes: PlanRef<'_>) -> bool {
    let ring = draft.field(c"outline");
    let sum = ring
        .children()
        .map(PlanRef::xy)
        .fold(V::default(), |v, p| add(v, p));
    let center = mul(sum, 1. / fmax(1., ring.count() as f64));
    planes.children().any(|other| {
        if !retained(settings, other) || !other.is(c"levelId", draft.text(c"levelId")) {
            return false;
        }
        if other.id() == draft.id() {
            return true;
        }
        if fabs(other.num(c"pitch") - draft.num(c"pitch")) > 1e-6
            || dist(other.point(c"up"), draft.point(c"up")) > 0.0001
            || fabs(roof_elevation(other, center) - roof_elevation(draft, center)) > 0.01
        {
            return false;
        }
        inside_ring(other.field(c"outline"), center)
    })
}

fn last_roof_level(drawing: PlanRef<'_>) -> i32 {
    let levels = drawing.field(c"levels");
    let last = levels.count() - 1;
    if drawing.settings().flag(c"roofIgnoreTopFloor") {
        let mut top = None;
        for i in (0..=last).rev() {
            let level = levels.at(i);
            if level.is(c"kind", c"floor")
                && !DetectedFaces::new(drawing, level.id()).rooms().is_empty()
            {
                if let Some(index) = top {
                    return index - 1;
                }
                top = Some(i);
            }
        }
    }
    last
}

fn apply_planes(library: PlanRef<'_>, mut drawing: PlanEdit<'_>, mut drafts: json::Owned) {
    let group = c"roofPlanes";
    let planes = drawing.view().field(group);
    let count = planes.count();
    let settings = drawing.view().settings();
    // Preserve the old ID for equivalent automatic geometry so surface
    // overrides keep following a plane when its source wall changes.
    for i in (0..drafts.view().count()).rev() {
        let draft = drafts.view().at(i);
        if masked(settings, draft, planes) {
            drafts.edit().remove(i);
        } else if planes.find_id(draft.id()).is_null() {
            let old = planes.children().find(|row| {
                row.flag(c"auto")
                    && drafts.view().find_id(row.id()).is_null()
                    && same_plane(draft, *row)
            });
            if let Some(old) = old {
                drafts.edit().at(i).set_text(c"id", old.id());
            }
        }
    }
    for i in (0..count).rev() {
        let plane = drawing.view().field(group).at(i);
        if retained(drawing.view().settings(), plane) {
            continue;
        }
        let draft = drafts.view().find_id(plane.id());
        if draft.is_null() {
            erase_row(library, &mut drawing, group, i);
            continue;
        }
        let mut target = drawing.reborrow().into_field(group).into_at(i);
        for key in [c"clipWalls", c"cutouts", c"returnOf"] {
            if !draft.has(key) {
                target.unset(key);
            }
        }
        target.merge_from(draft);
    }
    let mut planes = drawing.field(group);
    for draft in drafts.edit().take_rows() {
        if planes.view().find_id(draft.view().id()).is_null() {
            planes.append_owned(draft);
        }
    }
}

#[derive(Default)]
pub(crate) struct RoofBuild {
    pub(crate) built: bool,
    pub(crate) fallback: bool,
}

fn roof_style(name: &CStr) -> &CStr {
    match name.to_bytes() {
        b"hip" | b"gable" | b"dutch" | b"shed" | b"gambrel" | b"mansard" | b"saltbox" | b"flat" => {
            name
        }
        _ => c"keep",
    }
}

// The preview and automatic rebuilds need the same room profiles and wall
// geometry. Leave unrelated objects, images and the old roof out of this copy.
fn roof_inputs(drawing: PlanRef<'_>) -> Option<json::Owned> {
    let mut input = json::Owned::empty_object();
    for key in [
        c"walls",
        c"wallTypes",
        c"roomTags",
        c"roomTypeEdits",
        c"gableLines",
        c"levels",
        c"settings",
    ] {
        if drawing.has(key) {
            input.edit().replace(key, drawing.field(key).duplicate()?);
        }
    }
    Some(input)
}

pub(crate) fn rebuild_planes(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    style: &CStr,
) -> RoofBuild {
    let mut status = RoofBuild::default();
    if drawing.view().is_null() {
        return status;
    }
    // An explicit style writes the wall options. A saved style is a roof-only
    // choice, including on later automatic rebuilds and when reopening a plan.
    let saved = roof_style(drawing.view().settings().text(c"roofBuildStyle")).to_owned();
    let mut copy;
    let (mut input, style) = if style == c"keep" && saved.as_c_str() != c"keep" {
        let Some(source) = roof_inputs(drawing.view()) else {
            return status;
        };
        copy = source;
        (copy.edit(), saved.as_c_str())
    } else {
        (drawing.reborrow(), style)
    };
    let mut drafts = json::Owned::empty_array();
    let last = last_roof_level(input.view());
    for index in 0..=last {
        if input
            .view()
            .field(c"levels")
            .at(index)
            .is(c"kind", c"basement")
        {
            continue;
        }
        if !build_level_roofs(
            library,
            input.reborrow(),
            index,
            index < last,
            drafts.edit(),
            style,
            &mut status.fallback,
        ) {
            return status;
        }
    }
    apply_planes(library, drawing.reborrow(), drafts);
    construction::fit_roofs(drawing);
    status.built = true;
    status
}

/// # Safety
/// The caller must own the drawing exclusively, keep the scene library
/// readable and supply optional terminated style text and a writable
/// fallback flag outside the drawing.
#[no_mangle]
pub unsafe extern "C" fn rebuild_roofs(p: *mut Json, style: *mut i8, fallback: *mut bool) -> bool {
    let mut status = RoofBuild::default();
    if !p.is_null() && (editor_available() || rendering_copy()) {
        // The requested style can belong to a wall being changed.
        let name = (!style.is_null()).then(|| unsafe { CStr::from_ptr(style) }.to_owned());
        status = unsafe {
            rebuild_planes(
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(p),
                name.as_deref().unwrap_or(c"keep"),
            )
        };
    }
    if !fallback.is_null() {
        unsafe { fallback.write(status.fallback) };
    }
    status.built
}

/// Returns true if the drawing's automatic rebuild setting also needs
/// to be turned off. Manual planes keep their existing flags.
pub(crate) fn mark_edited_plane(mut plane: PlanEdit<'_>) -> bool {
    if !plane.view().flag(c"auto") {
        return false;
    }
    plane.set_flag(c"auto", false);
    plane.set_flag(c"edited", true);
    true
}

/// # Safety
/// Both nodes are writable. The plane may belong to the drawing or be
/// a detached plane. No other accesses overlap these sequential edits.
#[no_mangle]
pub unsafe extern "C" fn mark_plane(p: *mut Json, r: *mut Json) {
    // SAFETY: release the child edit before borrowing its possible parent.
    if mark_edited_plane(unsafe { PlanEdit::from_raw(r) }) {
        unsafe { PlanEdit::from_raw(p) }
            .field(c"settings")
            .set_flag(c"autoRoof", false);
    }
}

#[no_mangle]
pub unsafe extern "C" fn roof_update(p: *mut Json) -> bool {
    if p.is_null() || (!editor_available() && !rendering_copy()) {
        return false;
    }
    if PlanRef::from_raw(p).settings().flag(c"autoRoof")
        && !rebuild_planes(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            c"keep",
        )
        .built
    {
        return false;
    }
    refresh_roof_openings(PlanEdit::from_raw(p))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum RoofReference {
    #[default]
    Base,
    Ridge,
    Fascia,
    Pitch,
    Overhang,
}

impl RoofReference {
    fn read(key: &CStr) -> Self {
        match key.to_bytes() {
            b"ridge" => Self::Ridge,
            b"fascia" => Self::Fascia,
            b"pitch" => Self::Pitch,
            b"overhang" => Self::Overhang,
            _ => Self::Base,
        }
    }

    fn run(self, (lo, hi): (f64, f64)) -> f64 {
        match self {
            Self::Ridge => hi,
            Self::Fascia => lo,
            _ => 0.,
        }
    }
}

fn plane_runs(plane: PlanRef<'_>) -> (f64, f64) {
    let ring = plane.field(c"outline");
    if ring.count() == 0 {
        return (0., 0.);
    }
    let up = plane.point(c"up");
    let base = plane.point(c"baseA");
    ring.children()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| {
            let run = dot(sub(q.xy(), base), up);
            (fmin(lo, run), fmax(hi, run))
        })
}

fn change_height(
    mut plane: PlanEdit<'_>,
    key: RoofReference,
    value: f64,
    lock: RoofReference,
) -> bool {
    let row = plane.view();
    if !value.is_finite() || row.field(c"outline").count() < 3 {
        return false;
    }
    let runs = plane_runs(row);
    if key == RoofReference::Overhang {
        let up = row.point(c"up");
        let base = row.point(c"baseA");
        let Some(mut ring) = row.field(c"outline").duplicate() else {
            return false;
        };
        for i in 0..ring.view().count() {
            let point = ring.view().at(i).xy();
            if fabs(dot(sub(point, base), up) - runs.0) < 0.05 {
                let offset = mul(up, -fmax(0., value) - runs.0);
                ring.edit().at(i).set_xy(rounded_point(add(point, offset)));
            }
        }
        if !normalize_ring(ring.edit()) {
            return false;
        }
        plane.replace(c"outline", ring);
        return true;
    }
    let pitch = row.num(c"pitch");
    let base = row.num(c"baseHeight");
    let pivot = lock.run(runs);
    let run = key.run(runs);
    let fixed = base + pitch * pivot / 12.;
    let next = if key == RoofReference::Pitch {
        value
    } else if lock == RoofReference::Pitch || key == lock || fabs(run - pivot) < 0.5 {
        let old = base + pitch * run / 12.;
        plane.set_number(c"baseHeight", base + value - old);
        return true;
    } else {
        12. * (value - fixed) / (run - pivot)
    };
    if !(0.0..=120.).contains(&next) {
        return false;
    }
    let depth = row.num(c"thickness") * hypot(1., next / 12.) / hypot(1., pitch / 12.);
    plane.set_number(c"thickness", depth);
    plane.set_number(c"pitch", next);
    plane.set_number(c"baseHeight", fixed - next * pivot / 12.);
    true
}

/// # Safety
/// The plane must be exclusively editable. The input names must be
/// terminated and readable before the edit begins.
#[no_mangle]
pub unsafe extern "C" fn change_plane(
    o: *mut Json,
    key: *mut i8,
    value: f64,
    lock: *mut i8,
) -> bool {
    if o.is_null() || key.is_null() || lock.is_null() {
        return false;
    }
    let (key, lock) = unsafe {
        (
            RoofReference::read(CStr::from_ptr(key)),
            RoofReference::read(CStr::from_ptr(lock)),
        )
    };
    change_height(unsafe { PlanEdit::from_raw(o) }, key, value, lock)
}

// Move the nearest side to the intersection of the two planes. Its ends
// follow the neighbouring edges. Keep full precision until both sides fit.
fn slide_side(q: &mut [V], pos: V, p: V, d: V) -> Option<usize> {
    let n = q.len();
    if n < 3 {
        return None;
    }
    let distance = |i: usize| dist(pos, closest(pos, q[i], q[(i + 1) % n]));
    let k = (0..n).min_by(|&i, &j| distance(i).total_cmp(&distance(j)))?;
    let before = outline_area(q);
    let a = q[(k + n - 1) % n];
    let b = q[(k + 2) % n];
    // A previous partial join may have split a long straight edge. End
    // points already on the seam do not need a crossing with a neighbour.
    let slide = |end, neighbour| {
        if cross(sub(end, p), d).abs() < 1e-8 {
            Some(end)
        } else {
            line_cross(neighbour, sub(end, neighbour), p, d)
        }
    };
    let x = slide(q[k], a)?;
    let y = slide(q[(k + 1) % n], b)?;
    if dist(x, y) < 1. || dot(sub(y, x), sub(q[(k + 1) % n], q[k])) <= 0. {
        return None;
    }
    q[k] = x;
    q[(k + 1) % n] = y;
    let area = outline_area(q);
    (area * before > 0. && area.abs() >= 8. && area.abs() <= before.abs() * 50.).then_some(k)
}

struct JoinSide {
    points: Vec<V>,
    ends: [usize; 2],
    forward: bool,
}

impl JoinSide {
    fn new(plane: PlanRef<'_>, pos: V, p: V, d: V, infer: bool) -> Option<Self> {
        let ring = plane.field(c"outline");
        if !(3..=2048).contains(&ring.count()) {
            return None;
        }
        let mut points: Vec<_> = ring.children().map(PlanRef::xy).collect();
        // A selection gives us a plane, not a picked edge. Project the
        // click onto the seam so a click deep inside cannot pull an eave
        // across its own ridge. At the ends prefer a side along the seam.
        let at = if infer {
            let on_seam = add(p, mul(d, dot(sub(pos, p), d)));
            let aligned = points
                .iter()
                .copied()
                .zip(points.iter().copied().cycle().skip(1))
                .filter(|&(x, y)| dot(unit(sub(y, x)), d).abs() > 0.95)
                .min_by(|&(x, y), &(u, w)| {
                    dist(on_seam, closest(on_seam, x, y))
                        .total_cmp(&dist(on_seam, closest(on_seam, u, w)))
                });
            aligned.map_or(on_seam, |(a, b)| center_of(a, b))
        } else {
            pos
        };
        let k = slide_side(&mut points, at, p, d)?;
        let mut ends = [k, (k + 1) % points.len()];
        let along = dot(sub(points[ends[1]], points[ends[0]]), d) > 0.;
        if !along {
            ends.swap(0, 1);
        }
        let forward = along == (outline_area(&points) > 0.);
        Some(Self {
            points,
            ends,
            forward,
        })
    }

    fn span(&self, p: V, d: V) -> [f64; 2] {
        self.ends.map(|i| dot(sub(self.points[i], p), d))
    }

    // Give the shared part its own edge for ridge caps and 3D trim. A longer
    // plane keeps its original end and the unpaired length beyond the join.
    fn share(&mut self, seam: [V; 2], weld: bool) {
        let [lo, hi] = self.ends;
        let along = (lo + 1) % self.points.len() == hi;
        let insert = if along { lo + 1 } else { hi + 1 };
        for i in if along { [1, 0] } else { [0, 1] } {
            let end = self.ends[i];
            if weld || dist(seam[i], self.points[end]) < 0.01 {
                self.points[end] = seam[i];
            } else {
                self.points.insert(insert, seam[i]);
            }
        }
    }

    fn outline(self) -> Option<json::Owned> {
        let mut outline = owned_ring(self.points);
        normalize_ring(outline.edit()).then_some(outline)
    }
}

#[derive(Debug)]
enum JoinError {
    Planes,
    Parallel,
    Shape,
    Gap(f64),
    Height(f64),
}

impl JoinError {
    fn message(self, units: LengthFormat) -> String {
        match self {
            Self::Planes => "Choose two different roof planes on the same floor.".into(),
            Self::Parallel => "Parallel planes cannot be joined. Check their pitches and uphill directions.".into(),
            Self::Shape => "The edges cannot meet without folding or collapsing a plane. Pick two facing edges near the join.".into(),
            Self::Gap(gap) if gap > 0.001 => format!("The edges miss each other by {} along the join. Extend the planes until their ends overlap.", units.difference(gap)),
            Self::Gap(_) => "The edges meet at most at one point. Extend them to share an edge.".into(),
            Self::Height(delta) => format!("The join would leave a height difference of {}. Check the pitches and baseline heights.", units.difference(delta)),
        }
    }
}

struct RoofJoin {
    left: json::Owned,
    right: json::Owned,
    unmatched: f64,
    peaks: [f64; 2],
    slope: f64,
}

impl RoofJoin {
    // A preselected plane supplies no click of its own. Both entry paths
    // still prepare, validate and commit two outlines in a single edit.
    fn prepare(
        a: PlanRef<'_>,
        b: PlanRef<'_>,
        first: V,
        second: Option<V>,
    ) -> Result<Self, JoinError> {
        if a.is_null() || b.is_null() || a.same_node(b) || !b.is(c"levelId", a.text(c"levelId")) {
            return Err(JoinError::Planes);
        }
        let gradient = |plane: PlanRef| mul(plane.point(c"up"), plane.num(c"pitch") / 12.);
        let n = sub(gradient(a), gradient(b));
        if dot(n, n) < 1e-10 {
            return Err(JoinError::Parallel);
        }
        let origin = center_of(a.point(c"baseA"), b.point(c"baseA"));
        let p = add(
            origin,
            mul(
                n,
                (roof_elevation(b, origin) - roof_elevation(a, origin)) / dot(n, n),
            ),
        );
        let d = perp(unit(n));
        let opposite = dot(a.point(c"up"), b.point(c"up")) < -0.95;
        let infer = opposite && second.is_none();
        let mut left = JoinSide::new(a, first, p, d, infer).ok_or(JoinError::Shape)?;
        let mut right =
            JoinSide::new(b, second.unwrap_or(first), p, d, infer).ok_or(JoinError::Shape)?;
        if left.forward == right.forward {
            return Err(JoinError::Shape);
        }
        let [lo, hi] = left.span(p, d);
        let [start, end] = right.span(p, d);
        let common = [lo.max(start), hi.min(end)];
        if common[1] - common[0] < 0.01 {
            return Err(JoinError::Gap((common[0] - common[1]).max(0.)));
        }
        // Nearly parallel baselines can leave small steps at the rake ends.
        // Share the same two vertices for matching spans. Preserve deliberate
        // differences in plane length and report the uncovered ends.
        let mut unmatched = (lo - start).abs().max((hi - end).abs());
        let on_line = |t| add(p, mul(d, t));
        let skew = opposite && cross(a.point(c"up"), b.point(c"up")).abs() > 1e-6;
        let matching = ((hi - lo) - (end - start)).abs() < 0.125;
        let weld = unmatched <= 0.01
            || (skew && matching && unmatched <= (0.01 * (hi - lo).min(end - start)).min(3.));
        let seam = if weld {
            unmatched = 0.;
            [on_line((lo + start) * 0.5), on_line((hi + end) * 0.5)]
        } else {
            common.map(on_line)
        };
        left.share(seam, weld);
        right.share(seam, weld);
        for point in seam {
            let delta = (roof_elevation(a, point) - roof_elevation(b, point)).abs();
            if !delta.is_finite() || delta > 0.001 {
                return Err(JoinError::Height(delta));
            }
        }
        let peak = |plane, side: &JoinSide| {
            side.points
                .iter()
                .map(|&q| roof_elevation(plane, q))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let peaks = [peak(a, &left), peak(b, &right)];
        Ok(Self {
            left: left.outline().ok_or(JoinError::Shape)?,
            right: right.outline().ok_or(JoinError::Shape)?,
            unmatched,
            peaks,
            slope: (roof_elevation(a, seam[0]) - roof_elevation(a, seam[1])).abs(),
        })
    }

    fn feedback(&self, units: LengthFormat) -> (String, bool) {
        let delta = (self.peaks[0] - self.peaks[1]).abs();
        let mut message = "Roof edges joined.".to_string();
        if self.unmatched > 0.01 {
            message.push_str(&format!(
                " One edge extends up to {} past the other.",
                units.difference(self.unmatched)
            ));
        }
        if delta > 0.01 {
            message.push_str(&format!(
                " The planes' highest points still differ by {}.",
                units.difference(delta)
            ));
        } else if self.slope > 0.01 {
            message.push_str(&format!(
                " The shared edge slopes {} from end to end.",
                units.difference(self.slope)
            ));
        } else {
            message.push_str(" Heights match along the join.");
        }
        (message, self.unmatched > 0.01 || delta > 0.01)
    }

    fn apply(self, mut drawing: PlanEdit<'_>, a: i32, b: i32) -> bool {
        let rows = drawing.view().field(c"roofPlanes");
        if a == b || rows.at(a).is_null() || rows.at(b).is_null() {
            return false;
        }
        let mut manual = false;
        for (index, ring) in [(a, self.left), (b, self.right)] {
            let mut plane = drawing.reborrow().into_field(c"roofPlanes").into_at(index);
            plane.replace(c"outline", ring);
            manual |= mark_edited_plane(plane);
        }
        if manual {
            drawing.field(c"settings").set_flag(c"autoRoof", false);
        }
        true
    }
}

/// # Safety
/// The two plane roots must be live, independent and exclusively editable.
#[no_mangle]
pub unsafe extern "C" fn join_roofs(a: *mut Json, b: *mut Json, first: V, second: V) -> bool {
    if a.is_null() || b.is_null() || a == b {
        return false;
    }
    let Ok(RoofJoin { left, right, .. }) = (unsafe {
        RoofJoin::prepare(
            PlanRef::from_raw(a),
            PlanRef::from_raw(b),
            first,
            Some(second),
        )
    }) else {
        return false;
    };
    unsafe {
        PlanEdit::from_raw(a).replace(c"outline", left);
        PlanEdit::from_raw(b).replace(c"outline", right);
    }
    true
}

/// The same perimeter is used for roof cuts, plan strokes and 3D glazing.
pub(crate) enum SkyOutline {
    Rectangle([V; 4]),
    Oval([V; 24]),
}

impl SkyOutline {
    pub(crate) fn read(opening: PlanRef<'_>, plane: PlanRef<'_>) -> Self {
        let up = if plane.is_null() {
            v(0., 1.)
        } else {
            unit(plane.point(c"up"))
        };
        let center = opening.point(c"center");
        let width = opening.number(c"width", 24.);
        let circle = opening.is(c"shape", c"circle");
        let length = if circle {
            width
        } else {
            opening.number(c"length", 24.)
        };
        let height = length / hypot(1., plane.num(c"pitch") / 12.);
        if circle || opening.is(c"shape", c"oval") {
            Self::Oval(std::array::from_fn(|i| {
                let angle = std::f64::consts::TAU * i as f64 / 24.;
                add(
                    center,
                    sub(
                        mul(up, sin(angle) * height * 0.5),
                        mul(perp(up), cos(angle) * width * 0.5),
                    ),
                )
            }))
        } else {
            Self::Rectangle(footprint_points(center, atan2(-up.x, up.y), width, height))
        }
    }

    pub(crate) fn points(&self) -> &[V] {
        match self {
            Self::Rectangle(points) => points,
            Self::Oval(points) => points,
        }
    }

    pub(crate) fn crossbars(&self) -> [(V, V); 2] {
        match self {
            Self::Rectangle(p) => [(p[0], p[2]), (p[1], p[3])],
            Self::Oval(p) => [(p[3], p[15]), (p[9], p[21])],
        }
    }
}

/// # Safety
/// The input nodes are readable or null. A non-null output has room for
/// four points for rectangles and 24 for round or oval openings.
#[no_mangle]
pub unsafe extern "C" fn sky_outline(o: *mut Json, r: *mut Json, q: *mut V) -> i32 {
    if q.is_null() {
        return 0;
    }
    let outline = unsafe { SkyOutline::read(PlanRef::from_raw(o), PlanRef::from_raw(r)) };
    let points = outline.points();
    // SAFETY: the local array is independent of the caller's output.
    unsafe { q.copy_from_nonoverlapping(points.as_ptr(), points.len()) };
    points.len() as i32
}

struct DormerFrame<'a> {
    origin: V,
    axis: V,
    up: V,
    hw: f64,
    settings: PlanRef<'a>,
    dormer: PlanRef<'a>,
    host: PlanRef<'a>,
    planes: json::Owned,
}

impl DormerFrame<'_> {
    fn point(&self, x: f64, y: f64) -> V {
        rounded_point(add(self.origin, add(mul(self.axis, x), mul(self.up, y))))
    }

    fn plane(&mut self, local: &[V], baseline: f64, base: f64, pitch: f64, front: bool) {
        for sign in [1., -1.] {
            if front && sign < 0. {
                break;
            }
            let mut outline = owned_ring(local.iter().map(|p| self.point(p.x * sign, p.y)));
            if !normalize_ring(outline.edit()) {
                continue;
            }
            let (a, b, normal) = if front {
                (
                    self.point(-self.hw, baseline),
                    self.point(self.hw, baseline),
                    self.up,
                )
            } else {
                (
                    self.point(baseline * sign, 0.),
                    self.point(baseline * sign, 12.),
                    mul(self.axis, sign),
                )
            };
            let surface = RoofSurface {
                a,
                b,
                normal,
                base,
                pitch,
            };
            let mut plane = surface.plane(self.settings, self.dormer.text(c"levelId"), outline);
            let mut value = plane.edit();
            value.set_text(c"material", self.host.text(c"material"));
            value.set_text(c"dormerId", self.dormer.id());
            let key = format!(
                "{}_r{}",
                utf8_prefix(self.dormer.id(), 450),
                self.planes.view().count() + 1
            );
            value.set_text(c"id", &std::ffi::CString::new(key).unwrap_or_default());
            self.planes.edit().append_owned(plane);
        }
    }
}

struct DormerProfile<'a> {
    kind: &'a CStr,
    hw: f64,
    eave: f64,
    inset: f64,
    pitch: f64,
    upper: f64,
}

impl DormerProfile<'_> {
    fn points(&self) -> Vec<V> {
        let Self {
            kind,
            hw,
            eave,
            inset,
            pitch,
            upper,
        } = *self;
        let k = pitch / 12.;
        let mut points = Vec::with_capacity(8);
        if eave > 0.0001 {
            points.push(v(-hw - eave, -k * eave));
        }
        if kind == c"barrel" {
            let angle = atan(k);
            let radius = hw / sin(angle);
            points.push(v(-hw, 0.));
            for i in 1..=6 {
                let phi = angle * (1. - i as f64 / 6.);
                points.push(v(-radius * sin(phi), radius * (cos(phi) - cos(angle))));
            }
        } else {
            if points.is_empty() {
                points.push(v(-hw, 0.));
            }
            if kind == c"mansard" || kind == c"gambrel" {
                points.push(v(-hw + inset, k * inset));
                points.push(v(0., k * inset + upper / 12. * (hw - inset)));
            } else {
                points.push(v(0., k * hw));
            }
        }
        points
    }

    // Keep the original fit sequence: shorten the wall first, then lower
    // the pitches together until the dormer clears the host ridge.
    fn fit(
        &mut self,
        settings: PlanRef<'_>,
        main_pitch: f64,
        span: f64,
        height: &mut f64,
    ) -> Option<Vec<V>> {
        let k = main_pitch / 12.;
        if self.kind == c"shed" {
            let fit =
                12. * (k - (*height + square_depth(settings, self.pitch)) / fmax(1., 0.9 * span));
            self.pitch = fmax(0.5, fmin(fmin(self.pitch, fit), main_pitch - 1.));
            return (k - self.pitch / 12. >= 0.02).then(|| self.points());
        }
        let two = self.kind == c"mansard" || self.kind == c"gambrel";
        self.pitch = fmax(2., self.pitch);
        let mut points = self.points();
        let limit = k * span - 4. - square_depth(settings, self.pitch);
        let rise = points.last()?.y;
        if *height + rise > limit {
            *height = fmax(fmin(24., *height), limit - rise);
        }
        for _ in 0..60 {
            if points.last()?.y <= limit - *height || self.pitch <= 2. {
                break;
            }
            self.pitch = fmax(2., self.pitch * 0.95 - 0.05);
            self.upper = if two {
                fmax(0.5, self.upper * 0.95 - 0.05)
            } else {
                self.pitch
            };
            points = self.points();
        }
        Some(points)
    }
}

fn ridge_distance(host: PlanRef<'_>, origin: V, up: V) -> f64 {
    let ring = host.field(c"outline");
    let n = ring.count();
    let mut span = 1e30;
    for i in 0..n {
        let a = ring.at(i).xy();
        let b = ring.at((i + 1) % n).xy();
        let Some(q) = line_cross(origin, up, a, sub(b, a)) else {
            continue;
        };
        if dist(closest(q, a, b), q) > 0.01 {
            continue;
        }
        let t = dot(sub(q, origin), up);
        if t > 0. {
            span = fmin(span, t);
        }
    }
    span
}

pub(crate) fn build_dormer(
    drawing: PlanRef<'_>,
    dm: PlanRef<'_>,
    host: PlanRef<'_>,
) -> Option<json::Owned> {
    dormer_with_settings(drawing.settings(), dm, host)
}

fn dormer_with_settings(
    settings: PlanRef<'_>,
    dm: PlanRef<'_>,
    host: PlanRef<'_>,
) -> Option<json::Owned> {
    let main_pitch = host.num(c"pitch");
    if dm.is_null() || host.is_null() || main_pitch < 2. {
        return None;
    }
    let k = main_pitch / 12.;
    let up = host.point(c"up");
    let origin = dm.point(c"at");
    let h = roof_elevation(host, origin);
    let mut height = clamp(dm.number(c"wallHeight", 48.), 12., 1200.);
    let hw = clamp(dm.number(c"width", 66.), 12., 2400.) * 0.5;
    let eave = clamp(dm.number(c"overhang", 6.), 0., 240.);
    let mut kind = dm.text(c"type");
    if kind.is_empty() {
        kind = c"gable";
    }
    let shed = kind == c"shed";
    let mansard = kind == c"mansard";
    let pitch = clamp(dm.number(c"pitch", 8.), 0.5, 120.);
    let upper = if mansard || kind == c"gambrel" {
        clamp(
            dm.number(c"upperPitch", if mansard { 4. } else { 5. }),
            0.5,
            120.,
        )
    } else {
        pitch
    };
    let inset = clamp(
        dm.number(c"inFromEave", if mansard { 14. } else { 18. }) - eave,
        1.,
        hw - 2.,
    );
    let span = ridge_distance(host, origin, up);
    let mut profile = DormerProfile {
        kind,
        hw,
        eave,
        inset,
        pitch,
        upper,
    };
    let q = profile.fit(settings, main_pitch, span, &mut height)?;
    let (peak, side) = q.split_last()?;
    let pitch = profile.pitch;
    let upper = profile.upper;
    let plate = h + height;
    let base = plate + square_depth(settings, pitch);
    let slope = pitch / 12.;
    let end = (base + peak.y - h) / k;
    let edge = (base - slope * eave - h) / k;
    if end <= hw + 1. {
        if kind == c"hip" {
            kind = c"gable";
        }
        if mansard {
            kind = c"gambrel";
        }
    }
    let mut frame = DormerFrame {
        origin,
        axis: perp(up),
        up,
        hw,
        settings,
        dormer: dm,
        host,
        planes: json::Owned::empty_array(),
    };
    let mut hole = vec![frame.point(-hw, 0.), frame.point(hw, 0.)];
    let hipped = kind == c"hip" || kind == c"mansard";
    let left = v(-hw - eave, -eave);
    let right = v(hw + eave, -eave);
    let gradient = |a: V, b: V| (b.y - a.y) / fmax(1e-6, b.x - a.x);
    if shed {
        let y = (base - h) / (k - slope);
        frame.plane(
            &[left, right, v(hw + eave, y), v(-hw - eave, y)],
            0.,
            base,
            pitch,
            true,
        );
        hole.push(frame.point(hw, y));
        hole.push(frame.point(-hw, y));
    } else {
        if hipped {
            let x = if mansard { -hw + inset } else { 0. };
            let y = if mansard { inset } else { hw };
            let mid = if mansard {
                (base + slope * inset - h) / k
            } else {
                end
            };
            let sides = [left, v(x, y), v(x, mid), v(-hw - eave, edge)];
            let front = [left, right, v(-x, y), v(x, y)];
            frame.plane(&sides, -hw, base, pitch, false);
            frame.plane(&front[..if mansard { 4 } else { 3 }], 0., base, pitch, true);
            if mansard {
                let sides = [v(x, y), v(0., hw), v(0., end), v(x, mid)];
                let front = [v(x, y), v(-x, y), v(0., hw)];
                frame.plane(&sides, x, base + slope * inset, upper, false);
                frame.plane(&front, y, base + slope * inset, upper, true);
            }
        } else {
            for (i, pair) in q.windows(2).enumerate() {
                let (prev, cur) = (pair[0], pair[1]);
                let m = gradient(prev, cur);
                let bx = if i == 0 { fmin(-hw, cur.x) } else { prev.x };
                let rect = [
                    v(prev.x, -eave),
                    v(cur.x, -eave),
                    v(cur.x, (base + cur.y - h) / k),
                    v(prev.x, (base + prev.y - h) / k),
                ];
                frame.plane(&rect, bx, base + prev.y + m * (bx - prev.x), 12. * m, false);
            }
        }
        hole.push(frame.point(hw, (base - h) / k));
        for p in side.iter().filter(|p| p.x > -hw + 1e-5) {
            hole.push(frame.point(-p.x, (base + p.y - h) / k));
        }
        hole.push(frame.point(0., end));
        for p in side.iter().rev().filter(|p| p.x > -hw + 1e-5) {
            hole.push(frame.point(p.x, (base + p.y - h) / k));
        }
        hole.push(frame.point(-hw, (base - h) / k));
    }
    let mut hole = owned_ring(hole);
    if frame.planes.view().count() == 0 || !normalize_ring(hole.edit()) {
        return None;
    }
    let mut front = vec![v(-hw, h - 1.5), v(hw, h - 1.5), v(hw, plate)];
    if !shed && !hipped {
        for pair in q.windows(2) {
            let p = pair[1];
            if p.x > -hw + 1e-5 {
                let m = gradient(pair[0], p);
                front.push(v(-p.x, base + p.y - square_depth(settings, 12. * m)));
            }
        }
        for i in (3..front.len() - 1).rev() {
            let p = front[i];
            front.push(v(-p.x, p.y));
        }
    }
    front.push(v(-hw, plate));
    let mut result = json::Owned::empty_object();
    let mut row = result.edit();
    row.replace(c"planes", frame.planes);
    row.replace(c"hole", hole);
    row.set_number(c"wallHeight", height);
    row.set_number(c"pitch", pitch);
    row.set_number(c"upperPitch", upper);
    row.set_number(c"base", h);
    row.set_number(c"plate", plate);
    row.set_text(c"type", kind);
    row.set_number(c"cheek", height / (k - if shed { slope } else { 0. }));
    row.replace(c"front", owned_ring(front));
    let ww = fmin(dm.number(c"windowWidth", 36.), hw * 2. - 11.);
    let wh = fmin(dm.number(c"windowHeight", 30.), height - 8.);
    if ww >= 8. && wh >= 8. {
        row.set_number(c"windowWidth", ww);
        row.set_number(c"windowHeight", wh);
        row.set_number(c"sill", h + fmax(4., (height - wh) / 2.));
    }
    Some(result)
}

/// # Safety
/// The drawing, dormer and host must be readable for this call. A returned
/// model is a detached tree owned by the caller.
#[no_mangle]
pub unsafe extern "C" fn dormer_model(p: *mut Json, dm: *mut Json, host: *mut Json) -> *mut Json {
    unsafe {
        build_dormer(
            PlanRef::from_raw(p),
            PlanRef::from_raw(dm),
            PlanRef::from_raw(host),
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

fn add_opening(mut plane: PlanEdit<'_>, hole: json::Owned) {
    let row = plane.view();
    if !row.has(c"childCuts") && !row.has(c"cutouts") && row.field(c"holes").count() != 0 {
        if let Some(original) = row.field(c"holes").duplicate() {
            plane.replace(c"cutouts", original);
        }
    }
    plane.set_flag(c"childCuts", true);
    plane.ensure_array(c"holes").append_owned(hole);
}

fn clear_openings(mut drawing: PlanEdit<'_>) {
    for i in (0..drawing.view().field(c"roofPlanes").count()).rev() {
        let plan = drawing.view();
        let plane = plan.field(c"roofPlanes").at(i);
        if plane.has(c"dormerId") {
            drawing.field(c"roofPlanes").remove(i);
            continue;
        }
        let linked = |key| {
            plan.field(key)
                .children()
                .any(|child| child.is(c"planeId", plane.id()))
        };
        if plane.flag(c"childCuts")
            || plane.has(c"cutouts")
            || linked(c"dormers")
            || linked(c"skylights")
        {
            let cuts = plane.field(c"cutouts");
            let saved = if cuts.count() == 0 {
                None
            } else {
                cuts.duplicate()
            };
            let mut target = drawing.reborrow().into_field(c"roofPlanes").into_at(i);
            if let Some(rows) = saved {
                target.replace(c"holes", rows);
            } else {
                target.unset(c"holes");
            }
            target.unset(c"childCuts");
        }
    }
}

// Resolve the current host and finish reading its geometry before adding
// rows. Moving the roof array never invalidates an index into its prefix.
pub(crate) fn refresh_roof_openings(mut drawing: PlanEdit<'_>) -> bool {
    let dormers = drawing.view().field(c"dormers").count();
    let skylights = drawing.view().field(c"skylights").count();
    if dormers > 256 || skylights > 1024 {
        return false;
    }
    clear_openings(drawing.reborrow());
    for (group, key, count) in [
        (c"dormers", c"at", dormers),
        (c"skylights", c"center", skylights),
    ] {
        for i in 0..count {
            let plan = drawing.view();
            let item = plan.field(group).at(i);
            let host = roof_above(
                plan,
                item.text(c"levelId"),
                item.point(key),
                Some(item.text(c"planeId")),
            );
            let Some(index) = plan
                .field(c"roofPlanes")
                .child_index(host.as_ptr().cast_mut())
            else {
                continue;
            };
            let name = host.id().to_owned();
            let hole = if group == c"dormers" {
                let data = build_dormer(plan, item, host);
                drawing.field(group).at(i).set_text(c"planeId", &name);
                let Some(mut model) = data else {
                    continue;
                };
                let mut planes = drawing.field(c"roofPlanes");
                for row in model.edit().field(c"planes").take_rows() {
                    planes.append_owned(row);
                }
                let Some(hole) = model.into_field(c"hole") else {
                    continue;
                };
                hole
            } else {
                let outline = SkyOutline::read(item, host);
                drawing.field(group).at(i).set_text(c"planeId", &name);
                owned_ring(outline.points().iter().copied().map(rounded_point))
            };
            add_opening(drawing.field(c"roofPlanes").at(index), hole);
        }
    }
    true
}

/// # Safety
/// Supply an exclusively editable drawing for this call.
#[no_mangle]
pub unsafe extern "C" fn refresh_children(p: *mut Json) -> bool {
    !p.is_null() && refresh_roof_openings(unsafe { PlanEdit::from_raw(p) })
}

unsafe fn generate_now(style: &CStr) {
    app().clear_selection();
    let result = unsafe {
        rebuild_planes(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
            style,
        )
    };
    if !result.built
        || unsafe { PlanRef::from_raw(plan()) }
            .field(c"roofPlanes")
            .count()
            == 0
    {
        // Discard partial wall overrides and restore any old roof before
        // reporting the footprint problem. Never commit an empty rebuild.
        unsafe {
            travel(app().doc.as_ptr(), 0);
            refresh();
        }
        if result.built {
            notice(wide_ptr!("No roof area found. Close the exterior walls and check which floors and rooms are included in the roof."));
        } else {
            notice(wide_ptr!("Could not trace a roof over this outline. Check wall joins, overlapping floors and roof overhangs. The previous plan was restored."));
        }
        return;
    }
    let drawing = DrawingMark::capture();
    changed(true);
    if result.fallback && drawing.is_some_and(|mark| mark.same_drawing()) {
        notice(wide_ptr!("Some roof sections needed a regular hip roof. Check the wall pitches and gable settings."));
    }
}

struct BuildRoof {
    source: json::Owned,
    units: LengthFormat,
    floor: i32,
    preview: RefCell<Option<Rc<RoofExample>>>,
}

struct RoofExample {
    work: json::Owned,
    stamp: u64,
    valid: bool,
    fallback: bool,
    changed_walls: usize,
}

fn apply_roof_height_rule(mut s: PlanEdit<'_>) {
    if s.view().has(c"_eaveRule") {
        let eaves = s.view().is(c"_eaveRule", c"eaves");
        let walls = s.view().is(c"_eaveRule", c"walls");
        s.set_flag(c"roofSameEaves", eaves);
        s.set_flag(c"roofSameHeight", walls);
        s.unset(c"_eaveRule");
    }
}

impl BuildRoof {
    fn capture(drawing: PlanRef<'_>, floor: i32) -> Option<Self> {
        let mut source = roof_inputs(drawing)?;
        for key in [c"roofPlanes", c"skylights", c"dormers"] {
            if drawing.has(key) {
                source.edit().replace(key, drawing.field(key).duplicate()?);
            }
        }
        Some(Self {
            source,
            units: LengthFormat::of(drawing),
            floor,
            preview: RefCell::default(),
        })
    }

    fn initialize(&self) -> Option<json::Owned> {
        let settings = self.source.view().settings();
        let mut draft = settings.duplicate()?;
        let eaves =
            draft.view().flag(c"roofSameEaves") || !draft.view().option(c"roofSameHeight", true);
        draft
            .edit()
            .set_text(c"style", roof_style(settings.text(c"roofBuildStyle")));
        draft.edit().set_flag(c"_writeWalls", false);
        draft
            .edit()
            .set_text(c"_eaveRule", if eaves { c"eaves" } else { c"walls" });
        Some(draft)
    }

    fn fields(materials: InspectorChoices) -> InspectorFields {
        let mut fields = InspectorFields::default();
        fields.add(
            wide_str!("Roof"),
            c"_build",
            wide_str!("Build roof planes now"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Roof"),
            c"autoRoof",
            wide_str!("Auto rebuild roofs"),
            CHECK_BOX,
        );
        fields.add(wide_str!("Roof"),c"style",wide_str!("Roof style"),CHOICE).options(c"keep=Use wall settings|hip=Hip|gable=Gable|dutch=Dutch gable|shed=Shed|gambrel=Gambrel|mansard=Mansard|saltbox=Saltbox|flat=Flat");
        fields.add(
            wide_str!("Roof"),
            c"_writeWalls",
            wide_str!("Update wall settings"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Roof"),
                c"roofPitch",
                wide_str!("Pitch"),
                ROOF_PITCH,
            )
            .range(6.0, 0.0, 48.0);
        fields.add(
            wide_str!("Roof"),
            c"roofPitchDegrees",
            wide_str!("Pitch in degrees"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Roof"),
                c"eaveOverhang",
                wide_str!("Eave overhang"),
                DISTANCE,
            )
            .range(18.0, 0.0, 1200.0);
        fields
            .add(
                wide_str!("Roof"),
                c"gableOverhang",
                wide_str!("Gable overhang"),
                DISTANCE,
            )
            .range(12.0, 0.0, 1200.0);
        fields.add(
            wide_str!("Roof options"),
            c"roofIgnoreTopFloor",
            wide_str!("Ignore top floor"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Roof options"),
                c"roofMinAlcove",
                wide_str!("Minimum alcove size"),
                DISTANCE,
            )
            .range(24.0, 0.0, 1200.0);
        fields
            .add(
                wide_str!("Roof options"),
                c"_eaveRule",
                wide_str!("Match heights at"),
                CHOICE,
            )
            .options(c"walls=Exterior walls|eaves=Eaves");
        for (key, label) in [
            (c"roofRetainManual", &wide_str!("Retain drawn planes")[..]),
            (c"roofRetainEdited", &wide_str!("Retain edited planes")[..]),
        ] {
            fields
                .add(wide_str!("Roof options"), key, label, CHECK_BOX)
                .initial(1.0);
        }
        fields
            .add(
                wide_str!("Structure"),
                c"roofThickness",
                wide_str!("Assembly thickness"),
                POSITIVE,
            )
            .range(8.75, 0.1, 600.0);
        fields
            .add(
                wide_str!("Structure"),
                c"roofFraming",
                wide_str!("Framing"),
                CHOICE,
            )
            .options(c"rafters=Rafters|trusses=Trusses");
        fields
            .add(
                wide_str!("Structure"),
                c"rafterDepth",
                wide_str!("Rafter depth"),
                POSITIVE,
            )
            .range(7.25, 0.1, 600.0);
        fields
            .add(
                wide_str!("Structure"),
                c"roofRaiseOffPlate",
                wide_str!("Raise off plate"),
                DISTANCE,
            )
            .range(0.0, -120., 1200.0);
        fields
            .add(
                wide_str!("Structure"),
                c"roofHeelHeight",
                wide_str!("Truss heel height"),
                DISTANCE,
            )
            .range(0.0, 0.0, 1200.0);
        fields
            .add(
                wide_str!("Structure"),
                c"roofRaiseLower",
                wide_str!("Raise or lower all"),
                DISTANCE,
            )
            .range(0.0, -1200., 1200.0);
        fields
            .add(
                wide_str!("Structure"),
                c"_verticalDepth",
                wide_str!("Vertical structure depth"),
                READ_FIELD,
            )
            .options(c"");
        fields
            .add(
                wide_str!("Fascia"),
                c"fasciaHeight",
                wide_str!("Fascia height"),
                POSITIVE,
            )
            .range(7.25, 0.1, 120.0);
        fields
            .add(
                wide_str!("Fascia"),
                c"soffit",
                wide_str!("Soffit style"),
                CHOICE,
            )
            .options(c"boxed=Boxed|sloped=Sloped");
        fields
            .add(
                wide_str!("Fascia"),
                c"roofCut",
                wide_str!("Rafter cut"),
                CHOICE,
            )
            .options(c"plumb=Plumb|square=Square");
        fields.add(
            wide_str!("Fascia"),
            c"roofFlushEave",
            wide_str!("Flush eave"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Fascia"),
                c"gutters",
                wide_str!("Gutters"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
            .add(
                wide_str!("Fascia"),
                c"roofGutterStyle",
                wide_str!("Gutter style"),
                CHOICE,
            )
            .options(c"k=K style|half-round=Half round");
        fields
            .add(
                wide_str!("Details"),
                c"roofRidgeCaps",
                wide_str!("Ridge caps"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields.add(
            wide_str!("Details"),
            c"roofRafterTails",
            wide_str!("Exposed rafter tails"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Details"),
                c"roofRafterTailLength",
                wide_str!("Tail length"),
                DISTANCE,
            )
            .range(8.0, 0.0, 120.0);
        fields.add(
            wide_str!("Details"),
            c"roofFrieze",
            wide_str!("Frieze board"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Details"),
                c"roofFriezeHeight",
                wide_str!("Frieze height"),
                POSITIVE,
            )
            .range(7.25, 0.1, 120.0);
        fields.add(
            wide_str!("Details"),
            c"roofShadowBoards",
            wide_str!("Shadow boards"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Details"),
                c"roofShadowBoardHeight",
                wide_str!("Shadow board height"),
                POSITIVE,
            )
            .range(3.5, 0.1, 120.0);
        fields
            .add(
                wide_str!("Details"),
                c"_tailInfo",
                wide_str!("Rafter tails"),
                READ_FIELD,
            )
            .options(c"");
        fields
            .add(
                wide_str!("Materials"),
                c"roofMaterial",
                wide_str!("Roof surface"),
                CHOICE,
            )
            .options(c"roof-shingle-charcoal")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Materials"),
                c"roofLowSlopeMaterial",
                wide_str!("Low-slope surface"),
                CHOICE,
            )
            .options(c"roof-membrane-white")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Materials"),
                c"roofFasciaMaterial",
                wide_str!("Fascia"),
                CHOICE,
            )
            .options(c"trim-white")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Materials"),
                c"roofSoffitMaterial",
                wide_str!("Soffit"),
                CHOICE,
            )
            .options(c"trim-white")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Materials"),
                c"roofGutterMaterial",
                wide_str!("Gutter"),
                CHOICE,
            )
            .options(c"trim-white")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Materials"),
                c"roofCeilingMaterial",
                wide_str!("Ceiling and shafts"),
                CHOICE,
            )
            .options(c"paint-ceiling")
            .shared_items(&materials);
        fields
            .add(
                wide_str!("Supply"),
                c"roofSupply.edgeFlashing",
                wide_str!("Edge flashing"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields.add(
            wide_str!("Supply"),
            c"roofSupply.ridgeVent",
            wide_str!("Ridge ventilation"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Supply"),
                c"roofSupply.dripEdgeEave",
                wide_str!("Eave drip edge"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
            .add(
                wide_str!("Supply"),
                c"roofSupply.dripEdgeGable",
                wide_str!("Gable drip edge"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
            .add(
                wide_str!("Supply"),
                c"roofSupply.valleyFlashing",
                wide_str!("Valley flashing"),
                CHECK_BOX,
            )
            .initial(1.0);
        fields
    }

    fn keep_default_pitch(&self, mut settings: PlanEdit<'_>) {
        if settings.view().is(c"style", c"flat") {
            settings.set_number(
                c"roofPitch",
                self.source.view().settings().number(c"roofPitch", 6.0),
            );
        }
    }

    fn update(&self, ui: InspectorUpdate) {
        let Some(next) = self
            .initialize()
            .and_then(|initial| ui.draft(initial.view()))
        else {
            return;
        };
        let s = next.view();
        let truss = s.is(c"roofFraming", c"trusses");
        let boxed = !s.is(c"soffit", c"sloped");
        for (name, enabled) in [
            (c"_writeWalls", !s.is(c"style", c"keep")),
            (c"roofHeelHeight", truss),
            (c"roofRaiseOffPlate", !truss),
            (c"roofFlushEave", boxed),
            (c"roofGutterStyle", s.option(c"gutters", true)),
            (c"roofRafterTailLength", s.flag(c"roofRafterTails")),
            (c"roofFriezeHeight", s.flag(c"roofFrieze")),
            (c"roofShadowBoardHeight", s.flag(c"roofShadowBoards")),
        ] {
            ui.enable(name, enabled);
        }
        let depth = square_depth(s, s.number(c"roofPitch", 6.0));
        let length = CString::new(self.units.text(depth).as_bytes()).unwrap_or_default();
        ui.readout(c"_verticalDepth", &length);
        ui.readout(
            c"_tailInfo",
            if boxed {
                c"Choose sloped soffits to show exposed rafter tails."
            } else {
                c"Tails extend under the open eaves."
            },
        );
    }

    // Hold the rendered example separately from the cache. A second
    // paint may replace the cache without freeing an in-flight diagram.
    fn example(&self, library: PlanRef<'_>, options: PlanRef<'_>) -> Option<Rc<RoofExample>> {
        let stamp = options.stamp(0);
        if let Some(example) = self
            .preview
            .borrow()
            .as_ref()
            .filter(|example| example.stamp == stamp)
        {
            return Some(example.clone());
        }
        let mut work = self.source.view().duplicate()?;
        let mut draft = options.duplicate()?;
        draft.edit().set_flag(c"_build", true);
        let settings = self.finish(draft);
        work.edit().replace(c"settings", settings.draft);
        let result = rebuild_planes(library, work.edit(), &settings.style);
        let valid = result.built && refresh_roof_openings(work.edit());
        let changed_walls = if settings.style.as_c_str() == c"keep" {
            0
        } else {
            self.wall_changes(work.view()).count()
        };
        let example = Rc::new(RoofExample {
            stamp,
            work,
            fallback: result.fallback,
            valid,
            changed_walls,
        });
        self.preview.replace(Some(example.clone()));
        Some(example)
    }

    fn wall_changes<'a>(
        &'a self,
        preview: PlanRef<'a>,
    ) -> impl Iterator<Item = (usize, PlanRef<'a>, PlanRef<'a>)> {
        self.source
            .view()
            .field(c"walls")
            .children()
            .zip(preview.field(c"walls").children())
            .enumerate()
            .filter_map(|(i, (wall, proposed))| {
                let before = wall.field(c"roof");
                let after = proposed.field(c"roof");
                (!before.same_value(after)).then_some((i + 1, wall, after))
            })
    }

    fn wall_review(&self, preview: PlanRef<'_>) -> Vec<ListChoice> {
        let mut rows = Vec::new();
        let degrees = preview.settings().flag(c"roofPitchDegrees");
        for (index, wall, after) in self.wall_changes(preview) {
            let before = wall.field(c"roof");
            let level = preview
                .field(c"levels")
                .find_id(wall.text(c"levelId"))
                .text(c"name");
            let floor = if level.is_empty() {
                wall.text(c"levelId")
            } else {
                level
            };
            let at = |p: V| format!("({}, {})", self.units.text(p.x), self.units.text(p.y));
            let hint = CString::new(format!(
                "From {} to {}. Apply All updates every listed wall and builds the roof.",
                at(wall.point(c"a")),
                at(wall.point(c"b"))
            ))
            .unwrap_or_default();
            let mut add = |change: String| {
                let title = CString::new(format!(
                    "Wall {index}   /   {:.64}   /   {change}",
                    floor.to_string_lossy()
                ))
                .unwrap_or_default();
                rows.push(ListChoice::new(&title, &hint, index as i32, true));
            };
            let mut listed = false;
            for key in before.children().filter_map(PlanRef::key).chain(
                after
                    .children()
                    .filter_map(PlanRef::key)
                    .filter(|k| !before.has(k)),
            ) {
                let old = before.field(key);
                let new = after.field(key);
                if old.same_value(new) {
                    continue;
                }
                let label = match key.to_bytes() {
                    b"gable" => "Full gable wall",
                    b"shedHigh" => "High shed wall",
                    b"dutch" => "Dutch gable",
                    b"pitch" => "Pitch",
                    b"upperPitch" => "Upper pitch",
                    b"upperStart" => "Upper pitch starts at",
                    b"overhang" => "Overhang",
                    b"extendDown" => "Extend slope downward",
                    b"noFrieze" => "Hide frieze board",
                    b"bayRoof" => "Bay window roof",
                    b"roofReturn" => "Gable return",
                    _ => key.to_str().unwrap_or("Roof option"),
                };
                let value = |v: PlanRef<'_>| match v.kind() {
                    J_BOOL if v.scalar_number() != 0. => "On".to_owned(),
                    J_BOOL => "Off".to_owned(),
                    NUMBER if key == c"pitch" || key == c"upperPitch" => {
                        pitch_summary(degrees, v.scalar_number())
                    }
                    NUMBER => self.units.text(v.scalar_number()).into_owned(),
                    STRING => format!("{:.80}", v.as_text().to_string_lossy()),
                    OBJECT if v.has(c"style") => {
                        format!("{:.80}", v.text(c"style").to_string_lossy())
                    }
                    OBJECT => "Custom".to_owned(),
                    _ => "Default".to_owned(),
                };
                add(format!("{label:.80}    {} -> {}", value(old), value(new)));
                listed = true;
            }
            if !listed {
                add("Reset roof settings to defaults".to_owned());
            }
        }
        rows
    }

    fn finish(&self, mut draft: json::Owned) -> BuildSettings {
        let chosen = roof_style(draft.view().text(c"style")).to_owned();
        let write = draft.view().flag(c"_writeWalls") && chosen.as_c_str() != c"keep";
        let build = draft.view().flag(c"_build")
            || (draft.view().flag(c"autoRoof")
                && (chosen.as_c_str() != c"keep"
                    || roof_style(self.source.view().settings().text(c"roofBuildStyle"))
                        != c"keep"));
        if build {
            draft
                .edit()
                .set_text(c"roofBuildStyle", if write { c"keep" } else { &chosen });
        }
        self.keep_default_pitch(draft.edit());
        draft.edit().unset(c"style");
        draft.edit().unset(c"_build");
        draft.edit().unset(c"_writeWalls");
        apply_roof_height_rule(draft.edit());
        BuildSettings {
            draft,
            style: if write && build {
                chosen
            } else {
                c"keep".to_owned()
            },
            build,
        }
    }
}

struct BuildSettings {
    draft: json::Owned,
    style: CString,
    build: bool,
}

impl BuildSettings {
    fn discards_planes(&self, planes: PlanRef<'_>) -> bool {
        let settings = self.draft.view();
        (self.build || settings.flag(c"autoRoof"))
            && planes
                .children()
                .any(|plane| !plane.flag(c"auto") && !retained(settings, plane))
    }
}

unsafe extern "C" fn roof_field_state(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<BuildRoof>::lookup(token) else {
        return;
    };
    if let Some(ui) = InspectorUpdate::for_edit(h, changes, token) {
        state.update(ui);
    }
}

impl RoofExample {
    fn caption(&self, options: PlanRef<'_>) -> Vec<u16> {
        let build = options.flag(c"_build") || options.flag(c"autoRoof");
        let mut text = if !build {
            "Preview only. Check Build roof planes now to build.".to_owned()
        } else if options.is(c"style", c"keep") {
            "Using existing wall settings.".to_owned()
        } else if self.changed_walls == 0 {
            "Wall settings will stay unchanged.".to_owned()
        } else if self.changed_walls == 1 {
            "Review changes to 1 wall before building.".to_owned()
        } else {
            format!(
                "Review changes to {} walls before building.",
                self.changed_walls
            )
        };
        if self.fallback {
            text.push_str(" Some sections need a hip roof.");
        }
        text.encode_utf16().collect()
    }

    fn summary(&self, floor: i32) -> (PlanRef<'_>, Vec<u16>) {
        let drawing = self.work.view();
        let levels = drawing.field(c"levels");
        let active = levels.at(floor).id();
        let mut level = PlanRef::empty();
        let mut priority = 0;
        let (mut generated, mut kept) = (0usize, 0usize);
        for plane in drawing
            .field(c"roofPlanes")
            .children()
            .filter(|p| !p.has(c"dormerId"))
        {
            if plane.flag(c"auto") {
                generated += 1;
            } else {
                kept += 1;
            }
            let score =
                1 + 2 * i32::from(plane.flag(c"auto")) + i32::from(plane.is(c"levelId", active));
            if score > priority {
                level = levels.find_id(plane.text(c"levelId"));
                if !level.is_null() {
                    priority = score;
                }
            }
        }
        let mut name = [0; 160];
        write_wide(&mut name, level.text(c"name"));
        let mut title = wide_content(&name).to_vec();
        title.extend(format!("\n{generated} automatic, {kept} retained").encode_utf16());
        (level, title)
    }

    fn paint(&self, dc: &mut SavedDc, mut bounds: tagRECT, floor: i32, caption: &[u16]) {
        dc.fill(bounds, ui_colors().field);
        dc.transparent();
        let ink = ui_colors().text;
        bounds.left = bounds.left.saturating_add(6);
        bounds.top = bounds.top.saturating_add(6);
        bounds.bottom = bounds.bottom.saturating_sub(6);
        bounds.right = bounds.right.saturating_sub(6);
        let (level, title) = self.summary(floor);
        if !self.valid || level.is_null() {
            let message: &[u16] = if self.valid {
                wide_str!("Close the exterior walls around a room to build a roof.")
            } else {
                wide_str!("Could not trace the roof. Check exterior wall joins, floor overlaps and overhangs.")
            };
            dc.wrapped_heading(bounds, ink, message);
            return;
        }
        let Some(top) = dc.wrapped_heading(bounds, ink, &title) else {
            return;
        };
        bounds.top = top.saturating_add(4);
        let Some(bottom) = dc.wrapped_footer(bounds, 0, ink, caption) else {
            return;
        };
        bounds.bottom = bottom.saturating_sub(4);
        paint_roof_sample(dc, bounds, self.work.view(), level.id());
    }
}

unsafe extern "C" fn roof_example(
    dc: *mut c_void,
    r: tagRECT,
    options: *mut Json,
    token: *mut c_void,
) {
    let Some(state) = InspectorContext::<BuildRoof>::lookup(token) else {
        return;
    };
    // SAFETY: the inspector lends this options tree for the callback.
    // Finish reading it and the resource bank before any GDI work.
    let (library, options) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(options),
        )
    };
    let Some(sample) = state.example(library, options) else {
        return;
    };
    let caption = sample.caption(options);
    // SAFETY: this is the inspector's drawing DC for this paint.
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        sample.paint(&mut canvas, r, state.floor, &caption);
    }
}

unsafe fn build_options() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    // SAFETY: the UI thread lends its current plan and catalogs only
    // while building private copies. Nothing aliases the dialog target.
    let (drawing, library, catalog) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
        )
    };
    let Some(state) = BuildRoof::capture(drawing, app().level.get()).map(Rc::new) else {
        return;
    };
    let Some(mut draft) = state.initialize() else {
        return;
    };
    let materials = InspectorChoices::new(material_choices(library, catalog, drawing));
    let mut fields = BuildRoof::fields(materials);
    let Some(callback) = InspectorContext::register(state.clone()) else {
        return;
    };
    let options=Inspector{
        context:callback.token(),diagram:Some(roof_example),on_edit:Some(roof_field_state),
        help:wide_ptr!("Build over a closed exterior wall outline. A roof style leaves wall settings unchanged and is reused on rebuilds. Choose Use wall settings to follow individual wall pitches and gables. Check Update wall settings to review and apply the style to the walls before building. Use Roof options to retain drawn or edited planes."),..Default::default()
    };
    // SAFETY: the callback registration and all fields outlive this dialog.
    if !unsafe { fields.edit_using(wide_str!("Build Roof"), &mut draft, options) }
        || !unsafe { mark.current() }
    {
        return;
    }
    if draft.view().flag(c"_writeWalls")
        && !draft.view().is(c"style", c"keep")
        && (draft.view().flag(c"_build") || draft.view().flag(c"autoRoof"))
    {
        // Read the final field values even if the dialog closed before its
        // last repaint. No live wall or setting changes until after review.
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let Some(preview) = state
            .example(library, draft.view())
            .filter(|sample| sample.valid && sample.work.view().field(c"roofPlanes").count() > 0)
        else {
            notice(wide_ptr!("Could not preview a roof. Check the exterior walls and included floors. No settings were changed."));
            return;
        };
        if preview.changed_walls > 0 {
            let review = ChoicePrompt::new(
                wide_str!("Review Wall Changes"),
                state.wall_review(preview.work.view()),
                0,
                wide_str!("Apply All"),
            );
            if unsafe { review.show(app().main.get()) } < 0 || !unsafe { mark.current() } {
                return;
            }
        }
    }
    let result = state.finish(draft);
    if result.discards_planes(state.source.view().field(c"roofPlanes")) {
        let answer =
            unsafe {
                native_prompt(app().main.get(),
            wide_ptr!("Rebuilding will discard the unchecked categories of roof planes. Continue?"),
            wide_ptr!("Build Roof"),4|48|256)
            };
        if answer != 6 || !unsafe { mark.current() } {
            return;
        }
    }
    // SAFETY: reacquire the settings only after all modal callbacks,
    // and release the exclusive borrow before generating or notifying.
    unsafe { PlanEdit::from_raw(plan()) }
        .field(c"settings")
        .merge(result.draft);
    if result.build {
        unsafe { generate_now(&result.style) }
    } else {
        unsafe { changed(true) }
    }
}

// Project the outline onto the eave side of the baseline. Integrate the
// clipped edges in order so concave planes keep their signed area.

fn projected_eaves(plane: PlanRef<'_>) -> (f64, f64) {
    let ring = plane.field(c"outline");
    let origin = plane.point(c"baseA");
    let up = plane.point(c"up");
    let slope = plane.num(c"pitch") / 12.;
    let (mut sum, mut perimeter) = (0., 0.);
    for i in 0..ring.count() {
        let mut a = sub(ring.at(i).xy(), origin);
        let mut b = sub(ring.at((i + 1) % ring.count()).xy(), origin);
        let ra = dot(a, up);
        let rb = dot(b, up);
        perimeter += hypot(dist(a, b), slope * (rb - ra));
        if ra >= 0. && rb >= 0. {
            continue;
        }
        if ra > 0. || rb > 0. {
            let intersection = add(a, mul(sub(b, a), ra / (ra - rb)));
            if ra > 0. {
                a = intersection;
            } else {
                b = intersection;
            }
        }
        sum += cross(a, b);
    }
    (fabs(sum) * 0.5, perimeter)
}

fn plate_elevation(drawing: PlanRef<'_>, plane: PlanRef<'_>) -> Option<f64> {
    let a = plane.point(c"baseA");
    let b = plane.point(c"baseB");
    let span = dist(a, b);
    if span < 1. {
        return None;
    }
    let along = unit(sub(b, a));
    let level = plane.text(c"levelId");
    let mut plate = f64::NEG_INFINITY;
    for wall in drawing
        .field(c"walls")
        .children()
        .filter(|wall| wall.is(c"levelId", level))
    {
        let start = sub(wall.point(c"a"), a);
        let end = sub(wall.point(c"b"), a);
        let run = wall.direction();
        let len = length(run);
        if len < 1.
            || fabs(cross(along, unit(run))) > 0.03
            || fabs(fabs(cross(along, start)) - wall.num(c"thickness") * 0.5) > 1.5
        {
            continue;
        }
        let s0 = dot(start, along);
        let s1 = dot(end, along);
        let (l, r) = (fmin(s0, s1), fmax(s0, s1));
        if r < -1. || l > span + 1. {
            continue;
        }
        let from = len * clamp((fmax(0., l) - s0) / (s1 - s0), 0., 1.);
        let to = len * clamp((fmin(span, r) - s0) / (s1 - s0), 0., 1.);
        plate = fmax(
            plate,
            fmax(wall_height_at(wall, from), wall_height_at(wall, to)),
        );
    }
    let result = drawing.field(c"levels").find_id(level).num(c"elevation") + plate;
    result.is_finite().then_some(result)
}

#[derive(Default)]
struct RoofReadings {
    angle: CString,
    perimeter: CString,
    area: CString,
    surface: CString,
    eaves: CString,
    eave_surface: CString,
}

/// Area measured along the slope, including the eaves.
pub(crate) fn roof_surface_area(plane: PlanRef<'_>) -> f64 {
    plane_footprint_area(plane) * hypot(1., plane.num(c"pitch") / 12.)
}

impl RoofReadings {
    fn of(plane: PlanRef<'_>, units: LengthFormat, metric: bool) -> Self {
        let pitch = plane.num(c"pitch");
        let sec = hypot(1., pitch / 12.);
        let (over, perimeter) = projected_eaves(plane);
        let area = |value| CString::new(area_text(value, metric).as_bytes()).unwrap_or_default();
        let angle = atan(pitch / 12.) * 180. / std::f64::consts::PI;
        Self {
            angle: CString::new(format!("{angle:.2} degrees")).unwrap_or_default(),
            perimeter: CString::new(units.text(perimeter).as_bytes()).unwrap_or_default(),
            area: area(fabs(ring_signed_area(plane.field(c"outline")))),
            surface: area(roof_surface_area(plane)),
            eaves: area(over),
            eave_surface: area(over * sec),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Height(RoofReference),
    Raise,
    Thickness,
    SquareThickness,
}

const ROOF_DIMENSIONS: [(&CStr, Dimension); 8] = [
    (c"pitch", Dimension::Height(RoofReference::Pitch)),
    (c"baseHeight", Dimension::Height(RoofReference::Base)),
    (c"ridge", Dimension::Height(RoofReference::Ridge)),
    (c"fascia", Dimension::Height(RoofReference::Fascia)),
    (c"overhang", Dimension::Height(RoofReference::Overhang)),
    (c"raise", Dimension::Raise),
    (c"thickness", Dimension::Thickness),
    (c"_squareThickness", Dimension::SquareThickness),
];

#[derive(Clone, Copy)]
struct RoofChange {
    dimension: Dimension,
    lock: RoofReference,
    value: f64,
}

impl RoofChange {
    fn new(dimension: Dimension, value: f64, lock: &CStr) -> Self {
        let lock = match RoofReference::read(lock) {
            RoofReference::Overhang => RoofReference::Base,
            other => other,
        };
        Self {
            dimension,
            value,
            lock,
        }
    }

    fn apply(self, mut plane: PlanEdit<'_>) -> bool {
        match self.dimension {
            Dimension::Raise => {
                let base = plane.view().num(c"baseHeight");
                plane.set_number(c"baseHeight", base + self.value);
            }
            Dimension::SquareThickness => {
                let sec = hypot(1., plane.view().num(c"pitch") / 12.);
                plane.set_number(c"thickness", self.value * sec);
            }
            Dimension::Thickness => plane.set_number(c"thickness", self.value),
            Dimension::Height(reference) => {
                if !change_height(plane.reborrow(), reference, self.value, self.lock) {
                    return false;
                }
            }
        }
        let base = plane.view().num(c"baseHeight");
        let thickness = plane.view().num(c"thickness");
        base.is_finite() && fabs(base) <= 1_000_000. && thickness > 0. && thickness <= 12000.
    }
}

#[derive(Default)]
struct RoofSteps(Vec<RoofChange>);
impl RoofSteps {
    // Consecutive changes to the same input describe the latest value.
    // The raise field is relative, so its deltas must be added instead.
    fn record(&mut self, batch: &[RoofChange]) -> bool {
        if self.0.len().saturating_add(batch.len()) > 512 {
            return false;
        }
        for &change in batch {
            if let Some(last) = self
                .0
                .last_mut()
                .filter(|last| last.dimension == change.dimension && last.lock == change.lock)
            {
                if change.dimension == Dimension::Raise {
                    last.value += change.value;
                } else {
                    last.value = change.value;
                }
            } else {
                self.0.push(change);
            }
        }
        true
    }

    fn replay(&self, mut plane: PlanEdit<'_>) -> bool {
        self.0.iter().all(|change| change.apply(plane.reborrow()))
    }
}

struct RoofEdit {
    plane: json::Owned,
    values: json::Owned,
    steps: Option<RoofSteps>,
    dirty: bool,
    raise: f64,
    sloped: bool,
    units: LengthFormat,
    metric: bool,
}

struct SlopeUpdate {
    refresh: Vec<&'static CStr>,
    readings: RoofReadings,
}

impl SlopeUpdate {
    fn publish(&self, ui: &InspectorUpdate) {
        for name in &self.refresh {
            ui.refresh(name);
        }
        let values = &self.readings;
        for (key, text) in [
            (c"_angle", &values.angle),
            (c"_perimeter", &values.perimeter),
            (c"_area", &values.area),
            (c"_surface", &values.surface),
            (c"_eaves", &values.eaves),
            (c"_eaveSurface", &values.eave_surface),
        ] {
            ui.readout(key, text);
        }
    }
}

impl RoofEdit {
    fn new(lookup: SurfaceLookup<'_>, plane: PlanRef<'_>, all: bool, lock: &CStr) -> Option<Self> {
        let mut values = plane.duplicate()?;
        let settings = lookup.plan.settings();
        values
            .edit()
            .set_text(c"lock", if lock.is_empty() { c"baseline" } else { lock });
        let paint = lookup.override_for(plane, c"surface");
        if !paint.is_empty() || plane.text(c"material").is_empty() {
            let choice = if !paint.is_empty() {
                paint
            } else {
                roof_cover(settings, plane.num(c"pitch"))
            };
            values.edit().set_text(c"material", choice);
        }
        if !plane.has(c"framing") {
            let framing = if settings.is(c"roofFraming", c"trusses") {
                c"trusses"
            } else {
                c"rafters"
            };
            values.edit().set_text(c"framing", framing);
        }
        let mut edit = Self {
            plane: plane.duplicate()?,
            values,
            steps: all.then(RoofSteps::default),
            dirty: false,
            raise: 0.,
            sloped: settings.is(c"soffit", c"sloped"),
            units: LengthFormat::of(lookup.plan),
            metric: plan_units(lookup.plan) >= MM,
        };
        edit.set_dimensions(None);
        Some(edit)
    }

    fn set_dimensions(&mut self, mut changes: Option<PlanEdit<'_>>) -> Vec<&'static CStr> {
        let plane = self.plane.view();
        let (lo, hi) = plane_runs(plane);
        let base = plane.num(c"baseHeight");
        let pitch = plane.num(c"pitch");
        let thickness = plane.num(c"thickness");
        let mut refresh = Vec::new();
        let mut values = self.values.edit();
        for (key, dimension) in ROOF_DIMENSIONS {
            let amount = match dimension {
                Dimension::Height(reference) => match reference {
                    RoofReference::Pitch => pitch,
                    RoofReference::Base => base,
                    RoofReference::Ridge => base + hi * pitch / 12.,
                    RoofReference::Fascia => base + lo * pitch / 12.,
                    RoofReference::Overhang => fmax(0., -lo),
                },
                Dimension::Raise => self.raise,
                Dimension::Thickness => thickness,
                Dimension::SquareThickness => thickness / hypot(1., pitch / 12.),
            };
            if let Some(edits) = &mut changes {
                let shown = edits.view().number(key, values.view().num(key));
                edits.unset(key);
                if fabs(shown - amount) > 1e-7 {
                    refresh.push(key);
                }
            }
            values.set_number(key, amount);
        }
        refresh
    }

    fn enable_flush(&self, changes: PlanRef<'_>) -> bool {
        let soffit = if changes.has(c"options.soffit") {
            changes.text(c"options.soffit")
        } else {
            self.values.view().property(c"options.soffit").as_text()
        };
        if soffit.is_empty() {
            !self.sloped
        } else {
            soffit != c"sloped"
        }
    }

    // Try all dimensions on a private plane. Until they succeed, neither
    // the displayed defaults nor the replay list may advance.
    fn update(&mut self, mut edits: PlanEdit<'_>) -> Result<Option<SlopeUpdate>, &'static [u16]> {
        let changes = edits.view();
        let values = self.values.view();
        let lock = if changes.has(c"lock") {
            changes.text(c"lock")
        } else {
            values.text(c"lock")
        };
        let mut raise = self.raise;
        let mut batch = Vec::new();
        for (key, dimension) in ROOF_DIMENSIONS {
            let mut amount = changes.num(key);
            if !changes.has(key) || fabs(values.num(key) - amount) < 1e-7 {
                continue;
            }
            if dimension == Dimension::Raise {
                raise = amount;
                amount -= self.raise;
            }
            batch.push(RoofChange::new(dimension, amount, lock));
        }
        if batch.is_empty() {
            return Ok(None);
        }
        let Some(mut work) = self.plane.view().duplicate() else {
            return Ok(None);
        };
        if !batch.iter().all(|change| change.apply(work.edit())) {
            return Err(wide_str!("These heights would turn the roof over or exceed its limits. Check the fixed height and pitch."));
        }
        if self
            .steps
            .as_mut()
            .is_some_and(|steps| !steps.record(&batch))
        {
            return Err(wide_str!(
                "Apply this set of roof changes before making more edits."
            ));
        }
        self.plane = work;
        self.dirty = true;
        self.raise = raise;
        let refresh = self.set_dimensions(Some(edits.reborrow()));
        let mut geometry = json::Owned::empty_object();
        for key in [c"baseHeight", c"pitch", c"thickness", c"outline"] {
            if let Some(value) = self.plane.view().field(key).duplicate() {
                geometry.edit().replace(key, value);
            }
        }
        edits.replace(c"_roofGeometry", geometry);
        let readings = RoofReadings::of(self.plane.view(), self.units, self.metric);
        Ok(Some(SlopeUpdate { refresh, readings }))
    }

    fn apply_geometry(
        &self,
        mut plane: PlanEdit<'_>,
        changes: PlanRef<'_>,
        lock: &CStr,
        shared: bool,
    ) -> bool {
        if let Some(steps) = &self.steps {
            return steps.replay(plane);
        }
        if self.dirty {
            plane.merge_from(changes.field(c"_roofGeometry"));
        } else if shared {
            for (key, dimension) in ROOF_DIMENSIONS {
                if changes.has(key)
                    && !RoofChange::new(dimension, changes.num(key), lock).apply(plane.reborrow())
                {
                    return false;
                }
            }
        }
        true
    }

    fn fields(
        &self,
        drawing: PlanRef<'_>,
        plane: PlanRef<'_>,
        materials: json::Owned,
        shared: bool,
    ) -> InspectorFields {
        let s = drawing.settings();
        let readings = if shared {
            RoofReadings::default()
        } else {
            RoofReadings::of(plane, self.units, self.metric)
        };
        let plate =
            if let Some(height) = (!shared).then(|| plate_elevation(drawing, plane)).flatten() {
                CString::new(self.units.text(height).as_bytes()).unwrap_or_default()
            } else {
                c"N/A".to_owned()
            };
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("General"),
                c"lock",
                wide_str!("Hold fixed"),
                CHOICE,
            )
            .options(c"baseline=Baseline|ridge=Ridge|fascia=Fascia|pitch=Pitch");
        fields
            .add(
                wide_str!("General"),
                c"pitch",
                wide_str!("Pitch"),
                ROOF_PITCH,
            )
            .range(6.0, 0.0, 120.0);
        fields
            .add(
                wide_str!("General"),
                c"baseHeight",
                wide_str!("Baseline height"),
                DISTANCE,
            )
            .range(0.0, -1000000.0, 1000000.0);
        fields
            .add(
                wide_str!("General"),
                c"ridge",
                wide_str!("Ridge height"),
                DISTANCE,
            )
            .range(0.0, -1000000.0, 1000000.0);
        fields
            .add(
                wide_str!("General"),
                c"fascia",
                wide_str!("Fascia height"),
                DISTANCE,
            )
            .range(0.0, -1000000.0, 1000000.0);
        fields
            .add(
                wide_str!("General"),
                c"overhang",
                wide_str!("Overhang from baseline"),
                DISTANCE,
            )
            .range(0.0, 0.0, 1200.0);
        fields
            .add(
                wide_str!("General"),
                c"raise",
                wide_str!("Raise or lower"),
                DISTANCE,
            )
            .range(0.0, -12000., 12000.0);
        fields
            .add(
                wide_str!("General"),
                c"roofPitchDegrees",
                wide_str!("Pitch in degrees"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.flag(c"roofPitchDegrees"))));
        fields
            .add(
                wide_str!("General"),
                c"_angle",
                wide_str!("Angle"),
                READ_FIELD,
            )
            .options(&readings.angle);
        fields
            .add(
                wide_str!("Structure"),
                c"thickness",
                wide_str!("Vertical structure depth"),
                POSITIVE,
            )
            .range(8.75, 0.1, 1200.0);
        fields
            .add(
                wide_str!("Structure"),
                c"rafterDepth",
                wide_str!("Rafter or top chord depth"),
                POSITIVE,
            )
            .range(s.number(c"rafterDepth", 7.25), 0.1, 1200.0);
        fields
            .add(
                wide_str!("Structure"),
                c"framing",
                wide_str!("Framing"),
                CHOICE,
            )
            .options(c"rafters=Rafters|trusses=Trusses");
        fields
            .add(
                wide_str!("Structure"),
                c"material",
                wide_str!("Roof material"),
                CHOICE,
            )
            .items(materials);
        fields
            .add(
                wide_str!("Structure"),
                c"_retainRoof",
                wide_str!("Retain roof framing"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(retained_frame(
                drawing, FRAME_ROOF, plane,
            ))));
        fields
            .add(
                wide_str!("Structure"),
                c"_squareThickness",
                wide_str!("Structure thickness"),
                POSITIVE,
            )
            .range(8.75, 0.5, 48.0);
        fields
            .add(
                wide_str!("Structure"),
                c"_plate",
                wide_str!("Top of plate"),
                READ_FIELD,
            )
            .options(&plate);
        if self.steps.is_none() && !plane.flag(c"auto") && !plane.flag(c"edited") {
            fields
                .add(
                    wide_str!("Structure"),
                    c"_kind",
                    wide_str!("Kind"),
                    READ_FIELD,
                )
                .options(c"Manual roof plane");
        } else {
            fields
                .add(
                    wide_str!("Structure"),
                    c"_edited",
                    wide_str!("Mark as edited"),
                    CHECK_BOX,
                )
                .initial(f64::from(u8::from(plane.flag(c"edited"))));
        }
        fields
            .add(
                wide_str!("Details"),
                c"options.soffit",
                wide_str!("Soffit style"),
                CHOICE,
            )
            .initial(f64::from(u8::from(s.is(c"soffit", c"sloped"))))
            .options(c"boxed=Boxed|sloped=Sloped");
        fields
            .add(
                wide_str!("Details"),
                c"options.cut",
                wide_str!("Rafter cut"),
                CHOICE,
            )
            .initial(f64::from(u8::from(s.is(c"roofCut", c"square"))))
            .options(c"plumb=Plumb|square=Square");
        fields
            .add(
                wide_str!("Details"),
                c"options.flushEave",
                wide_str!("Flush eave"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.flag(c"roofFlushEave"))));
        fields
            .add(
                wide_str!("Details"),
                c"options.gutters",
                wide_str!("Gutters"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.option(c"gutters", true))));
        fields
            .add(
                wide_str!("Details"),
                c"options.frieze",
                wide_str!("Frieze"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.flag(c"roofFrieze"))));
        fields
            .add(
                wide_str!("Details"),
                c"options.shadowBoards",
                wide_str!("Shadow boards"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.flag(c"roofShadowBoards"))));
        fields
            .add(
                wide_str!("Details"),
                c"options.rafterTails",
                wide_str!("Rafter tails"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.flag(c"roofRafterTails"))));
        fields
            .add(
                wide_str!("Details"),
                c"options.ridgeCaps",
                wide_str!("Ridge caps"),
                CHECK_BOX,
            )
            .initial(f64::from(u8::from(s.option(c"roofRidgeCaps", true))));
        fields.add(
            wide_str!("Details"),
            c"reset",
            wide_str!("Use Build Roof defaults"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Measurements"),
                c"_perimeter",
                wide_str!("Perimeter"),
                READ_FIELD,
            )
            .options(&readings.perimeter);
        fields
            .add(
                wide_str!("Measurements"),
                c"_area",
                wide_str!("Projected area"),
                READ_FIELD,
            )
            .options(&readings.area);
        fields
            .add(
                wide_str!("Measurements"),
                c"_surface",
                wide_str!("Roof surface area"),
                READ_FIELD,
            )
            .options(&readings.surface);
        fields
            .add(
                wide_str!("Measurements"),
                c"_eaves",
                wide_str!("Projected overhang area"),
                READ_FIELD,
            )
            .options(&readings.eaves);
        fields
            .add(
                wide_str!("Measurements"),
                c"_eaveSurface",
                wide_str!("Overhang area"),
                READ_FIELD,
            )
            .options(&readings.eave_surface);

        fields
    }
}

unsafe extern "C" fn roof_changed(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(edit) = InspectorContext::<RefCell<RoofEdit>>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let Some((flush, result)) = ui.edit(|edits| {
        let mut state = edit.borrow_mut();
        (state.enable_flush(edits.view()), state.update(edits))
    }) else {
        return;
    };
    // Sending an enable or refresh message can enter another handler.
    // No borrow of inspector changes or the plane survives this point.
    ui.validation(result.as_ref().err().copied());
    ui.enable(c"options.flushEave", flush);
    if let Ok(Some(update)) = result {
        update.publish(&ui);
    }
}

fn apply_roof_options(settings: PlanRef<'_>, mut plane: PlanEdit<'_>, changes: PlanRef<'_>) {
    let options = changes.field(c"options");
    if changes.flag(c"reset") {
        plane.unset(c"options");
    } else if !options.is_null() {
        let mut result = plane.ensure_object(c"options");
        for (name, key, fallback) in [
            (c"soffit", c"soffit", c"boxed"),
            (c"cut", c"roofCut", c"plumb"),
        ] {
            let value = options.field(name);
            if value.is_null() {
                continue;
            }
            let standard = settings.text(key);
            let base = if standard.is_empty() {
                fallback
            } else {
                standard
            };
            if value.as_text() == base {
                result.unset(name);
            } else if let Some(item) = value.duplicate() {
                result.replace(name, item);
            }
        }
        for (name, key, default) in [
            (c"flushEave", c"roofFlushEave", false),
            (c"gutters", c"gutters", true),
            (c"frieze", c"roofFrieze", false),
            (c"shadowBoards", c"roofShadowBoards", false),
            (c"rafterTails", c"roofRafterTails", false),
            (c"ridgeCaps", c"roofRidgeCaps", true),
        ] {
            if !options.has(name) {
                continue;
            }
            if options.flag(name) == settings.option(key, default) {
                result.unset(name);
            } else if let Some(item) = options.field(name).duplicate() {
                result.replace(name, item);
            }
        }
        if result.view().count() == 0 {
            plane.unset(c"options");
        }
    }
    if changes.has(c"framing") {
        plane.set_text(c"framing", changes.text(c"framing"));
    }
    if changes.has(c"rafterDepth") {
        plane.set_number(c"rafterDepth", changes.num(c"rafterDepth"));
    }
}

impl RoofEdit {
    // The drawing is exclusively borrowed until all affected planes have
    // been applied. Only the framing generator needs a live editor context.
    unsafe fn apply(
        &self,
        mut drawing: PlanEdit<'_>,
        library: PlanRef<'_>,
        index: i32,
        changes: PlanRef<'_>,
        shared: bool,
    ) -> bool {
        let lock = if changes.has(c"lock") {
            changes.text(c"lock")
        } else {
            self.values.view().text(c"lock")
        };
        if changes.has(c"roofPitchDegrees") {
            drawing
                .field(c"settings")
                .set_flag(c"roofPitchDegrees", changes.flag(c"roofPitchDegrees"));
        }
        let all = self.steps.is_some();
        for i in 0..drawing.view().field(c"roofPlanes").count() {
            let row = drawing.view().field(c"roofPlanes").at(i);
            if (!all && i != index)
                || row.has(c"dormerId")
                || (all && group_locked(library, drawing.view(), c"roofPlanes", row))
            {
                continue;
            }
            let original = row.stamp(0);
            {
                let (mut planes, settings) = drawing.field_with(c"roofPlanes", c"settings");
                let mut plane = planes.at(i);
                if !self.apply_geometry(plane.reborrow(), changes, lock, shared) {
                    return false;
                }
                apply_roof_options(settings, plane, changes);
            }
            if changes.has(c"material") {
                let row = drawing.view().field(c"roofPlanes").at(i);
                if let Some(key) = paint_key(row.id(), c"surface") {
                    let name = changes.text(c"material");
                    let value = if row.is(c"material", name) { c"" } else { name };
                    set_surface(drawing.reborrow(), &key, Some(value));
                }
            }
            if changes.has(c"_retainRoof") {
                let row = drawing.view().field(c"roofPlanes").at(i);
                let retain = changes.flag(c"_retainRoof");
                if retained_frame(drawing.view(), FRAME_ROOF, row) != retain {
                    let owner = row.as_ptr();
                    // SAFETY: this is a live assembly in the current drawing.
                    if !unsafe { retain_assembly(&mut drawing, FRAME_ROOF, owner, retain) } {
                        return false;
                    }
                }
            }
            let mut plane = drawing.field(c"roofPlanes").into_at(i);
            let mut disable_auto =
                plane.view().stamp(0) != original && mark_edited_plane(plane.reborrow());
            if changes.has(c"_edited")
                && (plane.view().flag(c"auto") || plane.view().flag(c"edited"))
            {
                if changes.flag(c"_edited") {
                    disable_auto |= mark_edited_plane(plane.reborrow());
                } else {
                    plane.set_flag(c"auto", true);
                    plane.unset(c"edited");
                }
            }
            if disable_auto {
                drawing.field(c"settings").set_flag(c"autoRoof", false);
            }
        }
        true
    }
}

/// # Safety
/// Run in the active editor. The index belongs to its roof plane list.
unsafe fn plane_property(index: i32, all: bool) -> bool {
    let shared = visiting_specs();
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let drawing = lookup.plan;
    let plane = drawing.field(c"roofPlanes").at(index);
    let Some(row) = (unsafe { RoofTarget::capture(drawing, c"roofPlanes", plane) }) else {
        return false;
    };
    let preset = app().roof_preset.get();
    let Some(mut state) = RoofEdit::new(lookup, plane, all, fixed_cstr(&preset.lock)) else {
        return false;
    };
    let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
    let materials = material_choices(lookup.library, catalog, drawing);
    let mut fields = state.fields(drawing, plane, materials, shared);
    let defaults = state.values.as_mut_ptr();
    let state = Rc::new(RefCell::new(state));
    let Some(callback) = InspectorContext::register(state.clone()) else {
        return false;
    };
    let title: &[u16] = if all {
        wide_str!("Edit All Roof Planes")
    } else {
        wide_str!("Roof Plane Specification")
    };
    let mut draft = json::Owned::empty_object();
    let options = Inspector {
        defaults,
        context: callback.token(),
        on_edit: Some(roof_changed),
        ..Default::default()
    };
    // SAFETY: the state owns the defaults root for the entire dialog.
    // It is only updated between control reads, never during dispatch.
    if !unsafe { fields.edit_using(title, &mut draft, options) } {
        return false;
    }
    if preset.lock != app().roof_preset.get().lock {
        return false;
    }
    let Some(index) = (unsafe { row.locate() }) else {
        return false;
    };
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    // SAFETY: the editor's plan and resource bank have been reacquired.
    // No controller or drawing borrow extends into the history notification.
    let ok = unsafe {
        state
            .borrow()
            .apply(drawing, library, index, draft.view(), shared)
    };
    if ok && !shared && draft.view().has(c"lock") {
        let mut preset = app().roof_preset.get();
        preset.lock = fixed_text(draft.view().text(c"lock"));
        app().roof_preset.set(preset);
    }
    unsafe { publish_edit(ok) };
    true
}

// Adjacent roof planes, dormers and gable lines can all be selected
// while a dialog is open. Only retain the row identity across the window.
struct RoofTarget {
    row: DrawingRow,
    mark: Option<PropertyMark>,
}

impl RoofTarget {
    /// # Safety
    /// Capture the current editor selection while all its roots are live.
    unsafe fn capture(
        drawing: PlanRef<'_>,
        group: &'static CStr,
        item: PlanRef<'_>,
    ) -> Option<Self> {
        let row = DrawingRow::capture(drawing, group, item.as_ptr().cast_mut())?;
        // Shared property visits have no modal interaction.
        let mark = if visiting_specs() {
            None
        } else {
            Some(unsafe { PropertyMark::capture() }?)
        };
        Some(Self { row, mark })
    }

    /// # Safety
    /// Reacquire the active editor after the dialog, before editing.
    unsafe fn locate(self) -> Option<i32> {
        if self.mark.is_some_and(|mark| !unsafe { mark.current() }) {
            return None;
        }
        self.row.locate(unsafe { PlanRef::from_raw(plan()) })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpeningKind {
    Dormer,
    Skylight,
}

const OPENING_SURFACES: [(&CStr, &CStr); 3] = [
    (c"_walls", c"walls"),
    (c"_frame", c"frame"),
    (c"_glass", c"glass"),
];

impl OpeningKind {
    fn group(self) -> &'static CStr {
        match self {
            Self::Dormer => c"dormers",
            Self::Skylight => c"skylights",
        }
    }

    fn apply(
        self,
        mut drawing: PlanEdit<'_>,
        library: PlanRef<'_>,
        index: i32,
        mut changes: json::Owned,
        shared: bool,
    ) -> bool {
        let mut ok = true;
        for (field, slot) in OPENING_SURFACES {
            if !changes.view().has(field) {
                continue;
            }
            let item = drawing.view().field(self.group()).at(index);
            let name = changes.view().text(field);
            let lookup = SurfaceLookup {
                library,
                loaded: library,
                plan: drawing.view(),
            };
            let clear = self == Self::Skylight && name == lookup.default_for(item, slot);
            let key = paint_key(item.id(), slot);
            ok &= key.is_some_and(|key| {
                set_surface(
                    drawing.reborrow(),
                    &key,
                    if clear { None } else { Some(name) },
                )
            });
            changes.edit().unset(field);
        }
        let mut item = drawing.field(self.group()).into_at(index);
        let initial = default_dormer_pitch(item.view());
        let pitch = item.view().number(c"pitch", initial);
        item.merge(changes);
        if self == Self::Dormer && shared {
            adjust_dormer_pitch(item.reborrow(), initial, pitch);
        }
        if self == Self::Skylight && item.view().is(c"shape", c"circle") {
            let width = item.view().num(c"width");
            item.set_number(c"length", width);
        }
        ok
    }
}

fn pitch_summary(degrees: bool, pitch: f64) -> String {
    if degrees {
        let angle = atan(pitch / 12.) * 180. / std::f64::consts::PI;
        format!("{angle:.2} degrees")
    } else {
        format!("{} in 12", significant_text(pitch, 5))
    }
}

struct RoofOpening {
    kind: OpeningKind,
    item: json::Owned,
    defaults: json::Owned,
    host: Option<json::Owned>,
    settings: Option<json::Owned>,
    units: LengthFormat,
    degrees: bool,
    last_pitch: f64,
}

impl RoofOpening {
    fn new(
        lookup: SurfaceLookup<'_>,
        kind: OpeningKind,
        item: PlanRef<'_>,
        shared: bool,
    ) -> Option<Self> {
        let drawing = lookup.plan;
        let dormer = kind == OpeningKind::Dormer;
        let mut defaults = item.duplicate()?;
        for (field, slot) in OPENING_SURFACES {
            if (slot == c"walls") != dormer {
                continue;
            }
            let paint = lookup.override_for(item, slot);
            let value = if paint.is_empty() && !dormer {
                lookup.default_for(item, slot)
            } else {
                paint
            };
            defaults.edit().set_text(field, value);
        }
        let host = if shared {
            None
        } else {
            let pos = item.point(if dormer { c"at" } else { c"center" });
            roof_above(
                drawing,
                item.text(c"levelId"),
                pos,
                Some(item.text(c"planeId")),
            )
            .duplicate()
        };
        let settings = if dormer && !shared {
            drawing.settings().duplicate()
        } else {
            None
        };
        Some(Self {
            kind,
            item: item.duplicate()?,
            defaults,
            host,
            settings,
            units: LengthFormat::of(drawing),
            degrees: drawing.settings().flag(c"roofPitchDegrees"),
            last_pitch: default_dormer_pitch(item),
        })
    }

    fn fields(&self, mut list: json::Owned, shared: bool) -> InspectorFields {
        let dormer = self.kind == OpeningKind::Dormer;
        if dormer {
            list.edit()
                .append_owned(named_choice(c"", c"Match exterior walls"));
        }
        let materials = InspectorChoices::new(list);
        let roof_text = if shared {
            CString::default()
        } else if let Some(host) = &self.host {
            CString::new(pitch_summary(self.degrees, host.view().num(c"pitch"))).unwrap_or_default()
        } else {
            c"Move onto a roof plane.".to_owned()
        };
        let mut fields = InspectorFields::default();
        if dormer {
            let mansard = self.item.view().is(c"type", c"mansard");
            fields
                .add(
                    wide_str!("Dormer"),
                    c"type",
                    wide_str!("Roof style"),
                    CHOICE,
                )
                .options(
                    c"gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel",
                );
            fields
                .add(wide_str!("Dormer"), c"width", wide_str!("Width"), POSITIVE)
                .range(66.0, 12.0, 2400.0);
            fields
                .add(
                    wide_str!("Dormer"),
                    c"wallHeight",
                    wide_str!("Wall height"),
                    POSITIVE,
                )
                .range(48.0, 12.0, 1200.0);
            fields
                .add(
                    wide_str!("Dormer"),
                    c"pitch",
                    wide_str!("Pitch"),
                    ROOF_PITCH,
                )
                .range(self.last_pitch, 0.5, 120.0);
            fields
                .add(
                    wide_str!("Dormer"),
                    c"overhang",
                    wide_str!("Overhang"),
                    DISTANCE,
                )
                .range(6.0, 0.0, 240.0);
            fields.add(
                wide_str!("Dormer"),
                c"floating",
                wide_str!("Floating dormer"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Dormer"),
                    c"_roof",
                    wide_str!("Roof pitch"),
                    READ_FIELD,
                )
                .options(&roof_text);
            fields
                .add(wide_str!("Dormer"), c"_fit", wide_str!("Fit"), READ_FIELD)
                .options(c"");
            fields
                .add(
                    wide_str!("Dormer"),
                    c"_walls",
                    wide_str!("Wall material"),
                    CHOICE,
                )
                .shared_items(&materials);
            fields
                .add(
                    wide_str!("Upper pitch"),
                    c"upperPitch",
                    wide_str!("Pitch"),
                    ROOF_PITCH,
                )
                .range(if mansard { 4. } else { 5. }, 0.5, 120.0);
            fields
                .add(
                    wide_str!("Upper pitch"),
                    c"inFromEave",
                    wide_str!("In from eave"),
                    POSITIVE,
                )
                .range(if mansard { 14. } else { 18. }, 1.0, 1200.0);
            fields
                .add(
                    wide_str!("Window"),
                    c"windowWidth",
                    wide_str!("Width"),
                    DISTANCE,
                )
                .range(36.0, 0.0, 1200.0);
            fields
                .add(
                    wide_str!("Window"),
                    c"windowHeight",
                    wide_str!("Height"),
                    DISTANCE,
                )
                .range(30.0, 0.0, 1200.0);
        } else {
            fields
                .add(wide_str!("Skylight"), c"shape", wide_str!("Shape"), CHOICE)
                .options(c"rect=Rectangular|circle=Circular|oval=Oval");
            fields
                .add(
                    wide_str!("Skylight"),
                    c"width",
                    wide_str!("Width or diameter"),
                    POSITIVE,
                )
                .range(24.0, 1.0, 2400.0);
            fields
                .add(
                    wide_str!("Skylight"),
                    c"length",
                    wide_str!("Length up slope"),
                    POSITIVE,
                )
                .range(24.0, 1.0, 2400.0);
            fields
                .add(
                    wide_str!("Skylight"),
                    c"curb",
                    wide_str!("Curb height"),
                    DISTANCE,
                )
                .range(5.0, 0.0, 1200.0);
            fields.add(
                wide_str!("Skylight"),
                c"shaft",
                wide_str!("Create shaft to room below"),
                CHECK_BOX,
            );
            fields.add(
                wide_str!("Skylight"),
                c"hole",
                wide_str!("Roof hole only"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Skylight"),
                    c"_roof",
                    wide_str!("Roof pitch"),
                    READ_FIELD,
                )
                .options(&roof_text);
            fields
                .add(
                    wide_str!("Materials"),
                    c"_frame",
                    wide_str!("Frame"),
                    CHOICE,
                )
                .shared_items(&materials);
            fields
                .add(
                    wide_str!("Materials"),
                    c"_glass",
                    wide_str!("Glass"),
                    CHOICE,
                )
                .shared_items(&materials);
        }
        fields
    }

    fn fit(&self, draft: PlanRef<'_>) -> CString {
        let Some(roof) = &self.host else {
            return c"Move the dormer onto a roof plane.".to_owned();
        };
        let pitch = roof.view().num(c"pitch");
        if pitch < 2. {
            return c"This roof is too flat for a dormer.".to_owned();
        }
        if draft.is(c"type", c"shed") && draft.num(c"pitch") >= pitch - 1. {
            return c"A shed dormer needs a lower pitch than its roof.".to_owned();
        }
        let settings = self
            .settings
            .as_ref()
            .map_or_else(PlanRef::empty, json::Owned::view);
        let Some(model) = dormer_with_settings(settings, draft, roof.view()) else {
            return c"The dormer does not fit here.".to_owned();
        };
        let built = model.view();
        let message = if !built.is(c"type", draft.text(c"type")) {
            format!(
                "Built as a {} dormer. Too short for hips.",
                built.text(c"type").to_string_lossy()
            )
        } else if built.num(c"wallHeight") < draft.num(c"wallHeight") - 0.05
            || built.num(c"pitch") < draft.num(c"pitch") - 0.05
        {
            let high = self.units.text(built.num(c"wallHeight"));
            let slope = pitch_summary(self.degrees, built.num(c"pitch"));
            format!("Built {high} high at {slope} to stay under the ridge.")
        } else {
            return c"Fits at the specified height and pitch.".to_owned();
        };
        CString::new(message).unwrap_or_default()
    }

    fn update(&mut self, mut edits: PlanEdit<'_>) -> Option<OpeningUpdate> {
        let mut draft = edited_draft(self.item.view(), edits.view())?;
        let mut refresh = Vec::new();
        if self.kind == OpeningKind::Skylight {
            let sky = draft.view();
            let circle = sky.is(c"shape", c"circle");
            if circle && sky.num(c"length") != sky.num(c"width") {
                edits.set_number(c"length", sky.num(c"width"));
                refresh.push(c"length");
            }
            return Some(OpeningUpdate::Skylight {
                circle,
                hole: sky.flag(c"hole"),
                refresh,
            });
        }
        let default = default_dormer_pitch(draft.view());
        let mansard = draft.view().is(c"type", c"mansard");
        if self.last_pitch != default {
            let pitch = draft.view().number(c"pitch", self.last_pitch);
            if fabs(pitch - self.last_pitch) < 1e-7 {
                edits.set_number(c"pitch", default);
                draft.edit().set_number(c"pitch", default);
                refresh.push(c"pitch");
            }
            for (key, amount) in [
                (c"upperPitch", if mansard { 4. } else { 5. }),
                (c"inFromEave", if mansard { 14. } else { 18. }),
            ] {
                if !draft.view().has(key) {
                    self.defaults.edit().set_number(key, amount);
                    refresh.push(key);
                }
            }
        }
        self.last_pitch = default;
        Some(OpeningUpdate::Dormer {
            two: mansard || draft.view().is(c"type", c"gambrel"),
            fit: self.fit(draft.view()),
            refresh,
        })
    }
}

enum OpeningUpdate {
    Skylight {
        circle: bool,
        hole: bool,
        refresh: Vec<&'static CStr>,
    },
    Dormer {
        two: bool,
        fit: CString,
        refresh: Vec<&'static CStr>,
    },
}

impl OpeningUpdate {
    fn publish(self, ui: InspectorUpdate) {
        match self {
            Self::Skylight {
                circle,
                hole,
                refresh,
            } => {
                ui.enable(c"length", !circle);
                for key in [c"curb", c"_frame", c"_glass"] {
                    ui.enable(key, !hole);
                }
                for key in refresh {
                    ui.refresh(key);
                }
            }
            Self::Dormer { two, fit, refresh } => {
                for key in refresh {
                    ui.refresh(key);
                }
                ui.enable(c"upperPitch", two);
                ui.enable(c"inFromEave", two);
                ui.readout(c"_fit", &fit);
            }
        }
    }
}

unsafe extern "C" fn roof_opening_changed(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(session) = InspectorContext::<RefCell<RoofOpening>>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    // Finish every borrow before notifying any of the child windows.
    let update = ui
        .edit(|changes| session.borrow_mut().update(changes))
        .flatten();
    if let Some(update) = update {
        update.publish(ui);
    }
}

/// # Safety
/// The active editor supplies the selected opening and its resources.
unsafe fn edit_roof_opening(index: i32, kind: OpeningKind) {
    let shared = visiting_specs();
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let item = lookup.plan.field(kind.group()).at(index);
    let Some(target) = (unsafe { RoofTarget::capture(lookup.plan, kind.group(), item) }) else {
        return;
    };
    let Some(mut edit) = RoofOpening::new(lookup, kind, item, shared) else {
        return;
    };
    let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
    let list = material_choices(lookup.library, catalog, lookup.plan);
    let mut fields = edit.fields(list, shared);
    let defaults = edit.defaults.as_mut_ptr();
    let Some(callback) = InspectorContext::register(Rc::new(RefCell::new(edit))) else {
        return;
    };
    let title: &[u16] = match kind {
        OpeningKind::Dormer => wide_str!("Dormer Specification"),
        OpeningKind::Skylight => wide_str!("Skylight Specification"),
    };
    let options = Inspector {
        defaults,
        context: callback.token(),
        on_edit: Some(roof_opening_changed),
        ..Default::default()
    };
    let mut changes = json::Owned::empty_object();
    // SAFETY: registration pins the defaults and source geometry until
    // the inspector has returned, even if the active drawing changes.
    if !unsafe { fields.edit_using(title, &mut changes, options) } {
        return;
    }
    let Some(index) = (unsafe { target.locate() }) else {
        return;
    };
    let (drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let ok = kind.apply(drawing, library, index, changes, shared);
    unsafe { publish_edit(ok) };
}

/// # Safety
/// The editor owns this gable row and its drawing on the current thread.
unsafe fn edit_gable(index: i32) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let line = drawing.field(c"gableLines").at(index);
    let Some(target) = (unsafe { RoofTarget::capture(drawing, c"gableLines", line) }) else {
        return;
    };
    let Some(mut draft) = line.duplicate() else {
        return;
    };
    let mut fields = InspectorFields::default();
    let settings = drawing.settings();
    fields
        .add(wide_str!("Gable"), c"pitch", wide_str!("Pitch"), ROOF_PITCH)
        .range(settings.number(c"roofPitch", 6.), 0.5, 120.);
    fields
        .add(
            wide_str!("Gable"),
            c"overhang",
            wide_str!("Overhang"),
            DISTANCE,
        )
        .range(settings.number(c"gableOverhang", 12.), 0., 1200.);
    if !unsafe { fields.edit(wide_str!("Gable Line"), &mut draft) } {
        return;
    }
    let Some(index) = (unsafe { target.locate() }) else {
        return;
    };
    let mut line = unsafe { PlanEdit::from_raw(plan()) }
        .into_field(c"gableLines")
        .into_at(index);
    for key in [c"pitch", c"overhang"] {
        if let Some(value) = draft.view().field(key).duplicate() {
            line.replace(key, value);
        }
    }
    unsafe { publish_edit(true) };
}

enum RoofSelection {
    Plane(i32),
    Opening(i32, OpeningKind),
    Gable(i32),
}

impl RoofSelection {
    fn resolve(drawing: PlanRef<'_>, identity: *mut Json) -> Option<Self> {
        // Never read a native selection address. Match it against a live
        // row first, preserving first-match behavior for duplicate IDs.
        let index = |group: &CStr| {
            let rows = drawing.field(group);
            let slot = rows.child_index(identity)?;
            (rows.id_index(rows.at(slot).id()) == Some(slot)).then_some(slot)
        };
        if let Some(slot) = index(c"roofPlanes") {
            let plane = drawing.field(c"roofPlanes").at(slot);
            if !plane.has(c"dormerId") {
                return Some(Self::Plane(slot));
            }
            let dormer = drawing
                .field(c"dormers")
                .id_index(plane.text(c"dormerId"))?;
            return Some(Self::Opening(dormer, OpeningKind::Dormer));
        }
        for kind in [OpeningKind::Dormer, OpeningKind::Skylight] {
            if let Some(slot) = index(kind.group()) {
                return Some(Self::Opening(slot, kind));
            }
        }
        index(c"gableLines").map(Self::Gable)
    }
}

/// # Safety
/// Invoke on the editor's thread while its document and UI are live.
/// The argument is used as an identity only and may already be stale.
#[no_mangle]
pub unsafe extern "C" fn roof_specification(o: *mut Json) -> bool {
    if o.is_null() || !on_editor_thread() {
        return false;
    }
    let Some(selection) = RoofSelection::resolve(unsafe { PlanRef::from_raw(plan()) }, o) else {
        return false;
    };
    // SAFETY: no window messages were dispatched during selection lookup.
    // Each editor rechecks the row after its own modal interaction.
    match selection {
        RoofSelection::Plane(slot) => {
            unsafe { plane_property(slot, false) };
        }
        RoofSelection::Opening(slot, kind) => unsafe { edit_roof_opening(slot, kind) },
        RoofSelection::Gable(slot) => unsafe { edit_gable(slot) },
    }
    true
}

/* Use the same mitered footprint as the roof generator. Ceiling planes
instead start on a room's inside face. */

struct PlanePick {
    query: V,
    corner: f64,
    edge: f64,
    point: Option<V>,
}

impl PlanePick {
    fn new(query: V, radius: f64) -> Self {
        Self {
            query,
            corner: radius,
            edge: radius * 0.8,
            point: None,
        }
    }

    fn consider(&mut self, a: V, b: V) {
        let d = dist(self.query, a);
        if d < self.corner {
            self.corner = d;
            self.edge = 0.;
            self.point = Some(a);
        } else if self.edge != 0. {
            let t = dist(self.query, closest(self.query, a, b));
            if t < self.edge {
                let dir = unit(sub(b, a));
                let step = clamp(round(dot(sub(self.query, a), dir)), 0., dist(a, b));
                self.point = Some(add(a, mul(dir, step)));
                self.edge = t;
            }
        }
    }

    fn ceiling(mut self, graph: FaceView<'_>) -> Option<V> {
        for i in 0..graph.rooms().len() {
            let corners = graph.corners(i as i32);
            for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                self.consider(a, b);
            }
        }
        self.point
    }
    fn roof(mut self, borders: &[Border]) -> Option<V> {
        let radius = self.corner;
        for (i, &edge) in borders.iter().enumerate() {
            let offset = mul(perp(edge_dir(edge)), edge.thickness * -0.5);
            let mut x = add(edge.a, offset);
            let mut y = add(edge.b, offset);
            if dist(self.query, closest(self.query, x, y)) > radius + edge.thickness * 3. {
                continue;
            }
            for (j, &other) in borders.iter().enumerate() {
                if i == j {
                    continue;
                }
                if dist(other.b, edge.a) < 0.01 {
                    x = border_corner(other, edge);
                }
                if dist(other.a, edge.b) < 0.01 {
                    y = border_corner(edge, other);
                }
            }
            self.consider(x, y);
        }
        self.point
    }
}

// SAFETY: callers supply a live editor graph. Its room arrays, drawing
// and library are read in place without pumping messages or running callbacks.
unsafe fn current_borders(graph: FaceView<'_>) -> Vec<Border> {
    unsafe {
        plan_borders(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            graph,
            false,
        )
    }
}

/// # Safety
/// The active editor must own a live drawing and detected graph.
pub(crate) unsafe fn plane_snap_target(q: V, ceiling: bool) -> Option<V> {
    if !editor_available() {
        return None;
    }
    let pick = PlanePick::new(q, 10. / fmax(0.01, tool_zoom()));
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    if ceiling {
        pick.ceiling(graph)
    } else {
        pick.roof(&unsafe { current_borders(graph) })
    }
}

/// # Safety
/// The editor graph and plan must be live. A non-null output must
/// accept one point and must not overlap editor data.
#[no_mangle]
pub unsafe extern "C" fn plane_snap(q: V, ceiling: bool, out: *mut V) -> bool {
    if out.is_null() {
        return false;
    }
    let Some(target) = (unsafe { plane_snap_target(q, ceiling) }) else {
        return false;
    };
    unsafe {
        out.write(target);
    }
    true
}

fn gable_alignment(a: V, b: V, borders: &[Border]) -> V {
    let mut best = 160.;
    let mut target = b;
    for &edge in borders {
        if dist(edge.a, edge.b) < 1. {
            continue;
        }
        let dir = edge_dir(edge);
        let offset = mul(perp(dir), -edge.thickness * 0.5);
        let d = dist(a, closest(a, add(edge.a, offset), add(edge.b, offset)));
        if d >= best {
            continue;
        }
        best = d;
        target = add(a, mul(dir, dot(sub(b, a), dir)));
    }
    rounded_point(target)
}

/// # Safety
/// The active editor must own a live drawing and detected graph.
#[no_mangle]
pub unsafe extern "C" fn gable_target(a: V, b: V, freehand: bool) -> V {
    if freehand || !editor_available() {
        return b;
    }
    let borders = unsafe { current_borders(FaceView::from_raw(app().faces.as_ptr())) };
    gable_alignment(a, b, &borders)
}

fn manual_plane(
    drawing: PlanRef<'_>,
    level: i32,
    preset: AppPart1,
    three: bool,
    a: V,
    b: V,
    q: V,
) -> Option<json::Owned> {
    if dist(a, b) < 6. {
        return None;
    }
    let mut normal = perp(unit(sub(b, a)));
    let mut h = dot(sub(q, a), normal);
    if h < 0. {
        normal = mul(normal, -1.);
        h = -h;
    }
    if h < 6. {
        return None;
    }
    let s = drawing.settings();
    let over = plane_overhang_for(drawing, preset);
    let pitch = plane_pitch_for(drawing, preset, false);
    let mut ring = owned_ring([
        sub(a, mul(normal, over)),
        sub(b, mul(normal, over)),
        add(b, mul(normal, h)),
        add(a, mul(normal, h)),
    ]);
    if !normalize_ring(ring.edit()) {
        return None;
    }
    let floor = drawing.field(c"levels").at(level);
    let mut base = floor.num(c"elevation")
        + floor.num(c"height")
        + square_depth(s, s.number(c"roofPitch", 6.))
        + rise_allowance(s);
    let center = center_of(a, b);
    if let Some(i) = nearest_wall_slot(drawing, floor.id(), three, center, 18., None) {
        let wall = drawing.field(c"walls").at(i);
        let start = wall.point(c"a");
        let run = dist(start, closest(center, start, wall.point(c"b")));
        base += wall_height_at(wall, run) - floor.num(c"height");
    }
    let under = roof_above(drawing, floor.id(), a, None);
    if !under.is_null() {
        base = roof_elevation(under, a);
    }
    let mut plane = RoofSurface {
        a,
        b,
        normal,
        base,
        pitch,
    }
    .plane(s, floor.id(), ring);
    plane.edit().set_flag(c"auto", false);
    Some(plane)
}

pub(crate) fn default_dormer_pitch(o: PlanRef<'_>) -> f64 {
    match o.text(c"type").to_bytes() {
        b"shed" => 3.,
        b"gambrel" => 16.,
        b"mansard" => 20.,
        b"barrel" => 12.,
        _ => 8.,
    }
}

pub(crate) fn adjust_dormer_pitch(mut o: PlanEdit<'_>, old_default: f64, old_pitch: f64) {
    let pitch = default_dormer_pitch(o.view());
    if !o.view().is_null()
        && old_pitch == old_default
        && pitch != old_default
        && o.view().number(c"pitch", old_pitch) == old_pitch
    {
        o.set_number(c"pitch", pitch);
    }
}

/// # Safety
/// A non-null dormer must be readable during this call.
#[no_mangle]
pub unsafe extern "C" fn dormer_pitch(o: *mut Json) -> f64 {
    default_dormer_pitch(unsafe { PlanRef::from_raw(o) })
}

/// # Safety
/// A non-null dormer must be exclusively editable during this call.
#[no_mangle]
pub unsafe extern "C" fn update_dormer_pitch(o: *mut Json, old_default: f64, old_pitch: f64) {
    adjust_dormer_pitch(unsafe { PlanEdit::from_raw(o) }, old_default, old_pitch);
}

pub(crate) fn plane_pitch_for(drawing: PlanRef, preset: AppPart1, ceiling: bool) -> f64 {
    let default = drawing.settings().number(c"roofPitch", 6.);
    if ceiling {
        if preset.ceiling_pitch_set {
            preset.ceiling_pitch
        } else {
            clamp(default, 0., 24.)
        }
    } else if preset.pitch_set {
        preset.pitch
    } else {
        default
    }
}

/// # Safety
/// The current drawing remains readable for the preset lookup.
#[no_mangle]
pub unsafe extern "C" fn plane_pitch() -> f64 {
    if !editor_available() {
        return 6.;
    }
    plane_pitch_for(
        unsafe { PlanRef::from_raw(plan()) },
        app().roof_preset.get(),
        app().variant.get() == CEILING_PLANE,
    )
}

pub(crate) fn plane_overhang_for(drawing: PlanRef<'_>, preset: AppPart1) -> f64 {
    if preset.overhang_set {
        preset.overhang
    } else {
        drawing.settings().number(c"eaveOverhang", 18.)
    }
}

/// # Safety
/// The current drawing remains readable for the preset lookup.
#[no_mangle]
pub unsafe extern "C" fn plane_overhang() -> f64 {
    if !editor_available() {
        return 18.;
    }
    plane_overhang_for(
        unsafe { PlanRef::from_raw(plan()) },
        app().roof_preset.get(),
    )
}

#[no_mangle]
pub extern "C" fn roof_placement() -> bool {
    if !editor_available() {
        return false;
    }
    return app().variant.get() == DORMER
        || app().variant.get() == FLOAT_DORMER
        || app().variant.get() == SKY_LIGHT
        || app().variant.get() == ROOF_HOLE
        || app().variant.get() == ROOF_PLANE
        || app().variant.get() == CEILING_PLANE;
}

#[derive(Clone, Copy)]
enum PlacementOptions {
    Roof,
    Ceiling,
    Opening,
}
impl PlacementOptions {
    fn reset(self, mut state: AppPart1) -> AppPart1 {
        match self {
            Self::Roof => {
                state.pitch_set = false;
                state.overhang_set = false;
            }
            Self::Ceiling => state.ceiling_pitch_set = false,
            Self::Opening => {
                state.shape.fill(0);
                state.shaft = false;
            }
        }
        state
    }

    fn fields(self, drawing: PlanRef<'_>, state: AppPart1) -> (InspectorFields, json::Owned) {
        let mut fields = InspectorFields::default();
        let mut values = json::Owned::empty_object();
        match self {
            Self::Roof | Self::Ceiling => {
                let ceiling = matches!(self, Self::Ceiling);
                fields
                    .add(wide_str!("Plane"), c"pitch", wide_str!("Pitch"), ROOF_PITCH)
                    .range(
                        plane_pitch_for(drawing, state, ceiling),
                        0.,
                        if ceiling { 24. } else { 120. },
                    );
                if !ceiling {
                    fields
                        .add(
                            wide_str!("Plane"),
                            c"overhang",
                            wide_str!("Eave overhang"),
                            DISTANCE,
                        )
                        .range(plane_overhang_for(drawing, state), 0., 1200.);
                }
            }
            Self::Opening => {
                fields
                    .add(wide_str!("Opening"), c"shape", wide_str!("Shape"), CHOICE)
                    .options(c"rect=Rectangular|circle=Circular|oval=Oval");
                fields
                    .add(
                        wide_str!("Opening"),
                        c"shaft",
                        wide_str!("Create shaft to room below"),
                        CHECK_BOX,
                    )
                    .initial(if state.shaft { 1. } else { 0. });
                let shape = fixed_cstr(&state.shape);
                if !shape.is_empty() {
                    values.edit().set_text(c"shape", shape);
                }
            }
        }
        (fields, values)
    }

    fn apply(self, mut state: AppPart1, values: PlanRef<'_>) -> AppPart1 {
        match self {
            Self::Roof => {
                if values.has(c"pitch") {
                    state.pitch = values.num(c"pitch");
                    state.pitch_set = true;
                }
                if values.has(c"overhang") {
                    state.overhang = values.num(c"overhang");
                    state.overhang_set = true;
                }
            }
            Self::Ceiling => {
                if values.has(c"pitch") {
                    state.ceiling_pitch = values.num(c"pitch");
                    state.ceiling_pitch_set = true;
                }
            }
            Self::Opening => {
                if values.has(c"shape") {
                    state.shape = fixed_text(values.text(c"shape"));
                }
                if values.has(c"shaft") {
                    state.shaft = values.flag(c"shaft");
                }
            }
        }
        state
    }
}

unsafe fn edit_roof_preset(reset: bool) {
    let editor = app();
    let variant = editor.variant.get();
    let (options, title): (_, &[u16]) = match variant {
        ROOF_PLANE => (PlacementOptions::Roof, wide_str!("New Roof Planes")),
        CEILING_PLANE => (PlacementOptions::Ceiling, wide_str!("New Ceiling Planes")),
        SKY_LIGHT => (PlacementOptions::Opening, wide_str!("New Skylights")),
        ROOF_HOLE => (PlacementOptions::Opening, wide_str!("New Roof Holes")),
        DORMER | FLOAT_DORMER => {
            if !reset {
                unsafe {
                    plan_defaults(wide_ptr!("Dormer"));
                }
            }
            return;
        }
        _ => return,
    };
    let state = editor.roof_preset.get();
    if reset {
        editor.roof_preset.set(options.reset(state));
    } else {
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let generation = tool_generation();
        let (mut fields, mut draft) = options.fields(unsafe { PlanRef::from_raw(plan()) }, state);
        // Only the private draft is lent to the inspector. A callback may
        // start a new instance of the same tool or edit a preset directly.
        let accepted = unsafe { fields.edit(title, &mut draft) };
        if generation != tool_generation()
            || editor.variant.get() != variant
            || editor.roof_preset.get() != state
            || !unsafe { mark.current() }
        {
            return;
        }
        if accepted {
            editor.roof_preset.set(options.apply(state, draft.view()));
        }
    }
    unsafe {
        update_ui();
        redraw();
    }
}

pub(crate) struct OpeningDraft<'a> {
    pub(crate) host: PlanRef<'a>,
    pub(crate) item: Option<json::Owned>,
}

pub(crate) fn opening_draft(
    drawing: PlanRef<'_>,
    index: i32,
    variant: i32,
    preset: AppPart1,
    a: V,
    b: V,
) -> OpeningDraft<'_> {
    let level = drawing.field(c"levels").at(index).id();
    let host = roof_above(drawing, level, a, None);
    let dormer = matches!(variant, DORMER | FLOAT_DORMER);
    if host.is_null()
        || (dormer && host.num(c"pitch") < 2.)
        || (!dormer && !matches!(variant, SKY_LIGHT | ROOF_HOLE))
    {
        return OpeningDraft { host, item: None };
    }
    let mut item = json::Owned::empty_object();
    let mut row = item.edit();
    row.set_text(c"levelId", level);
    row.set_text(c"planeId", host.id());
    if dormer {
        let defaults = drawing.settings().field(c"roofDormerDefaults");
        let kind = defaults.text(c"type");
        let kind = if choice_listed(c"hip|shed|mansard|barrel|gambrel", kind) {
            kind
        } else {
            c"gable"
        };
        row.set_point(c"at", a);
        row.set_text(c"type", kind);
        row.set_flag(c"floating", variant == FLOAT_DORMER);
        let pitch = default_dormer_pitch(row.view());
        for (key, initial, lo, hi) in [
            (c"width", 66., 24., 360.),
            (c"wallHeight", 48., 18., 144.),
            (c"pitch", pitch, 0.5, 24.),
            (c"overhang", 6., 0., 36.),
            (c"windowWidth", 36., 0., 240.),
            (c"windowHeight", 30., 0., 120.),
            (c"upperPitch", 5., 0.5, 24.),
            (c"inFromEave", 18., 2., 120.),
        ] {
            if (key == c"upperPitch" || key == c"inFromEave") && !defaults.has(key) {
                continue;
            }
            row.set_number(key, clamp(defaults.number(key, initial), lo, hi));
        }
    } else {
        let drag = dist(a, b) >= 6.;
        let hole = variant == ROOF_HOLE;
        let delta = sub(b, a);
        let up = host.point(c"up");
        let width = if drag {
            fmax(8., round(fabs(dot(delta, perp(up)))))
        } else {
            24.
        };
        let height = if drag {
            fmax(
                8.,
                round(fabs(dot(delta, up)) * hypot(1., host.num(c"pitch") / 12.)),
            )
        } else {
            24.
        };
        let shape = fixed_cstr(&preset.shape);
        let shape = if shape.is_empty() { c"rect" } else { shape };
        row.set_point(c"center", if drag { center_of(a, b) } else { a });
        row.set_text(c"shape", shape);
        row.set_number(c"width", width);
        row.set_number(c"length", if shape == c"circle" { width } else { height });
        if !hole {
            row.set_number(c"curb", 5.);
        }
        row.set_flag(c"hole", hole);
        row.set_flag(c"shaft", preset.shaft);
    }
    OpeningDraft {
        host,
        item: Some(item),
    }
}

/// # Safety
/// The editor owns the current drawing. A non-null output must be writable.
/// The host belongs to the drawing and the caller owns the returned draft.
#[no_mangle]
pub unsafe extern "C" fn roof_draft(a: V, b: V, plane: *mut *mut Json) -> *mut Json {
    if !editor_available() {
        if !plane.is_null() {
            unsafe { plane.write(null_mut()) };
        }
        return null_mut();
    }
    let editor = app();
    let draft = opening_draft(
        unsafe { PlanRef::from_raw(plan()) },
        editor.level.get(),
        editor.variant.get(),
        editor.roof_preset.get(),
        a,
        b,
    );
    if !plane.is_null() {
        unsafe {
            plane.write(draft.host.as_ptr().cast_mut());
        }
    }
    draft.item.map_or(null_mut(), json::Owned::into_raw)
}

// The new row is acquired only after all input geometry is detached.
unsafe fn place_roof_row(group: &CStr, draft: json::Owned) {
    let mut row = unsafe { PlanEdit::from_raw(plan()) }
        .into_new_entity(group, Some(draft.view().text(c"levelId")));
    if row.view().is_null() {
        return;
    }
    row.merge(draft);
    unsafe {
        select_one(row.as_mut_ptr());
        changed(true);
    }
}

unsafe fn place_roof_opening(a: V, b: V) {
    let editor = app();
    let variant = editor.variant.get();
    let dormer = matches!(variant, DORMER | FLOAT_DORMER);
    let draft = opening_draft(
        unsafe { PlanRef::from_raw(plan()) },
        editor.level.get(),
        variant,
        editor.roof_preset.get(),
        a,
        b,
    );
    let Some(item) = draft.item else {
        unsafe {
            notice(if dormer {
                wide_ptr!("Place the dormer on a roof with a pitch of at least 2 in 12.")
            } else {
                wide_ptr!("Draw inside a roof plane.")
            });
        }
        return;
    };
    unsafe {
        place_roof_row(if dormer { c"dormers" } else { c"skylights" }, item);
    }
}

/// # Safety
/// The active editor must have a live drawing, tool and detected graph.
#[no_mangle]
pub unsafe extern "C" fn roof_draw(a: V, b: V) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    match editor.variant.get() {
        ROOF_PLANE | CEILING_PLANE => {
            let mut data = unsafe { PlanEdit::from_raw(editor.tool_options.get()) };
            if dist(a, b) >= 6. {
                data.unset(c"firstPt");
                data.set_point(c"a", a);
                data.set_point(c"b", b);
            } else if !data.view().has(c"a") && !data.view().has(c"firstPt") {
                data.set_point(c"firstPt", a);
            }
            unsafe {
                redraw();
                status();
            }
        }
        GABLE_LINE => {
            let b = unsafe { gable_target(a, b, editor.drag_ctrl.get() || keydown(17)) };
            let mut data = unsafe { PlanEdit::from_raw(editor.tool_options.get()) };
            let pending = data.view().has(c"firstPt");
            data.unset(c"firstPt");
            if dist(a, b) < 12. {
                if !pending {
                    data.set_point(c"firstPt", a);
                }
                unsafe {
                    status();
                    redraw();
                }
            } else {
                let mut draft = json::Owned::empty_object();
                let level = unsafe { PlanRef::from_raw(plan()) }
                    .field(c"levels")
                    .at(editor.level.get());
                draft.edit().set_text(c"levelId", level.id());
                draft.edit().set_point(c"a", a);
                draft.edit().set_point(c"b", b);
                unsafe {
                    place_roof_row(c"gableLines", draft);
                }
            }
        }
        SKY_LIGHT | ROOF_HOLE => unsafe { place_roof_opening(a, b) },
        _ => return false,
    }
    true
}

fn roof_target_allowed(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: i32,
    plane: PlanRef<'_>,
    reference: bool,
) -> bool {
    !plane.is_null()
        && !plane.has(c"dormerId")
        && plane.is(c"levelId", drawing.field(c"levels").at(level).id())
        && (reference || !group_locked(library, drawing, c"roofPlanes", plane))
        && item_visible(drawing, c"roofPlanes", plane, c"roof", false)
}

fn join_target(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: i32,
    first: PlanRef<'_>,
    p: V,
    reference: bool,
    zoom: f64,
) -> Option<i32> {
    let mut best = 18. / fmax(zoom, 0.01);
    let planes = drawing.field(c"roofPlanes");
    let mut result = None;
    for i in 0..planes.count() {
        let r = planes.at(i);
        if r.same_node(first) || !roof_target_allowed(library, drawing, level, r, reference) {
            continue;
        }
        let ring = r.field(c"outline");
        let n = ring.count();
        let mut distance = f64::INFINITY;
        for j in 0..n {
            let a = ring.at(j).xy();
            let b = ring.at((j + 1) % n).xy();
            distance = fmin(distance, dist(closest(p, a, b), p));
        }
        if reference {
            if (distance <= 2. || inside_ring(ring, p))
                && result
                    .is_none_or(|index| r.num(c"baseHeight") > planes.at(index).num(c"baseHeight"))
            {
                result = Some(i);
            }
        } else if distance < best {
            best = distance;
            result = Some(i);
        }
    }
    result
}

// The native tool change may send focus or redraw messages. Carry owned
// geometry and row identities across it and recheck both rows before editing.
unsafe fn join_click(p: V) {
    let editor = app();
    let data = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let planes = drawing.field(c"roofPlanes");
    let first = planes.find_id(data.text(c"first"));
    let reference = data.flag(c"selected");
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let level = editor.level.get();
    if data.has(c"first") && !joinable_roof(library, drawing, level, first) {
        let mark = DrawingMark::capture();
        let selected = editor.sel.get();
        if unsafe { switch_tool(SELECT_TOOL) }
            && mark.is_some_and(DrawingMark::current)
            && editor.sel.get() == selected
        {
            editor.clear_selection();
            unsafe {
                status();
                redraw();
            }
        }
        return;
    }
    let Some(index) = join_target(library, drawing, level, first, p, reference, tool_zoom()) else {
        if reference && !editor.status.get().is_null() {
            unsafe {
                SetWindowTextW(
                    editor.status.get(),
                    wide_ptr!("Click inside another roof plane on this floor."),
                );
            }
        }
        return;
    };
    let other = planes.at(index);
    if first.is_null() {
        let mut options = unsafe { PlanEdit::from_raw(editor.tool_options.get()) };
        options.set_text(c"first", other.id());
        options.set_point(c"at", p);
        unsafe {
            select_one(other.as_ptr().cast_mut());
            status();
            redraw();
        }
        return;
    }
    if !joinable_roof(library, drawing, level, other) {
        unsafe {
            notice(wide_ptr!(
                "Unlock the other roof plane before joining these edges."
            ))
        };
        return;
    }
    let (a, b) = if reference {
        (p, None)
    } else {
        (data.point(c"at"), Some(p))
    };
    let units = LengthFormat::of(drawing);
    let join = match RoofJoin::prepare(first, other, a, b) {
        Ok(join) => join,
        Err(error) => {
            let mut message: Vec<_> = error.message(units).encode_utf16().chain([0]).collect();
            unsafe { notice(message.as_mut_ptr()) };
            return;
        }
    };
    let record =
        |row: PlanRef<'_>| DrawingRow::capture(drawing, c"roofPlanes", row.as_ptr().cast_mut());
    let (Some(left), Some(right)) = (record(first), record(other)) else {
        return;
    };
    let selected = editor.sel.get();
    if !unsafe { switch_tool(SELECT_TOOL) } || editor.sel.get() != selected {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let (Some(a), Some(b)) = (left.locate(drawing), right.locate(drawing)) else {
        return;
    };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let planes = drawing.field(c"roofPlanes");
    if !joinable_roof(library, drawing, level, planes.at(a))
        || !joinable_roof(library, drawing, level, planes.at(b))
    {
        return;
    }
    let chosen = if reference { a } else { b };
    let (feedback, warn) = join.feedback(units);
    let mark = DrawingMark::capture();
    if join.apply(unsafe { PlanEdit::from_raw(plan()) }, a, b) {
        let row = unsafe { PlanRef::from_raw(plan()) }
            .field(c"roofPlanes")
            .at(chosen);
        unsafe {
            select_one(row.as_ptr().cast_mut());
            changed(true);
        }
        if mark.is_some_and(DrawingMark::same_drawing) {
            let mut text: Vec<_> = feedback.encode_utf16().chain([0]).collect();
            if warn {
                unsafe { notice(text.as_mut_ptr()) };
            } else if !editor.status.get().is_null() {
                unsafe { SetWindowTextW(editor.status.get(), text.as_mut_ptr()) };
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn roof_click(p: V) -> bool {
    if !editor_available() {
        return false;
    }

    let editor = app();
    let data = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    if editor.variant.get() == ROOF_PLANE && data.has(c"a") {
        if let Some(plane) = manual_plane(
            unsafe { PlanRef::from_raw(plan()) },
            editor.level.get(),
            editor.roof_preset.get(),
            editor.view.get() != PLAN_VIEW,
            data.point(c"a"),
            data.point(c"b"),
            p,
        ) {
            let mut options = unsafe { PlanEdit::from_raw(editor.tool_options.get()) };
            options.unset(c"a");
            options.unset(c"b");
            unsafe {
                if let Some(plane) = drainage::review_new(plane) {
                    place_roof_row(c"roofPlanes", plane);
                }
            }
        }
        return true;
    }
    if matches!(app().variant.get(), ROOF_JOIN_TOOL | JOIN_ROOFS) {
        unsafe {
            join_click(p);
        }
        return true;
    }
    if app().variant.get() == DORMER || app().variant.get() == FLOAT_DORMER {
        place_roof_opening(p, p);
        return true;
    }
    return false;
}

#[derive(Copy, Clone)]
struct GableSpan<'a> {
    opening: &'a CStr,
    wall: PlanRef<'a>,
    outside: V,
    lo: f64,
    hi: f64,
}

/// Consume consecutive openings on the same side with at most 30 inches between them.
fn joined_openings<'a>(spans: &[GableSpan<'a>]) -> Option<(GableSpan<'a>, usize)> {
    let (first, rest) = spans.split_first()?;
    let mut part = *first;
    let mut used = 1;
    for next in rest {
        if !(part.wall.same_node(next.wall)
            && dot(part.outside, next.outside) > 0.99
            && (next.lo - part.hi) + 24.0 <= 30.0)
        {
            break;
        }
        part.hi = part.hi.max(next.hi);
        used += 1;
    }
    Some((part, used))
}

struct GableLineDraft {
    level: CString,
    openings: Vec<CString>,
    a: V,
    b: V,
}

#[derive(Default)]
struct GableChanges {
    remove: Vec<i32>,
    create: Vec<GableLineDraft>,
}

pub(crate) fn entry_planes_locked(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    line: PlanRef<'_>,
) -> bool {
    if !line.has(c"entryHost") || drawing.field(c"layerLocks").count() == 0 {
        return false;
    }
    drawing.field(c"roofPlanes").children().any(|plane| {
        (plane.id() == line.text(c"entryHost") || plane.is(c"entryGable", line.id()))
            && group_locked(library, drawing, c"roofPlanes", plane)
    })
}

impl GableChanges {
    fn collect(
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        sides: &RoofSides<'_>,
        selection: &[Option<SelectedRow<'_>>],
        remove: bool,
    ) -> Self {
        let mut result = Self::default();
        if !remove && drawing.field(c"layerLocks").flag(c"roof-gable-lines") {
            return result;
        }
        let mut spans = Vec::with_capacity(selection.len());
        let mut covered = std::collections::HashSet::new();
        let openings = drawing.field(c"openings");
        let walls = drawing.field(c"walls");
        for selected in selection
            .iter()
            .flatten()
            .filter(|s| s.group == c"openings")
        {
            let item = selected.row;
            if !openings.find_id(item.id()).same_node(item)
                || group_locked(library, drawing, c"openings", item)
            {
                continue;
            }
            let wall = walls.find_id(item.text(c"wallId"));
            if wall.is_null() {
                continue;
            }
            let x = item.num(c"offset");
            let outside = if remove {
                V::default()
            } else {
                if wall.field(c"roof").flag(c"gable") || length(wall.direction()) < 1. {
                    continue;
                }
                let Some(side) = sides.normal(wall, x) else {
                    continue;
                };
                side
            };
            let margin = item.num(c"width") * 0.5 + 12.;
            spans.push(GableSpan {
                opening: item.id(),
                wall,
                outside,
                lo: x - margin,
                hi: x + margin,
            });
            covered.insert(item.id());
        }
        let lines = drawing.field(c"gableLines");
        for index in (0..lines.count()).rev() {
            let line = lines.at(index);
            if !covered.contains(line.text(c"openingId"))
                && !line
                    .field(c"otherOpeningIds")
                    .children()
                    .any(|item| covered.contains(item.as_text()))
            {
                continue;
            }
            if group_locked(library, drawing, c"gableLines", line)
                || entry_planes_locked(library, drawing, line)
            {
                spans.retain(|span| !covers_opening(line, span.opening));
            } else {
                result.remove.push(index);
            }
        }
        if remove {
            return result;
        }
        crt_sort(&mut spans, |a, b| {
            a.wall
                .id()
                .cmp(b.wall.id())
                .then_with(|| a.lo.partial_cmp(&b.lo).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut remaining = spans.as_slice();
        while let Some((part, n)) = joined_openings(remaining) {
            let (group, rest) = remaining.split_at(n);
            let shift = mul(part.outside, part.wall.num(c"thickness") * 0.5 + 1.);
            let point = |offset| rounded_point(add(part.wall.along(offset), shift));
            result.create.push(GableLineDraft {
                level: part.wall.text(c"levelId").to_owned(),
                openings: group.iter().map(|item| item.opening.to_owned()).collect(),
                a: point(part.lo),
                b: point(part.hi),
            });
            remaining = rest;
        }
        result
    }

    // Collect before editing, so removing a gable cannot invalidate the
    // current selection or any of the names needed for its replacement.
    fn apply(self, library: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> bool {
        let mut edited = false;
        for index in self.remove {
            edited |= erase_row(library, &mut drawing, c"gableLines", index);
        }
        for draft in self.create {
            let Some((first, others)) = draft.openings.split_first() else {
                continue;
            };
            let mut line = drawing.append_entity(c"gableLines", Some(&draft.level));
            if line.view().is_null() {
                continue;
            }
            line.set_text(c"openingId", first);
            if !others.is_empty() {
                let mut ids = line.require_array(c"otherOpeningIds");
                for id in others {
                    ids.append_owned(json::Owned::text(id));
                }
            }
            line.set_point(c"a", draft.a);
            line.set_point(c"b", draft.b);
            edited = true;
        }
        edited
    }
}

/// A wall split at a joint or opening can still carry one continuous gable.
fn connected_wall(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    let start = a.point(c"a");
    let end = a.point(c"b");
    let c = b.point(c"a");
    let d = b.point(c"b");
    if dist(start, c) >= 0.5 && dist(start, d) >= 0.5 && dist(end, c) >= 0.5 && dist(end, d) >= 0.5
    {
        return false;
    }
    let axis = unit(a.direction());
    fabs(cross(axis, unit(b.direction()))) < 0.01
        && fabs(cross(axis, sub(c, start))) < 0.5
        && fabs(cross(axis, sub(d, start))) < 0.5
}

fn gable_run(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    sides: &RoofSides<'_>,
    selection: &[Option<SelectedRow<'_>>],
) -> Option<Vec<i32>> {
    if selection.is_empty() {
        return None;
    }
    let selected: std::collections::HashSet<_> = selection
        .iter()
        .flatten()
        .filter(|item| item.group == c"walls")
        .map(|item| item.index)
        .collect();
    if selected.len() != selection.len() {
        return None;
    }
    let walls = drawing.field(c"walls");
    let mut run = Vec::new();
    let mut visited = Vec::new();
    for i in 0..walls.count() {
        let wall = walls.at(i);
        let blocked = !sides.here(wall) || group_locked(library, drawing, c"walls", wall);
        let start = selected.contains(&i);
        if start {
            if blocked || sides.normal(wall, -1.).is_none() {
                return None;
            }
            run.push(i);
        }
        visited.push(blocked || start);
    }
    if run.len() != selected.len() {
        return None;
    }
    // Mark each stretch as it enters the queue. The queue cannot grow
    // beyond the number of live walls, including around a closed loop.
    let mut next = 0;
    while let Some(&slot) = run.get(next) {
        let wall = walls.at(slot);
        next += 1;
        for (i, seen) in visited.iter_mut().enumerate() {
            if *seen {
                continue;
            }
            let candidate = walls.at(i as i32);
            if connected_wall(wall, candidate) && sides.normal(candidate, -1.).is_some() {
                *seen = true;
                run.push(i as i32);
            }
        }
    }
    Some(run)
}

fn set_gable_run(mut walls: PlanEdit<'_>, run: &[i32], gable: bool) {
    for &index in run {
        let mut wall = walls.at(index);
        let mut roof = wall.ensure_object(c"roof");
        for key in [c"dutch", c"shedHigh", c"extendDown"] {
            roof.unset(key);
        }
        if gable {
            roof.set_flag(c"gable", true);
        } else {
            roof.unset(c"gable");
            roof.unset(c"roofReturn");
        }
        if roof.view().count() == 0 {
            wall.unset(c"roof");
        }
    }
}

enum GableAction {
    Openings { remove: bool },
    Walls { gable: bool },
}

/// # Safety
/// Keep the current drawing, face graph and selection stores live on
/// the editor thread. No editor callbacks are made until the edit ends.
unsafe fn edit_gables(action: GableAction) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let editor = app();
    let (library, mut drawing, temporary, graph) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(editor.room_refs.get()),
            FaceView::from_raw(editor.faces.as_ptr()),
        )
    };
    let sides = RoofSides::new(
        library,
        drawing.view(),
        temporary,
        graph,
        editor.level.get(),
    );
    let selection = unsafe { selection_slots(drawing.view(), &editor) };
    match action {
        GableAction::Openings { remove } => {
            let changes =
                GableChanges::collect(library, drawing.view(), &sides, &selection, remove);
            changes.apply(library, drawing)
        }
        GableAction::Walls { gable } => {
            let Some(run) = gable_run(library, drawing.view(), &sides, &selection) else {
                return false;
            };
            set_gable_run(drawing.field(c"walls"), &run, gable);
            true
        }
    }
}

/// # Safety
/// The calling editor owns the active drawing and detected rooms.
#[no_mangle]
pub unsafe extern "C" fn gable_openings(remove: bool) -> bool {
    unsafe { edit_gables(GableAction::Openings { remove }) }
}

pub(crate) fn first_editable_roof(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    deleting: bool,
) -> Option<i32> {
    let planes = drawing.field(c"roofPlanes");
    let all = deleting && drawing.field(c"layerLocks").count() != 0;
    let mut first = None;
    for index in 0..planes.count() {
        let plane = planes.at(index);
        if group_locked(library, drawing, c"roofPlanes", plane) {
            if deleting {
                return None;
            }
        } else if !plane.has(c"dormerId") {
            if !all {
                return Some(index);
            }
            first.get_or_insert(index);
        }
    }
    let first = first?;
    for group in [c"skylights", c"dormers"] {
        if drawing
            .field(group)
            .children()
            .any(|row| group_locked(library, drawing, group, row))
        {
            return None;
        }
    }
    Some(first)
}

/// # Safety
/// The native editor owns the returned plane. It expires on mutation or reentry.
#[no_mangle]
pub unsafe extern "C" fn editable_roof(deleting: bool) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    first_editable_roof(library, drawing, deleting).map_or(null_mut(), |index| {
        drawing.field(c"roofPlanes").at(index).as_ptr().cast_mut()
    })
}

fn delete_roof_rows(library: PlanRef<'_>, mut drawing: PlanEdit<'_>) {
    drawing.field(c"settings").set_flag(c"autoRoof", false);
    for group in [c"skylights", c"dormers", c"roofPlanes"] {
        for index in (0..drawing.view().field(group).count()).rev() {
            erase_row(library, &mut drawing, group, index);
        }
    }
}

fn joinable_roof(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: i32,
    plane: PlanRef<'_>,
) -> bool {
    roof_target_allowed(library, drawing, level, plane, false)
}

unsafe fn begin_join(cmd: i32) {
    let mut options = json::Owned::empty_object();
    let mut target = None;
    if selection_count() == 1 {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let planes = drawing.field(c"roofPlanes");
        let selected = app().sel.get();
        let first = planes.resolve_child(selected);
        if !first.is_null() && planes.find_id(first.id()).same_node(first) {
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            if !joinable_roof(library, drawing, app().level.get(), first) {
                return;
            }
            target = DrawingRow::capture(drawing, c"roofPlanes", selected);
            if target.is_none() {
                return;
            }
            options.edit().set_text(c"first", first.id());
            options.edit().set_flag(c"selected", true);
        }
    }
    // Switching tools can send window messages, replace the plan or change a lock.
    unsafe { begin_variant(LINE_TOOL, cmd, Some(options)) };
    let Some(target) = target else { return };
    if app().variant.get() != cmd || app().tool.get() != LINE_TOOL || selection_count() != 0 {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    let first = drawing.field(c"roofPlanes").at(index);
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if joinable_roof(library, drawing, app().level.get(), first) {
        unsafe {
            select_one(first.as_ptr().cast_mut());
            status();
            redraw();
        }
    }
}

unsafe fn confirm_roof_change(deleting: bool) -> bool {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    let (message, title, flags) = if deleting {
        (
            wide_ptr!(
                "Delete automatic and manually drawn roof planes and their dormers and skylights?"
            ),
            wide_ptr!("Delete Roof Planes"),
            4 | 48 | 256,
        )
    } else {
        (
            wide_ptr!("Turn off automatic rebuilding to draw roof planes manually?"),
            wide_ptr!("Roof Plane"),
            4 | 32,
        )
    };
    let answer = unsafe { native_prompt(app().main.get(), message, title, flags) };
    answer == 6 && unsafe { mark.current() }
}

#[no_mangle]
pub unsafe extern "C" fn roof_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    match cmd {
        ROOF => {
            unsafe { build_options() };
        }
        REBUILD_ROOF => {
            unsafe { generate_now(c"keep") };
        }
        AUTO_ROOF => {
            let mut settings = unsafe { PlanEdit::from_raw(plan()) }.into_field(c"settings");
            let automatic = settings.view().flag(c"autoRoof");
            settings.set_flag(c"autoRoof", !automatic);
            app().clear_selection();
            unsafe { changed(true) };
        }
        DELETE_ROOF => {
            if !unsafe { editable_roof(true) }.is_null() && unsafe { confirm_roof_change(true) } {
                app().clear_selection();
                let (library, drawing) = unsafe {
                    (
                        PlanRef::from_raw(scene_library().data),
                        PlanEdit::from_raw(plan()),
                    )
                };
                delete_roof_rows(library, drawing);
                unsafe { changed(true) };
            }
        }
        ROOF_DRAINAGE => unsafe { drainage::edit_selected() },
        EDIT_ROOFS => {
            let lookup = unsafe { SurfaceLookup::active(plan()) };
            if let Some(index) = first_editable_roof(lookup.library, lookup.plan, false) {
                unsafe { plane_property(index, true) };
            }
        }
        NEW_ROOF_OPTIONS | RESET_ROOF_OPTIONS => {
            unsafe { edit_roof_preset(cmd == RESET_ROOF_OPTIONS) };
        }
        DORMER_DEFAULTS => {
            unsafe { plan_defaults(wide_ptr!("Dormer")) };
        }
        ROOF_PLANE | GABLE_LINE => {
            if cmd == ROOF_PLANE
                && unsafe { PlanRef::from_raw(plan()) }
                    .settings()
                    .flag(c"autoRoof")
            {
                let Some(mark) = DrawingMark::capture() else {
                    return true;
                };
                if !unsafe { confirm_roof_change(false) } {
                    return true;
                }
                unsafe { PlanEdit::from_raw(plan()) }
                    .field(c"settings")
                    .set_flag(c"autoRoof", false);
                unsafe { changed(true) };
                if !mark.same_drawing() {
                    return true;
                }
            }
            unsafe { begin_variant(LINE_TOOL, cmd, Some(json::Owned::empty_object())) };
        }
        ROOF_JOIN_TOOL | JOIN_ROOFS => unsafe { begin_join(cmd) },
        SKY_LIGHT | ROOF_HOLE | DORMER | FLOAT_DORMER => {
            unsafe { begin_variant(RECT_TOOL, cmd, None) };
        }
        GABLE_WINDOW => unsafe { entry::review() },
        REMOVE_GABLE => {
            if unsafe { edit_gables(GableAction::Openings { remove: true }) } {
                unsafe { changed(true) };
            } else {
                unsafe { notice(wide_ptr!("Select a door or window on an exterior wall.")) };
            }
        }
        GABLE_WALLS | HIP_WALLS => {
            if unsafe {
                edit_gables(GableAction::Walls {
                    gable: cmd == GABLE_WALLS,
                })
            } {
                unsafe { changed(true) };
            } else {
                unsafe { notice(wide_ptr!("Select one or more exterior walls.")) };
            }
        }
        _ => return false,
    }
    true
}

/// # Safety
/// Native callers lend readable settings, a plane and a terminated key.
#[no_mangle]
pub unsafe extern "C" fn roof_option(s: *mut Json, r: *mut Json, key: *mut i8) -> bool {
    if key.is_null() {
        return false;
    }
    unsafe {
        roof_feature(
            PlanRef::from_raw(s),
            PlanRef::from_raw(r),
            std::ffi::CStr::from_ptr(key),
        )
    }
}

pub(crate) fn roof_feature(
    settings: PlanRef<'_>,
    plane: PlanRef<'_>,
    key: &std::ffi::CStr,
) -> bool {
    let Some((&first, rest)) = key.to_bytes().split_first() else {
        return false;
    };
    let mut storage = [0u8; 64];
    let global = if key == c"gutters" {
        key
    } else {
        // Preserve the original 63-byte limit and first-byte conversion.
        storage[..4].copy_from_slice(b"roof");
        storage[4] = first.wrapping_sub(b'a' - b'A');
        let n = rest.len().min(storage.len() - 6);
        storage[5..5 + n].copy_from_slice(&rest[..n]);
        std::ffi::CStr::from_bytes_until_nul(&storage).unwrap_or(c"")
    };
    let default = matches!(key.to_bytes(), b"ridgeCaps" | b"gutters");
    plane
        .field(c"options")
        .option(key, settings.option(global, default))
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum RoofBoundary {
    #[default]
    Eave = EDGE_EAVE,
    Rake = EDGE_RAKE,
    Top = EDGE_TOP,
    Ridge = EDGE_RIDGE,
    Hip = EDGE_HIP,
    Valley = EDGE_VALLEY,
    Break = EDGE_BREAK,
    Wall = EDGE_WALL,
}
impl RoofBoundary {
    pub(crate) fn perimeter(self) -> bool {
        matches!(self, Self::Eave | Self::Rake | Self::Top)
    }
}

/// The adjacent planes and wall remain borrowed from the same drawing.
/// The native export borrows the same nodes for the C caller.
#[derive(Copy, Clone, Default)]
pub(crate) struct RoofSegment<'a> {
    pub a: V,
    pub b: V,
    pub out: V,
    pub ma: V,
    pub mb: V,
    pub ha: f64,
    pub hb: f64,
    pub span: f64,
    pub overhang: f64,
    pub plane: PlanRef<'a>,
    pub other: PlanRef<'a>,
    pub wall: PlanRef<'a>,
    pub kind: RoofBoundary,
    pub gutter: bool,
    pub down_a: bool,
    pub down_b: bool,
    pub source_edge: i32,
    pub force_gutter: bool,
    pub cap_a: bool,
    pub cap_b: bool,
    pub run: Option<drainage::Run>,
}
impl RoofSegment<'_> {
    fn native(self) -> RoofLine {
        RoofLine {
            a: self.a,
            b: self.b,
            out: self.out,
            ma: self.ma,
            mb: self.mb,
            ha: self.ha,
            hb: self.hb,
            span: self.span,
            overhang: self.overhang,
            plane: self.plane.as_ptr().cast_mut(),
            other: self.other.as_ptr().cast_mut(),
            wall: self.wall.as_ptr().cast_mut(),
            kind: self.kind as i32,
            gutter: self.gutter,
            down_a: self.down_a,
            down_b: self.down_b,
        }
    }
}

fn line_position(a: &RoofSegment<'_>, b: &RoofSegment<'_>) -> std::cmp::Ordering {
    let dx = a.a.x.min(a.b.x) - b.a.x.min(b.b.x);
    let dy = a.a.y.min(a.b.y) - b.a.y.min(b.b.y);
    for delta in [dx, dy] {
        if delta.abs() > 0.0 {
            return if delta < 0.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
    }
    std::cmp::Ordering::Equal
}

fn partnered(a: RoofSegment<'_>, b: RoofSegment<'_>) -> bool {
    if a.plane.same_node(b.plane)
        || dot(sub(b.a, a.a), a.out).abs() > 0.05
        || dot(sub(b.b, a.a), a.out).abs() > 0.05
    {
        return false;
    }
    let axis = perp(a.out);
    let x = dot(sub(b.a, a.a), axis);
    let y = dot(sub(b.b, a.a), axis);
    let lo = fmax(0., fmin(x, y));
    let hi = fmin(dist(a.a, a.b), fmax(x, y));
    if hi - lo < 0.9 * fmax(dist(a.a, a.b), dist(b.a, b.b)) {
        return false;
    }
    [lo, hi].into_iter().all(|t| {
        let p = add(a.a, mul(axis, t));
        (roof_elevation(a.plane, p) - roof_elevation(b.plane, p)).abs() < 0.5
    })
}

fn on_another(line: RoofSegment<'_>, planes: PlanRef<'_>) -> bool {
    let mid = center_of(line.a, line.b);
    let height = (line.ha + line.hb) * 0.5;
    planes.children().any(|plane| {
        if plane.same_node(line.plane) || !plane.is(c"levelId", line.plane.text(c"levelId")) {
            return false;
        }
        let ring = plane.field(c"outline");
        // A step between the porch and house roofs is an internal seam.
        // Do not hang eaves or pipes between them.
        if (line.plane.has(c"porchRoom") || plane.has(c"porchRoom"))
            && inside_ring(ring, line.a)
            && inside_ring(ring, line.b)
            && inside_ring(ring, add(mid, mul(line.out, 0.01)))
            && (!inside_ring(ring, sub(mid, mul(line.out, 0.01)))
                || plane_openings(plane)
                    .children()
                    .any(|cut| inside_ring(cut, mid)))
        {
            return true;
        }
        if (roof_elevation(plane, mid) - height).abs() >= 0.75 {
            return false;
        }
        (roof_elevation(plane, line.a) - line.ha).abs() < 0.75
            && (roof_elevation(plane, line.b) - line.hb).abs() < 0.75
            && inside_ring(ring, mid)
            && inside_ring(ring, line.a)
            && inside_ring(ring, line.b)
    })
}

fn wall_at_line<'a>(plan: PlanRef<'a>, level: PlanRef<'_>, line: &mut RoofSegment<'a>) {
    let levels = plan.field(c"levels");
    let mid = center_of(line.a, line.b);
    // Short returns can project past the end of their bearing wall. The
    // soffit must never stretch past the baseline to a distant parallel wall.
    let from_base = sub(mid, line.plane.point(c"baseA"));
    let up = line.plane.point(c"up");
    let outward = dot(up, line.out);
    let pitched_eave =
        line.kind == RoofBoundary::Eave && line.plane.num(c"pitch") > 0. && outward < -0.99;
    let baseline = fmax(
        0.,
        if pitched_eave {
            // Intersect the inward soffit run with the actual baseline, even
            // when a short hand-drawn eave is slightly out of parallel.
            dot(from_base, up) / outward
        } else {
            dot(from_base, line.out)
        },
    );
    let mut best = 1e30;
    for wall in plan.field(c"walls").children() {
        let axis = unit(wall.direction());
        if wall.is(c"kind", c"divider") || dot(axis, line.out).abs() > 0.05 {
            continue;
        }
        let half = wall.num(c"thickness") * 0.5;
        let delta = sub(mid, wall.point(c"a"));
        let offset = dot(delta, line.out);
        let x = dot(delta, axis);
        if x < -half * 2. || x > length(wall.direction()) + half * 2. {
            continue;
        }
        let base = levels.find_id(wall.text(c"levelId")).num(c"elevation");
        if offset.abs() <= half + 1.5
            && (line.plane.has(c"returnOf")
                || (base < fmax(line.ha, line.hb) - 1.
                    && base + wall_height_at(wall, x) > fmin(line.ha, line.hb) + 1.))
        {
            line.wall = wall;
            line.kind = RoofBoundary::Wall;
            line.overhang = 0.;
            return;
        }
        if wall.is(c"levelId", level.id())
            && offset >= -0.1
            && offset < best
            && offset < 1200.
            && (!pitched_eave || offset - half <= baseline + 0.01)
        {
            best = offset;
            line.wall = wall;
            line.overhang = fmax(0., offset - half);
        }
    }
    if line.wall.is_null() && line.kind == RoofBoundary::Eave {
        line.overhang = baseline;
    }
}

fn miter_dir(a: V, b: V) -> V {
    let d: f64 = 1.0f64 + dot(a, b);
    return if d < 0.05f64 {
        b
    } else {
        mul(add(a, b), 1.0f64 / d)
    };
}

/* Link gutter edges end to end, set the mitre at each joint and place the
downspouts. Edges whose eave sits above `low` lose their gutter. */
fn connect_gutters(edges: &mut [RoofSegment<'_>], low: f64) {
    let n = edges.len();
    let mut chain: Vec<usize> = vec![0; 2 * n + 1];
    let mut used: Vec<bool> = vec![false; n];
    for e in edges.iter_mut() {
        e.ma = e.out;
        e.mb = e.out;
        if !e.force_gutter && fmin(e.ha, e.hb) > low {
            e.gutter = false;
        }
    }
    for i in 0..n {
        if !edges[i].gutter || used[i] {
            continue;
        }
        used[i] = true;
        let mut start: usize = n;
        let mut end: usize = n;
        chain[start] = i;
        for k in 0..2 {
            loop {
                let cur = edges[chain[if k != 0 { start } else { end }]];
                let found = (0..n).find(|&j| {
                    let c = &edges[j];
                    c.gutter
                        && !used[j]
                        && (if k != 0 {
                            dist(c.b, cur.a)
                        } else {
                            dist(c.a, cur.b)
                        }) < 0.5f64
                        && fabs((c.ha + c.hb) - cur.ha - cur.hb) < 1.0f64
                });
                let Some(j) = found else {
                    break;
                };
                used[j] = true;
                if k != 0 {
                    start -= 1;
                    chain[start] = j;
                } else {
                    end += 1;
                    chain[end] = j;
                }
            }
        }
        let closed: bool =
            end - start >= 2 && dist(edges[chain[start]].a, edges[chain[end]].b) < 0.5f64;
        let after = |j: usize| chain[if j == end { start } else { j + 1 }];
        let mut corners: i32 = 0;
        for j in start..=end {
            if j == end && !closed {
                break;
            }
            let (a, b) = (chain[j], after(j));
            if edges[a].cap_b || edges[b].cap_a {
                edges[a].cap_b = true;
                edges[b].cap_a = true;
            } else {
                let value = miter_dir(edges[a].out, edges[b].out);
                edges[b].ma = value;
                edges[a].mb = value;
            }
            if cross(edges[a].out, edges[b].out) > 0.5f64 {
                corners += 1;
            }
        }
        if !closed {
            edges[chain[end]].down_b = true;
            edges[chain[start]].down_a = true;
        } else {
            let step: i32 = (corners + 3) / 4;
            let mut index: i32 = 0;
            for j in start..=end {
                let (a, b) = (chain[j], after(j));
                if cross(edges[a].out, edges[b].out) > 0.5f64 && step != 0 {
                    if index % step == 0 {
                        edges[a].down_b = true;
                    }
                    index += 1;
                }
            }
        }
    }
}

const ROOF_LINE_LIMIT: usize = 65_536;

fn roof_capacity(planes: PlanRef<'_>, level: PlanRef<'_>) -> Option<usize> {
    let mut capacity = 0;
    for plane in planes.children().filter(|o| o.is(c"levelId", level.id())) {
        let n = usize::try_from(plane.field(c"outline").count()).ok()?;
        if n > ROOF_LINE_LIMIT - capacity {
            return None;
        }
        if n >= 3 {
            capacity += n;
        }
    }
    Some(capacity)
}

fn plane_segments<'a>(edges: &mut Vec<RoofSegment<'a>>, plane: PlanRef<'a>) {
    let ring = plane.field(c"outline");
    let n = ring.count();
    if n < 3 {
        return;
    }
    let edge = |i| (ring.at(i).xy(), ring.at((i + 1) % n).xy());
    let mut area = 0.;
    for i in 0..n {
        let (a, b) = edge(i);
        area += cross(a, b);
    }
    for i in 0..n {
        let (mut a, mut b) = edge(i);
        if dist(a, b) < 0.01 {
            continue;
        }
        if area < 0. {
            std::mem::swap(&mut a, &mut b);
        }
        let ha = roof_elevation(plane, a);
        let hb = roof_elevation(plane, b);
        edges.push(RoofSegment {
            a,
            b,
            out: perp(unit(sub(a, b))),
            ha,
            hb,
            span: hypot(dist(a, b), ha - hb),
            source_edge: i,
            plane,
            ..RoofSegment::default()
        });
    }
}

fn classify_edge<'a>(plan: PlanRef<'a>, level: PlanRef<'_>, edge: &mut RoofSegment<'a>) {
    use RoofBoundary::*;
    let plane = edge.plane;
    let pitch = plane.num(c"pitch");
    let rise = -dot(plane.point(c"up"), edge.out) * pitch * 0.5;
    let flat = (edge.ha - edge.hb).abs() < 0.25;
    if !edge.other.is_null() {
        let other = dot(edge.other.point(c"up"), edge.out) * edge.other.num(c"pitch") * 0.5;
        edge.kind = if rise < -0.01 && other < -0.01 {
            if flat {
                Ridge
            } else {
                Hip
            }
        } else if rise > 0.01 && other > 0.01 {
            Valley
        } else {
            Break
        };
        return;
    }
    edge.kind = if !flat {
        Rake
    } else if pitch < 0.01 || rise > 0.01 {
        Eave
    } else {
        Top
    };
    wall_at_line(plan, level, edge);
    if edge.kind != Wall && on_another(*edge, plan.field(c"roofPlanes")) {
        edge.kind = Valley;
    }
    edge.gutter = edge.kind == Eave
        && edge.span > 0.5
        && pitch >= 1.
        && !plane.has(c"dormerId")
        && roof_feature(plan.settings(), plane, c"gutters")
        && (!plane.has(c"returnOf") || plane.field(c"options").flag(c"gutters"));
}

pub(crate) fn roof_segments<'a>(plan: PlanRef<'a>, level: PlanRef<'_>) -> Vec<RoofSegment<'a>> {
    let planes = plan.field(c"roofPlanes");
    let Some(cap) = roof_capacity(planes, level) else {
        return Vec::new();
    };
    let mut edges = Vec::new();
    if cap == 0 || edges.try_reserve_exact(cap).is_err() {
        return edges;
    }
    for plane in planes.children().filter(|p| p.is(c"levelId", level.id())) {
        plane_segments(&mut edges, plane);
    }
    crt_sort(&mut edges, |a, b| {
        line_position(a, b).then_with(|| a.plane.id().cmp(b.plane.id()))
    });
    let mut lowest = f64::INFINITY;
    let mut written = 0;
    for i in 0..edges.len() {
        let mut edge = edges[i];
        if edge.plane.is_null() {
            continue;
        }
        for candidate in &mut edges[i + 1..] {
            if candidate.a.x.min(candidate.b.x) > edge.a.x.max(edge.b.x) + 0.05 {
                break;
            }
            if !candidate.plane.is_null() && partnered(edge, *candidate) {
                edge.other = candidate.plane;
                // Consume the matching side once. The write cursor never
                // overtakes the unread portion of the sorted edges.
                candidate.plane = PlanRef::empty();
                break;
            }
        }
        classify_edge(plan, level, &mut edge);
        drainage::before_join(&mut edge);
        if edge.gutter {
            lowest = fmin(lowest, fmin(edge.ha, edge.hb));
        }
        edges[written] = edge;
        written += 1;
    }
    edges.truncate(written);
    if lowest.is_finite() {
        let high =
            level.num(c"elevation") + level.num(c"height") + rise_allowance(plan.settings()) + 24.;
        connect_gutters(&mut edges, fmax(lowest + 12., high));
        for edge in &mut edges {
            drainage::after_join(plan, edge);
        }
    }
    edges
}

/// # Safety
/// The host lends readable plan and level objects and a writable output
/// slot. It frees the returned array with free. Its plane and wall
/// pointers are borrowed and expire when the drawing changes.
#[no_mangle]
pub unsafe extern "C" fn roof_lines(
    p: *mut Json,
    level: *mut Json,
    out: *mut *mut RoofLine,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let edges = unsafe { roof_segments(PlanRef::from_raw(p), PlanRef::from_raw(level)) };
    let buffer = json::try_crt_map(&edges, |line| line.native());
    // SAFETY: only the CRT copy crosses the ABI, never a Vec allocation.
    unsafe { out.write_unaligned(buffer.unwrap_or(null_mut())) };
    if buffer.is_some() {
        edges.len() as i32
    } else {
        0
    }
}

pub(crate) fn roof_coverage(library: PlanRef<'_>, drawing: PlanRef<'_>, index: i32) -> f64 {
    let levels = drawing.field(c"levels");
    let level = levels.at(index);
    if level.is_null() {
        return 0.;
    }
    let above = if drawing.settings().flag(c"roofIgnoreTopFloor") && index == levels.count() - 2 {
        PlanRef::empty()
    } else {
        levels.at(index + 1)
    };
    let mut all = Boundary::new();
    let mut out = Boundary::new();
    if !footprint_borders(library, drawing, level, false, &mut all)
        || !footprint_borders(library, drawing, above, true, &mut all)
        || !difference(&all, &mut out)
    {
        return 0.;
    }
    let sum = out.edge.iter().fold(0., |value, e| value + cross(e.a, e.b));
    fabs(sum) * 0.5
}

/// # Safety
/// The drawing and active scene library must remain readable during this call.
#[no_mangle]
pub unsafe extern "C" fn roof_covered(p: *mut Json, index: i32) -> f64 {
    if p.is_null() || (!editor_available() && !rendering_copy()) {
        return 0.;
    }
    unsafe {
        roof_coverage(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            index,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_preview_owns_its_host_and_preserves_an_explicit_pitch() {
        let mut edit = {
            let plan=json::Owned::from_bytes(br#"{"settings":{"roofPitchDegrees":true},"dormers":[{"id":"D","planeId":"R","levelId":"L","at":{"x":50,"y":24},"type":"gable","pitch":8}],"roofPlanes":[{"id":"R","levelId":"L","pitch":6,"baseA":{},"up":{"y":1},"outline":[{},{"x":120},{"x":120,"y":240},{"y":240}]},{"id":"part","dormerId":"D"}]}"#).unwrap();
            let row = plan.view().field(c"roofPlanes").at(1).as_ptr().cast_mut();
            assert!(matches!(
                RoofSelection::resolve(plan.view(), row),
                Some(RoofSelection::Opening(0, OpeningKind::Dormer))
            ));
            assert!(RoofSelection::resolve(plan.view(), std::ptr::dangling_mut()).is_none());
            let lookup = SurfaceLookup {
                plan: plan.view(),
                library: PlanRef::empty(),
                loaded: PlanRef::empty(),
            };
            RoofOpening::new(
                lookup,
                OpeningKind::Dormer,
                plan.view().field(c"dormers").at(0),
                false,
            )
            .unwrap()
        };
        let mut changes = json::Owned::empty_object();
        changes.edit().set_text(c"type", c"shed");
        changes.edit().set_number(c"pitch", 5.5);
        let Some(OpeningUpdate::Dormer { fit, two, .. }) = edit.update(changes.edit()) else {
            panic!()
        };
        assert!(!two);
        assert_eq!(
            fit.as_c_str(),
            c"A shed dormer needs a lower pitch than its roof."
        );
        assert_eq!(changes.view().num(c"pitch"), 5.5);
        assert_eq!(pitch_summary(edit.degrees, 6.), "26.57 degrees");
        changes.edit().set_text(c"type", c"mansard");
        assert!(matches!(
            edit.update(changes.edit()),
            Some(OpeningUpdate::Dormer { two: true, .. })
        ));
        assert_eq!(edit.defaults.view().num(c"upperPitch"), 4.);
        assert_eq!(edit.defaults.view().num(c"inFromEave"), 14.);
    }

    #[test]
    fn roof_edits_commit_dimensions_together_and_leave_invalid_batches_out_of_replay() {
        let plane=json::Owned::from_bytes(br#"{"thickness":10,"pitch":6,"baseHeight":100,"baseA":{},"up":{"y":1},"outline":[{"y":-24},{"x":240,"y":-24},{"x":240,"y":120},{"y":120}]}"#).unwrap();
        let empty = PlanRef::empty();
        let mut state = RoofEdit::new(
            SurfaceLookup {
                plan: empty,
                library: empty,
                loaded: empty,
            },
            plane.view(),
            true,
            c"baseline",
        )
        .unwrap();
        let mut edits = json::Owned::empty_object();
        for delta in [2., 5., 3.] {
            edits.edit().set_number(c"raise", delta);
            assert!(matches!(state.update(edits.edit()), Ok(Some(_))));
            assert_eq!(state.plane.view().num(c"baseHeight"), 100. + delta);
            assert!(!edits.view().has(c"raise"));
        }
        let stamp = state.plane.view().stamp(0);
        let shown = state.values.view().stamp(0);
        edits.edit().set_number(c"raise", 8.);
        edits.edit().set_number(c"thickness", -1.);
        assert!(state.update(edits.edit()).is_err());
        assert_eq!(state.plane.view().stamp(0), stamp);
        assert_eq!(state.values.view().stamp(0), shown);
        assert_eq!(state.raise, 3.);
        let steps = state.steps.as_ref().unwrap();
        assert_eq!(steps.0.len(), 1);
        let mut other = plane.view().duplicate().unwrap();
        other.edit().set_number(c"baseHeight", 50.);
        assert!(steps.replay(other.edit()));
        assert_eq!(other.view().num(c"baseHeight"), 53.);
        let (eaves, perimeter) = projected_eaves(plane.view());
        assert_eq!(eaves, 24. * 240.);
        assert!((perimeter - (480. + 2. * hypot(144., 72.))).abs() < 1e-9);
    }

    #[test]
    fn roof_replay_checks_capacity_and_keeps_changes_with_different_locks() {
        let mut steps = RoofSteps::default();
        let a = RoofChange::new(Dimension::Thickness, 7., c"ridge");
        let b = RoofChange::new(Dimension::Thickness, 10., c"fascia");
        for _ in 0..256 {
            assert!(steps.record(&[a, b]));
        }
        assert_eq!(steps.0.len(), 512);
        assert!(!steps.record(&[a]));
        assert_eq!(steps.0.len(), 512);
        assert_eq!(steps.0.last().unwrap().value, 10.);
    }

    #[test]
    fn replacing_the_roof_preview_keeps_previous_geometry_and_default_pitch_alive() {
        let state = {
            let drawing=json::Owned::from_bytes(br#"{"settings":{"roofPitch":8,"roofSameHeight":false},"walls":[],"levels":[{"id":"L1","name":"Storey"}],"roofPlanes":[]}"#).unwrap();
            BuildRoof::capture(drawing.view(), 0).unwrap()
        };
        let mut options = state.initialize().unwrap();
        assert!(options.view().is(c"_eaveRule", c"eaves"));
        let first = state.example(PlanRef::empty(), options.view()).unwrap();
        let duplicate = state.example(PlanRef::empty(), options.view()).unwrap();
        assert!(Rc::ptr_eq(&first, &duplicate));
        options.edit().set_number(c"roofPitch", 12.);
        let second = state.example(PlanRef::empty(), options.view()).unwrap();
        assert!(!Rc::ptr_eq(&first, &second));
        assert_eq!(first.work.view().settings().num(c"roofPitch"), 8.);
        assert_eq!(second.work.view().settings().num(c"roofPitch"), 12.);
        options.edit().set_text(c"style", c"flat");
        options.edit().set_flag(c"_build", true);
        let result = state.finish(options);
        let settings = result.draft.view();
        assert_eq!(settings.num(c"roofPitch"), 8.);
        assert!(
            result.build && settings.flag(c"roofSameEaves") && !settings.flag(c"roofSameHeight")
        );
        assert!(!settings.has(c"_build") && !settings.has(c"_eaveRule") && !settings.has(c"style"));
    }

    #[test]
    fn manual_roof_and_opening_previews_keep_dimensions_after_the_drawing_is_gone() {
        let drawing = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L","height":96}],
           "settings":{"roofPitch":4,"eaveOverhang":20},
           "roofPlanes":[{"id":"host","levelId":"L","pitch":1,"up":{"y":1},"baseHeight":110,
               "outline":[{},{"x":100},{"x":100,"y":100},{"y":100}]}]}"#,
        )
        .unwrap();
        let mut preset = app().roof_preset.get();
        preset.shape = fixed_text(c"circle");
        preset.shaft = true;
        let (a, b) = (v(10., 12.), v(65., 12.));
        let rejected = opening_draft(drawing.view(), 0, DORMER, preset, a, b);
        assert_eq!(rejected.host.id(), c"host");
        assert!(rejected.item.is_none());
        let hole = opening_draft(drawing.view(), 0, ROOF_HOLE, preset, a, b)
            .item
            .unwrap();
        assert!(manual_plane(drawing.view(), 0, preset, false, a, b, v(30., 17.)).is_none());
        let roof = manual_plane(drawing.view(), 0, preset, false, a, b, v(30., 74.)).unwrap();
        std::mem::drop(drawing);
        assert_eq!(hole.view().text(c"planeId"), c"host");
        assert_eq!(hole.view().num(c"length"), 55.);
        assert!(hole.view().flag(c"shaft") && !hole.view().has(c"curb"));
        assert_eq!(roof.view().num(c"pitch"), 4.);
        assert_eq!(roof.view().num(c"baseHeight"), 111.);
        assert_eq!(roof.view().field(c"outline").at(0).xy().y, -8.);
    }

    #[test]
    fn barrel_profiles_close_their_openings_without_duplicating_original_cuts() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
           "roofPlanes":[{"id":"main","levelId":"L","up":{"y":1},"pitch":6,
             "outline":[{},{"x":320},{"x":320,"y":288},{"y":288}],
             "holes":[[{"x":16,"y":20},{"x":30,"y":20},{"x":26,"y":35}]]}],
           "dormers":[{"id":"d","type":"barrel","levelId":"L","at":{"x":145,"y":30},"overhang":6}],
           "skylights":[{"levelId":"L","center":{"x":240,"y":65},"width":18,"height":32}]}"#,
        )
        .unwrap();
        for _ in 0..3 {
            assert!(refresh_roof_openings(drawing.edit()));
            let rows = drawing.view().field(c"roofPlanes");
            assert_eq!(rows.count(), 15);
            assert_eq!(rows.at(0).field(c"holes").count(), 3);
            assert_eq!(rows.at(0).field(c"cutouts").count(), 1);
            assert_eq!(rows.at(14).id(), c"d_r14");
            assert_eq!(
                drawing.view().field(c"dormers").at(0).text(c"planeId"),
                c"main"
            );
        }
        drawing.edit().unset(c"dormers");
        drawing.edit().unset(c"skylights");
        assert!(refresh_roof_openings(drawing.edit()));
        let rows = drawing.view().field(c"roofPlanes");
        assert_eq!(rows.count(), 1);
        assert!(!rows.at(0).has(c"childCuts"));
        let holes = rows.at(0).field(c"holes");
        assert_eq!(holes.count(), 1);
        assert_eq!(holes.at(0).at(0).num(c"x"), 16.);
    }

    #[test]
    fn oversized_opening_sets_leave_existing_roof_geometry_untouched() {
        for (name, count) in [(c"dormers", 257), (c"skylights", 1025)] {
            let mut drawing =
                json::Owned::from_bytes(br#"{"roofPlanes":[{"dormerId":"keep"}]}"#).unwrap();
            let mut rows = json::Owned::empty_array();
            for _ in 0..count {
                rows.edit().append_object();
            }
            drawing.edit().replace(name, rows);
            assert!(!refresh_roof_openings(drawing.edit()));
            assert_eq!(
                drawing.view().field(c"roofPlanes").at(0).text(c"dormerId"),
                c"keep"
            );
        }
        assert!(build_dormer(PlanRef::empty(), PlanRef::empty(), PlanRef::empty()).is_none());
    }

    #[test]
    fn regenerated_geometry_keeps_appearance_identity_and_clears_old_generated_fields() {
        let mut plan=json::Owned::from_bytes(br#"{
            "roofPlanes":[
                {"id":"original","levelId":"L","auto":true,"pitch":4,"baseHeight":12,
                "up":{"y":1},"outline":[{},{"x":20},{"y":20}],"cutouts":[{}],"clipWalls":["x"],"returnOf":"x","note":"mine"},
                {"id":"manual","levelId":"L","material":"red"},
                {"id":"gone","auto":true}],
            "materials":{"original:surface":"painted","gone:surface":"old"}}"#).unwrap();
        let drafts = json::Owned::from_bytes(
            br#"[
            {"id":"replacement","levelId":"L","auto":true,"pitch":4,"baseHeight":12,
                "up":{"y":1},"outline":[{"x":20},{"y":20},{}],"material":"tile"},
            {"id":"manual","levelId":"L","auto":true,"material":"wrong"},
            {"id":"added","levelId":"upper","auto":true}]"#,
        )
        .unwrap();
        let original = plan.view().field(c"roofPlanes").at(0).as_ptr();
        apply_planes(PlanRef::empty(), plan.edit(), drafts);
        let planes = plan.view().field(c"roofPlanes");
        assert_eq!(planes.count(), 3);
        let row = planes.at(0);
        assert_eq!(row.as_ptr(), original);
        assert_eq!(row.id(), c"original");
        assert_eq!(row.text(c"note"), c"mine");
        assert_eq!(row.text(c"material"), c"tile");
        for key in [c"cutouts", c"clipWalls", c"returnOf"] {
            assert!(!row.has(key));
        }
        assert_eq!(planes.at(1).text(c"material"), c"red");
        assert_eq!(planes.at(2).id(), c"added");
        let paints = plan.view().field(c"materials");
        assert_eq!(paints.text(c"original:surface"), c"painted");
        assert!(!paints.has(c"gone:surface"));
    }

    #[test]
    fn gable_twelve_on_twelve_starters() {
        assert_eq!(
            crate::inspector::field_number(c"12:12", ROOF_PITCH, INCHES),
            Some(12.)
        );
        assert_eq!(
            crate::inspector::field_number(c"6:0", ROOF_PITCH, INCHES),
            None
        );
        let lib = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        for template in lib.view().field(c"templates").children().skip(3) {
            let mut drawing = template.field(c"plan").duplicate().unwrap();
            let walls = drawing.view().field(c"walls").stamp(0);
            let state = BuildRoof::capture(drawing.view(), 0).unwrap();
            let mut draft = state.initialize().unwrap();
            draft.edit().set_number(c"roofPitch", 12.);
            draft.edit().set_text(c"style", c"gable");
            draft.edit().set_flag(c"autoRoof", false);
            let preview = state.example(lib.view(), draft.view()).unwrap();
            assert!(preview.valid && !preview.fallback);
            assert_eq!(preview.work.view().field(c"roofPlanes").count(), 2);
            assert_eq!(preview.changed_walls, 0);
            assert_eq!(preview.work.view().field(c"walls").stamp(0), walls);
            draft.edit().set_flag(c"autoRoof", true);
            let options = state.finish(draft);
            assert!(options.build && options.draft.view().is(c"roofBuildStyle", c"gable"));
            assert!(!options.draft.view().has(c"_writeWalls"));
            drawing.edit().field(c"settings").merge(options.draft);
            let status = rebuild_planes(lib.view(), drawing.edit(), &options.style);
            let rows = drawing.view().field(c"roofPlanes");
            assert!(
                status.built && !status.fallback,
                "{:?}",
                template.text(c"name")
            );
            assert_eq!(rows.count(), 2);
            assert!(rows.children().any(|row| row.num(c"pitch") == 12.));
            assert_eq!(drawing.view().field(c"walls").stamp(0), walls);
            let reopened = BuildRoof::capture(drawing.view(), 0).unwrap();
            assert!(reopened.initialize().unwrap().view().is(c"style", c"gable"));
            drawing
                .edit()
                .field(c"settings")
                .set_number(c"roofPitch", 8.);
            assert!(rebuild_planes(lib.view(), drawing.edit(), c"keep").built);
            let rebuilt = drawing.view().field(c"roofPlanes");
            assert_eq!(rebuilt.count(), 2);
            assert!(rebuilt.children().all(|row| row.num(c"pitch") == 8.));
            assert_eq!(drawing.view().field(c"walls").stamp(0), walls);
            assert!(refresh_roof_openings(drawing.edit()));
        }
    }

    #[test]
    fn gable_style_can_be_previewed_without_losing_custom_wall_settings() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
            "settings":{"roofPitch":8,"autoRoof":true},"roofPlanes":[],
            "levels":[{"id":"L","kind":"floor","height":96}],
            "walls":[
              {"id":"A","levelId":"L","a":{},"b":{"x":300},"roof":{"pitch":5,"overhang":9}},
              {"id":"B","levelId":"L","a":{"x":300},"b":{"x":300,"y":190},"roof":{"knee":true}},
              {"id":"C","levelId":"L","a":{"x":300,"y":190},"b":{"y":190}},
              {"id":"D","levelId":"L","a":{"y":190},"b":{}}]
        }"#,
        )
        .unwrap();
        let lib = PlanRef::empty();
        let stamp = drawing.view().stamp(0);
        let walls = drawing.view().field(c"walls").stamp(0);
        let state = BuildRoof::capture(drawing.view(), 0).unwrap();
        let mut draft = state.initialize().unwrap();
        draft.edit().set_text(c"style", c"gable");
        let preview = state.example(lib, draft.view()).unwrap();
        assert!(preview.valid && !preview.fallback);
        assert_eq!(preview.changed_walls, 0);
        assert!(state.wall_review(preview.work.view()).is_empty());
        assert_eq!(preview.work.view().field(c"walls").stamp(0), walls);
        let roofs = preview.work.view().field(c"roofPlanes");
        assert_eq!(roofs.count(), 2);
        assert!(roofs.children().all(|row| row.num(c"pitch") == 8.));
        let mut update = draft.view().duplicate().unwrap();
        update.edit().set_flag(c"_writeWalls", true);
        let review = state.example(lib, update.view()).unwrap();
        assert_eq!(review.changed_walls, 3);
        assert_eq!(state.wall_review(review.work.view()).len(), 4);
        assert!(review
            .work
            .view()
            .field(c"walls")
            .at(1)
            .field(c"roof")
            .flag(c"knee"));
        assert!(review.work.view().field(c"roofPlanes").same_value(roofs));
        assert_eq!(drawing.view().stamp(0), stamp);

        let settings = state.finish(draft);
        drawing.edit().field(c"settings").merge(settings.draft);
        assert!(rebuild_planes(lib, drawing.edit(), &settings.style).built);
        assert_eq!(drawing.view().field(c"walls").stamp(0), walls);
        assert_eq!(drawing.view().field(c"roofPlanes").count(), 2);
        let state = BuildRoof::capture(drawing.view(), 0).unwrap();
        let mut use_walls = state.initialize().unwrap();
        use_walls.edit().set_text(c"style", c"keep");
        let options = state.finish(use_walls);
        assert!(options.build);
        drawing.edit().field(c"settings").merge(options.draft);
        assert!(rebuild_planes(lib, drawing.edit(), &options.style).built);
        assert!(drawing
            .view()
            .field(c"roofPlanes")
            .children()
            .any(|p| p.num(c"pitch") == 5.));
        assert_eq!(drawing.view().field(c"walls").stamp(0), walls);
    }

    #[test]
    fn native_style_can_be_part_of_the_wall_being_replaced() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
          "levels":[{"id":"L","kind":"floor","height":96}],"roofPlanes":[],"settings":{},"walls":[
          {"id":"A","levelId":"L","a":{},"b":{"x":140},"roof":{"style":"flat"}},
          {"id":"B","levelId":"L","a":{"x":140},"b":{"x":140,"y":80}},
          {"id":"C","levelId":"L","a":{"x":140,"y":80},"b":{"y":80}},
          {"id":"D","levelId":"L","a":{"y":80},"b":{}}]}"#,
        )
        .unwrap();
        let name = drawing
            .view()
            .field(c"walls")
            .at(0)
            .field(c"roof")
            .text(c"style")
            .as_ptr()
            .cast_mut();
        let mut fallback = true;
        // The native contract permits reading the style before the first edit.
        assert!(unsafe { rebuild_roofs(drawing.as_mut_ptr(), name, &mut fallback) });
        assert!(!fallback);
        let rows = drawing.view().field(c"roofPlanes");
        assert_eq!(rows.count(), 1);
        assert_eq!(rows.at(0).number(c"pitch", -1.), 0.);
        let copy = rows.duplicate().unwrap();
        let status = rebuild_planes(PlanRef::empty(), drawing.edit(), c"keep");
        assert!(status.built && !status.fallback);
        assert!(drawing.view().field(c"roofPlanes").same_value(copy.view()));
    }

    #[test]
    fn generated_plane_keys_keep_byte_limits_stage_and_collision_suffixes() {
        let mut planes = json::Owned::empty_array();
        let name = std::ffi::CString::new(format!("{}éfinish", "a".repeat(459))).unwrap();
        let edge = RoofEdge {
            a: v(0., -3.),
            b: v(7., -5.),
            ..RoofEdge::default()
        };
        let key = plane_id(planes.view(), c"L", &name, edge, 1);
        assert_eq!(key.to_str().unwrap(), format!("rf_{}_u1", "a".repeat(459)));
        planes.edit().append_object().set_text(c"id", &key);
        for suffix in [2, 3] {
            let id = plane_id(planes.view(), c"L", &name, edge, 1);
            assert_eq!(
                id.to_str().unwrap(),
                format!("{}_{suffix}", key.to_str().unwrap())
            );
            planes.edit().append_object().set_text(c"id", &id);
        }
        assert_eq!(
            plane_id(planes.view(), c"L", c"", edge, 0).as_c_str(),
            c"rf_L_4_-4"
        );
        assert_eq!(roof_cover(PlanRef::empty(), 1.99), c"roof-membrane-white");
        assert_eq!(roof_cover(PlanRef::empty(), 2.), c"roof-shingle-charcoal");
    }

    #[test]
    fn incomplete_solver_input_leaves_the_output_unmodified() {
        let draft = Draft {
            drawing: PlanRef::empty(),
            level: PlanRef::empty(),
            edges: vec![],
            sources: vec![],
        };
        let mut planes = json::Owned::empty_array();
        let mut q = [v(0., 0.), v(10., 0.), v(0., 10.)];
        let invalid = RoofFace {
            edge: -1,
            normal: v(0., 1.),
            pitch: 6.,
            offset: 0.,
            start: 0.,
            stage: 0,
        };
        assert!(!draft.make_face(&mut planes.edit(), invalid, &mut q, &[]));
        assert!(!draft.flat_region(&mut planes.edit()));
        assert_eq!(planes.view().count(), 0);
        assert!(edge_offset(&q, &[0., 0.]).is_none());
    }

    #[test]
    fn roof_picking_prefers_closer_corners_and_never_overwrites_on_a_miss() {
        let mut pick = PlanePick::new(v(21.2, 3.), 10.);
        pick.consider(v(0., 0.), v(50., 0.));
        assert_eq!(dist(pick.point.unwrap(), v(21., 0.)), 0.);
        pick.consider(v(25., 8.), v(50., 0.));
        pick.consider(v(0., 3.), v(50., 3.));
        assert_eq!(dist(pick.point.unwrap(), v(25., 8.)), 0.);
        pick.consider(v(21., 3.), v(50., 0.));
        assert_eq!(dist(pick.point.unwrap(), v(21., 3.)), 0.);
        let mut out = v(82., 53.);
        // The test editor has an empty graph. A miss leaves the output intact.
        unsafe {
            assert!(!plane_snap(v(0., 0.), true, &mut out));
            assert!(!plane_snap(v(0., 0.), false, std::ptr::null_mut()));
        }
        assert_eq!(dist(out, v(82., 53.)), 0.);
    }

    #[test]
    fn roof_snap_and_coverage_use_only_walls_still_in_the_drawing() {
        let drawing = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"L"}],"walls":[
            {"levelId":"L","a":{"x":0,"y":0},"b":{"x":100,"y":0},"thickness":6},
            {"levelId":"L","a":{"x":100,"y":0},"b":{"x":100,"y":60},"thickness":6},
            {"levelId":"L","a":{"x":100,"y":60},"b":{"x":0,"y":60},"thickness":6},
            {"levelId":"L","a":{"x":0,"y":60},"b":{"x":0,"y":0},"thickness":6}
            ]}"#,
        )
        .unwrap();
        let lib = PlanRef::empty();
        let faces = DetectedFaces::new(drawing.view(), c"L");
        let graph = FaceView::detected(&faces);
        let edges = plan_borders(lib, drawing.view(), graph, false);
        assert_eq!(edges.len(), 4);
        assert!(plan_borders(lib, lib, graph, false).is_empty());
        let q = v(-2., -2.);
        assert_eq!(
            dist(PlanePick::new(q, 8.).roof(&edges).unwrap(), v(-3., -3.)),
            0.
        );
        assert_eq!(
            dist(PlanePick::new(q, 8.).ceiling(graph).unwrap(), v(3., 3.)),
            0.
        );
        assert_eq!(roof_coverage(lib, drawing.view(), 0), 106. * 66.);
        for i in [i32::MIN, -1, 1, i32::MAX] {
            assert_eq!(roof_coverage(lib, drawing.view(), i), 0.);
        }
    }

    fn test_walls(mut plan: PlanEdit<'_>, floor: &CStr, corners: &[(f64, f64)]) {
        let mut walls = plan.ensure_array(c"walls");
        for (i, &(x, y)) in corners.iter().enumerate() {
            let (bx, by) = corners[(i + 1) % corners.len()];
            let mut wall = json::Owned::empty_object();
            let id = CString::new(format!("w{}", walls.view().count())).unwrap();
            wall.edit().set_text(c"id", &id);
            wall.edit().set_text(c"levelId", floor);
            wall.edit().set_point(c"a", v(x, y));
            wall.edit().set_point(c"b", v(bx, by));
            wall.edit().set_number(c"thickness", 6.);
            wall.edit().set_number(c"height", 96.);
            walls.append_owned(wall);
        }
    }

    #[test]
    fn a_partition_near_an_exterior_wall_does_not_open_the_upper_roof_outline() {
        let mut plan = json::Owned::from_bytes(br#"{"roofPlanes":[],"settings":{"roofPitch":8},
            "levels":[{"id":"L","kind":"floor","height":96},{"id":"U","kind":"floor","height":96,"elevation":108}]}"#).unwrap();
        test_walls(
            plan.edit(),
            c"L",
            &[(0., 0.), (400., 0.), (400., 300.), (0., 300.)],
        );
        test_walls(
            plan.edit(),
            c"U",
            &[(60., 60.), (300., 60.), (300., 220.), (60., 220.)],
        );
        let stub = json::Owned::from_bytes(
            br#"{"id":"partition","levelId":"U","thickness":4.5,
            "a":{"x":60,"y":65.5},"b":{"x":96,"y":65.5}}"#,
        )
        .unwrap();
        plan.edit().field(c"walls").append_owned(stub);
        let lib = PlanRef::empty();
        assert_eq!(roof_coverage(lib, plan.view(), 1), 246. * 166.);
        for ignore in [false, true] {
            plan.edit()
                .field(c"settings")
                .set_flag(c"roofIgnoreTopFloor", ignore);
            let status = rebuild_planes(lib, plan.edit(), c"keep");
            assert!(status.built && !status.fallback);
            let lower = roof_above(plan.view(), c"L", v(150., 100.), None);
            let upper = roof_above(plan.view(), c"U", v(150., 100.), None);
            assert_eq!(lower.is_null(), !ignore);
            assert_eq!(upper.is_null(), ignore);
            assert!(plan
                .view()
                .field(c"roofPlanes")
                .children()
                .all(|p| p.num(c"pitch") == 8.));
        }
    }

    #[test]
    fn recessed_upper_floor_leaves_full_coverage_only_outside_its_walls() {
        let mut plan = json::Owned::from_bytes(br#"{"roofPlanes":[],"settings":{"roofPitch":8},
            "levels":[{"id":"L","kind":"floor","height":96},{"id":"U","kind":"floor","height":96,"elevation":108}]}"#).unwrap();
        // The lower hip intersects the inside corner of this L-shaped storey.
        test_walls(
            plan.edit(),
            c"L",
            &[(3., 3.), (397., 3.), (397., 317.), (3., 317.)],
        );
        test_walls(
            plan.edit(),
            c"U",
            &[
                (38., 109.),
                (38., 253.),
                (232., 253.),
                (232., 179.),
                (112., 179.),
                (112., 109.),
            ],
        );
        let status = rebuild_planes(PlanRef::empty(), plan.edit(), c"keep");
        assert!(status.built && !status.fallback);
        let mut area = 0.;
        for plane in plan
            .view()
            .field(c"roofPlanes")
            .children()
            .filter(|r| r.is(c"levelId", c"L"))
        {
            assert_eq!(plane.num(c"pitch"), 8.);
            area += ring_signed_area(plane.field(c"outline"));
            for cut in plane.field(c"cutouts").children() {
                area -= ring_signed_area(cut);
            }
        }
        let upper = 200. * 150. - 120. * 70.;
        assert!(
            (area - ((400. + 36.) * (320. + 36.) - upper)).abs() < 0.01,
            "{area}"
        );
        for (pt, covered) in [
            (v(28., 140.), true),
            (v(70., 140.), false),
            (v(160., 140.), true),
            (v(160., 220.), false),
        ] {
            assert_eq!(!roof_above(plan.view(), c"L", pt, None).is_null(), covered);
        }
    }

    #[test]
    fn gables_on_stepped_ends_with_short_returns_do_not_turn_into_hips() {
        let mut plan = json::Owned::from_bytes(
            br#"{"settings":{"roofPitch":8},"roofPlanes":[],
            "levels":[{"id":"L","kind":"floor","height":96}]}"#,
        )
        .unwrap();
        test_walls(
            plan.edit(),
            c"L",
            &[
                (0., 0.),
                (400., 0.),
                (400., 60.),
                (424., 60.),
                (424., 170.),
                (400., 170.),
                (400., 240.),
                (0., 240.),
                (0., 170.),
                (-24., 170.),
                (-24., 60.),
                (0., 60.),
            ],
        );
        let status = rebuild_planes(PlanRef::empty(), plan.edit(), c"gable");
        assert!(status.built && !status.fallback);
        let ends: Vec<_> = plan
            .view()
            .field(c"walls")
            .children()
            .enumerate()
            .filter(|(_, wall)| wall.field(c"roof").flag(c"gable"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(ends, [3, 9]);
    }

    #[test]
    fn trimming_a_slope_can_leave_separate_parts_and_an_enclosed_opening() {
        let plane = json::Owned::from_bytes(
            br#"{"levelId":"L","baseHeight":96,"pitch":8,"up":{"y":1},
            "outline":[{},{"x":100},{"x":100,"y":100},{"y":100}]}"#,
        )
        .unwrap();
        let mut upper = Vec::new();
        for corners in [
            [(40., -5.), (40., 110.), (60., 110.), (60., -5.)],
            [(10., 25.), (10., 45.), (20., 45.), (20., 25.)],
        ] {
            let q = points(&corners);
            for i in 0..4 {
                upper.push(RoofEdge {
                    a: q[i],
                    b: q[(i + 1) % 4],
                    abut: true,
                    fixed: true,
                    ..Default::default()
                });
            }
        }
        let parts = trim_to_upper_floor(plane, &upper).unwrap();
        assert_eq!(parts.len(), 2);
        let mut plan = json::Owned::empty_object();
        let mut area = 0.;
        for part in parts {
            area += ring_signed_area(part.view().field(c"outline"));
            for hole in part.view().field(c"cutouts").children() {
                area -= ring_signed_area(hole);
            }
            plan.edit().ensure_array(c"roofPlanes").append_owned(part);
        }
        assert_eq!(area, 7800.);
        assert!(refresh_roof_openings(plan.edit()));
        for (pt, covered) in [
            (v(5., 35.), true),
            (v(15., 35.), false),
            (v(50., 35.), false),
            (v(80., 35.), true),
        ] {
            assert_eq!(!roof_above(plan.view(), c"L", pt, None).is_null(), covered);
        }
    }

    #[test]
    fn roof_edges_keep_owned_coordinates_and_only_borrow_their_floor() {
        let mut house = json::Owned::from_bytes(
            br#"{
          "levels":[{"id":"L1"},{"id":"L2"}],
          "roofPlanes":[
            {"id":"flat","levelId":"L1","outline":[{},{"x":16},{"x":16},{"y":12},{}]},
            {"id":"empty","levelId":"L1","outline":[{},{}]},
            {"id":"upper","levelId":"L2","outline":[{},{"x":10},{"y":4}]}]
        }"#,
        )
        .unwrap();
        let plan = house.view();
        let floor = plan.field(c"levels").at(0);
        let segments = roof_segments(plan, floor);
        assert_eq!(segments.len(), 3);
        assert!(segments
            .iter()
            .all(|e| e.plane.id() == c"flat" && e.other.is_null() && e.kind == RoofBoundary::Eave));
        assert_eq!(segments.iter().map(|e| e.span).sum::<f64>(), 48.);
        let mut output = null_mut();
        // SAFETY: the inputs and output slot stay live through the native
        // call. Only the CRT buffer is owned by this test.
        unsafe {
            assert_eq!(
                roof_lines(
                    plan.as_ptr().cast_mut(),
                    floor.as_ptr().cast_mut(),
                    &mut output
                ),
                3
            );
            assert!(!output.is_null());
            for (i, e) in segments.iter().enumerate() {
                let raw = output.add(i).read();
                assert_eq!(raw.plane, e.plane.as_ptr().cast_mut());
                assert_eq!(raw.span, e.span);
                assert_eq!(raw.kind, EDGE_EAVE);
            }
            free(output.cast());
            assert_eq!(roof_lines(null_mut(), null_mut(), null_mut()), 0);
            assert_eq!(roof_lines(null_mut(), null_mut(), &mut output), 0);
            assert!(output.is_null());
        }
        house
            .edit()
            .replace(c"roofPlanes", json::Owned::empty_array());
        assert!(roof_segments(house.view(), PlanRef::empty()).is_empty());
    }

    #[test]
    fn roof_edge_budget_applies_to_the_combined_outlines() {
        let repeated = "0,".repeat(ROOF_LINE_LIMIT - 4);
        let input = format!(
            r#"[{{"levelId":"A","outline":[{repeated}0]}},{{"levelId":"A","outline":[0,0,0]}},{{"levelId":"B","outline":[0,0,0]}}]"#
        );
        let mut planes = json::Owned::from_bytes(input.as_bytes()).unwrap();
        let level = json::Owned::from_bytes(br#"{"id":"A"}"#).unwrap();
        assert_eq!(
            roof_capacity(planes.view(), level.view()),
            Some(ROOF_LINE_LIMIT)
        );
        planes.edit().at(2).set_text(c"levelId", c"A");
        assert_eq!(roof_capacity(planes.view(), level.view()), None);
    }

    #[test]
    fn feature_keys_preserve_plane_override_and_roof_defaults() {
        let data=json::Owned::from_bytes(br#"{"roofFlushEave":true,"roofRidgeCaps":false,"gutters":false,"options":{"ridgeCaps":true}}"#).unwrap();
        let empty = PlanRef::empty();
        assert!(roof_feature(empty, empty, c"gutters"));
        assert!(roof_feature(empty, empty, c"ridgeCaps"));
        assert!(roof_feature(data.view(), empty, c"flushEave"));
        assert!(!roof_feature(data.view(), empty, c"ridgeCaps"));
        assert!(roof_feature(data.view(), data.view(), c"ridgeCaps"));
        assert!(!roof_feature(data.view(), empty, c"gutters"));
        assert!(!roof_feature(empty, empty, c""));
    }

    fn border(a: (f64, f64), b: (f64, f64), upper: bool) -> Border {
        Border {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            upper,
            ..Default::default()
        }
    }

    fn square(set: &mut Boundary, x0: f64, x1: f64, upper: bool) {
        let p = [(x0, 0.0), (x1, 0.0), (x1, 10.0), (x0, 10.0)];
        for i in 0..4 {
            add_edge(set, border(p[i], p[(i + 1) % 4], upper));
        }
    }

    fn twice_area(set: &Boundary) -> f64 {
        set.edge.iter().map(|e| cross(e.a, e.b)).sum()
    }

    #[test]
    fn line_cross_handles_parallel_and_nan() {
        let x = line_cross(v(0.0, 0.0), v(1.0, 0.0), v(5.0, -5.0), v(0.0, 1.0));
        assert_eq!(x.map(|p| (p.x, p.y)), Some((5.0, 0.0)));
        assert!(line_cross(v(0.0, 0.0), v(1.0, 0.0), v(0.0, 1.0), v(2.0, 0.0)).is_none());
        assert!(line_cross(v(f64::NAN, 0.0), v(1.0, 0.0), v(5.0, -5.0), v(0.0, 1.0)).is_none());
    }

    #[test]
    fn simplify_drops_duplicates_and_collinear_points() {
        let mut q = [
            v(0.0, 0.0),
            v(5.0, 0.0),
            v(10.0, 0.0),
            v(10.0, 10.0),
            v(10.0, 10.0),
            v(0.0, 10.0),
        ];
        let n = simplify(&mut q, 6);
        assert_eq!(n, 4);
        let got: Vec<(f64, f64)> = q[..4].iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        assert_eq!(simplify(&mut q, 0), 0);
    }

    #[test]
    fn boundary_skips_tiny_edges_and_caps_size() {
        let mut set = Boundary::new();
        add_edge(&mut set, border((0.0, 0.0), (0.0005, 0.0), false));
        assert_eq!(set.edge.len(), 0);
        for i in 0..BOUNDARY_LIMIT + 3 {
            add_edge(
                &mut set,
                border((i as f64, 0.0), (i as f64 + 1.0, 0.0), false),
            );
        }
        assert_eq!(set.edge.len(), BOUNDARY_LIMIT);
        assert!(set.overflow);
    }

    #[test]
    fn gable_extensions_only_use_original_walls_on_their_level() {
        let p = json::Owned::from_bytes(
            br#"{"id":"L","height":100,"gableLines":[
            {"levelId":"U","a":{"x":5,"y":-7},"b":{"x":35,"y":-7}},
            {"levelId":"L","a":{"x":5,"y":-7},"b":{"x":35,"y":-7}},
            {"levelId":"L","a":{"x":32,"y":-13},"b":{"x":10,"y":-13}},
            {"levelId":"L","a":{"x":5,"y":-2},"b":{"x":9,"y":-2}}
        ]}"#,
        )
        .unwrap();
        let mut b = Boundary::new();
        add_edge(&mut b, border((0., 0.), (40., 0.), false));
        gable_bumps(p.view(), p.view(), &mut b);
        assert_eq!(b.edge.len(), 9);
        assert!(b.edge[2].gable && b.edge[6].gable);
        assert_eq!((b.edge[6].a.x, b.edge[6].b.x), (10., 32.));
        assert_eq!((b.edge[6].line_depth, b.edge[6].bearing), (13., 100.));
    }

    #[test]
    fn next_loop_follows_shuffled_edges() {
        let mut set = Boundary::new();
        let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        for i in [0usize, 2, 1, 3] {
            add_edge(&mut set, border(p[i], p[(i + 1) % 4], false));
        }
        assert!(set.take_loop(usize::MAX, 4).is_none());
        let out = set.take_loop(0, 4).unwrap();
        assert_eq!(out.len(), 4);
        assert!(set.take_loop(0, 4).is_none());
        for (i, e) in out[..4].iter().enumerate() {
            assert_eq!((e.a.x, e.a.y), p[i]);
        }
        assert!(set.edge[..4].iter().all(|e| e.used));

        let mut open = Boundary::new();
        add_edge(&mut open, border(p[0], p[1], false));
        add_edge(&mut open, border(p[1], p[2], false));
        assert!(open.take_loop(0, 4).is_none());
        let mut short = Boundary::new();
        square(&mut short, 0.0, 10.0, false);
        assert!(short.take_loop(0, 2).is_none());
    }

    #[test]
    fn difference_removes_area_under_upper_story() {
        let mut all = Boundary::new();
        square(&mut all, 0.0, 10.0, false);
        let mut result = Boundary::new();
        assert!(difference(&all, &mut result));
        assert_eq!(result.edge.len(), 4);
        assert!((twice_area(&result) - 200.0).abs() < 1e-9);

        square(&mut all, 5.0, 10.0, true);
        let mut result = Boundary::new();
        assert!(difference(&all, &mut result));
        assert_eq!(result.edge.len(), 4);
        assert!((twice_area(&result) - 100.0).abs() < 1e-9);
        assert!(region_inside(&all, v(2.0, 5.0)));
        assert!(!region_inside(&all, v(7.0, 5.0)));

        all.overflow = true;
        assert!(!difference(&all, &mut Boundary::new()));
    }

    #[test]
    fn bay_extensions_own_their_edges_across_a_wrap_and_restore_wall_order() {
        let mut drawing = json::Owned::from_bytes(
            br#"{"walls":[{},{},{},{"id":"side"},{"id":"front"},{"id":"back"},{},{}]}"#,
        )
        .unwrap();
        let p = [
            (0., 0.),
            (400., 0.),
            (400., 300.),
            (260., 300.),
            (240., 320.),
            (160., 320.),
            (140., 300.),
            (0., 300.),
        ];
        for mode in [c"extend", c"existing", c"rect"] {
            let mut ring = Vec::new();
            for i in 0..p.len() {
                let mut e = border(p[i], p[(i + 1) % p.len()], false);
                e.wall = Some(i as i32);
                ring.push(e);
                if (3..=5).contains(&i) {
                    drawing
                        .edit()
                        .field(c"walls")
                        .at(i as i32)
                        .ensure_object(c"roof")
                        .set_text(c"bayRoof", mode);
                }
            }
            ring.rotate_left(4);
            let bays = collapse_bays(drawing.view(), &mut ring);
            if mode == c"rect" {
                assert!(bays.is_empty());
                assert_eq!(ring.len(), 8);
                assert!(ring.iter().all(|e| e.a.x == e.b.x || e.a.y == e.b.y));
            } else {
                assert_eq!(ring.len(), 4);
                ring.clear();
                assert_eq!(bays.len(), 1);
                let bay = &bays[0];
                assert_eq!(bay.keep, mode == c"existing");
                assert_eq!(
                    bay.run
                        .iter()
                        .map(|e| e.wall(drawing.view()).id())
                        .collect::<Vec<_>>(),
                    [c"side", c"front", c"back"]
                );
                let mut planes=json::Owned::from_bytes(br#"[{"up":{"y":-1},"outline":[{"x":0,"y":0},{"x":400,"y":0},{"x":400,"y":300},{"x":0,"y":300}]}]"#).unwrap();
                assert!(bay
                    .extend_plane(drawing.view(), PlanRef::empty(), planes.edit(), 1)
                    .is_none());
                assert!(bay
                    .extend_plane(drawing.view(), PlanRef::empty(), planes.edit(), 0)
                    .is_some());
                let plane = planes.view().at(0);
                assert_eq!(plane.field(c"clipWalls").count(), 3);
                assert_eq!(
                    plane.field(c"outline").count(),
                    if bay.keep { 4 } else { 8 }
                );
            }
        }
    }

    #[test]
    fn wall_options_are_independent_across_a_joined_eave() {
        let mut drawing=json::Owned::from_bytes(br#"{"settings":{"roofPitch":7},"walls":[{"roof":{"knee":true}},{"roof":{"gable":true}},{},{},{}]}"#).unwrap();
        let mut source = Boundary::new();
        let p = [(0., 0.), (40., 0.), (100., 0.), (100., 40.), (0., 40.)];
        for i in 0..p.len() {
            let mut e = border(p[i], p[(i + 1) % p.len()], false);
            e.wall = Some(i as i32);
            add_edge(&mut source, e);
        }
        let mut ring = source.edge.clone();
        clean_loop(&mut ring, drawing.view());
        assert_eq!(ring.len(), 4);
        set_style(drawing.edit(), &ring, c"flat", &source);
        let walls = drawing.view().field(c"walls");
        assert!(walls.at(0).field(c"roof").flag(c"knee"));
        assert!(!walls.at(1).field(c"roof").has(c"knee"));
        assert!(walls
            .children()
            .all(|wall| wall.field(c"roof").number(c"pitch", -1.) == 0.));
        set_style(drawing.edit(), &ring, c"hip", &source);
        let walls = drawing.view().field(c"walls");
        assert!(walls.at(0).field(c"roof").flag(c"knee"));
        assert!(!walls.at(1).has(c"roof"));
    }

    #[test]
    fn clean_loop_merges_collinear_borders() {
        let mut ring = vec![
            border((0.0, 0.0), (4.0, 0.0), false),
            border((4.0, 0.0), (10.0, 0.0), false),
            border((10.0, 0.0), (10.0, 10.0), false),
            border((10.0, 10.0), (0.0, 10.0), false),
            border((0.0, 10.0), (0.0, 0.0), false),
        ];
        clean_loop(&mut ring, PlanRef::empty());
        assert_eq!(ring.len(), 4);
        assert_eq!((ring[0].a.x, ring[0].b.x), (0.0, 10.0));
        assert_eq!((ring[3].a.y, ring[3].b.y), (10.0, 0.0));
    }

    /* Repeatable pseudo-random numbers in 0..1. */
    struct Dice(u64);

    impl Dice {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn below(&mut self, n: usize) -> usize {
            ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
        }
    }

    // Fingerprints of the original roof calculations, including the ordering and
    // exact floating point values from the fixed input sequences below.
    fn record(state: &mut u64, value: u64) {
        *state = (*state ^ value).wrapping_mul(0x100000001b3);
    }

    fn bits(p: V) -> (u64, u64) {
        (p.x.to_bits(), p.y.to_bits())
    }

    fn points(list: &[(f64, f64)]) -> Vec<V> {
        list.iter().map(|&(x, y)| v(x, y)).collect()
    }

    fn tricky_rings() -> Vec<Vec<V>> {
        vec![
            /* Square, L shape, and a thin sliver. */
            points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
            points(&[
                (0.0, 0.0),
                (20.0, 0.0),
                (20.0, 8.0),
                (8.0, 8.0),
                (8.0, 20.0),
                (0.0, 20.0),
            ]),
            points(&[(0.0, 0.0), (100.0, 0.0), (100.0, 0.002), (0.0, 0.002)]),
            /* A repeated corner, a straight-through corner and a spike. */
            points(&[
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ]),
            points(&[
                (0.0, 0.0),
                (5.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ]),
            points(&[(0.0, 0.0), (10.0, 0.0), (5.0, 0.0), (5.0, 10.0)]),
            /* Nearly parallel sides, which push the crossing far away. */
            points(&[
                (0.0, 0.0),
                (1000.0, 0.0),
                (2000.0, 0.000001),
                (1000.0, 50.0),
            ]),
            /* Too few points to be a ring. */
            points(&[(3.0, 4.0)]),
            points(&[(0.0, 0.0), (10.0, 0.0)]),
            Vec::new(),
        ]
    }

    #[test]
    fn offset_ring_grows_a_square() {
        let q = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        let got: Vec<(f64, f64)> = offset_ring(&q, &[-2.0; 4])
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(
            got,
            [(-2.0, -2.0), (12.0, -2.0), (12.0, 12.0), (-2.0, 12.0)]
        );
        /* Only the bottom side moves. */
        let got: Vec<(f64, f64)> = offset_ring(&q, &[-3.0, 0.0, 0.0, 0.0])
            .iter()
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(got, [(0.0, -3.0), (10.0, -3.0), (10.0, 10.0), (0.0, 10.0)]);
        assert!(offset_ring(&[], &[]).is_empty());
    }

    #[test]
    fn offset_ring_matches_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(7);
        let mut rings = tricky_rings();
        for _ in 0..200 {
            let n = 3 + dice.below(9);
            rings.push(
                (0..n)
                    .map(|_| {
                        /* Snap to a coarse grid so repeats and straight runs turn up. */
                        v(
                            (dice.next() * 12.0).floor() * 5.0,
                            (dice.next() * 12.0).floor() * 5.0,
                        )
                    })
                    .collect(),
            );
        }
        for q in rings {
            let shift: Vec<f64> = q
                .iter()
                .map(|_| match dice.below(4) {
                    0 => 0.0,
                    1 => -12.0,
                    _ => dice.next() * 40.0 - 30.0,
                })
                .collect();
            let new = offset_ring(&q, &shift);
            for v in &new {
                record(&mut stamp, v.x.to_bits());
                record(&mut stamp, v.y.to_bits());
            }
        }
        assert_eq!(stamp, 0x3a4f8b35c4711065);
    }

    fn eave(a: (f64, f64), b: (f64, f64), overhang: f64, fixed: bool) -> RoofEdge {
        RoofEdge {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            overhang,
            fixed,
            ..Default::default()
        }
    }

    #[test]
    fn face_shifts_use_eave_and_fixed_edges() {
        /* Square house: sloped front eave, fixed (gable) right side. */
        let edges = [
            eave((0.0, 0.0), (10.0, 0.0), 2.0, false),
            eave((10.0, 0.0), (10.0, 10.0), 1.5, true),
            eave((10.0, 10.0), (0.0, 10.0), 2.0, false),
            eave((0.0, 10.0), (0.0, 0.0), 0.0, true),
        ];
        let face = RoofFace {
            normal: v(0.0, 1.0),
            pitch: 6.0,
            offset: 0.0,
            start: 0.0,
            edge: 0,
            stage: 0,
        };
        let q = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
        let shift = face_shifts(&face, &edges[0], &q, &edges);
        /* Eave out by 2, gable side out by 1.5, ridge and the zero-overhang side stay. */
        assert_eq!(shift, [-2.0, -1.5, 0.0, 0.0]);
        let ring = offset_ring(&q, &shift);
        let got: Vec<(f64, f64)> = ring.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, -2.0), (11.5, -2.0), (11.5, 5.0), (0.0, 5.0)]);
        /* An upper stage ignores the eave rule. */
        let upper = RoofFace { stage: 1, ..face };
        assert_eq!(
            face_shifts(&upper, &edges[0], &q, &edges),
            [0.0, -1.5, 0.0, 0.0]
        );
        assert!(face_shifts(&face, &edges[0], &[], &edges).is_empty());
    }

    #[test]
    fn face_shifts_match_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(11);
        for round in 0..300 {
            let count = 3 + dice.below(6);
            let grid = |dice: &mut Dice| (dice.next() * 8.0).floor() * 5.0;
            let edges: Vec<RoofEdge> = (0..count)
                .map(|_| {
                    let a = (grid(&mut dice), grid(&mut dice));
                    let b = (grid(&mut dice), grid(&mut dice));
                    eave(a, b, dice.next() * 4.0 - 1.0, dice.below(2) == 0)
                })
                .collect();
            let e = edges[dice.below(count)];
            let along = unit(sub(e.b, e.a));
            let face = RoofFace {
                normal: perp(along),
                pitch: 6.0,
                offset: dot(e.a, perp(along)),
                start: 0.0,
                edge: 0,
                stage: (round % 3 == 0) as i32,
            };
            /* Mix face corners on edge lines with stray ones. */
            let n = 3 + dice.below(6);
            let q: Vec<V> = (0..n)
                .map(|_| {
                    let t = edges[dice.below(count)];
                    match dice.below(3) {
                        0 => t.a,
                        1 => t.b,
                        _ => v(grid(&mut dice), grid(&mut dice)),
                    }
                })
                .collect();
            let new = face_shifts(&face, &e, &q, &edges);
            for v in &new {
                record(&mut stamp, v.to_bits());
            }
        }
        assert_eq!(stamp, 0xd07ca3d9e9ab204d);
    }

    #[test]
    fn flat_rings_split_outline_and_holes() {
        let mut edges = Vec::new();
        for (base, size) in [(0, 4), (4, 3)] {
            for t in 0..size {
                let mut e = eave((t as f64, base as f64), (0.0, 0.0), 1.0 + t as f64, false);
                e.next = if t + 1 == size { base } else { base + t + 1 };
                edges.push(e);
            }
        }
        let rings = flat_rings(&edges);
        assert_eq!(rings.len(), 2);
        assert_eq!((rings[0].0, rings[0].1.len()), (0, 4));
        assert_eq!((rings[1].0, rings[1].1.len()), (4, 3));
        assert_eq!(rings[0].2, [-1.0, -2.0, -3.0, -4.0]);
        assert_eq!((rings[1].1[2].x, rings[1].1[2].y), (2.0, 4.0));
        /* A ring that never closes runs to the end instead of off it. */
        edges[6].next = 99;
        assert_eq!(flat_rings(&edges)[1].1.len(), 3);
        assert!(flat_rings(&[]).is_empty());
    }

    #[test]
    fn primary_plane_finds_roots_and_shortens_paths() {
        let mut groups = vec![0, 0, 1, 2, 4];
        assert_eq!(primary_plane(&mut groups, 3), 0);
        assert_eq!(primary_plane(&mut groups, 4), 4);
        assert_eq!(groups, [0, 0, 1, 1, 4]);
    }

    fn square_seams(x0: f64, owner: i32) -> Vec<Seam> {
        let p = [(x0, 0.0), (x0 + 10.0, 0.0), (x0 + 10.0, 10.0), (x0, 10.0)];
        (0..4)
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % 4]);
                seam_of(v(a.0, a.1), v(b.0, b.1), owner)
            })
            .collect()
    }

    #[test]
    fn shared_sides_sort_together_and_merge() {
        /* Two squares side by side; the second is off by less than the seam grid. */
        let mut edges = square_seams(0.0, 0);
        edges.extend(square_seams(10.001, 1));
        sort_seams(&mut edges);
        let mut shared = 0;
        let mut i = 0;
        while i < edges.len() {
            let j = seam_run_end(&edges, i);
            if j - i == 2 {
                assert_ne!(edges[i].reverse, edges[i + 1].reverse);
                assert_ne!(edges[i].owner, edges[i + 1].owner);
                edges[i].internal = true;
                edges[i + 1].internal = true;
                shared += 1;
            } else {
                assert_eq!(j - i, 1);
            }
            i = j;
        }
        assert_eq!(shared, 1);
        for edge in edges.iter_mut() {
            edge.group = 0;
        }
        crt_sort(&mut edges, |a, b| a.group.cmp(&b.group));
        let mut loops = Boundary::new();
        let mut ring = vec![V::default(); ROOF_EDGES as usize];
        let size = merged_outline(&edges, &mut loops, &mut ring).unwrap();
        /* The two straight-through corners on the shared side are gone. */
        assert_eq!(size, 4);
        assert!((outline_area(&ring[..size]) - 200.0).abs() < 0.05);

        /* Nothing shared: no merge. A gap in the outline: no merge either. */
        let apart = square_seams(0.0, 0);
        assert!(merged_outline(&apart, &mut loops, &mut ring).is_none());
        let open: Vec<Seam> = edges
            .iter()
            .filter(|e| e.internal || e.a.y != 0.0 || e.b.y != 0.0)
            .copied()
            .collect();
        assert!(merged_outline(&open, &mut loops, &mut ring).is_none());
    }

    #[test]
    fn nest_rings_picks_smallest_holder() {
        let mut ordered = Vec::new();
        let mut rings = Vec::new();
        let mut add = |lo: f64, hi: f64, hole: bool| {
            let mut p = vec![(lo, lo), (hi, lo), (hi, hi), (lo, hi)];
            if hole {
                p.reverse();
            }
            rings.push(RegionRing {
                start: ordered.len() as i32,
                n: 4,
                parent: -1,
                area: (hi - lo) * (hi - lo) * if hole { -1.0 } else { 1.0 },
            });
            for i in 0..4 {
                ordered.push(border(p[i], p[(i + 1) % 4], false));
            }
        };
        add(0.0, 100.0, false);
        add(40.0, 60.0, true);
        add(30.0, 70.0, false);
        add(200.0, 210.0, true);
        let mut q = vec![V::default(); ROOF_EDGES as usize];
        nest_rings(&mut rings, &ordered, &mut q);
        let parents: Vec<i32> = rings.iter().map(|r| r.parent).collect();
        assert_eq!(parents, [-1, 2, -1, -1]);
    }

    fn opposing_planes(start: f64, end: f64, skew: f64) -> json::Owned {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "settings":{"roofPitch":8},"levels":[{"id":"L","height":96}],"roofPlanes":[]
        }"#,
        )
        .unwrap();
        let mut preset = app().roof_preset.get();
        preset.pitch_set = false;
        preset.overhang_set = false;
        for (id, a, b, reach) in [
            (c"A", v(0., 0.), v(600., 0.), 117.),
            (c"B", v(end, 240. + skew), v(start, 240.), 120.),
        ] {
            let q = add(a, mul(perp(unit(sub(b, a))), reach));
            let mut plane = manual_plane(plan.view(), 0, preset, false, a, b, q).unwrap();
            plane.edit().set_text(c"id", id);
            plan.edit().field(c"roofPlanes").append_owned(plane);
        }
        plan
    }

    fn specified_ridge(plan: PlanRef<'_>, plane: PlanRef<'_>) -> f64 {
        let lookup = SurfaceLookup {
            library: PlanRef::empty(),
            plan,
            loaded: PlanRef::empty(),
        };
        RoofEdit::new(lookup, plane, false, c"baseline")
            .unwrap()
            .values
            .view()
            .num(c"ridge")
    }

    #[test]
    fn one_join_aligns_both_manual_ridges_in_either_order() {
        for skew in [0., 5.] {
            for first in [0, 1] {
                let mut plan = opposing_planes(0., 600., skew);
                let rows = plan.view().field(c"roofPlanes");
                let a = rows.at(first);
                let b = rows.at(1 - first);
                let base = a.num(c"baseHeight");
                assert_eq!(base, b.num(c"baseHeight"));
                let initial =
                    (specified_ridge(plan.view(), a) - specified_ridge(plan.view(), b)).abs();
                assert!((initial - 2.).abs() < 0.001);
                let pick = if first == 0 {
                    v(592., 230.)
                } else {
                    v(6., 12.)
                };
                let join = RoofJoin::prepare(a, b, pick, None).unwrap();
                let (feedback, warn) = join.feedback(LengthFormat::of(plan.view()));
                assert!(
                    !warn
                        && feedback.contains(if skew == 0. {
                            "Heights match"
                        } else {
                            "slopes"
                        })
                );
                assert!(join.apply(plan.edit(), first, 1 - first));
                let rows = plan.view().field(c"roofPlanes");
                let (a, b) = (rows.at(0), rows.at(1));
                assert!(rows
                    .children()
                    .all(|p| p.num(c"pitch") == 8. && p.num(c"baseHeight") == base));
                assert!(
                    (specified_ridge(plan.view(), a) - specified_ridge(plan.view(), b)).abs()
                        < 1e-8
                );
                let shared: Vec<_> = a
                    .field(c"outline")
                    .children()
                    .map(PlanRef::xy)
                    .filter(|&pt| {
                        b.field(c"outline")
                            .children()
                            .any(|q| dist(pt, q.xy()) < 1e-8)
                    })
                    .collect();
                assert_eq!(shared.len(), 2);
                for pt in shared {
                    assert!((roof_elevation(a, pt) - roof_elevation(b, pt)).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn partial_joins_report_unmatched_lengths_and_disjoint_joins_leave_both_planes_alone() {
        let mut plan = opposing_planes(0., 540., 5.);
        let rows = plan.view().field(c"roofPlanes");
        let join = RoofJoin::prepare(rows.at(0), rows.at(1), v(300., 130.), None).unwrap();
        let (text, warn) = join.feedback(LengthFormat::of(plan.view()));
        assert!(
            warn && text.contains("extends") && text.contains("highest points"),
            "{text}"
        );
        assert!(join.apply(plan.edit(), 0, 1));
        let segments = roof_segments(plan.view(), plan.view().field(c"levels").at(0));
        assert_eq!(segments.iter().filter(|e| !e.other.is_null()).count(), 1);
        let mut plan = opposing_planes(120., 360., 0.);
        let rows = plan.view().field(c"roofPlanes");
        let join = RoofJoin::prepare(rows.at(1), rows.at(0), v(180., 60.), None).unwrap();
        assert_eq!(join.unmatched, 240.);
        assert!(join.apply(plan.edit(), 1, 0));
        let segments = roof_segments(plan.view(), plan.view().field(c"levels").at(0));
        let ridge = segments
            .iter()
            .find(|e| e.kind == RoofBoundary::Ridge)
            .unwrap();
        assert!((ridge.span - 240.).abs() < 1e-8);
        let rows = plan.view().field(c"roofPlanes");
        assert!(RoofJoin::prepare(rows.at(0), rows.at(1), v(180., 190.), None).is_ok());
        let plan = opposing_planes(630., 920., 0.);
        let stamp = plan.view().stamp(0);
        let rows = plan.view().field(c"roofPlanes");
        let result = RoofJoin::prepare(rows.at(0), rows.at(1), v(660., 140.), None);
        assert!(matches!(result, Err(JoinError::Gap(gap)) if (gap - 30.).abs() < 1e-8));
        assert_eq!(stamp, plan.view().stamp(0));
    }

    #[test]
    fn invalid_height_and_short_join_inputs_leave_the_plane_unchanged() {
        let mut plane=json::Owned::from_bytes(br#"{"levelId":"L","baseA":{},"up":{"y":1},
        "pitch":6,"baseHeight":120,"thickness":12,"outline":[{},{"x":100},{"x":100,"y":40},{"y":40}]}"#).unwrap();
        let before = plane.view().duplicate().unwrap();
        for value in [f64::NAN, f64::INFINITY, -2., 121.] {
            assert!(!change_height(
                plane.edit(),
                RoofReference::Pitch,
                value,
                RoofReference::Ridge
            ));
        }
        let mut parallel = before.view().duplicate().unwrap();
        assert!(matches!(
            RoofJoin::prepare(plane.view(), parallel.view(), v(40., 40.), None),
            Err(JoinError::Parallel)
        ));
        parallel.edit().set_point(c"up", v(0., -1.));
        parallel.edit().set_point(c"baseA", v(100., 120.));
        parallel
            .edit()
            .replace(c"outline", owned_ring([v(2., 3.), v(4., 5.)]));
        assert!(
            RoofJoin::prepare(plane.view(), parallel.view(), v(40., 40.), Some(v(2., 3.))).is_err()
        );
        assert!(RoofJoin::prepare(plane.view(), parallel.view(), v(40., 40.), None).is_err());
        assert!(slide_side(&mut [], v(0., 0.), v(0., 0.), v(1., 0.)).is_none());
        assert!(plane.view().same_value(before.view()));
    }

    #[test]
    fn slide_side_moves_nearest_side_only() {
        let square = points(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        let mut q = square.clone();
        /* Pull the right side out to x = 15. */
        assert!(slide_side(&mut q, v(11.0, 5.0), v(15.0, 0.0), v(0.0, 1.0)).is_some());
        let got: Vec<(f64, f64)> = q.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(got, [(0.0, 0.0), (15.0, 0.0), (15.0, 10.0), (0.0, 10.0)]);
        /* A skewed target line still follows the neighbouring sides. */
        let mut q = square.clone();
        assert!(slide_side(&mut q, v(11.0, 5.0), v(12.0, 0.0), v(1.0, 5.0)).is_some());
        assert_eq!((q[1].x, q[1].y, q[2].x, q[2].y), (12.0, 0.0, 14.0, 10.0));
        /* Parallel to the neighbours, past the far side, or far too big. */
        let mut q = square.clone();
        assert!(slide_side(&mut q, v(11.0, 5.0), v(15.0, 0.0), v(1.0, 0.0)).is_none());
        let mut q = square.clone();
        assert!(slide_side(&mut q, v(11.0, 5.0), v(-5.0, 0.0), v(0.0, 1.0)).is_none());
        let mut q = square.clone();
        assert!(slide_side(&mut q, v(11.0, 5.0), v(900.0, 0.0), v(0.0, 1.0)).is_none());
        /* On a triangle both ends slide toward the opposite corner. */
        let mut q = points(&[(0.0, 0.0), (20.0, 0.0), (10.0, 10.0)]);
        assert!(slide_side(&mut q, v(10.0, -1.0), v(0.0, 4.0), v(1.0, 0.0)).is_some());
        assert_eq!((q[0].x, q[0].y, q[1].x, q[1].y), (4.0, 4.0, 16.0, 4.0));
    }

    #[test]
    fn a_short_eave_cannot_grow_a_soffit_across_the_house() {
        let mut plan = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"L"}],
            "walls":[{"levelId":"L","a":{"x":-10,"y":501},"b":{"x":60,"y":501},"thickness":6}],
            "roofPlanes":[{"levelId":"L","pitch":8,"baseHeight":120,"baseA":{},"up":{"y":1},
                "outline":[{"y":-18},{"x":12,"y":-18},{"x":12,"y":30},{"y":30}]}]
        }"#,
        )
        .unwrap();
        let floor = plan.view().field(c"levels").at(0);
        let lines = roof_segments(plan.view(), floor);
        let eave = lines.iter().find(|e| e.kind == RoofBoundary::Eave).unwrap();
        assert!(eave.wall.is_null());
        assert_eq!(eave.overhang, 18.);
        assert!((eave.ha - 108.).abs() < 1e-6 && (eave.hb - 108.).abs() < 1e-6);

        let mut plane = plan.edit().into_field(c"roofPlanes").into_at(0);
        plane.set_point(c"baseA", v(-600., 0.));
        plane.field(c"outline").at(1).set_xy(v(12., -17.8));
        let lines = roof_segments(plan.view(), plan.view().field(c"levels").at(0));
        let eave = lines.iter().find(|e| e.kind == RoofBoundary::Eave).unwrap();
        let inner = sub(center_of(eave.a, eave.b), mul(eave.out, eave.overhang));
        assert!(inner.y.abs() < 1e-8);
    }

    fn gutter(a: (f64, f64), b: (f64, f64), height: f64) -> RoofSegment<'static> {
        let (a, b) = (v(a.0, a.1), v(b.0, b.1));
        RoofSegment {
            a,
            b,
            out: mul(perp(unit(sub(b, a))), -1.),
            ha: height,
            hb: height,
            gutter: true,
            ..Default::default()
        }
    }

    fn loop_of(p: &[(f64, f64)], height: f64) -> Vec<RoofSegment<'static>> {
        (0..p.len())
            .map(|i| gutter(p[i], p[(i + 1) % p.len()], height))
            .collect()
    }

    #[test]
    fn gutters_mitre_corners_and_place_downspouts() {
        let p = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut lines = loop_of(&p, 100.0);
        connect_gutters(&mut lines, 112.0);
        for (i, line) in lines.iter().enumerate() {
            /* Each end points along the corner bisector, away from the house. */
            let before = lines[(i + 3) % 4].out;
            let after = lines[(i + 1) % 4].out;
            assert_eq!(bits(line.ma), bits(add(before, line.out)));
            assert_eq!(bits(line.mb), bits(add(line.out, after)));
            assert!(line.gutter && line.down_b && !line.down_a);
        }

        /* An open run gets a downspout at each free end and square end cuts. */
        let mut open = loop_of(&p, 100.0);
        open.remove(3);
        open.swap(0, 2);
        connect_gutters(&mut open, 112.0);
        assert!(open[2].down_a && !open[2].down_b);
        assert!(open[0].down_b && !open[0].down_a);
        assert!(!open[1].down_a && !open[1].down_b);
        assert_eq!(bits(open[2].ma), bits(open[2].out));
        assert_eq!(bits(open[0].mb), bits(open[0].out));

        /* Eaves above the limit lose their gutter and do not join the run. */
        let mut mixed = loop_of(&p, 100.0);
        mixed[1].ha = 300.0;
        mixed[1].hb = 300.0;
        connect_gutters(&mut mixed, 112.0);
        assert!(!mixed[1].gutter && !mixed[1].down_a && !mixed[1].down_b);
        assert!(mixed[2].down_a && mixed[0].down_b);
        connect_gutters(&mut [], 0.0);
    }

    #[test]
    fn gutters_match_original_output() {
        let mut stamp = 0xcbf29ce484222325;
        let mut dice = Dice(23);
        for _ in 0..200 {
            let mut lines = Vec::new();
            for _ in 0..1 + dice.below(4) {
                /* Rectangles and L shapes at a few shared heights and spots. */
                let x = (dice.below(3) * 30) as f64;
                let y = (dice.below(2) * 30) as f64;
                let w = 10.0 + (dice.below(3) * 10) as f64;
                let height = 100.0 + (dice.below(3) as f64) * 0.4;
                let mut p = vec![(x, y), (x + w, y), (x + w, y + 20.0), (x, y + 20.0)];
                if dice.below(2) == 0 {
                    p.splice(
                        2..3,
                        [(x + w, y + 8.0), (x + 5.0, y + 8.0), (x + 5.0, y + 20.0)],
                    );
                }
                if dice.below(3) == 0 {
                    p.reverse();
                }
                lines.extend(loop_of(&p, height));
            }
            for line in lines.iter_mut() {
                match dice.below(8) {
                    0 => line.gutter = false,
                    1 => line.ha = 200.0,
                    2 => line.hb += 0.7,
                    _ => {}
                }
            }
            for i in (1..lines.len()).rev() {
                lines.swap(i, dice.below(i + 1));
            }
            lines.truncate(lines.len() - dice.below(3).min(lines.len() - 1));
            connect_gutters(&mut lines, 150.0);
            for line in &lines {
                for value in [line.ma.x, line.ma.y, line.mb.x, line.mb.y] {
                    record(&mut stamp, value.to_bits());
                }
                for flag in [line.gutter, line.down_a, line.down_b] {
                    record(&mut stamp, flag as u64);
                }
            }
        }
        assert_eq!(stamp, 0x4512ee3ec1ab7fc4);
    }

    #[test]
    fn gable_runs_only_change_the_checked_sections_and_keep_local_pitch() {
        let mut walls=json::Owned::from_bytes(br#"[{"a":{},"b":{"x":24},"roof":{"pitch":8,"extendDown":true}},{"a":{"x":48},"b":{"x":24},"roof":{"shedHigh":true}},{"a":{"x":24},"b":{"x":24,"y":8}}]"#).unwrap();
        assert!(connected_wall(walls.view().at(0), walls.view().at(1)));
        assert!(!connected_wall(walls.view().at(0), walls.view().at(2)));
        set_gable_run(walls.edit(), &[0, 1], true);
        assert!(walls.view().at(1).field(c"roof").flag(c"gable"));
        assert!(!walls.view().at(0).field(c"roof").has(c"extendDown"));
        assert!(!walls.view().at(2).has(c"roof"));
        set_gable_run(walls.edit(), &[0, 1], false);
        assert!(!walls.view().at(1).has(c"roof"));
        assert_eq!(walls.view().at(0).field(c"roof").num(c"pitch"), 8.);
    }

    #[test]
    fn joined_gables_use_the_farthest_end_and_keep_opposite_sides_separate() {
        let span = |lo, hi, side| GableSpan {
            wall: PlanRef::empty(),
            opening: c"window",
            outside: v(0.0, side),
            lo,
            hi,
        };
        let spans = [
            span(0.0, 36.0, 1.0),
            span(2.0, 33.0, 1.0),
            span(42.0, 75.0, 1.0),
            span(55.0, 80.0, -1.0),
            span(86.1, 110.0, -1.0),
        ];
        let (joined, n) = joined_openings(&spans).unwrap();
        assert_eq!((n, joined.lo, joined.hi), (3, 0.0, 75.0));
        assert_eq!(joined_openings(&spans[n..]).unwrap().1, 1);
        assert!(joined_openings(&[]).is_none());
    }
}
