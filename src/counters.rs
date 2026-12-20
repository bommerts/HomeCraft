//! Countertops, fillers and backsplashes derived from a cabinet layout.
//!
//! Everything is built in owned Rust buffers. `Run::finish` copies the results
//! to CRT memory once, because native callers hold a `Kitchen` and release it
//! through `free_kitchen`. Plan lookups shared with other modules still take
//! raw nodes, so the functions that call them remain unsafe.

use crate::*;
use std::collections::HashSet;
use std::ffi::{CStr, CString};

const UNIT_LIMIT: usize = 4096;
const SPLASH_LIMIT: usize = 16384;
const EDGE_LIMIT: usize = 16384;
/// Room for a surface key, including its terminator.
const KEY_SIZE: usize = 768;

/// One footprint under a countertop: a cabinet, a filler or a bridged appliance.
struct Unit<'a> {
    c: Cabinet,
    fp: Footprint,
    box_: Bounds,
    root: usize,
    /// One bit for each side which touches a neighbor.
    shared: u32,
    bridge: bool,
    filler: bool,
    bottom: f64,
    thickness: f64,
    material: &'a CStr,
}

#[derive(Copy, Clone, Default)]
struct Edge {
    a: V,
    b: V,
    u: V,
    n: V,
    owner: *mut Json,
    wall: *mut Json,
    offset: f64,
    splash: bool,
    exposed: bool,
}

/// The part of a backsplash hidden or limited by a wall cabinet or opening.
#[derive(Copy, Clone)]
struct Span {
    lo: f64,
    hi: f64,
    height: f64,
    replace: bool,
}

#[derive(Debug, PartialEq)]
struct Contact {
    a: u32,
    b: u32,
    joined: bool,
}

struct Run<'a> {
    plan: *mut Json,
    level: *mut Json,
    parts: Vec<Unit<'a>>,
    root: usize,
    /// Each top with the index of its first cell.
    tops: Vec<(Counter, usize)>,
    splash: Vec<Splash>,
    fill: Vec<Filler>,
    cells: Vec<CounterCell>,
    limited: bool,
}

impl Run<'_> {
    fn new(plan: *mut Json, level: *mut Json) -> Self {
        Self {
            plan,
            level,
            parts: Vec::new(),
            root: 0,
            tops: Vec::new(),
            splash: Vec::new(),
            fill: Vec::new(),
            cells: Vec::new(),
            limited: false,
        }
    }

    /// Hand the results to the native caller, who releases them.
    fn finish(self) -> Kitchen {
        let cells = crt_copy(&self.cells);
        let tops: Vec<Counter> = self
            .tops
            .iter()
            .map(|&(top, start)| Counter {
                cells: if top.ncells > 0 {
                    cells.wrapping_add(start)
                } else {
                    null_mut()
                },
                ..top
            })
            .collect();
        Kitchen {
            tops: crt_copy(&tops),
            splash: crt_copy(&self.splash),
            fill: crt_copy(&self.fill),
            n: tops.len() as i32,
            ns: self.splash.len() as i32,
            nf: self.fill.len() as i32,
            limited: self.limited,
            cells,
            ncells: self.cells.len() as i32,
        }
    }
}

/// Results of `counter_runs`, released at the end of the scope.
struct Runs(Kitchen);

impl Runs {
    /// # Safety
    /// Both nodes must be null or live parts of one plan.
    unsafe fn new(p: *mut Json, level: *mut Json) -> Self {
        Self(counter_runs(p, level))
    }

    fn tops(&self) -> &[Counter] {
        if self.0.n <= 0 {
            return &[];
        }
        // SAFETY: `finish` stored exactly `n` tops, which live until the drop.
        unsafe { std::slice::from_raw_parts(self.0.tops, self.0.n as usize) }
    }
}

/// Emit the edges where a countertop turns down to the floor.
/// # Safety
/// Both arguments and the associated catalog stay readable during this
/// pass. The visitor may only consume its copied geometry.
pub(crate) unsafe fn counter_waterfalls(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    mut visit: impl FnMut(V, V, f64, f64),
) {
    if !plan
        .field(c"countertops")
        .children()
        .any(|item| item.is(c"levelId", level.id()) && item.field(c"waterfall").count() > 0)
    {
        return;
    }
    let runs = unsafe { Runs::new(plan.as_ptr().cast_mut(), level.as_ptr().cast_mut()) };
    for top in runs.tops() {
        if top.waterfall.is_null() {
            continue;
        }
        let ring = unsafe { PlanRef::from_raw(top.outline) };
        let n = ring.count();
        if n <= 0 {
            continue;
        }
        // SAFETY: edge_flags allocates one flag per outline edge. Both
        // arrays belong to this Runs and are only read during the loop.
        let flags = unsafe { std::slice::from_raw_parts(top.waterfall, n as usize) };
        for (i, &on) in flags.iter().enumerate() {
            if on {
                visit(
                    ring.at(i as i32).xy(),
                    ring.at((i as i32 + 1) % n).xy(),
                    top.thickness,
                    top.bottom,
                );
            }
        }
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        // SAFETY: we are the only owner of these results.
        unsafe { free_kitchen(&raw mut self.0) };
    }
}

/// The lookups only read their key, though the C interface takes it as mutable.
const fn key(name: &CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

/// # Safety
/// `s` must be terminated text which stays unchanged during `'a`.
unsafe fn borrowed<'a>(s: *mut i8) -> &'a CStr {
    CStr::from_ptr(s)
}

/// # Safety
/// `list` must be null or a live node which keeps its children meanwhile.
unsafe fn nodes(list: *mut Json) -> impl Iterator<Item = *mut Json> {
    (0..count(list)).map(move |i| unsafe { at(list, i) })
}

fn corners(fp: &Footprint) -> &[V] {
    let n = usize::try_from(fp.n).unwrap_or(0).min(fp.pt.len());
    &fp.pt[..n]
}

fn ring_sides(points: &[V]) -> impl Iterator<Item = (V, V)> + '_ {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&a, &b)| (a, b))
}

fn center_of(pts: PlanRef<'_>) -> V {
    let sum = pts.children().fold(V::default(), |sum, p| add(sum, p.xy()));
    mul(sum, 1.0 / fmax(1.0, f64::from(pts.count())))
}

fn centroid_of(fp: &Footprint) -> V {
    let pts = corners(fp);
    let sum = pts.iter().fold(V::default(), |sum, &p| add(sum, p));
    mul(sum, 1.0 / pts.len() as f64)
}

/// The caller owns the new array.
fn loop_of(points: &[V]) -> *mut Json {
    let ring = node(ARRAY);
    for &p in points {
        // SAFETY: `ring` is a new array and `push` takes ownership of the point.
        unsafe { push(ring, point(p)) };
    }
    ring
}

fn same_level(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    a.is(c"levelId", b.text(c"levelId"))
}

fn is_divider(wall: PlanRef<'_>) -> bool {
    wall.is(c"kind", c"divider")
}

/// Appliances which fit below a countertop, by catalog ID.
fn fits_under(catalog_id: &CStr) -> bool {
    let names: [&[u8]; 7] = [
        b"dishwasher",
        b"under-counter",
        b"undercounter",
        b"wine",
        b"beverage",
        b"compactor",
        b"ice-maker",
    ];
    let id = catalog_id.to_bytes();
    names
        .iter()
        .any(|name| id.windows(name.len()).any(|part| part == *name))
}

unsafe fn bridge_item(o: *mut Json) -> bool {
    let item = PlanRef::from_raw(o);
    cabinet_type(o).is_null()
        && !(item.num(c"height") > 36.0)
        && fits_under(item.text(c"catalogId"))
}

unsafe fn custom_above(p: *mut Json, c: Cabinet) -> bool {
    let center = centroid_of(&cabinet_outline(c, false));
    let owner = PlanRef::from_raw(c.owner);
    nodes(get(p, key(c"countertops"))).any(|o| {
        let top = PlanRef::from_raw(o);
        !top.flag(c"hole") && same_level(top, owner) && in_outline(get(o, key(c"pts")), center)
    })
}

impl<'a> Unit<'a> {
    fn new(
        c: Cabinet,
        fp: Footprint,
        bridge: bool,
        filler: bool,
        material: &'a CStr,
        root: usize,
    ) -> Self {
        let mut box_ = Bounds::default();
        for &p in corners(&fp) {
            grow(&mut box_, p);
        }
        Self {
            c,
            fp,
            box_,
            root,
            shared: 0,
            bridge,
            filler,
            bottom: c.z + c.height,
            thickness: c.thick,
            material,
        }
    }
}

