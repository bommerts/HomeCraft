use crate::*;
struct Casework<'a> {
    cab: CabinetUnit<'a>,
    base: f64,
    box_: u32,
    door: u32,
    pull: u32,
    glass: u32,
    steel: u32,
}
#[derive(Copy, Clone)]
struct Panel {
    pub a: V,
    pub u: V,
    pub n: V,
    pub width: f64,
    pub lo: f64,
    pub hi: f64,
}
fn lift(v0: V, z: f64) -> V3 {
    return V3 {
        x: v0.x,
        y: z,
        z: v0.y,
    };
}

fn case_finish(
    s: &mut SceneOutput<'_>,
    unit: CabinetUnit<'_>,
    slot: &std::ffi::CStr,
    fallback: u32,
) -> u32 {
    s.surface(slot, unit.lookup.cabinet(unit.item, slot), fallback)
}
impl Casework<'_> {
    fn measure(&self, key: &std::ffi::CStr, fallback: f64) -> f64 {
        self.cab.setting(key).as_number(fallback)
    }
    fn feature(&self, key: &std::ffi::CStr) -> bool {
        let value = self.cab.setting(key);
        value.kind() == J_BOOL && value.scalar_number() != 0.
    }
}

fn face_xy(p: Panel, x: f64, y: f64) -> V {
    return add(p.a, add(mul(p.u, x), mul(p.n, y)));
}

fn panel_box(
    s: &mut SceneOutput<'_>,
    p: Panel,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if x1 - x0 < 0.001 || y1 - y0 < 0.001 || hi - lo < 0.001 {
        return;
    }
    let q: [V; 4] = [
        face_xy(p, x0, y0),
        face_xy(p, x1, y0),
        face_xy(p, x1, y1),
        face_xy(p, x0, y1),
    ];
    s.block(q, lo, hi, rgb);
}

fn surround(s: &mut SceneOutput<'_>, p: Panel, rail: f64, back: f64, front: f64, rgb: u32) {
    panel_box(s, p, 0.0, rail, back, front, p.lo, p.hi, rgb);
    panel_box(s, p, p.width - rail, p.width, back, front, p.lo, p.hi, rgb);
    panel_box(
        s,
        p,
        rail,
        p.width - rail,
        back,
        front,
        p.lo,
        p.lo + rail,
        rgb,
    );
    panel_box(
        s,
        p,
        rail,
        p.width - rail,
        back,
        front,
        p.hi - rail,
        p.hi,
        rgb,
    );
}

fn handle(s: &mut SceneOutput<'_>, m: &Casework<'_>, p: Panel, face: CabinetPanel<'_>, oven: bool) {
    let key = if oven {
        c"bar"
    } else {
        m.cab.setting(c"hardware").as_text()
    };
    if key == c"none" || p.width < 1.0 || p.hi - p.lo < 1.0 {
        return;
    }
    let door: bool = face.kind == c"door";
    let off: f64 = fmin(1.5, p.width * 0.25);
    let side: f64 = if door {
        (if face.left { (p.width - off) } else { off })
    } else {
        (p.width * 0.5)
    };
    let t: f64 = fmin(3.75, (p.hi - p.lo) * 0.5);
    let h: f64 = if door {
        (if face.low_pull {
            (p.lo + t)
        } else {
            (p.hi - t)
        })
    } else {
        (if oven {
            (p.hi - 2.5)
        } else {
            ((p.lo + p.hi) * 0.5)
        })
    };
    let center: V = face_xy(p, side, 1.25);
    if key == c"knob" || (door && key == c"cup") {
        s.cylinder(
            [lift(face_xy(p, side, 0.65), h), lift(center, h)],
            [0.2, 0.25],
            8,
            m.pull,
        );
        s.cylinder(
            [lift(center, h), lift(face_xy(p, side, 1.65), h)],
            [0.6, 0.54],
            12,
            m.pull,
        );
        return;
    }
    let half: f64 = if oven {
        (p.width * 0.39)
    } else {
        fmin(2.8, (if door { (p.hi - p.lo) } else { p.width }) * 0.37)
    };
    if key == c"cup" {
        panel_box(
            s,
            p,
            side - half,
            side + half,
            0.75,
            1.85,
            h,
            h + 0.8,
            m.pull,
        );
        return;
    }
    let r: f64 = if oven { 0.45 } else { 0.2 };
    let space: f64 = if oven { 2.25 } else { 1.8 };
    let mut ends: [V3; 2] = [V3::default(); 2];
    for (end, sign) in ends.iter_mut().zip([-1., 1.]) {
        let x: f64 = side + (if door { 0.0 } else { (sign * half) });
        let z: f64 = h + (if door { (sign * half) } else { 0.0 });
        *end = lift(face_xy(p, x, space), z);
        s.cylinder([lift(face_xy(p, x, 0.68), z), *end], [r, r], 8, m.pull);
    }
    s.cylinder(ends, [r, r], 10, m.pull);
}

fn door_bevel(
    s: &mut SceneOutput<'_>,
    m: &Casework<'_>,
    p: Panel,
    edge: f64,
    depth: f64,
    inner: f64,
    inset: f64,
) {
    let width: f64 = p.width;
    let height: f64 = p.hi - p.lo;
    let mut start: [V3; 4] = [V3::default(); 4];
    let mut end: [V3; 4] = [V3::default(); 4];
    for i in 0..4 {
        let right: bool = i == 1 || i == 2;
        start[i as usize] = lift(
            face_xy(p, if right { (width - edge) } else { edge }, depth),
            p.lo + (if i >= 2 { (height - edge) } else { edge }),
        );
        end[i as usize] = lift(
            face_xy(p, if right { (width - inner) } else { inner }, inset),
            p.lo + (if i >= 2 { (height - inner) } else { inner }),
        );
    }
    for i in 0..4 {
        s.quad(
            start[i as usize],
            start[((i + 1) % 4) as usize],
            end[((i + 1) % 4) as usize],
            end[i as usize],
            m.door,
        );
    }
}

