use crate::*;
use core::cmp::Ordering;
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString},
    rc::Rc,
};
/* Ports use object-local coordinates. A double vanity has two distinct drain
keys, so changing its size or rotation keeps both connections attached. */

fn quarter(x: f64) -> f64 {
    return floor(x * 4.0f64 + 0.5f64) * 0.25f64;
}

fn local_point(o: PlanRef<'_>, x: f64, y: f64) -> V {
    let p: V = add(
        o.xy(),
        rotate(
            v(
                if (o.flag(c"mirrored") as i32) != 0 {
                    (-x)
                } else {
                    x
                },
                y,
            ),
            o.num(c"rotation"),
        ),
    );
    return v(quarter(p.x), quarter(p.y));
}

/// A connection owns its stable identifier. Moving, appending or filtering
/// a collection of connections cannot invalidate the identifier of another.
#[derive(Clone)]
pub(crate) struct Port {
    pub(crate) id: CString,
    key: CString,
    kind: &'static CStr,
    pub(crate) system: &'static CStr,
    pub(crate) point: V,
    size: f64,
    rise: f64,
    vent: Option<V>,
    equipment: bool,
    flow: Option<f64>,
    ceiling: bool,
}

impl Port {
    fn new(
        key: &CStr,
        kind: &'static CStr,
        system: &'static CStr,
        point: V,
        size: f64,
        rise: f64,
    ) -> Self {
        let prefix = bounded_label(&[key], 210);
        let id = bounded_label(&[&prefix, c"|", kind], prefix.count_bytes() + 1 + 32);
        Self {
            id,
            key: key.to_owned(),
            kind,
            system,
            point,
            size,
            rise,
            vent: None,
            equipment: false,
            flow: None,
            ceiling: false,
        }
    }

    fn to_tree(&self) -> json::Owned {
        let mut result = owned_point(self.point);
        let mut row = result.edit();
        row.set_text(c"id", &self.id);
        row.set_text(c"key", &self.key);
        row.set_text(c"type", self.kind);
        row.set_text(c"system", self.system);
        row.set_number(c"size", self.size);
        row.set_number(c"rise", self.rise);
        if let Some(vent) = self.vent {
            row.set_point(c"vent", vent);
        }
        if self.equipment {
            row.set_flag(c"equipment", true);
        }
        if let Some(flow) = self.flow {
            row.set_number(c"cfm", flow);
            row.set_flag(c"ceiling", self.ceiling);
        }
        result
    }
}

fn gas_fuel(fuel: &CStr) -> bool {
    let mut low = [0i8; 96];
    copy_label(&mut low, fuel);
    let len = fixed_cstr(&low).count_bytes();
    // SAFETY: the ANSI conversion writes at most the occupied prefix.
    // Retain the Windows mapping used for catalog and imported fuel names.
    unsafe { CharLowerBuffA(low.as_mut_ptr(), len as u32) };
    let bytes = fixed_cstr(&low).to_bytes();
    [b"gas".as_slice(), b"propane", b"lp"]
        .iter()
        .any(|&word| bytes.windows(word.len()).any(|part| part == word))
}

fn handler(item: PlanRef<'_>) -> bool {
    matches!(
        item.text(c"catalogId").to_bytes(),
        b"mep-gas-furnace" | b"mep-air-handler"
    )
}

fn water_ports(
    lib: PlanRef<'_>,
    item: PlanRef<'_>,
    definition: PlanRef<'_>,
    ports: &mut Vec<Port>,
) {
    let w = item.num(c"width");
    let d = item.num(c"depth") * 0.5;
    let mut profile = definition.field(c"fixtureProfile");
    let mut back = -d + fmin(2., d);
    let mut drain_y = -d + fmin(profile.num(c"drainFromBack"), d);
    let mut vent_y = -d - 2.;
    let off = fmin(4., w / 3.);
    let mut centers = [0.; 2];
    let spec = cabinet_spec(lib, item);
    let count = if spec.is_null() {
        usize::from(!profile.is_null())
    } else {
        let bowls = fixture_basins(spec, item);
        let Some(first) = bowls.as_slice().first().filter(|b| !b.cooktop) else {
            return;
        };
        let vanity = spec.is(c"family", c"vanity");
        profile = lib
            .field(c"items")
            .field(if vanity {
                c"cab-vanity"
            } else {
                c"cab-sink-base"
            })
            .field(c"fixtureProfile");
        let mut rear = first.center.y - first.d * 0.5;
        for (center, bowl) in centers.iter_mut().zip(bowls.as_slice()) {
            rear = fmin(rear, bowl.center.y - bowl.d * 0.5);
            *center = if vanity {
                bowl.center.x
            } else {
                first.faucet.x
            };
        }
        back = fmax(-d + 2., rear - 4.);
        drain_y = back + 1.;
        vent_y = back - 2.;
        if vanity {
            bowls.as_slice().len()
        } else {
            1
        }
    };
    let root = bounded_label(&[item.id()], 210);
    for (i, &x) in centers[..count].iter().enumerate() {
        let suffix = if count == 1 {
            c""
        } else if i == 0 {
            c"#1"
        } else {
            c"#2"
        };
        let key = bounded_label(&[&root, suffix], 223);
        let rise = profile.num(c"supplyHeight");
        let size = profile.num(c"supplySize");
        let hot = profile.flag(c"hot");
        let cold = profile.flag(c"cold");
        if hot {
            ports.push(Port::new(
                &key,
                c"hot",
                c"hot",
                local_point(item, x - if cold { off } else { 0. }, back),
                size,
                rise,
            ));
        }
        if cold {
            ports.push(Port::new(
                &key,
                c"cold",
                c"cold",
                local_point(item, x + if hot { off } else { 0. }, back),
                size,
                rise,
            ));
        }
        if profile.flag(c"drain") {
            let vent = local_point(item, x, vent_y);
            let size = profile.num(c"drainSize");
            let rise = profile.num(c"drainHeight");
            let mut drain = Port::new(
                &key,
                c"drain",
                c"dwv",
                local_point(item, x, drain_y),
                size,
                rise,
            );
            drain.vent = Some(vent);
            ports.push(drain);
            if profile.flag(c"vented") {
                ports.push(Port::new(
                    &key,
                    c"vent",
                    c"dwv",
                    vent,
                    if size >= 3. { 2. } else { 1.5 },
                    rise,
                ));
            }
        }
    }
}

