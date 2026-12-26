use crate::*;
fn control(pts: PlanRef<'_>, i: i32, closed: bool) -> V {
    let n = pts.count();
    if n == 0 {
        return V::default();
    }
    let index = if closed {
        i.rem_euclid(n)
    } else {
        i.clamp(0, n - 1)
    };
    pts.at(index).xy()
}

fn spline_at(a: V, b: V, c: V, d: V, t: f64) -> V {
    let u: V = mul(sub(c, a), 0.5f64);
    let w: V = mul(sub(d, b), 0.5f64);
    return add(
        add(
            mul(b, (1.0f64 + 2.0f64 * t) * (1.0f64 - t) * (1.0f64 - t)),
            mul(c, t * t * (3.0f64 - 2.0f64 * t)),
        ),
        add(
            mul(u, t * (1.0f64 - t) * (1.0f64 - t)),
            mul(w, t * t * (t - 1.0f64)),
        ),
    );
}

/// Include extrema between control points independently of display detail.
fn spline_extrema(bounds: &mut Bounds, points: [V; 4], u: f64, w: f64, delta: f64) {
    let [a, b, c, d] = points;
    let qa = 3.0 * ((u + w) - 2.0 * delta);
    let qb = 2.0 * (3.0 * delta - 2.0 * u - w);
    let mut include_root = |t| {
        if t > 0.0 && t < 1.0 {
            grow(bounds, spline_at(a, b, c, d, t));
        }
    };
    if qa.abs() < 1e-12 {
        if qb.abs() > 1e-12 {
            include_root(-u / qb);
        }
    } else {
        let disc = qb * qb - 4.0 * qa * u;
        if disc >= 0.0 {
            let q = -0.5 * (qb + copysign(sqrt(disc), qb));
            include_root(q / qa);
            if q != 0.0 {
                include_root(u / q);
            }
        }
    }
}

fn spline_controls(pts: PlanRef<'_>, i: i32, closed: bool) -> [V; 4] {
    [i - 1, i, i + 1, i + 2].map(|j| control(pts, j, closed))
}

fn ellipse_axes(shape: PlanRef<'_>) -> Option<(f64, f64, f64)> {
    let x = shape.number(c"rx", shape.num(c"r"));
    let y = shape.number(c"ry", x);
    (x > 0.0 && y > 0.0).then(|| (x, y, shape.num(c"rot")))
}

pub(crate) fn include_shape(bounds: &mut Bounds, shape: PlanRef<'_>) {
    use std::f64::consts::TAU;
    let pts = shape.field(c"pts");
    let n = pts.count();
    if !(1..=65_536).contains(&n) {
        return;
    }
    let a = pts.at(0).xy();
    let kind = shape.text(c"kind").to_bytes();
    if matches!(kind, b"circle" | b"ellipse") {
        let Some((rx, ry, rot)) = ellipse_axes(shape) else {
            return;
        };
        let radius = if shape.flag(c"oval") {
            let r = fmin(rx, ry);
            let arm = rotate(v(rx - r, ry - r), rot);
            v(arm.x.abs() + r, arm.y.abs() + r)
        } else {
            let (co, si) = (cos(rot), sin(rot));
            v(hypot(rx * co, ry * si), hypot(rx * si, ry * co))
        };
        grow(bounds, sub(a, radius));
        grow(bounds, add(a, radius));
        return;
    }
    for point in pts.children() {
        grow(bounds, point.xy());
    }
    if kind == b"arc" && n == 3 {
        let Some((center, sweep)) = arc_through(a, pts.at(1).xy(), pts.at(2).xy()) else {
            return;
        };
        let arm = sub(a, center);
        let r = length(arm);
        for axis in [v(r, 0.0), v(0.0, r), v(-r, 0.0), v(0.0, -r)] {
            let mut angle = atan2(cross(arm, axis), dot(arm, axis));
            if angle * sweep < 0.0 {
                angle += if sweep > 0.0 { TAU } else { -TAU };
            }
            if angle.abs() <= sweep.abs() {
                grow(bounds, add(center, axis));
            }
        }
    } else if kind == b"spline" && (3..65_536).contains(&n) {
        let closed = shape.flag(c"closed");
        let spans = if closed { n } else { n - 1 };
        for j in 0..spans {
            let points @ [p, q, r, s] = spline_controls(pts, j, closed);
            let u = mul(sub(r, p), 0.5);
            let w = mul(sub(s, q), 0.5);
            let diff = sub(r, q);
            spline_extrema(bounds, points, u.x, w.x, diff.x);
            spline_extrema(bounds, points, u.y, w.y, diff.y);
        }
    }
}

/// # Safety
/// The bounds must be exclusively writable and initialized. The shape must
/// be null or point to a live read-only tree, separate from the bounds.
#[no_mangle]
pub unsafe extern "C" fn include_cad(bounds: *mut Bounds, shape: *mut Json) {
    // SAFETY: the two borrows are disjoint and end before returning.
    if let Some(bounds) = unsafe { bounds.as_mut() } {
        include_shape(bounds, unsafe { PlanRef::from_raw(shape) });
    }
}

/// Open paths and rings own their vertices. A ring omits the repeated endpoint.
#[derive(Default)]
pub(crate) struct CadPolyline {
    pub(crate) points: Vec<V>,
    pub(crate) closed: bool,
}

impl CadPolyline {
    pub(crate) fn segments(&self) -> impl Iterator<Item = (V, V)> + '_ {
        let start = if self.closed {
            self.points.last()
        } else {
            None
        };
        start
            .into_iter()
            .chain(&self.points)
            .zip(self.points.iter().skip(usize::from(!self.closed)))
            .map(|(&a, &b)| (a, b))
    }

    fn length(&self) -> f64 {
        let mut total = self
            .points
            .windows(2)
            // An empty path has positive zero length, including in exports.
            .fold(0., |total, line| total + dist(line[0], line[1]));
        if self.closed && self.points.len() > 1 {
            total += dist(self.points[0], self.points[self.points.len() - 1]);
        }
        total
    }

    fn area(&self) -> f64 {
        let twice = self
            .points
            .iter()
            .zip(self.points.iter().cycle().skip(1))
            .map(|(&a, &b)| cross(a, b))
            .sum::<f64>();
        twice.abs() * 0.5
    }

    fn ellipse(&mut self, shape: PlanRef<'_>, center: V, sides: i32) {
        use std::f64::consts::{PI, TAU};
        let Some((rx, ry, rot)) = ellipse_axes(shape) else {
            return;
        };
        self.closed = true;
        self.points.reserve(sides as usize + 4);
        if !shape.flag(c"oval") {
            for i in 0..sides {
                let t = TAU * f64::from(i) / f64::from(sides);
                self.points
                    .push(add(center, rotate(v(rx * cos(t), ry * sin(t)), rot)));
            }
            return;
        }
        let r = fmin(rx, ry);
        let quarter = sides / 4;
        for j in 0..4 {
            let x = if j == 0 || j == 3 { rx - r } else { -(rx - r) };
            let y = if j < 2 { ry - r } else { -(ry - r) };
            for i in 0..=quarter {
                let angle = (f64::from(j) + f64::from(i) / f64::from(quarter)) * PI / 2.0;
                let offset = add(v(x, y), rotate(v(r, 0.0), angle));
                let q = add(center, rotate(offset, rot));
                if self.points.last().is_none_or(|&p| dist(p, q) > 1e-6) {
                    self.points.push(q);
                }
            }
        }
        if self.points.len() > 1 && dist(self.points[0], self.points[self.points.len() - 1]) < 1e-6
        {
            self.points.pop();
        }
    }
}

pub(crate) fn cad_polyline(shape: PlanRef<'_>, detail: i32) -> CadPolyline {
    use std::f64::consts::TAU;
    let pts = shape.field(c"pts");
    let n = pts.count();
    if !(1..=65_536).contains(&n) {
        return CadPolyline::default();
    }
    let closed = shape.flag(c"closed");
    let mut path = CadPolyline {
        closed,
        points: Vec::new(),
    };
    let start = pts.at(0).xy();
    let sides = if detail == 0 {
        96
    } else {
        detail.clamp(4, 1024)
    };
    let kind = shape.text(c"kind").to_bytes();
    if matches!(kind, b"circle" | b"ellipse") {
        path.ellipse(shape, start, sides);
        return path;
    }
    if kind == b"arc" && n == 3 {
        if let Some((center, sweep)) = arc_through(start, pts.at(1).xy(), pts.at(2).xy()) {
            let parts = fmax(2.0, ceil(f64::from(sides) * sweep.abs() / TAU)) as i32;
            let arm = sub(start, center);
            path.points.reserve(parts as usize + 1);
            for i in 0..=parts {
                let angle = sweep * f64::from(i) / f64::from(parts);
                path.points.push(add(center, rotate(arm, angle)));
            }
            return path;
        }
    }
    if kind == b"spline" && (3..65_536).contains(&n) {
        let spans = if closed { n } else { n - 1 };
        let per = (sides / 8).clamp(1, 65_535 / spans);
        path.points.reserve((spans * per + 1) as usize);
        for i in 0..spans {
            let [a, b, c, d] = spline_controls(pts, i, closed);
            for k in 0..per {
                path.points
                    .push(spline_at(a, b, c, d, f64::from(k) / f64::from(per)));
            }
        }
        if !closed {
            path.points.push(pts.at(n - 1).xy());
        }
    } else {
        path.points.extend(pts.children().map(|p| p.xy()));
    }
    path
}

/// The native caller releases the returned vertex array with free.
///
/// # Safety
/// The shape must be null or a live, read-only tree until the call returns.
#[no_mangle]
pub unsafe extern "C" fn cad_path(shape: *mut Json, detail: i32) -> CadPath {
    // SAFETY: no part of the input tree is retained in the owned path.
    let path = cad_polyline(unsafe { PlanRef::from_raw(shape) }, detail);
    CadPath {
        p: crt_copy(&path.points),
        n: path.points.len() as i32,
        closed: path.closed,
    }
}

fn shape_length(shape: PlanRef<'_>) -> f64 {
    use std::f64::consts::TAU;
    match shape.text(c"kind").to_bytes() {
        b"circle" => return TAU * shape.num(c"r"),
        b"arc" => {
            let pts = shape.field(c"pts");
            if pts.count() == 3 {
                let a = pts.at(0).xy();
                if let Some((center, sweep)) = arc_through(a, pts.at(1).xy(), pts.at(2).xy()) {
                    return sweep.abs() * dist(a, center);
                }
            }
        }
        b"ellipse" if shape.flag(c"oval") => {
            let (x, y) = (shape.num(c"rx"), shape.num(c"ry"));
            return TAU * fmin(x, y) + 4.0 * (x - y).abs();
        }
        _ => {}
    }
    cad_polyline(shape, 256).length()
}

fn shape_area(shape: PlanRef<'_>) -> f64 {
    use std::f64::consts::PI;
    match shape.text(c"kind").to_bytes() {
        b"circle" => PI * shape.num(c"r") * shape.num(c"r"),
        b"ellipse" => {
            let (x, y) = (shape.num(c"rx"), shape.num(c"ry"));
            let r = fmin(x, y);
            if shape.flag(c"oval") {
                PI * r * r + 4.0 * r * (x - y).abs()
            } else {
                PI * x * y
            }
        }
        _ if shape.flag(c"closed") => cad_polyline(shape, 128).area(),
        _ => 0.0,
    }
}

/// # Safety
/// The shape must be null or a live, read-only tree until the call returns.
#[no_mangle]
pub unsafe extern "C" fn cad_length(shape: *mut Json) -> f64 {
    // SAFETY: the calculation only reads this tree during the call.
    shape_length(unsafe { PlanRef::from_raw(shape) })
}

