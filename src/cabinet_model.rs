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

/// A clipping step can insert one crossing after every vertex. Split
/// larger polygons into a triangle fan before the next plane.
#[derive(Default)]
struct StonePiece {
    points: [V3; 32],
    len: usize,
    next_cell: usize,
}

impl StonePiece {
    fn triangle(points: [V3; 3]) -> Self {
        let mut piece = Self::default();
        piece.points[..3].copy_from_slice(&points);
        piece.len = 3;
        piece
    }

    fn push(&mut self, p: V3) {
        self.points[self.len] = p;
        self.len += 1;
    }

    fn fan(&self) -> impl Iterator<Item = [V3; 3]> + '_ {
        self.points[..self.len]
            .windows(2)
            .skip(1)
            .map(|pair| [self.points[0], pair[0], pair[1]])
    }

    fn emit(&self, color: u32, send: &mut impl FnMut([V3; 3], u32)) {
        for [a, b, c] in self.fan() {
            let n = normal3(plus(b, times(a, -1.)), plus(c, times(a, -1.)));
            if dot3(n, n) > 1e-18 {
                send([a, b, c], color);
            }
        }
    }

    fn clip(&self, h: &[f64]) -> (Self, Self) {
        let mut inside = Self::default();
        let mut outside = Self::default();
        for k in 0..self.len {
            let next = (k + 1) % self.len;
            let x = self.points[k];
            if h[k] >= 0. {
                inside.push(x);
            }
            if h[k] <= 0. {
                outside.push(x);
            }
            if (h[k] > 0. && h[next] < 0.) || (h[k] < 0. && h[next] > 0.) {
                let f = h[k] / (h[k] - h[next]);
                let crossing = plus(times(x, 1. - f), times(self.points[next], f));
                inside.push(crossing);
                outside.push(crossing);
            }
        }
        (inside, outside)
    }
}

struct StonePaint<'a, 'p> {
    cells: Vec<(&'a TopCell<'p>, u32)>,
    pending: Vec<StonePiece>,
}

impl StonePaint<'_, '_> {
    fn draw(&mut self, s: &mut SceneOutput<'_>, points: [V3; 3], color: u32) {
        self.split(points, color, |[a, b, c], rgb| s.triangle(a, b, c, rgb));
    }

    fn split(&mut self, points: [V3; 3], base: u32, mut send: impl FnMut([V3; 3], u32)) {
        if self.cells.is_empty() {
            send(points, base);
            return;
        }
        let mut part = StonePiece::triangle(points);
        let pending = &mut self.pending;
        pending.clear();
        loop {
            for (i, &(cell, finish)) in self.cells.iter().enumerate().skip(part.next_cell) {
                if part.len < 3 {
                    break;
                }
                let mut queue = |mut piece: StonePiece, next: usize| {
                    if piece.len < 3 {
                        return;
                    }
                    if next >= self.cells.len() || pending.len() >= 4096 {
                        piece.emit(base, &mut send);
                    } else {
                        piece.next_cell = next;
                        pending.push(piece);
                    }
                };
                let mut outside = false;
                for (&normal, &plane) in cell.normal.iter().zip(&cell.plane).take(cell.n) {
                    let mut h = [0.; 32];
                    let mut lo = f64::INFINITY;
                    let mut hi = f64::NEG_INFINITY;
                    for (h, p) in h.iter_mut().zip(&part.points[..part.len]) {
                        *h = dot(v(p.x, p.z), normal) - plane;
                        lo = fmin(lo, *h);
                        hi = fmax(hi, *h);
                    }
                    if lo >= -1e-7 {
                        continue;
                    }
                    if hi <= 1e-7 {
                        outside = true;
                        break;
                    }
                    if part.len > 16 {
                        for tri in part.fan() {
                            queue(StonePiece::triangle(tri), i);
                        }
                        part.len = 0;
                        break;
                    }
                    let (inside, rest) = part.clip(&h);
                    queue(rest, i + 1);
                    part = inside;
                }
                if !outside && part.len >= 3 {
                    part.emit(finish, &mut send);
                    part.len = 0;
                }
            }
            if part.len >= 3 {
                part.emit(base, &mut send);
            }
            let Some(next) = pending.pop() else { break };
            part = next;
        }
    }
}

