use crate::*;
use std::cell::Cell;
use std::ffi::{CStr, CString};
use std::rc::Rc;

mod edge;
mod move_steps;
pub(crate) use move_steps::*;

const MAX_CORNERS: i32 = 1024;
const MAX_PARTS: usize = 32768;
const MAX_ROWS: i32 = 32768;

/// One stretch of wall between two junctions, with the rooms beside it.
#[derive(Clone, Copy)]
struct Side<'a> {
    a: V,
    b: V,
    wall: PlanRef<'a>,
    left: i32,
    right: i32,
}

/// Geometry belongs to the detection pass. Resolve wall and room identities
/// in the plan instead of dereferencing addresses stored in the graph.
#[derive(Clone, Copy)]
struct DeckFaces<'p, 'g> {
    plan: PlanRef<'p>,
    graph: FaceView<'g>,
}

impl<'p, 'g> DeckFaces<'p, 'g> {
    fn side(self, edge: &Stretch) -> Side<'p> {
        Side {
            a: edge.a,
            b: edge.b,
            wall: self.plan.field(c"walls").resolve_child(edge.wall),
            left: edge.left,
            right: edge.right,
        }
    }
    fn sides(&self) -> impl Iterator<Item = Side<'p>> + '_ {
        self.graph.edges().iter().map(move |edge| self.side(edge))
    }
    fn has_deck_railing(self, room: i32) -> bool {
        self.graph
            .boundary(room)
            .any(|edge| self.side(edge).wall.is(c"kind", c"deck-railing"))
    }
}

/// One corner of a platform and the side that leaves it.
#[derive(Clone, Copy, Default)]
struct Edge {
    p: V,
    /// The side lies against the house.
    fixed: bool,
    /// Ends of the railing wall, when this side has steps to grade.
    steps: Option<(V, V)>,
}

fn corners(border: &[Edge]) -> Vec<V> {
    border.iter().map(|edge| edge.p).collect()
}

/// Release the arrays of a deck and reset it.
///
/// # Safety
/// `d` must point to a deck from this module whose arrays have not been
/// released through another copy.
#[no_mangle]
pub unsafe extern "C" fn free_deck(d: *mut Deck) {
    if d.is_null() {
        return;
    }
    free((*d).outline as *mut c_void);
    free((*d).parts as *mut c_void);
    free((*d).rails.runs as *mut c_void);
    (*d) = Deck::default();
}

fn supporting(w: PlanRef<'_>) -> bool {
    !w.is_null()
        && !w.is(c"kind", c"deck-railing")
        && !w.is(c"kind", c"railing")
        && !w.is(c"kind", c"divider")
        && !w.is(c"kind", c"slab-footing")
}

pub(crate) fn room_platform_kind<'a>(
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    tag: PlanRef<'a>,
) -> Option<&'a CStr> {
    if tag.is_null() {
        return None;
    }
    let name = room_use(library, plan, tag);
    (name == c"deck" || (name == c"porch" && tag.is(c"levelId", first_site_floor(plan).id())))
        .then_some(name)
}

#[no_mangle]
pub unsafe extern "C" fn is_platform(p: *mut Json, tag: *mut Json) -> bool {
    // SAFETY: the scene and both inputs are live for this query.
    let (library, plan, tag) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(tag),
        )
    };
    room_platform_kind(library, plan, tag).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn platform_height(p: *mut Json, tag: *mut Json) -> f64 {
    // SAFETY: the scene and both inputs are live for this query.
    let (library, plan, tag) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(tag),
        )
    };
    deck_elevation(tag, room_use(library, plan, tag))
}

pub(crate) fn deck_elevation(tag: PlanRef<'_>, kind: &CStr) -> f64 {
    let fallback = if kind == c"deck" { -7.5 } else { -1.0 };
    tag.field(c"deck").number(c"height", fallback)
}

pub(crate) fn default_surface(kind: &CStr) -> &'static CStr {
    if kind == c"patio" {
        c"concrete-broom"
    } else if kind == c"porch" {
        c"decking-composite-gray"
    } else {
        c"decking-composite-brown"
    }
}

#[no_mangle]
pub unsafe extern "C" fn deck_base_material(o: *mut Json) -> *mut i8 {
    default_surface(PlanRef::from_raw(o).text(c"kind"))
        .as_ptr()
        .cast_mut()
}

fn masonry(material: &CStr) -> bool {
    let name = material.to_bytes();
    let prefixes: [&[u8]; 6] = [
        b"pavers",
        b"flagstone",
        b"stone",
        b"tile",
        b"brick",
        b"slate",
    ];
    prefixes.iter().any(|prefix| name.starts_with(prefix))
        || name.windows(8).any(|part| part == b"concrete")
}

fn joist_depth(name: &CStr) -> f64 {
    match name.to_bytes() {
        b"2x6" => 5.5,
        b"2x10" => 9.25,
        b"2x12" => 11.25,
        _ => 7.25,
    }
}

/// Distance from a side to the house wall it runs along, if there is one.
fn house_offset(walls: PlanRef<'_>, level: &CStr, a: V, b: V) -> Option<f64> {
    let u = unit(sub(b, a));
    let len = dist(a, b);
    let mut best = fmin(12.0, len * 0.25);
    let mut result = None;
    for w in walls.children() {
        if !w.is(c"levelId", level) || !supporting(w) || fabs(cross(u, unit(w.direction()))) > 0.02
        {
            continue;
        }
        let d = cross(u, sub(w.point(c"a"), a));
        if fabs(d) > 0.5 && (d > 0.0 || fabs(d + w.num(c"thickness") * 0.5) > 1.5) {
            continue;
        }
        let s = dot(sub(w.point(c"a"), a), u);
        let t = dot(sub(w.point(c"b"), a), u);
        let overlap = fmin(len, fmax(s, t)) - fmax(0.0, fmin(s, t));
        if overlap > best {
            best = overlap;
            result = Some(d);
        }
    }
    result
}

fn intersection(a: V, dir: V, b: V, axis: V) -> V {
    let det = cross(dir, axis);
    if fabs(det) < 1e-07 {
        return b;
    }
    let p = add(a, mul(dir, cross(sub(b, a), axis) / det));
    if dist(p, b) > fmax(144.0, 10.0 * dist(a, b)) {
        b
    } else {
        p
    }
}

/// Keep edge ownership as the offset changes across a tee. Parallel edges
/// with unlike offsets need a short return at their junction. Without `jogs`
/// the result has one corner for each original corner.
fn move_border(border: &[Edge], offsets: &[f64], jogs: bool) -> Vec<Edge> {
    let n = border.len();
    let mut out = Vec::with_capacity(if jogs { 2 * n } else { n });
    for (i, &edge) in border.iter().enumerate() {
        let prev = (i + n - 1) % n;
        let u = unit(sub(edge.p, border[prev].p));
        let axis = unit(sub(border[(i + 1) % n].p, edge.p));
        let a = add(edge.p, mul(perp(u), offsets[prev]));
        let b = add(edge.p, mul(perp(axis), offsets[i]));
        if jogs && fabs(cross(u, axis)) < 1e-05 && dist(a, b) > 0.01 {
            out.push(Edge {
                p: a,
                ..Default::default()
            });
        }
        out.push(Edge {
            p: intersection(a, u, b, axis),
            ..edge
        });
    }
    out
}

fn inset(border: &[Edge], open: f64, house: f64) -> Vec<Edge> {
    let offsets: Vec<f64> = border
        .iter()
        .map(|edge| if edge.fixed { house } else { open })
        .collect();
    move_border(border, &offsets, false)
}

fn platform_border(faces: DeckFaces<'_, '_>, room: i32) -> Vec<Edge> {
    let boundary = faces.graph.boundary_edges(room);
    if !(3..=MAX_CORNERS as usize).contains(&boundary.len()) {
        return Vec::new();
    }
    let Some((border, offsets)) = boundary
        .iter()
        .map(|&k| {
            let (stretch, p, _) = faces.graph.directed(k)?;
            let side = faces.side(stretch);
            let w = side.wall;
            let fixed = supporting(w);
            let steps =
                w.is(c"kind", c"deck-railing") && w.field(c"deckRail").is(c"edge", c"steps");
            let half = if fixed { 0.5 } else { -0.5 };
            let offset = if w.is(c"kind", c"divider") {
                0.0
            } else {
                half * w.num(c"thickness")
            };
            let edge = Edge {
                p,
                fixed,
                steps: steps.then(|| (w.point(c"a"), w.point(c"b"))),
            };
            Some((edge, offset))
        })
        .collect::<Option<Vec<_>>>()
        .map(|items| items.into_iter().unzip::<_, _, Vec<_>, Vec<_>>())
    else {
        return Vec::new();
    };
    move_border(&border, &offsets, true)
}

fn legacy_border(plan: PlanRef<'_>, o: PlanRef<'_>) -> Vec<Edge> {
    let pts = o.field(c"pts");
    let walls = plan.field(c"walls");
    let level = o.text(c"levelId");
    let n = pts.count();
    if !(3..=MAX_CORNERS).contains(&n) {
        return Vec::new();
    }
    (0..n)
        .map(|i| {
            let p = pts.at(i).xy();
            let next = pts.at((i + 1) % n).xy();
            Edge {
                p,
                fixed: house_offset(walls, level, p, next).is_some(),
                steps: None,
            }
        })
        .collect()
}

/// Remove repeated corners, wind the outline the usual way and keep the steps
/// on the side they were drawn on.
fn repair_deck(o: &mut PlanEdit<'_>) {
    let pts = o.view().field(c"pts");
    let original = pts.count();
    if pts.is_null() || original > MAX_CORNERS {
        return;
    }
    let steps = o.view().field(c"steps");
    let drawn = (!steps.is_null()).then(|| steps.num(c"edge"));
    let has_steps = steps.kind() == OBJECT;
    let position = clamp(steps.number(c"at", 0.5), 0.0, 1.0);
    let mut edge = None;
    let mut q: Vec<V> = Vec::new();
    for i in 0..original {
        let x = pts.at(i).xy();
        if q.last().is_some_and(|&last| dist(last, x) <= 0.25) {
            continue;
        }
        if drawn == Some(i as f64) {
            edge = Some(q.len());
        }
        q.push(x);
    }
    while q.len() > 1 && dist(q[0], q[q.len() - 1]) <= 0.25 {
        q.pop();
    }
    let n = q.len();
    let reverse = outline_area(&q) < 0.0;
    if n as i32 != original || reverse {
        if reverse {
            q.reverse();
        }
        // SAFETY: the views of the old outline are finished. `put` copies the
        // name and takes ownership of the new list.
        unsafe { put(o.as_mut_ptr(), c"pts".as_ptr().cast_mut(), node(ARRAY)) };
        let mut pts = o.field(c"pts");
        for &p in &q {
            pts.append_object().set_xy(p);
        }
    }
    if !has_steps {
        return;
    }
    let Some(edge) = edge.filter(|&edge| edge < n && n >= 3) else {
        o.unset(c"steps");
        return;
    };
    let (edge, position) = if reverse {
        ((2 * n - 2 - edge) % n, 1.0 - position)
    } else {
        (edge, position)
    };
    let mut steps = o.field(c"steps");
    steps.set_number(c"edge", edge as f64);
    steps.set_number(c"at", position);
}

// Earlier Windows plans painted every platform through the decking slot.
// Keep the visible paint when moving it to the plan's floor or patio slot.

unsafe fn upgrade_paint(p: *mut Json, o: *mut Json, slot: *mut i8) {
    let paint: *mut i8 = surface_override(p, o, c"decking".as_ptr().cast_mut());
    if *paint != 0 && assign_surface(p, o, slot, paint) {
        assign_surface(p, o, c"decking".as_ptr().cast_mut(), null_mut::<i8>());
    }
}

/// An earlier room tag already marks this spot, to a hundredth of an inch.
fn repeated_tag(tags: PlanRef<'_>, index: i32) -> bool {
    let spot = |tag: PlanRef<'_>| {
        let p = tag.point(c"at");
        (round(p.x * 100.0), round(p.y * 100.0))
    };
    let tag = tags.at(index);
    (0..index)
        .map(|j| tags.at(j))
        .any(|other| other.is(c"levelId", tag.text(c"levelId")) && spot(tag) == spot(other))
}

#[no_mangle]
pub unsafe extern "C" fn normalize_decks(p: *mut Json, loading: bool) {
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    for i in (0..count(decks)).rev() {
        let o: *mut Json = at(decks, i);
        if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
            if !loading {
                erase(p, o);
                continue;
            }
            setstr(o, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
        }
        let kind = PlanRef::from_raw(o).text(c"kind");
        let patio = kind == c"patio";
        if !patio && kind != c"porch" && kind != c"deck" {
            PlanEdit::from_raw(o).set_text(c"kind", c"deck");
        }
        if loading && patio {
            upgrade_paint(p, o, c"surface".as_ptr().cast_mut());
        }
        repair_deck(&mut PlanEdit::from_raw(o));
        if PlanRef::from_raw(o).field(c"pts").count() < 3 {
            erase(p, o);
        }
    }
    if loading {
        for i in (0..count(tags)).rev() {
            let t: *mut Json = at(tags, i);
            if is_platform(p, t) {
                upgrade_paint(p, t, c"floor".as_ptr().cast_mut());
            }
            let tag = PlanRef::from_raw(t);
            if tag.is(c"type", c"deck")
                && tag.text(c"name").is_empty()
                && repeated_tag(PlanRef::from_raw(tags), i)
            {
                erase(p, t);
            }
        }
    }
    for k in 0..count(levels) {
        let l: *mut Json = at(levels, k);
        let rail = PlanRef::from_raw(walls)
            .children()
            .any(|w| w.is(c"kind", c"deck-railing") && w.is(c"levelId", PlanRef::from_raw(l).id()));
        if !rail {
            continue;
        }
        let mut f: Faces = detect(p, id(l));
        for j in 0..f.n {
            // This borrow ends before the room tag below is edited.
            let faces = DeckFaces {
                plan: PlanRef::from_raw(p),
                graph: FaceView::from_raw(&f),
            };
            let Room {
                area, label, tag, ..
            } = faces.graph.rooms()[j as usize];
            let mut t: *mut Json = tag;
            let kind = PlanRef::from_raw(t).text(c"type");
            if (!kind.is_empty() && kind != c"unspecified") || !faces.has_deck_railing(j) {
                continue;
            }
            if t.is_null() {
                if area < 144.0 || room_at(&raw mut f, label) != j {
                    continue;
                }
                let level = PlanRef::from_raw(l).id();
                let duplicate = PlanRef::from_raw(tags)
                    .children()
                    .any(|tag| tag.is(c"levelId", level) && dist(tag.point(c"at"), label) < 0.5);
                if duplicate {
                    continue;
                }
                t = create(p, c"roomTags".as_ptr().cast_mut(), id(l));
                setpt(t, c"at".as_ptr().cast_mut(), label);
            }
            PlanEdit::from_raw(t).set_text(c"type", c"deck");
        }
        free_faces(&raw mut f);
    }
}

fn local_at(u: V, axis: V, s: f64, t: f64) -> V {
    add(mul(u, s), mul(axis, t))
}

fn extent(border: &[Edge], u: V) -> Range1 {
    let empty = Range1 {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
    };
    border.iter().fold(empty, |r, edge| {
        let x = dot(edge.p, u);
        Range1 {
            lo: fmin(r.lo, x),
            hi: fmax(r.hi, x),
        }
    })
}

/// Lines through a concave outline can cross several bays. Half-open
/// endpoints keep a vertex on the scan line from being counted twice.
/// Most outlines are small enough to scan without an allocation.
pub(crate) fn scan_intervals(ring: &[V], u: V, axis: V, t: f64, visit: impl FnMut(Range1)) {
    let mut small = [0.0; 64];
    let mut large = Vec::new();
    let hits: &mut [f64] = if ring.len() <= small.len() {
        &mut small
    } else {
        large.resize(ring.len(), 0.0);
        &mut large
    };
    let mut m = 0;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let start = dot(a, axis);
        let end = dot(b, axis);
        if (start > t) != (end > t) {
            hits[m] = dot(a, u) + ((t - start) / (end - start)) * dot(sub(b, a), u);
            m += 1;
        }
    }
    let hits = &mut hits[..m];
    // Broken coordinates sort to the ends instead of upsetting the order.
    hits.sort_unstable_by(f64::total_cmp);
    hits.chunks_exact(2)
        .filter(|pair| pair[1] - pair[0] > 0.001)
        .map(|pair| Range1 {
            lo: pair[0],
            hi: pair[1],
        })
        .for_each(visit);
}

fn scan_into(ring: &[V], u: V, axis: V, t: f64, out: &mut Vec<Range1>) {
    out.clear();
    scan_intervals(ring, u, axis, t, |span| out.push(span));
}