fn front(s: &mut SceneOutput<'_>, m: &Casework<'_>, face: CabinetPanel<'_>) {
    let c: Cabinet = m.cab.body;
    let door: bool = face.kind == c"door";
    let drawer: bool = face.kind == c"drawer";
    let oven: bool = face.kind == c"appliance";
    let panel: bool = face.kind == c"panel";
    let framed = m.cab.setting(c"construction").as_text() == c"framed";
    let overlay = if framed {
        m.cab.setting(c"overlay").as_text()
    } else {
        c"full"
    };
    let mut w: f64 = dist(face.a, face.b);
    let h: f64 = face.top - face.bottom;
    let stile: f64 = clamp(m.measure(c"stile", 1.5), 0.5, 4.0);
    let axis: V = unit(sub(face.b, face.a));
    let mut normal: V = perp(axis);
    if cross(c.u, c.d) < 0.
        && !(m.cab.kind == c"corner" && !m.cab.props.is(c"cornerType", c"blind"))
        && !matches!(m.cab.kind.to_bytes(), b"wall-corner" | b"end")
    {
        normal = mul(normal, -1i32 as f64);
    }
    let mut p: Panel = Panel {
        a: face.a,
        u: axis,
        n: normal,
        width: w,
        lo: face.bottom + m.base,
        hi: face.top + m.base,
    };
    if face.kind == c"apron" {
        let sink = case_finish(s, m.cab, c"sink", 15395562);
        panel_box(s, p, 0.0, w, -0.6, 1.4, p.lo, p.hi + c.thick, sink);
        return;
    }
    if framed && !panel && !c.filler {
        surround(
            s,
            p,
            fmin(stile * 0.5, 0.45 * fmin(w, h)),
            -1.5,
            -0.75,
            m.box_,
        );
    }
    if face.kind == c"opening" || (face.style == c"open" && door) {
        return;
    }
    let mut margin: f64 = clamp(m.measure(c"reveal", 0.125), 0.0, 1.0) * 0.5;
    let inset: bool = overlay == c"inset";
    if inset {
        margin += stile * 0.5;
    }
    if overlay == c"traditional" {
        margin += fmax(0.0, stile * 0.5 - m.measure(c"overlap", 0.5));
    }
    margin = fmin(margin, fmin(w, h) * 0.4);
    p.a = face_xy(
        p,
        margin,
        if face.outside {
            0.0
        } else {
            (if inset { (-1.5) } else { (-0.75) })
        },
    );
    w -= 2. * margin;
    p.width = w;
    p.lo += margin;
    p.hi -= margin;
    if door && m.cab.props.flag(c"openDoors") {
        let angle: f64 = (((clamp(m.cab.props.number(c"swingAngle", 90.0), 0.0, 180.0)
            * 3.141592653589793)
            / 180.0)
            * ((if face.left { 1 } else { (-1i32) }) as f64)
            * ((if cross(p.u, p.n) < 0.0 { (-1i32) } else { 1 }) as f64));
        let hinge: V = face_xy(p, if face.left { 0.0 } else { w }, 0.75);
        p.a = add(hinge, rotate(sub(p.a, hinge), angle));
        p.u = rotate(p.u, angle);
        p.n = rotate(p.n, angle);
    }
    if drawer && m.cab.props.flag(c"openDrawers") {
        let travel: f64 = fmax(1.0, c.depth - 4.0);
        p.a = face_xy(p, 0.0, travel * 0.75);
        panel_box(
            s,
            p,
            0.45,
            w - 0.45,
            -travel,
            0.0,
            p.lo + 0.25,
            p.lo + 0.65,
            m.box_,
        );
        panel_box(
            s,
            p,
            0.45,
            0.95,
            -travel,
            0.0,
            p.lo + 0.65,
            p.hi - 0.85,
            m.box_,
        );
        panel_box(
            s,
            p,
            w - 0.95,
            w - 0.45,
            -travel,
            0.0,
            p.lo + 0.65,
            p.hi - 0.85,
            m.box_,
        );
        panel_box(
            s,
            p,
            0.95,
            w - 0.95,
            -travel,
            (-travel) + 0.5,
            p.lo + 0.65,
            p.hi - 0.85,
            m.box_,
        );
    }
    let glass: bool = face.style == c"glass";
    let raised: bool = face.style == c"raised";
    let rail: f64 = fmin(2.25, 0.28 * fmin(w, p.hi - p.lo));
    if oven {
        panel_box(s, p, 0.0, w, -1i32 as f64, 0.75, p.lo, p.hi, m.steel);
        panel_box(
            s,
            p,
            rail,
            w - rail,
            0.75,
            0.85,
            p.lo + rail,
            p.hi - rail * 1.7,
            2303785u32,
        );
    } else if (glass || raised || face.style == c"shaker")
        && !c.filler
        && w >= 5.0
        && p.hi - p.lo >= ((if drawer { 7 } else { 5 }) as f64)
    {
        surround(s, p, rail, 0.0, 0.75, m.door);
        let span: f64 = fmin(w, p.hi - p.lo) - 2.0 * rail;
        let inner: f64 = rail + fmin(if glass { 0.2 } else { 0.3 }, span / 6.0);
        door_bevel(s, m, p, rail, 0.75, inner, if glass { 0.5 } else { 0.25 });
        if glass {
            panel_box(
                s,
                p,
                rail,
                w - rail,
                0.3,
                0.42,
                p.lo + rail,
                p.hi - rail,
                m.glass,
            );
        } else {
            panel_box(
                s,
                p,
                inner,
                w - inner,
                0.0,
                0.25,
                p.lo + inner,
                p.hi - inner,
                m.door,
            );
            if raised {
                let ridge: f64 = inner + fmin(1.75, span * 0.25);
                door_bevel(s, m, p, inner, 0.25, ridge, 0.63);
                panel_box(
                    s,
                    p,
                    ridge,
                    w - ridge,
                    0.25,
                    0.63,
                    p.lo + ridge,
                    p.hi - ridge,
                    m.door,
                );
            }
        }
    } else {
        panel_box(s, p, 0.0, w, 0.0, 0.75, p.lo, p.hi, m.door);
    }
    if door || drawer || oven {
        handle(s, m, p, face, oven);
    }
}

