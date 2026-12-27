use crate::*;
use std::ffi::CStr;

const MAX_PANE_POINTS: usize = 64;

// The outline is local to the opening. X runs across it and Y measures
// height above the sill. The last edge returns to the first point.
fn pane_outline(
    shape: &CStr,
    arch: &CStr,
    width: f64,
    height: f64,
    mut rise: f64,
    q: &mut [V; MAX_PANE_POINTS],
) -> usize {
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return 0;
    }
    let half = width * 0.5;
    if shape == c"round" {
        for (index, p) in q[..48].iter_mut().enumerate() {
            let a = std::f64::consts::PI * (index as f64 / 24. - 0.5);
            *p = v(half * cos(a), height * 0.5 * (1. + sin(a)));
        }
        return 48;
    }
    if shape == c"octagon" {
        let d = width.min(height) / (2. + sqrt(2.));
        q[..8].copy_from_slice(&[
            v(-half + d, 0.),
            v(half - d, 0.),
            v(half, d),
            v(half, height - d),
            v(half - d, height),
            v(-half + d, height),
            v(-half, height - d),
            v(-half, d),
        ]);
        return 8;
    }
    q[0] = v(-half, 0.);
    q[1] = v(half, 0.);
    rise = match arch.to_bytes() {
        b"round" => half,
        b"segment" => half.min(rise),
        _ => rise,
    }
    .min(height - 1.);
    if rise <= 0.25 || arch == c"none" || arch.is_empty() {
        q[2] = v(half, height);
        q[3] = v(-half, height);
        return 4;
    }
    let spring = height - rise;
    for i in 0..=12 {
        let t = i as f64 / 12.;
        let (x, y) = match arch.to_bytes() {
            _ if i == 0 => (half, 0.),
            _ if i == 12 => (0., rise),
            b"round" | b"segment" => {
                let radius = (half * half + rise * rise) / (2. * rise);
                let cy = rise - radius;
                let angle = std::f64::consts::PI / 2. - (1. - t) * atan2(half, -cy);
                (radius * cos(angle), cy + radius * sin(angle))
            }
            b"gothic" if rise > half => {
                let cx = (rise * rise - half * half) / width;
                let angle = t * atan2(rise, cx);
                ((cx + half) * cos(angle) - cx, (cx + half) * sin(angle))
            }
            b"tudor" | b"gothic" => (half * (1. - t * t), rise * t),
            _ => {
                let angle = t * std::f64::consts::PI * 0.5;
                (half * cos(angle), rise * sin(angle))
            }
        };
        q[2 + i] = v(x, spring + y);
        q[26 - i] = v(-x, spring + y);
    }
    27
}

/// # Safety
/// The names are null or terminated. A non-null output accepts the
/// 64 points reserved by the C interface. Only the result is written.
#[no_mangle]
pub unsafe extern "C" fn opening_outline(
    shape: *mut i8,
    arch: *mut i8,
    width: f64,
    height: f64,
    rise: f64,
    q: *mut V,
) -> i32 {
    if q.is_null() {
        return 0;
    }
    let shape = if shape.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(shape) }
    };
    let arch = if arch.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(arch) }
    };
    let mut points = [V::default(); MAX_PANE_POINTS];
    let count = pane_outline(shape, arch, width, height, rise, &mut points);
    // SAFETY: count is bounded by points and the caller's output capacity.
    unsafe { q.copy_from_nonoverlapping(points.as_ptr(), count) };
    count as i32
}

fn clip_lite(pane: &[V], start: V, end: V) -> Option<LiteLine> {
    let d = sub(end, start);
    let mut lo: f64 = 0.;
    let mut hi: f64 = 1.;
    for (&a, &b) in pane.iter().zip(pane.iter().cycle().skip(1)) {
        let side = sub(b, a);
        let t = cross(side, sub(start, a));
        let step = cross(side, d);
        if step.abs() < 1e-9 {
            if t < -1e-5 {
                return None;
            }
        } else if step > 0. {
            lo = lo.max(-t / step);
        } else {
            hi = hi.min(-t / step);
        }
        if lo >= hi {
            return None;
        }
    }
    let a = add(start, mul(d, lo));
    let b = add(start, mul(d, hi));
    (dist(a, b) > 1.).then_some(LiteLine { a, b })
}

fn pane_grid(options: PlanRef<'_>, pane: &[V], sash: i32, lines: &mut [LiteLine]) -> usize {
    if !(3..=MAX_PANE_POINTS).contains(&pane.len())
        || options.is(c"lites", c"none")
        || (sash < 0 && options.flag(c"topSashOnly"))
    {
        return 0;
    }
    let mut bounds = Bounds::default();
    for &point in pane {
        grow(&mut bounds, point);
    }
    let (left, right, bottom, top) = (bounds.lo.x, bounds.hi.x, bounds.lo.y, bounds.hi.y);
    let w = right - left;
    let h = top - bottom;
    if w < 4. || h < 4. {
        return 0;
    }
    let mut count = 0;
    let mut add_line = |a, b| {
        if let Some(dst) = lines.get_mut(count) {
            if let Some(line) = clip_lite(pane, a, b) {
                *dst = line;
                count += 1;
            }
        }
    };
    match options.text(c"lites").to_bytes() {
        b"colonial" => {
            let divisions = |key: &CStr, auto| {
                let n = options.num(key);
                clamp(round(if n > 0. { n } else { auto }), 1., 64.) as i32
            };
            let cols = divisions(c"liteCols", w / 12.);
            let rows = divisions(c"liteRows", h / 13.);
            for i in 1..cols {
                let x = left + f64::from(i) * w / f64::from(cols);
                add_line(v(x, bottom), v(x, top));
            }
            for i in 1..rows {
                let y = bottom + f64::from(i) * h / f64::from(rows);
                add_line(v(left, y), v(right, y));
            }
        }
        b"prairie" => {
            let m = (w.min(h) / 5.).min(3.5);
            for x in [left + m, right - m] {
                add_line(v(x, bottom), v(x, top));
            }
            if sash >= 0 {
                add_line(v(left, top - m), v(right, top - m));
            }
            if sash <= 0 {
                add_line(v(left, bottom + m), v(right, bottom + m));
            }
        }
        b"craftsman" if sash >= 0 => {
            let from = if sash != 0 {
                bottom
            } else {
                top - (h * 0.3).min(16.)
            };
            let bars = if w > 40. { 3 } else { 2 };
            for i in 1..=bars {
                let x = left + f64::from(i) * w / f64::from(bars + 1);
                add_line(v(x, from), v(x, top));
            }
            if sash == 0 {
                add_line(v(left, from), v(right, from));
            }
        }
        b"diamond" => {
            let step = clamp(w / 3., 5., 8.).max((w + h) / f64::from((MAX_LITE_LINES - 4) / 2));
            let mid = (left + right) * 0.5;
            for (sign, before, after) in [(1., h, 0.), (-1., 0., h)] {
                let first = ceil((left - mid - before) / step) as i32;
                let last = floor((right - mid + after) / step) as i32;
                for k in first..=last {
                    let x = mid + f64::from(k) * step;
                    add_line(v(x, bottom), v(x + sign * h, top));
                }
            }
        }
        _ => {}
    }
    count
}

/// # Safety
/// The settings are readable and q contains n initialized points when
/// n is in 3..=64. A non-null lines buffer accepts MAX_LITE_LINES entries.
#[no_mangle]
pub unsafe extern "C" fn opening_grid(
    r: *mut Json,
    q: *mut V,
    n: i32,
    sash: i32,
    lines: *mut LiteLine,
) -> i32 {
    if q.is_null() || lines.is_null() || !(3..=MAX_PANE_POINTS as i32).contains(&n) {
        return 0;
    }
    let mut result = [LiteLine::default(); MAX_LITE_LINES as usize];
    let count = unsafe {
        let pane = std::slice::from_raw_parts(q, n as usize);
        pane_grid(PlanRef::from_raw(r), pane, sash, &mut result)
    };
    // SAFETY: result is separate, and only its initialized prefix is returned.
    unsafe { lines.copy_from_nonoverlapping(result.as_ptr(), count) };
    count as i32
}