struct MoldedRing {
    edge: Vec<V>,
    cap: Vec<V>,
}
impl MoldedRing {
    fn read(ring: PlanRef<'_>, distance: f64) -> Option<Self> {
        if !(3..=2048).contains(&ring.count()) {
            return None;
        }
        let edge = ring_vec(ring);
        let mut cap = vec![V::default(); edge.len()];
        offset_outline(&edge, distance, &mut cap).then_some(Self { edge, cap })
    }

    // Rounded bowls may be closer together than the plan picking tolerance.
    fn contains(&self, q: V) -> bool {
        let mut hit = false;
        for (&a, &b) in self.cap.iter().zip(self.cap.iter().cycle().skip(1)) {
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y) {
                hit = !hit;
            }
        }
        hit
    }

    fn mold(
        &self,
        s: &mut SceneOutput<'_>,
        paint: &mut StonePaint<'_, '_>,
        height: f64,
        lo: f64,
        hi: f64,
        bands: i32,
        rgb: u32,
        hole: bool,
    ) {
        let reverse = (outline_area(&self.edge) < 0.) != hole;
        for i in 0..self.edge.len() {
            let j = (i + 1) % self.edge.len();
            let (ai, bi) = if reverse { (j, i) } else { (i, j) };
            let a = self.edge[ai];
            let b = self.edge[bi];
            let da = sub(self.cap[ai], a);
            let db = sub(self.cap[bi], b);
            let mut last0 = lift(add(a, da), lo);
            let mut last1 = lift(add(b, db), lo);
            for k in 1..=bands * 2 + 1 {
                let upper = k > bands;
                let step = if upper { k - bands - 1 } else { bands - k };
                let theta = step as f64 * std::f64::consts::PI / (2 * bands) as f64;
                let x = 1. - cos(theta);
                let y = height * (1. - sin(theta));
                let z = if upper { hi - y } else { lo + y };
                let a0 = lift(add(a, mul(da, x)), z);
                let b0 = lift(add(b, mul(db, x)), z);
                for tri in quad_triangles(a0, last0, last1, b0) {
                    paint.draw(s, tri, rgb);
                }
                last0 = a0;
                last1 = b0;
            }
        }
    }
}

fn detailed_stone(
    s: &mut SceneOutput<'_>,
    paint: &mut StonePaint<'_, '_>,
    t: &Worktop<'_>,
    lo: f64,
    hi: f64,
    rgb: u32,
) -> Option<()> {
    let (bands, radius) = match t.edge.to_bytes() {
        b"bullnose" => (5, t.thickness * 0.5 - 0.005),
        b"bevel" => (1, fmin(t.thickness / 3., 0.375)),
        b"eased" => (2, fmin(t.thickness * 0.25, 0.1875)),
        _ => return None,
    };
    if radius < 0.001 {
        return None;
    }
    let outline = MoldedRing::read(t.outline.view(), radius)?;
    let mut holes: Vec<MoldedRing> = Vec::new();
    let mut vertices = outline.cap.len();
    for hole in t.holes.view().children() {
        vertices = vertices.checked_add(hole.count() as usize)?;
        if vertices > 2048 {
            return None;
        }
        let cut = MoldedRing::read(hole, -radius)?;
        if cut
            .cap
            .iter()
            .any(|&q| !outline.contains(q) || holes.iter().any(|h| h.contains(q)))
        {
            return None;
        }
        holes.push(cut);
    }
    let mut profile = SheetProfile::new(&outline.cap);
    for cut in &holes {
        profile.cut(&cut.cap);
    }
    s.sheet_triangles(&profile, hi, hi - lo, rgb, |out, [a, b, c], color| {
        if a.y == b.y && a.y == c.y {
            paint.draw(out, [a, b, c], color);
        }
    });
    s.in_section(true, |out| {
        outline.mold(out, paint, radius, lo, hi, bands, rgb, false);
        for cut in &holes {
            cut.mold(out, paint, radius, lo, hi, bands, rgb, true);
        }
    });
    Some(())
}