unsafe fn add_unit(r: &mut Run<'_>, c: Cabinet, fp: Footprint, bridge: bool, filler: bool) {
    let index = r.parts.len();
    if index >= UNIT_LIMIT {
        r.limited = true;
        return;
    }
    let material = if bridge {
        c""
    } else {
        // Plan and catalog text does not change while the tops are built.
        borrowed(cabinet_material(r.plan, c.owner, key(c"countertop")))
    };
    r.parts
        .push(Unit::new(c, fp, bridge, filler, material, index));
}

/// Bounds along the axes `u` and `d` through `center`.
fn local_box(center: V, u: V, d: V, pts: &[V]) -> Bounds {
    let mut box_ = Bounds::default();
    for &p in pts {
        let offset = sub(p, center);
        grow(&mut box_, v(dot(offset, u), dot(offset, d)));
    }
    box_
}

/// # Safety
/// The native cabinet holds readable properties and a terminated type.
#[no_mangle]
pub unsafe extern "C" fn filler_box(c: Cabinet) -> bool {
    if c.kind.is_null() || c.island || c.type_.is_null() {
        return false;
    }
    // SAFETY: these borrows end with the immediate filler check.
    unsafe { filler_allowed(CStr::from_ptr(c.type_), PlanRef::from_raw(c.props)) }
}

unsafe fn fits_gap(
    plan: *mut Json,
    a: Cabinet,
    other: *mut Json,
    left: f64,
    right: f64,
    back: f64,
    front: f64,
) -> bool {
    if right - left < 0.01 || right - left > 3.001 || front - back <= 1.0 {
        return false;
    }
    let owner = PlanRef::from_raw(a.owner);
    !nodes(get(plan, key(c"objects"))).any(|o| {
        let item = PlanRef::from_raw(o);
        if o == a.owner || o == other || !same_level(item, owner) {
            return false;
        }
        let low = item.num(c"elevation");
        let high = low + item.num(c"height");
        if fmin(high, a.z + a.height) - fmax(low, a.z) <= 1.0 {
            return false;
        }
        let fp = cabinet_outline(cabinet(plan, o), false);
        let b = local_box(a.center, a.u, a.d, corners(&fp));
        fmin(right, b.hi.x) - fmax(left, b.lo.x) > 0.05
            && fmin(front, b.hi.y) - fmax(back, b.lo.y) > 0.05
    })
}

unsafe fn filler_between(
    r: &mut Run<'_>,
    c: Cabinet,
    other: *mut Json,
    l: f64,
    h: f64,
    y0: f64,
    y1: f64,
) {
    if r.fill.len() >= UNIT_LIMIT {
        r.limited = true;
        return;
    }
    if !fits_gap(r.plan, c, other, l, h, y0, y1) {
        return;
    }
    let pts = [
        cabinet_xy(c, l, y0),
        cabinet_xy(c, h, y0),
        cabinet_xy(c, h, y1),
        cabinet_xy(c, l, y1),
    ];
    let middle = |pts: &[V; 4]| mul(add(pts[0], pts[2]), 0.5);
    let mid = middle(&pts);
    if r.fill.iter().any(|f| {
        dist(mid, middle(&f.pts)) < 0.05
            && fabs(PlanRef::from_raw(f.owner).num(c"elevation") - c.z) < 0.1
    }) {
        return;
    }
    r.fill.push(Filler {
        owner: c.owner,
        other,
        pts,
        width: h - l,
        depth: y1 - y0,
    });
    if c.top && !custom_above(r.plan, c) {
        let mut fp = Footprint {
            n: 4,
            ..Default::default()
        };
        fp.edge[..4].copy_from_slice(&[CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE]);
        // A mirrored cabinet needs the opposite winding.
        let flip = usize::from(cross(c.u, c.d) < 0.0);
        for i in 0..4 {
            fp.pt[i] = pts[i ^ flip];
        }
        add_unit(r, c, fp, false, true);
    }
}

unsafe fn find_fillers(r: &mut Run<'_>, c: Cabinet) {
    if !filler_box(c) {
        return;
    }
    let w = c.width * 0.5;
    let d = c.depth * 0.5;
    let p = r.plan;
    let owner = PlanRef::from_raw(c.owner);
    for o in nodes(get(p, key(c"objects"))) {
        if o == c.owner || !same_level(PlanRef::from_raw(o), owner) || cabinet_type(o).is_null() {
            continue;
        }
        let b = cabinet(p, o);
        if !filler_box(b)
            || b.wall != c.wall
            || fabs(c.z - b.z) > 0.1
            || fabs(c.height - b.height) > 0.1
        {
            continue;
        }
        let fp = cabinet_outline(b, false);
        let limits = local_box(c.center, c.u, c.d, corners(&fp));
        let back = fmax(-d, limits.lo.y);
        let front = fmin(d, limits.hi.y);
        let align = dot(c.d, b.d);
        if align > 0.9999 && fabs(limits.hi.y - d) <= 0.5 {
            filler_between(r, c, o, w, limits.lo.x, back, front);
            filler_between(r, c, o, limits.hi.x, -w, back, front);
        } else if fabs(align) < 0.0001 && front - back > 1.0 {
            if dot(b.d, c.u) > 0.0 {
                filler_between(r, c, o, limits.hi.x, -w, -d, d);
            } else {
                filler_between(r, c, o, w, limits.lo.x, -d, d);
            }
        }
    }
    let walls = get(p, key(c"walls"));
    let mut gaps = [f64::INFINITY; 2];
    for o in nodes(walls) {
        let wall = PlanRef::from_raw(o);
        if !same_level(wall, owner) || is_divider(wall) {
            continue;
        }
        let b = local_box(c.center, c.u, c.d, &wall_outline(walls, o));
        if fmin(d, b.hi.y) - fmax(-d, b.lo.y) <= 1.0 {
            continue;
        }
        for (gap, x) in gaps.iter_mut().zip([-w - b.hi.x, b.lo.x - w]) {
            if x > 0.001 && x <= 3.001 {
                *gap = fmin(*gap, x);
            }
        }
    }
    let [left, right] = gaps;
    if left.is_finite() {
        filler_between(r, c, null_mut(), -w - left, -w, -d, d);
    }
    if right.is_finite() {
        filler_between(r, c, null_mut(), w, w + right, -d, d);
    }
}

unsafe fn wall_outline(walls: *mut Json, wall: *mut Json) -> [V; 4] {
    let mut pts = [V::default(); 4];
    outline(walls, wall, pts.as_mut_ptr());
    pts
}

