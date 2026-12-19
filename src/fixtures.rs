use crate::*;
use std::ffi::{CStr, CString};

fn thousandth(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

fn at_precision(q: V) -> V {
    return v(thousandth(q.x), thousandth(q.y));
}

fn angle_diff(angle: f64) -> f64 {
    // SAFETY: scalar CRT remainder rounds the quotient to nearest even.
    unsafe { remainder(angle, std::f64::consts::TAU) }
}

pub(crate) fn counter_item(lib: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    catalog_item(lib, item).is(c"special", c"counter")
}

pub(crate) fn carries_fixture(lib: PlanRef<'_>, parent: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    !parent.same_node(item)
        && !parent.id().is_empty()
        && item.field(c"host").is(c"id", parent.id())
        && item.is(c"levelId", parent.text(c"levelId"))
        && counter_item(lib, item)
}

/// # Safety
/// The object and catalog are readable.
#[no_mangle]
pub unsafe extern "C" fn inserted_item(o: *mut Json) -> bool {
    unsafe {
        counter_item(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

/// # Safety
/// Both objects and the catalog are readable.
#[no_mangle]
pub unsafe extern "C" fn carries_object(parent: *mut Json, o: *mut Json) -> bool {
    unsafe {
        carries_fixture(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(parent),
            PlanRef::from_raw(o),
        )
    }
}

fn catalog_item<'a>(lib: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    lib.field(c"items").field(item.text(c"catalogId"))
}

fn surface_height<'a>(
    lookup: SurfaceLookup<'a>,
    parent: PlanRef<'a>,
    counter: bool,
) -> Option<f64> {
    let def = catalog_item(lookup.loaded, parent);
    if parent.is_null() || !def.text(c"special").is_empty() {
        return None;
    }
    let height = if !cabinet_spec(lookup.loaded, parent).is_null() {
        let c = cabinet_dimensions(lookup, parent);
        if counter && !c.top {
            return None;
        }
        c.z + c.height + c.thick
    } else {
        let surface = def.field(c"surface");
        if counter || surface.is_null() || def.is(c"mount", c"ceiling") {
            return None;
        }
        let mut h = parent.num(c"height");
        if surface.kind() == NUMBER {
            h = clamp(surface.scalar_number(), 0., h)
        }
        if surface.as_text() == c"table" && parent.field(c"props").option(c"chairs", true) {
            h *= 30. / 38.;
        }
        parent.num(c"elevation") + h
    };
    height.is_finite().then_some(height)
}

fn fixture_offset(spec: PlanRef<'_>) -> f64 {
    if spec.field(c"fx").is(c"counter", c"in") {
        -0.5
    } else {
        0.
    }
}

fn over_support<'a>(lookup: SurfaceLookup<'a>, parent: PlanRef<'a>, pos: V) -> bool {
    if !cabinet_spec(lookup.loaded, parent).is_null() {
        return contains(cabinet_boundary(lookup, parent, true).corners(), pos);
    }
    let local = rotate(sub(pos, parent.xy()), -parent.num(c"rotation"));
    fabs(local.x) <= parent.num(c"width") * 0.5 + 0.0001
        && fabs(local.y) <= parent.num(c"depth") * 0.5 + 0.0001
}

#[derive(Clone, Copy)]
struct Support<'a> {
    index: i32,
    item: PlanRef<'a>,
    height: f64,
}

#[derive(Clone, Copy)]
struct Mount<'a> {
    surfaces: SurfaceLookup<'a>,
    item: PlanRef<'a>,
    spec: PlanRef<'a>,
}

impl<'a> Mount<'a> {
    fn read(surfaces: SurfaceLookup<'a>, item: PlanRef<'a>) -> Self {
        Self {
            surfaces,
            item,
            spec: catalog_item(surfaces.loaded, item),
        }
    }

    fn row(library: PlanRef<'a>, plan: PlanRef<'a>, index: i32) -> Self {
        Self::read(
            SurfaceLookup {
                library,
                loaded: library,
                plan,
            },
            plan.field(c"objects").at(index),
        )
    }

    fn counter(self) -> bool {
        self.spec.is(c"special", c"counter")
    }

    fn height(self, parent: PlanRef<'a>) -> Option<f64> {
        surface_height(self.surfaces, parent, self.counter())
    }

    fn same_floor(self, parent: PlanRef<'a>) -> bool {
        !parent.same_node(self.item) && parent.is(c"levelId", self.item.text(c"levelId"))
    }

    fn support(self, pos: V) -> Option<Support<'a>> {
        let mut lower: Option<Support<'_>> = None;
        let mut upper: Option<Support<'_>> = None;
        let id = self.item.id();
        let objects = self.surfaces.plan.field(c"objects");
        for index in 0..objects.count() {
            let item = objects.at(index);
            if !self.same_floor(item) || (!id.is_empty() && item.field(c"host").is(c"id", id)) {
                continue;
            }
            let Some(height) = self.height(item) else {
                continue;
            };
            if !over_support(self.surfaces, item, pos) {
                continue;
            }
            let candidate = Support {
                index,
                item,
                height,
            };
            // A work surface takes precedence over overhead furniture.
            if self.counter() || item.num(c"elevation") < 12. {
                if lower.is_none_or(|s| height > s.height) {
                    lower = Some(candidate)
                }
            } else if upper.is_none_or(|s| height < s.height) {
                upper = Some(candidate)
            }
        }
        lower.or(upper)
    }

    fn builtin(self, parent: PlanRef<'a>) -> Option<Builtin> {
        let kind = cabinet_spec(self.surfaces.loaded, parent);
        if kind.is_null() {
            return None;
        }
        let family = self.spec.field(c"fx").text(c"family");
        let island = kind.is(c"type", c"island");
        let props = parent.field(c"props");
        if family.to_bytes().windows(4).any(|w| w == b"sink") {
            Some(if kind.is(c"type", c"sink") {
                Builtin::Clear(c"sink")
            } else if kind.is(c"family", c"vanity") {
                Builtin::Clear(c"vanitySink")
            } else if island && props.is(c"fixture", c"sink") {
                Builtin::Clear(c"fixture")
            } else {
                Builtin::EnsureProps
            })
        } else if family == c"cooktop" && island && props.is(c"fixture", c"cooktop") {
            Some(Builtin::Clear(c"fixture"))
        } else {
            None
        }
    }

    fn land(self, pos: V) -> Option<MountChange> {
        if self.spec.text(c"special").is_empty() {
            return None;
        }
        let target = self.support(pos).or_else(|| self.support(self.item.xy()));
        let mut change = Placement::read(self.item);
        let mut builtin = None;
        if let Some(s) = target {
            if self.counter() {
                let c = cabinet_dimensions(self.surfaces, s.item);
                let angle = s.item.num(c"rotation");
                let pi = std::f64::consts::PI;
                let quarter =
                    round(angle_diff(self.item.num(c"rotation") - angle) * 2. / pi) * pi * 0.5;
                let dx = if cabinet_spec(self.surfaces.loaded, s.item).is(c"type", c"vanity-double")
                {
                    let side = if dot(sub(pos, c.center), c.u) < 0. {
                        -1.
                    } else {
                        1.
                    };
                    side * (c.width * 0.25 + 1.)
                } else {
                    0.
                };
                change.turn = Some(angle_diff(angle + quarter));
                change.xy = Some(at_precision(cabinet_xy(c, dx, (c.seat + c.overhang) * 0.5)));
                // Preview objects have no ID and must leave the cabinet intact.
                if !self.item.id().is_empty() {
                    builtin = self.builtin(s.item).map(|b| (s.index, b))
                }
            } else if !over_support(self.surfaces, s.item, self.item.xy()) {
                change.xy = Some(at_precision(pos));
            }
        }
        let mut result = change.attach(self.spec, target.map(|s| (s.item, s.height)), f64::NAN);
        result.builtin = builtin;
        Some(result)
    }

    fn follow(self, parent: PlanRef<'a>) -> Option<Follow> {
        let host = self.item.field(c"host");
        if host.id().is_empty()
            || !parent.is(c"id", host.id())
            || !parent.is(c"levelId", self.item.text(c"levelId"))
        {
            return None;
        }
        let top = self.height(parent)?;
        let z = self.item.num(c"elevation");
        let dz = if fabs(z - host.num(c"z")) > 0.0001 {
            z - top
        } else {
            host.num(c"dz")
        };
        let r = parent.num(c"rotation");
        let local = v(host.num(c"lx"), host.num(c"ly"));
        Some(Follow {
            xy: at_precision(add(parent.xy(), rotate(local, r))),
            rotation: angle_diff(r + host.num(c"lr")),
            z: thousandth(top + dz),
            dz: thousandth(dz),
        })
    }
}

enum Builtin {
    EnsureProps,
    Clear(&'static CStr),
}

impl Builtin {
    fn apply(self, mut parent: PlanEdit<'_>) {
        let mut props = parent.ensure_object(c"props");
        if let Self::Clear(name) = self {
            props.set_text(name, c"none")
        }
    }
}

// Only the reads borrow the plan. Each result owns its host record and
// identifies the cabinet by row, so editing it cannot alias the new object.
struct Placement<'a> {
    item: PlanRef<'a>,
    xy: Option<V>,
    turn: Option<f64>,
    z: Option<f64>,
}

impl<'a> Placement<'a> {
    fn read(item: PlanRef<'a>) -> Self {
        Self {
            item,
            xy: None,
            turn: None,
            z: None,
        }
    }

