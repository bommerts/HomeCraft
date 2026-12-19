use crate::*;
use std::ffi::CStr;
#[no_mangle]
pub static stair_types: [StaticText; 8] = [
    StaticText::new(c"straight"),
    StaticText::new(c"l"),
    StaticText::new(c"u"),
    StaticText::new(c"winder"),
    StaticText::new(c"spiral"),
    StaticText::new(c"curved"),
    StaticText::new(c"ramp"),
    StaticText::new(c"landing"),
];
/// Temporary tread geometry. Every vertex belongs to this callback,
/// including curved steps whose number of points varies by angle.
#[derive(Clone, Copy, Default)]
pub(crate) struct StairStep<'a> {
    pub(crate) points: &'a [V],
    pub(crate) top: f64,
    pub(crate) step: f64,
    pub(crate) ramp: bool,
    pub(crate) landing: bool,
    pub(crate) front: [V; 2],
    pub(crate) back: [V; 2],
    pub(crate) start: f64,
    pub(crate) end: f64,
    pub(crate) index: i32,
    pub(crate) flight: i32,
    pub(crate) first_step: bool,
    pub(crate) last_step: bool,
    pub(crate) last: bool,
}

impl StairStep<'_> {
    /// The C visitor receives a separate buffer since its ABI permits
    /// writable points. Nested layouts have independent storage.
    fn native(self, points: &mut [V; 32]) -> Tread {
        let n = self.points.len();
        points[..n].copy_from_slice(self.points);
        Tread {
            points: points.as_mut_ptr(),
            count: n as i32,
            top: self.top,
            step: self.step,
            ramp: self.ramp,
            landing: self.landing,
            front: self.front,
            back: self.back,
            start: self.start,
            end: self.end,
            index: self.index,
            flight: self.flight,
            first_step: self.first_step,
            last_step: self.last_step,
            last: self.last,
        }
    }
}

#[derive(Clone, Copy)]
enum StairShape {
    Platform {
        length: f64,
        ramp: bool,
    },
    Arc {
        inner: f64,
        angle: f64,
        spiral: bool,
    },
    Turn {
        split: i32,
        gap: f64,
        reverse: bool,
        split_landing: bool,
        winder: bool,
    },
    Straight,
}

struct Flight<'a> {
    layout: StairLayout,
    shape: StairShape,
    origin: V,
    turn: f64,
    rotation: f64,
    width: f64,
    tread: f64,
    step: f64,
    index: i32,
    flight: i32,
    step_index: i32,
    count: i32,
    runs: i32,
    breakline: bool,
    break_at: Option<f64>,
    visit: &'a mut dyn FnMut(StairStep<'_>),
}

impl Flight<'_> {
    fn to_plan(&self, p: V) -> V {
        add(self.origin, rotate(v(self.turn * p.x, -p.y), self.rotation))
    }

    /// Clip a break line to the current straight flight. A landing or
    /// wedge uses its front edge directly.
    fn mark_break(&mut self, t: StairStep<'_>, begin: V, end: V, length: f64) {
        let layout = &mut self.layout;
        if !self.breakline || layout.has_break || layout.risers <= 1 {
            return;
        }
        let offset = if let Some(at) = self.break_at {
            let x = at - layout.path;
            if !(-0.0001..=length + 0.0001).contains(&x) {
                return;
            }
            x
        } else {
            if f64::from(t.index) != ceil(48. / self.step - 1e-9) - 1.
                || t.index >= layout.risers - 2
            {
                return;
            }
            self.tread * 0.5
        };
        layout.has_break = true;
        layout.break_index = t.index;
        layout.break_flight = self.flight;
        if self.flight == 0 {
            [layout.break_a, layout.break_b] = t.front;
            layout.break_at = layout.path;
            return;
        }
        let start = f64::from(self.step_index) * self.tread;
        let total = f64::from(self.count) * self.tread;
        let mut slant = (self.width + 4.) * 0.5 / sqrt(3.);
        if total < 2. * slant + 1. {
            slant = 0.;
        }
        let s = clamp(start + offset, slant, total - slant) - start;
        let travel = unit(sub(end, begin));
        let across = unit(sub(t.front[1], t.front[0]));
        layout.break_a = add(sub(t.front[0], mul(across, 2.)), mul(travel, s - slant));
        layout.break_b = add(add(t.front[1], mul(across, 2.)), mul(travel, s + slant));
        layout.break_at = layout.path + s;
    }

    fn emit(&mut self, points: &mut [V], front: [V; 2], back: [V; 2], landing: bool, ramp: bool) {
        let area = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .fold(0., |sum, (&a, &b)| sum + cross(a, b));
        for q in points.iter_mut() {
            grow(&mut self.layout.local, v(self.turn * q.x, -q.y));
            *q = self.to_plan(*q);
            grow(&mut self.layout.box_, *q);
        }
        if landing {
            self.layout.landing_area += fabs(area) / 2.;
        } else if ramp {
            self.layout.ramp_area += fabs(area) / 2.;
        } else {
            self.layout.treads += 1;
        }
        self.index += 1;
        let mut t = StairStep {
            points,
            top: self.layout.base + self.step * f64::from(self.index),
            step: self.step,
            ramp,
            landing,
            front: front.map(|q| self.to_plan(q)),
            back: back.map(|q| self.to_plan(q)),
            index: self.index - 1,
            flight: self.flight,
            last: !landing && self.index == self.layout.risers - 1,
            start: self.layout.path,
            first_step: self.flight != 0 && self.step_index == 0,
            last_step: self.flight != 0 && self.step_index + 1 == self.count,
            end: 0.,
        };
        if self.turn < 0. {
            t.front.swap(0, 1);
            t.back.swap(0, 1);
        }
        if t.index == 0 {
            self.layout.bottom = t.front;
        }
        if !landing || !matches!(self.shape, StairShape::Arc { spiral: true, .. }) {
            self.layout.top = t.back;
        }
        let begin = mul(add(t.front[0], t.front[1]), 0.5);
        let end = mul(add(t.back[0], t.back[1]), 0.5);
        let length = dist(begin, end);
        self.mark_break(t, begin, end, length);
        self.layout.path += length;
        t.end = self.layout.path;
        if self.index == 1 || self.index == self.layout.risers / 2 {
            self.layout.label = mul(
                add(add(t.front[0], t.front[1]), add(t.back[0], t.back[1])),
                0.25,
            );
        }
        (self.visit)(t);
    }

    fn section(&mut self, start: V, across: V, up: V, landing: bool, ramp: bool) {
        let a = add(start, across);
        let (b, c) = (add(a, up), add(start, up));
        self.emit(&mut [start, a, b, c], [start, a], [c, b], landing, ramp);
    }

    fn run(&mut self, start: V, axis: V, count: i32) {
        let across = mul(perp(axis), -self.width);
        let up = mul(axis, self.tread);
        self.runs += 1;
        self.flight = self.runs;
        if let Some(n) = self.layout.flights.get_mut((self.flight - 1) as usize) {
            *n = count;
        }
        self.count = count;
        for i in 0..count {
            self.step_index = i;
            self.section(add(start, mul(up, f64::from(i))), across, up, false, false);
        }
        self.flight = 0;
    }

    fn arc(&mut self, inner: f64, angle: f64, spiral: bool) {
        let outer = inner + self.width;
        let segments = (ceil(angle * 30. / std::f64::consts::PI) as usize).clamp(2, 15);
        let count = 2 * segments + 2;
        for i in 0..self.layout.risers - 1 {
            let mut buffer = [V::default(); 32];
            let q = &mut buffer[..count];
            for j in 0..=segments {
                let phi = (f64::from(i) + j as f64 / segments as f64) * angle;
                let radial = v(-cos(phi), sin(phi));
                q[j] = mul(radial, inner);
                q[count - 1 - j] = mul(radial, outer);
            }
            let front = [q[count - 1], q[0]];
            let back = [q[segments + 1], q[segments]];
            self.emit(q, front, back, false, false);
        }
        if spiral {
            let r = outer + 1.;
            let phi = f64::from(self.layout.risers - 1) * angle;
            let radial = v(-cos(phi), sin(phi));
            let axis = mul(perp(radial), -1.);
            let square = [v(-r, -r), v(r, -r), v(r, r), v(-r, r)];
            let mut tmp = [V::default(); 8];
            let mut q = [V::default(); 8];
            let n = clip_into(&square, radial, 0., &mut tmp);
            let n = clip_into(&tmp[..n], axis, 0., &mut q);
            self.emit(
                &mut q[..n],
                [mul(radial, outer), mul(radial, inner)],
                [mul(axis, r), v(0., 0.)],
                true,
                false,
            );
        }
    }

    fn corner(&mut self, split: i32, gap: f64, reverse: bool, split_landing: bool, winder: bool) {
        let w = self.width;
        let half = w * 0.5;
        let y = f64::from(split - 1) * self.tread;
        self.run(v(-half, 0.), v(0., 1.), split - 1);
        let extra = if winder { 2 } else { i32::from(split_landing) };
        if winder {
            let k = w / sqrt(3.);
            let p = v(half, y);
            let [a, b, c, d, e] = [
                v(-half, y),
                v(-half, y + k),
                v(-half, y + w),
                v(half - k, y + w),
                v(half, y + w),
            ];
            self.emit(&mut [p, a, b], [a, p], [b, p], false, false);
            self.emit(&mut [p, b, c, d], [b, p], [d, p], false, false);
            self.emit(&mut [p, d, e], [d, p], [e, p], false, false);
        } else {
            let across = if split_landing {
                w + gap / 2.
            } else if reverse {
                2. * w + gap
            } else {
                w
            };
            self.section(v(-half, y), v(across, 0.), v(0., w), true, false);
            if split_landing {
                self.section(v(-half + across, y), v(across, 0.), v(0., w), true, false);
            }
        }
        let rest = self.layout.risers - split - extra - 1;
        if reverse {
            self.run(v(half + w + gap, y), v(0., -1.), rest);
        } else {
            self.run(v(half, y + w), v(1., 0.), rest);
        }
    }

    fn build(mut self) -> StairLayout {
        let w = self.width;
        match self.shape {
            StairShape::Platform { length, ramp } => {
                let y = if ramp { 0. } else { -length / 2. };
                self.section(v(-w * 0.5, y), v(w, 0.), v(0., length), !ramp, ramp);
            }
            StairShape::Arc {
                inner,
                angle,
                spiral,
            } => self.arc(inner, angle, spiral),
            StairShape::Turn {
                split,
                gap,
                reverse,
                split_landing,
                winder,
            } => self.corner(split, gap, reverse, split_landing, winder),
            StairShape::Straight => self.run(v(-w * 0.5, 0.), v(0., 1.), self.layout.risers - 1),
        }
        self.layout
    }
}