pub(crate) fn fixture_ports(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> Vec<Port> {
    let definition = catalog_definition(lib, item);
    let mut ports = Vec::new();
    if definition.is_null() {
        return ports;
    }
    water_ports(lib, item, definition, &mut ports);
    let props = item.field(c"props");
    let gas = definition.field(c"gasProfile");
    let meta = definition.field(c"mep");
    let w = item.num(c"width");
    let d = item.num(c"depth") * 0.5;
    let z = item.num(c"elevation");
    let fuel = props.field(c"fuel");
    let fuel = if fuel.is_null() {
        definition.field(c"defaultProps").field(c"fuel")
    } else {
        fuel
    };
    let has_gas = if fuel.kind() == STRING {
        gas_fuel(fuel.as_text())
    } else {
        !gas.is_null()
    };
    if has_gas {
        let h = if fuel.is_null() {
            gas.num(c"height")
        } else if item.is(c"catalogId", c"mep-tankless-water-heater") {
            0.
        } else {
            12.
        };
        let mut tap = Port::new(
            item.id(),
            c"gas",
            c"gas",
            local_point(item, fmin(w * 0.25, 6.), -d + fmin(2., d)),
            0.5,
            fmax(h, z),
        );
        tap.equipment = !meta.is_null();
        ports.push(tap);
    }
    if meta.is(c"role", c"water-heater") {
        let r = fmin(w * 0.5, d);
        let top = z + item.num(c"height") * 0.9;
        for (kind, system, x) in [
            (c"wh-hot", c"hot", r * 0.62),
            (c"wh-cold", c"cold", -r * 0.62),
        ] {
            ports.push(Port::new(
                item.id(),
                kind,
                system,
                local_point(item, x, -r * 0.2),
                0.75,
                top,
            ));
        }
    }
    let supply = meta.is(c"role", c"supply-register");
    if supply || meta.is(c"role", c"return-grille") {
        let wall = definition.is(c"mount", c"wall");
        let high = definition.is(c"mount", c"ceiling");
        let mut flow = props.number(c"cfm", definition.field(c"defaultProps").num(c"cfm"));
        if flow <= 0. {
            flow = if supply { 100. } else { 400. };
        }
        let size = [(60., 5.), (110., 6.), (160., 7.), (220., 8.), (350., 10.)]
            .into_iter()
            .find_map(|(max, d)| (flow <= max).then_some(d))
            .unwrap_or(12.);
        let h = if wall {
            z + item.num(c"height") * 0.5
        } else if high {
            plan.field(c"levels")
                .find_id(item.text(c"levelId"))
                .num(c"height")
        } else {
            z
        };
        let q = if wall {
            local_point(item, 0., -d)
        } else {
            item.xy()
        };
        let kind = if supply {
            c"supply-duct"
        } else {
            c"return-duct"
        };
        let mut port = Port::new(item.id(), kind, c"air", q, size, h);
        port.flow = Some(flow);
        port.ceiling = high || (wall && h > 48.);
        ports.push(port);
    }
    ports
}

pub(crate) fn port_tree(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    for port in fixture_ports(lib, plan, item) {
        rows.edit().append_owned(port.to_tree());
    }
    rows
}

/// # Safety
/// The drawing and object must be readable on the scene thread. The
/// caller takes ownership of the returned, independent list.
#[no_mangle]
pub unsafe extern "C" fn mep_ports(p: *mut Json, o: *mut Json) -> *mut Json {
    // SAFETY: all borrowed views end before returning to the caller.
    unsafe {
        port_tree(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    }
    .into_raw()
}

fn level_ports(lib: PlanRef<'_>, plan: PlanRef<'_>, level: &CStr) -> Option<Vec<Port>> {
    let mut ports = Vec::new();
    for item in plan
        .field(c"objects")
        .children()
        .filter(|o| o.is(c"levelId", level))
    {
        ports.extend(fixture_ports(lib, plan, item));
        if ports.len() > 4096 {
            return None;
        }
    }
    Some(ports)
}

// Resolve every connection against one immutable snapshot, then release
// all object borrows before moving attached points in the drawing.
fn follow_ends(lib: PlanRef<'_>, plan: &mut PlanEdit<'_>) {
    let input = plan.view();
    if !input
        .field(c"mepRuns")
        .children()
        .any(|run| !run.text(c"startAt").is_empty() || !run.text(c"endAt").is_empty())
    {
        return;
    }
    let mut index = HashMap::new();
    for item in input.field(c"objects").children() {
        for port in fixture_ports(lib, input, item) {
            index.insert(
                port.id,
                (item.text(c"levelId").to_owned(), port.system, port.point),
            );
        }
    }
    let mut runs = plan.field(c"mepRuns");
    for i in 0..runs.view().count() {
        let mut run = runs.at(i);
        for (field, start) in [(c"startAt", true), (c"endAt", false)] {
            let key = run.view().text(field);
            if key.is_empty() {
                continue;
            }
            let target = index.get(key).filter(|(level, system, _)| {
                run.view().is(c"levelId", level)
                    && run_definition(lib, run.view()).is(c"system", system)
            });
            if let Some((_, _, q)) = target {
                let pts = run.view().field(c"pts");
                let tip = pts.at(if start { 0 } else { pts.count() - 1 }).xy();
                if dist(*q, tip) > 0.01 {
                    move_end(run.field(c"pts"), start, *q);
                }
            } else {
                run.unset(field);
            }
        }
    }
}

#[derive(Copy, Clone)]
struct RouteWall {
    a: V,
    b: V,
    out: V,
    half: f64,
    exterior: bool,
}

/// Collinear walls merged into one line, with the spans they cover.
#[derive(Clone, Default)]
struct WallLine {
    base: f64,
    half: f64,
    ext: f64,
    in_: f64,
    side: i32,
    segments: Vec<Range1>,
}

#[derive(Copy, Clone, Default)]
struct Trunk {
    vertical: bool,
    side: i32,
    base: f64,
    half: f64,
}

/// The wall geometry of one level. It owns every work buffer of the route
/// calculation, which is safe code and never touches the plan.
#[derive(Default)]
struct WallMap {
    walls: Vec<RouteWall>,
    /// Horizontal lines first, then vertical ones.
    groups: [Vec<WallLine>; 2],
    budget: u64,
    limit: bool,
}

/// A network borrows the source floor and connections. Its output is a
/// separate owned list, transferred only after the route is complete.
struct Network<'a> {
    map: WallMap,
    lib: PlanRef<'a>,
    plan: PlanRef<'a>,
    level: PlanRef<'a>,
    opts: PlanRef<'a>,
    ports: &'a [Port],
    runs: json::Owned,
}

fn axis(a: V, vertical: bool) -> f64 {
    if vertical {
        a.y
    } else {
        a.x
    }
}

fn coord(s: f64, c: f64, vertical: bool) -> V {
    if vertical {
        v(c, s)
    } else {
        v(s, c)
    }
}

/// Treat unordered values as equal when either argument is NaN.
fn number_order(x: f64, y: f64) -> Ordering {
    if x > y {
        Ordering::Greater
    } else if x < y {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

fn group_lines(walls: &[RouteWall], vertical: bool) -> Vec<WallLine> {
    let mut groups: Vec<WallLine> = Vec::new();
    for w in walls {
        let len = dist(w.a, w.b);
        if len < 12.0 || fabs(axis(sub(w.b, w.a), !vertical)) > len * 0.02 {
            continue;
        }
        let base = floor(axis(add(w.a, w.b), !vertical) + 0.5) * 0.5;
        let found = groups.iter().position(|g| g.base == base);
        let i = found.unwrap_or_else(|| {
            groups.push(WallLine {
                base,
                ..Default::default()
            });
            groups.len() - 1
        });
        let g = &mut groups[i];
        g.half = fmax(g.half, w.half);
        if w.exterior {
            g.ext += len;
            let out = axis(w.out, !vertical);
            if fabs(out) > 0.5 {
                g.side = if out > 0.0 { 1 } else { -1 };
            }
        } else {
            g.in_ += len;
        }
        let a = axis(w.a, vertical);
        let b = axis(w.b, vertical);
        g.segments.push(Range1 {
            lo: fmin(a, b),
            hi: fmax(a, b),
        });
    }
    for g in &mut groups {
        crt_sort(&mut g.segments, |a, b| number_order(a.lo, b.lo));
    }
    groups
}

impl WallLine {
    fn coverage(&self, mut lo: f64, hi: f64) -> f64 {
        let mut total = 0.0;
        for s in &self.segments {
            if !(lo < hi) {
                break;
            }
            let a = fmax(lo, s.lo);
            let b = fmin(hi, s.hi);
            if b > a {
                total += b - a;
                lo = b;
            }
        }
        total
    }
}

/// Legs already placed along a header. `index` is the leg being placed.
#[derive(Copy, Clone, Default)]
struct LegSet<'a> {
    leg: &'a [f64],
    avoid: &'a [f64],
    index: usize,
}

impl LegSet<'_> {
    fn occupied(&self, c: f64, eps: f64, only_avoid: bool) -> bool {
        if self.avoid.iter().any(|&a| fabs(a - c) < eps) {
            return true;
        }
        !only_avoid
            && self
                .leg
                .iter()
                .enumerate()
                .any(|(i, &leg)| i != self.index && fabs(leg - c) < eps)
    }
}

#[derive(Copy, Clone, Default)]
struct Service {
    kind: &'static CStr,
    route: &'static CStr,
    gap: f64,
    shift: f64,
    size: f64,
    rise: f64,
    width: f64,
    drain: bool,
    avoid_inlet: bool,
    inlet: V,
}

fn trunk_at(t: Trunk, gap: f64, shift: f64) -> f64 {
    t.base
        + if t.side != 0 {
            (t.side as f64) * (t.half + gap)
        } else {
            shift
        }
}

fn clear_header(targets: &[V], vert: bool, at0: f64) -> bool {
    targets.iter().all(|&q| !(fabs(axis(q, !vert) - at0) < 1.0))
}

fn crosses_inlet(q: &[V], inlet: V) -> bool {
    q.windows(2).any(|leg| {
        let near0 = closest(inlet, leg[0], leg[1]);
        dist(near0, q[0]) > 0.01 && dist(near0, inlet) < 0.75
    })
}

impl WallMap {
    fn read(&mut self, walls: Vec<RouteWall>) {
        self.groups = [group_lines(&walls, false), group_lines(&walls, true)];
        self.walls = walls;
    }

    /// Count the walls a straight leg passes through. The budget bounds the
    /// total work of one request. When it runs out the request is abandoned.
    fn crossings(&mut self, a: V, b: V) -> i32 {
        let r = sub(b, a);
        let len = length(r);
        if len < 0.5 {
            return 0;
        }
        let work = self.walls.len() as u64;
        if self.budget < work {
            self.limit = true;
            return 0;
        }
        self.budget -= work;
        let mut n = 0;
        for w in &self.walls {
            let d = sub(w.a, a);
            let s = sub(w.b, w.a);
            let det = cross(r, s);
            if fabs(det) < 1e-09 {
                continue;
            }
            let t = cross(d, s) / det;
            let u = cross(d, r) / det;
            let et = 0.5 / len;
            let eu = 0.5 / length(s);
            if t > et && t < 1.0 - et && u > -eu && u < 1.0 + eu {
                n += 1;
            }
        }
        n
    }

    fn choose_trunk(&mut self, source: V, targets: &[V], gap: f64) -> Trunk {
        let n = targets.len();
        let mut best = f64::INFINITY;
        let mut line = Trunk::default();
        let mut values = vec![0.0; n + 1];
        for k in 0..2 {
            if self.limit {
                break;
            }
            let vert = k != 0;
            let mut lo = axis(source, vert);
            let mut hi = lo;
            values[0] = axis(source, !vert);
            for (value, &q) in values[1..].iter_mut().zip(targets) {
                *value = axis(q, !vert);
                lo = fmin(lo, axis(q, vert));
                hi = fmax(hi, axis(q, vert));
            }
            crt_sort(&mut values, |&a, &b| number_order(a, b));
            let median = (values[n / 2] + values[(n + 1) / 2]) * 0.5;
            // The first candidate is a free trunk through the median.
            let count = self.groups[k].len();
            for slot in core::iter::once(None).chain((0..count).map(Some)) {
                if self.limit {
                    break;
                }
                let wall = slot.map(|i| {
                    let g = &self.groups[k][i];
                    (g.base, g.half, g.side, g.ext > g.in_, g.coverage(lo, hi))
                });
                let (base, half, outside, ext, covered) =
                    wall.unwrap_or((median, 0.0, 0, false, 0.0));
                if wall.is_some() && covered < fmin((hi - lo) * 0.3, 36.0) {
                    continue;
                }
                let sides: &[i32] = if wall.is_some() { &[-1, 1] } else { &[0] };
                for &side in sides {
                    if ext && side == outside {
                        continue;
                    }
                    let t = Trunk {
                        vertical: vert,
                        side,
                        base,
                        half,
                    };
                    let c = trunk_at(t, gap, 0.0);
                    let mut cost = (hi - lo)
                        + 0.6 * fmax(0.0, hi - lo - covered)
                        + if ext { 0.15 * covered } else { 0.0 };
                    cost += (24 * self.crossings(coord(lo, c, vert), coord(hi, c, vert))) as f64;
                    for q in core::iter::once(source).chain(targets.iter().copied()) {
                        if !(cost < best) {
                            break;
                        }
                        cost += fabs(axis(q, !vert) - c)
                            + (24 * self.crossings(q, coord(axis(q, vert), c, vert))) as f64;
                    }
                    if cost < best - 1e-06 {
                        best = cost;
                        line = t;
                    }
                }
            }
        }
        line
    }

    fn wall_leg(&mut self, a: V, b: V, vert: bool, gap: f64, used: LegSet<'_>) -> f64 {
        let start = axis(a, vert);
        let end = axis(b, vert);
        let lo = fmin(start, end);
        let hi = fmax(start, end);
        let span = hi - lo;
        let original = axis(a, !vert);
        let mut choice = original;
        if span < 96.0 {
            return original;
        }
        let mut best = 0.6 * span + (24 * self.crossings(a, b)) as f64;
        for j in 0..self.groups[vert as usize].len() {
            if self.limit {
                break;
            }
            let g = &self.groups[vert as usize][j];
            let covered = g.coverage(lo, hi);
            if covered < span * 0.5 {
                continue;
            }
            let (base, half, outside, ext) = (g.base, g.half, g.side, g.ext > g.in_);
            for side in [-1, 1] {
                if ext && side == outside {
                    continue;
                }
                let mut c = quarter(base + (side as f64) * (half + gap));
                for _ in 0..3 {
                    if !used.occupied(c, 2.5, false) {
                        break;
                    }
                    c += (side * 3) as f64;
                }
                if used.occupied(c, 2.5, false) {
                    continue;
                }
                let jog = fabs(c - original);
                if jog < 0.5 || jog > fmax(48.0, span * 0.25) {
                    continue;
                }
                let u = coord(start, c, vert);
                let v0 = coord(end, c, vert);
                let cost = 2.0 * jog
                    + 0.6 * (span - covered)
                    + if ext { 0.15 * covered } else { 0.0 }
                    + (24 * (self.crossings(a, u) + self.crossings(u, v0) + self.crossings(v0, b)))
                        as f64;
                if cost < best - 1e-06 {
                    best = cost;
                    choice = c;
                }
            }
        }
        choice
    }

    /// Without a meter, gas enters through the nearest exterior wall.
    fn service_entry(&self, port: V) -> V {
        let mut source = port;
        let mut best = f64::INFINITY;
        for w in self.walls.iter().filter(|w| w.exterior) {
            let ab = sub(w.b, w.a);
            let t = clamp(dot(sub(port, w.a), ab) / fmax(dot(ab, ab), 1e-09), 0.1, 0.9);
            let q = sub(add(w.a, mul(ab, t)), mul(w.out, w.half + 2.0));
            if dist(q, port) < best {
                best = dist(q, port);
                source = v(quarter(q.x), quarter(q.y));
            }
        }
        source
    }

    /// Plan a header with one branch to each target. Every finished path goes
    /// to `lay` in drawing order, with the target index of a branch and whether
    /// the path starts at the source. Returns where each branch leaves the
    /// header, or nothing when there was no work or the budget ran out first.
    fn route(
        &mut self,
        spec: &Service,
        source: V,
        targets: &[V],
        line: Trunk,
        avoid: &[f64],
        lay: &mut dyn FnMut(&[V], Option<usize>, bool),
    ) -> Vec<f64> {
        if targets.is_empty() || self.limit {
            return Vec::new();
        }
        let vert = line.vertical;
        let mut c = quarter(trunk_at(line, spec.gap, spec.shift));
        let away = if line.side != 0 {
            line.side
        } else if spec.shift < 0.0 {
            -1
        } else {
            1
        };
        for step in 0..400 {
            if clear_header(targets, vert, c + (step * away) as f64) {
                c += (step * away) as f64;
                break;
            }
        }
        let mut legs: Vec<f64> = targets.iter().map(|&q| axis(q, vert)).collect();
        let low = legs.iter().fold(f64::INFINITY, |low, &leg| fmin(low, leg));
        let high = legs
            .iter()
            .fold(f64::NEG_INFINITY, |high, &leg| fmax(high, leg));
        let mut start = source;
        let mut entry = 0.0;
        let mut lo = 0.0;
        let mut hi = 0.0;
        let mut main_path = [V::default(); 5];
        let mut m = 0;
        for attempt in 0..2 {
            entry = self.wall_leg(
                start,
                coord(axis(start, vert), c, vert),
                !vert,
                spec.gap,
                LegSet::default(),
            );
            hi = fmax(high, entry);
            lo = fmin(low, entry);
            let to_high = hi - entry >= entry - lo;
            m = 0;
            if attempt != 0 {
                main_path[0] = source;
                m = 1;
            }
            main_path[m..m + 4].copy_from_slice(&[
                start,
                coord(entry, axis(start, !vert), vert),
                coord(entry, c, vert),
                coord(if to_high { hi } else { lo }, c, vert),
            ]);
            m += 4;
            if !spec.avoid_inlet || !crosses_inlet(&main_path[..m], spec.inlet) {
                break;
            }
            start = coord(
                axis(source, vert),
                axis(source, !vert)
                    + if axis(source, !vert) - c < 0.0 {
                        -4.0
                    } else {
                        4.0
                    },
                vert,
            );
        }
        lay(&main_path[..m], None, true);
        let second = if hi - entry >= entry - lo { lo } else { hi };
        if fabs(second - entry) > 0.5 {
            lay(
                &[coord(entry, c, vert), coord(second, c, vert)],
                None,
                false,
            );
        }
        for (i, &target) in targets.iter().enumerate() {
            if self.limit {
                break;
            }
            let s = legs[i];
            let used = LegSet {
                leg: &legs,
                avoid,
                index: i,
            };
            let mut k = self.wall_leg(coord(s, c, vert), target, !vert, spec.gap, used);
            if k == s && used.occupied(s, 1.0, true) {
                if let Some(offset) = [3.0, -3.0, 6.0, -6.0]
                    .into_iter()
                    .find(|&offset| !used.occupied(s + offset, 1.5, false))
                {
                    k = s + offset;
                }
            }
            lay(
                &[
                    coord(clamp(k, lo, hi), c, vert),
                    coord(k, c, vert),
                    coord(k, axis(target, !vert), vert),
                    target,
                ],
                Some(i),
                false,
            );
            legs[i] = k;
        }
        legs
    }
}

fn read_walls(plan: PlanRef<'_>, level: &CStr) -> Option<WallMap> {
    let faces = DetectedFaces::new(plan, level);
    if faces.limited() || faces.edges().len() > 8192 {
        return None;
    }
    // Resolve wall identities against the same drawing that produced the
    // edges. The native stretch record holds no borrow of its own.
    let sources: HashMap<_, _> = plan
        .field(c"walls")
        .children()
        .map(|row| (row.as_ptr(), row))
        .collect();
    let mut walls = Vec::with_capacity(faces.edges().len());
    for edge in faces.edges() {
        let wall = sources.get(&edge.wall.cast_const())?;
        if matches!(
            wall.text(c"kind").to_bytes(),
            b"invisible" | b"divider" | b"railing" | b"fence"
        ) {
            continue;
        }
        let n = perp(unit(sub(edge.b, edge.a)));
        walls.push(RouteWall {
            a: edge.a,
            b: edge.b,
            out: if edge.left >= 0 { mul(n, -1.) } else { n },
            half: wall.num(c"thickness") * 0.5,
            exterior: (edge.left >= 0) != (edge.right >= 0),
        });
    }
    let mut map = WallMap {
        budget: 30_000_000,
        ..Default::default()
    };
    map.read(walls);
    Some(map)
}

fn lay(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: &CStr,
    spec: &Service,
    path: &[V],
    branch: Option<&Port>,
    feed: bool,
) -> Option<json::Owned> {
    let points = if spec.drain {
        owned_ring(path.iter().rev().copied())
    } else {
        owned_ring(path.iter().copied())
    };
    let mut result = prepare_run(lib, plan, level, spec.kind, points.view(), true)?;
    let mut run = result.edit();
    run.set_text(c"elevation", spec.route);
    run.set_number(c"size", branch.map_or(spec.size, |port| port.size));
    if spec.drain {
        run.set_number(c"slope", 0.25);
    }
    if spec.width > 0. {
        if branch.is_none() {
            run.set_text(c"shape", c"rect");
            run.set_number(c"ductWidth", spec.width);
            run.set_number(c"ductHeight", 8.);
        } else {
            run.set_text(c"shape", c"round");
            run.unset(c"ductWidth");
            run.unset(c"ductHeight");
        }
    }
    let height = branch.map_or(spec.rise, |port| port.rise);
    if (branch.is_some() || feed) && height.is_finite() {
        run.set_number(
            if branch.is_some() != spec.drain {
                c"riseEnd"
            } else {
                c"riseStart"
            },
            height,
        );
    }
    Some(result)
}

fn spots(ports: &[&Port]) -> Vec<V> {
    ports.iter().map(|port| port.point).collect()
}

fn route_lines(
    net: &mut Network<'_>,
    spec: &Service,
    source: V,
    ports: &[&Port],
    targets: &[V],
    line: Trunk,
    avoid: &[f64],
) -> Vec<f64> {
    let mut runs = net.runs.edit();
    let level = net.level.id();
    net.map.route(
        spec,
        source,
        targets,
        line,
        avoid,
        &mut |path, branch, feed| {
            let port = match branch {
                Some(i) => {
                    let Some(&port) = ports.get(i) else { return };
                    Some(port)
                }
                None => None,
            };
            if let Some(run) = lay(net.lib, net.plan, level, spec, path, port, feed) {
                runs.append_owned(run);
            }
        },
    )
}

fn near_unit<'a>(
    lib: PlanRef<'_>,
    plan: PlanRef<'a>,
    level: PlanRef<'_>,
    kind: &CStr,
) -> PlanRef<'a> {
    let levels = plan.field(c"levels");
    let objects = plan.field(c"objects");
    let floor = (0..levels.count())
        .find(|&i| levels.at(i).same_node(level))
        .unwrap_or(0);
    for i in 0..levels.count() {
        let current = levels.at(if i <= floor { floor - i } else { i });
        for item in objects
            .children()
            .filter(|o| o.is(c"levelId", current.id()))
        {
            let found = match kind.to_bytes() {
                b"air" => handler(item),
                b"heater" => catalog_definition(lib, item)
                    .field(c"mep")
                    .is(c"role", c"water-heater"),
                _ => item.is(c"catalogId", kind),
            };
            if found {
                return item;
            }
        }
    }
    PlanRef::empty()
}