    fn attach(
        mut self,
        spec: PlanRef<'_>,
        target: Option<(PlanRef<'_>, f64)>,
        delta: f64,
    ) -> MountChange {
        if let Some((parent, top)) = target {
            let dz = if delta.is_finite() {
                delta
            } else {
                fixture_offset(spec)
            };
            self.z = Some(thousandth(top + dz));
            self.remember(parent, dz)
        } else {
            self.detached()
        }
    }

    fn detached(self) -> MountChange {
        let z = self.z.unwrap_or_else(|| self.item.num(c"elevation"));
        self.remember(PlanRef::empty(), z)
    }

    fn remember(self, parent: PlanRef<'_>, dz: f64) -> MountChange {
        let xy = self.xy.unwrap_or_else(|| self.item.xy());
        let r = self.turn.unwrap_or_else(|| self.item.num(c"rotation"));
        let z = self.z.unwrap_or_else(|| self.item.num(c"elevation"));
        let (local, lr) = if parent.is_null() {
            (V::default(), 0.)
        } else {
            let a = parent.num(c"rotation");
            (
                at_precision(rotate(sub(xy, parent.xy()), -a)),
                angle_diff(r - a),
            )
        };
        let mut host = json::Owned::empty_object();
        let mut h = host.edit();
        h.set_text(c"id", parent.id());
        h.set_number(c"lx", local.x);
        h.set_number(c"ly", local.y);
        h.set_number(c"lr", lr);
        h.set_number(c"dz", thousandth(dz));
        h.set_xy(xy);
        h.set_number(c"r", r);
        h.set_number(c"z", z);
        MountChange {
            turn: self.turn,
            xy: self.xy,
            z: self.z,
            host,
            builtin: None,
        }
    }
}

struct MountChange {
    turn: Option<f64>,
    xy: Option<V>,
    z: Option<f64>,
    host: json::Owned,
    builtin: Option<(i32, Builtin)>,
}

impl MountChange {
    fn update_parent(&mut self, mut plan: PlanEdit<'_>) {
        if let Some((i, action)) = self.builtin.take() {
            action.apply(plan.field(c"objects").at(i));
        }
    }

    fn apply(self, mut item: PlanEdit<'_>) {
        if let Some(r) = self.turn {
            item.set_number(c"rotation", r)
        }
        if let Some(pos) = self.xy {
            item.set_xy(pos)
        }
        if let Some(z) = self.z {
            item.set_number(c"elevation", z)
        }
        item.replace(c"host", self.host);
    }

