//! Split, trim, extend, offset, join, convert and stretch CAD shapes.
//!
//! Every edit works on a slot of the live `cadShapes` list. An address from
//! the host, the pointer or the selection is an identity only. It is looked
//! up in the drawing that is open now and never read.
//!
//! The drawing is reached through a `PlanRef` or a `PlanEdit` made in a small
//! unsafe block. Its contract rules out other edits while it is in use, so no
//! view may be alive when one of the functions that opens a form, publishes
//! an edit or picks a tool is called. Each of those takes what it needs by
//! value and looks the drawing up again afterwards.
#![deny(unsafe_op_in_unsafe_fn, unused_unsafe)]

use crate::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::rc::Rc;

const SHAPES: &CStr = c"cadShapes";

/// A joined path has at most this many points, and a search for hits visits
/// at most this many edges of a boundary.
const MAX_POINTS: i32 = 65_536;

/// Everything that makes a shape more than an open path.
const CURVE_KEYS: [&CStr; 12] = [
    c"r",
    c"rx",
    c"ry",
    c"rot",
    c"rect",
    c"box",
    c"oval",
    c"closed",
    c"fill",
    c"infinite",
    c"arrowStart",
    c"arrowEnd",
];

/// What a piece of a shape takes over from it, in the stored order.
const PEN_KEYS: [&CStr; 8] = [
    c"color",
    c"weight",
    c"dash",
    c"layer",
    c"construction",
    c"label",
    c"arrowStart",
    c"arrowEnd",
];

const CONTROL_KEY: i32 = 17;
const SUSPEND_KEY: i32 = 83;
/// The Ctrl bit of a mouse message.
const CONTROL_HELD: u64 = 8;

fn vertex(o: PlanRef<'_>, i: i32) -> V {
    o.field(c"pts").at(i).xy()
}

fn open_line(o: PlanRef<'_>) -> bool {
    (o.is(c"kind", c"line") || o.is(c"kind", c"polyline"))
        && !o.flag(c"closed")
        && o.field(c"pts").count() >= 2
}

fn straight_line(o: PlanRef<'_>) -> bool {
    open_line(o) && o.field(c"pts").count() == 2
}

/// The slot of a shape that still belongs to this drawing. The address is
/// compared and never read, so a retired shape or a foreign tree is refused.
fn shape_slot(drawing: PlanRef<'_>, identity: *mut Json) -> Option<i32> {
    drawing.field(SHAPES).child_index(identity)
}

pub(crate) fn selected_cad(drawing: PlanRef<'_>, level: i32, row: PlanRef<'_>) -> bool {
    !row.is_null()
        && row.is(c"levelId", drawing.field(c"levels").at(level).id())
        && drawing.field(SHAPES).find_id(row.id()).same_node(row)
}

/// # Safety
/// The editor owns the active drawing. The argument is an identity only.
#[no_mangle]
pub unsafe extern "C" fn cad_selected(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: this thread owns the drawing, which is only read here.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(SHAPES).resolve_child(o);
    selected_cad(drawing, app().level.get(), row)
}

/// Make one row the whole selection. An empty view clears it.
fn select_row(row: PlanRef<'_>) {
    if !editor_available() {
        return;
    }
    // SAFETY: on the editor thread. Selecting stores the address of the row
    // and reads nothing through it.
    unsafe { select_one(row.as_ptr().cast_mut()) };
}

/// Add a row to the selection, or take it out again.
fn toggle_row(row: PlanRef<'_>) {
    // SAFETY: the call checks its own thread. The address is only stored and
    // compared.
    unsafe { toggle_selection(row.as_ptr().cast_mut()) };
}

/// Select these shapes in order. Without any, the selection stays as it is.
fn select_shapes(drawing: PlanRef<'_>, slots: impl IntoIterator<Item = i32>) {
    for (i, slot) in slots.into_iter().enumerate() {
        let row = drawing.field(SHAPES).at(slot);
        if i == 0 {
            select_row(row);
        } else {
            toggle_row(row);
        }
    }
}

/// The addresses of the selected items, as identities only.
fn selected_rows() -> Vec<*mut Json> {
    (0..selection_count()).map(|i| selected_at(i)).collect()
}

/// The layer a shape is drawn on. An override in the drawing comes first.
fn shape_layer<'a>(drawing: PlanRef<'a>, shape: PlanRef<'a>) -> &'a CStr {
    let own = shape.text(c"layer");
    assigned_layer(drawing, SHAPES, shape, Some(own)).unwrap_or(own)
}

fn shape_locked(drawing: PlanRef<'_>, shape: PlanRef<'_>) -> bool {
    // Only catalog objects and notes take a layer from the library.
    group_locked(PlanRef::empty(), drawing, SHAPES, shape)
}

/// Remove shapes with their layer and paint overrides.
fn erase_shapes(drawing: &mut PlanEdit<'_>, mut slots: Vec<i32>) {
    // From the back, so that the slots still to be removed stay valid.
    slots.sort_unstable_by(|a, b| b.cmp(a));
    for slot in slots {
        erase_row(PlanRef::empty(), drawing, SHAPES, slot);
    }
}

fn intersect(a: V, u: V, b: V, w: V) -> Option<(f64, f64)> {
    let det = cross(u, w);
    if det.abs() < 1e-10 {
        return None;
    }
    let diff = sub(b, a);
    let t = cross(diff, w) / det;
    let s = cross(diff, u) / det;
    (t.is_finite() && s.is_finite()).then_some((t, s))
}

fn closest_edge(pts: PlanRef<'_>, closed: bool, p: V) -> Option<(i32, V)> {
    let mut best = 1e30;
    let n = pts.count();
    let mut edge = None;
    let count = if closed { n } else { n - 1 };
    for i in 0..count {
        let a = pts.at(i).xy();
        let b = pts.at((i + 1) % n).xy();
        let hit = closest(p, a, b);
        let distance = dist(p, hit);
        if distance < best && dist(a, b) > 0.05 {
            best = distance;
            edge = Some((i, hit));
        }
    }
    edge
}

fn clear_shape(shape: &mut PlanEdit<'_>) {
    for key in CURVE_KEYS {
        shape.unset(key);
    }
}

/// Append a shape drawn with the pen of the shape in `source`, and return its
/// slot. An arrow is copied only if the piece keeps that end of the source.
/// Without a kind it is a line or a polyline, depending on its points.
fn piece(
    drawing: &mut PlanEdit<'_>,
    source: i32,
    kind: Option<&CStr>,
    pts: json::Owned,
    first: bool,
    last: bool,
) -> Option<i32> {
    // Finish reading the source before the list grows.
    let view = drawing.view();
    let shape = view.field(SHAPES).at(source);
    let level = shape.text(c"levelId").to_owned();
    let layer = shape_layer(view, shape).to_owned();
    let pen: Vec<_> = PEN_KEYS
        .into_iter()
        .filter(|&key| (first || key != c"arrowStart") && (last || key != c"arrowEnd"))
        .filter_map(|key| Some((key, shape.field(key).duplicate()?)))
        .collect();
    let mut row = drawing.append_entity(SHAPES, Some(&level));
    if row.view().is_null() {
        return None;
    }
    for (key, value) in pen {
        row.replace(key, value);
    }
    if !layer.is_empty() {
        row.set_text(c"layer", &layer);
    }
    let simple = if pts.view().count() == 2 {
        c"line"
    } else {
        c"polyline"
    };
    row.set_text(c"kind", kind.unwrap_or(simple));
    row.replace(c"pts", pts);
    drawing.view().field(SHAPES).count().checked_sub(1)
}

/// Append copies of stored points with everything that is kept on them.
fn copy_points(path: &mut json::Owned, pts: PlanRef<'_>, order: impl Iterator<Item = i32>) {
    let mut path = path.edit();
    for i in order {
        if let Some(point) = pts.at(i).duplicate() {
            path.append_owned(point);
        }
    }
}

/// How far along a sweep a point lies, from 0 at its start to 1 at its end.
fn arc_position(start: V, center: V, sweep: f64, q: V) -> f64 {
    let u = sub(start, center);
    let w = sub(q, center);
    let mut a = atan2(cross(u, w), dot(u, w));
    if a * sweep < 0.0 && fabs(a) > 1e-09 {
        a += if sweep > 0.0 {
            2.0 * std::f64::consts::PI
        } else {
            -2.0 * std::f64::consts::PI
        };
    }
    a / sweep
}

/// What stays of an open path that is cut within one of its edges. The head
/// runs from the start to the first point, the tail from the second point to
/// the end. Either can be dropped.
#[derive(Clone, Copy)]
struct Cut {
    edge: i32,
    head: Option<V>,
    tail: Option<V>,
}

impl Cut {
    fn head_path(self, pts: PlanRef<'_>) -> Option<json::Owned> {
        let end = self.head?;
        let mut path = json::Owned::empty_array();
        copy_points(&mut path, pts, 0..=self.edge);
        if dist(pts.at(self.edge).xy(), end) > 0.001 {
            path.edit().append_owned(owned_point(end));
        }
        (path.view().count() >= 2).then_some(path)
    }

    fn tail_path(self, pts: PlanRef<'_>) -> Option<json::Owned> {
        let start = self.tail?;
        let mut path = json::Owned::empty_array();
        if dist(pts.at(self.edge + 1).xy(), start) > 0.001 {
            path.edit().append_owned(owned_point(start));
        }
        copy_points(&mut path, pts, self.edge + 1..pts.count());
        (path.view().count() >= 2).then_some(path)
    }
}

/// Replace a shape by what is left of it and select that.
fn replace_segments(drawing: &mut PlanEdit<'_>, index: i32, cut: Cut) -> bool {
    let (head, tail) = {
        let pts = drawing.view().field(SHAPES).at(index).field(c"pts");
        (cut.head_path(pts), cut.tail_path(pts))
    };
    let one = head.and_then(|path| piece(drawing, index, None, path, true, false));
    let two = tail.and_then(|path| piece(drawing, index, None, path, false, true));
    if one.is_none() && two.is_none() {
        return false;
    }
    select_shapes(drawing.view(), one.into_iter().chain(two));
    erase_shapes(drawing, vec![index]);
    true
}

/// Turn a shape into this open path without moving it in the list.
fn open_shape(drawing: &mut PlanEdit<'_>, index: i32, kind: Option<&CStr>, pts: json::Owned) {
    let mut row = drawing.field(SHAPES).into_at(index);
    clear_shape(&mut row);
    if let Some(kind) = kind {
        row.set_text(c"kind", kind);
    }
    row.replace(c"pts", pts);
    select_row(row.view());
}

/// Cut a shape at the point nearest to `q`. A closed shape opens there.
fn split_shape(drawing: &mut PlanEdit<'_>, index: i32, q: V) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let n = shape.field(c"pts").count();
    if n == 0 {
        return false;
    }
    if shape.is(c"kind", c"circle") {
        split_circle(drawing, index, q)
    } else if shape.is(c"kind", c"arc") && n == 3 {
        split_arc(drawing, index, q)
    } else if shape.is(c"kind", c"line") || shape.is(c"kind", c"polyline") {
        split_path(drawing, index, q)
    } else {
        false
    }
}

fn split_circle(drawing: &mut PlanEdit<'_>, index: i32, q: V) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let center = vertex(shape, 0);
    let r = shape.num(c"r");
    if r <= 0.05 || dist(q, center) < 1e-08 {
        return false;
    }
    let u = mul(unit(sub(q, center)), r);
    let arc = owned_ring([
        add(center, rotate(u, 0.001)),
        sub(center, u),
        add(center, rotate(u, -0.001)),
    ]);
    open_shape(drawing, index, Some(c"arc"), arc);
    true
}

fn split_arc(drawing: &mut PlanEdit<'_>, index: i32, q: V) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let (a, b) = (vertex(shape, 0), vertex(shape, 2));
    let Some((center, sweep)) = arc_through(a, vertex(shape, 1), b) else {
        return false;
    };
    if dist(q, center) < 1e-06 {
        return false;
    }
    let t = arc_position(a, center, sweep, q);
    let radial = sub(a, center);
    let x = add(center, rotate(radial, t * sweep));
    if t <= 0.0 || t >= 1.0 || dist(x, a) < 0.05 || dist(x, b) < 0.05 {
        return false;
    }
    let before = add(center, rotate(radial, t * sweep * 0.5));
    let after = add(center, rotate(radial, (1.0 + t) * sweep * 0.5));
    let one = owned_ring([a, before, x]);
    let two = owned_ring([x, after, b]);
    let one = piece(drawing, index, Some(c"arc"), one, true, false);
    let two = piece(drawing, index, Some(c"arc"), two, false, true);
    select_shapes(drawing.view(), one.into_iter().chain(two));
    erase_shapes(drawing, vec![index]);
    true
}

fn split_path(drawing: &mut PlanEdit<'_>, index: i32, q: V) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let pts = shape.field(c"pts");
    let n = pts.count();
    let a = vertex(shape, 0);
    let closed = shape.flag(c"closed");
    let Some((edge, at)) = closest_edge(pts, closed, q) else {
        return false;
    };
    if shape.is(c"kind", c"line") {
        let fraction = dist(a, at) / dist(a, vertex(shape, 1));
        if fraction < 0.01 || fraction > 0.99 {
            return false;
        }
    }
    if closed {
        // Walk once around, starting and ending at the new opening.
        let corners = (1..=n)
            .map(|j| pts.at((edge + j) % n).xy())
            .filter(|&corner| dist(corner, at) > 0.001);
        let ring = owned_ring(std::iter::once(at).chain(corners).chain([at]));
        open_shape(drawing, index, None, ring);
        return true;
    }
    if (edge == 0 && dist(at, a) < 0.05) || (edge == n - 2 && dist(at, vertex(shape, n - 1)) < 0.05)
    {
        return false;
    }
    let cut = Cut {
        edge,
        head: Some(at),
        tail: Some(at),
    };
    replace_segments(drawing, index, cut)
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. The shape is an identity only. No callback runs.
#[no_mangle]
pub unsafe extern "C" fn cad_split(o: *mut Json, q: V) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: this thread owns the drawing and nothing else borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = shape_slot(drawing.view(), o) else {
        return false;
    };
    split_shape(&mut drawing, index, q)
}

/// The end of a line that stays when it is cut or extended to `x`.
fn keep_end(line: PlanRef<'_>, x: V, click: V) -> V {
    let a = vertex(line, 0);
    let b = vertex(line, 1);
    let d = unit(sub(b, a));
    let p = dot(sub(a, x), d);
    let q = dot(sub(b, x), d);
    let side = dot(sub(click, x), d);
    let first = if fabs(side) < 1e-06 || p * q >= 0.0 {
        fabs(p) >= fabs(q)
    } else {
        p * side > 0.0
    };
    if first {
        a
    } else {
        b
    }
}

fn same_pen(drawing: PlanRef<'_>, a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    a.text(c"color") == b.text(c"color")
        && a.text(c"dash") == b.text(c"dash")
        && shape_layer(drawing, a) == shape_layer(drawing, b)
        && a.number(c"weight", 1.0) == b.number(c"weight", 1.0)
        && a.flag(c"construction") == b.flag(c"construction")
}

/// A line of a corner, and the point on it that was picked to say which side
/// of the corner to keep.
#[derive(Clone, Copy)]
struct CornerLine {
    slot: i32,
    pick: V,
}