fn rod(s: &mut SceneOutput<'_>, a: V3, b: V3, r: f64, rgb: u32) {
    s.cylinder([a, b], [r, r], 12, rgb);
}

fn faucet(s: &mut SceneOutput<'_>, m: &Casework<'_>, b: Basin, z: f64) {
    let c: Cabinet = m.cab.body;
    let base: V = cabinet_xy(c, b.faucet.x, b.faucet.y);
    let rgb: u32 = case_finish(s, m.cab, c"faucet", 11713732u32);
    let arch: f64 = (if c.vanity { 2 } else { 3 }) as f64;
    let h: f64 = (if c.vanity && !b.vessel { 3 } else { 9 }) as f64;
    rod(s, lift(base, z), lift(base, z + 0.4), 1.15, rgb);
    rod(s, lift(base, z + 0.4), lift(base, z + h), 0.56, rgb);
    let mut last: V3 = lift(base, z + h);
    for i in 1..=10 {
        let a: f64 = (3.141592653589793 * (i as f64)) / 10.0;
        let q: V3 = lift(
            add(base, mul(c.d, arch * (1.0 - cos(a)))),
            z + h + arch * sin(a),
        );
        rod(s, last, q, 0.4, rgb);
        last = q;
    }
    rod(
        s,
        last,
        plus(
            last,
            V3 {
                x: 0.0,
                y: -1i32 as f64,
                z: 0.0,
            },
        ),
        0.48,
        rgb,
    );
    rod(
        s,
        lift(base, z + 1.5),
        lift(add(base, mul(c.u, 2.5)), z + 2.25),
        0.21,
        rgb,
    );
}

fn basin(s: &mut SceneOutput<'_>, m: &Casework<'_>, b: Basin) {
    let c = m.cab.body;
    let z = m.base + c.height + c.thick;
    if b.cooktop {
        let rgb = case_finish(s, m.cab, c"cooktop", 1382684);
        let ring = basin_ring(c, b, 0.);
        s.solid(
            &outline_points(ring.view()),
            z - 0.75,
            z + 0.25,
            rgb,
            PlanRef::empty(),
        );
        for i in 0..4 {
            let q = cabinet_xy(
                c,
                b.center.x + (if i & 1 != 0 { 1. } else { -1. }) * b.w * 0.25,
                b.center.y + (if i & 2 != 0 { 1. } else { -1. }) * b.d * 0.23,
            );
            let r = fmin(b.w, b.d) * if i == 2 { 0.19 } else { 0.16 };
            rod(s, lift(q, z + 0.25), lift(q, z + 0.32), r, 7370104);
            rod(s, lift(q, z + 0.32), lift(q, z + 0.34), r - 0.15, rgb);
        }
        return;
    }
    let sink = case_finish(s, m.cab, c"sink", 10265511);
    let center = cabinet_xy(c, b.center.x, b.center.y);
    let top = z + if b.vessel { b.depth } else { 0.12 };
    let bottom = top - b.depth;
    let outer = outline_points(basin_ring(c, b, if b.apron { 0.05 } else { 0.75 }).view());
    let mut cuts = json::Owned::empty_array();
    cuts.edit().append_owned(basin_ring(c, b, 0.));
    s.solid(&outer, top - 0.45, top, sink, cuts.view());
    let width = if b.vessel { 0.62 } else { 0.86 };
    let inner = outline_points(cuts.view().at(0));
    let mut floor = Vec::with_capacity(inner.len());
    for (i, (&a, &d)) in inner.iter().zip(inner.iter().cycle().skip(1)).enumerate() {
        let x = add(center, mul(sub(a, center), width));
        let y = add(center, mul(sub(d, center), width));
        floor.push(x);
        s.quad(
            lift(a, top),
            lift(d, top),
            lift(y, bottom),
            lift(x, bottom),
            sink,
        );
        if b.vessel && !outer.is_empty() {
            let e = outer.get(i).copied().unwrap_or_default();
            let f = outer[(i + 1) % outer.len()];
            s.quad(
                lift(f, top),
                lift(e, top),
                lift(x, bottom),
                lift(y, bottom),
                sink,
            );
        }
    }
    s.solid(&floor, bottom - 0.4, bottom, sink, PlanRef::empty());
    rod(
        s,
        lift(center, bottom),
        lift(center, bottom + 0.06),
        0.8,
        m.steel,
    );
    if b.show_faucet {
        faucet(s, m, b, z);
    }
}

fn shelf(s: &mut SceneOutput<'_>, f: Footprint, low: f64, high: f64, inset: f64, rgb: u32) {
    let original = f.corners();
    let mut shifted = [V::default(); 16];
    let pts = if inset > 0. && offset_outline(original, inset, &mut shifted[..original.len()]) {
        &shifted[..original.len()]
    } else {
        original
    };
    s.solid(pts, low, high, rgb, PlanRef::empty());
}

// Coordinates use the front plane of a cabinet or of the filler beside it.

