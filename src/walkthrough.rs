use crate::*;
use std::ffi::{CStr, CString};

/// Fields of a key frame, in the order of EYE, PITCH and HEADING.
const TRACKS: [&CStr; 3] = [c"eyeHeight", c"pitch", c"angle"];

/// Most vertices on one smoothed path.
const PATH_LIMIT: usize = 65536;

/// Tallest step a walker can take up or down without stairs.
const STEP_LIMIT: f64 = 14.0001;

fn blend(a: V, b: V, ta: f64, tb: f64, t: f64) -> V {
    add(a, mul(sub(b, a), (t - ta) / (tb - ta)))
}

fn spline(a: V, b: V, c: V, d: V, frac: f64) -> V {
    let t1 = dist(a, b).sqrt();
    let t2 = t1 + dist(b, c).sqrt();
    let t3 = t2 + dist(c, d).sqrt();
    let t = t1 + frac * (t2 - t1);
    let ab = blend(a, b, 0.0, t1, t);
    let bc = blend(b, c, t1, t2, t);
    let cd = blend(c, d, t2, t3, t);
    blend(
        blend(ab, bc, 0.0, t2, t),
        blend(bc, cd, t1, t3, t),
        t1,
        t2,
        t,
    )
}

/// A control point which survived the removal of repeated points.
struct Control<'a> {
    /// Position in the plan's own list of points.
    index: i32,
    point: PlanRef<'a>,
}

/// A path being calculated. Keys carry no plan pointers until they are
/// published, and a closing key has no control point of its own.
#[derive(Default)]
struct Trace<'a> {
    points: Vec<V>,
    along: Vec<f64>,
    keys: Vec<Key>,
    controls: Vec<Control<'a>>,
    length: f64,
    duration: f64,
    closed: bool,
}

const BLANK_KEY: Key = Key {
    distance: 0.0,
    arrival: 0.0,
    departure: 0.0,
    value: [0.0; 3],
    speed: 0.0,
    point: null_mut(),
};

impl<'a> Trace<'a> {
    /// Smooth and time the path. A rejected path keeps what was calculated.
    fn build(&mut self, walk: PlanRef<'a>) -> bool {
        self.follow(walk) && self.length >= 1.0 && self.schedule(walk)
    }

    fn follow(&mut self, walk: PlanRef<'a>) -> bool {
        let list = walk.field(c"points");
        if !(2..=4096).contains(&list.count()) {
            return false;
        }
        let mut corners: Vec<V> = Vec::with_capacity(list.count() as usize);
        for index in 0..list.count() {
            let point = list.at(index);
            let p = point.xy();
            if p.x.abs() > 10000000.0 || p.y.abs() > 10000000.0 {
                return false;
            }
            if corners.last().map_or(true, |&q| dist(p, q) > 0.5) {
                corners.push(p);
                self.controls.push(Control { index, point });
            }
        }
        if corners.len() < 2 {
            return false;
        }
        let closed = walk.flag(c"closed");
        if closed && corners.len() > 2 && dist(corners[0], corners[corners.len() - 1]) <= 0.5 {
            corners.pop();
            self.controls.pop();
        }
        let n = corners.len();
        self.closed = closed && n > 2;
        let legs = if self.closed { n } else { n - 1 };
        self.keys = vec![BLANK_KEY; legs + 1];

        let steps = |i: usize| (dist(corners[i], corners[(i + 1) % n]) / 3.0).ceil() as usize;
        let mut capacity = 1;
        for i in 0..legs {
            if steps(i) > PATH_LIMIT - capacity {
                return false;
            }
            capacity += steps(i);
        }
        self.points.reserve_exact(capacity);
        self.along.reserve_exact(capacity);

        let mut last = corners[0];
        self.points.push(last);
        self.along.push(0.0);
        for i in 0..legs {
            let b = corners[i];
            let c = corners[(i + 1) % n];
            // An open path extends straight past both ends.
            let a = match i {
                0 if self.closed => corners[n - 1],
                0 => sub(mul(b, 2.0), c),
                _ => corners[i - 1],
            };
            let d = if self.closed || i + 2 < n {
                corners[(i + 2) % n]
            } else {
                sub(mul(c, 2.0), b)
            };
            let count = steps(i);
            for k in 1..=count {
                let p = if k == count {
                    c
                } else {
                    spline(a, b, c, d, k as f64 / count as f64)
                };
                let gap = dist(last, p);
                if gap < 0.0001 {
                    continue;
                }
                self.length += gap;
                self.along.push(self.length);
                self.points.push(p);
                last = p;
            }
            self.keys[i + 1].distance = self.length;
        }
        true
    }

    /// Set when the camera reaches and leaves every key, and where it looks.
    fn schedule(&mut self, walk: PlanRef<'_>) -> bool {
        let defaults = [walk.number(c"eyeHeight", 60.0), walk.num(c"pitch"), 0.0];
        let mut speed = walk.number(c"speed", 36.0);
        let mut angle = 0.0;
        let last = self.keys.len() - 1;
        for i in 0..=last {
            let frame = self.controls.get(i).map(|c| c.point.field(c"key"));
            let read = |name: &CStr, fallback: f64| {
                frame.map_or(fallback, |frame| frame.number(name, fallback))
            };
            if i > 0 {
                if speed <= 0.0 || speed > 100000.0 {
                    return false;
                }
                self.duration += (self.keys[i].distance - self.keys[i - 1].distance) / speed;
            }
            let arrival = self.duration;
            self.duration += clamp(read(c"pause", 0.0), 0.0, 86400.0);
            let changed_speed = read(c"speed", 0.0);
            if changed_speed > 0.0 {
                speed = changed_speed;
            }
            let end = if i == 0 || !self.closed {
                defaults
            } else {
                self.keys[0].value
            };
            let key = &mut self.keys[i];
            key.arrival = arrival;
            key.departure = self.duration;
            key.speed = speed;
            for (h, name) in TRACKS.into_iter().enumerate() {
                let mut value = read(name, f64::NAN);
                if value.is_finite() && h == HEADING as usize {
                    angle += short_turn(value - angle);
                    value = angle;
                }
                if !value.is_finite() && (i == 0 || i == last) {
                    value = end[h];
                }
                key.value[h] = value;
            }
        }
        for h in 0..TRACKS.len() {
            fill_gaps(&mut self.keys, h);
        }
        self.duration > 0.0 && self.duration < 10000000.0
    }
}

/// The same turn in degrees, by the shorter way around.
fn short_turn(degrees: f64) -> f64 {
    let d = degrees % 360.0;
    if d > 180.0 {
        d - 360.0
    } else if d < -180.0 {
        d + 360.0
    } else {
        d
    }
}

/// Spread a setting evenly by distance over keys which do not define it.
fn fill_gaps(keys: &mut [Key], track: usize) {
    let mut from = 0;
    for to in 1..keys.len() {
        let b = keys[to];
        if !b.value[track].is_finite() {
            continue;
        }
        let a = keys[from];
        for key in &mut keys[from + 1..to] {
            let t = (key.distance - a.distance) / (b.distance - a.distance);
            key.value[track] = a.value[track] + t * (b.value[track] - a.value[track]);
        }
        from = to;
    }
}

/// The closest place on a path.
#[derive(Clone, Copy)]
struct Nearest {
    gap: f64,
    point: V,
    along: f64,
}

/// The smoothed direction of the camera between frames.
#[derive(Clone, Copy, Default)]
struct Heading {
    yaw: f64,
    started: bool,
}

/// Settings which hold for a whole run.
struct Shot {
    elevation: f64,
    /// A fixed point to look at, and its height above the floor.
    focus: Option<(V, f64)>,
}

impl Shot {
    fn read(plan: PlanRef<'_>, walk: PlanRef<'_>) -> Self {
        let level = plan.field(c"levels").find_id(walk.text(c"levelId"));
        let focus = walk.field(c"focus");
        Self {
            elevation: level.num(c"elevation"),
            focus: (!focus.is_null()).then(|| {
                let eye = walk.number(c"eyeHeight", 60.0);
                (focus.xy(), walk.number(c"focusHeight", eye))
            }),
        }
    }
}

/// A read-only view of a finished route.
#[derive(Clone, Copy)]
struct Course<'a> {
    points: &'a [V],
    along: &'a [f64],
    feet: &'a [f64],
    keys: &'a [Key],
    length: f64,
    duration: f64,
    closed: bool,
}

/// # Safety
/// A non-null pointer with a positive count must refer to that many
/// initialized values which stay unchanged for the lifetime of the slice.
unsafe fn route_slice<'a, T>(p: *const T, n: i32) -> &'a [T] {
    match usize::try_from(n) {
        // SAFETY: guaranteed by the caller.
        Ok(n) if n > 0 && !p.is_null() => unsafe { core::slice::from_raw_parts(p, n) },
        _ => &[],
    }
}

