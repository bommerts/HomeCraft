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

/// Opaque handle. Only the plan and terrain belong to the caller.
#[derive(Default)]
pub struct WalkWorld {
    p: *mut Json,
    site: *mut WalkSite,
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

#[no_mangle]
pub unsafe extern "C" fn camera_bump(w: *mut WalkWorld, from: V, to: V, eye: f64) -> bool {
    w.as_ref()
        .is_some_and(|world| blocked(world, from, to, eye - 6.000001, eye + 6.000001, 6.0, true))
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

unsafe fn wall_span(
    world: *mut WalkWorld,
    wall: *mut Json,
    profile: Profiles,
    base: f64,
    start: f64,
    end: f64,
    gap: *mut Json,
) {
    if end - start < 0.001f64 {
        return;
    }
    let mid: f64 = (start + end) * 0.5f64;
    let mut top: f64 = fmax(
        top_at(wall, profile, start, mid),
        top_at(wall, profile, end, mid),
    );
    {
        let mut i: i32 = 0;
        while i < profile.n {
            {
                let r: Rise = *profile.items.offset(i as isize);
                if r.a >= start && r.a < end {
                    top = fmax(top, top_at(wall, profile, r.a, r.a + 0.0001f64));
                }
                if r.b <= end && r.b > start {
                    top = fmax(top, top_at(wall, profile, r.b, r.b - 0.0001f64));
                }
            }
            i += 1;
        }
    }
    top += base;
    let a: V = along(wall, start);
    let b: V = along(wall, end);
    let width: f64 = num(wall, c"thickness".as_ptr().cast_mut());
    if gap.is_null()
        || (is(
            gap,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        (*world).block(a, b, width, base, top);
    } else {
        let sill: f64 = base + num(gap, c"sill".as_ptr().cast_mut());
        (*world).block(a, b, width, base, fmin(sill, top));
        (*world).block(
            a,
            b,
            width,
            fmax(base, sill + num(gap, c"height".as_ptr().cast_mut())),
            top,
        );
    }
}

unsafe fn wall_blocks(
    world: *mut WalkWorld,
    wall: *mut Json,
    profile: Profiles,
    base: f64,
    slots: &[*mut Json],
) {
    let view = PlanRef::from_raw(wall);
    if view.is(c"kind", c"divider") || view.is(c"kind", c"slab-footing") {
        return;
    }
    let first = slots.partition_point(|&o| PlanRef::from_raw(o).text(c"wallId") < view.id());
    let len = length(view.direction());
    let mut start = 0.;
    for &gap in &slots[first..] {
        let opening = PlanRef::from_raw(gap);
        if !opening.is(c"wallId", view.id()) {
            break;
        }
        let mid = opening.num(c"offset");
        let half = opening.num(c"width") * 0.5;
        let a = clamp(mid - half, start, len);
        let b = clamp(mid + half, a, len);
        wall_span(world, wall, profile, base, start, a, null_mut());
        wall_span(world, wall, profile, base, a, b, gap);
        start = b;
    }
    wall_span(world, wall, profile, base, start, len, null_mut());
}

unsafe fn object_blocks(w: *mut WalkWorld, level: *mut Json) {
    let p: *mut Json = (*w).p;
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let bottom: f64 = base + num(o, c"elevation".as_ptr().cast_mut());
                if !cabinet_type(o).is_null() {
                    let c: Cabinet = cabinet(p, o);
                    if (c.wall as i32) != 0 || strcmp(c.family, c"shelf".as_ptr().cast_mut()) == 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut shape: Footprint = cabinet_outline(c, false);
                    {
                        let mut j: i32 = 0;
                        while j < shape.n {
                            (*w).block(
                                shape.pt[j as usize],
                                shape.pt[((j + 1) % shape.n) as usize],
                                1.0f64,
                                bottom,
                                bottom + c.height + 2.0f64,
                            );
                            j += 1;
                        }
                    }
                } else if is(
                    get(definition(scene_library(), o), c"fx".as_ptr().cast_mut()),
                    c"chimney".as_ptr().cast_mut(),
                    c"masonry".as_ptr().cast_mut(),
                ) {
                    let c: Cabinet = cabinet(p, o);
                    let depth: f64 = fmax(
                        6.0f64,
                        c.depth
                            - num(
                                get(o, c"props".as_ptr().cast_mut()),
                                c"hearthDepth".as_ptr().cast_mut(),
                            ),
                    );
                    let mid: V = add(c.center, mul(c.d, (depth - c.depth) * 0.5f64));
                    let r: V = mul(c.u, c.width * 0.5f64);
                    (*w).block(sub(mid, r), add(mid, r), depth, bottom, bottom + c.height);
                }
            }
            i += 1;
        }
    }
    let tops: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(tops) {
            {
                let top: *mut Json = at(tops, i);
                if !is(top, c"levelId".as_ptr().cast_mut(), id(level))
                    || count(get(top, c"waterfall".as_ptr().cast_mut())) == 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut kitchen: Kitchen = counter_runs(p, level);
                {
                    let mut j: i32 = 0;
                    while j < kitchen.n {
                        {
                            let t: Counter = *kitchen.tops.offset(j as isize);
                            let n: i32 = count(t.outline);
                            {
                                let mut a: i32 = 0;
                                while !t.waterfall.is_null() && a < n {
                                    if *t.waterfall.offset(a as isize) {
                                        (*w).block(
                                            xy(at(t.outline, a)),
                                            xy(at(t.outline, (a + 1) % n)),
                                            t.thickness,
                                            base,
                                            base + t.bottom,
                                        );
                                    }
                                    a += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free_kitchen(&raw mut kitchen);
                break 'cycle3;
            }
            i += 1;
        }
    }
}

unsafe fn level_blocks(w: *mut WalkWorld, index: i32, slots: &[*mut Json], rail: *mut RailList) {
    let p: *mut Json = (*w).p;
    let level: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let beams: *mut Json = get(p, c"beams".as_ptr().cast_mut());
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let mut faces: Faces = detect(p, id(level));
    let prof: Profiles = build_wall_profiles(scene_library(), p, index, &raw mut faces);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                if !is(wall, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) {
                    railing_runs(p, wall, rail);
                    rails(w, rail);
                } else if is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"deck-railing".as_ptr().cast_mut(),
                ) {
                    let mut d: Deck = deck_railing(p, wall, &raw mut faces);
                    deck_patches(w, &raw mut d);
                } else {
                    wall_blocks(w, wall, wall_profile(prof, wall), base, slots);
                }
            }
            i += 1;
        }
    }
    free(prof.items as *mut c_void);
    if index > 0 && count(get(p, c"stairs".as_ptr().cast_mut())) != 0 {
        well_guards(p, index, &raw mut faces, rail);
        rails(w, rail);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(beams) {
            {
                let o: *mut Json = at(beams, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let top: f64 = base + beam_top(scene_library(), p, level, &raw mut faces, o);
                (*w).block(
                    pt(o, c"a".as_ptr().cast_mut()),
                    pt(o, c"b".as_ptr().cast_mut()),
                    num(o, c"width".as_ptr().cast_mut()),
                    top - num(o, c"depth".as_ptr().cast_mut()),
                    top,
                );
            }
            i += 1;
        }
    }
    object_blocks(w, level);
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    {
        let mut i: i32 = -count(decks);
        'cycle3: while i < faces.n {
            {
                let o: *mut Json = (if i < 0 {
                    at(decks, (-i) - 1)
                } else {
                    (*faces.room.offset(i as isize)).tag
                });
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                    || (i >= 0 && !is_platform(p, o))
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut d: Deck = walking_deck(p, o, &raw mut faces, i);
                deck_patches(w, &raw mut d);
            }
            i += 1;
        }
    }
    free_faces(&raw mut faces);
}

