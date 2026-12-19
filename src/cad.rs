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
            .map(|line| dist(line[0], line[1]))
            .sum::<f64>();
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
    {
        let mut i: i32 = count(defs) - 1;
        while i >= 0 {
            {
                let def: *mut Json = at(defs, i);
                let mut used: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(blocks) {
                        if is(at(blocks, j), c"def".as_ptr().cast_mut(), id(def)) {
                            used = true;
                            break 'cycle3;
                        }
                        j += 1;
                    }
                }
                if !used {
                    remove_at(defs, i);
                }
            }
            i -= 1;
        }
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

const ARC_MODE: [*mut i8; 5] = [
    c"free".as_ptr().cast_mut(),
    c"center".as_ptr().cast_mut(),
    c"startEndOn".as_ptr().cast_mut(),
    c"tangent".as_ptr().cast_mut(),
    c"about".as_ptr().cast_mut(),
];
#[no_mangle]
pub unsafe extern "C" fn cad_arc_mode() -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                app().prefs.get(),
                c"arcCreationMode".as_ptr().cast_mut(),
                ARC_MODE[i as usize],
            ) {
                return CAD_ARC_FREE + i;
            }
            i += 1;
        }
    }
    return CAD_ARC_FREE;
}

unsafe fn triplet(a: V, mid: V, b: V) -> *mut Json {
    let pts: *mut Json = node(ARRAY);
    push(pts, point(a));
    push(pts, point(mid));
    push(pts, point(b));
    return pts;
}

