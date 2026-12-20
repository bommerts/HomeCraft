//! Countertops, fillers and backsplashes derived from a cabinet layout.
//!
//! Rust callers borrow the source drawing through KitchenLayout. Only
//! the exported C entry point transfers results into native arrays.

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
    owner: PlanRef<'a>,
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
struct Edge<'a> {
    a: V,
    b: V,
    u: V,
    n: V,
    owner: PlanRef<'a>,
    wall: PlanRef<'a>,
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

/// The geometry and cutouts belong to the layout. Item identities and
/// material names borrow the same immutable drawing and catalog.
pub(crate) struct Worktop<'a> {
    pub(crate) owner: PlanRef<'a>,
    pub(crate) outline: json::Owned,
    pub(crate) holes: json::Owned,
    pub(crate) members: json::Owned,
    pub(crate) bottom: f64,
    pub(crate) thickness: f64,
    pub(crate) area: f64,
    pub(crate) material: &'a CStr,
    pub(crate) edge: &'a CStr,
    pub(crate) waterfall: Vec<bool>,
    cells: std::ops::Range<usize>,
}

impl<'a> Worktop<'a> {
    fn new(owner: PlanRef<'a>) -> Self {
        Self {
            owner,
            outline: json::Owned::empty_array(),
            holes: json::Owned::empty_array(),
            members: json::Owned::empty_array(),
            bottom: 0.,
            thickness: 0.,
            area: 0.,
            material: c"",
            edge: c"",
            waterfall: Vec::new(),
            cells: 0..0,
        }
    }
    pub(crate) fn drops(&self) -> impl Iterator<Item = (V, V)> + '_ {
        let ring = self.outline.view();
        let n = ring.count();
        self.waterfall
            .iter()
            .take(n.max(0) as usize)
            .enumerate()
            .filter_map(move |(i, &on)| {
                let index = i as i32;
                on.then(|| (ring.at(index).xy(), ring.at((index + 1) % n).xy()))
            })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Backsplash<'a> {
    pub(crate) a: V,
    pub(crate) b: V,
    pub(crate) n: V,
    pub(crate) bottom: f64,
    pub(crate) top: f64,
    pub(crate) thickness: f64,
    pub(crate) owner: PlanRef<'a>,
    pub(crate) material: &'a CStr,
}
#[derive(Clone, Copy)]
pub(crate) struct GapFill<'a> {
    pub(crate) owner: PlanRef<'a>,
    pub(crate) other: PlanRef<'a>,
    pub(crate) pts: [V; 4],
    pub(crate) width: f64,
    pub(crate) depth: f64,
}

pub(crate) struct TopCell<'a> {
    pub(crate) owner: PlanRef<'a>,
    pub(crate) normal: [V; 16],
    pub(crate) plane: [f64; 16],
    pub(crate) n: usize,
}

#[derive(Default)]
pub(crate) struct KitchenLayout<'a> {
    pub(crate) tops: Vec<Worktop<'a>>,
    pub(crate) splash: Vec<Backsplash<'a>>,
    pub(crate) fill: Vec<GapFill<'a>>,
    cells: Vec<TopCell<'a>>,
    pub(crate) limited: bool,
}

impl<'a> KitchenLayout<'a> {
    pub(crate) fn cells(&self, top: &Worktop<'a>) -> &[TopCell<'a>] {
        self.cells.get(top.cells.clone()).unwrap_or_default()
    }

    /// Transfer owned rings to C and copy only the required contiguous
    /// arrays. Cell ranges may be shared by several disconnected rings.
    fn into_native(self) -> Kitchen {
        let cells: Vec<_> = self
            .cells
            .iter()
            .map(|cell| CounterCell {
                owner: cell.owner.as_ptr().cast_mut(),
                normal: cell.normal,
                plane: cell.plane,
                n: cell.n as i32,
            })
            .collect();
        let saved = crt_copy(&cells);
        let tops: Vec<_> = self
            .tops
            .into_iter()
            .map(|top| {
                let slice = cells.get(top.cells.clone()).unwrap_or_default();
                Counter {
                    owner: top.owner.as_ptr().cast_mut(),
                    outline: top.outline.into_raw(),
                    holes: top.holes.into_raw(),
                    members: top.members.into_raw(),
                    bottom: top.bottom,
                    thickness: top.thickness,
                    area: top.area,
                    material: key(top.material),
                    edge: key(top.edge),
                    waterfall: crt_copy(&top.waterfall),
                    cells: if slice.is_empty() {
                        null_mut()
                    } else {
                        saved.wrapping_add(top.cells.start)
                    },
                    ncells: slice.len() as i32,
                }
            })
            .collect();
        let splash: Vec<_> = self
            .splash
            .into_iter()
            .map(|s| Splash {
                a: s.a,
                b: s.b,
                n: s.n,
                bottom: s.bottom,
                top: s.top,
                thickness: s.thickness,
                owner: s.owner.as_ptr().cast_mut(),
                material: key(s.material),
            })
            .collect();
        let fill: Vec<_> = self
            .fill
            .into_iter()
            .map(|f| Filler {
                owner: f.owner.as_ptr().cast_mut(),
                other: f.other.as_ptr().cast_mut(),
                pts: f.pts,
                width: f.width,
                depth: f.depth,
            })
            .collect();
        Kitchen {
            tops: crt_copy(&tops),
            splash: crt_copy(&splash),
            fill: crt_copy(&fill),
            n: tops.len() as i32,
            ns: splash.len() as i32,
            nf: fill.len() as i32,
            limited: self.limited,
            cells: saved,
            ncells: cells.len() as i32,
        }
    }
}

struct Run<'a> {
    lookup: SurfaceLookup<'a>,
    level: PlanRef<'a>,
    parts: Vec<Unit<'a>>,
    root: usize,
    layout: KitchenLayout<'a>,
}
impl<'a> Run<'a> {
    fn new(lookup: SurfaceLookup<'a>, level: PlanRef<'a>) -> Self {
        Self {
            lookup,
            level,
            parts: Vec::new(),
            root: 0,
            layout: KitchenLayout::default(),
        }
    }
}