/// Returns how many spans were written, up to `capacity`.
///
/// # Safety
/// `q` must hold `n` points and `out` must have room for `capacity` spans.
/// The output may be uninitialized.
#[no_mangle]
pub unsafe extern "C" fn line_intervals(
    q: *mut V,
    n: i32,
    u: V,
    axis: V,
    t: f64,
    out: *mut Range1,
    capacity: i32,
) -> i32 {
    if !(3..=8192).contains(&n) || capacity < 1 || q.is_null() || out.is_null() {
        return 0;
    }
    let mut spans = Vec::new();
    // SAFETY: read only the bounded input first. The two native arrays
    // may overlap, so finish collecting before writing any output.
    scan_intervals(
        unsafe { std::slice::from_raw_parts(q, n as usize) },
        u,
        axis,
        t,
        |span| {
            if spans.len() < capacity as usize {
                spans.push(span);
            }
        },
    );
    // SAFETY: at most capacity elements, from disjoint initialized storage.
    unsafe { std::ptr::copy_nonoverlapping(spans.as_ptr(), out, spans.len()) };
    spans.len() as i32
}

/// Boards run along the longest house side, or the longest side of all.
fn natural_direction(border: &[Edge]) -> V {
    let mut attached = false;
    let mut best = 0.0;
    let mut u = v(1.0, 0.0);
    for (edge, next) in border.iter().zip(border.iter().cycle().skip(1)) {
        if attached && !edge.fixed {
            continue;
        }
        let diff = sub(next.p, edge.p);
        let len = length(diff);
        if (!attached && edge.fixed) || len > best + 1e-06 {
            attached = edge.fixed;
            best = len;
            u = unit(diff);
        }
    }
    if u.x < -1e-08 || (fabs(u.x) < 1e-08 && u.y < 0.0) {
        mul(u, -1.0)
    } else {
        u
    }
}

fn baluster_style<'a>(cfg: PlanRef<'a>, key: &CStr) -> &'a CStr {
    let style = cfg.text(key);
    if style.is_empty() {
        c"balusters"
    } else {
        style
    }
}

/// One platform or railing, borrowing only plan data. All variable-length
/// geometry is owned here, independent of the temporary room graph.
pub(crate) struct DeckLayout<'a> {
    pub(crate) deck: Deck,
    pub(crate) owner: PlanRef<'a>,
    pub(crate) cfg: PlanRef<'a>,
    pub(crate) level: PlanRef<'a>,
    pub(crate) slot: &'static CStr,
    pub(crate) material: &'a CStr,
    pub(crate) joist_size: &'a CStr,
    pub(crate) beam_size: &'a CStr,
    pub(crate) outline: Vec<V>,
    pub(crate) parts: Vec<DeckPart>,
    pub(crate) rails: Rails<'a>,
}

impl<'a> DeckLayout<'a> {
    fn new(owner: PlanRef<'a>, cfg: PlanRef<'a>, level: PlanRef<'a>) -> Self {
        Self {
            deck: Deck::default(),
            owner,
            cfg,
            level,
            slot: c"",
            material: c"",
            joist_size: c"",
            beam_size: c"",
            outline: Vec::new(),
            parts: Vec::new(),
            rails: Rails::default(),
        }
    }
    pub(crate) fn height_at(&self, pos: V) -> f64 {
        if self.outline.is_empty() {
            return f64::NEG_INFINITY;
        }
        height_at(&self.outline, self.deck.top, &self.parts, pos)
    }

    /// Only a native caller needs a second copy in CRT storage.
    fn into_native(self) -> Deck {
        let mut d = self.deck;
        d.owner = self.owner.as_ptr().cast_mut();
        d.cfg = self.cfg.as_ptr().cast_mut();
        d.level = self.level.as_ptr().cast_mut();
        if !self.slot.is_empty() {
            d.surface_slot = self.slot.as_ptr().cast_mut();
            d.material = self.material.as_ptr().cast_mut();
            d.joist_size = self.joist_size.as_ptr().cast_mut();
            d.beam_size = self.beam_size.as_ptr().cast_mut();
        }
        d.outline = json::crt_copy(&self.outline);
        d.n = self.outline.len() as i32;
        d.parts = json::crt_copy(&self.parts);
        d.used = self.parts.len() as i32;
        d.cap = d.used;
        d.rails = self.rails.into_native();
        d
    }

    fn add_part(&mut self, type_: i32, q: [V; 4], z: f64, depth: f64, length: f64, slope: f64) {
        if self.parts.len() >= MAX_PARTS {
            self.deck.limited = true;
            return;
        }
        self.parts.push(DeckPart {
            q,
            z,
            depth,
            length,
            slope,
            type_,
        });
        self.deck.counts[type_ as usize] += 1;
        self.deck.lengths[type_ as usize] += length;
    }

    fn plank(&mut self, type_: i32, a: V, b: V, width: f64, top: f64, depth: f64, slope: f64) {
        if dist(a, b) < 0.01 || width <= 0.0 {
            return;
        }
        let off = mul(perp(unit(sub(b, a))), width * 0.5);
        let q = [sub(a, off), sub(b, off), add(b, off), add(a, off)];
        self.add_part(type_, q, top, depth, dist(a, b), slope);
    }

    fn pier(&mut self, kind: i32, p: V, u: V, size: f64, bottom: f64, top: f64) {
        let height = top - bottom;
        if height <= 0.01 {
            return;
        }
        let q = footprint_points(p, atan2(u.y, u.x), size, size);
        self.add_part(kind, q, top, height, height, 0.0);
    }

    /// One row of planks. Joints land on joists where they can.
    fn field_board(
        &mut self,
        lo: Range1,
        hi: Range1,
        (ya, yb): (f64, f64),
        spans: Range1,
        spacing: f64,
        limit: f64,
        row: i32,
    ) {
        let (u, axis, top) = (self.deck.u, self.deck.v, self.deck.top);
        let left = fmin(lo.lo, hi.lo);
        let right = fmax(lo.hi, hi.hi);
        self.deck.plank_length += (((lo.hi - lo.lo) + hi.hi) - hi.lo) * 0.5;
        let mut a = local_at(u, axis, lo.lo, ya);
        let mut b = local_at(u, axis, hi.lo, yb);
        if limit >= 24.0 && right - left > limit + 1e-06 {
            let mut x = left;
            let mut reach = limit * (1.0 - ((row % 3) as f64) / 3.0);
            while right - x > reach + 1e-06 && !self.deck.limited {
                let mut cut = x + reach;
                let joist = spans.lo + floor(((cut - spans.lo) + 1e-06) / spacing) * spacing;
                if joist > spans.lo && joist < spans.hi - 3.0 && joist > x + 12.0 {
                    cut = joist;
                }
                if cut <= fmax(lo.lo, hi.lo) + 1.0
                    || cut >= fmin(lo.hi, hi.hi) - 1.0
                    || cut >= right - 12.0
                    || cut <= x + 0.1
                {
                    break;
                }
                let q = [
                    a,
                    local_at(u, axis, cut - 0.0625, ya),
                    local_at(u, axis, cut - 0.0625, yb),
                    b,
                ];
                self.add_part(DK_PLANK, q, top, 1.0, dist(q[0], q[1]), 0.0);
                self.plank(
                    DK_JOINT,
                    local_at(u, axis, cut, ya),
                    local_at(u, axis, cut, yb),
                    0.125,
                    top,
                    0.0,
                    0.0,
                );
                a = local_at(u, axis, cut + 0.0625, ya);
                b = local_at(u, axis, cut + 0.0625, yb);
                x = cut;
                reach = limit;
            }
        }
        let q = [
            a,
            local_at(u, axis, lo.hi, ya),
            local_at(u, axis, hi.hi, yb),
            b,
        ];
        self.add_part(DK_PLANK, q, top, 1.0, dist(q[0], q[1]), 0.0);
    }

    fn lay_boards(&mut self, border: &[Edge], spans: Range1, spacing: f64) {
        let cfg = self.cfg;
        let borders = clamp(round(cfg.num(c"borderPlanks")), 0.0, 4.0) as i32;
        let no_house = cfg.option(c"noBorderAgainstWalls", true);
        let width = clamp(cfg.number(c"boardWidth", 5.5), 1.0, 120.0);
        let pitch = width + clamp(cfg.number(c"boardGap", 0.25), 0.0, 6.0);
        let n = border.len();
        let moved = |x: f64| inset(border, x, if no_house { 0.0 } else { x });
        let side = |i: usize| unit(sub(border[(i + 1) % n].p, border[i].p));
        for k in 0..borders {
            let outer = moved((k as f64) * pitch);
            let inner = moved((k as f64) * pitch + width);
            for i in 0..n {
                if no_house && border[i].fixed {
                    continue;
                }
                let j = (i + 1) % n;
                let q = [outer[i].p, outer[j].p, inner[j].p, inner[i].p];
                let u = side(i);
                if dot(sub(q[1], q[0]), u) < 0.25 || dot(sub(q[2], q[3]), u) < 0.25 {
                    continue;
                }
                let len = (dist(q[0], q[1]) + dist(q[2], q[3])) * 0.5;
                self.add_part(DK_BORDER, q, self.deck.top, 1.0, len, 0.0);
                self.deck.plank_length += len;
            }
        }
        let field = moved((borders as f64) * pitch);
        let ring = corners(&field);
        let shrunk = |i: usize| dot(sub(ring[(i + 1) % n], ring[i]), side(i)) < 0.25;
        if !(outline_area(&ring) > 1.0) || (borders != 0 && (0..n).any(shrunk)) {
            return;
        }
        let (u, axis) = (self.deck.u, self.deck.v);
        let rows = extent(&field, axis);
        let mut maxlen = cfg.num(c"maxPlankLength");
        if maxlen > 0.0 {
            maxlen = fmax(24.0, maxlen);
        }
        let (mut low, mut high, mut middle) = (Vec::new(), Vec::new(), Vec::new());
        let mut row = 0;
        let mut t = rows.lo;
        while t < rows.hi - 1e-06 && !self.deck.limited {
            if row >= MAX_ROWS || t + pitch <= t {
                self.deck.limited = true;
                break;
            }
            let end = fmin(t + width, rows.hi);
            if end - t < 1.0 {
                break;
            }
            scan_into(&ring, u, axis, t + 0.01, &mut low);
            scan_into(&ring, u, axis, end - 0.01, &mut high);
            scan_into(&ring, u, axis, (end + t) * 0.5, &mut middle);
            // Follow a slanted side only when all three lines find the same bays.
            let matching = low.len() == middle.len() && high.len() == middle.len();
            let (low, high) = if matching {
                (&low, &high)
            } else {
                (&middle, &middle)
            };
            for (&lo, &hi) in low.iter().zip(high) {
                if self.deck.limited {
                    break;
                }
                self.field_board(lo, hi, (t, end), spans, spacing, maxlen, row);
            }
            t += pitch;
            row += 1;
        }
    }

    /// Beams in one row can share a support where their ends meet. Parts are
    /// laid in rows, so only the latest ones need checking.
    fn has_support(&self, x: V) -> bool {
        for part in self.parts.iter().rev() {
            if part.type_ == DK_JOIST || part.type_ == DK_RIM {
                break;
            }
            if part.type_ != DK_FOOT && part.type_ != DK_POST {
                continue;
            }
            let center = mul(add(part.q[0], part.q[2]), 0.5);
            if dot(sub(x, center), self.deck.v) > 6.0 {
                break;
            }
            if dist(x, center) < 6.0 {
                return true;
            }
        }
        false
    }

    fn beam_supports(&mut self, a: V, b: V) {
        let (u, grade, post_width) = (self.deck.u, self.deck.grade, self.deck.post_width);
        let bottom = self.deck.beam_top - self.deck.beam_depth;
        let footings = self.cfg.option(c"footings", true);
        let posts = self.cfg.option(c"posts", true) && bottom > grade + 3.0;
        if !footings && !posts {
            return;
        }
        let spacing = fmax(24.0, self.cfg.number(c"postSpacing", 72.0));
        let len = dist(a, b);
        let offset = fmin(len * 0.5, post_width * 0.5 + 3.0);
        let span = len - 2.0 * offset;
        let n = clamp(ceil(span / spacing - 1e-09), 0.0, 4096.0) as i32;
        for j in 0..=n {
            if self.deck.limited {
                break;
            }
            let along = if n != 0 {
                (span * (j as f64)) / (n as f64)
            } else {
                0.0
            };
            let x = add(a, mul(u, offset + along));
            if self.has_support(x) {
                continue;
            }
            if footings {
                self.pier(DK_FOOT, x, u, 16.0, grade - 40.0, grade + 2.0);
            }
            if posts {
                self.pier(DK_POST, x, u, post_width, grade + 2.0, bottom);
            }
        }
    }

    fn platform_frame(&mut self, frame: &[Edge]) {
        let cfg = self.cfg;
        let (u, axis) = (self.deck.u, self.deck.v);
        let (joist_top, joist_depth) = (self.deck.joist_top, self.deck.joist_depth);
        let (beam_top, beam_depth) = (self.deck.beam_top, self.deck.beam_depth);
        let bounds = extent(frame, u);
        let cross0 = extent(frame, axis);
        let spacing = fmax(6.0, cfg.number(c"joistSpacing", 16.0));
        let beam_spacing = fmax(24.0, cfg.number(c"beamSpacing", 96.0));
        let mut attached = 0;
        let mut mean = 0.0;
        for (edge, next) in frame.iter().zip(frame.iter().cycle().skip(1)) {
            let (a, b) = (edge.p, next.p);
            if dist(a, b) < 1.0 {
                continue;
            }
            let inward = mul(perp(unit(sub(b, a))), 0.75);
            self.plank(
                if edge.fixed { DK_LEDGER } else { DK_RIM },
                add(a, inward),
                add(b, inward),
                1.5,
                joist_top,
                joist_depth,
                0.0,
            );
            if edge.fixed {
                mean += dot(mul(add(a, b), 0.5), axis);
                attached += 1;
            }
        }
        let ring = corners(frame);
        let mut spans = Vec::new();
        let mut row = 0;
        let mut x = bounds.lo + spacing;
        while x < bounds.hi - 3.0 && !self.deck.limited {
            if row >= MAX_ROWS || x + spacing <= x {
                self.deck.limited = true;
                break;
            }
            row += 1;
            scan_into(&ring, axis, u, x, &mut spans);
            for span in spans.iter().filter(|span| !(span.hi - span.lo < 4.0)) {
                let a = local_at(u, axis, x, span.lo + 1.5);
                let b = local_at(u, axis, x, span.hi - 1.5);
                self.plank(DK_JOIST, a, b, 1.5, joist_top, joist_depth, 0.0);
            }
            x += spacing;
        }
        if !cfg.option(c"beams", true) || !(beam_top - beam_depth > self.deck.grade - 6.0) {
            return;
        }
        let inset0 = fmin(
            clamp(cfg.number(c"beamEdgeOffset", 12.0), 0.0, 48.0),
            (cross0.hi - cross0.lo) / 4.0,
        );
        // The ledger carries the house side, so beams start from there.
        let house = attached != 0;
        let high = house && mean / (attached as f64) >= (cross0.lo + cross0.hi) * 0.5;
        let a = if !house {
            cross0.lo + inset0
        } else if high {
            cross0.hi
        } else {
            cross0.lo
        };
        let b = if high {
            cross0.lo + inset0
        } else {
            cross0.hi - inset0
        };
        let nb = clamp(ceil(fabs(b - a) / beam_spacing - 1e-09), 1.0, 4096.0) as i32;
        let width = 1.5 * (self.deck.plies as f64);
        for k in i32::from(house)..=nb {
            if self.deck.limited {
                break;
            }
            let t = a + ((b - a) * (k as f64)) / (nb as f64);
            scan_into(&ring, u, axis, t, &mut spans);
            for span in &spans {
                if self.deck.limited {
                    break;
                }
                if span.hi - span.lo < 12.0 {
                    continue;
                }
                let x = local_at(u, axis, span.lo + 0.75, t);
                let y = local_at(u, axis, span.hi - 0.75, t);
                self.plank(DK_BEAM, x, y, width, beam_top, beam_depth, 0.0);
                self.beam_supports(x, y);
            }
        }
    }

    fn deck_steps(&mut self, a: V, b: V, out: V) {
        let (top, grade) = (self.deck.top, self.deck.grade);
        let h = top - grade;
        let width = dist(a, b);
        if width < 18.0 || h <= 3.0 {
            return;
        }
        let count0 = clamp(ceil(h / 7.75 - 1e-09), 1.0, 512.0) as i32;
        let rise = h / (count0 as f64);
        let run0 = (11 * (count0 - 1)) as f64;
        let gap = clamp(self.cfg.number(c"boardGap", 0.25), 0.0, 3.0);
        let board = (11.0 - gap) * 0.5;
        let u = unit(sub(b, a));
        for k in 1..count0 {
            let z = top - (k as f64) * rise;
            if self.deck.slab {
                let off = mul(out, ((k as f64) - 0.5) * 11.0);
                let depth = (z - grade) + 4.0;
                self.plank(DK_STEP_BLOCK, add(a, off), add(b, off), 11.0, z, depth, 0.0);
                continue;
            }
            for j in [0.0, 1.0] {
                let pos = (((k - 1) * 11) as f64) + j * (board + gap) + (board + j) * 0.5;
                let off = mul(out, pos);
                self.plank(DK_STEP, add(a, off), add(b, off), board + j, z, 1.0, 0.0);
            }
        }
        if !self.deck.slab && count0 > 1 {
            let stringers = [1.5, width - 1.5, width * 0.5];
            for &s in &stringers[..if width > 40.0 { 3 } else { 2 }] {
                let p = add(a, mul(u, s));
                self.plank(
                    DK_STRINGER,
                    p,
                    add(p, mul(out, run0)),
                    1.5,
                    top - rise - 1.0,
                    7.25,
                    (-(run0 / 11.0)) * rise,
                );
            }
        }
        let shift = mul(out, run0 + 18.0);
        self.plank(
            DK_PAD,
            add(sub(a, mul(u, 6.0)), shift),
            add(add(b, mul(u, 6.0)), shift),
            36.0,
            grade + 0.5,
            4.5,
            0.0,
        );
    }