impl<'a> Course<'a> {
    /// # Safety
    /// The route must be null or live, with arrays matching its counts. The
    /// arrays must not change or be released while the view is in use. The
    /// heading fields are not borrowed.
    unsafe fn from_raw(r: *const Route) -> Self {
        // SAFETY: guaranteed by the caller.
        unsafe {
            let r = if r.is_null() { Route::default() } else { *r };
            Self {
                points: route_slice(r.pts, r.n),
                along: route_slice(r.cum, r.n),
                feet: route_slice(r.feet, r.n),
                keys: route_slice(r.keys, r.controls),
                length: r.length,
                duration: r.duration,
                closed: r.closed,
            }
        }
    }

    /// The first vertex of the stretch holding a distance along the path.
    /// There must be at least two vertices.
    fn stretch(self, d: f64) -> usize {
        self.along[1..self.along.len() - 1].partition_point(|&at| !(at > d))
    }

    /// A position and the direction of travel there.
    fn position(self, d: f64) -> (V, V) {
        if self.points.len() < 2 || self.along.len() < 2 || !(self.length > 0.0) {
            return (v(0.0, 0.0), v(1.0, 0.0));
        }
        let d = if self.closed { d % self.length } else { d };
        let d = clamp(d, 0.0, self.length);
        let k = self.stretch(d);
        let (a, b) = (self.points[k], self.points[k + 1]);
        (
            blend(a, b, self.along[k], self.along[k + 1], d),
            unit(sub(b, a)),
        )
    }

    /// The sampled walking surface, if this route has one.
    fn ground(self, d: f64) -> Option<f64> {
        if self.feet.len() < 2 || self.along.len() < 2 {
            return None;
        }
        let d = if self.closed { d % self.length } else { d };
        let k = self.stretch(d);
        let (from, to) = (self.along[k], self.along[k + 1]);
        let t = clamp((d - from) / (to - from).max(1e-8), 0.0, 1.0);
        Some(self.feet[k] + (self.feet[k + 1] - self.feet[k]) * t)
    }

    /// Camera settings at a time, holding still during a pause.
    fn sample(self, t: f64) -> Key {
        let [first, rest @ ..] = self.keys else {
            return BLANK_KEY;
        };
        let Some(inner) = rest.len().checked_sub(1) else {
            return *first;
        };
        let k = rest[..inner].partition_point(|key| key.arrival <= t);
        let (mut key, next) = (self.keys[k], self.keys[k + 1]);
        if t <= key.departure {
            return key;
        }
        if t >= next.arrival {
            return next;
        }
        let f = (t - key.departure) / (next.arrival - key.departure);
        key.distance += f * (next.distance - key.distance);
        for (value, to) in key.value.iter_mut().zip(next.value) {
            *value += f * (to - *value);
        }
        key
    }

    /// Eye and target at a time. `dt` is the time since the previous frame.
    fn pose(self, shot: &Shot, heading: &mut Heading, time: f64, dt: f64) -> (V3, V3) {
        use std::f64::consts::PI;
        let key = self.sample(clamp(time, 0.0, self.duration));
        let s = key.distance;
        let (here, tangent) = self.position(s);
        let feet = self.ground(s).unwrap_or(shot.elevation);
        let eye = V3 {
            x: here.x,
            y: feet + key.value[EYE as usize],
            z: here.y,
        };
        if let Some((focus, height)) = shot.focus {
            let target = V3 {
                x: focus.x,
                y: feet + height,
                z: focus.y,
            };
            return (eye, target);
        }
        // Look a few steps ahead, so the camera turns before each corner.
        let mut ahead = if self.closed || s + 54.0 <= self.length {
            sub(self.position(s + 54.0).0, here)
        } else {
            tangent
        };
        if length(ahead) < 0.0001 {
            ahead = tangent;
        }
        let yaw = ahead.y.atan2(ahead.x);
        if !heading.started || s <= 0.0 || dt <= 0.0 {
            heading.yaw = yaw;
        } else {
            let delta = remainder(yaw - heading.yaw, 2.0 * PI);
            heading.yaw += delta * (1.0 - (-7.0 * dt).exp());
        }
        heading.started = true;
        let angle = heading.yaw - key.value[HEADING as usize] * PI / 180.0;
        let pitch = clamp(key.value[PITCH as usize], -80.0, 80.0) * PI / 180.0;
        let target = V3 {
            x: eye.x + 100.0 * angle.cos(),
            y: eye.y + 100.0 * pitch.tan(),
            z: eye.z + 100.0 * angle.sin(),
        };
        (eye, target)
    }

    /// Rebuild the camera turn for an arbitrary slider position. Only the last
    /// few seconds contribute appreciably to the exponential smoothing.
    fn seek(self, shot: &Shot, heading: &mut Heading, time: f64, fps: i32) -> (V3, V3) {
        let rate = clamp(f64::from(fps), 1.0, 120.0);
        let time = clamp(time, 0.0, self.duration);
        let last = (time * rate - 1e-8).ceil();
        heading.started = false;
        if shot.focus.is_none() {
            let mut k = (last - 4.0 * rate).max(0.0);
            while k < last {
                self.pose(shot, heading, k / rate, 1.0 / rate);
                k += 1.0;
            }
        }
        self.pose(shot, heading, time, 1.0 / rate)
    }

    fn nearest(self, pos: V) -> Option<Nearest> {
        let mut best: Option<Nearest> = None;
        for (ends, &start) in self.points.windows(2).zip(self.along) {
            let point = closest(pos, ends[0], ends[1]);
            let gap = dist(point, pos);
            if gap < best.map_or(f64::INFINITY, |best| best.gap) {
                best = Some(Nearest {
                    gap,
                    point,
                    along: start + dist(ends[0], point),
                });
            }
        }
        best
    }

    /// Give a new key the camera settings already in effect at its place.
    fn fill_frame(self, frame: &mut PlanEdit<'_>, at: f64) {
        let Some((first, rest)) = self.keys.split_first() else {
            return;
        };
        let k = rest
            .iter()
            .take_while(|key| key.distance <= at + 1e-9)
            .count();
        let a = if k == 0 { first } else { &rest[k - 1] };
        let b = rest.get(k).unwrap_or(a);
        let t = clamp(
            (at - a.distance) / (b.distance - a.distance).max(1e-8),
            0.0,
            1.0,
        );
        for (h, name) in TRACKS.into_iter().enumerate() {
            let value = a.value[h] + (b.value[h] - a.value[h]) * t;
            let scale = if h == EYE as usize { 100.0 } else { 10.0 };
            frame.default_number(name, (value * scale + 0.5).floor() / scale);
        }
        frame.default_number(c"speed", (a.speed * 100.0 + 0.5).floor() / 100.0);
    }

    /// Index of the nearest stop, including the synthesized closing stop.
    fn nearest_stop(self, time: f64) -> usize {
        let mut nearest = 0;
        let mut distance = f64::INFINITY;
        for (i, key) in self.keys.iter().enumerate() {
            let delta = (clamp(time, key.arrival, key.departure) - time).abs();
            if delta < distance {
                distance = delta;
                nearest = i;
            }
        }
        nearest
    }

    /// The time of the next or previous stop, or of that end of the path.
    fn adjacent_key(self, time: f64, previous: bool, framed: impl Fn(usize, &Key) -> bool) -> f64 {
        let mut dest = if previous { 0.0 } else { self.duration };
        for (i, key) in self.keys.iter().enumerate() {
            let end = i == 0 || i + 1 == self.keys.len();
            let closer = if previous {
                key.arrival < time - 0.001 && key.arrival > dest
            } else {
                key.arrival > time + 0.001 && key.arrival < dest
            };
            if closer && (end || framed(i, key)) {
                dest = key.arrival;
            }
        }
        dest
    }
}

/// The highest usable surface within reach of the walker.
fn highest(surfaces: impl Iterator<Item = f64>, low: f64, high: f64) -> Option<f64> {
    surfaces
        .filter(|h| h.is_finite() && *h >= low && *h <= high)
        .reduce(f64::max)
}

pub(crate) fn valid_walk(walk: PlanRef<'_>) -> bool {
    Trace::default().build(walk)
}

/// # Safety
/// Release only a native route produced by path_curve, or an empty one.
#[no_mangle]
pub unsafe extern "C" fn release_route(r: *mut Route) {
    let Some(route) = (unsafe { r.as_mut() }) else {
        return;
    };
    let old = std::mem::take(route);
    // SAFETY: these four independent allocations were transferred to
    // the caller with the CRT allocator. Clearing first permits reuse.
    unsafe {
        free(old.pts.cast());
        free(old.cum.cast());
        free(old.feet.cast());
        free(old.keys.cast());
    }
}

/// # Safety
/// Lend a readable path and empty, writable output. Its borrowed key
/// identities last until the path changes. Even a rejected route may
/// own arrays, so release the output with release_route in both cases.
#[no_mangle]
pub unsafe extern "C" fn path_curve(walk: *mut Json, r: *mut Route) -> bool {
    if r.is_null() {
        return false;
    }
    let mut trace = Trace::default();
    let ready = trace.build(unsafe { PlanRef::from_raw(walk) });
    for (key, control) in trace.keys.iter_mut().zip(&trace.controls) {
        key.point = control.point.as_ptr().cast_mut();
    }
    let native = Route {
        pts: crt_copy(&trace.points),
        cum: crt_copy(&trace.along),
        keys: crt_copy(&trace.keys),
        n: trace.points.len() as i32,
        controls: trace.keys.len() as i32,
        length: trace.length,
        duration: trace.duration,
        closed: trace.closed,
        ..Default::default()
    };
    unsafe {
        r.write(native);
    }
    ready
}