fn best_risers(rise: f64, target: f64, maximum: f64) -> i32 {
    let mut n: i32 = clamp(ceil(rise / maximum - 1e-09f64), 1.0f64, 512.0f64) as i32;
    while (n < 512
        && fabs(rise / ((n + 1) as f64) - target) < fabs(rise / (n as f64) - target) - 1e-09f64)
    {
        n += 1;
    }
    return n;
}

fn stair_count(cfg: PlanRef<'_>, o: PlanRef<'_>, rise: f64) -> i32 {
    let spiral: bool = o.is(c"type", c"spiral");
    let automatic: i32 = best_risers(
        rise,
        if (spiral as i32) != 0 {
            8.25f64
        } else {
            clamp(cfg.number(c"targetRiser", 6.75f64), 1.0f64, 30.0f64)
        },
        if (spiral as i32) != 0 {
            9.5f64
        } else {
            clamp(cfg.number(c"maxRiser", 7.75f64), 1.0f64, 30.0f64)
        },
    );
    return clamp(
        round(o.number(c"risers", automatic as f64)),
        1.0f64,
        512.0f64,
    ) as i32;
}

fn landing_rise(cfg: PlanRef<'_>, stair: PlanRef<'_>, height: f64) -> f64 {
    let n = f64::from(stair_count(cfg, PlanRef::empty(), height));
    stair.number(c"rise", ceil(n * 0.5) * height / n)
}

fn entry_distance(l: PlanRef<'_>, origin: V, forward: V) -> f64 {
    let angle: f64 = -l.num(c"rotation");
    let pos: V = rotate(sub(origin, l.xy()), angle);
    let d: V = rotate(forward, angle);
    let w: f64 = l.num(c"width") * 0.5f64;
    let h: f64 = l.number(c"length", 2.0f64 * w) * 0.5f64;
    let mut first: f64 = -(1e+300f64 as f32) as f64;
    let mut last: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let x: f64 = if i != 0 { pos.y } else { pos.x };
                let u: f64 = if i != 0 { d.y } else { d.x };
                let span: f64 = if i != 0 { h } else { w };
                if fabs(u) < 1e-09f64 {
                    if fabs(x) > span {
                        return f64::INFINITY;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = ((-span) - x) / u;
                let b: f64 = (span - x) / u;
                first = fmax(first, fmin(a, b));
                last = fmin(last, fmax(a, b));
            }
            i += 1;
        }
    }
    return if last >= first && last >= 0.0f64 {
        first
    } else {
        f64::INFINITY
    };
}

fn drop_to_lower_floor(plan: PlanRef<'_>, level: PlanRef<'_>) -> f64 {
    let levels = plan.field(c"levels");
    let z = level.num(c"elevation");
    if let Some(index) = levels
        .child_index(level.as_ptr().cast_mut())
        .filter(|&i| i > 0)
    {
        let below = levels.at(index - 1);
        let height = z - below.num(c"elevation");
        if (below.is(c"kind", c"floor") || below.num(c"height") >= 72.) && height >= 6. {
            return height;
        }
    }
    let height = z - finished_grade(plan);
    if height >= 6. {
        height
    } else {
        30.
    }
}