#[no_mangle]
pub unsafe extern "C" fn cad_arc_points(mode: i32, a: V, b: V, c: V, mut sweep: f64) -> *mut Json {
    let mut center: V = V::default();
    let mut delta: f64 = 0.0;
    if mode == CAD_ARC_FREE || mode == CAD_ARC_THIRD {
        if dist(a, b) < 0.05f64 || !arc_geometry(a, c, b, &raw mut center, &raw mut delta) {
            return null_mut::<Json>();
        }
        return triplet(a, c, b);
    }
    if mode == CAD_ARC_TANGENT {
        let t: V = sub(b, a);
        if length(t) < 1e-06f64 {
            return null_mut::<Json>();
        }
        let n: V = perp(unit(t));
        let d: V = sub(c, a);
        let den: f64 = 2.0f64 * dot(d, n);
        if fabs(den) < 1e-06f64 || length(d) < 0.25f64 {
            return null_mut::<Json>();
        }
        let k: f64 = dot(d, d) / den;
        center = add(a, mul(n, k));
        let u: V = sub(a, center);
        let w: V = sub(c, center);
        delta = atan2(cross(u, w), dot(u, w));
        if k * delta < 0.0f64 {
            delta += if k > 0.0f64 {
                (2.0f64 * 3.141592653589793f64)
            } else {
                ((-2i32 as f64) * 3.141592653589793f64)
            };
        }
        return triplet(a, add(center, rotate(u, delta * 0.5f64)), c);
    }
    let radial: V = sub(b, a);
    if length(radial) < 0.25f64 || fabs(sweep) < 1e-06f64 {
        return null_mut::<Json>();
    }
    sweep = clamp(
        sweep,
        0.002f64 - 2.0f64 * 3.141592653589793f64,
        2.0f64 * 3.141592653589793f64 - 0.002f64,
    );
    return triplet(
        b,
        add(a, rotate(radial, sweep * 0.5f64)),
        add(a, rotate(radial, sweep)),
    );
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

unsafe fn use_defaults(p: *mut Json, o: *mut Json) {
    let cfg: *mut Json = get(settings(p), c"cadDefaults".as_ptr().cast_mut());
    let closed: bool = (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut keys: [*mut i8; 7] = [
        c"color".as_ptr().cast_mut(),
        c"weight".as_ptr().cast_mut(),
        c"layer".as_ptr().cast_mut(),
        c"dash".as_ptr().cast_mut(),
        c"fill".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            {
                let val: *mut Json = get(cfg, keys[i as usize]);
                if val.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if i == 4 && (!closed || (*str(val)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if i >= 5
                    && ((closed as i32) != 0
                        || (is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut())
                            as i32)
                            != 0
                        || strcmp(str(val), c"none".as_ptr().cast_mut()) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                put(o, keys[i as usize], copy(val));
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_create(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    pts: *mut Json,
    closed: bool,
) -> *mut Json {
    if p.is_null() || level.is_null() || count(pts) == 0 {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(p, c"cadShapes".as_ptr().cast_mut(), level);
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    put(o, c"pts".as_ptr().cast_mut(), copy(pts));
    if closed {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
    use_defaults(p, o);
    return o;
}

unsafe fn add_draft(shape: *mut Json) -> *mut Json {
    if shape.is_null() {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(plan(), c"cadShapes".as_ptr().cast_mut(), level_id());
    merge_fields(o, shape);
    drop(shape);
    return o;
}

unsafe fn box_shape(cmd: i32, a: V, b: V) -> *mut Json {
    let x: f64 = fabs(a.x - b.x);
    let y: f64 = fabs(a.y - b.y);
    let circle: bool = cmd == CIRCLE_TOOL || cmd == CAD_CIRCLE_RAD;
    let ellipse: bool = cmd == CAD_ELLIPSE || cmd == CAD_OVAL;
    let radius: f64 = dist(a, b)
        * (if cmd == CAD_CIRCLE_RAD {
            1.0f64
        } else {
            0.5f64
        });
    if ((if (circle as i32) != 0 {
        ((radius < 0.25f64) as i32)
    } else {
        ((x < 1.0f64 || y < 1.0f64) as i32)
    }) != 0)
    {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if (circle as i32) != 0 {
            c"circle".as_ptr().cast_mut()
        } else {
            (if (ellipse as i32) != 0 {
                c"ellipse".as_ptr().cast_mut()
            } else {
                c"polyline".as_ptr().cast_mut()
            })
        },
    );
    if (circle as i32) != 0 || (ellipse as i32) != 0 {
        push(
            pts,
            point(cad_round(if cmd == CAD_CIRCLE_RAD {
                a
            } else {
                mul(add(a, b), 0.5f64)
            })),
        );
    } else {
        let x0: f64 = fmin(a.x, b.x);
        let x1: f64 = fmax(a.x, b.x);
        let y0: f64 = fmin(a.y, b.y);
        let y1: f64 = fmax(a.y, b.y);
        push(pts, point(cad_round(v(x0, y0))));
        push(pts, point(cad_round(v(x1, y0))));
        push(pts, point(cad_round(v(x1, y1))));
        push(pts, point(cad_round(v(x0, y1))));
        setbool(o, c"closed".as_ptr().cast_mut(), true);
        setbool(
            o,
            if cmd == CAD_BOX {
                c"box".as_ptr().cast_mut()
            } else {
                c"rect".as_ptr().cast_mut()
            },
            true,
        );
    }
    if circle {
        setnum(
            o,
            c"r".as_ptr().cast_mut(),
            round(radius * 1000.0f64) * 0.001f64,
        );
    }
    if ellipse {
        setnum(o, c"rx".as_ptr().cast_mut(), x * 0.5f64);
        setnum(o, c"ry".as_ptr().cast_mut(), y * 0.5f64);
        if cmd == CAD_OVAL {
            setbool(o, c"oval".as_ptr().cast_mut(), true);
        }
    }
    use_defaults(plan(), o);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn cad_box(cmd: i32, a: V, b: V) -> *mut Json {
    return add_draft(box_shape(cmd, a, b));
}

unsafe fn line_shape(mut a: V, mut b: V, cmd: i32) -> *mut Json {
    a = cad_round(a);
    b = cad_round(b);
    if dist(a, b) <= 0.05f64 {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    setstr(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
    push(pts, point(a));
    push(pts, point(b));
    if cmd == CAD_GUIDE {
        setstr(
            o,
            c"layer".as_ptr().cast_mut(),
            c"cad-construction".as_ptr().cast_mut(),
        );
        setbool(o, c"construction".as_ptr().cast_mut(), true);
        if flag(
            get(settings(plan()), c"cadDefaults".as_ptr().cast_mut()),
            c"constructionInfinite".as_ptr().cast_mut(),
        ) {
            setbool(o, c"infinite".as_ptr().cast_mut(), true);
        }
        setstr(
            o,
            c"dash".as_ptr().cast_mut(),
            c"dashed".as_ptr().cast_mut(),
        );
    } else {
        use_defaults(plan(), o);
        if cmd == CAD_ARROW {
            setstr(
                o,
                c"arrowEnd".as_ptr().cast_mut(),
                c"arrow".as_ptr().cast_mut(),
            );
        }
    }
    return o;
}

unsafe fn cad_line(a: V, b: V, cmd: i32) -> *mut Json {
    return add_draft(line_shape(a, b, cmd));
}

unsafe fn chain_shape(pts: *mut Json, mut closed: bool) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    let clean: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            {
                let q: V = cad_round(xy(at(pts, i)));
                if count(clean) == 0 || dist(q, xy(at(clean, count(clean) - 1))) > 0.05f64 {
                    push(clean, point(q));
                }
            }
            i += 1;
        }
    }
    if count(clean) > 3 && dist(xy(at(clean, 0)), xy(at(clean, count(clean) - 1))) < 0.5f64 {
        remove_at(clean, count(clean) - 1);
        closed = true;
    }
    if count(clean) < 2 {
        drop(o);
        return null_mut::<Json>();
    }
    if (closed as i32) != 0 && count(clean) >= 3 {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if app().variant.get() == CAD_SPLINE {
            (if count(clean) < 3 {
                c"line".as_ptr().cast_mut()
            } else {
                c"spline".as_ptr().cast_mut()
            })
        } else {
            c"polyline".as_ptr().cast_mut()
        },
    );
    use_defaults(plan(), o);
    return o;
}

unsafe extern "C" fn finish_poly(pts: *mut Json) {
    if !add_draft(chain_shape(pts, false)).is_null() {
        changed(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_add_point(q: V) {
    if app().cad_points.get().is_null() {
        app().cad_points.set(node(ARRAY));
    }
    if count(app().cad_points.get()) >= 4096 {
        remove_at(app().cad_points.get(), 0);
    }
    let item: *mut Json = push(app().cad_points.get(), point(cad_round(q)));
    setstr(item, c"levelId".as_ptr().cast_mut(), level_id());
    update_ui();
    redraw();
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
        } else if !unsafe { cad_line(start, point, LINE_TOOL) }.is_null() {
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
    let mut points = owned_ring(arc.points);
    if !unsafe {
        cad_create(
            plan(),
            level_id(),
            c"arc".as_ptr().cast_mut(),
            points.as_mut_ptr(),
            false,
        )
    }
    .is_null()
    {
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
            let mut keys: [*mut i8; 8] = [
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

#[no_mangle]
pub unsafe extern "C" fn cad_hint() -> *mut u16 {
    let cmd: i32 = app().variant.get();
    if cmd == ARC_TOOL {
        let mode: i32 = cad_arc_mode();
        let n: i32 = count(app().arc_track.get());
        if mode == CAD_ARC_FREE {
            return if n == 2
                && !get(app().tool_options.get(), c"clicks".as_ptr().cast_mut()).is_null()
            {
                wide_ptr!("Click a point on the arc")
            } else {
                wide_ptr!("Drag a curved path or click start, end, then a point on the arc")
            };
        }
        if mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT {
            return if n >= 2 {
                wide_ptr!("Sweep the arc and click its end")
            } else {
                (if n != 0 {
                    (if mode == CAD_ARC_ABOUT {
                        wide_ptr!("Drag from the start to the end of the arc or click the start")
                    } else {
                        wide_ptr!("Click the start of the arc")
                    })
                } else {
                    wide_ptr!("Click the center of the arc")
                })
            };
        }
        return if n >= 2 {
            (if mode == CAD_ARC_TANGENT {
                wide_ptr!("Click the end of the tangent arc")
            } else {
                wide_ptr!("Click a point on the arc")
            })
        } else {
            (if n != 0 {
                (if mode == CAD_ARC_TANGENT {
                    wide_ptr!("Click in the starting tangent direction")
                } else {
                    wide_ptr!("Click the end of the arc")
                })
            } else {
                wide_ptr!("Click the start of the arc")
            })
        };
    }
    if cmd == CAD_POINT {
        return wide_ptr!("Click to place temporary snap points");
    }
    if cmd == CAD_CIRCLE_RAD {
        return if !app().arc_track.get().is_null() {
            wide_ptr!("Click on the circle or enter a radius and press Enter")
        } else {
            wide_ptr!("Click the center or drag out the radius")
        };
    }
    if cmd == CIRCLE_TOOL {
        return if !app().arc_track.get().is_null() {
            wide_ptr!("Click the other end of the diameter")
        } else {
            wide_ptr!("Click or drag across the diameter")
        };
    }
    if cmd == CAD_BOX || cmd == CAD_ELLIPSE || cmd == CAD_OVAL {
        return if !app().arc_track.get().is_null() {
            wide_ptr!("Click the opposite corner or press Esc to cancel")
        } else {
            wide_ptr!("Click or drag from corner to corner")
        };
    }
    if cmd == RECT_TOOL {
        return wide_ptr!("Click for a 24-inch square or drag from corner to corner");
    }
    if (cmd == CAD_SPLINE || cmd == CAD_POLY) && !app().sketch.get().is_null() {
        return wide_ptr!("Click the next point or enter a length. Click the first point to close, Enter to finish");
    }
    if cmd == CAD_INSERT_BLOCK {
        return wide_ptr!("Click the insertion point for the selected CAD block");
    }
    if cmd == CAD_BREAK {
        return wide_ptr!("Click where the selected shape should break");
    }
    if cmd == CAD_TRIM || cmd == CAD_EXTEND {
        return if count(get(
            app().tool_options.get(),
            c"boundaries".as_ptr().cast_mut(),
        )) != 0
        {
            wide_ptr!("Click each part to trim or extend, then press Esc to finish")
        } else {
            wide_ptr!("Click the cutting boundary")
        };
    }
    if cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER {
        return if !get(app().tool_options.get(), c"first".as_ptr().cast_mut()).is_null() {
            wide_ptr!("Click the second line on the side to keep")
        } else {
            wide_ptr!("Click the first line on the side to keep")
        };
    }
    if cmd == CAD_STRETCH {
        return if !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null() {
            wide_ptr!(
                "Drag inside the box to stretch, outside for a new box, or press Esc to clear it"
            )
        } else {
            wide_ptr!("Drag a box around the points to stretch")
        };
    }
    if chain_tool(cmd) {
        return wide_ptr!(
            "Drag or click successive endpoints. Type a length and press Enter. Esc finishes"
        );
    }
    return null_mut::<u16>();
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

#[no_mangle]
pub unsafe extern "C" fn cad_preview(q: V) -> *mut Json {
    let a: *mut Json = app().arc_track.get();
    if count(a) == 0 {
        return null_mut::<Json>();
    }
    let start: V = xy(at(a, 0));
    if (chain_tool(app().variant.get()) as i32) != 0 || count(a) == 1 {
        let pts: *mut Json = node(ARRAY);
        push(pts, point(start));
        push(pts, point(q));
        return pts;
    }
    let mode: i32 = cad_arc_mode();
    if mode == CAD_ARC_FREE
        && get(app().tool_options.get(), c"clicks".as_ptr().cast_mut()).is_null()
    {
        let normal: V = perp(unit(sub(q, start)));
        let mut mid: V = v(0.0f64, 0.0f64);
        let mut max0: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < count(a) {
                {
                    let p: V = xy(at(a, i));
                    let d: f64 = fabs(dot(normal, sub(p, start)));
                    if d > max0 {
                        max0 = d;
                        mid = p;
                    }
                }
                i += 1;
            }
        }
        return if dist(start, q) >= 0.5f64 && max0 >= fmax(0.5f64, 0.02f64 * dist(start, q)) {
            cad_arc_points(mode, start, q, mid, 0.0f64)
        } else {
            null_mut::<Json>()
        };
    }
    let sweep: f64 = num(app().tool_options.get(), c"sweep".as_ptr().cast_mut());
    if (mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && fabs(sweep) < 0.01f64 {
        return null_mut::<Json>();
    }
    return cad_arc_points(mode, start, xy(at(a, 1)), q, sweep);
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
            let draft: *mut Json = chain_shape(track, true);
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
        if !cad_line(xy(at(track, 0)), q, cmd).is_null() {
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

unsafe fn arc_end(pts: *mut Json) {
    arc_reset();
    if count(pts) == 3 {
        cad_create(plan(), level_id(), c"arc".as_ptr().cast_mut(), pts, false);
        changed(true);
    }
    drop(pts);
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
    arc_end(cad_preview(q));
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
        arc_end(cad_preview(app().end.get()));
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

#[no_mangle]
pub unsafe extern "C" fn cad_draft() -> *mut Json {
    let track: *mut Json = drawing_points();
    if !cad_drawing() || count(track) == 0 {
        return null_mut::<Json>();
    }
    if app().variant.get() == ARC_TOOL {
        let pts: *mut Json = cad_preview(app().end.get());
        if count(pts) != 3 {
            drop(pts);
            return null_mut::<Json>();
        }
        let o: *mut Json = node(OBJECT);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
        put(o, c"pts".as_ptr().cast_mut(), pts);
        use_defaults(plan(), o);
        return o;
    }
    let a: V = xy(at(track, count(track) - 1));
    let b: V = app().end.get();
    if cad_poly() {
        let pts: *mut Json = copy(track);
        if dist(a, b) > 0.05f64 {
            push(pts, point(b));
        }
        let o: *mut Json = chain_shape(pts, false);
        drop(pts);
        return o;
    }
    return if (chain_tool(app().variant.get()) as i32) != 0 {
        line_shape(a, b, app().variant.get())
    } else {
        box_shape(app().variant.get(), a, b)
    };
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
        if !cad_line(a, q, cmd).is_null() {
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
        let pts: *mut Json = cad_preview(b);
        if !pts.is_null() && count(pts) == 3 {
            arc_end(pts);
        } else {
            drop(pts);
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
        } else if !cad_line(a, b, cmd).is_null() {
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
            ARC_MODE[(cmd - CAD_ARC_FREE) as usize],
        );
        preferences_save();
        start_variant(ARC_TOOL, ARC_TOOL, node(OBJECT));
    } else if cmd == CAD_DEFAULTS {
        plan_defaults(wide_ptr!("CAD"));
    } else if cmd == CAD_POLY || cmd == CAD_SPLINE {
        start_sketch(LINE_TOOL, cmd, false, Some(finish_poly), null_mut::<Json>());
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
        start_variant(base, cmd, node(OBJECT));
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
