//! Plan geometry: polygons, wall joints and finishes, room detection.
//!
//! Exported functions keep the C ABI and read plan nodes through raw pointers.
//! They copy or borrow what they need, then pass it to safe functions that use
//! slices and owned buffers. Only blocks a caller releases with `free` come
//! from the CRT allocator.

use crate::*;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::f64::consts::TAU;
use std::ffi::CStr;
use std::mem::MaybeUninit;

const fn key(name: &CStr) -> *mut i8 {
    name.as_ptr().cast_mut()
}

fn end_name(second: bool) -> &'static CStr {
    if second {
        c"b"
    } else {
        c"a"
    }
}

/// Borrow `n` initialized values. Null and empty C arrays become empty slices.
/// The caller must not write to the array while the slice is in use.
unsafe fn view<'a, T>(p: *const T, n: i32) -> &'a [T] {
    if p.is_null() || n <= 0 {
        &[]
    } else {
        std::slice::from_raw_parts(p, n as usize)
    }
}

/// Borrow a writable C array that may still hold uninitialized memory.
unsafe fn output<'a, T>(p: *mut T, n: i32) -> &'a mut [MaybeUninit<T>] {
    if p.is_null() || n <= 0 {
        &mut []
    } else {
        std::slice::from_raw_parts_mut(p.cast(), n as usize)
    }
}

/// A caller could pass overlapping buffers. Snapshot the points in that case,
/// because a shared and a mutable slice must never cover the same memory.
unsafe fn input<'a>(p: *const V, n: i32, out: *const V, capacity: i32) -> Cow<'a, [V]> {
    let points = view(p, n);
    let range = points.as_ptr_range();
    let start = out as usize;
    let end = start + capacity.max(0) as usize * size_of::<V>();
    if (range.start as usize) < end && start < range.end as usize {
        Cow::Owned(points.to_vec())
    } else {
        Cow::Borrowed(points)
    }
}

/// The faces ABI uses a non-null edge pointer even for a successful empty result.
fn export<T: Copy>(values: &[T]) -> *mut T {
    if values.is_empty() {
        // SAFETY: a new allocation with no elements is only used as a sentinel.
        unsafe { resize(null_mut(), 1).cast() }
    } else {
        crt_copy(values)
    }
}

fn ring_points(ring: PlanRef<'_>) -> impl Iterator<Item = V> + '_ {
    ring.children().map(PlanRef::xy)
}

/// Numeric order with equal zeros. NaN has a fixed place, since the standard
/// sorts may panic when a comparison is inconsistent.
fn order(a: f64, b: f64) -> Ordering {
    (a + 0.0).total_cmp(&(b + 0.0))
}

/// The probe order of the Windows CRT `bsearch`, which decides the match among
/// equal keys. `compare` orders the key against an item. Returns its index.
pub(crate) fn crt_search<T>(items: &[T], compare: impl Fn(&T) -> Ordering) -> Option<usize> {
    let mut lo = 0;
    let mut num = items.len();
    while num != 0 {
        let half = num / 2;
        if half == 0 {
            return compare(&items[lo]).is_eq().then_some(lo);
        }
        let below = if num & 1 != 0 { half } else { half - 1 };
        let mid = lo + below;
        match compare(&items[mid]) {
            Ordering::Equal => return Some(mid),
            Ordering::Less => num = below,
            Ordering::Greater => {
                lo = mid + 1;
                num = half;
            }
        }
    }
    None
}

/// The order of equal elements decides which branch wins at a through junction,
/// and is visible in saved wall regions. Follow the Windows CRT `qsort` exactly
/// so existing plans keep their joints. Indices stay in bounds even when a
/// comparison is inconsistent.
pub(crate) fn crt_sort<T>(items: &mut [T], compare: impl Fn(&T, &T) -> Ordering) {
    // Sorting only the smaller half recursively bounds stack use to log2(n).
    // This also keeps the many short sorts off the heap.
    fn sort<T>(mut items: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
        let above = |items: &[T], a: usize, b: usize| compare(&items[a], &items[b]).is_gt();
        let same = |items: &[T], a: usize, b: usize| compare(&items[a], &items[b]).is_eq();
        while items.len() >= 2 {
            if items.len() <= 8 {
                for hi in (1..items.len()).rev() {
                    let mut max = 0;
                    for i in 1..=hi {
                        if above(items, i, max) {
                            max = i;
                        }
                    }
                    items.swap(max, hi);
                }
                return;
            }
            let hi = items.len() - 1;
            let mut mid = items.len() / 2;
            for (a, b) in [(0, mid), (0, hi), (mid, hi)] {
                if above(items, a, b) {
                    items.swap(a, b);
                }
            }
            let mut left = 0;
            let mut right = hi;
            loop {
                if mid > left {
                    left += 1;
                    while left < mid && !above(items, left, mid) {
                        left += 1;
                    }
                }
                if mid <= left {
                    left += 1;
                    while left <= hi && !above(items, left, mid) {
                        left += 1;
                    }
                }
                right -= 1;
                while right > mid && above(items, right, mid) {
                    right -= 1;
                }
                if right < left {
                    break;
                }
                items.swap(left, right);
                if mid == right {
                    mid = left;
                }
            }
            // Elements equal to the pivot are already in place.
            right += 1;
            if mid < right {
                right -= 1;
                while right > mid && same(items, right, mid) {
                    right -= 1;
                }
            }
            if mid >= right {
                right -= 1;
                while right > 0 && same(items, right, mid) {
                    right -= 1;
                }
            }
            let (low, high) = items.split_at_mut(left);
            let low = &mut low[..=right];
            let (short, long) = if low.len() < high.len() {
                (low, high)
            } else {
                (high, low)
            };
            if short.len() > 1 {
                sort(short, compare);
            }
            items = long;
        }
    }
    sort(items, &compare);
}

/// Each side of a closed ring, starting with the first two points.
fn sides(mut points: impl Iterator<Item = V>) -> impl Iterator<Item = (V, V)> {
    let first = points.next();
    let mut start = first;
    points
        .chain(first)
        .filter_map(move |end| start.replace(end).map(|start| (start, end)))
}

fn doubled_area(points: impl Iterator<Item = V>) -> f64 {
    sides(points).fold(0.0, |area, (a, b)| area + cross(a, b))
}

pub(crate) fn owned_point(p: V) -> json::Owned {
    let mut row = json::Owned::empty_object();
    row.edit().set_xy(p);
    row
}

#[no_mangle]
pub extern "C" fn point(p: V) -> *mut Json {
    owned_point(p).into_raw()
}

pub(crate) fn owned_ring(points: impl IntoIterator<Item = V>) -> json::Owned {
    let mut ring = json::Owned::empty_array();
    let mut out = ring.edit();
    for p in points {
        out.append_owned(owned_point(p));
    }
    ring
}

#[no_mangle]
pub unsafe extern "C" fn setpt(j: *mut Json, key: *mut i8, p: V) {
    let c = get(j, key);
    if c.is_null() || (*c).kind != OBJECT {
        put(j, key, point(p));
    } else {
        setxy(c, p);
    }
}

#[no_mangle]
pub extern "C" fn closest(p: V, a: V, b: V) -> V {
    let d = sub(b, a);
    let n = dot(d, d);
    if n < 1e-12 {
        a
    } else {
        add(a, mul(d, clamp(dot(sub(p, a), d) / n, 0.0, 1.0)))
    }
}

pub(crate) fn contains(ring: &[V], p: V) -> bool {
    let Some(mut b) = ring.last().copied() else {
        return false;
    };
    let mut hit = false;
    for &a in ring {
        if (a.y > p.y) != (b.y > p.y) && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x {
            hit = !hit;
        }
        b = a;
    }
    hit
}

#[no_mangle]
pub unsafe extern "C" fn inside(p: V, poly: *mut V, n: i32) -> bool {
    contains(view(poly, n), p)
}

const EMPTY: Bounds = Bounds {
    lo: V { x: 0.0, y: 0.0 },
    hi: V { x: 0.0, y: 0.0 },
    valid: false,
};

pub(crate) fn grow(b: &mut Bounds, p: V) {
    // NaN fails this comparison as well.
    if !(fabs(p.x) <= 1e8 && fabs(p.y) <= 1e8) {
        return;
    }
    if !b.valid {
        *b = Bounds {
            lo: p,
            hi: p,
            valid: true,
        };
    }
    b.lo = v(fmin(b.lo.x, p.x), fmin(b.lo.y, p.y));
    b.hi = v(fmax(b.hi.x, p.x), fmax(b.hi.y, p.y));
}

fn bounds_of(points: &[V]) -> Bounds {
    let mut b = EMPTY;
    for &p in points {
        grow(&mut b, p);
    }
    b
}

#[no_mangle]
pub unsafe extern "C" fn include(b: *mut Bounds, p: V) {
    grow(&mut *b, p);
}

/// Keep the part of a polygon at or beyond `threshold` along `normal`. Returns
/// None when the result does not fit.
fn clip(points: &[V], normal: V, threshold: f64, out: &mut [MaybeUninit<V>]) -> Option<usize> {
    clipped_points(points, normal, threshold, |i, p| {
        out.get_mut(i)?.write(p);
        Some(())
    })
}

pub(crate) fn clip_into(points: &[V], normal: V, threshold: f64, out: &mut [V]) -> usize {
    clipped_points(points, normal, threshold, |i, p| {
        *out.get_mut(i)? = p;
        Some(())
    })
    .unwrap_or(0)
}

fn clipped_points(
    points: &[V],
    normal: V,
    threshold: f64,
    mut write: impl FnMut(usize, V) -> Option<()>,
) -> Option<usize> {
    let mut n = 0;
    let mut keep = |p: V| {
        write(n, p)?;
        n += 1;
        Some(())
    };
    for (a, b) in sides(points.iter().copied()) {
        let da = dot(a, normal) - threshold;
        let db = dot(b, normal) - threshold;
        if da >= -1e-7 {
            keep(a)?;
        }
        if (da > 1e-7 && db < -1e-7) || (db > 1e-7 && da < -1e-7) {
            keep(add(a, mul(sub(b, a), da / (da - db))))?;
        }
    }
    Some(n)
}

#[no_mangle]
pub unsafe extern "C" fn clip_polygon(
    points: *mut V,
    n: i32,
    normal: V,
    threshold: f64,
    out: *mut V,
    capacity: i32,
) -> i32 {
    let points = input(points, n, out, capacity);
    clip(&points, normal, threshold, output(out, capacity)).map_or(0, |n| n as i32)
}

/// Center and signed sweep of the circular arc through three points.
pub(crate) fn arc_through(start: V, mid: V, end: V) -> Option<(V, f64)> {
    let a = sub(mid, start);
    let b = sub(end, start);
    let det = cross(a, b) * 2.0;
    if fabs(det) <= 1e-8 {
        return None;
    }
    let center = add(
        start,
        mul(perp(sub(mul(a, dot(b, b)), mul(b, dot(a, a)))), 1.0 / det),
    );
    let u = sub(start, center);
    let t = sub(end, center);
    let mut sweep = cross(u, t).atan2(dot(u, t));
    if sweep * det < 0.0 {
        sweep += if det > 0.0 { TAU } else { -TAU };
    }
    Some((center, sweep))
}

#[no_mangle]
pub unsafe extern "C" fn arc_geometry(
    start: V,
    mid: V,
    end: V,
    center: *mut V,
    sweep: *mut f64,
) -> bool {
    let Some((c, angle)) = arc_through(start, mid, end) else {
        return false;
    };
    *center = c;
    *sweep = angle;
    true
}

const BOUNDED: [&CStr; 25] = [
    c"walls",
    c"objects",
    c"annotations",
    c"dimensions",
    c"cadShapes",
    c"roofPlanes",
    c"stairs",
    c"decks",
    c"paved",
    c"beams",
    c"mepRuns",
    c"fences",
    c"terrainWalls",
    c"propertyLines",
    c"cadBlocks",
    c"cadImports",
    c"framingLines",
    c"framingMembers",
    c"countertops",
    c"backsplashes",
    c"moldingPolylines",
    c"gableLines",
    c"ceilingPlanes",
    c"slabs",
    c"piers",
];

fn grow_box(b: &mut Bounds, other: Bounds) {
    if other.valid {
        grow(b, other.lo);
        grow(b, other.hi);
    }
}

fn grow_item(
    bounds: &mut Bounds,
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
    group: &CStr,
    item: PlanRef<'_>,
) {
    if group == c"framingMembers" {
        let mut floor = item.text(c"planLevelId");
        if floor.is_empty() {
            floor = item.text(c"levelId");
        }
        if level.is_none_or(|key| key == floor) {
            if let Some((a, b)) = member_ends(item) {
                grow(bounds, a);
                grow(bounds, b);
            }
        }
        return;
    }
    if let Some(key) = level {
        if item.has(c"levelId") && !item.is(c"levelId", key) && !item.is(c"kind", c"north") {
            return;
        }
    }
    match group.to_bytes() {
        b"dimensions" => return grow_box(bounds, DimensionLayout::new(lib, plan, item).bounds()),
        b"cadImports" => return grow_box(bounds, import_extent(plan, item)),
        b"cadBlocks" => return grow_box(bounds, block_extent(lib, plan, item)),
        b"cadShapes" => return include_shape(bounds, item),
        b"piers" => {
            for &p in PierOutline::read(item).points() {
                grow(bounds, p);
            }
            return;
        }
        b"ceilingPlanes" => {
            for p in plane_outline(item) {
                grow(bounds, p);
            }
            return;
        }
        _ => {}
    }
    if item.has(c"a") {
        let ends = [item.point(c"a"), item.point(c"b")];
        for p in ends {
            grow(bounds, p);
        }
        if item.has(c"offset") {
            let d = mul(perp(unit(item.direction())), item.num(c"offset"));
            for p in ends {
                grow(bounds, add(p, d));
            }
        }
    }
    if item.has(c"at") {
        grow(bounds, item.point(c"at"));
    }
    if item.has(c"x") {
        if group == c"stairs" {
            let layout = stair_profile(plan, item);
            grow(bounds, layout.box_.lo);
            grow(bounds, layout.box_.hi);
            return;
        }
        for p in footprint_points(
            item.xy(),
            item.num(c"rotation"),
            item.num(c"width"),
            item.num(c"depth"),
        ) {
            grow(bounds, p);
        }
    }
    let points = if item.has(c"pts") {
        item.field(c"pts")
    } else {
        item.field(c"outline")
    };
    if points.count() > 0 {
        let radius = if item.is(c"shape", c"line") {
            item.num(c"width") / 2.
        } else {
            fmax(item.num(c"r"), fmax(item.num(c"rx"), item.num(c"ry")))
        };
        for q in ring_points(points) {
            grow(bounds, sub(q, v(radius, radius)));
            grow(bounds, add(q, v(radius, radius)));
        }
    }
}

pub(crate) fn drawing_extent(lib: PlanRef<'_>, plan: PlanRef<'_>, level: Option<&CStr>) -> Bounds {
    let mut bounds = EMPTY;
    let terrain = plan.field(c"terrain");
    if !terrain.is_null()
        && !terrain.flag(c"cleared")
        && level.is_none_or(|name| name == first_site_floor(plan).id())
    {
        bounds = site_extent(lib, plan, false);
    }
    for group in BOUNDED {
        for item in plan.field(group).children() {
            grow_item(&mut bounds, lib, plan, level, group, item);
        }
    }
    bounds
}

/// # Safety
/// The plan and scene library must stay readable during the calculation.
/// A non-null level is a terminated floor identifier.
#[no_mangle]
pub unsafe extern "C" fn bounds(plan: *mut Json, level: *mut i8) -> Bounds {
    let floor = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    unsafe {
        drawing_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan),
            floor,
        )
    }
}