impl<'a> Network<'a> {
    fn unit(&self, kind: &CStr) -> PlanRef<'a> {
        near_unit(self.lib, self.plan, self.level, kind)
    }
    fn select(&self, kind: &CStr) -> Vec<&'a Port> {
        self.ports.iter().filter(|p| p.kind == kind).collect()
    }
    fn height(&self, object: PlanRef<'_>, h: f64) -> f64 {
        self.plan
            .field(c"levels")
            .find_id(object.text(c"levelId"))
            .num(c"elevation")
            - self.level.num(c"elevation")
            + object.num(c"elevation")
            + h
    }
}

fn water_supply(net: &mut Network<'_>, route: &'static CStr) {
    let heater = net.unit(c"heater");
    let valve = net.unit(c"mep-main-shutoff");
    if heater.is_null() && valve.is_null() {
        return;
    }
    let mut ports = if heater.is_null() {
        Vec::new()
    } else {
        net.select(c"hot")
    };
    let hot_count = ports.len();
    ports.extend(net.select(c"cold"));
    let radius = fmin(heater.num(c"width"), heater.num(c"depth")) * 0.5;
    let hot = local_point(heater, radius * 0.62, -radius * 0.2);
    let cold = local_point(heater, -radius * 0.62, -radius * 0.2);
    let top = net.height(heater, heater.num(c"height") * 0.9);
    let inlet;
    if !heater.is_null() && !valve.is_null() {
        inlet = Port::new(c"", c"cold", c"cold", cold, 0.75, top);
        ports.push(&inlet);
    }
    if ports.is_empty() {
        return;
    }
    let targets = spots(&ports);
    let t = net.map.choose_trunk(
        if heater.is_null() {
            valve.xy()
        } else {
            heater.xy()
        },
        &targets,
        6.,
    );
    let warm = Service {
        kind: c"hot",
        route,
        gap: 3.,
        shift: -3.,
        size: 0.75,
        rise: top,
        width: 0.,
        drain: false,
        avoid_inlet: true,
        inlet: cold,
    };
    let legs = route_lines(
        net,
        &warm,
        hot,
        &ports[..hot_count],
        &targets[..hot_count],
        t,
        &[],
    );
    let rise = if valve.is_null() {
        top
    } else {
        net.height(valve, valve.num(c"height") * 0.5)
    };
    let cool = Service {
        kind: c"cold",
        route,
        gap: 6.,
        shift: 3.,
        size: 0.75,
        rise,
        ..Default::default()
    };
    route_lines(
        net,
        &cool,
        if valve.is_null() { cold } else { valve.xy() },
        &ports[hot_count..],
        &targets[hot_count..],
        t,
        &legs,
    );
}