/// # Safety
/// Both arguments are readable nodes for this calculation.
#[no_mangle]
pub unsafe extern "C" fn down_drop(p: *mut Json, l: *mut Json) -> f64 {
    unsafe { drop_to_lower_floor(PlanRef::from_raw(p), PlanRef::from_raw(l)) }
}

fn resolve_heights(plan: PlanRef<'_>, stair: PlanRef<'_>) -> StairLayout {
    let levels = plan.field(c"levels");
    let cfg = plan.settings().field(c"stairs");
    let level = levels.find_id(stair.text(c"levelId"));
    let above = levels
        .child_index(level.as_ptr().cast_mut())
        .map_or(PlanRef::empty(), |i| levels.at(i + 1));
    let floor = level.num(c"elevation");
    let height = if above.is_null() {
        level.number(c"height", 96.) + plan.settings().number(c"floorThickness", 12.)
    } else {
        above.num(c"elevation") - floor
    };
    let height = clamp(height, 1., 100000.);
    let length = clamp(stair.number(c"length", 360.), 1., 100000.);
    let ramp = stair.is(c"type", c"ramp");
    let spiral = stair.is(c"type", c"spiral");
    let mut result = StairLayout {
        base: floor,
        upper: above.as_ptr().cast_mut(),
        floor,
        floor_height: height,
        ..Default::default()
    };
    if stair.is(c"type", c"landing") {
        result.rise = landing_rise(cfg, stair, height);
        return result;
    }
    if !stair.field(c"bottom").is_null() {
        result.base = stair.num(c"bottom");
        result.rise = fmax(1., stair.number(c"rise", height));
    } else if stair.flag(c"down") {
        let automatic = if ramp {
            fmin(30., length / 12.)
        } else {
            drop_to_lower_floor(plan, level)
        };
        result.rise = fmax(1., stair.number(c"rise", automatic));
        result.base = floor - result.rise;
        result.down = true;
        return result;
    } else {
        let mut start = stair.xy();
        let direction = rotate(v(0., -1.), stair.num(c"rotation"));
        if spiral || stair.is(c"type", c"curved") {
            let w = stair.num(c"width");
            let r = stair.number(c"innerRadius", if spiral { 2.25 } else { 48. })
                + if spiral {
                    w / 2.
                } else {
                    clamp(stair.number(c"walkline", 12.), 1., w)
                };
            start = add(
                start,
                mul(
                    perp(direction),
                    if stair.is(c"turn", c"left") { r } else { -r },
                ),
            );
        }
        let landings = || {
            plan.field(c"stairs")
                .children()
                .filter(|other| other.is(c"type", c"landing") && other.is(c"levelId", level.id()))
        };
        let mut base = 0.;
        for other in landings() {
            if other.same_node(stair) {
                continue;
            }
            let local = rotate(sub(start, other.xy()), -other.num(c"rotation"));
            let w = other.num(c"width");
            if fabs(local.x) > w / 2. + 2. || fabs(local.y) > other.number(c"length", w) / 2. + 2. {
                continue;
            }
            let h = landing_rise(cfg, other, height);
            if h > base {
                base = h;
                result.bottom_landing = other.as_ptr().cast_mut();
            }
        }
        result.base = floor + base;
        result.rise = stair.number(
            c"rise",
            if ramp {
                fmin(30., length / 12.)
            } else {
                height - base
            },
        );
        if stair.field(c"rise").is_null() && (ramp || stair.is(c"type", c"straight")) {
            let count = stair_count(cfg, stair, fmax(1., height - base));
            let run = if ramp {
                length
            } else {
                fmax(f64::from(count - 1), 1.) * stair.number(c"tread", 10.5)
            };
            for other in landings() {
                if other.as_ptr() == result.bottom_landing {
                    continue;
                }
                let d = entry_distance(other, start, direction);
                if d < 6. || d > run + 24. || (result.run_lock > 0. && d >= result.run_lock) {
                    continue;
                }
                let h = landing_rise(cfg, other, height);
                if h <= base + 3. {
                    continue;
                }
                result.rise = h - base;
                result.run_lock = d;
                result.top_landing = other.as_ptr().cast_mut();
            }
        }
        result.rise = fmax(1., result.rise);
    }
    result.reaches_above =
        !above.is_null() && fabs((result.base + result.rise) - above.num(c"elevation")) < 1.;
    result
}

fn locked_tread(run: f64, count: i32, nominal: f64) -> f64 {
    let t = if count > 0 {
        run / f64::from(count)
    } else {
        0.
    };
    if (6. ..=20.).contains(&t) {
        t
    } else {
        nominal
    }
}

pub(crate) fn fitted_stair(
    plan: PlanRef<'_>,
    stair: PlanRef<'_>,
    run: f64,
    minimum: bool,
) -> (&'static std::ffi::CStr, f64) {
    if stair.is(c"treadLock", c"depth") {
        let count = clamp(round(run / fmax(1., stair.num(c"tread"))) + 1., 2., 80.);
        return (c"risers", count);
    }
    let cfg = plan.settings().field(c"stairs");
    let h = resolve_heights(plan, stair);
    let n = stair_count(cfg, stair, h.rise);
    let mut tread = round(locked_tread(run, n - 1, stair.number(c"tread", 10.5)) * 16.) / 16.;
    if minimum && stair.text(c"treadLock").is_empty() {
        tread = fmax(tread, cfg.number(c"minTread", 10.));
    }
    (c"tread", tread)
}

/// # Safety
/// Read the plan first, then update the stair with exclusive access.
#[no_mangle]
pub unsafe extern "C" fn fit_stair_run(p: *mut Json, o: *mut Json, run0: f64, minimum: bool) {
    let (key, value) =
        unsafe { fitted_stair(PlanRef::from_raw(p), PlanRef::from_raw(o), run0, minimum) };
    unsafe { PlanEdit::from_raw(o) }.set_number(key, value);
}

pub(crate) fn stair_seed_draft(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    kind: i32,
) -> Option<json::Owned> {
    let shape = stair_types.get(usize::try_from(kind).ok()?)?.text();
    let cfg = plan.settings().field(c"stairs");
    let mut draft = json::Owned::empty_object();
    let mut stair = draft.edit();
    stair.set_text(c"levelId", level.id());
    stair.set_text(c"type", shape);
    let width = match kind {
        4 => 27.75,
        6 => 42.,
        7 => 39.,
        _ => cfg.number(c"width", 36.),
    };
    stair.set_number(c"width", width);
    stair.set_number(
        c"tread",
        if kind >= 6 {
            0.
        } else {
            cfg.number(c"tread", 10.5)
        },
    );
    stair.set_number(
        c"nosing",
        if kind >= 6 || kind == 4 {
            0.
        } else {
            cfg.number(c"nosing", 1.)
        },
    );
    stair.set_flag(c"railLeft", kind != 7);
    stair.set_flag(c"railRight", kind != 7);
    stair.set_number(c"railHeight", cfg.number(c"railHeight", 36.));
    for (key, default) in [(c"railStyle", c"balusters"), (c"stringers", c"closed")] {
        let value = cfg.text(key);
        stair.set_text(key, if value.is_empty() { default } else { value });
    }
    if (1..=5).contains(&kind) {
        stair.set_text(c"turn", c"right");
    }
    match kind {
        2 => stair.set_number(c"gap", 4.),
        4 => {
            stair.set_number(c"innerRadius", 2.25);
            stair.set_number(c"treadAngle", 30.);
            stair.set_flag(c"openRisers", true);
        }
        5 => stair.set_number(c"innerRadius", 48.),
        6 => stair.set_number(c"length", 360.),
        7 => stair.set_number(c"length", width),
        _ => {}
    }
    Some(draft)
}