unsafe fn boundary_blocks(w: *mut WalkWorld) {
    let p: *mut Json = (*w).p;
    let fences: *mut Json = get(p, c"fences".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"terrainWalls".as_ptr().cast_mut());
    if count(fences) == 0 && count(walls) == 0 {
        return;
    }
    let field: *mut TerrainField = terrain_field(p);
    let grade: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    {
        let mut i: i32 = 0;
        while i < count(fences) {
            {
                let o: *mut Json = at(fences, i);
                let mut f: FenceLayout = fence_layout(o);
                if f.limited {
                    (*w).limited = true;
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < f.n && (j + 1 < f.n || (f.closed as i32) != 0)) {
                        {
                            if (*f.post.offset(j as isize)).gate {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let a: V = (*f.post.offset(j as isize)).p;
                            let b: V = (*f.post.offset(((j + 1) % f.n) as isize)).p;
                            let x: f64 = landscape_height(field, a, grade);
                            let y: f64 = landscape_height(field, b, grade);
                            (*w).block(
                                a,
                                b,
                                4.0f64,
                                fmin(x, y) - 6.0f64,
                                fmax(x, y) + num(o, c"height".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
                free_fence(&raw mut f);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if is(o, c"kind".as_ptr().cast_mut(), c"curb".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
                let line: *mut Json = site_path(o, closed);
                {
                    let mut j: i32 = 0;
                    while (j < count(line) && (j + 1 < count(line) || (closed as i32) != 0)) {
                        {
                            let a: V = xy(at(line, j));
                            let b: V = xy(at(line, (j + 1) % count(line)));
                            let x: f64 = landscape_height(field, a, grade);
                            let y: f64 = landscape_height(field, b, grade);
                            (*w).block(
                                a,
                                b,
                                number(o, c"thickness".as_ptr().cast_mut(), 4.0f64),
                                fmin(x, y) - 12.0f64,
                                fmax(x, y) + num(o, c"height".as_ptr().cast_mut()) + 48.0f64,
                            );
                        }
                        j += 1;
                    }
                }
                drop(line);
            }
            i += 1;
        }
    }
    terrain_free(field);
}

#[no_mangle]
pub unsafe extern "C" fn walk_world(p: *mut Json, site: *mut WalkSite) -> *mut WalkWorld {
    let w = Box::into_raw(Box::new(WalkWorld {
        p,
        site,
        ..WalkWorld::default()
    }));
    let mut runs: RailList = RailList::default();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let mut slots: Vec<_> = (0..count(ops)).map(|i| at(ops, i)).collect();
    crt_sort(&mut slots, |&a, &b| {
        opening_order(PlanRef::from_raw(a), PlanRef::from_raw(b))
    });
    for i in 0..count(levels) {
        level_blocks(w, i, &slots, &raw mut runs);
    }
    std::mem::drop(slots);
    {
        let mut i: i32 = 0;
        while i < count(stairs) {
            {
                let o: *mut Json = at(stairs, i);
                stair_layout(p, o, Some(stair_patch), w as *mut c_void);
                stair_rails(p, o, &raw mut runs);
                rails(w, &raw mut runs);
            }
            i += 1;
        }
    }
    free(runs.runs as *mut c_void);
    let mut scene: Scene = Scene {
        lib: scene_library(),
        plan: p,
        ..Default::default()
    };
    chimney_list(&raw mut scene);
    {
        let mut i: i32 = 0;
        while i < scene.nstacks {
            {
                let mut c: Chimney = *scene.stacks.offset(i as isize);
                {
                    let mut j: i32 = 0;
                    while j < c.n {
                        (*w).block(
                            c.q[j as usize],
                            c.q[((j + 1) % c.n) as usize],
                            0.0f64,
                            c.base,
                            c.top,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(scene.stacks as *mut c_void);
    boundary_blocks(w);
    (*w).index_barriers();
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn free_walk_world(w: *mut WalkWorld) {
    if !w.is_null() {
        // SAFETY: walk_world transfers one Box to the caller for this release.
        std::mem::drop(Box::from_raw(w));
    }
}

#[no_mangle]
pub unsafe extern "C" fn walkable(p: *mut Json, level: *mut i8, pos: V) -> bool {
    let floor: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), level);
    if floor.is_null() {
        return false;
    }
    let w: *mut WalkWorld = walk_world(p, null_mut::<WalkSite>());
    let base: f64 = num(floor, c"elevation".as_ptr().cast_mut());
    let ok: bool = !blocked(
        &*w,
        pos,
        pos,
        base + 14.0f64,
        base + fmax(
            15.0f64,
            number(
                camera_defaults(p),
                c"eyeHeight".as_ptr().cast_mut(),
                60.0f64,
            ),
        ),
        10.0f64,
        false,
    );
    free_walk_world(w);
    return ok;
}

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
    let p: *mut Json = (*world).p;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let current: *mut Json = at(levels, *floor_index);
    if current.is_null() {
        return false;
    }
    let site: *mut WalkSite = (*world).site;
    let last: f64 = *height;
    if (bump as i32) != 0
        && (blocked(
            &*world,
            start,
            end,
            last + 14.0f64,
            last + fmax(15.0f64, eye),
            10.0f64,
            true,
        ) as i32)
            != 0
    {
        return false;
    }
    let mut candidate: f64 = (*world).surface_at(end, last, false);
    if fabs(candidate - last) > 14.0001f64 {
        candidate = -(1e+300f64 as f32) as f64;
    }
    let on_stair: bool = fabs((*world).surface_at(start, last, false) - last) < 0.1f64;
    if !(fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        let porch: f64 = (*world).surface_at(end, last, true);
        if (fpclassify(2, 1, -1i32, -2i32, 0, porch as f64) <= 0
            && fabs(porch - last) <= 14.0001f64)
        {
            (*height) = porch;
            return true;
        }
        if !on_stair
            && (!site.is_null()
                || count(get(p, c"slabs".as_ptr().cast_mut())) != 0
                || count(get(p, c"roomTags".as_ptr().cast_mut())) != 0
                || fabs(last - num(current, c"elevation".as_ptr().cast_mut())) > 0.01f64)
        {
            let z: f64 = walk_level_base(p, current, site, end);
            if (fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
                if fabs(z - last) > 14.0001f64 {
                    return false;
                }
                (*height) = z;
                return true;
            }
        }
    }
    let mut nearest: i32 = *floor_index;
    let target: f64 = (if (fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        candidate
    } else {
        last
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                if ((is(
                    level,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && num(level, c"height".as_ptr().cast_mut()) < 72.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(num(level, c"elevation".as_ptr().cast_mut()) - target)
                    < fabs(num(at(levels, nearest), c"elevation".as_ptr().cast_mut()) - target)
                {
                    nearest = i;
                }
            }
            i += 1;
        }
    }
    let mut ground: f64 = num(at(levels, nearest), c"elevation".as_ptr().cast_mut());
    if !(fpclassify(2, 1, -1i32, -2i32, 0, candidate as f64) <= 0) {
        let grade: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
        if (fabs(last - grade) < fabs(last - ground)
            && ((on_stair as i32) != 0 || fabs(last - grade) <= 14.0001f64))
        {
            ground = grade;
        }
        if (on_stair as i32) != 0 && fabs(ground - last) > 14.0001f64 {
            return false;
        }
        candidate = ground;
    }
    if nearest != (*floor_index) && fabs(candidate - ground) < 10.0f64 {
        if (bump as i32) != 0
            && (blocked(
                &*world,
                start,
                end,
                candidate + 14.0f64,
                candidate + fmax(15.0f64, eye),
                10.0f64,
                true,
            ) as i32)
                != 0
        {
            return false;
        }
        (*floor_index) = nearest;
    }
    (*height) = candidate;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn walk_step(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
) -> bool {
    let site: *mut WalkSite = walk_site(p);
    let ok: bool = walk_step_on(p, floor_index, start, end, height, site);
    walk_site_free(site);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn walk_step_on(
    p: *mut Json,
    floor_index: *mut i32,
    start: V,
    end: V,
    height: *mut f64,
    site: *mut WalkSite,
) -> bool {
    let w: *mut WalkWorld = walk_world(p, site);
    let ok: bool = walking_step(
        w,
        floor_index,
        start,
        end,
        height,
        number(
            camera_defaults(p),
            c"eyeHeight".as_ptr().cast_mut(),
            60.0f64,
        ),
        true,
    );
    free_walk_world(w);
    return ok;
}

#[cfg(test)]
mod walking_tests {
    use super::*;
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