/// Trim or extend two straight lines to a common corner. Leave it sharp,
/// round it off with this radius, or cut it off at this distance.
fn join_corner(
    drawing: &mut PlanEdit<'_>,
    a: CornerLine,
    b: CornerLine,
    op: i32,
    amount: f64,
) -> bool {
    let rows = drawing.view().field(SHAPES);
    let (first, second) = (rows.at(a.slot), rows.at(b.slot));
    if a.slot == b.slot || !straight_line(first) || !straight_line(second) || amount < 0.0 {
        return false;
    }
    let p = vertex(first, 0);
    let q = vertex(second, 0);
    let u = sub(vertex(first, 1), p);
    let w = sub(vertex(second, 1), q);
    let Some((t, _)) = intersect(p, u, q, w) else {
        return false;
    };
    let x = add(p, mul(u, t));
    let k1 = keep_end(first, x, a.pick);
    let k2 = keep_end(second, x, b.pick);
    if dist(k1, x) <= 0.05 || dist(k2, x) <= 0.05 {
        return false;
    }
    let d1 = unit(sub(k1, x));
    let d2 = unit(sub(k2, x));
    let theta = acos(clamp(dot(d1, d2), -1.0, 1.0));
    if theta < 1e-06 || theta > std::f64::consts::PI - 1e-06 {
        return false;
    }
    let cut = match op {
        CAD_JOIN => 0.0,
        CAD_FILLET => amount / tan(theta * 0.5),
        _ => amount,
    };
    if cut > dist(k1, x) - 0.05 || cut > dist(k2, x) - 0.05 {
        return false;
    }
    let l = add(x, mul(d1, cut));
    let r = add(x, mul(d2, cut));
    let curved = op == CAD_FILLET && cut > 1e-06;
    let single = !curved && same_pen(drawing.view(), first, second);
    let mut add_piece = |slot: i32, kind: &CStr, points: &[V]| {
        let path = owned_ring(points.iter().copied());
        piece(drawing, slot, Some(kind), path, false, false)
    };
    let mut pieces = Vec::with_capacity(3);
    if single {
        let points: &[V] = if cut > 1e-06 {
            &[k1, l, r, k2]
        } else {
            &[k1, l, k2]
        };
        pieces.push(add_piece(a.slot, c"polyline", points));
    } else {
        pieces.push(add_piece(a.slot, c"line", &[k1, l]));
        if curved {
            let bulge = amount / sin(theta * 0.5) - amount;
            let middle = add(x, mul(unit(add(d1, d2)), bulge));
            pieces.push(add_piece(a.slot, c"arc", &[l, middle, r]));
        } else if cut > 1e-06 {
            pieces.push(add_piece(a.slot, c"line", &[l, r]));
        }
        pieces.push(add_piece(b.slot, c"line", &[k2, r]));
    }
    select_shapes(drawing.view(), pieces.into_iter().flatten());
    erase_shapes(drawing, vec![a.slot, b.slot]);
    true
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. Both shapes are identities only. No callback runs.
#[no_mangle]
pub unsafe extern "C" fn cad_edit(
    a: *mut Json,
    pick_a: V,
    b: *mut Json,
    pick_b: V,
    op: i32,
    amount: f64,
) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: this thread owns the drawing and nothing else borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let corner = |identity, pick| {
        let slot = shape_slot(drawing.view(), identity)?;
        Some(CornerLine { slot, pick })
    };
    let (Some(first), Some(second)) = (corner(a, pick_a), corner(b, pick_b)) else {
        return false;
    };
    join_corner(&mut drawing, first, second, op, amount)
}

/// Analytic intersections keep the trimmed ends exactly on a curved boundary.
/// Emit hits in drawing order. The caller can bound the work and storage.
pub(crate) fn line_hits(
    boundary: PlanRef<'_>,
    a: V,
    b: V,
    ray: bool,
    limit: usize,
    mut emit: impl FnMut(V),
) {
    let u = sub(b, a);
    if length(u) < 1e-9 || limit == 0 {
        return;
    }
    let mut remaining = limit;
    let arc = boundary.is(c"kind", c"arc");
    let ellipse = boundary.is(c"kind", c"ellipse") && !boundary.flag(c"oval");
    let start = vertex(boundary, 0);
    let curve = if arc {
        arc_through(start, vertex(boundary, 1), vertex(boundary, 2))
    } else if ellipse || boundary.is(c"kind", c"circle") {
        Some((start, 0.0))
    } else {
        None
    };
    let on_line = |t: f64| t >= -1e-8 && (ray || t <= 1.0 + 1e-8);
    if let Some((center, sweep)) = curve {
        let rx = if arc {
            dist(start, center)
        } else {
            boundary.number(c"rx", boundary.num(c"r"))
        };
        let ry = boundary.number(c"ry", rx);
        if rx <= 1e-12 || ry <= 1e-12 {
            return;
        }
        let local = |p: V| {
            let q = rotate(p, -boundary.num(c"rot"));
            v(q.x / rx, q.y / ry)
        };
        let x = local(sub(a, center));
        let d = local(u);
        let qa = dot(d, d);
        let qb = dot(x, d);
        let qc = dot(x, x) - 1.0;
        let disc = qb * qb - qa * qc;
        if disc < -1e-10 || qa <= 0.0 {
            return;
        }
        let root = sqrt(fmax(0.0, disc));
        for t in [(-qb - root) / qa, (-qb + root) / qa] {
            if on_line(t) {
                let hit = add(a, mul(u, t));
                if !arc || (-1e-7..=1.0 + 1e-7).contains(&arc_position(start, center, sweep, hit)) {
                    emit(hit);
                    remaining -= 1;
                }
            }
            if disc <= 1e-12 || remaining == 0 {
                break;
            }
        }
        return;
    }
    let infinite = boundary.flag(c"infinite");
    for (c, d) in cad_polyline(boundary, 96).segments() {
        let Some((t, s)) = intersect(a, u, c, sub(d, c)) else {
            continue;
        };
        if on_line(t) && (infinite || (-1e-8..=1.0 + 1e-8).contains(&s)) {
            emit(add(a, mul(u, t)));
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
    }
}

/// # Safety
/// The boundary is null or a live, read-only tree. A non-null output buffer
/// has room for cap vertices and does not overlap the tree.
#[no_mangle]
pub unsafe extern "C" fn cad_line_hits(
    boundary: *mut Json,
    a: V,
    b: V,
    ray: bool,
    hits: *mut V,
    cap: i32,
) -> i32 {
    if hits.is_null() || cap <= 0 {
        return 0;
    }
    // SAFETY: the separate output may be uninitialized. A path has at most
    // 65,536 edges, so a larger buffer never needs to be borrowed.
    let out = unsafe {
        std::slice::from_raw_parts_mut(
            hits.cast::<std::mem::MaybeUninit<V>>(),
            cap.min(MAX_POINTS) as usize,
        )
    };
    // SAFETY: the boundary stays live and unmodified while visiting its edges.
    let boundary = unsafe { PlanRef::from_raw(boundary) };
    let mut used = 0;
    line_hits(boundary, a, b, ray, out.len(), |hit| {
        out[used].write(hit);
        used += 1;
    });
    used as i32
}

/// The outcome of a trim, worked out before anything is changed.
#[derive(Clone, Copy)]
enum TrimEdit {
    /// Move one end of the path out to the boundary.
    Extend { end: i32, to: V },
    /// Cut away the part between two boundaries.
    Remove(Cut),
}

/// Find the boundaries on either side of the picked point, or the next one
/// beyond the nearer end. A boundary without points names a shape by its ID.
fn plan_trim(
    drawing: PlanRef<'_>,
    index: i32,
    pick: V,
    boundaries: PlanRef<'_>,
    extend: bool,
) -> Option<TrimEdit> {
    let shapes = drawing.field(SHAPES);
    let shape = shapes.at(index);
    if !open_line(shape) || boundaries.count() == 0 {
        return None;
    }
    let pts = shape.field(c"pts");
    let n = pts.count();
    let last = dist(pick, vertex(shape, n - 1)) <= dist(pick, vertex(shape, 0));
    let edge = if !extend {
        closest_edge(pts, false, pick)?.0
    } else if last {
        n - 2
    } else {
        0
    };
    let mut a = vertex(shape, edge);
    let mut b = vertex(shape, edge + 1);
    if extend && !last {
        std::mem::swap(&mut a, &mut b);
    }
    let u = sub(b, a);
    let len2 = dot(u, u);
    if len2 < 1e-08 {
        return None;
    }
    let tp = dot(sub(pick, a), u) / len2;
    let mut lo = 0.0;
    let mut hi = if extend { 1e+30 } else { 1.0 };
    for row in boundaries.children() {
        let bound = if row.has(c"pts") {
            row
        } else {
            shapes.find_id(row.id())
        };
        let same_id = !shape.id().is_empty() && shape.id() == bound.id();
        if bound.is_null() || bound.same_node(shape) || same_id {
            continue;
        }
        let cap = bound
            .field(c"pts")
            .count()
            .saturating_mul(12)
            .clamp(128, MAX_POINTS);
        line_hits(bound, a, b, extend, cap as usize, |hit| {
            let t = dot(sub(hit, a), u) / len2;
            if extend {
                if t > 1.0 + 1e-6 && t < hi {
                    hi = t;
                }
            } else if t > 1e-6 && t < 1.0 - 1e-6 {
                if t <= tp {
                    lo = fmax(lo, t);
                } else {
                    hi = fmin(hi, t);
                }
            }
        });
    }
    if extend {
        return (hi <= 1e+29).then(|| TrimEdit::Extend {
            end: if last { n - 1 } else { 0 },
            to: add(a, mul(u, hi)),
        });
    }
    if lo == 0.0 && hi == 1.0 {
        return None;
    }
    Some(TrimEdit::Remove(Cut {
        edge,
        head: (lo > 0.0).then(|| add(a, mul(u, lo))),
        tail: (hi < 1.0).then(|| add(a, mul(u, hi))),
    }))
}

fn apply_trim(drawing: &mut PlanEdit<'_>, index: i32, edit: TrimEdit) -> bool {
    match edit {
        TrimEdit::Extend { end, to } => {
            let pts = drawing.field(SHAPES).into_at(index).into_field(c"pts");
            pts.into_at(end).set_xy(to);
            true
        }
        TrimEdit::Remove(cut) => replace_segments(drawing, index, cut),
    }
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. The shape is an identity only. The boundaries are null or a
/// readable list, which is not used after the edit begins. No callback runs.
#[no_mangle]
pub unsafe extern "C" fn cad_trim(
    o: *mut Json,
    pick0: V,
    boundaries: *mut Json,
    extend: bool,
) -> bool {
    if !editor_available() {
        return false;
    }
    let planned = {
        // SAFETY: this thread owns the drawing and the caller lends the
        // list. Both are only read, and both views end with this block.
        let (drawing, boundaries) =
            unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(boundaries)) };
        shape_slot(drawing, o)
            .and_then(|index| Some((index, plan_trim(drawing, index, pick0, boundaries, extend)?)))
    };
    let Some((index, edit)) = planned else {
        return false;
    };
    // SAFETY: this thread owns the drawing and nothing else borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    apply_trim(&mut drawing, index, edit)
}

/// Move every edge of a line or polyline sideways. A ring grows with a
/// positive distance. Refuse one that would turn inside out.
fn offset_path(shape: PlanRef<'_>, mut amount: f64) -> Option<json::Owned> {
    let points = shape.field(c"pts");
    let n = points.count();
    let closed = shape.flag(c"closed");
    if n < 2 {
        return None;
    }
    let before = ring_signed_area(points);
    if closed && before > 0.0 {
        amount = -amount;
    }
    let mut moved = Vec::with_capacity(n as usize);
    for i in 0..n {
        let p = vertex(shape, i);
        let u = unit(sub(p, vertex(shape, (i + n - 1) % n)));
        let w = unit(sub(vertex(shape, (i + 1) % n), p));
        let x = add(p, mul(perp(u), amount));
        let y = add(p, mul(perp(w), amount));
        let mut result = y;
        if !closed && i == n - 1 {
            result = x;
        } else if closed || i != 0 {
            if let Some((t, _)) = intersect(x, u, y, w) {
                if t.abs() > 1e6 {
                    return None;
                }
                result = add(x, mul(u, t));
            }
        }
        moved.push(result);
    }
    let path = owned_ring(moved.iter().copied());
    if closed {
        if before * ring_signed_area(path.view()) <= 0.0 {
            return None;
        }
        let sides = moved.iter().zip(moved.iter().cycle().skip(1));
        for (i, (&a, &b)) in (0..n).zip(sides) {
            let old = sub(vertex(shape, (i + 1) % n), vertex(shape, i));
            if dot(old, sub(b, a)) <= 0.0 {
                return None;
            }
        }
    }
    Some(path)
}

fn offset_arc(shape: PlanRef<'_>, amount: f64) -> Option<json::Owned> {
    let points = [0, 1, 2].map(|i| vertex(shape, i));
    let (center, _) = arc_through(points[0], points[1], points[2])?;
    let r = dist(center, points[0]) + amount;
    if r < 0.1 {
        return None;
    }
    Some(owned_ring(
        points.map(|p| add(center, mul(unit(sub(p, center)), r))),
    ))
}

/// A detached copy of a shape at this distance, without an ID of its own.
fn offset_copy(drawing: PlanRef<'_>, shape: PlanRef<'_>, amount: f64) -> Option<json::Owned> {
    if shape.field(c"pts").count() == 0 || fabs(amount) < 1e-06 || !amount.is_finite() {
        return None;
    }
    let grown = |key| shape.num(key) + amount;
    let kind = shape.text(c"kind").to_bytes();
    let pts = match kind {
        b"line" | b"polyline" => Some(offset_path(shape, amount)?),
        b"arc" => Some(offset_arc(shape, amount)?),
        b"circle" => {
            if grown(c"r") < 0.1 {
                return None;
            }
            None
        }
        b"ellipse" => {
            if fmin(shape.num(c"rx"), shape.num(c"ry")) + amount < 0.1 {
                return None;
            }
            None
        }
        _ => return None,
    };
    let mut copy = json::Owned::empty_object();
    let mut row = copy.edit();
    for field in shape.children() {
        if let Some(key) = field.key().filter(|&key| key != c"id") {
            row.copy_value(key, field);
        }
    }
    if let Some(pts) = pts {
        row.replace(c"pts", pts);
    } else if kind == b"circle" {
        row.set_number(c"r", grown(c"r"));
    } else {
        row.set_number(c"rx", grown(c"rx"));
        row.set_number(c"ry", grown(c"ry"));
    }
    let layer = shape_layer(drawing, shape);
    if !layer.is_empty() {
        row.set_text(c"layer", layer);
    }
    Some(copy)
}

/// Add a detached shape to the drawing under a new ID, and return its slot.
fn add_shape(drawing: &mut PlanEdit<'_>, mut shape: json::Owned) -> Option<i32> {
    shape.edit().set_text(c"id", &entity_name(b'c'));
    let mut rows = drawing.field(SHAPES);
    if !rows.append_owned(shape) {
        return None;
    }
    rows.view().count().checked_sub(1)
}

/* Keep direction changes, including retraced edges. A distance-only test
can remove real corners from short segments and retain straight long ones. */