/// # Safety
/// The plan and level must be readable. The caller owns the returned draft.
#[no_mangle]
pub unsafe extern "C" fn stair_seed(p: *mut Json, level: *mut Json, kind: i32) -> *mut Json {
    unsafe { stair_seed_draft(PlanRef::from_raw(p), PlanRef::from_raw(level), kind) }
        .map_or(null_mut(), json::Owned::into_raw)
}

fn placed_stair(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    kind: i32,
    mut a: V,
    mut b: V,
    down: bool,
) -> Option<json::Owned> {
    use std::f64::consts::{PI, TAU};
    let defaults = stair_seed_draft(plan, level, kind)?;
    let mut draft = json::Owned::empty_object();
    let mut stair = draft.edit();
    stair.set_text(c"id", &entity_name(b's'));
    stair.merge(defaults);
    let mut angle = atan2(b.y - a.y, b.x - a.x) + PI / 2.;
    if down && kind != 7 {
        std::mem::swap(&mut a, &mut b);
        angle += PI;
        stair.set_flag(c"down", true);
    }
    stair.set_xy(if kind == 7 { mul(add(a, b), 0.5) } else { a });
    stair.set_number(c"rotation", remainder(angle, TAU));
    if kind >= 6 {
        stair.set_number(c"length", clamp(dist(a, b), 12., 1200.));
    }
    if kind == 0 {
        let (key, value) = fitted_stair(plan, stair.view(), dist(a, b), true);
        stair.set_number(key, value);
        if down {
            let layout = stair_profile(plan, stair.view());
            stair.set_xy(sub(
                b,
                mul(
                    rotate(v(0., -1.), angle),
                    layout.tread * f64::from(layout.treads),
                ),
            ));
        }
    }
    Some(draft)
}

/// # Safety
/// The plan must be editable and the level readable while preparing the
/// draft. The returned row belongs to the plan.
#[no_mangle]
pub unsafe extern "C" fn new_stair(
    p: *mut Json,
    level: *mut Json,
    kind: i32,
    a: V,
    b: V,
    down: bool,
) -> *mut Json {
    let Some(mut draft) = (unsafe {
        placed_stair(
            PlanRef::from_raw(p),
            PlanRef::from_raw(level),
            kind,
            a,
            b,
            down,
        )
    }) else {
        return null_mut();
    };
    let identity = draft.as_mut_ptr();
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    plan.default_array(c"stairs");
    if plan.field(c"stairs").append_owned(draft) {
        identity
    } else {
        null_mut()
    }
}

pub(crate) fn spiral_radius(stair: PlanRef<'_>) -> f64 {
    clamp(stair.number(c"innerRadius", 2.25), 0.5, 10000.)
        + clamp(stair.number(c"width", 36.), 1., 10000.)
        + 1.
}

/// # Safety
/// The supplied stair is readable.
#[no_mangle]
pub unsafe extern "C" fn spiral_well_half(o: *mut Json) -> f64 {
    spiral_radius(unsafe { PlanRef::from_raw(o) })
}

/// Capture all settings and floor heights before invoking a visitor. The
/// layout's native pointers are node identities. Building uses only values.
fn prepare_flight<'a>(
    plan: PlanRef<'_>,
    stair: PlanRef<'_>,
    visit: &'a mut dyn FnMut(StairStep<'_>),
) -> Flight<'a> {
    use std::f64::consts::PI;
    let defaults = plan.settings().field(c"stairs");
    let mut h = resolve_heights(plan, stair);
    let kind = stair.text(c"type").to_bytes();
    let (ramp, landing, reverse, angle, winder, spiral, curved) = (
        kind == b"ramp",
        kind == b"landing",
        kind == b"u",
        kind == b"l",
        kind == b"winder",
        kind == b"spiral",
        kind == b"curved",
    );
    let split_landing = reverse && stair.flag(c"splitLanding");
    let width = clamp(stair.number(c"width", 36.), 1., 10000.);
    let mut tread = clamp(stair.number(c"tread", 10.5), 0.1, 1000.);
    let rise = clamp(h.rise, 1., 100000.);
    let mut length = clamp(
        stair.number(c"length", if landing { width } else { 360. }),
        1.,
        100000.,
    );
    let minimum = if winder {
        5
    } else if split_landing {
        4
    } else if angle || reverse {
        3
    } else {
        2
    };
    let count = if ramp || landing {
        1
    } else {
        stair_count(defaults, stair, rise).clamp(minimum, 512)
    };
    if h.run_lock > 0. {
        if ramp {
            length = h.run_lock;
        } else {
            tread = locked_tread(h.run_lock, count - 1, tread);
        }
    }
    let step = rise / f64::from(count);
    h.tread = if ramp || landing { length } else { tread };
    h.riser = if ramp || landing { 0. } else { step };
    h.rise = rise;
    h.risers = if ramp || landing { 0 } else { count };
    if !landing && !ramp && !spiral {
        h.high_riser = h.riser > defaults.number(c"maxRiser", 7.75) + 1e-6;
        h.short_tread = tread < defaults.number(c"minTread", 10.) - 1e-6;
    }
    let shape = if ramp || landing {
        StairShape::Platform { length, ramp }
    } else if spiral || curved {
        let inner = clamp(
            stair.number(c"innerRadius", if spiral { 2.25 } else { 48. }),
            0.5,
            10000.,
        );
        let radius = inner + clamp(stair.number(c"walkline", 12.), 1., width);
        let angle = clamp(
            if spiral {
                stair.number(c"treadAngle", 30.) * PI / 180.
            } else {
                tread / radius
            },
            0.001,
            PI / 2.,
        );
        StairShape::Arc {
            inner,
            angle,
            spiral,
        }
    } else if angle || reverse || winder {
        let extra = if winder { 2 } else { i32::from(split_landing) };
        let half = ceil(f64::from(count - extra) / 2.);
        let split = clamp(
            round(stair.number(c"split", half)),
            1.,
            f64::from(count - 1 - extra),
        ) as i32;
        let gap = clamp(stair.number(c"gap", 4.), 0., 10000.);
        StairShape::Turn {
            split,
            gap,
            reverse,
            split_landing,
            winder,
        }
    } else {
        StairShape::Straight
    };
    Flight {
        layout: h,
        shape,
        origin: stair.xy(),
        turn: if stair.is(c"turn", c"left") { -1. } else { 1. },
        rotation: stair.num(c"rotation"),
        width,
        tread,
        step,
        index: 0,
        flight: 0,
        step_index: 0,
        count: 0,
        runs: 0,
        breakline: stair.option(c"breakline", true),
        break_at: (!stair.field(c"breakAt").is_null()).then(|| stair.num(c"breakAt")),
        visit,
    }
}