/* Intersect two offset wall faces. Limit the spike at nearly parallel joins. */

fn join(p: V, u: V, h: f64, q: V, d: V, k: f64) -> V {
    let a = add(p, mul(perp(u), h));
    let b = add(q, mul(perp(d), k));
    let det = cross(u, d);
    if fabs(det) < 1e-7 {
        return a;
    }
    let s = cross(sub(b, a), d) / det;
    if fabs(s) > 8.0 * (fabs(h) + fabs(k)) {
        a
    } else {
        add(a, mul(u, s))
    }
}

fn offset_corners(points: &[V], amount: f64) -> impl Iterator<Item = V> + '_ {
    let n = points.len();
    (0..n).map(move |i| {
        let p = points[i];
        let u = unit(sub(p, points[(i + n - 1) % n]));
        let d = unit(sub(points[(i + 1) % n], p));
        join(p, u, amount, p, d, amount)
    })
}

/// An offset is usable while every side keeps its direction and, for an inset,
/// every corner stays inside the original ring.
fn offset_fits(points: &[V], moved: &[V], inset: f64) -> bool {
    let reversed = |(a, b), (from, to)| dot(sub(to, from), sub(b, a)) <= 1e-6;
    sides(points.iter().copied())
        .zip(sides(moved.iter().copied()))
        .all(|(side, new)| !reversed(side, new) && !(inset > 0.0 && !contains(points, new.0)))
}

fn signed_inset(points: &[V], inset: f64) -> Option<f64> {
    if !(3..=8192).contains(&points.len()) {
        return None;
    }
    let area = doubled_area(points.iter().copied());
    if fabs(area) < 0.001 {
        return None;
    }
    Some(if area < 0.0 { -inset } else { inset })
}

pub(crate) fn offset_outline(points: &[V], inset: f64, out: &mut [V]) -> bool {
    let Some(amount) = signed_inset(points, inset) else {
        return false;
    };
    let Some(out) = out.get_mut(..points.len()) else {
        return false;
    };
    for (slot, point) in out.iter_mut().zip(offset_corners(points, amount)) {
        *slot = point;
    }
    offset_fits(points, out, inset)
}

#[no_mangle]
pub unsafe extern "C" fn offset_ring(points: *mut V, n: i32, inset: f64, out: *mut V) -> bool {
    if !(3..=8192).contains(&n) {
        return false;
    }
    let points = input(points, n, out, n);
    let Some(amount) = signed_inset(&points, inset) else {
        return false;
    };
    // Native callers can supply uninitialized output.
    for (slot, p) in output(out, n)
        .iter_mut()
        .zip(offset_corners(&points, amount))
    {
        slot.write(p);
    }
    offset_fits(&points, view(out, n), inset)
}

/* All offsets are signed distances to the left of the directed wall. */

/// # Safety
/// Non-null plan nodes must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn wall_band(p: *mut Json, w: *mut Json, section: i32) -> Range1 {
    wall_range(PlanRef::from_raw(p), PlanRef::from_raw(w), section)
}

pub(crate) fn wall_range(p: PlanRef<'_>, w: PlanRef<'_>, section: i32) -> Range1 {
    if section == WALL_FOOTING {
        let standard = p.field(c"foundation").number(c"footingWidth", 16.0);
        let half = w.number(c"footingWidth", standard) * 0.5;
        return Range1 {
            lo: -half,
            hi: half,
        };
    }
    let half = w.num(c"thickness") * 0.5;
    let plain = Range1 {
        lo: -half,
        hi: half,
    };
    let pony = w.field(c"pony");
    if section == WALL_UPPER || pony.is_null() || (section == WALL_CAP && !pony.flag(c"cap")) {
        return plain;
    }
    let lower = p.field(c"wallTypes").find_id(pony.text(c"lowerTypeId"));
    let lo = wall_width(lower) * 0.5;
    if lo <= 0.0 {
        return plain;
    }
    let shift = pony_shift(p, w, lower);
    if section == WALL_LOWER {
        return Range1 {
            lo: shift - lo,
            hi: shift + lo,
        };
    }
    let sign = if w.flag(c"reverseLayers") { -1.0 } else { 1.0 };
    let inner = sign * (half - 0.25);
    let outer = sign * (fmax(half, lo + sign * shift) + 1.0);
    Range1 {
        lo: fmin(inner, outer),
        hi: fmax(inner, outer),
    }
}

#[derive(Copy, Clone)]
struct WallBox {
    lo: V,
    hi: V,
    index: usize,
}

impl WallBox {
    fn around(a: V, b: V, index: usize) -> Self {
        Self {
            lo: v(fmin(a.x, b.x), fmin(a.y, b.y)),
            hi: v(fmax(a.x, b.x), fmax(a.y, b.y)),
            index,
        }
    }

    fn touches(&self, other: &Self) -> bool {
        self.lo.x <= other.hi.x
            && self.hi.x >= other.lo.x
            && self.lo.y <= other.hi.y
            && self.hi.y >= other.lo.y
    }
}

/// Native callers own this opaque handle. Its borrowed JSON array is
/// needed only for the legacy ABI. Rust queries use indices directly.
pub struct WallIndex {
    all: *mut Json,
    tree: WallTree,
    nearby: Json,
    found: Vec<*mut Json>,
}

#[derive(Default)]
struct WallTree {
    leaves: Vec<WallBox>,
    groups: Vec<WallBox>,
    matches: Vec<usize>,
}

/// A plan and its search tree stay together throughout a drawing or estimate.
pub(crate) struct WallSearch<'a> {
    all: PlanRef<'a>,
    tree: WallTree,
}

/// A selected set borrows the search result until the last use. A second
/// query cannot overwrite indices still being read by a drawing operation.
#[derive(Clone, Copy)]
pub(crate) struct WallSet<'a> {
    all: PlanRef<'a>,
    subset: Option<&'a [usize]>,
}

impl<'a> WallSet<'a> {
    pub(crate) fn all(all: PlanRef<'a>) -> Self {
        Self { all, subset: None }
    }

    fn iter(self) -> impl Iterator<Item = PlanRef<'a>> {
        let n = self
            .subset
            .map_or_else(|| self.all.count().max(0) as usize, <[usize]>::len);
        (0..n).map(move |i| self.all.at(self.subset.map_or(i, |m| m[i]) as i32))
    }

    pub(crate) fn outline(self, wall: PlanRef<'_>) -> [V; 4] {
        joined_outline(PlanRef::empty(), self, wall, WALL_UPPER)
    }
}

impl<'a> WallSearch<'a> {
    pub(crate) fn new(all: PlanRef<'a>) -> Self {
        Self {
            all,
            tree: WallTree::new(all),
        }
    }

    pub(crate) fn direct(all: PlanRef<'a>) -> Self {
        Self {
            all,
            tree: WallTree::default(),
        }
    }

    pub(crate) fn walls(&self) -> PlanRef<'a> {
        self.all
    }

    pub(crate) fn nearby(&mut self, wall: PlanRef<'_>) -> WallSet<'_> {
        WallSet {
            all: self.all,
            subset: self.tree.query(wall),
        }
    }
}

// A subtree of n leaves occupies n-1 slots in the group list: its own box, then
// its left and right halves. Neither links nor pointers are needed.

fn group_walls(leaves: &mut [WallBox], groups: &mut [WallBox]) {
    let Some((group, rest)) = groups.split_first_mut() else {
        return;
    };
    *group = leaves[0];
    for leaf in &leaves[1..] {
        group.lo = v(fmin(group.lo.x, leaf.lo.x), fmin(group.lo.y, leaf.lo.y));
        group.hi = v(fmax(group.hi.x, leaf.hi.x), fmax(group.hi.y, leaf.hi.y));
    }
    if leaves.len() <= 8 {
        return;
    }
    if group.hi.x - group.lo.x >= group.hi.y - group.lo.y {
        leaves.sort_unstable_by(|a, b| order(a.lo.x + a.hi.x, b.lo.x + b.hi.x));
    } else {
        leaves.sort_unstable_by(|a, b| order(a.lo.y + a.hi.y, b.lo.y + b.hi.y));
    }
    let left = leaves.len() / 2;
    let (near, far) = leaves.split_at_mut(left);
    let (near_groups, far_groups) = rest.split_at_mut(left - 1);
    group_walls(near, near_groups);
    group_walls(far, far_groups);
}

fn scan_walls(leaves: &[WallBox], groups: &[WallBox], query: &WallBox, matches: &mut Vec<usize>) {
    let Some((group, rest)) = groups.split_first() else {
        return;
    };
    if !group.touches(query) {
        return;
    }
    if leaves.len() <= 8 {
        let hits = leaves.iter().filter(|leaf| leaf.touches(query));
        matches.extend(hits.map(|leaf| leaf.index));
        return;
    }
    let left = leaves.len() / 2;
    let (near, far) = leaves.split_at(left);
    let (near_groups, far_groups) = rest.split_at(left - 1);
    scan_walls(near, near_groups, query, matches);
    scan_walls(far, far_groups, query, matches);
}

impl WallTree {
    fn new(walls: PlanRef<'_>) -> Self {
        // Small plans are faster to scan directly.
        if walls.count() < 32 {
            return Self::default();
        }
        let mut leaves: Vec<_> = walls
            .children()
            .enumerate()
            .map(|(i, w)| WallBox::around(w.point(c"a"), w.point(c"b"), i))
            .collect();
        let mut groups = vec![leaves[0]; leaves.len() - 1];
        group_walls(&mut leaves, &mut groups);
        Self {
            leaves,
            groups,
            matches: Vec::new(),
        }
    }

    fn query(&mut self, wall: PlanRef<'_>) -> Option<&[usize]> {
        if self.leaves.is_empty() {
            return None;
        }
        let mut query = WallBox::around(wall.point(c"a"), wall.point(c"b"), 0);
        query.lo = sub(query.lo, v(0.52, 0.52));
        query.hi = add(query.hi, v(0.52, 0.52));
        self.matches.clear();
        scan_walls(&self.leaves, &self.groups, &query, &mut self.matches);
        if self.matches.len() > self.leaves.len() / 2 {
            return None;
        }
        // Joints depend on the order of the walls in the plan.
        self.matches.sort_unstable();
        Some(&self.matches)
    }
}

/// # Safety
/// The wall array and its nodes must stay alive and unchanged until the
/// caller releases this handle with free_wall_index.
#[no_mangle]
pub unsafe extern "C" fn wall_index(walls: *mut Json) -> *mut WallIndex {
    let tree = WallTree::new(PlanRef::from_raw(walls));
    Box::into_raw(Box::new(WallIndex {
        all: walls,
        nearby: Json {
            kind: ARRAY,
            ..Default::default()
        },
        found: Vec::new(),
        tree,
    }))
}

/// # Safety
/// A non-null handle must come from wall_index and be released once.
/// No outstanding result may be used after this call.
#[no_mangle]
pub unsafe extern "C" fn free_wall_index(index: *mut WallIndex) {
    if !index.is_null() {
        std::mem::drop(Box::from_raw(index));
    }
}

/// # Safety
/// The handle must be live and exclusive, the wall readable. The returned
/// array is read-only and expires on the next query or free_wall_index.
#[no_mangle]
pub unsafe extern "C" fn nearby_walls(index: *mut WallIndex, wall: *mut Json) -> *mut Json {
    let Some(state) = index.as_mut() else {
        return null_mut();
    };
    let Some(matches) = state.tree.query(PlanRef::from_raw(wall)) else {
        return state.all;
    };
    let all = PlanRef::from_raw(state.all);
    state.found.clear();
    state.found.extend(
        matches
            .iter()
            .map(|&i| all.at(i as i32).as_ptr().cast_mut()),
    );
    state.nearby.n = state.found.len() as i32;
    state.nearby.cap = state.nearby.n;
    state.nearby.child = state.found.as_mut_ptr();
    &raw mut state.nearby
}

fn wall_distance(band: Range1, reverse: bool, side: usize) -> f64 {
    match (reverse, side) {
        (true, 0) => -band.lo,
        (true, _) => -band.hi,
        (false, 0) => band.hi,
        (false, _) => band.lo,
    }
}

/// One wall end. Each face stops at the nearest arm when turning around the
/// joint, so keep the smallest angle found on either side.
struct EndJoint {
    p: V,
    u: V,
    reach: [f64; 2],
    best: [f64; 2],
    tips: [V; 2],
}

impl EndJoint {
    fn new(p: V, u: V, reach: [f64; 2]) -> Self {
        Self {
            p,
            u,
            reach,
            best: [TAU; 2],
            tips: reach.map(|h| add(p, mul(perp(u), h))),
        }
    }

    /// Add an arm leaving `q` in direction `d`. Its opposite faces meet ours.
    fn meet(&mut self, q: V, d: V, reach: [f64; 2]) {
        let mut angle = cross(self.u, d).atan2(dot(self.u, d));
        if angle < 0.0 {
            angle += TAU;
        }
        for (side, delta) in [angle, TAU - angle].into_iter().enumerate() {
            if !(delta < 0.001 || delta >= self.best[side]) {
                self.best[side] = delta;
                self.tips[side] = join(self.p, self.u, self.reach[side], q, d, reach[1 - side]);
            }
        }
    }
}