    /// Rails down both sides of the steps between `a` and `b`. `landing`
    /// supplies the rail height, with the platform height in
    /// `za`. Its `start` and `end` say whether the rails from `a` and from `b`
    /// need a newel at the top.
    fn stair_rails_to_grade(&mut self, a: V, b: V, out: V, landing: RailRun, style: &'a CStr) {
        let rise = landing.za - self.deck.grade;
        if rise <= 3.0 * 7.75 || dist(a, b) < 18.0 {
            return;
        }
        let steps = clamp(ceil(rise / 7.75 - 1e-09), 4.0, 512.0) as i32;
        let run = mul(out, (((steps - 1) * 11) as f64) + 7.75);
        for (p, newel) in [(a, landing.start), (b, landing.end)] {
            let rail = RailRun {
                a: p,
                b: add(p, run),
                zb: self.deck.grade,
                step: rise / (steps as f64),
                start: newel,
                end: true,
                ..landing
            };
            self.rails.add(rail, self.owner, Some(style));
        }
    }

    /// Where the steps leave a side, measured from its first corner.
    fn step_opening(&self, edge: &Edge, index: usize, u: V, len: f64, room: bool) -> (f64, f64) {
        if !(self.deck.top - self.deck.grade > 3.0) {
            return (0.0, 0.0);
        }
        if room {
            return edge.steps.map_or((0.0, 0.0), |(a, b)| {
                let s = dot(sub(a, edge.p), u);
                let t = dot(sub(b, edge.p), u);
                let lo = fmax(0.0, fmin(s, t)) + 2.25;
                (lo, fmin(len, fmax(s, t)) - 2.25)
            });
        }
        let steps = self.cfg.field(c"steps");
        if steps.kind() != OBJECT || steps.num(c"edge") != index as f64 {
            return (0.0, 0.0);
        }
        let width = fmin(steps.number(c"width", 48.0), len - 2.0);
        let mid = clamp(
            steps.number(c"at", 0.5) * len,
            width * 0.5,
            len - width * 0.5,
        );
        (mid - width * 0.5, mid + width * 0.5)
    }

    fn platform_edges(&mut self, border: &[Edge], frame: &[Edge], room: bool) {
        let cfg = self.cfg;
        let (top, grade) = (self.deck.top, self.deck.grade);
        let rails = (!room && cfg.option(c"railing", true)).then(|| inset(border, 2.25, 2.25));
        let style = baluster_style(cfg, c"railingStyle");
        let template = RailRun {
            za: top,
            zb: top,
            height: cfg.number(c"railingHeight", 36.0),
            ..Default::default()
        };
        let skirt = cfg.option(c"skirt", self.deck.porch) && !self.deck.slab && top - grade > 4.0;
        let skirt_top = self.deck.joist_top - self.deck.joist_depth - 0.5;
        for (i, edge) in border.iter().enumerate() {
            if self.deck.limited {
                break;
            }
            if edge.fixed {
                continue;
            }
            let j = (i + 1) % border.len();
            let (a, x) = (edge.p, border[j].p);
            let u = unit(sub(x, a));
            let out = mul(perp(u), -1.0);
            let len = dist(a, x);
            if len < 1.0 {
                continue;
            }
            let (lo, hi) = self.step_opening(edge, i, u, len, room);
            let open = hi - lo >= 18.0;
            if open {
                let from = add(a, mul(u, lo));
                let to = add(a, mul(u, hi));
                self.deck_steps(from, to, out);
                if rails.is_some() {
                    let offset = mul(out, -2.25);
                    self.stair_rails_to_grade(
                        add(from, offset),
                        add(to, offset),
                        out,
                        template,
                        style,
                    );
                }
            }
            let parts = if open {
                [Some((f64::NEG_INFINITY, lo)), Some((hi, f64::INFINITY))]
            } else {
                [Some((f64::NEG_INFINITY, f64::INFINITY)), None]
            };
            for (start, end) in parts.into_iter().flatten() {
                // Trim a moved side to this part of the original one.
                let trimmed = |ring: &[Edge]| {
                    let (first, last) = (ring[i].p, ring[j].p);
                    let left = fmax(0.0, start - dot(sub(first, a), u));
                    let right = fmin(0.0, end - dot(sub(last, a), u));
                    (add(first, mul(u, left)), add(last, mul(u, right)))
                };
                if let Some(rails) = &rails {
                    let (from, to) = trimmed(rails);
                    if dot(sub(to, from), u) >= 4.0 {
                        let run = RailRun {
                            a: from,
                            b: to,
                            start: true,
                            end: true,
                            ..template
                        };
                        self.rails.add(run, self.owner, Some(style));
                    }
                }
                if skirt {
                    let (from, to) = trimmed(frame);
                    if dot(sub(to, from), u) >= 1.0 && skirt_top > grade - 1.0 {
                        let off = mul(perp(u), -0.375);
                        self.plank(
                            DK_SKIRT,
                            add(from, off),
                            add(to, off),
                            0.75,
                            skirt_top,
                            (skirt_top - grade) + 1.0,
                            0.0,
                        );
                    }
                }
            }
        }
    }

    /// Drop the posts and footings whose center is covered.
    fn clear_supports(&mut self, mut covered: impl FnMut(V) -> bool) {
        let deck = &mut self.deck;
        self.parts.retain(|part| {
            let support = part.type_ == DK_FOOT || part.type_ == DK_POST;
            let remove = support && covered(mul(add(part.q[0], part.q[2]), 0.5));
            if remove {
                deck.counts[part.type_ as usize] -= 1;
                deck.lengths[part.type_ as usize] -= part.length;
            }
            !remove
        });
    }

    /// Drop supports that would stand in a room on a lower floor.
    fn clear_lower_rooms(&mut self, plan: PlanRef<'_>) {
        for level in plan.field(c"levels").children() {
            let counts = &self.deck.counts;
            if level.same_node(self.level)
                || (counts[DK_FOOT as usize] == 0 && counts[DK_POST as usize] == 0)
            {
                break;
            }
            if !level.is(c"kind", c"floor") {
                continue;
            }
            let graph = DetectedFaces::new(plan, level.id());
            let below = FaceView::detected(&graph);
            self.clear_supports(|center| below.room_at(center) >= 0);
        }
    }
}

pub(crate) fn deck_shape<'a>(
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    object: PlanRef<'a>,
    faces: Option<FaceView<'_>>,
    index: i32,
    walking: bool,
) -> DeckLayout<'a> {
    let room = faces.and_then(|graph| graph.room(index).map(|r| (graph, r)));
    let platform = room.is_some();
    let owner = room.map_or(object, |(_, r)| {
        plan.field(c"roomTags").resolve_child(r.tag)
    });
    let cfg = if platform {
        owner.field(c"deck")
    } else {
        owner
    };
    let level = plan.field(c"levels").find_id(owner.text(c"levelId"));
    let mut builder = DeckLayout::new(owner, cfg, level);
    if owner.is_null()
        || level.is_null()
        || platform && room_platform_kind(lib, plan, owner).is_none()
    {
        return builder;
    }
    let border = match room {
        Some((graph, _)) => platform_border(DeckFaces { plan, graph }, index),
        None => legacy_border(plan, owner),
    };
    let outline = corners(&border);
    if outline.len() < 3 || outline_area(&outline) < 1. {
        return builder;
    }
    let mut d = Deck::default();
    d.porch = if platform {
        room_use(lib, plan, owner) != c"deck"
    } else {
        owner.is(c"kind", c"porch")
    };
    d.patio = !platform && owner.is(c"kind", c"patio");
    d.grade = finished_grade(plan);
    let base = level.num(c"elevation");
    let height = if d.patio {
        d.grade - base
    } else if d.porch {
        -1.0
    } else {
        -7.5
    };
    d.top = base + cfg.number(c"height", height);
    let slot = if platform {
        c"floor"
    } else if d.patio {
        c"surface"
    } else {
        c"decking"
    };
    builder.slot = slot;
    let surfaces = SurfaceLookup {
        plan,
        library: lib,
        loaded: lib,
    };
    let mut material = surfaces.override_for(owner, slot);
    if material.is_empty() && !platform {
        material = owner.text(c"material");
    }
    if material.is_empty() {
        material = if !platform {
            default_surface(owner.text(c"kind"))
        } else if d.porch {
            c"concrete-broom"
        } else {
            c"decking-cedar"
        };
    }
    builder.material = material;
    d.slab = d.patio || (platform && d.porch && masonry(material));
    d.thickness = if d.patio {
        fmax(1.0, owner.number(c"thickness", 4.0))
    } else if d.slab {
        fmax(4.0, (d.top - d.grade) + 6.0)
    } else {
        1.0
    };
    let natural = natural_direction(&border);
    d.auto_angle = round((atan2(natural.y, natural.x) * 18000.0) / 3.141592653589793) / 100.0;
    d.u = if cfg.field(c"boardAngle").kind() == NUMBER {
        let angle = (cfg.num(c"boardAngle") * 3.141592653589793) / 180.0;
        rotate(v(1.0, 0.0), angle)
    } else {
        natural
    };
    d.v = perp(d.u);
    let lumber = |key: &CStr, fallback: &'static CStr| {
        let size = cfg.text(key);
        let size = if size.is_empty() { fallback } else { size };
        (size, joist_depth(size))
    };
    (builder.joist_size, d.joist_depth) = lumber(c"joistSize", c"2x8");
    (builder.beam_size, d.beam_depth) = lumber(c"beamSize", c"2x10");
    d.plies = clamp(round(cfg.number(c"beamPlies", 2.0)), 1.0, 4.0) as i32;
    d.post_width = if cfg.is(c"postSize", c"4x4") {
        3.5
    } else {
        5.5
    };
    d.joist_top = d.top - 1.0;
    d.beam_top = if cfg.is(c"beamPosition", c"with") {
        d.joist_top
    } else {
        d.joist_top - d.joist_depth
    };
    if d.beam_top - d.beam_depth < d.grade + 4.0 {
        d.beam_top = d.joist_top;
    }
    builder.outline = outline;
    builder.deck = d;
    if !d.patio {
        let overhang = clamp(cfg.number(c"overhang", 1.5), 0.0, 12.0);
        let frame = inset(&border, overhang, 0.0);
        if !d.slab && !walking {
            let spacing = fmax(6.0, cfg.number(c"joistSpacing", 16.0));
            builder.lay_boards(&border, extent(&frame, d.u), spacing);
            builder.platform_frame(&frame);
            if platform {
                builder.clear_lower_rooms(plan);
            }
        }
        builder.platform_edges(&border, &frame, platform);
    }
    builder
}

/// Lay out a deck object, or the platform in a room when `faces` has one at
/// the given index. Release the result with `free_deck`.
///
/// # Safety
/// The plan, its object and the rooms must stay live and unchanged during the
/// call. The result borrows text and nodes from the plan.
#[no_mangle]
pub unsafe extern "C" fn deck_layout(
    p: *mut Json,
    o: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> Deck {
    // SAFETY: the caller supplies the drawing and optional detection pass.
    unsafe {
        deck_shape(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            (!faces.is_null()).then(|| FaceView::from_raw(faces)),
            room,
            false,
        )
    }
    .into_native()
}

/// As `deck_layout`, without the planks and supports.
///
/// # Safety
/// As `deck_layout`.
#[no_mangle]
pub unsafe extern "C" fn walking_deck(
    p: *mut Json,
    o: *mut Json,
    faces: *mut Faces,
    room: i32,
) -> Deck {
    // SAFETY: the caller supplies the drawing and optional detection pass.
    unsafe {
        deck_shape(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            (!faces.is_null()).then(|| FaceView::from_raw(faces)),
            room,
            true,
        )
    }
    .into_native()
}

/// The walking height at a point, or negative infinity off the platform.
fn height_at(outline: &[V], top: f64, parts: &[DeckPart], pos: V) -> f64 {
    if contains(outline, pos) {
        return top;
    }
    let step = parts
        .iter()
        .filter(|part| matches!(part.type_, DK_PAD | DK_STEP | DK_STEP_BLOCK))
        .find(|part| {
            let q = &part.q;
            contains(q, pos)
                || (0..4).any(|j| dist(pos, closest(pos, q[j], q[(j + 1) % 4])) <= 0.26)
        });
    step.map_or(f64::NEG_INFINITY, |part| part.z)
}

impl Deck {
    /// # Safety
    /// The outline is null or initialized through n and borrowed through self.
    unsafe fn perimeter(&self) -> &[V] {
        if self.outline.is_null() || !(1..=MAX_CORNERS * 2).contains(&self.n) {
            return &[];
        }
        // SAFETY: jogs can add at most one corner per side.
        unsafe { std::slice::from_raw_parts(self.outline, self.n as usize) }
    }
}

/// # Safety
/// A non-null deck is a live native layout with its original arrays.
#[no_mangle]
pub unsafe extern "C" fn deck_at(d: *mut Deck, pos: V) -> f64 {
    let Some(deck) = (unsafe { d.as_ref() }) else {
        return f64::NEG_INFINITY;
    };
    let outline = unsafe { deck.perimeter() };
    if outline.is_empty() || !(0..=MAX_PARTS as i32).contains(&deck.used) || deck.used > deck.cap {
        return f64::NEG_INFINITY;
    }
    let parts = if deck.used == 0 || deck.parts.is_null() {
        &[][..]
    } else {
        // SAFETY: only the initialized prefix of the live parts array.
        unsafe { std::slice::from_raw_parts(deck.parts, deck.used as usize) }
    };
    height_at(outline, deck.top, parts, pos)
}

pub(crate) fn platform_at(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: PlanRef<'_>,
    cached: Option<FaceView<'_>>,
    pos: V,
    last: f64,
) -> f64 {
    let decks = drawing.field(c"decks");
    let tags = drawing.field(c"roomTags");
    let on_level = |o: PlanRef<'_>| o.is(c"levelId", level.id());
    let on_platform =
        |tag: PlanRef<'_>| on_level(tag) && room_platform_kind(lib, drawing, tag).is_some();
    let platform = tags.children().any(on_platform);
    let detected = (platform && cached.is_none()).then(|| DetectedFaces::new(drawing, level.id()));
    let faces = cached.or_else(|| detected.as_ref().map(FaceView::detected));
    let mut best = f64::NEG_INFINITY;
    let mut step_on = |object: PlanRef<'_>, index: i32| {
        let deck = deck_shape(lib, drawing, object, faces, index, true);
        let z = deck.height_at(pos);
        if fabs(z - last) < fabs(best - last) {
            best = z;
        }
    };
    for i in (0..decks.count()).rev() {
        let deck = decks.at(i);
        if on_level(deck) {
            step_on(deck, -1);
        }
    }
    if let Some(graph) = faces.filter(|_| platform) {
        for (index, r) in graph.rooms().iter().enumerate() {
            let tag = tags.resolve_child(r.tag);
            if on_platform(tag) {
                step_on(tag, index as i32);
            }
        }
    }
    best
}

/// # Safety
/// The plan, level and active scene must be readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn deck_surface(p: *mut Json, level: *mut Json, pos: V, last: f64) -> f64 {
    let (drawing, floor) = unsafe { (PlanRef::from_raw(p), PlanRef::from_raw(level)) };
    unsafe {
        with_level_cache(drawing, floor, |lib, cache| {
            platform_at(lib, drawing, floor, cache, pos, last)
        })
    }
}

/// The longest open side, preferring one that faces away from the house.
fn choose_steps(walls: PlanRef<'_>, level: &CStr, border: &[Edge], width: f64) -> Option<usize> {
    let sides = || border.iter().zip(border.iter().cycle().skip(1));
    let mut center = V::default();
    let mut houses = 0;
    for (edge, next) in sides().filter(|(edge, _)| edge.fixed) {
        center = add(center, mul(add(edge.p, next.p), 0.5));
        houses += 1;
    }
    if houses != 0 {
        center = mul(center, 1.0 / (houses as f64));
    } else {
        let mut bounds = Bounds::default();
        for w in walls.children() {
            if supporting(w) && w.is(c"levelId", level) {
                grow(&mut bounds, w.point(c"a"));
                grow(&mut bounds, w.point(c"b"));
            }
        }
        if bounds.valid {
            center = mul(add(bounds.lo, bounds.hi), 0.5);
            houses += 1;
        }
    }
    let mut best = None;
    let mut score = f64::NEG_INFINITY;
    for (i, (edge, next)) in sides().enumerate() {
        let (a, end) = (edge.p, next.p);
        let len = dist(a, end);
        if edge.fixed || len < width + 19.0 {
            continue;
        }
        let mid = mul(add(a, end), 0.5);
        let out = mul(perp(unit(sub(end, a))), -1.0);
        let away = if houses != 0 {
            1000.0 * dot(unit(sub(mid, center)), out)
        } else {
            0.0
        };
        if len + away > score {
            score = len + away;
            best = Some(i);
        }
    }
    best
}