pub(crate) fn visit_stair(
    plan: PlanRef<'_>,
    stair: PlanRef<'_>,
    mut visit: impl FnMut(StairStep<'_>),
) -> StairLayout {
    prepare_flight(plan, stair, &mut visit).build()
}

pub(crate) fn stair_profile(plan: PlanRef<'_>, stair: PlanRef<'_>) -> StairLayout {
    visit_stair(plan, stair, |_| {})
}

/// # Safety
/// The plan and stair are readable while dimensions are collected. The
/// caller supplies a valid synchronous callback and context. Each tread and
/// its points expire on return. Keep the plan live to use returned node IDs.
#[no_mangle]
pub unsafe extern "C" fn stair_layout(
    p: *mut Json,
    o: *mut Json,
    visitor: Option<TreadVisitor>,
    context: *mut c_void,
) -> StairLayout {
    let mut emit = |step: StairStep<'_>| {
        if let Some(visit) = visitor {
            let mut buffer = [V::default(); 32];
            let mut tread = step.native(&mut buffer);
            // SAFETY: both stack records remain alive for this call only.
            unsafe { visit(context, &mut tread) };
        }
    };
    let flight = unsafe { prepare_flight(PlanRef::from_raw(p), PlanRef::from_raw(o), &mut emit) };
    flight.build()
}

struct StairCuts {
    threshold: f64,
    start: V,
    up: V,
    lo: [f64; 2],
    hi: [f64; 2],
    vertices: usize,
    rings: Vec<Vec<V>>,
    join: bool,
}

impl StairCuts {
    fn extend(&mut self, t: StairStep<'_>) {
        let mut q = t.points;
        if !(3..=32).contains(&q.len()) || self.vertices + q.len() > 4096 {
            return;
        }
        let trimmed;
        if (t.flight != 0 || t.ramp) && q.len() == 4 {
            let rise = fmax(t.step, 1e-9);
            let base = t.top - if t.ramp { rise } else { 0. };
            let fraction = (self.threshold - base) / rise;
            if fraction >= 1. - 1e-8 {
                return;
            }
            if fraction > 0. {
                trimmed = [
                    add(q[0], mul(sub(q[3], q[0]), fraction)),
                    add(q[1], mul(sub(q[2], q[1]), fraction)),
                    q[2],
                    q[3],
                ];
                q = &trimmed;
            }
            if (1..=2).contains(&t.flight) {
                let a = dot(sub(q[0], self.start), self.up);
                let b = dot(sub(q[3], self.start), self.up);
                let j = (t.flight - 1) as usize;
                self.lo[j] = fmin(self.lo[j], fmin(a, b));
                self.hi[j] = fmax(self.hi[j], fmax(a, b));
            }
        } else if t.top <= self.threshold {
            return;
        }
        if t.flight != 0 && q.len() == 4 && self.join {
            if let Some(last) = self.rings.last_mut().filter(|last| last.len() == 4) {
                if dist(q[0], last[3]) < 1e-5 && dist(q[1], last[2]) < 1e-5 {
                    last[2..].copy_from_slice(&q[2..]);
                    return;
                }
            }
        }
        self.rings.push(q.to_vec());
        self.join = t.flight != 0;
        self.vertices += q.len();
    }
}

fn weld_outlines(rings: json::Owned) -> json::Owned {
    if rings.view().count() > 1 {
        if let Some(union) = combine_shapes(rings.view(), PlanRef::empty(), SHAPE_UNION) {
            if !union
                .view()
                .children()
                .any(|ring| ring_signed_area(ring) < 0.)
            {
                return union;
            }
        }
    }
    rings
}

pub(crate) fn well_rings(plan: PlanRef<'_>, stair: PlanRef<'_>, upper: PlanRef<'_>) -> json::Owned {
    let clearance = clamp(
        plan.settings().field(c"stairs").number(c"headroom", 80.),
        1.,
        600.,
    );
    let threshold = upper.num(c"elevation") - upper.num(c"floorThickness") - clearance;
    let rotation = stair.num(c"rotation");
    let mut rings = json::Owned::empty_array();
    if stair.is(c"type", c"spiral") {
        let l = stair_profile(plan, stair);
        if l.base + l.rise > threshold {
            let side = 2. * spiral_radius(stair);
            rings.edit().append_owned(owned_ring(footprint_points(
                stair.xy(),
                rotation,
                side,
                side,
            )));
        }
        return rings;
    }
    let mut cuts = StairCuts {
        threshold,
        start: stair.xy(),
        up: rotate(v(0., -1.), rotation),
        lo: [f64::INFINITY; 2],
        hi: [f64::NEG_INFINITY; 2],
        vertices: 0,
        rings: Vec::new(),
        join: false,
    };
    visit_stair(plan, stair, |step| cuts.extend(step));
    for points in cuts.rings {
        rings.edit().append_owned(owned_ring(points));
    }
    if stair.is(c"type", c"u") {
        let lo = fmax(cuts.lo[0], cuts.lo[1]);
        let hi = fmin(cuts.hi[0], cuts.hi[1]);
        let gap = stair.number(c"gap", 4.);
        if hi > lo && gap > 0. {
            let sign = if stair.is(c"turn", c"left") { -1. } else { 1. };
            let center = v((stair.num(c"width") + gap) * 0.5 * sign, -(lo + hi) * 0.5);
            let at = add(stair.xy(), rotate(center, rotation));
            rings
                .edit()
                .append_owned(owned_ring(footprint_points(at, rotation, gap, hi - lo)));
        }
    }
    weld_outlines(rings)
}

/// # Safety
/// Inputs remain readable during this call. The caller owns the returned array.
#[no_mangle]
pub unsafe extern "C" fn stair_well(p: *mut Json, o: *mut Json, upper: *mut Json) -> *mut Json {
    unsafe {
        well_rings(
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            PlanRef::from_raw(upper),
        )
    }
    .into_raw()
}

/// # Safety
/// Both nodes are readable for this query.
#[no_mangle]
pub unsafe extern "C" fn through_floor(p: *mut Json, o: *mut Json, index: i32) -> bool {
    through_floor_for(PlanRef::from_raw(p), PlanRef::from_raw(o), index)
}

pub(crate) fn through_floor_for(p: PlanRef<'_>, o: PlanRef<'_>, index: i32) -> bool {
    let levels = p.field(c"levels");
    let upper = levels.at(index);
    let lower = levels.at(index.saturating_sub(1));
    let down = o.flag(c"down") && o.field(c"bottom").is_null() && !o.is(c"type", c"landing");
    let start = if down { upper } else { lower };
    !upper.is_null()
        && o.is(c"levelId", start.id())
        && o.option(c"autoStairwell", true)
        && (!down
            || (!lower.is_null() && (lower.is(c"kind", c"floor") || lower.num(c"height") >= 72.0)))
}