fn joined_outline(p: PlanRef<'_>, walls: WallSet<'_>, w: PlanRef<'_>, section: i32) -> [V; 4] {
    let band = wall_range(p, w, section);
    let level = w.text(c"levelId");
    let [head, tail] = [false, true].map(|end| {
        let u = mul(unit(w.direction()), if end { -1.0 } else { 1.0 });
        let reach = [0, 1].map(|side| wall_distance(band, end, side));
        let mut joint = EndJoint::new(w.point(end_name(end)), u, reach);
        for other in walls.iter() {
            if other.same_node(w)
                || !other.is(c"levelId", level)
                || other.is(c"kind", c"divider")
                || (section == WALL_FOOTING && !has_wall_footing(p, other))
            {
                continue;
            }
            let ends = [other.point(c"a"), other.point(c"b")];
            let q = closest(joint.p, ends[0], ends[1]);
            if dist(joint.p, q) > 0.51 {
                continue;
            }
            let adjacent = wall_range(p, other, section);
            for (j, far) in ends.into_iter().enumerate() {
                let arm = sub(far, q);
                if length(arm) < 0.51 {
                    continue;
                }
                let reach = [0, 1].map(|side| wall_distance(adjacent, j == 0, side));
                joint.meet(q, unit(arm), reach);
            }
        }
        joint.tips
    });
    [head[0], tail[1], tail[0], head[1]]
}

/// # Safety
/// Inputs must be readable. A non-null output must fit four points.
#[no_mangle]
pub unsafe extern "C" fn outline(walls: *mut Json, w: *mut Json, corners: *mut V) {
    if !corners.is_null() {
        let q = WallSet::all(PlanRef::from_raw(walls)).outline(PlanRef::from_raw(w));
        corners.cast::<[V; 4]>().write(q);
    }
}

/// # Safety
/// Inputs must be readable. A non-null output must fit four points.
#[no_mangle]
pub unsafe extern "C" fn section_corners(
    p: *mut Json,
    w: *mut Json,
    section: i32,
    start: f64,
    end: f64,
    out: *mut V,
) {
    let p = PlanRef::from_raw(p);
    if !out.is_null() {
        let q = section_shape(
            p,
            WallSet::all(p.field(c"walls")),
            PlanRef::from_raw(w),
            section,
            start,
            end,
        );
        out.cast::<[V; 4]>().write(q);
    }
}

/// # Safety
/// Inputs must be readable. A non-null output must fit four points.
#[no_mangle]
pub unsafe extern "C" fn section_outline(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    start: f64,
    end: f64,
    out: *mut V,
) {
    if !out.is_null() {
        let q = section_shape(
            PlanRef::from_raw(p),
            WallSet::all(PlanRef::from_raw(walls)),
            PlanRef::from_raw(w),
            section,
            start,
            end,
        );
        out.cast::<[V; 4]>().write(q);
    }
}

pub(crate) fn section_shape(
    p: PlanRef<'_>,
    walls: WallSet<'_>,
    w: PlanRef<'_>,
    section: i32,
    start: f64,
    end: f64,
) -> [V; 4] {
    let full = length(w.direction());
    let mut out = if start < 1e-5 || end >= full - 1e-5 {
        joined_outline(p, walls, w, section)
    } else {
        [V::default(); 4]
    };
    let band = wall_range(p, w, section);
    let n = perp(unit(w.direction()));
    if start >= 1e-5 {
        let a = w.along(start);
        out[0] = add(a, mul(n, band.hi));
        out[3] = add(a, mul(n, band.lo));
    }
    if end < full - 1e-5 {
        let b = w.along(end);
        out[1] = add(b, mul(n, band.hi));
        out[2] = add(b, mul(n, band.lo));
    }
    out
}

/// A branch touching one face of a wall. `side` is 1 on the left, -1 on the right.
#[derive(Copy, Clone)]
struct FaceTee<'a> {
    stem: PlanRef<'a>,
    at_b: bool,
    side: i32,
    s: f64,
    lo: f64,
    hi: f64,
}

/// # Safety
/// The wall must be null or readable.
#[no_mangle]
pub unsafe extern "C" fn carries_region(w: *mut Json) -> bool {
    is_region_wall(PlanRef::from_raw(w))
}

pub(crate) fn is_region_wall(w: PlanRef<'_>) -> bool {
    !w.is_null()
        && !matches!(
            w.text(c"kind").to_bytes(),
            b"divider" | b"railing" | b"deck-railing"
        )
        && length(w.direction()) > 0.01
}

/// The wall that branches are measured against.
struct Host {
    origin: V,
    u: V,
    normal: V,
    len: f64,
    half: f64,
}

struct Branch {
    side: i32,
    s: f64,
    mid: f64,
    det: f64,
}

impl Host {
    fn read(w: PlanRef<'_>) -> Self {
        let d = w.direction();
        let u = unit(d);
        Self {
            origin: w.point(c"a"),
            u,
            normal: perp(u),
            len: length(d),
            half: w.num(c"thickness") * 0.5,
        }
    }

    fn position(&self, p: V) -> f64 {
        dot(sub(p, self.origin), self.u)
    }

    /// Find where a branch from `q` toward `far` crosses the nearer face.
    /// Finishes include nearly parallel branches, with a limited reach.
    fn branch(&self, q: V, far: V, all: bool) -> Option<Branch> {
        let arm = unit(sub(far, q));
        let rel = sub(q, self.origin);
        let s = dot(rel, self.u);
        let off = dot(rel, self.normal);
        let mut det = dot(arm, self.normal);
        if s <= 0.01 || s >= self.len - 0.01 || fabs(off) > 0.5 || fabs(det) < 1e-6 {
            return None;
        }
        let side = if det > 0.0 { 1 } else { -1 };
        if all && fabs(det) < 0.1 {
            det = side as f64 * 0.1;
        }
        let mid = s + (dot(arm, self.u) * (side as f64 * self.half - off)) / det;
        Some(Branch { side, s, mid, det })
    }
}

fn find_tees<'a>(walls: WallSet<'a>, w: PlanRef<'_>, all: bool) -> Vec<FaceTee<'a>> {
    let host = Host::read(w);
    let level = w.text(c"levelId");
    let mut list = Vec::new();
    for stem in walls.iter() {
        if stem.same_node(w) || !stem.is(c"levelId", level) || (!all && !is_region_wall(stem)) {
            continue;
        }
        let a = stem.point(c"a");
        let b = stem.point(c"b");
        let (at_b, tee) = match host.branch(a, b, all) {
            Some(tee) => (false, tee),
            None => match host.branch(b, a, all) {
                Some(tee) => (true, tee),
                None => continue,
            },
        };
        let reach = fabs((stem.num(c"thickness") * 0.5) / tee.det);
        list.push(FaceTee {
            stem,
            at_b,
            side: tee.side,
            s: tee.s,
            lo: tee.mid - reach,
            hi: tee.mid + reach,
        });
    }
    crt_sort(&mut list, |a, b| {
        a.lo.partial_cmp(&b.lo).unwrap_or(Ordering::Equal)
    });
    list
}

fn wall_tees<'a>(walls: PlanRef<'a>, w: PlanRef<'_>) -> Vec<FaceTee<'a>> {
    find_tees(WallSet::all(walls), w, false)
}

/* The finish plane starts at the miter, not at the centerline junction.
T branches hide only the face they approach, including oblique joints. */

fn finish_spans(
    run: &[Stretch],
    first: i32,
    host: &Host,
    corners: &[V; 4],
    tees: &[FaceTee],
) -> Vec<WallFinishSpan> {
    let mut out = Vec::new();
    for (left, sign, ends) in [(true, 1, [0, 1]), (false, -1, [3, 2])] {
        let [a, b] = ends.map(|i: usize| host.position(corners[i]));
        let end = fmax(a, b);
        let mut from = fmin(a, b);
        let branches = || tees.iter().filter(move |t| t.side == sign);
        for (i, e) in run.iter().enumerate() {
            let last = i + 1 == run.len();
            let start = fmax(0.0, host.position(e.a));
            let stop = host.position(e.b);
            let mut to = if last { end } else { stop };
            let mut next = to;
            let mut joint = false;
            for t in branches() {
                if last || fabs(t.s - stop) >= 0.5 {
                    continue;
                }
                to = if joint { fmin(to, t.lo) } else { t.lo };
                next = if joint { fmax(next, t.hi) } else { t.hi };
                joint = true;
            }
            let mut show = |from: f64, to: f64| {
                if to > from + 0.01 {
                    out.push(WallFinishSpan {
                        from,
                        to,
                        start,
                        stop,
                        edge: first + i as i32,
                        room: if left { e.left } else { e.right },
                        left,
                    });
                }
            };
            let mut x = from;
            for t in branches() {
                if !(to > x + 0.01) {
                    break;
                }
                if t.hi <= x {
                    continue;
                }
                let y = fmin(to, t.lo);
                show(x, y);
                if y >= to {
                    x = to;
                    break;
                }
                x = fmax(x, t.hi);
            }
            show(x, to);
            from = next;
        }
    }
    out
}

/// # Safety
/// Plan nodes and the detected face graph must stay readable. Store the result
/// in a writable output slot and release the span array with free.
#[no_mangle]
pub unsafe extern "C" fn wall_face_spans(
    walls: *mut Json,
    wall: *mut Json,
    faces: *mut Faces,
    out: *mut *mut WallFinishSpan,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let spans = wall_finishes(
        WallSet::all(PlanRef::from_raw(walls)),
        PlanRef::from_raw(wall),
        FaceView::from_raw(faces).edges(),
    );
    *out = if spans.is_empty() {
        null_mut()
    } else {
        export(&spans)
    };
    spans.len() as i32
}

pub(crate) fn wall_finishes(
    walls: WallSet<'_>,
    wall: PlanRef<'_>,
    edges: &[Stretch],
) -> Vec<WallFinishSpan> {
    let host = Host::read(wall);
    let identity = wall.as_ptr().cast_mut();
    // A wall outside the room network still has one uninterrupted stretch.
    let whole = [Stretch {
        a: host.origin,
        b: wall.point(c"b"),
        wall: identity,
        left: -1,
        right: -1,
    }];
    let (first, run) = match edges.iter().position(|e| e.wall == identity) {
        Some(i) => {
            let rest = &edges[i..];
            let n = rest.iter().take_while(|e| e.wall == identity).count();
            (i as i32, &rest[..n])
        }
        None => (-1, &whole[..]),
    };
    let corners = joined_outline(PlanRef::empty(), walls, wall, WALL_UPPER);
    let tees = find_tees(walls, wall, true);
    finish_spans(run, first, &host, &corners, &tees)
}

#[derive(Copy, Clone)]
struct JointGap {
    position: f64,
    left: Range1,
    right: Range1,
}

fn add_cover(side: &mut Range1, cut: Range1) {
    *side = if side.hi <= side.lo {
        cut
    } else {
        Range1 {
            lo: fmin(cut.lo, side.lo),
            hi: fmax(cut.hi, side.hi),
        }
    };
}

fn merge_gaps(gaps: &mut Vec<JointGap>) {
    crt_sort(gaps, |a, b| {
        a.position
            .partial_cmp(&b.position)
            .unwrap_or(Ordering::Equal)
    });
    // The second argument is the last gap that was kept.
    gaps.dedup_by(|gap, last| {
        let same = fabs(last.position - gap.position) < 0.01;
        if same {
            add_cover(&mut last.left, gap.left);
            add_cover(&mut last.right, gap.right);
        }
        same
    });
}

/* Join edges run from each branch face to the centre of the tee.
A through junction instead connects opposing branch faces. */

fn layer_gaps(
    p: PlanRef<'_>,
    walls: WallSet<'_>,
    w: PlanRef<'_>,
    section: i32,
    band: Range1,
) -> Vec<JointGap> {
    let host = Host::read(w);
    let mut gaps = Vec::new();
    for t in find_tees(walls, w, false) {
        let a = t.stem.point(end_name(t.at_b));
        let arm = mul(unit(t.stem.direction()), if t.at_b { -1.0 } else { 1.0 });
        let det = dot(arm, host.normal);
        let offset = dot(sub(a, host.origin), host.normal);
        let face = if t.side > 0 { band.hi } else { band.lo };
        let middle = t.s + (dot(arm, host.u) * (face - offset)) / det;
        let side = wall_range(p, t.stem, section);
        let [x, y] = [0, 1].map(|i| middle - wall_distance(side, t.at_b, i) / det);
        let cut = Range1 {
            lo: fmin(x, y),
            hi: fmax(x, y),
        };
        let center = Range1 { lo: t.s, hi: t.s };
        gaps.push(JointGap {
            position: t.s,
            left: if t.side > 0 { cut } else { center },
            right: if t.side < 0 { cut } else { center },
        });
    }
    for o in p.field(c"openings").children() {
        if !o.is(c"wallId", w.id())
            || (section == WALL_LOWER && o.num(c"sill") >= w.field(c"pony").num(c"height"))
        {
            continue;
        }
        let s = o.num(c"offset");
        let h = o.num(c"width") * 0.5;
        if h <= 0.0 {
            continue;
        }
        let span = Range1 {
            lo: s - h,
            hi: s + h,
        };
        gaps.push(JointGap {
            position: s,
            left: span,
            right: span,
        });
    }
    merge_gaps(&mut gaps);
    gaps
}

/// Report the parts of [a, b] outside the given spans.
fn uncovered(mut a: f64, b: f64, spans: &mut [Range1], mut visit: impl FnMut(f64, f64)) {
    spans.sort_unstable_by(|a, b| order(a.lo, b.lo));
    for span in spans {
        if !(a < b) {
            break;
        }
        if span.lo > a + 0.01 {
            visit(a, fmin(span.lo, b));
        }
        a = fmax(a, span.hi);
    }
    if a < b - 0.01 {
        visit(a, b);
    }
}

/* At a T only the face touching the branch is interrupted. A wall end
joined to another wall has no visible cap. */

/// # Safety
/// The four corners and plan nodes must be readable. The callback must
/// accept the context and leave the borrowed plan unchanged.
#[no_mangle]
pub unsafe extern "C" fn framing_edges(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    corners: *mut V,
    emit: Option<FrameEdge>,
    context: *mut c_void,
) {
    let Some(emit) = emit else {
        return;
    };
    if corners.is_null() {
        return;
    }
    let corners = corners.cast::<[V; 4]>().read();
    frame_segments(
        PlanRef::from_raw(p),
        WallSet::all(PlanRef::from_raw(walls)),
        PlanRef::from_raw(w),
        &corners,
        |a, b| emit(context, a, b),
    );
}