/// # Safety
/// The path is readable during the calculation. If both outputs are
/// provided they must be writable and the caller owns the point array.
#[no_mangle]
pub unsafe extern "C" fn walk_curve(walk: *mut Json, points: *mut *mut V, n: *mut i32) -> f64 {
    let mut trace = Trace::default();
    let ready = trace.build(unsafe { PlanRef::from_raw(walk) });
    if !points.is_null() && !n.is_null() {
        unsafe {
            points.write(crt_copy(&trace.points));
            n.write(if ready { trace.points.len() as i32 } else { 0 });
        }
    }
    if ready {
        trace.duration
    } else {
        0.
    }
}

#[no_mangle]
pub unsafe extern "C" fn route_position(r: *mut Route, d: f64, tangent: *mut V) -> V {
    let (here, direction) = Course::from_raw(r).position(d);
    if !tangent.is_null() {
        tangent.write(direction);
    }
    here
}

/* Sample floor heights once per run, including the walking surfaces of
platform steps. Camera turns and pauses never change the ground level. */

#[no_mangle]
pub unsafe extern "C" fn route_heights(p: *mut Json, walk: *mut Json, r: *mut Route) {
    if r.is_null() || (*r).n < 2 || !(*r).feet.is_null() {
        return;
    }
    let heights = walk_heights(
        PlanRef::from_raw(p),
        PlanRef::from_raw(walk),
        route_slice((*r).pts, (*r).n),
    );
    if !heights.is_empty() {
        (*r).feet = crt_copy(&heights);
    }
}

/// # Safety
/// The drawing, camera path, library and survey cache are readable on
/// the current scene thread. All output heights are independent values.
unsafe fn walk_heights(drawing: PlanRef<'_>, walk: PlanRef<'_>, points: &[V]) -> Vec<f64> {
    if points.len() < 2 || !walk.field(c"focus").is_null() {
        return Vec::new();
    }
    let levels = drawing.field(c"levels");
    let base = levels.find_id(walk.text(c"levelId"));
    if base.is_null() || levels.count() > 256 {
        return Vec::new();
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let site = unsafe { WalkSite::capture(drawing) };
    sample_route(lib, drawing, base, points, site.as_ref())
}

fn sample_route(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    base: PlanRef<'_>,
    points: &[V],
    site: Option<&WalkSite>,
) -> Vec<f64> {
    let levels = drawing.field(c"levels");
    let decks = drawing.field(c"decks");
    let tags = drawing.field(c"roomTags");
    let stair_rows = drawing.field(c"stairs");
    let boxes: Vec<_> = stair_rows
        .children()
        .map(|s| stair_profile(drawing, s).box_)
        .collect();
    let rooms: Vec<_> = levels
        .children()
        .map(|l| DetectedFaces::new(drawing, l.id()))
        .collect();
    let mut platforms = Vec::new();
    for (level, detected) in levels.children().zip(&rooms) {
        let graph = FaceView::detected(detected);
        // Drawn decks are checked in reverse order, followed by platform rooms.
        let drawn = (0..decks.count()).rev().map(|i| (-1, decks.at(i)));
        let found = graph
            .rooms()
            .iter()
            .enumerate()
            .map(|(i, r)| (i as i32, tags.resolve_child(r.tag)));
        for (j, owner) in drawn.chain(found) {
            if platforms.len() >= 1024 {
                break;
            }
            if !owner.is(c"levelId", level.id())
                || j >= 0 && room_platform_kind(lib, drawing, owner).is_none()
            {
                continue;
            }
            let deck = deck_shape(lib, drawing, owner, Some(graph), j, true);
            if !deck.outline.is_empty() {
                platforms.push(deck);
            }
        }
    }
    let grade = finished_grade(drawing);
    let mut feet = base.num(c"elevation");
    let mut heights: Vec<f64> = Vec::with_capacity(points.len());
    for (k, &q) in points.iter().enumerate() {
        let limit = feet + STEP_LIMIT;
        let treads = boxes.iter().enumerate().filter_map(|(i, b)| {
            let near = b.valid
                && !(q.x < b.lo.x - 0.01
                    || q.x > b.hi.x + 0.01
                    || q.y < b.lo.y - 0.01
                    || q.y > b.hi.y + 0.01);
            near.then(|| step_height(drawing, stair_rows.at(i as i32), q, feet))
        });
        let mut surface = highest(treads, feet - STEP_LIMIT, limit);
        if surface.is_none() {
            let floors = rooms.iter().enumerate().filter_map(|(i, faces)| {
                let room = faces.rooms().get(faces.room_at(q)?)?;
                let tag = tags.resolve_child(room.tag);
                if room_platform_kind(lib, drawing, tag).is_some() || tag.is(c"type", c"open-below")
                {
                    return None;
                }
                let level = levels.at(i as i32);
                Some(level.num(c"elevation") + room_base_offset(lib, drawing, level, tag))
            });
            let decks = platforms.iter().map(|deck| deck.height_at(q));
            surface = highest(floors.chain(decks), f64::NEG_INFINITY, limit);
        }
        if surface.is_none() {
            let reach = if k != 0 { limit } else { f64::INFINITY };
            surface = site
                .map(|site| site.height(q, reach))
                .filter(|h| h.is_finite());
        }
        if surface.is_none() && grade <= limit {
            surface = Some(grade);
        }
        feet = surface.unwrap_or(feet);
        heights.push(feet);
    }
    heights
}

/// Run a camera motion, keeping the route's heading up to date.
unsafe fn film(
    r: *mut Route,
    eye: *mut V3,
    target: *mut V3,
    motion: impl FnOnce(Course<'_>, &mut Heading) -> (V3, V3),
) {
    let mut heading = Heading {
        yaw: (*r).yaw,
        started: (*r).started,
    };
    let (from, to) = motion(Course::from_raw(r), &mut heading);
    (*r).yaw = heading.yaw;
    (*r).started = heading.started;
    eye.write(from);
    target.write(to);
}

#[no_mangle]
pub unsafe extern "C" fn route_pose(
    p: *mut Json,
    walk: *mut Json,
    r: *mut Route,
    time: f64,
    dt: f64,
    position: *mut V3,
    target: *mut V3,
) {
    let shot = Shot::read(PlanRef::from_raw(p), PlanRef::from_raw(walk));
    film(r, position, target, |course, heading| {
        course.pose(&shot, heading, time, dt)
    });
}

#[no_mangle]
pub unsafe extern "C" fn route_seek(
    p: *mut Json,
    walk: *mut Json,
    r: *mut Route,
    time: f64,
    fps: i32,
    eye: *mut V3,
    target: *mut V3,
) {
    let shot = Shot::read(PlanRef::from_raw(p), PlanRef::from_raw(walk));
    film(r, eye, target, |course, heading| {
        course.seek(&shot, heading, time, fps)
    });
}

pub(crate) fn key_tolerance() -> f64 {
    return 12.0f64 / fmax(0.01f64, tool_zoom());
}

#[no_mangle]
pub unsafe extern "C" fn walk_key_preview(r: *mut Route, hit: *mut V) -> bool {
    if app().variant.get() != WALK_KEY_ADD {
        return false;
    }
    let Some(nearest) = Course::from_raw(r).nearest(app().mouse.get()) else {
        return false;
    };
    hit.write(nearest.point);
    nearest.gap <= key_tolerance()
}

/// A computed route is independent of any root or row address. Control
/// indices refer to the original points before close duplicates were
/// skipped. Only the C adapter ever fills a native key's point field.
pub(crate) struct WalkTrack {
    points: Vec<V>,
    along: Vec<f64>,
    keys: Vec<Key>,
    controls: Vec<i32>,
    length: f64,
    duration: f64,
    closed: bool,
}

impl WalkTrack {
    pub(crate) fn build(walk: PlanRef<'_>) -> Option<Self> {
        let mut trace = Trace::default();
        trace.build(walk).then(|| Self::from_trace(trace))
    }
    fn from_trace(trace: Trace<'_>) -> Self {
        Self {
            points: trace.points,
            along: trace.along,
            keys: trace.keys,
            controls: trace.controls.iter().map(|c| c.index).collect(),
            length: trace.length,
            duration: trace.duration,
            closed: trace.closed,
        }
    }
    fn course(&self) -> Course<'_> {
        Course {
            points: &self.points,
            along: &self.along,
            feet: &[],
            keys: &self.keys,
            length: self.length,
            duration: self.duration,
            closed: self.closed,
        }
    }
    pub(crate) fn points(&self) -> &[V] {
        &self.points
    }
    pub(crate) fn length(&self) -> f64 {
        self.length
    }
    pub(crate) fn duration(&self) -> f64 {
        self.duration
    }
    pub(crate) fn closed(&self) -> bool {
        self.closed
    }
    pub(crate) fn position(&self, d: f64) -> (V, V) {
        self.course().position(d)
    }
    pub(crate) fn hover(&self, pos: V, tolerance: f64) -> Option<V> {
        self.course()
            .nearest(pos)
            .filter(|hit| hit.gap <= tolerance)
            .map(|hit| hit.point)
    }
    pub(crate) fn control_count(&self) -> usize {
        self.controls.len()
    }
    pub(crate) fn control(&self, index: i32) -> Option<i32> {
        self.controls.get(usize::try_from(index).ok()?).copied()
    }
    pub(crate) fn key(&self, index: i32) -> Option<Key> {
        self.keys.get(usize::try_from(index).ok()?).copied()
    }
    pub(crate) fn ticks(&self) -> i32 {
        fmax(1000., ceil(self.duration * 100.)) as i32
    }
    pub(crate) fn tick_at(&self, time: f64) -> i32 {
        round(time * f64::from(self.ticks()) / self.duration) as i32
    }
    pub(crate) fn markers<'a>(
        &'a self,
        walk: PlanRef<'a>,
    ) -> impl Iterator<Item = (i32, f64, bool)> + 'a {
        let points = walk.field(c"points");
        self.controls
            .iter()
            .zip(&self.keys)
            .enumerate()
            .map(move |(i, (&point, key))| {
                (
                    i as i32,
                    key.arrival,
                    points.at(point).field(c"key").count() != 0,
                )
            })
    }
    pub(crate) fn nearest_key(&self, time: f64) -> i32 {
        let index = self.course().nearest_stop(time);
        if index < self.controls.len() {
            index as i32
        } else {
            0
        }
    }
    pub(crate) fn adjacent(&self, walk: PlanRef<'_>, time: f64, previous: bool) -> f64 {
        let points = walk.field(c"points");
        self.course().adjacent_key(time, previous, |i, _| {
            self.controls
                .get(i)
                .is_some_and(|&p| points.at(p).field(c"key").count() != 0)
        })
    }

    fn place_key(
        &self,
        mut points: PlanEdit<'_>,
        pos: V,
        erase: bool,
        values: Option<json::Owned>,
        tolerance: f64,
    ) -> Option<i32> {
        let course = self.course();
        let hit = course.nearest(pos).filter(|hit| !(hit.gap > tolerance))?;
        let mut best = if erase { tolerance } else { 6.00001 };
        let mut found = None;
        for (&index, key) in self.controls.iter().zip(&self.keys) {
            let point = points.view().at(index);
            let gap = if erase {
                dist(point.xy(), pos)
            } else {
                (key.distance - hit.along).abs()
            };
            if gap <= best && (!erase || point.has(c"key")) {
                best = gap;
                found = Some(index);
            }
        }
        let index = if let Some(index) = found {
            index
        } else {
            if erase || points.view().count() >= 4096 {
                return None;
            }
            let index = self
                .keys
                .iter()
                .position(|key| !(key.distance < hit.along))
                .and_then(|i| self.controls.get(i).copied())
                .unwrap_or(points.view().count());
            let round = |x: f64| (x * 1000. + 0.5).floor() / 1000.;
            if !points.insert_owned(
                index,
                owned_point(v(round(hit.point.x), round(hit.point.y))),
            ) {
                return None;
            }
            index
        };
        let mut point = points.at(index);
        if point.view().is_null() {
            return None;
        }
        if erase {
            point.unset(c"key");
        } else {
            if point.view().field(c"key").kind() != OBJECT {
                point.replace_object(c"key");
            }
            let mut key = point.field(c"key");
            course.fill_frame(&mut key, hit.along);
            if let Some(values) = values {
                key.merge(values);
            }
        }
        Some(index)
    }
}