#[derive(Clone, Copy)]
pub(crate) struct WellSource {
    pub(crate) point: V,
    pub(crate) index: i32,
    pub(crate) area: f64,
}

pub(crate) fn floor_stair_cuts(
    plan: PlanRef<'_>,
    index: i32,
    mut sources: Option<&mut Vec<WellSource>>,
) -> Option<json::Owned> {
    let stairs = plan.field(c"stairs");
    let upper = plan.field(c"levels").at(index);
    if upper.is_null() || stairs.count() == 0 {
        return None;
    }
    let mut rings = json::Owned::empty_array();
    for (i, stair) in stairs.children().enumerate() {
        if !through_floor_for(plan, stair, index) {
            continue;
        }
        let well = well_rings(plan, stair, upper);
        if let Some(samples) = sources.as_mut() {
            for poly in well.view().children() {
                let (a, b) = (poly.at(0).xy(), poly.at(1).xy());
                let area = ring_signed_area(poly);
                let point = add(
                    mul(add(a, b), 0.5),
                    mul(perp(unit(sub(b, a))), copysign(0.01, area)),
                );
                samples.push(WellSource {
                    point,
                    index: i as i32,
                    area: fabs(area),
                });
            }
        }
        rings.edit().append_rows(well);
    }
    Some(weld_outlines(rings))
}