fn group_of(parts: &mut [Unit<'_>], mut index: usize) -> usize {
    while parts[index].root != index {
        parts[index].root = parts[parts[index].root].root;
        index = parts[index].root;
    }
    index
}

fn same_surface(a: &Unit<'_>, b: &Unit<'_>) -> bool {
    !(fabs(a.bottom - b.bottom) > 0.1 || fabs(a.thickness - b.thickness) > 0.01)
        && a.material == b.material
}

/// Find the sides two units share. They join along at least an inch.
fn shared_edge(a: &Unit<'_>, b: &Unit<'_>) -> Contact {
    let mut contact = Contact {
        a: 0,
        b: 0,
        joined: false,
    };
    if (a.bridge || a.filler) && (b.bridge || b.filler) {
        return contact;
    }
    if a.bridge || b.bridge {
        let (bridge, cabinet) = if a.bridge { (a, b) } else { (b, a) };
        if bridge.bottom > cabinet.bottom + 0.5 {
            return contact;
        }
    } else if fabs(a.bottom - b.bottom) >= 0.1
        || fabs(a.thickness - b.thickness) >= 0.01
        || a.material != b.material
    {
        return contact;
    }
    if a.box_.hi.x < b.box_.lo.x - 0.001
        || b.box_.hi.x < a.box_.lo.x - 0.001
        || a.box_.hi.y < b.box_.lo.y - 0.001
        || b.box_.hi.y < a.box_.lo.y - 0.001
    {
        return contact;
    }
    for (i, (x, next)) in ring_sides(corners(&a.fp)).enumerate() {
        let d = sub(next, x);
        let u = unit(d);
        for (j, (start, end)) in ring_sides(corners(&b.fp)).enumerate() {
            let q = sub(start, x);
            let t = sub(end, x);
            if fabs(cross(q, u)) > 0.001 || fabs(cross(t, u)) > 0.001 {
                continue;
            }
            let overlap = fmin(length(d), dot(q, u)) - fmax(0.0, dot(t, u));
            if overlap >= 0.5 {
                contact.a |= 1 << i;
                contact.b |= 1 << j;
            }
            contact.joined |= overlap >= 0.999;
        }
    }
    contact
}

/// Group touching units. Cabinets join first so that an appliance bridges whole
/// runs. Afterwards every unit names the root of its group directly.
fn join_units(parts: &mut [Unit<'_>]) {
    for bridges in [false, true] {
        for i in 0..parts.len() {
            for j in 0..i {
                if (parts[i].bridge || parts[j].bridge) != bridges {
                    continue;
                }
                let contact = shared_edge(&parts[i], &parts[j]);
                parts[i].shared |= contact.a;
                parts[j].shared |= contact.b;
                if !contact.joined {
                    continue;
                }
                let x = group_of(parts, i);
                let y = group_of(parts, j);
                if x == y {
                    continue;
                }
                let (left, right) = (&parts[x], &parts[y]);
                if !left.bridge && !right.bridge && !same_surface(left, right) {
                    continue;
                }
                if right.bridge {
                    parts[y].root = x;
                } else {
                    parts[x].root = y;
                }
            }
        }
    }
    for i in 0..parts.len() {
        parts[i].root = group_of(parts, i);
    }
}

/// # Safety
/// Materials must be terminated text.
unsafe fn add_splash_piece(r: &mut Run<'_>, s: Splash) {
    if r.splash.len() >= SPLASH_LIMIT {
        r.limited = true;
        return;
    }
    if let Some(last) = r.splash.last_mut() {
        if last.owner == s.owner
            && dist(last.b, s.a) < 0.001
            && dot(last.n, s.n) > 0.9999
            && fabs(last.top - s.top) < 1e-05
            && fabs(last.bottom - s.bottom) < 1e-05
            && borrowed(last.material) == borrowed(s.material)
        {
            last.b = s.b;
            return;
        }
    }
    r.splash.push(s);
}

/// Clip to the panel. Anything under half an inch has no effect.
fn clip_span(len: f64, lo: f64, hi: f64, height: f64, replace: bool) -> Option<Span> {
    let lo = fmax(0.0, lo);
    let hi = fmin(len, hi);
    if hi - lo < 0.5 {
        return None;
    }
    Some(Span {
        lo,
        hi,
        height,
        replace,
    })
}

/// Cut a panel where its height may change. Returns each start, end and height.
fn splash_bands(len: f64, height: f64, spans: &[Span]) -> Vec<(f64, f64, f64)> {
    let mut cuts = Vec::with_capacity(2 * spans.len() + 2);
    cuts.extend([0.0, len]);
    cuts.extend(spans.iter().flat_map(|s| [s.lo, s.hi]));
    cuts.sort_unstable_by(|&a, &b| ascending(a, b));
    let mut bands = Vec::new();
    for pair in cuts.windows(2) {
        let (t0, t1) = (pair[0], pair[1]);
        if t1 - t0 < 0.05 {
            continue;
        }
        let mid = (t0 + t1) * 0.5;
        let lowest = |replace: bool| {
            spans
                .iter()
                .filter(|s| s.replace == replace && mid >= s.lo && mid <= s.hi)
                .fold(f64::INFINITY, |low, s| fmin(low, s.height))
        };
        let replacement = lowest(true);
        let full = if replacement.is_finite() {
            replacement
        } else {
            height
        };
        let top = fmin(full, lowest(false));
        if top >= 0.25 {
            bands.push((t0, t1, top));
        }
    }
    bands
}

unsafe fn setting_number(p: *mut Json, o: *mut Json, name: &CStr, fallback: f64) -> f64 {
    let value = cabinet_setting(p, o, key(name));
    if value.is_null() {
        fallback
    } else {
        (*value).number
    }
}

unsafe fn split_splash(r: &mut Run<'_>, counter: &Counter, edge: &Edge) {
    let p = r.plan;
    let o = edge.owner;
    let (a, b) = (edge.a, edge.b);
    let style = borrowed(str(cabinet_setting(p, o, key(c"backsplash"))));
    let len = dist(a, b);
    let z = counter.bottom + counter.thickness;
    if len < 0.5 || style == c"none" {
        return;
    }
    let full = style == c"full";
    let h = if full {
        18.0
    } else {
        clamp(setting_number(p, o, c"backsplashHeight", 4.0), 0.25, 120.0)
    };
    let u = unit(sub(b, a));
    let mut spans = Vec::new();
    let owner = PlanRef::from_raw(o);
    for obj in nodes(get(p, key(c"objects"))) {
        let item = PlanRef::from_raw(obj);
        if !same_level(item, owner) || !PlanRef::from_raw(cabinet_type(obj)).is(c"family", c"wall")
        {
            continue;
        }
        let fp = cabinet_outline(cabinet(p, obj), false);
        let q = local_box(a, u, mul(edge.n, -1.0), corners(&fp));
        let stop = item.num(c"elevation") - z;
        if q.lo.y > 3.0 || q.hi.y < -1.0 || stop <= 0.5 {
            continue;
        }
        spans.extend(clip_span(len, q.lo.x, q.hi.x, stop, full));
    }
    if !edge.wall.is_null() {
        let wall = PlanRef::from_raw(edge.wall);
        for opening in PlanRef::from_raw(p).field(c"openings").children() {
            if !opening.is(c"wallId", wall.id()) {
                continue;
            }
            let mid = dot(sub(wall.along(opening.num(c"offset")), a), u);
            let half = opening.num(c"width") * 0.5;
            let sill = opening.num(c"sill");
            if sill + opening.num(c"height") < z {
                continue;
            }
            let stop = fmax(0.0, sill - z - 0.25);
            spans.extend(clip_span(len, mid - half, mid + half, stop, false));
        }
    }
    let material = cabinet_material(p, o, key(c"backsplash"));
    for (t0, t1, top) in splash_bands(len, h, &spans) {
        add_splash_piece(
            r,
            Splash {
                a: add(a, mul(u, t0)),
                b: add(a, mul(u, t1)),
                n: edge.n,
                bottom: z,
                top: z + top,
                thickness: 0.75,
                owner: counter.owner,
                material,
            },
        );
    }
}

/// Distance along a ray to the nearest side of a ring, or infinity.
fn ray_distance(start: V, dir: V, ring: &[V]) -> f64 {
    let mut nearest = f64::INFINITY;
    for (p, next) in ring_sides(ring) {
        let a = sub(p, start);
        let u = sub(next, p);
        let den = cross(dir, u);
        if fabs(den) < 1e-08 {
            continue;
        }
        let gap = cross(a, u) / den;
        let t = cross(a, dir) / den;
        if t >= -0.0001 && t <= 1.0001 && gap >= -0.05 {
            nearest = fmin(nearest, fmax(0.0, gap));
        }
    }
    nearest
}

/// The unit owning a point on the outline, with the role of its side. A polygon
/// union removes collinear points, so the owner has to be found again.
fn nearest_side<'a, 'b>(parts: &'b [Unit<'a>], root: usize, mid: V) -> Option<(&'b Unit<'a>, i32)> {
    let mut best = f64::INFINITY;
    let mut found = None;
    for m in parts.iter().filter(|m| m.root == root) {
        for ((x, y), &role) in ring_sides(corners(&m.fp)).zip(&m.fp.edge) {
            let d = dist(mid, closest(mid, x, y));
            if d < best {
                best = d;
                found = Some((m, role));
            }
        }
    }
    found
}

fn in_group(r: &Run<'_>, o: *mut Json) -> bool {
    r.parts.iter().any(|m| m.root == r.root && m.c.owner == o)
}

/// The cabinet side facing along a direction given on its own axes.
fn overhang_key(x: f64, y: f64) -> &'static CStr {
    if fabs(y) >= fabs(x) {
        if y > 0.0 {
            c"front"
        } else {
            c"back"
        }
    } else if x > 0.0 {
        c"right"
    } else {
        c"left"
    }
}

unsafe fn decorate(r: &Run<'_>, top: &Counter, a: V, b: V) -> Edge {
    let u = unit(sub(b, a));
    let n = mul(perp(u), -1.0);
    let mid = mul(add(a, b), 0.5);
    let mut edge = Edge {
        a,
        b,
        u,
        n,
        owner: top.owner,
        ..Default::default()
    };
    let mut role = CAB_SIDE;
    if let Some((m, side)) = nearest_side(&r.parts, r.root, mid) {
        role = side;
        if !m.bridge {
            edge.owner = m.c.owner;
        }
    }
    if role == CAB_CUT {
        return edge;
    }
    let c = cabinet(r.plan, edge.owner);
    edge.offset = clamp(
        PlanRef::from_raw(c.props)
            .field(c"overhangSides")
            .number(overhang_key(dot(n, c.u), dot(n, c.d)), c.overhang),
        0.0,
        120.0,
    );
    edge.exposed = true;
    let owner = PlanRef::from_raw(edge.owner);
    let walls = get(r.plan, key(c"walls"));
    let mut best = 3.0001;
    for o in nodes(walls) {
        let wall = PlanRef::from_raw(o);
        if !same_level(wall, owner) || is_divider(wall) {
            continue;
        }
        let t = ray_distance(mid, n, &wall_outline(walls, o));
        if t >= best {
            continue;
        }
        best = t;
        edge.wall = o;
        edge.offset = t;
        edge.splash = role != CAB_FRONT;
        edge.exposed = false;
    }
    let items = get(scene_library().data, key(c"items"));
    let top_z = top.bottom + top.thickness;
    for o in nodes(get(r.plan, key(c"objects"))) {
        if !same_level(PlanRef::from_raw(o), owner) || in_group(r, o) {
            continue;
        }
        if cabinet_type(o).is_null() && !is_appliance(get(items, text(o, key(c"catalogId")))) {
            continue;
        }
        let other = cabinet(r.plan, o);
        if other.z >= top_z || other.z + other.height + other.thick < top.bottom - 0.01 {
            continue;
        }
        let t = ray_distance(mid, n, corners(&cabinet_outline(other, false)));
        if t >= best {
            continue;
        }
        best = t;
        edge.wall = null_mut();
        edge.offset = 0.0;
        edge.exposed = false;
        edge.splash =
            role == CAB_SIDE && !other.kind.is_null() && other.z + other.height > top_z + 0.01;
    }
    edge
}