fn cabinet_trim(
    s: &mut SceneOutput<'_>,
    m: &Casework<'_>,
    p: Panel,
    ends: CabinetEnds,
    back: f64,
    front: f64,
    toe: f64,
    left: f64,
    right: f64,
) {
    let c: Cabinet = m.cab.body;
    let z: f64 = m.base;
    let h: f64 = z + c.height;
    let w: f64 = p.width;
    if m.cab.kind == c"fridge" || m.cab.kind == c"partition" || m.cab.kind == c"shelf" {
        return;
    }
    if (c.wall || m.cab.spec.text(c"family") == c"tall") && m.feature(c"crown") {
        for [start, end, out] in [[0., 1.25, 0.6], [1.25, 2.5, 1.5], [2.5, 3.25, 2.4]] {
            let lo = h + start;
            let hi = h + end;
            panel_box(
                s,
                p,
                if ends.left { (-out) } else { 0.0 },
                if ends.right { (w + out) } else { w },
                front - 0.01,
                front + out,
                lo,
                hi,
                m.door,
            );
            if ends.left {
                panel_box(s, p, -out, 0.0, back, front, lo, hi, m.door);
            }
            if ends.right {
                panel_box(s, p, w, w + out, back, front, lo, hi, m.door);
            }
        }
    }
    if c.wall && m.feature(c"lightRail") {
        panel_box(
            s,
            p,
            if ends.left { (-0.25) } else { 0.0 },
            if ends.right { (w + 0.25) } else { w },
            front - 0.75,
            front + 0.25,
            z - 1.25,
            z,
            m.door,
        );
        if ends.left {
            panel_box(
                s,
                p,
                -0.25,
                0.5,
                back + 0.5,
                front - 0.75,
                z - 1.25,
                z,
                m.door,
            );
        }
        if ends.right {
            panel_box(
                s,
                p,
                w - 0.5,
                w + 0.25,
                back + 0.5,
                front - 0.75,
                z - 1.25,
                z,
                m.door,
            );
        }
    }
    if !c.wall && m.feature(c"baseMolding") {
        let y: f64 = if c.toe > 0.0 { toe } else { front };
        let top: f64 = z + fmin(if c.toe > 0.0 { c.toe } else { c.height }, 3.25);
        panel_box(
            s,
            p,
            if ends.left { (left - 0.5) } else { 0.0 },
            if ends.right { (right + 0.5) } else { w },
            y,
            y + 0.5,
            z,
            top,
            m.door,
        );
        if ends.left {
            panel_box(s, p, left - 0.5, left, back, y, z, top, m.door);
        }
        if ends.right {
            panel_box(s, p, right, right + 0.5, back, y, z, top, m.door);
        }
    }
}

fn carcass(s: &mut SceneOutput<'_>, m: &Casework<'_>) {
    let c: Cabinet = m.cab.body;
    let w: f64 = c.width * 0.5;
    let d: f64 = c.depth * 0.5;
    let z: f64 = m.base;
    let h: f64 = z + c.height;
    let mut low: f64 = z + c.toe;
    let board: f64 = fmin(0.75, 0.25 * fmin(c.width, c.depth));
    let f = m.cab.outline(false);
    let box_: Panel = Panel {
        a: c.center,
        u: c.u,
        n: c.d,
        width: c.width,
        lo: low,
        hi: h,
    };
    let rect: bool = f.n == 4 && !(m.cab.kind == c"end");
    let back: f64 = (-d) + c.seat;
    let ends = m.cab.exposed();
    let recess: f64 = if m.cab.props.flag(c"flatSides") || c.filler {
        0.0
    } else {
        fmin(c.recess, w * 0.8)
    };
    let left: f64 = if ends.left { recess } else { 0.0 };
    let right: f64 = c.width - (if ends.right { recess } else { 0.0 });
    let toe_face: f64 = fmax(back + 0.05, d - 0.75 - c.recess);
    if c.toe > 0.0 {
        if rect {
            panel_box(
                s,
                box_,
                (-w) + left,
                (-w) + right,
                back + (if c.island { c.recess } else { 0.0 }),
                toe_face,
                z,
                low,
                m.box_,
            );
        } else {
            shelf(s, f, z, low, c.recess, m.box_);
        }
    }
    let mut trim: Panel = box_;
    trim.a = cabinet_xy(c, -w, 0.0);
    cabinet_trim(s, m, trim, ends, back, d, toe_face, left, right);
    if m.cab.kind == c"shelf" || m.cab.kind == c"partition" || c.filler {
        shelf(s, f, low, h, 0.0, m.box_);
        return;
    }
    if m.cab.kind == c"fridge" {
        low = fmax(z, h - clamp(c.height - 66.0, 12.0, 18.0));
    }
    let sinks = !m.cab.basins().as_slice().is_empty();
    if rect {
        let fridge: bool = m.cab.kind == c"fridge";
        let side: f64 = if fridge {
            clamp(m.cab.props.number(c"panel", 1.5), 0.5, fmin(3.0, w * 0.5))
        } else {
            board
        };
        panel_box(
            s,
            box_,
            -w,
            (-w) + side,
            back,
            d - 0.75,
            if fridge { z } else { low },
            h,
            m.box_,
        );
        panel_box(
            s,
            box_,
            w - side,
            w,
            back,
            d - 0.75,
            if fridge { z } else { low },
            h,
            m.box_,
        );
        panel_box(
            s,
            box_,
            (-w) + side,
            w - side,
            back,
            back + 0.5,
            low,
            h,
            m.box_,
        );
        panel_box(
            s,
            box_,
            (-w) + side,
            w - side,
            back + 0.5,
            d - 0.75,
            low,
            low + board,
            m.box_,
        );
        if !sinks {
            panel_box(
                s,
                box_,
                (-w) + side,
                w - side,
                back + 0.5,
                d - 0.75,
                h - board,
                h,
                m.box_,
            );
        }
        if c.island && c.seat > 1.0 {
            panel_box(s, box_, -w, w, back - 0.25, back, low, h, m.door);
            let supports: i32 = clamp(ceil(c.width / 34.0), 2.0, 12.0) as i32;
            for i in 0..supports {
                let x: f64 =
                    ((i as f64) / ((supports as f64) - 1.0) - 0.5) * fmax(0.0, c.width - 6.0);
                panel_box(
                    s,
                    box_,
                    x - 1.0,
                    x + 1.0,
                    (-d) + 1.0,
                    back,
                    h - 1.5,
                    h,
                    m.box_,
                );
                rod(
                    s,
                    lift(cabinet_xy(c, x, back), h - c.seat * 0.65),
                    lift(cabinet_xy(c, x, (-d) + 2.0), h - 1.0),
                    0.73,
                    m.box_,
                );
            }
        }
    } else {
        shelf(s, f, low, low + board, 0.0, m.box_);
        shelf(s, f, h - board, h, 0.0, m.box_);
        let corners = f.corners();
        for ((&a, &b), role) in corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .zip(f.edge)
        {
            if role == CAB_FRONT {
                continue;
            }
            let offset = mul(perp(unit(sub(b, a))), board * 0.5);
            s.bar(
                add(a, offset),
                add(b, offset),
                board,
                low + board,
                h - board,
                m.box_,
            );
        }
    }
    let span: f64 = h - low;
    let mut n = if c.top {
        1
    } else if span <= 18. {
        0
    } else if span <= 30. {
        1
    } else if span <= 42. {
        2
    } else {
        clamp(round(span / 16.), 3., 32.) as i32
    };
    if sinks || m.cab.kind == c"drawer" || m.cab.kind == c"oven" {
        n = 0;
    }
    if m.cab.kind == c"corner" && m.cab.props.is(c"cornerType", c"lazy-susan") {
        let center: V = cabinet_xy(c, 0.0, 0.0);
        let radius: f64 = fmin(w, d) * 0.75;
        rod(s, lift(center, low), lift(center, h), 0.65, m.steel);
        for i in 0..2 {
            let t: f64 = low + span * (0.1 + 0.47 * (i as f64));
            rod(s, lift(center, t), lift(center, t + 0.65), radius, m.box_);
        }
        n = 0;
    }
    for i in 1..=n {
        let t: f64 = low + (span * (i as f64)) / ((n as f64) + 1.0);
        if rect {
            panel_box(
                s,
                box_,
                (-w) + board,
                w - board,
                back + 0.5,
                d - 1.75,
                t,
                t + board,
                m.box_,
            );
        } else {
            shelf(s, f, t, t + board, 0.4, m.box_);
        }
    }
    if m.cab.kind == c"wall-microwave" && m.cab.props.option(c"microwave", true) {
        let bottom: f64 = z - 16.0;
        panel_box(s, box_, -w, w, -d, d + 3.0, bottom, z, m.steel);
        panel_box(
            s,
            box_,
            (-w) + 1.0,
            w - 5.0,
            d + 3.0,
            d + 3.5,
            bottom + 1.0,
            z - 1.0,
            2107179u32,
        );
        panel_box(
            s,
            box_,
            w - 4.0,
            w - 1.0,
            d + 3.0,
            d + 3.4,
            bottom + 1.0,
            z - 1.0,
            3752519u32,
        );
        rod(
            s,
            lift(cabinet_xy(c, w - 6.0, d + 4.0), bottom + 2.0),
            lift(cabinet_xy(c, w - 6.0, d + 4.0), z - 2.0),
            0.4,
            m.pull,
        );
    }
}

