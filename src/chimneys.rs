use crate::*;
fn body_depth(o: PlanRef<'_>) -> f64 {
    let d: f64 = o.num(c"depth");
    return d - clamp(
        o.field(c"props").number(c"hearthDepth", 18.0f64),
        0.0f64,
        fmax(0.0f64, d - 14.0f64),
    );
}

fn face_dir(o: PlanRef<'_>) -> V {
    return rotate(v(0.0f64, 1.0f64), o.num(c"rotation"));
}

fn wall_contact(w: PlanRef<'_>, o: PlanRef<'_>, through: bool) -> bool {
    if !o.is(c"catalogId", c"fx-fireplace-masonry")
        || !w.is(c"levelId", o.text(c"levelId"))
        || w.is(c"kind", c"divider")
        || length(w.direction()) < 0.1
    {
        return false;
    }
    let u = unit(w.direction());
    let side = cross(u, face_dir(o));
    let d = sub(o.xy(), w.point(c"a"));
    let t = dot(u, d);
    if t < 0. || t > length(w.direction()) || side.abs() < 0.995 {
        return false;
    }
    let a = cross(u, d) - side * o.num(c"depth") * 0.5;
    let b = a + side * body_depth(o);
    let half = w.num(c"thickness") * 0.5;
    if through {
        fmin(fmax(a, b), half) - fmax(fmin(a, b), -half) > 0.5
    } else {
        (a.abs() - half).abs() <= 1.5
    }
}

pub(crate) fn in_wall(plan: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    plan.field(c"walls")
        .children()
        .any(|wall| wall_contact(wall, item, true))
}

pub(crate) fn masonry_position(plan: PlanRef<'_>, item: PlanRef<'_>, inset: bool) -> Option<V> {
    if inset == in_wall(plan, item) {
        return None;
    }
    let wall = plan
        .field(c"walls")
        .children()
        .find(|&w| wall_contact(w, item, !inset))?;
    let u = unit(wall.direction());
    let forward = face_dir(item);
    let side = if cross(u, forward) > 0. { 1. } else { -1. };
    let back = sub(item.xy(), mul(forward, item.num(c"depth") * 0.5));
    let shift = side * cross(u, sub(back, wall.point(c"a")));
    let target = wall.num(c"thickness") * if inset { -0.5 } else { 0.5 };
    let q = add(item.xy(), mul(forward, target - shift));
    Some(v(round(q.x * 1000.) / 1000., round(q.y * 1000.) / 1000.))
}