/// Emit the edges where a countertop turns down to the floor.
pub(crate) fn counter_waterfalls(
    lookup: SurfaceLookup<'_>,
    level: PlanRef<'_>,
    mut visit: impl FnMut(V, V, f64, f64),
) {
    if !lookup
        .plan
        .field(c"countertops")
        .children()
        .any(|item| item.is(c"levelId", level.id()) && item.field(c"waterfall").count() > 0)
    {
        return;
    }
    for top in kitchen_layout(lookup, level).tops {
        for (a, b) in top.drops() {
            visit(a, b, top.thickness, top.bottom);
        }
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

fn custom_above(cab: CabinetUnit<'_>) -> bool {
    let center = centroid_of(&cab.outline(false));
    cab.lookup.plan.field(c"countertops").children().any(|top| {
        !top.flag(c"hole") && same_level(top, cab.item) && inside_ring(top.field(c"pts"), center)
    })
}

impl<'a> Unit<'a> {
    fn new(
        owner: PlanRef<'a>,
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
            owner,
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

fn add_unit<'a>(r: &mut Run<'a>, cab: CabinetUnit<'a>, fp: Footprint, bridge: bool, filler: bool) {
    let index = r.parts.len();
    if index >= UNIT_LIMIT {
        r.layout.limited = true;
        return;
    }
    let material = if bridge {
        c""
    } else {
        r.lookup.cabinet(cab.item, c"countertop")
    };
    r.parts.push(Unit::new(
        cab.item, cab.body, fp, bridge, filler, material, index,
    ));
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

fn fits_gap(
    cab: CabinetUnit<'_>,
    other: PlanRef<'_>,
    left: f64,
    right: f64,
    back: f64,
    front: f64,
) -> bool {
    if right - left < 0.01 || right - left > 3.001 || front - back <= 1. {
        return false;
    }
    let a = cab.body;
    !cab.lookup.plan.field(c"objects").children().any(|item| {
        if item.same_node(cab.item) || item.same_node(other) || !same_level(item, cab.item) {
            return false;
        }
        let low = item.num(c"elevation");
        let high = low + item.num(c"height");
        if fmin(high, a.z + a.height) - fmax(low, a.z) <= 1. {
            return false;
        }
        let fp = CabinetUnit::read(cab.lookup, item).outline(false);
        let b = local_box(a.center, a.u, a.d, corners(&fp));
        fmin(right, b.hi.x) - fmax(left, b.lo.x) > 0.05
            && fmin(front, b.hi.y) - fmax(back, b.lo.y) > 0.05
    })
}

fn filler_between<'a>(
    r: &mut Run<'a>,
    cab: CabinetUnit<'a>,
    other: PlanRef<'a>,
    l: f64,
    h: f64,
    y0: f64,
    y1: f64,
) {
    if r.layout.fill.len() >= UNIT_LIMIT {
        r.layout.limited = true;
        return;
    }
    if !fits_gap(cab, other, l, h, y0, y1) {
        return;
    }
    let c = cab.body;
    let pts = [
        cabinet_xy(c, l, y0),
        cabinet_xy(c, h, y0),
        cabinet_xy(c, h, y1),
        cabinet_xy(c, l, y1),
    ];
    let middle = |pts: &[V; 4]| mul(add(pts[0], pts[2]), 0.5);
    let mid = middle(&pts);
    if r.layout
        .fill
        .iter()
        .any(|f| dist(mid, middle(&f.pts)) < 0.05 && fabs(f.owner.num(c"elevation") - c.z) < 0.1)
    {
        return;
    }
    r.layout.fill.push(GapFill {
        owner: cab.item,
        other,
        pts,
        width: h - l,
        depth: y1 - y0,
    });
    if c.top && !custom_above(cab) {
        let mut fp = Footprint {
            n: 4,
            ..Default::default()
        };
        fp.edge[..4].copy_from_slice(&[CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE]);
        // A mirrored cabinet needs the opposite winding.
        let flip = usize::from(cross(c.u, c.d) < 0.);
        for i in 0..4 {
            fp.pt[i] = pts[i ^ flip];
        }
        add_unit(r, cab, fp, false, true);
    }
}

fn permits_filler(cab: CabinetUnit<'_>) -> bool {
    !cab.spec.is_null() && !cab.body.island && filler_allowed(cab.kind, cab.props)
}

fn find_fillers<'a>(r: &mut Run<'a>, cab: CabinetUnit<'a>) {
    if !permits_filler(cab) {
        return;
    }
    let c = cab.body;
    let w = c.width * 0.5;
    let d = c.depth * 0.5;
    let p = r.lookup.plan;
    for o in p.field(c"objects").children() {
        if o.same_node(cab.item)
            || !same_level(o, cab.item)
            || cabinet_spec(r.lookup.loaded, o).is_null()
        {
            continue;
        }
        let other = CabinetUnit::read(r.lookup, o);
        let b = other.body;
        if !permits_filler(other)
            || b.wall != c.wall
            || fabs(c.z - b.z) > 0.1
            || fabs(c.height - b.height) > 0.1
        {
            continue;
        }
        let fp = other.outline(false);
        let limits = local_box(c.center, c.u, c.d, corners(&fp));
        let back = fmax(-d, limits.lo.y);
        let front = fmin(d, limits.hi.y);
        let align = dot(c.d, b.d);
        if align > 0.9999 && fabs(limits.hi.y - d) <= 0.5 {
            filler_between(r, cab, o, w, limits.lo.x, back, front);
            filler_between(r, cab, o, limits.hi.x, -w, back, front);
        } else if fabs(align) < 0.0001 && front - back > 1. {
            if dot(b.d, c.u) > 0. {
                filler_between(r, cab, o, limits.hi.x, -w, -d, d);
            } else {
                filler_between(r, cab, o, w, limits.lo.x, -d, d);
            }
        }
    }
    let walls = p.field(c"walls");
    let mut gaps = [f64::INFINITY; 2];
    for wall in walls.children() {
        if !same_level(wall, cab.item) || is_divider(wall) {
            continue;
        }
        let b = local_box(c.center, c.u, c.d, &WallSet::all(walls).outline(wall));
        if fmin(d, b.hi.y) - fmax(-d, b.lo.y) <= 1. {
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
        filler_between(r, cab, PlanRef::empty(), -w - left, -w, -d, d);
    }
    if right.is_finite() {
        filler_between(r, cab, PlanRef::empty(), w, w + right, -d, d);
    }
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
fn add_splash_piece<'a>(r: &mut Run<'a>, s: Backsplash<'a>) {
    if r.layout.splash.len() >= SPLASH_LIMIT {
        r.layout.limited = true;
        return;
    }
    if let Some(last) = r.layout.splash.last_mut() {
        if last.owner.same_node(s.owner)
            && dist(last.b, s.a) < 0.001
            && dot(last.n, s.n) > 0.9999
            && fabs(last.top - s.top) < 1e-05
            && fabs(last.bottom - s.bottom) < 1e-05
            && last.material == s.material
        {
            last.b = s.b;
            return;
        }
    }
    r.layout.splash.push(s);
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

fn setting_number<'a>(
    lookup: SurfaceLookup<'a>,
    o: PlanRef<'a>,
    name: &CStr,
    fallback: f64,
) -> f64 {
    let value = lookup.cabinet_setting(o, name);
    if value.is_null() {
        fallback
    } else {
        value.scalar_number()
    }
}

fn split_splash<'a>(r: &mut Run<'a>, counter: &Worktop<'a>, edge: &Edge<'a>) {
    let p = r.lookup.plan;
    let o = edge.owner;
    let (a, b) = (edge.a, edge.b);
    let style = r.lookup.cabinet_setting(o, c"backsplash").as_text();
    let len = dist(a, b);
    let z = counter.bottom + counter.thickness;
    if len < 0.5 || style == c"none" {
        return;
    }
    let full = style == c"full";
    let h = if full {
        18.0
    } else {
        clamp(
            setting_number(r.lookup, o, c"backsplashHeight", 4.0),
            0.25,
            120.0,
        )
    };
    let u = unit(sub(b, a));
    let mut spans = Vec::new();
    let owner = o;
    for item in p.field(c"objects").children() {
        if !same_level(item, owner) || !cabinet_spec(r.lookup.loaded, item).is(c"family", c"wall") {
            continue;
        }
        let fp = CabinetUnit::read(r.lookup, item).outline(false);
        let q = local_box(a, u, mul(edge.n, -1.0), corners(&fp));
        let stop = item.num(c"elevation") - z;
        if q.lo.y > 3.0 || q.hi.y < -1.0 || stop <= 0.5 {
            continue;
        }
        spans.extend(clip_span(len, q.lo.x, q.hi.x, stop, full));
    }
    if !edge.wall.is_null() {
        let wall = edge.wall;
        for opening in p.field(c"openings").children() {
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
    let material = r.lookup.cabinet(o, c"backsplash");
    for (t0, t1, top) in splash_bands(len, h, &spans) {
        add_splash_piece(
            r,
            Backsplash {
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

fn in_group(r: &Run<'_>, o: PlanRef<'_>) -> bool {
    r.parts
        .iter()
        .any(|m| m.root == r.root && m.owner.same_node(o))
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

fn decorate<'a>(r: &Run<'a>, top: &Worktop<'a>, a: V, b: V) -> Edge<'a> {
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
            edge.owner = m.owner;
        }
    }
    if role == CAB_CUT {
        return edge;
    }
    let cab = CabinetUnit::read(r.lookup, edge.owner);
    let c = cab.body;
    edge.offset = clamp(
        cab.props
            .field(c"overhangSides")
            .number(overhang_key(dot(n, c.u), dot(n, c.d)), c.overhang),
        0.0,
        120.0,
    );
    edge.exposed = true;
    let owner = edge.owner;
    let walls = r.lookup.plan.field(c"walls");
    let mut best = 3.0001;
    for wall in walls.children() {
        if !same_level(wall, owner) || is_divider(wall) {
            continue;
        }
        let t = ray_distance(mid, n, &WallSet::all(walls).outline(wall));
        if t >= best {
            continue;
        }
        best = t;
        edge.wall = wall;
        edge.offset = t;
        edge.splash = role != CAB_FRONT;
        edge.exposed = false;
    }
    let items = r.lookup.loaded.field(c"items");
    let top_z = top.bottom + top.thickness;
    for o in r.lookup.plan.field(c"objects").children() {
        if !same_level(o, owner) || in_group(r, o) {
            continue;
        }
        let cabinet = !cabinet_spec(r.lookup.loaded, o).is_null();
        if !cabinet && !appliance(items.field(o.text(c"catalogId"))) {
            continue;
        }
        let unit = CabinetUnit::read(r.lookup, o);
        let other = unit.body;
        if other.z >= top_z || other.z + other.height + other.thick < top.bottom - 0.01 {
            continue;
        }
        let t = ray_distance(mid, n, corners(&unit.outline(false)));
        if t >= best {
            continue;
        }
        best = t;
        edge.wall = PlanRef::empty();
        edge.offset = 0.0;
        edge.exposed = false;
        edge.splash = role == CAB_SIDE && cabinet && other.z + other.height > top_z + 0.01;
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

fn overhang_loop<'a>(r: &mut Run<'a>, top: &Worktop<'a>, ring: &[V], outer: bool) -> Vec<V> {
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
                r.layout.limited = true;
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
            let style = r
                .lookup
                .cabinet_setting(prev.owner, c"counterCorner")
                .as_text();
            let round = style == c"rounded";
            if round || style == c"clipped" {
                let width = setting_number(r.lookup, prev.owner, c"counterCornerWidth", 2.0);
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
fn basin_cuts(top: &mut Worktop<'_>, cab: CabinetUnit<'_>, custom: bool) {
    let c = cab.body;
    let layout = cab.basins();
    let bowls = layout.as_slice();
    for &b in bowls {
        if b.apron && !custom
            || b.vessel
            || !inside_ring(top.outline.view(), cabinet_xy(c, b.center.x, b.center.y))
        {
            continue;
        }
        let rim = !c.vanity
            && !b.apron
            && (bowls.len() == 2
                || cab.props.is(c"sink", c"single")
                || cab.props.is(c"sink", c"drop-in"));
        let expand = if b.cooktop {
            -0.5
        } else if rim {
            0.25
        } else {
            0.
        };
        top.holes.edit().append_owned(basin_ring(c, b, expand));
    }
}

fn contains_member(members: PlanRef<'_>, id: &CStr) -> bool {
    members.children().any(|member| member.as_text() == id)
}

/// Finish one top and keep it, or release it when it is empty.
fn record_top<'a>(r: &mut Run<'a>, mut t: Worktop<'a>) {
    if r.layout.tops.len() >= UNIT_LIMIT {
        r.layout.limited = true;
        return;
    }
    let p = r.lookup.plan;
    let owner = t.owner;
    for item in p.field(c"objects").children() {
        let host = item.field(c"host").id();
        if host.is_empty() || !same_level(item, owner) || !contains_member(t.members.view(), host) {
            continue;
        }
        let Some(cut) = fixture_hole(r.lookup.loaded, item) else {
            continue;
        };
        if cut.view().count() >= 3
            && cut
                .view()
                .children()
                .all(|pt| inside_ring(t.outline.view(), pt.xy()))
        {
            t.holes.edit().append_owned(cut);
        }
    }
    t.area = fabs(ring_signed_area(t.outline.view()));
    if t.outline.view().count() < 3 || t.area < 0.01 {
        return;
    }
    if cabinet_spec(r.lookup.loaded, owner).is_null() {
        for hole in p.field(c"countertops").children() {
            let pts = hole.field(c"pts");
            if same_level(owner, hole)
                && hole.flag(c"hole")
                && pts.count() >= 3
                && inside_ring(t.outline.view(), center_of(pts))
            {
                if let Some(copy) = pts.duplicate() {
                    t.holes.edit().append_owned(copy);
                }
            }
        }
    }
    if t.holes.view().count() > 0 {
        t.area = cut_area(t.outline.view(), t.holes.view());
    }
    t.area = fmax(0., t.area);
    let edges = owner.field(c"waterfall");
    if edges.count() != 0 {
        t.waterfall = edge_mask(edges, t.outline.view().count());
    }
    r.layout.tops.push(t);
}

/// The shared sides of a unit, used to divide a joined top among its cabinets.
fn counter_cell<'a>(m: &Unit<'a>) -> TopCell<'a> {
    let mut cell = TopCell {
        owner: m.owner,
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

fn grouped_top(r: &mut Run<'_>) {
    let group: Vec<_> = r.parts.iter().filter(|m| m.root == r.root).collect();
    let cabinets: Vec<_> = group
        .iter()
        .filter(|m| !m.bridge && !m.filler)
        .map(|m| CabinetUnit::read(r.lookup, m.owner))
        .collect();
    let Some(first) = group.iter().find(|m| !m.bridge && !m.filler) else {
        return;
    };
    let (owner, bottom, thickness, material) =
        (first.owner, first.bottom, first.thickness, first.material);
    let edge = r.lookup.cabinet_setting(owner, c"counterEdge").as_text();
    let mut loops: Vec<_> = group.iter().map(|m| corners(&m.fp).to_vec()).collect();
    let start = r.layout.cells.len();
    if loops.len() > 1 {
        r.layout.cells.extend(
            group
                .iter()
                .filter(|m| m.shared != 0)
                .map(|m| counter_cell(m)),
        );
        match join_rings(&loops) {
            Some(joined) => loops = joined,
            None => r.layout.limited = true,
        }
    }
    let cells = start..r.layout.cells.len();
    for ring in &loops {
        if outline_area(ring) <= 0.01 {
            continue;
        }
        let mut t = Worktop {
            bottom,
            thickness,
            material,
            edge,
            cells: cells.clone(),
            ..Worktop::new(owner)
        };
        for cab in &cabinets {
            t.members
                .edit()
                .append_owned(json::Owned::text(cab.item.id()));
        }
        t.outline = owned_ring(overhang_loop(r, &t, ring, true));
        for hole in &loops {
            if outline_area(hole) < 0.
                && hole
                    .first()
                    .is_some_and(|&point| inside_ring(t.outline.view(), point))
            {
                let cut = owned_ring(overhang_loop(r, &t, hole, false));
                t.holes.edit().append_owned(cut);
            }
        }
        for &cab in &cabinets {
            basin_cuts(&mut t, cab, false);
        }
        record_top(r, t);
    }
}

fn default_size(lookup: SurfaceLookup<'_>, family: &CStr, name: &CStr) -> f64 {
    let builtin = lookup.loaded.property(c"cabinets.family");
    lookup
        .plan
        .settings()
        .field(c"cabinets")
        .field(family)
        .number(name, builtin.field(family).num(name))
}

/// A painted surface, then the item's own material, then the cabinet's.
fn custom_material<'a>(
    lookup: SurfaceLookup<'a>,
    item: PlanRef<'a>,
    cabinet: PlanRef<'a>,
    slot: &CStr,
) -> &'a CStr {
    for name in [lookup.override_for(item, slot), item.text(c"material")] {
        if !name.is_empty() {
            return name;
        }
    }
    lookup.cabinet(cabinet, slot)
}

fn manual_tops(r: &mut Run<'_>) {
    let lookup = r.lookup;
    let p = lookup.plan;
    let level = r.level.id();
    for item in p.field(c"countertops").children() {
        let pts = item.field(c"pts");
        if item.flag(c"hole") || !item.is(c"levelId", level) || pts.count() < 3 {
            continue;
        }
        let Some(outline) = pts.duplicate() else {
            continue;
        };
        let mut t = Worktop {
            outline,
            edge: item.text(c"edge"),
            ..Worktop::new(item)
        };
        let mut highest: Option<CabinetUnit<'_>> = None;
        for obj in p.field(c"objects").children() {
            if !same_level(obj, item) || cabinet_spec(lookup.loaded, obj).is_null() {
                continue;
            }
            let cab = CabinetUnit::read(lookup, obj);
            let c = cab.body;
            if !c.top || !inside_ring(t.outline.view(), centroid_of(&cab.outline(false))) {
                continue;
            }
            t.members.edit().append_owned(json::Owned::text(obj.id()));
            if highest.is_none_or(|h| c.z + c.height > h.body.z + h.body.height) {
                highest = Some(cab);
            }
            basin_cuts(&mut t, cab, true);
        }
        let (bottom, thickness) = match highest {
            Some(c) => (c.body.z + c.body.height, c.body.thick),
            None => (
                default_size(lookup, c"base", c"height"),
                default_size(lookup, c"base", c"counterThickness"),
            ),
        };
        t.bottom = item.number(c"bottom", bottom);
        t.thickness = clamp(item.number(c"thickness", thickness), 0.25, 120.);
        t.material = custom_material(
            lookup,
            item,
            highest.map_or(item, |c| c.item),
            c"countertop",
        );
        if t.edge.is_empty() {
            t.edge = lookup.cabinet_setting(item, c"counterEdge").as_text();
        }
        record_top(r, t);
    }
    for item in p.field(c"backsplashes").children() {
        let (bottom, top) = (item.num(c"bottom"), item.num(c"top"));
        if !item.is(c"levelId", level) || length(item.direction()) < 0.1 || top <= bottom {
            continue;
        }
        add_splash_piece(
            r,
            Backsplash {
                a: item.point(c"a"),
                b: item.point(c"b"),
                n: mul(unit(item.point(c"n")), -1.),
                bottom,
                top,
                thickness: clamp(item.number(c"thickness", 0.75), 0.05, 24.),
                owner: item,
                material: custom_material(lookup, item, item, c"backsplash"),
            },
        );
    }
}

pub(crate) fn kitchen_layout<'a>(
    lookup: SurfaceLookup<'a>,
    level: PlanRef<'a>,
) -> KitchenLayout<'a> {
    let mut r = Run::new(lookup, level);
    let fillers = lookup
        .plan
        .settings()
        .field(c"cabinets")
        .option(c"autoFillers", true);
    let level_id = level.id();
    for item in lookup.plan.field(c"objects").children() {
        if !item.is(c"levelId", level_id) {
            continue;
        }
        let bridge = cabinet_spec(lookup.loaded, item).is_null();
        if bridge && (item.num(c"height") > 36. || !fits_under(item.text(c"catalogId"))) {
            continue;
        }
        let cab = CabinetUnit::read(lookup, item);
        if (cab.body.top || bridge) && !custom_above(cab) {
            add_unit(&mut r, cab, cab.outline(true), bridge, false);
        }
        if fillers && !bridge {
            find_fillers(&mut r, cab);
        }
        if r.parts.len() >= UNIT_LIMIT {
            r.layout.limited = true;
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
    r.layout
}

/// # Safety
/// Keep the plan, level and active catalog readable until all borrowed
/// names and identities have been consumed. Free the returned arrays once.
#[no_mangle]
pub unsafe extern "C" fn counter_runs(p: *mut Json, level: *mut Json) -> Kitchen {
    let layout = unsafe { kitchen_layout(SurfaceLookup::active(p), PlanRef::from_raw(level)) };
    layout.into_native()
}

/// # Safety
/// A non-null argument points to an exclusively owned, unchanged result
/// of counter_runs or a previously cleared record. Copies must not be freed.
#[no_mangle]
pub unsafe extern "C" fn free_kitchen(kit: *mut Kitchen) {
    let Some(out) = (unsafe { kit.as_mut() }) else {
        return;
    };
    let kit = std::mem::take(out);
    if kit.n > 0 && !kit.tops.is_null() {
        // SAFETY: into_native initialized every top in this array and
        // transferred ownership of each of its four optional allocations.
        for top in unsafe { std::slice::from_raw_parts(kit.tops, kit.n as usize) } {
            unsafe {
                free(top.waterfall.cast());
                drop(top.members);
                drop(top.outline);
                drop(top.holes);
            }
        }
    }
    // SAFETY: the cell array may be shared by multiple tops and is
    // released only here. The caller's original record is already empty.
    unsafe {
        free(kit.tops.cast());
        free(kit.splash.cast());
        free(kit.fill.cast());
        free(kit.cells.cast());
    }
}

fn save_counter<'a>(
    plan: &'a mut PlanEdit<'_>,
    level: &CStr,
    mut ring: json::Owned,
    hole: bool,
) -> Option<PlanEdit<'a>> {
    if ring.view().count() < 3 || fabs(ring_signed_area(ring.view())) < 0.5 {
        return None;
    }
    if hole {
        let center = center_of(ring.view());
        let found = plan.view().field(c"countertops").children().any(|top| {
            top.is(c"levelId", level)
                && !top.flag(c"hole")
                && inside_ring(top.field(c"pts"), center)
        });
        if !found {
            return None;
        }
    }
    if !normalize_ring(ring.edit()) {
        return None;
    }
    let mut item = plan.append_entity(c"countertops", Some(level));
    if item.view().is_null() {
        return None;
    }
    item.replace(c"pts", ring);
    if hole {
        item.set_flag(c"hole", true);
    }
    Some(item)
}

/// # Safety
/// The drawing must be writable. Level and ring may be borrowed from it
/// and must be readable until copied. The result belongs to the drawing.
#[no_mangle]
pub unsafe extern "C" fn add_counter(
    p: *mut Json,
    level: *mut Json,
    ring: *mut Json,
    hole: bool,
) -> *mut Json {
    if p.is_null() || level.is_null() {
        return null_mut();
    }
    let id = unsafe { PlanRef::from_raw(level) }.id().to_owned();
    let Some(copy) = unsafe { PlanRef::from_raw(ring) }.duplicate() else {
        return null_mut();
    };
    save_counter(&mut unsafe { PlanEdit::from_raw(p) }, &id, copy, hole)
        .map_or(null_mut(), |mut row| row.as_mut_ptr())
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

fn save_splash<'a>(
    plan: &'a mut PlanEdit<'_>,
    library: PlanRef<'_>,
    level: &CStr,
    a: V,
    b: V,
) -> Option<PlanEdit<'a>> {
    let walls = plan.view().field(c"walls");
    let (wall, u, n) = nearest_face(walls, level, a)?;
    let start = add(wall.point(c"a"), mul(n, wall.num(c"thickness") * 0.5));
    let mut t0 = dot(sub(a, start), u);
    let mut t1 = dot(sub(b, start), u);
    if fabs(t0 - t1) < 1. {
        t0 -= 12.;
        t1 = t0 + 24.;
    }
    let lo = fmax(0., round(fmin(t0, t1)));
    let hi = fmin(length(wall.direction()), round(fmax(t0, t1)));
    if hi - lo < 1. {
        return None;
    }
    let wall_id = wall.id().to_owned();
    let lookup = SurfaceLookup {
        plan: plan.view(),
        library,
        loaded: library,
    };
    let z = default_size(lookup, c"base", c"height")
        + default_size(lookup, c"base", c"counterThickness");
    let top = fmax(z + 4., default_size(lookup, c"wall", c"bottom"));
    let mut panel = plan.append_entity(c"backsplashes", Some(level));
    if panel.view().is_null() {
        return None;
    }
    panel.set_point(c"a", add(start, mul(u, lo)));
    panel.set_point(c"b", add(start, mul(u, hi)));
    panel.set_point(c"n", n);
    panel.set_text(c"wallId", &wall_id);
    panel.set_number(c"bottom", z);
    panel.set_number(c"top", top);
    panel.set_number(c"thickness", 0.75);
    Some(panel)
}

/// # Safety
/// The caller lends an editable plan and readable level. The active
/// catalog is stable and separate from the plan for this operation.
#[no_mangle]
pub unsafe extern "C" fn add_splash(p: *mut Json, level: *mut Json, a: V, b: V) -> *mut Json {
    if p.is_null() || level.is_null() {
        return null_mut();
    }
    // SAFETY: copy the level ID before editing its parent tree.
    let id = unsafe { PlanRef::from_raw(level) }.id().to_owned();
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    save_splash(&mut unsafe { PlanEdit::from_raw(p) }, lib, &id, a, b)
        .map_or(null_mut(), |mut row| row.as_mut_ptr())
}

#[derive(Clone, Copy)]
enum CounterStroke {
    Splash(V, V),
    Rectangle { a: V, b: V, hole: bool },
    Empty,
}

impl CounterStroke {
    fn read(cmd: i32, mut a: V, mut b: V) -> Option<Self> {
        match cmd {
            SPLASH_DRAW => Some(Self::Splash(a, b)),
            COUNTER_DRAW | COUNTER_HOLE => {
                if dist(a, b) < 1. {
                    b = add(a, v(12., 12.));
                    a = sub(a, v(12., 12.));
                }
                if fabs(a.x - b.x) < 1. || fabs(a.y - b.y) < 1. {
                    return Some(Self::Empty);
                }
                Some(Self::Rectangle {
                    a,
                    b,
                    hole: cmd == COUNTER_HOLE,
                })
            }
            _ => None,
        }
    }

    fn store<'a>(
        self,
        plan: &'a mut PlanEdit<'_>,
        library: PlanRef<'_>,
        level: &CStr,
    ) -> Option<PlanEdit<'a>> {
        match self {
            Self::Splash(a, b) => save_splash(plan, library, level, a, b),
            Self::Rectangle { a, b, hole } => save_counter(
                plan,
                level,
                owned_ring([a, v(b.x, a.y), b, v(a.x, b.y)]),
                hole,
            ),
            Self::Empty => None,
        }
    }

    /// # Safety
    /// Run on the UI thread between drawing mutations. Selection and
    /// change notifications may enter the editor again.
    unsafe fn apply(self) {
        if matches!(self, Self::Empty) || !on_editor_thread() {
            return;
        }
        let item = {
            // SAFETY: take copies before editing the document. Neither the
            // plan edit nor a borrowed catalog row escapes to a callback.
            let level = unsafe { PlanRef::from_raw(floor_data()) }.id().to_owned();
            let lib = unsafe { PlanRef::from_raw(scene_library().data) };
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            self.store(&mut drawing, lib, &level)
                .map(|mut row| row.as_mut_ptr())
        };
        if let Some(item) = item {
            // SAFETY: item is the row just appended to this drawing.
            unsafe { select_one(item) };
            // Publish last, with all drawing views released.
            unsafe { changed(true) };
        } else {
            // SAFETY: the notice text is static.
            unsafe {
                notice(if matches!(self, Self::Splash(..)) {
                    wide_ptr!("Draw along the face of a wall.")
                } else {
                    wide_ptr!("Draw a hole inside a custom countertop.")
                })
            };
        }
    }
}

/// # Safety
/// Called on the UI thread with a live drawing.
pub(crate) unsafe fn draw_counter(a: V, b: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(stroke) = CounterStroke::read(app().variant.get(), a, b) else {
        return false;
    };
    unsafe { stroke.apply() };
    true
}

/// # Safety
/// The caller supplies the same editor state as draw_counter.
#[no_mangle]
pub unsafe extern "C" fn custom_counter_draw(a: V, b: V) -> bool {
    unsafe { draw_counter(a, b) }
}

struct SavedTop {
    outline: json::Owned,
    material: CString,
    bottom: f64,
    thickness: f64,
    edge: CString,
}

fn selected_tops<'a>(
    lookup: SurfaceLookup<'a>,
    level: PlanRef<'a>,
    members: &HashSet<CString>,
) -> Vec<SavedTop> {
    kitchen_layout(lookup, level)
        .tops
        .into_iter()
        .filter_map(|t| {
            let chosen = t
                .members
                .view()
                .children()
                .any(|m| members.contains(m.as_text()));
            if !chosen || cabinet_spec(lookup.loaded, t.owner).is_null() {
                return None;
            }
            Some(SavedTop {
                outline: t.outline,
                material: t.material.to_owned(),
                bottom: t.bottom,
                thickness: t.thickness,
                edge: t.edge.to_owned(),
            })
        })
        .collect()
}

fn generate_rows(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    identities: impl Iterator<Item = *mut Json>,
) -> std::ops::Range<i32> {
    let mut floors = HashSet::new();
    let mut members = HashSet::new();
    let source = drawing.view();
    for identity in identities {
        let item = source.field(c"objects").resolve_child(identity);
        let spec = cabinet_spec(library, item);
        if item.is_null()
            || spec.is_null()
            || !cabinet_shape(spec, item).top
            || group_locked(library, source, c"objects", item)
        {
            return 0..0;
        }
        floors.insert(item.text(c"levelId").to_owned());
        members.insert(item.id().to_owned());
    }
    let start = source.field(c"countertops").count();
    let count = source.field(c"levels").count();
    for index in 0..count {
        let lookup = SurfaceLookup {
            plan: drawing.view(),
            library,
            loaded: library,
        };
        let level = lookup.plan.field(c"levels").at(index);
        if !floors.contains(level.id()) {
            continue;
        }
        let id = level.id().to_owned();
        // Read a floor's entire layout before inserting its new tops.
        for t in selected_tops(lookup, level, &members) {
            let Some(mut row) = save_counter(&mut drawing, &id, t.outline, false) else {
                continue;
            };
            row.set_text(c"material", &t.material);
            row.set_number(c"bottom", t.bottom);
            row.set_number(c"thickness", t.thickness);
            if !t.edge.is_empty() {
                row.set_text(c"edge", &t.edge);
            }
        }
    }
    start..drawing.view().field(c"countertops").count()
}

/// # Safety
/// Run on the editor thread with a stable catalog, a readable selection
/// and a writable drawing. Selection updates do not dispatch messages.
pub(crate) unsafe fn generate_counters() -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    // SAFETY: selection entries are used as identities, never dereferenced.
    let (drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let rows = generate_rows(
        drawing,
        library,
        (0..selection_count()).map(|i| selected_at(i)),
    );
    let count = rows.len() as i32;
    if count > 0 {
        // SAFETY: the append pass is complete. Only saved items are selected.
        let list = unsafe { PlanRef::from_raw(plan()) }.field(c"countertops");
        unsafe { select_one(null_mut()) };
        for index in rows {
            let item = list.at(index);
            if item.is_null() || !unsafe { toggle_selection(item.as_ptr().cast_mut()) } {
                break;
            }
        }
    }
    count
}

/// # Safety
/// The same editor state as generate_counters must be live.
#[no_mangle]
pub unsafe extern "C" fn counter_from_selection() -> i32 {
    unsafe { generate_counters() }
}

/// The key of one painted surface, or None when it exceeds the native buffer.
fn surface_key(id: &CStr, slot: &CStr) -> Option<CString> {
    let text = [id.to_bytes(), b":", slot.to_bytes()].concat();
    if text.len() >= KEY_SIZE {
        return None;
    }
    CString::new(text).ok()
}

fn finish_keys<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>, slot: &CStr) -> Vec<CString> {
    let level = lookup.plan.field(c"levels").find_id(item.text(c"levelId"));
    let mut keys = Vec::new();
    for top in kitchen_layout(lookup, level).tops {
        let members = top.members.view();
        if cabinet_spec(lookup.loaded, top.owner).is_null() || !contains_member(members, item.id())
        {
            continue;
        }
        keys.extend(
            members
                .children()
                .filter_map(|m| surface_key(m.as_text(), slot)),
        );
    }
    keys
}