fn drainage(net: &mut Network<'_>) {
    let ports = net.select(c"drain");
    let Some(&first) = ports.first() else {
        return;
    };
    let targets = spots(&ports);
    let mut main_size = 2.;
    let mut center = V::default();
    for port in &ports {
        center = add(center, port.point);
        main_size = fmax(main_size, port.size);
    }
    center = mul(center, 1. / ports.len() as f64);
    let mut chosen = first;
    for &port in &ports {
        if port.key.as_c_str() == net.opts.text(c"stack") {
            chosen = port;
            break;
        }
        if port.size > chosen.size
            || (port.size == chosen.size && dist(port.point, center) < dist(chosen.point, center))
        {
            chosen = port;
        }
    }
    let stack = chosen.vent.unwrap_or_default();
    let t = net.map.choose_trunk(stack, &targets, 13.);
    let drain = Service {
        kind: c"drain",
        route: c"joists",
        gap: 13.,
        shift: -9.,
        size: main_size,
        rise: -net.level.num(c"floorThickness") - 12.,
        drain: true,
        ..Default::default()
    };
    route_lines(net, &drain, stack, &ports, &targets, t, &[]);
    if !net.opts.option(c"vents", true) {
        return;
    }
    let mut vents = Vec::new();
    let mut places = Vec::new();
    for port in net.select(c"vent") {
        let q = port.point;
        if dist(q, stack) < 0.5 {
            continue;
        }
        if places.iter().all(|&place| dist(q, place) > 0.01) {
            vents.push(port);
            places.push(q);
        }
    }
    if vents.is_empty() {
        return;
    }
    let levels = net.plan.field(c"levels");
    let above = (0..levels.count())
        .find(|&i| levels.at(i).same_node(net.level))
        .map_or(PlanRef::empty(), |i| levels.at(i + 1));
    let rise = if above.is_null() {
        net.level.num(c"height") + 48.
    } else {
        above.num(c"elevation") - net.level.num(c"elevation") + above.num(c"height")
    };
    let vent = Service {
        kind: c"vent",
        route: c"ceiling",
        gap: 17.,
        shift: -14.,
        size: 2.,
        rise,
        ..Default::default()
    };
    let t = net.map.choose_trunk(stack, &places, 17.);
    route_lines(net, &vent, stack, &vents, &places, t, &[]);
}

fn gas_supply(net: &mut Network<'_>, route: &'static CStr) {
    let ports = net.select(c"gas");
    let Some(&first) = ports.first() else {
        return;
    };
    let targets = spots(&ports);
    let meter = net.unit(c"mep-gas-meter");
    let (source, rise) = if meter.is_null() {
        let port = ports
            .iter()
            .copied()
            .find(|port| port.equipment)
            .unwrap_or(first);
        (net.map.service_entry(port.point), f64::NAN)
    } else {
        (meter.xy(), net.height(meter, meter.num(c"height") * 0.5))
    };
    let t = net.map.choose_trunk(source, &targets, 9.);
    let gas = Service {
        kind: c"gas",
        route,
        gap: 9.,
        shift: 8.,
        size: if ports.len() > 4 { 1. } else { 0.75 },
        rise,
        ..Default::default()
    };
    route_lines(net, &gas, source, &ports, &targets, t, &[]);
}

fn ventilation(net: &mut Network<'_>) {
    let unit = net.unit(c"air");
    if unit.is_null() {
        return;
    }
    let supply = if net.opts.option(c"supply", true) {
        net.select(c"supply-duct")
    } else {
        Vec::new()
    };
    let returns = if net.opts.option(c"returns", true) {
        net.select(c"return-duct")
    } else {
        Vec::new()
    };
    let high = supply.iter().chain(&returns).filter(|p| p.ceiling).count();
    let route = match net.opts.text(c"route").to_bytes() {
        b"joists" => c"joists",
        b"ceiling" => c"ceiling",
        _ if high * 2 >= supply.len() + returns.len() => c"ceiling",
        _ => c"joists",
    };
    for (ports, kind, side) in [
        (&supply, c"supply-duct", -1.),
        (&returns, c"return-duct", 1.),
    ] {
        if ports.is_empty() {
            continue;
        }
        let targets = spots(ports);
        let total = ports
            .iter()
            .fold(0., |sum, port| sum + port.flow.unwrap_or(0.));
        let width = clamp(ceil((8. + total / 60.) * 0.5) * 2., 10., 30.);
        let height = unit.num(c"height");
        let source = local_point(unit, 0., side * unit.num(c"depth") * 0.25);
        let rise = net.height(
            unit,
            if side > 0. {
                fmin(12., height * 0.25)
            } else {
                height
            },
        );
        let spec = Service {
            kind,
            route,
            gap: width * 0.5 + 3.,
            shift: side * (width * 0.5 + 6.),
            size: 8.,
            rise,
            width,
            ..Default::default()
        };
        let t = net.map.choose_trunk(source, &targets, spec.gap);
        route_lines(net, &spec, source, ports, &targets, t, &[]);
    }
}

fn stamp_fields(mut h: u64, item: PlanRef<'_>, names: &[&CStr]) -> u64 {
    for &name in names {
        h = item.field(name).stamp(h);
    }
    h
}