fn edit_walk_key(
    mut walk: PlanEdit<'_>,
    pos: V,
    erase: bool,
    values: Option<json::Owned>,
    tolerance: f64,
) -> Option<i32> {
    let route = WalkTrack::build(walk.view())?;
    route.place_key(walk.field(c"points"), pos, erase, values, tolerance)
}

/// # Safety
/// The editor must lend a writable path. Supplied key values are copied
/// first, since they may be owned by a point that moves or is edited.
#[no_mangle]
pub unsafe extern "C" fn walk_key_at(
    walk: *mut Json,
    pos: V,
    erase: bool,
    values: *mut Json,
    tolerance: f64,
) -> i32 {
    let values = if erase {
        None
    } else {
        unsafe { PlanRef::from_raw(values) }.duplicate()
    };
    edit_walk_key(
        unsafe { PlanEdit::from_raw(walk) },
        pos,
        erase,
        values,
        tolerance,
    )
    .unwrap_or(-1)
}

// A running path retains only numeric samples and camera settings. The
// control points in the drawing can disappear while a timer is pending.
pub(crate) struct Playback {
    track: WalkTrack,
    feet: Vec<f64>,
    shot: Shot,
    heading: Heading,
    elapsed: f64,
    speed: f64,
    now: u64,
    repeating: bool,
}

impl Playback {
    /// # Safety
    /// Supply a live plan and walkthrough for the synchronous height query.
    /// No references or pointers into either tree survive the return.
    pub(crate) unsafe fn prepare(
        plan: PlanRef<'_>,
        path: PlanRef<'_>,
        speed: f64,
        repeating: bool,
    ) -> Option<Self> {
        let track = WalkTrack::build(path)?;
        let shot = Shot::read(plan, path);
        let feet = unsafe { walk_heights(plan, path, track.points()) };
        Some(Self {
            track,
            feet,
            shot,
            heading: Heading::default(),
            elapsed: 0.,
            speed: clamp(speed, 0.1, 16.),
            now: 0,
            repeating,
        })
    }

    pub(crate) fn track(&self) -> &WalkTrack {
        &self.track
    }
    pub(crate) fn duration(&self) -> f64 {
        self.track.duration()
    }
    pub(crate) fn closed(&self) -> bool {
        self.track.closed()
    }

    pub(crate) fn frame(&self, drawing: PlanRef<'_>, walk: PlanRef<'_>, time: f64) -> json::Owned {
        let course = Course {
            feet: &self.feet,
            ..self.track.course()
        };
        let (eye, target) = course.seek(&self.shot, &mut Heading::default(), time, 30);
        let level = drawing.field(c"levels").find_id(walk.text(c"levelId"));
        walk_frame(walk, level, eye, target)
    }

    fn advance(&mut self, now: u64) -> (V3, V3, bool) {
        let dt = now.saturating_sub(self.now) as f64 * 0.001;
        self.now = now;
        self.elapsed += dt * self.speed;
        let end = self.elapsed >= self.track.duration;
        if end && self.repeating {
            self.elapsed %= self.track.duration;
        }
        let (eye, target) = self.at_time(self.elapsed, dt);
        (eye, target, end && !self.repeating)
    }

    pub(crate) fn at_time(&mut self, time: f64, dt: f64) -> (V3, V3) {
        let course = Course {
            feet: &self.feet,
            ..self.track.course()
        };
        course.pose(&self.shot, &mut self.heading, time, dt)
    }
}

struct RunningWalk {
    play: Playback,
    _timer: Option<NavigationTimer>,
    lens: *mut Json,
    document: DrawingMark,
    view: ViewMark,
}

thread_local! {
    static PLAYBACK:std::cell::RefCell<Option<RunningWalk>>=const { std::cell::RefCell::new(None) };
    static STARTING:std::cell::Cell<bool>=const { std::cell::Cell::new(false) };
}

#[no_mangle]
pub extern "C" fn walk_playing() -> bool {
    PLAYBACK.with_borrow(Option::is_some)
}

/// # Safety
/// The editor owns the current camera and may dispatch UI updates.
#[no_mangle]
pub unsafe extern "C" fn walk_stop() {
    let Some(running) = PLAYBACK.take() else {
        return;
    };
    let lens = running.lens;
    std::mem::drop(running);
    if !app().printing.get() && lens == app().lens.get() && !lens.is_null() {
        unsafe { PlanEdit::from_raw(lens) }.unset(c"playback");
    }
    unsafe {
        update_ui();
    }
}

/// # Safety
/// Called by the editor's timer, with the desktop ready to redraw.
#[no_mangle]
pub unsafe extern "C" fn walk_tick(now: u64) {
    let next = PLAYBACK.with_borrow_mut(|slot| {
        let current = slot.as_mut()?;
        Some(
            (current.document.same_drawing()
                && current.view.current()
                && current.lens == app().lens.get())
            .then(|| current.play.advance(now)),
        )
    });
    let Some(frame) = next else { return };
    let Some((eye, target, end)) = frame else {
        unsafe {
            walk_stop();
        }
        return;
    };
    let delta = v(eye.x - target.x, eye.z - target.z);
    app().target.set(v(eye.x, eye.z));
    app().eye.set(eye.y);
    app().yaw.set(atan2(delta.x, delta.y));
    app()
        .pitch
        .set(clamp(atan2(eye.y - target.y, length(delta)), -1.57, 1.57));
    app()
        .focus_length
        .set(fmax(1., hypot(length(delta), eye.y - target.y)));
    if end {
        unsafe {
            walk_stop();
        }
    }
    unsafe {
        redraw();
    }
}