/// # Safety
/// The shape must be null or a live, read-only tree until the call returns.
#[no_mangle]
pub unsafe extern "C" fn cad_area(shape: *mut Json) -> f64 {
    // SAFETY: the calculation only reads this tree during the call.
    shape_area(unsafe { PlanRef::from_raw(shape) })
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cad(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let defs: *mut Json = get(p, c"cadBlockDefs".as_ptr().cast_mut());
    let blocks: *mut Json = get(p, c"cadBlocks".as_ptr().cast_mut());
    let shapes: *mut Json = get(p, c"cadShapes".as_ptr().cast_mut());
    {
        let mut i: i32 = count(blocks) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(blocks, i);
                if find_id(defs, text(o, c"def".as_ptr().cast_mut())).is_null()
                    || find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                {
                    remove_at(blocks, i);
                }
            }
            i -= 1;
        }
    }
    // A sheet or a saved detail can be the only owner. Normalize after
    // invalid floor instances are removed, including on undo and reopen.
    if count(defs) != 0 {
        let mut drawing = unsafe { PlanEdit::from_raw(p) };
        let Some([mut definitions, instances, layout]) =
            drawing.split_fields([c"cadBlockDefs", c"cadBlocks", c"layout"])
        else {
            return;
        };
        let placed: std::collections::HashSet<_> = instances
            .view()
            .children()
            .map(|row| row.text(c"def"))
            .chain(sheet_detail_ids(layout.view()))
            .collect();
        definitions.retain_rows(|def| def.flag(c"detail") || placed.contains(def.id()));
    }
    {
        let mut i: i32 = count(shapes) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(shapes, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if (*text(o, c"levelId".as_ptr().cast_mut())) == 0 && count(levels) != 0 {
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let mut valid: bool = (count(pts) >= 1
                    && find_id(levels, text(o, c"levelId".as_ptr().cast_mut()))
                        != (null_mut::<c_void>() as *mut Json));
                if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"circle".as_ptr().cast_mut(),
                ) {
                    valid = (valid as i32) != 0 && num(o, c"r".as_ptr().cast_mut()) > 0.05f64;
                } else if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"ellipse".as_ptr().cast_mut(),
                ) {
                    valid = (valid as i32) != 0
                        && num(o, c"rx".as_ptr().cast_mut()) > 0.05f64
                        && num(o, c"ry".as_ptr().cast_mut()) > 0.05f64;
                } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
                    valid = (valid as i32) != 0 && count(pts) == 3;
                } else if (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32)
                    != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"polyline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"spline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    let mut length0: bool = false;
                    {
                        let mut j: i32 = 1;
                        while j < count(pts) && !length0 {
                            length0 = dist(xy(at(pts, j)), xy(at(pts, 0))) > 0.05f64;
                            j += 1;
                        }
                    }
                    valid = (valid as i32) != 0 && (length0 as i32) != 0;
                }
                if !valid {
                    remove_at(shapes, i);
                }
            }
            i -= 1;
        }
    }
}

#[test]
fn normalization_preserves_the_detail_library_and_sheet_only_blocks_after_reopening() {
    let mut drawing = json::Owned::from_bytes(
        br#"{
        "levels":[{"id":"first"}],
        "cadBlockDefs":[{"id":"shelf","detail":true},{"id":"onSheet"},{"id":"master"},
                        {"id":"placed"},{"id":"orphan"},{"id":"badFloor"}],
        "cadBlocks":[{"def":"placed","levelId":"first"},{"def":"badFloor","levelId":"gone"}],
        "layout":{"master":[{"kind":"plan","detailId":"master"}],
                  "sheets":[{"items":[{"kind":"plan","detailId":"onSheet"}]}]}
    }"#,
    )
    .unwrap();
    for _ in 0..2 {
        unsafe { normalize_cad(drawing.as_mut_ptr()) };
        let defs = drawing.view().field(c"cadBlockDefs");
        let ids: Vec<_> = defs.children().map(|def| def.id()).collect();
        assert_eq!(ids, [c"shelf", c"onSheet", c"master", c"placed"]);
        assert_eq!(drawing.view().field(c"cadBlocks").count(), 1);
        let encoded = drawing.view().encode_bounded(8192).unwrap();
        drawing = json::Owned::from_bytes(encoded.as_bytes()).unwrap();
    }
}

const ARC_MODE: [&std::ffi::CStr; 5] = [c"free", c"center", c"startEndOn", c"tangent", c"about"];

pub(crate) fn arc_mode(prefs: PlanRef<'_>) -> i32 {
    ARC_MODE
        .iter()
        .position(|name| prefs.is(c"arcCreationMode", name))
        .map_or(CAD_ARC_FREE, |i| CAD_ARC_FREE + i as i32)
}

/// # Safety
/// The editor preferences must be live on this thread.
#[no_mangle]
pub unsafe extern "C" fn cad_arc_mode() -> i32 {
    arc_mode(unsafe { PlanRef::from_raw(app().prefs.get()) })
}

fn arc_triplet(mode: i32, a: V, b: V, c: V, sweep: f64) -> Option<[V; 3]> {
    use std::f64::consts::TAU;
    if matches!(mode, CAD_ARC_FREE | CAD_ARC_THIRD) {
        if dist(a, b) < 0.05 {
            return None;
        }
        arc_through(a, c, b)?;
        return Some([a, c, b]);
    }
    if mode == CAD_ARC_TANGENT {
        let tangent = sub(b, a);
        if length(tangent) < 1e-6 {
            return None;
        }
        let n = perp(unit(tangent));
        let d = sub(c, a);
        let den = 2. * dot(d, n);
        if fabs(den) < 1e-6 || length(d) < 0.25 {
            return None;
        }
        let k = dot(d, d) / den;
        let center = add(a, mul(n, k));
        let u = sub(a, center);
        let w = sub(c, center);
        let mut delta = atan2(cross(u, w), dot(u, w));
        if k * delta < 0. {
            delta += if k > 0. { TAU } else { -TAU };
        }
        return Some([a, add(center, rotate(u, delta * 0.5)), c]);
    }
    let radial = sub(b, a);
    if length(radial) < 0.25 || fabs(sweep) < 1e-6 {
        return None;
    }
    let angle = clamp(sweep, 0.002 - TAU, TAU - 0.002);
    Some([
        b,
        add(a, rotate(radial, angle * 0.5)),
        add(a, rotate(radial, angle)),
    ])
}

/// Transfer a fresh array of three points to the native caller.
#[no_mangle]
pub extern "C" fn cad_arc_points(mode: i32, a: V, b: V, c: V, sweep: f64) -> *mut Json {
    arc_triplet(mode, a, b, c, sweep).map_or(null_mut(), |points| owned_ring(points).into_raw())
}

#[test]
fn empty_cad_path_preserves_positive_zero_length() {
    let shape = json::Owned::empty_object();
    assert_eq!(shape_length(shape.view()).to_bits(), 0);
}

#[test]
fn arc_point_orders_and_degenerate_inputs() {
    let start = v(1., 0.);
    let mid = v(0., 1.);
    let end = v(-1., 0.);
    let origin = v(0., 0.);
    for mode in [CAD_ARC_FREE, CAD_ARC_THIRD] {
        let pts = arc_triplet(mode, start, end, mid, 0.).unwrap();
        for (a, b) in pts.into_iter().zip([start, mid, end]) {
            assert!(dist(a, b) < 1e-9);
        }
        assert!(arc_triplet(mode, start, end, origin, 0.).is_none());
    }
    assert!(arc_triplet(CAD_ARC_TANGENT, start, start, end, 0.).is_none());
    assert!(arc_triplet(CAD_ARC_TANGENT, start, end, origin, 0.).is_none());
    let pts = arc_triplet(CAD_ARC_TANGENT, start, v(1., 1.), end, 0.).unwrap();
    assert!(dist(pts[1], mid) < 1e-9);
    for mode in [CAD_ARC_CENTER, CAD_ARC_ABOUT] {
        assert!(arc_triplet(mode, origin, start, end, 0.).is_none());
        assert!(arc_triplet(mode, origin, origin, end, 1.).is_none());
        let pts = arc_triplet(mode, origin, start, end, -std::f64::consts::PI).unwrap();
        assert!(dist(pts[1], v(0., -1.)) < 1e-9 && dist(pts[2], end) < 1e-9);
    }
}

fn cad_round(p: V) -> V {
    return v(
        floor(p.x * 1000.0f64 + 0.5f64) * 0.001f64,
        floor(p.y * 1000.0f64 + 0.5f64) * 0.001f64,
    );
}

/// Resolve editor settings and any catalog links before borrowing the
/// affected vertices for an edit. Previews use the same operation on a copy.
pub(crate) struct CadDrag {
    drag: ShapeDrag,
    movement: ItemTransform,
    rotation: RotationSnap,
    grid: Option<f64>,
}

impl CadDrag {
    pub(crate) fn new(
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
        row: PlanRef<'_>,
        drag: ShapeDrag,
    ) -> Self {
        let grid = (!drag.ctrl && prefs.option(c"gridSnaps", true)).then(|| {
            let default = if plan_units(drawing) >= MM {
                10. / 25.4
            } else {
                1.
            };
            clamp(prefs.number(c"grid", default), 0.001, 12000.)
        });
        Self {
            drag,
            movement: ItemTransform::resolve(library, drawing, row),
            rotation: RotationSnap::new(prefs, drag.ctrl, drag.shift),
            grid,
        }
    }

    pub(crate) fn apply(self, mut row: PlanEdit<'_>) -> bool {
        let ShapeDrag {
            handle,
            start,
            dest: end,
            ..
        } = self.drag;
        let shape = row.view();
        let points = shape.field(c"pts");
        let count = points.count();
        if count <= 0 || !(end.x + end.y).is_finite() {
            return false;
        }
        let a = points.at(0).xy();
        if handle == 0 || handle == GRIP_MOVE {
            self.movement.apply(
                row,
                Transform {
                    delta: sub(end, start),
                    ..Default::default()
                },
            );
            return true;
        }
        if shape.is(c"kind", c"circle") && handle == GRIP_EDGE {
            row.set_number(c"r", clamp(round(1000. * dist(a, end)) * 0.001, 0.5, 1e6));
            return true;
        }
        if shape.is(c"kind", c"ellipse") {
            let angle = shape.num(c"rot");
            if handle == GRIP_ROTATE {
                let delta = self.rotation.delta(a, start, end);
                row.set_number(c"rot", remainder(angle + delta, std::f64::consts::TAU));
                return true;
            }
            let (key, offset) = if handle == GRIP_EDGE {
                (c"rx", 0.)
            } else if handle == GRIP_EDGE + 1 {
                (c"ry", std::f64::consts::FRAC_PI_2)
            } else {
                return false;
            };
            let direction = rotate(v(1., 0.), angle + offset);
            let size = round(fabs(dot(direction, sub(end, a))) * 1000.) * 0.001;
            row.set_number(key, clamp(size, 0.5, 1e6));
            return true;
        }

        let Some((index, midpoint)) = vertex_handle(handle, count) else {
            return false;
        };
        let point = |index| points.at(index).xy();
        let next = (index + 1) % count;
        let prev = if index == 0 { count - 1 } else { index - 1 };
        let p = point(index);
        let closed = shape.flag(c"closed");
        let dest = cad_round(end);
        if midpoint {
            if !shape.is(c"kind", c"polyline") || (next == 0 && !closed) {
                return false;
            }
            let b = point(next);
            if dist(p, b) < 1e-7 {
                return false;
            }
            let normal = perp(unit(sub(b, p)));
            let mut offset = dot(sub(end, start), normal);
            if let Some(grid) = self.grid {
                offset = round(offset / grid) * grid;
            }
            let delta = mul(normal, offset);
            let q = cad_round(add(p, delta));
            let r = cad_round(add(b, delta));
            if count > 2
                && (((index != 0 || closed) && dist(q, point(prev)) < 0.05)
                    || ((next + 1 < count || closed) && dist(r, point((next + 1) % count)) < 0.05))
            {
                return false;
            }
            let mut points = row.field(c"pts");
            points.at(index).set_xy(q);
            points.at(next).set_xy(r);
        } else if count == 4 && shape.flag(c"box") && closed {
            // A box retains its local axes, including after rotation.
            let opposite = point((index + 2) % 4);
            let d = sub(dest, opposite);
            let ux = unit(sub(point(next), opposite));
            let uy = perp(ux);
            if fabs(dot(d, ux)) < 0.05 || fabs(dot(d, uy)) < 0.05 {
                return false;
            }
            let mut points = row.field(c"pts");
            points.at(index).set_xy(dest);
            points
                .at(next)
                .set_xy(cad_round(add(opposite, mul(ux, dot(ux, d)))));
            points
                .at(prev)
                .set_xy(cad_round(add(opposite, mul(uy, dot(uy, d)))));
        } else {
            if count > 1
                && (((index != 0 || closed) && dist(dest, point(prev)) < 0.05)
                    || ((next != 0 || closed) && dist(dest, point(next)) < 0.05))
            {
                return false;
            }
            if shape.is(c"kind", c"arc") {
                if count != 3 {
                    return false;
                }
                let [a, b, c] = [0, 1, 2].map(|i| if index == i { dest } else { point(i) });
                if arc_through(a, b, c).is_none() {
                    return false;
                }
            }
            row.field(c"pts").at(index).set_xy(dest);
            row.unset(c"rect");
        }
        true
    }
}