pub(crate) fn frame_segments(
    p: PlanRef<'_>,
    walls: WallSet<'_>,
    w: PlanRef<'_>,
    corners: &[V; 4],
    mut emit: impl FnMut(V, V),
) {
    if !has_wall_frame(p, w) {
        return;
    }
    let host = Host::read(w);
    let width = w.num(c"thickness");
    let gaps = layer_gaps(p, walls, w, WALL_UPPER, wall_range(p, w, WALL_UPPER));
    let mut spans = Vec::with_capacity(gaps.len());
    for (left, ends) in [(true, [0, 1]), (false, [3, 2])] {
        let face = if left { width * 0.5 } else { -width * 0.5 };
        let start = add(host.origin, mul(host.normal, face));
        let [a, b] = ends.map(|i: usize| host.position(corners[i]));
        spans.clear();
        spans.extend(
            gaps.iter()
                .map(|gap| if left { gap.left } else { gap.right })
                .filter(|span| span.hi > span.lo + 0.01),
        );
        uncovered(a, b, &mut spans, |from, to| {
            emit(add(start, mul(host.u, from)), add(start, mul(host.u, to)));
        });
    }
    let level = w.text(c"levelId");
    for (end, cap) in [(false, [0, 3]), (true, [1, 2])] {
        let q = w.point(end_name(end));
        let joined = walls.iter().any(|other| {
            !other.same_node(w)
                && other.is(c"levelId", level)
                && is_region_wall(other)
                && dist(q, closest(q, other.point(c"a"), other.point(c"b"))) < 0.51
        });
        if !joined {
            emit(corners[cap[0]], corners[cap[1]]);
        }
    }
    let openings = p.field(c"openings");
    for o in openings.children() {
        if !o.is(c"wallId", w.id()) {
            continue;
        }
        for k in [-1.0, 1.0] {
            let c = w.along(o.num(c"offset") + k * o.num(c"width") * 0.5);
            let half = mul(host.normal, width * 0.5);
            emit(sub(c, half), add(c, half));
        }
    }
}

fn across(g: &JointGap, t: f64) -> Range1 {
    Range1 {
        lo: g.left.lo + (g.right.lo - g.left.lo) * t,
        hi: g.left.hi + (g.right.hi - g.left.hi) * t,
    }
}

fn edge_at(corners: &[V; 4], host: &Host, t: f64, end: usize) -> f64 {
    let a = corners[end];
    host.position(add(a, mul(sub(corners[3 - end], a), t)))
}

fn thicknesses(type_: PlanRef<'_>) -> Vec<f64> {
    type_
        .field(c"layers")
        .children()
        .map(|layer| layer.num(c"thickness"))
        .collect()
}

/// Whether the upper wall already draws a layer line at this offset.
fn same_boundary(layers: &[f64], total: f64, width: f64, off: f64) -> bool {
    let mut cursor = width * 0.5;
    if fabs(cursor - off) < 0.02 {
        return true;
    }
    total > 0.0
        && layers.iter().any(|thickness| {
            cursor -= (width * thickness) / total;
            fabs(cursor - off) < 0.02
        })
}

// Give both faces of the main structural layer first choice when finishes
// are too close together to show at this zoom. Walk in exterior order on
// both sides of a reversed wall so flipping it mirrors the same lines.

fn layer_lines(layers: &[f64], main: f64, total: f64, width: f64, spacing: f64) -> Vec<bool> {
    let mut show = vec![false; layers.len()];
    let main_layer = clamp(main, 0.0, layers.len() as f64 - 1.0) as usize;
    let mut priority = [f64::NEG_INFINITY; 2];
    for main_pass in [true, false] {
        let mut pos = 0.0;
        let mut last = 0.0;
        for k in 1..layers.len() {
            pos += (width * fmax(0.0, layers[k - 1])) / total;
            let main_face = k == main_layer || k == main_layer + 1;
            if main_face != main_pass {
                continue;
            }
            show[k] = pos - last >= spacing
                && width - pos >= spacing
                && (main_face || !priority.iter().any(|main| fabs(pos - main) < spacing));
            if show[k] {
                last = pos;
                if main_face {
                    priority[k - main_layer] = pos;
                }
            }
        }
    }
    show
}

/// # Safety
/// Borrowed plan nodes must remain readable through every visit. The
/// callback must accept ctx, leave the plan unchanged and never retain
/// the four temporary corners.
#[no_mangle]
pub unsafe extern "C" fn wall_strips(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    section: i32,
    spacing: f64,
    visit: Option<StripVisitor>,
    ctx: *mut c_void,
) {
    let Some(visit) = visit else {
        return;
    };
    layer_strips(
        PlanRef::from_raw(p),
        WallSet::all(PlanRef::from_raw(walls)),
        PlanRef::from_raw(w),
        section,
        spacing,
        |mut corners, layer, line| {
            visit(
                ctx,
                corners.as_mut_ptr(),
                layer.map_or(null_mut(), |v| v.as_ptr().cast_mut()),
                line,
            );
        },
    );
}

pub(crate) fn layer_strips<'a>(
    p: PlanRef<'a>,
    walls: WallSet<'_>,
    w: PlanRef<'_>,
    section: i32,
    spacing: f64,
    mut visit: impl FnMut([V; 4], Option<PlanRef<'a>>, bool),
) {
    let types = p.field(c"wallTypes");
    let top = types.find_id(w.text(c"typeId"));
    let lower = section == WALL_LOWER;
    let type_ = if lower {
        types.find_id(w.field(c"pony").text(c"lowerTypeId"))
    } else {
        top
    };
    let layers = type_.field(c"layers");
    let band = wall_range(p, w, section);
    let full = band.hi - band.lo;
    let total = wall_width(type_);
    let host = Host::read(w);
    if total <= 0.0 || full <= 0.0 || host.len <= 0.0 || section == WALL_CAP {
        return;
    }
    let q = section_shape(p, walls, w, section, 0.0, host.len);
    let gaps = layer_gaps(p, walls, w, section, band);
    let reverse = w.flag(c"reverseLayers");
    let sign = if reverse { -1.0 } else { 1.0 };
    let n = layers.count();
    let (show, upper, upper_total) = if lower {
        (Vec::new(), thicknesses(top), wall_width(top))
    } else {
        let main = type_.num(c"main");
        let show = layer_lines(&thicknesses(type_), main, total, full, spacing);
        (show, Vec::new(), 0.0)
    };
    let mut t = 0.0;
    let mut last = f64::INFINITY;
    for j in 0..i64::from(n) + i64::from(lower) {
        let j = j as i32;
        let layer = layers.at(if reverse { n - j - 1 } else { j });
        let next = fmin(1.0, t + layer.num(c"thickness") / total);
        let ya = band.hi - full * t;
        let yb = band.hi - full * next;
        let line = if lower {
            fabs(last - ya) >= spacing
                && !same_boundary(&upper, upper_total, w.num(c"thickness"), sign * ya)
        } else {
            j > 0 && show[(if reverse { n - j } else { j }) as usize]
        };
        if line {
            last = ya;
        }
        if (!lower && next > t) || line {
            let mut a = edge_at(&q, &host, t, 0);
            let mut b = edge_at(&q, &host, next, 0);
            let stop_a = edge_at(&q, &host, t, 1);
            let stop_b = edge_at(&q, &host, next, 1);
            let head = add(host.origin, mul(host.normal, ya));
            let tail = add(host.origin, mul(host.normal, yb));
            let mut strip = |a: f64, b: f64, x: f64, y: f64| {
                if x > a + 0.001 || (!lower && y > b + 0.001) {
                    let corners = [
                        add(head, mul(host.u, a)),
                        add(head, mul(host.u, fmax(x, a))),
                        add(tail, mul(host.u, fmax(y, b))),
                        add(tail, mul(host.u, b)),
                    ];
                    visit(corners, (!lower).then_some(layer), line && x > a + 0.001);
                }
            };
            for gap in &gaps {
                let cut_a = across(gap, t);
                let cut_b = across(gap, next);
                strip(a, b, fmin(stop_a, cut_a.lo), fmin(stop_b, cut_b.lo));
                a = fmin(stop_a, fmax(a, cut_a.hi));
                b = fmin(stop_b, fmax(b, cut_b.hi));
            }
            strip(a, b, stop_a, stop_b);
        }
        t = next;
    }
}

/* Area under a sloped wall top, clipped to a horizontal strip. The triangle
term handles a slope that crosses the split height or an opening head. */

fn above_height(a: f64, b: f64, h: f64) -> f64 {
    let lo = fmin(a, b) - h;
    let hi = fmax(a, b) - h;
    if hi <= 0.0 {
        return 0.0;
    }
    if lo >= 0.0 {
        return (lo + hi) * 0.5;
    }
    (0.5 * hi * hi) / (hi - lo)
}

/// A straight wall top: its height at the start and rise per unit of length.
struct Slope {
    height: f64,
    rise: f64,
}

impl Slope {
    fn read(w: PlanRef<'_>) -> Self {
        let height = w.num(c"height");
        Self {
            height,
            rise: (w.number(c"heightB", height) - height) / fmax(0.001, length(w.direction())),
        }
    }

    fn strip(&self, x: f64, y: f64, bottom: f64, top: f64) -> f64 {
        if x >= y || bottom >= top {
            return 0.0;
        }
        let a = self.height + x * self.rise;
        let b = self.height + y * self.rise;
        (above_height(a, b, bottom) - above_height(a, b, top)) * (y - x)
    }

    fn voids(&self, w: PlanRef<'_>, ops: PlanRef<'_>, x: f64, y: f64, low: f64, high: f64) -> f64 {
        let mut holes = 0.0;
        for o in ops.children() {
            if !o.is(c"wallId", w.id()) {
                continue;
            }
            let s = o.num(c"offset");
            let r = o.num(c"width") * 0.5;
            let b = o.num(c"sill");
            holes += self.strip(
                fmax(x, s - r),
                fmin(y, s + r),
                fmax(low, b),
                fmin(high, b + o.num(c"height")),
            );
        }
        holes
    }
}

/// # Safety
/// Wall and opening nodes must be null or readable.
#[no_mangle]
pub unsafe extern "C" fn wall_net_area(
    w: *mut Json,
    ops: *mut Json,
    x: f64,
    y: f64,
    low: f64,
    high: f64,
) -> f64 {
    net_wall_area(
        PlanRef::from_raw(w),
        PlanRef::from_raw(ops),
        x,
        y,
        low,
        high,
    )
}

pub(crate) fn net_wall_area(
    w: PlanRef<'_>,
    ops: PlanRef<'_>,
    x: f64,
    y: f64,
    low: f64,
    high: f64,
) -> f64 {
    let slope = Slope::read(w);
    let gross = slope.strip(x, y, low, high);
    fmax(0.0, gross - slope.voids(w, ops, x, y, low, high)) / 144.0
}

/// # Safety
/// Non-null nodes must remain readable through every visit. The callback
/// must accept the context and leave the borrowed plan unchanged.
#[no_mangle]
pub unsafe extern "C" fn measure_wall_layers(
    p: *mut Json,
    walls: *mut Json,
    w: *mut Json,
    visit: Option<LayerMeasure>,
    context: *mut c_void,
) {
    let Some(visit) = visit else {
        return;
    };
    wall_layer_areas(
        PlanRef::from_raw(p),
        WallSet::all(PlanRef::from_raw(walls)),
        PlanRef::from_raw(w),
        |ty, i, area| visit(context, ty.as_ptr().cast_mut(), i, area),
    );
}

pub(crate) fn wall_layer_areas<'a>(
    p: PlanRef<'a>,
    walls: WallSet<'_>,
    w: PlanRef<'_>,
    mut visit: impl FnMut(PlanRef<'a>, i32, f64),
) {
    let types = p.field(c"wallTypes");
    let upper = types.find_id(w.text(c"typeId"));
    let pony = w.field(c"pony");
    let lower = types.find_id(pony.text(c"lowerTypeId"));
    let host = Host::read(w);
    let width = w.num(c"thickness");
    if upper.is_null() || host.len < 0.001 || width < 0.001 {
        return;
    }
    let slope = Slope::read(w);
    let q = joined_outline(PlanRef::empty(), walls, w, WALL_UPPER);
    let tees = find_tees(walls, w, true);
    let ops = p.field(c"openings");
    let split = if lower.is_null() {
        0.0
    } else {
        pony.num(c"height")
    };
    for (type_, section, bottom, top) in [
        (lower, WALL_LOWER, 0.0, split),
        (upper, WALL_UPPER, split, f64::INFINITY),
    ] {
        if type_.is_null() {
            continue;
        }
        let holes = slope.voids(w, ops, 0.0, host.len, bottom, top);
        let mut covered = [0.0; 2];
        for t in &tees {
            let half = fmin((t.hi - t.lo) * 0.5, 5.0 * t.stem.num(c"thickness"));
            covered[usize::from(t.side < 0)] += slope.strip(t.s - half, t.s + half, bottom, top);
        }
        let band = wall_range(p, w, section);
        let (mut cursor, sign) = if w.flag(c"reverseLayers") {
            (band.lo, 1.0)
        } else {
            (band.hi, -1.0)
        };
        let full = wall_width(type_);
        if full <= 0.0 {
            continue;
        }
        for (i, thickness) in thicknesses(type_).into_iter().enumerate() {
            let delta = ((thickness * (band.hi - band.lo)) / full) * sign;
            let t = clamp(0.5 - (cursor + delta * 0.5) / width, -0.5, 1.5);
            let a = edge_at(&q, &host, t, 0);
            let b = edge_at(&q, &host, t, 1);
            let loss = fmax(0.0, covered[0] + t * (covered[1] - covered[0]));
            let area = fmax(0.0, slope.strip(a, b, bottom, top) - holes - loss);
            visit(type_, i as i32, area / 144.0);
            cursor += delta;
        }
    }
}

pub(crate) fn region_side(r: PlanRef<'_>) -> i32 {
    if r.is(c"side", c"right") {
        -1
    } else {
        1
    }
}

fn set_stop(r: &mut PlanEdit<'_>, name: &CStr, t: Option<&FaceTee<'_>>) {
    r.replace_object(name);
    if let Some(t) = t {
        let mut stop = r.field(name);
        stop.set_text(c"stem", t.stem.id());
        stop.set_text(c"end", end_name(t.at_b));
    }
}

