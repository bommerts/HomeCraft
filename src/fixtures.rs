use crate::*;
use std::ffi::{CStr, CString};

fn thousandth(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

fn at_precision(q: V) -> V {
    return v(thousandth(q.x), thousandth(q.y));
}

fn angle_diff(angle: f64) -> f64 {
    remainder(angle, std::f64::consts::TAU)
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
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let active = on_editor_thread() && p == plan();
    attach_treatments(library, drawing.reborrow(), migration, |item, cut| {
        let from = item.as_ptr().cast_mut();
        let to = cut.as_ptr().cast_mut();
        if active && selected(from) {
            // SAFETY: both identities belong to this active drawing. Only
            // selection slots are changed, before the old object is removed.
            unsafe {
                toggle_selection(from);
                if !selected(to) {
                    toggle_selection(to);
                }
            }
        }
    });
    fit_fixtures(drawing, library, migration);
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
                reveal_panel(P_BROWSER, c"core/Interiors/Appliances");
                return true;
            }
            FX_PLUMBING => {
                reveal_panel(P_BROWSER, c"core/Interiors/Bath and Kitchen Fixtures");
                return true;
            }
            FX_FIREPLACES => {
                reveal_panel(P_BROWSER, c"core/Architectural/Fireplaces");
                return true;
            }
            FX_REPORT => {
                show_object_report(c"fixtures");
                return true;
            }
            FX_LAND => {
                let lib = unsafe { PlanRef::from_raw(scene_library().data) };
                let drawing = unsafe { PlanEdit::from_raw(plan()) };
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

/// All inputs for one placement, shared by the plan, model and final edit.
/// The tentative objects are independent of the drawing and catalog.
#[derive(Clone, Copy)]
pub(crate) struct PlacementContext<'a> {
    pub(crate) lookup: SurfaceLookup<'a>,
    pub(crate) floor: PlanRef<'a>,
    pub(crate) options: PlanRef<'a>,
    pub(crate) free: bool,
    pub(crate) zoom: f64,
    pub(crate) angle: f64,
    pub(crate) three: bool,
}

pub(crate) struct PlacementDraft {
    pub(crate) row: json::Owned,
    pub(crate) fits: bool,
}

impl<'a> PlacementContext<'a> {
    /// # Safety
    /// The caller pins the current plan, catalog and tool options on
    /// the editor thread for this calculation.
    pub(crate) unsafe fn active() -> Self {
        let editor = app();
        // SAFETY: these inputs remain read-only until the draft is detached.
        let lookup = unsafe { SurfaceLookup::active(plan()) };
        Self {
            lookup,
            floor: lookup.plan.field(c"levels").at(editor.level.get()),
            options: unsafe { PlanRef::from_raw(editor.tool_options.get()) },
            free: keydown(17),
            zoom: tool_zoom(),
            angle: editor.placement_angle.get(),
            three: editor.view.get() != PLAN_VIEW,
        }
    }

    pub(crate) fn wall(self, cursor: V, minimum: f64) -> PlanRef<'a> {
        let range = if self.three {
            8.
        } else {
            14. / fmax(self.zoom, 0.05)
        };
        let p = self.lookup.plan;
        nearest_wall_slot(
            p,
            self.floor.id(),
            self.three,
            cursor,
            fmax(minimum, range),
            None,
        )
        .map_or_else(PlanRef::empty, |i| p.field(c"walls").at(i))
    }
}