/// # Safety
/// Supply a writable CAD item or detached copy. The active catalog and
/// drawing remain readable during preparation. No references are retained.
#[no_mangle]
pub unsafe extern "C" fn cad_drag_shape(o: *mut Json, handle: i32, start: V, end: V) -> bool {
    if o.is_null() || !editor_available() {
        return false;
    }
    let drag = ShapeDrag {
        handle,
        start,
        ..ShapeDrag::active(end)
    };
    let edit = unsafe {
        CadDrag::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(o),
            drag,
        )
    };
    edit.apply(unsafe { PlanEdit::from_raw(o) })
}

#[test]
fn rejected_cad_changes_leave_original_points_and_flags_intact() {
    let mut row = json::Owned::from_bytes(
        br#"{"kind":"arc","pts":[{"x":0,"y":0},{"x":5,"y":10},{"x":10,"y":0}],"rect":true}"#,
    )
    .unwrap();
    for handle in [i32::MIN, -1, 99, 102, 103, 106, i32::MAX] {
        let drag = ShapeDrag {
            handle,
            start: v(5., 10.),
            dest: v(5., 0.),
            ctrl: false,
            shift: false,
            zoom: 1.,
        };
        let op = CadDrag::new(
            PlanRef::empty(),
            PlanRef::empty(),
            PlanRef::empty(),
            row.view(),
            drag,
        );
        assert!(!op.apply(row.edit()));
        assert_eq!(row.view().field(c"pts").at(1).xy().y, 10.);
        assert!(row.view().flag(c"rect"));
    }
}

/// Build each shape independently of the destination. Both preview and
/// commit use these fields, in the order written to existing plan files.
struct CadStyle<'a>(PlanRef<'a>);

impl<'a> CadStyle<'a> {
    fn read(drawing: PlanRef<'a>) -> Self {
        Self(drawing.settings().field(c"cadDefaults"))
    }
    fn apply(&self, mut shape: PlanEdit<'_>) {
        let closed = shape.view().flag(c"closed")
            || matches!(
                shape.view().text(c"kind").to_bytes(),
                b"ellipse" | b"circle"
            );
        let arrows = !closed && !shape.view().is(c"kind", c"point");
        for key in [c"color", c"weight", c"layer", c"dash"] {
            shape.copy_field(self.0, key);
        }
        if closed && !self.0.text(c"fill").is_empty() {
            shape.copy_field(self.0, c"fill");
        }
        if arrows {
            for key in [c"arrowStart", c"arrowEnd"] {
                if !self.0.is(key, c"none") {
                    shape.copy_field(self.0, key);
                }
            }
        }
    }
    fn shape(&self, kind: &std::ffi::CStr, points: json::Owned, closed: bool) -> json::Owned {
        let mut result = json::Owned::empty_object();
        let mut shape = result.edit();
        shape.set_text(c"kind", kind);
        shape.replace(c"pts", points);
        if closed {
            shape.set_flag(c"closed", true);
        }
        self.apply(shape);
        result
    }
    fn bounded(&self, cmd: i32, a: V, b: V) -> Option<json::Owned> {
        let x = fabs(a.x - b.x);
        let y = fabs(a.y - b.y);
        let circle = matches!(cmd, CIRCLE_TOOL | CAD_CIRCLE_RAD);
        let ellipse = matches!(cmd, CAD_ELLIPSE | CAD_OVAL);
        let radius = dist(a, b) * if cmd == CAD_CIRCLE_RAD { 1. } else { 0.5 };
        if if circle {
            radius < 0.25
        } else {
            x < 1. || y < 1.
        } {
            return None;
        }
        let mut result = json::Owned::empty_object();
        let mut shape = result.edit();
        if circle || ellipse {
            let center = if cmd == CAD_CIRCLE_RAD {
                a
            } else {
                mul(add(a, b), 0.5)
            };
            shape.replace(c"pts", owned_ring([cad_round(center)]));
            if circle {
                shape.set_text(c"kind", c"circle");
                shape.set_number(c"r", round(radius * 1000.) * 0.001);
            } else {
                shape.set_text(c"kind", c"ellipse");
                shape.set_number(c"rx", x * 0.5);
                shape.set_number(c"ry", y * 0.5);
                if cmd == CAD_OVAL {
                    shape.set_flag(c"oval", true);
                }
            }
        } else {
            let (x0, x1) = (fmin(a.x, b.x), fmax(a.x, b.x));
            let (y0, y1) = (fmin(a.y, b.y), fmax(a.y, b.y));
            let corners = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
            shape.replace(c"pts", owned_ring(corners.map(cad_round)));
            shape.set_text(c"kind", c"polyline");
            shape.set_flag(c"closed", true);
            shape.set_flag(if cmd == CAD_BOX { c"box" } else { c"rect" }, true);
        }
        self.apply(shape);
        Some(result)
    }
    fn line(&self, cmd: i32, a: V, b: V) -> Option<json::Owned> {
        let [a, b] = [a, b].map(cad_round);
        if dist(a, b) <= 0.05 {
            return None;
        }
        let mut result = json::Owned::empty_object();
        let mut shape = result.edit();
        shape.replace(c"pts", owned_ring([a, b]));
        shape.set_text(c"kind", c"line");
        if cmd == CAD_GUIDE {
            shape.set_text(c"layer", c"cad-construction");
            shape.set_flag(c"construction", true);
            if self.0.flag(c"constructionInfinite") {
                shape.set_flag(c"infinite", true);
            }
            shape.set_text(c"dash", c"dashed");
        } else {
            self.apply(shape.reborrow());
            if cmd == CAD_ARROW {
                shape.set_text(c"arrowEnd", c"arrow");
            }
        }
        Some(result)
    }
    fn chain(
        &self,
        variant: i32,
        points: impl IntoIterator<Item = V>,
        mut closed: bool,
    ) -> Option<json::Owned> {
        let mut clean = Vec::new();
        for p in points.into_iter().map(cad_round) {
            if clean.last().is_none_or(|&last| dist(p, last) > 0.05) {
                clean.push(p);
            }
        }
        if clean.len() < 2 {
            return None;
        }
        if clean.len() > 3 && dist(clean[0], clean[clean.len() - 1]) < 0.5 {
            clean.pop();
            closed = true;
        }
        let count = clean.len();
        let mut result = json::Owned::empty_object();
        let mut shape = result.edit();
        shape.replace(c"pts", owned_ring(clean));
        if closed && count >= 3 {
            shape.set_flag(c"closed", true);
        }
        let kind = match variant {
            CAD_SPLINE if count < 3 => c"line",
            CAD_SPLINE => c"spline",
            _ => c"polyline",
        };
        shape.set_text(c"kind", kind);
        self.apply(shape);
        Some(result)
    }
}

fn insert_shape<'a>(
    drawing: &'a mut PlanEdit<'_>,
    level: &std::ffi::CStr,
    shape: json::Owned,
) -> PlanEdit<'a> {
    let mut row = drawing.append_entity(c"cadShapes", Some(level));
    row.merge(shape);
    row
}

/// # Safety
/// Lend the drawing exclusively, and supply live terminated strings and
/// a readable point list. Any of these may be stored in the drawing.
/// The returned row belongs to it.
#[no_mangle]
pub unsafe extern "C" fn cad_create(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    pts: *mut Json,
    closed: bool,
) -> *mut Json {
    use std::ffi::CStr;
    if p.is_null() || level.is_null() || kind.is_null() {
        return null_mut();
    }
    let points = unsafe { PlanRef::from_raw(pts) };
    if points.count() == 0 {
        return null_mut();
    }
    let Some(points) = points.duplicate() else {
        return null_mut();
    };
    let level = unsafe { CStr::from_ptr(level) }.to_owned();
    let style = CadStyle::read(unsafe { PlanRef::from_raw(p) });
    let draft = style.shape(unsafe { CStr::from_ptr(kind) }, points, closed);
    insert_shape(&mut unsafe { PlanEdit::from_raw(p) }, &level, draft).as_mut_ptr()
}