    fn apply_row(mut self, mut plan: PlanEdit<'_>, index: i32) {
        self.update_parent(plan.reborrow());
        self.apply(plan.field(c"objects").at(index));
    }
}

struct Follow {
    xy: V,
    rotation: f64,
    z: f64,
    dz: f64,
}

impl Follow {
    fn apply(self, mut item: PlanEdit<'_>) {
        item.set_xy(self.xy);
        item.set_number(c"rotation", self.rotation);
        item.set_number(c"elevation", self.z);
        let mut h = item.field(c"host");
        h.set_xy(self.xy);
        h.set_number(c"r", self.rotation);
        h.set_number(c"z", self.z);
        h.set_number(c"dz", self.dz);
    }
}

fn sync_object(library: PlanRef<'_>, mut plan: PlanEdit<'_>, index: i32, migration: bool) {
    let mount = Mount::row(library, plan.view(), index);
    let item = mount.item;
    let host = item.field(c"host");
    if mount.spec.text(c"special").is_empty() {
        if !host.is_null() {
            plan.field(c"objects").at(index).unset(c"host")
        }
        return;
    }
    let pos = item.xy();
    let z = item.num(c"elevation");
    let mut edit = Placement::read(item);
    if host.kind() != OBJECT || host.field(c"id").is_null() {
        if !migration {
            if let Some(change) = mount.land(pos) {
                change.apply_row(plan, index)
            }
            return;
        }
        // Older files have only world coordinates. Attach near the expected
        // surface without moving anything on first load.
        let target = mount
            .support(pos)
            .filter(|s| fabs(z - s.height - fixture_offset(mount.spec)) <= 1.);
        let change = if let Some(s) = target {
            edit.remember(s.item, z - s.height)
        } else {
            edit.detached()
        };
        change.apply(plan.field(c"objects").at(index));
        return;
    }

    let linked = !host.id().is_empty();
    let parent = linked
        .then(|| plan.view().field(c"objects").find_id(host.id()))
        .filter(|&p| mount.same_floor(p) && mount.height(p).is_some());
    let moved = dist(pos, host.xy()) > 0.0001
        || fabs(angle_diff(item.num(c"rotation") - host.num(c"r"))) > 0.0001;
    if moved || (linked && parent.is_none()) {
        let target = mount.support(pos);
        if target.is_none() && parent.is_some() && !mount.counter() {
            edit.z = Some(mount.spec.number(c"elevation", z));
        }
        let dz = if parent.is_some() {
            host.num(c"dz")
        } else {
            f64::NAN
        };
        let mut change = edit.attach(mount.spec, target.map(|s| (s.item, s.height)), dz);
        if let Some(s) =
            target.filter(|s| mount.counter() && !parent.is_some_and(|p| p.same_node(s.item)))
        {
            change.builtin = mount.builtin(s.item).map(|a| (s.index, a));
        }
        change.apply_row(plan, index);
    } else if let Some(parent) = parent {
        if let Some(change) = mount.follow(parent) {
            change.apply(plan.field(c"objects").at(index))
        }
    } else if fabs(z - host.num(c"z")) > 0.0001 {
        edit.detached().apply(plan.field(c"objects").at(index));
    }
}

pub(crate) fn preview_on_support(
    surfaces: SurfaceLookup<'_>,
    parent: PlanRef<'_>,
    item: PlanRef<'_>,
) -> Option<json::Owned> {
    let change = Mount::read(surfaces, item).follow(parent)?;
    let mut copy = item.duplicate()?;
    change.apply(copy.edit());
    Some(copy)
}

/// # Safety
/// The plan and item must be live for the lookup. A non-null height must be
/// writable. The returned row belongs to the plan.
#[no_mangle]
pub unsafe extern "C" fn support_at(
    p: *mut Json,
    o: *mut Json,
    pos: V,
    height: *mut f64,
) -> *mut Json {
    let mount = unsafe { Mount::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    let target = mount.support(pos);
    if !height.is_null() {
        unsafe { height.write(target.map_or(f64::NAN, |s| s.height)) };
    }
    target.map_or(null_mut(), |s| s.item.as_ptr().cast_mut())
}

/// # Safety
/// The plan, parent and object must be live. The object is exclusively
/// editable after computing the new attachment and may be a detached draft.
#[no_mangle]
pub unsafe extern "C" fn attach_object(p: *mut Json, o: *mut Json, parent: *mut Json, delta: f64) {
    let mount = unsafe { Mount::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    let parent = unsafe { PlanRef::from_raw(parent) };
    let target = mount
        .height(parent)
        .filter(|_| !parent.same_node(mount.item))
        .map(|h| (parent, h));
    let change = Placement::read(mount.item).attach(mount.spec, target, delta);
    change.apply(unsafe { PlanEdit::from_raw(o) });
}

/// # Safety
/// The plan and object must be exclusively editable. The object is a row
/// of the plan or a detached preview, never a child of a cabinet property.
#[no_mangle]
pub unsafe extern "C" fn land_object(p: *mut Json, o: *mut Json, pos: V) {
    let mount = unsafe { Mount::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    if let Some(mut change) = mount.land(pos) {
        // SAFETY: no borrowed row survives the search. The two edits are
        // sequential even for an object belonging to the plan.
        change.update_parent(unsafe { PlanEdit::from_raw(p) });
        change.apply(unsafe { PlanEdit::from_raw(o) });
    }
}

/// # Safety
/// The trees are readable, and the object must be editable after lookup.
#[no_mangle]
pub unsafe extern "C" fn follow_support(p: *mut Json, o: *mut Json, parent: *mut Json) -> bool {
    let mount = unsafe { Mount::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    let Some(change) = mount.follow(unsafe { PlanRef::from_raw(parent) }) else {
        return false;
    };
    change.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

fn rugs_first(mut objects: PlanEdit<'_>, library: PlanRef<'_>) {
    let items = library.field(c"items");
    let covering = |row: PlanRef<'_>| {
        let id = row.text(c"catalogId");
        id.to_bytes().starts_with(b"furn-rug-") || items.field(id).is(c"category", c"Decor/Rugs")
    };
    let mut furniture = false;
    let unordered = objects.view().children().any(|o| {
        if covering(o) {
            return furniture;
        }
        furniture = true;
        false
    });
    if unordered {
        objects.stable_order_by(|o| !covering(o));
    }
}

fn order_hosts(mut objects: PlanEdit<'_>) {
    for i in (0..objects.view().count()).rev() {
        let rows = objects.view();
        let host = rows.at(i).field(c"host").id();
        if host.is_empty() {
            continue;
        }
        let position = (i + 1..rows.count()).find(|&j| rows.at(j).is(c"id", host));
        if let Some(j) = position {
            objects.move_slot(i, j);
        }
    }
}

fn fit_fixtures(mut plan: PlanEdit<'_>, library: PlanRef<'_>, migration: bool) {
    rugs_first(plan.field(c"objects"), library);
    let mut specials = false;
    let count = plan.view().field(c"objects").count();
    for i in 0..count {
        let item = plan.view().field(c"objects").at(i);
        let spec = catalog_item(library, item);
        specials |= !spec.field(c"special").is_null() || !item.field(c"host").is_null();
        let fx = spec.field(c"fx");
        if fx.is_null() {
            continue;
        }
        let initial = spec.field(c"defaultProps");
        let mut objects = plan.field(c"objects");
        let mut item = objects.at(i);
        if migration && !initial.is_null() {
            let mut props = item.ensure_object(c"props");
            for value in initial.children() {
                let Some(name) = value.key() else { continue };
                if !name.to_bytes().starts_with(b"_") && props.view().field(name).is_null() {
                    props.copy_value(name, value);
                }
            }
        }
        if !item.view().field(c"props").field(c"_wall").is_null() {
            item.field(c"props").unset(c"_wall");
            if !migration && spec.is(c"id", c"fx-fireplace-masonry") {
                let p = plan.view();
                if let Some(xy) = masonry_position(p, p.field(c"objects").at(i), true) {
                    plan.field(c"objects").at(i).set_xy(xy);
                }
            }
        }
        let item = plan.view().field(c"objects").at(i);
        if fx.flag(c"toCeiling") && item.field(c"props").option(c"toCeiling", true) {
            let level = plan.view().field(c"levels").find_id(item.text(c"levelId"));
            let h = thousandth(level.num(c"height") - item.num(c"elevation"));
            if h >= 6. {
                plan.field(c"objects").at(i).set_number(c"height", h)
            }
        }
    }
    if specials {
        for i in 0..count {
            sync_object(library, plan.reborrow(), i, migration)
        }
        order_hosts(plan.field(c"objects"));
    }
}

/// # Safety
/// The plan is exclusively editable and distinct from the scene catalog.
#[no_mangle]
pub unsafe extern "C" fn normalize_fixtures(p: *mut Json, migration: bool) {
    unsafe { attach_treatments(p, migration) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    fit_fixtures(unsafe { PlanEdit::from_raw(p) }, library, migration);
}

#[test]
fn floor_coverings_keep_their_order_and_children_follow_hosts() {
    let mut items = json::Owned::from_bytes(
        br#"[
        {"id":"trim","host":{"id":"case"}},{"id":"first","catalogId":"woven"},
        {"id":"case"},{"id":"second","catalogId":"furn-rug-white"},{"id":"other"}]"#,
    )
    .unwrap();
    let lib = json::Owned::from_bytes(br#"{"items":{"woven":{"category":"Decor/Rugs"}}}"#).unwrap();
    rugs_first(items.edit(), lib.view());
    order_hosts(items.edit());
    assert_eq!(
        items.view().children().map(|i| i.id()).collect::<Vec<_>>(),
        [c"first", c"second", c"case", c"trim", c"other"]
    );
}

pub(crate) fn fixture_hole(library: PlanRef<'_>, item: PlanRef<'_>) -> Option<json::Owned> {
    let fx = catalog_item(library, item).field(c"fx");
    if !fx.flag(c"cutout") || item.field(c"host").id().is_empty() {
        return None;
    }
    let mut w = item.num(c"width") * 0.5 - 1.;
    let mut d = item.num(c"depth") * 0.5 - 1.;
    let bath = fx.is(c"family", c"bath-sink");
    let under = item.is(c"catalogId", c"fx-sink-undermount-bath");
    let mut cz = 0.;
    if bath {
        w -= if under { 0.25 } else { 0. };
        d -= 2.;
        cz = item.num(c"depth") * 0.5
            - (d + if under { 0. } else { 0.75 })
            - if under { 1. } else { 0.25 };
    }
    if w < 0.5 || d < 0.5 {
        return None;
    }
    let cook = fx.is(c"family", c"cooktop");
    let count = if bath {
        40
    } else if cook {
        4
    } else {
        28
    };
    let mirrored = item.flag(c"mirrored");
    let center = item.xy();
    let rotation = item.num(c"rotation");
    let mut ring = owned_ring((0..count).map(|i| {
        let mut q = if bath {
            let a = std::f64::consts::TAU * f64::from(i) / f64::from(count);
            let x = cos(a);
            let y = sin(a);
            let power = if under { 3.2 } else { 2.2 };
            let t = pow(
                pow(fabs(x / w), power) + pow(fabs(y / d), power),
                -1. / power,
            );
            v(x * t, cz + y * t)
        } else {
            let j = if cook { i } else { i / 7 };
            let a = (f64::from(j - 1) + f64::from(i % 7) / 6.) * std::f64::consts::PI * 0.5;
            let r = if cook {
                0.
            } else {
                fmin(1., fmin(w, d) * 0.95)
            };
            let sx = if j < 2 { 1. } else { -1. };
            let sy = if j == 0 || j == 3 { -1. } else { 1. };
            v(sx * (w - r) + r * cos(a), sy * (d - r) + r * sin(a))
        };
        if mirrored {
            q.x = -q.x
        }
        add(center, rotate(q, rotation))
    }));
    normalize_ring(ring.edit());
    Some(ring)
}

/// # Safety
/// The object and catalog are live. The caller owns the returned outline.
#[no_mangle]
pub unsafe extern "C" fn counter_cutout(o: *mut Json) -> *mut Json {
    unsafe {
        fixture_hole(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .map_or(null_mut(), json::Owned::into_raw)
}

fn replace_fixture(lib: PlanRef<'_>, mut item: PlanEdit<'_>, replacement: PlanRef<'_>) -> bool {
    let old = catalog_item(lib, item.view());
    let fx = replacement.field(c"fx");
    if item.view().is_null()
        || fx.is_null()
        || !old.field(c"fx").is(c"family", fx.text(c"family"))
        || item.view().is(c"catalogId", replacement.id())
    {
        return false;
    }
    let back = rotate(
        v(
            0.,
            (replacement.num(c"depth") - item.view().num(c"depth")) * 0.5,
        ),
        item.view().num(c"rotation"),
    );
    item.set_xy(at_precision(add(item.view().xy(), back)));
    if (item.view().num(c"elevation") - old.num(c"elevation")).abs() < 0.0001 {
        item.set_number(c"elevation", replacement.num(c"elevation"));
    }
    let mut values = json::Owned::empty_object();
    let props = item.view().field(c"props");
    for field in replacement.field(c"defaultProps").children() {
        let Some(key) = field.key().filter(|key| !key.to_bytes().starts_with(b"_")) else {
            continue;
        };
        let previous = props.field(key);
        values
            .edit()
            .copy_value(key, if previous.is_null() { field } else { previous });
    }
    if values.view().count() > 0 {
        item.replace(c"props", values);
    } else {
        item.unset(c"props");
    }
    item.set_text(c"catalogId", replacement.id());
    for key in [c"width", c"depth", c"height"] {
        item.set_number(key, replacement.num(key));
    }
    if !catalog_item(lib, item.view()).text(c"special").is_empty() {
        item.unset(c"host")
    }
    true
}

/// # Safety
/// The item is editable. The replacement is an independent, readable
/// catalog entry from a library live until the change completes.
#[no_mangle]
pub unsafe extern "C" fn fixture_replacement(p: *mut Json, o: *mut Json, item: *mut Json) -> bool {
    if p.is_null() || o.is_null() {
        return false;
    }
    unsafe {
        replace_fixture(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(o),
            PlanRef::from_raw(item),
        )
    }
}

pub(crate) fn fixture_table(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let profiles = RoomProfiles::new(lib, lib, plan);
    let tags = plan.field(c"roomTags");
    let objects = plan.field(c"objects");
    for floor in plan.field(c"levels").children() {
        if level.is_some_and(|id| !floor.is(c"id", id)) {
            continue;
        }
        let mut rooms = None;
        for item in objects.children().filter(|o| o.is(c"levelId", floor.id())) {
            let def = catalog_item(lib, item);
            let fx = def.field(c"fx");
            if fx.is_null() {
                continue;
            }
            let rooms = rooms.get_or_insert_with(|| DetectedFaces::new(plan, floor.id()));
            let room = rooms
                .room_at(item.xy())
                .and_then(|i| rooms.rooms().get(i))
                .map_or(c"", |r| profiles.room_name(tags.resolve_child(r.tag)));
            let [w, d, h] = [c"width", c"depth", c"height"].map(|k| {
                let value = plan_length_text(plan, item.num(k));
                CString::new(value.as_bytes()).unwrap_or_default()
            });
            let size = bounded_label(&[&w, c" × ", &d, c" × ", &h], 255);
            let name = def.text(c"name");
            let kind = fx.text(c"kind");
            let desc = fx.text(c"spec");
            let floor_name = floor.text(c"name");
            let title = bounded_label(&[name, c"   ", room, c"   ", floor_name], 511);
            let hint = bounded_label(&[kind, c"   ", &size, c"   ", desc], 767);
            let mut table = rows.edit();
            let mut row = table.append_object();
            row.set_text(c"label", &title);
            row.set_text(c"hint", &hint);
            row.set_text(c"id", item.id());
            row.set_text(c"name", name);
            row.set_text(c"kind", kind);
            row.set_text(c"level", floor_name);
            row.set_text(c"size", &size);
            row.set_text(c"room", room);
            row.set_text(c"spec", desc);
            row.set_number(
                c"order",
                match kind.to_bytes() {
                    b"Appliance" => 0.,
                    b"Plumbing" => 1.,
                    _ => 2.,
                },
            );
        }
    }
    rows.edit().sort_rows(|x, y| {
        (x.num(c"order") as i32)
            .cmp(&(y.num(c"order") as i32))
            .then_with(|| compare_names(x.text(c"name"), y.text(c"name")))
    });
    rows
}

/// # Safety
/// The plan and library are readable, and level is null or terminated.
/// The caller owns the returned schedule.
#[no_mangle]
pub unsafe extern "C" fn fixture_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    let floor = (!level.is_null()).then(|| unsafe { CStr::from_ptr(level) });
    unsafe {
        fixture_table(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            floor,
        )
    }
    .into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn fixture_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            FX_APPLIANCES => {
                panel_reveal(P_BROWSER, c"core/Interiors/Appliances".as_ptr().cast_mut());
                return true;
            }
            FX_PLUMBING => {
                panel_reveal(
                    P_BROWSER,
                    c"core/Interiors/Bath and Kitchen Fixtures"
                        .as_ptr()
                        .cast_mut(),
                );
                return true;
            }
            FX_FIREPLACES => {
                panel_reveal(
                    P_BROWSER,
                    c"core/Architectural/Fireplaces".as_ptr().cast_mut(),
                );
                return true;
            }
            FX_REPORT => {
                object_report(c"fixtures".as_ptr().cast_mut());
                return true;
            }
            FX_LAND => {
                let lib = unsafe { PlanRef::from_raw(scene_library().data) };
                let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
                let landing = drawing
                    .view()
                    .field(c"objects")
                    .child_index(app().sel.get())
                    .and_then(|index| {
                        let mount = Mount::row(lib, drawing.view(), index);
                        let pos = mount.item.xy();
                        mount.support(pos)?;
                        Some((index, mount.land(pos)?))
                    });
                if let Some((index, change)) = landing {
                    change.apply_row(drawing, index);
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "Select a countertop fixture or a tabletop item over a supporting surface."
                    ));
                }
                return true;
            }
            _ => {
                return false;
            }
        }
    }
}

/* Share the exact footprint, rotation, surface and fit rules between both views and the saved object. */

#[no_mangle]
pub unsafe extern "C" fn placement_preview(pos: V, fits: *mut bool) -> *mut Json {
    let item: *mut Json = app().item.get();
    let p: *mut Json = plan();
    (*fits) = true;
    if item.is_null() {
        return null_mut::<Json>();
    }
    if !cabinet_type(item).is_null() {
        return cabinet_preview(item, pos, fits);
    }
    let sits: bool =
        (get(item, c"special".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let fx: bool = (get(item, c"fx".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let free0: bool = keydown(17);
    let range: f64 = if app().view.get() == PLAN_VIEW {
        (14.0f64 / fmax(0.05f64, tool_zoom()))
    } else {
        8.0f64
    };
    let wall: *mut Json = (if (sits as i32) != 0 {
        null_mut::<Json>()
    } else {
        nearest_wall(
            pos,
            fmax(
                if (fx as i32) != 0 {
                    (num(item, c"depth".as_ptr().cast_mut()) * 0.5f64 + 5.0f64)
                } else {
                    8.0f64
                },
                range,
            ),
            null_mut::<Json>(),
        )
    });
    let mut angle: f64 = 0.0;
    let q: V = item_placement(item, pos, wall, &raw mut angle);
    let o: *mut Json = preview_item(p, floor_data(), item, q, angle);
    if sits {
        let mut preview = unsafe { PlanEdit::from_raw(o) };
        if free0 {
            Placement::read(preview.view()).detached().apply(preview);
        } else {
            let mount = Mount::read(unsafe { SurfaceLookup::active(p) }, preview.view());
            if let Some(change) = mount.land(pos) {
                change.apply(preview)
            }
        }
    } else if fx {
        if !free0 && (is_appliance(item) as i32) != 0 {
            (*fits) = cabinet_fit(
                p,
                o,
                pos,
                clamp(12.0f64 / fmax(tool_zoom(), 0.05f64), 2.0f64, 8.0f64),
                false,
            );
        } else if free0 {
            unset(
                get(o, c"props".as_ptr().cast_mut()),
                c"_wall".as_ptr().cast_mut(),
            );
        }
    }
    if !o.is_null()
        && !get(item, c"plant".as_ptr().cast_mut()).is_null()
        && !get(app().tool_options.get(), c"render".as_ptr().cast_mut()).is_null()
    {
        setstr(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"render".as_ptr().cast_mut(),
            text(app().tool_options.get(), c"render".as_ptr().cast_mut()),
        );
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn place_item(pos: V) -> *mut Json {
    let mut fits: bool = false;
    let draft: *mut Json = placement_preview(pos, &raw mut fits);
    let mut o: *mut Json = null_mut::<Json>();
    if (fits as i32) != 0 && !draft.is_null() {
        let p: *mut Json = plan();
        o = create(p, c"objects".as_ptr().cast_mut(), level_id());
        merge_fields(o, draft);
        let surfaces = unsafe { SurfaceLookup::active(p) };
        let mount = Mount::read(surfaces, unsafe { PlanRef::from_raw(o) });
        if mount.counter() {
            let objects = surfaces.plan.field(c"objects");
            let host = mount.item.field(c"host").id();
            if let Some(i) = (0..objects.count()).find(|&i| objects.at(i).is(c"id", host)) {
                if let Some(change) = mount.builtin(objects.at(i)) {
                    change.apply(unsafe { PlanEdit::from_raw(p) }.field(c"objects").at(i));
                }
            }
        }
    } else if !cabinet_type(app().item.get()).is_null() {
        notice(wide_ptr!("There is not enough room here for this cabinet. Hold Ctrl to place it without snapping."));
    } else {
        notice(wide_ptr!(
            "This appliance needs more space. Hold Ctrl to place it freely."
        ));
    }
    drop(draft);
    return o;
}

fn fixture_types(lib: PlanRef<'_>, fx: PlanRef<'_>) -> json::Owned {
    let family = fx.text(c"family");
    let mut rows = json::Owned::empty_array();
    if family.is_empty() {
        return rows;
    }
    for item in lib.field(c"items").children() {
        let spec = item.field(c"fx");
        if !spec.is(c"family", family) {
            continue;
        }
        let variant = spec.text(c"variant");
        let mut row = json::Owned::empty_object();
        row.edit().set_text(
            c"label",
            if variant.is_empty() {
                item.text(c"name")
            } else {
                variant
            },
        );
        row.edit().set_text(c"hint", spec.text(c"spec"));
        row.edit().set_text(c"id", item.id());
        rows.edit().append_owned(row);
    }
    rows
}

fn adjust_seating(mut item: PlanEdit<'_>, on: bool) {
    if item.ensure_object(c"props").view().option(c"chairs", true) == on {
        return;
    }
    let shift = if on { 28. } else { -28. };
    if !item.view().is(c"catalogId", c"furn-dining-table-4") {
        item.set_number(c"width", fmax(12., item.view().num(c"width") + shift));
    }
    item.set_number(c"depth", fmax(12., item.view().num(c"depth") + shift));
    item.set_number(
        c"height",
        item.view().num(c"height") * if on { 38. / 30. } else { 30. / 38. },
    );
    item.field(c"props").set_flag(c"chairs", on);
}

/// # Safety
/// The object is editable for the duration of the size change.
#[no_mangle]
pub unsafe extern "C" fn change_table_seating(o: *mut Json, on: bool) {
    adjust_seating(unsafe { PlanEdit::from_raw(o) }, on)
}

fn fixture_sizes(lib: PlanRef<'_>, mut item: PlanEdit<'_>, draft: PlanRef<'_>) {
    if !draft.field(c"catalogId").is_null() {
        replace_fixture(lib, item.reborrow(), catalog_item(lib, draft));
    }
    let changes = draft.field(c"props");
    if !changes.field(c"chairs").is_null() {
        adjust_seating(item.reborrow(), changes.flag(c"chairs"))
    }
    if !changes.field(c"seat").is_null() {
        item.set_number(
            c"height",
            if changes.is(c"seat", c"counter") {
                35.
            } else {
                41.
            },
        )
    }
    if !changes.field(c"hearthDepth").is_null() && draft.field(c"depth").is_null() {
        let diff = changes.num(c"hearthDepth") - item.view().field(c"props").num(c"hearthDepth");
        item.set_number(c"depth", item.view().num(c"depth") + diff);
        item.set_xy(add(
            item.view().xy(),
            rotate(v(0., diff * 0.5), item.view().num(c"rotation")),
        ));
    }
}

fn fixture_parent<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Option<(PlanRef<'a>, f64)> {
    let parent = lookup
        .plan
        .field(c"objects")
        .find_id(item.field(c"host").id());
    let counter = catalog_item(lookup.loaded, item).is(c"special", c"counter");
    Some((parent, surface_height(lookup, parent, counter)?))
}

fn apply_options(
    lib: PlanRef<'_>,
    mut plan: PlanEdit<'_>,
    index: i32,
    mut draft: json::Owned,
) -> bool {
    fixture_sizes(lib, plan.field(c"objects").at(index), draft.view());
    let place = draft.view().flag(c"placeOnSupport");
    draft.edit().unset(c"placeOnSupport");
    let view = plan.view();
    let row = view.field(c"objects").at(index);
    let offset = draft.view().field(c"_supportOffset");
    if !offset.is_null() {
        let lookup = SurfaceLookup {
            library: lib,
            loaded: lib,
            plan: view,
        };
        if let Some((_, top)) = fixture_parent(lookup, row) {
            let z =
                thousandth(top + fixture_offset(catalog_item(lib, row)) + offset.scalar_number());
            draft.edit().set_number(c"elevation", z);
        }
        draft.edit().unset(c"_supportOffset");
    }
    let position = if !draft.view().field(c"inWall").is_null() {
        let change = masonry_position(view, row, draft.view().flag(c"inWall"));
        draft.edit().unset(c"inWall");
        change
    } else {
        None
    };
    let mut item = plan.field(c"objects").into_at(index);
    if let Some(q) = position {
        item.set_xy(q)
    }
    item.merge_from(draft.view());
    place
}

fn fixture_options(fields: &mut InspectorFields, spec: PlanRef<'_>, light: bool) {
    let fx = spec.field(c"fx");
    let defaults = spec.field(c"defaultProps");
    let fixture = wide_str!("Fixture");
    let fire = wide_str!("Fireplace");
    let chimney = wide_str!("Chimney");
    let furniture = wide_str!("Furniture");
    let lighting = wide_str!("Lighting");
    let has = |key: &CStr| !defaults.field(key).is_null();
    if has(c"toCeiling") || fx.flag(c"toCeiling") {
        fields
            .add(
                fixture,
                c"props.toCeiling",
                wide_str!("Extend to ceiling"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"dispenser") {
        fields.add(
            fixture,
            c"props.dispenser",
            wide_str!("Ice and water dispenser"),
            CHECK_BOX,
        );
    }
    if has(c"lid") {
        fields
            .add(fixture, c"props.lid", wide_str!("Lid position"), CHOICE)
            .options(c"closed=Closed|open=Open");
    }
    if has(c"fittings") {
        fields
            .add(
                fixture,
                c"props.fittings",
                wide_str!("Spout and valve"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"shower") {
        fields.add(
            fixture,
            c"props.shower",
            wide_str!("Shower head"),
            CHECK_BOX,
        );
    }
    if has(c"door") {
        fields
            .add(fixture, c"props.door", wide_str!("Door hinge"), CHOICE)
            .initial(1.)
            .options(c"left=Left|right=Right");
    }
    if has(c"fire") {
        fields
            .add(fire, c"props.fire", wide_str!("Fire lit"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"fireboxWidth") {
        fields
            .add(
                fire,
                c"props.fireboxWidth",
                wide_str!("Firebox width"),
                POSITIVE,
            )
            .range(36., 6., 180.);
    }
    if has(c"fireboxHeight") {
        fields
            .add(
                fire,
                c"props.fireboxHeight",
                wide_str!("Firebox height"),
                POSITIVE,
            )
            .range(29., 6., 180.);
    }
    if has(c"mantel") {
        fields
            .add(fire, c"props.mantel", wide_str!("Mantel"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"mantelHeight") {
        fields
            .add(
                fire,
                c"props.mantelHeight",
                wide_str!("Mantel height"),
                POSITIVE,
            )
            .range(54., 6., 360.);
    }
    if has(c"hearthDepth") {
        fields
            .add(
                fire,
                c"props.hearthDepth",
                wide_str!("Hearth depth"),
                DISTANCE,
            )
            .range(18., 0., 120.);
    }
    if has(c"hearthHeight") {
        fields
            .add(
                fire,
                c"props.hearthHeight",
                wide_str!("Hearth height"),
                DISTANCE,
            )
            .range(1., 0., 96.);
    }
    if has(c"pad") {
        fields
            .add(fire, c"props.pad", wide_str!("Hearth pad"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"chimney") {
        let options = if spec.is(c"id", c"fx-fireplace-corner") {
            c"auto=Automatic|none=None"
        } else {
            c"auto=Automatic|exterior=Exterior|none=None"
        };
        fields
            .add(chimney, c"props.chimney", wide_str!("Chimney"), CHOICE)
            .options(options);
    }
    if has(c"chimneyWidth") {
        fields
            .add(chimney, c"props.chimneyWidth", wide_str!("Width"), POSITIVE)
            .range(30., 12., 240.);
    }
    if has(c"chimneyDepth") {
        fields
            .add(chimney, c"props.chimneyDepth", wide_str!("Depth"), POSITIVE)
            .range(20., 12., 240.);
    }
    if has(c"pipe") {
        fields
            .add(chimney, c"props.pipe", wide_str!("Stovepipe"), CHOICE)
            .options(c"ceiling=To ceiling|roof=Through roof|none=None");
    }
    if has(c"chairs") {
        fields
            .add(
                furniture,
                c"props.chairs",
                wide_str!("Include chairs"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"seats") {
        let max = if spec.is(c"id", c"furn-loveseat") {
            3.
        } else {
            4.
        };
        fields
            .add(
                furniture,
                c"props.seats",
                wide_str!("Seat cushions"),
                INTEGER,
            )
            .range(3., 1., max);
    }
    if has(c"seat") {
        fields
            .add(furniture, c"props.seat", wide_str!("Seat height"), CHOICE)
            .options(c"counter=Counter (24 in)|bar=Bar (30 in)");
    }
    if has(c"headboard") {
        fields
            .add(
                furniture,
                c"props.headboard",
                wide_str!("Headboard"),
                CHOICE,
            )
            .options(c"upholstered=Upholstered|panel=Panel|slat=Slats");
    }
    if has(c"shelves") {
        fields
            .add(furniture, c"props.shelves", wide_str!("Shelves"), INTEGER)
            .range(4., 0., 12.);
    }
    if has(c"books") {
        fields
            .add(
                furniture,
                c"props.books",
                wide_str!("Show books"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if has(c"cover") {
        fields.add(furniture, c"props.cover", wide_str!("Cover"), CHECK_BOX);
    }
    if has(c"lit") {
        fields
            .add(furniture, c"props.lit", wide_str!("Fire lit"), CHECK_BOX)
            .initial(1.);
    }
    if has(c"state") {
        fields
            .add(furniture, c"props.state", wide_str!("Curtains"), CHOICE)
            .options(c"open=Open|closed=Closed");
    }
    if !light && has(c"lumens") {
        fields
            .add(
                lighting,
                c"props.lumens",
                wide_str!("Brightness in lumens"),
                REAL_VALUE,
            )
            .range(800., 0., 200000.);
    }
    if !light && has(c"kelvin") {
        fields
            .add(
                lighting,
                c"props.kelvin",
                wide_str!("Color temperature (K)"),
                REAL_VALUE,
            )
            .range(2700., 1000., 15000.);
    }
    if has(c"surround") {
        if fx.is(c"kind", c"Fireplace") {
            fields.add(fire, c"props.surround", wide_str!("Surround"), CHECK_BOX);
        } else {
            fields
                .add(
                    fixture,
                    c"props.surround",
                    wide_str!("Surround walls"),
                    CHOICE,
                )
                .options(c"three=Three walls|back=Back only|none=None");
        }
    }
}

fn fixture_fields(lookup: SurfaceLookup<'_>, item: PlanRef<'_>, stock: bool) -> InspectorFields {
    let lib = lookup.loaded;
    let spec = catalog_item(lib, item);
    let fx = spec.field(c"fx");
    let mut fields = InspectorFields::default();
    let general = wide_str!("General");
    let position = wide_str!("Position");
    let types = fixture_types(lib, fx);
    if types.view().count() > 1 {
        fields
            .add(general, c"catalogId", wide_str!("Type"), CHOICE)
            .items(types);
    }
    fields.add(general, c"label", wide_str!("Label"), LABEL);
    let minimum = if stock { 0.01 } else { 0.1 };
    for (key, name) in [
        (c"width", wide_str!("Width").as_slice()),
        (c"depth", wide_str!("Depth")),
        (c"height", wide_str!("Height")),
    ] {
        fields
            .add(general, key, name, POSITIVE)
            .range(24., minimum, 6000.);
    }
    fields
        .add(
            general,
            c"elevation",
            wide_str!("Bottom above floor"),
            DISTANCE,
        )
        .range(0., -1200., 12000.);
    fields.add(
        general,
        c"rotation",
        wide_str!("Rotation in degrees"),
        DEGREES,
    );
    fields.add(general, c"mirrored", wide_str!("Mirror"), CHECK_BOX);
    fields.add(position, c"x", wide_str!("Center X"), DISTANCE);
    fields.add(position, c"y", wide_str!("Center Y"), DISTANCE);
    if stock && spec.is(c"layer", c"plants") {
        fields
            .add(
                position,
                c"props.followTerrain",
                wide_str!("Sits on terrain"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if !fx.text(c"spec").is_empty() {
        fields
            .add(position, c"_spec", wide_str!("Specification"), READ_FIELD)
            .options(fx.text(c"spec"));
    }
    let length = |z| CString::new(plan_length_text(lookup.plan, z).as_bytes()).unwrap_or_default();
    if !spec.text(c"special").is_empty() {
        let counter = spec.is(c"special", c"counter");
        if let Some((parent, top)) = fixture_parent(lookup, item) {
            let name = if !parent.text(c"label").is_empty() {
                parent.text(c"label")
            } else {
                catalog_item(lib, parent).text(c"name")
            };
            fields
                .add(
                    position,
                    c"_host",
                    if counter {
                        wide_str!("Inserted into")
                    } else {
                        wide_str!("Sits on")
                    },
                    READ_FIELD,
                )
                .options(name);
            let dz = thousandth(item.num(c"elevation") - top - fixture_offset(spec));
            fields
                .add(
                    position,
                    c"_supportOffset",
                    if counter {
                        wide_str!("Vertical offset")
                    } else {
                        wide_str!("Offset from surface")
                    },
                    DISTANCE,
                )
                .range(dz, -1200., 12000.);
        } else {
            fields.add(
                position,
                c"placeOnSupport",
                wide_str!("Place on supporting surface"),
                CHECK_BOX,
            );
        }
        if counter {
            let top = length(item.num(c"elevation") - fixture_offset(spec));
            fields
                .add(
                    position,
                    c"_counter",
                    wide_str!("Counter height"),
                    READ_FIELD,
                )
                .options(&top);
        }
    }
    if spec.is(c"id", c"fx-fireplace-masonry") {
        fields
            .add(position, c"inWall", wide_str!("Built into wall"), CHECK_BOX)
            .initial(f64::from(u8::from(in_wall(lookup.plan, item))));
    }
    fixture_options(&mut fields, spec, provides_light(lib, item));
    if let Some(stack) = chimney_shape(lib, lookup.plan, item) {
        fields
            .add(
                wide_str!("Chimney"),
                c"_top",
                wide_str!("Top elevation"),
                READ_FIELD,
            )
            .options(&length(stack.top));
    }
    fields
}

fn fixture_defaults(item: PlanRef<'_>, spec: PlanRef<'_>) -> Option<json::Owned> {
    let mut defaults = item.duplicate()?;
    let mut props = json::Owned::empty_object();
    props.edit().merge_from(spec.field(c"defaultProps"));
    props.edit().merge_from(item.field(c"props"));
    defaults.edit().replace(c"props", props);
    Some(defaults)
}

/// # Safety
/// The active drawing and library belong to this thread. The original
/// identity is looked up again after the modal inspector returns.
#[no_mangle]
pub unsafe extern "C" fn fixture_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let Some(target) = DrawingRow::capture(lookup.plan, c"objects", o) else {
        return false;
    };
    let item = lookup.plan.field(c"objects").resolve_child(o);
    let spec = catalog_item(lookup.loaded, item);
    let stock = !spec.field(c"collection").is_null();
    if spec.is_null()
        || (!stock && spec.field(c"fx").is_null() && !spec.id().to_bytes().starts_with(b"furn-"))
    {
        return false;
    }
    let Some(mut defaults) = fixture_defaults(item, spec) else {
        return false;
    };
    let mut fields = fixture_fields(lookup, item, stock);
    let page = LightPage::add(
        &mut fields,
        lookup.loaded,
        lookup.plan,
        item,
        app().lights_mode.get(),
    );
    let light = page.is_some();
    let mut title = [0u16; 256];
    write_wide(&mut title, spec.text(c"name"));
    let mut draft = json::Owned::empty_object();
    if unsafe {
        LightPage::show(
            page,
            null_mut(),
            &title,
            fields,
            &mut draft,
            Some(&mut defaults),
        )
    } {
        let mut current = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = target.locate(current.view()) else {
            return true;
        };
        if light {
            FixtureChange::consume(draft.edit()).apply(current.reborrow(), index);
        }
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        if apply_options(lib, current.reborrow(), index, draft) {
            let mount = Mount::row(lib, current.view(), index);
            if let Some(change) = mount.land(mount.item.xy()) {
                change.apply_row(current, index)
            }
        }
        unsafe { changed(true) };
    }
    true
}

unsafe fn shelf_box(
    s: *mut Scene,
    c: Cabinet,
    left: f64,
    right: f64,
    z0: f64,
    z1: f64,
    bottom: f64,
    top: f64,
    color0: u32,
) {
    let mut q: [V; 4] = [
        cabinet_xy(c, left, z0),
        cabinet_xy(c, right, z0),
        cabinet_xy(c, right, z1),
        cabinet_xy(c, left, z1),
    ];
    model_block(s, &raw mut q as *mut V, bottom, top, color0);
}

unsafe fn shelf_model(s: *mut Scene, o: *mut Json, base: f64) {
    let c: Cabinet = cabinet((*s).plan, o);
    let props: *mut Json = c.props;
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let thick: f64 = fmin(0.875f64, fmin(w, d) * 0.5f64);
    let row = unsafe { PlanRef::from_raw(o) };
    let defaults = catalog_item(unsafe { PlanRef::from_raw(scene_library().data) }, row)
        .field(c"defaultProps");
    let n = clamp(
        round(
            row.field(c"props")
                .number(c"shelves", defaults.num(c"shelves")),
        ),
        0.,
        12.,
    ) as i32;
    let color0: u32 = surface_finish(
        s,
        o,
        c"body".as_ptr().cast_mut(),
        null_mut::<i8>(),
        10384982u32,
    );
    shelf_box(
        s,
        c,
        -w,
        w,
        -d,
        (-d) + thick * 0.6f64,
        base,
        base + c.height,
        color0,
    );
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let l: f64 = if i != 0 { (w - thick) } else { (-w) };
                shelf_box(s, c, l, l + thick, -d, d, base, base + c.height, color0);
            }
            i += 1;
        }
    }
    let step: f64 = (c.height - thick) / ((n + 1) as f64);
    let mut slots: [*mut i8; 3] = [
        c"books".as_ptr().cast_mut(),
        c"books2".as_ptr().cast_mut(),
        c"books3".as_ptr().cast_mut(),
    ];
    let mut books: [u32; 3] = [0; 3];
    {
        let mut j: i32 = 0;
        while j < 3 {
            books[j as usize] =
                surface_finish(s, o, slots[j as usize], null_mut::<i8>(), 6443842u32);
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i <= n + 1 {
            {
                let z: f64 = base + step * (i as f64);
                shelf_box(s, c, (-w) + thick, w - thick, -d, d, z, z + thick, color0);
                if !option(props, c"books".as_ptr().cast_mut(), true)
                    || i > n
                    || step < thick + 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut x: f64 = (-w) + thick + 0.4f64;
                let mut j: i32 = 0;
                'cycle4: while x < w * 0.75f64 && j < 96 {
                    let width: f64 = 0.7f64 + (((i * 31 + j * 13) % 6) as f64) * 0.16f64;
                    let y: f64 = d - 1.0f64 - ((j % 4) as f64) * 0.2f64;
                    if x + width > w - thick || y <= (-d) + thick {
                        break 'cycle4;
                    }
                    shelf_box(
                        s,
                        c,
                        x,
                        x + width,
                        fmax((-d) + thick, y - 7.0f64),
                        y,
                        z + thick,
                        z + thick
                            + fmin(11.0f64, step - thick - 1.0f64)
                                * (0.77f64 + (((j * 17 + i * 3) % 9) as f64) * 0.025f64),
                        books[((i + j * 2) % 3) as usize],
                    );
                    x += width + 0.05f64;
                    j += 1;
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn item_mesh(s: *mut Scene, o: *mut Json, base: f64) -> bool {
    if (is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"furn-bookshelf".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"furn-bookcase".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        shelf_model(s, o, base);
        return true;
    }
    return hearth_mesh(s, o, base);
}

#[no_mangle]
pub unsafe extern "C" fn accepts_treatment(o: *mut Json) -> bool {
    let def: *mut Json = definition(scene_library(), o);
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) {
        return !is(
            def,
            c"family".as_ptr().cast_mut(),
            c"niche".as_ptr().cast_mut(),
        );
    }
    if !is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) {
        return false;
    }
    if is(
        def,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        return true;
    }
    if !is(
        def,
        c"family".as_ptr().cast_mut(),
        c"double".as_ptr().cast_mut(),
    ) && !is(
        def,
        c"family".as_ptr().cast_mut(),
        c"hinged".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let design: *mut i8 = if (*text(o, c"design".as_ptr().cast_mut()) as i32) != 0 {
        text(o, c"design".as_ptr().cast_mut())
    } else {
        text(def, c"design".as_ptr().cast_mut())
    };
    return !strstr(design, c"lite".as_ptr().cast_mut()).is_null()
        || !strstr(design, c"glass".as_ptr().cast_mut()).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn blind_default(o: *mut Json) -> f64 {
    blind_default_for(PlanRef::from_raw(o))
}

fn blind_default_for(o: PlanRef<'_>) -> f64 {
    match o.field(c"treatments").text(c"blinds").to_bytes() {
        b"roller" => 45.0,
        b"roman" => 55.0,
        b"cellular" => 60.0,
        _ => 100.0,
    }
}

unsafe fn under_treatment(p: *mut Json, o: *mut Json) -> *mut Json {
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut nearest: *mut Json = null_mut::<Json>();
    let mut best: f64 = f64::INFINITY;
    let back: V = add(
        xy(o),
        rotate(
            v(0.0f64, (-num(o, c"depth".as_ptr().cast_mut())) * 0.5f64),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let op: *mut Json = at(ops, i);
                if !accepts_treatment(op) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let w: *mut Json = host(p, op);
                if w.is_null()
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || length(vec(w)) < 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = unit(vec(w));
                let q: V = sub(back, pt(w, c"a".as_ptr().cast_mut()));
                if fabs(cross(q, u)) > num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 3.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let dx: f64 = fabs(dot(q, u) - num(op, c"offset".as_ptr().cast_mut()));
                if dx <= num(op, c"width".as_ptr().cast_mut()) * 0.5f64 + 6.0f64 && dx < best {
                    nearest = op;
                    best = dx;
                }
            }
            i += 1;
        }
    }
    return nearest;
}

unsafe fn attach_treatments(p: *mut Json, migration: bool) {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let opt: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if get(opt, c"_attach".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                unset(opt, c"_attach".as_ptr().cast_mut());
                if migration {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let op: *mut Json = under_treatment(p, o);
                if op.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut Json = ensure(op, c"treatments".as_ptr().cast_mut(), OBJECT);
                if is(
                    o,
                    c"catalogId".as_ptr().cast_mut(),
                    c"furn-curtains".as_ptr().cast_mut(),
                ) {
                    setstr(
                        t,
                        c"curtains".as_ptr().cast_mut(),
                        if (is(
                            opt,
                            c"state".as_ptr().cast_mut(),
                            c"closed".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"panels-closed".as_ptr().cast_mut()
                        } else {
                            c"panels".as_ptr().cast_mut()
                        },
                    );
                } else if !get(opt, c"curtains".as_ptr().cast_mut()).is_null() {
                    setstr(
                        t,
                        c"curtains".as_ptr().cast_mut(),
                        text(opt, c"curtains".as_ptr().cast_mut()),
                    );
                } else if !get(opt, c"blinds".as_ptr().cast_mut()).is_null() {
                    setstr(
                        t,
                        c"blinds".as_ptr().cast_mut(),
                        text(opt, c"blinds".as_ptr().cast_mut()),
                    );
                    unset(t, c"lowered".as_ptr().cast_mut());
                } else {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if p == plan() && (selected(o) as i32) != 0 {
                    toggle_selection(o);
                    if !selected(op) {
                        toggle_selection(op);
                    }
                }
                erase(p, o);
                i -= 1;
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WindowCover {
    pub scene: *mut Scene,
    pub center: V,
    pub u: V,
    pub n: V,
    pub floor: f64,
    pub sill: f64,
    pub top: f64,
    pub w: f64,
    pub trim: f64,
    pub curtain: u32,
    pub sheer: u32,
    pub rod: u32,
    pub blind: u32,
    pub shade: u32,
}
unsafe fn cover_point(c: *mut WindowCover, x: f64, y: f64) -> V {
    return add((*c).center, add(mul((*c).u, x), mul((*c).n, y)));
}

unsafe fn cover_xyz(c: *mut WindowCover, x: f64, y: f64, h: f64) -> V3 {
    let p: V = cover_point(c, x, y);
    return V3 {
        x: p.x,
        y: h,
        z: p.y,
    };
}

unsafe fn rail_cover(c: *mut WindowCover, x0: f64, x1: f64, y: f64, z: f64, radius: f64, rgb: u32) {
    cylinder_model(
        (*c).scene,
        cover_xyz(c, x0, y, z),
        cover_xyz(c, x1, y, z),
        radius,
        radius,
        12,
        rgb,
    );
}

unsafe fn slat(c: *mut WindowCover, x: f64, w: f64, y: f64, d: f64, z0: f64, z1: f64, rgb: u32) {
    let a: V = cover_point(c, x - w * 0.5f64, y);
    let b: V = cover_point(c, x + w * 0.5f64, y);
    bar_model((*c).scene, a, b, d, z0, z1, rgb);
}

unsafe fn pleats(
    c: *mut WindowCover,
    from: f64,
    to: f64,
    bottom: f64,
    top: f64,
    y: f64,
    wave: f64,
    period: f64,
    rgb: u32,
) {
    if from >= to || bottom >= top {
        return;
    }
    let n: i32 = clamp(ceil(((to - from) * 8.0f64) / period), 8.0f64, 1200.0f64) as i32;
    let mut prev0: V3 = cover_xyz(c, from, y, bottom);
    let mut prev1: V3 = cover_xyz(c, from, y, top);
    {
        let mut i: i32 = 1;
        while i <= n {
            {
                let x: f64 = from + ((to - from) * (i as f64)) / (n as f64);
                let z: f64 = y + wave * sin(((x - from) * 2.0f64 * 3.141592653589793f64) / period);
                let a: V3 = cover_xyz(c, x, z, bottom);
                let b: V3 = cover_xyz(c, x, z, top);
                model_quad((*c).scene, prev0, a, b, prev1, rgb);
                prev0 = a;
                prev1 = b;
            }
            i += 1;
        }
    }
}

unsafe fn drapes(c: *mut WindowCover, t: *mut Json) {
    let type_: *mut i8 = text(t, c"curtains".as_ptr().cast_mut());
    if (*type_) == 0 || strcmp(type_, c"none".as_ptr().cast_mut()) == 0 {
        return;
    }
    let mut half: f64 = (*c).w * 0.5f64 + (*c).trim;
    if strcmp(type_, c"cafe".as_ptr().cast_mut()) == 0 {
        let mid: f64 = ((*c).sill + (*c).top) * 0.5f64;
        rail_cover(c, -half, half, 1.6f64, mid, 0.3f64, (*c).rod);
        pleats(
            c,
            -half,
            -0.2f64,
            (*c).sill + 0.25f64,
            mid - 0.2f64,
            1.6f64,
            0.7f64,
            2.8f64,
            (*c).curtain,
        );
        pleats(
            c,
            0.2f64,
            half,
            (*c).sill + 0.25f64,
            mid - 0.2f64,
            1.6f64,
            0.7f64,
            2.8f64,
            (*c).curtain,
        );
        return;
    }
    half += 8.0f64;
    let top: f64 = (*c).top
        + (*c).trim
        + clamp(
            number(t, c"above".as_ptr().cast_mut(), 4.0f64),
            0.0f64,
            48.0f64,
        );
    let rod: f64 = top - 1.0f64;
    let bottom: f64 = fmin(
        (*c).floor
            + clamp(
                number(t, c"floor".as_ptr().cast_mut(), 0.5f64),
                0.0f64,
                120.0f64,
            ),
        rod - 6.0f64,
    );
    let closed: bool = strcmp(type_, c"panels-closed".as_ptr().cast_mut()) == 0;
    let width: f64 = if (closed as i32) != 0 {
        (half - 1.2f64)
    } else {
        clamp(half * 0.36f64, 8.0f64, half - 2.0f64)
    };
    let period: f64 = if (closed as i32) != 0 { 4.4f64 } else { 2.4f64 };
    rail_cover(c, -half, half, 4.5f64, rod, 0.55f64, (*c).rod);
    {
        let mut j: i32 = 0;
        while j < 2 {
            {
                let x: f64 = if j != 0 {
                    (half - 1.0f64 - width)
                } else {
                    ((-half) + 1.0f64)
                };
                pleats(
                    c,
                    x,
                    x + width,
                    bottom,
                    rod - 0.4f64,
                    4.5f64,
                    if (closed as i32) != 0 { 1.1f64 } else { 1.7f64 },
                    period,
                    (*c).curtain,
                );
                let end: f64 = if j != 0 { half } else { (-half) };
                rail_cover(
                    c,
                    end - 0.8f64,
                    end + 0.8f64,
                    4.5f64,
                    rod,
                    1.05f64,
                    (*c).rod,
                );
                let n: i32 = clamp(round(width / period), 1.0f64, 256.0f64) as i32;
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let loc: f64 = x + (width * ((k as f64) + 0.5f64)) / (n as f64);
                            rail_cover(
                                c,
                                loc - 0.12f64,
                                loc + 0.12f64,
                                4.5f64,
                                rod,
                                0.76f64,
                                (*c).rod,
                            );
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if strcmp(type_, c"sheers".as_ptr().cast_mut()) == 0 {
        rail_cover(
            c,
            (-half) + 0.5f64,
            half - 0.5f64,
            2.4f64,
            rod - 0.6f64,
            0.3f64,
            (*c).rod,
        );
        pleats(
            c,
            (-half) + 1.0f64,
            half - 1.0f64,
            bottom + 0.5f64,
            rod - 0.9f64,
            2.4f64,
            0.6f64,
            3.2f64,
            (*c).sheer,
        );
    }
    if strcmp(type_, c"valance".as_ptr().cast_mut()) == 0 {
        pleats(
            c,
            (-half) - 2.0f64,
            half + 2.0f64,
            rod - 13.0f64,
            top + 0.5f64,
            6.3f64,
            0.8f64,
            3.0f64,
            (*c).curtain,
        );
        slat(
            c,
            0.0f64,
            half * 2.0f64 + 4.4f64,
            3.7f64,
            7.4f64,
            top + 0.5f64,
            top + 1.25f64,
            (*c).curtain,
        );
    }
}

unsafe fn blinds(c: *mut WindowCover, o: *mut Json, t: *mut Json) {
    let style: *mut i8 = text(t, c"blinds".as_ptr().cast_mut());
    if (*style) == 0 || strcmp(style, c"none".as_ptr().cast_mut()) == 0 {
        return;
    }
    let outside: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let width: f64 = if (outside as i32) != 0 {
        ((*c).w + 2.0f64 * (*c).trim + 1.0f64)
    } else {
        fmax(4.0f64, (*c).w - 0.75f64)
    };
    let top: f64 = (*c).top
        + (if (outside as i32) != 0 {
            ((*c).trim + 1.75f64)
        } else {
            (-0.4f64)
        });
    let bottom: f64 = (*c).sill
        + (if (outside as i32) != 0 {
            0.5f64
        } else {
            0.4f64
        });
    let y: f64 = if (outside as i32) != 0 {
        2.6f64
    } else {
        (-1.3f64)
    };
    let fraction: f64 = clamp(
        number(t, c"lowered".as_ptr().cast_mut(), blind_default(o)),
        0.0f64,
        100.0f64,
    ) * 0.01f64;
    let length0: f64 = fmax(0.0f64, top - 2.0f64 - bottom);
    let low: f64 = top - 2.0f64 - length0 * fraction;
    slat(c, 0.0f64, width, y, 2.2f64, top - 2.0f64, top, (*c).blind);
    if strcmp(style, c"mini-blinds".as_ptr().cast_mut()) == 0
        || strcmp(style, c"blinds".as_ptr().cast_mut()) == 0
    {
        let wood: bool = strcmp(style, c"blinds".as_ptr().cast_mut()) == 0;
        let spacing: f64 = if (wood as i32) != 0 { 1.75f64 } else { 0.85f64 };
        let depth: f64 = (if (wood as i32) != 0 { 2 } else { 1 }) as f64;
        let thick: f64 = if (wood as i32) != 0 { 0.12f64 } else { 0.04f64 };
        {
            let mut i: i32 = 1;
            'cycle1: while i <= 1024 {
                {
                    let z: f64 = top - 2.0f64 - spacing * (i as f64);
                    if z <= low + 0.5f64 {
                        break 'cycle1;
                    }
                    let x: f64 = width * 0.5f64 - 0.1f64;
                    let a: V3 = cover_xyz(c, -x, y - depth * 0.45f64, z + depth * 0.22f64);
                    let b: V3 = cover_xyz(c, x, y - depth * 0.45f64, z + depth * 0.22f64);
                    let near1: V3 = cover_xyz(c, x, y + depth * 0.45f64, z - depth * 0.22f64);
                    let near0: V3 = cover_xyz(c, -x, y + depth * 0.45f64, z - depth * 0.22f64);
                    model_quad((*c).scene, a, b, near1, near0, (*c).blind);
                }
                i += 1;
            }
        }
        let raised: i32 = clamp(
            round((length0 * (1.0f64 - fraction)) / spacing),
            0.0f64,
            40.0f64,
        ) as i32;
        {
            let mut i: i32 = 0;
            while i < raised {
                {
                    let z: f64 = top - 2.2f64 - ((i + 1) as f64) * thick * 1.4f64;
                    slat(
                        c,
                        0.0f64,
                        width - 0.2f64,
                        y,
                        depth,
                        z,
                        z + thick,
                        (*c).blind,
                    );
                }
                i += 1;
            }
        }
        slat(
            c,
            0.0f64,
            width - 0.1f64,
            y,
            depth + 0.15f64,
            low,
            low + (if (wood as i32) != 0 { 0.8f64 } else { 0.45f64 }),
            (*c).blind,
        );
        {
            let mut i: i32 = -1i32;
            while i <= 1 {
                slat(
                    c,
                    (i as f64) * width * 0.33f64,
                    0.08f64,
                    y + depth * 0.5f64,
                    0.06f64,
                    low,
                    top - 2.0f64,
                    (*c).blind,
                );
                i += 2;
            }
        }
    } else if strcmp(style, c"vertical".as_ptr().cast_mut()) == 0 {
        let extent: f64 = fmax(3.0f64, width * fmax(0.12f64, fraction));
        let angle: f64 = if fraction < 0.99f64 { 1.35f64 } else { 0.7f64 };
        let leaves: i32 = clamp(floor(extent / 3.0f64), 1.0f64, 1000.0f64) as i32;
        {
            let mut i: i32 = 0;
            while i < leaves {
                {
                    let x: f64 = ((-width) * 0.5f64
                        + 1.75f64
                        + (i as f64)
                            * (if fraction < 0.99f64 {
                                fmin(3.0f64, extent / (leaves as f64))
                            } else {
                                ((width - 3.5f64) / fmax(1.0f64, (leaves - 1) as f64))
                            }));
                    let mid: V = cover_point(c, fmin(x, width * 0.5f64 - 1.75f64), y + 0.4f64);
                    let arm: V = mul(rotate((*c).u, angle), 1.75f64);
                    bar_model(
                        (*c).scene,
                        sub(mid, arm),
                        add(mid, arm),
                        0.06f64,
                        if (outside as i32) != 0 {
                            ((*c).floor + 0.75f64)
                        } else {
                            bottom
                        },
                        top - 2.2f64,
                        (*c).blind,
                    );
                }
                i += 1;
            }
        }
    } else if strcmp(style, c"roller".as_ptr().cast_mut()) == 0 {
        rail_cover(
            c,
            (-width) * 0.5f64 + 0.3f64,
            width * 0.5f64 - 0.3f64,
            y + 0.3f64,
            top - 1.0f64,
            1.0f64,
            (*c).shade,
        );
        slat(
            c,
            0.0f64,
            width - 0.8f64,
            y + 1.1f64,
            0.06f64,
            low,
            top - 2.0f64,
            (*c).shade,
        );
        slat(
            c,
            0.0f64,
            width - 0.6f64,
            y + 1.1f64,
            0.5f64,
            low - 0.45f64,
            low + 0.45f64,
            (*c).blind,
        );
    } else if strcmp(style, c"roman".as_ptr().cast_mut()) == 0 {
        slat(
            c,
            0.0f64,
            width - 0.4f64,
            y + 0.6f64,
            0.12f64,
            low + 1.5f64,
            top - 0.5f64,
            (*c).shade,
        );
        {
            let mut i: i32 = 0;
            while i < (if fraction > 0.97f64 { 1 } else { 3 }) {
                rail_cover(
                    c,
                    (-width) * 0.5f64 + 0.2f64,
                    width * 0.5f64 - 0.2f64,
                    y + 0.9f64,
                    low + 1.5f64 + (i as f64) * 2.6f64,
                    1.25f64,
                    (*c).shade,
                );
                i += 1;
            }
        }
    } else if strcmp(style, c"cellular".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            'cycle6: while i < 1024 {
                {
                    let z: f64 = top - 3.5f64 - (i as f64) * 1.5f64;
                    if z < low - 0.01f64 {
                        break 'cycle6;
                    }
                    slat(
                        c,
                        0.0f64,
                        width - 0.4f64,
                        y + 0.3f64,
                        0.9f64,
                        z + 0.125f64,
                        z + 1.375f64,
                        (*c).shade,
                    );
                    slat(
                        c,
                        0.0f64,
                        width - 0.4f64,
                        y + 0.3f64,
                        0.6f64,
                        z,
                        z + 0.25f64,
                        (*c).shade,
                    );
                }
                i += 1;
            }
        }
        slat(
            c,
            0.0f64,
            width - 0.4f64,
            y + 0.3f64,
            1.0f64,
            low - 0.7f64,
            low,
            (*c).blind,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn treatment_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64) {
    let t: *mut Json = get(o, c"treatments".as_ptr().cast_mut());
    if t.is_null()
        || !accepts_treatment(o)
        || !visible((*s).plan, c"window-treatments".as_ptr().cast_mut(), true)
    {
        return;
    }
    let mid: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
    let mut u: V = unit(vec(w));
    let mut n: V = perp(u);
    let side = -f64::from(read_opening_sides((*s).lib, (*s).plan, (*s).faces, w, o).direction);
    n = mul(n, side);
    u = mul(u, side);
    let r: *mut Json = resolve_opening((*s).plan, definition((*s).lib, o), o);
    let trim: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let cw: f64 = if (option(trim, c"interior".as_ptr().cast_mut(), true) as i32) != 0
        && !is(
            trim,
            c"style".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
        clamp(
            number(trim, c"width".as_ptr().cast_mut(), 3.5f64),
            0.0f64,
            36.0f64,
        )
    } else {
        0.0f64
    };
    drop(r);
    let mut c: WindowCover = WindowCover {
        scene: s,
        center: add(
            mid,
            mul(n, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
        ),
        u: u,
        n: n,
        floor: sill - num(o, c"sill".as_ptr().cast_mut()),
        sill: sill,
        top: sill + num(o, c"height".as_ptr().cast_mut()),
        w: num(o, c"width".as_ptr().cast_mut()),
        trim: cw,
        curtain: surface_finish(
            s,
            o,
            c"curtain".as_ptr().cast_mut(),
            c"fabric-linen".as_ptr().cast_mut(),
            14801352u32,
        ),
        sheer: surface_finish(
            s,
            o,
            c"sheer".as_ptr().cast_mut(),
            c"furn-sheer".as_ptr().cast_mut(),
            15921126u32,
        ),
        rod: surface_finish(
            s,
            o,
            c"rod".as_ptr().cast_mut(),
            c"metal-black".as_ptr().cast_mut(),
            3157808u32,
        ),
        blind: surface_finish(
            s,
            o,
            c"blind".as_ptr().cast_mut(),
            if (is(
                t,
                c"blinds".as_ptr().cast_mut(),
                c"blinds".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"wood-white-oak".as_ptr().cast_mut()
            } else {
                c"plastic-white".as_ptr().cast_mut()
            },
            16184814u32,
        ),
        shade: surface_finish(
            s,
            o,
            c"shade".as_ptr().cast_mut(),
            c"fabric-white".as_ptr().cast_mut(),
            16052975u32,
        ),
    };
    drapes(&raw mut c, t);
    blinds(&raw mut c, o, t);
}

#[test]
fn replacement_keeps_supported_options_and_aligns_the_back_edge() {
    let lib = json::Owned::from_bytes(
        br#"{"items":{
        "a":{"fx":{"family":"sink"},"elevation":2},
        "b":{"id":"b","fx":{"family":"sink"},"elevation":3,"width":42,"height":20,"depth":24,
        "special":"counter","defaultProps":{"color":"blue","drain":2,"_private":4}},
        "c":{"id":"c","fx":{"family":"tub"}}}}"#,
    )
    .unwrap();
    let mut o = json::Owned::from_bytes(
        br#"{"catalogId":"a","elevation":2,"depth":20,"x":30,"y":70,
       "host":{"id":"old"},"props":{"color":"red","removed":1}}"#,
    )
    .unwrap();
    let before = o.view().stamp(0);
    let items = lib.view().field(c"items");
    assert!(!replace_fixture(lib.view(), o.edit(), items.field(c"c")));
    assert_eq!(o.view().stamp(0), before);
    assert!(replace_fixture(lib.view(), o.edit(), items.field(c"b")));
    assert_eq!(o.view().num(c"y"), 72.);
    assert_eq!(o.view().num(c"elevation"), 3.);
    assert!(o.view().field(c"host").is_null());
    let props = o.view().field(c"props");
    assert_eq!(props.count(), 2);
    assert_eq!(props.text(c"color"), c"red");
    assert_eq!(props.num(c"drain"), 2.);
}

#[test]
fn furniture_seating_and_hearth_edits_keep_dimensions_consistent() {
    let mut table = json::Owned::from_bytes(br#"{"width":64,"depth":54,"height":38}"#).unwrap();
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"width"), 36.);
    assert_eq!(table.view().num(c"height"), 30.);
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"depth"), 26.);
    adjust_seating(table.edit(), true);
    assert_eq!(table.view().num(c"width"), 64.);
    table.edit().set_text(c"catalogId", c"furn-dining-table-4");
    adjust_seating(table.edit(), false);
    assert_eq!(table.view().num(c"width"), 64.);
    assert_eq!(table.view().num(c"depth"), 26.);
    let mut fireplace =
        json::Owned::from_bytes(br#"{"x":10,"y":45,"depth":36,"props":{"hearthDepth":18}}"#)
            .unwrap();
    let draft = json::Owned::from_bytes(br#"{"props":{"hearthDepth":22}}"#).unwrap();
    fixture_sizes(PlanRef::empty(), fireplace.edit(), draft.view());
    assert_eq!(fireplace.view().num(c"depth"), 40.);
    assert_eq!(fireplace.view().num(c"y"), 47.);
}

#[test]
fn landing_a_preview_keeps_the_builtin_until_committed() {
    let lib=json::Owned::from_bytes(br#"{
        "items":{"sink":{"special":"counter","fx":{"family":"bath-sink","counter":"in","cutout":true}}},
        "cabinets":{"types":{"cab":{"family":"vanity","type":"vanity-double"}}}}"#).unwrap();
    let mut plan=json::Owned::from_bytes(br#"{"objects":[
        {"id":"cabinet","catalogId":"cab","levelId":"A","width":60,"depth":24,"height":34,"props":{"vanitySink":"double"}},
        {"catalogId":"sink","levelId":"A","width":14,"depth":16}]}"#).unwrap();
    let lib = lib.view();
    let left = Mount::row(lib, plan.view(), 1).land(v(-10., 0.)).unwrap();
    let right = Mount::row(lib, plan.view(), 1).land(v(10., 0.)).unwrap();
    assert_eq!(left.xy.unwrap().x, -16.);
    assert_eq!(right.xy.unwrap().x, 16.);
    left.apply_row(plan.edit(), 1);
    let items = plan.view().field(c"objects");
    assert_eq!(items.at(0).field(c"props").text(c"vanitySink"), c"double");
    assert_eq!(items.at(1).field(c"host").id(), c"cabinet");
    assert_eq!(items.at(1).num(c"elevation"), 35.);
    assert_eq!(fixture_hole(lib, items.at(1)).unwrap().view().count(), 40);
    plan.edit()
        .field(c"objects")
        .at(1)
        .set_text(c"id", c"basin");
    let installed = Mount::row(lib, plan.view(), 1).land(v(10., 0.)).unwrap();
    installed.apply_row(plan.edit(), 1);
    let items = plan.view().field(c"objects");
    assert_eq!(items.at(0).field(c"props").text(c"vanitySink"), c"none");
    assert!(carries_fixture(lib, items.at(0), items.at(1)));
}

#[test]
fn table_items_follow_a_rotated_parent_and_keep_user_height_and_extension_fields() {
    let lib = json::Owned::from_bytes(
        br#"{"items":{"lamp":{"special":"table"},"desk":{"surface":"table"}}}"#,
    )
    .unwrap();
    let mut plan=json::Owned::from_bytes(br#"{"objects":[
        {"id":"lamp","catalogId":"lamp","levelId":"A","x":2,"y":4,"elevation":30},
        {"id":"wrong","catalogId":"desk","levelId":"B","height":52,"width":20,"depth":20},
        {"id":"child","catalogId":"desk","levelId":"A","height":52,"width":20,"depth":20,"host":{"id":"lamp"}},
        {"id":"shelf","catalogId":"desk","levelId":"A","height":6,"elevation":50,"width":20,"depth":20},
        {"id":"table","catalogId":"desk","levelId":"A","height":38,"width":20,"depth":20}]}"#).unwrap();
    let lib = lib.view();
    sync_object(lib, plan.edit(), 0, true);
    assert_eq!(
        plan.view().field(c"objects").at(0).field(c"host").id(),
        c"table"
    );
    let mut items = plan.edit().into_field(c"objects");
    items.at(0).field(c"host").set_text(c"extra", c"saved");
    items.at(0).set_number(c"elevation", 32.);
    items
        .at(4)
        .set_number(c"rotation", std::f64::consts::FRAC_PI_2);
    items.at(4).set_xy(v(10., 20.));
    sync_object(lib, plan.edit(), 0, false);
    let item = plan.view().field(c"objects").at(0);
    assert_eq!((item.xy().x, item.xy().y), (6., 22.));
    assert_eq!(item.field(c"host").text(c"extra"), c"saved");
    assert_eq!(item.field(c"host").num(c"dz"), 2.);
    plan.edit()
        .field(c"objects")
        .at(4)
        .set_number(c"elevation", 5.);
    sync_object(lib, plan.edit(), 0, false);
    assert_eq!(plan.view().field(c"objects").at(0).num(c"elevation"), 37.);
}

#[test]
fn migration_keeps_unlinked_positions_and_skips_private_defaults() {
    let library=json::Owned::from_bytes(br#"{"items":{
        "lamp":{"special":"table","fx":{"toCeiling":true},"defaultProps":{"shade":"red","_wall":1,"toCeiling":true}},
        "desk":{"surface":30}}}"#).unwrap();
    let mut plan=json::Owned::from_bytes(br#"{"levels":[{"id":"G","height":96}],"objects":[
        {"id":"lamp","catalogId":"lamp","levelId":"G","x":1,"y":3,"elevation":10,"props":{"shade":"gold"}},
        {"id":"desk","catalogId":"desk","levelId":"G","width":60,"height":36,"depth":22}]}"#).unwrap();
    fit_fixtures(plan.edit(), library.view(), true);
    let item = plan.view().field(c"objects").at(0);
    assert_eq!(item.field(c"props").text(c"shade"), c"gold");
    assert_eq!(item.field(c"props").count(), 2);
    assert_eq!(item.num(c"height"), 86.);
    assert_eq!(item.num(c"elevation"), 10.);
    assert_eq!(item.field(c"host").num(c"dz"), 10.);
    assert!(item.field(c"host").id().is_empty());
}