fn round_stop(s: f64) -> f64 {
    round(s * 1000.0) / 1000.0
}

/// The branches on one face that bound the stretch containing `x`. The first of
/// several branches at the same position wins.
fn stops_around<'t, 'a>(
    tees: &'t [FaceTee<'a>],
    side: i32,
    x: f64,
) -> (Option<&'t FaceTee<'a>>, Option<&'t FaceTee<'a>>) {
    let mut before: Option<&FaceTee> = None;
    let mut after: Option<&FaceTee> = None;
    for t in tees.iter().filter(|t| t.side == side) {
        if t.s <= x && before.map_or(true, |old| old.s < t.s) {
            before = Some(t);
        }
        if t.s > x && after.map_or(true, |old| t.s < old.s) {
            after = Some(t);
        }
    }
    (before, after)
}

/// # Safety
/// Walls must be readable and distinct from the exclusively editable region.
#[no_mangle]
pub unsafe extern "C" fn full_region(p: *mut Json, w: *mut Json, r: *mut Json, x: f64) {
    let walls = PlanRef::from_raw(get(p, key(c"walls")));
    extend_region(walls, PlanRef::from_raw(w), &mut PlanEdit::from_raw(r), x);
}

pub(crate) fn extend_region(walls: PlanRef<'_>, w: PlanRef<'_>, r: &mut PlanEdit<'_>, x: f64) {
    let tees = wall_tees(walls, w);
    let (a, b) = stops_around(&tees, region_side(r.view()), x);
    r.set_number(c"s0", a.map_or(0.0, |t| round_stop(t.s)));
    r.set_number(
        c"s1",
        round_stop(b.map_or_else(|| length(w.direction()), |t| t.s)),
    );
    for (name, stop) in [(c"from", a), (c"to", b)] {
        if stop.is_some() {
            set_stop(r, name, stop);
        } else {
            r.unset(name);
        }
    }
}

/// Match a saved stop by wall and end. Otherwise use a branch at its position,
/// with the last one on the same face taking priority.
fn find_stop<'t, 'a>(
    list: &'t [FaceTee<'a>],
    stop: PlanRef<'_>,
    x: f64,
    side: i32,
) -> Option<&'t FaceTee<'a>> {
    let at_b = stop.is(c"end", c"b");
    let mut fallback = None;
    for t in list {
        if t.at_b == at_b && stop.is(c"stem", t.stem.id()) {
            return Some(t);
        }
        if fabs(t.s - x) < 0.01 && (fallback.is_none() || t.side == side) {
            fallback = Some(t);
        }
    }
    fallback
}

fn settle_region(walls: PlanRef<'_>, r: &mut PlanEdit<'_>) -> bool {
    let w = walls.find_id(r.view().text(c"wallId"));
    if !is_region_wall(w) || r.view().id().is_empty() {
        return false;
    }
    let len = length(w.direction());
    if !r.view().flag(c"full") {
        let h = w.num(c"thickness");
        let a = fmax(-h, fmin(r.view().num(c"s0"), r.view().num(c"s1")));
        let b = fmin(len + h, fmax(r.view().num(c"s0"), r.view().num(c"s1")));
        if b - a < 0.5 || fabs(r.view().num(c"y0") - r.view().num(c"y1")) < 0.5 {
            return false;
        }
        if a != r.view().num(c"s0") {
            r.set_number(c"s0", a);
        }
        if b != r.view().num(c"s1") {
            r.set_number(c"s1", b);
        }
        return true;
    }
    let side = region_side(r.view());
    let tees = if r.view().field(c"from").is_null() && r.view().field(c"to").is_null() {
        Vec::new()
    } else {
        wall_tees(walls, w)
    };
    for (last, name, offset) in [(false, c"from", c"s0"), (true, c"to", c"s1")] {
        let stop = r.view().field(name);
        let mut x = r.view().num(offset);
        if !stop.is_null() {
            let stem = walls.find_id(stop.text(c"stem"));
            let end = end_name(stop.is(c"end", c"b"));
            if !stem.is_null() && dist(stem.point(end), w.point(end_name(last))) < 0.01 {
                r.unset(name);
            } else if let Some(t) = find_stop(&tees, stop, x, side) {
                x = t.s;
                if !stop.is(c"stem", t.stem.id()) || !stop.is(c"end", end_name(t.at_b)) {
                    set_stop(r, name, Some(t));
                }
            } else if !stop.text(c"stem").is_empty() {
                set_stop(r, name, None);
            }
            if if last { x >= len - 0.01 } else { x <= 0.01 } {
                r.unset(name);
            }
        }
        if r.view().field(name).is_null() {
            x = if last { len } else { 0.0 };
        }
        if round_stop(x) != r.view().num(offset) {
            r.set_number(offset, round_stop(x));
        }
    }
    r.view().num(c"s1") - r.view().num(c"s0") >= 0.5
}

pub(crate) fn settle_regions(mut plan: PlanEdit<'_>) {
    for i in (0..plan.view().field(c"wallRegions").count()).rev() {
        let (mut regions, walls) = plan.field_with(c"wallRegions", c"walls");
        if !settle_region(walls, &mut regions.at(i)) {
            clear_row_bindings(&mut plan, c"wallRegions", i);
            plan.field(c"wallRegions").remove(i);
        }
    }
}

/// # Safety
/// A non-null plan must be exclusively available for editing.
#[no_mangle]
pub unsafe extern "C" fn normalize_regions(p: *mut Json) {
    settle_regions(unsafe { PlanEdit::from_raw(p) });
}

/// The parts of [lo, hi] on one face that no branch covers.
fn exposed_spans(mut lo: f64, hi: f64, side: i32, tees: &[FaceTee]) -> Vec<Range1> {
    let mut spans = Vec::new();
    for t in tees.iter().filter(|t| t.side == side) {
        if !(hi - lo >= 0.01) {
            break;
        }
        if t.hi <= lo || t.lo >= hi {
            continue;
        }
        if t.lo - lo >= 0.01 {
            spans.push(Range1 { lo, hi: t.lo });
        }
        lo = fmax(lo, t.hi);
    }
    if hi - lo >= 0.01 {
        spans.push(Range1 { lo, hi });
    }
    spans
}

/// # Safety
/// Nodes and the four corners must be readable, and out must point to a
/// writable slot. The caller owns the resulting array and frees it with free.
#[no_mangle]
pub unsafe extern "C" fn region_spans(
    p: *mut Json,
    w: *mut Json,
    r: *mut Json,
    q: *mut V,
    out: *mut *mut Range1,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    *out = null_mut();
    let w = PlanRef::from_raw(w);
    if !is_region_wall(w) || q.is_null() {
        return 0;
    }
    let spans = region_ranges(
        PlanRef::from_raw(p).field(c"walls"),
        w,
        PlanRef::from_raw(r),
        &q.cast::<[V; 4]>().read(),
    );
    *out = export(&spans);
    spans.len() as i32
}

pub(crate) fn region_on_wall(walls: PlanRef<'_>, w: PlanRef<'_>, r: PlanRef<'_>) -> Vec<Range1> {
    let corners = WallSet::all(walls).outline(w);
    region_ranges(walls, w, r, &corners)
}

pub(crate) fn region_ranges(
    walls: PlanRef<'_>,
    w: PlanRef<'_>,
    r: PlanRef<'_>,
    q: &[V; 4],
) -> Vec<Range1> {
    if !is_region_wall(w) {
        return Vec::new();
    }
    let side = region_side(r);
    let tees = wall_tees(walls, w);
    let a = r.num(c"s0");
    let b = r.num(c"s1");
    let mut lo = fmin(a, b);
    let mut hi = fmax(a, b);
    if r.flag(c"full") {
        let start = r.field(c"from");
        let end = r.field(c"to");
        // A stop on the opposite face ends the region at its centerline.
        lo = if start.is_null() {
            f64::NEG_INFINITY
        } else {
            find_stop(&tees, start, a, side).map_or(a, |t| if t.side == side { t.lo } else { t.s })
        };
        hi = if end.is_null() {
            f64::INFINITY
        } else {
            find_stop(&tees, end, b, side).map_or(b, |t| if t.side == side { t.hi } else { t.s })
        };
    }
    let wall = Host::read(w);
    let ends = if side == 1 { [0, 1] } else { [3, 2] };
    let [a, b] = ends.map(|i| wall.position(q[i]));
    lo = fmax(lo, fmin(a, b));
    hi = fmin(hi, fmax(a, b));
    exposed_spans(lo, hi, side, &tees)
}

pub(crate) fn label_point(ring: &[V], area: f64) -> V {
    let Some(&first) = ring.first() else {
        return v(0.0, 0.0);
    };
    if fabs(area) < 1e-9 {
        return first;
    }
    let mut c = v(0.0, 0.0);
    for (a, b) in sides(ring.iter().copied()) {
        c = add(c, mul(add(a, b), cross(a, b)));
    }
    c = mul(c, 1.0 / (6.0 * area));
    if contains(ring, c) {
        return c;
    }
    // The centroid can fall outside. Use the middle of the widest inside run.
    let mut xs = Vec::with_capacity(ring.len());
    let mut best = 0.0;
    let b = bounds_of(ring);
    for row in 1..12 {
        let y = b.lo.y + ((b.hi.y - b.lo.y) * row as f64) / 12.0;
        xs.clear();
        for (a, z) in sides(ring.iter().copied()) {
            if (a.y > y) != (z.y > y) {
                xs.push(a.x + ((z.x - a.x) * (y - a.y)) / (z.y - a.y));
            }
        }
        xs.sort_unstable_by(|a, b| order(*a, *b));
        for run in xs.chunks_exact(2) {
            if run[1] - run[0] > best {
                best = run[1] - run[0];
                c = v((run[1] + run[0]) * 0.5, y);
            }
        }
    }
    c
}

#[no_mangle]
pub unsafe extern "C" fn polygon_label(p: *mut V, n: i32, area: f64) -> V {
    label_point(view(p, n), area)
}

/// The smallest ring containing a point, or -1.
pub(crate) fn smallest_ring<'a>(rings: impl Iterator<Item = (Bounds, f64, &'a [V])>, p: V) -> i32 {
    let mut best = -1;
    let mut best_area = 0.0;
    for (i, (b, area, ring)) in rings.enumerate() {
        if b.valid && (p.x < b.lo.x || p.x > b.hi.x || p.y < b.lo.y || p.y > b.hi.y) {
            continue;
        }
        if (best < 0 || area < best_area) && contains(ring, p) {
            best = i as i32;
            best_area = area;
        }
    }
    best
}

/// A detection pass owns its coordinates, boundary indices and stretches.
/// Wall and tag identities are opaque. Resolve them against the live plan
/// before use if the source could have changed.
pub(crate) struct DetectedFaces {
    rooms: Vec<Room>,
    outlines: Vec<RoomOutline>,
    edges: Vec<Stretch>,
    native: Faces,
}

/// Neither buffer changes size after construction. Moving the owner keeps
/// the array addresses in the corresponding native Room valid.
struct RoomOutline {
    corners: Vec<V>,
    edges: Vec<i32>,
}

impl DetectedFaces {
    pub(crate) fn new(plan: PlanRef<'_>, level: &CStr) -> Self {
        detect_rooms(plan, level).0
    }

    fn from_geometry(faces: Vec<Face>, edges: Vec<Stretch>, limited: bool) -> Self {
        let mut rooms = Vec::with_capacity(faces.len());
        let mut outlines = Vec::with_capacity(faces.len());
        for face in faces {
            let Face {
                ring,
                edges,
                area,
                standard_area,
                bounds,
                tag,
            } = face;
            assert_eq!(ring.len(), edges.len());
            rooms.push(Room {
                p: ring.as_ptr().cast_mut(),
                label: label_point(&ring, area),
                n: ring.len() as i32,
                area,
                tag,
                edges: edges.as_ptr().cast_mut(),
                standard_area,
                bounds,
            });
            outlines.push(RoomOutline {
                corners: ring,
                edges,
            });
        }
        Self {
            rooms,
            outlines,
            edges,
            native: Faces {
                limited,
                ..Faces::default()
            },
        }
    }

    pub(crate) fn limited(&self) -> bool {
        self.native.limited
    }
    pub(crate) fn rooms(&self) -> &[Room] {
        &self.rooms
    }
    pub(crate) fn edges(&self) -> &[Stretch] {
        &self.edges
    }

    pub(crate) fn boundary(&self, index: usize) -> &[i32] {
        self.outlines.get(index).map_or(&[], |o| &o.edges)
    }

    pub(crate) fn corners(&self, index: usize) -> &[V] {
        self.outlines.get(index).map_or(&[], |o| &o.corners)
    }

    pub(crate) fn room_at(&self, p: V) -> Option<usize> {
        let rings = self
            .rooms
            .iter()
            .enumerate()
            .map(|(i, r)| (r.bounds, r.area, self.corners(i)));
        usize::try_from(smallest_ring(rings, p)).ok()
    }

    pub(crate) fn set_tag(&mut self, index: usize, tag: &mut PlanEdit<'_>) {
        if let Some(room) = self.rooms.get_mut(index) {
            room.tag = tag.as_mut_ptr();
        }
    }

    /// Borrow a native view for synchronous readers. The arrays belong to
    /// Rust. They must not be freed, modified or used after this owner moves.
    pub(crate) fn as_ptr_for_read(&mut self) -> *mut Faces {
        self.native.n = self.rooms.len() as i32;
        self.native.room = if self.rooms.is_empty() {
            null_mut()
        } else {
            self.rooms.as_ptr().cast_mut()
        };
        self.native.edges = self.edges.len() as i32;
        self.native.edge = self.edges.as_ptr().cast_mut();
        &raw mut self.native
    }

    /// Only the external ABI requires allocations the caller can free.
    fn export(&self) -> Faces {
        let rooms: Vec<_> = self
            .rooms
            .iter()
            .enumerate()
            .map(|(i, r)| Room {
                p: export(self.corners(i)),
                edges: export(self.boundary(i)),
                ..*r
            })
            .collect();
        Faces {
            room: if rooms.is_empty() {
                null_mut()
            } else {
                export(&rooms)
            },
            n: rooms.len() as i32,
            edge: export(&self.edges),
            edges: self.edges.len() as i32,
            limited: self.limited(),
            ..Faces::default()
        }
    }
}