pub(crate) fn draw_casework(s: &mut SceneOutput<'_>, cab: CabinetUnit<'_>, base: f64) {
    s.with_room_at(cab.body.center, |s| {
        let m = Casework {
            cab,
            base,
            box_: case_finish(s, cab, c"box", 15263711),
            door: case_finish(s, cab, c"door", 14935262),
            pull: case_finish(s, cab, c"hardware", 10989490),
            glass: case_finish(s, cab, c"glass", 12179679),
            steel: case_finish(s, cab, c"appliance", 11055030),
        };
        carcass(s, &m);
        for face in cab.panels() {
            front(s, &m, face);
        }
        for &bowl in cab.basins().as_slice() {
            basin(s, &m, bowl);
        }
    });
}

/// # Safety
/// The caller provides a live scene, cabinet, catalog and synchronous
/// sinks as required by scene_build. Keep the cabinet or its permanent
/// material proxy alive while using any generated material records.
#[no_mangle]
pub unsafe extern "C" fn cabinet_model(s: *mut Scene, o: *mut Json, base: f64) {
    if s.is_null() || o.is_null() {
        return;
    }
    // SAFETY: the caller lends both records and the active catalog.
    let mut out = unsafe { SceneOutput::bind(s, o) };
    let lookup = unsafe { SurfaceLookup::active((*s).plan) };
    let cab = CabinetUnit::read(lookup, out.owner());
    draw_casework(&mut out, cab, base);
}

unsafe fn floor_base(s: *mut Scene, pt0: V) -> f64 {
    let drawing = PlanRef::from_raw((*s).plan);
    let level = PlanRef::from_raw((*s).level);
    let base = level.num(c"elevation");
    if (*s).faces.is_null() {
        return base;
    }
    let faces = FaceView::from_raw((*s).faces);
    let index = faces.room_at(pt0);
    (*s).room = index;
    let Some(room) = faces.room(index) else {
        return base;
    };
    let tag = drawing.field(c"roomTags").resolve_child(room.tag);
    base + room_base_offset(PlanRef::from_raw(scene_library().data), drawing, level, tag)
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TopCaps {
    pub emit: Triangle,
    pub user: *mut c_void,
}
unsafe extern "C" fn stone_cap(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let caps: *mut TopCaps = data as *mut TopCaps;
    if a.y == b.y && a.y == c.y {
        (*caps).emit.emit((*caps).user, a, b, c, rgb);
    }
}

unsafe fn offset_edge(ring: *mut Json, distance: f64) -> *mut Json {
    let n: i32 = count(ring);
    if n < 3 || n > 2048 {
        return null_mut::<Json>();
    }
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * (n as usize) * (2u64 as usize)),
    ) as *mut V);
    let in_: *mut V = q.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            (*q.offset(i as isize)) = xy(at(ring, i));
            i += 1;
        }
    }
    let mut result: *mut Json = null_mut::<Json>();
    if offset_ring(q, n, distance, in_) {
        result = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < n {
                push(result, point(*in_.offset(i as isize)));
                i += 1;
            }
        }
    }
    free(q as *mut c_void);
    return result;
}