/// # Safety
/// The drawing and fireplace are live for the lookup.
#[no_mangle]
pub unsafe extern "C" fn masonry_in_wall(p: *mut Json, o: *mut Json) -> bool {
    unsafe { in_wall(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
}

/// # Safety
/// The plan is readable and the fireplace is editable after the lookup.
#[no_mangle]
pub unsafe extern "C" fn masonry_wall(p: *mut Json, o: *mut Json, inset: bool) -> bool {
    let pos = unsafe { masonry_position(PlanRef::from_raw(p), PlanRef::from_raw(o), inset) };
    let Some(pos) = pos else { return false };
    // SAFETY: the wall search retained only the new coordinates.
    unsafe { PlanEdit::from_raw(o) }.set_xy(pos);
    true
}

impl Chimney {
    pub(crate) fn outline(&self) -> &[V] {
        self.q.get(..self.n as usize).unwrap_or_default()
    }
}

fn edges(points: &[V]) -> impl Iterator<Item = (V, V)> + '_ {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
}

fn roof_distance(ring: &[V], q: V) -> f64 {
    if contains(ring, q) {
        return 0.;
    }
    edges(ring)
        .map(|(a, b)| dist(q, closest(q, a, b)))
        .fold(f64::INFINITY, fmin)
}

fn approach(ring: &[V], a: V, b: V, radius: f64) -> Option<V> {
    let dir = unit(sub(b, a));
    let len = dist(a, b);
    let mut best = f64::INFINITY;
    for (x, y) in edges(ring) {
        let axis = unit(sub(y, x));
        let diff = sub(x, a);
        let across = cross(dir, diff);
        if across.abs() <= radius {
            let t = dot(dir, diff) - sqrt(fmax(0., radius * radius - across * across));
            if t >= 0. && t <= len {
                best = fmin(best, t);
            }
        }
        let den = cross(axis, dir);
        if den.abs() < 1e-9 {
            continue;
        }
        for side in [-1., 1.] {
            let s = (side * radius + cross(axis, diff)) / den;
            if s < 0. || s > len || s > best {
                continue;
            }
            let proj = dot(axis, sub(mul(dir, s), diff));
            if proj >= 0. && proj <= dist(x, y) {
                best = s;
            }
        }
    }
    best.is_finite().then(|| add(a, mul(dir, best)))
}

/// The peak near a chimney lies either on a roof edge or a radius
/// uphill from one of its corners.
fn high_roof(plan: PlanRef<'_>, ring: &[V]) -> f64 {
    let radius = 120.;
    let mut top = f64::NEG_INFINITY;
    for roof in plan.field(c"roofPlanes").children() {
        let poly = roof.field(c"outline");
        if poly.count() < 3 {
            continue;
        }
        let uphill = unit(mul(
            roof.point(c"up"),
            if roof.num(c"pitch") < 0. { -1. } else { 1. },
        ));
        let z = |q| roof_elevation(roof, q);
        for &corner in ring {
            for point in [add(corner, mul(uphill, radius)), corner] {
                if inside_ring(poly, point) {
                    top = fmax(top, z(point));
                }
            }
        }
        for j in 0..poly.count() {
            let mut a = poly.at(j).xy();
            let mut b = poly.at((j + 1) % poly.count()).xy();
            if z(b) > z(a) {
                std::mem::swap(&mut a, &mut b);
            }
            if z(a) <= top {
                continue;
            }
            if roof_distance(ring, a) <= radius {
                top = z(a);
            } else if let Some(point) = approach(ring, a, b, radius) {
                top = fmax(top, z(point));
            }
        }
    }
    top
}

pub(crate) fn chimney_shape(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    item: PlanRef<'_>,
) -> Option<Chimney> {
    let fx = catalog_definition(lib, item).field(c"fx");
    let props = item.field(c"props");
    let pipe = match fx.text(c"chimney").to_bytes() {
        b"pipe" => true,
        b"masonry" => false,
        _ => return None,
    };
    if props.is(if pipe { c"pipe" } else { c"chimney" }, c"none") {
        return None;
    }
    let levels = plan.field(c"levels");
    let level = levels.find_id(item.text(c"levelId"));
    if level.is_null() {
        return None;
    }
    let elev = level.num(c"elevation");
    let z = elev + item.num(c"elevation");
    let c = cabinet_shape(cabinet_spec(lib, item), item);
    let mut result = Chimney {
        owner: item.as_ptr().cast_mut(),
        base: z + c.height,
        roof: f64::NEG_INFINITY,
        ceiling: elev + level.num(c"height"),
        pipe,
        ..Default::default()
    };
    if pipe {
        result.center = cabinet_xy(c, 0., -c.depth * 0.5 + clamp(c.depth - 24., 0., 4.) + 6.);
        result.radius = 3.;
        result.n = result.q.len() as i32;
        for (i, point) in result.q.iter_mut().enumerate() {
            *point = add(
                result.center,
                rotate(
                    v(4.5, 0.),
                    std::f64::consts::TAU * i as f64 / result.n as f64,
                ),
            );
        }
        if !props.is(c"pipe", c"roof") {
            if result.ceiling <= result.base + 1. {
                return None;
            }
            result.short_pipe = true;
            result.top = result.ceiling;
            return Some(result);
        }
    } else {
        let corner = item.is(c"catalogId", c"fx-fireplace-corner");
        result.exterior = !corner && props.is(c"chimney", c"exterior");
        let w = clamp(
            props.number(c"chimneyWidth", if corner { 24. } else { 30. }),
            12.,
            if corner { c.width * 0.6 } else { c.width },
        );
        let d = clamp(
            props.number(c"chimneyDepth", if corner { 24. } else { 20. }),
            12.,
            if corner {
                c.depth * 0.6
            } else if result.exterior {
                48.
            } else {
                body_depth(item)
            },
        );
        if result.exterior {
            result.base = fmin(site_grade(plan), z);
        }
        let x = if corner { -c.width * 0.5 } else { -w * 0.5 };
        let y = -c.depth * 0.5 - if result.exterior { d } else { 0. };
        let corners =
            [(x, y), (x + w, y), (x + w, y + d), (x, y + d)].map(|(x, y)| cabinet_xy(c, x, y));
        result.n = corners.len() as i32;
        result.q[..corners.len()].copy_from_slice(&corners);
        result.center = mul(add(corners[0], corners[2]), 0.5);
    }
    let mut highest = f64::NEG_INFINITY;
    for wall in plan.field(c"walls").children() {
        let floor = levels.find_id(wall.text(c"levelId"));
        if !floor.is_null() && floor.num(c"elevation") >= elev - 1. {
            highest = fmax(highest, floor.num(c"elevation") + wall.num(c"height"));
        }
    }
    result.roof = high_roof(plan, result.outline());
    let top = if result.roof.is_finite() {
        result.roof + 24.
    } else if highest.is_finite() {
        highest + 36.
    } else {
        result.ceiling + 36.
    };
    result.top = fmax(result.base + 12., top);
    Some(result)
}

/// # Safety
/// The drawing and active catalog remain readable. The result buffer
/// holds one writable native chimney. Its owner is a borrowed identity.
#[no_mangle]
pub unsafe extern "C" fn chimney_info(p: *mut Json, o: *mut Json, out: *mut Chimney) -> bool {
    if out.is_null() {
        return false;
    }
    let shape = unsafe {
        chimney_shape(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    let Some(shape) = shape else { return false };
    // SAFETY: write the full native record without reading the destination.
    unsafe { out.write(shape) };
    true
}

pub(crate) fn drawing_chimneys(
    library: PlanRef<'_>,
    loaded: PlanRef<'_>,
    plan: PlanRef<'_>,
) -> Vec<Chimney> {
    plan.field(c"objects")
        .children()
        .filter(|&item| {
            !catalog_definition(library, item)
                .field(c"fx")
                .field(c"chimney")
                .is_null()
                && item_visible(plan, c"objects", item, c"fireplaces", true)
        })
        .filter_map(|item| chimney_shape(loaded, plan, item))
        .take(1024)
        .collect()
}

/// # Safety
/// The caller owns a scene with no pending stack allocation. Its plan and
/// library are live. The caller releases the returned stack array with free.
#[no_mangle]
pub unsafe extern "C" fn chimney_list(s: *mut Scene) {
    let Some(scene) = (unsafe { s.as_mut() }) else {
        return;
    };
    scene.stacks = null_mut();
    scene.nstacks = 0;
    if scene.framing {
        return;
    }
    let stacks = unsafe { scene_chimneys(scene) };
    if stacks.is_empty() {
        return;
    }
    // SAFETY: the native ABI owns a separate CRT array with exactly one
    // initialized slot per stack. Contents are scalar values and identities.
    let raw = unsafe { resize(null_mut(), size_of_val(stacks.as_slice())) }.cast::<Chimney>();
    if raw.is_null() {
        return;
    }
    unsafe { raw.copy_from_nonoverlapping(stacks.as_ptr(), stacks.len()) };
    scene.stacks = raw;
    scene.nstacks = stacks.len() as i32;
}

/// # Safety
/// The drawing and both catalog views must be live during this calculation.
pub(crate) unsafe fn scene_chimneys(scene: &Scene) -> Vec<Chimney> {
    if scene.framing {
        return Vec::new();
    }
    unsafe {
        drawing_chimneys(
            PlanRef::from_raw(scene.lib.data),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(scene.plan),
        )
    }
}

/// # Safety
/// A positive count in range names that many initialized records. Their
/// storage must stay live and unmodified for the borrow of the scene.
unsafe fn stacks(scene: &Scene) -> &[Chimney] {
    if scene.stacks.is_null() || !(1..=1024).contains(&scene.nstacks) {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(scene.stacks, scene.nstacks as usize) }
}

fn add_cut(list: &mut Option<json::Owned>, c: &Chimney) {
    let points = c.outline();
    if points.len() < 3 {
        return;
    }
    list.get_or_insert_with(json::Owned::empty_array)
        .edit()
        .append_owned(owned_ring(points.iter().copied()));
}

pub(crate) fn floor_cuts(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    stacks: &[Chimney],
) -> (Option<json::Owned>, Option<json::Owned>) {
    let base = level.num(c"elevation");
    let cap = base + level.num(c"height");
    let objects = plan.field(c"objects");
    let (mut floor, mut ceiling) = (None, None);
    for c in stacks {
        if c.base < base - 0.5
            && c.top > base + 0.5
            && !objects.resolve_child(c.owner).is(c"levelId", level.id())
        {
            add_cut(&mut floor, c);
        }
        if c.base <= cap + 0.5 && c.top > cap + 0.5 {
            add_cut(&mut ceiling, c);
        }
    }
    (floor, ceiling)
}

/// # Safety
/// The slot, if present, holds a null pointer or an editable array.
unsafe fn merge_cuts(slot: *mut *mut Json, rows: Option<json::Owned>) {
    let Some(rows) = rows else { return };
    let Some(slot) = (unsafe { slot.as_mut() }) else {
        return;
    };
    if slot.is_null() {
        *slot = rows.into_raw()
    } else {
        unsafe { PlanEdit::from_raw(*slot) }.append_rows(rows)
    }
}

/// # Safety
/// The scene, its drawing and its stack array are readable. Both output
/// slots are writable and point to null or to editable opening arrays.
#[no_mangle]
pub unsafe extern "C" fn stack_holes(
    s: *mut Scene,
    floor: *mut *mut Json,
    ceiling: *mut *mut Json,
) {
    let Some(scene) = (unsafe { s.as_ref() }) else {
        return;
    };
    let (low, high) = unsafe {
        floor_cuts(
            PlanRef::from_raw(scene.plan),
            PlanRef::from_raw(scene.level),
            stacks(scene),
        )
    };
    // SAFETY: the inputs are no longer borrowed. Merge in order even if
    // a caller has supplied the same destination twice.
    unsafe {
        merge_cuts(floor, low);
        merge_cuts(ceiling, high);
    }
}

fn roof_cuts(roof: PlanRef<'_>, existing: PlanRef<'_>, stacks: &[Chimney]) -> Option<json::Owned> {
    let mut result = existing.duplicate();
    for c in stacks.iter().filter(|c| !c.short_pipe) {
        let z = roof_elevation(roof, c.center);
        if z >= c.base - 0.5 && z < c.top + roof.num(c"thickness") {
            add_cut(&mut result, c);
        }
    }
    result
}

/// # Safety
/// The scene has a readable stack array. The roof and previous openings
/// stay readable. The caller owns the newly allocated copy.
#[no_mangle]
pub unsafe extern "C" fn stack_roof_cuts(
    s: *mut Scene,
    roof: *mut Json,
    cuts: *mut Json,
) -> *mut Json {
    let Some(scene) = (unsafe { s.as_ref() }) else {
        return null_mut();
    };
    unsafe {
        roof_cuts(
            PlanRef::from_raw(roof),
            PlanRef::from_raw(cuts),
            stacks(scene),
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

fn wall_void(list: &mut Option<json::Owned>, left: f64, right: f64, z: f64, top: f64, len: f64) {
    let a = fmax(0., left);
    let b = fmin(len, right);
    if b - a < 0.5 || top - z < 0.1 {
        return;
    }
    let mut row = json::Owned::empty_object();
    let mut cut = row.edit();
    cut.set_number(c"offset", (a + b) * 0.5);
    cut.set_number(c"width", b - a);
    cut.set_number(c"sill", z);
    cut.set_number(c"height", top - z);
    cut.set_flag(c"masonryCut", true);
    list.get_or_insert_with(json::Owned::empty_array)
        .edit()
        .append_owned(row);
}

fn masonry_openings(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    wall: PlanRef<'_>,
    stacks: &[Chimney],
) -> Option<json::Owned> {
    let mut list = None;
    let len = length(wall.direction());
    let base = level.num(c"elevation");
    let half = wall.num(c"thickness") * 0.5;
    let start = wall.point(c"a");
    let u = unit(wall.direction());
    for item in plan.field(c"objects").children() {
        if !wall_contact(wall, item, true)
            || !item_visible(plan, c"objects", item, c"fireplaces", true)
        {
            continue;
        }
        let x = dot(sub(item.xy(), start), u);
        let r = item.num(c"width") * 0.5;
        let z = item.num(c"elevation");
        wall_void(&mut list, x - r, x + r, z, z + item.num(c"height"), len);
    }
    for c in stacks.iter().filter(|c| !c.pipe) {
        let z = fmax(0., c.base - base);
        let top = fmin(wall.num(c"height"), c.top - base);
        if top - z < 1. {
            continue;
        }
        let mut bounds = Bounds::default();
        for &corner in c.outline() {
            let p = sub(corner, start);
            grow(&mut bounds, v(dot(u, p), cross(u, p)));
        }
        if bounds.valid && fmin(bounds.hi.y, half) - fmax(bounds.lo.y, -half) > 0.5 {
            wall_void(&mut list, bounds.lo.x, bounds.hi.x, z, top, len);
        }
    }
    list
}

/// # Safety
/// The drawing, level, wall and stack records are readable. The caller
/// owns the detached list of openings.
#[no_mangle]
pub unsafe extern "C" fn masonry_cuts(s: *mut Scene, wall: *mut Json) -> *mut Json {
    let Some(scene) = (unsafe { s.as_ref() }) else {
        return null_mut();
    };
    if scene.framing {
        return null_mut();
    }
    unsafe {
        masonry_openings(
            PlanRef::from_raw(scene.plan),
            PlanRef::from_raw(scene.level),
            PlanRef::from_raw(wall),
            stacks(scene),
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

unsafe fn part(s: *mut Scene, o: *mut Json, slot: *mut i8, color0: u32) -> u32 {
    return surface_finish(
        s,
        o,
        slot,
        text(
            get(definition((*s).lib, o), c"slots".as_ptr().cast_mut()),
            slot,
        ),
        color0,
    );
}

fn raise_point(p: V, z: f64) -> V3 {
    return V3 {
        x: p.x,
        y: z,
        z: p.y,
    };
}

unsafe fn pipe_segment(s: *mut Scene, p: V, low: f64, high: f64, radius: f64, color0: u32) {
    if high - low < 0.001f64 {
        return;
    }
    cylinder_model(
        s,
        raise_point(p, low),
        raise_point(p, high),
        radius,
        radius,
        24,
        color0,
    );
}

fn clipped_stack(
    plan: PlanRef<'_>,
    level: PlanRef<'_>,
    only_level: bool,
    c: Chimney,
) -> Option<(Chimney, f64, f64)> {
    let item = plan.field(c"objects").resolve_child(c.owner);
    if item.is_null() || (!c.pipe && c.outline().len() != 4) {
        return None;
    }
    let same = item.is(c"levelId", level.id());
    let (mut bottom, mut top) = (c.base, c.top);
    if only_level {
        let z = level.num(c"elevation");
        if !same {
            bottom = fmax(bottom, z)
        }
        for floor in plan.field(c"levels").children() {
            let next = floor.num(c"elevation");
            if next > z + 0.5 {
                top = fmin(top, next);
            }
        }
    } else if !same {
        return None;
    }
    (top > bottom + 0.01).then_some((c, bottom, top))
}

/// # Safety
/// The drawing, level, stack list and triangle sink are live for this call.
/// Callbacks may inspect the scene but cannot destroy the drawing.
#[no_mangle]
pub unsafe extern "C" fn chimney_model(s: *mut Scene) {
    let parts = {
        let Some(scene) = (unsafe { s.as_ref() }) else {
            return;
        };
        let (plan, level, items) = unsafe {
            (
                PlanRef::from_raw(scene.plan),
                PlanRef::from_raw(scene.level),
                stacks(scene),
            )
        };
        items
            .iter()
            .filter_map(|&c| clipped_stack(plan, level, !scene.only_level.is_null(), c))
            .collect::<Vec<_>>()
    };
    // Copy the stack records before the native triangle sink can reenter.
    for (mut c, bottom, top) in parts {
        let o = c.owner;
        if c.pipe {
            let pipe: u32 = part(s, o, c"pipe".as_ptr().cast_mut(), 2237994u32);
            let outer: u32 = part(s, o, c"chimney".as_ptr().cast_mut(), 11711929u32);
            pipe_segment(s, c.center, bottom, fmin(top, c.ceiling), c.radius, pipe);
            pipe_segment(
                s,
                c.center,
                fmax(bottom, c.ceiling - 1.0f64),
                fmin(top, c.ceiling + 1.0f64),
                c.radius + 2.0f64,
                pipe,
            );
            pipe_segment(
                s,
                c.center,
                fmax(bottom, c.ceiling),
                top,
                c.radius + 1.0f64,
                outer,
            );
            if !c.short_pipe && top == c.top {
                pipe_segment(s, c.center, top - 2.0f64, top, c.radius + 2.0f64, outer);
                cylinder_model(
                    s,
                    raise_point(c.center, top),
                    raise_point(c.center, top + 2.0f64),
                    c.radius + 3.0f64,
                    0.5f64,
                    24,
                    outer,
                );
            }
        } else {
            let stone: u32 = part(s, o, c"masonry".as_ptr().cast_mut(), 10249552u32);
            model_block(s, c.q.as_mut_ptr(), bottom, top, stone);
            if top == c.top {
                let mut q: [V; 4] = [V::default(); 4];
                if offset_outline(c.outline(), -1.5, &mut q) {
                    model_block(
                        s,
                        q.as_mut_ptr(),
                        top - 3.0f64,
                        top,
                        part(s, o, c"crown".as_ptr().cast_mut(), 12434095u32),
                    );
                }
                let radius: f64 = fmin(
                    5.0f64,
                    0.36f64 * fmin(dist(c.q[0], c.q[1]), dist(c.q[1], c.q[2])),
                );
                pipe_segment(
                    s,
                    c.center,
                    top,
                    top + 5.0f64,
                    radius,
                    part(s, o, c"flue".as_ptr().cast_mut(), 11825484u32),
                );
                pipe_segment(
                    s,
                    c.center,
                    top + 5.0f64,
                    top + 5.05f64,
                    radius * 0.8f64,
                    3091238u32,
                );
            }
        }
    }
}

unsafe fn brick(
    s: *mut Scene,
    c: Cabinet,
    left: f64,
    right: f64,
    back: f64,
    front: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if left >= right || back >= front || hi <= lo {
        return;
    }
    let mut q: [V; 4] = [
        cabinet_xy(c, left, back),
        cabinet_xy(c, right, back),
        cabinet_xy(c, right, front),
        cabinet_xy(c, left, front),
    ];
    model_block(s, &raw mut q as *mut V, lo, hi, rgb);
}

unsafe fn firebox(
    s: *mut Scene,
    c: Cabinet,
    half: f64,
    face: f64,
    sill: f64,
    head: f64,
    recess: f64,
) {
    let o: *mut Json = c.owner;
    let firebrick: u32 = part(s, o, c"firebox".as_ptr().cast_mut(), 5586999u32);
    let metal: u32 = part(s, o, c"grate".as_ptr().cast_mut(), 3420462u32);
    let wood: u32 = part(s, o, c"logs".as_ptr().cast_mut(), 7951675u32);
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face - recess,
        sill,
        head,
        firebrick,
    );
    brick(
        s,
        c,
        -half,
        half,
        face - recess,
        face,
        sill,
        sill + 0.5f64,
        metal,
    );
    brick(
        s,
        c,
        -half,
        (-half) + 0.5f64,
        face - recess,
        face,
        sill,
        head,
        firebrick,
    );
    brick(
        s,
        c,
        half - 0.5f64,
        half,
        face - recess,
        face,
        sill,
        head,
        firebrick,
    );
    {
        let mut i: i32 = 0;
        while i < 7 {
            {
                let x: f64 = ((i - 3) as f64) * half * 0.24f64;
                brick(
                    s,
                    c,
                    x - 0.22f64,
                    x + 0.22f64,
                    face - recess * 0.84f64,
                    face - 1.0f64,
                    sill + 1.0f64,
                    sill + 2.0f64,
                    metal,
                );
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < 3 {
            {
                let a: V = cabinet_xy(
                    c,
                    (-half) * 0.84f64,
                    face - recess * (0.26f64 + (j as f64) * 0.21f64),
                );
                let b: V = cabinet_xy(
                    c,
                    half * 0.84f64,
                    face - recess * (0.32f64 + (j as f64) * 0.18f64),
                );
                cylinder_model(
                    s,
                    raise_point(a, sill + 3.0f64 + (j as f64) * 0.4f64),
                    raise_point(b, sill + 3.0f64 + (if j == 1 { 1.6f64 } else { 0.0f64 })),
                    1.4f64,
                    1.55f64,
                    12,
                    wood,
                );
            }
            j += 1;
        }
    }
    if option(c.props, c"fire".as_ptr().cast_mut(), true) {
        let flame: u32 = part(s, o, c"flame".as_ptr().cast_mut(), 16751900u32);
        let core: u32 = part(s, o, c"flameCore".as_ptr().cast_mut(), 16767867u32);
        brick(
            s,
            c,
            (-half) * 0.83f64,
            half * 0.83f64,
            face - recess * 0.78f64,
            face - 1.5f64,
            sill + 1.0f64,
            sill + 1.25f64,
            part(s, o, c"embers".as_ptr().cast_mut(), 13451021u32),
        );
        {
            let mut i: i32 = 0;
            while i < 9 {
                {
                    let x: f64 = ((i - 4) as f64) * half * 0.17f64;
                    let y: f64 = face - recess * (0.45f64 + 0.11f64 * sin((i as f64) * 7.0f64));
                    let h: f64 = (head - sill - 3.0f64)
                        * ((0.53f64 + 0.14f64 * cos((i as f64) * 2.3f64))
                            - 0.05f64 * fabs((i as f64) - 4.0f64));
                    {
                        let mut j: i32 = 0;
                        while j < 3 {
                            {
                                let angle: f64 = (if j == 2 {
                                    0.0f64
                                } else {
                                    ((((if j == 1 { 1 } else { (-1i32) }) as f64)
                                        * 3.141592653589793f64)
                                        / 5.0f64)
                                }) + 0.12f64 * cos((i as f64) * 3.7f64);
                                let width: f64 = fmin(half * 0.32f64, recess * 0.46f64)
                                    * (if j == 2 { 0.6f64 } else { 1.0f64 });
                                let axis: V =
                                    mul(add(mul(c.u, cos(angle)), mul(c.d, sin(angle))), width);
                                let center: V =
                                    cabinet_xy(c, x, y + (if j == 2 { 0.4f64 } else { 0.0f64 }));
                                let a: V = sub(center, axis);
                                let b: V = add(center, axis);
                                let low: f64 =
                                    sill + 3.0f64 + (if j == 2 { 0.2f64 } else { 0.0f64 });
                                let high: f64 = low + h * (if j == 2 { 0.6f64 } else { 1.0f64 });
                                model_quad(
                                    s,
                                    raise_point(a, low),
                                    raise_point(b, low),
                                    raise_point(b, high),
                                    raise_point(a, high),
                                    if j == 2 { core } else { flame },
                                );
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hearth_mesh(s: *mut Scene, o: *mut Json, base: f64) -> bool {
    let masonry: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-masonry".as_ptr().cast_mut(),
    );
    let prefab: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-zero-clearance".as_ptr().cast_mut(),
    );
    if !masonry && !prefab {
        return false;
    }
    let c: Cabinet = cabinet((*s).plan, o);
    let p: *mut Json = c.props;
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let top: f64 = base + c.height;
    if w < 8.0f64 || d < 5.0f64 || c.height < 20.0f64 {
        return false;
    }
    let face: f64 = if (masonry as i32) != 0 {
        (body_depth(PlanRef::from_raw(o)) - d)
    } else {
        (d - fmin(12.0f64, d * 0.6f64))
    };
    let sill: f64 = base
        + clamp(
            number(
                p,
                c"hearthHeight".as_ptr().cast_mut(),
                (if (prefab as i32) != 0 { 14 } else { 1 }) as f64,
            ),
            0.0f64,
            c.height - 18.0f64,
        );
    let half: f64 = clamp(
        number(p, c"fireboxWidth".as_ptr().cast_mut(), 36.0f64) * 0.5f64,
        5.0f64,
        w - 3.0f64,
    );
    let h: f64 = clamp(
        number(p, c"fireboxHeight".as_ptr().cast_mut(), 29.0f64),
        12.0f64,
        top - sill - 2.0f64,
    );
    let recess: f64 = clamp((d + face) - 4.0f64, 2.0f64, 20.0f64);
    let head: f64 = sill + h;
    let wall: u32 = part(
        s,
        o,
        if (masonry as i32) != 0 {
            c"masonry".as_ptr().cast_mut()
        } else {
            c"chase".as_ptr().cast_mut()
        },
        11042921u32,
    );
    brick(s, c, -w, w, -d, face - recess - 0.5f64, base, top, wall);
    brick(
        s,
        c,
        -w,
        -half,
        face - recess - 0.5f64,
        face,
        base,
        top,
        wall,
    );
    brick(s, c, half, w, face - recess - 0.5f64, face, base, top, wall);
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face,
        head,
        top,
        wall,
    );
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face,
        base,
        sill,
        wall,
    );
    if d > face {
        brick(
            s,
            c,
            -w,
            w,
            face,
            d,
            base,
            fmax(base + 1.0f64, sill),
            part(s, o, c"hearth".as_ptr().cast_mut(), 8221029u32),
        );
    }
    firebox(s, c, half, face, sill, head, recess);
    if (prefab as i32) != 0 || (flag(p, c"surround".as_ptr().cast_mut()) as i32) != 0 {
        let trim: u32 = part(s, o, c"surround".as_ptr().cast_mut(), 13552578u32);
        let extent: f64 = fmin(w, half + 7.0f64);
        brick(s, c, -extent, -half, face, face + 1.0f64, sill, head, trim);
        brick(s, c, half, extent, face, face + 1.0f64, sill, head, trim);
        brick(
            s,
            c,
            -extent,
            extent,
            face,
            face + 1.0f64,
            head,
            fmin(top, head + 7.0f64),
            trim,
        );
    }
    if option(p, c"mantel".as_ptr().cast_mut(), true) {
        let z: f64 = clamp(
            base + number(p, c"mantelHeight".as_ptr().cast_mut(), 54.0f64),
            head + 1.0f64,
            top,
        );
        let mantel: u32 = part(s, o, c"mantel".as_ptr().cast_mut(), 6836277u32);
        brick(s, c, -w, w, face, face + 7.0f64, z - 2.0f64, z, mantel);
        brick(
            s,
            c,
            (-w) + 0.75f64,
            w - 0.75f64,
            face,
            face + 4.0f64,
            z - 4.0f64,
            z - 2.0f64,
            mantel,
        );
    }
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_outlines_reject_missing_owners_and_invalid_counts() {
        let plan=json::Owned::from_bytes(br#"{"objects":[{"levelId":"a"}],"levels":[{"id":"a","elevation":0},{"id":"b","elevation":99}]}"#).unwrap();
        let p = plan.view();
        let level = p.field(c"levels").at(0);
        let mut stack = Chimney {
            top: 200.,
            n: 4,
            ..Default::default()
        };
        assert!(clipped_stack(p, level, false, stack).is_none());
        stack.owner = p.field(c"objects").at(0).as_ptr().cast_mut();
        assert_eq!(clipped_stack(p, level, true, stack).unwrap().2, 99.);
        assert_eq!(clipped_stack(p, level, false, stack).unwrap().2, 200.);
        for n in [i32::MIN, -1, 0, 3, 17, i32::MAX] {
            stack.n = n;
            assert!(clipped_stack(p, level, false, stack).is_none());
            let mut cuts = None;
            add_cut(&mut cuts, &stack);
            assert_eq!(cuts.is_some(), n == 3);
        }
    }

    #[test]
    fn roof_openings_preserve_existing_cuts_and_skip_short_pipes() {
        let roof = json::Owned::from_bytes(br#"{"baseHeight":90,"thickness":6}"#).unwrap();
        let original = json::Owned::from_bytes(br#"[[{"x":20,"y":2}]]"#).unwrap();
        let saved = original.view().stamp(2);
        let stack = Chimney {
            n: 4,
            base: 10.,
            top: 120.,
            ..Default::default()
        };
        let cuts = roof_cuts(
            roof.view(),
            original.view(),
            &[
                Chimney {
                    short_pipe: true,
                    ..stack
                },
                stack,
                Chimney { base: 91., ..stack },
            ],
        )
        .unwrap();
        assert_eq!(original.view().stamp(2), saved);
        assert_eq!(cuts.view().count(), 2);
        assert_eq!(cuts.view().at(0).at(0).xy().x, 20.);
        assert_eq!(cuts.view().at(1).count(), 4);
    }

    #[test]
    fn approach_checks_the_side_as_well_as_the_corners() {
        let corners = [v(-10., -1.), v(10., -1.), v(10., 1.), v(-10., 1.)];
        let hit = approach(&corners, v(0., 50.), v(0., 0.), 5.).unwrap();
        assert_eq!((hit.x, hit.y), (0., 6.));
        assert!(approach(&corners, v(0., 50.), v(0., 6.5), 5.).is_none());
        assert!(approach(&[], v(0., 50.), v(0., 0.), 5.).is_none());
    }
}