fn simplify(mut o: PlanEdit<'_>, duplicates: bool) {
    let closed = o.view().flag(c"closed");
    let points = o.view().field(c"pts");
    let n = points.count();
    let minimum = if closed { 3 } else { 2 };
    if n <= minimum {
        return;
    }
    let at = |i| points.at(i).xy();
    // Compare each original pair, even if the earlier one was a duplicate.
    let mut kept: Vec<_> = (0..n)
        .filter(|&i| !duplicates || i == 0 || dist(at(i), at(i - 1)) > 0.05)
        .collect();
    if duplicates
        && closed
        && kept.len() > minimum as usize
        && dist(at(kept[0]), at(kept[kept.len() - 1])) <= 0.05
    {
        kept.pop();
    }
    let m = kept.len();
    if m < minimum as usize {
        return;
    }
    let mut mask = vec![false; n as usize];
    let mut left = 0;
    for (i, &index) in kept.iter().enumerate() {
        let point = at(index);
        let u = unit(sub(point, at(kept[(i + m - 1) % m])));
        let v = unit(sub(at(kept[(i + 1) % m]), point));
        if (!closed && (i == 0 || i + 1 == m)) || cross(u, v).abs() >= 1e-6 || dot(u, v) <= 0.0 {
            mask[index as usize] = true;
            left += 1;
        }
    }
    if left >= minimum && left < n {
        o.field(c"pts").retain_slots(&mask);
    }
}

/// An open path that can be linked with others at its ends.
#[derive(Clone, Copy)]
struct JoinPart {
    slot: i32,
    count: i32,
    start: V,
    end: V,
    used: bool,
}

impl JoinPart {
    /// Nothing for a stale address, another floor, a locked layer or a shape
    /// without loose ends.
    fn read(drawing: PlanRef<'_>, level: i32, identity: *mut Json) -> Option<Self> {
        let slot = shape_slot(drawing, identity)?;
        let shape = drawing.field(SHAPES).at(slot);
        if !open_line(shape) || !selected_cad(drawing, level, shape) || shape_locked(drawing, shape)
        {
            return None;
        }
        let count = shape.field(c"pts").count();
        Some(Self {
            slot,
            count,
            start: vertex(shape, 0),
            end: vertex(shape, count - 1),
            used: false,
        })
    }
}

/// One path of a chain. A reversed path is followed from its end.
#[derive(Clone, Copy)]
struct Link {
    part: usize,
    reversed: bool,
}

struct Chain {
    links: VecDeque<Link>,
    /// The number of points, counting each shared end once.
    total: i32,
    start: V,
    end: V,
}

impl Chain {
    /// Add one path where it meets the chain. The end of the chain is tried
    /// before its start.
    fn attach(&mut self, part: usize, path: &mut JoinPart) {
        if path.used || path.count - 1 > MAX_POINTS - self.total {
            return;
        }
        let meets = |a, b| dist(a, b) <= 0.5;
        let link = |reversed| Link { part, reversed };
        if meets(path.start, self.end) {
            self.links.push_back(link(false));
            self.end = path.end;
        } else if meets(path.end, self.end) {
            self.links.push_back(link(true));
            self.end = path.start;
        } else if meets(path.end, self.start) {
            self.links.push_front(link(false));
            self.start = path.start;
        } else if meets(path.start, self.start) {
            self.links.push_front(link(true));
            self.start = path.end;
        } else {
            return;
        }
        path.used = true;
        self.total += path.count - 1;
    }

    /// Grow a chain from the first path until no other path meets its ends.
    fn grow(parts: &mut [Option<JoinPart>]) -> Option<Self> {
        let first = parts.first_mut()?.as_mut()?;
        first.used = true;
        let mut chain = Self {
            links: VecDeque::from([Link {
                part: 0,
                reversed: false,
            }]),
            total: first.count,
            start: first.start,
            end: first.end,
        };
        loop {
            let before = chain.links.len();
            for (i, part) in parts.iter_mut().enumerate().skip(1) {
                if let Some(path) = part {
                    chain.attach(i, path);
                }
            }
            if chain.links.len() == before {
                return Some(chain);
            }
        }
    }
}

/// Join the first selected path with the others that meet it. The result is
/// selected and its slot returned. The paths that were used are removed.
fn join_shapes(drawing: &mut PlanEdit<'_>, level: i32, selected: &[*mut Json]) -> Option<i32> {
    if selected.len() < 2 {
        return None;
    }
    let mut parts: Vec<_> = selected
        .iter()
        .map(|&identity| JoinPart::read(drawing.view(), level, identity))
        .collect();
    let chain = Chain::grow(&mut parts)?;
    if chain.links.len() < 2 {
        return None;
    }
    let source = parts.first().copied().flatten()?.slot;
    let mut path = json::Owned::empty_array();
    for (i, link) in chain.links.iter().enumerate() {
        let Some(part) = parts[link.part] else {
            continue;
        };
        let pts = drawing.view().field(SHAPES).at(part.slot).field(c"pts");
        // Two linked paths share the point where they meet.
        let order = i32::from(i != 0)..part.count;
        if link.reversed {
            copy_points(&mut path, pts, order.map(|k| part.count - 1 - k));
        } else {
            copy_points(&mut path, pts, order);
        }
    }
    let closed = chain.total > 3 && dist(chain.start, chain.end) < 0.5;
    if closed {
        let last = path.view().count() - 1;
        path.edit().remove(last);
    }
    let added = piece(drawing, source, Some(c"polyline"), path, false, false)?;
    let mut row = drawing.field(SHAPES).into_at(added);
    if closed {
        row.set_flag(c"closed", true);
    }
    simplify(row, false);
    let used: Vec<_> = parts
        .iter()
        .flatten()
        .filter(|part| part.used)
        .map(|part| part.slot)
        .collect();
    // The new shape is the last one, behind all that are removed.
    let slot = added - used.len() as i32;
    erase_shapes(drawing, used);
    select_shapes(drawing.view(), [slot]);
    Some(slot)
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. The result is null or a shape that belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_join_selection() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let selected = selected_rows();
    // SAFETY: this thread owns the drawing and nothing else borrows it. The
    // selected addresses are only compared with its rows.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(slot) = join_shapes(&mut drawing, app().level.get(), &selected) else {
        return null_mut();
    };
    drawing.field(SHAPES).into_at(slot).as_mut_ptr()
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. The shape is an identity only. The result is null or a shape
/// that belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_offset(o: *mut Json, amount: f64) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    // SAFETY: this thread owns the drawing and nothing else borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let shape = drawing.view().field(SHAPES).resolve_child(o);
    let Some(copy) = offset_copy(drawing.view(), shape, amount) else {
        return null_mut();
    };
    let Some(slot) = add_shape(&mut drawing, copy) else {
        return null_mut();
    };
    drawing.field(SHAPES).into_at(slot).as_mut_ptr()
}

fn conversion_path(shape: PlanRef<'_>, detail: i32) -> CadPolyline {
    let kind = shape.text(c"kind").to_bytes();
    if detail < 3 || !matches!(kind, b"arc" | b"circle" | b"ellipse") {
        return cad_polyline(shape, detail);
    }
    let segments = detail.min(1024);
    if kind == b"arc" {
        let (a, b) = (vertex(shape, 0), vertex(shape, 2));
        let Some((center, sweep)) = arc_through(a, vertex(shape, 1), b) else {
            return CadPolyline::default();
        };
        // Keep the original endpoints bit-for-bit when converting to lines.
        let mut points = Vec::with_capacity(segments as usize + 1);
        points.push(a);
        for i in 1..segments {
            let angle = sweep * f64::from(i) / f64::from(segments);
            points.push(add(center, rotate(sub(a, center), angle)));
        }
        points.push(b);
        return CadPolyline {
            points,
            closed: false,
        };
    }
    if shape.flag(c"oval") {
        let outline = cad_polyline(shape, 1024);
        let ring = &outline.points;
        if ring.len() < 3 {
            return outline;
        }
        let length = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&a, &b)| dist(a, b))
            .sum::<f64>();
        let mut points = Vec::with_capacity(segments as usize);
        let mut start = 0.0;
        let mut edge = 0;
        for i in 0..segments {
            let t = length * f64::from(i) / f64::from(segments);
            loop {
                let a = ring[edge];
                let b = ring[(edge + 1) % ring.len()];
                let len = dist(a, b);
                if start + len >= t || edge + 1 == ring.len() {
                    let fraction = clamp((t - start) / fmax(1e-10, len), 0.0, 1.0);
                    points.push(add(a, mul(sub(b, a), fraction)));
                    break;
                }
                start += len;
                edge += 1;
            }
        }
        return CadPolyline {
            points,
            closed: true,
        };
    }
    if segments == 3 {
        let mut out = cad_polyline(shape, 6);
        if out.points.len() == 6 {
            out.points = out.points.into_iter().step_by(2).collect();
        }
        return out;
    }
    cad_polyline(shape, segments)
}

/// Replace a straight line by a shallow arc over the same ends.
fn bow_points(a: V, b: V) -> json::Owned {
    let mid = sub(mul(add(a, b), 0.5), mul(perp(sub(b, a)), 0.2));
    let mid = v(
        floor(mid.x * 1000.0 + 0.5) / 1000.0,
        floor(mid.y * 1000.0 + 0.5) / 1000.0,
    );
    owned_ring([a, mid, b])
}

/// Change the kind of a shape. False if that is not possible for this shape,
/// or if its layer is locked.
fn convert_shape(drawing: &mut PlanEdit<'_>, index: i32, target: &CStr, detail: i32) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let n = shape.field(c"pts").count();
    if n == 0 || shape_locked(drawing.view(), shape) {
        return false;
    }
    let target = target.to_bytes();
    match target {
        b"polyline" => return flatten_shape(drawing, index, detail),
        b"cloud" => return cloud_shape(drawing, index, detail),
        b"segments" => return explode_shape(drawing, index, detail),
        _ => {}
    }
    let line = shape.is(c"kind", c"line");
    let arc = shape.is(c"kind", c"arc");
    let polyline = shape.is(c"kind", c"polyline");
    let spline = shape.is(c"kind", c"spline");
    let closed = shape.flag(c"closed");
    let (a, b) = (vertex(shape, 0), vertex(shape, n - 1));
    let mut row = drawing.field(SHAPES).into_at(index);
    match target {
        b"flip" if line => {
            row.set_text(c"kind", c"arc");
            row.replace(c"pts", bow_points(a, b));
        }
        b"flip" if arc => {
            row.set_text(c"kind", c"line");
            row.replace(c"pts", owned_ring([a, b]));
        }
        b"close" if n >= 3 && (polyline || spline) => {
            if closed {
                for key in [c"closed", c"rect", c"box", c"fill"] {
                    row.unset(key);
                }
            } else {
                row.set_flag(c"closed", true);
            }
        }
        b"simplify" if polyline => simplify(row, true),
        b"spline" if polyline && n > 2 => {
            row.unset(c"rect");
            row.unset(c"box");
            row.set_text(c"kind", c"spline");
        }
        b"unspline" if spline => row.set_text(c"kind", c"polyline"),
        b"construction" | b"line" if line => {
            let guide = target == b"construction";
            row.set_flag(c"construction", guide);
            row.unset(c"infinite");
            let layer = if guide { c"cad-construction" } else { c"cad" };
            row.set_text(c"layer", layer);
        }
        _ => return false,
    }
    true
}

/// Turn a shape into a polyline along its outline.
fn flatten_shape(drawing: &mut PlanEdit<'_>, index: i32, detail: i32) -> bool {
    let path = conversion_path(drawing.view().field(SHAPES).at(index), detail);
    if path.points.len() < 2 {
        return false;
    }
    let mut row = drawing.field(SHAPES).into_at(index);
    for key in [c"r", c"rx", c"ry", c"rot", c"oval"] {
        row.unset(key);
    }
    row.set_text(c"kind", c"polyline");
    row.replace(c"pts", owned_ring(path.points));
    if path.closed {
        row.set_flag(c"closed", true);
    }
    true
}

/// Replace a closed shape by a revision cloud, which is a note.
fn cloud_shape(drawing: &mut PlanEdit<'_>, index: i32, detail: i32) -> bool {
    let shape = drawing.view().field(SHAPES).at(index);
    let path = conversion_path(shape, detail);
    if path.points.len() < 2 || !path.closed {
        return false;
    }
    let level = shape.text(c"levelId").to_owned();
    let mut mark = drawing.append_entity(c"annotations", Some(&level));
    mark.set_text(c"kind", c"cloud");
    mark.set_number(c"arc", 15.0);
    mark.replace(c"pts", owned_ring(path.points));
    select_row(mark.view());
    erase_shapes(drawing, vec![index]);
    true
}

/// Replace a shape by a separate line for each edge, and select them all.
/// The selection is cleared even if every edge is too short to keep.
fn explode_shape(drawing: &mut PlanEdit<'_>, index: i32, detail: i32) -> bool {
    let path = conversion_path(drawing.view().field(SHAPES).at(index), detail);
    let n = path.points.len();
    if !(2..=4096).contains(&n) {
        return false;
    }
    select_row(PlanRef::empty());
    let mut added = false;
    for (i, (a, b)) in (usize::from(!path.closed)..n).zip(path.segments()) {
        if dist(a, b) > 0.05 {
            let (first, last) = (i == 1, i == n - 1);
            let edge = owned_ring([a, b]);
            if let Some(slot) = piece(drawing, index, Some(c"line"), edge, first, last) {
                toggle_row(drawing.view().field(SHAPES).at(slot));
                added = true;
            }
        }
    }
    if added {
        erase_shapes(drawing, vec![index]);
    }
    added
}

/// # Safety
/// Call with nothing borrowed from the drawing, which the editor lends for
/// the edit. The shape is an identity only. The target is null or terminated.
/// No callback runs.
#[no_mangle]
pub unsafe extern "C" fn cad_convert(o: *mut Json, target: *mut i8, detail: i32) -> bool {
    if target.is_null() || !editor_available() {
        return false;
    }
    // SAFETY: the caller lends terminated text. Copy it first, as it could
    // belong to the shape that is about to change.
    let target = unsafe { CStr::from_ptr(target) }.to_owned();
    // SAFETY: this thread owns the drawing and nothing else borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = shape_slot(drawing.view(), o) else {
        return false;
    };
    convert_shape(&mut drawing, index, &target, detail)
}

fn in_box(p: V, a: V, b: V) -> bool {
    p.x >= fmin(a.x, b.x) - 1e-06
        && p.x <= fmax(a.x, b.x) + 1e-06
        && p.y >= fmin(a.y, b.y) - 1e-06
        && p.y <= fmax(a.y, b.y) + 1e-06
}

#[derive(Clone, Copy)]
pub(crate) struct CadStretch {
    a: V,
    b: V,
    delta: V,
}

impl CadStretch {
    pub(crate) fn from_box(options: PlanRef<'_>, delta: V) -> Option<Self> {
        options.has(c"a").then(|| Self {
            a: options.point(c"a"),
            b: options.point(c"b"),
            delta,
        })
    }

    fn includes(self, p: V) -> bool {
        in_box(p, self.a, self.b)
    }

    fn shifted(self, p: V) -> V {
        let q = add(p, self.delta);
        v(
            floor(q.x * 1000. + 0.5) * 0.001,
            floor(q.y * 1000. + 0.5) * 0.001,
        )
    }