fn deck_segment(
    plan: &mut PlanEdit<'_>,
    level: &CStr,
    a: V,
    b: V,
    mode: &CStr,
    opts: PlanRef,
) -> bool {
    if dist(a, b) < 1. {
        return false;
    }
    let mut attributes = json::Owned::empty_object();
    let mut wall = attributes.edit();
    let mut cfg = wall.ensure_object(c"deckRail");
    if !mode.is_empty() && mode != c"railing" {
        cfg.set_text(c"edge", mode);
    }
    let style = opts.text(c"style");
    if !style.is_empty() {
        cfg.set_text(c"style", style);
    }
    if opts.has(c"postToBeam") {
        cfg.set_flag(c"postToBeam", opts.flag(c"postToBeam"));
    }
    wall.set_number(c"height", opts.number(c"railHeight", 36.));
    WallSpec::new(level, c"deck-railing", 3.5)
        .with_fields(attributes.view())
        .insert(plan, a, b)
        .is_some()
}

/// The parts of a side which walls already cover, in order along it.
fn covered_spans(walls: PlanRef<'_>, level: &CStr, a: V, b: V) -> Vec<Range1> {
    let len = dist(a, b);
    let u = unit(sub(b, a));
    let mut cuts = Vec::new();
    for w in walls.children() {
        if !w.is(c"levelId", level) || fabs(cross(unit(w.direction()), u)) > 0.02 {
            continue;
        }
        let x = sub(w.point(c"a"), a);
        let y = sub(w.point(c"b"), a);
        if fabs(cross(x, u)) > 0.05 || fabs(cross(y, u)) > 0.05 {
            continue;
        }
        let (start, end) = (dot(x, u), dot(y, u));
        let cut = Range1 {
            lo: fmax(0.0, fmin(start, end)),
            hi: fmin(len, fmax(start, end)),
        };
        if cut.hi > cut.lo {
            cuts.push(cut);
        }
    }
    cuts.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    cuts
}

/// Gaps of at least an inch left between sorted cuts.
fn open_spans(cuts: &[Range1], len: f64) -> Vec<Range1> {
    let end = Range1 { lo: len, hi: len };
    let mut gaps = Vec::new();
    let mut cur = 0.0;
    for &cut in cuts.iter().chain([&end]) {
        if cut.lo - cur >= 1.0 {
            gaps.push(Range1 {
                lo: cur,
                hi: cut.lo,
            });
        }
        cur = fmax(cur, cut.hi);
    }
    gaps
}

/* An edge against the house can extend past one or both ends of it. Close
those portions only. A tee leaves the wall and its openings intact. */

fn exposed_parts(
    plan: &mut PlanEdit<'_>,
    level: &CStr,
    a: V,
    b: V,
    mode: &CStr,
    opts: PlanRef,
) -> bool {
    let cuts = covered_spans(plan.view().field(c"walls"), level, a, b);
    let u = unit(sub(b, a));
    open_spans(&cuts, dist(a, b)).iter().all(|gap| {
        let from = add(a, mul(u, gap.lo));
        let to = add(a, mul(u, gap.hi));
        deck_segment(plan, level, from, to, mode, opts)
    })
}

fn deck_outline(mut pts: PlanEdit) -> Option<Vec<V>> {
    if !(3..=MAX_CORNERS).contains(&pts.view().count())
        || !normalize_ring(pts.reborrow())
        || ring_signed_area(pts.view()) < 576.
    {
        return None;
    }
    Some(pts.view().children().map(PlanRef::xy).collect())
}

fn platform_room(drawing: PlanRef, level: &CStr, outline: &[V]) -> Option<(Option<i32>, V)> {
    let detected = DetectedFaces::new(drawing, level);
    let faces = DeckFaces {
        plan: drawing,
        graph: FaceView::detected(&detected),
    };
    let mut target: Option<&Room> = None;
    for (j, room) in faces.graph.rooms().iter().enumerate() {
        if contains(outline, room.label)
            && faces.has_deck_railing(j as i32)
            && room.area >= 144.
            && target.is_none_or(|best| best.area < room.area)
        {
            target = Some(room);
        }
    }
    let room = target?;
    let tag = if room.tag.is_null() {
        None
    } else {
        Some(drawing.field(c"roomTags").child_index(room.tag)?)
    };
    Some((tag, room.label))
}

/// The outline and settings are independent of the drawing before
/// inserting the first railing. The selected tag remains a checked row.
fn build_platform(
    library: PlanRef,
    plan: &mut PlanEdit<'_>,
    level_index: i32,
    kind: &CStr,
    points: &[V],
    options: PlanRef,
) -> Option<i32> {
    if !(3..=MAX_CORNERS as usize).contains(&points.len()) {
        return None;
    }
    let walls = plan.view().field(c"walls");
    let floor = plan.view().field(c"levels").at(level_index);
    if floor.is_null() {
        return None;
    }
    let level = floor.id().to_owned();
    let porch = kind == c"porch";
    let n = points.len();
    let (raw, offsets): (Vec<Edge>, Vec<f64>) = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&a, &b)| {
            let offset = house_offset(walls, floor.id(), a, b);
            let edge = Edge {
                p: a,
                fixed: offset.is_some(),
                steps: None,
            };
            (edge, offset.unwrap_or(0.0))
        })
        .unzip();
    let border = move_border(&raw, &offsets, true);
    let height = options.number(c"height", if porch { -1.0 } else { -7.5 });
    let above = (floor.num(c"elevation") + height) - finished_grade(plan.view());
    let automatic = porch || options.is(c"edges", c"auto");
    let mode = if options.is(c"edges", c"open") {
        c"open"
    } else if options.is(c"edges", c"railing") {
        c"railing"
    } else if automatic && above <= 30.0 {
        c"open"
    } else {
        c"railing"
    };
    let prior = options.field(c"priorSteps");
    let default_width = if porch { 60.0 } else { 48.0 };
    let width = clamp(prior.number(c"width", default_width), 18.0, 1200.0);
    let place = prior.number(c"at", 0.5);
    let mut stair = None;
    if above > 4.0 && options.option(c"steps", true) {
        stair = choose_steps(walls, floor.id(), &border, width);
    }
    if !prior.is_null() && above > 4.0 && border.len() == n {
        let prev = clamp(prior.num(c"edge"), 0.0, (n - 1) as f64) as usize;
        let edge = border[prev];
        if !edge.fixed && dist(edge.p, border[(prev + 1) % n].p) >= width + 4.5 {
            stair = Some(prev);
        }
    }
    let outline = corners(&border);
    let mut sides = outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .enumerate();
    let ok = sides.all(|(i, (&a, &end))| {
        if stair != Some(i) {
            return exposed_parts(plan, &level, a, end, mode, options);
        }
        let margin = (width + 4.5) * 0.5;
        let len = dist(a, end);
        let axis = unit(sub(end, a));
        let mid = add(a, mul(axis, clamp(place * len, margin, len - margin)));
        let off = mul(axis, margin);
        let (first, last) = (sub(mid, off), add(mid, off));
        exposed_parts(plan, &level, a, first, mode, options)
            && exposed_parts(plan, &level, first, last, c"steps", options)
            && exposed_parts(plan, &level, last, end, mode, options)
    });

    if !ok {
        return None;
    }
    let (target, label) = platform_room(plan.view(), &level, &outline)?;
    let index = if let Some(index) = target {
        let old = plan.view().field(c"roomTags").at(index);
        if old.has(c"type")
            && !old.is(c"type", c"unspecified")
            && room_platform_kind(library, plan.view(), old).is_none()
        {
            return None;
        }
        index
    } else {
        let index = plan.view().field(c"roomTags").count();
        if plan
            .append_entity(c"roomTags", Some(&level))
            .view()
            .is_null()
        {
            return None;
        }
        index
    };
    let mut tag = plan.field(c"roomTags").into_at(index);
    tag.set_point(c"at", label);
    tag.set_text(c"type", kind);
    tag.copy_value(c"deck", options.field(c"settings"));
    if options.has(c"height") {
        tag.ensure_object(c"deck")
            .set_number(c"height", options.num(c"height"));
    }
    let material = options.text(c"material");
    if !material.is_empty() {
        let key = bounded_label(&[tag.view().id(), c":floor"], 511);
        plan.ensure_object(c"materials").set_text(&key, material);
    }
    Some(index)
}

/// # Safety
/// Lend the drawing and outline for sequential edits. The outline can
/// be a child of the drawing. The optional options and terminated kind
/// must be readable at entry. The returned tag belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn add_deck_room(
    p: *mut Json,
    level: *mut Json,
    kind: *mut i8,
    pts: *mut Json,
    opts: *mut Json,
) -> *mut Json {
    if p.is_null() || kind.is_null() {
        return null_mut();
    }
    // SAFETY: lookup uses the candidate as an identity only. Detach
    // strings and settings before normalizing an outline in the plan.
    let Some(index) = unsafe { PlanRef::from_raw(p) }
        .field(c"levels")
        .child_index(level)
    else {
        return null_mut();
    };
    let kind = unsafe { CStr::from_ptr(kind) }.to_owned();
    let opts = unsafe { PlanRef::from_raw(opts) }.duplicate();
    let Some(points) = deck_outline(unsafe { PlanEdit::from_raw(pts) }) else {
        return null_mut();
    };
    // SAFETY: point edits are finished and the scene library is independent.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let options = opts.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let Some(tag) = build_platform(library, &mut drawing, index, &kind, &points, options) else {
        return null_mut();
    };
    drawing.field(c"roomTags").at(tag).as_mut_ptr()
}

/// How one stretch of a deck railing is built.
#[derive(Clone, Copy)]
struct Bay<'a> {
    overhead: bool,
    beam: bool,
    guard: bool,
    gate: bool,
    steps: bool,
    /// Which side of the stretch the platform is on, or zero for neither.
    inward: i32,
    top: f64,
    spacing: f64,
    style: &'a CStr,
}

fn bay_context<'a>(lib: PlanRef<'_>, faces: DeckFaces<'_, '_>, e: Side<'a>, base: f64) -> Bay<'a> {
    let plan = faces.plan;
    let profiles = RoomProfiles::new(lib, lib, plan);
    let cfg = e.wall.field(c"deckRail");
    let gate = cfg.is(c"edge", c"gate");
    let steps = cfg.is(c"edge", c"steps");
    let mut porch = false;
    let mut inward = 0;
    let mut top = f64::NEG_INFINITY;
    for (k, side) in [(e.left, 1), (e.right, -1)] {
        let Some(room) = faces.graph.room(k) else {
            continue;
        };
        let tag = plan.field(c"roomTags").resolve_child(room.tag);
        porch |= profiles.kind(tag) == c"porch";
        if let Some(kind) = room_platform_kind(lib, plan, tag) {
            let height = base + deck_elevation(tag, kind);
            if height > top {
                inward = side;
                top = height;
            }
        }
    }
    let overhead = cfg.option(c"postToBeam", porch);
    let mut spacing = cfg.number(c"postSpacing", 0.0);
    if spacing < 24.0 {
        spacing = if overhead { 96.0 } else { 72.0 };
    }
    Bay {
        overhead,
        beam: cfg.option(c"beam", porch || overhead),
        guard: !steps && !gate && !cfg.is(c"edge", c"open"),
        gate,
        steps,
        inward,
        top: if top.is_finite() { top } else { base },
        spacing,
        style: baluster_style(cfg, c"style"),
    }
}

/// Bays that meet at a corner share one post. A bay with posts up to the beam
/// takes it first, then the earliest stretch.
fn owns_corner(
    lib: PlanRef<'_>,
    faces: DeckFaces<'_, '_>,
    index: Option<usize>,
    pos: V,
    overhead: bool,
    base: f64,
    grade: f64,
) -> bool {
    for (i, e) in faces.sides().enumerate() {
        if index == Some(i)
            || !e.wall.is(c"kind", c"deck-railing")
            || (dist(pos, e.a) > 0.1 && dist(pos, e.b) > 0.1)
        {
            continue;
        }
        let b = bay_context(lib, faces, e, base);
        // A layout for the complete edge owns its end posts. Do not let a
        // neighboring automatic bay insert extra posts at those corners.
        if b.overhead && e.wall.field(c"deckRail").has(c"postOffsets") {
            return false;
        }
        let stair_rail = b.steps && b.inward != 0 && b.top - grade > 3.0 * 7.75;
        if !b.guard && !b.gate && !b.overhead && !stair_rail {
            continue;
        }
        if b.overhead != overhead {
            if b.overhead {
                return false;
            }
        } else if index.is_some_and(|index| i < index) {
            return false;
        }
    }
    true
}

/// At a house, the rail starts at the wall face. A terminal post sits
/// just inside the rail. Shared posts stay centered on their junction.
fn railing_end(faces: DeckFaces<'_, '_>, e: Side<'_>, last: bool, size: f64) -> V {
    let (q, far) = if last { (e.b, e.a) } else { (e.a, e.b) };
    let axis = unit(sub(far, q));
    let mut trim = 0.0;
    let mut attached = false;
    let mut house = false;
    for other in faces.sides() {
        if other.wall.same_node(e.wall) || (dist(other.a, q) > 0.51 && dist(other.b, q) > 0.51) {
            continue;
        }
        attached = true;
        if !supporting(other.wall) {
            continue;
        }
        let det = fabs(cross(unit(other.wall.direction()), axis));
        if det < 0.01 {
            continue;
        }
        house = true;
        trim = fmax(trim, (other.wall.num(c"thickness") * 0.5) / det);
    }
    if house || !attached {
        trim += size * 0.5;
    }
    add(q, mul(axis, fmin(trim, dist(e.a, e.b) * 0.4)))
}

impl<'a> DeckLayout<'a> {
    fn railing_bay(
        &mut self,
        lib: PlanRef<'_>,
        faces: DeckFaces<'a, '_>,
        e: Side<'a>,
        index: Option<usize>,
    ) {
        if dist(e.a, e.b) < 1.0 {
            return;
        }
        let level = self.level;
        let base = level.num(c"elevation");
        let h = e.wall.number(c"height", 36.0);
        let b = bay_context(lib, faces, e, base);
        let u = unit(sub(e.b, e.a));
        let size = if b.overhead { 5.5 } else { 3.5 };
        let a = railing_end(faces, e, false, size);
        let end = railing_end(faces, e, true, size);
        let len = dist(a, end);
        let count0 = clamp(ceil(len / b.spacing - 1e-09), 1.0, 2048.0) as i32;
        let grade = self.deck.grade;
        let first = owns_corner(lib, faces, index, e.a, b.overhead, base, grade);
        let last = owns_corner(lib, faces, index, e.b, b.overhead, base, grade);
        self.deck.top = b.top;
        let top = base + level.num(c"height");
        let explicit = e.wall.field(c"deckRail").field(c"postOffsets");
        if b.beam {
            let past = mul(u, 2.75);
            self.plank(DK_LINTEL, sub(a, past), add(end, past), 5.5, top, 9.25, 0.0);
        }
        if b.overhead && explicit.kind() == ARRAY {
            let axis = unit(e.wall.direction());
            let from = e.wall.point(c"a");
            for entry in explicit.children().take(edge::MAX_POSTS) {
                let at = add(from, mul(axis, entry.scalar_number()));
                let along = dot(sub(at, e.a), u);
                if along < -0.01 || along > dist(e.a, e.b) + 0.01 {
                    continue;
                }
                // A graph junction can split a single wall into stretches.
                if along < 0.01 && dist(at, from) > 0.01 && dist(at, e.wall.point(c"b")) > 0.01 {
                    continue;
                }
                if faces.sides().take(index.unwrap_or(0)).any(|other| {
                    let w = other.wall;
                    if w.same_node(e.wall)
                        || !w.is(c"kind", c"deck-railing")
                        || (dist(at, other.a) > 0.1 && dist(at, other.b) > 0.1)
                    {
                        return false;
                    }
                    let cfg = w.field(c"deckRail");
                    cfg.option(c"postToBeam", true)
                        && cfg
                            .field(c"postOffsets")
                            .children()
                            .take(edge::MAX_POSTS)
                            .any(|x| dist(w.along(x.scalar_number()), at) <= 0.1)
                }) {
                    continue;
                }
                self.pier(
                    DK_COLUMN,
                    at,
                    u,
                    5.5,
                    b.top,
                    top - if b.beam { 9.25 } else { 0. },
                );
            }
        } else if b.overhead {
            for j in 0..=count0 {
                if (j == 0 && !first) || (j == count0 && !last) {
                    continue;
                }
                let at = add(a, mul(u, (len * (j as f64)) / (count0 as f64)));
                self.pier(
                    DK_COLUMN,
                    at,
                    u,
                    5.5,
                    b.top,
                    top - if b.beam { 9.25 } else { 0. },
                );
            }
        }
        let run = RailRun {
            a,
            b: end,
            za: b.top,
            zb: b.top,
            height: h,
            start: !b.overhead && first,
            end: !b.overhead && last,
            ..Default::default()
        };
        if b.guard {
            let supports = if b.overhead {
                (
                    0,
                    if explicit.kind() == ARRAY {
                        2
                    } else {
                        count0 + 1
                    },
                )
            } else {
                (count0 - 1, 0)
            };
            if let Some(rail) = self.rails.add(run, self.owner, Some(b.style)) {
                (rail.posts, rail.columns) = supports;
            }
        } else if b.gate {
            for (needed, at) in [(run.start, a), (run.end, end)] {
                if needed {
                    self.pier(DK_COLUMN, at, u, size, b.top, b.top + h + 1.0);
                }
            }
            if len > size + 8.0 {
                let from = add(a, mul(u, size * 0.5));
                let to = sub(end, mul(u, size * 0.5));
                // The order of the ends sets which way the gate swings.
                let (from, to) = if b.inward < 0 { (to, from) } else { (from, to) };
                self.plank(DK_GATE, from, to, 3.5, (b.top + h) - 1.0, h - 4.0, 0.0);
            }
        } else if b.steps && b.inward != 0 {
            let out = mul(perp(unit(sub(end, a))), -b.inward as f64);
            self.stair_rails_to_grade(a, end, out, run, b.style);
        }
    }
}