fn apply_finish(mut plan: PlanEdit<'_>, keys: &[CString], name: Option<&CStr>) -> bool {
    let mut materials = plan.ensure_object(c"materials");
    let mut changed = false;
    for key in keys {
        if let Some(name) = name {
            if !materials.view().is(key, name) {
                materials.set_text(key, name);
                changed = true;
            }
        } else if materials.view().has(key) {
            materials.unset(key);
            changed = true;
        }
    }
    changed
}

/// # Safety
/// The drawing is writable. The item, slot and optional terminated name
/// may borrow plan storage and must be readable until the edit starts.
#[no_mangle]
pub unsafe extern "C" fn change_counter_finish(
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
    name: *mut i8,
) -> bool {
    if p.is_null() || o.is_null() || slot.is_null() {
        return false;
    }
    let keys = unsafe {
        finish_keys(
            SurfaceLookup::active(p),
            PlanRef::from_raw(o),
            CStr::from_ptr(slot),
        )
    };
    let name = (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_owned());
    apply_finish(unsafe { PlanEdit::from_raw(p) }, &keys, name.as_deref())
}

struct CounterForm {
    splash: bool,
    title: &'static [u16],
    defaults: json::Owned,
    fields: InspectorFields,
    edges: Vec<(CString, bool)>,
}