    fn target(
        self,
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        level: &CStr,
        group: &CStr,
        row: PlanRef<'_>,
    ) -> Option<ItemTransform> {
        if !row.is(c"levelId", level) {
            return None;
        }
        let points = row.field(c"pts");
        let inside = if points.count() == 0 {
            row.has(c"at") && self.includes(row.point(c"at"))
        } else {
            points.children().any(|p| self.includes(p.xy()))
        };
        if !inside {
            return None;
        }
        let layer = group_layer_name(lib, drawing, group, row);
        if !item_visible(drawing, group, row, layer, false)
            || group_locked(lib, drawing, group, row)
        {
            return None;
        }
        Some(ItemTransform::resolve(lib, drawing, row))
    }

    fn apply(self, mut row: PlanEdit<'_>, change: ItemTransform) {
        let mut points = row.field(c"pts");
        let total = points.view().count();
        if total == 0 {
            let anchor = row.view().point(c"at");
            let tip = row.view().point(c"tip");
            change.apply(
                row.reborrow(),
                Transform {
                    delta: sub(self.shifted(anchor), anchor),
                    ..Default::default()
                },
            );
            if row.view().is(c"kind", c"label") && row.view().has(c"tip") {
                row.set_point(c"tip", tip)
            }
            return;
        }
        let mut moved = 0;
        for i in 0..total {
            let mut point = points.at(i);
            let p = point.view().xy();
            if self.includes(p) {
                point.set_xy(self.shifted(p));
                moved += 1;
            }
        }
        let item = row.view();
        if moved < total && (item.flag(c"box") || item.flag(c"rect")) {
            let u = sub(vertex(item, 1), vertex(item, 0));
            let w = sub(vertex(item, 3), vertex(item, 0));
            if total != 4
                || length(u) < 0.05
                || length(w) < 0.05
                || dot(unit(u), unit(w)).abs() > 0.0001
                || dist(vertex(item, 2), add(vertex(item, 1), w)) > 0.002
            {
                row.unset(c"rect");
                row.unset(c"box");
            }
        }
    }

    pub(crate) fn preview(
        self,
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        level: &std::ffi::CStr,
        group: &std::ffi::CStr,
        row: PlanRef<'_>,
    ) -> Option<json::Owned> {
        let change = self.target(lib, drawing, level, group, row)?;
        let mut draft = row.duplicate()?;
        self.apply(draft.edit(), change);
        Some(draft)
    }

    fn update(self, lib: PlanRef<'_>, mut plan: PlanEdit<'_>, floor: i32) -> bool {
        if !self.delta.x.is_finite() || !self.delta.y.is_finite() || length(self.delta) < 0.0005 {
            return false;
        }
        let level = plan.view().field(c"levels").at(floor).id().to_owned();
        let mut edited = false;
        for group in [SHAPES, c"annotations", c"cadBlocks"] {
            for i in 0..plan.view().field(group).count() {
                let drawing = plan.view();
                let Some(change) =
                    self.target(lib, drawing, &level, group, drawing.field(group).at(i))
                else {
                    continue;
                };
                self.apply(plan.field(group).at(i), change);
                edited = true;
            }
        }
        edited
    }
}

/// # Safety
/// The active editor lends the catalog and exclusive drawing for the
/// stretch. No drawing callback runs during the edit.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch(a: V, b: V, delta: V) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: this thread owns both trees. The catalog is separate from the
    // drawing, and nothing else borrows the drawing.
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    };
    CadStretch { a, b, delta }.update(lib, drawing, app().level.get())
}

/// # Safety
/// The editor owns all active roots and the supplied row is readable.
/// A successful preview belongs to the caller and must be released.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_preview(o: *mut Json) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let editor = app();
    if editor.variant.get() != CAD_STRETCH || editor.drag.get() != DRAG_CAD || editor.printing.get()
    {
        return null_mut();
    }
    // SAFETY: this thread owns the tool options, which are only read here.
    let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let Some(stretch) = CadStretch::from_box(options, sub(editor.end.get(), editor.start.get()))
    else {
        return null_mut();
    };
    // SAFETY: this thread owns the catalog and the drawing, and the caller
    // lends the row. Nothing here edits them or calls back.
    let (lib, drawing, row) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        )
    };
    let group = entity_location(drawing, row).map_or(c"", |(group, _)| group);
    let level = drawing.field(c"levels").at(editor.level.get()).id();
    stretch
        .preview(lib, drawing, level, group, row)
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The current CAD tool owns its editable options on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_start(q: V) {
    if !editor_available() {
        return;
    }
    // SAFETY: this thread owns the tool options and nothing else uses them
    // during this call.
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    if !options.view().has(c"a")
        || !in_box(q, options.view().point(c"a"), options.view().point(c"b"))
    {
        options.unset(c"a");
        options.unset(c"b");
    }
}

/// Draw the selection box with the first drag, then move what it holds and
/// the box itself. True if the drawing changed.
fn release_stretch(
    lib: PlanRef<'_>,
    drawing: PlanEdit<'_>,
    mut options: PlanEdit<'_>,
    level: i32,
    start: V,
    end: V,
) -> bool {
    let Some(stretch) = CadStretch::from_box(options.view(), sub(end, start)) else {
        if (start.x - end.x).abs() >= 1. && (start.y - end.y).abs() >= 1. {
            options.set_point(c"a", start);
            options.set_point(c"b", end);
        }
        return false;
    };
    if !stretch.update(lib, drawing, level) {
        return false;
    }
    options.set_point(c"a", add(stretch.a, stretch.delta));
    options.set_point(c"b", add(stretch.b, stretch.delta));
    true
}

/// # Safety
/// The editor lends separate tool and drawing roots. All changes to the
/// tool rectangle finish before notifying the rest of the editor.
#[no_mangle]
pub unsafe extern "C" fn cad_stretch_release(start: V, end: V) {
    if !editor_available() {
        return;
    }
    let editor = app();
    let edited = {
        // SAFETY: three separate trees of this thread with nothing else
        // borrowed. No callback runs before these borrows end.
        let (lib, drawing, options) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(plan()),
                PlanEdit::from_raw(editor.tool_options.get()),
            )
        };
        release_stretch(lib, drawing, options, editor.level.get(), start, end)
    };
    if edited {
        publish_shapes();
    }
}

#[test]
fn stretch_preview_and_commit_agree_and_preserve_label_leaders() {
    let mut drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"L"}],"annotations":[{"levelId":"L","kind":"label","at":{"x":7,"y":8},"tip":{"x":9,"y":13}}]}"#).unwrap();
    let before = drawing.view().stamp(0);
    let stretch = CadStretch {
        a: v(12., 14.),
        b: v(1., 1.),
        delta: v(3.1254, 4.),
    };
    let row = drawing.view().field(c"annotations").at(0);
    let preview = stretch
        .preview(PlanRef::empty(), drawing.view(), c"L", c"annotations", row)
        .unwrap();
    assert_eq!(drawing.view().stamp(0), before);
    assert_eq!(preview.view().point(c"at").x, 10.125);
    assert_eq!(preview.view().point(c"tip").y, 13.);
    assert!(stretch.update(PlanRef::empty(), drawing.edit(), 0));
    assert_eq!(
        preview.view().stamp(0),
        drawing.view().field(c"annotations").at(0).stamp(0)
    );
}

#[no_mangle]
pub extern "C" fn cad_picking() -> bool {
    editor_available()
        && matches!(
            app().variant.get(),
            CAD_PICK | CAD_BREAK | CAD_JOIN | CAD_FILLET | CAD_CHAMFER | CAD_TRIM | CAD_EXTEND
        )
}

/// Record a finished edit and refresh the windows. It can replace the
/// drawing, so call it with nothing borrowed from it.
fn publish_shapes() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread with no view of the drawing alive.
    unsafe { changed(true) };
}

/// Show a message box. Call it with nothing borrowed from the drawing.
fn tell(message: &'static [u16]) {
    if !on_editor_thread() || !message.contains(&0) {
        return;
    }
    // SAFETY: on the editor thread. The text is static and has the terminator
    // that was just found.
    unsafe { notice(message.as_ptr().cast_mut()) };
}

/// Go back to the ordinary pointer. This can refresh the windows, so call it
/// with nothing borrowed from the drawing or the tool options.
fn finish_tool() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread with no view of the drawing alive.
    unsafe { set_tool(SELECT_TOOL) };
}

fn repaint() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread. The call only marks the windows.
    unsafe { redraw() };
}

/// Remember the shape under the pointer, so that it is drawn highlighted.
fn mark_hover(mut options: PlanEdit<'_>, shape: PlanRef<'_>) {
    if shape.is_null() {
        options.unset(c"hover");
    } else {
        options.set_text(c"hover", shape.id());
    }
}

/// # Safety
/// Call with nothing borrowed from the drawing or the tool options. Both
/// belong to the editor thread.
#[no_mangle]
pub unsafe extern "C" fn cad_edit_motion(p: V, keys: u64) {
    if !editor_available() {
        return;
    }
    let editor = app();
    editor.snap_active.set(false);
    if editor.variant.get() == CAD_BREAK {
        let control = (keys & CONTROL_HELD) != 0 || keydown(CONTROL_KEY);
        // SAFETY: the query reads the drawing of this thread and only moves
        // the snap marker.
        unsafe { snap_position(p, false, control, keydown(SUSPEND_KEY), false) };
    } else {
        // SAFETY: the hit test only reads, and its result is looked up in the
        // live drawing. The tool options are a separate tree that nothing
        // else uses during this block.
        unsafe {
            let hit = cad_target(p);
            let shape = PlanRef::from_raw(plan()).field(SHAPES).resolve_child(hit);
            mark_hover(PlanEdit::from_raw(editor.tool_options.get()), shape);
        }
    }
    repaint();
}

/// Select the cutting boundaries again after the trimmed shape was selected.
fn restore_boundaries(drawing: PlanRef<'_>, level: i32, ids: PlanRef<'_>) {
    select_row(PlanRef::empty());
    for row in ids.children() {
        let target = drawing.field(SHAPES).find_id(row.id());
        if selected_cad(drawing, level, target) && !shape_locked(drawing, target) {
            toggle_row(target);
        }
    }
}

/// What a click with one of the editing tools leads to.
#[derive(Debug, PartialEq)]
enum Click {
    Ignored,
    /// The selection or the tool options changed, but not the drawing.
    Picked,
    /// A shape was chosen, which is all that this tool does.
    Chosen,
    /// The drawing changed and the tool stays active.
    Trimmed,
    /// The drawing changed and the tool is done.
    Finished,
    Refused(&'static [u16]),
}

/// The shape the Break tool was started with, or else the one that was hit.
fn break_source(drawing: PlanRef<'_>, options: PlanRef<'_>, hit: Option<i32>) -> Option<i32> {
    let shapes = drawing.field(SHAPES);
    let slot = shapes.id_index(options.text(c"target")).or(hit)?;
    (!shape_locked(drawing, shapes.at(slot))).then_some(slot)
}

fn break_click(hit: *mut Json, p: V) -> Click {
    let source = {
        // SAFETY: this thread owns both trees. They are only read, and the
        // views end with this block.
        let (drawing, options) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().tool_options.get()),
            )
        };
        break_source(drawing, options, shape_slot(drawing, hit))
    };
    let split = source.is_some_and(|slot| {
        let (control, suspend) = (keydown(CONTROL_KEY), keydown(SUSPEND_KEY));
        // SAFETY: the query reads the drawing of this thread and only moves
        // the snap marker, so the slot still names the same shape.
        let at = unsafe { snap_position(p, false, control, suspend, false) };
        // SAFETY: this thread owns the drawing and nothing else borrows it.
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        split_shape(&mut drawing, slot, at)
    });
    if split {
        Click::Finished
    } else {
        Click::Refused(wide_str!(
            "Click between the endpoints of a CAD line, arc, circle or polyline."
        ))
    }
}

fn trim_click(
    drawing: &mut PlanEdit<'_>,
    mut options: PlanEdit<'_>,
    level: i32,
    hit: Option<i32>,
    p: V,
    extend: bool,
) -> Click {
    let Some(slot) = hit else {
        return Click::Ignored;
    };
    if options.view().field(c"boundaries").count() == 0 {
        let shape = drawing.view().field(SHAPES).at(slot);
        options
            .ensure_array(c"boundaries")
            .append_object()
            .set_text(c"id", shape.id());
        select_row(shape);
        return Click::Picked;
    }
    let boundaries = options.view().field(c"boundaries");
    let edited = plan_trim(drawing.view(), slot, p, boundaries, extend)
        .is_some_and(|edit| apply_trim(drawing, slot, edit));
    if !edited {
        return Click::Refused(wide_str!(
            "Select a line or open polyline that can meet the cutting boundary."
        ));
    }
    restore_boundaries(drawing.view(), level, boundaries);
    options.unset(c"hover");
    Click::Trimmed
}

fn corner_click(
    drawing: &mut PlanEdit<'_>,
    mut options: PlanEdit<'_>,
    hit: Option<i32>,
    p: V,
    cmd: i32,
) -> Click {
    let refused = Click::Refused(wide_str!(
        "Choose two intersecting line directions with enough room for the corner."
    ));
    let Some(slot) = hit else {
        return refused;
    };
    let shapes = drawing.view().field(SHAPES);
    let Some(first) = shapes.id_index(options.view().text(c"first")) else {
        let shape = shapes.at(slot);
        if !straight_line(shape) {
            return Click::Refused(wide_str!("Choose a straight CAD line."));
        }
        options.set_text(c"first", shape.id());
        options.set_point(c"pick", p);
        select_row(shape);
        return Click::Picked;
    };
    let defaults = drawing.view().settings().field(c"cadDefaults");
    let amount = if cmd == CAD_CHAMFER {
        defaults.number(c"chamfer", 6.0)
    } else {
        defaults.number(c"filletRadius", 12.0)
    };
    let first = CornerLine {
        slot: first,
        pick: options.view().point(c"pick"),
    };
    let second = CornerLine { slot, pick: p };
    if join_corner(drawing, first, second, cmd, amount) {
        Click::Finished
    } else {
        refused
    }
}

fn edit_click(cmd: i32, p: V) -> Click {
    let editor = app();
    // SAFETY: the hit test reads the drawing of this thread. Its result is
    // used as an identity only.
    let hit = unsafe { cad_target(p) };
    if cmd == CAD_BREAK {
        return break_click(hit, p);
    }
    // SAFETY: two separate trees of this thread with nothing else borrowed.
    // No callback runs until both edits have ended.
    let (mut drawing, options) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanEdit::from_raw(editor.tool_options.get()),
        )
    };
    let slot = shape_slot(drawing.view(), hit);
    match cmd {
        CAD_PICK => {
            select_row(drawing.view().field(SHAPES).resolve_child(hit));
            Click::Chosen
        }
        CAD_TRIM | CAD_EXTEND => {
            let level = editor.level.get();
            trim_click(&mut drawing, options, level, slot, p, cmd == CAD_EXTEND)
        }
        _ => corner_click(&mut drawing, options, slot, p, cmd),
    }
}

/// # Safety
/// Call with nothing borrowed from the drawing or the tool options. Both
/// belong to the editor thread. The call can show a message and replace the
/// drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_edit_click(p: V) -> bool {
    // This also refuses any other thread.
    if !cad_picking() {
        return false;
    }
    match edit_click(app().variant.get(), p) {
        Click::Ignored => {}
        Click::Picked => repaint(),
        Click::Chosen => finish_tool(),
        Click::Trimmed => publish_shapes(),
        Click::Finished => {
            finish_tool();
            publish_shapes();
        }
        Click::Refused(message) => tell(message),
    }
    true
}