fn signature(lib: PlanRef<'_>, plan: PlanRef<'_>, level: &CStr, hvac: bool) -> CString {
    let mut h = 0;
    for floor in plan.field(c"levels").children() {
        h = stamp_fields(
            h,
            floor,
            &[c"id", c"elevation", c"height", c"floorThickness"],
        );
    }
    for wall in plan
        .field(c"walls")
        .children()
        .filter(|row| row.is(c"levelId", level))
    {
        h = stamp_fields(h, wall, &[c"id", c"a", c"b", c"thickness", c"kind"]);
    }
    for item in plan.field(c"objects").children() {
        let definition = catalog_definition(lib, item);
        let meta = definition.field(c"mep");
        let local = item.is(c"levelId", level);
        let include = if hvac {
            handler(item)
                || (local
                    && matches!(
                        meta.text(c"role").to_bytes(),
                        b"supply-register" | b"return-grille"
                    ))
        } else {
            meta.is(c"role", c"water-heater")
                || matches!(
                    item.text(c"catalogId").to_bytes(),
                    b"mep-main-shutoff" | b"mep-gas-meter"
                )
                || (local
                    && (!definition.field(c"fixtureProfile").is_null()
                        || !definition.field(c"gasProfile").is_null()
                        || !definition.field(c"defaultProps").field(c"fuel").is_null()
                        || !item.field(c"props").field(c"fuel").is_null()
                        || !cabinet_spec(lib, item).is_null()))
        };
        if include {
            h = stamp_fields(
                h,
                item,
                &[
                    c"id",
                    c"catalogId",
                    c"levelId",
                    c"x",
                    c"y",
                    c"rotation",
                    c"width",
                    c"depth",
                    c"height",
                    c"elevation",
                    c"mirrored",
                    c"props",
                ],
            );
        }
    }
    CString::new(format!("c-{h:016x}")).unwrap()
}

fn generate(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: &CStr,
    hvac: bool,
    opts: PlanRef<'_>,
) -> Option<json::Owned> {
    let floor = plan.field(c"levels").find_id(level);
    if floor.is_null() {
        return None;
    }
    let ports = level_ports(lib, plan, level)?;
    let mut net = Network {
        map: read_walls(plan, level)?,
        lib,
        plan,
        level: floor,
        ports: &ports,
        opts,
        runs: json::Owned::empty_array(),
    };
    if net.map.limit {
        return None;
    }
    if hvac {
        ventilation(&mut net);
    } else {
        let route = if opts.is(c"route", c"ceiling") {
            c"ceiling"
        } else {
            c"joists"
        };
        if opts.option(c"supply", true) {
            water_supply(&mut net, route);
        }
        if opts.option(c"drains", true) {
            drainage(&mut net);
        }
        if opts.option(c"gas", true) {
            gas_supply(&mut net, route);
        }
    }
    (!net.map.limit).then_some(net.runs)
}

fn auto_run(lib: PlanRef<'_>, run: PlanRef<'_>, level: &CStr, hvac: bool) -> bool {
    run.flag(c"auto")
        && run.is(c"levelId", level)
        && run_definition(lib, run).is(c"family", if hvac { c"duct" } else { c"pipe" })
}

fn install_runs(
    lib: PlanRef<'_>,
    plan: &mut PlanEdit<'_>,
    level: &CStr,
    hvac: bool,
    runs: json::Owned,
    replace: bool,
) {
    if plan.view().field(c"mepRuns").kind() == NIL {
        plan.replace(c"mepRuns", json::Owned::empty_array());
    }
    if plan.view().field(c"mepRuns").kind() != ARRAY {
        return;
    }
    if replace {
        for i in (0..plan.view().field(c"mepRuns").count()).rev() {
            if auto_run(lib, plan.view().field(c"mepRuns").at(i), level, hvac) {
                clear_row_bindings(plan, c"mepRuns", i);
                plan.field(c"mepRuns").remove(i);
            }
        }
    }
    plan.field(c"mepRuns").append_rows(runs);
}

fn family(hvac: bool) -> &'static CStr {
    if hvac {
        c"hvac"
    } else {
        c"plumbing"
    }
}

fn accept_routes(
    lib: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    level: &CStr,
    hvac: bool,
    config: json::Owned,
    runs: json::Owned,
) {
    install_runs(
        lib,
        &mut plan,
        level,
        hvac,
        runs,
        config.view().option(c"replace", true),
    );
    let sig = signature(lib, plan.view(), level, hvac);
    if plan.view().field(c"mepAuto").kind() == NIL {
        plan.replace_object(c"mepAuto");
    }
    let mut all = plan.field(c"mepAuto");
    if all.view().field(level).kind() == NIL {
        all.replace_object(level);
    }
    let mut entry = json::Owned::empty_object();
    entry.edit().replace(c"opts", config);
    entry.edit().set_text(c"sig", &sig);
    all.field(level).replace(family(hvac), entry);
}

/// # Safety
/// The drawing must be editable on this thread. The level is a terminated
/// name, and options are null or readable. Both may belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn connect_system(
    p: *mut Json,
    level: *mut i8,
    hvac: bool,
    opts: *mut Json,
) -> bool {
    if level.is_null() {
        return false;
    }
    // SAFETY: snapshot the two inputs before replacing any drawing fields.
    let (lib, level, config) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            CStr::from_ptr(level).to_owned(),
            PlanRef::from_raw(opts)
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object),
        )
    };
    let plan = unsafe { PlanEdit::from_raw(p) };
    let Some(runs) = generate(lib, plan.view(), &level, hvac, config.view()) else {
        return false;
    };
    if runs.view().count() == 0 {
        return false;
    }
    accept_routes(lib, plan, &level, hvac, config, runs);
    true
}

fn refresh_routes(lib: PlanRef<'_>, mut plan: PlanEdit<'_>, migration: bool) {
    let all = plan.view().field(c"mepAuto");
    if !all.is_null() && all.kind() != OBJECT {
        plan.unset(c"mepAuto");
    }
    for i in (0..plan.view().field(c"mepAuto").count()).rev() {
        let state = plan.view().field(c"mepAuto").at(i);
        let Some(level) = state
            .key()
            .filter(|id| {
                state.kind() == OBJECT && !plan.view().field(c"levels").find_id(id).is_null()
            })
            .map(CStr::to_owned)
        else {
            plan.field(c"mepAuto").remove(i);
            continue;
        };
        for hvac in [false, true] {
            let family = family(hvac);
            let entry = plan.view().field(c"mepAuto").at(i).field(family);
            if entry.is_null() {
                continue;
            }
            if entry.kind() != OBJECT
                || !plan
                    .view()
                    .field(c"mepRuns")
                    .children()
                    .any(|r| auto_run(lib, r, &level, hvac))
            {
                plan.field(c"mepAuto").at(i).unset(family);
                continue;
            }
            let sig = signature(lib, plan.view(), &level, hvac);
            if entry.is(c"sig", &sig) {
                continue;
            }
            if !migration {
                let Some(fresh) = generate(lib, plan.view(), &level, hvac, entry.field(c"opts"))
                else {
                    continue;
                };
                let clear = fresh.view().count() == 0;
                install_runs(lib, &mut plan, &level, hvac, fresh, true);
                if clear {
                    plan.field(c"mepAuto").at(i).unset(family);
                    continue;
                }
            }
            plan.field(c"mepAuto")
                .at(i)
                .field(family)
                .set_text(c"sig", &sig);
        }
        if plan.view().field(c"mepAuto").at(i).count() == 0 {
            plan.field(c"mepAuto").remove(i);
        }
    }
    if plan.view().field(c"mepAuto").count() == 0 {
        plan.unset(c"mepAuto");
    }
    follow_ends(lib, &mut plan);
    for i in (0..plan.view().field(c"mepRuns").count()).rev() {
        if plan.view().field(c"mepRuns").at(i).field(c"pts").count() < 2 {
            clear_row_bindings(&mut plan, c"mepRuns", i);
            plan.field(c"mepRuns").remove(i);
        }
    }
}

/// # Safety
/// The drawing is exclusively editable on the scene thread. The active
/// catalog is readable, separate from the drawing and stable until return.
#[no_mangle]
pub unsafe extern "C" fn follow_systems(p: *mut Json, migration: bool) {
    // SAFETY: no host calls or editor callbacks run during the edits.
    unsafe {
        refresh_routes(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            migration,
        )
    };
}

#[derive(Default)]
struct Connections {
    supply: i32,
    returns: i32,
    drains: i32,
    gas: i32,
    existing: i32,
    hvac: bool,
    equipment: bool,
    valve: bool,
    meter: bool,
}

fn stack_row(rows: &mut PlanEdit<'_>, label: &CStr, key: &CStr) {
    let mut row = rows.append_object();
    row.set_text(c"label", label);
    row.set_text(c"id", key);
}

fn connections(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    floor: PlanRef<'_>,
    hvac: bool,
    mut stacks: PlanEdit<'_>,
) -> (Connections, CString) {
    let mut info = Connections {
        hvac,
        ..Default::default()
    };
    stack_row(&mut stacks, c"Automatic (largest drain)", c"auto");
    for item in plan
        .field(c"objects")
        .children()
        .filter(|o| o.is(c"levelId", floor.id()))
    {
        let ports = fixture_ports(lib, plan, item);
        let mut previous = None;
        for tap in &ports {
            if hvac {
                info.supply += i32::from(tap.kind == c"supply-duct");
                info.returns += i32::from(tap.kind == c"return-duct");
                continue;
            }
            match tap.kind.to_bytes() {
                b"gas" => info.gas += 1,
                b"cold" | b"hot" if previous != Some(&tap.key) => {
                    info.supply += 1;
                    previous = Some(&tap.key);
                }
                b"drain" => {
                    info.drains += 1;
                    let prefix = bounded_label(&[catalog_definition(lib, item).text(c"name")], 180);
                    let detail = CString::new(format!(
                        " #{} ({}, {})",
                        info.drains,
                        plan_length_text(plan, tap.point.x),
                        plan_length_text(plan, tap.point.y)
                    ))
                    .unwrap();
                    stack_row(
                        &mut stacks,
                        &bounded_label(&[&prefix, &detail], 359),
                        &tap.key,
                    );
                }
                _ => {}
            }
        }
    }
    info.existing = plan
        .field(c"mepRuns")
        .children()
        .filter(|&r| auto_run(lib, r, floor.id(), hvac))
        .count() as i32;
    let unit = near_unit(lib, plan, floor, if hvac { c"air" } else { c"heater" });
    info.equipment = !unit.is_null();
    info.valve = !hvac && !near_unit(lib, plan, floor, c"mep-main-shutoff").is_null();
    info.meter = !hvac && !near_unit(lib, plan, floor, c"mep-gas-meter").is_null();
    let caption = if info.equipment {
        let name = bounded_label(&[catalog_definition(lib, unit).text(c"name")], 145);
        let floor = plan.field(c"levels").find_id(unit.text(c"levelId"));
        let place = bounded_label(&[floor.text(c"name")], 80);
        bounded_label(&[&name, c" (", &place, c")"], 239)
    } else if hvac {
        c"No furnace or air handler".to_owned()
    } else if info.valve {
        c"Main shutoff only".to_owned()
    } else {
        c"No water heater".to_owned()
    };
    (info, caption)
}