/// # Safety
/// Append to the current drawing on its owning thread, with no active
/// borrows. The shape must already contain everything needed to insert it.
unsafe fn add_draft(draft: Option<json::Owned>) -> *mut Json {
    let Some(shape) = draft else {
        return null_mut();
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing
        .view()
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    insert_shape(&mut drawing, &level, shape).as_mut_ptr()
}

/// # Safety
/// The active drawing must be available for exclusive editing.
/// The result is a borrowed row, invalidated by edits to the drawing.
#[no_mangle]
pub unsafe extern "C" fn cad_box(cmd: i32, a: V, b: V) -> *mut Json {
    let style = CadStyle::read(unsafe { PlanRef::from_raw(plan()) });
    let draft = style.bounded(cmd, a, b);
    unsafe { add_draft(draft) }
}

unsafe fn add_cad_line(a: V, b: V, cmd: i32) -> bool {
    let style = CadStyle::read(unsafe { PlanRef::from_raw(plan()) });
    let draft = style.line(cmd, a, b);
    !unsafe { add_draft(draft) }.is_null()
}
unsafe fn add_cad_arc(points: [V; 3]) -> bool {
    let style = CadStyle::read(unsafe { PlanRef::from_raw(plan()) });
    let draft = style.shape(c"arc", owned_ring(points), false);
    !unsafe { add_draft(Some(draft)) }.is_null()
}

unsafe fn chain_draft(pts: *mut Json, closed: bool) -> Option<json::Owned> {
    let style = CadStyle::read(unsafe { PlanRef::from_raw(plan()) });
    let track = unsafe { PlanRef::from_raw(pts) };
    style.chain(
        app().variant.get(),
        track.children().map(PlanRef::xy),
        closed,
    )
}

unsafe extern "C" fn finish_poly(pts: *mut Json) {
    // The editor lends the sketch until this callback returns. Copy only
    // its coordinates before any change can trigger another editor command.
    let draft = unsafe { chain_draft(pts, false) };
    if !unsafe { add_draft(draft) }.is_null() {
        unsafe { changed(true) };
    }
}

const TEMPORARY_POINTS: i32 = 4096;
fn remember_cad_point(mut points: PlanEdit<'_>, level: &std::ffi::CStr, q: V) {
    let count = points.view().count();
    if count >= TEMPORARY_POINTS {
        points.retain_indices(count - TEMPORARY_POINTS + 1..count);
    }
    let mut item = owned_point(cad_round(q));
    item.edit().set_text(c"levelId", level);
    points.append_owned(item);
}

/// # Safety
/// The editor owns the drawing and a separate, writable temporary point
/// list. Finish editing the list before dispatching window messages.
#[no_mangle]
pub unsafe extern "C" fn cad_add_point(q: V) {
    if app().cad_points.get().is_null() {
        app().cad_points.set(json::Owned::empty_array().into_raw());
    }
    let level = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .at(app().level.get())
        .id();
    remember_cad_point(
        unsafe { PlanEdit::from_raw(app().cad_points.get()) },
        level,
        q,
    );
    unsafe {
        update_ui();
        redraw();
    }
}

#[test]
fn shape_styles_follow_geometry_and_remain_independent_of_the_plan() {
    let mut drawing=json::Owned::from_bytes(br##"{"settings":{"cadDefaults":{"color":"#cd0090","arrowStart":"none","arrowEnd":"circle","constructionInfinite":true,"fill":"#0077aa"}}}"##).unwrap();
    let style = CadStyle::read(drawing.view());
    let a = v(-21., -13.);
    let b = v(5., 13.);
    let line = style.line(CAD_ARROW, a, b).unwrap();
    assert!(
        line.view().is(c"arrowEnd", c"arrow")
            && !line.view().has(c"arrowStart")
            && !line.view().has(c"fill")
    );
    let guide = style.line(CAD_GUIDE, b, a).unwrap();
    assert!(guide.view().flag(c"infinite") && !guide.view().has(c"color"));
    assert!(style.line(LINE_TOOL, a, a).is_none());
    assert!(style.bounded(CAD_BOX, a, a).is_none());
    let oval = style.bounded(CAD_OVAL, b, a).unwrap();
    assert!(
        oval.view().flag(c"oval")
            && oval.view().is(c"fill", c"#0077aa")
            && !oval.view().has(c"arrowEnd")
    );
    let chain = style.chain(CAD_SPLINE, [a, a, b], false).unwrap();
    assert!(chain.view().is(c"kind", c"line") && chain.view().field(c"pts").count() == 2);
    let closed = style
        .chain(CAD_SPLINE, [a, b, v(3., 4.), add(a, v(0.03, 0.))], false)
        .unwrap();
    assert!(
        closed.view().is(c"kind", c"spline")
            && closed.view().flag(c"closed")
            && !closed.view().has(c"arrowEnd")
    );
    assert_eq!(closed.view().field(c"pts").count(), 3);
    drawing.edit().unset(c"settings");
    assert!(closed.view().is(c"color", c"#cd0090"));
}

#[test]
fn temporary_cad_points_keep_only_the_latest_entries_on_their_own_floor() {
    let mut points = owned_ring((0..TEMPORARY_POINTS + 3).map(|i| v(i as f64, 0.)));
    remember_cad_point(points.edit(), c"upper", v(-4.1236, 2.));
    remember_cad_point(points.edit(), c"ground", v(65.9999, 2.));
    assert_eq!(points.view().count(), TEMPORARY_POINTS);
    assert_eq!(points.view().at(0).xy().x, 5.);
    assert!(dist(last_cad_point(points.view(), c"upper"), v(-4.124, 2.)) < 1e-9);
    assert_eq!(last_cad_point(points.view(), c"ground").x, 66.);
    assert_eq!(last_cad_point(points.view(), c"missing").x, 0.);
}

/// The reference point is local to the current floor. The temporary point
/// list is independent of undo history, so watch it as well as the drawing.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CadOrigin {
    drawing: DrawingMark,
    points: *mut Json,
    stamp: u64,
}

impl CadOrigin {
    /// # Safety
    /// Read the active temporary points on the editor thread.
    unsafe fn capture() -> Option<Self> {
        let drawing = DrawingMark::capture()?;
        let points = app().cad_points.get();
        let stamp = unsafe { PlanRef::from_raw(points) }.stamp(0);
        Some(Self {
            drawing,
            points,
            stamp,
        })
    }
}

fn last_cad_point(points: PlanRef<'_>, level: &std::ffi::CStr) -> V {
    (0..points.count())
        .rev()
        .map(|i| points.at(i))
        .find(|row| row.is(c"levelId", level))
        .map_or_else(V::default, PlanRef::xy)
}

#[derive(Clone, Copy)]
struct ArcInput {
    points: [V; 3],
    degrees: f64,
}

impl ArcInput {
    fn read(values: PlanRef<'_>) -> Option<Self> {
        use std::f64::consts::{PI, TAU};
        let center = v(values.num(c"cx"), values.num(c"cy"));
        let radius = values.num(c"r");
        let from = values.num(c"from");
        let mut sweep = fmod(values.num(c"to") - from, TAU);
        if sweep < 0. {
            sweep += TAU;
        }
        if !sweep.is_finite() || !radius.is_finite() || sweep < 1e-6 * PI / 180. || radius < 0.1 {
            return None;
        }
        let delta = fmin(sweep, 359.9 * PI / 180.);
        let points = std::array::from_fn(|i| {
            cad_round(add(
                center,
                rotate(v(radius, 0.), -from - i as f64 * delta * 0.5),
            ))
        });
        if points.iter().any(|v| !(v.x + v.y).is_finite()) {
            return None;
        }
        arc_through(points[0], points[1], points[2])?;
        Some(Self {
            points,
            degrees: fmin(359.9, sweep * 180. / PI),
        })
    }
}

struct ArcForm {
    initial: json::Owned,
    result: std::cell::Cell<Option<ArcInput>>,
}

extern "C" fn typed_arc_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(state) = InspectorContext::<ArcForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(draft) = ui.draft(state.initial.view()) else {
        return;
    };
    let arc = ArcInput::read(draft.view());
    state.result.set(arc);
    if let Some(arc) = arc {
        ui.validation(None);
        let text = std::ffi::CString::new(format!(
            "{} degrees",
            six_digits(arc.degrees).to_string_lossy()
        ))
        .unwrap_or_default();
        ui.readout(c"_sweep", &text);
    } else {
        ui.validation(Some(wide_str!(
            "Enter a positive radius and different start and end angles."
        )));
        ui.readout(c"_sweep", c"No arc");
    }
}

/// # Safety
/// Open on the editor thread. The modal call borrows only the private
/// draft, the field list and a registered context with no document links.
unsafe fn input_arc(base: V) -> Option<ArcInput> {
    let mut draft = json::Owned::empty_object();
    {
        let mut data = draft.edit();
        data.set_number(c"cx", base.x);
        data.set_number(c"cy", base.y);
        data.set_number(c"r", 36.);
        data.set_number(c"to", std::f64::consts::FRAC_PI_2);
    }
    let state = std::rc::Rc::new(ArcForm {
        initial: draft.view().duplicate()?,
        result: std::cell::Cell::new(None),
    });
    let context = InspectorContext::register(state.clone())?;
    let page = wide_str!("Arc");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"cx", wide_str!("Center X"), DISTANCE)
        .range(0., -1e7, 1e7);
    fields
        .add(page, c"cy", wide_str!("Center Y"), DISTANCE)
        .range(0., -1e7, 1e7);
    fields
        .add(page, c"r", wide_str!("Radius"), POSITIVE)
        .range(36., 0.1, 1e7);
    fields.add(page, c"from", wide_str!("Start angle (degrees)"), DEGREES);
    fields
        .add(page, c"to", wide_str!("End angle (degrees)"), DEGREES)
        .initial(std::f64::consts::FRAC_PI_2);
    fields
        .add(
            page,
            c"_sweep",
            wide_str!("Counterclockwise sweep"),
            READ_FIELD,
        )
        .options(c"");
    let options = Inspector {
        context: context.token(),
        on_edit: Some(typed_arc_changed),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("New CAD Arc"), &mut draft, options) } {
        return None;
    }
    state.result.get()
}

/// # Safety
/// Edit the active drawing and the editor-owned CAD point list only
/// after confirming neither changed while the inspector was open.
unsafe fn typed_cad(cmd: i32) {
    let Some(origin) = (unsafe { CadOrigin::capture() }) else {
        return;
    };
    let base = unsafe {
        last_cad_point(
            PlanRef::from_raw(origin.points),
            PlanRef::from_raw(plan())
                .field(c"levels")
                .at(app().level.get())
                .id(),
        )
    };
    if matches!(cmd, CAD_INPUT_POINT | CAD_INPUT_LINE) {
        let next = if cmd == CAD_INPUT_POINT {
            base
        } else {
            add(base, v(120., 0.))
        };
        let Some((start, point)) = (unsafe { input_location(cmd, base, next) }) else {
            return;
        };
        if unsafe { CadOrigin::capture() } != Some(origin) {
            return;
        }
        if cmd == CAD_INPUT_POINT {
            unsafe { cad_add_point(point) };
        } else if unsafe { add_cad_line(start, point, LINE_TOOL) } {
            unsafe {
                cad_add_point(point);
                changed(true);
            }
        } else {
            unsafe { notice(wide_ptr!("Enter a line with distinct endpoints.")) };
        }
        return;
    }
    let Some(arc) = (unsafe { input_arc(base) }) else {
        return;
    };
    if unsafe { CadOrigin::capture() } != Some(origin) {
        return;
    }
    if unsafe { add_cad_arc(arc.points) } {
        unsafe {
            cad_add_point(arc.points[2]);
            changed(true);
        }
    }
}

#[test]
fn typed_arc_has_three_owned_points_and_rejects_degenerate_input() {
    let mut draft =
        json::Owned::from_bytes(br#"{"cx":50,"cy":120,"r":10,"from":-1.5707963267948966,"to":0}"#)
            .unwrap();
    let arc = ArcInput::read(draft.view()).unwrap();
    assert_eq!(arc.degrees, 90.);
    assert_eq!((arc.points[2].x, arc.points[2].y), (60., 120.));
    draft.edit().set_number(c"from", 0.);
    assert!(ArcInput::read(draft.view()).is_none());
    draft.edit().set_number(c"to", 1.0);
    draft.edit().set_number(c"r", 0.099);
    assert!(ArcInput::read(draft.view()).is_none());
}

const STROKE_STYLES: &std::ffi::CStr =
    c"solid=Solid|dashed=Dashed|dotted=Dotted|center=Centerline|hidden=Hidden";
const ARROW_STYLES: &std::ffi::CStr =
    c"none=None|arrow=Filled arrow|open=Open arrow|dot=Dot|tick=Tick";
pub(crate) fn cad_layers(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    current: &std::ffi::CStr,
) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    for entry in library.field(c"layers").children() {
        if entry.is(c"group", c"Annotation")
            || entry.id().to_bytes().starts_with(b"cad")
            || entry.id() == current
        {
            rows.edit()
                .append_owned(named_choice(entry.id(), entry.text(c"name")));
        }
    }
    for entry in drawing.field(c"userLayers").children() {
        let id = bounded_label(&[c"user:", entry.id()], 511);
        rows.edit()
            .append_owned(named_choice(&id, entry.text(c"name")));
    }
    if !current.is_empty() && rows.view().find_id(current).is_null() {
        rows.edit().append_owned(named_choice(current, current));
    }
    rows
}

/// # Safety
/// The active plan and library must be readable. A non-null current
/// identifier is terminated. Ownership of the list goes to the caller.
#[no_mangle]
pub unsafe extern "C" fn cad_layer_choices(current: *mut i8) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let name = if current.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(current) }
    };
    unsafe {
        cad_layers(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            name,
        )
    }
    .into_raw()
}