fn contour_point(pts: &mut Vec<V>, q: V) {
    if pts.last().is_none_or(|&p| dist(p, q) > 0.0001) {
        pts.push(q);
    }
}

/// Distances along a side where the units below it change.
fn side_splits(parts: &[Unit<'_>], root: usize, a: V, u: V, len: f64) -> Vec<f64> {
    let mut split = vec![0.0, len];
    for m in parts.iter().filter(|m| m.root == root) {
        for &p in corners(&m.fp) {
            let offset = sub(p, a);
            let t = dot(u, offset);
            if fabs(cross(u, offset)) < 0.001 && t > 0.001 && t < len - 0.001 {
                split.push(t);
            }
        }
    }
    split.sort_unstable_by(|&a, &b| ascending(a, b));
    split
}

/// Move each side out by its overhang and extend neighbors to where they meet.
fn offset_edges(edges: &mut [Edge]) {
    let n = edges.len();
    for i in 0..n {
        let before = (i + n - 1) % n;
        let (prev, cur) = (edges[before], edges[i]);
        let mut p0 = add(cur.a, mul(prev.n, prev.offset));
        let mut p1 = add(cur.a, mul(cur.n, cur.offset));
        let den = cross(prev.u, cur.u);
        if fabs(den) > 1e-06 {
            let meet = add(p0, mul(prev.u, cross(sub(p1, p0), cur.u) / den));
            if dist(meet, cur.a) < 8.0 * fmax(1.0, prev.offset + cur.offset) {
                p0 = meet;
                p1 = meet;
            }
        }
        edges[before].b = p0;
        edges[i].a = p1;
    }
}

/// The angle of an exposed outside corner, which can be rounded or clipped.
fn open_corner(prev: &Edge, cur: &Edge) -> Option<f64> {
    let turn = atan2(cross(prev.u, cur.u), dot(prev.u, cur.u));
    (prev.exposed
        && cur.exposed
        && turn > 0.001
        && turn < std::f64::consts::PI - 0.001
        && dist(prev.b, cur.a) < 0.001)
        .then_some(turn)
}

fn trim_corner(pts: &mut Vec<V>, prev: &Edge, cur: &Edge, turn: f64, width: f64, round: bool) {
    let shortest = fmin(dist(prev.a, prev.b), dist(cur.a, cur.b));
    let trim = clamp(width, 0.0, 0.49 * shortest);
    let start = sub(prev.b, mul(prev.u, trim));
    contour_point(pts, start);
    if round {
        let radius = trim / tan(turn * 0.5);
        let center = sub(start, mul(prev.n, radius));
        for k in 1..8 {
            let spoke = rotate(prev.n, (turn * f64::from(k)) / 8.0);
            contour_point(pts, add(center, mul(spoke, radius)));
        }
    }
    contour_point(pts, add(cur.a, mul(cur.u, trim)));
}

/// Remove points on a straight side, but keep at least a triangle.
fn drop_collinear(pts: &mut Vec<V>) {
    for i in (0..pts.len()).rev() {
        let n = pts.len();
        if n <= 3 {
            break;
        }
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        if dist(b, closest(b, a, c)) < 0.0001 {
            pts.remove(i);
        }
    }
}

unsafe fn overhang_loop(r: &mut Run<'_>, top: &Counter, ring: &[V], outer: bool) -> Vec<V> {
    let mut edges: Vec<Edge> = Vec::new();
    for (a, b) in ring_sides(ring) {
        let u = unit(sub(b, a));
        let len = dist(a, b);
        if len < 0.001 {
            continue;
        }
        for pair in side_splits(&r.parts, r.root, a, u, len).windows(2) {
            if pair[1] - pair[0] < 0.0001 {
                continue;
            }
            if edges.len() >= EDGE_LIMIT {
                r.limited = true;
                return Vec::new();
            }
            let (from, to) = (add(a, mul(u, pair[0])), add(a, mul(u, pair[1])));
            edges.push(decorate(r, top, from, to));
        }
    }
    let mut pts = Vec::new();
    let n = edges.len();
    if n < 3 {
        return pts;
    }
    offset_edges(&mut edges);
    for (i, cur) in edges.iter().enumerate() {
        let prev = &edges[(i + n - 1) % n];
        let mut trimmed = false;
        if let Some(turn) = open_corner(prev, cur).filter(|_| outer) {
            let style = cabinet_setting(r.plan, prev.owner, key(c"counterCorner"));
            let style = borrowed(str(style));
            let round = style == c"rounded";
            if round || style == c"clipped" {
                let width = setting_number(r.plan, prev.owner, c"counterCornerWidth", 2.0);
                trim_corner(&mut pts, prev, cur, turn, width, round);
                trimmed = true;
            }
        }
        if !trimmed {
            contour_point(&mut pts, prev.b);
            contour_point(&mut pts, cur.a);
        }
        if outer && cur.splash {
            split_splash(r, top, cur);
        }
    }
    drop_collinear(&mut pts);
    pts
}

/// Cut the sinks and cooktops of one cabinet from a top.
unsafe fn basin_cuts(t: &Counter, c: Cabinet, custom: bool) {
    let props = PlanRef::from_raw(c.props);
    let layout = cabinet_bowls(c);
    let bowls = layout.as_slice();
    for &b in bowls {
        if (b.apron && !custom)
            || b.vessel
            || !in_outline(t.outline, cabinet_xy(c, b.center.x, b.center.y))
        {
            continue;
        }
        let rim = !c.vanity
            && !b.apron
            && (bowls.len() == 2 || props.is(c"sink", c"single") || props.is(c"sink", c"drop-in"));
        let expand = if b.cooktop {
            -0.5
        } else if rim {
            0.25
        } else {
            0.0
        };
        push(t.holes, basin_outline(c, b, expand));
    }
}

/// # Safety
/// The top must own its arrays, which are invalid afterwards.
unsafe fn release_top(t: &Counter) {
    free(t.waterfall.cast());
    drop(t.members);
    drop(t.outline);
    drop(t.holes);
}

fn contains_member(members: PlanRef<'_>, id: &CStr) -> bool {
    members.children().any(|member| member.as_text() == id)
}

/// Finish one top and keep it, or release it when it is empty.
unsafe fn record_top(r: &mut Run<'_>, mut t: Counter, first_cell: usize) {
    if r.tops.len() >= UNIT_LIMIT {
        r.limited = true;
        release_top(&t);
        return;
    }
    let owner = PlanRef::from_raw(t.owner);
    for o in nodes(get(r.plan, key(c"objects"))) {
        let item = PlanRef::from_raw(o);
        let host = item.field(c"host").id();
        if host.is_empty()
            || !same_level(item, owner)
            || !contains_member(PlanRef::from_raw(t.members), host)
        {
            continue;
        }
        let Some(cut) = fixture_hole(unsafe { PlanRef::from_raw(scene_library().data) }, item)
        else {
            continue;
        };
        if cut.view().count() >= 3
            && cut
                .view()
                .children()
                .all(|pt| in_outline(t.outline, pt.xy()))
        {
            unsafe { PlanEdit::from_raw(t.holes) }.append_owned(cut);
        }
    }
    t.area = fabs(polygon_signed_area(t.outline));
    if count(t.outline) < 3 || t.area < 0.01 {
        release_top(&t);
        return;
    }
    if cabinet_type(t.owner).is_null() {
        for o in nodes(get(r.plan, key(c"countertops"))) {
            let hole = PlanRef::from_raw(o);
            let pts = get(o, key(c"pts"));
            if same_level(owner, hole)
                && hole.flag(c"hole")
                && count(pts) >= 3
                && in_outline(t.outline, center_of(PlanRef::from_raw(pts)))
            {
                push(t.holes, copy(pts));
            }
        }
    }
    if count(t.holes) > 0 {
        t.area = cut_area(PlanRef::from_raw(t.outline), PlanRef::from_raw(t.holes));
    }
    t.area = fmax(0.0, t.area);
    let edges = get(t.owner, key(c"waterfall"));
    if count(edges) != 0 {
        t.waterfall = edge_flags(edges, count(t.outline));
    }
    r.tops.push((t, first_cell));
}

/// The shared sides of a unit, used to divide a joined top among its cabinets.
fn counter_cell(m: &Unit<'_>) -> CounterCell {
    let mut cell = CounterCell {
        owner: m.c.owner,
        normal: [V::default(); 16],
        plane: [0.0; 16],
        n: 0,
    };
    let shared = ring_sides(corners(&m.fp))
        .enumerate()
        .filter(|(j, _)| m.shared & (1 << j) != 0);
    for (slot, (_, (a, b))) in shared.enumerate() {
        let normal = perp(unit(sub(b, a)));
        cell.normal[slot] = normal;
        cell.plane[slot] = dot(a, normal);
        cell.n += 1;
    }
    cell
}

/// None when the outlines are too complex to combine.
fn join_rings(rings: &[Vec<V>]) -> Option<Vec<Vec<V>>> {
    let mut all = json::Owned::empty_array();
    for ring in rings {
        all.edit().append_owned(owned_ring(ring.iter().copied()));
    }
    let joined = combine_shapes(all.view(), PlanRef::empty(), SHAPE_UNION)?;
    Some(joined.view().children().map(outline_points).collect())
}

unsafe fn grouped_top(r: &mut Run<'_>) {
    let group: Vec<&Unit<'_>> = r.parts.iter().filter(|m| m.root == r.root).collect();
    let cabinets: Vec<Cabinet> = group
        .iter()
        .filter(|m| !m.bridge && !m.filler)
        .map(|m| m.c)
        .collect();
    let Some(first) = group.iter().find(|m| !m.bridge && !m.filler) else {
        return;
    };
    let base = Counter {
        owner: first.c.owner,
        bottom: first.bottom,
        thickness: first.thickness,
        material: key(first.material),
        edge: str(cabinet_setting(r.plan, first.c.owner, key(c"counterEdge"))),
        ..Default::default()
    };
    let mut loops: Vec<Vec<V>> = group.iter().map(|m| corners(&m.fp).to_vec()).collect();
    let start = r.cells.len();
    if loops.len() > 1 {
        let shared = group.iter().filter(|m| m.shared != 0);
        r.cells.extend(shared.map(|m| counter_cell(m)));
        match join_rings(&loops) {
            Some(joined) => loops = joined,
            None => r.limited = true,
        }
    }
    for ring in &loops {
        if outline_area(ring) <= 0.01 {
            continue;
        }
        let members = node(ARRAY);
        for c in &cabinets {
            push(members, string_value(id(c.owner)));
        }
        let mut t = Counter {
            holes: node(ARRAY),
            members,
            ncells: (r.cells.len() - start) as i32,
            ..base
        };
        t.outline = loop_of(&overhang_loop(r, &t, ring, true));
        for hole in &loops {
            if outline_area(hole) < 0.0 && in_outline(t.outline, hole[0]) {
                push(t.holes, loop_of(&overhang_loop(r, &t, hole, false)));
            }
        }
        for &c in &cabinets {
            basin_cuts(&t, c, false);
        }
        record_top(r, t, start);
    }
}

unsafe fn default_size(p: *mut Json, family: &CStr, name: &CStr) -> f64 {
    let builtin = PlanRef::from_raw(property(scene_library().data, key(c"cabinets.family")));
    PlanRef::from_raw(p)
        .settings()
        .field(c"cabinets")
        .field(family)
        .number(name, builtin.field(family).num(name))
}

/// A painted surface, then the item's own material, then the cabinet's.
unsafe fn custom_material(p: *mut Json, o: *mut Json, cabinet: *mut Json, slot: &CStr) -> *mut i8 {
    for name in [surface_override(p, o, key(slot)), text(o, key(c"material"))] {
        if !borrowed(name).is_empty() {
            return name;
        }
    }
    cabinet_material(p, cabinet, key(slot))
}

unsafe fn manual_tops(r: &mut Run<'_>) {
    let p = r.plan;
    let level = PlanRef::from_raw(r.level).id();
    for o in nodes(get(p, key(c"countertops"))) {
        let item = PlanRef::from_raw(o);
        let pts = get(o, key(c"pts"));
        if item.flag(c"hole") || !item.is(c"levelId", level) || count(pts) < 3 {
            continue;
        }
        let mut t = Counter {
            owner: o,
            outline: copy(pts),
            holes: node(ARRAY),
            members: node(ARRAY),
            edge: text(o, key(c"edge")),
            ..Default::default()
        };
        let mut highest: Option<Cabinet> = None;
        for obj in nodes(get(p, key(c"objects"))) {
            if !same_level(PlanRef::from_raw(obj), item) || cabinet_type(obj).is_null() {
                continue;
            }
            let c = cabinet(p, obj);
            if !c.top || !in_outline(t.outline, centroid_of(&cabinet_outline(c, false))) {
                continue;
            }
            push(t.members, string_value(id(obj)));
            if highest.is_none_or(|h| c.z + c.height > h.z + h.height) {
                highest = Some(c);
            }
            basin_cuts(&t, c, true);
        }
        let (bottom, thickness) = match highest {
            Some(c) => (c.z + c.height, c.thick),
            None => (
                default_size(p, c"base", c"height"),
                default_size(p, c"base", c"counterThickness"),
            ),
        };
        t.bottom = item.number(c"bottom", bottom);
        t.thickness = clamp(item.number(c"thickness", thickness), 0.25, 120.0);
        t.material = custom_material(p, o, highest.map_or(o, |c| c.owner), c"countertop");
        if borrowed(t.edge).is_empty() {
            t.edge = str(cabinet_setting(p, o, key(c"counterEdge")));
        }
        record_top(r, t, 0);
    }
    for o in nodes(get(p, key(c"backsplashes"))) {
        let item = PlanRef::from_raw(o);
        let (bottom, top) = (item.num(c"bottom"), item.num(c"top"));
        if !item.is(c"levelId", level) || length(item.direction()) < 0.1 || top <= bottom {
            continue;
        }
        let piece = Splash {
            a: item.point(c"a"),
            b: item.point(c"b"),
            n: mul(unit(item.point(c"n")), -1.0),
            bottom,
            top,
            thickness: clamp(item.number(c"thickness", 0.75), 0.05, 24.0),
            owner: o,
            material: custom_material(p, o, o, c"backsplash"),
        };
        add_splash_piece(r, piece);
    }
}

#[no_mangle]
pub unsafe extern "C" fn counter_runs(p: *mut Json, level: *mut Json) -> Kitchen {
    let mut r = Run::new(p, level);
    let fillers = PlanRef::from_raw(p)
        .settings()
        .field(c"cabinets")
        .option(c"autoFillers", true);
    let level_id = PlanRef::from_raw(level).id();
    for o in nodes(get(p, key(c"objects"))) {
        if !PlanRef::from_raw(o).is(c"levelId", level_id) {
            continue;
        }
        let bridge = bridge_item(o);
        if !bridge && cabinet_type(o).is_null() {
            continue;
        }
        let c = cabinet(p, o);
        if (c.top || bridge) && !custom_above(p, c) {
            add_unit(&mut r, c, cabinet_outline(c, true), bridge, false);
        }
        if fillers && !c.kind.is_null() {
            find_fillers(&mut r, c);
        }
        if r.parts.len() >= UNIT_LIMIT {
            r.limited = true;
            break;
        }
    }
    join_units(&mut r.parts);
    for i in 0..r.parts.len() {
        if r.parts[i].root == i && !r.parts[i].bridge {
            r.root = i;
            grouped_top(&mut r);
        }
    }
    r.parts = Vec::new();
    manual_tops(&mut r);
    r.finish()
}

#[no_mangle]
pub unsafe extern "C" fn free_kitchen(kit: *mut Kitchen) {
    let kit = &mut *kit;
    if kit.n > 0 {
        for top in std::slice::from_raw_parts(kit.tops, kit.n as usize) {
            release_top(top);
        }
    }
    free(kit.tops.cast());
    free(kit.splash.cast());
    free(kit.fill.cast());
    free(kit.cells.cast());
    *kit = Kitchen::default();
}

#[no_mangle]
pub unsafe extern "C" fn add_counter(
    p: *mut Json,
    level: *mut Json,
    ring: *mut Json,
    hole: bool,
) -> *mut Json {
    if count(ring) < 3 || level.is_null() || fabs(polygon_signed_area(ring)) < 0.5 {
        return null_mut();
    }
    if hole {
        let level = PlanRef::from_raw(level).id();
        let center = center_of(PlanRef::from_raw(ring));
        let found = nodes(get(p, key(c"countertops"))).any(|o| {
            let top = PlanRef::from_raw(o);
            top.is(c"levelId", level)
                && !top.flag(c"hole")
                && in_outline(get(o, key(c"pts")), center)
        });
        if !found {
            return null_mut();
        }
    }
    let pts = copy(ring);
    if !normalize_outline(pts) {
        drop(pts);
        return null_mut();
    }
    let o = create(p, key(c"countertops"), id(level));
    put(o, key(c"pts"), pts);
    if hole {
        setbool(o, key(c"hole"), true);
    }
    o
}

/// The closest wall face within 30 inches, with the direction of the wall and
/// the normal toward the point.
fn nearest_face<'a>(walls: PlanRef<'a>, level: &CStr, a: V) -> Option<(PlanRef<'a>, V, V)> {
    let mut best = None;
    let mut d = 30.001;
    for w in walls.children() {
        if !w.is(c"levelId", level) || is_divider(w) || length(w.direction()) < 1.0 {
            continue;
        }
        let q = sub(a, closest(a, w.point(c"a"), w.point(c"b")));
        let gap = length(q) - w.num(c"thickness") * 0.5;
        if gap < d {
            let u = unit(w.direction());
            let side = if cross(u, q) < 0.0 { -1.0 } else { 1.0 };
            best = Some((w, u, mul(perp(u), side)));
            d = gap;
        }
    }
    best
}