/// The drawing, floor and selection that a form was opened for. A message
/// handled while it is open can change any of them. The addresses are only
/// compared.
struct FormOrigin {
    mark: DrawingMark,
    level: i32,
    selection: Vec<*mut Json>,
}

impl FormOrigin {
    fn capture() -> Option<Self> {
        Some(Self {
            mark: DrawingMark::capture()?,
            level: app().level.get(),
            selection: selected_rows(),
        })
    }

    fn current(&self) -> bool {
        self.mark.current() && selected_rows() == self.selection
    }
}

fn corner_fields() -> InspectorFields {
    let page = wide_str!("Corner");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"filletRadius", wide_str!("Fillet radius"), DISTANCE)
        .range(12.0, 0.0, 12000.0);
    fields
        .add(page, c"chamfer", wide_str!("Chamfer distance"), DISTANCE)
        .range(6.0, 0.0, 12000.0);
    fields
}

/// Edit the corner sizes of this drawing in a form. `show` runs it and tells
/// if it was accepted. True if the settings were stored.
fn set_radius(show: impl FnOnce(&mut InspectorFields, &mut json::Owned) -> bool) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    // SAFETY: this thread owns the drawing. The copy is made at once and no
    // view of the drawing is left when the form opens.
    let saved = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"cadDefaults")
        .duplicate();
    let mut draft = saved.unwrap_or_else(json::Owned::empty_object);
    if !show(&mut corner_fields(), &mut draft) || !mark.current() {
        return false;
    }
    // SAFETY: the same drawing is still open and nothing borrows it.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    drawing.field(c"settings").replace(c"cadDefaults", draft);
    true
}

#[derive(Clone, Copy, PartialEq)]
enum OffsetSide {
    Out,
    In,
    Both,
}

#[derive(Clone, Copy, PartialEq)]
struct OffsetRequest {
    distance: f64,
    side: OffsetSide,
}

impl OffsetRequest {
    /// The form only reports the values that were changed.
    fn read(changes: PlanRef<'_>, initial: f64) -> Self {
        let side = match changes.text(c"side").to_bytes() {
            b"both" => OffsetSide::Both,
            b"in" => OffsetSide::In,
            _ => OffsetSide::Out,
        };
        Self {
            distance: changes.number(c"distance", initial),
            side,
        }
    }

    fn amounts(self) -> &'static [f64] {
        match self.side {
            OffsetSide::Out => &[1.0],
            OffsetSide::In => &[-1.0],
            OffsetSide::Both => &[1.0, -1.0],
        }
    }
}

/// The copies for one request, or the reason why there are none.
struct OffsetResult {
    request: OffsetRequest,
    copies: Result<Vec<json::Owned>, &'static [u16]>,
}

/// What an open Offset form keeps between two edits.
struct OffsetForm {
    origin: FormOrigin,
    initial: f64,
    result: RefCell<Option<OffsetResult>>,
}

impl OffsetForm {
    /// Offset every selected shape. Each address is looked up again.
    fn copies(
        &self,
        drawing: PlanRef<'_>,
        request: OffsetRequest,
    ) -> Result<Vec<json::Owned>, &'static [u16]> {
        let selection = &self.origin.selection;
        if request.side == OffsetSide::Both && selection.len() > 2048 {
            return Err(wide_str!(
                "Select up to 2,048 shapes for a two-sided offset."
            ));
        }
        let mut copies = Vec::new();
        for &identity in selection {
            let shape = drawing.field(SHAPES).resolve_child(identity);
            if !selected_cad(drawing, self.origin.level, shape) {
                return Err(wide_str!(
                    "Select CAD lines, polylines, arcs, circles or ellipses."
                ));
            }
            for side in request.amounts() {
                let Some(copy) = offset_copy(drawing, shape, side * request.distance) else {
                    return Err(wide_str!("Cannot offset every selected shape. Choose a smaller distance or a different side."));
                };
                copies.push(copy);
            }
        }
        Ok(copies)
    }

    /// Follow an edit of the form. Nothing if the copies are up to date, or
    /// else the new problem with them and the text that describes them.
    fn update(
        &self,
        drawing: PlanRef<'_>,
        request: OffsetRequest,
    ) -> Option<(Option<&'static [u16]>, CString)> {
        let known = self.result.borrow().as_ref().map(|last| last.request);
        if known == Some(request) {
            return None;
        }
        let copies = self.copies(drawing, request);
        let text = match &copies {
            Ok(copies) => {
                let plural = if copies.len() == 1 { "copy" } else { "copies" };
                let selected = self.origin.selection.len();
                format!("{selected} selected, {} {plural}", copies.len())
            }
            Err(_) => "No copies".to_owned(),
        };
        let problem = copies.as_ref().err().copied();
        self.result.replace(Some(OffsetResult { request, copies }));
        Some((problem, CString::new(text).unwrap_or_default()))
    }
}

/// The form calls this after each edit. The context is a ticket, which is
/// looked up and never followed as an address.
extern "C" fn offset_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(form) = InspectorContext::<OffsetForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(request) = ui.edit(|edits| OffsetRequest::read(edits.view(), form.initial)) else {
        return;
    };
    if !form.origin.current() {
        return;
    }
    let update = {
        // SAFETY: this thread owns the drawing, which is only read here. The
        // view ends with this block, before any control is refreshed.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        form.update(drawing, request)
    };
    if let Some((problem, text)) = update {
        ui.validation(problem);
        ui.readout(c"_count", &text);
    }
}

fn offset_fields(initial: f64) -> InspectorFields {
    let page = wide_str!("Offset");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"distance", wide_str!("Distance"), POSITIVE)
        .range(initial, 0.1, 100000.0);
    fields
        .add(page, c"side", wide_str!("Side"), CHOICE)
        .options(c"out=Outside or left|in=Inside or right|both=Both sides");
    fields
        .add(page, c"_count", wide_str!("Result"), READ_FIELD)
        .options(c"");
    fields
}

/// Remember the distance and add the copies, which become the selection.
fn add_copies(mut drawing: PlanEdit<'_>, distance: f64, copies: Vec<json::Owned>) {
    drawing
        .field(c"settings")
        .ensure_object(c"cadDefaults")
        .set_number(c"offset", distance);
    select_row(PlanRef::empty());
    for copy in copies {
        if let Some(slot) = add_shape(&mut drawing, copy) {
            toggle_row(drawing.view().field(SHAPES).at(slot));
        }
    }
}

/// Offset the selected shapes with a form. `show` runs it and tells if it was
/// accepted. True if copies were added.
fn make_offset(
    show: impl FnOnce(&mut InspectorFields, &mut json::Owned, &Rc<OffsetForm>) -> bool,
) -> bool {
    let Some(origin) = FormOrigin::capture() else {
        return false;
    };
    // SAFETY: this thread owns the drawing. Only a number is read, and no
    // view of the drawing is left when the form opens.
    let initial = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"cadDefaults")
        .number(c"offset", 12.0);
    let form = Rc::new(OffsetForm {
        origin,
        initial,
        result: RefCell::new(None),
    });
    let mut draft = json::Owned::empty_object();
    if !show(&mut offset_fields(initial), &mut draft, &form) || !form.origin.current() {
        return false;
    }
    let Some(OffsetResult {
        request,
        copies: Ok(copies),
    }) = form.result.take()
    else {
        return false;
    };
    if copies.is_empty() {
        return false;
    }
    // SAFETY: the same drawing is still open, nothing borrows it and no
    // callback runs during the edit.
    let drawing = unsafe { PlanEdit::from_raw(plan()) };
    add_copies(drawing, request.distance, copies);
    true
}

fn show_offset(
    fields: &mut InspectorFields,
    draft: &mut json::Owned,
    form: &Rc<OffsetForm>,
) -> bool {
    let Some(callback) = InspectorContext::register(form.clone()) else {
        return false;
    };
    let options = Inspector {
        context: callback.token(),
        on_edit: Some(offset_changed),
        ..Default::default()
    };
    // SAFETY: registering has confirmed the editor thread. The form edits a
    // private draft, and its callback finds its state through a ticket that
    // stays registered until the form has closed.
    unsafe { fields.edit_using(wide_str!("Offset"), draft, options) }
}

/// What this shape can be turned into. The first choice is the default.
fn conversion_choices(shape: PlanRef<'_>) -> json::Owned {
    let kind = shape.text(c"kind").to_bytes();
    let mut rows = json::Owned::empty_array();
    let mut offer = |id: &CStr, label: &CStr| {
        rows.edit().append_owned(named_choice(id, label));
    };
    if kind != b"polyline" {
        offer(c"polyline", c"Polyline");
    } else if shape.field(c"pts").count() > 2 {
        offer(c"spline", c"Spline");
    }
    if kind == b"spline" {
        offer(c"unspline", c"Polyline through control points");
    }
    if kind == b"line" {
        if shape.flag(c"construction") {
            offer(c"line", c"Plain line");
        } else {
            offer(c"construction", c"Construction line");
        }
    }
    if matches!(kind, b"circle" | b"ellipse") || shape.flag(c"closed") {
        offer(c"cloud", c"Revision cloud");
    }
    offer(c"segments", c"Separate line segments");
    rows
}

/// Only a curve has a number of segments to choose.
fn conversion_fields(choices: json::Owned, kind: &CStr) -> InspectorFields {
    let page = wide_str!("Polyline");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"target", wide_str!("Convert to"), CHOICE)
        .items(choices);
    if curved(kind) {
        let label: &[u16] = if kind == c"arc" {
            wide_str!("Number of segments")
        } else {
            wide_str!("Number of sides")
        };
        fields
            .add(page, c"sides", label, INTEGER)
            .range(24.0, 3.0, 1024.0);
    }
    fields
}

fn curved(kind: &CStr) -> bool {
    matches!(kind.to_bytes(), b"arc" | b"circle" | b"ellipse")
}

/// Convert one shape with a form. `show` runs it and tells if it was
/// accepted. Nothing if it was cancelled or the shape has changed since, or
/// else whether the conversion was possible.
fn convert_dialog(
    identity: *mut Json,
    show: impl FnOnce(&mut InspectorFields, &mut json::Owned) -> bool,
) -> Option<bool> {
    let origin = FormOrigin::capture()?;
    let (row, kind, choices) = {
        // SAFETY: this thread owns the drawing, which is only read here. The
        // view ends with this block, before the form opens.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let row = DrawingRow::capture(drawing, SHAPES, identity)?;
        let shape = drawing.field(SHAPES).resolve_child(identity);
        (
            row,
            shape.text(c"kind").to_owned(),
            conversion_choices(shape),
        )
    };
    let mut draft = json::Owned::empty_object();
    draft.edit().set_text(c"target", choices.view().at(0).id());
    if !show(&mut conversion_fields(choices, &kind), &mut draft) || !origin.current() {
        return None;
    }
    // SAFETY: the same drawing is still open, nothing borrows it and no
    // callback runs during the edit.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let index = row.locate(drawing.view())?;
    let options = draft.view();
    let detail = if curved(&kind) {
        options.number(c"sides", 24.0) as i32
    } else {
        96
    };
    Some(convert_shape(
        &mut drawing,
        index,
        options.text(c"target"),
        detail,
    ))
}

fn cad_edit_options(
    cmd: i32,
    drawing: PlanRef<'_>,
    level: i32,
    selected: &[*mut Json],
    click: Option<V>,
    zoom: f64,
) -> json::Owned {
    let mut options = json::Owned::empty_object();
    let rows = drawing.field(SHAPES);
    let editable = selected
        .iter()
        .map(|&id| rows.resolve_child(id))
        .filter(|&item| selected_cad(drawing, level, item));
    if matches!(cmd, CAD_TRIM | CAD_EXTEND) {
        let mut root = options.edit();
        let mut boundaries = root.require_array(c"boundaries");
        for item in editable {
            boundaries.append_object().set_text(c"id", item.id());
        }
    } else if let Some(&first) = selected.first() {
        let row = rows.resolve_child(first);
        if selected_cad(drawing, level, row) {
            if cmd == CAD_BREAK {
                options.edit().set_text(c"target", row.id());
            } else if matches!(cmd, CAD_JOIN | CAD_FILLET | CAD_CHAMFER) && straight_line(row) {
                let (a, b) = (vertex(row, 0), vertex(row, 1));
                let q = click
                    .filter(|&at| dist(closest(at, a, b), at) * zoom < 12.)
                    .unwrap_or_else(|| mul(add(a, b), 0.5));
                options.edit().set_text(c"first", row.id());
                options.edit().set_point(c"pick", q);
            }
        }
    }
    options
}

#[test]
fn cad_edit_keeps_valid_boundaries_without_substituting_for_a_stale_first_pick() {
    let plan = json::Owned::from_bytes(
        br#"{"levels":[{"id":"one"}],"cadShapes":[
        {"id":"wall","levelId":"one","kind":"line","pts":[{"x":4},{"x":18}]},
        {"id":"other","levelId":"two"}]}"#,
    )
    .unwrap();
    let rows = plan.view().field(c"cadShapes");
    let ids = [
        plan.view().as_ptr().cast_mut(),
        rows.at(1).as_ptr().cast_mut(),
        rows.at(0).as_ptr().cast_mut(),
    ];
    let opts = |cmd, idx| cad_edit_options(cmd, plan.view(), 0, &ids[idx..], Some(v(5., 1.)), 1.);
    let trim = opts(CAD_TRIM, 0);
    let bounds = trim.view().field(c"boundaries");
    assert_eq!(bounds.count(), 1);
    assert_eq!(bounds.at(0).id(), c"wall");
    assert!(!opts(CAD_BREAK, 0).view().has(c"target"));
    assert_eq!(opts(CAD_BREAK, 2).view().text(c"target"), c"wall");
    assert_eq!(opts(CAD_JOIN, 2).view().point(c"pick").x, 5.);
}

/// Start one of the tools that picks shapes. What is selected now becomes
/// its first pick or its boundaries.
fn start_picking(cmd: i32) {
    let editor = app();
    let click = editor.have_click.get().then(|| editor.last_click.get());
    let options = {
        // SAFETY: this thread owns the drawing, which is only read here. The
        // view ends with this block, before the tool changes.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = editor.level.get();
        cad_edit_options(cmd, drawing, level, &selected_rows(), click, tool_zoom())
    };
    // SAFETY: on the editor thread with no view of the drawing or of the
    // selection alive.
    unsafe { begin_variant(SELECT_TOOL, cmd, Some(options)) };
}

/// Whether the first selected item is a CAD shape of this floor.
fn cad_shape_selected(selected: &[*mut Json]) -> bool {
    let Some(&first) = selected.first() else {
        return false;
    };
    // SAFETY: this thread owns the drawing, which is only read here.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(SHAPES).resolve_child(first);
    selected_cad(drawing, app().level.get(), row)
}

/// Whether any selected item of any kind is on a locked layer. A stale
/// address is skipped.
fn selection_locked() -> bool {
    let editor = app();
    // SAFETY: this thread owns the drawing and the temporary owners of a
    // selected row. Each row is found in one of them by its address. Nothing
    // here edits them or calls back.
    unsafe {
        selection_slots(PlanRef::from_raw(plan()), &editor)
            .into_iter()
            .flatten()
            .any(|item| item_locked(item.row.as_ptr().cast_mut()))
    }
}