/// # Safety
/// Supply a live walkthrough on the editor thread. All data used by the timer
/// is copied before any editor command or window callback is dispatched.
#[no_mangle]
pub unsafe extern "C" fn walk_play(walk: *mut Json, repeating: bool, speed: f64) -> bool {
    let Some(mut document) = DrawingMark::capture() else {
        return false;
    };
    if STARTING.get() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let path = unsafe { PlanRef::from_raw(walk) };
    let Some(mut play) = (unsafe { Playback::prepare(drawing, path, speed, repeating) }) else {
        return false;
    };
    let name = path.text(c"name").to_owned();
    let level = drawing.field(c"levels").id_index(path.text(c"levelId"));
    let fov = clamp(
        path.number(
            c"fov",
            drawing
                .settings()
                .field(c"cameraDefaults")
                .number(c"fov", 55.),
        ),
        10.,
        120.,
    );
    scoped_value(&STARTING, true, || {
        unsafe {
            walk_stop();
        }
        if !document.current() {
            return false;
        }
        unsafe {
            set_tool(SELECT_TOOL);
        }
        if !document.current() {
            return false;
        }
        if let Some(index) = level.filter(|&i| i != app().level.get()) {
            document = document.on_floor(index);
            unsafe {
                change_floor(index);
            }
            if !document.current() {
                return false;
            }
        }
        unsafe {
            show_view(WALK_VIEW);
        }
        if !document.current() || app().view.get() != WALK_VIEW {
            return false;
        }
        let view = ViewMark::capture();
        unsafe {
            frame_view();
        }
        if !document.current() || !view.current() {
            return false;
        }
        app().fov.set(fov);
        let lens = app().lens.get();
        {
            let mut camera = unsafe { PlanEdit::from_raw(lens) };
            camera.set_text(c"name", &name);
            camera.set_flag(c"playback", true);
        }
        let now = unsafe { GetTickCount64() };
        play.now = now;
        let timer = if app().main.get().is_null() {
            None
        } else {
            let Some(timer) = NavigationTimer::start(3) else {
                unsafe { PlanEdit::from_raw(lens) }.unset(c"playback");
                unsafe {
                    update_ui();
                }
                return false;
            };
            Some(timer)
        };
        PLAYBACK.set(Some(RunningWalk {
            play,
            _timer: timer,
            lens,
            document,
            view,
        }));
        unsafe {
            walk_tick(now);
        }
        if !walk_playing() {
            return false;
        }
        unsafe {
            update_ui();
        }
        walk_playing()
    })
}

/// A frame can be changed without keeping the point or the route alive
/// while Windows runs a nested dialog.
struct FrameEdit {
    point: i32,
    key: json::Owned,
    fixed: bool,
    last: bool,
    sample: Key,
    title: Vec<u16>,
}

impl FrameEdit {
    fn from_track(walk: PlanRef<'_>, track: &WalkTrack, index: i32) -> Option<Self> {
        Self::new(
            walk,
            track.control(index)?,
            index,
            track.key(index)?,
            track.keys.len(),
        )
    }
    fn new(
        walk: PlanRef<'_>,
        point: i32,
        index: i32,
        mut sample: Key,
        count: usize,
    ) -> Option<Self> {
        let target = walk.field(c"points").at(point);
        if target.is_null() {
            return None;
        }
        // The closing sample has no editable point and does count for
        // the speed field on the preceding leg.
        let slot = usize::try_from(index).ok()?;
        if slot >= count {
            return None;
        }
        let old = target.field(c"key");
        let key = if old.kind() == OBJECT {
            old.duplicate()?
        } else {
            json::Owned::empty_object()
        };
        sample.point = null_mut();
        let title = format!(
            "Key Frame at Point {} ({:.1} seconds)\0",
            slot + 1,
            sample.arrival
        )
        .encode_utf16()
        .collect();
        Some(Self {
            point,
            key,
            fixed: walk.has(c"focus"),
            last: slot + 1 == count,
            sample,
            title,
        })
    }
    fn fields(&self) -> InspectorFields {
        let k = self.sample;
        let mut fields = InspectorFields::default();
        fields
            .add(
                wide_str!("Frame"),
                c"eyeHeight",
                wide_str!("Eye height"),
                DISTANCE,
            )
            .range(k.value[EYE as usize], -12000., 12000.);
        if !self.fixed {
            fields
                .add(
                    wide_str!("Frame"),
                    c"angle",
                    wide_str!("Turn (degrees)"),
                    ANGLE_VALUE,
                )
                .range(remainder(k.value[HEADING as usize], 360.), -3600., 3600.);
            fields
                .add(
                    wide_str!("Frame"),
                    c"pitch",
                    wide_str!("Tilt (degrees)"),
                    ANGLE_VALUE,
                )
                .range(k.value[PITCH as usize], -80., 80.);
        }
        if !self.last {
            fields
                .add(
                    wide_str!("Frame"),
                    c"speed",
                    wide_str!("Speed after (in/s, 0 to inherit)"),
                    REAL_VALUE,
                )
                .range(k.speed, 0., 100000.);
        }
        fields
            .add(
                wide_str!("Frame"),
                c"pause",
                wide_str!("Pause (seconds)"),
                REAL_VALUE,
            )
            .range(0., 0., 600.);
        if self.key.view().count() != 0 {
            fields.add(
                wide_str!("Frame"),
                c"_clear",
                wide_str!("Clear key frame"),
                CHECK_BOX,
            );
        }
        fields
    }
    /// The owner is null or the live parent of this synchronous form.
    unsafe fn show(&mut self, owner: *mut c_void) -> bool {
        unsafe {
            self.fields().edit_using(
                &self.title,
                &mut self.key,
                Inspector {
                    owner,
                    ..Default::default()
                },
            )
        }
    }
    fn apply(mut self, mut walk: PlanEdit<'_>) -> bool {
        let mut target = walk.reborrow().into_field(c"points").into_at(self.point);
        if target.view().is_null() {
            return false;
        }
        for name in [c"pause", c"speed"] {
            if self.key.view().num(name) <= 0. {
                self.key.edit().unset(name);
            }
        }
        if self.key.view().flag(c"_clear") || self.key.view().count() == 0 {
            target.unset(c"key");
        } else {
            self.key.edit().unset(c"_clear");
            target.replace(c"key", self.key);
        }
        true
    }
}

/// # Safety
/// Use on the editor thread with a live owner or null. The walk must
/// be private to the caller for the duration of the modal edit.
pub(crate) unsafe fn edit_walk_frame(
    owner: *mut c_void,
    walk: &mut json::Owned,
    track: &WalkTrack,
    index: i32,
) -> bool {
    let Some(mut edit) = FrameEdit::from_track(walk.view(), track, index) else {
        return false;
    };
    (unsafe { edit.show(owner) }) && edit.apply(walk.edit())
}