#[no_mangle]
pub unsafe extern "C" fn add_splash(p: *mut Json, level: *mut Json, a: V, b: V) -> *mut Json {
    let walls = PlanRef::from_raw(p).field(c"walls");
    let Some((wall, u, n)) = nearest_face(walls, PlanRef::from_raw(level).id(), a) else {
        return null_mut();
    };
    let start = add(wall.point(c"a"), mul(n, wall.num(c"thickness") * 0.5));
    let mut t0 = dot(sub(a, start), u);
    let mut t1 = dot(sub(b, start), u);
    if fabs(t0 - t1) < 1.0 {
        t0 -= 12.0;
        t1 = t0 + 24.0;
    }
    let lo = fmax(0.0, round(fmin(t0, t1)));
    let hi = fmin(length(wall.direction()), round(fmax(t0, t1)));
    if hi - lo < 1.0 {
        return null_mut();
    }
    // Creating the panel edits the plan, so finish reading the wall first.
    let wall_id = wall.id().to_owned();
    let o = create(p, key(c"backsplashes"), id(level));
    let z = default_size(p, c"base", c"height") + default_size(p, c"base", c"counterThickness");
    let top = fmax(z + 4.0, default_size(p, c"wall", c"bottom"));
    let mut panel = PlanEdit::from_raw(o);
    panel.set_point(c"a", add(start, mul(u, lo)));
    panel.set_point(c"b", add(start, mul(u, hi)));
    panel.set_point(c"n", n);
    panel.set_text(c"wallId", &wall_id);
    panel.set_number(c"bottom", z);
    panel.set_number(c"top", top);
    panel.set_number(c"thickness", 0.75);
    o
}