struct CadDefault {
    page: &'static [u16],
    path: &'static std::ffi::CStr,
    label: &'static [u16],
    kind: i32,
    values: [f64; 3],
    options: Option<&'static std::ffi::CStr>,
}

fn cad_defaults() -> [CadDefault; 12] {
    let page: &[u16] = wide_str!("CAD");
    let arrows: &[u16] = wide_str!("CAD arrows");
    let editing: &[u16] = wide_str!("CAD editing");
    let field = |page, path, label: &'static [u16], kind, values, options| CadDefault {
        page,
        path,
        label,
        kind,
        values,
        options,
    };
    [
        field(
            page,
            c"cadDefaults.layer",
            wide_str!("Layer"),
            CHOICE,
            [0.; 3],
            Some(c"cad"),
        ),
        field(
            page,
            c"cadDefaults.color",
            wide_str!("Line color"),
            HEX_COLOR,
            [0.; 3],
            Some(c"#2b2a26"),
        ),
        field(
            page,
            c"cadDefaults.weight",
            wide_str!("Line weight"),
            REAL_VALUE,
            [1., 0.25, 24.],
            None,
        ),
        field(
            page,
            c"cadDefaults.dash",
            wide_str!("Line style"),
            CHOICE,
            [0.; 3],
            Some(STROKE_STYLES),
        ),
        field(
            page,
            c"cadDefaults.fill",
            wide_str!("Fill color (blank for none)"),
            HEX_COLOR,
            [0.; 3],
            None,
        ),
        field(
            page,
            c"cadDefaults.constructionInfinite",
            wide_str!("Infinite construction lines"),
            CHECK_BOX,
            [0.; 3],
            None,
        ),
        field(
            arrows,
            c"cadDefaults.arrowStart",
            wide_str!("Start arrowhead"),
            CHOICE,
            [0.; 3],
            Some(ARROW_STYLES),
        ),
        field(
            arrows,
            c"cadDefaults.arrowEnd",
            wide_str!("End arrowhead"),
            CHOICE,
            [0.; 3],
            Some(ARROW_STYLES),
        ),
        field(
            arrows,
            c"cadDefaults.arrowSize",
            wide_str!("Arrow size"),
            POSITIVE,
            [9., 1., 96.],
            None,
        ),
        field(
            editing,
            c"cadDefaults.filletRadius",
            wide_str!("Fillet radius"),
            DISTANCE,
            [12., 0., 12000.],
            None,
        ),
        field(
            editing,
            c"cadDefaults.chamfer",
            wide_str!("Chamfer distance"),
            DISTANCE,
            [6., 0., 12000.],
            None,
        ),
        field(
            editing,
            c"cadDefaults.offset",
            wide_str!("Offset distance"),
            POSITIVE,
            [12., 0.1, 12000.],
            None,
        ),
    ]
}

pub(crate) fn append_cad_defaults(fields: &mut InspectorFields, layers: json::Owned) {
    let layers = InspectorChoices::new(layers);
    for entry in cad_defaults() {
        let [initial, min, max] = entry.values;
        let field = fields
            .add(entry.page, entry.path, entry.label, entry.kind)
            .range(initial, min, max);
        if let Some(options) = entry.options {
            field.options(options);
        }
        if entry.path == c"cadDefaults.layer" {
            field.shared_items(&layers);
        }
    }
}

/// # Safety
/// Provide space for twelve settings and keep the layer list readable
/// while the caller uses the returned field descriptors.
#[no_mangle]
pub unsafe extern "C" fn cad_default_fields(out: *mut Setting, layers: *mut Json) -> i32 {
    if out.is_null() {
        return 0;
    }
    let fields = cad_defaults().map(|entry| {
        let [initial, min, max] = entry.values;
        Setting {
            page: entry.page.as_ptr().cast_mut(),
            path: entry.path.as_ptr().cast_mut(),
            label: entry.label.as_ptr().cast_mut(),
            type_: entry.kind,
            initial,
            min,
            max,
            options: entry
                .options
                .map_or(null_mut(), |text| text.as_ptr().cast_mut()),
            items: if entry.path == c"cadDefaults.layer" {
                layers
            } else {
                null_mut()
            },
        }
    });
    // One transfer to the caller's twelve slots. The strings are static.
    unsafe { out.copy_from_nonoverlapping(fields.as_ptr(), fields.len()) };
    fields.len() as i32
}

fn cad_heading(d: V) -> f64 {
    let a: f64 = atan2(-d.y, d.x);
    return if a < 0.0f64 {
        (a + 2.0f64 * 3.141592653589793f64)
    } else {
        a
    };
}

unsafe fn cad_dialog(o: *mut Json) {
    let draft: *mut Json = copy(o);
    let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
    let count0: i32 = count(pts);
    let mut n: i32 = 0;
    let line: bool = (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
        && count0 == 2;
    let circle: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    );
    let ellipse: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    );
    let arc: bool = is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
    let poly: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let box_: bool = (poly as i32) != 0
        && count0 == 4
        && (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
        && ((flag(o, c"box".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"rect".as_ptr().cast_mut()) as i32) != 0);
    let guide: bool = flag(o, c"construction".as_ptr().cast_mut());
    let current: *mut i8 = object_layer(plan(), o, default_layer(o));
    let layers: *mut Json = cad_layer_choices(current);
    let a: V = xy(at(pts, 0));
    let mut b: V = xy(at(pts, 1));
    let ab: V = sub(b, a);
    let ad: V = sub(xy(at(pts, 3)), a);
    let center: V = if (box_ as i32) != 0 {
        mul(add(a, xy(at(pts, 2))), 0.5f64)
    } else {
        a
    };
    let shape = PlanRef::from_raw(o);
    let len = shape_length(shape);
    let area = shape_area(shape);
    let heading: f64 = cad_heading(ab);
    let h: f64 = length(ad);
    let w: f64 = length(ab);
    let mut size: [i8; 64] = [0; 64];
    let mut surface: [i8; 96] = [0; 96];
    let mut radius: [i8; 64] = [0; 64];
    let mut angle: [i8; 64] = [0; 64];
    let mut vertices: [i8; 32] = [0; 32];
    let mut f: [Setting; 30] = [Setting::default(); 30];
    if line {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: len,
            min: 0.1f64,
            max: 2000000.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: heading,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.x".as_ptr().cast_mut(),
            label: wide_ptr!("Start X"),
            type_: DISTANCE,
            initial: a.x,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.y".as_ptr().cast_mut(),
            label: wide_ptr!("Start Y"),
            type_: DISTANCE,
            initial: a.y,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"last.x".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            initial: b.x,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"last.y".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            initial: b.y,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"construction".as_ptr().cast_mut(),
            label: wide_ptr!("Construction line"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"infinite".as_ptr().cast_mut(),
            label: wide_ptr!("Infinite length"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    } else if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 || count0 == 1 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.x".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 {
                wide_ptr!("Center X")
            } else {
                wide_ptr!("X")
            },
            type_: DISTANCE,
            initial: center.x,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.y".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 {
                wide_ptr!("Center Y")
            } else {
                wide_ptr!("Y")
            },
            type_: DISTANCE,
            initial: center.y,
            ..Default::default()
        };
        if circle {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"r".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: POSITIVE,
                initial: 12.0f64,
                min: 0.1f64,
                max: 1000000.0f64,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_diameter".as_ptr().cast_mut(),
                label: wide_ptr!("Diameter"),
                type_: POSITIVE,
                initial: 2.0f64 * num(o, c"r".as_ptr().cast_mut()),
                min: 0.2f64,
                max: 2000000.0f64,
                ..Default::default()
            };
        }
        if (ellipse as i32) != 0 || (box_ as i32) != 0 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_width".as_ptr().cast_mut(),
                label: wide_ptr!("Width"),
                type_: POSITIVE,
                initial: if (ellipse as i32) != 0 {
                    (2.0f64 * num(o, c"rx".as_ptr().cast_mut()))
                } else {
                    w
                },
                min: 0.2f64,
                max: 2000000.0f64,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_height".as_ptr().cast_mut(),
                label: wide_ptr!("Height"),
                type_: POSITIVE,
                initial: if (ellipse as i32) != 0 {
                    (2.0f64 * num(o, c"ry".as_ptr().cast_mut()))
                } else {
                    h
                },
                min: 0.2f64,
                max: 2000000.0f64,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_angle".as_ptr().cast_mut(),
                label: wide_ptr!("Angle (degrees)"),
                type_: DEGREES,
                initial: if (ellipse as i32) != 0 {
                    (-num(o, c"rot".as_ptr().cast_mut()))
                } else {
                    heading
                },
                ..Default::default()
            };
            if ellipse {
                f[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: wide_ptr!("Geometry"),
                    path: c"oval".as_ptr().cast_mut(),
                    label: wide_ptr!("Straight sides and round ends"),
                    type_: CHECK_BOX,
                    ..Default::default()
                };
            }
        }
    } else if (arc as i32) != 0 && count0 == 3 {
        let mut c: V = V::default();
        let mut sweep: f64 = 0.0;
        if arc_geometry(a, b, xy(at(pts, 2)), &raw mut c, &raw mut sweep) {
            plan_length(&raw mut radius as *mut i8, dist(c, a), plan());
            snprintf(
                &raw mut angle as *mut i8,
                size_of::<[i8; 64]>(),
                c"%.2f degrees".as_ptr().cast_mut(),
                (fabs(sweep) * 180.0f64) / 3.141592653589793f64,
            );
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_radius".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut radius as *mut i8,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_sweep".as_ptr().cast_mut(),
                label: wide_ptr!("Sweep"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut angle as *mut i8,
                ..Default::default()
            };
        }
    }
    if poly {
        snprintf(
            &raw mut vertices as *mut i8,
            size_of::<[i8; 32]>(),
            c"%d".as_ptr().cast_mut(),
            count0,
        );
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Vertices"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut vertices as *mut i8,
            ..Default::default()
        };
        if count0 >= 3 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Geometry"),
                path: c"closed".as_ptr().cast_mut(),
                label: wide_ptr!("Closed shape"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
    }
    if !line && len > 0.05f64 {
        plan_length(&raw mut size as *mut i8, len, plan());
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_len".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 {
                wide_ptr!("Circumference")
            } else {
                (if (arc as i32) != 0 {
                    wide_ptr!("Arc length")
                } else {
                    (if area > 0.0f64 {
                        wide_ptr!("Perimeter")
                    } else {
                        wide_ptr!("Length")
                    })
                })
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut size as *mut i8,
            ..Default::default()
        };
    }
    if area > 0.0f64 {
        snprintf(
            &raw mut surface as *mut i8,
            size_of::<[i8; 96]>(),
            c"%.3f sq ft (%.3f sq m)".as_ptr().cast_mut(),
            area / 144.0f64,
            area * 0.0254f64 * 0.0254f64,
        );
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut surface as *mut i8,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"color".as_ptr().cast_mut(),
        label: wide_ptr!("Line color"),
        type_: HEX_COLOR,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: if (guide as i32) != 0 {
            c"#6f8fb3".as_ptr().cast_mut()
        } else {
            c"#2b2a26".as_ptr().cast_mut()
        },
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"weight".as_ptr().cast_mut(),
        label: wide_ptr!("Line weight"),
        type_: REAL_VALUE,
        initial: if (guide as i32) != 0 { 0.75f64 } else { 1.0f64 },
        min: 0.25f64,
        max: 24.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"dash".as_ptr().cast_mut(),
        label: wide_ptr!("Line style"),
        type_: CHOICE,
        initial: (if (guide as i32) != 0 { 1 } else { 0 }) as f64,
        min: 0.0f64,
        max: 0.0f64,
        options: STROKE_STYLES.as_ptr().cast_mut(),
        ..Default::default()
    };
    if (circle as i32) != 0 || (ellipse as i32) != 0 || (poly as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill color (blank for none)"),
            type_: HEX_COLOR,
            ..Default::default()
        };
    }
    if !circle && !ellipse && !is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"arrowStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ARROW_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"arrowEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ARROW_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..Default::default()
    };
    if !visiting_specs() {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"_displayLayer".as_ptr().cast_mut(),
            label: wide_ptr!("Layer"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: current,
            items: layers,
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("CAD Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let first: *mut Json = get(draft, c"first".as_ptr().cast_mut());
        let last: *mut Json = get(draft, c"last".as_ptr().cast_mut());
        let q: V = v(
            number(first, c"x".as_ptr().cast_mut(), center.x),
            number(first, c"y".as_ptr().cast_mut(), center.y),
        );
        if line {
            if !get(draft, c"_angle".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_length".as_ptr().cast_mut()).is_null()
            {
                b = cad_round(add(
                    q,
                    rotate(
                        v(number(draft, c"_length".as_ptr().cast_mut(), len), 0.0f64),
                        -number(draft, c"_angle".as_ptr().cast_mut(), heading),
                    ),
                ));
            }
            setxy(at(pts, 0), q);
            setxy(
                at(pts, 1),
                v(
                    number(last, c"x".as_ptr().cast_mut(), b.x),
                    number(last, c"y".as_ptr().cast_mut(), b.y),
                ),
            );
            if (flag(draft, c"construction".as_ptr().cast_mut()) as i32) != (guide as i32)
                && get(draft, c"_displayLayer".as_ptr().cast_mut()).is_null()
            {
                setstr(
                    draft,
                    c"layer".as_ptr().cast_mut(),
                    if (flag(draft, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                        c"cad-construction".as_ptr().cast_mut()
                    } else {
                        c"cad".as_ptr().cast_mut()
                    },
                );
            }
        } else if (box_ as i32) != 0
            && (!first.is_null()
                || !get(draft, c"_angle".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_width".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_height".as_ptr().cast_mut()).is_null())
        {
            let x: V = rotate(
                v(
                    number(draft, c"_width".as_ptr().cast_mut(), w) * 0.5f64,
                    0.0f64,
                ),
                -number(draft, c"_angle".as_ptr().cast_mut(), heading),
            );
            let y: V = mul(
                perp(unit(x)),
                (if cross(ab, ad) < 0.0f64 {
                    (-0.5f64)
                } else {
                    0.5f64
                }) * number(draft, c"_height".as_ptr().cast_mut(), h),
            );
            {
                let mut i: i32 = 0;
                while i < 4 {
                    setxy(
                        at(pts, i),
                        cad_round(add(
                            add(
                                q,
                                mul(x, (if i == 1 || i == 2 { 1 } else { (-1i32) }) as f64),
                            ),
                            mul(y, (if i > 1 { 1 } else { (-1i32) }) as f64),
                        )),
                    );
                    i += 1;
                }
            }
        } else if count0 == 1 {
            setxy(at(pts, 0), q);
            if (circle as i32) != 0 && !get(draft, c"_diameter".as_ptr().cast_mut()).is_null() {
                setnum(
                    draft,
                    c"r".as_ptr().cast_mut(),
                    num(draft, c"_diameter".as_ptr().cast_mut()) * 0.5f64,
                );
            }
            if ellipse {
                if !get(draft, c"_width".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"rx".as_ptr().cast_mut(),
                        num(draft, c"_width".as_ptr().cast_mut()) * 0.5f64,
                    );
                }
                if !get(draft, c"_height".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"ry".as_ptr().cast_mut(),
                        num(draft, c"_height".as_ptr().cast_mut()) * 0.5f64,
                    );
                }
                if !get(draft, c"_angle".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"rot".as_ptr().cast_mut(),
                        -num(draft, c"_angle".as_ptr().cast_mut()),
                    );
                }
            }
        }
        if ((line as i32) != 0 && shape_length(PlanRef::from_raw(draft)) < 0.06f64) {
            notice(wide_ptr!("The CAD line must have a measurable length."));
        } else {
            if !get(draft, c"_displayLayer".as_ptr().cast_mut()).is_null() {
                clear_layer(plan(), o);
                setstr(
                    draft,
                    c"layer".as_ptr().cast_mut(),
                    text(draft, c"_displayLayer".as_ptr().cast_mut()),
                );
            }
            let keys: [*mut i8; 8] = [
                c"first".as_ptr().cast_mut(),
                c"last".as_ptr().cast_mut(),
                c"_length".as_ptr().cast_mut(),
                c"_angle".as_ptr().cast_mut(),
                c"_width".as_ptr().cast_mut(),
                c"_height".as_ptr().cast_mut(),
                c"_diameter".as_ptr().cast_mut(),
                c"_displayLayer".as_ptr().cast_mut(),
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                    unset(draft, keys[i as usize]);
                    i += 1;
                }
            }
            merge_fields(o, draft);
            if (poly as i32) != 0 && !flag(o, c"closed".as_ptr().cast_mut()) {
                unset(o, c"rect".as_ptr().cast_mut());
                unset(o, c"box".as_ptr().cast_mut());
                unset(o, c"fill".as_ptr().cast_mut());
            }
            if (*text(o, c"fill".as_ptr().cast_mut())) == 0 {
                unset(o, c"fill".as_ptr().cast_mut());
            }
            if !flag(o, c"construction".as_ptr().cast_mut()) {
                unset(o, c"infinite".as_ptr().cast_mut());
            }
            if (is(o, c"dash".as_ptr().cast_mut(), c"solid".as_ptr().cast_mut()) as i32) != 0
                && !flag(o, c"construction".as_ptr().cast_mut())
            {
                unset(o, c"dash".as_ptr().cast_mut());
            }
            if is(
                o,
                c"arrowStart".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
                unset(o, c"arrowStart".as_ptr().cast_mut());
            }
            if is(
                o,
                c"arrowEnd".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
                unset(o, c"arrowEnd".as_ptr().cast_mut());
            }
            changed(true);
        }
    }
    drop(layers);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn cad_specification(o: *mut Json) -> bool {
    if (import_specification(o) as i32) != 0 || (cad_block_spec(o) as i32) != 0 {
        return true;
    }
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0) {
        return false;
    }
    cad_dialog(o);
    return true;
}