// Use the same placement result for the plan, 3D preview and final edit.
// Only native callers take ownership of a detached JSON root.
impl PlacementContext<'_> {
    pub(crate) fn draft(
        self,
        item: PlanRef<'_>,
        pos: V,
        locate: impl FnOnce(PlanRef<'_>) -> (V, f64),
    ) -> Option<PlacementDraft> {
        if item.is_null() {
            return None;
        }
        if let Some(cabinet) = self.cabinet(item, pos) {
            return Some(cabinet);
        }
        let sits = item.has(c"special");
        let fixture = item.has(c"fx");
        let wall = if sits {
            PlanRef::empty()
        } else {
            self.wall(
                pos,
                if fixture {
                    item.num(c"depth") * 0.5 + 5.
                } else {
                    8.
                },
            )
        };
        let (point, angle) = locate(wall);
        let mut row = catalog_object(self.lookup.plan, self.floor, item, point, angle, true)?;
        crate::browsers::apply_library_size(row.edit(), self.options, item.id());
        let mut fits = true;
        if sits {
            let change = if self.free {
                Some(Placement::read(row.view()).detached())
            } else {
                Mount::read(self.lookup, row.view()).land(pos)
            };
            if let Some(change) = change {
                change.apply(row.edit());
            }
        } else if fixture {
            if self.free {
                row.edit().field(c"props").unset(c"_wall");
            } else if appliance(item) {
                let tolerance = clamp(12. / fmax(self.zoom, 0.05), 2., 8.);
                let fit = CabinetUnit::read(self.lookup, row.view()).fit(pos, tolerance, false);
                if let Some(fit) = fit {
                    fit.apply(row.edit());
                } else {
                    fits = false;
                }
            }
        }
        if item.has(c"plant") && self.options.has(c"render") {
            row.edit()
                .ensure_object(c"props")
                .set_text(c"render", self.options.text(c"render"));
        }
        Some(PlacementDraft { row, fits })
    }
}

/// # Safety
/// The editor owns its drawing, snap data, active item and options through
/// the lookup. No borrow of these inputs escapes in the returned draft.
pub(crate) unsafe fn placement_draft(pos: V) -> Option<PlacementDraft> {
    if !editor_available() {
        return None;
    }
    let context = unsafe { PlacementContext::active() };
    let item = unsafe { PlanRef::from_raw(app().item.get()) };
    // SAFETY: the wall is from the same active drawing as the snap data.
    context.draft(item, pos, |wall| unsafe { placement_at(item, pos, wall) })
}

/// # Safety
/// Run on the editor thread with live placement inputs. A non-null fit
/// output must be writable. The caller owns the resulting draft.
#[no_mangle]
pub unsafe extern "C" fn placement_preview(pos: V, fits: *mut bool) -> *mut Json {
    let draft = unsafe { placement_draft(pos) };
    if !fits.is_null() {
        // SAFETY: the independent status output is written after all input reads.
        unsafe { fits.write(draft.as_ref().is_none_or(|d| d.fits)) };
    }
    draft.map_or(null_mut(), |draft| draft.row.into_raw())
}

pub(crate) fn commit_placement(
    mut plan: PlanEdit<'_>,
    lib: PlanRef<'_>,
    draft: PlacementDraft,
) -> Option<i32> {
    if !draft.fits {
        return None;
    }
    let level = draft.row.view().text(c"levelId");
    let index = plan.view().field(c"objects").count();
    let mut placed = plan.append_entity(c"objects", Some(level));
    if placed.view().is_null() {
        return None;
    }
    placed.merge(draft.row);
    // Inserting a fixture can replace the sink or cooktop supplied by
    // its host. Resolve the owner after appending, then edit just its slot.
    let builtin = {
        let objects = plan.view().field(c"objects");
        let lookup = SurfaceLookup {
            plan: plan.view(),
            library: lib,
            loaded: lib,
        };
        let mount = Mount::read(lookup, objects.at(index));
        if mount.counter() {
            let host = mount.item.field(c"host").id();
            objects
                .id_index(host)
                .and_then(|slot| mount.builtin(objects.at(slot)).map(|change| (slot, change)))
        } else {
            None
        }
    };
    if let Some((slot, change)) = builtin {
        change.apply(plan.field(c"objects").at(slot));
    }
    Some(index)
}