/// Hinge and latch points of each leaf, and the number of leaves. Wide
/// openings get a pair that meets in the middle.
pub(crate) fn gate_openings(q: &[V; 4]) -> ([(V, V); 2], usize) {
    let a = mul(add(q[0], q[3]), 0.5);
    let b = mul(add(q[1], q[2]), 0.5);
    let gap = mul(unit(sub(b, a)), 0.5);
    let (first, last) = (add(a, gap), sub(b, gap));
    if dist(a, b) <= 60.0 {
        return ([(first, last); 2], 1);
    }
    let center = mul(add(a, b), 0.5);
    ([(first, sub(center, gap)), (last, add(center, gap))], 2)
}

/// Returns the number of leaves, one or two.
///
/// # Safety
/// `gate` must be a live part. `hinge` and `latch` each need room for two
/// points, though only one is written for a single leaf.
#[no_mangle]
pub unsafe extern "C" fn gate_leaves(gate: *mut DeckPart, hinge: *mut V, latch: *mut V) -> i32 {
    if gate.is_null() || hinge.is_null() || latch.is_null() {
        return 0;
    }
    let (leaves, n) = gate_openings(&(*gate).q);
    for (i, &(a, b)) in leaves[..n].iter().enumerate() {
        hinge.add(i).write(a);
        latch.add(i).write(b);
    }
    n as i32
}

/// Lay out the rails, posts and gates of one deck railing wall. Release the
/// result with `free_deck`.
///
/// # Safety
/// As `deck_layout`.
#[no_mangle]
pub unsafe extern "C" fn deck_railing(p: *mut Json, w: *mut Json, f: *mut Faces) -> Deck {
    // SAFETY: all inputs belong to the same drawing and the graph is
    // borrowed only while building the output.
    unsafe {
        deck_rails(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
            (!f.is_null()).then(|| FaceView::from_raw(f)),
        )
    }
    .into_native()
}

pub(crate) fn deck_rails<'a>(
    lib: PlanRef<'_>,
    plan: PlanRef<'a>,
    wall: PlanRef<'a>,
    graph: Option<FaceView<'_>>,
) -> DeckLayout<'a> {
    let level = plan.field(c"levels").find_id(wall.text(c"levelId"));
    let mut builder = DeckLayout::new(wall, PlanRef::empty(), level);
    builder.deck.grade = finished_grade(plan);
    let Some(graph) = graph.filter(|_| wall.is(c"kind", c"deck-railing")) else {
        return builder;
    };
    let faces = DeckFaces { plan, graph };
    let mut found = false;
    for (i, e) in faces.sides().enumerate() {
        if e.wall.same_node(wall) {
            builder.railing_bay(lib, faces, e, Some(i));
            found = true;
        }
    }
    if !found {
        let e = Side {
            a: wall.point(c"a"),
            b: wall.point(c"b"),
            wall,
            left: -1,
            right: -1,
        };
        builder.railing_bay(lib, faces, e, None);
    }
    builder
}

fn porch_base(slab: bool) -> &'static CStr {
    if slab {
        c"concrete-broom"
    } else {
        c"decking-composite-gray"
    }
}

/// These fields are also returned to C. Only static text can be handed
/// out there. The Rust inspector takes its own copies as usual.
struct PlatformControl {
    page: &'static [u16],
    key: &'static CStr,
    label: &'static [u16],
    kind: i32,
    initial: f64,
    min: f64,
    max: f64,
    options: Option<&'static CStr>,
}

impl PlatformControl {
    fn new(page: &'static [u16], key: &'static CStr, label: &'static [u16], kind: i32) -> Self {
        Self {
            page,
            key,
            label,
            kind,
            initial: 0.,
            min: 0.,
            max: 0.,
            options: None,
        }
    }
    fn initial(mut self, value: f64) -> Self {
        self.initial = value;
        self
    }
    fn range(mut self, value: f64, min: f64, max: f64) -> Self {
        self.initial = value;
        self.min = min;
        self.max = max;
        self
    }
    fn options(mut self, values: &'static CStr) -> Self {
        self.options = Some(values);
        self
    }
    fn append(self, fields: &mut InspectorFields) {
        let entry = fields
            .add(self.page, self.key, self.label, self.kind)
            .range(self.initial, self.min, self.max);
        if let Some(s) = self.options {
            entry.options(s);
        }
    }
    fn native(self) -> Setting {
        Setting {
            page: self.page.as_ptr().cast_mut(),
            path: self.key.as_ptr().cast_mut(),
            label: self.label.as_ptr().cast_mut(),
            type_: self.kind,
            initial: self.initial,
            min: self.min,
            max: self.max,
            options: self.options.map_or(null_mut(), |s| s.as_ptr().cast_mut()),
            items: null_mut(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct PlatformValues {
    height: f64,
    angle: f64,
    base: f64,
    grade: f64,
    auto_height: f64,
    auto_angle: f64,
    follow: bool,
    align: bool,
    porch: bool,
    slab: bool,
    kind: Option<PlatformTool>,
}

struct PlatformInfo<'a> {
    deck: &'a Deck,
    config: PlanRef<'a>,
    level: PlanRef<'a>,
    room: bool,
    outline: &'a [V],
    joist: &'a CStr,
}

impl<'a> From<&'a DeckLayout<'_>> for PlatformInfo<'a> {
    fn from(d: &'a DeckLayout) -> Self {
        Self {
            deck: &d.deck,
            config: d.cfg,
            level: d.level,
            room: d.slot == c"floor",
            outline: &d.outline,
            joist: d.joist_size,
        }
    }
}

impl PlatformTool {
    fn kind(self) -> &'static CStr {
        match self {
            Self::Deck => c"deck",
            Self::Patio => c"patio",
            Self::Porch => c"porch",
        }
    }
    fn from_kind(name: &CStr) -> Self {
        if name == c"porch" {
            Self::Porch
        } else if name == c"patio" {
            Self::Patio
        } else {
            Self::Deck
        }
    }
    fn default_height(self, grade: f64, base: f64) -> f64 {
        match self {
            Self::Deck => -7.5,
            Self::Patio => grade - base,
            Self::Porch => -1.,
        }
    }
}

#[derive(Clone, Copy)]
struct DeckDisplay {
    unit: i32,
    fraction: i32,
    decimals: i32,
}

impl DeckDisplay {
    fn read(drawing: PlanRef) -> Self {
        let (fraction, decimals) = display_precision(drawing);
        Self {
            unit: plan_units(drawing),
            fraction,
            decimals,
        }
    }
    fn grade(self, state: PlatformValues) -> CString {
        let text = measurement_text(
            state.base + state.height - state.grade,
            self.unit,
            self.fraction,
            self.decimals,
        );
        CString::new(text.as_bytes()).unwrap_or_default()
    }
}

impl PlatformInfo<'_> {
    fn prepare(&self, drawing: PlanRef, mut defaults: PlanEdit, visiting: bool) -> PlatformValues {
        let d = self.deck;
        let base = self.level.num(c"elevation");
        let tool = if d.patio {
            PlatformTool::Patio
        } else if d.porch {
            PlatformTool::Porch
        } else {
            PlatformTool::Deck
        };
        let state = PlatformValues {
            height: d.top - base,
            angle: self.config.number(c"boardAngle", d.auto_angle),
            base,
            grade: d.grade,
            auto_height: tool.default_height(d.grade, base),
            auto_angle: d.auto_angle,
            follow: !self.config.has(c"height"),
            align: !self.config.has(c"boardAngle"),
            porch: d.porch && self.room,
            slab: d.slab,
            kind: (!self.room).then_some(tool),
        };
        let display = DeckDisplay::read(drawing);
        defaults.set_text(c"_deckGrade", &display.grade(state));
        let length = |x| plan_length_text(drawing, x);
        let mut note = |key: &CStr, text: String| {
            defaults.set_text(key, &CString::new(text).unwrap_or_default())
        };
        if !self.room {
            let perimeter = self
                .outline
                .iter()
                .zip(self.outline.iter().cycle().skip(1))
                .fold(0., |sum, (&a, &b)| sum + dist(a, b));
            note(
                c"_deckArea",
                area_text(outline_area(self.outline).abs(), display.unit >= MM).into_owned(),
            );
            note(c"_deckPerimeter", length(perimeter).into_owned());
        }
        if !d.patio && !visiting {
            let count = |kind: i32| d.counts[kind as usize];
            let planks = count(DK_PLANK).saturating_add(count(DK_BORDER));
            note(
                c"_deckPlanks",
                format!("{planks} ({} total)", length(d.plank_length)),
            );
            let ledger = if count(DK_LEDGER) != 0 {
                format!(
                    "{} treated, {} along the house",
                    self.joist.to_string_lossy(),
                    length(d.lengths[DK_LEDGER as usize])
                )
            } else {
                "None".to_owned()
            };
            note(c"_deckLedger", ledger);
            note(
                c"_deckParts",
                format!(
                    "{} joists, {} beams, {} posts, {} footings",
                    count(DK_JOIST),
                    count(DK_BEAM),
                    count(DK_POST),
                    count(DK_FOOT)
                ),
            );
        }
        state
    }
}

impl PlatformValues {
    fn controls(
        self,
        patio: bool,
        porch: bool,
        visiting: bool,
        mut include: impl FnMut(PlatformControl),
    ) {
        include(
            PlatformControl::new(
                wide_str!("Deck"),
                c"deck.height",
                wide_str!("Height above floor"),
                DISTANCE,
            )
            .range(self.height, -2400., 600.),
        );
        include(
            PlatformControl::new(
                wide_str!("Deck"),
                c"deck.resetHeight",
                if patio {
                    wide_str!("At grade")
                } else {
                    wide_str!("Automatic height")
                },
                CHECK_BOX,
            )
            .initial(self.follow as i32 as f64),
        );
        include(PlatformControl::new(
            wide_str!("Deck"),
            c"_deckGrade",
            wide_str!("Above grade"),
            READ_FIELD,
        ));
        if self.porch {
            include(
                PlatformControl::new(
                    wide_str!("Deck"),
                    c"_porchFloor",
                    wide_str!("Porch floor"),
                    CHOICE,
                )
                .initial((if self.slab { 0 } else { 1 }) as f64)
                .options(c"slab=Concrete slab|framed=Framed with deck planking"),
            );
        }
        if !visiting && !self.slab {
            include(PlatformControl::new(
                wide_str!("Deck"),
                c"_deckPlanks",
                wide_str!("Current planks"),
                READ_FIELD,
            ));
            include(PlatformControl::new(
                wide_str!("Deck"),
                c"_deckLedger",
                wide_str!("Current ledger board"),
                READ_FIELD,
            ));
            include(PlatformControl::new(
                wide_str!("Deck"),
                c"_deckParts",
                wide_str!("Current supports"),
                READ_FIELD,
            ));
        }
        if !patio {
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.boardWidth",
                    wide_str!("Plank width"),
                    POSITIVE,
                )
                .range(5.5f64, 1., 24.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.boardGap",
                    wide_str!("Plank gap"),
                    DISTANCE,
                )
                .range(0.25f64, 0., 2.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.overhang",
                    wide_str!("Overhang"),
                    DISTANCE,
                )
                .range(1.5f64, 0., 12.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.boardAngle",
                    wide_str!("Plank angle (degrees)"),
                    REAL_VALUE,
                )
                .range(self.angle, -360., 360.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.autoAngle",
                    wide_str!("Align to house"),
                    CHECK_BOX,
                )
                .initial(self.align as i32 as f64),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.borderPlanks",
                    wide_str!("Border planks"),
                    INTEGER,
                )
                .range(0., 0., 4.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.noBorderAgainstWalls",
                    wide_str!("Skip borders at walls"),
                    CHECK_BOX,
                )
                .initial(1.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.maxPlankLength",
                    wide_str!("Max length (0 for full)"),
                    DISTANCE,
                )
                .range(0., 0., 1200.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Planking"),
                    c"deck.skirt",
                    wide_str!("Skirt boards to grade"),
                    CHECK_BOX,
                )
                .initial(porch as i32 as f64),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.joistSize",
                    wide_str!("Joist size"),
                    CHOICE,
                )
                .initial(1.)
                .options(c"2x6|2x8|2x10|2x12"),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.joistSpacing",
                    wide_str!("Joist spacing"),
                    POSITIVE,
                )
                .range(16., 6., 120.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beams",
                    wide_str!("Beams"),
                    CHECK_BOX,
                )
                .initial(1.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beamPosition",
                    wide_str!("Position"),
                    CHOICE,
                )
                .options(c"under=Under joists|with=Flush with joists"),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beamSize",
                    wide_str!("Beam size"),
                    CHOICE,
                )
                .initial(2.)
                .options(c"2x6|2x8|2x10|2x12"),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beamPlies",
                    wide_str!("Beam plies"),
                    INTEGER,
                )
                .range(2., 1., 4.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beamSpacing",
                    wide_str!("Max beam spacing"),
                    POSITIVE,
                )
                .range(96., 24., 1200.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Deck Support"),
                    c"deck.beamEdgeOffset",
                    wide_str!("Offset from deck edge"),
                    DISTANCE,
                )
                .range(12., 0., 48.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Posts"),
                    c"deck.posts",
                    wide_str!("Use posts"),
                    CHECK_BOX,
                )
                .initial(1.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Posts"),
                    c"deck.postSize",
                    wide_str!("Post size"),
                    CHOICE,
                )
                .initial(1.)
                .options(c"4x4|6x6"),
            );
            include(
                PlatformControl::new(
                    wide_str!("Posts"),
                    c"deck.postSpacing",
                    wide_str!("Max spacing"),
                    POSITIVE,
                )
                .range(72., 24., 1200.),
            );
            include(
                PlatformControl::new(
                    wide_str!("Posts"),
                    c"deck.footings",
                    wide_str!("Concrete footings"),
                    CHECK_BOX,
                )
                .initial(1.),
            );
        }
    }

    fn apply(self, mut edits: PlanEdit, material: &CStr) -> (Self, Vec<&'static CStr>) {
        let mut next = self;
        let mut refresh = Vec::new();
        if let Some(tool) = next.kind {
            if edits.view().has(c"deck.kind") && !edits.view().is(c"deck.kind", tool.kind()) {
                let kind = PlatformTool::from_kind(edits.view().text(c"deck.kind"));
                let current = if edits.view().has(c"deck.material") {
                    edits.view().text(c"deck.material")
                } else {
                    material
                };
                if current == default_surface(tool.kind())
                    || (kind == PlatformTool::Patio) != (tool == PlatformTool::Patio)
                {
                    edits.set_text(c"deck.material", default_surface(kind.kind()));
                    refresh.push(c"deck.material");
                }
                next.kind = Some(kind);
                next.auto_height = kind.default_height(next.grade, next.base);
                next.height = next.auto_height;
                next.follow = true;
                edits.set_number(c"deck.height", next.height);
                edits.set_flag(c"deck.resetHeight", true);
                refresh.extend([c"deck.height", c"deck.resetHeight", c"_deckGrade"]);
            }
        }
        let old = next.height;
        if let Some(key) = platform_auto(
            edits.reborrow(),
            c"deck.height",
            c"deck.resetHeight",
            &mut next.height,
            &mut next.follow,
            next.auto_height,
        ) {
            refresh.push(key);
        }
        if old != next.height {
            refresh.push(c"_deckGrade");
        }
        if let Some(key) = platform_auto(
            edits.reborrow(),
            c"deck.boardAngle",
            c"deck.autoAngle",
            &mut next.angle,
            &mut next.align,
            next.auto_angle,
        ) {
            refresh.push(key);
        }
        if next.porch {
            let chosen = if edits.view().has(c"_porchFloor") {
                edits.view().is(c"_porchFloor", c"slab")
            } else {
                next.slab
            };
            if chosen != next.slab {
                next.slab = chosen;
                edits.set_text(c"_floorMaterial", porch_base(chosen));
                refresh.push(c"_floorMaterial");
            } else if edits.view().has(c"_floorMaterial")
                && !edits.view().is(c"_floorMaterial", c"_mixed")
            {
                let name = edits.view().text(c"_floorMaterial");
                let concrete = name.is_empty() || masonry(name);
                if concrete != next.slab {
                    next.slab = concrete;
                    edits.set_text(c"_porchFloor", if concrete { c"slab" } else { c"framed" });
                    refresh.push(c"_porchFloor");
                }
            }
        }
        (next, refresh)
    }
}