fn stone_model(
    s: &mut SceneOutput<'_>,
    t: &Worktop<'_>,
    cells: &[TopCell<'_>],
    base: f64,
    rgb: u32,
) {
    let finishes = if s.has_book() && cells.len() >= 2 {
        cells
            .iter()
            .map(|c| {
                let color = s.for_item(c"objects", c.owner).surface(
                    c"countertop-run",
                    t.material,
                    14276043,
                );
                (c, color)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut paint = StonePaint {
        cells: finishes,
        pending: Vec::new(),
    };
    let lo = base + t.bottom;
    let hi = lo + t.thickness;
    if detailed_stone(s, &mut paint, t, lo, hi, rgb).is_none()
        && (3..=8192).contains(&t.outline.view().count())
    {
        let ring = ring_vec(t.outline.view());
        let profile = SheetProfile::new(&ring).openings(t.holes.view().children());
        s.sheet_triangles(&profile, hi, hi - lo, rgb, |out, tri, color| {
            paint.draw(out, tri, color)
        });
    }
    let sign = if ring_signed_area(t.outline.view()) < 0. {
        -1.
    } else {
        1.
    };
    for (x, y) in t.drops() {
        let d = mul(perp(unit(sub(y, x))), t.thickness * sign);
        s.block_triangles(
            [x, y, add(y, d), add(x, d)],
            base,
            lo,
            rgb,
            |out, tri, color| paint.draw(out, tri, color),
        );
    }
}

pub(crate) fn draw_kitchen<'a>(
    out: &mut SceneOutput<'_>,
    lookup: SurfaceLookup<'a>,
    level: PlanRef<'a>,
) {
    let kitchen = kitchen_layout(lookup, level);
    for top in &kitchen.tops {
        let run = !cabinet_spec(lookup.loaded, top.owner).is_null();
        let group = if run { c"objects" } else { c"countertops" };
        if !item_visible(lookup.plan, group, top.owner, c"cabinets", true) {
            continue;
        }
        let pt = if run {
            top.owner.xy()
        } else {
            top.outline.view().at(0).xy()
        };
        out.for_item(group, top.owner).with_room_at(pt, |s| {
            let base = s.floor_base(lookup.loaded);
            let rgb = s.surface(
                if run {
                    c"countertop-run"
                } else {
                    c"countertop"
                },
                top.material,
                14276043,
            );
            stone_model(s, top, kitchen.cells(top), base, rgb);
        });
    }
    for t in &kitchen.splash {
        let run = !cabinet_spec(lookup.loaded, t.owner).is_null();
        let group = if run { c"objects" } else { c"backsplashes" };
        if !item_visible(lookup.plan, group, t.owner, c"cabinets", true) {
            continue;
        }
        let d = mul(t.n, -t.thickness * 0.5);
        let a = add(t.a, d);
        let b = add(t.b, d);
        out.for_item(group, t.owner)
            .with_room_at(mul(add(a, b), 0.5), |s| {
                let base = s.floor_base(lookup.loaded);
                let rgb = s.surface(
                    if run {
                        c"backsplash-run"
                    } else {
                        c"backsplash"
                    },
                    t.material,
                    14605264,
                );
                s.bar(a, b, t.thickness, base + t.bottom, base + t.top, rgb);
            });
    }
    for f in &kitchen.fill {
        if !item_visible(lookup.plan, c"objects", f.owner, c"cabinets", true) {
            continue;
        }
        let cab = CabinetUnit::read(lookup, f.owner);
        let c = cab.body;
        out.for_item(c"objects", f.owner)
            .with_room_at(cab.item.xy(), |s| {
                let z = s.floor_base(lookup.loaded) + c.z;
                let m = Casework {
                    cab,
                    base: z,
                    box_: case_finish(s, cab, c"box", 12697789),
                    door: case_finish(s, cab, c"door", 15987439),
                    pull: 0,
                    glass: 0,
                    steel: 0,
                };
                let w = f.width;
                let panel = Panel {
                    a: f.pts[3],
                    u: c.u,
                    n: c.d,
                    width: w,
                    lo: z,
                    hi: z + c.height,
                };
                let toe = fmin(f.depth, c.recess + 0.75);
                panel_box(s, panel, 0., w, -0.75, 0., z + c.toe, z + c.height, m.door);
                if c.toe > 0. {
                    panel_box(
                        s,
                        panel,
                        0.,
                        w,
                        -fmin(toe + 0.75, f.depth),
                        -toe,
                        z,
                        z + c.toe,
                        m.box_,
                    );
                }
                if c.wall {
                    panel_box(s, panel, 0., w, -f.depth + 0.5, -0.75, z, z + 0.75, m.box_);
                }
                cabinet_trim(
                    s,
                    &m,
                    panel,
                    CabinetEnds::default(),
                    -f.depth,
                    0.,
                    -toe,
                    0.,
                    w,
                );
            });
    }
}

/// # Safety
/// The caller keeps the drawing, level, library and room graph readable,
/// and supplies a live synchronous scene sink and exclusive material book.
#[no_mangle]
pub unsafe extern "C" fn kitchen_model(s: *mut Scene, level: *mut Json) {
    if s.is_null() {
        return;
    }
    // SAFETY: the native build pins these inputs for the full draw.
    let (mut out, lookup, level) = unsafe {
        (
            SceneOutput::bind(s, null_mut()),
            SurfaceLookup::active((*s).plan),
            PlanRef::from_raw(level),
        )
    };
    draw_kitchen(&mut out, lookup, level);
}

#[cfg(test)]
mod stone_tests {
    use super::*;

    fn half(normal: V, plane: f64) -> TopCell<'static> {
        TopCell {
            owner: PlanRef::empty(),
            normal: [normal; 16],
            plane: [plane; 16],
            n: 1,
        }
    }

    #[test]
    fn crossing_triangles_keep_each_material_and_the_original_area() {
        let right = half(v(1., 0.), 1.);
        let left = half(v(-1., 0.), -1.);
        let mut paint = StonePaint {
            cells: vec![(&right, 1), (&left, 2)],
            pending: Vec::new(),
        };
        let triangle = [v(0., 0.), v(2., 0.), v(0., 2.)].map(|p| lift(p, 36.));
        for _ in 0..2 {
            let mut areas = [0.; 3];
            paint.split(triangle, 0, |tri, color| {
                let points = tri.map(|p| {
                    assert_eq!(p.y, 36.);
                    assert!(if color == 1 { p.x >= 1. } else { p.x <= 1. });
                    v(p.x, p.z)
                });
                areas[color as usize] += outline_area(&points);
            });
            assert_eq!(areas, [0., 0.5, 1.5]);
            assert!(paint.pending.is_empty());
        }
    }

    #[test]
    fn shared_faces_are_assigned_once_and_degenerate_slivers_are_skipped() {
        let right = half(v(1., 0.), 1.);
        let left = half(v(-1., 0.), -1.);
        let mut paint = StonePaint {
            cells: vec![(&right, 10), (&left, 20)],
            pending: Vec::new(),
        };
        let edge = v(1., 0.);
        let mut colors = Vec::new();
        paint.split(
            [lift(edge, 36.), lift(edge, 35.), lift(v(1., 2.), 35.)],
            0,
            |_, color| colors.push(color),
        );
        paint.split([lift(edge, 36.); 3], 0, |_, color| colors.push(color));
        assert_eq!(colors, [10]);
    }

    #[test]
    fn alternating_crossings_fit_the_largest_single_clip() {
        let mut piece = StonePiece::default();
        let mut h = [0.; 16];
        for (i, distance) in h.iter_mut().enumerate() {
            *distance = if i % 2 == 0 { 1. } else { -1. };
            piece.push(lift(v(*distance, i as f64), 30.));
        }
        let (left, right) = piece.clip(&h);
        assert_eq!((left.len, right.len), (24, 24));
        assert_eq!(left.fan().count(), 22);
        assert!(left.points[..left.len].iter().all(|p| p.x >= 0.));
        assert!(right.points[..right.len].iter().all(|p| p.x <= 0.));
    }
}
