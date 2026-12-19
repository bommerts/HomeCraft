use crate::*;
const MAX_BARRIERS: usize = 262144;
const MAX_WALK_POINTS: usize = 524288;
const LEAF_SIZE: usize = 12;

#[derive(Copy, Clone)]
struct Barrier {
    a: V,
    b: V,
    half: f64,
    low: f64,
    high: f64,
}

struct Branch {
    lo: V,
    hi: V,
    first: usize,
    n: usize,
    children: Option<(usize, usize)>,
}

struct SurfacePatch {
    bounds: Bounds,
    range: std::ops::Range<usize>,
    origin: V,
    slope: V,
    z: f64,
    deck: bool,
}

/// The collision map owns all room, paving and floor data. No drawing
/// pointer survives the construction of a walk world.
#[derive(Default)]
pub struct WalkWorld {
    levels: Vec<WalkLevel>,
    grade: f64,
    uneven: bool,
    site: Option<WalkSite>,
    blocks: Vec<Barrier>,
    tree: Vec<Branch>,
    surfaces: Vec<SurfacePatch>,
    points: Vec<V>,
    limited: bool,
}

impl WalkWorld {
    fn block(&mut self, a: V, b: V, thick: f64, low: f64, high: f64) {
        if high <= low + 0.0001
            || thick < 0.
            || !(a.x + a.y + b.x + b.y + thick + low + high).is_finite()
        {
            return;
        }
        if self.blocks.len() >= MAX_BARRIERS {
            self.limited = true;
            return;
        }
        self.blocks.push(Barrier {
            a,
            b,
            half: thick * 0.5,
            low,
            high,
        });
    }
    fn index_barriers(&mut self) {
        self.tree.clear();
        if !self.blocks.is_empty() {
            self.tree.reserve(4 * self.blocks.len() / LEAF_SIZE + 1);
            partition_blocks(&mut self.tree, &mut self.blocks, 0);
        }
    }
    fn patch(&mut self, points: &[V], z: f64, origin: V, slope: V, deck: bool) {
        if points.len() < 3 || !z.is_finite() {
            return;
        }
        if points.len() > MAX_WALK_POINTS - self.points.len() {
            self.limited = true;
            return;
        }
        let mut bounds = Bounds::default();
        for &point in points {
            grow(&mut bounds, point);
        }
        let first = self.points.len();
        self.points.extend_from_slice(points);
        self.surfaces.push(SurfacePatch {
            bounds,
            range: first..self.points.len(),
            origin,
            slope,
            z,
            deck,
        });
    }
    fn surface_at(&self, q: V, last: f64, deck: bool) -> f64 {
        let mut best = f64::NEG_INFINITY;
        let tol = if deck { 0.26 } else { 1e-5 };
        for s in &self.surfaces {
            let b = s.bounds;
            if s.deck != deck
                || q.x < b.lo.x - tol
                || q.x > b.hi.x + tol
                || q.y < b.lo.y - tol
                || q.y > b.hi.y + tol
            {
                continue;
            }
            let points = &self.points[s.range.clone()];
            if !contains(points, q)
                && !points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .any(|(&a, &b)| dist(q, closest(q, a, b)) <= tol)
            {
                continue;
            }
            let z = s.z + dot(s.slope, sub(q, s.origin));
            if (z - last).abs() < (best - last).abs() {
                best = z;
            }
        }
        best
    }
}