fn route_options(
    plan: PlanRef<'_>,
    level: &CStr,
    info: &Connections,
    stacks: PlanRef<'_>,
) -> json::Owned {
    let mut opts = json::Owned::empty_object();
    let mut draft = opts.edit();
    draft.set_flag(c"supply", true);
    draft.set_flag(c"replace", true);
    draft.set_text(c"route", if info.hvac { c"auto" } else { c"joists" });
    if info.hvac {
        draft.set_flag(c"returns", true);
    } else {
        draft.set_flag(c"drains", true);
        draft.set_flag(c"gas", info.gas > 0);
        draft.set_flag(c"vents", true);
        draft.set_text(c"stack", c"auto");
    }
    draft.merge_from(
        plan.field(c"mepAuto")
            .field(level)
            .field(family(info.hvac))
            .field(c"opts"),
    );
    if !info.hvac && stacks.find_id(draft.view().text(c"stack")).is_null() {
        draft.set_text(c"stack", c"auto");
    }
    if info.existing == 0 {
        draft.set_flag(c"replace", true);
    }
    opts
}

struct RoutePreview {
    stamp: u64,
    runs: Option<Rc<json::Owned>>,
}

struct RouteDialog {
    info: Connections,
    level: CString,
    initial: [bool; 4],
    drawing: *mut Json,
    instance: u32,
    revision: u64,
    floor: i32,
    preview: RefCell<Option<RoutePreview>>,
    dispatch: std::cell::Cell<u64>,
}

impl RouteDialog {
    fn current(&self) -> bool {
        if !on_editor_thread() {
            return false;
        }
        let doc = app().doc.get();
        self.drawing == doc.plan
            && self.instance == doc.instance
            && self.revision == doc.revision
            && self.floor == app().level.get()
    }
    fn update(
        &self,
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        opts: PlanRef<'_>,
    ) -> Option<Rc<json::Owned>> {
        let stamp = stamp_fields(
            0,
            opts,
            &[
                c"supply", c"returns", c"drains", c"vents", c"gas", c"stack", c"route",
            ],
        );
        if let Some(previous) = self.preview.borrow().as_ref().filter(|p| p.stamp == stamp) {
            return previous.runs.clone();
        }
        let runs = generate(lib, plan, &self.level, self.info.hvac, opts).map(Rc::new);
        self.preview.replace(Some(RoutePreview {
            stamp,
            runs: runs.clone(),
        }));
        runs
    }
}

fn route_controls(
    info: &Connections,
    initial: [bool; 4],
    edits: PlanRef<'_>,
) -> [(&'static CStr, bool); 8] {
    let supply = edits.option(c"supply", initial[0]);
    let returns = edits.option(c"returns", initial[1]);
    let drains = edits.option(c"drains", initial[2]);
    let gas = edits.option(c"gas", initial[3]);
    [
        (c"supply", info.supply > 0),
        (c"returns", info.returns > 0),
        (c"drains", info.drains > 0),
        (c"stack", info.drains > 0 && drains),
        (c"vents", info.drains > 0 && drains),
        (c"gas", info.gas > 0),
        (
            c"route",
            (supply && info.supply != 0)
                || (returns && info.returns != 0)
                || (gas && info.gas != 0),
        ),
        (c"replace", info.existing > 0),
    ]
}

unsafe extern "C" fn route_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(d) = InspectorContext::<RouteDialog>::lookup(context) else {
        return;
    };
    // SAFETY: copy the inspector's changes before sending any messages.
    let controls = route_controls(&d.info, d.initial, unsafe { PlanRef::from_raw(changes) });
    let dispatch = d.dispatch.get().wrapping_add(1);
    d.dispatch.set(dispatch);
    for (field, enabled) in controls {
        if !d.current()
            || dispatch != d.dispatch.get()
            || InspectorContext::<RouteDialog>::lookup(context).is_none()
        {
            break;
        }
        // SAFETY: the inspector resolves the live window on every call.
        unsafe { enable_inspector_field(h, field.as_ptr().cast_mut(), enabled) };
    }
}

fn route_issue(
    info: &Connections,
    options: PlanRef<'_>,
    runs: Option<PlanRef<'_>>,
) -> Option<&'static [u16]> {
    let Some(runs) = runs else {
        return Some(wide_str!("This floor is too complex for automatic routing. Try a smaller floor or draw the runs manually."));
    };
    if info.hvac && !info.equipment {
        return Some(wide_str!("Place a furnace or air handler from Mechanical > HVAC before connecting the registers."));
    }
    if runs.count() == 0 {
        if !info.hvac
            && info.supply != 0
            && options.flag(c"supply")
            && !info.equipment
            && !info.valve
        {
            return Some(wide_str!(
                "Place a water heater or main shutoff valve for the supply lines."
            ));
        }
        return Some(wide_str!(
            "No routes to draw. Choose a system that has fixtures on this floor."
        ));
    }
    None
}

fn route_summary(
    plan: PlanRef<'_>,
    runs: PlanRef<'_>,
    options: PlanRef<'_>,
    info: &Connections,
) -> Vec<u16> {
    use std::fmt::Write;
    let services = [
        (c"hot", "Hot water"),
        (c"cold", "Cold water"),
        (c"drain", "Drains"),
        (c"vent", "Vents"),
        (c"gas", "Gas"),
        (c"supply-duct", "Supply"),
        (c"return-duct", "Return"),
    ];
    let mut lengths = [0.; 7];
    for run in runs.children() {
        if let Some(index) = services.iter().position(|&(kind, _)| run.is(c"kind", kind)) {
            let pts = run.field(c"pts");
            lengths[index] +=
                terrain::path_length(pts.count() as usize, false, |i| pts.at(i as i32).xy());
        }
    }
    let mut note = format!("{} proposed runs", runs.count());
    if info.existing != 0 {
        let action = if options.flag(c"replace") {
            "replace"
        } else {
            "keep"
        };
        let _ = write!(note, " ({action} {} existing)", info.existing);
    }
    for ((_, name), length) in services.into_iter().zip(lengths) {
        if length > 0. {
            let _ = write!(note, "\n{name}   {}", plan_length_text(plan, length));
        }
    }
    if !info.hvac && info.supply != 0 && options.flag(c"supply") && !info.equipment {
        note.push_str(if info.valve {
            "\nNo heater. Cold water only."
        } else {
            "\nNo heater or valve. Supply omitted."
        });
    }
    if info.gas != 0 && options.flag(c"gas") && !info.meter {
        note.push_str("\nGas enters at the nearest outside wall.");
    }
    note.encode_utf16().chain([0]).collect()
}

unsafe extern "C" fn route_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    opts: *mut Json,
    context: *mut c_void,
) {
    let Some(d) = InspectorContext::<RouteDialog>::lookup(context).filter(|d| d.current()) else {
        return;
    };
    // SAFETY: the current inspector lends its draft and the editor is
    // guarded while we build the independent preview and its caption.
    let (runs, mut lines, error) = unsafe {
        let plan = PlanRef::from_raw(plan());
        let options = PlanRef::from_raw(opts);
        let runs = d.update(PlanRef::from_raw(scene_library().data), plan, options);
        let rows = runs.as_ref().map(|r| r.view());
        let issue = route_issue(&d.info, options, rows);
        let lines = if let Some(issue) = issue {
            issue.to_vec()
        } else {
            route_summary(plan, rows.unwrap_or(PlanRef::empty()), options, &d.info)
        };
        (runs, lines, issue.is_some())
    };
    // SAFETY: the inspector lends this DC on its drawing thread. Keep
    // the saved level and displayed tree alive through nested paints.
    let Some(_save) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    unsafe {
        theme_fill(dc, &mut r, ui_colors().field);
        SetBkMode(dc, 1);
        SetTextColor(dc, ui_colors().text);
        if error {
            InflateRect(&mut r, -10, -10);
            DrawTextW(dc, lines.as_mut_ptr(), -1, &mut r, 1 | 2048 | 16);
        } else if let Some(runs) = runs {
            let mut note = r;
            InflateRect(&mut note, -6, -6);
            let h = DrawTextW(dc, lines.as_mut_ptr(), -1, &mut note, 1024 | 16 | 2048);
            note.top = (r.top + 3).max(r.bottom - 6 - h);
            note.right = r.right - 6;
            note.bottom = r.bottom - 6;
            DrawTextW(dc, lines.as_mut_ptr(), -1, &mut note, 1 | 16 | 2048);
            r.bottom = note.top - 6;
            if d.current() {
                draw_run_example(dc, r, runs.as_ptr().cast_mut());
            }
        }
    }
}