impl CounterForm {
    fn prepare<'a>(
        lookup: SurfaceLookup<'a>,
        level: PlanRef<'a>,
        catalog: PlanRef<'_>,
        item: PlanRef<'a>,
        splash: bool,
    ) -> Option<Self> {
        let hole = item.flag(c"hole");
        let mut defaults = item.duplicate()?;
        let mut fields = InspectorFields::default();
        let mut edges = Vec::new();
        let title: &'static [u16] = if splash {
            let page = wide_str!("Backsplash");
            fields
                .add(page, c"bottom", wide_str!("Bottom above floor"), DISTANCE)
                .range(36., -600., 6000.);
            fields
                .add(page, c"top", wide_str!("Top above floor"), DISTANCE)
                .range(54., -600., 6000.);
            fields
                .add(page, c"thickness", wide_str!("Thickness"), POSITIVE)
                .range(0.75, 0.05, 24.);
            fields
                .add(page, c"material", wide_str!("Material"), CHOICE)
                .shared_items(&finish_picker(lookup.loaded, catalog, lookup.plan));
            if item.text(c"material").is_empty() {
                defaults
                    .edit()
                    .set_text(c"material", lookup.cabinet(item, c"backsplash"));
            }
            wide_str!("Custom Backsplash")
        } else {
            let page = wide_str!("Countertop");
            fields.add(page, c"label", wide_str!("Label"), LABEL);
            if hole {
                wide_str!("Custom Counter Hole")
            } else {
                for top in kitchen_layout(lookup, level).tops {
                    if top.owner.same_node(item) {
                        let mut row = defaults.edit();
                        row.set_number(c"bottom", top.bottom);
                        row.set_number(c"thickness", top.thickness);
                        row.set_text(c"material", top.material);
                        row.set_text(c"edge", top.edge);
                    }
                }
                fields
                    .add(page, c"bottom", wide_str!("Bottom above floor"), DISTANCE)
                    .range(34.5, -600., 6000.);
                fields
                    .add(page, c"thickness", wide_str!("Thickness"), POSITIVE)
                    .range(1.5, 0.25, 120.);
                fields
                    .add(page, c"edge", wide_str!("Edge profile"), CHOICE)
                    .options(c"square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose");
                fields
                    .add(page, c"material", wide_str!("Material"), CHOICE)
                    .shared_items(&finish_picker(lookup.loaded, catalog, lookup.plan));
                fields.add(
                    page,
                    c"inherit",
                    wide_str!("Use cabinet height and thickness"),
                    CHECK_BOX,
                );
                let outline = outline_points(item.field(c"pts"));
                if (1..=2048).contains(&outline.len()) {
                    let mask = edge_mask(item.field(c"waterfall"), outline.len() as i32);
                    for (i, ((a, b), on)) in ring_sides(&outline).zip(mask).enumerate() {
                        let path = CString::new(format!("edge{i}")).ok()?;
                        let label: Vec<_> = format!("Edge {} ({:.2} in)", i + 1, dist(a, b))
                            .encode_utf16()
                            .chain([0])
                            .collect();
                        fields
                            .add(wide_str!("Waterfall ends"), &path, &label, CHECK_BOX)
                            .initial(f64::from(u8::from(on)));
                        edges.push((path, on));
                    }
                }
                wide_str!("Custom Countertop")
            }
        };
        Some(Self {
            splash,
            title,
            defaults,
            fields,
            edges,
        })
    }

    fn commit(self, mut drawing: PlanEdit<'_>, index: i32, mut values: json::Owned) -> bool {
        let (group, slot) = if self.splash {
            (c"backsplashes", c"backsplash")
        } else {
            (c"countertops", c"countertop")
        };
        let original = drawing.view().field(group).at(index);
        if original.is_null() {
            return false;
        }
        let height = |name: &CStr| values.view().number(name, original.num(name));
        if self.splash && height(c"top") <= height(c"bottom") {
            return false;
        }
        let surface = if values.view().has(c"material") {
            surface_key(original.id(), slot)
        } else {
            None
        };
        let mut row = drawing.field(group).into_at(index);
        if !self.edges.is_empty() {
            let mut ends = Vec::new();
            for (i, (path, on)) in self.edges.into_iter().enumerate() {
                if values.view().option(&path, on) {
                    ends.push(i as f64);
                }
                values.edit().unset(&path);
            }
            if ends.is_empty() {
                row.unset(c"waterfall");
            } else {
                row.set_numbers(c"waterfall", &ends);
            }
        }
        let inherit = values.view().flag(c"inherit");
        values.edit().unset(c"inherit");
        row.merge(values);
        if inherit {
            row.unset(c"bottom");
            row.unset(c"thickness");
        }
        if let Some(name) = surface {
            drawing.field(c"materials").unset(&name);
        }
        true
    }
}