#[no_mangle]
pub unsafe extern "C" fn custom_counter_draw(mut a: V, mut b: V) -> bool {
    let cmd = app().variant.get();
    let o = if cmd == SPLASH_DRAW {
        add_splash(plan(), floor_data(), a, b)
    } else if cmd == COUNTER_DRAW || cmd == COUNTER_HOLE {
        if dist(a, b) < 1.0 {
            b = add(a, v(12.0, 12.0));
            a = sub(a, v(12.0, 12.0));
        }
        if fabs(a.x - b.x) < 1.0 || fabs(a.y - b.y) < 1.0 {
            return true;
        }
        let ring = loop_of(&[a, v(b.x, a.y), b, v(a.x, b.y)]);
        let o = add_counter(plan(), floor_data(), ring, cmd == COUNTER_HOLE);
        drop(ring);
        o
    } else {
        return false;
    };
    if !o.is_null() {
        select_one(o);
        changed(true);
    } else {
        notice(if cmd == SPLASH_DRAW {
            wide_ptr!("Draw along the face of a wall.")
        } else {
            wide_ptr!("Draw a hole inside a custom countertop.")
        });
    }
    true
}

unsafe fn convert_floor_counters(level: *mut Json, members: &HashSet<CString>) -> i32 {
    let runs = Runs::new(plan(), level);
    let mut n = 0;
    for t in runs.tops() {
        let chosen = PlanRef::from_raw(t.members)
            .children()
            .any(|member| members.contains(member.as_text()));
        if cabinet_type(t.owner).is_null() || !chosen {
            continue;
        }
        let o = add_counter(plan(), level, t.outline, false);
        if o.is_null() {
            continue;
        }
        let mut top = PlanEdit::from_raw(o);
        top.set_text(c"material", borrowed(t.material));
        top.set_number(c"bottom", t.bottom);
        top.set_number(c"thickness", t.thickness);
        let edge = borrowed(t.edge);
        if !edge.is_empty() {
            top.set_text(c"edge", edge);
        }
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn counter_from_selection() -> i32 {
    let p = plan();
    let mut floors = HashSet::new();
    let mut members = HashSet::new();
    for i in 0..selection_count() {
        let o = selected_at(i);
        if !cabinet(p, o).top || item_locked(o) {
            return 0;
        }
        // Creating a top edits the plan, so keep separate copies.
        let item = PlanRef::from_raw(o);
        floors.insert(item.text(c"levelId").to_owned());
        members.insert(item.id().to_owned());
    }
    let mut n = 0;
    for level in nodes(get(p, key(c"levels"))) {
        if floors.contains(PlanRef::from_raw(level).id()) {
            n += convert_floor_counters(level, &members);
        }
    }
    if n != 0 {
        let tops = get(p, key(c"countertops"));
        select_one(null_mut());
        for i in count(tops) - n..count(tops) {
            if !toggle_selection(at(tops, i)) {
                break;
            }
        }
    }
    n
}

/// The key of one painted surface, or None when it exceeds the native buffer.
fn surface_key(id: &CStr, slot: &CStr) -> Option<CString> {
    let text = [id.to_bytes(), b":", slot.to_bytes()].concat();
    if text.len() >= KEY_SIZE {
        return None;
    }
    CString::new(text).ok()
}

#[no_mangle]
pub unsafe extern "C" fn change_counter_finish(
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
    name: *mut i8,
) -> bool {
    let level = find_id(get(p, key(c"levels")), text(o, key(c"levelId")));
    let runs = Runs::new(p, level);
    let m = ensure(p, key(c"materials"), OBJECT);
    let target = PlanRef::from_raw(o).id().to_owned();
    let mut changed_any = false;
    for t in runs.tops() {
        let members = PlanRef::from_raw(t.members);
        if cabinet_type(t.owner).is_null() || !contains_member(members, &target) {
            continue;
        }
        for member in members.children() {
            let Some(surface) = surface_key(member.as_text(), borrowed(slot)) else {
                continue;
            };
            let surface = key(&surface);
            if !name.is_null() && !is(m, surface, name) {
                setstr(m, surface, name);
                changed_any = true;
            } else if name.is_null() && !get(m, surface).is_null() {
                unset(m, surface);
                changed_any = true;
            }
        }
    }
    changed_any
}

/// An inspector field with a starting value and a range.
fn number_field(
    page: *mut u16,
    path: &'static CStr,
    label: *mut u16,
    type_: i32,
    [initial, min, max]: [f64; 3],
) -> Setting {
    Setting {
        page,
        path: key(path),
        label,
        type_,
        initial,
        min,
        max,
        ..Default::default()
    }
}

/// Flags for the waterfall ends of an outline with `n` sides.
unsafe fn waterfall_flags(edges: *mut Json, n: i32) -> Vec<bool> {
    let flags = edge_flags(edges, n);
    if flags.is_null() {
        return Vec::new();
    }
    let result = std::slice::from_raw_parts(flags, n as usize).to_vec();
    free(flags.cast());
    result
}

#[no_mangle]
pub unsafe extern "C" fn custom_counter_spec(o: *mut Json) -> bool {
    let group = borrowed(entity_group(plan(), o));
    let splash = group == c"backsplashes";
    if !splash && group != c"countertops" {
        return false;
    }
    let hole = flag(o, key(c"hole"));
    let mats = finish_choices(null_mut(), null_mut());
    let values = node(OBJECT);
    let defaults = copy(o);
    let mut fields: Vec<Setting> = Vec::new();
    // The fields point into these buffers until the inspector closes.
    let mut paths: Vec<CString> = Vec::new();
    let mut labels: Vec<[u16; 64]> = Vec::new();
    let mut waterfall: Vec<bool> = Vec::new();
    if !splash {
        let page = wide_ptr!("Countertop");
        fields.push(Setting {
            page,
            path: key(c"label"),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..Default::default()
        });
        if !hole {
            for t in Runs::new(plan(), floor_data()).tops() {
                if t.owner == o {
                    setnum(defaults, key(c"bottom"), t.bottom);
                    setnum(defaults, key(c"thickness"), t.thickness);
                    setstr(defaults, key(c"material"), t.material);
                    setstr(defaults, key(c"edge"), t.edge);
                }
            }
            fields.extend([
                number_field(
                    page,
                    c"bottom",
                    wide_ptr!("Bottom above floor"),
                    DISTANCE,
                    [34.5, -600.0, 6000.0],
                ),
                number_field(
                    page,
                    c"thickness",
                    wide_ptr!("Thickness"),
                    POSITIVE,
                    [1.5, 0.25, 120.0],
                ),
                Setting {
                    page,
                    path: key(c"edge"),
                    label: wide_ptr!("Edge profile"),
                    type_: CHOICE,
                    options: key(c"square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"),
                    ..Default::default()
                },
                Setting {
                    page,
                    path: key(c"material"),
                    label: wide_ptr!("Material"),
                    type_: CHOICE,
                    items: mats,
                    ..Default::default()
                },
                Setting {
                    page,
                    path: key(c"inherit"),
                    label: wide_ptr!("Use cabinet height and thickness"),
                    type_: CHECK_BOX,
                    ..Default::default()
                },
            ]);
            let outline = outline_points(PlanRef::from_raw(o).field(c"pts"));
            if (1..=2048).contains(&outline.len()) {
                waterfall = waterfall_flags(get(o, key(c"waterfall")), outline.len() as i32);
                for (i, (a, b)) in ring_sides(&outline).enumerate() {
                    paths.extend(CString::new(format!("edge{i}")));
                    let mut label = [0u16; 64];
                    swprintf(
                        label.as_mut_ptr(),
                        label.len(),
                        wide_ptr!("Edge %d (%.2f in)"),
                        i as i32 + 1,
                        dist(a, b),
                    );
                    labels.push(label);
                }
                for ((path, label), &on) in paths.iter().zip(&mut labels).zip(&waterfall) {
                    fields.push(Setting {
                        page: wide_ptr!("Waterfall ends"),
                        path: key(path),
                        label: label.as_mut_ptr(),
                        type_: CHECK_BOX,
                        initial: f64::from(u8::from(on)),
                        ..Default::default()
                    });
                }
            }
        }
    } else {
        let page = wide_ptr!("Backsplash");
        fields.extend([
            number_field(
                page,
                c"bottom",
                wide_ptr!("Bottom above floor"),
                DISTANCE,
                [36.0, -600.0, 6000.0],
            ),
            number_field(
                page,
                c"top",
                wide_ptr!("Top above floor"),
                DISTANCE,
                [54.0, -600.0, 6000.0],
            ),
            number_field(
                page,
                c"thickness",
                wide_ptr!("Thickness"),
                POSITIVE,
                [0.75, 0.05, 24.0],
            ),
            Setting {
                page,
                path: key(c"material"),
                label: wide_ptr!("Material"),
                type_: CHOICE,
                items: mats,
                ..Default::default()
            },
        ]);
        if borrowed(text(defaults, key(c"material"))).is_empty() {
            setstr(
                defaults,
                key(c"material"),
                cabinet_material(plan(), o, key(c"backsplash")),
            );
        }
    }
    let mut ui = Inspector {
        title: if splash {
            wide_ptr!("Custom Backsplash")
        } else if hole {
            wide_ptr!("Custom Counter Hole")
        } else {
            wide_ptr!("Custom Countertop")
        },
        target: values,
        fields: fields.as_mut_ptr(),
        count: fields.len() as i32,
        defaults,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let height = |name: &CStr| number(values, key(name), num(o, key(name)));
        if splash && height(c"top") <= height(c"bottom") {
            notice(wide_ptr!("The top of the panel must be above its bottom."));
        } else {
            if !paths.is_empty() {
                let wf = node(ARRAY);
                for (i, (path, &on)) in paths.iter().zip(&waterfall).enumerate() {
                    if option(values, key(path), on) {
                        push_number(wf, i as f64);
                    }
                    unset(values, key(path));
                }
                if count(wf) != 0 {
                    put(o, key(c"waterfall"), wf);
                } else {
                    drop(wf);
                    unset(o, key(c"waterfall"));
                }
            }
            if !get(values, key(c"material")).is_null() {
                let slot = if splash { c"backsplash" } else { c"countertop" };
                if let Some(surface) = surface_key(borrowed(id(o)), slot) {
                    unset(get(plan(), key(c"materials")), key(&surface));
                }
            }
            let inherit = flag(values, key(c"inherit"));
            unset(values, key(c"inherit"));
            merge_fields(o, values);
            if inherit {
                unset(o, key(c"bottom"));
                unset(o, key(c"thickness"));
            }
            changed(true);
        }
    }
    release_finish_choices(mats);
    drop(values);
    drop(defaults);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Footprint {
        let mut fp = Footprint {
            n: 4,
            ..Default::default()
        };
        fp.pt[..4].copy_from_slice(&[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]);
        fp.edge[..4].copy_from_slice(&[CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE]);
        fp
    }

    /// A 24 inch deep unit between two positions along a wall.
    fn base(x0: f64, x1: f64, material: &CStr, root: usize) -> Unit<'_> {
        let c = Cabinet {
            height: 34.5,
            thick: 1.5,
            ..Default::default()
        };
        Unit::new(c, rect(x0, 0.0, x1, 24.0), false, false, material, root)
    }

    fn bridge(x0: f64, x1: f64, root: usize) -> Unit<'static> {
        let c = Cabinet {
            height: 34.0,
            ..Default::default()
        };
        Unit::new(c, rect(x0, 0.0, x1, 24.0), true, false, c"", root)
    }

    fn xys(points: &[V]) -> Vec<(f64, f64)> {
        points.iter().map(|p| (p.x, p.y)).collect()
    }

    struct Plan(*mut Json);

    impl Plan {
        fn new(source: &str) -> Self {
            let root = unsafe { parse(source.as_ptr().cast_mut().cast(), source.len()) };
            assert!(!root.is_null());
            Self(root)
        }

        fn view(&self) -> PlanRef<'_> {
            unsafe { PlanRef::from_raw(self.0) }
        }
    }

    impl Drop for Plan {
        fn drop(&mut self) {
            unsafe { super::drop(self.0) }
        }
    }

    #[test]
    fn touching_units_report_their_shared_sides() {
        let a = base(0.0, 24.0, c"oak", 0);
        let next = base(24.0, 48.0, c"oak", 1);
        let expected = Contact {
            a: 1 << 1,
            b: 1 << 3,
            joined: true,
        };
        assert_eq!(shared_edge(&a, &next), expected);
        assert!(!shared_edge(&a, &base(24.0, 48.0, c"slate", 1)).joined);
        assert!(!shared_edge(&a, &base(24.1, 48.0, c"oak", 1)).joined);
        let mut low = base(24.0, 48.0, c"oak", 1);
        low.bottom -= 1.5;
        assert_eq!(shared_edge(&a, &low).a, 0);
    }

    #[test]
    fn an_appliance_bridges_only_matching_runs() {
        let roots = |right: &'static CStr| {
            let mut parts = vec![
                base(0.0, 24.0, c"oak", 0),
                bridge(24.0, 48.0, 1),
                base(48.0, 72.0, right, 2),
                base(200.0, 224.0, c"oak", 3),
            ];
            join_units(&mut parts);
            parts.iter().map(|m| m.root).collect::<Vec<_>>()
        };
        let same = roots(c"oak");
        assert!(same[0] == same[1] && same[1] == same[2]);
        assert_eq!(same[3], 3);
        let mixed = roots(c"slate");
        assert!(mixed[0] == mixed[1] && mixed[0] != mixed[2]);
        join_units(&mut []);
    }

    #[test]
    fn cells_keep_only_shared_sides() {
        let mut m = base(0.0, 24.0, c"oak", 0);
        assert_eq!(counter_cell(&m).n, 0);
        m.shared = 1 << 1 | 1 << 3 | 1 << 9;
        let cell = counter_cell(&m);
        assert_eq!(cell.n, 2);
        assert_eq!(xys(&cell.normal[..2]), [(-1.0, 0.0), (1.0, 0.0)]);
        assert_eq!(cell.plane[..2], [-24.0, 0.0]);
    }

    #[test]
    fn footprint_counts_stay_in_bounds() {
        let mut fp = rect(0.0, 0.0, 10.0, 20.0);
        assert_eq!(xys(&[centroid_of(&fp)]), [(5.0, 10.0)]);
        fp.n = 99;
        assert_eq!(corners(&fp).len(), 16);
        fp.n = -1;
        assert!(corners(&fp).is_empty());
    }

    #[test]
    fn rays_stop_at_the_nearest_side() {
        let fp = rect(10.0, -5.0, 20.0, 5.0);
        let ring = corners(&fp);
        assert_eq!(ray_distance(v(0.0, 0.0), v(1.0, 0.0), ring), 10.0);
        assert!(ray_distance(v(0.0, 0.0), v(-1.0, 0.0), ring).is_infinite());
        assert!(ray_distance(v(0.0, 6.0), v(1.0, 0.0), ring).is_infinite());
        assert_eq!(ray_distance(v(10.0, 0.0), v(1.0, 0.0), ring), 0.0);
        assert!(ray_distance(v(0.0, 0.0), v(1.0, 0.0), &[]).is_infinite());
    }

    #[test]
    fn openings_and_wall_cabinets_divide_a_backsplash() {
        assert_eq!(splash_bands(80.0, 4.0, &[]), [(0.0, 80.0, 4.0)]);
        let window = clip_span(80.0, 30.0, 50.0, 1.75, false).unwrap();
        let expected = [(0.0, 30.0, 4.0), (30.0, 50.0, 1.75), (50.0, 80.0, 4.0)];
        assert_eq!(splash_bands(80.0, 4.0, &[window]), expected);
        let cabinet = clip_span(80.0, -10.0, 40.0, 17.5, true).unwrap();
        let expected = [
            (0.0, 30.0, 17.5),
            (30.0, 40.0, 1.75),
            (40.0, 50.0, 1.75),
            (50.0, 80.0, 18.0),
        ];
        assert_eq!(splash_bands(80.0, 18.0, &[window, cabinet]), expected);
        let door = clip_span(80.0, 70.0, 99.0, 0.0, false).unwrap();
        assert_eq!(splash_bands(80.0, 4.0, &[door]), [(0.0, 70.0, 4.0)]);
        assert!(clip_span(80.0, 79.7, 99.0, 4.0, false).is_none());
        // Bad dimensions must not panic while sorting.
        splash_bands(f64::NAN, 4.0, &[window, door]);
    }

    fn edges(points: &[V], offsets: &[f64]) -> Vec<Edge> {
        ring_sides(points)
            .zip(offsets)
            .map(|((a, b), &offset)| {
                let u = unit(sub(b, a));
                Edge {
                    a,
                    b,
                    u,
                    n: mul(perp(u), -1.0),
                    offset,
                    exposed: true,
                    ..Default::default()
                }
            })
            .collect()
    }

    #[test]
    fn overhangs_meet_and_corners_trim() {
        let square = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0), v(0.0, 10.0)];
        let mut sides = edges(&square, &[1.0, 2.0, 0.0, 0.0]);
        offset_edges(&mut sides);
        let start: Vec<V> = sides.iter().map(|e| e.a).collect();
        let expected = [(0.0, -1.0), (12.0, -1.0), (12.0, 10.0), (0.0, 10.0)];
        assert_eq!(xys(&start), expected);
        let turn = open_corner(&sides[0], &sides[1]).unwrap();
        assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        let mut pts = Vec::new();
        trim_corner(&mut pts, &sides[0], &sides[1], turn, 2.0, false);
        assert_eq!(xys(&pts), [(10.0, -1.0), (12.0, 1.0)]);
        pts.clear();
        trim_corner(&mut pts, &sides[0], &sides[1], turn, 2.0, true);
        assert_eq!(pts.len(), 9);
        assert!(pts
            .iter()
            .all(|&p| (dist(p, v(10.0, 1.0)) - 2.0).abs() < 1e-9));
        sides[1].exposed = false;
        assert!(open_corner(&sides[0], &sides[1]).is_none());
        offset_edges(&mut []);
    }

    #[test]
    fn straight_points_are_removed_but_a_triangle_remains() {
        let mut pts = vec![
            v(0.0, 0.0),
            v(5.0, 0.0),
            v(10.0, 0.0),
            v(10.0, 10.0),
            v(0.0, 10.0),
        ];
        drop_collinear(&mut pts);
        let expected = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        assert_eq!(xys(&pts), expected);
        let mut line = vec![v(0.0, 0.0), v(1.0, 0.0), v(2.0, 0.0), v(3.0, 0.0)];
        drop_collinear(&mut line);
        assert_eq!(line.len(), 3);
        drop_collinear(&mut Vec::new());
    }

    #[test]
    fn splits_follow_only_the_current_group() {
        let parts = [
            base(0.0, 24.0, c"oak", 0),
            base(24.0, 60.0, c"oak", 0),
            base(40.0, 50.0, c"oak", 2),
        ];
        let split = side_splits(&parts, 0, v(0.0, 0.0), v(1.0, 0.0), 60.0);
        assert_eq!(split, [0.0, 24.0, 24.0, 60.0]);
        let found = nearest_side(&parts, 0, v(45.0, 24.0)).unwrap();
        assert!(std::ptr::eq(found.0, &parts[1]) && found.1 == CAB_FRONT);
        assert!(nearest_side(&parts, 7, v(45.0, 24.0)).is_none());
    }

    #[test]
    fn appliance_names_match_anywhere_in_the_id() {
        assert!(fits_under(c"app-dishwasher-24"));
        assert!(fits_under(c"wine"));
        assert!(!fits_under(c"win"));
        assert!(!fits_under(c""));
    }

    #[test]
    fn overhang_sides_follow_the_cabinet_axes() {
        assert_eq!(overhang_key(0.0, 1.0), c"front");
        assert_eq!(overhang_key(0.0, -1.0), c"back");
        assert_eq!(overhang_key(1.0, 0.0), c"right");
        assert_eq!(overhang_key(-1.0, 0.0), c"left");
    }

    #[test]
    fn surface_keys_respect_the_native_limit() {
        let key = surface_key(c"cab1", c"countertop").unwrap();
        assert_eq!(key.as_c_str(), c"cab1:countertop");
        let id = |n| CString::new(vec![b'a'; n]).unwrap();
        assert_eq!(surface_key(&id(765), c"b").unwrap().as_bytes().len(), 767);
        assert!(surface_key(&id(766), c"b").is_none());
    }

    #[test]
    fn a_backsplash_uses_the_nearest_wall_face() {
        let plan = Plan::new(
            r#"[{"id":"w","levelId":"l","a":{"x":0,"y":0},"b":{"x":100,"y":0},"thickness":6},
                {"id":"d","levelId":"l","kind":"divider","a":{"x":0,"y":9},"b":{"x":100,"y":9}},
                {"id":"u","levelId":"up","a":{"x":0,"y":9},"b":{"x":100,"y":9}}]"#,
        );
        let (wall, u, n) = nearest_face(plan.view(), c"l", v(20.0, 8.0)).unwrap();
        assert_eq!(wall.id(), c"w");
        assert_eq!(xys(&[u, n]), [(1.0, 0.0), (0.0, 1.0)]);
        let (_, _, n) = nearest_face(plan.view(), c"l", v(20.0, -8.0)).unwrap();
        assert_eq!(n.y, -1.0);
        assert!(nearest_face(plan.view(), c"l", v(20.0, 40.0)).is_none());
        let missing = unsafe { PlanRef::from_raw(null_mut()) };
        assert!(nearest_face(missing, c"l", v(0.0, 0.0)).is_none());
    }

    #[test]
    fn results_move_to_native_memory_once() {
        let piece = |x: f64| Splash {
            a: v(x, 0.0),
            b: v(x + 1.0, 0.0),
            n: v(0.0, 1.0),
            bottom: 36.0,
            top: 40.0,
            thickness: 0.75,
            owner: null_mut(),
            material: key(c"tile"),
        };
        let mut r = Run::new(null_mut(), null_mut());
        unsafe {
            add_splash_piece(&mut r, piece(0.0));
            add_splash_piece(&mut r, piece(1.0));
            assert_eq!((r.splash.len(), r.splash[0].b.x), (1, 2.0));
            r.splash.resize(SPLASH_LIMIT, piece(9.0));
            add_splash_piece(&mut r, piece(50.0));
        }
        assert!(r.limited && r.splash.len() == SPLASH_LIMIT);
        r.cells = (0..3)
            .map(|i| counter_cell(&base(0.0, 1.0, c"", i)))
            .collect();
        let top = |ncells| Counter {
            holes: node(ARRAY),
            ncells,
            ..Default::default()
        };
        r.tops = vec![(top(0), 3), (top(2), 1)];
        let mut runs = Runs(r.finish());
        assert!(runs.0.limited && runs.0.fill.is_null() && runs.0.nf == 0);
        assert_eq!((runs.0.n, runs.0.ncells, runs.0.ns), (2, 3, 16384));
        assert!(runs.tops()[0].cells.is_null());
        assert_eq!(runs.tops()[1].cells, runs.0.cells.wrapping_add(1));
        unsafe { free_kitchen(&raw mut runs.0) };
        assert!(runs.tops().is_empty() && runs.0.cells.is_null());
    }
}