fn platform_auto(
    mut edits: PlanEdit,
    key: &'static CStr,
    toggle: &'static CStr,
    last: &mut f64,
    automatic: &mut bool,
    fallback: f64,
) -> Option<&'static CStr> {
    let mut current = edits.view().number(key, *last);
    let mut follow = edits.view().option(toggle, *automatic);
    let mut refresh = None;
    if follow && !*automatic {
        current = fallback;
        edits.set_number(key, current);
        refresh = Some(key);
    } else if follow && (current - *last).abs() > 1e-8 {
        follow = false;
        edits.set_flag(toggle, false);
        refresh = Some(toggle);
    }
    *automatic = follow;
    *last = current;
    refresh
}

/// The callbacks only need these detached values. Refreshing a control
/// can dispatch another message, so publish changes before refreshing.
pub(crate) struct PlatformForm {
    values: Cell<PlatformValues>,
    material: CString,
    display: DeckDisplay,
}

impl PlatformForm {
    pub(crate) fn add(
        drawing: PlanRef,
        d: &DeckLayout,
        mut defaults: PlanEdit,
        fields: &mut InspectorFields,
    ) -> Self {
        let visiting = visiting_specs();
        let values = PlatformInfo::from(d).prepare(drawing, defaults.reborrow(), visiting);
        values.controls(d.deck.patio, d.deck.porch, visiting, |entry| {
            entry.append(fields)
        });
        Self {
            values: Cell::new(values),
            material: defaults.view().field(c"deck").text(c"material").to_owned(),
            display: DeckDisplay::read(drawing),
        }
    }
    pub(crate) fn update(&self, ui: &InspectorUpdate) {
        let Some((next, keys)) =
            ui.edit(|changes| self.values.get().apply(changes, &self.material))
        else {
            return;
        };
        self.values.set(next);
        for key in keys {
            if key == c"_deckGrade" {
                ui.readout(key, &self.display.grade(self.values.get()));
            } else {
                ui.refresh(key);
            }
        }
    }
    pub(crate) fn finish(&self, mut original: PlanEdit, mut draft: PlanEdit) {
        finish_settings(&self.values.get(), &mut original, &mut draft);
    }
}

impl PlatformValues {
    fn native(self, defaults: *mut Json) -> PlatformEdit {
        PlatformEdit {
            defaults,
            height: self.height,
            angle: self.angle,
            base: self.base,
            grade: self.grade,
            auto_height: self.auto_height,
            auto_angle: self.auto_angle,
            follow: self.follow,
            align: self.align,
            porch: self.porch,
            slab: self.slab,
            kind: self
                .kind
                .map_or(null_mut(), |tool| tool.kind().as_ptr().cast_mut()),
        }
    }
    fn from_native(state: PlatformEdit, kind: Option<PlatformTool>) -> Self {
        Self {
            height: state.height,
            angle: state.angle,
            base: state.base,
            grade: state.grade,
            auto_height: state.auto_height,
            auto_angle: state.auto_angle,
            follow: state.follow,
            align: state.align,
            porch: state.porch,
            slab: state.slab,
            kind,
        }
    }
}

/// # Safety
/// C supplies an initialized PlatformEdit, its separate live defaults
/// and edits trees, and a live inspector on this thread. The kind, if
/// present, is a terminated string. No borrows cross control refreshes.
#[no_mangle]
pub unsafe extern "C" fn platform_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    if !editor_available() || context.is_null() || edits.is_null() {
        return;
    }
    let p = context.cast::<PlatformEdit>();
    let state = unsafe { p.read() };
    if state.defaults.is_null() || state.defaults == edits {
        return;
    }
    let kind = (!state.kind.is_null())
        .then(|| PlatformTool::from_kind(unsafe { CStr::from_ptr(state.kind) }));
    let state_values = PlatformValues::from_native(state, kind);
    let (mut defaults, changes) = unsafe {
        (
            PlanEdit::from_raw(state.defaults),
            PlanEdit::from_raw(edits),
        )
    };
    let (next, keys) =
        state_values.apply(changes, defaults.view().field(c"deck").text(c"material"));
    if keys.contains(&c"_deckGrade") {
        let display = DeckDisplay::read(unsafe { PlanRef::from_raw(plan()) });
        defaults.set_text(c"_deckGrade", &display.grade(next));
    }
    unsafe {
        p.write(next.native(state.defaults));
    }
    for key in keys {
        unsafe { refresh_inspector_field(h, key.as_ptr().cast_mut()) };
    }
}

/// # Safety
/// C supplies a live native deck, including its array and strings,
/// an independent defaults tree, and writable state and field storage
/// for cap entries. Static labels survive the call.
#[no_mangle]
pub unsafe extern "C" fn platform_settings(
    fields: *mut Setting,
    cap: i32,
    state: *mut PlatformEdit,
    defaults: *mut Json,
    deck: *mut Deck,
) -> i32 {
    if !editor_available()
        || deck.is_null()
        || defaults.is_null()
        || fields.is_null()
        || state.is_null()
        || cap <= 0
    {
        return 0;
    }
    let d = unsafe { &*deck };
    let visiting = visiting_specs();
    let info = PlatformInfo {
        deck: d,
        config: unsafe { PlanRef::from_raw(d.cfg) },
        level: unsafe { PlanRef::from_raw(d.level) },
        room: !d.surface_slot.is_null() && unsafe { CStr::from_ptr(d.surface_slot) } == c"floor",
        outline: unsafe { d.perimeter() },
        joist: if d.joist_size.is_null() {
            c""
        } else {
            unsafe { CStr::from_ptr(d.joist_size) }
        },
    };
    let values = info.prepare(
        unsafe { PlanRef::from_raw(plan()) },
        unsafe { PlanEdit::from_raw(defaults) },
        visiting,
    );
    unsafe { state.write(values.native(defaults)) };
    if cap < if d.patio { 3 } else { 28 } {
        return 0;
    }
    let mut entries = Vec::new();
    values.controls(d.patio, d.porch, visiting, |entry| {
        entries.push(entry.native())
    });
    entries.truncate(cap as usize);
    // SAFETY: entries is independent of the caller's output. This also
    // permits a C caller to supply uninitialized Setting storage.
    unsafe { core::ptr::copy_nonoverlapping(entries.as_ptr(), fields, entries.len()) };
    entries.len() as i32
}

/// Turn the dialog's temporary choices into saved deck fields. Choosing an
/// automatic value also clears the one saved before.
fn finish_settings(state: &PlatformValues, original: &mut PlanEdit<'_>, temp: &mut PlanEdit<'_>) {
    let floor = temp.view().field(c"_porchFloor");
    let slab = temp.view().is(c"_porchFloor", c"slab");
    if !floor.is_null()
        && temp.view().field(c"_floorMaterial").is_null()
        && state.porch
        && state.slab != slab
    {
        temp.set_text(c"_floorMaterial", porch_base(slab));
    }
    temp.unset(c"_porchFloor");
    let mut draft = temp.field(c"deck");
    if draft.view().is_null() {
        return;
    }
    for (automatic, name, value) in [
        (c"resetHeight", c"height", state.height),
        (c"autoAngle", c"boardAngle", state.angle),
    ] {
        if draft.view().flag(automatic) {
            draft.unset(name);
            original.unset(name);
        } else if !draft.view().field(automatic).is_null() {
            draft.default_number(name, value);
        }
    }
    let angle = draft.view().num(c"boardAngle");
    if !draft.view().field(c"boardAngle").is_null() && angle != original.view().num(c"boardAngle") {
        draft.set_number(c"boardAngle", fmod(fmod(angle, 180.0) + 180.0, 180.0));
    }
    draft.unset(c"resetHeight");
    draft.unset(c"autoAngle");
    if !draft.view().field(c"maxPlankLength").is_null() {
        let limit = draft.view().num(c"maxPlankLength");
        if limit == 0.0 {
            draft.unset(c"maxPlankLength");
            original.unset(c"maxPlankLength");
        } else if limit < 24.0 {
            draft.set_number(c"maxPlankLength", 24.0);
        }
    }
    if draft.view().count() == 0 {
        temp.unset(c"deck");
    }
}

/// # Safety
/// `state` must be live. `original` and `temp` must be null or separate
/// editable trees, with no other borrows during the call.
#[no_mangle]
pub unsafe extern "C" fn finish_platform_settings(
    state: *mut PlatformEdit,
    original: *mut Json,
    temp: *mut Json,
) {
    if state.is_null() || temp.is_null() || original == temp {
        return;
    }
    // SAFETY: no kind or defaults pointer is needed while finishing.
    let values = PlatformValues::from_native(unsafe { state.read() }, None);
    let (mut saved, mut draft) =
        unsafe { (PlanEdit::from_raw(original), PlanEdit::from_raw(temp)) };
    finish_settings(&values, &mut saved, &mut draft);
}