/// Run a command that needs no form on the selected shapes. True if it
/// changed any of them.
fn edit_selected(cmd: i32, drawing: &mut PlanEdit<'_>, level: i32, selected: &[*mut Json]) -> bool {
    let target = match cmd {
        CAD_JOIN_CHAINS => return join_shapes(drawing, level, selected).is_some(),
        CAD_SPLIT_LINES => {
            let first = selected.first().copied().unwrap_or(null_mut());
            return shape_slot(drawing.view(), first)
                .is_some_and(|slot| convert_shape(drawing, slot, c"segments", 96));
        }
        CAD_LINE_ARC => c"flip",
        CAD_CLOSE => c"close",
        _ => c"simplify",
    };
    let mut edited = false;
    for &identity in selected {
        let Some(slot) = shape_slot(drawing.view(), identity) else {
            continue;
        };
        let shape = drawing.view().field(SHAPES).at(slot);
        if selected_cad(drawing.view(), level, shape) {
            edited |= convert_shape(drawing, slot, target, 0);
        }
    }
    edited
}

/// Run a command on the selected shapes. Every form or message opens with
/// nothing borrowed from the drawing.
fn selection_command(cmd: i32) {
    let selected = selected_rows();
    if !cad_shape_selected(&selected) {
        tell(wide_str!("Select a CAD object first."));
        return;
    }
    if selection_locked() {
        return;
    }
    if cmd == CAD_OFFSET {
        if make_offset(show_offset) {
            publish_shapes();
        }
        return;
    }
    if cmd == CAD_CONVERT {
        let converted = convert_dialog(selected[0], |fields, draft| {
            // SAFETY: on the editor thread, over a private draft.
            unsafe { fields.edit(wide_str!("Convert Polyline"), draft) }
        });
        match converted {
            Some(true) => publish_shapes(),
            Some(false) => tell(wide_str!("This shape cannot be converted. Check the shape and the requested number of segments.")),
            None => {}
        }
        return;
    }
    let edited = {
        // SAFETY: this thread owns the drawing and nothing else borrows it.
        // The edit ends with this block and no callback runs before that.
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        edit_selected(cmd, &mut drawing, app().level.get(), &selected)
    };
    if edited {
        publish_shapes();
    } else {
        tell(wide_str!("Select a compatible CAD shape. Joining needs open lines or polylines with matching endpoints."));
    }
}