fn chain_tool(cmd: i32) -> bool {
    return cmd == LINE_TOOL || cmd == CAD_ARROW || cmd == CAD_GUIDE;
}

fn base_shape(cmd: i32) -> bool {
    return (chain_tool(cmd) as i32) != 0
        || cmd == CIRCLE_TOOL
        || cmd == RECT_TOOL
        || cmd == ARC_TOOL
        || cmd == CAD_BOX
        || cmd == CAD_OVAL
        || cmd == CAD_ELLIPSE
        || cmd == CAD_CIRCLE_RAD;
}

fn cad_prompt(
    cmd: i32,
    mode: i32,
    track: PlanRef<'_>,
    options: PlanRef<'_>,
    sketching: bool,
) -> &'static [u16] {
    if cmd == ARC_TOOL {
        let n: i32 = track.count();
        if mode == CAD_ARC_FREE {
            return if n == 2 && options.has(c"clicks") {
                wide_str!("Click a point on the arc")
            } else {
                wide_str!("Drag a curved path or click start, end, then a point on the arc")
            };
        }
        if mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT {
            return if n >= 2 {
                wide_str!("Sweep the arc and click its end")
            } else {
                (if n != 0 {
                    (if mode == CAD_ARC_ABOUT {
                        wide_str!("Drag from the start to the end of the arc or click the start")
                    } else {
                        wide_str!("Click the start of the arc")
                    })
                } else {
                    wide_str!("Click the center of the arc")
                })
            };
        }
        return if n >= 2 {
            (if mode == CAD_ARC_TANGENT {
                wide_str!("Click the end of the tangent arc")
            } else {
                wide_str!("Click a point on the arc")
            })
        } else {
            (if n != 0 {
                (if mode == CAD_ARC_TANGENT {
                    wide_str!("Click in the starting tangent direction")
                } else {
                    wide_str!("Click the end of the arc")
                })
            } else {
                wide_str!("Click the start of the arc")
            })
        };
    }
    if cmd == CAD_POINT {
        return wide_str!("Click to place temporary snap points");
    }
    if cmd == CAD_CIRCLE_RAD {
        return if !track.is_null() {
            wide_str!("Click on the circle or enter a radius and press Enter")
        } else {
            wide_str!("Click the center or drag out the radius")
        };
    }
    if cmd == CIRCLE_TOOL {
        return if !track.is_null() {
            wide_str!("Click the other end of the diameter")
        } else {
            wide_str!("Click or drag across the diameter")
        };
    }
    if cmd == CAD_BOX || cmd == CAD_ELLIPSE || cmd == CAD_OVAL {
        return if !track.is_null() {
            wide_str!("Click the opposite corner or press Esc to cancel")
        } else {
            wide_str!("Click or drag from corner to corner")
        };
    }
    if cmd == RECT_TOOL {
        return wide_str!("Click for a 24-inch square or drag from corner to corner");
    }
    if (cmd == CAD_SPLINE || cmd == CAD_POLY) && sketching {
        return wide_str!("Click the next point or enter a length. Click the first point to close, Enter to finish");
    }
    if cmd == CAD_INSERT_BLOCK {
        return wide_str!("Click the insertion point for the selected CAD block");
    }
    if cmd == CAD_BREAK {
        return wide_str!("Click where the selected shape should break");
    }
    if cmd == CAD_TRIM || cmd == CAD_EXTEND {
        return if options.field(c"boundaries").count() != 0 {
            wide_str!("Click each part to trim or extend, then press Esc to finish")
        } else {
            wide_str!("Click the cutting boundary")
        };
    }
    if cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER {
        return if options.has(c"first") {
            wide_str!("Click the second line on the side to keep")
        } else {
            wide_str!("Click the first line on the side to keep")
        };
    }
    if cmd == CAD_STRETCH {
        return if options.has(c"a") {
            wide_str!(
                "Drag inside the box to stretch, outside for a new box, or press Esc to clear it"
            )
        } else {
            wide_str!("Drag a box around the points to stretch")
        };
    }
    if chain_tool(cmd) {
        return wide_str!(
            "Drag or click successive endpoints. Type a length and press Enter. Esc finishes"
        );
    }
    &[]
}

/// # Safety
/// The editor owns its current tool state and preference trees during
/// this read. Only static text is returned.
pub(crate) unsafe fn current_cad_hint() -> Option<&'static [u16]> {
    if !editor_available() {
        return None;
    }
    let editor = app();
    let text = unsafe {
        cad_prompt(
            editor.variant.get(),
            arc_mode(PlanRef::from_raw(editor.prefs.get())),
            PlanRef::from_raw(editor.arc_track.get()),
            PlanRef::from_raw(editor.tool_options.get()),
            !editor.sketch.get().is_null(),
        )
    };
    (!text.is_empty()).then_some(text)
}

/// # Safety
/// Call with readable editor state. The returned text is read-only.
#[no_mangle]
pub unsafe extern "C" fn cad_hint() -> *mut u16 {
    unsafe { current_cad_hint() }.map_or(null_mut(), |hint| hint.as_ptr().cast_mut())
}