fn platform_options(surfaces: SurfaceLookup, deck: PlanRef) -> json::Owned {
    let mut options = json::Owned::empty_object();
    let mut opts = options.edit();
    let mut cfg = opts.ensure_object(c"settings");
    let keys = [
        c"boardWidth",
        c"boardGap",
        c"boardAngle",
        c"overhang",
        c"joistSize",
        c"joistSpacing",
        c"beams",
        c"beamSpacing",
        c"posts",
        c"postSpacing",
        c"footings",
        c"skirt",
        c"borderPlanks",
        c"noBorderAgainstWalls",
        c"maxPlankLength",
        c"beamSize",
        c"beamPlies",
        c"beamPosition",
        c"beamEdgeOffset",
        c"postSize",
    ];

    for key in keys {
        cfg.copy_field(deck, key);
    }
    if deck.has(c"height") {
        opts.set_number(c"height", deck.num(c"height"));
    }
    let material = [
        surfaces.override_for(deck, c"decking"),
        deck.text(c"material"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_else(|| default_surface(deck.text(c"kind")));
    opts.set_text(c"material", material);
    opts.set_text(
        c"edges",
        if deck.option(c"railing", true) {
            c"railing"
        } else {
            c"open"
        },
    );
    opts.set_number(c"railHeight", deck.number(c"railingHeight", 36.));
    opts.set_text(c"style", deck.text(c"railingStyle"));
    let steps = deck.field(c"steps");
    opts.set_flag(c"steps", steps.kind() == OBJECT);
    if steps.kind() == OBJECT {
        opts.copy_value(c"priorSteps", steps);
    }
    options
}

fn convertible_deck(drawing: PlanRef, identity: *mut Json) -> Option<i32> {
    let rows = drawing.field(c"decks");
    let index = rows.child_index(identity)?;
    let row = rows.at(index);
    (!row.is(c"kind", c"patio") && rows.id_index(row.id()) == Some(index)).then_some(index)
}

fn convert_platform(library: PlanRef, plan: &mut PlanEdit<'_>, index: i32) -> Option<i32> {
    let drawing = plan.view();
    let deck = drawing.field(c"decks").at(index);
    if deck.is_null() || deck.is(c"kind", c"patio") {
        return None;
    }
    let floor = drawing.field(c"levels").id_index(deck.text(c"levelId"))?;
    let kind = deck.text(c"kind").to_owned();
    let surfaces = SurfaceLookup {
        plan: drawing,
        library,
        loaded: library,
    };
    let options = platform_options(surfaces, deck);
    let paint = [c"framing", c"fascia", c"skirt"]
        .map(|slot| (slot, surfaces.override_for(deck, slot).to_owned()));
    let points = deck_outline(plan.field(c"decks").into_at(index).into_field(c"pts"))?;
    let tag = build_platform(library, plan, floor, &kind, &points, options.view())?;
    let owner = plan.view().field(c"roomTags").at(tag).id().to_owned();
    for (slot, value) in paint {
        if !value.is_empty() {
            if let Some(key) = paint_key(&owner, slot) {
                plan.ensure_object(c"materials").set_text(&key, &value);
            }
        }
    }
    erase_row(library, plan, c"decks", index);
    Some(tag)
}

/// # Safety
/// The drawing is editable and separate from the live scene library.
/// Compare the address with current deck rows before reading it.
#[no_mangle]
pub unsafe extern "C" fn convert_deck_room(p: *mut Json, o: *mut Json) -> *mut Json {
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = convertible_deck(drawing.view(), o) else {
        return null_mut();
    };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(tag) = convert_platform(library, &mut drawing, index) else {
        return null_mut();
    };
    drawing.field(c"roomTags").at(tag).as_mut_ptr()
}

fn deck_railing_fields() -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Edge"),
            c"deckRail.edge",
            wide_str!("Edge type"),
            CHOICE,
        )
        .options(c"railing=Railing|open=Open edge|gate=Gate|steps=Steps to grade");
    fields.add(wide_str!("Edge"),c"deckRail.style",wide_str!("Railing style"),CHOICE).options(c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards");
    fields
        .add(
            wide_str!("Edge"),
            c"height",
            wide_str!("Railing height"),
            POSITIVE,
        )
        .range(36., 12., 120.);
    fields
        .add(
            wide_str!("Edge"),
            c"thickness",
            wide_str!("Thickness"),
            POSITIVE,
        )
        .range(3.5, 1., 24.);
    fields
        .add(
            wide_str!("Edge"),
            c"deckRail.postSpacing",
            wide_str!("Maximum post spacing"),
            POSITIVE,
        )
        .range(72., 24., 1200.);
    fields.add(
        wide_str!("Edge"),
        c"deckRail.postToBeam",
        wide_str!("Posts up to beam"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Edge"),
        c"autoPosts",
        wide_str!("Follow porch for posts"),
        CHECK_BOX,
    );
    fields.add(wide_str!("Edge"), c"label", wide_str!("Label"), LABEL);
    fields.add(
        wide_str!("Edge"),
        c"deckRail.beam",
        wide_str!("Overhead beam"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Materials"),
        c"_finish.railing",
        wide_str!("Railing"),
        CHOICE,
    );
    fields.add(
        wide_str!("Materials"),
        c"_finish.balusters",
        wide_str!("Balusters"),
        CHOICE,
    );
    fields.add(
        wide_str!("Materials"),
        c"_finish.posts",
        wide_str!("Posts"),
        CHOICE,
    );
    fields.add(
        wide_str!("Materials"),
        c"_finish.beam",
        wide_str!("Beam"),
        CHOICE,
    );
    fields.add(
        wide_str!("Materials"),
        c"_clear",
        wide_str!("Restore original materials"),
        CHECK_BOX,
    );
    fields
}

fn apply_deck_railing(mut wall: PlanEdit<'_>, mut draft: json::Owned, inferred: bool) {
    if draft.view().flag(c"autoPosts")
        || inferred && draft.view().field(c"deckRail").flag(c"postToBeam")
    {
        draft.edit().field(c"deckRail").unset(c"postToBeam");
        wall.field(c"deckRail").unset(c"postToBeam");
    }
    draft.edit().unset(c"autoPosts");
    wall.merge(draft);
}

/// # Safety
/// The editor owns the plan and detected faces. Use the graph only to
/// prepare the draft, then validate the wall before committing the edit.
unsafe fn edit_deck_railing(identity: *mut Json) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(row) = DrawingRow::capture(drawing, c"walls", identity) else {
        return;
    };
    let wall = drawing.field(c"walls").resolve_child(identity);
    let Some(mut draft) = wall.duplicate() else {
        return;
    };
    let base = unsafe { PlanRef::from_raw(floor_data()) }.num(c"elevation");
    let faces = DeckFaces {
        plan: drawing,
        graph: unsafe { FaceView::from_raw(app().faces.as_ptr()) },
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut inferred = false;
    let mut beam = false;
    for side in faces.sides().filter(|side| side.wall.same_node(wall)) {
        let bay = bay_context(lib, faces, side, base);
        inferred |= bay.overhead && !wall.field(c"deckRail").has(c"postToBeam");
        beam |= bay.beam;
    }
    let mut edit = draft.edit();
    let mut cfg = edit.ensure_object(c"deckRail");
    if !cfg.view().has(c"beam") {
        cfg.set_flag(c"beam", beam || cfg.view().flag(c"postToBeam"));
    }
    if inferred {
        draft
            .edit()
            .ensure_object(c"deckRail")
            .set_flag(c"postToBeam", true)
    }
    let mut fields = deck_railing_fields();
    if !unsafe {
        edit_surface_fields(
            &mut fields,
            wide_str!("Deck Railing Specification"),
            &mut draft,
            wall,
        )
    } {
        return;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = row.locate(drawing.view()) else {
        return;
    };
    apply_deck_railing(drawing.field(c"walls").at(index), draft, inferred);
    unsafe {
        changed(true);
    }
}

#[test]
fn deck_posts_can_follow_the_porch_or_keep_an_explicit_setting() {
    for (inferred, auto, want, expected) in [
        (true, false, true, None),
        (true, false, false, Some(false)),
        (false, true, false, None),
        (false, false, true, Some(true)),
    ] {
        let mut wall =
            json::Owned::from_bytes(br#"{"deckRail":{"postToBeam":true,"edge":"gate"}}"#).unwrap();
        let mut draft = json::Owned::empty_object();
        draft
            .edit()
            .ensure_object(c"deckRail")
            .set_flag(c"postToBeam", want);
        draft.edit().set_flag(c"autoPosts", auto);
        apply_deck_railing(wall.edit(), draft, inferred);
        let rail = wall.view().field(c"deckRail");
        assert_eq!(
            rail.has(c"postToBeam").then(|| rail.flag(c"postToBeam")),
            expected
        );
        assert!(rail.is(c"edge", c"gate"));
        assert!(!wall.view().has(c"autoPosts"));
    }
}

struct DeckInspector {
    row: DrawingRow,
    view: ViewMark,
    materials: u64,
    uses_base: bool,
    defaults: json::Owned,
    fields: InspectorFields,
    platform: Rc<PlatformForm>,
}

impl DeckInspector {
    fn prepare(
        library: PlanRef,
        catalog: PlanRef,
        drawing: PlanRef,
        identity: *mut Json,
    ) -> Option<Self> {
        let row = DrawingRow::capture(drawing, c"decks", identity)?;
        let decks = drawing.field(c"decks");
        let object = decks.resolve_child(identity);
        if !decks.find_id(object.id()).same_node(object) {
            return None;
        }
        let d = deck_shape(library, drawing, object, None, -1, visiting_specs());
        let patio = object.is(c"kind", c"patio");
        let porch = object.is(c"kind", c"porch");
        let mut defaults = json::Owned::empty_object();
        let mut initial = defaults.edit();
        initial.copy_value(c"deck", object);
        let base = default_surface(object.text(c"kind"));
        let material = if d.slot.is_empty() { base } else { d.material };
        initial.field(c"deck").set_text(c"material", material);
        let steps = object.field(c"steps");
        let has_steps = steps.kind() == OBJECT;
        initial.set_flag(c"steps", has_steps);
        let edge = if has_steps {
            steps.num(c"edge").clamp(0., f64::from(MAX_CORNERS - 1)) as i32
        } else if patio {
            0
        } else {
            let border = legacy_border(drawing, object);
            choose_steps(
                drawing.field(c"walls"),
                object.text(c"levelId"),
                &border,
                if porch { 60. } else { 48. },
            )
            .unwrap_or(0) as i32
        };
        initial.set_number(c"edge", f64::from(edge + 1));
        let mats = surface_choices(library, catalog, drawing);
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("General"),
                c"deck.kind",
                wide_str!("Type"),
                CHOICE,
            )
            .options(c"deck=Deck|porch=Porch|patio=Patio");
        fields
            .add(
                wide_str!("General"),
                c"deck.material",
                wide_str!("Surface"),
                CHOICE,
            )
            .shared_items(&mats);
        fields
            .add(
                wide_str!("General"),
                c"deck.thickness",
                wide_str!("Slab thickness"),
                POSITIVE,
            )
            .range(4., 1., 24.);
        fields.add(
            wide_str!("General"),
            c"_deckArea",
            wide_str!("Area"),
            READ_FIELD,
        );
        fields.add(
            wide_str!("General"),
            c"_deckPerimeter",
            wide_str!("Perimeter"),
            READ_FIELD,
        );
        if !patio {
            fields
                .add(
                    wide_str!("Railing"),
                    c"deck.railing",
                    wide_str!("Rail open edges"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields.add(wide_str!("Railing"),c"deck.railingStyle",wide_str!("Style"),CHOICE).options(c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards");
            fields
                .add(
                    wide_str!("Railing"),
                    c"deck.railingHeight",
                    wide_str!("Height"),
                    POSITIVE,
                )
                .range(36., 12., 120.);
            fields
                .add(
                    wide_str!("Railing"),
                    c"deck.railingMaterial",
                    wide_str!("Material"),
                    CHOICE,
                )
                .shared_items(&mats);
            fields.add(
                wide_str!("Steps"),
                c"steps",
                wide_str!("Steps down to grade"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Steps"),
                    c"edge",
                    wide_str!("Edge number"),
                    INTEGER,
                )
                .range(1., 1., object.field(c"pts").count() as f64);
            fields
                .add(
                    wide_str!("Steps"),
                    c"deck.steps.width",
                    wide_str!("Width"),
                    POSITIVE,
                )
                .range(if porch { 60. } else { 48. }, 18., 600.);
            fields
                .add(
                    wide_str!("Steps"),
                    c"deck.steps.at",
                    wide_str!("Position (0 to 1)"),
                    REAL_VALUE,
                )
                .range(0.5f64, 0., 1.);
        }

        let platform = Rc::new(PlatformForm::add(drawing, &d, initial, &mut fields));
        Some(Self {
            row,
            view: ViewMark::capture(),
            materials: drawing.field(c"materials").stamp(0),
            uses_base: d.material == base,
            defaults,
            fields,
            platform,
        })
    }
    /// # Safety
    /// The editor owns the active window on this thread. All data for
    /// the modal loop lives here or in the inspector's private copy.
    unsafe fn show(mut self) {
        let Some(callback) = InspectorContext::register(self.platform.clone()) else {
            return;
        };
        let mut draft = json::Owned::empty_object();
        let options = Inspector {
            defaults: self.defaults.as_mut_ptr(),
            context: callback.token(),
            on_edit: Some(update_deck),
            ..Default::default()
        };
        if !unsafe {
            self.fields.edit_using(
                wide_str!("Deck, Porch and Patio Specification"),
                &mut draft,
                options,
            )
        } || !self.view.current()
        {
            return;
        }
        // SAFETY: reacquire the scene only after the modal loop and
        // reject removed, replaced or modified rows before any writes.
        let (library, catalog, mut drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().catalog.get()),
                PlanEdit::from_raw(plan()),
            )
        };
        let Some(index) = self.row.locate(drawing.view()) else {
            return;
        };
        if drawing.view().field(c"materials").stamp(0) != self.materials {
            return;
        }
        let ok = save_deck(
            library,
            catalog,
            &mut drawing,
            index,
            &self.platform,
            self.uses_base,
            self.defaults.view(),
            draft.edit(),
        );
        // SAFETY: the normal undo path also handles a failed finish install.
        unsafe { changed(ok) };
    }
}

unsafe extern "C" fn update_deck(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(form) = InspectorContext::<PlatformForm>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    form.update(&ui);
}

fn save_deck(
    library: PlanRef,
    catalog: PlanRef,
    drawing: &mut PlanEdit,
    index: i32,
    platform: &PlatformForm,
    uses_base: bool,
    defaults: PlanRef,
    mut draft: PlanEdit,
) -> bool {
    let object = drawing.view().field(c"decks").at(index);
    if object.is_null() {
        return false;
    }
    let id = object.id().to_owned();
    let old = object.text(c"kind");
    let patio = old == c"patio";
    let steps = draft.view().option(c"steps", defaults.flag(c"steps"));
    let edge = draft.view().number(c"edge", defaults.num(c"edge")) - 1.;
    let mut edits = draft.ensure_object(c"deck");
    let switched = edits.view().has(c"kind") && !edits.view().is(c"kind", old);
    let kind = if switched {
        edits.view().text(c"kind")
    } else {
        old
    };
    let slab = kind == c"patio";
    let porch = kind == c"porch";
    let base = default_surface(kind);
    let clear_height = switched && !edits.view().has(c"height");
    if switched && !edits.view().has(c"material") && (slab != patio || uses_base) {
        edits.set_text(c"material", c"");
    }
    for (key, slots) in [
        (c"material", &[c"decking", c"surface"][..]),
        (c"railingMaterial", &[c"railing"][..]),
    ] {
        if !edits.view().has(key) {
            continue;
        }
        for slot in slots {
            if !apply_surface_choice(drawing.reborrow(), library, catalog, &id, slot, c"") {
                return false;
            }
        }
        let name = edits.view().text(key);
        if name.is_empty() || (key == c"material" && name == base) {
            drawing.field(c"decks").at(index).unset(key);
            edits.unset(key);
        } else if !install_named_finish(drawing.reborrow(), library, catalog, name) {
            return false;
        }
    }
    let mut decks = drawing.field(c"decks");
    let mut saved = decks.at(index);
    if clear_height {
        saved.unset(c"height");
    }
    if steps && !slab {
        let before = saved.view().field(c"steps");
        let mut next = edits.ensure_object(c"steps");
        next.set_number(c"edge", edge);
        if !before.has(c"width") {
            next.default_number(c"width", if porch { 60. } else { 48. });
        }
        if !before.has(c"at") {
            next.default_number(c"at", 0.5);
        }
    } else {
        edits.unset(c"steps");
        saved.unset(c"steps");
    }
    platform.finish(saved.reborrow(), draft.reborrow());
    saved.merge_from(draft.view().field(c"deck"));
    true
}

/// # Safety
/// Called on the editor thread with the active drawing and window.
/// The selection is compared by identity only, including after a modal edit.
#[no_mangle]
pub unsafe extern "C" fn deck_specification(o: *mut Json) -> bool {
    if !editor_available() || o.is_null() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing
        .field(c"walls")
        .resolve_child(o)
        .is(c"kind", c"deck-railing")
    {
        if drawing
            .field(c"walls")
            .resolve_child(o)
            .field(c"deckRail")
            .is(c"edge", c"steps")
            && app().sel.get() == o
        {
            unsafe { edge::edit_selected(None) };
        } else {
            unsafe { edit_deck_railing(o) };
        }
        return true;
    }
    let (library, catalog) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
        )
    };
    let Some(form) = DeckInspector::prepare(library, catalog, drawing, o) else {
        return false;
    };
    unsafe { form.show() };
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlatformTool {
    Deck,
    Porch,
    Patio,
}

impl PlatformTool {
    fn read(command: i32) -> Option<Self> {
        match command {
            DECK => Some(Self::Deck),
            DRAW_PORCH => Some(Self::Porch),
            PATIO => Some(Self::Patio),
            _ => None,
        }
    }

    fn slot(self) -> usize {
        match self {
            Self::Deck => 0,
            Self::Porch => 1,
            Self::Patio => 2,
        }
    }
    fn title(self) -> &'static [u16] {
        match self {
            Self::Deck => wide_str!("New Deck Settings"),
            Self::Porch => wide_str!("New Porch Settings"),
            Self::Patio => wide_str!("New Patio Settings"),
        }
    }
    fn preset(self) -> DeckPreset {
        app().deck_preset.as_array_of_cells()[self.slot()].get()
    }
    fn save(self, next: DeckPreset) {
        app().deck_preset.as_array_of_cells()[self.slot()].set(next);
    }
    fn height(self, drawing: PlanRef, level: i32) -> f64 {
        match self {
            Self::Deck => -7.5,
            Self::Porch => -1.,
            Self::Patio => {
                drawing.settings().number(c"grade", site_grade(drawing))
                    - drawing.field(c"levels").at(level).num(c"elevation")
            }
        }
    }
    fn options(self, preset: &DeckPreset) -> json::Owned {
        let mut options = json::Owned::empty_object();
        let mut row = options.edit();
        if preset.fixed {
            row.set_number(c"height", preset.height);
        }
        let material = fixed_cstr(&preset.material);
        let material = if !material.is_empty() {
            material
        } else if self == Self::Deck {
            c"decking-cedar"
        } else {
            c"concrete-broom"
        };
        row.set_text(c"material", material);
        let edges = fixed_cstr(&preset.edges);
        let default = match self {
            Self::Deck => c"railing",
            Self::Patio => c"open",
            Self::Porch => c"auto",
        };
        row.set_text(c"edges", if edges.is_empty() { default } else { edges });
        row.set_flag(
            c"steps",
            if edges.is_empty() {
                self != Self::Patio
            } else {
                preset.steps
            },
        );
        let style = fixed_cstr(&preset.style);
        row.set_text(
            c"style",
            if style.is_empty() {
                c"balusters"
            } else {
                style
            },
        );
        row.set_number(
            c"railHeight",
            if preset.rail == 0. { 36. } else { preset.rail },
        );
        options
    }

    fn controls(self, height: f64, mats: &InspectorChoices) -> InspectorFields {
        let patio = self == Self::Patio;
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("Platform"),
                c"automatic",
                if patio {
                    wide_str!("At grade")
                } else {
                    wide_str!("Automatic height")
                },
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Platform"),
                c"height",
                wide_str!("Height above floor"),
                DISTANCE,
            )
            .range(height, -12000., 12000.);
        fields
            .add(
                wide_str!("Platform"),
                c"material",
                wide_str!("Surface"),
                CHOICE,
            )
            .shared_items(mats);
        if !patio {
            fields
                .add(
                    wide_str!("Platform"),
                    c"edges",
                    wide_str!("Open edges"),
                    CHOICE,
                )
                .options(c"auto=Railing above 30 inches|railing=Railing|open=No railing");
            fields
                .add(
                    wide_str!("Platform"),
                    c"steps",
                    wide_str!("Steps down to grade"),
                    CHECK_BOX,
                )
                .initial(1.);
            fields.add(wide_str!("Platform"),c"style",wide_str!("Railing style"),CHOICE).options(c"balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards");
            fields
                .add(
                    wide_str!("Platform"),
                    c"railHeight",
                    wide_str!("Railing height"),
                    POSITIVE,
                )
                .range(36., 12., 120.);
        }

        fields
    }
}

/// Return an independent option tree. Fixed-size native fields must
/// contain a terminator inside the field, even for a legacy preset.
#[no_mangle]
pub extern "C" fn deck_preset(command: i32) -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    let Some(tool) = PlatformTool::read(command) else {
        return null_mut();
    };
    tool.options(&tool.preset()).into_raw()
}

fn platform_preset(row: PlanRef) -> DeckPreset {
    DeckPreset {
        fixed: !row.flag(c"automatic"),
        height: row.num(c"height"),
        steps: row.flag(c"steps"),
        rail: row.num(c"railHeight"),
        material: fixed_text(row.text(c"material")),
        edges: fixed_text(row.text(c"edges")),
        style: fixed_text(row.text(c"style")),
    }
}

/// # Safety
/// The editor lends the active catalog, drawing and desktop while
/// preparing the detached controls and applying an accepted change.
unsafe fn edit_deck_preset(reset: bool) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let Some(tool) = PlatformTool::read(app().variant.get()) else {
        return;
    };
    let _guard = EditorGuard::enter();
    let view = ViewMark::capture();
    let initial = tool.preset();
    if reset {
        tool.save(DeckPreset::default());
    } else {
        let mut draft = tool.options(&initial);
        // SAFETY: finish all reads before dispatching the inspector.
        let (drawing, library, catalog) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().catalog.get()),
            )
        };
        let choices = finish_picker(library, catalog, drawing);
        let height = tool.height(drawing, app().level.get());
        draft.edit().set_flag(c"automatic", !initial.fixed);
        if !initial.fixed {
            draft.edit().set_number(c"height", height);
        }
        let mut fields = tool.controls(height, &choices);
        // SAFETY: the caller owns the private draft and every choice.
        let accepted = unsafe { fields.edit(tool.title(), &mut draft) };
        if !mark.current()
            || !view.current()
            || PlatformTool::read(app().variant.get()) != Some(tool)
            || tool.preset() != initial
        {
            return;
        }
        if accepted {
            tool.save(platform_preset(draft.view()));
        }
    }
    unsafe {
        update_ui();
        redraw();
    }
}

fn add_patio(mut plan: PlanEdit, level: i32, points: json::Owned, opts: PlanRef) -> Option<i32> {
    let floor = plan.view().field(c"levels").at(level);
    if floor.is_null() {
        return None;
    }
    let id = floor.id().to_owned();
    let index = plan.view().field(c"decks").count();
    let mut patio = plan.append_entity(c"decks", Some(&id));
    if patio.view().is_null() {
        return None;
    }
    patio.set_text(c"kind", c"patio");
    patio.replace(c"pts", points);
    if opts.has(c"height") {
        patio.set_number(c"height", opts.num(c"height"));
    }
    if !opts.text(c"material").is_empty() {
        patio.set_text(c"material", opts.text(c"material"));
    }
    Some(index)
}

/// # Safety
/// The sketch tool lends a readable outline and the active document
/// is editable. Copy the outline before modifying the drawing.
unsafe extern "C" fn finish_deck(pts: *mut Json) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let Some(tool) = PlatformTool::read(app().variant.get()) else {
        return;
    };
    let Some(mut points) = unsafe { PlanRef::from_raw(pts) }.duplicate() else {
        return;
    };
    if ring_signed_area(points.view()) < 576. {
        unsafe { notice(wide_ptr!("Draw a platform of at least four square feet.")) };
        return;
    }
    let mut options = tool.options(&tool.preset());
    options
        .edit()
        .merge_from(unsafe { PlanRef::from_raw(app().tool_options.get()) });
    let level = app().level.get();
    if !mark.current() {
        return;
    }
    if tool == PlatformTool::Porch && !app().main.get().is_null() {
        if let Some(outline) = deck_outline(points.edit()) {
            unsafe { edge::create(level, &outline, options.view()) };
        }
        return;
    }
    // SAFETY: no drawing or sketch borrow crosses the selection update.
    let (library, mut drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    let (group, index) = if tool == PlatformTool::Patio {
        (
            c"decks",
            add_patio(drawing.reborrow(), level, points, options.view()),
        )
    } else {
        let kind = if tool == PlatformTool::Porch {
            c"porch"
        } else {
            c"deck"
        };
        (
            c"roomTags",
            deck_outline(points.edit()).and_then(|outline| {
                build_platform(library, &mut drawing, level, kind, &outline, options.view())
            }),
        )
    };
    if let Some(i) = index {
        let row = drawing.field(group).at(i).as_mut_ptr();
        unsafe { select_one(row) };
    }
    unsafe { changed(index.is_some()) };
}