/// # Safety
/// The editor must own the old native arrays with no reader still using
/// them. Any wall and tag identities in the new graph must belong to its
/// current drawing. Publish complete native storage before retiring the old.
pub(crate) unsafe fn replace_editor_faces(editor: &App, graph: Option<DetectedFaces>) {
    let next = graph
        .as_ref()
        .map(DetectedFaces::export)
        .unwrap_or_default();
    let mut previous = editor.faces.replace(next);
    // SAFETY: the swap transfers exclusive ownership of any prior arrays.
    unsafe { free_faces(&mut previous) }
}

/// # Safety
/// Release the current editor's owned room graph after all readers stop.
pub unsafe fn release_editor_faces() {
    if on_editor_thread() {
        unsafe { replace_editor_faces(&app(), None) }
    }
}

/// # Safety
/// A non-null graph must retain all of its room and edge arrays for the call.
#[no_mangle]
pub unsafe extern "C" fn room_at(f: *mut Faces, p: V) -> i32 {
    FaceView::from_raw(f).room_at(p)
}

/// # Safety
/// A non-null pointer must refer to the exclusive owner returned by detect
/// or detect_boundaries, or to an already cleared graph.
#[no_mangle]
pub unsafe extern "C" fn free_faces(f: *mut Faces) {
    let Some(slot) = f.as_mut() else { return };
    let graph = std::mem::take(slot);
    for r in view(graph.room, graph.n) {
        free(r.p.cast());
        free(r.edges.cast());
    }
    free(graph.room.cast());
    free(graph.edge.cast());
}

/// A wall centerline and the distances where other walls cross it.
struct Line {
    a: V,
    b: V,
    u: V,
    len: f64,
    half: f64,
    wall: *mut Json,
    cuts: Vec<f64>,
}

struct Vertex {
    p: V,
    first: Option<usize>,
}

/// One direction of a stretch. The opposite direction has index `i ^ 1`.
struct Half {
    start: usize,
    end: usize,
    sibling: Option<usize>,
    next: Option<usize>,
    seen: bool,
    dir: V,
    half: f64,
}

/// A traced room in owned memory. Edge k is stretch k/2, reversed when odd.
struct Face {
    ring: Vec<V>,
    edges: Vec<i32>,
    area: f64,
    standard_area: f64,
    bounds: Bounds,
    tag: *mut Json,
}

const CUT_LIMIT: usize = 32768;

/// Split lines where they meet. Returns false for a plan over the limit.
fn cut_lines(lines: &mut [Line]) -> bool {
    let mut cuts = 2 * lines.len();
    for i in 0..lines.len() {
        let (head, rest) = lines.split_at_mut(i + 1);
        let a = &mut head[i];
        for b in rest {
            let det = cross(a.u, b.u);
            if fabs(det) < 1e-8 {
                continue;
            }
            let diff = sub(b.a, a.a);
            let s = cross(diff, b.u) / det;
            let t = cross(diff, a.u) / det;
            if s < -0.5 || s > a.len + 0.5 || t < -0.5 || t > b.len + 0.5 {
                continue;
            }
            if s > 0.5 && s < a.len - 0.5 {
                a.cuts.push(s);
                cuts += 1;
            }
            if t > 0.5 && t < b.len - 0.5 {
                b.cuts.push(t);
                cuts += 1;
            }
            if cuts > CUT_LIMIT {
                return false;
            }
        }
    }
    true
}

/// Points within half an inch share a vertex. The latest match wins.
fn vertex(nodes: &mut Vec<Vertex>, p: V) -> usize {
    let near = nodes.iter().rposition(|node| {
        let d = sub(node.p, p);
        dot(d, d) <= 0.25
    });
    near.unwrap_or_else(|| {
        nodes.push(Vertex { p, first: None });
        nodes.len() - 1
    })
}

/// Build the stretches between cuts, with a half-edge for each direction.
fn link_lines(lines: &mut [Line]) -> (Vec<Vertex>, Vec<Half>, Vec<Stretch>) {
    let mut nodes = Vec::new();
    let mut halves: Vec<Half> = Vec::new();
    let mut edges = Vec::new();
    for l in lines {
        l.cuts.sort_unstable_by(|a, b| order(*a, *b));
        let last = l.cuts.len() - 1;
        let mut ia = vertex(&mut nodes, l.a);
        for (j, &s) in l.cuts.iter().enumerate().skip(1) {
            let end = if j == last {
                l.b
            } else {
                add(l.a, mul(l.u, s))
            };
            let ib = vertex(&mut nodes, end);
            if ia == ib {
                continue;
            }
            let (a, b) = (nodes[ia].p, nodes[ib].p);
            edges.push(Stretch {
                a,
                b,
                wall: l.wall,
                left: -1,
                right: -1,
            });
            for (start, end, sign) in [(ia, ib, 1.0), (ib, ia, -1.0)] {
                let index = halves.len();
                halves.push(Half {
                    start,
                    end,
                    sibling: nodes[start].first.replace(index),
                    next: None,
                    seen: false,
                    dir: mul(unit(sub(b, a)), sign),
                    half: l.half,
                });
            }
            ia = ib;
        }
    }
    (nodes, halves, edges)
}

/// The half-edges leaving a vertex, newest first.
fn leaving<'a>(node: &Vertex, halves: &'a [Half]) -> impl Iterator<Item = usize> + 'a {
    std::iter::successors(node.first, move |&i| halves[i].sibling)
}

/* A dead-end partition changes neither the outline nor the measured room.
Keep it as a stretch for picking, materials and temporary dimensions. */

/// Prune dead ends, then link each half-edge to the next one around its face.
/// Returns the remaining half-edges in the order to trace them.
fn order_faces(nodes: &[Vertex], halves: &mut [Half]) -> Vec<usize> {
    let mut degree: Vec<usize> = nodes
        .iter()
        .map(|node| leaving(node, halves).count())
        .collect();
    let mut queue: Vec<usize> = (0..nodes.len()).filter(|&i| degree[i] == 1).collect();
    let mut head = 0;
    while let Some(&i) = queue.get(head) {
        head += 1;
        if degree[i] != 1 {
            continue;
        }
        let only = leaving(&nodes[i], halves).find(|&j| !halves[j].seen);
        if let Some(j) = only {
            halves[j].seen = true;
            halves[j ^ 1].seen = true;
            degree[i] = 0;
            let end = halves[j].end;
            degree[end] -= 1;
            if degree[end] == 1 {
                queue.push(end);
            }
        }
    }
    let mut order_ = Vec::with_capacity(halves.len());
    let mut dirs = Vec::new();
    for (node, &degree) in nodes.iter().zip(&degree) {
        if degree < 2 {
            continue;
        }
        dirs.clear();
        dirs.extend(
            leaving(node, halves)
                .filter(|&j| !halves[j].seen)
                .map(|j| (halves[j].dir.y.atan2(halves[j].dir.x), j)),
        );
        dirs.sort_unstable_by(|a, b| order(a.0, b.0).then(a.1.cmp(&b.1)));
        let mut previous = dirs.last().map(|dir| dir.1);
        for &(_, j) in &dirs {
            halves[j ^ 1].next = previous.replace(j);
            order_.push(j);
        }
    }
    order_
}

/// Offset a room corner to the finished faces. Keep sharp joints from spiking.
fn room_corner(prev: V, p: V, a: &Half, b: &Half) -> V {
    let x = add(prev, mul(perp(a.dir), a.half));
    let y = add(p, mul(perp(b.dir), b.half));
    let det = cross(a.dir, b.dir);
    if fabs(det) < 1e-8 {
        return y;
    }
    let q = add(x, mul(a.dir, cross(sub(y, x), b.dir) / det));
    let miter = 6.0 * fmax(fabs(a.half), fabs(b.half));
    if dist(q, p) <= miter {
        q
    } else {
        y
    }
}

/// Walk every closed loop once. Counterclockwise loops are rooms, clockwise
/// loops are the outer boundaries, returned here as counterclockwise rings.
fn trace_faces(
    nodes: &[Vertex],
    halves: &mut [Half],
    edges: &mut [Stretch],
) -> (Vec<Face>, Vec<Vec<V>>) {
    let mut faces: Vec<Face> = Vec::new();
    let mut outer = Vec::new();
    let mut walk = Vec::new();
    for first in order_faces(nodes, halves) {
        if halves[first].seen {
            continue;
        }
        walk.clear();
        let mut signed_area = 0.0;
        let mut current = Some(first);
        while let Some(j) = current.filter(|&j| !halves[j].seen) {
            let h = &mut halves[j];
            h.seen = true;
            walk.push(j);
            signed_area += cross(nodes[h.start].p, nodes[h.end].p);
            current = h.next;
        }
        if current != Some(first) || walk.len() < 3 || fabs(signed_area) <= 1.0 {
            continue;
        }
        let mut a = &halves[walk[walk.len() - 1]];
        let mut ring = Vec::with_capacity(walk.len());
        for &j in &walk {
            let b = &halves[j];
            ring.push(room_corner(nodes[a.start].p, nodes[b.start].p, a, b));
            a = b;
        }
        if signed_area < 0.0 {
            ring.reverse();
            outer.push(ring);
            continue;
        }
        let area = sides(ring.iter().copied()).fold(0.0, |sum, (a, b)| sum + cross(a, b) / 2.0);
        if area <= 1.0 {
            continue;
        }
        for &j in &walk {
            let edge = &mut edges[j / 2];
            if j % 2 != 0 {
                edge.right = faces.len() as i32;
            } else {
                edge.left = faces.len() as i32;
            }
        }
        faces.push(Face {
            edges: walk.iter().map(|&j| j as i32).collect(),
            area,
            standard_area: 0.0,
            bounds: bounds_of(&ring),
            ring,
            tag: null_mut(),
        });
    }
    (faces, outer)
}

fn directed(edges: &[Stretch], k: i32) -> (V, V) {
    let e = &edges[k as usize / 2];
    if k & 1 != 0 {
        (e.b, e.a)
    } else {
        (e.a, e.b)
    }
}

// Use wall centerlines so a tag still belongs to its room when a new
// finish covers the anchor. An enclosed room gets first choice of tags.

fn match_rooms(faces: &mut [Face], edges: &[Stretch], mut tags: Vec<(V, *mut Json)>) {
    let mut by_size: Vec<&mut Face> = faces.iter_mut().collect();
    by_size.sort_by(|a, b| order(a.area, b.area));
    let mut centers = Vec::new();
    for face in by_size {
        centers.clear();
        centers.extend(face.edges.iter().map(|&k| directed(edges, k).0));
        if let Some(i) = tags.iter().position(|tag| contains(&centers, tag.0)) {
            face.tag = tags.remove(i).1;
        }
    }
}

/// Give a stretch outside every loop the room it stands in.
fn fill_sides(faces: &[Face], edges: &mut [Stretch], halves: &[Half]) {
    let room_of = |p| smallest_ring(faces.iter().map(|f| (f.bounds, f.area, &f.ring[..])), p);
    for (i, s) in edges.iter_mut().enumerate() {
        let center = mul(add(s.a, s.b), 0.5);
        let off = mul(perp(unit(sub(s.b, s.a))), halves[2 * i].half + 1.0);
        if s.left < 0 {
            s.left = room_of(add(center, off));
        }
        if s.right < 0 {
            s.right = room_of(sub(center, off));
        }
    }
}

/// Measure to interior centerlines and to the outside of exterior walls.
fn standard_area(face: &Face, edges: &[Stretch], halves: &[Half]) -> f64 {
    let reach = |k: i32| {
        let e = &edges[k as usize / 2];
        if e.left < 0 || e.right < 0 {
            -halves[k as usize].half
        } else {
            0.0
        }
    };
    let Some(&(mut ia)) = face.edges.last() else {
        return 0.0;
    };
    let mut corners = face.edges.iter().map(|&ib| {
        let x = directed(edges, ia).0;
        let (y, z) = directed(edges, ib);
        let q = join(y, unit(sub(y, x)), reach(ia), y, unit(sub(z, y)), reach(ib));
        ia = ib;
        q
    });
    fabs(doubled_area(&mut corners)) * 0.5
}

/// # Safety
/// The plan and terminated level id must be readable. Free the result
/// exactly once with free_faces. It borrows wall and tag identities.
#[no_mangle]
pub unsafe extern "C" fn detect(plan: *mut Json, level: *mut i8) -> Faces {
    detect_boundaries(plan, level, null_mut())
}

/// # Safety
/// Same as detect. A non-null outer array must be writable once the graph
/// has been copied, and receives ownership of the boundary rings.
#[no_mangle]
pub unsafe extern "C" fn detect_boundaries(
    plan: *mut Json,
    level: *mut i8,
    outer: *mut Json,
) -> Faces {
    if level.is_null() {
        return DetectedFaces::from_geometry(Vec::new(), Vec::new(), false).export();
    }
    let (graph, boundaries) = detect_rooms(PlanRef::from_raw(plan), CStr::from_ptr(level));
    if !outer.is_null() {
        let mut out = PlanEdit::from_raw(outer);
        for ring in boundaries {
            out.append_owned(owned_ring(ring));
        }
    }
    graph.export()
}

pub(crate) fn detect_rooms(plan: PlanRef<'_>, level: &CStr) -> (DetectedFaces, Vec<Vec<V>>) {
    let mut limited = false;
    let mut lines = Vec::new();
    for w in plan.field(c"walls").children() {
        let d = w.direction();
        if !w.is(c"levelId", level)
            || w.flag(c"noRoomDef")
            || w.is(c"kind", c"slab-footing")
            || length(d) < 0.51
        {
            continue;
        }
        if lines.len() == 8192 {
            limited = true;
            break;
        }
        let len = length(d);
        lines.push(Line {
            a: w.point(c"a"),
            b: w.point(c"b"),
            u: unit(d),
            len,
            half: w.num(c"thickness") / 2.0,
            wall: w.as_ptr().cast_mut(),
            cuts: vec![0.0, len],
        });
    }
    if limited || !cut_lines(&mut lines) {
        return (
            DetectedFaces::from_geometry(Vec::new(), Vec::new(), true),
            Vec::new(),
        );
    }
    let (nodes, mut halves, mut edges) = link_lines(&mut lines);
    let (mut faces, boundaries) = trace_faces(&nodes, &mut halves, &mut edges);
    let tags = plan
        .field(c"roomTags")
        .children()
        .filter(|tag| tag.is(c"levelId", level))
        .map(|tag| (tag.point(c"at"), tag.as_ptr().cast_mut()))
        .collect();
    match_rooms(&mut faces, &edges, tags);
    fill_sides(&faces, &mut edges, &halves);
    for i in 0..faces.len() {
        faces[i].standard_area = standard_area(&faces[i], &edges, &halves);
    }
    (
        DetectedFaces::from_geometry(faces, edges, false),
        boundaries,
    )
}