/// # Safety
/// Call with nothing borrowed from the drawing, the selection or the tool
/// options. They belong to the editor thread, and the command can open a form
/// or replace the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_edit_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    match cmd {
        CAD_SET_RADIUS => {
            let stored = set_radius(|fields, draft| {
                // SAFETY: on the editor thread, over a private draft.
                unsafe { fields.edit(wide_str!("Fillet and Chamfer"), draft) }
            });
            if stored {
                publish_shapes();
            }
        }
        CAD_STRETCH => {
            let options = json::Owned::empty_object();
            // SAFETY: on the editor thread with no view of the drawing or of
            // the selection alive.
            unsafe { begin_variant(RECT_TOOL, cmd, Some(options)) };
        }
        CAD_PICK | CAD_BREAK | CAD_TRIM | CAD_EXTEND | CAD_JOIN | CAD_FILLET | CAD_CHAMFER => {
            start_picking(cmd)
        }
        CAD_LINE_ARC | CAD_CLOSE | CAD_SIMPLIFY | CAD_CONVERT | CAD_OFFSET | CAD_JOIN_CHAINS
        | CAD_SPLIT_LINES => selection_command(cmd),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod intersection_tests {
    use super::*;

    #[test]
    fn simplification_keeps_endpoint_metadata_and_never_collapses_a_path() {
        let mut line = json::Owned::from_bytes(
            br#"{"pts":[{"x":0,"id":"a"},{"x":1},{"x":1.001},{"x":5,"id":"b"}]}"#,
        )
        .unwrap();
        let end = line.view().field(c"pts").at(3).as_ptr();
        simplify(line.edit(), true);
        let points = line.view().field(c"pts");
        assert_eq!(points.count(), 2);
        assert_eq!(points.at(1).as_ptr(), end);
        assert_eq!(points.at(0).id(), c"a");
        let mut tiny = json::Owned::from_bytes(br#"{"closed":true,"pts":[{},{},{},{}]}"#).unwrap();
        simplify(tiny.edit(), true);
        assert_eq!(tiny.view().field(c"pts").count(), 4);
    }

    #[test]
    fn circle_tangent_is_emitted_once_and_hits_respect_the_budget() {
        let circle = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        let hits = |y, limit| {
            let mut points = Vec::new();
            line_hits(circle.view(), v(-3.0, y), v(3.0, y), false, limit, |p| {
                points.push(p.x)
            });
            points
        };
        assert_eq!(hits(0.0, 2), [-2.0, 2.0]);
        assert_eq!(hits(2.0, 2), [0.0]);
        assert_eq!(hits(0.0, 1), [-2.0]);
        assert!(hits(0.0, 0).is_empty());
        assert!(hits(2.5, 2).is_empty());
    }

    #[test]
    fn native_hit_output_only_initializes_the_requested_prefix() {
        let mut shape = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        let mut out = [v(17.0, 19.0); 2];
        let (a, b) = (v(-3.0, 0.0), v(3.0, 0.0));
        // SAFETY: the shape is live and separate from the writable output.
        unsafe {
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, null_mut(), 1),
                0
            );
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, out.as_mut_ptr(), -1),
                0
            );
            assert_eq!(
                cad_line_hits(shape.as_mut_ptr(), a, b, false, out.as_mut_ptr(), 1),
                1
            );
        }
        assert_eq!(out[0].x, -2.0);
        assert_eq!((out[1].x, out[1].y), (17.0, 19.0));
    }

    #[test]
    fn conversion_preserves_exact_endpoints_and_the_requested_vertex_count() {
        let arc =
            json::Owned::from_bytes(br#"{"kind":"arc","pts":[{"x":2},{"y":2},{"x":-2}]}"#).unwrap();
        let path = conversion_path(arc.view(), 6);
        assert_eq!(path.points.len(), 7);
        assert_eq!(path.points[6].y, 0.0);
        assert_eq!(path.points[6].x, -2.0);
        let oval =
            json::Owned::from_bytes(br#"{"kind":"ellipse","oval":true,"pts":[{}],"rx":6,"ry":3}"#)
                .unwrap();
        let path = conversion_path(oval.view(), 13);
        assert!(path.closed);
        assert_eq!(path.points.len(), 13);
        let circle = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":2}"#).unwrap();
        assert_eq!(conversion_path(circle.view(), 3).points.len(), 3);
    }
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    /// A drawing with one floor and these shapes on it.
    fn sheet(shapes: &str) -> json::Owned {
        let text = format!(
            r#"{{"levels":[{{"id":"L"}},{{"id":"M"}}],"settings":{{}},"annotations":[],"cadShapes":[{shapes}]}}"#
        );
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }

    fn line(id: &str, a: V, b: V) -> String {
        path(id, "line", &[a, b], "")
    }

    fn path(id: &str, kind: &str, points: &[V], more: &str) -> String {
        let points: Vec<_> = points
            .iter()
            .map(|p| format!(r#"{{"x":{},"y":{}}}"#, p.x, p.y))
            .collect();
        let points = points.join(",");
        format!(r#"{{"id":"{id}","levelId":"L","kind":"{kind}"{more},"pts":[{points}]}}"#)
    }

    fn shape(drawing: &json::Owned, slot: i32) -> PlanRef<'_> {
        drawing.view().field(SHAPES).at(slot)
    }

    fn count(drawing: &json::Owned) -> i32 {
        drawing.view().field(SHAPES).count()
    }

    fn points(shape: PlanRef<'_>) -> Vec<(f64, f64)> {
        let pts = shape.field(c"pts");
        pts.children().map(|p| (p.xy().x, p.xy().y)).collect()
    }

    fn address(drawing: &json::Owned, slot: i32) -> *mut Json {
        shape(drawing, slot).as_ptr().cast_mut()
    }

    /// The slots of the selected shapes, in order.
    fn picked(drawing: &json::Owned) -> Vec<Option<i32>> {
        selected_rows()
            .into_iter()
            .map(|id| shape_slot(drawing.view(), id))
            .collect()
    }

    /// Make a drawing the open document of this test thread for one test.
    fn with_document<R>(drawing: &mut json::Owned, run: impl FnOnce() -> R) -> R {
        let editor = app();
        let doc = Document {
            plan: drawing.as_mut_ptr(),
            ..editor.doc.get()
        };
        let _document = TemporaryCell::new(&editor.doc, doc);
        let _floor = TemporaryCell::new(&editor.level, 0);
        editor.clear_selection();
        let result = run();
        editor.clear_selection();
        result
    }

    #[test]
    fn a_split_keeps_the_pen_and_gives_each_half_its_own_arrow() {
        let mut drawing = sheet(&path(
            "a",
            "line",
            &[v(0., 0.), v(100., 0.)],
            r#","color":"red","arrowStart":"dot","arrowEnd":"arrow","note":"dropped""#,
        ));
        assert!(!split_shape(&mut drawing.edit(), 0, v(0.2, 0.)));
        assert_eq!(count(&drawing), 1);
        assert!(split_shape(&mut drawing.edit(), 0, v(40., 2.)));
        assert_eq!(count(&drawing), 2);
        assert_eq!(picked(&drawing), [Some(0), Some(1)]);
        let (one, two) = (shape(&drawing, 0), shape(&drawing, 1));
        assert_eq!(points(one), [(0., 0.), (40., 0.)]);
        assert_eq!(points(two), [(40., 0.), (100., 0.)]);
        let keys = |row: PlanRef<'_>| {
            let names = row.children().filter_map(PlanRef::key);
            names.map(|key| key.to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(
            keys(one),
            [c"id", c"levelId", c"color", c"arrowStart", c"kind", c"pts"].map(CStr::to_owned)
        );
        assert_eq!(
            keys(two),
            [c"id", c"levelId", c"color", c"arrowEnd", c"kind", c"pts"].map(CStr::to_owned)
        );
        assert_ne!(one.id(), two.id());
    }

    #[test]
    fn a_split_opens_closed_shapes_in_place() {
        let square = [v(0., 0.), v(10., 0.), v(10., 10.), v(0., 10.)];
        let mut drawing = sheet(
            &[
                path("a", "polyline", &square, r#","closed":true,"fill":"red""#),
                r#"{"id":"c","levelId":"L","kind":"circle","pts":[{"x":5,"y":5}],"r":2}"#
                    .to_owned(),
            ]
            .join(","),
        );
        let before = address(&drawing, 0);
        assert!(split_shape(&mut drawing.edit(), 0, v(4., -1.)));
        let row = shape(&drawing, 0);
        assert_eq!(address(&drawing, 0), before);
        assert!(!row.has(c"closed") && !row.has(c"fill"));
        assert_eq!(
            points(row),
            [
                (4., 0.),
                (10., 0.),
                (10., 10.),
                (0., 10.),
                (0., 0.),
                (4., 0.)
            ]
        );
        assert_eq!(picked(&drawing), [Some(0)]);
        assert!(!split_shape(&mut drawing.edit(), 1, v(5., 5.)));
        assert!(split_shape(&mut drawing.edit(), 1, v(9., 5.)));
        let arc = shape(&drawing, 1);
        assert!(arc.is(c"kind", c"arc") && !arc.has(c"r"));
        let (center, sweep) = arc_through(vertex(arc, 0), vertex(arc, 1), vertex(arc, 2)).unwrap();
        assert!(dist(center, v(5., 5.)) < 1e-9);
        assert!((sweep.abs() - (std::f64::consts::TAU - 0.002)).abs() < 1e-9);
    }

    #[test]
    fn a_split_arc_keeps_its_center_and_sweep() {
        let mut drawing = sheet(&path(
            "a",
            "arc",
            &[v(-50., 0.), v(0., -50.), v(50., 0.)],
            "",
        ));
        assert!(!split_shape(&mut drawing.edit(), 0, v(0., 50.)));
        assert!(split_shape(&mut drawing.edit(), 0, v(0., -90.)));
        assert_eq!(count(&drawing), 2);
        for i in 0..2 {
            let arc = shape(&drawing, i);
            let (center, sweep) =
                arc_through(vertex(arc, 0), vertex(arc, 1), vertex(arc, 2)).unwrap();
            assert!(length(center) < 1e-9);
            assert!((sweep.abs() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        }
    }

    #[test]
    fn a_trim_cuts_between_the_nearest_boundaries() {
        let mut drawing = sheet(
            &[
                line("b", v(30., -50.), v(30., 50.)),
                line("c", v(70., -50.), v(70., 50.)),
                line("a", v(0., 0.), v(100., 0.)),
            ]
            .join(","),
        );
        let edges = json::Owned::from_bytes(br#"[{"id":"b"},{"id":"gone"},{"id":"c"},{"id":"a"}]"#)
            .unwrap();
        let edit = plan_trim(drawing.view(), 2, v(50., 0.), edges.view(), false).unwrap();
        assert!(apply_trim(&mut drawing.edit(), 2, edit));
        assert_eq!(count(&drawing), 4);
        assert_eq!(picked(&drawing), [Some(2), Some(3)]);
        assert_eq!(points(shape(&drawing, 2)), [(0., 0.), (30., 0.)]);
        assert_eq!(points(shape(&drawing, 3)), [(70., 0.), (100., 0.)]);
        // Only one boundary is left in reach, so one end stays.
        let edit = plan_trim(drawing.view(), 0, v(30., 40.), edges.view(), false);
        assert!(edit.is_none());
    }

    #[test]
    fn an_extension_moves_only_the_nearer_end_and_keeps_the_rest_of_the_path() {
        let mut drawing = sheet(
            &[
                line("b", v(70., -50.), v(70., 50.)),
                path("a", "polyline", &[v(0., 0.), v(0., 20.), v(50., 20.)], ""),
            ]
            .join(","),
        );
        let edges = json::Owned::from_bytes(br#"[{"id":"b"}]"#).unwrap();
        let near_start = plan_trim(drawing.view(), 1, v(0., 1.), edges.view(), true);
        assert!(near_start.is_none());
        let row = address(&drawing, 1);
        let edit = plan_trim(drawing.view(), 1, v(48., 20.), edges.view(), true).unwrap();
        assert!(apply_trim(&mut drawing.edit(), 1, edit));
        assert_eq!(address(&drawing, 1), row);
        assert_eq!(
            points(shape(&drawing, 1)),
            [(0., 0.), (0., 20.), (70., 20.)]
        );
    }

    #[test]
    fn corners_are_joined_rounded_or_cut_off() {
        let lines = [
            line("a", v(0., 0.), v(80., 0.)),
            line("b", v(100., 20.), v(100., 120.)),
        ]
        .join(",");
        let first = CornerLine {
            slot: 0,
            pick: v(10., 0.),
        };
        let second = CornerLine {
            slot: 1,
            pick: v(100., 100.),
        };
        let corner = |op, amount| {
            let mut drawing = sheet(&lines);
            join_corner(&mut drawing.edit(), first, second, op, amount).then_some(drawing)
        };
        assert!(corner(CAD_FILLET, 1000.).is_none());
        assert!(corner(CAD_FILLET, -1.).is_none());
        let sharp = corner(CAD_JOIN, 12.).unwrap();
        assert_eq!(
            points(shape(&sharp, 0)),
            [(0., 0.), (100., 0.), (100., 120.)]
        );
        let cut = corner(CAD_CHAMFER, 6.).unwrap();
        assert_eq!(
            points(shape(&cut, 0)),
            [(0., 0.), (94., 0.), (100., 6.), (100., 120.)]
        );
        let round = corner(CAD_FILLET, 12.).unwrap();
        assert_eq!(count(&round), 3);
        assert_eq!(picked(&round), [Some(0), Some(1), Some(2)]);
        let arc = shape(&round, 1);
        assert!(arc.is(c"kind", c"arc"));
        let (center, _) = arc_through(vertex(arc, 0), vertex(arc, 1), vertex(arc, 2)).unwrap();
        assert!(dist(center, v(88., 12.)) < 1e-9);
        // A line cannot make a corner with itself.
        let mut drawing = sheet(&lines);
        assert!(!join_corner(
            &mut drawing.edit(),
            first,
            CornerLine { slot: 0, ..second },
            CAD_JOIN,
            0.,
        ));
    }

    #[test]
    fn different_pens_stay_separate_at_a_chamfer() {
        let mut drawing = sheet(
            &[
                line("a", v(0., 0.), v(80., 0.)),
                path(
                    "b",
                    "line",
                    &[v(100., 20.), v(100., 120.)],
                    r#","weight":3"#,
                ),
            ]
            .join(","),
        );
        let corner = |slot, pick| CornerLine { slot, pick };
        assert!(join_corner(
            &mut drawing.edit(),
            corner(1, v(100., 100.)),
            corner(0, v(10., 0.)),
            CAD_CHAMFER,
            6.,
        ));
        assert_eq!(count(&drawing), 3);
        assert_eq!(shape(&drawing, 0).num(c"weight"), 3.);
        assert_eq!(shape(&drawing, 1).num(c"weight"), 3.);
        assert!(!shape(&drawing, 2).has(c"weight"));
        assert_eq!(points(shape(&drawing, 2)), [(0., 0.), (94., 0.)]);
    }

    #[test]
    fn an_offset_copies_everything_but_the_id_and_refuses_to_turn_inside_out() {
        let square = [v(0., 0.), v(120., 0.), v(120., 90.), v(0., 90.)];
        let mut drawing = sheet(&path(
            "a",
            "polyline",
            &square,
            r#","closed":true,"box":true,"mark":7"#,
        ));
        let mut plan = drawing.edit();
        plan.ensure_object(c"objectLayers")
            .set_text(c"cadShape:a", c"walls-new");
        let layer = shape_layer(drawing.view(), shape(&drawing, 0)).to_owned();
        let copy = offset_copy(drawing.view(), shape(&drawing, 0), 10.).unwrap();
        let row = copy.view();
        assert!(!row.has(c"id") && row.flag(c"box"));
        assert_eq!(row.num(c"mark"), 7.);
        assert_eq!(row.text(c"layer"), layer.as_c_str());
        assert_eq!(ring_signed_area(row.field(c"pts")).abs(), 140. * 110.);
        for amount in [-51., 0., 1e-7, f64::NAN, f64::INFINITY] {
            assert!(offset_copy(drawing.view(), shape(&drawing, 0), amount).is_none());
        }
        assert_eq!(count(&drawing), 1);
    }

    #[test]
    fn curves_offset_by_radius_until_they_vanish() {
        let drawing = sheet(
            r#"{"id":"c","kind":"circle","pts":[{}],"r":2},
            {"id":"e","kind":"ellipse","pts":[{}],"rx":6,"ry":3},
            {"id":"a","kind":"arc","pts":[{"x":2},{"y":2},{"x":-2}]},
            {"id":"s","kind":"spline","pts":[{},{"x":3},{"y":3}]}"#,
        );
        let offset = |slot, amount| offset_copy(drawing.view(), shape(&drawing, slot), amount);
        assert_eq!(offset(0, 1.5).unwrap().view().num(c"r"), 3.5);
        assert!(offset(0, -1.95).is_none());
        let ellipse = offset(1, -1.).unwrap();
        assert_eq!(ellipse.view().num(c"rx"), 5.);
        assert_eq!(ellipse.view().num(c"ry"), 2.);
        assert!(offset(1, -2.95).is_none());
        let arc = offset(2, 1.).unwrap();
        assert!(dist(vertex(arc.view(), 1), v(0., 3.)) < 1e-9);
        assert!(offset(2, -2.).is_none());
        assert!(offset(3, 1.).is_none());
    }

    #[test]
    fn joining_links_paths_in_any_order_and_direction() {
        let mut drawing = sheet(
            &[
                line("a", v(10., 0.), v(20., 0.)),
                line("far", v(500., 0.), v(600., 0.)),
                line("b", v(20., 10.), v(20., 0.1)),
                line("c", v(10., 0.), v(0., 5.)),
                line("d", v(0., 5.), v(0., 90.)),
            ]
            .join(","),
        );
        let ids: Vec<_> = (0..5).map(|i| address(&drawing, i)).collect();
        assert!(join_shapes(&mut drawing.edit(), 0, &ids[..1]).is_none());
        assert!(join_shapes(&mut drawing.edit(), 0, &ids[..2]).is_none());
        assert!(join_shapes(&mut drawing.edit(), 1, &ids).is_none());
        assert_eq!(count(&drawing), 5);
        assert_eq!(join_shapes(&mut drawing.edit(), 0, &ids), Some(1));
        assert_eq!(count(&drawing), 2);
        assert_eq!(shape(&drawing, 0).id(), c"far");
        assert_eq!(picked(&drawing), [Some(1)]);
        assert_eq!(
            points(shape(&drawing, 1)),
            [(0., 90.), (0., 5.), (10., 0.), (20., 0.), (20., 10.)]
        );
        assert!(!shape(&drawing, 1).has(c"closed"));
    }

    #[test]
    fn joining_closes_a_ring_and_skips_locked_or_retired_shapes() {
        let mut drawing = sheet(
            &[
                path(
                    "a",
                    "polyline",
                    &[v(0., 0.), v(5., 0.), v(10., 0.), v(10., 10.)],
                    "",
                ),
                path("b", "polyline", &[v(10., 10.), v(0., 10.), v(0., 0.)], ""),
                path("x", "line", &[v(0., 0.), v(-9., 0.)], r#","layer":"held""#),
            ]
            .join(","),
        );
        let mut plan = drawing.edit();
        plan.ensure_object(c"layerLocks").set_flag(c"held", true);
        let retired = json::Owned::from_bytes(line("a", v(0., 0.), v(1., 1.)).as_bytes()).unwrap();
        let retired = retired.view().as_ptr().cast_mut();
        let ids = [
            address(&drawing, 0),
            address(&drawing, 2),
            retired,
            address(&drawing, 1),
        ];
        assert!(join_shapes(&mut drawing.edit(), 0, &[retired, ids[0]]).is_none());
        assert!(join_shapes(&mut drawing.edit(), 0, &[ids[1], ids[0]]).is_none());
        assert_eq!(join_shapes(&mut drawing.edit(), 0, &ids), Some(1));
        assert_eq!(shape(&drawing, 0).id(), c"x");
        let ring = shape(&drawing, 1);
        assert!(ring.flag(c"closed"));
        assert_eq!(points(ring), [(0., 0.), (10., 0.), (10., 10.), (0., 10.)]);
    }

    #[test]
    fn conversions_change_only_what_the_target_needs() {
        let convert = |source: &str, target: &CStr, detail| {
            let mut drawing = sheet(source);
            convert_shape(&mut drawing.edit(), 0, target, detail).then_some(drawing)
        };
        let segment = line("a", v(0., 0.), v(100., 0.));
        let bow = convert(&segment, c"flip", 0).unwrap();
        assert!(shape(&bow, 0).is(c"kind", c"arc"));
        assert_eq!(points(shape(&bow, 0)), [(0., 0.), (50., -20.), (100., 0.)]);
        let guide = convert(&segment, c"construction", 0).unwrap();
        assert!(shape(&guide, 0).flag(c"construction"));
        assert_eq!(shape(&guide, 0).text(c"layer"), c"cad-construction");
        assert!(convert(&segment, c"close", 0).is_none());
        assert!(convert(&segment, c"simplify", 0).is_none());
        assert!(convert(&segment, c"cloud", 96).is_none());
        assert!(convert(&segment, c"", 96).is_none());

        let corner = [v(0., 0.), v(10., 0.), v(10., 10.)];
        let open = path("a", "polyline", &corner, r#","box":true"#);
        assert!(shape(&convert(&open, c"close", 0).unwrap(), 0).flag(c"closed"));
        let spline = convert(&open, c"spline", 0).unwrap();
        assert!(shape(&spline, 0).is(c"kind", c"spline") && !shape(&spline, 0).has(c"box"));
        let ring = path("a", "polyline", &corner, r#","closed":true,"fill":"x""#);
        let opened = convert(&ring, c"close", 0).unwrap();
        assert!(!shape(&opened, 0).has(c"closed") && !shape(&opened, 0).has(c"fill"));

        let disk = r#"{"id":"a","levelId":"L","kind":"circle","pts":[{}],"r":2}"#;
        let flat = convert(disk, c"polyline", 8).unwrap();
        assert_eq!(shape(&flat, 0).field(c"pts").count(), 8);
        assert!(shape(&flat, 0).flag(c"closed") && !shape(&flat, 0).has(c"r"));
        let cloud = convert(disk, c"cloud", 8).unwrap();
        assert_eq!(count(&cloud), 0);
        let mark = cloud.view().field(c"annotations").at(0);
        assert!(mark.is(c"kind", c"cloud") && mark.is(c"levelId", c"L"));
        assert_eq!(mark.num(c"arc"), 15.);
        assert_eq!(selected_rows(), [mark.as_ptr().cast_mut()]);
    }

    #[test]
    fn separate_segments_keep_the_outer_arrows_and_skip_short_edges() {
        let corners = [v(0., 0.), v(10., 0.), v(10., 0.01), v(10., 10.)];
        let arrows = r#","arrowStart":"dot","arrowEnd":"arrow""#;
        let mut drawing = sheet(&path("a", "polyline", &corners, arrows));
        assert!(convert_shape(&mut drawing.edit(), 0, c"segments", 96));
        assert_eq!(count(&drawing), 2);
        assert_eq!(picked(&drawing), [Some(0), Some(1)]);
        let (one, two) = (shape(&drawing, 0), shape(&drawing, 1));
        assert!(one.is(c"arrowStart", c"dot") && !one.has(c"arrowEnd"));
        assert!(two.is(c"arrowEnd", c"arrow") && !two.has(c"arrowStart"));
        let mut tiny = sheet(&path("a", "line", &[v(0., 0.), v(0.01, 0.)], ""));
        assert!(!convert_shape(&mut tiny.edit(), 0, c"segments", 96));
        assert_eq!(count(&tiny), 1);
        assert!(selected_rows().is_empty());
    }

    #[test]
    fn a_locked_layer_blocks_conversion() {
        let mut drawing = sheet(&line("a", v(0., 0.), v(100., 0.)));
        drawing
            .edit()
            .ensure_object(c"layerLocks")
            .set_flag(c"cad", true);
        let before = drawing.view().stamp(0);
        for target in [c"flip", c"polyline", c"segments", c"construction"] {
            assert!(!convert_shape(&mut drawing.edit(), 0, target, 96));
        }
        assert_eq!(drawing.view().stamp(0), before);
    }

    #[test]
    fn a_stretch_moves_the_box_with_the_points_inside_it() {
        let square = [v(100., 80.), v(240., 80.), v(240., 120.), v(100., 120.)];
        let mut drawing = sheet(&path(
            "a",
            "polyline",
            &square,
            r#","closed":true,"box":true"#,
        ));
        let mut options = json::Owned::empty_object();
        let mut drag = |drawing: &mut json::Owned, a, b| {
            release_stretch(PlanRef::empty(), drawing.edit(), options.edit(), 0, a, b)
                .then(|| options.view().point(c"a").x)
        };
        // The first drag draws the box. A thin one is ignored.
        assert_eq!(drag(&mut drawing, v(220., 70.), v(220.5, 130.)), None);
        assert_eq!(drag(&mut drawing, v(220., 70.), v(260., 130.)), None);
        assert_eq!(drag(&mut drawing, v(240., 100.), v(290., 100.)), Some(270.));
        assert_eq!(vertex(shape(&drawing, 0), 1).x, 290.);
        assert_eq!(vertex(shape(&drawing, 0), 0).x, 100.);
        assert!(shape(&drawing, 0).flag(c"box"));
        // Moving one side along itself leaves a shape that is no longer a box.
        assert_eq!(drag(&mut drawing, v(290., 100.), v(290., 110.)), Some(270.));
        assert!(!shape(&drawing, 0).has(c"box"));
        assert_eq!(drag(&mut drawing, v(290., 100.), v(290., 100.)), None);
    }

    #[test]
    fn native_calls_refuse_null_stale_and_foreign_shapes() {
        let mut drawing = sheet(&line("a", v(0., 0.), v(100., 0.)));
        let mut other = sheet(&line("a", v(0., 0.), v(100., 0.)));
        let foreign = address(&other, 0);
        let before = drawing.view().stamp(0);
        with_document(&mut drawing, || {
            let q = v(40., 0.);
            let target = c"flip".as_ptr().cast_mut();
            let live = first_shape();
            for shape in [null_mut(), std::ptr::dangling_mut(), foreign] {
                // SAFETY: the drawing is live and not borrowed. The shapes
                // are identities, and the other arguments are null or live.
                unsafe {
                    assert!(!cad_selected(shape));
                    assert!(!cad_split(shape, q));
                    assert!(!cad_trim(shape, q, plan(), false));
                    assert!(!cad_trim(live, q, null_mut(), false));
                    assert!(!cad_edit(shape, q, live, q, CAD_JOIN, 0.));
                    assert!(!cad_edit(live, q, shape, q, CAD_JOIN, 0.));
                    assert!(!cad_convert(shape, target, 0));
                    assert!(!cad_convert(live, null_mut(), 0));
                    assert!(cad_offset(shape, 1.).is_null());
                }
            }
            app().sel.set(foreign);
            app().add_secondary(std::ptr::dangling_mut());
            // SAFETY: the drawing is live and not borrowed.
            unsafe {
                assert!(cad_join_selection().is_null());
                assert!(cad_edit_command(CAD_JOIN_CHAINS));
                assert!(cad_edit_command(CAD_OFFSET));
                assert!(cad_edit_command(CAD_CONVERT));
                assert!(!cad_edit_command(0));
            }
            assert!(!selection_locked());
        });
        assert_eq!(drawing.view().stamp(0), before);
        assert_eq!(other.edit().view().field(SHAPES).count(), 1);
        // An editor without a drawing has nothing to edit either.
        // SAFETY: no document is open and the shape is an identity only.
        unsafe {
            assert!(!cad_split(foreign, v(40., 0.)));
            assert!(cad_offset(foreign, 1.).is_null());
            assert!(cad_join_selection().is_null());
            assert!(!cad_stretch(v(0., 0.), v(9., 9.), v(1., 1.)));
            assert!(cad_stretch_preview(null_mut()).is_null());
        }
    }

    /// The first shape of the open document, as an identity.
    fn first_shape() -> *mut Json {
        // SAFETY: the document is live, and the view ends at once.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        drawing.field(SHAPES).at(0).as_ptr().cast_mut()
    }

    #[test]
    fn native_calls_edit_the_open_drawing() {
        let mut drawing = sheet(&line("a", v(0., 0.), v(100., 0.)));
        with_document(&mut drawing, || {
            // SAFETY: the drawing is live and not borrowed across a call.
            unsafe {
                assert!(cad_split(first_shape(), v(40., 0.)));
                assert_eq!(selection_count(), 2);
                let joined = cad_join_selection();
                assert!(!joined.is_null() && app().sel.get() == joined);
                let copy = cad_offset(joined, 5.);
                assert!(!copy.is_null());
                let flip = c"flip".as_ptr().cast_mut();
                assert!(!cad_convert(copy, flip, 0));
                let segments = c"segments".as_ptr().cast_mut();
                assert!(cad_convert(copy, segments, 96));
                app().sel.set(first_shape());
                assert!(cad_edit_command(CAD_CLOSE));
            }
        });
        assert_eq!(count(&drawing), 2);
        assert_eq!(points(shape(&drawing, 0)), [(0., 0.), (100., 0.)]);
        assert_eq!(points(shape(&drawing, 1)), [(0., 5.), (100., 5.)]);
    }

    #[test]
    fn corner_clicks_pick_one_line_and_then_join_the_next() {
        let mut drawing = sheet(
            &[
                line("a", v(0., 0.), v(80., 0.)),
                line("b", v(100., 20.), v(100., 120.)),
                path("c", "polyline", &[v(0., 0.), v(1., 0.), v(2., 5.)], ""),
            ]
            .join(","),
        );
        let mut options = json::Owned::empty_object();
        let mut click = |drawing: &mut json::Owned, hit, p| {
            let options = options.edit();
            corner_click(&mut drawing.edit(), options, hit, p, CAD_CHAMFER)
        };
        let refused = |click| matches!(click, Click::Refused(_));
        assert!(refused(click(&mut drawing, None, v(0., 0.))));
        assert!(refused(click(&mut drawing, Some(2), v(0., 0.))));
        assert_eq!(click(&mut drawing, Some(0), v(10., 0.)), Click::Picked);
        assert_eq!(picked(&drawing), [Some(0)]);
        assert!(refused(click(&mut drawing, Some(0), v(10., 0.))));
        assert_eq!(click(&mut drawing, Some(1), v(100., 90.)), Click::Finished);
        assert_eq!(count(&drawing), 2);
        assert_eq!(points(shape(&drawing, 1))[1], (94., 0.));
        assert_eq!(options.view().text(c"first"), c"a");
    }

    #[test]
    fn trim_clicks_choose_a_boundary_first_and_select_it_again() {
        let mut drawing = sheet(
            &[
                line("b", v(30., -50.), v(30., 50.)),
                line("a", v(0., 0.), v(100., 0.)),
            ]
            .join(","),
        );
        let mut options = json::Owned::from_bytes(br#"{"hover":"a"}"#).unwrap();
        let mut click = |drawing: &mut json::Owned, hit, p, extend| {
            let options = options.edit();
            trim_click(&mut drawing.edit(), options, 0, hit, p, extend)
        };
        let p = v(90., 0.);
        assert_eq!(click(&mut drawing, None, p, false), Click::Ignored);
        assert_eq!(click(&mut drawing, Some(0), p, false), Click::Picked);
        assert_eq!(click(&mut drawing, None, p, false), Click::Ignored);
        let again = click(&mut drawing, Some(1), p, true);
        assert!(matches!(again, Click::Refused(_)));
        assert_eq!(click(&mut drawing, Some(1), p, false), Click::Trimmed);
        assert_eq!(points(shape(&drawing, 1)), [(0., 0.), (30., 0.)]);
        assert_eq!(picked(&drawing), [Some(0)]);
        assert!(!options.view().has(c"hover"));
    }

    #[test]
    fn a_break_falls_back_to_the_shape_under_the_pointer() {
        let mut drawing = sheet(
            &[
                line("a", v(0., 0.), v(80., 0.)),
                path("b", "line", &[v(0., 9.), v(80., 9.)], r#","layer":"held""#),
            ]
            .join(","),
        );
        let mut plan = drawing.edit();
        plan.ensure_object(c"layerLocks").set_flag(c"held", true);
        let tool = |text: &[u8]| json::Owned::from_bytes(text).unwrap();
        let source = |options: &json::Owned, hit| break_source(drawing.view(), options.view(), hit);
        assert_eq!(source(&tool(br#"{"target":"a"}"#), Some(1)), Some(0));
        assert_eq!(source(&tool(br#"{"target":"gone"}"#), Some(0)), Some(0));
        assert_eq!(source(&tool(br#"{"target":"gone"}"#), Some(1)), None);
        assert_eq!(source(&tool(b"{}"), None), None);
    }

    /// Open a form over a document on the editor thread of this test.
    fn with_form<R>(drawing: &mut json::Owned, run: impl FnOnce() -> R) -> R {
        with_test_editor(|| with_document(drawing, run))
    }

    /// What a message handled by an open form can do to the document.
    fn interruptions() -> [fn(&json::Owned); 4] {
        [
            |next| {
                let editor = app();
                let doc = editor.doc.get();
                let plan = next.as_ptr().cast_mut();
                editor.doc.set(Document { plan, ..doc });
            },
            |_| {
                let editor = app();
                let doc = editor.doc.get();
                let revision = doc.revision + 1;
                editor.doc.set(Document { revision, ..doc });
            },
            |_| app().clear_selection(),
            |_| app().level.set(1),
        ]
    }

    #[test]
    fn corner_settings_are_stored_only_in_the_drawing_they_came_from() {
        let mut drawing = sheet("");
        drawing
            .edit()
            .field(c"settings")
            .ensure_object(c"cadDefaults")
            .set_number(c"offset", 3.);
        let stored = with_form(&mut drawing, || {
            set_radius(|fields, draft| {
                assert!(fields.paths().eq([c"filletRadius", c"chamfer"]));
                assert_eq!(draft.view().num(c"offset"), 3.);
                draft.edit().set_number(c"chamfer", 4.);
                true
            })
        });
        assert!(stored);
        let defaults = |drawing: &json::Owned| {
            let saved = drawing.view().settings().field(c"cadDefaults");
            (saved.num(c"offset"), saved.number(c"chamfer", -1.))
        };
        assert_eq!(defaults(&drawing), (3., 4.));
        let cancelled = with_form(&mut drawing, || set_radius(|_, _| false));
        assert!(!cancelled);
        // The first drawing is closed and released while the form is open.
        let next = sheet("");
        let before = next.view().stamp(0);
        let mut first = Some(sheet(""));
        let address = first.as_mut().unwrap().as_mut_ptr();
        let stale = with_form(&mut drawing, || {
            let editor = app();
            let doc = editor.doc.get();
            editor.doc.set(Document {
                plan: address,
                ..doc
            });
            set_radius(|_, draft| {
                editor.doc.set(Document {
                    plan: next.as_ptr().cast_mut(),
                    ..doc
                });
                first.take();
                draft.edit().set_number(c"chamfer", 9.);
                true
            })
        });
        assert!(!stale);
        assert_eq!(next.view().stamp(0), before);
    }

    #[test]
    fn a_conversion_is_dropped_if_the_shape_changes_under_the_form() {
        let source = line("a", v(0., 0.), v(100., 0.));
        let mut drawing = sheet(&source);
        let identity = address(&drawing, 0);
        let converted = with_form(&mut drawing, || {
            app().sel.set(identity);
            convert_dialog(identity, |fields, draft| {
                assert!(fields.paths().eq([c"target"]));
                assert_eq!(draft.view().text(c"target"), c"polyline");
                draft.edit().set_text(c"target", c"construction");
                true
            })
        });
        assert_eq!(converted, Some(true));
        assert!(shape(&drawing, 0).flag(c"construction"));
        for interrupt in interruptions() {
            let mut drawing = sheet(&source);
            let next = sheet(&source);
            let before = (drawing.view().stamp(0), next.view().stamp(0));
            let identity = address(&drawing, 0);
            let converted = with_form(&mut drawing, || {
                app().sel.set(identity);
                convert_dialog(identity, |_, _| {
                    interrupt(&next);
                    true
                })
            });
            assert_eq!(converted, None);
            assert_eq!((drawing.view().stamp(0), next.view().stamp(0)), before);
        }
        // The same slot with a new shape, or an edit that has no revision.
        for replace in [false, true] {
            let mut drawing = sheet(&source);
            let identity = address(&drawing, 0);
            let converted = with_form(&mut drawing, || {
                app().sel.set(identity);
                convert_dialog(identity, |_, _| {
                    // SAFETY: the form holds no view of the drawing.
                    let mut plan = unsafe { PlanEdit::from_raw(plan()) };
                    if replace {
                        erase_shapes(&mut plan, vec![0]);
                    } else {
                        plan.field(SHAPES).at(0).set_number(c"weight", 2.);
                    }
                    true
                })
            });
            assert_eq!(converted, None);
        }
        let missing = with_form(&mut drawing, || {
            convert_dialog(std::ptr::dangling_mut(), |_, _| unreachable!())
        });
        assert_eq!(missing, None);
    }

    #[test]
    fn curves_ask_for_a_number_of_segments() {
        let disk = r#"{"id":"a","levelId":"L","kind":"circle","pts":[{}],"r":2}"#;
        let mut drawing = sheet(disk);
        let identity = address(&drawing, 0);
        let converted = with_form(&mut drawing, || {
            convert_dialog(identity, |fields, draft| {
                assert!(fields.paths().eq([c"target", c"sides"]));
                draft.edit().set_number(c"sides", 5.);
                true
            })
        });
        assert_eq!(converted, Some(true));
        assert_eq!(shape(&drawing, 0).field(c"pts").count(), 5);
        let ids = |source: &str| -> Vec<CString> {
            let drawing = sheet(source);
            let choices = conversion_choices(shape(&drawing, 0));
            let rows = choices.view().children();
            rows.map(|row| row.id().to_owned()).collect()
        };
        let expect = |names: &[&CStr]| -> Vec<CString> {
            names.iter().map(|&name| name.to_owned()).collect()
        };
        assert_eq!(ids(disk), expect(&[c"polyline", c"cloud", c"segments"]));
        let spline = path("s", "spline", &[v(0., 0.), v(9., 0.), v(9., 9.)], "");
        assert_eq!(
            ids(&spline),
            expect(&[c"polyline", c"unspline", c"segments"])
        );
        let ring = spline.replace("\"spline\"", "\"polyline\",\"closed\":true");
        assert_eq!(ids(&ring), expect(&[c"spline", c"cloud", c"segments"]));
    }

    fn offset_request(changes: &[u8]) -> OffsetRequest {
        OffsetRequest::read(json::Owned::from_bytes(changes).unwrap().view(), 12.)
    }

    /// Follow an edit the way the callback of an open form does.
    fn edit_offset(form: &OffsetForm, changes: &[u8]) -> Option<(bool, CString)> {
        // SAFETY: the open document is live and only read by this call.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let (problem, text) = form.update(drawing, offset_request(changes))?;
        Some((problem.is_some(), text))
    }

    #[test]
    fn an_offset_form_counts_its_copies_and_adds_them_once_accepted() {
        let mut drawing = sheet(
            &[
                line("a", v(0., 0.), v(100., 0.)),
                r#"{"id":"c","levelId":"L","kind":"circle","pts":[{"x":5,"y":5}],"r":2}"#
                    .to_owned(),
            ]
            .join(","),
        );
        let ids = [address(&drawing, 0), address(&drawing, 1)];
        let added = with_form(&mut drawing, || {
            app().sel.set(ids[0]);
            app().add_secondary(ids[1]);
            make_offset(|fields, draft, form| {
                assert!(fields.paths().eq([c"distance", c"side", c"_count"]));
                assert_eq!(draft.view().count(), 0);
                let text = |text: &CStr| text.to_owned();
                assert_eq!(
                    edit_offset(form, b"{}"),
                    Some((false, text(c"2 selected, 2 copies")))
                );
                assert_eq!(edit_offset(form, br#"{"side":"out"}"#), None);
                assert_eq!(
                    edit_offset(form, br#"{"side":"both"}"#),
                    Some((true, text(c"No copies")))
                );
                assert_eq!(
                    edit_offset(form, br#"{"side":"both","distance":1}"#),
                    Some((false, text(c"2 selected, 4 copies")))
                );
                true
            })
        });
        assert!(added);
        assert_eq!(count(&drawing), 6);
        assert_eq!(points(shape(&drawing, 2)), [(0., 1.), (100., 1.)]);
        assert_eq!(points(shape(&drawing, 3)), [(0., -1.), (100., -1.)]);
        assert_eq!(shape(&drawing, 4).num(c"r"), 3.);
        assert_eq!(shape(&drawing, 5).num(c"r"), 1.);
        let saved = drawing.view().settings().field(c"cadDefaults");
        assert_eq!(saved.num(c"offset"), 1.);
        // One shape has one copy, and the last distance is offered again.
        with_form(&mut drawing, || {
            app().sel.set(ids[0]);
            let refused = make_offset(|_, _, form| {
                assert_eq!(form.initial, 1.);
                let (_, text) = edit_offset(form, b"{}").unwrap();
                assert_eq!(text.as_c_str(), c"1 selected, 1 copy");
                edit_offset(form, br#"{"distance":0}"#);
                true
            });
            assert!(!refused);
            // A form that never reported an edit has nothing to add.
            assert!(!make_offset(|_, _, _| true));
        });
        assert_eq!(count(&drawing), 6);
    }

    #[test]
    fn offset_copies_are_dropped_if_the_document_or_selection_changes() {
        let source = line("a", v(0., 0.), v(100., 0.));
        for interrupt in interruptions() {
            let mut drawing = sheet(&source);
            let next = sheet(&source);
            let before = (drawing.view().stamp(0), next.view().stamp(0));
            let identity = address(&drawing, 0);
            let added = with_form(&mut drawing, || {
                app().sel.set(identity);
                make_offset(|_, _, form| {
                    assert!(edit_offset(form, b"{}").is_some());
                    interrupt(&next);
                    assert!(!form.origin.current());
                    true
                })
            });
            assert!(!added);
            assert_eq!((drawing.view().stamp(0), next.view().stamp(0)), before);
        }
        // A selected shape that is no longer in the drawing is never read.
        let mut drawing = sheet(&source);
        with_form(&mut drawing, || {
            app().sel.set(std::ptr::dangling_mut());
            assert!(!make_offset(|_, _, form| {
                let (problem, _) = edit_offset(form, b"{}").unwrap();
                assert!(problem);
                true
            }));
        });
    }

    #[test]
    fn hover_follows_the_shape_under_the_pointer() {
        let drawing = sheet(&line("a", v(0., 0.), v(100., 0.)));
        let mut options = json::Owned::empty_object();
        mark_hover(options.edit(), shape(&drawing, 0));
        assert_eq!(options.view().text(c"hover"), c"a");
        mark_hover(options.edit(), PlanRef::empty());
        assert!(!options.view().has(c"hover"));
    }
}