/// # Safety
/// The plan is readable. The optional sources array is editable after
/// the query. The caller owns the returned rings.
#[no_mangle]
pub unsafe extern "C" fn stair_outlines(p: *mut Json, index: i32, sources: *mut Json) -> *mut Json {
    let mut samples = Vec::new();
    let output = (!sources.is_null()).then_some(&mut samples);
    let result = floor_stair_cuts(unsafe { PlanRef::from_raw(p) }, index, output);
    if !samples.is_empty() {
        let mut target = unsafe { PlanEdit::from_raw(sources) };
        for sample in samples {
            let mut point = owned_point(sample.point);
            point.edit().set_number(c"index", f64::from(sample.index));
            point.edit().set_number(c"area", sample.area);
            target.append_owned(point);
        }
    }
    result.map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The plan is readable. The caller owns the returned rings.
#[no_mangle]
pub unsafe extern "C" fn stair_openings(p: *mut Json, index: i32) -> *mut Json {
    floor_stair_cuts(unsafe { PlanRef::from_raw(p) }, index, None)
        .map_or(null_mut(), json::Owned::into_raw)
}

pub(crate) fn stair_midpoint(plan: PlanRef<'_>, stair: PlanRef<'_>) -> V {
    let b = stair_profile(plan, stair).local;
    add(
        stair.xy(),
        rotate(mul(add(b.lo, b.hi), 0.5), stair.num(c"rotation")),
    )
}

/// # Safety
/// Both inputs are readable for the measurement.
#[no_mangle]
pub unsafe extern "C" fn stair_center(p: *mut Json, o: *mut Json) -> V {
    unsafe { stair_midpoint(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
}

fn reverse_sections(stair: &mut PlanEdit<'_>) {
    let edges = stair.view().field(c"railEdges");
    if edges.is_null() {
        return;
    }
    let mut reversed = json::Owned::empty_object();
    let shape = stair.view().text(c"type").to_bytes();
    let turning = matches!(shape, b"l" | b"u" | b"winder");
    for edge in edges.children() {
        let Some(key) = edge.key() else { continue };
        let (side, suffix) = if let Some(s) = key.to_bytes_with_nul().strip_prefix(b"left:") {
            (c"right:", s)
        } else if let Some(s) = key.to_bytes_with_nul().strip_prefix(b"right:") {
            (c"left:", s)
        } else {
            reversed.edit().copy_value(key, edge);
            continue;
        };
        let Ok(section) = CStr::from_bytes_with_nul(suffix) else {
            continue;
        };
        let to = match (shape, section.to_bytes()) {
            (_, b"f1") if turning => c"f2",
            (_, b"f2") if turning => c"f1",
            (b"u", b"land-side") => c"land-far",
            (b"l", b"land-side") => c"land-back",
            (b"l", b"land-back") | (b"u", b"land-far") => c"land-side",
            _ => section,
        };
        reversed
            .edit()
            .copy_value(&bounded_label(&[side, to], 95), edge);
    }
    stair.replace(c"railEdges", reversed);
}

pub(crate) fn reverse_flight(stair: &mut PlanEdit<'_>, layout: StairLayout) -> bool {
    use std::f64::consts::{PI, TAU};
    let shape = stair.view().text(c"type").to_bytes();
    if stair.view().is_null() || shape == b"landing" {
        return false;
    }
    let end = mul(add(layout.top[0], layout.top[1]), 0.5);
    let mut angle = stair.view().num(c"rotation");
    let left = stair.view().is(c"turn", c"left");
    let arc = matches!(shape, b"spiral" | b"curved");
    let u = shape == b"u";
    let elbow = matches!(shape, b"l" | b"winder");
    if arc {
        let mut radial = unit(sub(end, stair.view().xy()));
        if left {
            radial = mul(radial, -1.);
        }
        angle = atan2(radial.y, radial.x);
    } else {
        if u || elbow {
            stair.set_number(c"split", f64::from(layout.flights[1]) + 1.);
        }
        if elbow {
            angle += if left { PI / 2. } else { -PI / 2. };
        } else if !u {
            angle += PI;
        }
        stair.set_xy(end);
    }
    if arc || u || elbow {
        stair.set_text(c"turn", if left { c"right" } else { c"left" });
    }
    stair.set_number(c"rotation", remainder(angle, TAU));
    stair.swap_fields(c"railLeft", c"railRight");
    stair.swap_fields(c"wallRailLeft", c"wallRailRight");
    reverse_sections(stair);
    true
}

/// # Safety
/// The plan and stair must be readable for layout, then the stair must
/// be exclusively editable. It can be a row in the plan.
#[no_mangle]
pub unsafe extern "C" fn reverse_stair(p: *mut Json, o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let layout = unsafe { stair_profile(PlanRef::from_raw(p), PlanRef::from_raw(o)) };
    reverse_flight(&mut unsafe { PlanEdit::from_raw(o) }, layout)
}

fn minimum_risers(kind: usize, split: bool) -> f64 {
    match kind {
        3 => 5.,
        2 if split => 4.,
        1 | 2 => 3.,
        _ => 1.,
    }
}

fn requested_shape(stair: PlanRef<'_>, shape: &CStr) -> Option<usize> {
    if stair.is_null()
        || stair.is(c"type", shape)
        || matches!(stair.text(c"type").to_bytes(), b"landing" | b"ramp")
    {
        return None;
    }
    stair_types
        .iter()
        .take(6)
        .position(|name| name.text() == shape)
}

fn change_shape(stair: &mut PlanEdit<'_>, kind: usize) {
    stair.set_text(c"type", stair_types[kind].text());
    if kind == 4 {
        stair.set_number(c"innerRadius", 2.25);
        stair.set_number(c"width", fmin(30., stair.view().num(c"width")));
        stair.default_number(c"treadAngle", 30.);
        stair.set_number(c"nosing", 0.);
    } else if kind == 5 && stair.view().num(c"innerRadius") < 12. {
        stair.set_number(c"innerRadius", 48.);
    }
    if kind != 0 && stair.view().field(c"turn").is_null() {
        stair.set_text(c"turn", c"right");
    }
    if kind == 2 {
        stair.default_number(c"gap", 4.);
    } else {
        stair.unset(c"splitLanding");
    }
    let minimum = minimum_risers(kind, stair.view().flag(c"splitLanding"));
    if stair.view().num(c"risers") < minimum {
        stair.unset(c"risers");
    }
    stair.unset(c"split");
    stair.unset(c"railEdges");
}

/// The inspector edits a detached flight so it can compare both
/// midpoints against the same unmodified plan.
pub(crate) fn convert_flight(plan: PlanRef<'_>, stair: &mut PlanEdit<'_>) {
    let Some(kind) = requested_shape(stair.view(), stair.view().text(c"_shape")) else {
        return;
    };
    let before = stair_midpoint(plan, stair.view());
    change_shape(stair, kind);
    let shift = sub(before, stair_midpoint(plan, stair.view()));
    stair.set_xy(add(stair.view().xy(), shift));
}

/// # Safety
/// The drawing is readable, the stair editable, and the requested shape
/// is null or a terminated string. Both inputs may belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn convert_stair(p: *mut Json, o: *mut Json, type_: *mut i8) -> bool {
    if type_.is_null() {
        return false;
    }
    // Capture the index before changing any field that could own the name.
    let Some(kind) = (unsafe { requested_shape(PlanRef::from_raw(o), CStr::from_ptr(type_)) })
    else {
        return false;
    };
    let midpoint = || unsafe { stair_midpoint(PlanRef::from_raw(p), PlanRef::from_raw(o)) };
    let before = midpoint();
    change_shape(&mut unsafe { PlanEdit::from_raw(o) }, kind);
    let shift = sub(before, midpoint());
    let mut stair = unsafe { PlanEdit::from_raw(o) };
    stair.set_xy(add(stair.view().xy(), shift));
    true
}

fn stair_range(stair: &mut PlanEdit<'_>, key: &CStr, lo: f64, hi: f64, integer: bool) {
    let value = stair.view().field(key);
    if value.is_null() {
        return;
    }
    if value.kind() != NUMBER {
        stair.unset(key);
        return;
    }
    let raw = value.scalar_number();
    let next = clamp(if integer { round(raw) } else { raw }, lo, hi);
    if next != raw {
        stair.set_number(key, next);
    }
}

fn restore_fields(stair: &mut PlanEdit<'_>, kind: usize) {
    stair.set_xy(stair.view().xy());
    stair.set_number(c"rotation", stair.view().num(c"rotation"));
    for (key, default) in [
        (c"width", if kind == 7 { 39. } else { 36. }),
        (c"tread", if kind < 6 { 10.5 } else { 0. }),
        (c"nosing", if kind < 6 { 1. } else { 0. }),
    ] {
        stair.set_number(key, stair.view().number(key, default));
    }
    let choices: &[(&CStr, &[&CStr])] = &[
        (c"turn", &[c"left", c"right"]),
        (
            c"railStyle",
            &[
                c"balusters",
                c"open",
                c"middle",
                c"solid",
                c"glass",
                c"cable",
            ],
        ),
        (c"stringers", &[c"closed", c"open", c"center"]),
        (c"treadLock", &[c"depth", c"count"]),
        (c"breakBefore", &[c"outline", c"normal", c"nothing"]),
        (c"breakAfter", &[c"outline", c"normal", c"nothing"]),
    ];
    for &(key, options) in choices {
        if !options.contains(&stair.view().text(key)) {
            stair.unset(key);
        }
    }
    let display = stair.view().field(c"displayAbove");
    if display.kind() != J_BOOL && display.as_text() != c"always" {
        stair.unset(c"displayAbove");
    }
    if stair.view().field(c"railEdges").kind() != OBJECT {
        stair.unset(c"railEdges");
    } else {
        let mut edges = stair.field(c"railEdges");
        for index in (0..edges.view().count()).rev() {
            if !matches!(edges.view().at(index).as_text().to_bytes(), b"on" | b"off") {
                edges.remove(index);
            }
        }
    }
}

fn normalize_flight(stair: &mut PlanEdit<'_>, loading: bool) {
    let kind = stair_types
        .iter()
        .position(|shape| stair.view().is(c"type", shape.text()))
        .unwrap_or_else(|| {
            stair.set_text(c"type", stair_types[0].text());
            0
        });
    if loading {
        restore_fields(stair, kind);
    }
    let minimum = minimum_risers(kind, stair.view().flag(c"splitLanding"));
    stair_range(stair, c"width", 12., 240., false);
    if kind < 6 {
        if stair.view().num(c"tread") <= 0. {
            stair.set_number(c"tread", 10.5);
        }
        stair_range(stair, c"tread", 4., 30., false);
        stair_range(stair, c"nosing", 0., 3., false);
    }
    let width = stair.view().num(c"width");
    for (key, lo, hi, integer) in [
        (c"risers", minimum, 80., true),
        (c"rise", 1., 600., false),
        (c"bottom", -1_000_000., 1_000_000., false),
        (c"split", 1., 80., true),
        (c"gap", 0., 120., false),
        (c"innerRadius", if kind == 4 { 1. } else { 6. }, 600., false),
        (c"treadAngle", 10., 60., false),
        (c"length", 12., 1200., false),
        (c"railHeight", 24., 60., false),
        (c"landingRailHeight", 24., 60., false),
        (c"treadThickness", 0.5, 4., false),
        (c"railOffset", -6., 12., false),
        (c"newelWidth", 1., 12., false),
        (c"balusterWidth", 0.5, 6., false),
        (c"balustersPerTread", 1., 4., true),
        (c"handrailWidth", 1., 8., false),
        (c"handrailHeight", 0.75, 8., false),
        (c"skirtInset", -6., width * 0.5 - 1., false),
        (c"runnerWidth", 0., width, false),
        (c"walkline", 1., width, false),
        (c"stringerAbove", 0., 12., false),
        (c"stringerBelow", 1., 24., false),
        (c"breakAt", 0., 1200., false),
    ] {
        stair_range(stair, key, lo, hi, integer);
    }
}

pub(crate) fn normalize_flights(plan: &mut PlanEdit<'_>, loading: bool) {
    if loading {
        let cfg = plan.view().settings().field(c"stairs");
        let legacy = [
            c"width",
            c"tread",
            c"nosing",
            c"railHeight",
            c"railStyle",
            c"stringers",
            c"maxRiser",
            c"headroom",
        ];
        if cfg.num(c"targetRiser") == 7.
            && cfg.field(c"minTread").is_null()
            && legacy.iter().all(|key| !cfg.field(key).is_null())
        {
            plan.field(c"settings")
                .field(c"stairs")
                .unset(c"targetRiser");
        }
    }
    for index in (0..plan.view().field(c"stairs").count()).rev() {
        let row = plan.view().field(c"stairs").at(index);
        let lost = plan
            .view()
            .field(c"levels")
            .find_id(row.text(c"levelId"))
            .is_null();
        if row.id().is_empty() || lost && !loading {
            clear_row_bindings(plan, c"stairs", index);
            plan.field(c"stairs").remove(index);
            continue;
        }
        let replacement = lost.then(|| first_site_floor(plan.view()).id().to_owned());
        let mut stair = plan.field(c"stairs").into_at(index);
        if let Some(id) = replacement {
            stair.set_text(c"levelId", &id);
        }
        normalize_flight(&mut stair, loading);
    }
}

/// # Safety
/// The caller grants exclusive access to the drawing during normalization.
#[no_mangle]
pub unsafe extern "C" fn normalize_stairs(p: *mut Json, loading: bool) {
    normalize_flights(&mut unsafe { PlanEdit::from_raw(p) }, loading);
}

pub(crate) fn step_height(plan: PlanRef<'_>, stair: PlanRef<'_>, pos: V, last: f64) -> f64 {
    let (mut best, mut nearest) = (f64::NEG_INFINITY, f64::INFINITY);
    visit_stair(plan, stair, |t| {
        let points = t.points;
        if !contains(points, pos)
            && !points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .any(|(&a, &b)| dist(pos, closest(pos, a, b)) < 1e-5)
        {
            return;
        }
        let mut z = t.top;
        if t.flight != 0 || t.ramp {
            let d = sub(t.back[0], t.front[0]);
            let f = clamp(dot(sub(pos, t.front[0]), d) / fmax(1e-9, dot(d, d)), 0., 1.);
            z += t.step * (f - if t.ramp { 1. } else { 0.5 });
        }
        let delta = if last.is_finite() { fabs(z - last) } else { -z };
        if delta < nearest {
            best = z;
            nearest = delta;
        }
    });
    best
}

/// # Safety
/// Both nodes are null or readable until the stair dimensions are copied.
#[no_mangle]
pub unsafe extern "C" fn stair_surface(p: *mut Json, o: *mut Json, pos: V, near_z: f64) -> f64 {
    unsafe { step_height(PlanRef::from_raw(p), PlanRef::from_raw(o), pos, near_z) }
}

#[cfg(test)]
mod stair_tests {
    use super::*;
    #[test]
    fn bad_shapes_do_not_create_rows_and_the_draft_outlives_its_sources() {
        let draft = {
            let plan=json::Owned::from_bytes(br#"{"levels":[{"id":"floor"}],"settings":{"stairs":{"stringers":"center","width":41}}}"#).unwrap();
            let level = plan.view().field(c"levels").at(0);
            for kind in [-1, 8, i32::MAX] {
                assert!(stair_seed_draft(plan.view(), level, kind).is_none());
            }
            placed_stair(plan.view(), level, 0, v(1., 2.), v(3., 105.), true).unwrap()
        };
        assert_eq!(draft.view().num(c"width"), 41.);
        assert_eq!(draft.view().text(c"stringers"), c"center");
        assert_eq!(draft.view().text(c"levelId"), c"floor");
        assert!(draft.view().flag(c"down"));
    }

    #[test]
    fn reversing_sections_ignores_unkeyed_values_and_remaps_both_flights() {
        let mut stair =
            json::Owned::from_bytes(br#"{"type":"u","railEdges":["on",null]}"#).unwrap();
        reverse_sections(&mut stair.edit());
        assert_eq!(stair.view().field(c"railEdges").count(), 0);
        let mut edges = stair.edit().into_field(c"railEdges");
        edges.set_text(c"right:land-side", c"on");
        edges.set_text(c"left:f2", c"off");
        edges.set_text(c"other", c"on");
        reverse_sections(&mut stair.edit());
        let edges = stair.view().field(c"railEdges");
        assert_eq!(edges.text(c"left:land-far"), c"on");
        assert_eq!(edges.text(c"right:f1"), c"off");
        assert_eq!(edges.text(c"other"), c"on");
    }

    #[test]
    fn lost_floors_recover_only_when_loading() {
        let mut plan=json::Owned::from_bytes(br#"{"levels":[{"id":"b"},{"id":"f","kind":"floor"}],
            "stairs":[{"id":"lost","levelId":"gone","type":"winder","risers":2,"width":"bad","railEdges":{"l":"on","r":1}},{"levelId":"f"}]}"#).unwrap();
        let mut editing = plan.view().duplicate().unwrap();
        normalize_flights(&mut editing.edit(), false);
        assert_eq!(editing.view().field(c"stairs").count(), 0);
        normalize_flights(&mut plan.edit(), true);
        let rows = plan.view().field(c"stairs");
        assert_eq!(rows.count(), 1);
        let stair = rows.at(0);
        assert_eq!(stair.text(c"levelId"), c"f");
        assert_eq!(stair.num(c"risers"), 5.);
        assert_eq!(stair.num(c"width"), 36.);
        assert_eq!(stair.field(c"railEdges").count(), 1);
    }

    #[test]
    fn arc_segments_stay_in_the_native_vertex_budget() {
        let mut stair = json::Owned::from_bytes(
            br#"{"type":"spiral","risers":512,"treadAngle":10000,"width":39}"#,
        )
        .unwrap();
        for turn in [c"right", c"left"] {
            stair.edit().set_text(c"turn", turn);
            let mut steps = 0;
            let layout = visit_stair(PlanRef::empty(), stair.view(), |step| {
                let n = step.points.len();
                if step.landing {
                    assert!((3..=8).contains(&n));
                } else {
                    assert_eq!(n, 32);
                }
                steps += 1;
            });
            assert_eq!(steps, 512);
            assert_eq!(layout.treads, 511);
        }
    }

    #[test]
    fn prepared_flight_retains_dimensions_after_the_draft_is_released() {
        let mut total = 0;
        let mut count = |t: StairStep<'_>| {
            assert_eq!(t.points.len(), 4);
            total += 1;
        };
        let flight = {
            let stair = json::Owned::from_bytes(
                br#"{"type":"straight","risers":11,"tread":9,"breakAt":12}"#,
            )
            .unwrap();
            prepare_flight(PlanRef::empty(), stair.view(), &mut count)
        };
        let layout = flight.build();
        assert_eq!(total, 10);
        assert_eq!(layout.path, 90.);
        assert!(layout.has_break);
    }

    #[test]
    fn stair_opening_collects_sources_before_extending_the_output() {
        let drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"a","elevation":0},{"id":"b","elevation":108,"floorThickness":12}],
            "stairs":[{"type":"straight","levelId":"a","tread":10.5,"risers":16,"width":36}]}"#).unwrap();
        let mut sources = Vec::new();
        let rings = floor_stair_cuts(drawing.view(), 1, Some(&mut sources)).unwrap();
        assert_eq!(rings.view().count(), 1);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].index, 0);
        let ring = rings.view().at(0);
        assert_eq!(sources[0].area, ring_signed_area(ring).abs());
        assert!(inside_ring(ring, sources[0].point));
    }
}