#[test]
fn platform_defaults_stay_inside_each_native_field() {
    let mut preset = DeckPreset {
        material: [65; 256],
        edges: [66; 16],
        style: [67; 32],
        ..Default::default()
    };
    for (kind, edge, m, steps) in [
        (PlatformTool::Deck, c"railing", c"decking-cedar", true),
        (PlatformTool::Porch, c"auto", c"concrete-broom", true),
        (PlatformTool::Patio, c"open", c"concrete-broom", false),
    ] {
        let options = kind.options(&preset);
        let row = options.view();
        assert!(row.is(c"material", m) && row.is(c"edges", edge) && row.is(c"style", c"balusters"));
        assert_eq!(row.flag(c"steps"), steps);
        assert_eq!(row.num(c"railHeight"), 36.);
        assert!(!row.has(c"height"));
    }
    preset.fixed = true;
    preset.height = -5.;
    preset.rail = 42.;
    preset.edges = fixed_text(c"railing");
    preset.style = fixed_text(c"metal");
    preset.material = fixed_text(c"cedar");
    let options = PlatformTool::Deck.options(&preset);
    assert!(platform_preset(options.view()) == preset);
    assert!(PlatformTool::read(i32::MAX).is_none());
    assert!(deck_preset(DECK).is_null());
}

#[test]
fn stored_platform_conversion_validates_the_deck_and_transfers_its_finish() {
    let mut drawing = json::Owned::from_bytes(
        br#"{
        "levels":[{"id":"L","height":96}],"walls":[],"settings":{"grade":-12},
        "decks":[{"id":"D","levelId":"L","kind":"deck","boardWidth":8,
         "pts":[{"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120}]}],
        "materials":{"D:framing":"steel","D:decking":"cedar"}
    }"#,
    )
    .unwrap();
    let deck = drawing.view().field(c"decks").at(0);
    let mut other = deck.duplicate().unwrap();
    assert!(convertible_deck(drawing.view(), other.as_mut_ptr()).is_none());
    assert_eq!(
        convertible_deck(drawing.view(), deck.as_ptr().cast_mut()),
        Some(0)
    );
    let index = convert_platform(PlanRef::empty(), &mut drawing.edit(), 0).unwrap();
    let p = drawing.view();
    assert_eq!(p.field(c"decks").count(), 0);
    let tag = p.field(c"roomTags").at(index);
    assert_eq!(tag.field(c"deck").num(c"boardWidth"), 8.);
    for (key, value) in [(c"framing", c"steel"), (c"floor", c"cedar")] {
        assert!(p
            .field(c"materials")
            .is(&paint_key(tag.id(), key).unwrap(), value));
    }
    assert_eq!(p.field(c"materials").count(), 2);
}

#[no_mangle]
pub unsafe extern "C" fn deck_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if cmd == NEW_DECK_OPTIONS || cmd == RESET_DECK_OPTIONS {
        edit_deck_preset(cmd == RESET_DECK_OPTIONS);
        return true;
    }
    if cmd == DECK_TO_ROOM {
        let old = app().sel.get();
        // SAFETY: validate by identity while the selection still belongs
        // to this drawing. Clearing selection does not dispatch messages.
        let Some(index) = convertible_deck(unsafe { PlanRef::from_raw(plan()) }, old) else {
            return true;
        };
        unsafe { select_one(null_mut()) };
        let (library, mut drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(plan()),
            )
        };
        let tag = convert_platform(library, &mut drawing, index);
        if let Some(index) = tag {
            let selected = drawing.field(c"roomTags").at(index).as_mut_ptr();
            unsafe { select_one(selected) };
        }
        unsafe { changed(tag.is_some()) };
        return true;
    }
    if cmd == PORCH_EDGE {
        unsafe { edge::edit_selected(None) };
        return true;
    }
    if cmd == DECK_RAIL {
        begin_variant(HALF_WALL, cmd, None);
        return true;
    }
    if cmd == DECK || cmd == DRAW_PORCH || cmd == PATIO {
        begin_sketch(
            if cmd == PATIO { PATIO } else { DECK },
            cmd,
            true,
            Some(finish_deck),
            None,
        );
        return true;
    }
    if cmd != DECK_DETAILS {
        return false;
    }
    if deck_specification(app().sel.get()) {
        return true;
    }
    // SAFETY: the current room graph and catalog are read only until
    // the room inspector opens. Tags may have been deleted.
    let (library, drawing, faces) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    };
    let platform = |tag| {
        room_platform_kind(
            library,
            drawing,
            drawing.field(c"roomTags").resolve_child(tag),
        )
        .is_some()
    };
    let i = faces.room_at(app().mouse.get());
    if platform(app().sel.get()) {
        room_specification(app().sel.get(), -1i32);
    } else if faces.room(i).is_some_and(|room| platform(room.tag)) {
        room_specification(null_mut::<Json>(), i);
    } else {
        notice(wide_ptr!("Select a deck, porch or railing first."));
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn deck_draw(a: V, b: V) -> bool {
    if app().variant.get() != DECK_RAIL {
        return false;
    }
    let w: *mut Json = draw_railing(plan(), floor_data(), a, b, true);
    if !w.is_null() {
        select_one(w);
        changed(true);
    }
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_tree(source: &str, edit: impl FnOnce(&mut PlanEdit<'_>)) {
        // SAFETY: the parsed tree has one owner and no views escape the closure.
        unsafe {
            let tree = parse(source.as_ptr().cast_mut().cast(), source.len());
            assert!(!tree.is_null());
            edit(&mut PlanEdit::from_raw(tree));
            drop(tree);
        }
    }

    fn border(points: &[(f64, f64)]) -> Vec<Edge> {
        points
            .iter()
            .map(|&(x, y)| Edge {
                p: v(x, y),
                ..Default::default()
            })
            .collect()
    }

    fn points(ring: &[V]) -> Vec<(f64, f64)> {
        ring.iter().map(|p| (p.x, p.y)).collect()
    }

    const NOTCHED: [(f64, f64); 8] = [
        (0., 0.),
        (100., 0.),
        (100., 100.),
        (70., 100.),
        (70., 40.),
        (30., 40.),
        (30., 100.),
        (0., 100.),
    ];

    #[test]
    fn scan_lines_find_each_bay_once() {
        let ring = corners(&border(&NOTCHED));
        let mut spans = Vec::new();
        let mut across = |t: f64| {
            scan_into(&ring, v(1., 0.), v(0., 1.), t, &mut spans);
            spans.iter().map(|s| (s.lo, s.hi)).collect::<Vec<_>>()
        };
        assert_eq!(across(70.), [(0., 30.), (70., 100.)]);
        assert_eq!(across(20.), [(0., 100.)]);
        assert_eq!(across(39.99), [(0., 100.)]);
        assert_eq!(across(40.), [(0., 30.), (70., 100.)]);
        assert!(across(100.).is_empty() && across(-1.).is_empty());
        // A comb with more than 64 corners leaves the stack buffer.
        let mut comb = vec![v(0., 0.), v(400., 0.)];
        for i in (0..20).rev() {
            let x = i as f64 * 20.0;
            comb.extend([v(x + 10., 5.), v(x + 10., 50.), v(x, 50.), v(x, 5.)]);
        }
        scan_into(&comb, v(1., 0.), v(0., 1.), 25., &mut spans);
        assert_eq!(spans.len(), 20);
        assert!(spans.iter().all(|s| s.hi - s.lo == 10.));
    }

    #[test]
    fn native_scan_stops_at_the_capacity() {
        let mut ring = corners(&border(&NOTCHED));
        let mut out = [Range1 { lo: -1., hi: -1. }; 3];
        let mut call = |n: i32, capacity: i32| {
            // SAFETY: both arrays hold at least the given number of items.
            unsafe {
                line_intervals(
                    ring.as_mut_ptr(),
                    n,
                    v(1., 0.),
                    v(0., 1.),
                    70.,
                    out.as_mut_ptr(),
                    capacity,
                )
            }
        };
        assert_eq!((call(8, 0), call(2, 3), call(8193, 3)), (0, 0, 0));
        assert_eq!(call(8, 1), 1);
        assert_eq!((out[0].hi, out[1].hi), (30., -1.));
        // SAFETY: the buffers are large enough for both calls.
        let n = unsafe {
            line_intervals(
                ring.as_mut_ptr(),
                8,
                v(1., 0.),
                v(0., 1.),
                70.,
                out.as_mut_ptr(),
                3,
            )
        };
        assert_eq!((n, out[1].lo, out[2].hi), (2, 70., -1.));
    }

    #[test]
    fn offsets_return_where_a_side_leaves_the_house() {
        let mut square = border(&[(0., 0.), (50., 0.), (100., 0.), (100., 80.), (0., 80.)]);
        square[0].fixed = true;
        let moved = move_border(&square, &[3., 0., 0., 0., 0.], true);
        assert_eq!(
            points(&corners(&moved)),
            [
                (0., 3.),
                (50., 3.),
                (50., 0.),
                (100., 0.),
                (100., 80.),
                (0., 80.)
            ]
        );
        let fixed: Vec<bool> = moved.iter().map(|edge| edge.fixed).collect();
        assert_eq!(fixed, [true, false, false, false, false, false]);
        assert_eq!(inset(&square, 2., 0.).len(), 5);
        assert!(inset(&[], 2., 0.).is_empty());
    }

    #[test]
    fn repair_keeps_the_steps_on_their_side() {
        let source = r#"{"id":"d","pts":[{"x":0,"y":0},{"x":0,"y":100},{"x":0.1,"y":100},
            {"x":200,"y":100},{"x":200,"y":0},{"x":0,"y":0}],
            "kind":"deck","steps":{"edge":4,"at":0.25}}"#;
        with_tree(source, |o| {
            repair_deck(o);
            let pts = o.view().field(c"pts");
            let ring: Vec<V> = pts.children().map(|p| p.xy()).collect();
            assert_eq!(
                points(&ring),
                [(200., 0.), (200., 100.), (0., 100.), (0., 0.)]
            );
            // The side from (200, 0) to the origin now runs the other way.
            let steps = o.view().field(c"steps");
            assert_eq!((steps.num(c"edge"), steps.num(c"at")), (3., 0.75));
            assert_eq!(o.view().at(1).key(), Some(c"pts"));
        });
        let source = r#"{"pts":[{"x":0,"y":0},{"x":9,"y":0}],"steps":{"edge":0}}"#;
        with_tree(source, |o| {
            repair_deck(o);
            assert!(o.view().field(c"steps").is_null());
            assert_eq!(o.view().field(c"pts").count(), 2);
        });
    }

    #[test]
    fn railings_fill_only_the_exposed_gaps() {
        let source = r#"[
            {"levelId":"l","a":{"x":80,"y":0},"b":{"x":60,"y":0}},
            {"levelId":"l","a":{"x":-20,"y":0},"b":{"x":10,"y":0}},
            {"levelId":"l","a":{"x":60.5,"y":0},"b":{"x":70,"y":0}},
            {"levelId":"l","a":{"x":20,"y":9},"b":{"x":30,"y":9}},
            {"levelId":"other","a":{"x":0,"y":0},"b":{"x":100,"y":0}}
        ]"#;
        with_tree(source, |walls| {
            let cuts = covered_spans(walls.view(), c"l", v(0., 0.), v(100., 0.));
            let gaps = open_spans(&cuts, 100.);
            let gaps: Vec<_> = gaps.iter().map(|gap| (gap.lo, gap.hi)).collect();
            assert_eq!(gaps, [(10., 60.), (80., 100.)]);
        });
        assert!(open_spans(&[Range1 { lo: 0.5, hi: 99.5 }], 100.).is_empty());
        assert_eq!(open_spans(&[], 100.).len(), 1);
    }

    #[test]
    fn loose_deck_keeps_its_profile_and_supports_without_native_arrays() {
        let drawing = json::Owned::from_bytes(
            br#"{"levels":[{"id":"main","elevation":24}],
            "decks":[{"id":"d","kind":"deck","levelId":"main","height":-3,"railingStyle":"cable",
            "pts":[{"x":0,"y":0},{"x":144,"y":0},{"x":144,"y":120},{"x":0,"y":120}]}]}"#,
        )
        .unwrap();
        let plan = drawing.view();
        let owner = plan.field(c"decks").at(0);
        let deck = deck_shape(PlanRef::empty(), plan, owner, None, -1, false);
        assert_eq!(deck.height_at(v(70., 50.)), 21.);
        assert!(!deck.height_at(v(-20., -20.)).is_finite());
        assert!(!deck.parts.is_empty());
        assert_eq!(deck.rails.pieces().len(), 4);
        assert!(deck
            .rails
            .pieces()
            .iter()
            .all(|p| p.style == c"cable" && p.owner.same_node(owner)));
        assert!(
            deck.deck.outline.is_null()
                && deck.deck.parts.is_null()
                && deck.deck.rails.runs.is_null()
        );
    }

    #[test]
    fn native_layout_rejects_invalid_sizes_before_reading_parts() {
        let mut q = [v(0., 0.), v(10., 0.), v(0., 10.)];
        let mut deck = Deck {
            n: 3,
            outline: q.as_mut_ptr(),
            used: 1,
            cap: 0,
            ..Deck::default()
        };
        // Only the outline is supplied. Invalid lengths must never be read.
        unsafe {
            assert_eq!(deck_at(&mut deck, v(1., 1.)), f64::NEG_INFINITY);
            deck.used = 0;
            assert_eq!(deck_at(&mut deck, v(1., 1.)), 0.);
            deck.n = i32::MAX;
            assert_eq!(deck_at(&mut deck, v(1., 1.)), f64::NEG_INFINITY);
        }
    }

    #[test]
    fn layout_stops_at_the_part_limit_and_drops_covered_supports() {
        let mut b = DeckLayout::new(PlanRef::empty(), PlanRef::empty(), PlanRef::empty());
        for i in 0..3 {
            b.pier(DK_POST, v(i as f64 * 50., 0.), v(1., 0.), 4., 0., 10.);
        }
        b.plank(DK_JOIST, v(0., 0.), v(90., 0.), 1.5, 0., 7., 0.);
        b.clear_supports(|center| center.x < 60.);
        assert_eq!(b.deck.counts[DK_POST as usize], 1);
        assert_eq!(b.deck.lengths[DK_POST as usize], 10.);
        assert_eq!(b.parts.len(), 2);
        for _ in 0..MAX_PARTS {
            b.add_part(DK_PLANK, [V::default(); 4], 0., 1., 1., 0.);
        }
        assert!(b.deck.limited);
        assert_eq!(b.deck.counts[DK_PLANK as usize] as usize, MAX_PARTS - 2);
        // SAFETY: there are no rails, and the deck is released once.
        unsafe {
            let mut deck = b.into_native();
            assert_eq!(deck.used as usize, MAX_PARTS);
            assert_eq!((*deck.parts).type_, DK_POST);
            free_deck(&raw mut deck);
            assert!(deck.parts.is_null() && deck.used == 0);
        }
    }

    #[test]
    fn wide_gates_meet_in_the_middle() {
        let gate = |len: f64| gate_openings(&[v(0., -1.), v(len, -1.), v(len, 1.), v(0., 1.)]);
        let (leaves, n) = gate(60.);
        assert_eq!((n, leaves[0].0.x, leaves[0].1.x), (1, 0.5, 59.5));
        let (leaves, n) = gate(80.);
        let ends = leaves.map(|(hinge, latch)| (hinge.x, latch.x));
        assert_eq!((n, ends), (2, [(0.5, 39.5), (79.5, 40.5)]));
    }

    #[test]
    fn automatic_choices_clear_the_saved_values() {
        let state = PlatformValues {
            angle: 30.,
            porch: true,
            ..Default::default()
        };
        with_tree(
            r#"{"height":-9,"boardAngle":45,"maxPlankLength":96}"#,
            |o| {
                let source = r#"{"_porchFloor":"slab","deck":{"resetHeight":true,"height":-7,
                "boardAngle":-30,"maxPlankLength":0}}"#;
                with_tree(source, |temp| {
                    finish_settings(&state, o, temp);
                    assert!(temp.view().is(c"_floorMaterial", c"concrete-broom"));
                    assert!(temp.view().field(c"_porchFloor").is_null());
                    assert_eq!(temp.view().field(c"deck").count(), 1);
                    assert_eq!(temp.view().field(c"deck").num(c"boardAngle"), 150.);
                    assert_eq!(o.view().count(), 1);
                });
                let source = r#"{"deck":{"autoAngle":true,"boardAngle":10}}"#;
                with_tree(source, |temp| {
                    finish_settings(&state, o, temp);
                    assert!(temp.view().field(c"deck").is_null());
                    assert_eq!(o.view().count(), 0);
                });
            },
        );
    }

    #[test]
    fn surfaces_and_lumber_match_by_name() {
        assert!(masonry(c"stone-gray") && masonry(c"stained-concrete"));
        assert!(!masonry(c"decking-stone") && !masonry(c""));
        assert_eq!(joist_depth(c"2x12"), 11.25);
        assert_eq!(joist_depth(c"unknown"), 7.25);
    }
}