fn route_setting(path: &'static CStr, label: &'static [u16], kind: i32) -> Setting {
    Setting {
        page: wide_ptr!("Connections"),
        path: path.as_ptr().cast_mut(),
        label: label.as_ptr().cast_mut(),
        type_: kind,
        initial: if kind == CHECK_BOX { 1. } else { 0. },
        ..Setting::EMPTY
    }
}

/// # Safety
/// Run on the owning editor thread with the active plan and library live.
/// The inspector returns synchronously and owns no form data afterwards.
#[no_mangle]
pub unsafe extern "C" fn connect_dialog(hvac: bool) {
    if !on_editor_thread() {
        return;
    }
    let _guard = EditorGuard::enter();
    let doc = app().doc.get();
    let mut stacks = json::Owned::empty_array();
    let mut floor_name = [0u16; 256];
    // SAFETY: read the active document before any UI calls. Only owned
    // data and identity values survive the modal inspector.
    let (info, equipment, level, mut opts) = unsafe {
        let lib = PlanRef::from_raw(scene_library().data);
        let drawing = PlanRef::from_raw(plan());
        let floor = PlanRef::from_raw(floor_data());
        let (info, equipment) = connections(lib, drawing, floor, hvac, stacks.edit());
        let opts = route_options(drawing, floor.id(), &info, stacks.view());
        write_wide(&mut floor_name, floor.text(c"name"));
        (info, equipment, floor.id().to_owned(), opts)
    };
    let caption: &[u16] = if hvac {
        wide_str!("Connect Registers")
    } else {
        wide_str!("Connect Fixtures")
    };
    if info.supply == 0 && info.returns == 0 && info.drains == 0 && info.gas == 0 {
        let reason = if hvac {
            wide_ptr!("No registers on this floor. Place a supply register or return grille and a furnace or air handler first.")
        } else {
            wide_ptr!("No fixtures on this floor. Place plumbing fixtures or gas appliances first.")
        };
        // SAFETY: prompt uses static terminated strings.
        unsafe { native_prompt(app().main.get(), reason, caption.as_ptr().cast_mut(), 64) };
        return;
    }
    let devices = CString::new(if hvac {
        format!("{} supply, {} return", info.supply, info.returns)
    } else {
        format!(
            "{} supply, {} drain, {} gas",
            info.supply, info.drains, info.gas
        )
    })
    .unwrap();
    let mut fields = Vec::with_capacity(9);
    let mut summary = route_setting(
        c"_devices",
        if hvac {
            wide_str!("Registers")
        } else {
            wide_str!("Connections")
        },
        READ_FIELD,
    );
    summary.options = devices.as_ptr().cast_mut();
    fields.push(summary);
    let mut source = route_setting(
        c"_equipment",
        if hvac {
            wide_str!("Equipment")
        } else {
            wide_str!("Water heater")
        },
        READ_FIELD,
    );
    source.options = equipment.as_ptr().cast_mut();
    fields.push(source);
    fields.push(route_setting(
        c"supply",
        if hvac {
            wide_str!("Supply ducts")
        } else {
            wide_str!("Hot and cold water")
        },
        CHECK_BOX,
    ));
    if hvac {
        fields.push(route_setting(
            c"returns",
            wide_str!("Return ducts"),
            CHECK_BOX,
        ));
    } else {
        fields.push(route_setting(
            c"drains",
            wide_str!("Drain and waste lines"),
            CHECK_BOX,
        ));
        fields.push(route_setting(
            c"vents",
            wide_str!("Vents to main stack"),
            CHECK_BOX,
        ));
        let mut stack = route_setting(c"stack", wide_str!("Main stack"), CHOICE);
        stack.items = stacks.as_mut_ptr();
        fields.push(stack);
        fields.push(route_setting(
            c"gas",
            if info.meter {
                wide_str!("Gas from the meter")
            } else {
                wide_str!("Gas from outside wall")
            },
            CHECK_BOX,
        ));
    }
    let mut route = route_setting(
        c"route",
        if hvac {
            wide_str!("Trunks")
        } else {
            wide_str!("Supply and gas runs")
        },
        CHOICE,
    );
    route.options = if hvac {
        c"auto=Automatic|joists=Floor joists|ceiling=Ceiling"
    } else {
        c"joists=Floor joists|ceiling=Ceiling"
    }
    .as_ptr()
    .cast_mut();
    fields.push(route);
    fields.push(route_setting(
        c"replace",
        wide_str!("Replace automatic runs"),
        CHECK_BOX,
    ));
    let mut title = wide_content(caption).to_vec();
    title.extend(" (".encode_utf16());
    title.extend_from_slice(wide_content(&floor_name));
    title.extend([b')' as u16, 0]);
    let initial = [c"supply", c"returns", c"drains", c"gas"].map(|key| opts.view().flag(key));
    let dialog = Rc::new(RouteDialog {
        info,
        level,
        initial,
        drawing: doc.plan,
        instance: doc.instance,
        revision: doc.revision,
        floor: app().level.get(),
        preview: RefCell::new(None),
        dispatch: std::cell::Cell::new(0),
    });
    let Some(registration) = InspectorContext::register(dialog.clone()) else {
        return;
    };
    let mut ui = Inspector {
        title: title.as_mut_ptr(),
        target: opts.as_mut_ptr(),
        fields: fields.as_mut_ptr(),
        count: fields.len() as i32,
        diagram: Some(route_diagram),
        context: registration.token(),
        on_edit: Some(route_fields),
        ..Default::default()
    };
    // SAFETY: the fields, labels, choices and target stay live through
    // the synchronous call. Unregister before dispatching any other UI.
    let accepted = unsafe { inspect_settings(&mut ui) };
    std::mem::drop(registration);
    if !accepted || !dialog.current() {
        return;
    }
    // SAFETY: the document is still current and the update does not pump messages.
    let runs = unsafe {
        dialog.update(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            opts.view(),
        )
    };
    if let Some(issue) = route_issue(&dialog.info, opts.view(), runs.as_ref().map(|r| r.view())) {
        unsafe { notice(issue.as_ptr().cast_mut()) };
        return;
    }
    dialog.preview.take();
    let Some(runs) = runs.and_then(|tree| Rc::try_unwrap(tree).ok()) else {
        return;
    };
    let count = runs.view().count();
    // SAFETY: after selection notifications, verify the document again
    // before borrowing the drawing for an exclusive, callback-free edit.
    unsafe { select_one(null_mut()) };
    if !dialog.current() {
        return;
    }
    unsafe {
        accept_routes(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
            &dialog.level,
            hvac,
            opts,
            runs,
        );
        changed(true);
    }
    let window = app().status.get();
    if !window.is_null() {
        let kind = if hvac { "duct" } else { "pipe" };
        let mut message: Vec<_> = format!("Added {count} {kind} runs on this floor.")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: the current status control copies this terminated text.
        unsafe { SetWindowTextW(window, message.as_mut_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_keys_positions_and_gas_equipment_survive_the_source_edit() {
        let lib = json::Owned::from_bytes(br#"{"items":{"wh":{"mep":{"role":"water-heater"}}}}"#)
            .unwrap();
        let mut item = json::Owned::from_bytes(
            br#"{"id":"h","catalogId":"wh","width":24,"depth":24,
            "height":50,"x":100,"y":30,"mirrored":true,"props":{"fuel":"PROPANE"}}"#,
        )
        .unwrap();
        let ports = fixture_ports(lib.view(), PlanRef::empty(), item.view());
        item.edit().set_text(c"id", c"other");
        assert_eq!(ports.len(), 3);
        assert_eq!(ports[0].id.as_c_str(), c"h|gas");
        assert!(ports[0].equipment);
        assert_eq!(ports[1].id.as_c_str(), c"h|wh-hot");
        assert!(ports[1].point.x < ports[2].point.x);
        assert_eq!(ports[1].rise, 45.);
    }

    #[test]
    fn following_connections_drops_missing_or_mismatched_endpoints() {
        let lib = json::Owned::from_bytes(
            br#"{"items":{"f":{"fixtureProfile":{"cold":true}}},
            "mep":{"kinds":{"cold":{"system":"cold"},"hot":{"system":"hot"}}}}"#,
        )
        .unwrap();
        let mut drawing=json::Owned::from_bytes(br#"{"objects":[{"id":"s","catalogId":"f","levelId":"L","x":6,"y":10}],
          "mepRuns":[{"kind":"cold","levelId":"L","startAt":"s|cold","endAt":"missing",
            "pts":[{"x":0,"y":0},{"x":30,"y":0}]},
            {"kind":"hot","levelId":"L","startAt":"s|cold"},{"kind":"cold","levelId":"B","startAt":"s|cold"}]}"#).unwrap();
        follow_ends(lib.view(), &mut drawing.edit());
        let runs = drawing.view().field(c"mepRuns");
        assert!(runs.at(0).is(c"startAt", c"s|cold"));
        assert_eq!(runs.at(0).field(c"pts").count(), 3);
        assert!(runs.at(0).field(c"endAt").is_null());
        assert!((1..3).all(|i| runs.at(i).field(c"startAt").is_null()));
    }

    #[test]
    fn route_summary_preserves_order_and_fallback_messages() {
        let opts =
            json::Owned::from_bytes(br#"{"supply":true,"gas":true,"replace":false}"#).unwrap();
        let runs = json::Owned::from_bytes(
            br#"[{"kind":"gas","pts":[{"x":0},{"x":12}]},
            {"kind":"cold","pts":[{"x":0},{"x":18}]}]"#,
        )
        .unwrap();
        let info = Connections {
            supply: 2,
            gas: 1,
            valve: true,
            existing: 3,
            ..Default::default()
        };
        let summary = route_summary(PlanRef::empty(), runs.view(), opts.view(), &info);
        assert_eq!(summary.last(), Some(&0));
        let text = String::from_utf16(wide_content(&summary)).unwrap();
        assert!(text.starts_with("2 proposed runs (keep 3 existing)\nCold water   "));
        assert!(text.contains("\nGas   "));
        assert!(text
            .ends_with("\nNo heater. Cold water only.\nGas enters at the nearest outside wall."));
    }

    #[test]
    fn a_route_over_the_port_limit_stops_before_drawing_changes() {
        let lib = json::Owned::from_bytes(br#"{"items":{"f":{"fixtureProfile":{"cold":true}}}}"#)
            .unwrap();
        let mut plan = json::Owned::from_bytes(br#"{"objects":[],"levels":[{"id":"L"}]}"#).unwrap();
        let mut objects = plan.edit().into_field(c"objects");
        for _ in 0..4097 {
            let mut item = objects.append_object();
            item.set_text(c"levelId", c"L");
            item.set_text(c"catalogId", c"f");
        }
        let stamp = plan.view().stamp(0);
        assert!(generate(lib.view(), plan.view(), c"L", false, PlanRef::empty()).is_none());
        assert_eq!(plan.view().stamp(0), stamp);
    }

    fn wall(a: V, b: V, exterior: bool) -> RouteWall {
        RouteWall {
            a,
            b,
            out: v(0.0, -1.0),
            half: 2.0,
            exterior,
        }
    }

    fn map(walls: Vec<RouteWall>, budget: u64) -> WallMap {
        let mut map = WallMap {
            budget,
            ..Default::default()
        };
        map.read(walls);
        map
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn number_order_treats_signed_zeros_and_unordered_pairs_as_equal() {
        assert_eq!(number_order(1.0, 2.0), Ordering::Less);
        assert_eq!(number_order(2.0, 1.0), Ordering::Greater);
        assert_eq!(number_order(-0.0, 0.0), Ordering::Equal);
        assert_eq!(number_order(f64::NAN, 1.0), Ordering::Equal);
        assert_eq!(number_order(1.0, f64::NAN), Ordering::Equal);
    }

    #[test]
    fn collinear_walls_share_a_line_with_sorted_spans() {
        let walls = vec![
            wall(v(200.0, 0.0), v(300.0, 0.0), true),
            wall(v(100.0, 0.0), v(0.0, 0.0), false),
            // Too short, diagonal and vertical walls do not join the line.
            wall(v(0.0, 0.0), v(6.0, 0.0), false),
            wall(v(0.0, 0.0), v(50.0, 50.0), false),
            wall(v(0.0, 0.0), v(0.0, 120.0), false),
        ];
        let lines = group_lines(&walls, false);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(near(line.base, 0.0) && near(line.half, 2.0));
        assert!(near(line.ext, 100.0) && near(line.in_, 100.0));
        assert_eq!(line.side, -1);
        let spans: Vec<(f64, f64)> = line.segments.iter().map(|s| (s.lo, s.hi)).collect();
        assert_eq!(spans, [(0.0, 100.0), (200.0, 300.0)]);
        assert!(near(line.coverage(50.0, 250.0), 100.0));
        assert!(near(line.coverage(100.0, 200.0), 0.0));
        assert!(near(line.coverage(250.0, 50.0), 0.0));

        let upright = group_lines(&walls, true);
        assert_eq!(upright.len(), 1);
        assert!(near(upright[0].in_, 120.0));
    }

    #[test]
    fn crossings_count_walls_and_stop_at_the_budget() {
        let walls = vec![
            wall(v(50.0, -50.0), v(50.0, 50.0), false),
            wall(v(80.0, -50.0), v(80.0, 50.0), false),
            wall(v(0.0, 90.0), v(100.0, 90.0), false),
        ];
        let mut m = map(walls.clone(), 7);
        assert_eq!(m.crossings(v(0.0, 0.0), v(100.0, 0.0)), 2);
        assert_eq!(m.crossings(v(0.0, 0.0), v(60.0, 0.0)), 1);
        // A leg shorter than half an inch is free.
        assert_eq!(m.crossings(v(0.0, 0.0), v(0.25, 0.0)), 0);
        assert_eq!(m.budget, 1);
        assert!(!m.limit);
        assert_eq!(m.crossings(v(0.0, 0.0), v(100.0, 0.0)), 0);
        assert!(m.limit);
        assert_eq!(m.budget, 1);
    }

    #[test]
    fn open_floor_trunk_runs_through_the_median() {
        let mut m = map(Vec::new(), 1000);
        let targets = [v(100.0, 0.0), v(200.0, 0.0)];
        let t = m.choose_trunk(v(0.0, 0.0), &targets, 6.0);
        assert!(t.vertical);
        assert_eq!(t.side, 0);
        assert!(near(t.base, 100.0) && near(t.half, 0.0));
        assert!(near(trunk_at(t, 6.0, -3.0), 97.0));
        let beside = Trunk {
            side: -1,
            half: 2.0,
            ..t
        };
        assert!(near(trunk_at(beside, 6.0, -3.0), 92.0));
    }

    #[test]
    fn trunk_follows_an_interior_wall() {
        let mut m = map(vec![wall(v(0.0, 40.0), v(400.0, 40.0), false)], 1_000_000);
        let targets = [v(100.0, 60.0), v(200.0, 62.0), v(300.0, 58.0)];
        let t = m.choose_trunk(v(0.0, 60.0), &targets, 6.0);
        assert!(!t.vertical);
        assert_eq!(t.side, 1);
        assert!(near(t.base, 40.0) && near(t.half, 2.0));
        assert!(!m.limit);
    }

    #[test]
    fn occupied_legs_ignore_the_one_being_placed() {
        let legs = [10.0, 20.0];
        let avoid = [30.0];
        let used = LegSet {
            leg: &legs,
            avoid: &avoid,
            index: 0,
        };
        assert!(!used.occupied(10.0, 1.0, false));
        assert!(used.occupied(20.5, 1.0, false));
        assert!(!used.occupied(20.5, 1.0, true));
        assert!(used.occupied(30.5, 1.0, true));
        assert!(!LegSet::default().occupied(0.0, 1.0, false));
    }

    #[test]
    fn inlet_blocks_a_path_that_passes_over_it() {
        let path = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0)];
        assert!(crosses_inlet(&path, v(5.0, 0.5)));
        assert!(!crosses_inlet(&path, v(5.0, 3.0)));
        // Touching the inlet at the first point is the connection itself.
        assert!(!crosses_inlet(&path, v(0.0, 0.0)));
    }

    #[test]
    fn route_lays_a_header_and_one_branch_per_target() {
        let mut m = map(Vec::new(), 1_000_000);
        let source = v(0.0, 0.0);
        let targets = [v(100.0, 40.0), v(200.0, -30.0), v(300.0, 40.0)];
        let spec = Service {
            kind: c"cold",
            route: c"joists",
            gap: 6.0,
            shift: 3.0,
            ..Default::default()
        };
        let line = m.choose_trunk(source, &targets, spec.gap);
        let mut laid: Vec<(Vec<V>, Option<usize>, bool)> = Vec::new();
        let legs = m.route(
            &spec,
            source,
            &targets,
            line,
            &[],
            &mut |path, branch, feed| laid.push((path.to_vec(), branch, feed)),
        );
        assert_eq!(legs.len(), targets.len());
        assert!(!m.limit);
        let (first, branch, feed) = &laid[0];
        assert!(branch.is_none() && *feed);
        assert!(near(first[0].x, source.x) && near(first[0].y, source.y));
        let branches: Vec<_> = laid.iter().filter(|(_, b, _)| b.is_some()).collect();
        assert_eq!(branches.len(), targets.len());
        for (i, (path, branch, feed)) in branches.iter().enumerate() {
            assert_eq!(*branch, Some(i));
            assert!(!feed);
            assert_eq!(path.len(), 4);
            assert!(near(path[3].x, targets[i].x) && near(path[3].y, targets[i].y));
        }
        // Every leg is parallel to an axis.
        for (path, _, _) in &laid {
            for leg in path.windows(2) {
                assert!(near(leg[0].x, leg[1].x) || near(leg[0].y, leg[1].y));
            }
        }
    }

    #[test]
    fn route_does_nothing_without_targets_or_budget() {
        let spec = Service::default();
        let mut calls = 0;
        let mut m = map(Vec::new(), 10);
        let legs = m.route(
            &spec,
            v(0.0, 0.0),
            &[],
            Trunk::default(),
            &[],
            &mut |_, _, _| calls += 1,
        );
        assert!(legs.is_empty());
        m.limit = true;
        let legs = m.route(
            &spec,
            v(0.0, 0.0),
            &[v(10.0, 10.0)],
            Trunk::default(),
            &[],
            &mut |_, _, _| calls += 1,
        );
        assert!(legs.is_empty());
        assert_eq!(calls, 0);
    }

    #[test]
    fn gas_enters_through_the_nearest_exterior_wall() {
        let m = map(
            vec![
                wall(v(0.0, 0.0), v(100.0, 0.0), true),
                wall(v(0.0, 20.0), v(100.0, 20.0), false),
            ],
            0,
        );
        let q = m.service_entry(v(50.0, 30.0));
        // Two inches inside the wall face, opposite its outward normal.
        assert!(near(q.x, 50.0) && near(q.y, 4.0));
        let none = map(Vec::new(), 0).service_entry(v(7.0, 8.0));
        assert!(near(none.x, 7.0) && near(none.y, 8.0));
    }
}