#[test]
fn pane_grids_limit_both_input_and_output_and_preserve_unused_entries() {
    let options =
        json::Owned::from_bytes(br#"{"lites":"colonial","liteCols":128,"liteRows":130}"#).unwrap();
    let marker = v(501., 708.);
    let mut pane = [marker; MAX_PANE_POINTS];
    let n = pane_outline(c"", c"", 200., 100., 0., &mut pane);
    assert_eq!(n, 4);
    assert_eq!(pane[n].x, marker.x);
    let mut lines = [LiteLine {
        a: marker,
        b: marker,
    }; MAX_LITE_LINES as usize];
    assert_eq!(pane_grid(options.view(), &pane[..n], 0, &mut lines[..1]), 1);
    assert_eq!(lines[1].a.y, marker.y);
    let nlines = pane_grid(options.view(), &pane[..n], 0, &mut lines);
    assert_eq!(nlines, 126);
    assert_eq!(lines[nlines].b.x, marker.x);
    assert_eq!(pane_grid(options.view(), &pane[..2], 0, &mut lines), 0);
    assert_eq!(pane_grid(options.view(), &[marker; 65], 0, &mut lines), 0);
    assert_eq!(pane_grid(options.view(), &pane[..n], 0, &mut []), 0);
    for width in [0., -1., f64::NAN, f64::INFINITY] {
        assert_eq!(pane_outline(c"round", c"", width, 24., 0., &mut pane), 0);
    }
}

#[test]
fn pane_clipping_stays_inside_each_arch() {
    let options = json::Owned::from_bytes(br#"{"lites":"diamond"}"#).unwrap();
    let mut pane = [V::default(); MAX_PANE_POINTS];
    let mut lines = [LiteLine::default(); MAX_LITE_LINES as usize];
    for arch in [c"round", c"segment", c"elliptical", c"gothic", c"tudor"] {
        let count = pane_outline(c"", arch, 48., 72., 42., &mut pane);
        assert_eq!(count, 27);
        let shape = &pane[..count];
        let n = pane_grid(options.view(), shape, 0, &mut lines);
        assert!((9..=lines.len()).contains(&n));
        for line in &lines[..n] {
            assert!(dist(line.a, line.b) > 1.);
            for (&a, &b) in shape.iter().zip(shape.iter().cycle().skip(1)) {
                for point in [line.a, line.b] {
                    assert!(cross(sub(b, a), sub(point, a)) >= -1e-5);
                }
            }
        }
    }
}

struct OpeningBuild<'a> {
    out: SceneOutput<'a>,
    wall_out: SceneOutput<'a>,
    lookup: SurfaceLookup<'a>,
    opening: PlanRef<'a>,
    style: PlanRef<'a>,
    r: PlanRef<'a>,
    wall: PlanRef<'a>,
    component: bool,
    width: f64,
    height: f64,
    base: f64,
    depth: f64,
    exterior: i32,
    outside: bool,
    door: bool,
    window: bool,
    transparent: bool,
    frame: u32,
    trim: u32,
    leaf: u32,
    hardware: u32,
    glass: u32,
    plaster: u32,
}

#[derive(Copy, Clone)]
struct Elevation {
    pub at: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
fn elevation(origin: V, axis: V, exterior: i32, sill: f64) -> Elevation {
    let u: V = unit(axis);
    let n: V = mul(perp(u), exterior as f64);
    return Elevation {
        at: V3 {
            x: origin.x,
            y: sill,
            z: origin.y,
        },
        x: V3 {
            x: u.x,
            y: 0.0f64,
            z: u.y,
        },
        y: V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        },
        z: V3 {
            x: n.x,
            y: 0.0f64,
            z: n.y,
        },
    };
}

fn location(e: Elevation, x: f64, y: f64, z: f64) -> V3 {
    return plus(
        plus(e.at, times(e.x, x)),
        plus(times(e.y, y), times(e.z, z)),
    );
}

fn shift_plane(mut e: Elevation, x: f64, y: f64, z: f64) -> Elevation {
    e.at = location(e, x, y, z);
    return e;
}

fn tilt_plane(mut e: Elevation, pivot: f64, z: f64, angle: f64) -> Elevation {
    let at: V3 = location(e, 0.0f64, pivot, z);
    let up: V3 = e.y;
    let out: V3 = e.z;
    e.y = plus(times(up, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(up, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, plus(times(e.y, -pivot), times(e.z, -z)));
    return e;
}

fn turn_pane(mut e: Elevation, pivot: f64, angle: f64) -> Elevation {
    let at: V3 = location(e, pivot, 0.0f64, 0.0f64);
    let u: V3 = e.x;
    let out: V3 = e.z;
    e.x = plus(times(u, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(u, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, times(e.x, -pivot));
    return e;
}
fn inner_profile(outer: &[V], inset: f64, inner: &mut [V]) -> bool {
    let Some(inner) = inner.get_mut(..outer.len()) else {
        return false;
    };
    if offset_outline(outer, inset, inner) {
        return true;
    }
    let mut bounds = Bounds::default();
    for &point in outer {
        grow(&mut bounds, point);
    }
    let span = sub(bounds.hi, bounds.lo);
    let mid = mul(add(bounds.lo, bounds.hi), 0.5);
    if span.x <= 0.01 || span.y <= 0.01 {
        return false;
    }
    let scale_x = (1. - 2. * inset / span.x).max(0.1);
    let scale_y = (1. - 2. * inset / span.y).max(0.1);
    for (target, &point) in inner.iter_mut().zip(outer) {
        let delta = sub(point, mid);
        *target = add(mid, v(delta.x * scale_x, delta.y * scale_y));
    }
    true
}

impl OpeningBuild<'_> {
    fn part_color(&mut self, slot: &CStr, base: &CStr, fallback: u32) -> u32 {
        let material = self.lookup.opening(self.opening, slot);
        let base = if material.is_empty() { base } else { material };
        if self.component {
            let id = self.opening.id().to_bytes_with_nul();
            if let Some(part) = id
                .rsplit(|&b| b == b':')
                .next()
                .filter(|s| s.len() < id.len())
                .and_then(|s| CStr::from_bytes_with_nul(s).ok())
            {
                let prefix = bounded_label(&[part], 32);
                let key = bounded_label(&[&prefix, c":", slot], prefix.count_bytes() + 81);
                return self.out.surface(&key, base, fallback);
            }
        }
        self.out.surface(slot, base, fallback)
    }

    fn opening_colors(&mut self) {
        self.frame = self.part_color(c"frame", c"", 15789799);
        self.trim = self.part_color(c"casing", c"", 15855077);
        self.leaf = self.part_color(c"leaf", c"", 15657440);
        self.plaster = self.part_color(c"lining", c"", 15196889);
        self.hardware = self.part_color(c"hardware", c"", 12238269);
        self.glass = self.part_color(c"glass", c"", 12375263);
        let name = self.lookup.override_for(self.opening, c"glass");
        let name = if name.is_empty() {
            self.lookup.opening(self.opening, c"glass")
        } else {
            name
        };
        self.transparent = !self.r.is(c"opaqueGlass", c"opaque")
            && name != c"glass-opaque"
            && (self.r.is(c"opaqueGlass", c"transparent")
                || name.to_bytes().starts_with(b"glass-")
                || material_named(self.lookup.library, self.lookup.plan, name)
                    .number(c"opacity", 1.)
                    < 0.995);
    }

    fn wall_paint(&mut self, front: bool) -> u32 {
        let position = self.wall.along(self.opening.num(c"offset"));
        self.wall_out
            .wall_paint(front == (self.exterior > 0), position)
    }

    fn profile_solid(
        &mut self,
        e: Elevation,
        shape: &[V],
        mut z0: f64,
        mut z1: f64,
        mat: u32,
        glass: bool,
    ) {
        if !(3..=MAX_PANE_POINTS).contains(&shape.len()) || (z1 - z0).abs() < 0.0001 {
            return;
        }
        let mut area = 0.;
        for (&a, &b) in shape.iter().zip(shape.iter().cycle().skip(1)) {
            area += cross(a, b);
        }
        if area.abs() < 1e-5 {
            return;
        }
        if (z1 - z0) * area * dot3(normal3(e.x, e.y), e.z) < 0. {
            std::mem::swap(&mut z0, &mut z1);
        }
        let mut back = [V3::default(); MAX_PANE_POINTS];
        let mut front = [V3::default(); MAX_PANE_POINTS];
        for (i, p) in shape.iter().enumerate() {
            back[i] = location(e, p.x, p.y, z0);
            front[i] = location(e, p.x, p.y, z1);
            if i >= 2 {
                self.out
                    .face([front[0], front[i - 1], front[i]], mat, glass);
                self.out.face([back[0], back[i], back[i - 1]], mat, glass);
            }
        }
        for i in 0..shape.len() {
            let j = (i + 1) % shape.len();
            for face in quad_triangles(back[i], back[j], front[j], front[i]) {
                self.out.face(face, mat, glass);
            }
        }
    }

    fn elevation_box(
        &mut self,
        e: Elevation,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        z0: f64,
        z1: f64,
        mat: u32,
    ) {
        if x1 - x0 < 0.001 || y1 - y0 < 0.001 {
            return;
        }
        let shape = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
        self.profile_solid(e, &shape, z0, z1, mat, false);
    }

    fn profile_bar(&mut self, e: Elevation, a: V, end: V, width: f64, z0: f64, z1: f64, mat: u32) {
        if dist(a, end) < 0.01 {
            return;
        }
        let d = mul(perp(unit(sub(end, a))), width * 0.5);
        let shape = [sub(a, d), sub(end, d), add(end, d), add(a, d)];
        self.profile_solid(e, &shape, z0, z1, mat, false);
    }

    fn border(
        &mut self,
        e: Elevation,
        outer: &[V],
        inner: &[V],
        z0: f64,
        z1: f64,
        mat: u32,
        bottom: bool,
    ) {
        if outer.len() != inner.len() {
            return;
        }
        for i in usize::from(!bottom)..outer.len() {
            let j = (i + 1) % outer.len();
            self.profile_solid(
                e,
                &[outer[i], outer[j], inner[j], inner[i]],
                z0,
                z1,
                mat,
                false,
            );
        }
    }

    fn glass_pane(&mut self, e: Elevation, pane: &[V], sash: i32, thickness: f64) {
        self.profile_solid(
            e,
            pane,
            -thickness * 0.5,
            thickness * 0.5,
            self.glass,
            self.transparent,
        );
        let mut lines = [LiteLine::default(); MAX_LITE_LINES as usize];
        let n = pane_grid(self.r, pane, sash, &mut lines);
        let width = clamp(self.r.num(c"muntinWidth"), 0.25, 3.);
        for line in &lines[..n] {
            self.profile_bar(
                e,
                line.a,
                line.b,
                width,
                -thickness * 0.5 - 0.17,
                thickness * 0.5 + 0.17,
                self.frame,
            );
        }
    }

    fn glazed_panel(
        &mut self,
        e: Elevation,
        outline: &[V],
        sash: i32,
        rail: f64,
        thickness: f64,
        mat: u32,
    ) {
        let mut pane = [V::default(); MAX_PANE_POINTS];
        let mut step = [V::default(); MAX_PANE_POINTS];
        if rail < 0.01 || !inner_profile(outline, rail, &mut pane) {
            self.glass_pane(e, outline, sash, 0.25);
            return;
        }
        let pane = &pane[..outline.len()];
        self.border(
            e,
            outline,
            pane,
            -thickness * 0.5,
            thickness * 0.5,
            mat,
            true,
        );
        if inner_profile(pane, 0.25, &mut step) {
            let step = &step[..pane.len()];
            self.border(
                e,
                pane,
                step,
                -thickness * 0.35,
                thickness * 0.35,
                mat,
                true,
            );
            self.glass_pane(e, step, sash, 0.25);
        } else {
            self.glass_pane(e, pane, sash, 0.25);
        }
    }

    fn sash_panel(
        &mut self,
        e: Elevation,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        rail: f64,
        thickness: f64,
        sash: i32,
        mat: u32,
    ) {
        if x1 - x0 < 0.01 || y1 - y0 < 0.01 {
            return;
        }
        let shape = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
        self.glazed_panel(
            e,
            &shape,
            sash,
            rail.min((x1 - x0).min(y1 - y0) * 0.35),
            thickness,
            mat,
        );
    }

    fn corner_piece(&mut self, e: Elevation, points: [V; 4], front: u32, back: u32) {
        let [a, c, d, t] = points;
        let area0 = cross(sub(c, a), sub(d, a));
        let area1 = cross(sub(d, a), sub(t, a));
        if area0.abs() + area1.abs() < 1e-6 {
            return;
        }
        for (sign, mat) in [(-1., back), (1., front)] {
            let [x, y, u, v0] = points.map(|p| location(e, p.x, p.y, self.depth * sign));
            for (area, a, b, c) in [(area0, x, y, u), (area1, x, u, v0)] {
                if area.abs() <= 1e-6 {
                    continue;
                }
                if area * sign * f64::from(self.exterior) > 0. {
                    self.out.triangle(a, b, c, mat);
                } else {
                    self.out.triangle(c, b, a, mat);
                }
            }
        }
        self.out.quad(
            location(e, a.x, a.y, -self.depth),
            location(e, a.x, a.y, self.depth),
            location(e, c.x, c.y, self.depth),
            location(e, c.x, c.y, -self.depth),
            self.plaster,
        );
    }

    fn arch_fill(&mut self, e: Elevation, shape: &[V]) {
        if shape.len() == 4 {
            return;
        }
        let front = self.wall_paint(true);
        let back = self.wall_paint(false);
        let half = self.width * 0.5;
        let high = self.height;
        if self.r.is(c"family", c"shaped") {
            for (&a, &c) in shape.iter().zip(shape.iter().cycle().skip(1)) {
                let corner = v(
                    if a.x + c.x > 0. { half } else { -half },
                    if a.y + c.y > high { high } else { 0. },
                );
                self.corner_piece(e, [a, c, corner, corner], front, back);
            }
        } else {
            for pair in shape.windows(2).skip(2) {
                let (a, b) = (pair[0], pair[1]);
                self.corner_piece(e, [a, b, v(b.x, high), v(a.x, high)], front, back);
            }
        }
    }

    fn casing_band(
        &mut self,
        e: Elevation,
        q: &[V],
        side: i32,
        from: f64,
        to: f64,
        start: f64,
        end: f64,
        bottom: bool,
    ) {
        let mut outer = [V::default(); MAX_PANE_POINTS];
        let mut inner = [V::default(); MAX_PANE_POINTS];
        if to - from < 0.001
            || !inner_profile(q, -to, &mut outer)
            || !inner_profile(q, -from, &mut inner)
        {
            return;
        }
        let shaped = self.r.is(c"family", c"shaped");
        if !shaped && !bottom {
            for p in outer[..2].iter_mut().chain(&mut inner[..2]) {
                p.y = 0.;
            }
        }
        let limit = self.width * 0.5 + 1.;
        let outer = &mut outer[..q.len()];
        let inner = &mut inner[..q.len()];
        for (key, right) in [(c"mullL", false), (c"mullR", true)] {
            if self.opening.flag(key) {
                for p in outer.iter_mut().chain(inner.iter_mut()) {
                    p.x = if right {
                        p.x.min(limit)
                    } else {
                        p.x.max(-limit)
                    };
                }
            }
        }
        self.border(
            e,
            outer,
            inner,
            f64::from(side) * (self.depth + start),
            f64::from(side) * (self.depth + end),
            self.trim,
            bottom || shaped,
        );
    }

    fn transom(&mut self, e: Elevation, inner: &[V], top: f64) {
        let mut pane = [V::default(); MAX_PANE_POINTS];
        let n = clip_into(inner, v(0., 1.), top + 1.75, &mut pane);
        let span = self.width * 0.5 - 0.75;
        self.elevation_box(
            e,
            -span,
            top,
            span,
            top + 1.75,
            -self.depth,
            self.depth,
            self.frame,
        );
        if n >= 3 {
            self.glazed_panel(e, &pane[..n], 0, 1.4, 1.8, self.leaf);
        }
    }
    fn casing_face(&mut self, e: Elevation, q: &[V], side: i32, bottom: bool) {
        let outside = side == 1 && self.outside;
        let c = self.r.field(c"casing");
        let lintel = self.r.field(c"lintel");
        let name = if outside { c"exterior" } else { c"interior" };
        let style = c.text(if outside { c"extStyle" } else { c"style" });
        let mut w = clamp(
            c.num(if outside { c"extWidth" } else { c"width" }),
            0.5,
            16.0,
        );
        if c.flag(name) && !(style == c"none") {
            let thick = if style == c"brickmould" { 1.25 } else { 0.7 };
            self.casing_band(e, q, side, 0.0, w, 0.0, thick, bottom);
            if style == c"colonial" {
                self.casing_band(e, q, side, w * 0.12, w * 0.22, thick, thick + 0.13, bottom);
                self.casing_band(e, q, side, w * 0.72, w * 0.94, thick, thick + 0.22, bottom);
                self.casing_band(e, q, side, w * 0.87, w, thick + 0.22, thick + 0.32, bottom);
            } else if style == c"brickmould" {
                self.casing_band(e, q, side, w * 0.42, w, thick, thick + 0.3, bottom);
                self.casing_band(e, q, side, w * 0.06, w * 0.22, thick, thick + 0.15, bottom);
            } else if style == c"craftsman" && q.len() == 4 {
                let span = self.width * 0.5 + w + 1.0;
                let h = self.height + w;
                self.elevation_box(
                    e,
                    -span,
                    h,
                    span,
                    h + 1.25,
                    (side as f64) * self.depth,
                    (side as f64) * (self.depth + 1.4),
                    self.trim,
                );
                self.elevation_box(
                    e,
                    -span,
                    self.height,
                    span,
                    self.height + 0.65,
                    (side as f64) * self.depth,
                    (side as f64) * (self.depth + 1.0),
                    self.trim,
                );
            }
        } else {
            w = 0.0;
        }
        if lintel.flag(name) {
            let span = self.width * 0.5 + w + clamp(lintel.num(c"extend"), 0.0, 6.0);
            let y = self.height + w;
            self.elevation_box(
                e,
                -span,
                y,
                span,
                y + clamp(lintel.num(c"width"), 1.0, 16.0),
                (side as f64) * self.depth,
                (side as f64) * (self.depth + 1.5),
                self.trim,
            );
        }
    }

    fn surround_opening(&mut self, e: Elevation, q: &[V], inner: &mut [V], jamb: f64) {
        let r = self.r;
        let casing = r.field(c"casing");
        let f = r.text(c"family");
        let trim = r.text(c"sillTrim");
        let auto0 = trim == c"auto";
        let niche = f == c"niche";
        let shower = f == c"shower";
        let stool = self.window && (auto0 || (trim == c"stool-apron") || (trim == c"both"));
        let sill = self.outside && (auto0 || (trim == c"exterior") || (trim == c"both"));
        let h = self.depth;
        let x = self.width * 0.5;
        if !inner_profile(q, jamb, inner) {
            inner.copy_from_slice(q);
        }
        if !self.window {
            inner[0].y = 0.;
            inner[1].y = 0.;
        }
        if niche {
            let back = clamp(r.num(c"nicheDepth"), 0.0, fmax(0.0, 2.0 * h - 1.0)) - h;
            let back_color = self.wall_paint(false);
            self.profile_solid(e, q, back, h, back_color, false);
            let front_color = self.wall_paint(true);
            self.profile_solid(e, q, h, h + 0.005, front_color, false);
        } else {
            let depth = if shower { 0.75 } else { h };
            self.border(
                e,
                q,
                inner,
                -depth,
                depth,
                if shower {
                    self.hardware
                } else {
                    (if f == c"wrapped" {
                        self.plaster
                    } else {
                        self.frame
                    })
                },
                self.window,
            );
            if f != c"wrapped" && !shower && !(f == c"garage") {
                let mut stop: [V; 64] = [V::default(); 64];
                if inner_profile(inner, 0.35, &mut stop) {
                    if !self.window {
                        stop[0].y = 0.;
                        stop[1].y = 0.;
                    }
                    self.border(
                        e,
                        inner,
                        &stop[..inner.len()],
                        -0.375,
                        0.375,
                        self.frame,
                        self.window,
                    );
                }
            }
        }
        if shower {
            self.elevation_box(e, -x, 0.0, x, 0.4, -h, h, self.hardware);
            return;
        }
        self.casing_face(e, q, -1, self.window && !stool);
        self.casing_face(e, q, 1, self.window && !sill);
        if stool {
            let cw = if casing.flag(c"interior") && !casing.is(c"style", c"none") {
                clamp(casing.num(c"width"), 0.5, 16.0)
            } else {
                0.0
            };
            let l = if self.opening.flag(c"mullL") {
                ((-x) - 1.0)
            } else {
                ((-x) - cw - 0.75)
            };
            let u = if self.opening.flag(c"mullR") {
                (x + 1.0)
            } else {
                (x + cw + 0.75)
            };
            self.elevation_box(e, l, -0.75, u, 0.0, (-h) - 1.25, 0.0, self.trim);
            self.elevation_box(
                e,
                l + 0.5,
                (-0.75) - fmax(2.5, 0.9 * cw),
                u - 0.5,
                -0.75,
                (-h) - 0.6,
                -h,
                self.trim,
            );
        }
        if sill && self.window {
            let ext = if casing.flag(c"exterior") && !casing.is(c"extStyle", c"none") {
                clamp(casing.num(c"extWidth"), 0.5, 16.0)
            } else {
                0.0
            };
            self.elevation_box(
                e,
                (-x) - ext - 1.0,
                -1.25,
                x + ext + 1.0,
                0.0,
                h - 1.5,
                h + 1.75,
                self.trim,
            );
        }
        if self.door && sill {
            self.elevation_box(
                e,
                (-x) + jamb,
                0.0,
                x - jamb,
                0.6,
                (-h) + 0.5,
                h + 1.1,
                self.frame,
            );
        }
        if f == c"pass-through" {
            self.elevation_box(
                e,
                (-x) - 4.0,
                -1.25,
                x + 4.0,
                0.01,
                (-h) - 3.0,
                h + 3.0,
                self.trim,
            );
        }
    }

    fn raised_panel(
        &mut self,
        e: Elevation,
        left: f64,
        floor: f64,
        right: f64,
        top: f64,
        half: f64,
        raised: bool,
    ) {
        if right - left < 0.1 || top - floor < 0.1 {
            return;
        }
        let bevel = fmin(1.35, fmin(right - left, top - floor) * 0.24);
        let core = half * (if raised { 0.58 } else { 0.45 });
        self.elevation_box(e, left, floor, right, top, -core, core, self.leaf);
        if !raised {
            return;
        }
        for sign in [-1, 1] {
            let rim = core * (sign as f64);
            let face = (half + 0.08) * (sign as f64);
            let mut a: [V3; 4] = [V3::default(); 4];
            let mut c: [V3; 4] = [V3::default(); 4];
            for k in 0..4 {
                let east = k == 1 || k == 2;
                let up = k >= 2;
                let x = if east { right } else { left };
                let y = if up { top } else { floor };
                a[k as usize] = location(e, x, y, rim);
                c[k as usize] = location(
                    e,
                    x + (if east { (-bevel) } else { bevel }),
                    y + (if up { (-bevel) } else { bevel }),
                    face,
                );
            }
            for k in 0..4 {
                let next: i32 = (k + 1) % 4;
                self.out.quad(
                    a[k as usize],
                    a[next as usize],
                    c[next as usize],
                    c[k as usize],
                    self.leaf,
                );
            }
            self.out.quad(c[0], c[1], c[2], c[3], self.leaf);
        }
    }

    fn barn_leaf(&mut self, e: Elevation, w: f64, h: f64, t: f64) {
        let n: i32 = clamp(round(w / 6.5), 3.0, 64.0) as i32;
        let brace = fmin(5.5, w / 6.0);
        self.elevation_box(
            e,
            0.5,
            0.5,
            w - 0.5,
            h - 0.5,
            (-t) * 0.4,
            t * 0.4,
            self.leaf,
        );
        for i in 0..n {
            self.elevation_box(
                e,
                ((i as f64) * w) / (n as f64) + 0.06,
                0.0,
                (((i + 1) as f64) * w) / (n as f64) - 0.06,
                h,
                -t,
                t,
                self.leaf,
            );
        }
        self.elevation_box(e, 0.0, 0.0, w, brace, t, t + 0.6, self.leaf);
        self.elevation_box(e, 0.0, h - brace, w, h, t, t + 0.6, self.leaf);
        self.elevation_box(e, 0.0, brace, brace, h - brace, t, t + 0.6, self.leaf);
        self.elevation_box(e, w - brace, brace, w, h - brace, t, t + 0.6, self.leaf);
        self.profile_bar(
            e,
            v(brace, brace),
            v(w - brace, h - brace),
            brace * 0.9,
            t,
            t + 0.6,
            self.leaf,
        );
    }

    fn panel_design(&mut self, e: Elevation, w: f64, h: f64, t: f64) {
        let mut design = self.opening.text(c"design");
        if design.is_empty() {
            design = self.style.text(c"design");
        }
        if self.r.is(c"family", c"sliding") {
            design = c"full-lite";
        }
        if design == c"glass-slab" || (design == c"flush-glass") {
            let q: [V; 4] = [
                V::default(),
                V { x: w, y: 0.0 },
                V { x: w, y: h },
                V { x: 0.0, y: h },
            ];
            self.glass_pane(e, &q, 0, 2.0 * t);
            return;
        }
        if w < 4.0 || h < 16.0 || (design == c"slab") || design.is_empty() {
            self.elevation_box(e, 0.0, 0.0, w, h, -t, t, self.leaf);
            return;
        }
        if design == c"barn" {
            self.barn_leaf(e, w, h, t);
            return;
        }
        let six = design == c"six-panel";
        let half = design == c"half-lite";
        let full = design == c"full-lite";
        let shaker = design == c"shaker";
        let craft = design == c"craftsman";
        let louver = design == c"louvered";
        let narrow = w < 22.0;
        let mut stile = fmin(if narrow { 3.0 } else { 4.5 }, w / 5.0)
            + (if shaker || craft { 0.5 } else { 0.0 });
        if self.r.is(c"family", c"sliding") {
            stile = fmin(w / 5.0, 2.25);
        }
        let left = stile;
        let right = w - stile;
        let top = h
            - (if full || half {
                stile
            } else {
                (if shaker || craft { 5.0 } else { 4.5 })
            });
        let bottom = fmin(
            (if louver { 8 } else { 9 }) as f64,
            h * (if louver { 0.1 } else { 0.11 }),
        );
        let lock = fmin(8.0, h * 0.1);
        let avail = top - bottom - lock - 4.5;
        let mut gaps: [f64; 2] = [0.0; 2];
        let mut rail: [f64; 2] = [0.0; 2];
        let mut bands: i32 = 1;
        if six && avail > 3.0 {
            gaps[0] = bottom + avail * 0.36;
            rail[0] = lock;
            gaps[1] = gaps[0] + lock + avail * 0.44;
            rail[1] = 4.5;
            bands = 3;
        } else if shaker || half || craft || (louver && h > 60.0) {
            rail[0] = if shaker {
                lock
            } else {
                (if half {
                    7.0
                } else {
                    (if craft { 5.0 } else { 4.5 })
                })
            };
            gaps[0] = if shaker {
                (h * 0.42 - lock * 0.5)
            } else {
                (if half {
                    (fmin(40.0, h * 0.48) - 3.5)
                } else {
                    (if craft {
                        (top - fmin(22.0, h * 0.27) - 5.0)
                    } else {
                        (h * 0.5 - 2.25)
                    })
                })
            };
            rail[0] = fmin(rail[0], top - bottom - 2.0);
            gaps[0] = clamp(gaps[0], bottom + 1.0, top - rail[0] - 1.0);
            bands = 2;
        }
        self.elevation_box(e, 0.0, 0.0, left, h, -t, t, self.leaf);
        self.elevation_box(e, right, 0.0, w, h, -t, t, self.leaf);
        self.elevation_box(e, left, 0.0, right, bottom, -t, t, self.leaf);
        self.elevation_box(e, left, top, right, h, -t, t, self.leaf);
        let mut y0 = bottom;
        for i in 0..bands {
            let y1 = if i + 1 == bands {
                top
            } else {
                gaps[i as usize]
            };
            if full || ((half || craft) && i == 1) {
                self.sash_panel(e, left, y0, right, y1, 0.6, 1.2 * t, 0, self.leaf);
                if craft {
                    for j in 1..=2 {
                        let x = left + ((right - left) * (j as f64)) / 3.0;
                        self.elevation_box(e, x - 0.38, y0, x + 0.38, y1, -0.6, 0.6, self.leaf);
                    }
                    self.elevation_box(
                        e,
                        left - 1.0,
                        y0 - 1.5,
                        right + 1.0,
                        y0,
                        t,
                        t + 1.7,
                        self.leaf,
                    );
                }
            } else if louver {
                let slats: i32 = clamp(round((y1 - y0) / 1.45), 1.0, 96.0) as i32;
                let pitch = (y1 - y0) / (slats as f64);
                for j in 0..slats {
                    let y = y0 + ((j as f64) + 0.5) * pitch;
                    let blade = tilt_plane(e, y, 0.0, std::f64::consts::PI / 6.0);
                    self.elevation_box(
                        blade,
                        left,
                        y - pitch * 0.55,
                        right,
                        y + pitch * 0.55,
                        -0.12,
                        0.12,
                        self.leaf,
                    );
                }
            } else if !narrow && (six || half || craft) {
                let mid = w * 0.5;
                let gap = fmin(2.25, (right - left) / 12.0);
                self.raised_panel(e, left, y0, mid - gap, y1, t, !craft);
                self.elevation_box(e, mid - gap, y0, mid + gap, y1, -t, t, self.leaf);
                self.raised_panel(e, mid + gap, y0, right, y1, t, !craft);
            } else {
                self.raised_panel(e, left, y0, right, y1, t, !shaker && !craft);
            }
            if i + 1 < bands {
                self.elevation_box(e, left, y1, right, y1 + rail[i as usize], -t, t, self.leaf);
                y0 = y1 + rail[i as usize];
            }
        }
    }

    fn pin(&mut self, e: Elevation, x: f64, y: f64, z0: f64, z1: f64, radius: f64) {
        self.out.cylinder(
            [location(e, x, y, z0), location(e, x, y, z1)],
            [radius, radius],
            16,
            self.hardware,
        );
    }

    fn pull_handle(&mut self, e: Elevation, x: f64, y: f64, z: f64, sign: f64, length0: f64) {
        let lo = y - length0 * 0.5;
        let hi = y + length0 * 0.5;
        self.pin(e, x, lo, z, z + sign * 1.45, 0.25);
        self.pin(e, x, hi, z, z + sign * 1.45, 0.25);
        self.out.cylinder(
            [
                location(e, x, lo - 0.5, z + sign * 1.45),
                location(e, x, hi + 0.5, z + sign * 1.45),
            ],
            [0.36, 0.36],
            12,
            self.hardware,
        );
    }

    fn hardware(&mut self, e: Elevation, w: f64, h: f64, half: f64, panel: i32) {
        let r = self.r;
        if (w < 5.0 || h < 16.0 || r.is(c"family", c"fixed-door")) {
            return;
        }
        let y = fmin(35.5, h * 0.58);
        let mut x = w - fmin(2.75, w * 0.25);
        if r.is(c"family", c"pocket") || r.is(c"family", c"bypass") {
            if (r.is(c"family", c"pocket") && self.opening.flag(c"hingeAtB")) || panel != 0 {
                x = w - x;
            }
            for k in [-1, 1] {
                self.pin(e, x, y, half * (k as f64), (half + 0.15) * (k as f64), 1.25);
                self.pin(
                    e,
                    x,
                    y,
                    (half + 0.15) * (k as f64),
                    (half + 0.22) * (k as f64),
                    1.0,
                );
            }
        } else if r.is(c"family", c"barn") {
            let grip = if self.opening.flag(c"hingeAtB") {
                4.0
            } else {
                (w - 4.0)
            };
            self.pull_handle(e, grip, y, half, 1.0, 15.0);
            self.elevation_box(
                e,
                grip - 0.6,
                y - 2.0,
                grip + 0.6,
                y + 2.0,
                (-half) - 0.25,
                -half,
                self.hardware,
            );
            for k in 0..2 {
                let cx = if k != 0 { (w - 5.0) } else { 5.0 };
                let wheel = h + 4.85;
                let track = half - 1.9;
                self.elevation_box(
                    e,
                    cx - 0.75,
                    h - 12.0,
                    cx + 0.75,
                    wheel + 1.4,
                    half,
                    half + 0.25,
                    self.hardware,
                );
                self.pin(e, cx, wheel, track - 0.5, track + 0.5, 1.6);
                self.pin(e, cx, wheel, track - 0.5, half + 0.35, 0.3);
            }
        } else if r.is(c"family", c"sliding") {
            let moving: i32 = if self.style.num(c"panels") == 3.0 || self.opening.flag(c"hingeAtB")
            {
                1
            } else {
                0
            };
            if panel != moving {
                return;
            }
            for k in [-1, 1] {
                self.pull_handle(
                    e,
                    if moving != 0 { (w - 1.25) } else { 1.25 },
                    y,
                    (k as f64) * half,
                    k as f64,
                    9.0,
                );
            }
        } else if r.is(c"family", c"bifold") {
            if (panel % 2) != 0 {
                self.pin(e, x, y, half, half + 1.0, 0.3);
                self.pin(e, x, y, half + 1.0, half + 1.7, 0.75);
            }
        } else {
            for i in 0..3 {
                let cy = if i == 0 {
                    6.0
                } else {
                    (if i == 1 { (h / 2.0) } else { (h - 6.0) })
                };
                self.out.cylinder(
                    [
                        location(e, 0.08, cy - 1.7, half),
                        location(e, 0.08, cy + 1.7, half),
                    ],
                    [0.24, 0.24],
                    12,
                    self.hardware,
                );
                self.elevation_box(
                    e,
                    0.08,
                    cy - 1.7,
                    1.4,
                    cy + 1.7,
                    half,
                    half + 0.06,
                    self.hardware,
                );
            }
            if r.is(c"family", c"shower") {
                self.pull_handle(e, x, y, half, 1.0, 10.0);
                self.pull_handle(e, x, y, -half, -1 as f64, 10.0);
                return;
            }
            for k in [-1, 1] {
                self.pin(e, x, y, (k as f64) * half, (k as f64) * (half + 0.3), 1.25);
                self.pin(
                    e,
                    x,
                    y,
                    (k as f64) * (half + 0.3),
                    (k as f64) * (half + 1.65),
                    0.45,
                );
                if self.outside && k == 1 {
                    self.pin(e, x, y + 5.5, half, half + 0.65, 1.25);
                    self.pin(e, x, y + 5.5, half + 0.65, half + 0.72, 0.48);
                    self.pull_handle(e, x, y - 5.0, half, 1.0, 9.0);
                } else {
                    self.out.cylinder(
                        [
                            location(e, x, y, (k as f64) * (half + 1.65)),
                            location(e, fmax(1.0, x - 4.0), y, (k as f64) * (half + 1.65)),
                        ],
                        [0.4, 0.32],
                        12,
                        self.hardware,
                    );
                    if self.outside {
                        self.pin(e, x, y + 5.5, -half, (-half) - 0.5, 1.25);
                        self.elevation_box(
                            e,
                            x - 1.0,
                            y + 5.2,
                            x + 1.0,
                            y + 5.8,
                            (-half) - 0.95,
                            (-half) - 0.5,
                            self.hardware,
                        );
                    }
                }
            }
        }
    }

    fn garage_panel(&mut self, e: Elevation) {
        let x = self.width * 0.5 - 0.75;
        let h = self.height - 0.75;
        let t = self.depth;
        let n: i32 = if h > 90.0 { 5 } else { 4 };
        let panel = self.r.text(c"garagePanel").to_bytes();
        let layout = self.r.text(c"garageLayout").to_bytes();
        let wide = matches!(panel, b"long" | b"shaker" | b"crossbuck") || layout == b"all";
        let across = clamp(round(self.width / if wide { 48. } else { 24. }), 2., 36.) as i32;
        let height = h / (n as f64);
        let width = (2.0 * x) / (across as f64);
        let lift = if self.r.flag(c"showOpen3d") {
            (clamp(self.r.num(c"openPct") * 0.01, 0.0, 1.0) * h)
        } else {
            0.0
        };
        for i in 0..n {
            let low = (i as f64) * height + lift;
            let leg = fmin(1.0, fmax(0.0, ((low + height) - h) / height));
            let angle = -acos(1.0 - leg);
            let back = ((-t) + 1.4) - fmax(0.0, low - h);
            let p = tilt_plane(shift_plane(e, 0.0, fmin(low, h), back), 0.0, 0.0, angle);
            for k in 0..across {
                let left = k as f64 * width - x;
                let right = left + width;
                let glazed = self.r.flag(c"garageWindows")
                    && match layout {
                        b"all" => true,
                        b"left" => k == 0,
                        b"right" => k == across - 1,
                        _ => i == n - 1,
                    };
                if glazed {
                    self.sash_panel(p, left, 0.12, right, height - 0.12, 2.4, 1.75, 0, self.leaf);
                    continue;
                }
                self.elevation_box(
                    p,
                    left,
                    0.12,
                    right,
                    height - 0.12,
                    -0.875,
                    0.875,
                    self.leaf,
                );
                if height < 6. || width < 6. {
                    continue;
                }
                match panel {
                    b"flush" => {}
                    b"plank" => {
                        for j in 0..3 {
                            let y = j as f64 * height / 3.;
                            self.elevation_box(
                                p,
                                left,
                                y + 0.14,
                                right,
                                y + height / 3. - 0.14,
                                0.875,
                                1.12,
                                self.leaf,
                            );
                        }
                    }
                    b"shaker" | b"crossbuck" => {
                        let rail = 2.25;
                        for (a, b) in [(left, left + rail), (right - rail, right)] {
                            self.elevation_box(p, a, 0.12, b, height - 0.12, 0.875, 1.6, self.leaf);
                        }
                        for y in [0.12, height - rail - 0.12] {
                            self.elevation_box(
                                p,
                                left + rail,
                                y,
                                right - rail,
                                y + rail,
                                0.875,
                                1.6,
                                self.leaf,
                            );
                        }
                        if panel == b"crossbuck" {
                            for (a, b) in [(left + rail, right - rail), (right - rail, left + rail)]
                            {
                                self.profile_bar(
                                    p,
                                    v(a, rail),
                                    v(b, height - rail),
                                    1.65,
                                    0.875,
                                    1.55,
                                    self.leaf,
                                );
                            }
                        }
                    }
                    b"grooved" => {
                        for j in 0..5 {
                            let step = (width - 3.) / 5.;
                            let a = left + 1.5 + j as f64 * step;
                            self.elevation_box(
                                p,
                                a + 0.1,
                                2.,
                                a + step - 0.1,
                                height - 2.,
                                0.875,
                                1.28,
                                self.leaf,
                            );
                        }
                    }
                    _ => self.raised_panel(
                        shift_plane(p, 0., 0., 0.99),
                        left + 1.25,
                        2.5,
                        right - 1.25,
                        height - 2.5,
                        0.5,
                        true,
                    ),
                }
            }
            if i == 0 {
                self.elevation_box(p, -4 as f64, 4.0, 4.0, 5.0, 0.875, 2.0, self.hardware);
            }
            for k in [-1, 1] {
                self.pin(p, (k as f64) * (x - 1.5), height - 0.8, -1.4, -0.8, 0.75);
            }
        }
        let ceiling = fmin(
            h + 6.0,
            self.wall.number(c"height", h + 12.0) - self.opening.num(c"sill") - 2.0,
        );
        for k in [-1, 1] {
            let at0 = (k as f64) * (x + 2.0);
            self.elevation_box(
                e,
                at0 - 0.75,
                0.0,
                at0 + 0.75,
                ceiling,
                (-t) - 3.0,
                (-t) - 1.5,
                self.hardware,
            );
            self.elevation_box(
                e,
                at0 - 0.75,
                ceiling,
                at0 + 0.75,
                ceiling + 1.5,
                (-t) - h - 18.0,
                (-t) - 1.5,
                self.hardware,
            );
        }
        self.elevation_box(
            e,
            -5 as f64,
            ceiling - 5.0,
            5.0,
            ceiling + 1.0,
            (-t) - h - 22.0,
            (-t) - h - 6.0,
            self.hardware,
        );
        self.elevation_box(
            e,
            -0.8,
            ceiling - 1.0,
            0.8,
            ceiling,
            (-t) - h - 6.0,
            -t,
            self.hardware,
        );
    }

    fn doors(&mut self, e: Elevation, inner: &[V]) {
        let r = self.r;
        if r.is(c"family", c"garage") {
            self.garage_panel(e);
            return;
        }
        let panels = OpeningPanels::read(
            self.out.plan(),
            self.style,
            self.wall,
            self.opening,
            r,
            self.exterior,
            true,
        );
        let leaves = panels.as_slice();
        let count0 = leaves.len();
        let half = clamp(r.num(c"thickness"), 0.25, 4.0) * 0.5;
        let clear = self.width - 1.5;
        if leaves.is_empty() || clear < 0.1 {
            return;
        }
        let entry = r.is(c"family", c"entry");
        let slide = r.is(c"family", c"sliding");
        let fold = r.is(c"family", c"bifold");
        let mut head = leaves[0].high;
        let limit = if r.num(c"rise") > 0.0 {
            r.num(c"spring")
        } else {
            (self.height - 0.75)
        };
        if entry {
            head = fmin(80.0, limit - 0.75);
        }
        if r.num(c"rise") > 0.0 && !entry {
            head = limit - 1.75;
        }
        if entry && clear >= 52.0 {
            let dw = fmin(36.0, clear - 25.0);
            let sl = (clear - dw - 5.0) * 0.5;
            for k in [-1, 1] {
                let center = (k as f64) * (dw * 0.5 + 2.5 + sl * 0.5);
                let post = (k as f64) * (dw * 0.5 + 1.25);
                self.elevation_box(
                    e,
                    post - 1.25,
                    0.0,
                    post + 1.25,
                    head,
                    -self.depth,
                    self.depth,
                    self.frame,
                );
                self.sash_panel(
                    e,
                    center - sl * 0.5,
                    0.5,
                    center + sl * 0.5,
                    head,
                    2.0,
                    1.8,
                    0,
                    self.leaf,
                );
            }
        }
        if r.num(c"rise") > 0.0 || (entry && limit - head > 8.0) {
            self.transom(e, inner, head);
        }
        if slide || fold || r.is(c"family", c"bypass") {
            self.elevation_box(
                e,
                (-clear) * 0.5,
                self.height - 1.4,
                clear * 0.5,
                self.height - 0.75,
                -1.8,
                1.8,
                self.hardware,
            );
            if slide {
                self.elevation_box(
                    e,
                    (-clear) * 0.5,
                    0.0,
                    clear * 0.5,
                    0.75,
                    -1.8,
                    1.8,
                    self.hardware,
                );
            }
        }
        if r.is(c"family", c"barn") {
            let length0 = 2.0 * (self.width + 4.0) + 4.0;
            let a = if self.opening.flag(c"hingeAtB") {
                ((-self.width) * 0.5 - 2.0)
            } else {
                ((self.width * 0.5 + 2.0) - length0)
            };
            let y = head + 2.5;
            let z = self.depth;
            let side: i32 = (if self.opening.flag(c"swingRight") {
                (-1)
            } else {
                1
            }) * self.exterior;
            self.elevation_box(
                e,
                a,
                y - 0.75,
                a + length0,
                y + 0.75,
                (z + 1.5) * (side as f64),
                (z + 1.9) * (side as f64),
                self.hardware,
            );
            for k in 0..3 {
                self.pin(
                    e,
                    a + 2.0 + (k as f64) * (length0 * 0.5 - 2.0),
                    y,
                    z * (side as f64),
                    (z + 1.5) * (side as f64),
                    0.45,
                );
            }
            for k in 0..2 {
                let edge = if k != 0 { (a + length0) } else { (a - 0.6) };
                self.elevation_box(
                    e,
                    edge,
                    y - 0.4,
                    edge + 0.6,
                    y + 1.6,
                    (z + 1.3) * (side as f64),
                    (z + 2.1) * (side as f64),
                    self.hardware,
                );
            }
        }
        for (i, &d) in leaves.iter().enumerate() {
            let axis = unit(sub(d.b, d.a));
            let mut face: i32 = self.exterior;
            if r.is(c"family", c"barn") {
                face = if self.opening.flag(c"swingRight") {
                    (-1)
                } else {
                    1
                };
            }
            let hinged = r.is(c"family", c"hinged")
                || r.is(c"family", c"double")
                || entry
                || r.is(c"family", c"shower");
            if hinged {
                face = ((if dot(sub(d.closed, d.a), unit(self.wall.direction())) < 0.0 {
                    (-1)
                } else {
                    1
                }) * (if self.opening.flag(c"swingRight") {
                    (-1)
                } else {
                    1
                }));
            }
            let gap = if hinged {
                (if count0 == 2 { 0.12 } else { 0.25 })
            } else {
                0.0
            };
            let width = dist(d.a, d.b) - gap;
            let height = head - d.low - (if hinged { 0.25 } else { 0.0 });
            if width < 0.1 || height < 0.1 {
                continue;
            }
            let mut leaf = elevation(d.a, axis, face, self.base + d.low);
            if hinged {
                leaf = shift_plane(leaf, 0.0, 0.0, -half);
            }
            self.panel_design(leaf, width, height, half);
            self.hardware(leaf, width, height, half, i as i32);
        }
    }

    fn window_panes(&mut self, e: Elevation, inner: &[V]) {
        let r = self.r;
        let sw = clamp(r.num(c"sashWidth"), 0.5, 6.0);
        let hung = r.is(c"family", c"double-hung") || r.is(c"family", c"single-hung");
        let casement = r.is(c"family", c"casement");
        let awning = r.is(c"family", c"awning");
        let hopper = r.is(c"family", c"hopper");
        let arched = r.num(c"rise") > 0.0;
        let panels = OpeningPanels::read(
            self.out.plan(),
            self.style,
            self.wall,
            self.opening,
            r,
            self.exterior,
            true,
        );
        let leaves = panels.as_slice();
        let cells = leaves.len() as i32;
        if leaves.is_empty() {
            self.glazed_panel(e, inner, 0, 0.7, 1.5, self.frame);
            return;
        }
        let angle = if r.flag(c"showOpen3d") {
            ((clamp(r.num(c"openAngle"), 0.0, 90.0) * std::f64::consts::PI) / 180.0)
        } else {
            0.0
        };
        for (i, &l) in leaves.iter().enumerate() {
            let span = dist(l.a, l.b);
            let sash: i32 = if hung {
                (if i % 2 != 0 { 1 } else { (-1) })
            } else {
                0
            };
            let rail = sw
                + (if casement || awning || hopper {
                    0.5
                } else {
                    0.0
                });
            let mut pane = elevation(l.a, sub(l.b, l.a), self.exterior, self.base);
            if awning || hopper {
                pane = tilt_plane(
                    pane,
                    if awning { l.high } else { l.low },
                    if awning { 0.9 } else { (-0.9) },
                    -angle,
                );
            }
            self.sash_panel(
                pane,
                0.0,
                l.low,
                span,
                l.high,
                rail,
                if hung { 1.5 } else { 1.8 },
                sash,
                self.frame,
            );
            if (hung && sash < 0) {
                self.elevation_box(
                    pane,
                    span * 0.5 - 1.2,
                    l.high,
                    span * 0.5 + 1.2,
                    l.high + 0.48,
                    -0.75,
                    0.25,
                    self.hardware,
                );
                for k in 0..2 {
                    let x = if k != 0 { (span - 5.0) } else { 5.0 };
                    if x > 0.8 && x < span - 0.8 {
                        self.elevation_box(
                            pane,
                            x - 0.8,
                            l.low + 0.6,
                            x + 0.8,
                            l.low + 1.4,
                            -1.25,
                            -0.75,
                            self.hardware,
                        );
                    }
                }
            } else if (casement && !(cells == 3 && i == 1)) || awning || hopper {
                let y = if hopper {
                    (l.high - 1.2)
                } else {
                    (l.low + 1.2)
                };
                let x = if casement {
                    fmax(0.5, span - 4.0)
                } else {
                    (span * 0.5)
                };
                self.elevation_box(
                    pane,
                    x - 1.5,
                    y - 0.6,
                    x + 1.5,
                    y + 0.6,
                    -1.55,
                    -0.9,
                    self.hardware,
                );
                self.pin(pane, x, y, -2.2, -1.55, 0.28);
                self.elevation_box(
                    pane,
                    x - 0.3,
                    y - 0.28,
                    x + 2.6,
                    y + 0.28,
                    -2.4,
                    -1.98,
                    self.hardware,
                );
            }
        }
        let frame = clamp(r.num(c"frameWidth"), 0.5, 6.0);
        let columns: i32 = if hung {
            (cells / 2)
        } else {
            (if casement { cells } else { 1 })
        };
        let top = if arched {
            (r.num(c"spring") - 1.0)
        } else {
            (self.height - frame)
        };
        for j in 1..columns {
            let mull = if hung { 2.0 } else { 1.75 };
            let cell = ((self.width - 2.0 * frame) + mull) / (columns as f64);
            let x = (-self.width) * 0.5 + frame + cell * (j as f64);
            self.elevation_box(e, x - mull, frame, x, top, -1.8, 1.8, self.frame);
        }
        if arched {
            self.transom(e, inner, top);
        }
    }

    fn projecting_section(&mut self, e: Elevation, index: i32, count0: i32, length0: f64, h: f64) {
        let r = self.r;
        let garden = r.is(c"family", c"garden");
        let right = index + 1 == count0;
        let jamb = if garden { 0.75 } else { 1.5 };
        let a = if index != 0 { 1.75 } else { 0.5 };
        let c = length0 - (if right { 0.5 } else { 1.75 });
        if c - a < 2.0 || h < 2.0 {
            return;
        }
        let outline: [V; 4] = [
            V { x: a, y: 0.0 },
            V { x: c, y: 0.0 },
            V { x: c, y: h },
            V { x: a, y: h },
        ];
        let mut inner = [V::default(); 4];
        if !inner_profile(&outline, jamb, &mut inner) {
            return;
        }
        self.border(
            e,
            &outline,
            &inner,
            if garden { (-1 as f64) } else { (-1.75) },
            if garden { 1.0 } else { 1.75 },
            self.frame,
            true,
        );
        let style = bay_section_style(r, index, count0);
        let hung = style == c"double-hung" || style == c"window-single-hung";
        let left = inner[0].x;
        let low = inner[0].y;
        let end = inner[2].x;
        let high = inner[2].y;
        let sw = clamp(r.num(c"sashWidth"), 0.5, 6.0);
        if hung {
            let mid = low + (high - low) * clamp(r.num(c"bottomSash"), 20.0, 80.0) * 0.01;
            let pct = if r.flag(c"showOpen3d") {
                clamp(r.num(c"openPct") * 0.01, 0.0, 1.0)
            } else {
                0.0
            };
            let lift = pct * fmax(0.0, fmin(high - mid, mid - low - 2.0 * sw));
            self.sash_panel(
                shift_plane(e, 0.0, 0.0, 0.8),
                left,
                mid - 0.6,
                end,
                high,
                sw,
                1.4,
                1,
                self.frame,
            );
            self.sash_panel(
                shift_plane(e, 0.0, lift, -0.8),
                left,
                low,
                end,
                mid + 0.6,
                sw,
                1.4,
                -1,
                self.frame,
            );
        } else if style == c"window-awning" || style == c"window-casement" {
            let angle = if r.flag(c"showOpen3d") {
                ((clamp(r.num(c"openAngle"), 0.0, 90.0) * std::f64::consts::PI) / 180.0)
            } else {
                0.0
            };
            let panel = if style == c"window-awning" {
                tilt_plane(e, high, 0.9, -angle)
            } else {
                turn_pane(
                    e,
                    if right { end } else { left },
                    if right { (-angle) } else { angle },
                )
            };
            self.sash_panel(panel, left, low, end, high, sw + 0.5, 1.8, 0, self.frame);
            let mid = (left + end) * 0.5;
            self.elevation_box(
                panel,
                mid - 1.25,
                low + 0.7,
                mid + 1.25,
                low + 1.7,
                -1.5,
                -0.9,
                self.hardware,
            );
        } else {
            self.glazed_panel(e, &inner, 0, 0.35, 1.1, self.frame);
        }
    }

    fn projecting_window(&mut self, e: Elevation, profile: &BayProfile) {
        let points = profile.stations();
        let n = profile.sections();
        if points.len() + 2 > 16 || points.len() != n as usize + 1 {
            return;
        }
        let h = self.height;
        let depth = self.depth;
        let mut max0 = 0.0;
        let garden = self.r.is(c"family", c"garden");
        let horizontal = Elevation {
            at: e.at,
            x: e.x,
            y: e.z,
            z: e.y,
        };
        let mut footprint0: [V; 16] = [V::default(); 16];
        let mut roof: [V; 16] = [V::default(); 16];
        for (i, &point) in points.iter().enumerate() {
            max0 = fmax(max0, point.y);
            footprint0[i] = v(point.x, point.y + depth);
            roof[i] = if i == 0 {
                v(point.x - 3., depth)
            } else if i + 1 == points.len() {
                v(point.x + 3., depth)
            } else {
                let n0 = perp(unit(sub(point, points[i - 1])));
                let n1 = perp(unit(sub(points[i + 1], point)));
                let u = unit(add(n0, n1));
                add(footprint0[i], mul(u, 3.25 / fmax(0.4, dot(u, n0))))
            };
        }
        footprint0[(n + 1) as usize] = v(self.width * 0.5, -depth);
        footprint0[(n + 2) as usize] = v((-self.width) * 0.5, -depth);
        self.profile_solid(
            horizontal,
            &footprint0[..(n + 3) as usize],
            -1.5,
            0.0,
            self.trim,
            false,
        );
        if !garden {
            self.profile_solid(
                horizontal,
                &footprint0[..(n + 3) as usize],
                h - 0.75,
                h,
                self.trim,
                false,
            );
        }
        for i in 0..n {
            let at0 = footprint0[i as usize];
            let span = sub(footprint0[(i + 1) as usize], at0);
            if length(span) < 0.1 {
                continue;
            }
            let section = turn_pane(
                shift_plane(e, at0.x, 0.0, at0.y),
                0.0,
                atan2(span.y, span.x),
            );
            self.projecting_section(
                section,
                i,
                n,
                length(span),
                if garden { (h - 2.0) } else { h },
            );
            if i != 0 {
                let t = if garden { 0.9 } else { 1.6 };
                self.elevation_box(
                    e,
                    at0.x - t,
                    0.0,
                    at0.x + t,
                    h,
                    at0.y - t,
                    at0.y + t,
                    self.frame,
                );
            }
        }
        if garden {
            self.profile_solid(
                horizontal,
                &footprint0[..(n + 1) as usize],
                h * 0.48,
                h * 0.48 + 0.3,
                self.glass,
                self.transparent,
            );
            let left = (-self.width) * 0.5;
            let right = -left;
            let a = location(e, left, h + 1.0, depth);
            let c = location(e, right, h + 1.0, depth);
            let d = location(e, right, h - 2.0, depth + max0);
            let f = location(e, left, h - 2.0, depth + max0);
            for face in quad_triangles(a, c, d, f) {
                self.out.face(face, self.glass, self.transparent);
            }
            self.out.face(
                [a, f, location(e, left, h - 2.0, depth)],
                self.glass,
                self.transparent,
            );
            self.out.face(
                [c, location(e, right, h - 2.0, depth), d],
                self.glass,
                self.transparent,
            );
            self.out.cylinder([a, f], [0.65, 0.65], 8, self.frame);
            self.out.cylinder([c, d], [0.65, 0.65], 8, self.frame);
            self.out.cylinder([d, f], [0.65, 0.65], 8, self.frame);
        } else {
            let skirt = fmin(12.0, self.opening.num(c"sill"));
            if skirt > 1.5 {
                let paint = self.part_color(c"skirt", c"trim-white", 15526367u32);
                self.profile_solid(
                    horizontal,
                    &footprint0[..(n + 1) as usize],
                    -skirt,
                    -1.5,
                    paint,
                    false,
                );
            }
            let mat = self.part_color(c"roof", c"roof-shingle-charcoal", 5592660u32);
            self.profile_solid(
                horizontal,
                &roof[..(n + 1) as usize],
                h,
                h + 2.5,
                self.trim,
                false,
            );
            let at0 = h + 2.5;
            let room = self.wall.num(c"height") - self.opening.num(c"sill") - at0 - 1.0;
            let top = at0 + fmax(2.0, fmin((max0 + 3.25) * 0.5, room));
            for i in 0..n {
                let a = location(e, roof[i as usize].x, at0, roof[i as usize].y);
                let c = location(e, roof[(i + 1) as usize].x, at0, roof[(i + 1) as usize].y);
                let t0 = location(e, roof[i as usize].x, top, depth);
                let t1 = location(e, roof[(i + 1) as usize].x, top, depth);
                if i == 0 {
                    self.out.triangle(a, c, t1, mat);
                } else if i + 1 == n {
                    self.out.triangle(a, c, t0, mat);
                } else {
                    self.out.quad(a, c, t1, t0, mat);
                }
            }
        }
    }

    fn shutters(&mut self, e: Elevation) {
        let shutter = self.r.field(c"shutters");
        if !self.window || shutter.is(c"style", c"none") || shutter.text(c"style").is_empty() {
            return;
        }
        let w = clamp(
            if shutter.num(c"width") > 0.0 {
                shutter.num(c"width")
            } else {
                (self.width * 0.5)
            },
            0.1,
            48.0,
        );
        let h = self.height;
        let z = self.depth + 1.0;
        let paint = self.part_color(c"shutter", c"shutter-paint", 3952720u32);
        for i in 0..2 {
            let a = ((if i != 0 { 1 } else { (-1) }) as f64) * (self.width * 0.5 + 4.0)
                - (if i != 0 { 0.0 } else { w });
            let end = a + w;
            if shutter.is(c"style", c"board") {
                for k in 0..3 {
                    self.elevation_box(
                        e,
                        a + (w * (k as f64)) / 3.0 + 0.07,
                        0.0,
                        (a + (w * ((k + 1) as f64)) / 3.0) - 0.07,
                        h,
                        z,
                        z + 1.0,
                        paint,
                    );
                }
                for k in 0..2 {
                    self.elevation_box(
                        e,
                        a,
                        h * (if k != 0 { 0.8 } else { 0.2 }) - 1.5,
                        end,
                        h * (if k != 0 { 0.8 } else { 0.2 }) + 1.5,
                        z + 1.0,
                        z + 1.7,
                        paint,
                    );
                }
            } else {
                let rail = fmin(2.0, w * 0.22);
                self.elevation_box(e, a, 0.0, a + rail, h, z, z + 1.4, paint);
                self.elevation_box(e, end - rail, 0.0, end, h, z, z + 1.4, paint);
                for k in 0..3 {
                    let y = (k as f64) * (h - rail) * 0.5;
                    self.elevation_box(e, a + rail, y, end - rail, y + rail, z, z + 1.4, paint);
                    if k == 2 {
                        continue;
                    }
                    let hi = y + (h - rail) * 0.5;
                    if shutter.is(c"style", c"louvered") {
                        let count0: i32 = clamp(ceil((hi - y) / 1.85), 1.0, 96.0) as i32;
                        for j in 0..count0 {
                            let space = (hi - y - rail) / (count0 as f64);
                            let mid = y + rail + ((j as f64) + 0.5) * space;
                            let blade = tilt_plane(e, mid, z + 0.7, (-std::f64::consts::PI) / 6.0);
                            self.elevation_box(
                                blade,
                                a + rail,
                                mid - space * 0.55,
                                end - rail,
                                mid + space * 0.55,
                                z + 0.57,
                                z + 0.83,
                                paint,
                            );
                        }
                    } else {
                        self.elevation_box(
                            e,
                            a + rail,
                            y + rail,
                            end - rail,
                            hi,
                            z + 0.2,
                            z + 0.9,
                            paint,
                        );
                        self.elevation_box(
                            e,
                            a + rail + 0.75,
                            y + rail + 0.75,
                            end - rail - 0.75,
                            hi - 0.75,
                            z + 0.9,
                            z + 1.2,
                            paint,
                        );
                    }
                }
            }
        }
    }

    fn coverings(&mut self, e: Elevation) {
        if !layer_visible(self.out.plan(), c"window-treatments", true) {
            return;
        }
        let own = self.opening.field(c"treatments");
        if [c"blinds", c"curtains"]
            .iter()
            .any(|key| !matches!(own.text(key).to_bytes(), b"" | b"none"))
        {
            draw_treatments(
                &mut self.out,
                self.lookup.library,
                self.wall,
                self.base,
                self.exterior,
            );
            return;
        }
        let t = self.r.field(c"treatment");
        if t.text(c"kind").is_empty() || t.is(c"kind", c"none") {
            return;
        }
        let x = self.width * 0.5;
        let h = self.height;
        let z = (-self.depth) - 3.0;
        let paint = self.part_color(
            c"treatment",
            c"",
            parse_color(t.text(c"color").to_bytes(), true).unwrap_or(15327956u32),
        );
        if t.is(c"kind", c"blinds") {
            let rows: i32 = clamp(ceil(h / 2.0), 1.0, 180.0) as i32;
            for i in 0..rows {
                let y = (h * ((i as f64) + 0.5)) / (rows as f64);
                self.elevation_box(
                    tilt_plane(e, y, z, 0.65),
                    -x,
                    y - 0.92,
                    x,
                    y + 0.92,
                    z - 0.13,
                    z + 0.13,
                    paint,
                );
            }
        } else if t.is(c"kind", c"shade") {
            self.elevation_box(e, -x, h * 0.35, x, h, z - 0.1, z + 0.1, paint);
        } else {
            if !t.is(c"kind", c"valance") {
                self.out.cylinder(
                    [
                        location(e, (-x) - 4.0, h + 4.0, z),
                        location(e, x + 4.0, h + 4.0, z),
                    ],
                    [0.6, 0.6],
                    12,
                    self.hardware,
                );
                for k in [-1, 1] {
                    for i in 0..24 {
                        let a = x - ((i as f64) * x) / 48.0;
                        let u = x - (((i + 1) as f64) * x) / 48.0;
                        let mut slat: [V; 4] = [
                            V {
                                x: (k as f64) * a,
                                y: z,
                            },
                            V {
                                x: (k as f64) * u,
                                y: z + 0.68,
                            },
                            V {
                                x: (k as f64) * u,
                                y: z + 0.83,
                            },
                            V {
                                x: (k as f64) * a,
                                y: z + 0.15,
                            },
                        ];
                        if i % 2 != 0 {
                            slat[0].y += 0.68;
                            slat[1].y -= 0.68;
                            slat[2].y -= 0.68;
                            slat[3].y += 0.68;
                        }
                        let horizontal = Elevation {
                            at: e.at,
                            x: e.x,
                            y: e.z,
                            z: e.y,
                        };
                        self.profile_solid(
                            horizontal,
                            &slat,
                            -fmin(4.0, self.opening.num(c"sill")),
                            h + 4.0,
                            paint,
                            false,
                        );
                    }
                }
            }
            if !t.is(c"kind", c"curtains") {
                self.elevation_box(e, (-x) - 3.0, h - 8.0, x + 3.0, h + 4.0, z - 1.5, z, paint);
            }
        }
    }

    fn draw(mut self) {
        self.opening_colors();
        let e = elevation(
            self.wall.along(self.opening.num(c"offset")),
            self.wall.direction(),
            self.exterior,
            self.base,
        );
        let mut outline = [V::default(); MAX_PANE_POINTS];
        let mut inner = [V::default(); MAX_PANE_POINTS];
        let count = pane_outline(
            self.style.text(c"shape"),
            self.r.text(c"arch"),
            self.width,
            self.height,
            self.r.num(c"rise"),
            &mut outline,
        );
        if count < 3 {
            return;
        }
        let outline = &outline[..count];
        let inner = &mut inner[..count];
        let profile = BayProfile::read(self.opening, self.r);
        let jamb = if self.window {
            self.r.number(c"frameWidth", 1.5)
        } else {
            match self.r.text(c"family").to_bytes() {
                b"shower" => 1.,
                b"sliding" => 1.5,
                _ => 0.75,
            }
        };
        self.arch_fill(e, outline);
        self.surround_opening(
            e,
            outline,
            inner,
            clamp(jamb, 0.01, self.width.min(self.height) * 0.24),
        );
        if let Some(profile) = profile {
            self.projecting_window(e, &profile);
        } else if self.door {
            self.doors(e, inner);
        } else if self.window
            && !matches!(
                self.r.text(c"family").to_bytes(),
                b"niche" | b"pass-through"
            )
        {
            self.window_panes(e, inner);
        }
        self.shutters(e);
        self.coverings(e);
    }
}

fn unit_model(
    mut out: SceneOutput<'_>,
    wall: PlanRef<'_>,
    sill: f64,
    parts: PlanRef<'_>,
    mut render: impl FnMut(PlanRef<'_>, f64),
) {
    let opening = out.owner();
    let base = sill - opening.num(c"sill");
    let height = sill + opening.num(c"height");
    let thickness = wall.num(c"thickness");
    let frame = out.surface(c"frame", c"trim-white", 15328475);
    for (i, part) in parts.children().enumerate() {
        let center = part.num(c"offset");
        let half = part.num(c"width") * 0.5;
        let a = wall.along(center - half);
        let b = wall.along(center + half);
        let bottom = base + part.num(c"sill");
        let top = bottom + part.num(c"height");
        out.bar(a, b, thickness, sill, bottom, frame);
        out.bar(a, b, thickness, top, height, frame);
        if i != 0 {
            out.bar(
                wall.along(center - half - 2.),
                a,
                thickness + 0.25,
                sill,
                height,
                frame,
            );
        }
        render(part, bottom);
    }
}

/// # Safety
/// Run with the scene_build contract. The drawing, wall, opening and
/// detected graph stay readable across every triangle callback. The wall
/// and material owner (or its permanent proxy) must outlive the book.
#[no_mangle]
pub unsafe extern "C" fn opening_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64) {
    if s.is_null() || o.is_null() || w.is_null() {
        return;
    }
    let (out, wall) = unsafe { (SceneOutput::bind(s, o), PlanRef::from_raw(w)) };
    let opening = out.owner();
    if opening.num(c"width") <= 0.01 || opening.num(c"height") <= 0.01 {
        return;
    }
    if let Some(parts) = joined_openings(opening) {
        // Copies of unit components are owned only by this invocation.
        // Material entries must keep the parent even after the parts drop.
        let mut part_scene = unsafe { *s };
        if part_scene.proxy.is_null() {
            part_scene.proxy = o;
        }
        unit_model(out, wall, sill, parts.view(), |part, bottom| {
            // SAFETY: joined_openings removes nested units. The part and
            // scene copy live through this synchronous pass with a proxy.
            unsafe { opening_model(&raw mut part_scene, part.as_ptr().cast_mut(), w, bottom) };
        });
        return;
    }
    let (lookup, sides, mut wall_scene) = unsafe {
        (
            SurfaceLookup::read((*s).lib, (*s).plan),
            read_opening_sides((*s).lib, (*s).plan, (*s).faces, w, o),
            *s,
        )
    };
    let style = catalog_definition(lookup.library, opening);
    let details = resolved_opening(out.plan().settings(), style, opening);
    let component = !wall_scene.proxy.is_null() && wall_scene.proxy != o;
    // Wall finishes belong to the permanent wall, even for a component.
    // Only a single material lookup accesses the shared book at a time.
    wall_scene.proxy = null_mut();
    let wall_out = unsafe { SceneOutput::local(&mut wall_scene, w) };
    OpeningBuild {
        out,
        wall_out,
        lookup,
        opening,
        style,
        r: details.view(),
        wall,
        component,
        width: opening.num(c"width"),
        height: opening.num(c"height"),
        base: sill,
        depth: wall.num(c"thickness") * 0.5,
        exterior: sides.direction,
        outside: sides.exterior,
        door: opening.is(c"kind", c"door"),
        window: opening.is(c"kind", c"window"),
        transparent: false,
        frame: 0,
        trim: 0,
        leaf: 0,
        hardware: 0,
        glass: 0,
        plaster: 0,
    }
    .draw();
}