/// Whether a point is inside a ring or within .01 of its border.
pub(crate) fn touches_ring(points: impl Iterator<Item = V>, q: V) -> bool {
    let mut hit = false;
    for (a, b) in sides(points) {
        if dist(q, closest(q, a, b)) < 0.01 {
            return true;
        }
        if (a.y > q.y) != (b.y > q.y) && a.x + ((q.y - a.y) * (b.x - a.x)) / (b.y - a.y) > q.x {
            hit = !hit;
        }
    }
    hit
}

/// Bound outline complexity and output size for callers on both sides
/// of the native interface. The direction can be any nonzero vector.
pub(crate) fn ring_intervals(
    ring: PlanRef<'_>,
    origin: V,
    dir: V,
    lo: f64,
    hi: f64,
    cap: usize,
) -> Vec<Range1> {
    if !(3..=8192).contains(&ring.count()) || hi <= lo || cap == 0 {
        return Vec::new();
    }
    line_spans(ring_points(ring), origin, unit(dir), Range1 { lo, hi }, cap)
}

/// # Safety
/// The ring must be null or readable for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn in_outline(ring: *mut Json, q: V) -> bool {
    inside_ring(PlanRef::from_raw(ring), q)
}

pub(crate) fn inside_ring(ring: PlanRef<'_>, q: V) -> bool {
    (3..=8192).contains(&ring.count()) && touches_ring(ring_points(ring), q)
}

/* Intersection with an infinite line, including collinear boundary edges. */

/// Project the ring on the line, pair the crossings, then merge what overlaps.
pub(crate) fn line_spans(
    points: impl Iterator<Item = V>,
    origin: V,
    u: V,
    limit: Range1,
    cap: usize,
) -> Vec<Range1> {
    let mut hits = Vec::new();
    let mut spans = Vec::new();
    let projected = points.map(|p| {
        let p = sub(p, origin);
        let y = cross(u, p);
        v(dot(p, u), if fabs(y) < 1e-7 { 0.0 } else { y })
    });
    for (p, q) in sides(projected) {
        if (p.y > 0.0) != (q.y > 0.0) {
            hits.push(p.x + ((q.x - p.x) * p.y) / (p.y - q.y));
        } else if p.y == 0.0 && q.y == 0.0 {
            spans.push(Range1 {
                lo: fmin(p.x, q.x),
                hi: fmax(p.x, q.x),
            });
        }
    }
    hits.sort_unstable_by(|a, b| order(*a, *b));
    spans.extend(hits.chunks_exact(2).map(|hit| Range1 {
        lo: hit[0],
        hi: hit[1],
    }));
    spans.sort_unstable_by(|a, b| order(a.lo, b.lo));
    let mut out: Vec<Range1> = Vec::with_capacity(spans.len().min(cap));
    for span in spans {
        let r = Range1 {
            lo: fmax(limit.lo, span.lo),
            hi: fmin(limit.hi, span.hi),
        };
        if r.hi <= r.lo + 1e-6 {
            continue;
        }
        let room = out.len() < cap;
        match out.last_mut() {
            Some(last) if r.lo <= last.hi + 1e-6 => last.hi = fmax(last.hi, r.hi),
            _ if room => out.push(r),
            _ => {}
        }
    }
    out
}

/// # Safety
/// The ring is readable and the output holds cap writable ranges.
#[no_mangle]
pub unsafe extern "C" fn ring_spans(
    ring: *mut Json,
    origin: V,
    dir: V,
    lo: f64,
    hi: f64,
    out: *mut Range1,
    cap: i32,
) -> i32 {
    if cap < 1 || out.is_null() {
        return 0;
    }
    let spans = ring_intervals(
        unsafe { PlanRef::from_raw(ring) },
        origin,
        dir,
        lo,
        hi,
        cap as usize,
    );
    if spans.is_empty() {
        return 0;
    }
    for (slot, &span) in output(out, cap).iter_mut().zip(&spans) {
        slot.write(span);
    }
    spans.len() as i32
}

struct AreaRing {
    q: Vec<V>,
    box_: Bounds,
    second: bool,
}

struct OutlineEdge {
    a: V,
    b: V,
    used: bool,
}

fn area_test(rings: &[AreaRing], operation: i32, p: V) -> bool {
    let mut hit = [false; 2];
    for r in rings {
        let b = &r.box_;
        if hit[usize::from(r.second)]
            || p.x < b.lo.x
            || p.y < b.lo.y
            || p.x > b.hi.x
            || p.y > b.hi.y
            || !contains(&r.q, p)
        {
            continue;
        }
        if operation == SHAPE_UNION {
            return true;
        }
        if operation == SHAPE_DIFFERENCE && r.second {
            return false;
        }
        hit[usize::from(r.second)] = true;
    }
    hit[0] && (operation != SHAPE_INTERSECTION || hit[1])
}

/// Add a border once. Returns None when the result is too complex.
fn push_edge(edges: &mut Vec<OutlineEdge>, a: V, b: V) -> Option<()> {
    if dist(a, b) < 1e-6
        || edges
            .iter()
            .any(|e| fabs(e.a.x - a.x) < 1e-6 && dist(e.a, a) < 1e-6 && dist(e.b, b) < 1e-6)
    {
        return Some(());
    }
    if edges.len() >= 8192 {
        return None;
    }
    edges.push(OutlineEdge { a, b, used: false });
    Some(())
}

/// Distances along a side, starting at `start`, where other rings meet it.
fn side_cuts(rings: &[AreaRing], own: usize, start: V, end: V, axis: V, cuts: &mut Vec<f64>) {
    let len = dist(start, end);
    cuts.clear();
    cuts.extend([0.0, len]);
    for (k, s) in rings.iter().enumerate() {
        if k == own
            || s.box_.lo.x > fmax(start.x, end.x) + 1e-6
            || s.box_.hi.x < fmin(start.x, end.x) - 1e-6
            || s.box_.lo.y > fmax(start.y, end.y) + 1e-6
            || s.box_.hi.y < fmin(start.y, end.y) - 1e-6
        {
            continue;
        }
        for (a, b) in sides(s.q.iter().copied()) {
            let p = sub(a, start);
            let d = sub(b, a);
            let det = cross(axis, d);
            if fabs(det) < 1e-9 {
                if fabs(cross(axis, p)) > 1e-7 {
                    continue;
                }
                cuts.push(clamp(dot(p, axis), 0.0, len));
                cuts.push(clamp(dot(add(p, d), axis), 0.0, len));
            } else {
                let x = cross(p, d) / det;
                let y = cross(p, axis) / det;
                if y >= -1e-8 && y <= 1.0 + 1e-8 && x > 0.0 && x < len {
                    cuts.push(x);
                }
            }
        }
    }
    cuts.sort_unstable_by(|a, b| order(*a, *b));
}

/// Cut every side at the other rings and keep the pieces with the result on one
/// side only. Returns None when the work or the result would be excessive.
fn boolean_borders(rings: &[AreaRing], operation: i32) -> Option<Vec<OutlineEdge>> {
    let total: usize = rings.iter().map(|r| r.q.len()).sum();
    let mut edges = Vec::new();
    let mut cuts = Vec::new();
    let mut work = 0;
    for (i, r) in rings.iter().enumerate() {
        for (start, end) in sides(r.q.iter().copied()) {
            let axis = unit(sub(end, start));
            if dist(start, end) < 1e-6 {
                continue;
            }
            side_cuts(rings, i, start, end, axis, &mut cuts);
            for piece in cuts.windows(2) {
                let (x, y) = (piece[0], piece[1]);
                if y - x < 1e-6 {
                    continue;
                }
                work += total;
                if work > 64_000_000 {
                    return None;
                }
                let mid = add(start, mul(axis, (x + y) / 2.0));
                let offset = mul(perp(axis), fmin(0.0001, (y - x) * 0.01));
                let before = area_test(rings, operation, add(mid, offset));
                let after = area_test(rings, operation, sub(mid, offset));
                if before == after {
                    continue;
                }
                let from = add(start, mul(axis, x));
                let to = add(start, mul(axis, y));
                // Keep the result on the left of each border.
                let (a, b) = if before { (from, to) } else { (to, from) };
                push_edge(&mut edges, a, b)?;
            }
        }
    }
    Some(edges)
}

/// Join borders into rings, taking the leftmost turn where several meet.
/// Returns None if a ring stays open.
fn trace_borders(edges: &mut [OutlineEdge]) -> Option<Vec<Vec<V>>> {
    let n = edges.len();
    let mut out = Vec::new();
    let mut points: Vec<V> = Vec::new();
    for i in 0..n {
        if edges[i].used {
            continue;
        }
        points.clear();
        let mut k = i;
        loop {
            if points.len() >= n {
                return None;
            }
            let (a, b) = (edges[k].a, edges[k].b);
            points.push(a);
            edges[k].used = true;
            if dist(b, edges[i].a) < 1e-5 {
                break;
            }
            let mut best = None;
            let mut angle = -10.0;
            for (j, e) in edges.iter().enumerate() {
                if !e.used && fabs(e.a.x - b.x) < 1e-5 && dist(e.a, b) < 1e-5 {
                    let x = sub(b, a);
                    let y = sub(e.b, b);
                    let turn = cross(x, y).atan2(dot(x, y));
                    if turn > angle {
                        angle = turn;
                        best = Some(j);
                    }
                }
            }
            k = best?;
        }
        let m = points.len();
        if m < 3 || fabs(doubled_area(points.iter().copied()) * 0.5) < 1e-5 {
            continue;
        }
        let ring: Vec<V> = (0..m)
            .filter(|&j| {
                let (a, b, c) = (points[(j + m - 1) % m], points[j], points[(j + 1) % m]);
                dist(b, closest(b, a, c)) > 1e-6
            })
            .map(|j| points[j])
            .collect();
        if ring.len() >= 3 {
            out.push(ring);
        }
    }
    Some(out)
}

/// # Safety
/// Input rings must stay readable. The caller receives ownership of a new
/// set of rings or null if the input exceeded the geometry limits.
#[no_mangle]
pub unsafe extern "C" fn shape_boolean(
    left: *mut Json,
    right: *mut Json,
    operation: i32,
) -> *mut Json {
    combine_shapes(PlanRef::from_raw(left), PlanRef::from_raw(right), operation)
        .map_or(null_mut(), json::Owned::into_raw)
}

pub(crate) fn combine_shapes(
    left: PlanRef<'_>,
    right: PlanRef<'_>,
    operation: i32,
) -> Option<json::Owned> {
    let mut total = 0usize;
    let mut rings = Vec::new();
    for (set, second) in [(left, false), (right, true)] {
        for ring in set.children() {
            let n = ring.count().max(0) as usize;
            if n < 3 {
                continue;
            }
            total += n;
            if total > 4096 {
                return None;
            }
            let q: Vec<V> = ring_points(ring).collect();
            rings.push(AreaRing {
                box_: bounds_of(&q),
                q,
                second,
            });
        }
    }
    let mut edges = boolean_borders(&rings, operation)?;
    let mut result = json::Owned::empty_array();
    for ring in trace_borders(&mut edges)? {
        result.edit().append_owned(owned_ring(ring));
    }
    Some(result)
}

/// # Safety
/// The ring must be null or readable for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn polygon_signed_area(ring: *mut Json) -> f64 {
    ring_signed_area(PlanRef::from_raw(ring))
}