unsafe fn molded_edge(
    s: *mut Scene,
    edge: *mut Json,
    cap: *mut Json,
    height: f64,
    lo: f64,
    hi: f64,
    bands: i32,
    rgb: u32,
    hole: bool,
) {
    let reverse: bool = (((polygon_signed_area(edge) < 0.0f64) as i32) != (hole as i32));
    {
        let mut i: i32 = 0;
        while i < count(edge) {
            {
                let j: i32 = (i + 1) % count(edge);
                let a: V = xy(at(edge, if (reverse as i32) != 0 { j } else { i }));
                let b: V = xy(at(edge, if (reverse as i32) != 0 { i } else { j }));
                let da: V = sub(xy(at(cap, if (reverse as i32) != 0 { j } else { i })), a);
                let db: V = sub(xy(at(cap, if (reverse as i32) != 0 { i } else { j })), b);
                let mut last0: V3 = lift(add(a, da), lo);
                let mut last1: V3 = lift(add(b, db), lo);
                {
                    let mut k: i32 = 1;
                    while k <= bands * 2 + 1 {
                        {
                            let upper: bool = k > bands;
                            let theta: f64 = (((if (upper as i32) != 0 {
                                (k - bands - 1)
                            } else {
                                (bands - k)
                            }) as f64)
                                * 3.141592653589793f64)
                                / ((2 * bands) as f64);
                            let x: f64 = 1.0f64 - cos(theta);
                            let y: f64 = height * (1.0f64 - sin(theta));
                            let a0: V3 = lift(
                                add(a, mul(da, x)),
                                if (upper as i32) != 0 {
                                    (hi - y)
                                } else {
                                    (lo + y)
                                },
                            );
                            let b0: V3 = lift(
                                add(b, mul(db, x)),
                                if (upper as i32) != 0 {
                                    (hi - y)
                                } else {
                                    (lo + y)
                                },
                            );
                            model_quad(s, a0, last0, last1, b0, rgb);
                            last0 = a0;
                            last1 = b0;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

// The space between two rounded bowls can be less than the plan picking tolerance.

fn inside_cap(ring: PlanRef<'_>, q: V) -> bool {
    let mut hit: bool = false;
    {
        let mut i: i32 = 0;
        while i < ring.count() {
            {
                let a: V = ring.at(i).xy();
                let b: V = ring.at((i + 1) % ring.count()).xy();
                if (((a.y > q.y) as i32) != ((b.y > q.y) as i32)
                    && q.x < a.x + ((q.y - a.y) * (b.x - a.x)) / (b.y - a.y))
                {
                    hit = !hit;
                }
            }
            i += 1;
        }
    }
    return hit;
}

unsafe fn detailed_stone(s: *mut Scene, t: *mut Counter, lo: f64, hi: f64, rgb: u32) -> bool {
    let round0: bool = strcmp((*t).edge, c"bullnose".as_ptr().cast_mut()) == 0;
    let bevel: bool = strcmp((*t).edge, c"bevel".as_ptr().cast_mut()) == 0;
    let bands: i32 = if (round0 as i32) != 0 {
        5
    } else {
        (if (bevel as i32) != 0 {
            1
        } else {
            (if strcmp((*t).edge, c"eased".as_ptr().cast_mut()) == 0 {
                2
            } else {
                0
            })
        })
    };
    let radius: f64 = if (round0 as i32) != 0 {
        ((*t).thickness * 0.5f64 - 0.005f64)
    } else {
        (if (bevel as i32) != 0 {
            fmin((*t).thickness / 3.0f64, 0.375f64)
        } else {
            fmin((*t).thickness * 0.25f64, 0.1875f64)
        })
    };
    if bands == 0 || radius < 0.001f64 {
        return false;
    }
    let cap: *mut Json = offset_edge((*t).outline, radius);
    if cap.is_null() {
        return false;
    }
    let cuts: *mut Json = node(ARRAY);
    let mut ok: bool = true;
    let mut vertices: i32 = count(cap);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*t).holes) {
            {
                let hole: *mut Json = at((*t).holes, i);
                vertices += count(hole);
                if vertices > 2048 {
                    ok = false;
                    break 'cycle1;
                }
                let cut: *mut Json = offset_edge(hole, -radius);
                if cut.is_null() {
                    ok = false;
                    break 'cycle1;
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(cut) {
                        {
                            let q: V = xy(at(cut, k));
                            if !inside_cap(PlanRef::from_raw(cap), q) {
                                ok = false;
                                break 'cycle2;
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < count(cuts) {
                                    if inside_cap(PlanRef::from_raw(at(cuts, j)), q) {
                                        ok = false;
                                        break 'cycle3;
                                    }
                                    j += 1;
                                }
                            }
                            if !ok {
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                push(cuts, cut);
                if !ok {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if ok {
        let mut caps: TopCaps = TopCaps {
            emit: (*s).triangle,
            user: (*s).user,
        };
        let previous: bool = (*s).section_solid;
        (*s).triangle = Triangle::new(stone_cap);
        (*s).user = &raw mut caps as *mut c_void;
        solid_loop(s, cap, lo, hi, rgb, cuts);
        (*s).triangle = caps.emit;
        (*s).user = caps.user;
        (*s).section_solid = true;
        molded_edge(s, (*t).outline, cap, radius, lo, hi, bands, rgb, false);
        {
            let mut i: i32 = 0;
            while i < count(cuts) {
                molded_edge(
                    s,
                    at((*t).holes, i),
                    at(cuts, i),
                    radius,
                    lo,
                    hi,
                    bands,
                    rgb,
                    true,
                );
                i += 1;
            }
        }
        (*s).section_solid = previous;
    }
    drop(cuts);
    drop(cap);
    return ok;
}

unsafe fn stone(s: *mut Scene, t: *mut Counter, base: f64, rgb: u32) {
    let n: i32 = count((*t).outline);
    let lo: f64 = base + (*t).bottom;
    let hi: f64 = lo + (*t).thickness;
    if !detailed_stone(s, t, lo, hi, rgb) {
        solid_loop(s, (*t).outline, lo, hi, rgb, (*t).holes);
    }
    {
        let mut j: i32 = 0;
        'cycle1: while !(*t).waterfall.is_null() && j < n {
            {
                if !(*(*t).waterfall.offset(j as isize)) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = xy(at((*t).outline, j));
                let y: V = xy(at((*t).outline, (j + 1) % n));
                let d: V = mul(
                    perp(unit(sub(y, x))),
                    ((*t).thickness
                        * ((if polygon_signed_area((*t).outline) < 0.0f64 {
                            (-1i32)
                        } else {
                            1
                        }) as f64)),
                );
                let mut side: [V; 4] = [x, y, add(y, d), add(x, d)];
                model_block(s, &raw mut side as *mut V, base, lo, rgb);
            }
            j += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct StonePiece {
    pub q: [V3; 32],
    pub n: i32,
    pub next_cell: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct SplitStone {
    pub top: *mut Counter,
    pub emit: Triangle,
    pub user: *mut c_void,
    pub stack: *mut StonePiece,
    pub count: i32,
    pub capacity: i32,
    pub finish: *mut u32,
}
unsafe fn emit_piece(split: *mut SplitStone, piece: *mut StonePiece, rgb: u32) {
    {
        let mut i: i32 = 1;
        while i + 1 < (*piece).n {
            {
                let a: V3 = (*piece).q[0];
                let b: V3 = (*piece).q[i as usize];
                let c: V3 = (*piece).q[(i + 1) as usize];
                let n: V3 = normal3(
                    plus(b, times(a, -1i32 as f64)),
                    plus(c, times(a, -1i32 as f64)),
                );
                if dot3(n, n) > 1e-18f64 {
                    (*split).emit.emit((*split).user, a, b, c, rgb);
                }
            }
            i += 1;
        }
    }
}

unsafe fn remainder_piece(s: *mut SplitStone, piece: *mut StonePiece, next: i32, rgb: u32) {
    if (*piece).n < 3 {
        return;
    }
    if next >= (*(*s).top).ncells || (*s).count >= 4096 {
        emit_piece(s, piece, rgb);
        return;
    }
    if (*s).count >= (*s).capacity {
        (*s).capacity = if (*s).capacity != 0 {
            (2 * (*s).capacity)
        } else {
            8
        };
        (*s).stack = (resize(
            (*s).stack as *mut c_void,
            (size_of::<StonePiece>() * ((*s).capacity as usize)),
        ) as *mut StonePiece);
    }
    (*piece).next_cell = next;
    (*(*s).stack.offset({
        let old = (*s).count;
        (*s).count += 1;
        old
    } as isize)) = *piece;
}

unsafe extern "C" fn split_stone_triangle(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let split: *mut SplitStone = data as *mut SplitStone;
    let t: *mut Counter = (*split).top;
    let mut part: StonePiece = StonePiece {
        q: {
            let mut values = [V3::default(); 32];
            values[0] = a;
            values[1] = b;
            values[2] = c;
            values
        },
        n: 3,
        ..Default::default()
    };
    'cycle1: loop {
        {
            {
                let mut i: i32 = part.next_cell;
                while i < (*t).ncells && part.n >= 3 {
                    {
                        let cell: *mut CounterCell = (*t).cells.offset(i as isize);
                        let mut outside: bool = false;
                        {
                            let mut j: i32 = 0;
                            'cycle3: while j < (*cell).n {
                                {
                                    let mut lo: f64 = f64::INFINITY;
                                    let mut hi: f64 = -(1e+300f64 as f32) as f64;
                                    let mut h: [f64; 32] = [0.0; 32];
                                    {
                                        let mut k: i32 = 0;
                                        while k < part.n {
                                            {
                                                let pt0: V3 = part.q[k as usize];
                                                h[k as usize] = dot(
                                                    v(pt0.x, pt0.z),
                                                    (*cell).normal[j as usize],
                                                ) - (*cell).plane[j as usize];
                                                lo = fmin(lo, h[k as usize]);
                                                hi = fmax(hi, h[k as usize]);
                                            }
                                            k += 1;
                                        }
                                    }
                                    if lo >= (-1e-07f64) {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    if hi <= 1e-07f64 {
                                        outside = true;
                                        break 'cycle3;
                                    }
                                    if part.n > 16 {
                                        {
                                            let mut k: i32 = 2;
                                            while k < part.n {
                                                {
                                                    let mut tri0: StonePiece = StonePiece {
                                                        q: {
                                                            let mut values = [V3::default(); 32];
                                                            values[0] = part.q[0];
                                                            values[1] = part.q[(k - 1) as usize];
                                                            values[2] = part.q[k as usize];
                                                            values
                                                        },
                                                        n: 3,
                                                        ..Default::default()
                                                    };
                                                    remainder_piece(split, &raw mut tri0, i, rgb);
                                                }
                                                k += 1;
                                            }
                                        }
                                        part.n = 0;
                                        break 'cycle3;
                                    }
                                    let mut inside0: StonePiece = StonePiece::default();
                                    let mut rest: StonePiece = StonePiece::default();
                                    {
                                        let mut k: i32 = 0;
                                        while k < part.n {
                                            {
                                                let m: i32 = (k + 1) % part.n;
                                                let x: V3 = part.q[k as usize];
                                                let y: V3 = part.q[m as usize];
                                                if h[k as usize] >= 0.0f64 {
                                                    inside0.q[{
                                                        let old = inside0.n;
                                                        inside0.n += 1;
                                                        old
                                                    }
                                                        as usize] = x;
                                                }
                                                if (h[k as usize] <= 0.0f64) {
                                                    rest.q[{
                                                        let old = rest.n;
                                                        rest.n += 1;
                                                        old
                                                    }
                                                        as usize] = x;
                                                }
                                                if ((h[k as usize] > 0.0f64
                                                    && h[m as usize] < 0.0f64)
                                                    || (h[k as usize] < 0.0f64
                                                        && h[m as usize] > 0.0f64))
                                                {
                                                    let f: f64 = h[k as usize]
                                                        / (h[k as usize] - h[m as usize]);
                                                    let cross0: V3 =
                                                        plus(times(x, 1.0f64 - f), times(y, f));
                                                    inside0.q[{
                                                        let old = inside0.n;
                                                        inside0.n += 1;
                                                        old
                                                    }
                                                        as usize] = cross0;
                                                    rest.q[{
                                                        let old = rest.n;
                                                        rest.n += 1;
                                                        old
                                                    }
                                                        as usize] = cross0;
                                                }
                                            }
                                            k += 1;
                                        }
                                    }
                                    remainder_piece(split, &raw mut rest, i + 1, rgb);
                                    part = inside0;
                                }
                                j += 1;
                            }
                        }
                        if !outside && part.n >= 3 {
                            emit_piece(split, &raw mut part, *(*split).finish.offset(i as isize));
                            part.n = 0;
                        }
                    }
                    i += 1;
                }
            }
            if part.n >= 3 {
                emit_piece(split, &raw mut part, rgb);
            }
            if (*split).count == 0 {
                break 'cycle1;
            }
            part = *(*split).stack.offset({
                (*split).count -= 1;
                (*split).count
            } as isize);
        }
        if false {
            break;
        }
    }
}

unsafe fn stone_model(s: *mut Scene, t: *mut Counter, base: f64, rgb: u32) {
    if (*s).book.is_null() || (*t).ncells < 2 {
        stone(s, t, base, rgb);
        return;
    }
    let mut split: SplitStone = SplitStone {
        top: t,
        emit: (*s).triangle,
        user: (*s).user,
        ..Default::default()
    };
    split.finish = (resize(
        null_mut::<c_void>(),
        (size_of::<u32>() * ((*t).ncells as usize)),
    ) as *mut u32);
    {
        let mut i: i32 = 0;
        while i < (*t).ncells {
            (*split.finish.offset(i as isize)) = surface_finish(
                s,
                (*(*t).cells.offset(i as isize)).owner,
                c"countertop-run".as_ptr().cast_mut(),
                (*t).material,
                14276043u32,
            );
            i += 1;
        }
    }
    (*s).triangle = Triangle::new(split_stone_triangle);
    (*s).user = &raw mut split as *mut c_void;
    stone(s, t, base, rgb);
    (*s).triangle = split.emit;
    (*s).user = split.user;
    free(split.finish as *mut c_void);
    free(split.stack as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn kitchen_model(s: *mut Scene, level: *mut Json) {
    let mut k: Kitchen = counter_runs((*s).plan, level);
    let room: i32 = (*s).room;
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.n {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                if !object_visible((*s).plan, (*t).owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let run: bool = (cabinet_type((*t).owner) != (null_mut::<c_void>() as *mut Json));
                let base: f64 = floor_base(
                    s,
                    if (run as i32) != 0 {
                        xy((*t).owner)
                    } else {
                        xy(at((*t).outline, 0))
                    },
                );
                let rgb: u32 = surface_finish(
                    s,
                    (*t).owner,
                    if (run as i32) != 0 {
                        c"countertop-run".as_ptr().cast_mut()
                    } else {
                        c"countertop".as_ptr().cast_mut()
                    },
                    (*t).material,
                    14276043u32,
                );
                stone_model(s, t, base, rgb);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < k.ns {
            {
                let t: Splash = *k.splash.offset(i as isize);
                if !object_visible((*s).plan, t.owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let d: V = mul(t.n, (-t.thickness) * 0.5f64);
                let a: V = add(t.a, d);
                let b: V = add(t.b, d);
                let base: f64 = floor_base(s, mul(add(a, b), 0.5f64));
                let rgb: u32 = surface_finish(
                    s,
                    t.owner,
                    if !cabinet_type(t.owner).is_null() {
                        c"backsplash-run".as_ptr().cast_mut()
                    } else {
                        c"backsplash".as_ptr().cast_mut()
                    },
                    t.material,
                    14605264u32,
                );
                bar_model(s, a, b, t.thickness, base + t.bottom, base + t.top, rgb);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < k.nf {
            {
                let f: *mut Filler = k.fill.offset(i as isize);
                if !object_visible((*s).plan, (*f).owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut out = SceneOutput::bind(s, (*f).owner);
                let cab = CabinetUnit::read(SurfaceLookup::active((*s).plan), out.owner());
                let c = cab.body;
                let z = floor_base(s, cab.item.xy()) + c.z;
                let s = &mut out;
                let m = Casework {
                    cab,
                    base: z,
                    box_: case_finish(s, cab, c"box", 12697789),
                    door: case_finish(s, cab, c"door", 15987439),
                    pull: 0,
                    glass: 0,
                    steel: 0,
                };
                let panel: Panel = Panel {
                    a: (*f).pts[3],
                    u: c.u,
                    n: c.d,
                    width: (*f).width,
                    lo: z,
                    hi: z + c.height,
                };
                let toe: f64 = fmin((*f).depth, c.recess + 0.75f64);
                let w: f64 = (*f).width;
                panel_box(
                    s,
                    panel,
                    0.0f64,
                    w,
                    -0.75f64,
                    0.0f64,
                    z + c.toe,
                    z + c.height,
                    m.door,
                );
                if c.toe > 0.0f64 {
                    panel_box(
                        s,
                        panel,
                        0.0f64,
                        w,
                        -fmin(toe + 0.75f64, (*f).depth),
                        -toe,
                        z,
                        z + c.toe,
                        m.box_,
                    );
                }
                if c.wall {
                    panel_box(
                        s,
                        panel,
                        0.0f64,
                        w,
                        (-(*f).depth) + 0.5f64,
                        -0.75f64,
                        z,
                        z + 0.75f64,
                        m.box_,
                    );
                }
                cabinet_trim(
                    s,
                    &m,
                    panel,
                    CabinetEnds::default(),
                    -(*f).depth,
                    0.0f64,
                    -toe,
                    0.0f64,
                    w,
                );
            }
            i += 1;
        }
    }
    (*s).room = room;
    free_kitchen(&raw mut k);
}