/// # Safety
/// Run on the UI thread with a live editor and writable drawing. The
/// identity is compared only against the current list of saved objects.
pub(crate) unsafe fn edit_counter(identity: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let (row, mut form) = {
        // SAFETY: no callbacks are made while preparing the owned form.
        let lookup = unsafe { SurfaceLookup::active(plan()) };
        let Some((group, _, item)) = stored_entity(lookup.plan, identity) else {
            return false;
        };
        let splash = group == c"backsplashes";
        if !splash && group != c"countertops" {
            return false;
        }
        let Some(row) = DrawingRow::capture(lookup.plan, group, identity) else {
            return true;
        };
        let (level, catalog) = unsafe {
            (
                PlanRef::from_raw(floor_data()),
                PlanRef::from_raw(app().catalog.get()),
            )
        };
        let Some(form) = CounterForm::prepare(lookup, level, catalog, item, splash) else {
            return true;
        };
        (row, form)
    };
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return true;
    };
    let mut values = json::Owned::empty_object();
    let options = Inspector {
        defaults: form.defaults.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the modal inspector borrows only the form's private data.
    if !unsafe { form.fields.edit_using(form.title, &mut values, options) }
        || !unsafe { mark.current() }
    {
        return true;
    }
    // SAFETY: re-resolve the destination after modal reentry. No old
    // drawing pointer is dereferenced, even for a replacement with the same ID.
    let p = plan();
    let Some(index) = row.locate(unsafe { PlanRef::from_raw(p) }) else {
        return true;
    };
    if form.commit(unsafe { PlanEdit::from_raw(p) }, index, values) {
        unsafe { changed(true) };
    } else {
        unsafe { notice(wide_ptr!("The top of the panel must be above its bottom.")) };
    }
    true
}