#[test]
fn cad_hints_use_checked_tool_state_and_static_text() {
    let arc = json::Owned::from_bytes(b"[1,2]").unwrap();
    let settings = json::Owned::from_bytes(br#"{"clicks":2,"boundaries":[1]}"#).unwrap();
    assert_eq!(
        cad_prompt(ARC_TOOL, CAD_ARC_FREE, arc.view(), settings.view(), false),
        wide_str!("Click a point on the arc")
    );
    assert!(cad_prompt(CAD_TRIM, 0, arc.view(), settings.view(), false)
        .starts_with(&[67, 108, 105, 99, 107, 32, 101]));
    assert!(cad_prompt(0, 0, arc.view(), settings.view(), false).is_empty());
}

unsafe fn arc_reset() {
    drop(app().arc_track.get());
    app().arc_track.set(null_mut::<Json>());
    unset(app().tool_options.get(), c"clicks".as_ptr().cast_mut());
    unset(app().tool_options.get(), c"sweep".as_ptr().cast_mut());
    unset(app().tool_options.get(), c"previous".as_ptr().cast_mut());
}

unsafe fn arc_mark(q: V) {
    if app().arc_track.get().is_null() {
        app().arc_track.set(node(ARRAY));
    }
    push(app().arc_track.get(), point(q));
    if count(app().arc_track.get()) == 2 {
        let d: V = sub(q, xy(at(app().arc_track.get(), 0)));
        setnum(
            app().tool_options.get(),
            c"previous".as_ptr().cast_mut(),
            atan2(d.y, d.x),
        );
        setnum(
            app().tool_options.get(),
            c"sweep".as_ptr().cast_mut(),
            0.0f64,
        );
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn cad_motion(q: V) {
    if app().tool.get() != ARC_TOOL || app().variant.get() != ARC_TOOL {
        return;
    }
    let mode: i32 = cad_arc_mode();
    let track: *mut Json = app().arc_track.get();
    if mode == CAD_ARC_FREE
        && (app().drag.get() == 1 || app().drag.get() == DRAG_CAD)
        && get(app().tool_options.get(), c"clicks".as_ptr().cast_mut()).is_null()
    {
        if track.is_null() {
            arc_mark(app().start.get());
        }
        let n: i32 = count(app().arc_track.get());
        if n < 1024 && dist(q, xy(at(app().arc_track.get(), n - 1))) * tool_zoom() > 2.0f64 {
            arc_mark(q);
        }
    } else if (mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && count(track) == 2 {
        let d: V = sub(q, xy(at(track, 0)));
        if length(d) > 0.01f64 {
            let ang: f64 = atan2(d.y, d.x);
            let last: f64 = num(app().tool_options.get(), c"previous".as_ptr().cast_mut());
            setnum(
                app().tool_options.get(),
                c"previous".as_ptr().cast_mut(),
                ang,
            );
            let turn: f64 = remainder(ang - last, 2.0f64 * 3.141592653589793f64);
            setnum(
                app().tool_options.get(),
                c"sweep".as_ptr().cast_mut(),
                num(app().tool_options.get(), c"sweep".as_ptr().cast_mut())
                    + (if turn <= (-3.141592653589793f64) {
                        (turn + 2.0f64 * 3.141592653589793f64)
                    } else {
                        turn
                    }),
            );
        }
    }
}

enum CadPreview {
    Line([V; 2]),
    Arc([V; 3]),
}

impl CadPreview {
    fn points(self) -> json::Owned {
        match self {
            Self::Line(points) => owned_ring(points),
            Self::Arc(points) => owned_ring(points),
        }
    }
    fn arc(self) -> Option<[V; 3]> {
        match self {
            Self::Line(_) => None,
            Self::Arc(points) => Some(points),
        }
    }
}

fn preview_points(
    track: PlanRef<'_>,
    variant: i32,
    mode: i32,
    options: PlanRef<'_>,
    q: V,
) -> Option<CadPreview> {
    if track.count() == 0 {
        return None;
    }
    let start = track.at(0).xy();
    if chain_tool(variant) || track.count() == 1 {
        return Some(CadPreview::Line([start, q]));
    }
    if mode == CAD_ARC_FREE && !options.has(c"clicks") {
        let normal = perp(unit(sub(q, start)));
        let mut mid = V::default();
        let mut max = 0.;
        for p in track.children().map(PlanRef::xy) {
            let d = fabs(dot(normal, sub(p, start)));
            if d > max {
                max = d;
                mid = p;
            }
        }
        let chord = dist(start, q);
        if !(chord >= 0.5 && max >= fmax(0.5, 0.02 * chord)) {
            return None;
        }
        return arc_triplet(mode, start, q, mid, 0.).map(CadPreview::Arc);
    }
    let sweep = options.num(c"sweep");
    if matches!(mode, CAD_ARC_CENTER | CAD_ARC_ABOUT) && fabs(sweep) < 0.01 {
        return None;
    }
    arc_triplet(mode, start, track.at(1).xy(), q, sweep).map(CadPreview::Arc)
}

/// # Safety
/// Read the current tool on the editor thread with no concurrent edits.
unsafe fn current_preview(q: V) -> Option<CadPreview> {
    let (track, options, mode) = unsafe {
        (
            PlanRef::from_raw(app().arc_track.get()),
            PlanRef::from_raw(app().tool_options.get()),
            cad_arc_mode(),
        )
    };
    preview_points(track, app().variant.get(), mode, options, q)
}

/// # Safety
/// The editor thread owns the current tool. The caller takes ownership
/// of the returned array.
#[no_mangle]
pub unsafe extern "C" fn cad_preview(q: V) -> *mut Json {
    unsafe { current_preview(q) }.map_or(null_mut(), |preview| preview.points().into_raw())
}

#[test]
fn freehand_preview_uses_the_greatest_deviation_and_never_commits_a_guide_line() {
    let options = json::Owned::empty_object();
    let a = v(0., 0.);
    let b = v(50., 0.);
    let preview = |points: &[V]| {
        let track = owned_ring(points.iter().copied());
        preview_points(track.view(), ARC_TOOL, CAD_ARC_FREE, options.view(), b)
    };
    assert!(preview(&[]).is_none());
    assert!(preview(&[a]).unwrap().arc().is_none());
    assert!(preview(&[a, v(5., 0.999)]).is_none());
    let mid = v(10., -12.);
    let arc = preview(&[a, v(5., 3.), mid, v(20., 12.)])
        .unwrap()
        .arc()
        .unwrap();
    assert_eq!(arc[1].y, mid.y);
    assert_eq!(arc[1].x, mid.x);
}

fn cad_poly() -> bool {
    return app().variant.get() == CAD_POLY || app().variant.get() == CAD_SPLINE;
}

#[no_mangle]
pub extern "C" fn cad_drawing() -> bool {
    if !editor_available() {
        return false;
    }
    return app().view.get() == PLAN_VIEW
        && app().edit_mode.get() == 0
        && ((cad_poly() as i32) != 0
            || (base_shape(app().variant.get()) as i32) != 0
            || app().variant.get() == CAD_STRETCH);
}

fn drawing_points() -> *mut Json {
    return if (cad_poly() as i32) != 0 {
        app().sketch.get()
    } else {
        app().arc_track.get()
    };
}

#[no_mangle]
pub unsafe extern "C" fn cad_length_entry() -> bool {
    return (cad_drawing() as i32) != 0
        && count(drawing_points()) > 0
        && ((cad_poly() as i32) != 0
            || (chain_tool(app().variant.get()) as i32) != 0
            || app().variant.get() == CAD_CIRCLE_RAD);
}

#[no_mangle]
pub unsafe extern "C" fn cad_hover(q: V, keys: u64) {
    let track: *mut Json = drawing_points();
    let n: i32 = count(track);
    if n != 0 {
        app().start.set(xy(at(track, n - 1)));
    }
    let ctrl: bool = (keys & 8u64) != 0 || (keydown(17) as i32) != 0;
    let shift: bool = (keys & 4u64) != 0 || (keydown(16) as i32) != 0;
    if app().variant.get() == CAD_STRETCH {
        let moving: bool = app().drag.get() == DRAG_CAD
            && !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null();
        app()
            .end
            .set(snap_position(q, moving, ctrl, keydown(83), shift));
        return;
    }
    let mut angle: bool = n > 0;
    if app().variant.get() == ARC_TOOL {
        let mode: i32 = cad_arc_mode();
        angle = n == 1
            && !(mode == CAD_ARC_FREE
                && get(app().tool_options.get(), c"clicks".as_ptr().cast_mut()).is_null());
        cad_motion(q);
    }
    app()
        .end
        .set(snap_position(q, angle, ctrl, keydown(83), shift));
    if ((cad_poly() as i32) != 0
        && n >= 3
        && !ctrl
        && dist(q, xy(at(track, 0))) * tool_zoom() <= 8.0f64)
    {
        app().end.set({
            let value = xy(at(track, 0));
            app().snapped.set(value);
            value
        });
        app().snap_kind.set(SNAP_END);
        app().snap_active.set(option(
            app().prefs.get(),
            c"showSnap".as_ptr().cast_mut(),
            true,
        ));
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_finish() -> bool {
    if app().variant.get() == CAD_STRETCH
        && (!get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
            || app().drag.get() == DRAG_CAD)
    {
        cancel_drag();
        status();
        return true;
    }
    if !cad_drawing() || count(drawing_points()) == 0 {
        return false;
    }
    if (cad_poly() as i32) != 0 && count(app().sketch.get()) >= 2 {
        sketch_key(13);
    } else {
        cancel_drag();
    }
    app().clear_typed();
    app().snap_active.set(false);
    status();
    redraw();
    return true;
}

unsafe fn cad_vertex(q: V) {
    let cmd: i32 = app().variant.get();
    let mut track: *mut Json = drawing_points();
    let n: i32 = count(track);
    app().clear_typed();
    if cad_poly() {
        if n >= 3 && dist(xy(at(track, 0)), q) < 0.5f64 {
            let draft = chain_draft(track, true);
            drop(app().sketch.get());
            app().sketch.set(null_mut::<Json>());
            if !add_draft(draft).is_null() {
                changed(true);
            }
            return;
        }
        if n == 0 || dist(xy(at(track, n - 1)), q) > 0.05f64 {
            sketch_point(q);
        }
    } else if n == 0 {
        arc_mark(q);
    } else if chain_tool(cmd) {
        if add_cad_line(xy(at(track, 0)), q, cmd) {
            setxy(at(track, 0), q);
            changed(true);
        }
    } else {
        let first: V = xy(at(track, 0));
        arc_reset();
        if !cad_box(cmd, first, q).is_null() {
            changed(true);
        }
    }
    track = drawing_points();
    if count(track) != 0 {
        app().start.set({
            let value = xy(at(track, count(track) - 1));
            app().end.set(value);
            value
        });
    }
}

unsafe fn arc_end(arc: Option<[V; 3]>) {
    unsafe {
        arc_reset();
    }
    if let Some(pts) = arc {
        if unsafe { add_cad_arc(pts) } {
            unsafe { changed(true) }
        }
    }
}

unsafe fn arc_press(q: V) -> bool {
    let n: i32 = count(app().arc_track.get());
    let mode: i32 = cad_arc_mode();
    if n == 0 {
        arc_mark(q);
        app().start.set({
            let value = q;
            app().end.set(value);
            value
        });
        return true;
    }
    if n == 1 {
        if dist(xy(at(app().arc_track.get(), 0)), q) < 0.25f64 {
            return false;
        }
        arc_mark(q);
        return mode == CAD_ARC_ABOUT;
    }
    arc_end(current_preview(q).and_then(CadPreview::arc));
    return false;
}

unsafe fn arc_release(q: V, keys: u64, moved: bool) {
    let mode: i32 = cad_arc_mode();
    if !moved {
        if mode == CAD_ARC_FREE {
            while count(app().arc_track.get()) > 1 {
                remove_at(app().arc_track.get(), count(app().arc_track.get()) - 1);
            }
            setbool(
                app().tool_options.get(),
                c"clicks".as_ptr().cast_mut(),
                true,
            );
        }
        return;
    }
    cad_hover(q, keys);
    if mode == CAD_ARC_FREE || (mode == CAD_ARC_ABOUT && count(app().arc_track.get()) == 2) {
        arc_end(current_preview(app().end.get()).and_then(CadPreview::arc));
    } else if count(app().arc_track.get()) == 1
        && dist(app().start.get(), app().end.get()) >= 0.25f64
    {
        arc_mark(app().end.get());
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_press(q: V, keys: u64) {
    cad_hover(q, keys);
    let mut capture: bool = false;
    if app().variant.get() == CAD_STRETCH {
        cad_stretch_start(q);
        app().start.set(app().end.get());
        capture = true;
    } else if app().variant.get() == ARC_TOOL {
        capture = arc_press(app().end.get());
    } else {
        cad_vertex(app().end.get());
        capture = count(drawing_points()) > 0;
    }
    if capture {
        app().drag.set(DRAG_CAD);
        PointerDispatch::acquire(app().canvas.get());
    }
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn cad_release(q: V, keys: u64, moved: bool) {
    if app().variant.get() == CAD_STRETCH {
        let moving: bool = (get(app().tool_options.get(), c"a".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        app().end.set(snap_position(
            q,
            moving,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        ));
        cad_stretch_release(app().start.get(), app().end.get());
        status();
        redraw();
        return;
    }
    if count(drawing_points()) == 0 {
        return;
    }
    if app().variant.get() == ARC_TOOL {
        arc_release(q, keys, moved);
    } else if moved {
        cad_hover(q, keys);
        if dist(app().start.get(), app().end.get()) > 0.05f64 {
            cad_vertex(app().end.get());
            if chain_tool(app().variant.get()) {
                arc_reset();
            }
        }
    } else if app().variant.get() == RECT_TOOL {
        cad_vertex(add(app().start.get(), v(24.0f64, 24.0f64)));
    }
    status();
    redraw();
}

/// # Safety
/// Read the active drawing, options and current sketch on the editor
/// thread. The result is detached and can outlive all three.
pub(crate) unsafe fn active_cad_draft() -> Option<json::Owned> {
    if !cad_drawing() {
        return None;
    }
    let track = unsafe { PlanRef::from_raw(drawing_points()) };
    if track.count() == 0 {
        return None;
    }
    let style = CadStyle::read(unsafe { PlanRef::from_raw(plan()) });
    let cmd = app().variant.get();
    let b = app().end.get();
    if cmd == ARC_TOOL {
        let arc = unsafe { current_preview(b) }?.arc()?;
        return Some(style.shape(c"arc", owned_ring(arc), false));
    }
    let a = track.at(track.count() - 1).xy();
    if cad_poly() {
        let extra = (dist(a, b) > 0.05).then_some(b);
        let points = track.children().map(PlanRef::xy).chain(extra);
        style.chain(cmd, points, false)
    } else if chain_tool(cmd) {
        style.line(cmd, a, b)
    } else {
        style.bounded(cmd, a, b)
    }
}

/// # Safety
/// Called on the editor thread. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn cad_draft() -> *mut Json {
    unsafe { active_cad_draft() }.map_or(null_mut(), json::Owned::into_raw)
}

#[no_mangle]
pub unsafe extern "C" fn cad_key(key: i32) -> bool {
    if (cad_length_entry() as i32) != 0 && (app().typed.get()[0] as i32) != 0 {
        if key == 8 || key == 46 {
            app().pop_typed();
            status();
            return true;
        }
        if key == 13 {
            let length = field_number(fixed_cstr(&app().typed.get()), DISTANCE, units(plan()));
            app().clear_typed();
            if let Some(len) = length.filter(|&x| x > 0.0) {
                if app().drag.get() == DRAG_CAD
                    && !PointerDispatch::release(app().canvas.get(), DRAG_CAD)
                {
                    return true;
                }
                let dir: V = if dist(app().start.get(), app().end.get()) > 0.001f64 {
                    unit(sub(app().end.get(), app().start.get()))
                } else {
                    v(1.0f64, 0.0f64)
                };
                cad_vertex(add(app().start.get(), mul(dir, len)));
            }
            status();
            redraw();
            return true;
        }
    }
    if app().variant.get() == ARC_TOOL
        && (key == 27 || key == 8)
        && count(app().arc_track.get()) == 2
        && (cad_arc_mode() != CAD_ARC_FREE
            || !get(app().tool_options.get(), c"clicks".as_ptr().cast_mut()).is_null())
    {
        remove_at(app().arc_track.get(), 1);
        app().start.set(xy(at(app().arc_track.get(), 0)));
        if !PointerDispatch::release(app().canvas.get(), app().drag.get()) {
            return true;
        }
        redraw();
        status();
        return true;
    }
    if (cad_drawing() as i32) != 0 && (key == 13 || key == 27) && (cad_finish() as i32) != 0 {
        return true;
    }
    if (key != 27 && key != 8 && key != 13) || app().arc_track.get().is_null() {
        return false;
    }
    if key == 8 && count(app().arc_track.get()) > 1 {
        remove_at(app().arc_track.get(), count(app().arc_track.get()) - 1);
    } else {
        arc_reset();
        unset(app().tool_options.get(), c"clicks".as_ptr().cast_mut());
        cancel_drag();
    }
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_click(p: V) -> bool {
    let cmd: i32 = app().variant.get();
    if cmd == CAD_POINT {
        cad_add_point(snap_position(
            p,
            false,
            keydown(17),
            keydown(83),
            keydown(16),
        ));
        return true;
    }
    if cmd == ARC_TOOL {
        cad_hover(p, 0u64);
        arc_press(app().end.get());
        if cad_arc_mode() == CAD_ARC_FREE && count(app().arc_track.get()) != 0 {
            setbool(
                app().tool_options.get(),
                c"clicks".as_ptr().cast_mut(),
                true,
            );
        }
        return true;
    }
    if (chain_tool(cmd) as i32) != 0 && count(app().arc_track.get()) != 0 {
        let a: V = xy(at(app().arc_track.get(), 0));
        app().start.set(a);
        let q: V = snap_position(p, true, keydown(17), keydown(83), keydown(16));
        if add_cad_line(a, q, cmd) {
            setxy(at(app().arc_track.get(), 0), q);
            changed(true);
        }
        return true;
    }
    if (cad_block_click(p) as i32) != 0 || (cad_edit_click(p) as i32) != 0 {
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn cad_draw(a: V, b: V) -> bool {
    let cmd: i32 = if app().variant.get() != 0 {
        app().variant.get()
    } else {
        app().tool.get()
    };
    if cmd == CAD_STRETCH {
        cad_stretch_release(a, b);
        redraw();
        return true;
    }
    if !base_shape(cmd) {
        return false;
    }
    if cmd == ARC_TOOL {
        if let Some(pts) = current_preview(b).and_then(CadPreview::arc) {
            arc_end(Some(pts));
        } else {
            arc_reset();
            if app().tool_options.get().is_null() {
                app().tool_options.set(node(OBJECT));
            }
            setbool(
                app().tool_options.get(),
                c"clicks".as_ptr().cast_mut(),
                true,
            );
            arc_mark(a);
            if dist(a, b) > 0.5f64 {
                arc_mark(b);
            }
        }
    } else if chain_tool(cmd) {
        if dist(a, b) < 0.06f64 {
            arc_mark(a);
        } else if add_cad_line(a, b, cmd) {
            changed(true);
        }
    } else if !cad_box(cmd, a, b).is_null() {
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_command(cmd: i32) -> bool {
    if cmd == CAD_CLEAR_POINTS {
        drop(app().cad_points.get());
        app().cad_points.set(null_mut::<Json>());
        update_ui();
        redraw();
    } else if cmd == CAD_INPUT_LINE || cmd == CAD_INPUT_POINT || cmd == CAD_INPUT_ARC {
        typed_cad(cmd);
    } else if cmd >= CAD_ARC_FREE && cmd <= CAD_ARC_ABOUT {
        setstr(
            app().prefs.get(),
            c"arcCreationMode".as_ptr().cast_mut(),
            ARC_MODE[(cmd - CAD_ARC_FREE) as usize].as_ptr().cast_mut(),
        );
        preferences_save();
        begin_variant(ARC_TOOL, ARC_TOOL, Some(json::Owned::empty_object()));
    } else if cmd == CAD_DEFAULTS {
        plan_defaults(wide_ptr!("CAD"));
    } else if cmd == CAD_POLY || cmd == CAD_SPLINE {
        begin_sketch(LINE_TOOL, cmd, false, Some(finish_poly), None);
    } else if (base_shape(cmd) as i32) != 0 || cmd == CAD_POINT {
        let base: i32 = if (chain_tool(cmd) as i32) != 0 || cmd == CAD_POINT {
            LINE_TOOL
        } else {
            (if cmd == CAD_BOX {
                RECT_TOOL
            } else {
                (if cmd == CAD_CIRCLE_RAD || cmd == CAD_OVAL || cmd == CAD_ELLIPSE {
                    CIRCLE_TOOL
                } else {
                    cmd
                })
            })
        };
        begin_variant(base, cmd, Some(json::Owned::empty_object()));
    } else if !cad_block_command(cmd) && !cad_edit_command(cmd) {
        return false;
    }
    return true;
}

#[cfg(test)]
mod path_tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    #[test]
    fn owned_arc_keeps_endpoints_and_sweep_after_the_source_is_dropped() {
        let shape =
            json::Owned::from_bytes(br#"{"kind":"arc","pts":[{"x":1},{"y":1},{"x":-1}]}"#).unwrap();
        let path = cad_polyline(shape.view(), 16);
        assert!((shape_length(shape.view()) - PI).abs() < 1e-12);
        let mut bounds = Bounds::default();
        include_shape(&mut bounds, shape.view());
        std::mem::drop(shape);
        assert!(bounds.valid && bounds.hi.y == 1.0);
        assert!(!path.closed);
        assert_eq!(path.points.len(), 9);
        assert_eq!(path.segments().count(), 8);
        assert!(dist(path.points[0], v(1.0, 0.0)) < 1e-12);
        assert!(dist(path.points[4], v(0.0, 1.0)) < 1e-12);
        assert!(dist(path.points[8], v(-1.0, 0.0)) < 1e-12);
    }

    #[test]
    fn circle_detail_and_closing_edge_are_bounded() {
        let shape = json::Owned::from_bytes(br#"{"kind":"circle","pts":[{}],"r":3}"#).unwrap();
        for (detail, n) in [(i32::MIN, 4), (0, 96), (12, 12), (i32::MAX, 1024)] {
            let path = cad_polyline(shape.view(), detail);
            assert!(path.closed);
            assert_eq!(path.points.len(), n);
            assert_eq!(path.segments().count(), n);
            let (a, b) = path.segments().next().unwrap();
            assert_eq!(dist(a, path.points[n - 1]), 0.0);
            assert_eq!(dist(b, path.points[0]), 0.0);
            assert!(dist(a, b) > 1e-6);
        }
        assert!((shape_length(shape.view()) - 3.0 * TAU).abs() < 1e-12);
        assert!((shape_area(shape.view()) - 9.0 * PI).abs() < 1e-12);
    }

    #[test]
    fn invalid_curves_keep_the_original_fallback() {
        let line =
            json::Owned::from_bytes(br#"{"kind":"arc","pts":[{},{"x":1},{"x":2}]}"#).unwrap();
        assert_eq!(cad_polyline(line.view(), 64).points.len(), 3);
        assert_eq!(shape_length(line.view()), 2.0);
        let empty = json::Owned::from_bytes(br#"{"kind":"ellipse","pts":[{}],"rx":-2}"#).unwrap();
        assert_eq!(cad_polyline(empty.view(), 16).segments().count(), 0);
    }
}