#[no_mangle]
pub unsafe extern "C" fn nearest_walk_key(r: *mut Route, time: f64) -> i32 {
    let course = unsafe { Course::from_raw(r) };
    let index = course.nearest_stop(time);
    if course.keys.get(index).is_none_or(|k| k.point.is_null()) {
        0
    } else {
        index as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn adjacent_walk_key(r: *mut Route, time: f64, previous: bool) -> f64 {
    Course::from_raw(r).adjacent_key(time, previous, |_, key| {
        // SAFETY: a route is used only while the path it was traced from lives.
        unsafe { PlanRef::from_raw(key.point) }
            .field(c"key")
            .count()
            != 0
    })
}

/// Capture identity before dispatch. Never use a saved point address to
/// write a result after a dialog has pumped messages.
struct WalkTarget {
    document: Option<DrawingMark>,
    view: ViewMark,
    row: Option<DrawingRow>,
    identity: *mut Json,
    stamp: u64,
}
impl WalkTarget {
    fn capture(drawing: PlanRef<'_>, walk: PlanRef<'_>) -> Self {
        let identity = walk.as_ptr().cast_mut();
        Self {
            document: DrawingMark::capture(),
            view: ViewMark::capture(),
            row: DrawingRow::capture(drawing, c"walkPaths", identity),
            identity,
            stamp: walk.stamp(0),
        }
    }
    /// # Safety
    /// For detached inputs the ABI caller keeps the tree live and writable
    /// across callbacks. Drawing rows are reacquired from the active plan.
    unsafe fn commit(self, apply: impl FnOnce(PlanEdit<'_>) -> bool) -> bool {
        if !self.view.current() || self.document != DrawingMark::capture() {
            return false;
        }
        if let Some(row) = self.row {
            let Some(index) = row.locate(unsafe { PlanRef::from_raw(plan()) }) else {
                return false;
            };
            apply(
                unsafe { PlanEdit::from_raw(plan()) }
                    .into_field(c"walkPaths")
                    .into_at(index),
            )
        } else {
            let target = unsafe { PlanEdit::from_raw(self.identity) };
            target.view().stamp(0) == self.stamp && apply(target)
        }
    }
}

/// # Safety
/// The editor lends a path and the route arrays for the initial read.
/// Detached paths must stay live and writable until return. The optional
/// owner is the parent of the modal editor.
#[no_mangle]
pub unsafe extern "C" fn walk_frame_editor(
    owner: *mut c_void,
    walk: *mut Json,
    route: *mut Route,
    index: i32,
) -> bool {
    if !editor_available() || walk.is_null() {
        return false;
    }
    let walk = unsafe { PlanRef::from_raw(walk) };
    let course = unsafe { Course::from_raw(route) };
    let Some(&sample) = course.keys.get(index as usize) else {
        return false;
    };
    let Some(point) = walk.field(c"points").child_index(sample.point) else {
        return false;
    };
    let Some(mut edit) = FrameEdit::new(walk, point, index, sample, course.keys.len()) else {
        return false;
    };
    let target = WalkTarget::capture(unsafe { PlanRef::from_raw(plan()) }, walk);
    unsafe { edit.show(owner) && target.commit(|walk| edit.apply(walk)) }
}

fn frame_choices(track: &WalkTrack, walk: PlanRef<'_>, near: V) -> (json::Owned, i32) {
    let mut list = json::Owned::empty_array();
    let mut best = f64::INFINITY;
    let mut selected = 0;
    let points = walk.field(c"points");
    for (index, (&point, k)) in track.controls.iter().zip(&track.keys).enumerate() {
        let target = points.at(point);
        let marker = if target.field(c"key").count() != 0 {
            "    Key frame"
        } else {
            ""
        };
        let label = CString::new(format!("{}    {:.2} s{}", index + 1, k.arrival, marker)).unwrap();
        let id = CString::new(index.to_string()).unwrap();
        let mut list = list.edit();
        let mut row = list.append_object();
        row.set_text(c"label", &label);
        row.set_text(c"id", &id);
        let d = dist(target.xy(), near);
        if d < best {
            best = d;
            selected = index as i32;
        }
    }
    (list, selected)
}

/// # Safety
/// Owner is null or a live parent window on the editor thread. The
/// caller owns a private copy, including during the nested frame editor.
pub(crate) unsafe fn edit_walk_path(
    owner: *mut c_void,
    draft: &mut json::Owned,
    picked: Option<i32>,
) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let fov = drawing
        .settings()
        .field(c"cameraDefaults")
        .number(c"fov", 55.);
    let has_focus = draft.view().has(c"focus");
    let mut selected = 0;
    let mut fields = InspectorFields::default();
    fields.add(wide_str!("Path"), c"name", wide_str!("Name"), LABEL);
    fields
        .add(
            wide_str!("Path"),
            c"eyeHeight",
            wide_str!("Eye height"),
            DISTANCE,
        )
        .range(60., -12000., 12000.);
    fields
        .add(
            wide_str!("Path"),
            c"speed",
            wide_str!("Inches per second"),
            REAL_VALUE,
        )
        .range(36., 1., 100000.);
    fields
        .add(
            wide_str!("Path"),
            c"fov",
            wide_str!("Field of view (degrees)"),
            REAL_VALUE,
        )
        .range(fov, 10., 120.);
    fields
        .add(
            wide_str!("Path"),
            c"pitch",
            wide_str!("Tilt (degrees)"),
            ANGLE_VALUE,
        )
        .range(0., -80., 80.);
    fields.add(
        wide_str!("Path"),
        c"closed",
        wide_str!("Close path"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Focus"),
            c"_look",
            wide_str!("Look at fixed point"),
            CHECK_BOX,
        )
        .initial(f64::from(has_focus));
    fields
        .add(
            wide_str!("Focus"),
            c"focus.x",
            wide_str!("Focus X"),
            DISTANCE,
        )
        .range(0., -10000000., 10000000.);
    fields
        .add(
            wide_str!("Focus"),
            c"focus.y",
            wide_str!("Focus Y"),
            DISTANCE,
        )
        .range(0., -10000000., 10000000.);
    fields
        .add(
            wide_str!("Focus"),
            c"focusHeight",
            wide_str!("Focus height"),
            DISTANCE,
        )
        .range(draft.view().number(c"eyeHeight", 60.), -12000., 12000.);
    let frames = if let Some(track) = (!visiting_specs())
        .then(|| WalkTrack::build(draft.view()))
        .flatten()
    {
        let near = picked
            .map(|i| draft.view().field(c"points").at(i))
            .filter(|p| !p.is_null())
            .map(|p| p.xy())
            .unwrap_or_else(|| app().mouse.get());
        let (list, index) = frame_choices(&track, draft.view(), near);
        selected = index;
        let info = CString::new(format!(
            "{}    {:.1} s",
            plan_length_text(drawing, track.length()),
            track.duration()
        ))
        .unwrap();
        fields
            .add(
                wide_str!("Key Frames"),
                c"_duration",
                wide_str!("Length and time"),
                READ_FIELD,
            )
            .options(&info);
        fields
            .add(
                wide_str!("Key Frames"),
                c"_frame",
                wide_str!("Point and time"),
                CHOICE,
            )
            .initial(selected as f64)
            .items(list);
        fields.add(
            wide_str!("Key Frames"),
            c"_edit",
            wide_str!("Edit this frame after OK"),
            CHECK_BOX,
        );
        true
    } else {
        false
    };
    if !unsafe {
        fields.edit_using(
            wide_str!("Walkthrough Path"),
            draft,
            Inspector {
                owner,
                ..Default::default()
            },
        )
    } {
        return false;
    }
    let focus = draft.view().option(c"_look", has_focus);
    let edit = frames && draft.view().flag(c"_edit");
    if frames && draft.view().has(c"_frame") {
        selected = draft
            .view()
            .text(c"_frame")
            .to_str()
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(-1);
    }
    {
        let mut path = draft.edit();
        for name in [c"_look", c"_edit", c"_frame"] {
            path.unset(name);
        }
        if !focus {
            path.unset(c"focus");
            path.unset(c"focusHeight");
        } else if !path.view().has(c"focus") {
            path.set_point(c"focus", v(0., 0.));
        }
        path.default_number(c"fov", fov);
    }
    let Some(track) =
        WalkTrack::build(draft.view()).filter(|_| !draft.view().text(c"name").is_empty())
    else {
        if !visiting_specs() {
            unsafe {
                notice(wide_ptr!("Check the name and path length."));
            }
        }
        return false;
    };
    !edit || unsafe { edit_walk_frame(owner, draft, &track, selected) }
}

pub(crate) fn apply_walk_path(mut path: PlanEdit<'_>, draft: json::Owned) {
    let focus = draft.view().has(c"focus");
    path.merge(draft);
    if !focus {
        path.unset(c"focus");
        path.unset(c"focusHeight");
    }
}

/// # Safety
/// Use on the editor thread with a live parent or null. The path must
/// be writable and, if independent of the drawing, live until return.
#[no_mangle]
pub unsafe extern "C" fn path_spec(owner: *mut c_void, o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let walk = unsafe { PlanRef::from_raw(o) };
    let Some(mut draft) = walk.duplicate() else {
        return false;
    };
    let target = WalkTarget::capture(unsafe { PlanRef::from_raw(plan()) }, walk);
    let picked = (app().sel.get() == o).then(|| app().picked_frame.get());
    unsafe {
        edit_walk_path(owner, &mut draft, picked)
            && target.commit(|path| {
                apply_walk_path(path, draft);
                true
            })
    }
}

/// # Safety
/// The editor supplies a readable selection and a live inspector owner.
#[no_mangle]
pub unsafe extern "C" fn walk_specification(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let walk = drawing.field(c"walkPaths").resolve_child(o);
    if !walk.has(c"points") || !walk.has(c"speed") {
        return false;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if !group_locked(library, drawing, c"walkPaths", walk)
        && unsafe { path_spec(app().main.get(), o) }
    {
        unsafe {
            changed(true);
        }
    }
    true
}

/// # Safety
/// Called with the live editor drawing and tool on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn walk_key_click(q: V) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    if !matches!(editor.variant.get(), WALK_KEY_ADD | WALK_KEY_DELETE) {
        return false;
    }
    let remove = editor.variant.get() == WALK_KEY_DELETE;
    let mark = DrawingMark::capture();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let paths = drawing.field(c"walkPaths");
    let key = unsafe { PlanRef::from_raw(editor.tool_options.get()) }.id();
    let index = paths.id_index(key).and_then(|i| {
        let walk = paths.at(i);
        if walk.as_ptr() != editor.sel.get()
            || editor.selection_len() != 1
            || group_locked(
                unsafe { PlanRef::from_raw(scene_library().data) },
                drawing,
                c"walkPaths",
                walk,
            )
        {
            return None;
        }
        let target = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"walkPaths")
            .into_at(i);
        edit_walk_key(target, q, remove, None, key_tolerance())
    });
    if let Some(index) = index {
        editor.picked_frame.set(index);
        unsafe {
            changed(true);
        }
    }
    if mark.is_some_and(DrawingMark::same_drawing) {
        unsafe {
            set_tool(SELECT_TOOL);
        }
    }
    index.is_some() || remove
}

fn path_choices(paths: PlanRef<'_>) -> Vec<ListChoice> {
    paths
        .children()
        .enumerate()
        .map(|(index, path)| {
            let seconds = WalkTrack::build(path).map_or(0., |track| track.duration());
            let hint = CString::new(format!(
                "{} points, {:.1} seconds",
                path.field(c"points").count(),
                seconds
            ))
            .unwrap();
            ListChoice::new(path.text(c"name"), &hint, index as i32, true)
        })
        .collect()
}

/// # Safety
/// Called on the editor thread. Take no path references across the
/// chooser, tool activation or floor and view switches.
unsafe fn key_command(cmd: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let paths = drawing.field(c"walkPaths");
    if paths.count() == 0 {
        unsafe {
            notice(wide_ptr!("Draw a walkthrough path first."));
        }
        return;
    }
    let index = if let Some(i) = paths
        .child_index(editor.sel.get())
        .or_else(|| paths.child_index(unsafe { walk_panel_path() }))
    {
        i
    } else {
        let view = ViewMark::capture();
        let original = (paths.as_ptr(), paths.stamp(0));
        let prompt = ChoicePrompt::new(
            wide_str!("Walkthrough Paths"),
            path_choices(paths),
            0,
            wide_str!("Choose"),
        );
        let answer = unsafe { prompt.show(null_mut()) };
        if answer < 0 || !view.current() || !mark.current() {
            return;
        }
        let current = unsafe { PlanRef::from_raw(plan()) }.field(c"walkPaths");
        if original != (current.as_ptr(), current.stamp(0)) {
            return;
        }
        answer
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let walk = drawing.field(c"walkPaths").at(index);
    let Some(mut target) = DrawingRow::capture(drawing, c"walkPaths", walk.as_ptr().cast_mut())
    else {
        return;
    };
    if group_locked(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        c"walkPaths",
        walk,
    ) {
        return;
    }
    if cmd == editor.variant.get()
        && unsafe { PlanRef::from_raw(editor.tool_options.get()) }.is(c"id", walk.id())
    {
        unsafe {
            set_tool(SELECT_TOOL);
        }
        return;
    }
    let picked = editor.picked_frame.get();
    if cmd == WALK_KEY_DELETE
        && walk.as_ptr() == editor.sel.get()
        && editor.selection_len() == 1
        && picked >= 0
    {
        if walk.field(c"points").at(picked).has(c"key") {
            unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"walkPaths")
                .into_at(index)
                .into_field(c"points")
                .into_at(picked)
                .unset(c"key");
            unsafe {
                changed(true);
            }
            if mark.same_drawing() {
                unsafe {
                    set_tool(SELECT_TOOL);
                }
            }
        }
        return;
    }
    let mut data = json::Owned::empty_object();
    data.edit().set_text(c"id", walk.id());
    if let Some(floor) = drawing
        .field(c"levels")
        .id_index(walk.text(c"levelId"))
        .filter(|&i| i != editor.level.get())
    {
        target = target.on_floor(floor);
        unsafe {
            change_floor(floor);
        }
        if target
            .locate(unsafe { PlanRef::from_raw(plan()) })
            .is_none()
        {
            return;
        }
    }
    unsafe {
        show_view(PLAN_VIEW);
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = target.locate(drawing) else {
        return;
    };
    if editor.view.get() == PLAN_VIEW {
        let path = drawing.field(c"walkPaths").at(index);
        unsafe {
            select_one(path.as_ptr().cast_mut());
            start_variant(SELECT_TOOL, cmd, data.into_raw());
        }
    }
}

/// # Safety
/// Dispatch an editor command with the desktop and drawing attached.
#[no_mangle]
pub unsafe extern "C" fn walk_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    match cmd {
        WALK_RECORD..=WALK_FRAME => return unsafe { record_command(cmd) },
        WALK_STOP => unsafe { walk_stop() },
        WALK_PREVIEW => {
            let paths = unsafe { PlanRef::from_raw(plan()) }.field(c"walkPaths");
            let selected = paths.resolve_child(app().sel.get());
            if !selected.is_null() && selected.as_ptr() == unsafe { walk_panel_path() } {
                unsafe {
                    panel_close(P_WALK);
                }
            } else {
                let walk = if selected.is_null() {
                    paths.at(0)
                } else {
                    selected
                };
                let folder = if walk.is_null() {
                    CString::default()
                } else {
                    bounded_label(&[c"doc/walks/", walk.id()], 1023)
                };
                unsafe {
                    panel_reveal(P_WALK, folder.as_ptr().cast_mut());
                }
            }
        }
        WALK_KEY_ADD | WALK_KEY_DELETE => unsafe { key_command(cmd) },
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Doc(*mut Json);

    impl Doc {
        fn new(source: &str) -> Self {
            // SAFETY: the reader copies the text and returns an owned tree.
            let tree = unsafe { parse(source.as_ptr().cast_mut().cast(), source.len()) };
            assert!(!tree.is_null(), "invalid test plan: {source}");
            Self(tree)
        }

        fn view(&self) -> PlanRef<'_> {
            // SAFETY: edits happen only while no view is in use.
            unsafe { PlanRef::from_raw(self.0) }
        }
    }

    impl Drop for Doc {
        fn drop(&mut self) {
            // SAFETY: this is the only owner.
            unsafe { crate::drop(self.0) }
        }
    }

    impl Trace<'_> {
        fn course(&self) -> Course<'_> {
            Course {
                points: &self.points,
                along: &self.along,
                feet: &[],
                keys: &self.keys,
                length: self.length,
                duration: self.duration,
                closed: self.closed,
            }
        }
    }

    fn traced(doc: &Doc) -> Trace<'_> {
        let mut trace = Trace::default();
        assert!(trace.build(doc.view()));
        trace
    }

    #[track_caller]
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }

    const SQUARE: &str = r#"{"closed":true,"speed":40,"points":[
        {"x":0,"y":0},{"x":120,"y":0},{"x":120,"y":120},{"x":0,"y":120},{"x":0.1,"y":0}]}"#;

    #[test]
    fn keys_time_pauses_and_speed_changes() {
        let doc = Doc::new(
            r#"{"speed":30,"eyeHeight":60,"points":[{"x":0,"y":0},
            {"x":60,"y":0,"key":{"pause":2,"speed":60}},{"x":90,"y":0},
            {"x":120,"y":0,"key":{"eyeHeight":80}}]}"#,
        );
        let trace = traced(&doc);
        let course = trace.course();
        close(trace.length, 120.0);
        close(trace.duration, 5.0);
        close(trace.keys[1].arrival, 2.0);
        close(trace.keys[1].departure, 4.0);
        close(trace.keys[2].value[EYE as usize], 75.0);
        let stops = [
            (1.0, 30.0),
            (2.0, 60.0),
            (3.5, 60.0),
            (4.5, 90.0),
            (9.0, 120.0),
        ];
        for (time, along) in stops {
            close(course.sample(time).distance, along);
        }
    }

    #[test]
    fn turns_take_the_short_way() {
        close(short_turn(350.0), -10.0);
        close(short_turn(-190.0), 170.0);
        close(short_turn(740.0), 20.0);
        let doc = Doc::new(
            r#"{"points":[{"x":0,"y":0,"key":{"angle":350}},{"x":50,"y":0},
            {"x":100,"y":0,"key":{"angle":10}}]}"#,
        );
        for (key, angle) in traced(&doc).keys.iter().zip([-10.0, 0.0, 10.0]) {
            close(key.value[HEADING as usize], angle);
        }
    }

    #[test]
    fn closed_paths_wrap_without_a_gap() {
        let doc = Doc::new(SQUARE);
        let trace = traced(&doc);
        let course = trace.course();
        // The repeated last point is dropped and the first one closes the path.
        assert!(trace.closed);
        assert_eq!((trace.controls.len(), trace.keys.len()), (4, 5));
        assert_eq!(trace.keys[4].value, trace.keys[0].value);
        close(
            dist(trace.points[0], trace.points[trace.points.len() - 1]),
            0.0,
        );
        assert!(trace.along.windows(2).all(|pair| pair[0] < pair[1]));
        for d in [0.0, 10.0, 200.0] {
            let (here, _) = course.position(d);
            let (again, _) = course.position(d + trace.length);
            close(dist(here, again), 0.0);
        }
    }

    #[test]
    fn unusable_paths_are_rejected() {
        for source in [
            r#"{}"#,
            r#"{"points":[{"x":0,"y":0}]}"#,
            r#"{"points":[{"x":0,"y":0},{"x":0.2,"y":0}]}"#,
            r#"{"points":[{"x":0,"y":0},{"x":0.8,"y":0}]}"#,
            r#"{"points":[{"x":0,"y":0},{"x":20000000,"y":0}]}"#,
            r#"{"points":[{"x":0,"y":0},{"x":1000000,"y":0}]}"#,
            r#"{"speed":0,"points":[{"x":0,"y":0},{"x":100,"y":0}]}"#,
        ] {
            let doc = Doc::new(source);
            assert!(!Trace::default().build(doc.view()), "{source}");
            let mut n = -1;
            let mut points = null_mut();
            // SAFETY: the caller owns the returned array.
            unsafe {
                assert_eq!(walk_curve(doc.0, &raw mut points, &raw mut n), 0.0);
                free(points.cast());
            }
            assert_eq!(n, 0);
        }
    }

    #[test]
    fn seeking_matches_playing_up_to_the_frame() {
        let doc = Doc::new(SQUARE);
        let trace = traced(&doc);
        let course = trace.course();
        let shot = Shot {
            elevation: 108.0,
            focus: None,
        };
        let mut playing = Heading::default();
        let last = (trace.duration * 30.0).floor() as i32;
        let mut played = Default::default();
        for i in 0..=last {
            played = course.pose(&shot, &mut playing, f64::from(i) / 30.0, 1.0 / 30.0);
        }
        let mut seeking = Heading::default();
        let sought = course.seek(&shot, &mut seeking, f64::from(last) / 30.0, 30);
        close(played.0.x, sought.0.x);
        close(played.0.y, 168.0);
        close(played.1.x, sought.1.x);
        close(played.1.z, sought.1.z);
    }

    #[test]
    fn a_focus_fixes_the_target_and_ground_lifts_the_eye() {
        let plan = Doc::new(r#"{"levels":[{"id":"a"},{"id":"b","elevation":100}]}"#);
        let doc = Doc::new(
            r#"{"levelId":"b","speed":10,"eyeHeight":50,"focus":{"x":7,"y":9},
            "points":[{"x":0,"y":0},{"x":100,"y":0}]}"#,
        );
        let trace = traced(&doc);
        let shot = Shot::read(plan.view(), doc.view());
        let mut heading = Heading::default();
        let (eye, target) = trace.course().pose(&shot, &mut heading, 5.0, 0.0);
        close(eye.x, 50.0);
        close(eye.y, 150.0);
        close(target.x, 7.0);
        close(target.y, 150.0);
        close(target.z, 9.0);
        assert!(!heading.started);

        let feet: Vec<f64> = trace.along.iter().map(|d| d * 0.5).collect();
        let course = Course {
            feet: &feet,
            ..trace.course()
        };
        close(course.ground(50.0).unwrap(), 25.0);
        close(course.pose(&shot, &mut heading, 5.0, 0.0).0.y, 75.0);
    }

    #[test]
    fn walkers_use_the_highest_surface_in_reach() {
        let surfaces = [f64::NEG_INFINITY, 0.0, 12.0, 40.0, f64::NAN];
        let pick = |low, high| highest(surfaces.into_iter(), low, high);
        assert_eq!(pick(f64::NEG_INFINITY, 14.0), Some(12.0));
        assert_eq!(pick(13.0, 39.0), None);
        assert_eq!(pick(12.0, 12.0), Some(12.0));
    }

    #[test]
    fn movie_poses_match_the_native_route_before_and_after_turns() {
        let mut frames = Vec::new();
        let mut playback = {
            let plan = Doc::new("{}");
            let path = Doc::new(
                r#"{"speed":90,"points":[{"x":0,"y":0},{"x":60,"y":0,"key":{"pause":0.3,"eyeHeight":74}},{"x":60,"y":80}]}"#,
            );
            // SAFETY: both source trees live until the ABI route is released.
            // The Rust playback below must survive independently.
            unsafe {
                let mut native = Route::default();
                assert!(path_curve(path.0, &mut native));
                route_heights(plan.0, path.0, &mut native);
                let playback = Playback::prepare(
                    PlanRef::from_raw(plan.0),
                    PlanRef::from_raw(path.0),
                    1.,
                    false,
                )
                .unwrap();
                close(playback.duration(), native.duration);
                assert_eq!(playback.closed(), native.closed);
                for i in 0..=60 {
                    let t = native.duration * f64::from(i) / 60.;
                    let (mut eye, mut target) = (V3::default(), V3::default());
                    route_pose(
                        plan.0,
                        path.0,
                        &mut native,
                        t,
                        1. / 30.,
                        &mut eye,
                        &mut target,
                    );
                    frames.push((t, eye, target));
                }
                release_route(&mut native);
                playback
            }
        };
        for (time, eye, target) in frames {
            let (a, b) = playback.at_time(time, 1. / 30.);
            for (x, y) in [
                (a.x, eye.x),
                (a.y, eye.y),
                (a.z, eye.z),
                (b.x, target.x),
                (b.y, target.y),
                (b.z, target.z),
            ] {
                close(x, y);
            }
        }
    }

    #[test]
    fn owned_route_keeps_original_point_indices_after_smoothing() {
        let mut walk=json::Owned::from_bytes(br#"{"points":[{"x":0},{"x":0.25},{"x":24,"key":{"pause":3}},{"x":48,"y":16},{"x":0}],"closed":true}"#).unwrap();
        let route = WalkTrack::build(walk.view()).unwrap();
        assert_eq!(route.controls, [0, 2, 3]);
        assert!(route.keys.iter().all(|key| key.point.is_null()));
        assert_eq!(route.nearest_key(route.duration()), 0);
        assert_eq!(route.control(-1), None);
        assert_eq!(route.control(3), None);
        assert_eq!(
            route.adjacent(walk.view(), 0., false),
            route.key(1).unwrap().arrival
        );
        assert_eq!(
            edit_walk_key(walk.edit(), v(24., 0.), true, None, 1.),
            Some(2)
        );
        assert!(!walk.view().field(c"points").at(2).has(c"key"));
        walk.edit().unset(c"points");
        assert_eq!(route.nearest_key(route.key(1).unwrap().arrival + 1.), 1);
        assert!(route.position(3.).0.x.is_finite());
    }

    #[test]
    fn a_key_can_copy_its_settings_from_the_same_path() {
        let mut walk =
            json::Owned::from_bytes(br#"{"points":[{"x":0,"key":{"pause":2}},{"x":96}]}"#).unwrap();
        let values = walk
            .view()
            .field(c"points")
            .at(0)
            .field(c"key")
            .as_ptr()
            .cast_mut();
        // SAFETY: values is a live child until the input snapshot is taken.
        assert_eq!(
            unsafe { walk_key_at(walk.as_mut_ptr(), v(50., 0.), false, values, 1.) },
            1
        );
        let points = walk.view().field(c"points");
        assert_eq!(points.count(), 3);
        assert_eq!(points.at(1).field(c"key").num(c"pause"), 2.);
        assert_ne!(
            points.at(0).field(c"key").as_ptr(),
            points.at(1).field(c"key").as_ptr()
        );
    }

    #[test]
    fn routes_survive_the_native_interface() {
        let doc = Doc::new(r#"{"speed":10,"points":[{"x":0,"y":0},{"x":0,"y":90}]}"#);
        // SAFETY: the path outlives the route, which is released once.
        unsafe {
            let mut tangent = v(0.0, 0.0);
            let here = route_position(null_mut(), 5.0, &raw mut tangent);
            assert_eq!((here.x, here.y, tangent.x, tangent.y), (0.0, 0.0, 1.0, 0.0));

            let mut r = Route::default();
            assert!(path_curve(doc.0, &raw mut r));
            assert_eq!((r.n, r.controls), (31, 2));
            let points = get(doc.0, c"points".as_ptr().cast_mut());
            assert_eq!((*r.keys.add(1)).point, at(points, 1));
            let here = route_position(&raw mut r, 45.0, &raw mut tangent);
            close(here.y, 45.0);
            close(tangent.y, 1.0);
            assert_eq!(nearest_walk_key(&raw mut r, 8.0), 1);
            close(adjacent_walk_key(&raw mut r, 4.0, false), 9.0);
            close(adjacent_walk_key(&raw mut r, 4.0, true), 0.0);
            release_route(&raw mut r);
            assert!(r.pts.is_null() && r.keys.is_null() && r.n == 0);
        }
    }

    #[test]
    fn a_new_key_is_inserted_in_path_order() {
        let doc = Doc::new(
            r#"{"speed":10,"points":[{"x":0,"y":0},{"x":100,"y":0,"key":{"eyeHeight":70}},
            {"x":200,"y":0}]}"#,
        );
        let edit = |x: f64, erase: bool| {
            // SAFETY: no view is in use during the edit.
            unsafe { walk_key_at(doc.0, v(x, 3.0), erase, null_mut(), 5.0) }
        };
        let xs = || -> Vec<f64> {
            let points = doc.view().field(c"points");
            (0..points.count())
                .map(|i| points.at(i).num(c"x"))
                .collect()
        };
        assert_eq!(edit(50.0, false), 1);
        assert_eq!(xs(), [0.0, 50.0, 100.0, 200.0]);
        let key = doc.view().field(c"points").at(1).field(c"key");
        assert_eq!((key.num(c"eyeHeight"), key.num(c"speed")), (65.0, 10.0));
        // A nearby control point is reused, and only framed ones are erased.
        assert_eq!(edit(197.0, false), 3);
        assert_eq!(edit(50.0, true), 1);
        assert_eq!(edit(50.0, true), -1);
        assert_eq!(edit(500.0, false), -1);
        assert_eq!(xs().len(), 4);
    }
}