/// # Safety
/// Same editor requirements as edit_counter.
#[no_mangle]
pub unsafe extern "C" fn custom_counter_spec(o: *mut Json) -> bool {
    unsafe { edit_counter(o) }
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
        Unit::new(
            PlanRef::empty(),
            c,
            rect(x0, 0.0, x1, 24.0),
            false,
            false,
            material,
            root,
        )
    }

    fn bridge(x0: f64, x1: f64, root: usize) -> Unit<'static> {
        let c = Cabinet {
            height: 34.0,
            ..Default::default()
        };
        Unit::new(
            PlanRef::empty(),
            c,
            rect(x0, 0.0, x1, 24.0),
            true,
            false,
            c"",
            root,
        )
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
    fn single_click_counter_is_centered_and_invalid_holes_do_not_append() {
        let mut plan = json::Owned::empty_object();
        let pos = v(50., 80.);
        let top = CounterStroke::read(COUNTER_DRAW, pos, pos).unwrap();
        let mut drawing = plan.edit();
        let row = top.store(&mut drawing, PlanRef::empty(), c"L").unwrap();
        let points = row.view().field(c"pts");
        assert_eq!(points.count(), 4);
        assert_eq!(ring_signed_area(points).abs(), 576.);
        assert_eq!(dist(center_of(points), pos), 0.);
        let fail = CounterStroke::read(COUNTER_HOLE, v(1., 1.), v(4., 8.)).unwrap();
        assert!(fail.store(&mut drawing, PlanRef::empty(), c"L").is_none());
        assert_eq!(drawing.view().field(c"countertops").count(), 1);
        assert!(matches!(
            CounterStroke::read(COUNTER_DRAW, pos, v(50., 95.)),
            Some(CounterStroke::Empty)
        ));
        assert!(CounterStroke::read(-1, pos, pos).is_none());
    }

    #[test]
    fn edit_counter_keeps_unedited_edges_and_discards_transient_fields() {
        let mut p=json::Owned::from_bytes(br#"{"countertops":[{"id":"a","waterfall":[1],"bottom":21,"thickness":3}],"materials":{"a:countertop":"oak","b:countertop":"red"}}"#).unwrap();
        let form = CounterForm {
            splash: false,
            title: &[],
            fields: InspectorFields::default(),
            defaults: json::Owned::empty_object(),
            edges: vec![(c"edge0".to_owned(), false), (c"edge1".to_owned(), true)],
        };
        let values =
            json::Owned::from_bytes(br#"{"material":"pine","edge0":true,"inherit":true}"#).unwrap();
        assert!(form.commit(p.edit(), 0, values));
        let row = p.view().field(c"countertops").at(0);
        assert_eq!(row.text(c"material"), c"pine");
        assert_eq!(edge_mask(row.field(c"waterfall"), 2), [true, true]);
        for name in [c"edge0", c"edge1", c"inherit", c"bottom", c"thickness"] {
            assert!(!row.has(name));
        }
        assert!(!p.view().field(c"materials").has(c"a:countertop"));
        assert_eq!(p.view().field(c"materials").text(c"b:countertop"), c"red");
    }

    #[test]
    fn invalid_panel_height_does_not_change_the_saved_finish_or_dimensions() {
        let mut p=json::Owned::from_bytes(br#"{"backsplashes":[{"id":"a","bottom":36,"top":50}],"materials":{"a:backsplash":"oak"}}"#).unwrap();
        let form = CounterForm {
            splash: true,
            title: &[],
            fields: InspectorFields::default(),
            defaults: json::Owned::empty_object(),
            edges: Vec::new(),
        };
        let before = p.view().stamp(0);
        assert!(!form.commit(
            p.edit(),
            0,
            json::Owned::from_bytes(br#"{"top":36,"material":"pine"}"#).unwrap()
        ));
        assert_eq!(p.view().stamp(0), before);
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

    fn edges(points: &[V], offsets: &[f64]) -> Vec<Edge<'static>> {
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
        let piece = |x: f64| Backsplash {
            a: v(x, 0.),
            b: v(x + 1., 0.),
            n: v(0., 1.),
            bottom: 36.,
            top: 40.,
            thickness: 0.75,
            owner: PlanRef::empty(),
            material: c"tile",
        };
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            library: PlanRef::empty(),
            loaded: PlanRef::empty(),
        };
        let mut r = Run::new(lookup, PlanRef::empty());
        add_splash_piece(&mut r, piece(0.));
        add_splash_piece(&mut r, piece(1.));
        assert_eq!((r.layout.splash.len(), r.layout.splash[0].b.x), (1, 2.));
        r.layout.splash.resize(SPLASH_LIMIT, piece(9.));
        add_splash_piece(&mut r, piece(50.));
        assert!(r.layout.limited && r.layout.splash.len() == SPLASH_LIMIT);
        r.layout.cells = (0..3)
            .map(|i| counter_cell(&base(0., 1., c"", i)))
            .collect();
        let top = |cells| Worktop {
            cells,
            ..Worktop::new(PlanRef::empty())
        };
        r.layout.tops = vec![top(3..3), top(1..3)];
        assert_eq!(r.layout.cells(&r.layout.tops[1]).len(), 2);
        let mut native = r.layout.into_native();
        assert!(native.limited && native.fill.is_null() && native.nf == 0);
        assert_eq!((native.n, native.ncells, native.ns), (2, 3, 16384));
        // SAFETY: the two records came directly from into_native and
        // are consumed before we release their shared cell allocation.
        let tops = unsafe { std::slice::from_raw_parts(native.tops, 2) };
        assert!(tops[0].cells.is_null());
        assert_eq!(tops[1].cells, native.cells.wrapping_add(1));
        unsafe {
            free_kitchen(&mut native);
            free_kitchen(&mut native);
            free_kitchen(null_mut());
        }
        assert!(native.tops.is_null() && native.cells.is_null() && native.splash.is_null());
        assert_eq!((native.n, native.ns, native.ncells), (0, 0, 0));
    }
}