/// # Safety
/// Own the active drawing on the editor thread. The new row belongs
/// to the drawing. No plan or draft reference crosses a modal notice.
#[no_mangle]
pub unsafe extern "C" fn place_item(pos: V) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let draft = unsafe { placement_draft(pos) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if let Some(draft) = draft.filter(|draft| draft.fits) {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = commit_placement(drawing.reborrow(), library, draft) else {
            return null_mut();
        };
        return drawing.field(c"objects").at(index).as_mut_ptr();
    }
    let item = unsafe { PlanRef::from_raw(app().item.get()) };
    let message = if !cabinet_spec(library, item).is_null() {
        wide_ptr!("There is not enough room here for this cabinet. Hold Ctrl to place it without snapping.")
    } else {
        wide_ptr!("This appliance needs more space. Hold Ctrl to place it freely.")
    };
    // SAFETY: only static text remains in use during this dialog.
    unsafe { notice(message) };
    null_mut()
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
    let slots: [*mut i8; 3] = [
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

pub(crate) fn treatment_supported(item: PlanRef<'_>, style: PlanRef<'_>) -> bool {
    if item.is(c"kind", c"window") {
        return !style.is(c"family", c"niche");
    }
    if !item.is(c"kind", c"door") {
        return false;
    }
    match style.text(c"family").to_bytes() {
        b"sliding" => true,
        b"double" | b"hinged" => {
            let design = if item.text(c"design").is_empty() {
                style
            } else {
                item
            };
            let bytes = design.text(c"design").to_bytes();
            bytes.windows(4).any(|s| s == b"lite") || bytes.windows(5).any(|s| s == b"glass")
        }
        _ => false,
    }
}

/// # Safety
/// The opening and current scene catalog must be readable for the call.
#[no_mangle]
pub unsafe extern "C" fn accepts_treatment(o: *mut Json) -> bool {
    let item = unsafe { PlanRef::from_raw(o) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    treatment_supported(item, catalog_definition(library, item))
}

/// # Safety
/// The supplied opening must be null or readable for the call.
#[no_mangle]
pub unsafe extern "C" fn blind_default(o: *mut Json) -> f64 {
    blind_default_for(PlanRef::from_raw(o))
}

pub(crate) fn blind_default_for(o: PlanRef<'_>) -> f64 {
    match o.field(c"treatments").text(c"blinds").to_bytes() {
        b"roller" => 45.0,
        b"roman" => 55.0,
        b"cellular" => 60.0,
        _ => 100.0,
    }
}

fn treatment_target(library: PlanRef<'_>, drawing: PlanRef<'_>, item: PlanRef<'_>) -> Option<i32> {
    let back = add(
        item.xy(),
        rotate(v(0., -item.num(c"depth") * 0.5), item.num(c"rotation")),
    );
    let mut best = f64::INFINITY;
    let mut nearest = None;
    let walls = drawing.field(c"walls");
    for (index, cut) in drawing.field(c"openings").children().enumerate() {
        if !treatment_supported(cut, catalog_definition(library, cut)) {
            continue;
        }
        let wall = walls.find_id(cut.text(c"wallId"));
        if wall.is_null()
            || !item.is(c"levelId", wall.text(c"levelId"))
            || length(wall.direction()) < 0.01
        {
            continue;
        }
        let axis = unit(wall.direction());
        let delta = sub(back, wall.point(c"a"));
        if cross(delta, axis).abs() > wall.num(c"thickness") * 0.5 + 3. {
            continue;
        }
        let dx = (dot(delta, axis) - cut.num(c"offset")).abs();
        if dx <= cut.num(c"width") * 0.5 + 6. && dx < best {
            nearest = Some(index as i32);
            best = dx;
        }
    }
    nearest
}

fn apply_treatment(mut opening: PlanEdit<'_>, item: PlanRef<'_>) -> bool {
    let options = item.field(c"props");
    let mut treatments = opening.ensure_object(c"treatments");
    if item.is(c"catalogId", c"furn-curtains") {
        let state = if options.is(c"state", c"closed") {
            c"panels-closed"
        } else {
            c"panels"
        };
        treatments.set_text(c"curtains", state);
    } else if options.has(c"curtains") {
        treatments.set_text(c"curtains", options.text(c"curtains"));
    } else if options.has(c"blinds") {
        treatments.set_text(c"blinds", options.text(c"blinds"));
        treatments.unset(c"lowered");
    } else {
        return false;
    }
    true
}

fn attach_treatments(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    migration: bool,
    mut transfer: impl FnMut(PlanRef<'_>, PlanRef<'_>),
) {
    let mut i = 0;
    while i < drawing.view().field(c"objects").count() {
        let mut props = drawing.field(c"objects").into_at(i).into_field(c"props");
        if !props.view().has(c"_attach") {
            i += 1;
            continue;
        }
        props.unset(c"_attach");
        if migration {
            i += 1;
            continue;
        }
        let item = drawing.view().field(c"objects").at(i);
        let Some(target) = treatment_target(library, drawing.view(), item) else {
            i += 1;
            continue;
        };
        let (mut openings, objects) = drawing.field_with(c"openings", c"objects");
        if !apply_treatment(openings.at(target), objects.at(i)) {
            i += 1;
            continue;
        }
        transfer(objects.at(i), openings.view().at(target));
        // The next object shifts into the same slot. Reopen both lists
        // from the drawing before resolving the next attachment.
        if !erase_row(library, &mut drawing, c"objects", i) {
            i += 1;
        }
    }
}

#[test]
fn treatments_resolve_again_after_erasure_and_preserve_other_floors() {
    let mut drawing = json::Owned::from_bytes(br#"{
        "objects":[
            {"id":"a","catalogId":"furn-curtains","x":44,"y":2,"levelId":"first","props":{"_attach":1,"state":"closed"}},
            {"id":"b","x":44,"y":1,"levelId":"first","props":{"_attach":1,"blinds":"roman"}},
            {"id":"c","x":44,"y":2,"levelId":"other","props":{"_attach":1,"blinds":"roman"}},
            {"id":"d","x":75,"y":44,"levelId":"first","props":{"_attach":1,"curtains":"cafe"}}],
        "walls":[{"id":"wall","levelId":"first","a":{},"b":{"x":240},"thickness":4}],
        "openings":[{"id":"one","kind":"window","offset":40,"width":12,"wallId":"wall","treatments":{"lowered":80}},
            {"id":"two","kind":"window","offset":48,"width":12,"wallId":"wall"}]
    }"#).unwrap();
    let mut migrated = drawing.view().duplicate().unwrap();
    attach_treatments(PlanRef::empty(), migrated.edit(), true, |_, _| {
        panic!("migration must keep items")
    });
    assert_eq!(migrated.view().field(c"objects").count(), 4);
    assert!(migrated
        .view()
        .field(c"objects")
        .children()
        .all(|o| !o.field(c"props").has(c"_attach")));
    let mut seen = Vec::new();
    attach_treatments(PlanRef::empty(), drawing.edit(), false, |item, cut| {
        assert_eq!(cut.id(), c"one");
        seen.push(item.id().to_owned());
    });
    assert_eq!(seen, [c"a".to_owned(), c"b".to_owned()]);
    let items = drawing.view().field(c"objects");
    assert_eq!(items.count(), 2);
    assert_eq!(items.at(0).id(), c"c");
    assert_eq!(items.at(1).id(), c"d");
    let covers = drawing.view().field(c"openings").at(0).field(c"treatments");
    assert!(covers.is(c"curtains", c"panels-closed"));
    assert!(covers.is(c"blinds", c"roman"));
    assert!(!covers.has(c"lowered"));
}

struct WindowCover<'a, 'scene> {
    out: &'a mut SceneOutput<'scene>,
    center: V,
    u: V,
    n: V,
    floor: f64,
    sill: f64,
    top: f64,
    width: f64,
    trim: f64,
    curtain: u32,
    sheer: u32,
    rod: u32,
    blind: u32,
    shade: u32,
}

impl WindowCover<'_, '_> {
    fn point(&self, x: f64, y: f64) -> V {
        add(self.center, add(mul(self.u, x), mul(self.n, y)))
    }

    fn xyz(&self, x: f64, y: f64, h: f64) -> V3 {
        let p = self.point(x, y);
        V3 {
            x: p.x,
            y: h,
            z: p.y,
        }
    }

    fn rail(&mut self, x0: f64, x1: f64, y: f64, z: f64, radius: f64, color: u32) {
        let ends = [x0, x1].map(|x| self.xyz(x, y, z));
        self.out.cylinder(ends, [radius; 2], 12, color);
    }

    fn slat(&mut self, x: f64, width: f64, y: f64, depth: f64, bottom: f64, top: f64, color: u32) {
        let a = self.point(x - width * 0.5, y);
        let b = self.point(x + width * 0.5, y);
        self.out.bar(a, b, depth, bottom, top, color);
    }

    fn pleats(
        &mut self,
        span: [f64; 2],
        heights: [f64; 2],
        y: f64,
        wave: f64,
        period: f64,
        color: u32,
    ) {
        let [from, to] = span;
        let [bottom, top] = heights;
        if from >= to || bottom >= top {
            return;
        }
        let n = clamp(ceil((to - from) * 8. / period), 8., 1200.) as i32;
        let mut previous = heights.map(|h| self.xyz(from, y, h));
        for i in 1..=n {
            let x = from + (to - from) * f64::from(i) / f64::from(n);
            let z = y + wave * sin((x - from) * 2. * std::f64::consts::PI / period);
            let next = heights.map(|h| self.xyz(x, z, h));
            self.out
                .quad(previous[0], next[0], next[1], previous[1], color);
            previous = next;
        }
    }

    fn drapes(&mut self, kind: &CStr, above: f64, floor: f64) {
        if kind.is_empty() || kind == c"none" {
            return;
        }
        let mut half = self.width * 0.5 + self.trim;
        if kind == c"cafe" {
            let mid = (self.sill + self.top) * 0.5;
            self.rail(-half, half, 1.6, mid, 0.3, self.rod);
            for span in [[-half, -0.2], [0.2, half]] {
                self.pleats(
                    span,
                    [self.sill + 0.25, mid - 0.2],
                    1.6,
                    0.7,
                    2.8,
                    self.curtain,
                );
            }
            return;
        }
        half += 8.;
        let top = self.top + self.trim + clamp(above, 0., 48.);
        let rod = top - 1.;
        let bottom = (self.floor + clamp(floor, 0., 120.)).min(rod - 6.);
        let closed = kind == c"panels-closed";
        let width = if closed {
            half - 1.2
        } else {
            clamp(half * 0.36, 8., half - 2.)
        };
        let period = if closed { 4.4 } else { 2.4 };
        let wave = if closed { 1.1 } else { 1.7 };
        self.rail(-half, half, 4.5, rod, 0.55, self.rod);
        for (x, end) in [(-half + 1., -half), (half - 1. - width, half)] {
            self.pleats(
                [x, x + width],
                [bottom, rod - 0.4],
                4.5,
                wave,
                period,
                self.curtain,
            );
            self.rail(end - 0.8, end + 0.8, 4.5, rod, 1.05, self.rod);
            let rings = clamp(round(width / period), 1., 256.) as i32;
            for k in 0..rings {
                let loc = x + width * (f64::from(k) + 0.5) / f64::from(rings);
                self.rail(loc - 0.12, loc + 0.12, 4.5, rod, 0.76, self.rod);
            }
        }
        if kind == c"sheers" {
            self.rail(-half + 0.5, half - 0.5, 2.4, rod - 0.6, 0.3, self.rod);
            self.pleats(
                [-half + 1., half - 1.],
                [bottom + 0.5, rod - 0.9],
                2.4,
                0.6,
                3.2,
                self.sheer,
            );
        } else if kind == c"valance" {
            self.pleats(
                [-half - 2., half + 2.],
                [rod - 13., top + 0.5],
                6.3,
                0.8,
                3.,
                self.curtain,
            );
            self.slat(
                0.,
                half * 2. + 4.4,
                3.7,
                7.4,
                top + 0.5,
                top + 1.25,
                self.curtain,
            );
        }
    }

    fn blinds(&mut self, style: &CStr, outside: bool, lowered: f64) {
        if style.is_empty() || style == c"none" {
            return;
        }
        let width = if outside {
            self.width + 2. * self.trim + 1.
        } else {
            (self.width - 0.75).max(4.)
        };
        let top = self.top + if outside { self.trim + 1.75 } else { -0.4 };
        let bottom = self.sill + if outside { 0.5 } else { 0.4 };
        let y = if outside { 2.6 } else { -1.3 };
        let fraction = clamp(lowered, 0., 100.) * 0.01;
        let length = (top - 2. - bottom).max(0.);
        let low = top - 2. - length * fraction;
        self.slat(0., width, y, 2.2, top - 2., top, self.blind);
        match style.to_bytes() {
            b"mini-blinds" | b"blinds" => {
                let wood = style == c"blinds";
                let (spacing, depth, thick) = if wood {
                    (1.75, 2., 0.12)
                } else {
                    (0.85, 1., 0.04)
                };
                let x = width * 0.5 - 0.1;
                for i in 1..=1024 {
                    let z = top - 2. - spacing * f64::from(i);
                    if z <= low + 0.5 {
                        break;
                    }
                    let [a, b] = [-x, x].map(|x| self.xyz(x, y - depth * 0.45, z + depth * 0.22));
                    let [near0, near1] =
                        [-x, x].map(|x| self.xyz(x, y + depth * 0.45, z - depth * 0.22));
                    self.out.quad(a, b, near1, near0, self.blind);
                }
                let raised = clamp(round(length * (1. - fraction) / spacing), 0., 40.) as i32;
                for i in 1..=raised {
                    let z = top - 2.2 - f64::from(i) * thick * 1.4;
                    self.slat(0., width - 0.2, y, depth, z, z + thick, self.blind);
                }
                self.slat(
                    0.,
                    width - 0.1,
                    y,
                    depth + 0.15,
                    low,
                    low + if wood { 0.8 } else { 0.45 },
                    self.blind,
                );
                for x in [-width, width] {
                    self.slat(
                        x * 0.33,
                        0.08,
                        y + depth * 0.5,
                        0.06,
                        low,
                        top - 2.,
                        self.blind,
                    );
                }
            }
            b"vertical" => {
                let extent = (width * fraction.max(0.12)).max(3.);
                let angle = if fraction < 0.99 { 1.35 } else { 0.7 };
                let leaves = clamp(floor(extent / 3.), 1., 1000.) as i32;
                let step = if fraction < 0.99 {
                    (extent / f64::from(leaves)).min(3.)
                } else {
                    (width - 3.5) / f64::from((leaves - 1).max(1))
                };
                let arm = mul(rotate(self.u, angle), 1.75);
                for i in 0..leaves {
                    let x = -width * 0.5 + 1.75 + f64::from(i) * step;
                    let mid = self.point(x.min(width * 0.5 - 1.75), y + 0.4);
                    self.out.bar(
                        sub(mid, arm),
                        add(mid, arm),
                        0.06,
                        if outside { self.floor + 0.75 } else { bottom },
                        top - 2.2,
                        self.blind,
                    );
                }
            }
            b"roller" => {
                self.rail(
                    -width * 0.5 + 0.3,
                    width * 0.5 - 0.3,
                    y + 0.3,
                    top - 1.,
                    1.,
                    self.shade,
                );
                self.slat(0., width - 0.8, y + 1.1, 0.06, low, top - 2., self.shade);
                self.slat(
                    0.,
                    width - 0.6,
                    y + 1.1,
                    0.5,
                    low - 0.45,
                    low + 0.45,
                    self.blind,
                );
            }
            b"roman" => {
                self.slat(
                    0.,
                    width - 0.4,
                    y + 0.6,
                    0.12,
                    low + 1.5,
                    top - 0.5,
                    self.shade,
                );
                let folds = if fraction > 0.97 { 1 } else { 3 };
                for i in 0..folds {
                    self.rail(
                        -width * 0.5 + 0.2,
                        width * 0.5 - 0.2,
                        y + 0.9,
                        low + 1.5 + f64::from(i) * 2.6,
                        1.25,
                        self.shade,
                    );
                }
            }
            b"cellular" => {
                for i in 0..1024 {
                    let z = top - 3.5 - f64::from(i) * 1.5;
                    if z < low - 0.01 {
                        break;
                    }
                    self.slat(
                        0.,
                        width - 0.4,
                        y + 0.3,
                        0.9,
                        z + 0.125,
                        z + 1.375,
                        self.shade,
                    );
                    self.slat(0., width - 0.4, y + 0.3, 0.6, z, z + 0.25, self.shade);
                }
                self.slat(0., width - 0.4, y + 0.3, 1., low - 0.7, low, self.blind);
            }
            _ => {}
        }
    }
}

pub(crate) fn draw_treatments(
    out: &mut SceneOutput<'_>,
    library: PlanRef<'_>,
    wall: PlanRef<'_>,
    sill: f64,
    facing: i32,
) {
    let item = out.owner();
    let options = item.field(c"treatments");
    if options.is_null()
        || !treatment_supported(item, catalog_definition(library, item))
        || !layer_visible(out.plan(), c"window-treatments", true)
    {
        return;
    }
    let mid = wall.along(item.num(c"offset"));
    let u = unit(wall.direction());
    let side = -f64::from(facing);
    let n = mul(perp(u), side);
    let details = OpeningRules::new(library, out.plan()).details(item);
    let trim = details.view().field(c"casing");
    let width = if trim.option(c"interior", true) && !trim.is(c"style", c"none") {
        clamp(trim.number(c"width", 3.5), 0., 36.)
    } else {
        0.
    };
    let blind = if options.is(c"blinds", c"blinds") {
        c"wood-white-oak"
    } else {
        c"plastic-white"
    };
    let mut cover = WindowCover {
        center: add(mid, mul(n, wall.num(c"thickness") * 0.5)),
        u: mul(u, side),
        n,
        floor: sill - item.num(c"sill"),
        sill,
        top: sill + item.num(c"height"),
        width: item.num(c"width"),
        trim: width,
        curtain: out.surface(c"curtain", c"fabric-linen", 14801352),
        sheer: out.surface(c"sheer", c"furn-sheer", 15921126),
        rod: out.surface(c"rod", c"metal-black", 3157808),
        blind: out.surface(c"blind", blind, 16184814),
        shade: out.surface(c"shade", c"fabric-white", 16052975),
        out,
    };
    cover.drapes(
        options.text(c"curtains"),
        options.number(c"above", 4.),
        options.number(c"floor", 0.5),
    );
    cover.blinds(
        options.text(c"blinds"),
        item.is(c"kind", c"door"),
        options.number(c"lowered", blind_default_for(item)),
    );
}

/// # Safety
/// The scene, its triangle callback and material owner obey scene_build.
/// The wall, opening, catalog and room graph must outlive the pass.
#[no_mangle]
pub unsafe extern "C" fn treatment_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64) {
    if s.is_null() || o.is_null() || w.is_null() {
        return;
    }
    let (mut out, library, wall, side) = unsafe {
        (
            SceneOutput::bind(s, o),
            PlanRef::from_raw((*s).lib.data),
            PlanRef::from_raw(w),
            read_opening_sides((*s).lib, (*s).plan, (*s).faces, w, o),
        )
    };
    draw_treatments(&mut out, library, wall, sill, side.direction);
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
fn a_placement_draft_owns_the_preview_until_the_host_update_is_committed() {
    let lib=json::Owned::from_bytes(br#"{
        "items":{"sink":{"id":"sink","width":14,"depth":16,"special":"counter","fx":{"family":"bath-sink","counter":"in","cutout":true}}},
        "cabinets":{"types":{"cab":{"family":"vanity","type":"vanity-double"}}}}"#).unwrap();
    let mut plan=json::Owned::from_bytes(br#"{"levels":[{"id":"A"}],"objects":[
        {"id":"cabinet","catalogId":"cab","levelId":"A","width":60,"depth":24,"height":34,"props":{"vanitySink":"double"}}]}"#).unwrap();
    let original = plan.view().stamp(0);
    let make = |drawing: PlanRef<'_>| {
        let setup = PlacementContext {
            floor: drawing.field(c"levels").at(0),
            options: PlanRef::empty(),
            zoom: 1.,
            free: false,
            three: false,
            angle: 0.,
            lookup: SurfaceLookup {
                plan: drawing,
                library: lib.view(),
                loaded: lib.view(),
            },
        };
        let pos = v(-10., 0.);
        setup
            .draft(lib.view().field(c"items").field(c"sink"), pos, |wall| {
                assert!(wall.is_null());
                (pos, 0.)
            })
            .unwrap()
    };
    let mut rejected = make(plan.view());
    rejected.fits = false;
    assert!(commit_placement(plan.edit(), lib.view(), rejected).is_none());
    assert_eq!(original, plan.view().stamp(0));
    let preview = make(plan.view());
    assert!(preview.fits);
    assert_eq!(preview.row.view().field(c"host").id(), c"cabinet");
    assert_eq!(original, plan.view().stamp(0));
    assert_eq!(commit_placement(plan.edit(), lib.view(), preview), Some(1));
    let rows = plan.view().field(c"objects");
    assert_eq!(rows.at(0).field(c"props").text(c"vanitySink"), c"none");
    assert_eq!(rows.at(1).text(c"levelId"), c"A");
    assert_eq!(rows.at(1).field(c"host").id(), c"cabinet");
    assert!(!rows.at(1).id().is_empty());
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