pub(crate) fn ring_signed_area(ring: PlanRef<'_>) -> f64 {
    doubled_area(ring_points(ring)) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plan(*mut Json);

    impl Plan {
        fn new(source: &str) -> Self {
            let root = unsafe { parse(source.as_ptr().cast_mut().cast(), source.len()) };
            assert!(!root.is_null());
            Self(root)
        }

        fn get(&self, name: &CStr) -> *mut Json {
            unsafe { get(self.0, key(name)) }
        }
    }

    impl Drop for Plan {
        fn drop(&mut self) {
            unsafe { crate::drop(self.0) }
        }
    }

    const SQUARE: [V; 4] = [
        V { x: 0.0, y: 0.0 },
        V { x: 10.0, y: 0.0 },
        V { x: 10.0, y: 10.0 },
        V { x: 0.0, y: 10.0 },
    ];

    fn near(a: V, b: V) -> bool {
        dist(a, b) < 1e-9
    }

    fn wall(id: &str, a: (f64, f64), b: (f64, f64)) -> String {
        format!(
            r#"{{"id":"{id}","levelId":"L","thickness":6,"a":{{"x":{},"y":{}}},"b":{{"x":{},"y":{}}}}}"#,
            a.0, a.1, b.0, b.1
        )
    }

    fn box_walls() -> Vec<String> {
        vec![
            wall("s", (0.0, 0.0), (200.0, 0.0)),
            wall("e", (200.0, 0.0), (200.0, 100.0)),
            wall("n", (200.0, 100.0), (0.0, 100.0)),
            wall("w", (0.0, 100.0), (0.0, 0.0)),
        ]
    }

    #[test]
    fn sort_places_equal_elements_like_the_windows_runtime() {
        unsafe extern "C" fn by_key(a: *const c_void, b: *const c_void) -> i32 {
            let (a, b) = (*a.cast::<(i32, i32)>(), *b.cast::<(i32, i32)>());
            a.0.cmp(&b.0) as i32
        }
        let mut seed = 12345u32;
        for n in 0..200 {
            for spread in [1, 3, 10, 1000] {
                let mut expected: Vec<(i32, i32)> = (0..n)
                    .map(|i| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        ((seed >> 8) as i32 % spread, i)
                    })
                    .collect();
                let mut actual = expected.clone();
                unsafe {
                    qsort(
                        expected.as_mut_ptr().cast(),
                        expected.len(),
                        size_of::<(i32, i32)>(),
                        by_key as *mut c_void,
                    );
                }
                crt_sort(&mut actual, |a, b| a.0.cmp(&b.0));
                assert_eq!(actual, expected);
            }
        }
        // An inconsistent order must neither panic nor lose an element.
        let mut odd: Vec<i32> = (0..100).collect();
        crt_sort(&mut odd, |_, _| Ordering::Greater);
        crt_sort(&mut odd, |_, _| Ordering::Less);
        odd.sort_unstable();
        assert!(odd.iter().copied().eq(0..100));
    }

    #[test]
    fn empty_and_null_rings_are_safe() {
        unsafe {
            assert!(!inside(v(0.0, 0.0), null_mut(), 0));
            assert!(near(polygon_label(null_mut(), 0, 1.0), v(0.0, 0.0)));
            assert_eq!(
                clip_polygon(null_mut(), 0, v(1.0, 0.0), 0.0, null_mut(), 0),
                0
            );
            assert!(!in_outline(null_mut(), v(0.0, 0.0)));
            assert_eq!(polygon_signed_area(null_mut()), 0.0);
        }
        assert_eq!(sides(std::iter::empty()).count(), 0);
    }

    #[test]
    fn clipping_respects_capacity() {
        let mut out = [MaybeUninit::uninit(); 4];
        let right = v(1.0, 0.0);
        assert_eq!(clip(&SQUARE, right, 4.0, &mut out), Some(4));
        let q = out.map(|p| unsafe { p.assume_init() });
        assert!(near(q[0], v(4.0, 0.0)) && near(q[3], v(4.0, 10.0)));
        assert_eq!(clip(&SQUARE, right, 4.0, &mut out[..3]), None);
        assert_eq!(clip(&SQUARE, right, 11.0, &mut []), Some(0));
        let mut points = [V::default(); 4];
        assert_eq!(clip_into(&SQUARE, right, 4.0, &mut points), 4);
        assert!(points.iter().zip(q).all(|(&a, b)| near(a, b)));
        assert_eq!(clip_into(&SQUARE, right, 4.0, &mut points[..3]), 0);
    }

    #[test]
    fn offsets_follow_winding_and_allow_an_overlapping_output() {
        unsafe {
            let mut q = SQUARE;
            let mut out = [v(0.0, 0.0); 4];
            assert!(offset_ring(q.as_mut_ptr(), 4, 1.0, out.as_mut_ptr()));
            assert!(near(out[0], v(1.0, 1.0)) && near(out[2], v(9.0, 9.0)));
            assert!(!offset_ring(q.as_mut_ptr(), 4, 6.0, out.as_mut_ptr()));
            let p = q.as_mut_ptr();
            assert!(offset_ring(p, 4, 1.0, p));
            assert!(near(q[0], v(1.0, 1.0)) && near(q[2], v(9.0, 9.0)));
            q = SQUARE;
            q.reverse();
            assert!(offset_ring(q.as_mut_ptr(), 4, -1.0, out.as_mut_ptr()));
            assert!(near(out[3], v(-1.0, -1.0)));
        }
    }

    #[test]
    fn arcs_keep_the_direction_through_the_middle_point() {
        let (c, sweep) = arc_through(v(1.0, 0.0), v(0.0, 1.0), v(0.0, -1.0)).unwrap();
        assert!(near(c, v(0.0, 0.0)) && (sweep - 0.75 * TAU).abs() < 1e-12);
        let (_, sweep) = arc_through(v(1.0, 0.0), v(0.0, -1.0), v(0.0, 1.0)).unwrap();
        assert!((sweep + 0.75 * TAU).abs() < 1e-12);
        assert!(arc_through(v(0.0, 0.0), v(1.0, 0.0), v(2.0, 0.0)).is_none());
    }

    #[test]
    fn a_label_stays_inside_a_concave_room() {
        let ring = [
            v(0.0, 0.0),
            v(30.0, 0.0),
            v(30.0, 30.0),
            v(27.0, 30.0),
            v(27.0, 3.0),
            v(0.0, 3.0),
        ];
        let area = doubled_area(ring.iter().copied()) * 0.5;
        assert!(contains(&ring, label_point(&ring, area)));
    }

    #[test]
    fn line_spans_merge_borders_and_respect_capacity() {
        let comb = [
            v(0.0, 0.0),
            v(50.0, 0.0),
            v(50.0, 10.0),
            v(40.0, 10.0),
            v(40.0, 5.0),
            v(10.0, 5.0),
            v(10.0, 10.0),
            v(0.0, 10.0),
        ];
        let limit = Range1 { lo: 2.0, hi: 100.0 };
        let spans = |y: f64, cap| {
            line_spans(comb.into_iter(), v(0.0, y), v(1.0, 0.0), limit, cap)
                .iter()
                .map(|r| (r.lo, r.hi))
                .collect::<Vec<_>>()
        };
        assert_eq!(spans(7.0, 8), [(2.0, 10.0), (40.0, 50.0)]);
        assert_eq!(spans(7.0, 1), [(2.0, 10.0)]);
        assert_eq!(spans(5.0, 8), [(2.0, 50.0)]);
        assert!(spans(20.0, 8).is_empty());
    }

    #[test]
    fn owned_room_geometry_survives_plan_release() {
        let faces = {
            let plan = Plan::new(&format!(r#"{{"walls":[{}]}}"#, box_walls().join(",")));
            // SAFETY: both inputs are live for detection. Never follow the
            // wall or tag pointers after leaving this scope.
            DetectedFaces::new(unsafe { PlanRef::from_raw(plan.0) }, c"L")
        };
        assert!(!faces.limited());
        assert_eq!(faces.rooms().len(), 1);
        assert_eq!(faces.room_at(v(50.0, 50.0)), Some(0));
        assert_eq!(faces.room_at(v(-50.0, 50.0)), None);
        assert_eq!(faces.boundary(0).len(), faces.corners(0).len());
        for &side in faces.boundary(0) {
            assert!(faces.edges().get(side as usize / 2).is_some());
        }
    }

    #[test]
    fn rooms_ignore_dead_ends_and_claim_tags_and_sides() {
        let mut walls = box_walls();
        walls.push(wall("mid", (80.0, 0.0), (80.0, 100.0)));
        walls.push(wall("stub", (80.0, 50.0), (120.0, 50.0)));
        let plan = Plan::new(&format!(
            r#"{{"walls":[{}],"roomTags":[
                {{"id":"x","levelId":"M","at":{{"x":40,"y":50}}}},
                {{"id":"b","levelId":"L","at":{{"x":150,"y":50}}}},
                {{"id":"a","levelId":"L","at":{{"x":40,"y":50}}}}]}}"#,
            walls.join(",")
        ));
        unsafe {
            let outer = node(ARRAY);
            let mut f = detect_boundaries(plan.0, key(c"L"), outer);
            assert_eq!((f.n, f.limited, count(outer)), (2, false, 1));
            assert!((polygon_signed_area(at(outer, 0)) - 206.0 * 106.0).abs() < 1e-6);
            crate::drop(outer);
            let tags = get(plan.0, key(c"roomTags"));
            let left = room_at(&raw mut f, v(40.0, 50.0));
            let right = room_at(&raw mut f, v(150.0, 50.0));
            let rooms = view(f.room, f.n);
            let (a, b) = (&rooms[left as usize], &rooms[right as usize]);
            assert_eq!((a.tag, b.tag), (at(tags, 2), at(tags, 1)));
            assert!((a.area - 74.0 * 94.0).abs() < 1e-6);
            assert!((b.area - 114.0 * 94.0).abs() < 1e-6);
            assert!((a.standard_area - 83.0 * 106.0).abs() < 1e-6);
            // The dead end is kept as a stretch with the same room on each side.
            let walls = get(plan.0, key(c"walls"));
            let stub = view(f.edge, f.edges)
                .iter()
                .find(|e| e.wall == at(walls, 5))
                .unwrap();
            assert_eq!((stub.left, stub.right), (right, right));
            assert_eq!(room_at(&raw mut f, v(-50.0, 0.0)), -1);

            let mut spans = null_mut();
            let mid = at(walls, 4);
            let n = wall_face_spans(walls, mid, &raw mut f, &raw mut spans);
            let finish = view(spans, n);
            let found: Vec<_> = finish
                .iter()
                .map(|s| (s.left, s.room, s.from.round(), s.to.round()))
                .collect();
            let expected = [
                (true, left, 3.0, 50.0),
                (true, left, 50.0, 97.0),
                (false, right, 3.0, 47.0),
                (false, right, 53.0, 97.0),
            ];
            assert_eq!(found, expected);
            free(spans.cast());
            free_faces(&raw mut f);
            assert!(f.room.is_null() && f.edge.is_null() && f.n == 0);
        }
    }

    #[test]
    fn the_index_finds_every_joint_in_plan_order() {
        let mut walls = Vec::new();
        for i in 0..60 {
            let x = ((i * 37) % 60) as f64 * 100.0;
            walls.push(wall(&format!("a{i}"), (x, 0.0), (x + 100.0, 0.0)));
            walls.push(wall(&format!("b{i}"), (x, 0.0), (x, 80.0)));
        }
        let plan = Plan::new(&format!(r#"{{"walls":[{}]}}"#, walls.join(",")));
        unsafe {
            let walls = plan.get(c"walls");
            let index = wall_index(walls);
            let all = PlanRef::from_raw(walls);
            let mut search = WallSearch::new(all);
            for wall in all.children() {
                let w = wall.as_ptr().cast_mut();
                let nearby = nearby_walls(index, w);
                assert!(nearby != walls && count(nearby) < 10);
                let places: Vec<_> = PlanRef::from_raw(nearby)
                    .children()
                    .map(|w| all.child_index(w.as_ptr().cast_mut()).unwrap())
                    .collect();
                let selected = search.nearby(wall);
                assert!(selected
                    .iter()
                    .map(PlanRef::as_ptr)
                    .eq(PlanRef::from_raw(nearby).children().map(PlanRef::as_ptr)));
                assert!(places.windows(2).all(|pair| pair[0] < pair[1]));
                let full = WallSet::all(PlanRef::from_raw(walls)).outline(PlanRef::from_raw(w));
                let local = selected.outline(wall);
                for (a, b) in full.into_iter().zip(local) {
                    assert!(a.x == b.x && a.y == b.y);
                }
            }
            free_wall_index(index);
            free_wall_index(null_mut());
            // A short list is returned unchanged.
            let small = Plan::new("[]");
            let index = wall_index(small.0);
            assert_eq!(nearby_walls(index, at(walls, 0)), small.0);
            free_wall_index(index);
        }
    }

    #[test]
    fn regions_follow_branches() {
        let mut walls = box_walls();
        walls.push(wall("mid", (80.0, 0.0), (80.0, 100.0)));
        let plan = Plan::new(&format!(
            r#"{{"walls":[{}],"wallRegions":[
                {{"id":"r","wallId":"s","side":"left","full":true}},
                {{"id":"gone","wallId":"s","side":"left","s0":5,"s1":5.1,"y0":0,"y1":50}}]}}"#,
            walls.join(",")
        ));
        unsafe {
            let w = at(plan.get(c"walls"), 0);
            let r = at(plan.get(c"wallRegions"), 0);
            full_region(plan.0, w, r, 100.0);
            assert_eq!((num(r, key(c"s0")), num(r, key(c"s1"))), (80.0, 200.0));
            assert!(is(get(r, key(c"from")), key(c"stem"), key(c"mid")));
            assert!(is(get(r, key(c"from")), key(c"end"), key(c"a")));
            let mut q =
                WallSet::all(PlanRef::from_raw(plan.get(c"walls"))).outline(PlanRef::from_raw(w));
            let mut spans = null_mut();
            let n = region_spans(plan.0, w, r, q.as_mut_ptr(), &raw mut spans);
            let found = view(spans, n);
            assert_eq!(found.len(), 1);
            assert!((found[0].lo - 83.0).abs() < 1e-9 && (found[0].hi - 197.0).abs() < 1e-9);
            free(spans.cast());
            let walls = PlanRef::from_raw(plan.get(c"walls"));
            assert!(settle_region(walls, &mut PlanEdit::from_raw(r)));
            assert!(!settle_region(
                walls,
                &mut PlanEdit::from_raw(at(plan.get(c"wallRegions"), 1))
            ));
        }
    }

    #[test]
    fn booleans_combine_and_reject_oversized_rings() {
        let a = Plan::new(r#"[[{"x":0,"y":0},{"x":8,"y":0},{"x":8,"y":8},{"x":0,"y":8}]]"#);
        let b = Plan::new(r#"[[{"x":4,"y":0},{"x":16,"y":0},{"x":16,"y":4},{"x":4,"y":4}]]"#);
        let hole = Plan::new(r#"[[{"x":2,"y":2},{"x":4,"y":2},{"x":4,"y":4},{"x":2,"y":4}]]"#);
        for (other, operation, areas) in [
            (&b, SHAPE_UNION, vec![96.0]),
            (&b, SHAPE_INTERSECTION, vec![16.0]),
            (&b, SHAPE_DIFFERENCE, vec![48.0]),
            (&hole, SHAPE_DIFFERENCE, vec![64.0, -4.0]),
        ] {
            let result = Plan(unsafe { shape_boolean(a.0, other.0, operation) });
            let rings = unsafe { PlanRef::from_raw(result.0) };
            assert_eq!(rings.count() as usize, areas.len());
            for (ring, area) in rings.children().zip(areas) {
                assert!((ring_signed_area(ring) - area).abs() < 1e-9);
            }
        }
        let many = vec![r#"{"x":1,"y":1}"#; 4097].join(",");
        let large = Plan::new(&format!("[[{many}]]"));
        unsafe {
            assert!(shape_boolean(large.0, null_mut(), SHAPE_UNION).is_null());
            let empty = Plan(shape_boolean(null_mut(), null_mut(), SHAPE_UNION));
            assert!(!empty.0.is_null() && count(empty.0) == 0);
        }
    }

    #[test]
    fn finishes_keep_priority_for_the_structural_layer() {
        let show = layer_lines(&[0.5, 0.5, 4.0, 0.5], 2.0, 5.5, 5.5, 1.0);
        assert_eq!(show, [false, false, true, false]);
        assert_eq!(
            layer_lines(&[0.5, 0.5, 4.0, 0.5], 2.0, 5.5, 5.5, 0.1),
            [false, true, true, true]
        );
        assert!(layer_lines(&[], 0.0, 1.0, 1.0, 1.0).is_empty());
    }

    #[test]
    fn framing_shows_only_exposed_faces() {
        let mut spans = [
            Range1 { lo: 20.0, hi: 30.0 },
            Range1 { lo: -5.0, hi: 2.0 },
            Range1 { lo: 25.0, hi: 40.0 },
        ];
        let mut found = Vec::new();
        uncovered(0.0, 50.0, &mut spans, |a, b| found.push((a, b)));
        assert_eq!(found, [(2.0, 20.0), (40.0, 50.0)]);
    }
}