fn partition_blocks(tree: &mut Vec<Branch>, items: &mut [Barrier], first: usize) -> usize {
    let slot = tree.len();
    let mut lo = v(f64::INFINITY, f64::INFINITY);
    let mut hi = v(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for r in items.iter() {
        lo.x = lo.x.min(r.a.x.min(r.b.x) - r.half);
        lo.y = lo.y.min(r.a.y.min(r.b.y) - r.half);
        hi.x = hi.x.max(r.a.x.max(r.b.x) + r.half);
        hi.y = hi.y.max(r.a.y.max(r.b.y) + r.half);
    }
    let n = items.len();
    tree.push(Branch {
        lo,
        hi,
        first,
        n,
        children: None,
    });
    if n > LEAF_SIZE {
        let horizontal = hi.x - lo.x > hi.y - lo.y;
        let center = |r: &Barrier| {
            if horizontal {
                r.a.x + r.b.x
            } else {
                r.a.y + r.b.y
            }
        };
        crt_sort(items, |a, b| compare_measure(center(a), center(b)));
        let (left, right) = items.split_at_mut(n / 2);
        let l = partition_blocks(tree, left, first);
        let r = partition_blocks(tree, right, first + n / 2);
        tree[slot].children = Some((l, r));
    }
    slot
}

#[no_mangle]
pub extern "C" fn camera_crosses(from: V, to: V, a: V, b: V, clearance: f64) -> bool {
    let d: f64 = dist(to, closest(to, a, b));
    if d < clearance && d < dist(from, closest(from, a, b)) - 1e-06f64 {
        return true;
    }
    let delta: V = sub(to, from);
    let wall: V = sub(b, a);
    return cross(wall, sub(from, a)) * cross(wall, sub(to, a)) < 0.0f64
        && cross(delta, sub(a, from)) * cross(delta, sub(b, from)) < 0.0f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Sweep {
    pub from: V,
    pub to: V,
    pub lo: V,
    pub hi: V,
    pub foot: f64,
    pub head: f64,
    pub radius: f64,
    pub moving: bool,
}
fn hits_barrier(r: &Barrier, s: &Sweep) -> bool {
    if r.high <= s.foot || r.low >= s.head {
        return false;
    }
    let clear = r.half + s.radius;
    if s.moving {
        camera_crosses(s.from, s.to, r.a, r.b, clear)
    } else {
        dist(s.to, closest(s.to, r.a, r.b)) < clear
    }
}

fn obstructed(w: &WalkWorld, k: usize, s: &Sweep) -> bool {
    let b = &w.tree[k];
    if b.hi.x < s.lo.x || b.hi.y < s.lo.y || b.lo.x > s.hi.x || b.lo.y > s.hi.y {
        return false;
    }
    if let Some((left, right)) = b.children {
        return obstructed(w, left, s) || obstructed(w, right, s);
    }
    w.blocks[b.first..b.first + b.n]
        .iter()
        .any(|r| hits_barrier(r, s))
}

fn blocked(w: &WalkWorld, from: V, to: V, low: f64, high: f64, radius: f64, moving: bool) -> bool {
    let sweep = Sweep {
        from,
        to,
        lo: v(from.x.min(to.x) - radius, from.y.min(to.y) - radius),
        hi: v(from.x.max(to.x) + radius, from.y.max(to.y) + radius),
        foot: low,
        head: high,
        radius,
        moving,
    };
    w.limited || (!w.tree.is_empty() && obstructed(w, 0, &sweep))
}

/// # Safety
/// A non-null world is live on its owning thread.
#[no_mangle]
pub unsafe extern "C" fn camera_bump(w: *mut WalkWorld, from: V, to: V, eye: f64) -> bool {
    unsafe { w.as_ref() }.is_some_and(|world| world.bump(from, to, eye))
}

unsafe fn patch(w: *mut WalkWorld, q: *mut V, n: i32, z: f64, origin: V, slope: V, deck: bool) {
    if n < 3 || q.is_null() {
        return;
    }
    // SAFETY: callers supply the n initialized points of a tread or deck.
    (*w).patch(
        std::slice::from_raw_parts(q, n as usize),
        z,
        origin,
        slope,
        deck,
    );
}

unsafe extern "C" fn stair_patch(ctx: *mut c_void, t: *mut Tread) {
    let w: *mut WalkWorld = ctx as *mut WalkWorld;
    let mut z: f64 = (*t).top;
    let mut slope: V = V::default();
    if (*t).flight != 0 || ((*t).ramp as i32) != 0 {
        let d: V = sub((*t).back[0], (*t).front[0]);
        slope = mul(d, (*t).step / fmax(1e-09f64, dot(d, d)));
        z -= (*t).step
            * (if ((*t).ramp as i32) != 0 {
                1.0f64
            } else {
                0.5f64
            });
        {
            let mut i: i32 = 0;
            while i < 2 {
                (*w).block(
                    (*t).front[i as usize],
                    (*t).back[i as usize],
                    1.5f64,
                    (*t).top - (*t).step - ((if ((*t).ramp as i32) != 0 { 2 } else { 10 }) as f64),
                    (*t).top + 2.0f64,
                );
                i += 1;
            }
        }
    }
    patch(w, (*t).points, (*t).count, z, (*t).front[0], slope, false);
}

unsafe fn rails(w: *mut WalkWorld, list: *mut RailList) {
    {
        let mut i: i32 = 0;
        while i < (*list).n {
            {
                let r: RailRun = *(*list).runs.offset(i as isize);
                let n: i32 = (if fabs(r.za - r.zb) < 0.001f64 {
                    1
                } else {
                    (clamp(ceil(dist(r.a, r.b) / 12.0f64), 1.0f64, 2048.0f64) as i32)
                });
                let d: V = mul(sub(r.b, r.a), 1.0f64 / (n as f64));
                let dz: f64 = (r.zb - r.za) / (n as f64);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let z: f64 = r.za + (j as f64) * dz;
                            (*w).block(
                                add(r.a, mul(d, j as f64)),
                                add(r.a, mul(d, (j + 1) as f64)),
                                if (r.guard as i32) != 0 {
                                    3.5f64
                                } else {
                                    3.0f64
                                },
                                fmin(z, z + dz) - 2.0f64,
                                fmax(z, z + dz) + r.height,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    (*list).n = 0;
}

unsafe fn deck_patches(w: *mut WalkWorld, d: *mut Deck) {
    patch(
        w,
        (*d).outline,
        (*d).n,
        (*d).top,
        v(0.0f64, 0.0f64),
        v(0.0f64, 0.0f64),
        true,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).used {
            {
                let p: *mut DeckPart = (*d).parts.offset(i as isize);
                if (*p).type_ == DK_STEP || (*p).type_ == DK_STEP_BLOCK || (*p).type_ == DK_PAD {
                    patch(
                        w,
                        &raw mut (*p).q as *mut V,
                        4,
                        (*p).z,
                        v(0.0f64, 0.0f64),
                        v(0.0f64, 0.0f64),
                        true,
                    );
                } else if (*p).type_ == DK_COLUMN {
                    (*w).block(
                        mul(add((*p).q[0], (*p).q[3]), 0.5f64),
                        mul(add((*p).q[1], (*p).q[2]), 0.5f64),
                        dist((*p).q[0], (*p).q[3]),
                        (*p).z - (*p).depth,
                        (*p).z,
                    );
                }
            }
            i += 1;
        }
    }
    rails(w, &raw mut (*d).rails);
    free_deck(d);
}

fn opening_order(a: PlanRef<'_>, b: PlanRef<'_>) -> std::cmp::Ordering {
    let start = |o: PlanRef<'_>| o.num(c"offset") - 0.5 * o.num(c"width");
    a.text(c"wallId")
        .cmp(b.text(c"wallId"))
        .then_with(|| compare_measure(start(a), start(b)))
}

fn wall_span(
    world: &mut WalkWorld,
    wall: PlanRef<'_>,
    profile: &[Rise],
    base: f64,
    start: f64,
    end: f64,
    gap: PlanRef<'_>,
) {
    if end - start < 0.001 {
        return;
    }
    let height = |x, region| wall_profile_height(wall, profile, x, region);
    let mid = (start + end) * 0.5;
    let mut top = fmax(height(start, mid), height(end, mid));
    for r in profile {
        if r.a >= start && r.a < end {
            top = fmax(top, height(r.a, r.a + 0.0001))
        }
        if r.b <= end && r.b > start {
            top = fmax(top, height(r.b, r.b - 0.0001))
        }
    }
    top += base;
    let (a, b) = (wall.along(start), wall.along(end));
    let width = wall.num(c"thickness");
    if gap.is_null() || gap.is(c"kind", c"window") {
        world.block(a, b, width, base, top);
    } else {
        let sill = base + gap.num(c"sill");
        world.block(a, b, width, base, fmin(sill, top));
        world.block(a, b, width, fmax(base, sill + gap.num(c"height")), top);
    }
}

fn wall_blocks(
    world: &mut WalkWorld,
    wall: PlanRef<'_>,
    profile: &[Rise],
    base: f64,
    slots: &[PlanRef<'_>],
) {
    if matches!(wall.text(c"kind").to_bytes(), b"divider" | b"slab-footing") {
        return;
    }
    let first = slots.partition_point(|o| o.text(c"wallId") < wall.id());
    let len = length(wall.direction());
    let mut start = 0.;
    for &gap in &slots[first..] {
        if !gap.is(c"wallId", wall.id()) {
            break;
        }
        let mid = gap.num(c"offset");
        let half = gap.num(c"width") * 0.5;
        let a = clamp(mid - half, start, len);
        let b = clamp(mid + half, a, len);
        wall_span(world, wall, profile, base, start, a, PlanRef::empty());
        wall_span(world, wall, profile, base, a, b, gap);
        start = b;
    }
    wall_span(world, wall, profile, base, start, len, PlanRef::empty());
}

fn object_blocks<'a>(world: &mut WalkWorld, lookup: SurfaceLookup<'a>, level: PlanRef<'_>) {
    let base = level.num(c"elevation");
    for item in lookup
        .plan
        .field(c"objects")
        .children()
        .filter(|item| item.is(c"levelId", level.id()))
    {
        let bottom = base + item.num(c"elevation");
        let spec = cabinet_spec(lookup.loaded, item);
        if !spec.is_null() {
            let c = cabinet_dimensions(lookup, item);
            if c.wall || spec.is(c"family", c"shelf") {
                continue;
            }
            let shape = cabinet_boundary(lookup, item, false);
            let points = shape.corners();
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                world.block(a, b, 1., bottom, bottom + c.height + 2.);
            }
        } else if catalog_definition(lookup.library, item)
            .field(c"fx")
            .is(c"chimney", c"masonry")
        {
            let c = cabinet_dimensions(lookup, item);
            let depth = fmax(6., c.depth - item.field(c"props").num(c"hearthDepth"));
            let mid = add(c.center, mul(c.d, (depth - c.depth) * 0.5));
            let r = mul(c.u, c.width * 0.5);
            world.block(sub(mid, r), add(mid, r), depth, bottom, bottom + c.height);
        }
    }
}

/// # Safety
/// The drawing and scene library are fixed during obstacle collection.
/// Rail and deck buffers belong to their respective native builders.
unsafe fn level_blocks(
    world: &mut WalkWorld,
    plan: PlanRef<'_>,
    index: i32,
    slots: &[PlanRef<'_>],
    rail: &mut RailList,
) {
    let p = plan.as_ptr().cast_mut();
    let level = plan.field(c"levels").at(index);
    let base = level.num(c"elevation");
    let lib = scene_library();
    let library = unsafe { PlanRef::from_raw(lib.data) };
    let mut detected = DetectedFaces::new(plan, level.id());
    let faces = detected.as_ptr_for_read();
    // SAFETY: the native calls borrow the fixed arrays of this detection
    // pass synchronously. The graph owns their storage through the last deck.
    let profiles = unsafe { WallRises::build(lib, plan, index, faces) };
    for wall in plan
        .field(c"walls")
        .children()
        .filter(|w| w.is(c"levelId", level.id()))
    {
        match wall.text(c"kind").to_bytes() {
            b"railing" => unsafe {
                railing_runs(p, wall.as_ptr().cast_mut(), rail);
                rails(world, rail);
            },
            b"deck-railing" => unsafe {
                let mut deck = deck_railing(p, wall.as_ptr().cast_mut(), faces);
                deck_patches(world, &mut deck);
            },
            _ => wall_blocks(world, wall, profiles.for_wall(wall), base, slots),
        }
    }
    if index > 0 && plan.field(c"stairs").count() != 0 {
        unsafe {
            well_guards(p, index, faces, rail);
            rails(world, rail)
        }
    }
    for beam in plan
        .field(c"beams")
        .children()
        .filter(|b| b.is(c"levelId", level.id()))
    {
        let top = base
            + unsafe {
                beam_top(
                    lib,
                    p,
                    level.as_ptr().cast_mut(),
                    faces,
                    beam.as_ptr().cast_mut(),
                )
            };
        world.block(
            beam.point(c"a"),
            beam.point(c"b"),
            beam.num(c"width"),
            top - beam.num(c"depth"),
            top,
        );
    }
    let lookup = SurfaceLookup {
        plan,
        library,
        loaded: library,
    };
    object_blocks(world, lookup, level);
    // SAFETY: these native countertop results are read and released
    // before the drawing or the level can change.
    unsafe {
        counter_waterfalls(plan, level, |a, b, width, bottom| {
            world.block(a, b, width, base, base + bottom);
        })
    };
    world.levels.push(WalkLevel::new(
        library,
        plan,
        level,
        FaceView::detected(&detected),
    ));
    let decks = plan.field(c"decks");
    let free = (0..decks.count()).rev().map(|i| (-1 - i, decks.at(i)));
    let tags = plan.field(c"roomTags");
    let rooms = detected
        .rooms()
        .iter()
        .enumerate()
        .map(|(i, r)| (i as i32, tags.resolve_child(r.tag)));
    for (i, owner) in free.chain(rooms) {
        if !owner.is(c"levelId", level.id())
            || (i >= 0 && room_platform_kind(library, plan, owner).is_none())
        {
            continue;
        }
        unsafe {
            let mut deck = walking_deck(p, owner.as_ptr().cast_mut(), faces, i);
            deck_patches(world, &mut deck);
        }
    }
}

fn boundary_blocks(world: &mut WalkWorld, plan: PlanRef<'_>, field: Option<TerrainView<'_>>) {
    let grade = finished_grade(plan);
    let height = |pos| field.map_or(grade - 0.6, |g| g.landscape(pos));
    for fence in plan.field(c"fences").children() {
        let path = FencePath::new(fence);
        world.limited |= path.limited;
        for (start, end) in path.segments().filter(|(post, _)| !post.gate) {
            let (x, y) = (height(start.p), height(end.p));
            world.block(
                start.p,
                end.p,
                4.,
                fmin(x, y) - 6.,
                fmax(x, y) + fence.num(c"height"),
            );
        }
    }
    for wall in plan
        .field(c"terrainWalls")
        .children()
        .filter(|w| !w.is(c"kind", c"curb"))
    {
        let closed = wall.flag(c"closed");
        let line = path_points(wall, closed);
        let next = line.iter().skip(1).chain(line.first().filter(|_| closed));
        for (&a, &b) in line.iter().zip(next) {
            let (x, y) = (height(a), height(b));
            world.block(
                a,
                b,
                wall.number(c"thickness", 4.),
                fmin(x, y) - 12.,
                fmax(x, y) + wall.num(c"height") + 48.,
            );
        }
    }
}

impl WalkWorld {
    /// # Safety
    /// Build on the thread owning this drawing, its room graph, catalog
    /// and terrain cache. Native geometry visitors must not modify them.
    pub(crate) unsafe fn build(drawing: PlanRef<'_>, site: Option<WalkSite>) -> Self {
        let p = drawing.as_ptr().cast_mut();
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let mut world = Self {
            grade: finished_grade(drawing),
            uneven: site.is_some()
                || drawing.field(c"slabs").count() != 0
                || drawing.field(c"roomTags").count() != 0,
            site,
            ..Self::default()
        };
        let mut runs = RailList::default();
        let mut slots: Vec<_> = drawing.field(c"openings").children().collect();
        crt_sort(&mut slots, |&a, &b| opening_order(a, b));
        for index in 0..drawing.field(c"levels").count() {
            unsafe { level_blocks(&mut world, drawing, index, &slots, &mut runs) };
        }
        for stair in drawing.field(c"stairs").children() {
            let object = stair.as_ptr().cast_mut();
            // SAFETY: stair_layout invokes the visitor synchronously and
            // does not keep the context after returning.
            unsafe {
                stair_layout(
                    p,
                    object,
                    Some(stair_patch),
                    std::ptr::from_mut(&mut world).cast(),
                );
                stair_rails(p, object, &mut runs);
                rails(&mut world, &mut runs);
            }
        }
        unsafe { free(runs.runs.cast()) };
        for c in drawing_chimneys(library, library, drawing) {
            let q = c.outline();
            for (&a, &b) in q.iter().zip(q.iter().cycle().skip(1)) {
                world.block(a, b, 0., c.base, c.top);
            }
        }
        if drawing.field(c"fences").count() != 0 || drawing.field(c"terrainWalls").count() != 0 {
            let field = unsafe { acquire_terrain(drawing) };
            boundary_blocks(&mut world, drawing, field.as_ref().map(TerrainOwner::view));
        }
        world.index_barriers();
        world
    }

    pub(crate) fn bump(&self, from: V, to: V, eye: f64) -> bool {
        blocked(self, from, to, eye - 6.000001, eye + 6.000001, 6., true)
    }

    /// Resolve an entire step before changing either the floor or eye height.
    pub(crate) fn step(
        &self,
        floor: i32,
        start: V,
        end: V,
        last: f64,
        eye: f64,
        bump: bool,
    ) -> Option<(i32, f64)> {
        const REACH: f64 = 14.0001;
        let current = self.levels.get(usize::try_from(floor).ok()?)?;
        let collision =
            |z: f64| bump && blocked(self, start, end, z + 14., z + fmax(15., eye), 10., true);
        if collision(last) {
            return None;
        }
        let candidate = self.surface_at(end, last, false);
        let step = candidate.is_finite() && fabs(candidate - last) <= REACH;
        let on_stair = fabs(self.surface_at(start, last, false) - last) < 0.1;
        if !step {
            let porch = self.surface_at(end, last, true);
            if porch.is_finite() && fabs(porch - last) <= REACH {
                return Some((floor, porch));
            }
            if !on_stair && (self.uneven || fabs(last - current.elevation) > 0.01) {
                let z = current.base(self.site.as_ref(), end);
                if z.is_finite() {
                    return (fabs(z - last) <= REACH).then_some((floor, z));
                }
            }
        }
        let target = if step { candidate } else { last };
        let (mut nearest, mut ground) = (floor, current.elevation);
        for (i, level) in self.levels.iter().enumerate() {
            if !level.low_basement && fabs(level.elevation - target) < fabs(ground - target) {
                nearest = i as i32;
                ground = level.elevation;
            }
        }
        let next = if step {
            candidate
        } else {
            if fabs(last - self.grade) < fabs(last - ground)
                && (on_stair || fabs(last - self.grade) <= REACH)
            {
                ground = self.grade;
            }
            if on_stair && fabs(ground - last) > REACH {
                return None;
            }
            ground
        };
        if nearest != floor && fabs(next - ground) < 10. {
            if collision(next) {
                return None;
            }
            return Some((nearest, next));
        }
        Some((floor, next))
    }
}

/// # Safety
/// The drawing and optional site are readable on this thread for the build.
/// The returned world owns its geometry until released with free_walk_world.
#[no_mangle]
pub unsafe extern "C" fn walk_world(p: *mut Json, site: *mut WalkSite) -> *mut WalkWorld {
    if p.is_null() || (!editor_available() && !rendering_copy()) {
        return null_mut();
    }
    let world = unsafe { WalkWorld::build(PlanRef::from_raw(p), site.as_ref().cloned()) };
    Box::into_raw(Box::new(world))
}

/// # Safety
/// Release one handle from walk_world, on the thread that created it.
#[no_mangle]
pub unsafe extern "C" fn free_walk_world(w: *mut WalkWorld) {
    if !w.is_null() {
        unsafe { std::mem::drop(Box::from_raw(w)) };
    }
}

/// # Safety
/// The plan and terminated level ID are readable on the drawing thread.
#[no_mangle]
pub unsafe extern "C" fn walkable(p: *mut Json, level: *mut i8, pos: V) -> bool {
    if level.is_null() || (!editor_available() && !rendering_copy()) {
        return false;
    }
    let (plan, name) = unsafe { (PlanRef::from_raw(p), std::ffi::CStr::from_ptr(level)) };
    let floor = plan.field(c"levels").find_id(name);
    if floor.is_null() {
        return false;
    }
    let world = unsafe { WalkWorld::build(plan, None) };
    let base = floor.num(c"elevation");
    let eye = plan
        .settings()
        .field(c"cameraDefaults")
        .number(c"eyeHeight", 60.);
    !blocked(
        &world,
        pos,
        pos,
        base + 14.,
        base + fmax(15., eye),
        10.,
        false,
    )
}

/// # Safety
/// The optional world is live. Non-null output slots are initialized,
/// writable, and separate from one another and from the world.
#[no_mangle]
pub unsafe extern "C" fn walking_step(
    world: *mut WalkWorld,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    eye: f64,
    bump: bool,
) -> bool {
    let Some(world) = (unsafe { world.as_ref() }) else {
        return false;
    };
    unsafe { record_step(world, floor_index, start, end, height, eye, bump) }
}

/// # Safety
/// The two in/out slots satisfy the walking_step contract.
unsafe fn record_step(
    world: &WalkWorld,
    index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    eye: f64,
    bump: bool,
) -> bool {
    if index.is_null() || height.is_null() {
        return false;
    }
    let (floor, last) = unsafe { (index.read(), height.read()) };
    let Some((level, z)) = world.step(floor, start, end, last, eye, bump) else {
        return false;
    };
    unsafe {
        index.write(level);
        height.write(z)
    };
    true
}

/// # Safety
/// Supply a readable drawing and the in/out slots required by walking_step.
#[no_mangle]
pub unsafe extern "C" fn walk_step(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
) -> bool {
    if !editor_available() && !rendering_copy() {
        return false;
    }
    let plan = unsafe { PlanRef::from_raw(p) };
    let site = unsafe { WalkSite::capture(plan) };
    unsafe { single_step(plan, floor_index, start, end, height, site) }
}

/// # Safety
/// Same as walk_step. Any supplied site is a live handle on this thread.
#[no_mangle]
pub unsafe extern "C" fn walk_step_on(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    site: *mut WalkSite,
) -> bool {
    if !editor_available() && !rendering_copy() {
        return false;
    }
    unsafe {
        single_step(
            PlanRef::from_raw(p),
            floor_index,
            start,
            end,
            height,
            site.as_ref().cloned(),
        )
    }
}

/// # Safety
/// The arguments satisfy walk_step. No drawing borrow survives the build.
unsafe fn single_step(
    plan: PlanRef<'_>,
    index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    site: Option<WalkSite>,
) -> bool {
    let world = unsafe { WalkWorld::build(plan, site) };
    let eye = plan
        .settings()
        .field(c"cameraDefaults")
        .number(c"eyeHeight", 60.);
    unsafe { record_step(&world, index, start, end, height, eye, true) }
}

#[cfg(test)]
mod walking_tests {
    use super::*;
    #[test]
    fn failed_step_preserves_both_output_slots() {
        let mut world = WalkWorld::default();
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L"}]}"#).unwrap();
        let graph = DetectedFaces::new(plan.view(), c"L");
        world.levels.push(WalkLevel::new(
            PlanRef::empty(),
            plan.view(),
            plan.view().field(c"levels").at(0),
            FaceView::detected(&graph),
        ));
        world.block(v(20., -25.), v(20., 25.), 2., 0., 80.);
        world.index_barriers();
        std::mem::drop((plan, graph));
        let (mut floor, mut last) = (0, 3.);
        let (from, to) = (v(5., 0.), v(30., 0.));
        // SAFETY: independent locals supply both slots and the complete world.
        assert!(!unsafe { walking_step(&mut world, &mut floor, from, to, &mut last, 60., true) });
        assert_eq!((floor, last), (0, 3.));
        assert_eq!(world.step(0, from, to, last, 60., false), Some((0, 0.)));
        assert_eq!(world.step(-1, from, to, last, 60., false), None);
        assert_eq!(world.step(1, from, to, last, 60., false), None);
    }

    #[test]
    fn tree_matches_a_linear_scan() {
        let mut w = WalkWorld::default();
        for i in 0..128 {
            let x = (i % 16) as f64 * 50.;
            let y = (i / 16) as f64 * 40.;
            w.block(v(x, y), v(x + 30., y + 15.), 4., 0., 72.);
        }
        w.index_barriers();
        for i in 0..500 {
            let from = v((i * 127 % 820) as f64, (i * 53 % 370) as f64);
            let to = add(from, v(-18., 7.));
            for moving in [true, false] {
                let s = Sweep {
                    from,
                    to,
                    foot: 12.,
                    head: 66.,
                    radius: 6.,
                    lo: V::default(),
                    hi: V::default(),
                    moving,
                };
                assert_eq!(
                    blocked(&w, from, to, s.foot, s.head, s.radius, moving),
                    w.blocks.iter().any(|b| hits_barrier(b, &s))
                );
                assert!(!blocked(&w, from, to, 72., 90., 6., moving));
            }
        }
    }
    #[test]
    fn nearest_height_and_tolerance_depend_on_surface() {
        let mut w = WalkWorld::default();
        let ring = [v(0., 0.), v(10., 0.), v(10., 10.), v(0., 10.)];
        for z in [0., 10.] {
            w.patch(&ring, z, v(0., 0.), v(0.5, 0.), false);
        }
        w.patch(&ring, 20., V::default(), V::default(), true);
        assert_eq!(w.surface_at(v(2., 1.), 10., false), 11.);
        assert_eq!(w.surface_at(v(2., 1.), 0., false), 1.);
        assert_eq!(w.surface_at(v(-0.2, 2.), 0., true), 20.);
        assert_eq!(w.surface_at(v(-0.2, 2.), 0., false), f64::NEG_INFINITY);
    }
}

#[test]
fn profiles_and_openings_define_walkthrough_barriers() {
    let model=json::Owned::from_bytes(br#"{"wall":{"id":"w","a":{"x":0,"y":0},"b":{"x":180,"y":0},"thickness":6,"height":96},"openings":[{"wallId":"a","offset":12,"width":20},{"wallId":"w","kind":"door","offset":40,"width":32,"height":84},{"wallId":"w","kind":"window","offset":124,"width":24,"height":48,"sill":24},{"wallId":"z","offset":154,"width":20}]}"#).unwrap();
    let slots: Vec<_> = model.view().field(c"openings").children().collect();
    let rises = [Rise {
        a: 60.,
        b: 90.,
        start: 108.,
        end: 128.,
        ..Rise::default()
    }];
    let mut world = WalkWorld::default();
    wall_blocks(&mut world, model.view().field(c"wall"), &rises, 8., &slots);
    world.index_barriers();
    assert_eq!(world.blocks.len(), 5);
    let hit = |x, z| blocked(&world, v(x, -12.), v(x, 12.), z, z + 1., 0., true);
    assert!(!hit(40., 64.));
    assert!(hit(40., 98.));
    assert!(hit(124., 64.));
    assert!(hit(75., 128.));
    assert!(!hit(158., 128.));
}
