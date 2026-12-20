use crate::*;
use std::ffi::{CStr, CString};
unsafe fn specs() -> *mut Json {
    return get(scene_library().data, c"cabinets".as_ptr().cast_mut());
}

unsafe fn item_by_id(key: *mut i8) -> *mut Json {
    return get(get(scene_library().data, c"items".as_ptr().cast_mut()), key);
}

pub(crate) fn cabinet_spec<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    let key = if item.field(c"catalogId").is_null() {
        item.id()
    } else {
        item.text(c"catalogId")
    };
    library.field(c"cabinets").field(c"types").field(key)
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_type(o: *mut Json) -> *mut Json {
    // SAFETY: the item is read once and the returned type belongs to the scene catalog.
    unsafe {
        cabinet_spec(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_has_fronts(o: *mut Json) -> bool {
    let spec = unsafe {
        cabinet_spec(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    };
    !spec.is_null()
        && !matches!(spec.text(c"family").to_bytes(), b"shelf" | b"partition")
        && !spec.is(c"type", c"filler")
}

fn family_of(spec: PlanRef<'_>) -> &'static CStr {
    match spec.text(c"family").to_bytes() {
        b"wall" => c"wall",
        b"tall" => c"tall",
        _ => c"base",
    }
}

unsafe fn cfg(p: *mut Json) -> *mut Json {
    return get(settings(p), c"cabinets".as_ptr().cast_mut());
}

unsafe fn preset(family: *mut i8) -> *mut Json {
    return get(get(specs(), c"family".as_ptr().cast_mut()), family);
}

fn family_value<'a>(
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    family: &CStr,
    key: &CStr,
) -> PlanRef<'a> {
    let defaults = plan.settings().field(c"cabinets");
    for source in [defaults.field(family), defaults] {
        let value = source.property(key);
        if value.kind() != NIL {
            return value;
        }
    }
    library
        .field(c"cabinets")
        .field(c"family")
        .field(family)
        .property(key)
}

fn family_number(library: PlanRef<'_>, plan: PlanRef<'_>, family: &CStr, key: &CStr) -> f64 {
    let value = family_value(library, plan, family, key);
    value.as_number(
        library
            .field(c"cabinets")
            .field(c"family")
            .field(family)
            .num(key),
    )
}

impl<'a> SurfaceLookup<'a> {
    fn cabinet_setting(self, item: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
        let spec = cabinet_spec(self.loaded, item);
        for source in [item.field(c"props"), spec.field(c"defaultProps")] {
            let value = source.property(key);
            if value.kind() != NIL {
                return value;
            }
        }
        family_value(self.loaded, self.plan, family_of(spec), key)
    }

    pub(crate) fn cabinet(self, item: PlanRef<'a>, slot: &CStr) -> &'a CStr {
        let key = match slot.to_bytes() {
            b"countertop-run" => c"countertop",
            b"backsplash-run" => c"backsplash",
            _ => slot,
        };
        let paint = self.override_for(item, key);
        if !paint.is_empty() {
            return paint;
        }
        let spec = cabinet_spec(self.loaded, item);
        let family = family_of(spec);
        let props = item.field(c"props");
        let defaults = self.plan.settings().field(c"cabinets");
        for source in [props, defaults.field(family), defaults] {
            let value = source.field(c"mat").text(key);
            if !value.is_empty() {
                return value;
            }
        }
        if key == c"sink" && (spec.is(c"family", c"vanity") || props.is(c"sink", c"farmhouse")) {
            return c"porcelain-white";
        }
        self.loaded
            .field(c"cabinets")
            .field(c"family")
            .field(family)
            .field(c"mat")
            .text(key)
    }
}

/// # Safety
/// The plan, cabinet and active catalog must be readable and key terminated.
/// The result belongs to one of these trees.
#[no_mangle]
pub unsafe extern "C" fn cabinet_setting(p: *mut Json, o: *mut Json, key: *mut i8) -> *mut Json {
    if key.is_null() {
        return null_mut();
    }
    unsafe { SurfaceLookup::active(p).cabinet_setting(PlanRef::from_raw(o), CStr::from_ptr(key)) }
        .as_ptr()
        .cast_mut()
}

/// # Safety
/// The inputs are live, with a null or terminated slot. Keep the plan, owner
/// and active catalog unchanged while using the returned material name.
#[no_mangle]
pub unsafe extern "C" fn cabinet_material(p: *mut Json, o: *mut Json, key: *mut i8) -> *mut i8 {
    if key.is_null() {
        return c"".as_ptr().cast_mut();
    }
    unsafe { SurfaceLookup::active(p).cabinet(PlanRef::from_raw(o), CStr::from_ptr(key)) }
        .as_ptr()
        .cast_mut()
}

/// Resolve the placement dimensions before touching the target. The target
/// may already be a child of the drawing providing these defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectDimensions {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) depth: f64,
    pub(crate) elevation: f64,
}

impl ObjectDimensions {
    pub(crate) fn read(item: PlanRef) -> Self {
        Self {
            width: item.num(c"width"),
            height: item.num(c"height"),
            depth: item.num(c"depth"),
            elevation: item.num(c"elevation"),
        }
    }

    pub(crate) fn for_item(library: PlanRef, drawing: PlanRef, item: PlanRef) -> Option<Self> {
        let spec = cabinet_spec(library, item);
        if spec.is_null() {
            return None;
        }
        let mut size = Self::read(spec);
        let kind = spec.text(c"type");
        if kind == c"linen"
            || matches!(
                spec.text(c"family").to_bytes(),
                b"vanity" | b"partition" | b"shelf"
            )
        {
            return Some(size);
        }

        let family = family_of(spec);
        let defaults = library.field(c"cabinets").field(c"family").field(family);
        let dimension =
            |key: &CStr, min: f64| clamp(family_number(library, drawing, family, key), min, 600.);
        if spec.flag(c"standard") {
            size.width = dimension(c"width", 0.25);
        }
        if !matches!(kind.to_bytes(), b"corner" | b"wall-corner" | b"island")
            && (size.depth - defaults.num(c"depth")).abs() < 0.01
        {
            size.depth = dimension(c"depth", 1.);
        }
        let height = dimension(c"height", 1.);
        let bottom = dimension(c"bottom", 0.);
        if kind == c"wall-microwave" {
            size.elevation = fmax(0., bottom + height - size.height);
            return Some(size);
        }
        if (size.height - defaults.num(c"height")).abs() < 0.01
            || matches!(
                kind.to_bytes(),
                b"filler" | b"wall-glass" | b"wall-corner" | b"wall-open"
            )
        {
            size.height = height;
        }
        if family == c"wall" {
            size.elevation = bottom;
        }
        Some(size)
    }

    pub(crate) fn apply(self, mut row: PlanEdit) {
        row.set_number(c"width", self.width);
        row.set_number(c"height", self.height);
        row.set_number(c"depth", self.depth);
        row.set_number(c"elevation", self.elevation);
    }
}

/// # Safety
/// The scene catalog and plan are readable, and the item is writable
/// after reading the defaults. The item may belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn cabinet_size(p: *mut Json, o: *mut Json) {
    if o.is_null() {
        return;
    }
    let size = unsafe {
        ObjectDimensions::for_item(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    if let Some(size) = size {
        size.apply(unsafe { PlanEdit::from_raw(o) });
    }
}

// Only the ABI conversion fills the raw identity and text fields. Fixture
// calculations use numeric geometry and borrow their settings directly.
pub(crate) fn cabinet_shape(spec: PlanRef<'_>, item: PlanRef<'_>) -> Cabinet {
    let axis = rotate(v(1., 0.), item.num(c"rotation"));
    let props = item.field(c"props");
    let island = spec.is(c"family", c"island");
    let vanity = spec.is(c"family", c"vanity");
    let depth = clamp(item.num(c"depth"), 0.1, 100000.);
    Cabinet {
        center: item.xy(),
        u: if item.flag(c"mirrored") {
            mul(axis, -1.)
        } else {
            axis
        },
        d: perp(axis),
        width: clamp(item.num(c"width"), 0.1, 100000.),
        depth,
        height: clamp(item.num(c"height"), 0.1, 100000.),
        z: item.num(c"elevation"),
        wall: spec.is(c"family", c"wall"),
        island,
        vanity,
        filler: spec.is(c"type", c"filler"),
        top: (island || vanity || spec.is(c"family", c"base")) && props.option(c"countertop", true),
        seat: if island {
            clamp(props.number(c"seating", 12.), 0., fmax(0., depth - 12.))
        } else {
            0.
        },
        ..Default::default()
    }
}

pub(crate) fn cabinet_dimensions<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Cabinet {
    let spec = cabinet_spec(lookup.loaded, item);
    let mut c = cabinet_shape(spec, item);
    if spec.is_null() {
        return c;
    }
    let setting = |key: &CStr| lookup.cabinet_setting(item, key);
    if c.top {
        c.thick = clamp(setting(c"counterThickness").as_number(1.5), 0.25, 24.);
    }
    c.overhang = clamp(setting(c"overhang").as_number(1.), 0., 120.);
    if !c.wall && !spec.is(c"family", c"shelf") && !spec.is(c"type", c"fridge") {
        let kick = setting(c"toeKick");
        if kick.kind() == J_BOOL && kick.scalar_number() != 0. {
            c.toe = clamp(setting(c"toeHeight").as_number(4.), 0., c.height * 0.5);
            c.recess = clamp(setting(c"toeDepth").as_number(3.), 0., c.depth * 0.5);
        }
    }
    c
}

pub(crate) fn cabinet_data<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Cabinet {
    let spec = cabinet_spec(lookup.loaded, item);
    let mut c = cabinet_dimensions(lookup, item);
    c.owner = item.as_ptr().cast_mut();
    c.kind = spec.as_ptr().cast_mut();
    c.props = item.field(c"props").as_ptr().cast_mut();
    c.family = spec.text(c"family").as_ptr().cast_mut();
    c.type_ = spec.text(c"type").as_ptr().cast_mut();
    c.defaults = family_of(spec).as_ptr().cast_mut();
    c
}

/// # Safety
/// The plan, item and active catalog must be live. The returned native
/// record borrows its identity and labels from those trees.
#[no_mangle]
pub unsafe extern "C" fn cabinet(p: *mut Json, o: *mut Json) -> Cabinet {
    // SAFETY: the lookup only reads the supplied trees.
    unsafe { cabinet_data(SurfaceLookup::active(p), PlanRef::from_raw(o)) }
}

#[no_mangle]
pub extern "C" fn cabinet_xy(c: Cabinet, x: f64, y: f64) -> V {
    add(c.center, add(mul(c.u, x), mul(c.d, y)))
}

#[derive(Default)]
pub(crate) struct BasinLayout {
    bowls: [Basin; 2],
    count: usize,
}

impl BasinLayout {
    pub(crate) fn as_slice(&self) -> &[Basin] {
        &self.bowls[..self.count]
    }
    fn pair(double: bool, spacing: f64, bowl: impl Fn(f64, bool) -> Basin) -> Self {
        let mut layout = Self::default();
        if double {
            layout.bowls = [bowl(-spacing, true), bowl(spacing, false)];
            layout.count = 2;
        } else {
            layout.bowls[0] = bowl(0., true);
            layout.count = 1;
        }
        layout
    }
}

fn lay_out_basins(c: Cabinet, props: PlanRef<'_>, kind: &CStr) -> BasinLayout {
    if !c.top {
        return BasinLayout::default();
    }
    let w = c.width;
    let d = c.depth * 0.5;
    let faucet = props.option(c"faucet", true);
    if c.island && props.is(c"fixture", c"cooktop") {
        let top = Basin {
            center: v(0., c.seat * 0.5),
            w: fmin(30., w - 8.),
            d: fmin(21., c.depth - c.seat - 2.),
            cooktop: true,
            ..Default::default()
        };
        return BasinLayout {
            bowls: [top, Basin::default()],
            count: usize::from(top.w > 1. && top.d > 1.),
        };
    }
    if c.vanity {
        if props.is(c"vanitySink", c"none") {
            return BasinLayout::default();
        }
        let double = kind == c"vanity-double";
        let space = if double { w * 0.5 - 4. } else { w - 6. };
        if space < 3. || c.depth < 9. {
            return BasinLayout::default();
        }
        let vessel = props.is(c"vanitySink", c"vessel");
        let integrated = props.is(c"vanitySink", c"integrated");
        let width = fmin(
            if vessel {
                16.
            } else if integrated {
                18.
            } else {
                17.
            },
            space,
        );
        let depth = if vessel {
            width
        } else {
            fmin(if integrated { 13. } else { 14. }, c.depth - 7.)
        };
        let y = d - if vessel { 4. } else { 3. } - depth * 0.5;
        let tap = fmax(-d + 1.5, y - depth * 0.5 - if vessel { 2. } else { 2.25 });
        return BasinLayout::pair(double, w * 0.25 + 1., |x, _| Basin {
            center: v(x, y),
            faucet: v(x, tap),
            w: width,
            d: depth,
            r: if vessel { width * 0.5 } else { 3. },
            depth: if vessel { 5.5 } else { 6. },
            oval: !integrated,
            show_faucet: faucet,
            vessel,
            ..Default::default()
        });
    }
    if kind != c"sink" && !(c.island && props.is(c"fixture", c"sink")) {
        return BasinLayout::default();
    }
    let style = match props.text(c"sink").to_bytes() {
        b"" | b"none" | b"farmhouse" if c.island => c"undermount",
        b"" => c"double",
        b"none" => return BasinLayout::default(),
        _ => props.text(c"sink"),
    };
    let apron = style == c"farmhouse";
    let double = style == c"double";
    let mut width = fmin(
        if apron || double { 33. } else { 30. },
        w - if apron { 4. } else { 6. },
    );
    let depth = fmin(
        if apron { 19. } else { 16. },
        c.depth - c.seat - if apron { 4. } else { 8. },
    );
    if double {
        width = (width - 2.) * 0.5;
    }
    if width < 1. || depth < 1. {
        return BasinLayout::default();
    }
    let y = d - if apron { 0. } else { 3. } - depth * 0.5;
    let tap = fmax(-d + c.seat + 1.5, y - depth * 0.5 - 2.5);
    BasinLayout::pair(double, width * 0.5 + 1., |x, first| Basin {
        center: v(x, y),
        faucet: v(0., tap),
        w: width,
        d: depth,
        r: if apron || style == c"undermount" {
            1.
        } else {
            1.5
        },
        depth: if apron { 10. } else { 9. },
        show_faucet: faucet && first,
        apron,
        ..Default::default()
    })
}

pub(crate) fn fixture_basins(spec: PlanRef<'_>, item: PlanRef<'_>) -> BasinLayout {
    lay_out_basins(
        cabinet_shape(spec, item),
        item.field(c"props"),
        spec.text(c"type"),
    )
}

/// # Safety
/// The properties and type in the legacy cabinet must be live for this
/// read. The returned layout contains values, with no borrowed pointers.
pub(crate) unsafe fn cabinet_bowls(c: Cabinet) -> BasinLayout {
    if !c.top {
        return BasinLayout::default();
    }
    // SAFETY: both fields are read before returning the independent layout.
    let kind = if c.type_.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(c.type_) }
    };
    lay_out_basins(c, unsafe { PlanRef::from_raw(c.props) }, kind)
}

/// # Safety
/// The cabinet's borrowed fields must be readable. The caller provides
/// writable storage for up to two basins, separate from those fields.
#[no_mangle]
pub unsafe extern "C" fn cabinet_basins(c: Cabinet, out: *mut Basin) -> i32 {
    if out.is_null() {
        return 0;
    }
    // The native API writes the attempted cooktop dimensions even if the
    // top is too small. Only usable bowls appear in the Rust slice.
    let layout = unsafe { cabinet_bowls(c) };
    let written = layout.count.max(usize::from(layout.bowls[0].cooktop));
    // SAFETY: the layout owns both initialized slots and cannot overlap out.
    unsafe { std::ptr::copy_nonoverlapping(layout.bowls.as_ptr(), out, written) };
    layout.count as i32
}

#[no_mangle]
pub extern "C" fn basin_outline(c: Cabinet, b: Basin, grow: f64) -> *mut Json {
    basin_ring(c, b, grow).into_raw()
}

pub(crate) fn basin_ring(c: Cabinet, b: Basin, grow: f64) -> json::Owned {
    let hw = b.w * 0.5 + grow;
    let hd = b.d * 0.5 + grow;
    if hw <= 0. || hd <= 0. {
        return json::Owned::empty_array();
    }
    let radius = clamp(b.r + grow, 0., fmin(hw, hd) - 0.001);
    let steps: i32 = if radius > 0.05 { 4 } else { 1 };
    let n = if b.oval { 24 } else { 4 * steps };
    let mut ring = owned_ring((0..n).map(|i| {
        let (x, y) = if b.oval {
            let a = f64::from(i) * std::f64::consts::PI / 12.;
            (hw * cos(a), hd * sin(a))
        } else {
            let k = i / steps;
            let a = (f64::from(k) - 1. + f64::from(i % steps) / f64::from((steps - 1).max(1)))
                * std::f64::consts::PI
                * 0.5;
            (
                (if k < 2 { 1. } else { -1. }) * (hw - radius) + radius * cos(a),
                (if k == 0 || k == 3 { -1. } else { 1. }) * (hd - radius) + radius * sin(a),
            )
        };
        cabinet_xy(c, b.center.x + x, b.center.y + y)
    }));
    normalize_ring(ring.edit());
    ring
}

impl Footprint {
    pub(crate) fn corners(&self) -> &[V] {
        self.pt.get(..self.n as usize).unwrap_or_default()
    }
}

/// Work with local coordinates and edge classifications together. The
/// native cabinet's borrowed pointer fields are never inspected here.
fn cabinet_footprint(c: Cabinet, kind: &CStr, props: PlanRef<'_>, counter: bool) -> Footprint {
    let w = c.width * 0.5;
    let d = c.depth * 0.5;
    let mut f = Footprint::default();
    let mut corner = |x, y, side| {
        let index = f.n as usize;
        f.pt[index] = cabinet_xy(c, x, y);
        f.edge[index] = side;
        f.n += 1;
    };
    corner(-w, -d, CAB_BACK);
    corner(w, -d, CAB_SIDE);
    match kind.to_bytes() {
        b"corner" if !props.is(c"cornerType", c"blind") && w > 3. && d > 3. => {
            let l = fmin(24., fmin(c.width, c.depth) - 6.);
            corner(w, l - d, CAB_FRONT);
            corner(l - w, l - d, CAB_FRONT);
            corner(l - w, d, CAB_SIDE);
            corner(-w, d, CAB_BACK);
        }
        b"wall-corner" => {
            let l = fmin(12., fmin(w, d));
            corner(w, l - d, CAB_FRONT);
            corner(l - w, d, CAB_SIDE);
            corner(-w, d, CAB_BACK);
        }
        b"end" => {
            let cut = clamp(c.depth - 3., 0.1, fmin(c.width, c.depth));
            corner(w, d - cut, CAB_FRONT);
            if c.width > cut + 0.01 {
                corner(w - cut, d, CAB_FRONT);
                corner(-w, d, CAB_SIDE);
            } else {
                corner(w - cut, d, CAB_SIDE);
            }
        }
        b"shelf-end" => {
            f.n = 1;
            for i in 0..=10 {
                let a = (f64::from(i) * std::f64::consts::PI) / 20.;
                let x = -w + c.width * cos(a);
                let y = -d + c.depth * sin(a);
                let j = f.n as usize;
                f.pt[j] = cabinet_xy(c, x, y);
                f.edge[j] = if i == 10 { CAB_SIDE } else { CAB_FRONT };
                f.n += 1;
            }
        }
        _ => {
            corner(w, d, CAB_FRONT);
            if counter {
                let bowls = lay_out_basins(c, props, kind);
                if let Some(b) = bowls.as_slice().first().filter(|b| b.apron) {
                    let r = b.w * 0.5;
                    let y = d - b.d;
                    corner(r, d, CAB_CUT);
                    corner(r, y, CAB_CUT);
                    corner(-r, y, CAB_CUT);
                    corner(-r, d, CAB_FRONT);
                }
            }
            corner(-w, d, CAB_SIDE);
        }
    }
    if cross(c.u, c.d) < 0. {
        let len = f.n as usize;
        f.pt[..len].reverse();
        // The edge index follows the start of the edge, not its end.
        f.edge[..len].reverse();
        f.edge[..len].rotate_left(1);
    }
    f
}

pub(crate) fn cabinet_boundary<'a>(
    lookup: SurfaceLookup<'a>,
    item: PlanRef<'a>,
    counter: bool,
) -> Footprint {
    let spec = cabinet_spec(lookup.loaded, item);
    cabinet_footprint(
        cabinet_dimensions(lookup, item),
        spec.text(c"type"),
        item.field(c"props"),
        counter,
    )
}

/// # Safety
/// The native type name is terminated or null and properties are readable.
#[no_mangle]
pub unsafe extern "C" fn cabinet_outline(c: Cabinet, counter: bool) -> Footprint {
    let kind = if c.type_.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(c.type_) }
    };
    cabinet_footprint(c, kind, unsafe { PlanRef::from_raw(c.props) }, counter)
}

/// Borrow the catalog settings and the instance for geometry queries together.
/// Only the native adapter reads the pointer fields of a supplied Cabinet.
#[derive(Clone, Copy)]
pub(crate) struct CabinetUnit<'a> {
    pub(crate) lookup: SurfaceLookup<'a>,
    pub(crate) item: PlanRef<'a>,
    pub(crate) spec: PlanRef<'a>,
    pub(crate) props: PlanRef<'a>,
    pub(crate) kind: &'a CStr,
    pub(crate) body: Cabinet,
}

impl<'a> CabinetUnit<'a> {
    pub(crate) fn read(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Self {
        let spec = cabinet_spec(lookup.loaded, item);
        Self {
            lookup,
            item,
            spec,
            props: item.field(c"props"),
            kind: spec.text(c"type"),
            body: cabinet_dimensions(lookup, item),
        }
    }

    /// # Safety
    /// The supplied record borrows its item, catalog entry, property tree
    /// and terminated type name for the entire lookup.
    pub(crate) unsafe fn supplied(lookup: SurfaceLookup<'a>, body: Cabinet) -> Self {
        // SAFETY: optional fields come from the caller's live record.
        let (item, spec, props) = unsafe {
            (
                PlanRef::from_raw(body.owner),
                PlanRef::from_raw(body.kind),
                PlanRef::from_raw(body.props),
            )
        };
        let kind = if body.type_.is_null() {
            c""
        } else {
            unsafe { CStr::from_ptr(body.type_) }
        };
        Self {
            lookup,
            item,
            spec,
            props,
            kind,
            body,
        }
    }

    pub(crate) fn outline(self, counter: bool) -> Footprint {
        cabinet_footprint(self.body, self.kind, self.props, counter)
    }

    fn neighbors(self) -> impl Iterator<Item = PlanRef<'a>> {
        let id = self.item.id();
        let level = self.item.text(c"levelId");
        self.lookup
            .plan
            .field(c"objects")
            .children()
            .filter(move |&other| {
                !other.same_node(self.item)
                    && (id.is_empty() || !other.is(c"id", id))
                    && other.is(c"levelId", level)
            })
    }

    fn contacts(self) -> Vec<Contact<'a>> {
        let c = self.body;
        let mut blocks = Vec::new();
        let fridge = |item: PlanRef<'_>| {
            item.text(c"catalogId")
                .to_bytes()
                .windows(6)
                .any(|s| s == b"fridge")
        };
        let appliance = fridge(self.item);
        for item in self.neighbors() {
            if appliance && item.is(c"catalogId", c"cab-fridge")
                || self.kind == c"fridge" && fridge(item)
            {
                continue;
            }
            let other = Self::read(self.lookup, item);
            if tier_matches(c, other.body) {
                let align = !other.spec.is_null() && fabs(cross(c.u, other.body.u)) < 0.01;
                blocks.push(Contact::measure(
                    c,
                    other.outline(false).corners(),
                    Some(item),
                    align,
                ));
            }
        }
        let walls = self.lookup.plan.field(c"walls");
        let level = self.item.text(c"levelId");
        let joined = WallSet::all(walls);
        for wall in walls.children() {
            if wall.is(c"levelId", level) && !wall.is(c"kind", c"divider") {
                blocks.push(Contact::measure(c, &joined.outline(wall), None, false));
            }
        }
        blocks
    }

    fn can_fill(self) -> bool {
        !self.spec.is_null() && !self.body.island && filler_allowed(self.kind, self.props)
    }

    pub(crate) fn exposed(self) -> CabinetEnds {
        let c = self.body;
        let mut ends = CabinetEnds {
            left: true,
            right: true,
        };
        let half = c.width * 0.5;
        let fill = self
            .lookup
            .plan
            .settings()
            .field(c"cabinets")
            .option(c"autoFillers", true)
            && self.can_fill();
        for b in self.contacts() {
            if !ends.left && !ends.right {
                break;
            }
            if !b.in_band(c) {
                continue;
            }
            let left = -half - b.right;
            let right = b.left - half;
            if fmin(fabs(left), fabs(right)) > 3.001 {
                continue;
            }
            if fabs(left) <= 0.3 {
                ends.left = false;
            }
            if fabs(right) <= 0.3 {
                ends.right = false;
            }
            if !fill {
                continue;
            }
            let (along, across) = if let Some(row) = b.item {
                let other = Self::read(self.lookup, row);
                let body = other.body;
                if !other.can_fill()
                    || body.wall != c.wall
                    || fabs(body.z - c.z) > 0.1
                    || fabs(body.height - c.height) > 0.1
                {
                    continue;
                }
                let along = dot(c.d, body.d);
                if fabs(along) >= 0.0001 && (along < 0.9999 || fabs(b.front - c.depth * 0.5) > 0.5)
                {
                    continue;
                }
                (along, dot(c.u, body.d))
            } else {
                (0., 0.)
            };
            if left > 0.3 && left <= 3.001 && (b.wall() || along > 0.9999 || across > 0.) {
                ends.left = false;
            }
            if right > 0.3 && right <= 3.001 && (b.wall() || along > 0.9999 || across < 0.) {
                ends.right = false;
            }
        }
        ends
    }

    pub(crate) fn blind(self) -> V {
        let c = self.body;
        let mut widths = V::default();
        if !self
            .lookup
            .plan
            .settings()
            .field(c"cabinets")
            .option(c"autoBlind", true)
            || self.spec.is_null()
            || c.island
            || c.filler
            || matches!(
                self.kind.to_bytes(),
                b"oven" | b"fridge" | b"corner" | b"wall-corner" | b"shelf" | b"partition"
            )
        {
            return widths;
        }
        let half = c.width * 0.5;
        for item in self.neighbors() {
            if cabinet_spec(self.lookup.loaded, item).is_null() {
                continue;
            }
            let other = Self::read(self.lookup, item);
            let b = other.body;
            if c.wall != b.wall || !tier_matches(c, b) || fabs(dot(c.u, b.u)) > 0.01 || b.island {
                continue;
            }
            let edge = Contact::measure(c, other.outline(false).corners(), Some(item), false);
            let gap = edge.back - c.depth * 0.5;
            if gap < -0.25 || gap > 3.01 || fmin(half, edge.right) - fmax(-half, edge.left) < 1. {
                continue;
            }
            if edge.left <= -half + 0.5 {
                widths.x = fmax(widths.x, edge.right + half);
            } else if edge.right >= half - 0.5 {
                widths.y = fmax(widths.y, half - edge.left);
            }
        }
        widths.x = clamp(widths.x, 0., c.width);
        widths.y = clamp(widths.y, 0., c.width - widths.x);
        widths
    }
}

pub(crate) fn filler_allowed(kind: &CStr, props: PlanRef<'_>) -> bool {
    !matches!(
        kind.to_bytes(),
        b"corner" | b"wall-corner" | b"shelf-end" | b"end" | b"shelf" | b"partition"
    ) && !props.flag(c"noAutoFillers")
}

/// The projection of one neighbor into a cabinet's local axes. A wall
/// has no object settings. Contact rows never outlive the source plan.
#[derive(Clone, Copy)]
struct Contact<'a> {
    left: f64,
    right: f64,
    back: f64,
    front: f64,
    item: Option<PlanRef<'a>>,
    align: bool,
}

impl<'a> Contact<'a> {
    fn measure(c: Cabinet, points: &[V], item: Option<PlanRef<'a>>, align: bool) -> Self {
        let mut contact = Self {
            left: f64::INFINITY,
            right: f64::NEG_INFINITY,
            back: f64::INFINITY,
            front: f64::NEG_INFINITY,
            item,
            align,
        };
        for &point in points {
            let local = sub(point, c.center);
            let x = dot(local, c.u);
            let y = dot(local, c.d);
            contact.left = fmin(x, contact.left);
            contact.right = fmax(x, contact.right);
            contact.back = fmin(y, contact.back);
            contact.front = fmax(y, contact.front);
        }
        contact
    }

    fn wall(self) -> bool {
        self.item.is_none()
    }

    fn in_band(self, c: Cabinet) -> bool {
        fmin(c.depth * 0.5, self.front) - fmax(-c.depth * 0.5, self.back) > 1.
    }
}

fn tier_matches(a: Cabinet, b: Cabinet) -> bool {
    fmin(a.z + a.height + a.thick, b.z + b.height + b.thick) - fmax(a.z, b.z) > 1.
}

fn overlaps(c: Cabinet, blocks: &[Contact<'_>], dx: f64) -> bool {
    let half = c.width * 0.5;
    blocks
        .iter()
        .any(|b| b.in_band(c) && fmin(half + dx, b.right) - fmax(-half + dx, b.left) > 0.25)
}

pub(crate) fn appliance(item: PlanRef<'_>) -> bool {
    item.text(c"category")
        .to_bytes()
        .get(..10)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"Appliances"))
}

pub(crate) fn kitchen_object(library: PlanRef<'_>, row: PlanRef<'_>) -> bool {
    if !cabinet_spec(library, row).is_null() {
        return true;
    }
    let item = library.field(c"items").field(row.text(c"catalogId"));
    appliance(item) && !item.has(c"special") && !item.has(c"mount")
}

/// # Safety
/// The optional item is readable during the category lookup.
#[no_mangle]
pub unsafe extern "C" fn is_appliance(item: *mut Json) -> bool {
    appliance(unsafe { PlanRef::from_raw(item) })
}

/// # Safety
/// The active library and optional item are live.
#[no_mangle]
pub unsafe extern "C" fn kitchen_item(o: *mut Json) -> bool {
    unsafe {
        kitchen_object(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

pub(crate) struct KitchenMove {
    pub(crate) position: V,
    pub(crate) fits: bool,
}

impl CabinetUnit<'_> {
    pub(crate) fn dragged(
        mut self,
        prefs: PlanRef<'_>,
        mut delta: V,
        ctrl: bool,
        shift: bool,
        zoom: f64,
    ) -> KitchenMove {
        if !ctrl && prefs.option(c"gridSnaps", true) {
            let step = if plan_units(self.lookup.plan) >= MM {
                10. / 25.4
            } else {
                1.
            };
            let grid = clamp(prefs.number(c"grid", step), 0.001, 12000.);
            delta = v(round(delta.x / grid) * grid, round(delta.y / grid) * grid);
        }
        let target = add(self.item.xy(), delta);
        self.body.center = target;
        if ctrl || shift {
            return KitchenMove {
                position: target,
                fits: true,
            };
        }
        // A blocked preview still follows the requested point, but only a
        // successful adjustment may be applied to the saved item.
        let tolerance = clamp(10. / fmax(zoom, 0.05), 2., 8.);
        let fit = self.fit(target, tolerance, false);
        KitchenMove {
            position: fit.map_or(target, |value| value.center),
            fits: fit.is_some(),
        }
    }
}

pub(crate) fn selected_kitchen_move(
    lookup: SurfaceLookup<'_>,
    prefs: PlanRef<'_>,
    delta: V,
) -> Option<(i32, KitchenMove)> {
    let editor = app();
    if editor.selection_len() != 1 {
        return None;
    }
    let objects = lookup.plan.field(c"objects");
    let index = objects.child_index(editor.sel.get())?;
    let item = objects.at(index);
    if !kitchen_object(lookup.loaded, item) {
        return None;
    }
    let moved = CabinetUnit::read(lookup, item).dragged(
        prefs,
        delta,
        editor.drag_ctrl.get(),
        editor.drag_shift.get(),
        tool_zoom(),
    );
    Some((index, moved))
}

/// # Safety
/// The active plan and preferences are readable on this thread. The draft
/// must be writable after the read-only contact query finishes.
#[no_mangle]
pub unsafe extern "C" fn drag_kitchen_item(
    draft: *mut Json,
    delta: V,
    ctrl: bool,
    shift: bool,
) -> bool {
    if draft.is_null() || !editor_available() {
        return false;
    }
    let (lookup, row, prefs) = unsafe {
        (
            SurfaceLookup::active(plan()),
            PlanRef::from_raw(draft),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    let moved = CabinetUnit::read(lookup, row).dragged(prefs, delta, ctrl, shift, tool_zoom());
    // SAFETY: the move contains only position and fit, no owner borrow.
    unsafe { PlanEdit::from_raw(draft) }.set_xy(moved.position);
    moved.fits
}

#[test]
fn appliance_prefix_and_drag_modifiers_preserve_preview_behavior() {
    let lib=json::Owned::from_bytes(br#"{"items":{"ice":{"category":"APPLIANCES - cooling"},"tap":{"category":"appliances","mount":"wall"},"stove":{"category":"Appliances","special":true}}}"#).unwrap();
    let prefs = json::Owned::from_bytes(br#"{"grid":2.5}"#).unwrap();
    let mut draft = json::Owned::from_bytes(
        br#"{"catalogId":"ice","x":2,"y":4,"width":18,"depth":24,"height":36}"#,
    )
    .unwrap();
    assert!(kitchen_object(lib.view(), draft.view()));
    let plan = json::Owned::from_bytes(
        br#"{"objects":[{"id":"block","width":300,"height":35,"depth":60}]}"#,
    )
    .unwrap();
    let lookup = SurfaceLookup {
        plan: plan.view(),
        library: lib.view(),
        loaded: lib.view(),
    };
    let unit = CabinetUnit::read(lookup, draft.view());
    let drag = |ctrl, shift| unit.dragged(prefs.view(), v(4., -1.), ctrl, shift, 2.);
    let blocked = drag(false, false);
    assert!(!blocked.fits);
    assert_eq!((blocked.position.x, blocked.position.y), (7., 4.));
    assert!(drag(false, true).fits);
    assert_eq!(drag(false, true).position.x, 7.);
    let free = drag(true, false);
    assert!(free.fits);
    assert_eq!((free.position.x, free.position.y), (6., 3.));
    assert_eq!(draft.view().xy().x, 2.);
    for id in [c"tap", c"stove", c"unknown"] {
        draft.edit().set_text(c"catalogId", id);
        assert!(!kitchen_object(lib.view(), draft.view()));
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CabinetFit {
    center: V,
    width: Option<f64>,
}

impl CabinetFit {
    pub(crate) fn apply(self, mut item: PlanEdit<'_>) {
        if let Some(width) = self.width {
            item.set_number(c"width", width);
        }
        item.set_xy(self.center);
    }
}

fn rounded_point(pos: V) -> V {
    v(round(pos.x * 1000.) / 1000., round(pos.y * 1000.) / 1000.)
}

// Fit a new width only in a bounded gap containing the pointer. Preserve
// which end the pointer is nearest when rounding to the cabinet increment.
fn fit_gap(
    c: Cabinet,
    blocks: &[Contact<'_>],
    cursor: V,
    settings: PlanRef<'_>,
) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    let x = dot(sub(cursor, c.center), c.u);
    for &b in blocks {
        if !b.in_band(c) {
            continue;
        }
        if b.right <= x + 1e-6 {
            lo = fmax(lo, b.right);
        } else if b.left >= x - 1e-6 {
            hi = fmin(hi, b.left);
        } else {
            return None;
        }
    }
    if !(lo + hi).is_finite() {
        return None;
    }
    let step = clamp(settings.number(c"resizeIncrement", 3.), 0.0625, 120.);
    let available = if c.filler {
        hi - lo
    } else {
        floor((hi - lo + 1e-6) / step) * step
    };
    let width = fmin(c.width, available);
    let min = if c.filler {
        0.25
    } else {
        fmax(0.25, settings.number(c"minWidth", 9.))
    };
    if width < min {
        return None;
    }
    let dx = if width < c.width {
        if x - lo <= hi - x {
            lo + width * 0.5
        } else {
            hi - width * 0.5
        }
    } else {
        clamp(0., lo + width * 0.5, hi - width * 0.5)
    };
    Some((width, dx))
}

impl CabinetUnit<'_> {
    /// Compute the complete adjustment before editing an object, including
    /// when the object is itself a member of the drawing we are checking.
    pub(crate) fn fit(self, cursor: V, tolerance: f64, adjust_width: bool) -> Option<CabinetFit> {
        let mut c = self.body;
        let mut blocks = self.contacts();
        let half = c.width * 0.5;
        let mut seat = f64::INFINITY;
        for &b in &blocks {
            if !b.wall() || fmin(half, b.right) - fmax(-half, b.left) <= 1. {
                continue;
            }
            let shift = b.front + c.depth * 0.5;
            if fabs(shift) <= tolerance && fabs(shift) < fabs(seat) {
                seat = shift;
            }
        }
        if seat.is_finite() {
            c.center = add(c.center, mul(c.d, seat));
            for b in &mut blocks {
                b.front -= seat;
                b.back -= seat;
            }
        }

        let inside = overlaps(c, &blocks, 0.);
        let limit = tolerance + if inside { c.width } else { 0. };
        let mut side = None;
        for &b in &blocks {
            if !b.in_band(c) {
                continue;
            }
            for x in [b.left - half, b.right + half] {
                if fabs(x) > limit
                    || side.is_some_and(|dx| fabs(x) >= fabs(dx))
                    || overlaps(c, &blocks, x)
                {
                    continue;
                }
                side = Some(x);
            }
        }
        let (dx, width) = if inside && side.is_none() {
            if !adjust_width || self.spec.is_null() {
                return None;
            }
            let settings = self.lookup.plan.settings().field(c"cabinets");
            let (width, dx) = fit_gap(c, &blocks, cursor, settings)?;
            c.width = width;
            if overlaps(c, &blocks, dx) {
                return None;
            }
            (dx, Some(width))
        } else {
            (side.unwrap_or(0.), None)
        };

        let mut depth = None;
        let (left, right) = (dx - c.width * 0.5, dx + c.width * 0.5);
        for &b in &blocks {
            if b.wall() {
                if fmin(right, b.right) - fmax(left, b.left) <= 1. {
                    continue;
                }
            } else if !b.align || fabs(b.left - right) > 0.05 && fabs(b.right - left) > 0.05 {
                continue;
            }
            let back = if b.wall() { b.front } else { b.back };
            let options = [back + c.depth * 0.5, b.front - c.depth * 0.5];
            for &y in &options[..if b.wall() { 1 } else { 2 }] {
                if fabs(y) > tolerance || depth.is_some_and(|dy| fabs(y) >= fabs(dy)) {
                    continue;
                }
                depth = Some(y);
            }
        }
        Some(CabinetFit {
            center: rounded_point(cabinet_xy(c, dx, depth.unwrap_or(0.))),
            width,
        })
    }
}

/// # Safety
/// The plan and catalog are readable. The item can be part of the plan
/// but must be writable after the read-only fit completes.
#[no_mangle]
pub unsafe extern "C" fn cabinet_fit(
    p: *mut Json,
    o: *mut Json,
    cursor: V,
    tolerance: f64,
    adjust_width: bool,
) -> bool {
    if o.is_null() {
        return false;
    }
    // SAFETY: no plan or neighbor borrows are retained in the adjustment.
    let unit = unsafe { CabinetUnit::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    let Some(fit) = unit.fit(cursor, tolerance, adjust_width) else {
        return false;
    };
    fit.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

/// # Safety
/// The current catalog, drawing and cabinet's borrowed fields are live.
#[no_mangle]
pub unsafe extern "C" fn exposed_ends(p: *mut Json, c: Cabinet) -> CabinetEnds {
    unsafe { CabinetUnit::supplied(SurfaceLookup::active(p), c) }.exposed()
}

/// # Safety
/// The current catalog, drawing and cabinet's borrowed fields are live.
#[no_mangle]
pub unsafe extern "C" fn blind_widths(p: *mut Json, c: Cabinet) -> V {
    unsafe { CabinetUnit::supplied(SurfaceLookup::active(p), c) }.blind()
}

impl PlacementContext<'_> {
    fn cabinet_at(self, item: PlanRef<'_>, cursor: V, wall: PlanRef<'_>) -> PlacementDraft {
        let mut draft = json::Owned::empty_object();
        let mut edit = draft.edit();
        edit.set_text(c"levelId", self.floor.id());
        edit.set_text(c"catalogId", item.id());
        if let Some(defaults) = item.field(c"defaultProps").duplicate() {
            edit.replace(c"props", defaults);
        }
        edit.field(c"props").unset(c"_place");
        if let Some(size) =
            ObjectDimensions::for_item(self.lookup.loaded, self.lookup.plan, edit.view())
        {
            size.apply(edit.reborrow());
        }
        if self.options.has(c"width") {
            edit.set_number(c"width", clamp(self.options.num(c"width"), 0.25, 600.));
        }
        let mut angle = self.angle;
        let mut point = cursor;
        if !wall.is_null() && !edit.view().is(c"catalogId", c"cab-island") && !self.free {
            let mut normal = perp(unit(wall.direction()));
            let on = closest(cursor, wall.point(c"a"), wall.point(c"b"));
            if dot(normal, sub(cursor, on)) < 0. {
                normal = mul(normal, -1.);
            }
            let depth = fabs(cos(angle)) * edit.view().num(c"depth")
                + fabs(sin(angle)) * edit.view().num(c"width");
            point = add(on, mul(normal, (wall.num(c"thickness") + depth) * 0.5));
            angle += atan2(-normal.x, normal.y);
        } else if !self.free {
            point = v(round(point.x), round(point.y));
        }
        edit.set_xy(point);
        edit.set_number(c"rotation", angle);
        let fits = if self.free {
            true
        } else {
            let tolerance = clamp(12. / fmax(0.05, self.zoom), 3., 10.);
            let fit = CabinetUnit::read(self.lookup, edit.view()).fit(cursor, tolerance, true);
            if let Some(fit) = fit {
                fit.apply(edit.reborrow());
                true
            } else {
                false
            }
        };
        if fits
            && matches!(
                edit.view().text(c"catalogId").to_bytes(),
                b"cab-corner-base" | b"cab-wall-corner" | b"cab-end-base" | b"cab-shelf-end"
            )
        {
            let unit = CabinetUnit::read(self.lookup, edit.view());
            let corner = unit.kind.to_bytes().windows(6).any(|s| s == b"corner");
            let c = unit.body;
            let mirror = unit
                .contacts()
                .iter()
                .any(|b| b.in_band(c) && corner == b.wall() && fabs(b.left - c.width * 0.5) < 0.5);
            if mirror {
                edit.set_flag(c"mirrored", true);
            }
        }
        PlacementDraft { row: draft, fits }
    }

    pub(crate) fn cabinet(self, item: PlanRef<'_>, cursor: V) -> Option<PlacementDraft> {
        if cabinet_spec(self.lookup.loaded, item).is_null() {
            return None;
        }
        let wall = self.wall(cursor, item.num(c"depth") * 0.5 + 6.);
        let straight = self.cabinet_at(item, cursor, wall);
        let upper = item.is(c"id", c"cab-wall");
        if wall.is_null()
            || !upper && !item.is(c"id", c"cab-base")
            || self.options.has(c"width")
            || self.free
        {
            return Some(straight);
        }
        let walls = self.lookup.plan.field(c"walls");
        let direction = unit(wall.direction());
        let range = if upper { 16. } else { 23. };
        let key = if upper {
            c"cab-wall-corner"
        } else {
            c"cab-corner-base"
        };
        let mut candidate = None;
        for other in walls.children() {
            if other.same_node(wall)
                || !other.is(c"levelId", self.floor.id())
                || other.is(c"kind", c"divider")
                || fabs(dot(direction, unit(other.direction()))) > 0.02
                || dist(
                    cursor,
                    closest(cursor, other.point(c"a"), other.point(c"b")),
                ) > range
            {
                continue;
            }
            // Every candidate wall uses the same draft against the main wall.
            let corner = candidate.get_or_insert_with(|| {
                self.cabinet_at(self.lookup.loaded.field(c"items").field(key), cursor, wall)
            });
            if !corner.fits {
                break;
            }
            let body = cabinet_dimensions(self.lookup, corner.row.view());
            let edge = Contact::measure(body, &WallSet::all(walls).outline(other), None, false);
            if fabs(edge.left - body.width * 0.5) < 0.5 || fabs(edge.right + body.width * 0.5) < 0.5
            {
                return candidate;
            }
        }
        Some(straight)
    }
}

/// # Safety
/// The item and active placement inputs stay readable during the query.
/// A non-null status output is writable. The caller owns the returned root.
#[no_mangle]
pub unsafe extern "C" fn cabinet_preview(item: *mut Json, cursor: V, ok: *mut bool) -> *mut Json {
    let draft = if editor_available() {
        unsafe { PlacementContext::active().cabinet(PlanRef::from_raw(item), cursor) }
    } else {
        None
    };
    if !ok.is_null() {
        // SAFETY: the output is independent of the borrowed inputs.
        unsafe { ok.write(draft.as_ref().is_some_and(|value| value.fits)) };
    }
    draft.map_or(null_mut(), |value| value.row.into_raw())
}

unsafe fn migrate_cabinet_settings(p: *mut Json) {
    let options: *mut Json = cfg(p);
    if options.is_null() {
        return;
    }
    if (*options).kind != OBJECT {
        unset(settings(p), c"cabinets".as_ptr().cast_mut());
        return;
    }
    let families: [*mut i8; 3] = [
        c"base".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
        c"tall".as_ptr().cast_mut(),
    ];
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CabinetsRecord615 {
        pub key: *mut i8,
        pub families: u32,
    }
    let legacy: [CabinetsRecord615; 8] = [
        CabinetsRecord615 {
            key: c"doorStyle".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"hardware".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"mat".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"toeKick".as_ptr().cast_mut(),
            families: 5u32,
        },
        CabinetsRecord615 {
            key: c"crown".as_ptr().cast_mut(),
            families: 6u32,
        },
        CabinetsRecord615 {
            key: c"backsplash".as_ptr().cast_mut(),
            families: 1u32,
        },
        CabinetsRecord615 {
            key: c"counterThickness".as_ptr().cast_mut(),
            families: 1u32,
        },
        CabinetsRecord615 {
            key: c"overhang".as_ptr().cast_mut(),
            families: 1u32,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let family: *mut Json = get(options, families[i as usize]);
                if !family.is_null() && (*family).kind != OBJECT {
                    unset(options, families[i as usize]);
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle2: while (j
            < ((size_of::<[CabinetsRecord615; 8]>() / size_of::<CabinetsRecord615>()) as i32))
        {
            {
                let key: *mut i8 = legacy[j as usize].key;
                let value: *mut Json = get(options, key);
                if value.is_null() {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32))
                    {
                        {
                            if ((legacy[j as usize].families & (1u32 << i)) == 0) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let family: *mut Json = ensure(options, families[i as usize], OBJECT);
                            if strcmp(key, c"mat".as_ptr().cast_mut()) == 0
                                && (*value).kind == OBJECT
                            {
                                let combined: *mut Json = copy(value);
                                merge_fields(combined, get(family, key));
                                put(family, key, combined);
                            } else if get(family, key).is_null() && (*value).kind != NIL {
                                put(family, key, copy(value));
                            }
                        }
                        i += 1;
                    }
                }
                unset(options, key);
            }
            j += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cabinets(p: *mut Json) {
    migrate_cabinet_settings(p);
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if cabinet_type(o).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if flag(props, c"_place".as_ptr().cast_mut()) {
                    unset(props, c"_place".as_ptr().cast_mut());
                    cabinet_fit(p, o, xy(o), 4.0f64, true);
                }
                let face: *mut Json = get(props, c"face".as_ptr().cast_mut());
                if !face.is_null() && (*face).kind != ARRAY {
                    unset(props, c"face".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let groups: [*mut i8; 2] = [
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let a: *mut Json = get(p, groups[k as usize]);
                {
                    let mut i: i32 = count(a) - 1;
                    while i >= 0 {
                        {
                            let o: *mut Json = at(a, i);
                            if find_id(
                                get(p, c"levels".as_ptr().cast_mut()),
                                text(o, c"levelId".as_ptr().cast_mut()),
                            )
                            .is_null()
                                || (k == 0 && count(get(o, c"pts".as_ptr().cast_mut())) < 3)
                            {
                                remove_at(a, i);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
}

const FACE_ROWS: usize = 32;

fn adjustable_front(kind: &CStr) -> bool {
    matches!(
        kind.to_bytes(),
        b"base"
            | b"drawer"
            | b"sink"
            | b"wall"
            | b"wall-glass"
            | b"pantry"
            | b"linen"
            | b"vanity"
            | b"vanity-double"
            | b"island"
            | b"oven"
    )
}

// A 600 inch island can have 17 sections, each with two top drawers.
fn face_cells(c: Cabinet, r: PlanRef<'_>) -> i32 {
    clamp(
        round(r.number(c"n", 1.)),
        1.,
        if c.island { 36. } else { 6. },
    ) as i32
}

#[derive(Clone, Copy)]
struct FrontRow<'a> {
    kind: &'a CStr,
    style: &'a CStr,
    height: f64,
    cells: i32,
    left: Option<bool>,
}

impl<'a> FrontRow<'a> {
    fn read(body: Cabinet, row: PlanRef<'a>) -> Self {
        Self {
            kind: row.text(c"type"),
            style: row.text(c"style"),
            height: row.num(c"h"),
            cells: face_cells(body, row),
            left: row.has(c"hinge").then(|| row.is(c"hinge", c"left")),
        }
    }

    fn plain(kind: &'static CStr, height: f64) -> Self {
        Self {
            kind,
            height,
            style: c"",
            cells: 1,
            left: None,
        }
    }
}

fn drawer_stack(n: i32, height: f64) -> Vec<FrontRow<'static>> {
    let top = fmin(6.5, height / f64::from(n.max(1)));
    let rest = height - top;
    let drawer = |height| FrontRow::plain(c"drawer", height);
    let mut rows = match n {
        2 => vec![drawer(height * 0.5)],
        3 => vec![drawer(top), drawer(fmin(11., rest * 0.5))],
        4 => vec![drawer(top), drawer(rest * 0.28), drawer(rest * 0.33)],
        _ => Vec::new(),
    };
    rows.push(drawer(0.));
    rows
}

fn fit_row_heights(heights: &mut [f64], span: f64) {
    if heights.is_empty() {
        return;
    }
    let mut fixed = 0.;
    let mut flexible = 0;
    let n = heights.len();
    for (i, value) in heights.iter_mut().enumerate() {
        *value = clamp(*value, 0., 10000.);
        if i + 1 == n && flexible == 0 {
            *value = 0.;
        }
        if *value != 0. {
            fixed += *value;
        } else {
            flexible += 1;
        }
    }
    let minimum = fmin(1., span / n as f64);
    let count = f64::from(flexible);
    let fit = if fixed > 0. {
        clamp((span - minimum * count) / fixed, 0., 1.)
    } else {
        1.
    };
    let remaining = (span - fixed * fit) / count;
    for height in heights {
        *height = if *height != 0. {
            *height * fit
        } else {
            remaining
        };
    }
}

impl<'a> CabinetUnit<'a> {
    fn door_count(self, width: f64) -> i32 {
        let count = clamp(self.props.num(c"doors"), 0., 2.) as i32;
        if count != 0 {
            return count;
        }
        let settings = self.lookup.plan.settings().field(c"cabinets");
        if width - 1.5 <= settings.number(c"autoDoorThreshold", 24.) + 1e-6 {
            1
        } else {
            2
        }
    }

    fn drawer_count(self) -> i32 {
        let initial = if self.kind == c"drawer" {
            3.
        } else if self.kind == c"base" || self.body.island || self.kind == c"corner" {
            1.
        } else {
            0.
        };
        clamp(round(self.props.number(c"drawers", initial)), 0., 4.) as i32
    }

    pub(crate) fn setting(self, name: &CStr) -> PlanRef<'a> {
        self.lookup.cabinet_setting(self.item, name)
    }

    fn top_drawer(self, width: f64, height: f64) -> FrontRow<'static> {
        let mut drawer = FrontRow::plain(c"drawer", fmin(6., height / 3.));
        if width >= 30. && self.door_count(width) == 2 {
            drawer.cells = 2;
        }
        drawer
    }

    fn default_rows(self, width: f64, kind: &CStr) -> Vec<FrontRow<'static>> {
        let c = self.body;
        let h = c.height - c.toe;
        let row = FrontRow::plain;
        if c.filler {
            return vec![row(c"blank", 0.)];
        }
        if kind == c"drawer" {
            let n = if self.kind == c"vanity-double" || c.island {
                3
            } else {
                self.drawer_count()
            };
            return drawer_stack(n, h);
        }
        let apron = self.props.is(c"sink", c"farmhouse");
        if matches!(
            kind.to_bytes(),
            b"wall-open" | b"shelf" | b"partition" | b"shelf-end"
        ) || kind != c"oven" && !apron && self.setting(c"doorStyle").as_text() == c"open"
        {
            return Vec::new();
        }
        let mut rows = Vec::new();
        if kind == c"pantry" || kind == c"linen" {
            let linen = kind == c"linen";
            let upper = if linen {
                h - fmin(h * 0.4, 30.) - 6.
            } else {
                h - round(h * 0.56)
            };
            rows.push(row(c"door", upper));
            if linen {
                rows.push(row(c"drawer", 6.));
            }
        } else if kind == c"oven" {
            let drawer = fmin(10., h * 0.12);
            let oven = clamp((h - drawer - 12.) / 2., 12., 28.5);
            if h - drawer - 2. * oven > 4. {
                rows.push(row(c"door", h - drawer - 2. * oven));
            }
            rows.extend([
                row(c"appliance", oven),
                row(c"appliance", oven),
                row(c"drawer", 0.),
            ]);
            return rows;
        } else if kind == c"sink" || c.vanity {
            if !apron {
                rows.push(row(c"false-drawer", fmin(6., h / 3.)));
            }
        } else if kind == c"base" || kind == c"corner" || c.island {
            let n = self.drawer_count();
            if n == 1 {
                rows.push(self.top_drawer(width, h));
            } else if n > 1 {
                if h - 6.5 * f64::from(n) < 12. {
                    return drawer_stack(n, h);
                }
                rows.extend((0..n).map(|_| row(c"drawer", 6.5)));
            }
        }
        rows.push(row(c"door", 0.));
        rows
    }

    fn custom_rows(self) -> PlanRef<'a> {
        if adjustable_front(self.kind) {
            self.props.field(c"face")
        } else {
            PlanRef::empty()
        }
    }

    // Keep the original overall limits, including the automatic island
    // allowance and up to three sides copying the front.
    fn panel_limit(self) -> usize {
        let c = self.body;
        let custom = self.custom_rows();
        let base = if custom.count() > 0 {
            6 + custom
                .children()
                .take(FACE_ROWS)
                .map(|row| 2 * face_cells(c, row) as usize)
                .sum::<usize>()
        } else if c.island {
            6 * clamp(ceil(c.width / 36.) + 3., 4., 132.) as usize
        } else {
            16
        };
        let sides = self.props.field(c"sides");
        let copies = [c"back", c"left", c"right"]
            .into_iter()
            .filter(|key| sides.is(key, c"match-front"))
            .count();
        base * (1 + copies) + 3
    }

    pub(crate) fn panels(self) -> Vec<CabinetPanel<'a>> {
        self.panels_up_to(self.panel_limit())
    }

    fn panels_up_to(self, cap: usize) -> Vec<CabinetPanel<'a>> {
        if cap == 0
            || self.spec.is_null()
            || matches!(self.kind.to_bytes(), b"shelf" | b"partition" | b"shelf-end")
        {
            return Vec::new();
        }
        let door = self.setting(c"doorStyle").as_text();
        let mut drawer = self.setting(c"drawerStyle").as_text();
        if drawer.is_empty() || drawer == c"open" {
            drawer = if door == c"open" || door == c"glass" {
                c"shaker"
            } else {
                door
            };
        }
        let mut fronts = Fronts {
            cab: self,
            items: Vec::new(),
            cap,
            door,
            drawer,
        };
        fronts.layout();
        fronts.items
    }
}

/// A face borrows its style from a live setting or custom row. Its kind
/// is one of the static names understood by the plan, model and estimates.
#[derive(Clone, Copy)]
pub(crate) struct CabinetPanel<'a> {
    pub(crate) kind: &'static CStr,
    pub(crate) style: &'a CStr,
    pub(crate) a: V,
    pub(crate) b: V,
    pub(crate) bottom: f64,
    pub(crate) top: f64,
    pub(crate) row: i32,
    pub(crate) left: bool,
    pub(crate) low_pull: bool,
    pub(crate) outside: bool,
}

impl CabinetPanel<'_> {
    pub(crate) fn native(&self) -> CabinetFace {
        CabinetFace {
            kind: self.kind.as_ptr().cast_mut(),
            style: self.style.as_ptr().cast_mut(),
            a: self.a,
            b: self.b,
            bottom: self.bottom,
            top: self.top,
            row: self.row,
            left: self.left,
            low_pull: self.low_pull,
            outside: self.outside,
        }
    }
}

struct Fronts<'a> {
    cab: CabinetUnit<'a>,
    items: Vec<CabinetPanel<'a>>,
    cap: usize,
    door: &'a CStr,
    drawer: &'a CStr,
}

impl<'a> Fronts<'a> {
    fn panel(
        &mut self,
        kind: &'static CStr,
        [a, b]: [V; 2],
        [bottom, top]: [f64; 2],
        row: i32,
        left: bool,
        style: &'a CStr,
    ) {
        if self.items.len() >= self.cap || dist(a, b) < 0.01 || top <= bottom + 0.01 {
            return;
        }
        let style = if style.is_empty() || style == c"open" {
            if kind == c"drawer" || kind == c"false-drawer" {
                self.drawer
            } else {
                self.door
            }
        } else {
            style
        };
        self.items.push(CabinetPanel {
            kind,
            style,
            a,
            b,
            bottom,
            top,
            row,
            left,
            low_pull: self.cab.body.wall || bottom > 40.,
            outside: false,
        });
    }

    fn pair(&mut self, [left, right]: [V; 2], span: [f64; 2], row: i32, style: &'a CStr) {
        let mid = mul(add(left, right), 0.5);
        self.panel(c"door", [left, mid], span, row, true, style);
        self.panel(c"door", [mid, right], span, row, false, style);
    }

    fn rows(&mut self, rows: &[FrontRow<'a>], a: V, b: V, bottom: f64, mut top: f64) {
        let mut heights = [0.; FACE_ROWS];
        let heights = &mut heights[..rows.len().min(FACE_ROWS)];
        for (h, row) in heights.iter_mut().zip(rows) {
            *h = row.height;
        }
        fit_row_heights(heights, top - bottom);
        for ((i, row), &height) in (0..).zip(rows).zip(heights.iter()) {
            let low = top - height;
            let step = mul(sub(b, a), 1. / f64::from(row.cells));
            let auto = row.kind == c"door";
            let pair = row.kind == c"double-door" || auto && self.cab.door_count(length(step)) == 2;
            for j in 0..row.cells {
                if self.items.len() >= self.cap {
                    return;
                }
                let x = add(a, mul(step, f64::from(j)));
                let endpoints = [x, add(x, step)];
                if pair {
                    self.pair(endpoints, [low, top], i, row.style);
                    continue;
                }
                let left = row.kind == c"door-left"
                    || auto
                        && if row.cells > 1 && (j == 0 || j == row.cells - 1) {
                            j == 0
                        } else {
                            row.left
                                .unwrap_or_else(|| self.cab.props.is(c"hinge", c"left"))
                        };
                let kind = match row.kind.to_bytes() {
                    b"door" | b"door-left" | b"door-right" => c"door",
                    b"drawer" => c"drawer",
                    b"false-drawer" => c"false-drawer",
                    b"opening" => c"opening",
                    b"appliance" => c"appliance",
                    _ => c"panel",
                };
                self.panel(kind, endpoints, [low, top], i, left, row.style);
            }
            top = low;
        }
    }

    fn span(&mut self, start: f64, end: f64, kind: &CStr) {
        if end <= start + 0.1 {
            return;
        }
        let c = self.cab.body;
        let rows = self.cab.default_rows(end - start, kind);
        self.rows(
            &rows,
            cabinet_xy(c, start, c.depth * 0.5),
            cabinet_xy(c, end, c.depth * 0.5),
            c.toe,
            c.height,
        );
    }

    fn modules(&mut self, start: f64, end: f64) {
        let n = clamp(ceil((end - start) / 36. - 1e-6), 1., 64.) as i32;
        let dx = (end - start) / f64::from(n);
        for i in 0..n {
            self.span(
                start + dx * f64::from(i),
                start + dx * f64::from(i + 1),
                c"base",
            );
        }
    }

    fn corner(&mut self) {
        let unit = self.cab;
        let c = unit.body;
        let fp = unit.outline(false);
        let points = fp.corners();
        let n = points.len();
        let mirrored = cross(c.u, c.d) < 0.;
        let span = [c.toe, c.height];
        for e in 0..n {
            let i = if mirrored { (2 * n - 2 - e) % n } else { e };
            if fp.edge[i] != CAB_FRONT {
                continue;
            }
            let mut x = points[(i + 1) % n];
            let mut y = points[i];
            let row = if self.items.is_empty() { 0 } else { -1 };
            if self.cab.kind == c"corner" {
                let leg = fmin(24., fmin(c.width, c.depth) - 6.);
                let inner = cabinet_xy(c, leg - c.width * 0.5, leg - c.depth * 0.5);
                self.panel(
                    c"door",
                    [x, y],
                    span,
                    row,
                    dist(y, inner) < dist(x, inner),
                    c"",
                );
            } else if self.door != c"open" && self.cab.kind == c"wall-corner" {
                if self.cab.door_count(dist(x, y)) == 2 {
                    self.pair([x, y], span, row, c"");
                } else {
                    let left = self.cab.props.is(c"hinge", c"left") != mirrored;
                    self.panel(c"door", [x, y], span, row, left, c"");
                }
            } else if self.door != c"open" && dist(x, y) > 0.5 {
                let panel = fabs(dot(sub(x, y), c.d)) < 0.01;
                if !panel && n == 4 {
                    if mirrored {
                        y = add(y, mul(crate::unit(sub(x, y)), 0.75));
                    } else {
                        x = add(x, mul(crate::unit(sub(y, x)), 0.75));
                    }
                }
                self.panel(
                    if panel { c"panel" } else { c"door" },
                    [x, y],
                    span,
                    row,
                    !mirrored,
                    c"",
                );
            }
        }
    }

    fn sides(&mut self) {
        let sides = self.cab.props.field(c"sides");
        if sides.is_null() || !adjustable_front(self.cab.kind) {
            return;
        }
        let c = self.cab.body;
        let (w, d) = (c.width * 0.5, c.depth * 0.5);
        let back_l = cabinet_xy(c, -w, -d + c.seat);
        let back_r = cabinet_xy(c, w, -d + c.seat);
        let left = cabinet_xy(c, -w, d);
        let right = cabinet_xy(c, w, d);
        let front = self.items.len();
        let ends = self.cab.exposed();
        for (name, a, b, visible) in [
            (c"back", back_r, back_l, c.island),
            (c"left", back_l, left, ends.left),
            (c"right", right, back_r, ends.right),
        ] {
            let kind = sides.text(name);
            if kind == c"match-front" {
                let step = mul(sub(b, a), 1. / c.width);
                let project = |pos| add(a, mul(step, dot(sub(pos, left), c.u)));
                // Copy only the original front. Appending a side may grow
                // the vector, so no slice is retained across the push.
                for i in 0..front.min(self.cap - self.items.len()) {
                    let face = self.items[i];
                    self.items.push(CabinetPanel {
                        a: project(face.a),
                        b: project(face.b),
                        ..face
                    });
                }
            } else if kind == c"paneled" || kind == c"auto-paneled" && visible {
                self.panel(c"panel", [a, b], [c.toe, c.height], -1, false, self.door);
            }
        }
        for face in &mut self.items[front..] {
            face.outside = true;
        }
    }

    fn layout(&mut self) {
        let cab = self.cab;
        let c = cab.body;
        let (w, d) = (c.width * 0.5, c.depth * 0.5);
        let (a, b) = (cabinet_xy(c, -w, d), cabinet_xy(c, w, d));
        if (cab.kind == c"corner" && !cab.props.is(c"cornerType", c"blind"))
            || matches!(cab.kind.to_bytes(), b"wall-corner" | b"end")
        {
            self.corner();
            return;
        }
        if cab.kind == c"corner" {
            let leg = fmin(24., fmin(c.width, c.depth) - 6.);
            let panel = clamp(leg, 0., fmax(0., c.width - 9.));
            let split = add(a, mul(c.u, panel));
            self.panel(c"panel", [a, split], [c.toe, c.height], 0, false, c"slab");
            let rows = [
                cab.top_drawer(c.width - panel, c.height - c.toe),
                FrontRow {
                    left: Some(false),
                    ..FrontRow::plain(c"door", 0.)
                },
            ];
            self.rows(&rows, split, b, c.toe, c.height);
            return;
        }
        let custom = cab.custom_rows();
        if custom.count() == 0 && (c.island || cab.kind == c"vanity-double") {
            if self.door != c"open" {
                if !c.island {
                    let bank = fmin(w, clamp(c.width * 0.22, 12., 18.) * 0.5);
                    self.span(-w, -bank, c"vanity");
                    self.span(-bank, bank, c"drawer");
                    self.span(bank, w, c"vanity");
                } else if matches!(cab.props.text(c"fixture").to_bytes(), b"sink" | b"cooktop") {
                    let half = fmin(18., w);
                    self.modules(-w, -half);
                    self.span(
                        -half,
                        half,
                        if cab.props.is(c"fixture", c"sink") {
                            c"sink"
                        } else {
                            c"drawer"
                        },
                    );
                    self.modules(half, w);
                } else {
                    self.modules(-w, w);
                }
            }
        } else {
            self.front(a, b, custom);
        }
        self.sides();
    }

    fn front(&mut self, mut a: V, mut b: V, custom: PlanRef<'a>) {
        let cab = self.cab;
        let c = cab.body;
        let mut h = c.height;
        let blind = cab.blind();
        if blind.x > 0.1 {
            let x = add(a, mul(c.u, blind.x));
            self.panel(c"panel", [a, x], [c.toe, h], -1, false, c"slab");
            a = x;
        }
        if blind.y > 0.1 {
            let x = sub(b, mul(c.u, blind.y));
            self.panel(c"panel", [x, b], [c.toe, h], -1, false, c"slab");
            b = x;
        }
        if let Some(bowl) = cab.basins().as_slice().first().filter(|b| b.apron) {
            let half = bowl.w * 0.5;
            let x = cabinet_xy(c, -half, c.depth * 0.5);
            let y = cabinet_xy(c, half, c.depth * 0.5);
            let span = [h - 9., h];
            self.panel(c"apron", [x, y], span, -1, false, c"");
            self.panel(c"false-drawer", [a, x], span, -1, false, c"");
            self.panel(c"false-drawer", [y, b], span, -1, false, c"");
            h -= 9.;
        }
        let mut bottom = c.toe;
        if cab.kind == c"fridge" {
            let side = clamp(
                cab.props.number(c"panel", 1.5),
                0.5,
                fmin(3., c.width * 0.5 * 0.5),
            );
            bottom = fmax(0., h - clamp(h - 66., 12., 18.));
            a = add(a, mul(c.u, side));
            b = sub(b, mul(c.u, side));
        }
        let rows = if custom.count() > 0 {
            custom
                .children()
                .take(FACE_ROWS)
                .map(|row| FrontRow::read(c, row))
                .collect()
        } else {
            cab.default_rows(dist(a, b), cab.kind)
        };
        self.rows(&rows, a, b, bottom, h);
    }
}

impl CabinetUnit<'_> {
    pub(crate) fn basins(self) -> BasinLayout {
        if self.body.top {
            lay_out_basins(self.body, self.props, self.kind)
        } else {
            BasinLayout::default()
        }
    }
}

/// # Safety
/// The drawing, cabinet and catalog remain live for the returned faces'
/// borrowed style names. The caller supplies cap writable slots separate
/// from all of these inputs. The first returned count slots are initialized.
#[no_mangle]
pub unsafe extern "C" fn cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    out: *mut CabinetFace,
    cap: i32,
) -> i32 {
    if cap <= 0 || out.is_null() || c.kind.is_null() {
        return 0;
    }
    let unit = unsafe { CabinetUnit::supplied(SurfaceLookup::active(p), c) };
    let panels = unit.panels_up_to(cap as usize);
    for (i, panel) in panels.iter().enumerate() {
        // SAFETY: the cap was checked before every append, including side copies.
        // Write the record directly without borrowing any uninitialized slots.
        unsafe { out.add(i).write(panel.native()) };
    }
    panels.len() as i32
}

/// # Safety
/// The drawing, cabinet and catalog keep the returned style names live.
/// The independent count output is writable. Free the array with the CRT.
#[no_mangle]
pub unsafe extern "C" fn all_cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    n: *mut i32,
) -> *mut CabinetFace {
    if n.is_null() {
        return null_mut();
    }
    let unit = unsafe { CabinetUnit::supplied(SurfaceLookup::active(p), c) };
    let panels = unit.panels();
    // Preserve the native convention that even an empty result is allocated.
    let items = if panels.is_empty() {
        json::crt_copy(&[CabinetFace::default()])
    } else {
        json::try_crt_map(&panels, CabinetPanel::native).unwrap_or(null_mut())
    };
    // SAFETY: the count is published only after every slot has been written.
    unsafe {
        n.write(if items.is_null() {
            0
        } else {
            panels.len() as i32
        })
    };
    items
}

fn row_sizes(rows: PlanRef<'_>, span: f64) -> (i32, [f64; FACE_ROWS]) {
    let mut values = [0.; FACE_ROWS];
    let n = rows.count().clamp(0, FACE_ROWS as i32) as usize;
    let heights = &mut values[..n];
    for (height, row) in heights.iter_mut().zip(rows.children()) {
        *height = row.num(c"h");
    }
    fit_row_heights(heights, span);
    (n as i32, values)
}

fn label_dimension(value: f64) -> String {
    significant_text(round(value * 2.) * 0.5, 12)
}

impl CabinetUnit<'_> {
    fn drawer_bank(self) -> usize {
        let rows = self.props.field(c"face");
        if rows.count() == 0 && self.kind == c"drawer" {
            return self.drawer_count() as usize;
        }
        let mut count = 0;
        for row in rows.children() {
            if !row.is(c"type", c"drawer") {
                return 0;
            }
            count += clamp(row.number(c"n", 1.), 1., 6.) as usize;
        }
        count
    }

    fn swing_suffix(self) -> &'static str {
        let mut hinges = 0;
        for face in self.panels() {
            if face.kind == c"door" && dot(sub(face.b, face.a), self.body.u) > 0.1 {
                hinges |= if face.left { 1 } else { 2 };
            }
        }
        match hinges {
            1 => "L",
            2 => "R",
            _ => "",
        }
    }

    fn automatic_label(self) -> String {
        let c = self.body;
        let kind = self.kind.to_bytes();
        if self.spec.is_null() || matches!(kind, b"shelf" | b"partition") {
            return String::new();
        }
        let width = label_dimension(c.width);
        let mut depth = label_dimension(c.depth);
        if c.island {
            return format!("ISL{width}{depth}");
        }
        if kind == b"corner" && !self.props.is(c"cornerType", c"blind") {
            return format!("LSB{width}");
        }
        let mut height = label_dimension(c.height);
        let blind = self.blind();
        let prefix = if blind.x + blind.y > 0.5 { "BC" } else { "" };
        let mut suffix = "";
        let mut swing = false;
        let bank;
        let mut code: &str = if c.wall {
            let corner = kind == b"wall-corner";
            swing = matches!(kind, b"wall" | b"wall-glass");
            if fabs(c.depth - if corner { c.width } else { 12. }) < 0.05 {
                depth.clear();
            }
            if c.filler {
                "WF"
            } else if corner {
                "DCW"
            } else if kind == b"wall-open" {
                "OSW"
            } else {
                "W"
            }
        } else if self.spec.is(c"family", c"tall") {
            if fabs(c.depth - 24.) < 0.05 {
                depth.clear();
            }
            if c.filler {
                "UF"
            } else if kind == b"oven" {
                "OTC"
            } else if kind == b"fridge" {
                "RTC"
            } else {
                "U"
            }
        } else {
            if fabs(c.height - if c.vanity { 32.5 } else { 34.5 }) < 0.05 {
                height.clear();
                if fabs(c.depth - if c.vanity { 21. } else { 24. }) < 0.05 {
                    depth.clear();
                }
            }
            if c.filler {
                "BF"
            } else if c.vanity {
                "V"
            } else if kind == b"corner" {
                "BCB"
            } else if matches!(kind, b"end" | b"shelf-end") {
                suffix = if self.item.flag(c"mirrored") {
                    "L"
                } else {
                    "R"
                };
                if kind == b"end" {
                    "EB"
                } else {
                    "RB"
                }
            } else if kind == b"sink" {
                swing = true;
                "SB"
            } else {
                let drawers = self.drawer_bank();
                if drawers > 0 {
                    bank = format!("{drawers}DB");
                    &bank
                } else {
                    swing = true;
                    "B"
                }
            }
        };
        if swing {
            suffix = self.swing_suffix();
            if kind == b"base"
                && self.props.field(c"face").count() == 0
                && self.drawer_count() == 0
                && !suffix.is_empty()
            {
                code = "FHB";
            }
        }
        if c.wall {
            format!("{prefix}{code}{width}{height}{depth}{suffix}")
        } else {
            format!("{prefix}{code}{width}{depth}{height}{suffix}")
        }
    }

    pub(crate) fn label(self) -> CString {
        let name = self.item.text(c"label");
        if !name.is_empty() {
            let bytes = name.to_bytes();
            return CString::new(&bytes[..bytes.len().min(127)]).unwrap_or_default();
        }
        CString::new(self.automatic_label()).unwrap_or_default()
    }

    pub(crate) fn hardware_count(self, knob: bool) -> i32 {
        self.panels()
            .iter()
            .map(|face| match face.kind.to_bytes() {
                b"door" => 1,
                b"drawer" if knob && dist(face.a, face.b) > 24. => 2,
                b"drawer" => 1,
                _ => 0,
            })
            .sum()
    }
}

/// # Safety
/// The drawing, item and catalog remain readable during formatting.
/// A non-null destination provides 128 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn cabinet_label(p: *mut Json, o: *mut Json, label: *mut i8) {
    if label.is_null() {
        return;
    }
    let unit = unsafe { CabinetUnit::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    let text = unit.label();
    let buffer = fixed_text::<128>(&text);
    let count = fixed_cstr(&buffer).to_bytes_with_nul().len();
    // SAFETY: at most 128 bytes including the terminator, in a separate buffer.
    unsafe { std::ptr::copy_nonoverlapping(buffer.as_ptr(), label, count) };
}

const common_fields: &[Setting; 31] = &[
    Setting {
        page: wide_ptr!("Door and drawer styles"),
        path: c"doorStyle".as_ptr().cast_mut(),
        label: wide_ptr!("Door style"),
        type_: CHOICE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass|open=Open"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Door and drawer styles"),
        path: c"drawerStyle".as_ptr().cast_mut(),
        label: wide_ptr!("Drawer style"),
        type_: CHOICE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Door and drawer styles"),
        path: c"hardware".as_ptr().cast_mut(),
        label: wide_ptr!("Hardware"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"bar=Bar pull|knob=Knob|cup=Cup pull|none=None"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Construction"),
        path: c"construction".as_ptr().cast_mut(),
        label: wide_ptr!("Construction"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"framed=Framed|frameless=Frameless".as_ptr().cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Construction"),
        path: c"overlay".as_ptr().cast_mut(),
        label: wide_ptr!("Overlay"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"full=Full|traditional=Traditional|inset=Inset"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Construction"),
        path: c"stile".as_ptr().cast_mut(),
        label: wide_ptr!("Stile width"),
        type_: POSITIVE,
        initial: 1.5f64,
        min: 0.5f64,
        max: 4.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Construction"),
        path: c"reveal".as_ptr().cast_mut(),
        label: wide_ptr!("Reveal"),
        type_: DISTANCE,
        initial: 0.125f64,
        min: 0.0f64,
        max: 1.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Construction"),
        path: c"overlap".as_ptr().cast_mut(),
        label: wide_ptr!("Overlap"),
        type_: DISTANCE,
        initial: 0.5f64,
        min: 0.0f64,
        max: 4.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"toeKick".as_ptr().cast_mut(),
        label: wide_ptr!("Toe kick"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"toeHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Toe kick height"),
        type_: DISTANCE,
        initial: 4.0f64,
        min: 0.0f64,
        max: 24.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"toeDepth".as_ptr().cast_mut(),
        label: wide_ptr!("Toe kick depth"),
        type_: DISTANCE,
        initial: 3.0f64,
        min: 0.0f64,
        max: 24.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"crown".as_ptr().cast_mut(),
        label: wide_ptr!("Crown molding"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"lightRail".as_ptr().cast_mut(),
        label: wide_ptr!("Light rail"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Toe kick and molding"),
        path: c"baseMolding".as_ptr().cast_mut(),
        label: wide_ptr!("Base molding"),
        type_: CHECK_BOX,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"counterThickness".as_ptr().cast_mut(),
        label: wide_ptr!("Thickness"),
        type_: POSITIVE,
        initial: 1.5f64,
        min: 0.25f64,
        max: 24.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"overhang".as_ptr().cast_mut(),
        label: wide_ptr!("Overhang"),
        type_: DISTANCE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 120.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"counterEdge".as_ptr().cast_mut(),
        label: wide_ptr!("Edge profile"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"counterCorner".as_ptr().cast_mut(),
        label: wide_ptr!("Corner treatment"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"none=Square|clipped=Clipped|rounded=Rounded"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"counterCornerWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Corner width"),
        type_: DISTANCE,
        initial: 2.0f64,
        min: 0.0f64,
        max: 120.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"backsplash".as_ptr().cast_mut(),
        label: wide_ptr!("Backsplash"),
        type_: CHOICE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"none=None|4in=Standard height|full=Full height"
            .as_ptr()
            .cast_mut(),
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Countertop"),
        path: c"backsplashHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Backsplash height"),
        type_: POSITIVE,
        initial: 4.0f64,
        min: 0.25f64,
        max: 120.0f64,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.box".as_ptr().cast_mut(),
        label: wide_ptr!("Cabinet box"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.door".as_ptr().cast_mut(),
        label: wide_ptr!("Door"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.hardware".as_ptr().cast_mut(),
        label: wide_ptr!("Hardware"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.countertop".as_ptr().cast_mut(),
        label: wide_ptr!("Countertop"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.backsplash".as_ptr().cast_mut(),
        label: wide_ptr!("Backsplash"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.sink".as_ptr().cast_mut(),
        label: wide_ptr!("Sink"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.faucet".as_ptr().cast_mut(),
        label: wide_ptr!("Faucet"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.glass".as_ptr().cast_mut(),
        label: wide_ptr!("Glass"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.appliance".as_ptr().cast_mut(),
        label: wide_ptr!("Appliance"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
    Setting {
        page: wide_ptr!("Materials"),
        path: c"mat.cooktop".as_ptr().cast_mut(),
        label: wide_ptr!("Cooktop"),
        type_: CHOICE,
        ..Setting::EMPTY
    },
];
#[no_mangle]
pub unsafe extern "C" fn set_cabinet_defaults(p: *mut Json, o: *mut Json) -> bool {
    let c: Cabinet = cabinet(p, o);
    if !flag(c.kind, c"standard".as_ptr().cast_mut()) {
        return false;
    }
    let values: *mut Json = ensure(
        ensure(settings(p), c"cabinets".as_ptr().cast_mut(), OBJECT),
        c.defaults,
        OBJECT,
    );
    setnum(values, c"width".as_ptr().cast_mut(), c.width);
    setnum(values, c"height".as_ptr().cast_mut(), c.height);
    setnum(values, c"depth".as_ptr().cast_mut(), c.depth);
    if c.wall {
        setnum(values, c"bottom".as_ptr().cast_mut(), c.z);
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let key: *mut i8 = common_fields[i as usize].path;
                if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0 {
                    let name: *mut i8 = cabinet_material(p, o, key.offset(4isize));
                    if (*name) != 0 {
                        assign_property(values, key, string_value(name));
                    }
                } else {
                    let v0: *mut Json = cabinet_setting(p, o, key);
                    if !v0.is_null() {
                        assign_property(values, key, copy(v0));
                    }
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn general_defaults() {
    let mut f: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Placement"),
            path: c"minWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Minimum cabinet width"),
            type_: POSITIVE,
            initial: 9.0f64,
            min: 0.25f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoDoorThreshold".as_ptr().cast_mut(),
            label: wide_ptr!("Max single door width"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.25f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoFillers".as_ptr().cast_mut(),
            label: wide_ptr!("Fill narrow gaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoBlind".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic blind corners"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"useResizeIncrement".as_ptr().cast_mut(),
            label: wide_ptr!("Resize in steps"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"resizeIncrement".as_ptr().cast_mut(),
            label: wide_ptr!("Width step"),
            type_: POSITIVE,
            initial: 3.0f64,
            min: 0.0625f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor plan"),
            path: c"showClosedFronts".as_ptr().cast_mut(),
            label: wide_ptr!("Show closed fronts"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let values: *mut Json = if !cfg(plan()).is_null() {
        copy(cfg(plan()))
    } else {
        node(OBJECT)
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Defaults"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
        defaults: get(specs(), c"general".as_ptr().cast_mut()),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(settings(plan()), c"cabinets".as_ptr().cast_mut(), values);
        changed(true);
    } else {
        drop(values);
    }
}

unsafe fn prepare_options(
    p: *mut Json,
    o: *mut Json,
    family: *mut i8,
    out: *mut Setting,
    paths: *mut [i8; 80],
    mats: *mut Json,
    values: *mut Json,
) {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let mut f: Setting = common_fields[i as usize];
                let key: *mut i8 = f.path;
                let mat: bool = strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0;
                let val: *mut Json = if (mat as i32) != 0 && !o.is_null() {
                    string_value(cabinet_material(p, o, key.offset(4isize)))
                } else {
                    copy(if !o.is_null() {
                        cabinet_setting(p, o, key)
                    } else {
                        family_value(
                            PlanRef::from_raw(scene_library().data),
                            PlanRef::from_raw(p),
                            CStr::from_ptr(family),
                            CStr::from_ptr(key),
                        )
                        .as_ptr()
                        .cast_mut()
                    })
                };
                if mat {
                    f.items = mats;
                }
                snprintf(
                    paths.offset(i as isize) as *mut i8,
                    80usize,
                    c"%s%s".as_ptr().cast_mut(),
                    if !o.is_null() {
                        c"props.".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    key,
                );
                f.path = paths.offset(i as isize) as *mut i8;
                if !val.is_null() {
                    assign_property(values, f.path, val);
                }
                (*out.offset(i as isize)) = f;
            }
            i += 1;
        }
    }
}

unsafe fn family_defaults() {
    category_defaults(
        if app().variant.get() == CAB_WALL || app().variant.get() == CAB_WALL_FILLER {
            c"cabinets-wall".as_ptr().cast_mut()
        } else {
            (if app().variant.get() == CAB_TALL || app().variant.get() == CAB_TALL_FILLER {
                c"cabinets-tall".as_ptr().cast_mut()
            } else {
                c"cabinets-base".as_ptr().cast_mut()
            })
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_defaults_for(n: i32) {
    if n < 0 || n > 3 {
        return;
    }
    if n == 0 {
        general_defaults();
        return;
    }
    let family: *mut i8 = if n == 1 {
        c"base".as_ptr().cast_mut()
    } else {
        (if n == 2 {
            c"wall".as_ptr().cast_mut()
        } else {
            c"tall".as_ptr().cast_mut()
        })
    };
    let p: *mut Json = plan();
    let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let initial: *mut Json = copy(preset(family));
    let draft: *mut Json = node(OBJECT);
    merge_fields(initial, get(cfg(p), family));
    let mut f: [Setting; 35] = {
        let mut values = [Setting::default(); 35];
        values[0] = Setting {
            page: wide_ptr!("Size"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.25f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[1] = Setting {
            page: wide_ptr!("Size"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[2] = Setting {
            page: wide_ptr!("Size"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 34.5f64,
            min: 1.0f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[3] = Setting {
            page: wide_ptr!("Size"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            initial: 54.0f64,
            min: 0.0f64,
            max: 600.0f64,
            ..Default::default()
        };
        values
    };
    let mut paths: [[i8; 80]; 31] = [[0; 80]; 31];
    let start: i32 = if n == 2 { 4 } else { 3 };
    prepare_options(
        p,
        null_mut::<Json>(),
        family,
        (&raw mut f as *mut Setting).offset(start as isize),
        &raw mut paths as *mut [i8; 80],
        mats,
        initial,
    );
    let mut ui: Inspector = Inspector {
        title: if n == 1 {
            wide_ptr!("Base Cabinet Defaults")
        } else {
            (if n == 2 {
                wide_ptr!("Wall Cabinet Defaults")
            } else {
                wide_ptr!("Full Height Cabinet Defaults")
            })
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (start + ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)),
        defaults: initial,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        merge_fields(
            ensure(
                ensure(settings(p), c"cabinets".as_ptr().cast_mut(), OBJECT),
                family,
                OBJECT,
            ),
            draft,
        );
        changed(true);
    }
    release_finish_choices(mats);
    drop(initial);
    drop(draft);
}

fn anchored_center(unit: CabinetUnit<'_>, changes: PlanRef<'_>) -> Option<V> {
    if !changes.has(c"width") && !changes.has(c"depth") {
        return None;
    }
    let old = unit.body;
    let mut edge = if cross(old.u, old.d) < 0. { -1. } else { 1. };
    if matches!(
        unit.kind.to_bytes(),
        b"corner" | b"wall-corner" | b"end" | b"shelf-end"
    ) {
        edge = 1.;
    } else {
        for b in unit.contacts() {
            if !b.in_band(old) {
                continue;
            }
            if fabs(b.right + old.width * 0.5) < 0.3 {
                edge = 1.;
                break;
            }
            if fabs(b.left - old.width * 0.5) < 0.3 {
                edge = -1.;
            }
        }
    }
    Some(rounded_point(cabinet_xy(
        old,
        (unit.item.num(c"width") - old.width) * edge * 0.5,
        (unit.item.num(c"depth") - old.depth) * 0.5,
    )))
}

/// # Safety
/// Only the old dimensions and catalog type are retained from before
/// the edit. The current owner and independent change list are live.
unsafe fn fix_anchor(old: Cabinet, o: *mut Json, changes: *mut Json) {
    // SAFETY: reacquire current properties after the item was changed.
    let mut unit =
        unsafe { CabinetUnit::read(SurfaceLookup::active(plan()), PlanRef::from_raw(o)) };
    unit.body = old;
    if !old.type_.is_null() {
        unit.kind = unsafe { CStr::from_ptr(old.type_) };
    }
    let changes = unsafe { PlanRef::from_raw(changes) };
    let Some(center) = anchored_center(unit, changes) else {
        return;
    };
    // SAFETY: the read-only fit has completed before this edit.
    let mut edit = unsafe { PlanEdit::from_raw(o) };
    if !changes.has(c"x") {
        edit.set_number(c"x", center.x);
    }
    if !changes.has(c"y") {
        edit.set_number(c"y", center.y);
    }
}

unsafe fn same_value(a: *mut Json, b: *mut Json) -> bool {
    if a.is_null() || b.is_null() || (*a).kind != (*b).kind {
        return false;
    }
    if (*a).kind == NUMBER {
        return fabs((*a).number - (*b).number) < 1e-06f64;
    }
    if (*a).kind == STRING {
        return strcmp(str(a), str(b)) == 0;
    }
    return (*a).kind == J_BOOL && (*a).number == (*b).number;
}

fn may_fill(k: PlanRef<'_>) -> bool {
    return ((k.is(c"family", c"wall") as i32) != 0
        || (k.is(c"family", c"base") as i32) != 0
        || (k.is(c"family", c"tall") as i32) != 0)
        && !k.is(c"type", c"corner")
        && !k.is(c"type", c"wall-corner")
        && !k.is(c"type", c"end")
        && !k.is(c"type", c"shelf-end")
        && !k.is(c"type", c"oven")
        && !k.is(c"type", c"fridge")
        && !k.is(c"type", c"linen");
}

unsafe fn type_choices(c: Cabinet) -> *mut Json {
    let choices: *mut Json = node(ARRAY);
    let types: *mut Json = get(specs(), c"types".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(types) {
            {
                let k: *mut Json = at(types, i);
                if (c.filler as i32) != 0
                    || (is(
                        k,
                        c"type".as_ptr().cast_mut(),
                        c"filler".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !is(k, c"family".as_ptr().cast_mut(), c.family)
                    && !((c.island as i32) != 0
                        && (is(
                            k,
                            c"family".as_ptr().cast_mut(),
                            c"base".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                    && !((c.vanity as i32) != 0
                        && (is(k, c"type".as_ptr().cast_mut(), c"linen".as_ptr().cast_mut())
                            as i32)
                            != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setstr(
                    list_row(
                        choices,
                        text(k, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(k),
                );
            }
            i += 1;
        }
    }
    return choices;
}

unsafe fn size_choices(
    sizes: *mut Json,
    value: f64,
    initial: *mut Json,
    key: *mut i8,
) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i <= count(sizes) {
            {
                let v0: f64 = if i == count(sizes) {
                    value
                } else {
                    (*at(sizes, i)).number
                };
                let mut name: [i8; 64] = [0; 64];
                let mut id0: [i8; 48] = [0; 48];
                plan_length(&raw mut name as *mut i8, v0, plan());
                snprintf(
                    &raw mut id0 as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"%.10g".as_ptr().cast_mut(),
                    v0,
                );
                if find_id(rows, &raw mut id0 as *mut i8).is_null() {
                    setstr(
                        list_row(rows, &raw mut name as *mut i8, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut id0 as *mut i8,
                    );
                }
                if i == count(sizes) {
                    setstr(initial, key, &raw mut id0 as *mut i8);
                }
            }
            i += 1;
        }
    }
    return rows;
}

unsafe fn change_type(o: *mut Json, next: *mut Json, keep_size: bool) {
    let old: *mut Json = cabinet_type(o);
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    if old.is_null() || next.is_null() || next == old {
        return;
    }
    let mut defaults: *mut Json = get(old, c"defaultProps".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defaults) {
            {
                let d: *mut Json = at(defaults, i);
                if same_value(d, get(props, (*d).key)) {
                    unset(props, (*d).key);
                }
            }
            i += 1;
        }
    }
    defaults = get(next, c"defaultProps".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defaults) {
            {
                let d: *mut Json = at(defaults, i);
                if get(props, (*d).key).is_null() {
                    put(props, (*d).key, copy(d));
                }
            }
            i += 1;
        }
    }
    if !is(
        next,
        c"type".as_ptr().cast_mut(),
        text(old, c"type".as_ptr().cast_mut()),
    ) {
        unset(props, c"face".as_ptr().cast_mut());
    }
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(next));
    if keep_size {
        return;
    }
    let widths: *mut Json = get(next, c"widths".as_ptr().cast_mut());
    let corner: bool = (is(
        next,
        c"type".as_ptr().cast_mut(),
        c"corner".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            next,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            old,
            c"type".as_ptr().cast_mut(),
            c"corner".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            old,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if ((corner as i32) != 0
        || !is(
            old,
            c"family".as_ptr().cast_mut(),
            text(next, c"family".as_ptr().cast_mut()),
        )
        || count(widths) == 0
        || num(o, c"width".as_ptr().cast_mut()) < (*at(widths, 0)).number
        || num(o, c"width".as_ptr().cast_mut()) > (*at(widths, count(widths) - 1)).number)
    {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            num(next, c"width".as_ptr().cast_mut()),
        );
    }
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(next, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(next, c"height".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        num(next, c"elevation".as_ptr().cast_mut()),
    );
}

unsafe fn clear_painted_slot(p: *mut Json, o: *mut Json, slot: *mut i8) {
    let mut name: [i8; 768] = [0; 768];
    let n: i32 = snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(o),
        slot,
    );
    if (n >= 0 && n < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
        unset(
            get(p, c"materials".as_ptr().cast_mut()),
            &raw mut name as *mut i8,
        );
    }
}

unsafe fn set_common_value(p: *mut Json, o: *mut Json, key: *mut i8, value: *mut Json) {
    if value.is_null() {
        return;
    }
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0 {
        clear_painted_slot(p, o, key.offset(4isize));
    }
    let mut reset: bool =
        (*value).kind == STRING && strcmp(str(value), c"$default".as_ptr().cast_mut()) == 0;
    if (*value).kind == NUMBER || (*value).kind == J_BOOL {
        unset(props, key);
        reset = same_value(value, cabinet_setting(p, o, key));
    }
    assign_property(
        props,
        key,
        (if (reset as i32) != 0 {
            null_mut::<Json>()
        } else {
            copy(value)
        }),
    );
    if count(get(props, c"mat".as_ptr().cast_mut())) == 0 {
        unset(props, c"mat".as_ptr().cast_mut());
    }
}

unsafe fn copy_cabinet_style(p: *mut Json, src: *mut Json) {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let style: *mut Json = get(src, c"props".as_ptr().cast_mut());
    let keys: [*mut i8; 6] = [
        c"doorStyle".as_ptr().cast_mut(),
        c"drawerStyle".as_ptr().cast_mut(),
        c"hardware".as_ptr().cast_mut(),
        c"mat.door".as_ptr().cast_mut(),
        c"mat.box".as_ptr().cast_mut(),
        c"mat.hardware".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let kind: *mut Json = cabinet_type(o);
                if o == src || kind.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32))
                    {
                        {
                            if j == 0
                                && ((is(
                                    kind,
                                    c"type".as_ptr().cast_mut(),
                                    c"wall-open".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    || (is(
                                        kind,
                                        c"type".as_ptr().cast_mut(),
                                        c"shelf-end".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let value: *mut Json = property(style, keys[j as usize]);
                            let paint: *mut i8 = if j >= 3 {
                                surface_override(p, src, keys[j as usize].offset(4isize))
                            } else {
                                c"".as_ptr().cast_mut()
                            };
                            let setting: *mut Json = if (*paint as i32) != 0 {
                                string_value(paint)
                            } else {
                                (if !value.is_null() {
                                    copy(value)
                                } else {
                                    string_value(c"$default".as_ptr().cast_mut())
                                })
                            };
                            set_common_value(p, o, keys[j as usize], setting);
                            drop(setting);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn run_members(p: *mut Json, o: *mut Json) -> *mut Json {
    let mut result: *mut Json = null_mut::<Json>();
    let mut k: Kitchen = counter_runs(
        p,
        find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        ),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.n && result.is_null() {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                if cabinet_type((*t).owner).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count((*t).members) {
                        if strcmp(str(at((*t).members, j)), id(o)) == 0 {
                            result = copy((*t).members);
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_kitchen(&raw mut k);
    return result;
}

unsafe fn apply_cabinet_options(p: *mut Json, old: Cabinet, draft: *mut Json) {
    let run_keys: [*mut i8; 6] = [
        c"counterThickness".as_ptr().cast_mut(),
        c"counterEdge".as_ptr().cast_mut(),
        c"backsplash".as_ptr().cast_mut(),
        c"backsplashHeight".as_ptr().cast_mut(),
        c"mat.countertop".as_ptr().cast_mut(),
        c"mat.backsplash".as_ptr().cast_mut(),
    ];
    let o: *mut Json = old.owner;
    let props: *mut Json = get(draft, c"props".as_ptr().cast_mut());
    let types: *mut Json = get(specs(), c"types".as_ptr().cast_mut());
    let mut shared: bool = false;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if !property(props, run_keys[i as usize]).is_null() {
                shared = true;
            }
            i += 1;
        }
    }
    let members: *mut Json = (if (shared as i32) != 0 && (old.top as i32) != 0 {
        run_members(p, o)
    } else {
        null_mut::<Json>()
    });
    if !get(draft, c"catalogId".as_ptr().cast_mut()).is_null() {
        change_type(
            o,
            get(types, text(draft, c"catalogId".as_ptr().cast_mut())),
            false,
        );
        unset(draft, c"catalogId".as_ptr().cast_mut());
    }
    if !get(draft, c"_filler".as_ptr().cast_mut()).is_null()
        && (may_fill(PlanRef::from_raw(cabinet_type(o))) as i32) != 0
    {
        let family: *mut i8 = family_of(PlanRef::from_raw(cabinet_type(o)))
            .as_ptr()
            .cast_mut();
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(types) {
                {
                    let k: *mut Json = at(types, i);
                    if (is(k, c"family".as_ptr().cast_mut(), family) as i32) != 0
                        && (if (flag(draft, c"_filler".as_ptr().cast_mut()) as i32) != 0 {
                            (is(
                                k,
                                c"type".as_ptr().cast_mut(),
                                c"filler".as_ptr().cast_mut(),
                            ) as i32)
                        } else {
                            (flag(k, c"standard".as_ptr().cast_mut()) as i32)
                        }) != 0
                    {
                        change_type(o, k, true);
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    let sizes: [*mut i8; 2] = [c"width".as_ptr().cast_mut(), c"height".as_ptr().cast_mut()];
    let fields: [*mut i8; 2] = [
        c"_width".as_ptr().cast_mut(),
        c"_height".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                if !get(draft, fields[i as usize]).is_null()
                    && get(draft, sizes[i as usize]).is_null()
                {
                    let value: f64 = strtod(text(draft, fields[i as usize]), null_mut::<*mut i8>());
                    if value >= 0.25f64 && value <= 600.0f64 {
                        setnum(draft, sizes[i as usize], value);
                    }
                }
                unset(draft, fields[i as usize]);
            }
            i += 1;
        }
    }
    if (is(
        cabinet_type(o),
        c"type".as_ptr().cast_mut(),
        c"corner".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !get(props, c"cornerType".as_ptr().cast_mut()).is_null()
        && !is(
            get(o, c"props".as_ptr().cast_mut()),
            c"cornerType".as_ptr().cast_mut(),
            text(props, c"cornerType".as_ptr().cast_mut()),
        )
    {
        let blind: bool = is(
            props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        );
        if get(draft, c"width".as_ptr().cast_mut()).is_null() {
            setnum(
                draft,
                c"width".as_ptr().cast_mut(),
                if (blind as i32) != 0 {
                    fmax(42.0f64, num(o, c"width".as_ptr().cast_mut()))
                } else {
                    36.0f64
                },
            );
        }
        if get(draft, c"depth".as_ptr().cast_mut()).is_null() {
            setnum(
                draft,
                c"depth".as_ptr().cast_mut(),
                (if (blind as i32) != 0 { 24 } else { 36 }) as f64,
            );
        }
    }
    let uniform: bool = flag(draft, c"uniform".as_ptr().cast_mut());
    let sides: bool = !get(draft, c"uniform".as_ptr().cast_mut()).is_null() && !uniform;
    let all: bool = flag(draft, c"_styleAll".as_ptr().cast_mut());
    unset(draft, c"_styleAll".as_ptr().cast_mut());
    unset(draft, c"uniform".as_ptr().cast_mut());
    unset(draft, c"_filler".as_ptr().cast_mut());
    merge_fields(o, draft);
    let own_props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    if !get(props, c"face".as_ptr().cast_mut()).is_null()
        && count(get(props, c"face".as_ptr().cast_mut())) == 0
    {
        unset(own_props, c"face".as_ptr().cast_mut());
    }
    if !get(props, c"sides".as_ptr().cast_mut()).is_null() {
        let panels: *mut Json = get(own_props, c"sides".as_ptr().cast_mut());
        let keys: [*mut i8; 3] = [
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                if is(panels, keys[i as usize], c"default".as_ptr().cast_mut()) {
                    unset(panels, keys[i as usize]);
                }
                i += 1;
            }
        }
        if count(panels) == 0 {
            unset(own_props, c"sides".as_ptr().cast_mut());
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let key: *mut i8 = common_fields[i as usize].path;
                set_common_value(p, o, key, property(props, key));
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle6: while j < count(members) {
            {
                let other: *mut Json =
                    find_id(get(p, c"objects".as_ptr().cast_mut()), str(at(members, j)));
                if other == o || cabinet_type(other).is_null() {
                    {
                        j += 1;
                        continue 'cycle6;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                        set_common_value(
                            p,
                            other,
                            run_keys[i as usize],
                            property(props, run_keys[i as usize]),
                        );
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    drop(members);
    if uniform {
        unset(
            get(o, c"props".as_ptr().cast_mut()),
            c"overhangSides".as_ptr().cast_mut(),
        );
    } else if sides {
        let side: *mut Json = ensure(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"overhangSides".as_ptr().cast_mut(),
            OBJECT,
        );
        let keys: [*mut i8; 4] = [
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
            c"front".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                if get(side, keys[i as usize]).is_null() {
                    setnum(side, keys[i as usize], cabinet(p, o).overhang);
                }
                i += 1;
            }
        }
    }
    if all {
        copy_cabinet_style(p, o);
    }
    fix_anchor(old, o, draft);
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_specification(o: *mut Json) -> bool {
    let p: *mut Json = plan();
    if cabinet_type(o).is_null() {
        return false;
    }
    let c: Cabinet = cabinet(p, o);
    // Use a detached original for child inspectors. A modal callback can
    // change the active document or selection between notification and OK.
    let Some(mark) = PropertyMark::capture() else {
        return false;
    };
    let target = DrawingRow::capture(PlanRef::from_raw(p), c"objects", o);
    let Some(initial_row) = PlanRef::from_raw(o).duplicate() else {
        return false;
    };
    let Some(context) = InspectorContext::register(std::rc::Rc::new(CabinetSession {
        initial: initial_row,
        editing: std::cell::Cell::new(false),
    })) else {
        return false;
    };
    let draft: *mut Json = node(OBJECT);
    let initial: *mut Json = copy(o);
    let mats: *mut Json = finish_choices(
        c"Use family default".as_ptr().cast_mut(),
        c"$default".as_ptr().cast_mut(),
    );
    let mut own: [Setting; 22] = [Setting { page: wide_ptr!("General"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label (blank for automatic)"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial:  c .width, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"depth".as_ptr().cast_mut(), label: wide_ptr!("Depth"), type_: POSITIVE, initial:  c .depth, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial:  c .height, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"elevation".as_ptr().cast_mut(), label: wide_ptr!("Bottom above floor"), type_: DISTANCE, initial:  c .z, min:   -600i32  as f64 , max: 6000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"rotation".as_ptr().cast_mut(), label: wide_ptr!("Rotation in degrees"), type_: DEGREES, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"mirrored".as_ptr().cast_mut(), label: wide_ptr!("Mirror cabinet"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"x".as_ptr().cast_mut(), label: wide_ptr!("Center X"), type_: DISTANCE, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"y".as_ptr().cast_mut(), label: wide_ptr!("Center Y"), type_: DISTANCE, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.doors".as_ptr().cast_mut(), label: wide_ptr!("Doors (0 for automatic)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.hinge".as_ptr().cast_mut(), label: wide_ptr!("Hinge side"), type_: CHOICE, initial: 1.0f64, min: 0.0f64, max: 0.0f64, options: c"left=Left|right=Right".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.drawers".as_ptr().cast_mut(), label: wide_ptr!("Drawers"), type_: INTEGER, initial:  CabinetUnit::supplied(SurfaceLookup::active(p),c).drawer_count() as f64 , min: 0.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.openDoors".as_ptr().cast_mut(), label: wide_ptr!("Open doors"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.openDrawers".as_ptr().cast_mut(), label: wide_ptr!("Open drawers"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.swingAngle".as_ptr().cast_mut(), label: wide_ptr!("Door swing in degrees"), type_: REAL_VALUE, initial: 90.0f64, min: 0.0f64, max: 180.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.left".as_ptr().cast_mut(), label: wide_ptr!("Left side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.right".as_ptr().cast_mut(), label: wide_ptr!("Right side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.back".as_ptr().cast_mut(), label: wide_ptr!("Back"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Face Items"), path: c"_editFace".as_ptr().cast_mut(), label: wide_ptr!("Doors, drawers and sides"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Edit face items...".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.flatSides".as_ptr().cast_mut(), label: wide_ptr!("Flat sides"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.noAutoFillers".as_ptr().cast_mut(), label: wide_ptr!("Disable automatic fillers"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.suppressRoomMoldings".as_ptr().cast_mut(), label: wide_ptr!("Stop room molding"), type_: CHECK_BOX, initial:  (! c .wall as i32) as f64 , ..Default::default() }];
    let mut f: [Setting; 77] = [Setting::default(); 77];
    let mut n: i32 = ((size_of::<[Setting; 22]>() / size_of::<Setting>()) as i32);
    memcpy(
        (&raw mut f as *mut Setting) as *mut c_void,
        (&raw mut own as *mut Setting) as *mut c_void,
        size_of::<[Setting; 22]>(),
    );
    if strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
    {
        n = 9;
    }
    let types: *mut Json = type_choices(c);
    let widths: *mut Json = size_choices(
        get(c.kind, c"widths".as_ptr().cast_mut()),
        c.width,
        initial,
        c"_width".as_ptr().cast_mut(),
    );
    let heights: *mut Json = size_choices(
        get(c.kind, c"heights".as_ptr().cast_mut()),
        c.height,
        initial,
        c"_height".as_ptr().cast_mut(),
    );
    let lookup = SurfaceLookup::active(p);
    let total = CString::new(plan_length_text(lookup.plan, c.height + c.thick).as_bytes())
        .unwrap_or_default();
    let label = CString::new(CabinetUnit::read(lookup, PlanRef::from_raw(o)).automatic_label())
        .unwrap_or_default();
    if count(types) > 1 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"catalogId".as_ptr().cast_mut(),
            label: wide_ptr!("Cabinet type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: types,
        };
    }
    if may_fill(PlanRef::from_raw(c.kind)) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_filler".as_ptr().cast_mut(),
            label: wide_ptr!("Filler"),
            type_: CHECK_BOX,
            initial: c.filler as i32 as f64,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Cabinet"),
        path: c"_width".as_ptr().cast_mut(),
        label: wide_ptr!("Standard width"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: widths,
    };
    if count(heights) > 1 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_height".as_ptr().cast_mut(),
            label: wide_ptr!("Standard height"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: heights,
        };
    }
    if c.top {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_total".as_ptr().cast_mut(),
            label: wide_ptr!("Height with counter"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: total.as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Cabinet"),
        path: c"_label".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic label"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: label.as_ptr().cast_mut(),
        ..Default::default()
    };
    if !(strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0)
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_styleAll".as_ptr().cast_mut(),
            label: wide_ptr!("Apply style and finish to all"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.cornerType".as_ptr().cast_mut(),
            label: wide_ptr!("Corner type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lazy-susan=Lazy Susan|blind=Blind".as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    if c.island {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.fixture".as_ptr().cast_mut(),
            label: wide_ptr!("Fixture"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|sink=Sink|cooktop=Cooktop".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.seating".as_ptr().cast_mut(),
            label: wide_ptr!("Seating overhang"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        };
    }
    if strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0 || (c.island as i32) != 0 {
        (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Options"), path: c"props.sink".as_ptr().cast_mut(), label: wide_ptr!("Sink"), type_: CHOICE, initial:  (if  ( c .island as i32) != 0  { 2 } else { 1 }) as f64 , min: 0.0f64, max: 0.0f64, options: c"single=Single bowl|double=Double bowl|undermount=Undermount|farmhouse=Farmhouse|none=None".as_ptr().cast_mut(), ..Default::default() };
    }
    if c.vanity {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.vanitySink".as_ptr().cast_mut(),
            label: wide_ptr!("Vanity bowl"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"undermount=Undermount|vessel=Vessel|integrated=Integrated|none=None"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
    }
    if (c.vanity as i32) != 0
        || (c.island as i32) != 0
        || strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.faucet".as_ptr().cast_mut(),
            label: wide_ptr!("Include faucet"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    if strcmp(c.type_, c"wall-microwave".as_ptr().cast_mut()) == 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.microwave".as_ptr().cast_mut(),
            label: wide_ptr!("Include microwave"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    }
    if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Options"),
            path: c"props.panel".as_ptr().cast_mut(),
            label: wide_ptr!("Panel width"),
            type_: POSITIVE,
            initial: 1.5f64,
            min: 0.5f64,
            max: 3.0f64,
            ..Default::default()
        };
    }
    if (c.island as i32) != 0
        || (c.vanity as i32) != 0
        || strcmp(c.family, c"base".as_ptr().cast_mut()) == 0
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.countertop".as_ptr().cast_mut(),
            label: wide_ptr!("Include countertop"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.front".as_ptr().cast_mut(),
            label: wide_ptr!("Front"),
            type_: DISTANCE,
            initial: c.overhang,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.back".as_ptr().cast_mut(),
            label: wide_ptr!("Back"),
            type_: DISTANCE,
            initial: c.overhang,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.left".as_ptr().cast_mut(),
            label: wide_ptr!("Left"),
            type_: DISTANCE,
            initial: c.overhang,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.right".as_ptr().cast_mut(),
            label: wide_ptr!("Right"),
            type_: DISTANCE,
            initial: c.overhang,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"uniform".as_ptr().cast_mut(),
            label: wide_ptr!("Use uniform overhang"),
            type_: CHECK_BOX,
            initial: (get(c.props, c"overhangSides".as_ptr().cast_mut()).is_null() as i32) as f64,
            ..Default::default()
        };
    }
    let mut paths: [[i8; 80]; 31] = [[0; 80]; 31];
    prepare_options(
        p,
        o,
        c.defaults,
        (&raw mut f as *mut Setting).offset(n as isize),
        &raw mut paths as *mut [i8; 80],
        mats,
        initial,
    );
    let mut choices: [[i8; 512]; 31] = [[0; 512]; 31];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let q: *mut Setting = (&raw mut f as *mut Setting).offset((n + i) as isize);
                let key: *mut i8 = common_fields[i as usize].path;
                if (*q).type_ == CHOICE && !(*q).options.is_null() && (*q).items.is_null() {
                    snprintf(
                        (&raw mut choices as *mut [i8; 512]).offset(i as isize) as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s|$default=Use default".as_ptr().cast_mut(),
                        (*q).options,
                    );
                    (*q).options =
                        (&raw mut choices as *mut [i8; 512]).offset(i as isize) as *mut i8;
                }
                if strcmp(key, c"drawerStyle".as_ptr().cast_mut()) == 0
                    && property(initial, (*q).path).is_null()
                {
                    assign_property(
                        initial,
                        (*q).path,
                        string_value(c"$default".as_ptr().cast_mut()),
                    );
                }
                if c.top {
                    if strcmp(key, c"counterThickness".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Thickness (whole run)");
                    }
                    if strcmp(key, c"counterEdge".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Edge profile (whole run)");
                    }
                    if strcmp(key, c"backsplash".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Backsplash (whole run)");
                    }
                    if strcmp(key, c"backsplashHeight".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Splash height (whole run)");
                    }
                    if strcmp(key, c"mat.countertop".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Countertop (whole run)");
                    }
                    if strcmp(key, c"mat.backsplash".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Backsplash (whole run)");
                    }
                }
            }
            i += 1;
        }
    }
    n += ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32);
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        defaults: initial,
        context: context.token(),
        on_edit: Some(cabinet_face_action),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui)
        && mark.current()
        && target.is_none_or(|row| row.locate(PlanRef::from_raw(plan())).is_some())
    {
        apply_cabinet_options(p, cabinet(p, o), draft);
        changed(true);
    }
    drop(widths);
    drop(heights);
    drop(types);
    drop(draft);
    drop(initial);
    release_finish_choices(mats);
    return true;
}

struct FaceBand {
    bottom: f64,
    top: f64,
    width: f64,
    cells: i32,
    kind: &'static CStr,
    left: bool,
    doors: bool,
}

impl FaceBand {
    fn matches(&self, face: &CabinetPanel<'_>) -> bool {
        fabs(self.top - face.top) <= 0.005 && fabs(self.bottom - face.bottom) <= 0.005
    }
    fn row(&self, unit: CabinetUnit<'_>, last: bool) -> json::Owned {
        let mut row = json::Owned::empty_object();
        let mut edit = row.edit();
        let automatic = self.doors && self.cells == unit.door_count(self.width);
        let (kind, n) = if self.doors {
            if automatic {
                (c"door", 1)
            } else if self.cells == 2 {
                (c"double-door", 1)
            } else {
                (c"door", (self.cells + 1) / 2)
            }
        } else if self.kind == c"panel" {
            (c"blank", self.cells)
        } else {
            (self.kind, self.cells)
        };
        edit.set_text(c"type", kind);
        if !last {
            let height = round((self.top - self.bottom) * 16.) / 16.;
            if height > 0. {
                edit.set_number(c"h", height);
            }
        }
        if n > 1 || self.doors && !automatic && self.cells != 2 {
            edit.set_number(c"n", f64::from(n));
        }
        if automatic && self.cells == 1 {
            let c = unit.body;
            let mirrored = cross(c.u, c.d) < 0.
                && (matches!(unit.kind.to_bytes(), b"wall-corner" | b"end")
                    || unit.kind == c"corner" && !unit.props.is(c"cornerType", c"blind"));
            edit.set_text(
                c"hinge",
                if self.left != mirrored {
                    c"left"
                } else {
                    c"right"
                },
            );
        }
        row
    }
}

fn automatic_bands(faces: &mut [CabinetPanel<'_>]) -> Vec<FaceBand> {
    let mut bands: Vec<FaceBand> = Vec::new();
    for face in faces.iter().filter(|f| !f.outside && f.row >= 0) {
        let band = if let Some(index) = bands.iter().position(|a| a.matches(face)) {
            &mut bands[index]
        } else {
            if bands.len() >= FACE_ROWS {
                continue;
            }
            bands.push(FaceBand {
                bottom: face.bottom,
                top: face.top,
                kind: face.kind,
                left: face.left,
                doors: true,
                width: 0.,
                cells: 0,
            });
            bands.last_mut().expect("just inserted")
        };
        band.doors &= face.kind == c"door";
        band.width += dist(face.a, face.b);
        band.cells += 1;
    }
    // A stable order keeps panels that begin at the same height in model order.
    bands.sort_by(|a, b| b.top.total_cmp(&a.top));
    for face in faces.iter_mut().filter(|f| f.row >= 0) {
        if let Some(index) = bands.iter().position(|a| a.matches(face)) {
            face.row = index as i32;
        }
    }
    bands
}

impl CabinetUnit<'_> {
    fn face_layout(self, faces: &mut [CabinetPanel<'_>]) -> json::Owned {
        let custom = self.props.field(c"face");
        if custom.kind() == ARRAY && custom.count() > 0 {
            if let Some(rows) = custom.duplicate() {
                return rows;
            }
        }
        let bands = automatic_bands(faces);
        let mut rows = json::Owned::empty_array();
        for (index, band) in bands.iter().enumerate() {
            rows.edit()
                .append_owned(band.row(self, index + 1 == bands.len()));
        }
        if bands.is_empty() {
            let mut row = json::Owned::empty_object();
            row.edit().set_text(c"type", c"door");
            rows.edit().append_owned(row);
        }
        rows
    }
}

/// # Safety
/// The caller keeps the plan, catalog and item live during this read
/// and assumes ownership of the returned row array.
#[no_mangle]
pub unsafe extern "C" fn cabinet_rows(p: *mut Json, o: *mut Json) -> *mut Json {
    let unit = unsafe { CabinetUnit::read(SurfaceLookup::active(p), PlanRef::from_raw(o)) };
    unit.face_layout(&mut unit.panels()).into_raw()
}

// The preview survives a nested item editor. Keep only value data and
// static names here, never a style borrowed from an editable JSON row.
struct PreviewPanel {
    a: V,
    b: V,
    bottom: f64,
    top: f64,
    row: i32,
    left: bool,
    outside: bool,
    kind: &'static CStr,
    glass: bool,
    inset: bool,
}
impl From<CabinetPanel<'_>> for PreviewPanel {
    fn from(f: CabinetPanel<'_>) -> Self {
        Self {
            a: f.a,
            b: f.b,
            bottom: f.bottom,
            top: f.top,
            row: f.row,
            left: f.left,
            outside: f.outside,
            kind: f.kind,
            glass: f.style == c"glass",
            inset: matches!(f.style.to_bytes(), b"shaker" | b"raised" | b"glass"),
        }
    }
}

struct FaceEditor {
    layout: DialogFrame,
    draft: json::Owned,
    rows: json::Owned,
    c: Cabinet,
    selected: i32,
    side: usize,
    faces: Vec<PreviewPanel>,
    heights: [f64; FACE_ROWS],
    span: f64,
    editable: bool,
    custom: bool,
}

const CABINET_SIDES: [&CStr; 4] = [c"front", c"back", c"left", c"right"];
const SIDE_OPTIONS: [(&CStr, &[u16]); 6] = [
    (c"default", wide_str!("Default")),
    (c"finished", wide_str!("Finished")),
    (c"auto-paneled", wide_str!("Auto paneled")),
    (c"paneled", wide_str!("Paneled")),
    (c"match-front", wide_str!("Match front")),
    (c"none", wide_str!("No panel")),
];
const FACE_TYPES:&CStr=c"drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance";
const FRONT_STYLES: &CStr =
    c"auto=Use cabinet style|slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass";

fn face_door(r: PlanRef<'_>) -> bool {
    matches!(
        r.text(c"type").to_bytes(),
        b"door" | b"double-door" | b"door-left" | b"door-right"
    )
}
fn drawer_row(r: PlanRef<'_>) -> bool {
    matches!(r.text(c"type").to_bytes(), b"drawer" | b"false-drawer")
}

fn face_option(options: &'static CStr, current: &CStr) -> Option<&'static str> {
    options
        .to_str()
        .ok()?
        .split('|')
        .filter_map(|pair| pair.split_once('='))
        .find(|(value, _)| value.as_bytes() == current.to_bytes())
        .map(|(_, label)| label)
}
fn face_name(row: PlanRef<'_>) -> String {
    let n = clamp(row.number(c"n", 1.), 1., 512.) as i32;
    let kind = row.text(c"type");
    let name = face_option(FACE_TYPES, kind).unwrap_or("Panel");
    match (n, kind.to_bytes()) {
        (2, b"drawer") => "Double drawer".into(),
        (2, b"false-drawer") => "False double drawer".into(),
        (1, b"door") if !row.text(c"hinge").is_empty() => {
            if row.is(c"hinge", c"left") {
                "Auto left door".into()
            } else {
                "Auto right door".into()
            }
        }
        (1, _) => name.into(),
        _ => format!("{n} x {name}"),
    }
}

fn flexible_last(mut rows: PlanEdit<'_>, keep: i32) {
    let n = rows.view().count();
    if n >= 2 && !rows.view().children().any(|row| row.num(c"h") <= 0.) {
        rows.at(if keep == n - 1 { n - 2 } else { n - 1 })
            .unset(c"h");
    }
}

impl FaceEditor {
    fn new(draft: json::Owned) -> Self {
        Self {
            draft,
            rows: json::Owned::empty_array(),
            layout: DialogFrame::default(),
            c: Cabinet::default(),
            selected: 0,
            side: 0,
            faces: Vec::new(),
            heights: [0.; FACE_ROWS],
            span: 0.,
            editable: false,
            custom: false,
        }
    }

    fn rebuild(&mut self, lookup: SurfaceLookup<'_>) -> Vec<Vec<u16>> {
        let unit = CabinetUnit::read(lookup, self.draft.view());
        self.c = unit.body;
        self.custom = unit.props.field(c"face").count() > 0;
        self.editable = adjustable_front(unit.kind);
        self.span = self.c.height - self.c.toe;
        if unit.basins().as_slice().first().is_some_and(|b| b.apron) {
            self.span = fmax(0., self.span - 9.);
        }
        let mut panels = unit.panels();
        self.rows = unit.face_layout(&mut panels);
        self.faces = panels.into_iter().map(PreviewPanel::from).collect();
        let (n, heights) = row_sizes(self.rows.view(), self.span);
        self.heights = heights;
        self.selected = self.selected.clamp(0, (n - 1).max(0));
        if self.side != 0 || !self.editable {
            return Vec::new();
        }
        self.rows
            .view()
            .children()
            .zip(self.heights)
            .enumerate()
            .map(|(i, (row, height))| {
                let name = face_name(row);
                let size = plan_length_text(lookup.plan, height);
                let star = if row.num(c"h") > 0. { "" } else { "   *" };
                format!("{}.   {name}     {size}{star}\0", i + 1)
                    .encode_utf16()
                    .collect()
            })
            .collect()
    }

    fn buttons(&self) -> [bool; 9] {
        let k = self.selected;
        let n = self.rows.view().count();
        let can = self.side == 0 && self.editable && (0..n).contains(&k) && n <= FACE_ROWS as i32;
        let r = self.rows.view().at(k);
        let divide = can && !r.is(c"type", c"appliance");
        let cells = clamp(r.number(c"n", 1.), 1., 6.);
        [
            can && n < FACE_ROWS as i32,
            can && n > 1,
            can && k > 0,
            can && k + 1 < n,
            divide && cells < 6. && self.c.width / cells > 3.,
            divide && n < FACE_ROWS as i32 && self.heights.get(k as usize).is_some_and(|h| *h > 3.),
            can && n > 1,
            can,
            self.side == 0 && self.custom,
        ]
    }

    fn side_finish(&mut self, index: i32) -> bool {
        if self.side == 0 || !self.editable {
            return false;
        }
        let Some(&key) = CABINET_SIDES.get(self.side) else {
            return false;
        };
        let Some(&(value, _)) = SIDE_OPTIONS.get(index as usize) else {
            return false;
        };
        let mut draft = self.draft.edit();
        let mut props = draft.ensure_object(c"props");
        let mut sides = props.ensure_object(c"sides");
        if index == 0 {
            sides.unset(key);
        } else {
            sides.set_text(key, value);
        }
        if sides.view().count() == 0 {
            props.unset(c"sides");
        }
        true
    }

    fn apply(&mut self, cmd: i32, edited: Option<json::Owned>) -> bool {
        if !(15..=23).contains(&cmd) || !self.editable || !self.buttons()[(cmd - 15) as usize] {
            return false;
        }
        let k = self.selected;
        let n = self.rows.view().count();
        let mut rows = self.rows.edit();
        let row = rows.view().at(k);
        if row.is_null() {
            return false;
        }
        match cmd {
            15 => {
                let mut added = json::Owned::empty_object();
                added.edit().set_text(c"type", c"drawer");
                added.edit().set_number(c"h", 6.);
                if !rows.insert_owned(k + 1, added) {
                    return false;
                }
                flexible_last(rows, -1);
                self.selected += 1;
            }
            16 if face_door(row) => {
                let mut row = rows.at(k);
                row.set_text(c"type", c"opening");
                row.unset(c"hinge");
                row.unset(c"style");
            }
            16 => {
                if rows.take_slot(k).is_none() {
                    return false;
                }
                self.selected = (k - 1).max(0);
            }
            17 | 18 => {
                let to = k + if cmd == 17 { -1 } else { 1 };
                if !rows.swap_slots(k, to) {
                    return false;
                }
                self.selected = to;
            }
            19 => {
                let cells = clamp(row.number(c"n", 1.) + 1., 2., 6.);
                let mut row = rows.at(k);
                row.set_number(c"n", cells);
                row.unset(c"hinge");
            }
            20 => {
                let Some(mut copy) = row.duplicate() else {
                    return false;
                };
                let Some(&full) = self.heights.get(k as usize) else {
                    return false;
                };
                let half = round(full * 8.) / 16.;
                if row.num(c"h") > 0. {
                    copy.edit().set_number(c"h", full - half);
                }
                if !rows.insert_owned(k + 1, copy) {
                    return false;
                }
                rows.at(k).set_number(c"h", half);
            }
            21 => {
                let height = round(self.span * 16. / f64::from(n)) / 16.;
                for i in 0..n - 1 {
                    rows.at(i).set_number(c"h", height);
                }
                rows.at(n - 1).unset(c"h");
            }
            22 => {
                let Some(mut edited) = edited else {
                    return false;
                };
                let stamp = rows.view().stamp(0);
                let old = row.num(c"h");
                let height = clean_front(edited.edit());
                if rows.exchange(k, edited).is_none() {
                    return false;
                }
                if height > 0. && height != old {
                    flexible_last(rows.reborrow(), k);
                }
                if stamp == rows.view().stamp(0) {
                    return false;
                }
            }
            23 => {
                self.draft.edit().field(c"props").unset(c"face");
                self.selected = 0;
                return true;
            }
            _ => return false,
        }
        let rows = std::mem::replace(&mut self.rows, json::Owned::empty_array());
        self.draft
            .edit()
            .ensure_object(c"props")
            .replace(c"face", rows);
        true
    }
}

fn clean_front(mut row: PlanEdit<'_>) -> f64 {
    let n = row.view().num(c"n");
    let h = row.view().num(c"h");
    if !row.view().is(c"type", c"door") || n > 1. || row.view().is(c"hinge", c"auto") {
        row.unset(c"hinge");
    }
    if !face_door(row.view()) && !drawer_row(row.view()) || row.view().is(c"style", c"auto") {
        row.unset(c"style");
    }
    if n <= 1. {
        row.unset(c"n");
    }
    if h <= 0. {
        row.unset(c"h");
    }
    h
}

unsafe extern "C" fn front_row_controls(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(update) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(initial) = InspectorContext::<json::Owned>::lookup(context) else {
        return;
    };
    let Some((style, hinge, reset)) = update.edit(|mut changes| {
        let row = initial.view();
        let data = changes.view();
        let value = if data.has(c"type") { data } else { row };
        let drawer = drawer_row(value);
        let style = face_door(value) || drawer;
        let hinge = value.is(c"type", c"door") && data.number(c"n", row.number(c"n", 1.)) == 1.;
        let reset = drawer && (if data.has(c"style") { data } else { row }).is(c"style", c"glass");
        if reset {
            changes.set_text(c"style", c"auto");
        }
        (style, hinge, reset)
    }) else {
        return;
    };
    update.enable(c"style", style);
    update.enable(c"hinge", hinge);
    if reset {
        update.refresh(c"style");
    }
}

impl FaceEditor {
    fn enable(&self, window: DialogWindow<'_>) {
        let enabled = self.buttons();
        for (i, on) in enabled.into_iter().enumerate() {
            window.enable_child(i as i32 + 15, on);
        }
        let label = if enabled[7] {
            let row = self.rows.view().at(self.selected);
            let name = face_name(row);
            let style = face_option(FRONT_STYLES, row.text(c"style"))
                .filter(|_| !row.is(c"style", c"auto"))
                .unwrap_or("Default");
            let suffix = if row.num(c"h") <= 0. {
                "    /    Flexible height"
            } else {
                ""
            };
            format!("{name}    /    {style}{suffix}")
        } else {
            String::new()
        };
        let label: Vec<_> = label.encode_utf16().chain([0]).collect();
        window.child_text(24, &label);
        window.invalidate_child(14);
    }

    /// # Safety
    /// Use the live face dialog on the editor thread with its standard
    /// copying list box. The plan is read only while computing the labels.
    unsafe fn show(&mut self, window: DialogWindow<'_>) {
        if !window.is_live() {
            return;
        }
        let labels = self.rebuild(unsafe { SurfaceLookup::active(plan()) });
        let Some(&key) = CABINET_SIDES.get(self.side) else {
            return;
        };
        let finish = self.draft.view().property(c"props.sides").text(key);
        let index = SIDE_OPTIONS
            .iter()
            .position(|&(k, _)| k == finish)
            .unwrap_or(0);
        window.combo(12, SIDE_OPTIONS.map(|(_, label)| label), index as i32);
        let flank = self.side != 0;
        window.enable_child(12, flank && self.editable);
        window.enable_child(27, flank && self.editable);
        window.enable_child(10, !flank && self.editable);
        window.child_text(
            13,
            if !self.editable {
                wide_str!("Layout follows the cabinet type")
            } else if flank {
                wide_str!("Side finish")
            } else if self.custom {
                wide_str!("Vertical layout (custom)")
            } else {
                wide_str!("Vertical layout (automatic)")
            },
        );
        // SAFETY: resource 224 uses a standard non-sorting string list.
        if let Some(list) = unsafe { TextList::attach(window, 10) } {
            list.refill(
                labels.iter().map(Vec::as_slice),
                1,
                Some(self.selected as usize),
            );
        }
        window.child_text(25,if !self.editable{
            wide_str!("This cabinet follows its shape. Set doors and drawers in Cabinet Specification.")
        }else if self.rows.view().count()>FACE_ROWS as i32{
            wide_str!("This front exceeds 32 rows. Choose Use Automatic to replace this layout.")
        }else if flank{
            wide_str!("Match front repeats the layout on this side. Auto paneled adds a panel only when the side is exposed.")
        }else{
            wide_str!("Double-click a row or a face to edit it. Rows marked * share the remaining height. Deleting a door leaves an opening.")
        });
        self.enable(window);
    }

    /// # Safety
    /// Resource 224 keeps list 10 in drawing order for this dispatch.
    unsafe fn select(&mut self, window: DialogWindow<'_>, k: i32) {
        if k < 0
            || k >= self.rows.view().count()
            || k >= FACE_ROWS as i32
            || self.side != 0
            || !self.editable
        {
            return;
        }
        let Some(list) = (unsafe { TextList::attach(window, 10) }) else {
            return;
        };
        if !list.select_index(k as usize) {
            return;
        }
        self.selected = k;
        self.enable(window);
    }

    /// # Safety
    /// The parent dialog remains registered across the modal inspector.
    /// It may close, in which case the private edits are discarded.
    unsafe fn edit_row(&self, window: DialogWindow<'_>) -> Option<json::Owned> {
        let row = self.rows.view().at(self.selected);
        let mut draft = row.duplicate()?;
        let context = InspectorContext::register(std::rc::Rc::new(row.duplicate()?))?;
        let mut fields = InspectorFields::default();
        let page = wide_str!("Face item");
        fields
            .add(page, c"type", wide_str!("Item type"), CHOICE)
            .options(FACE_TYPES);
        fields
            .add(page, c"h", wide_str!("Height (0 to fill)"), DISTANCE)
            .range(0., 0., fmax(1., self.span));
        fields
            .add(page, c"n", wide_str!("Items across"), INTEGER)
            .range(1., 1., fmax(6., f64::from(face_cells(self.c, row))));
        fields
            .add(page, c"hinge", wide_str!("Hinge (single door)"), CHOICE)
            .options(c"auto=Automatic|left=Left|right=Right");
        fields
            .add(page, c"style", wide_str!("Front style"), CHOICE)
            .options(FRONT_STYLES);
        let options = Inspector {
            owner: window.handle,
            context: context.token(),
            on_edit: Some(front_row_controls),
            ..Default::default()
        };
        if window.is_live()
            && unsafe { fields.edit_using(wide_str!("Cabinet Face Item"), &mut draft, options) }
            && window.is_live()
        {
            Some(draft)
        } else {
            None
        }
    }

    /// # Safety
    /// Called only by the registered form for this dialog's controls.
    unsafe fn action(&mut self, window: DialogWindow<'_>, cmd: i32) {
        if !(15..=23).contains(&cmd)
            || !self.buttons()[(cmd - 15) as usize]
            || !window.child_enabled(cmd)
        {
            return;
        }
        let edited = if cmd == 22 {
            unsafe { self.edit_row(window) }
        } else {
            None
        };
        if window.is_live() && self.apply(cmd, edited) {
            unsafe { self.show(window) };
        }
    }
}

impl FaceEditor {
    // Painting and hit testing share the same projection. Hit boxes use
    // the complete face while the painted panel includes a door reveal.
    fn preview(
        &self,
        bounds: tagRECT,
        mut paint: Option<&mut gdi::SavedDc>,
        click: tagPOINT,
    ) -> Option<i32> {
        fn inset(r: tagRECT, n: i32) -> tagRECT {
            tagRECT {
                left: r.left.saturating_add(n),
                right: r.right.saturating_sub(n),
                top: r.top.saturating_add(n),
                bottom: r.bottom.saturating_sub(n),
            }
        }
        fn panel(dc: &mut gdi::SavedDc, r: tagRECT, ink: u32, fill: u32) {
            if r.right > r.left && r.bottom > r.top {
                dc.rectangle(r, ink, fill);
            }
        }
        let c = self.c;
        let flank = self.side >= 2;
        let width = if flank { c.depth - c.seat } else { c.width };
        let scale = fmin(
            (f64::from(bounds.right) - f64::from(bounds.left) - 24.) / width,
            (f64::from(bounds.bottom) - f64::from(bounds.top) - 24.) / c.height,
        );
        if width <= 0. || c.height <= 0. || scale <= 0. || !scale.is_finite() {
            return None;
        }
        let x = (f64::from(bounds.right) + f64::from(bounds.left) - width * scale) * 0.5;
        let y = (f64::from(bounds.bottom) + f64::from(bounds.top) + c.height * scale) * 0.5;
        let colors = ui_colors();
        if let Some(dc) = paint.as_deref_mut() {
            dc.fill(bounds, colors.raised);
            let base = tagRECT {
                left: round(x) as i32,
                top: round(y - c.height * scale) as i32,
                right: round(x + width * scale) as i32,
                bottom: round(y) as i32,
            };
            panel(dc, base, colors.muted, colors.field);
            if c.toe > 0. {
                panel(
                    dc,
                    tagRECT {
                        top: round(y - c.toe * scale) as i32,
                        ..base
                    },
                    colors.muted,
                    colors.border,
                );
            }
        }
        let reverse = matches!(self.side, 1 | 3);
        let start = cabinet_xy(
            c,
            if reverse {
                c.width * 0.5
            } else {
                -c.width * 0.5
            },
            if matches!(self.side, 0 | 3) {
                c.depth * 0.5
            } else {
                -c.depth * 0.5 + c.seat
            },
        );
        let mut u = if flank { c.d } else { c.u };
        if reverse {
            u = mul(u, -1.);
        }
        for f in &self.faces {
            if f.outside != (self.side != 0) || dot(unit(sub(f.b, f.a)), u) < 0.999 {
                continue;
            }
            let mut r = tagRECT {
                left: round(x + dot(sub(f.a, start), u) * scale) as i32,
                top: round(y - f.top * scale) as i32,
                right: round(x + dot(sub(f.b, start), u) * scale) as i32,
                bottom: round(y - f.bottom * scale) as i32,
            };
            let Some(dc) = paint.as_deref_mut() else {
                if (r.left..r.right).contains(&click.x) && (r.top..r.bottom).contains(&click.y) {
                    return Some(f.row);
                }
                continue;
            };
            let pad = fmax(1., round(0.2 * scale)) as i32;
            if r.right.saturating_sub(r.left) > pad.saturating_mul(2).saturating_add(1)
                && r.bottom.saturating_sub(r.top) > pad.saturating_mul(2).saturating_add(1)
            {
                r = inset(r, pad);
            }
            let chosen = self.side == 0 && self.editable && self.selected == f.row;
            let ink = if chosen { colors.accent } else { colors.muted };
            let open = f.kind == c"opening";
            let mut fill = if open {
                colors.field
            } else if f.kind == c"appliance" {
                colors.border
            } else if f.glass {
                blend_color(colors.field, colors.accent, 0.2)
            } else {
                colors.chrome
            };
            if chosen {
                fill = blend_color(fill, colors.accent, 0.23);
            }
            panel(dc, r, ink, fill);
            let cx = ((i64::from(r.left) + i64::from(r.right)) / 2) as i32;
            let cy = ((i64::from(r.top) + i64::from(r.bottom)) / 2) as i32;
            let w = r.right.saturating_sub(r.left);
            if !open && f.inset {
                let size = round(fmin(
                    2. * scale,
                    0.18 * fmin(f64::from(w), f64::from(r.bottom.saturating_sub(r.top))),
                )) as i32;
                panel(dc, inset(r, size), blend_color(fill, ink, 0.5), fill);
            }
            if f.kind == c"door" {
                let (left, right) = (r.left.saturating_add(1), r.right.saturating_sub(2));
                let (hinge, other) = if f.left { (left, right) } else { (right, left) };
                dc.polyline(
                    &[
                        tagPOINT {
                            x: other,
                            y: r.top.saturating_add(1),
                        },
                        tagPOINT { x: hinge, y: cy },
                        tagPOINT {
                            x: other,
                            y: r.bottom.saturating_sub(2),
                        },
                    ],
                    ink,
                );
            } else if f.kind == c"drawer" {
                let reach = fmin(4. * scale, f64::from(w) * 0.2) as i32;
                dc.fill(
                    tagRECT {
                        left: cx.saturating_sub(reach),
                        top: cy.saturating_sub(1),
                        right: cx.saturating_add(reach),
                        bottom: cy.saturating_add(2),
                    },
                    ink,
                );
            }
        }
        None
    }
}

const FACE_CLICK: u32 = 0x8000 + 224;
/// Child input carries only scalar commands. No window owns a pointer to
/// a stack frame, row or dialog state, even during a double-click.
unsafe extern "C" fn face_input(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id: u64,
    _data: u64,
) -> i64 {
    if msg == 130 {
        unsafe { RemoveWindowSubclass(child, face_input, id) };
    } else if id == 10 && msg == 256 && wp == 46 || id == 14 && matches!(msg, 513 | 515) {
        // SAFETY: the parent is queried for this message and used once.
        let parent = unsafe { GetParent(child) };
        if !parent.is_null() {
            if id == 10 {
                unsafe { SendMessageW(parent, 273, 16, 0) };
                return 0;
            }
            if unsafe { SendMessageW(parent, FACE_CLICK, u64::from(msg), lp) } != 0 {
                return 0;
            }
        }
    }
    unsafe { DefSubclassProc(child, msg, wp, lp) }
}

impl FaceEditor {
    /// # Safety
    /// Only registered for the standard face editor (resource 224). The
    /// form dispatcher grants one callback exclusive access at a time.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        let h = window.handle;
        if msg == 272 {
            const ANCHORS: [DialogAnchor; 15] = [
                DialogAnchor {
                    id: 10,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 22,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 23,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 24,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 25,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ];
            self.layout = unsafe { dialog_layout(h, &ANCHORS) };
            let titles: [&[u16]; 4] = [
                wide_str!("Front"),
                wide_str!("Back"),
                wide_str!("Left"),
                wide_str!("Right"),
            ];
            window.combo(11, titles, 0);
            for id in [10, 14] {
                if !window.is_live() {
                    return 0;
                }
                // SAFETY: these children are created on our thread. The
                // procedure removes itself on destruction and retains no data.
                let child = unsafe { GetDlgItem(h, id) };
                if !child.is_null() {
                    unsafe { SetWindowSubclass(child, face_input, id as u64, 0) };
                }
            }
            unsafe { self.show(window) };
            return 1;
        }
        if unsafe { resize_dialog(h, self.layout, msg, wp, lp) } {
            return 1;
        }
        match msg {
            43 if wp == 14 => {
                // SAFETY: the owner-draw DC lasts for this message only.
                if let Some(info) = unsafe { window.draw_item(wp, lp) } {
                    if let Some(mut paint) = unsafe { gdi::SavedDc::save(info.hDC) } {
                        self.preview(info.rcItem, Some(&mut paint), tagPOINT::default());
                    }
                }
            }
            FACE_CLICK if self.side == 0 && self.editable => {
                let Some(bounds) = window.child_client(14) else {
                    return 0;
                };
                let click = tagPOINT {
                    x: i32::from(lp as i16),
                    y: i32::from((lp >> 16) as i16),
                };
                if let Some(k) = self.preview(bounds, None, click).filter(|k| *k >= 0) {
                    unsafe { self.select(window, k) };
                    window.focus_child(10);
                    if wp == 515 && window.is_live() {
                        unsafe { self.action(window, 22) };
                    }
                }
            }
            273 => {
                let cmd = i32::from(wp as u16);
                let event = i32::from((wp >> 16) as u16);
                match (cmd, event) {
                    (1 | 2, _) => window.end_with(i64::from(cmd)),
                    (10, 1 | 2) => {
                        // SAFETY: list 10 copies the labels displayed by show.
                        if let Some(list) = unsafe { TextList::attach(window, 10) } {
                            if let Some(index) = list.selected(1, FACE_ROWS) {
                                unsafe { self.select(window, index as i32) };
                                if event == 2 {
                                    unsafe { self.action(window, 22) };
                                }
                            }
                        }
                    }
                    (11, 1) => {
                        if let Some(index) = window
                            .combo_index(11)
                            .filter(|&i| (i as usize) < CABINET_SIDES.len())
                        {
                            self.side = index as usize;
                            unsafe { self.show(window) };
                        }
                    }
                    (12, 1) => {
                        if window
                            .combo_index(12)
                            .is_some_and(|index| self.side_finish(index))
                        {
                            unsafe { self.show(window) };
                        }
                    }
                    (15..=23, 0) => unsafe { self.action(window, cmd) },
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Open from a live editor owner. All editable values are private copies.
unsafe fn edit_faces(owner: *mut c_void, draft: json::Owned) -> Option<json::Owned> {
    let stamp = draft.view().field(c"props").stamp(0);
    // SAFETY: the form owns the draft. Ignore recursive notifications
    // while filling the list or editing a private copy of the selected row.
    let (result, editor) =
        unsafe { run_form(owner, 224, FaceEditor::new(draft), FaceEditor::message) };
    (result == 1 && stamp != editor.draft.view().field(c"props").stamp(0)).then_some(editor.draft)
}

unsafe fn front_editor(o: *mut Json) {
    if !unsafe { cabinet_has_fronts(o) } || unsafe { item_locked(o) } {
        unsafe { notice(wide_ptr!("Select an unlocked cabinet with a front first.")) };
        return;
    }
    // SAFETY: read and copy the active object before dispatching. Re-find
    // it after editing, as the owner might have switched to a different plan.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(target) = DrawingRow::capture(drawing, c"objects", o) else {
        return;
    };
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let Some(draft) = drawing.field(c"objects").resolve_child(o).duplicate() else {
        return;
    };
    let Some(edited) = (unsafe { edit_faces(app().main.get(), draft) }) else {
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    let Some(index) = target.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return;
    };
    let Some(props) = edited.into_field(c"props") else {
        return;
    };
    // SAFETY: this validated row is changed before the next message.
    unsafe { PlanEdit::from_raw(plan()) }
        .field(c"objects")
        .at(index)
        .replace(c"props", props);
    unsafe { changed(true) };
}

struct CabinetSession {
    initial: json::Owned,
    editing: std::cell::Cell<bool>,
}

impl CabinetSession {
    /// # Safety
    /// The active editor supplies a live cabinet catalog for this read.
    unsafe fn finish_draft(&self, changes: PlanRef<'_>) -> Option<json::Owned> {
        let mut draft = self.initial.view().duplicate()?;
        if changes.has(c"catalogId") {
            // SAFETY: only the private draft is changed. The catalog entry
            // is borrowed for this synchronous type change.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let next = library
                .property(c"cabinets.types")
                .field(changes.text(c"catalogId"));
            unsafe { change_type(draft.as_mut_ptr(), next.as_ptr().cast_mut(), false) };
        }
        let mut out = draft.edit();
        for value in changes.children() {
            let Some(key) = value.key() else {
                continue;
            };
            if !key.to_bytes().starts_with(b"_") && key != c"catalogId" {
                out.replace_property(key, value.duplicate());
            }
        }
        for (choice, number) in [(c"_width", c"width"), (c"_height", c"height")] {
            if changes.has(choice) && !changes.has(number) {
                let x = numeric_prefix(changes.text(choice)).map_or(0., |(x, _)| x);
                out.set_number(number, x);
            }
        }
        Some(draft)
    }
}

unsafe extern "C" fn cabinet_face_action(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(update) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(session) = InspectorContext::<CabinetSession>::lookup(context) else {
        return;
    };
    if session.editing.get() {
        return;
    }
    let _busy = TemporaryCell::new(&session.editing, true);
    // Release the inspector's changes before opening the child dialog.
    let Some((stamp, draft)) = update
        .edit(|edits| {
            let changes = edits.view();
            if !changes.flag(c"_editFace") {
                return None;
            }
            Some((changes.stamp(0), unsafe { session.finish_draft(changes) }?))
        })
        .flatten()
    else {
        return;
    };
    let before = draft.view().field(c"props").duplicate();
    let Some(edited) = (unsafe { edit_faces(h, draft) }) else {
        return;
    };
    let old = before.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let props = edited.view().field(c"props");
    let Some(refresh) = update.edit(|mut changes| {
        let mut refresh = Vec::new();
        if changes.view().stamp(0) != stamp {
            return refresh;
        }
        let face = props.field(c"face");
        if old.field(c"face").stamp(0) != face.stamp(0) {
            changes.replace(
                c"props.face",
                face.duplicate().unwrap_or_else(json::Owned::empty_array),
            );
        }
        for (side, path) in [
            (c"back", c"props.sides.back"),
            (c"left", c"props.sides.left"),
            (c"right", c"props.sides.right"),
        ] {
            let finish = props.field(c"sides").text(side);
            if old.field(c"sides").text(side) != finish {
                changes.set_text(
                    path,
                    if finish.is_empty() {
                        c"default"
                    } else {
                        finish
                    },
                );
                refresh.push(path);
            }
        }
        refresh
    }) else {
        return;
    };
    for key in refresh {
        update.refresh(key);
    }
}

/// Preserve decimal, exponent and hexadecimal parts accepted by Windows.
fn numeric_code(code: &std::ffi::CStr, start: usize) -> (f64, usize) {
    if start >= code.to_bytes().len() {
        return (0., code.to_bytes().len());
    }
    match numeric_prefix(&code[start..]) {
        Some((number, rest)) => (number, code.to_bytes().len() - rest.len()),
        None => (0., start.saturating_add(1)),
    }
}

fn compare_codes(a: &std::ffi::CStr, b: &std::ffi::CStr) -> std::cmp::Ordering {
    let (left, right) = (a.to_bytes(), b.to_bytes());
    let (mut i, mut j) = (0, 0);
    while let (Some(&l), Some(&r)) = (left.get(i), right.get(j)) {
        if l.is_ascii_digit() && r.is_ascii_digit() {
            let (x, next_i) = numeric_code(a, i);
            let (y, next_j) = numeric_code(b, j);
            if x != y {
                return compare_measure(x, y);
            }
            (i, j) = (next_i, next_j);
        } else {
            if l != r {
                return l.cmp(&r);
            }
            i += 1;
            j += 1;
        }
    }
    (left.get(i).copied().unwrap_or(0) as i8).cmp(&(right.get(j).copied().unwrap_or(0) as i8))
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let list: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if cabinet_type(o).is_null()
                    || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let lookup = SurfaceLookup::active(p);
                let unit = CabinetUnit::read(lookup, PlanRef::from_raw(o));
                let c = cabinet_data(lookup, unit.item);
                let label = unit.label();
                let mut size: [i8; 256] = [0; 256];
                let mut width: [i8; 64] = [0; 64];
                let mut height: [i8; 64] = [0; 64];
                let mut depth: [i8; 64] = [0; 64];
                let mut name: [i8; 512] = [0; 512];
                let mut hint: [i8; 512] = [0; 512];

                let type_: *mut i8 = text(c.kind, c"typeLabel".as_ptr().cast_mut());
                let mut style: *mut i8 = if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
                    c"Panels".as_ptr().cast_mut()
                } else {
                    (if (c.filler as i32) != 0
                        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
                    {
                        c"".as_ptr().cast_mut()
                    } else {
                        str(cabinet_setting(p, o, c"doorStyle".as_ptr().cast_mut()))
                    })
                };
                let material0: *mut i8 = cabinet_material(
                    p,
                    o,
                    if strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
                    {
                        c"box".as_ptr().cast_mut()
                    } else {
                        c"door".as_ptr().cast_mut()
                    },
                );
                let mut finish: *mut i8 = text(
                    material_def(scene_library(), p, material0),
                    c"name".as_ptr().cast_mut(),
                );
                if (*finish) == 0 {
                    finish = material0;
                }
                let mut door_label: [i8; 96] = [0; 96];
                snprintf(
                    &raw mut door_label as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%s".as_ptr().cast_mut(),
                    if (*style) == 0 {
                        c"-".as_ptr().cast_mut()
                    } else {
                        (if strcmp(style, c"raised".as_ptr().cast_mut()) == 0 {
                            c"Raised panel".as_ptr().cast_mut()
                        } else {
                            style
                        })
                    },
                );
                if ((door_label[0] as i32) >= 97 && (door_label[0] as i32) <= 122) {
                    {
                        let place = (&raw mut door_label as *mut i8).offset(0isize);
                        *place = ((*place as i32) + (65 - 97)) as i8;
                        *place
                    };
                }
                style = &raw mut door_label as *mut i8;
                plan_length(&raw mut width as *mut i8, c.width, p);
                plan_length(&raw mut depth as *mut i8, c.depth, p);
                plan_length(&raw mut height as *mut i8, c.height, p);
                snprintf(
                    &raw mut size as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%s \xc3\x97 %s \xc3\x97 %s".as_ptr().cast_mut(),
                    &raw mut width as *mut i8,
                    &raw mut depth as *mut i8,
                    &raw mut height as *mut i8,
                );
                let mut row: *mut Json = null_mut::<Json>();
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(rows) {
                        {
                            let r: *mut Json = at(rows, j);
                            if (is(r, c"code".as_ptr().cast_mut(), label.as_ptr().cast_mut())
                                as i32)
                                != 0
                                && (is(r, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8)
                                    as i32)
                                    != 0
                                && (is(r, c"door".as_ptr().cast_mut(), style) as i32) != 0
                                && (is(r, c"type".as_ptr().cast_mut(), type_) as i32) != 0
                                && (is(r, c"finish".as_ptr().cast_mut(), finish) as i32) != 0
                            {
                                row = r;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                if row.is_null() {
                    snprintf(
                        &raw mut hint as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s   %s   %s".as_ptr().cast_mut(),
                        &raw mut size as *mut i8,
                        style,
                        finish,
                    );
                    row = list_row(rows, c"".as_ptr().cast_mut(), &raw mut hint as *mut i8);
                    setstr(row, c"code".as_ptr().cast_mut(), label.as_ptr().cast_mut());
                    setstr(row, c"type".as_ptr().cast_mut(), type_);
                    setstr(row, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8);
                    setstr(row, c"door".as_ptr().cast_mut(), style);
                    setstr(row, c"finish".as_ptr().cast_mut(), finish);
                    setstr(row, c"id".as_ptr().cast_mut(), id(o));
                }
                setnum(
                    row,
                    c"qty".as_ptr().cast_mut(),
                    num(row, c"qty".as_ptr().cast_mut()) + 1.0f64,
                );
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%.0f    %s   %s".as_ptr().cast_mut(),
                    num(row, c"qty".as_ptr().cast_mut()),
                    label.as_ptr().cast_mut(),
                    type_,
                );
                setstr(row, c"label".as_ptr().cast_mut(), &raw mut name as *mut i8);
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        PlanEdit::from_raw(rows).sort_rows(|x, y| {
            compare_codes(x.text(c"code"), y.text(c"code"))
                .then_with(|| compare_names(x.text(c"type"), y.text(c"type")))
        });
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_command(cmd: i32) -> bool {
    if cmd < CAB_DEFAULTS || cmd > CAB_RESET {
        return false;
    }
    if cmd >= CAB_BASE && cmd <= CAB_PARTITION {
        const ITEMS: [*mut i8; 10] = [
            c"cab-base".as_ptr().cast_mut(),
            c"cab-wall".as_ptr().cast_mut(),
            c"cab-pantry".as_ptr().cast_mut(),
            c"cab-island".as_ptr().cast_mut(),
            c"cab-vanity".as_ptr().cast_mut(),
            c"cab-filler-base".as_ptr().cast_mut(),
            c"cab-filler-wall".as_ptr().cast_mut(),
            c"cab-filler-tall".as_ptr().cast_mut(),
            c"cab-shelf".as_ptr().cast_mut(),
            c"cab-partition".as_ptr().cast_mut(),
        ];
        app().item.set(item_by_id(ITEMS[(cmd - CAB_BASE) as usize]));
        begin_variant(PLACE, cmd, None);
        return true;
    }
    'cases1: {
        match cmd {
            CAB_DEFAULTS => {
                family_defaults();
            }
            CAB_LIBRARY => {
                reveal_panel(P_BROWSER, c"core/Architectural/Cabinets");
            }
            CAB_SCHEDULE => {
                show_object_report(c"cabinet-schedule");
            }
            COUNTER_DRAW | COUNTER_HOLE | SPLASH_DRAW => {
                begin_variant(
                    if (camera_placement(PLACE) as i32) != 0 {
                        SELECT_TOOL
                    } else {
                        (if cmd == SPLASH_DRAW {
                            LINE_TOOL
                        } else {
                            RECT_TOOL
                        })
                    },
                    cmd,
                    None,
                );
            }
            CAB_GENERATE => {
                if counter_from_selection() != 0 {
                    changed(true);
                } else {
                    notice(wide_ptr!("Select a cabinet with an automatic countertop."));
                }
            }
            CAB_FRONTS => {
                front_editor(app().sel.get());
            }
            CAB_SET_DEFAULT => {
                if selection_count() == 1
                    && (set_cabinet_defaults(plan(), app().sel.get()) as i32) != 0
                {
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "Select a standard base, wall or full height cabinet."
                    ));
                }
            }
            _ => {
                let mut updated: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < selection_count() {
                        {
                            let o: *mut Json = selected_at(i);
                            if cabinet_type(o).is_null()
                                || (item_locked(o) as i32) != 0
                                || (cmd != CAB_RESET && !cabinet_has_fronts(o))
                            {
                                return true;
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < selection_count() {
                        {
                            let o: *mut Json = selected_at(i);
                            if cmd == CAB_RESET {
                                let k: *mut Json = cabinet_type(o);
                                {
                                    let mut j: i32 = 0;
                                    while (j
                                        < ((size_of::<[Setting; 31]>() / size_of::<Setting>())
                                            as i32))
                                    {
                                        {
                                            let key: *mut i8 = common_fields[j as usize].path;
                                            if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize)
                                                == 0
                                            {
                                                let mut name: [i8; 768] = [0; 768];
                                                snprintf(
                                                    &raw mut name as *mut i8,
                                                    size_of::<[i8; 768]>(),
                                                    c"%s:%s".as_ptr().cast_mut(),
                                                    id(o),
                                                    key.offset(4isize),
                                                );
                                                unset(
                                                    get(plan(), c"materials".as_ptr().cast_mut()),
                                                    &raw mut name as *mut i8,
                                                );
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                                unset(o, c"props".as_ptr().cast_mut());
                                if !get(k, c"defaultProps".as_ptr().cast_mut()).is_null() {
                                    put(
                                        o,
                                        c"props".as_ptr().cast_mut(),
                                        copy(get(k, c"defaultProps".as_ptr().cast_mut())),
                                    );
                                }
                                if let Some(size) = ObjectDimensions::for_item(
                                    PlanRef::from_raw(scene_library().data),
                                    PlanRef::from_raw(plan()),
                                    PlanRef::from_raw(o),
                                ) {
                                    size.apply(PlanEdit::from_raw(o));
                                }
                            } else {
                                let key: *mut i8 = if cmd <= CAB_CLOSE_DOORS {
                                    c"openDoors".as_ptr().cast_mut()
                                } else {
                                    c"openDrawers".as_ptr().cast_mut()
                                };
                                let opening: bool =
                                    cmd == CAB_OPEN_DOORS || cmd == CAB_OPEN_DRAWERS;
                                if (flag(get(o, c"props".as_ptr().cast_mut()), key) as i32)
                                    == (opening as i32)
                                {
                                    {
                                        i += 1;
                                        continue 'cycle3;
                                    }
                                }
                                if opening {
                                    setbool(
                                        ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
                                        key,
                                        true,
                                    );
                                } else {
                                    unset(get(o, c"props".as_ptr().cast_mut()), key);
                                }
                            }
                            updated += 1;
                        }
                        i += 1;
                    }
                }
                if updated != 0 {
                    changed(true);
                }
                break 'cases1;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_draw(a: V, b: V) -> bool {
    return custom_counter_draw(a, b);
}

#[cfg(test)]
mod cabinet_code_tests {
    use super::*;

    #[test]
    fn face_rows_fill_spare_height_and_do_not_leave_a_zero_divisor() {
        let mut fixed = [4., 6., 20.];
        fit_row_heights(&mut fixed, 28.);
        assert_eq!(fixed, [4., 6., 18.]);
        let mut mixed = [0., 24., 0.];
        fit_row_heights(&mut mixed, 14.);
        assert_eq!(mixed, [1., 12., 1.]);
        let mut single = [9.25];
        fit_row_heights(&mut single, 0.5);
        assert_eq!(single, [0.5]);
        fit_row_heights(&mut [], 4.);
    }

    #[test]
    fn face_edits_keep_the_last_band_flexible_and_side_changes_private() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"case":{"type":"base","family":"base"}}}}"#,
        )
        .unwrap();
        let item=json::Owned::from_bytes(br#"{"catalogId":"case","width":24,"height":34.5,"depth":24,"props":{"face":[{"type":"door","h":24,"hinge":"left","style":"glass"},{"type":"drawer"}]}}"#).unwrap();
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            loaded: library.view(),
            library: library.view(),
        };
        let mut editor = FaceEditor::new(item.view().duplicate().unwrap());
        assert_eq!(editor.rebuild(lookup).len(), 2);
        assert!(!editor.apply(17, None));
        assert!(editor.apply(16, None));
        editor.rebuild(lookup);
        let opening = editor.rows.view().at(0);
        assert!(
            opening.is(c"type", c"opening") && !opening.has(c"hinge") && !opening.has(c"style")
        );
        assert!(editor.apply(20, None));
        editor.rebuild(lookup);
        assert_eq!(editor.rows.view().count(), 3);
        assert_eq!(editor.rows.view().at(1).num(c"h"), 12.);
        assert!(editor.apply(21, None));
        editor.rebuild(lookup);
        assert!(!editor.rows.view().at(2).has(c"h"));
        editor.side = 3;
        assert!(!editor.apply(16, None) && !editor.side_finish(-1) && !editor.side_finish(6));
        assert!(editor.side_finish(4));
        assert_eq!(
            editor.draft.view().property(c"props.sides.right").as_text(),
            c"match-front"
        );
        assert!(editor.side_finish(0));
        assert!(!editor.draft.view().field(c"props").has(c"sides"));
        assert!(item
            .view()
            .property(c"props.face")
            .at(0)
            .is(c"type", c"door"));
        assert!(!item.view().field(c"props").has(c"sides"));
    }

    #[test]
    fn overlong_fronts_offer_only_reset_and_leave_all_rows_intact_until_selected() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"case":{"type":"base","family":"base"}}}}"#,
        )
        .unwrap();
        let mut item = json::Owned::from_bytes(
            br#"{"catalogId":"case","width":24,"height":34.5,"depth":24,"props":{"face":[]}}"#,
        )
        .unwrap();
        for _ in 0..=FACE_ROWS {
            item.edit()
                .field(c"props")
                .field(c"face")
                .append_object()
                .set_text(c"type", c"drawer");
        }
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            loaded: library.view(),
            library: library.view(),
        };
        let mut editor = FaceEditor::new(item);
        assert_eq!(editor.rebuild(lookup).len(), FACE_ROWS);
        for cmd in 15..23 {
            assert!(!editor.apply(cmd, None));
        }
        assert_eq!(editor.draft.view().property(c"props.face").count(), 33);
        assert!(editor.apply(23, None));
        assert!(!editor.draft.view().field(c"props").has(c"face"));
    }

    #[test]
    fn labels_and_pull_counts_follow_the_actual_fronts() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"case":{"type":"drawer","family":"base"}}}}"#,
        )
        .unwrap();
        let mut item=json::Owned::from_bytes(br#"{"catalogId":"case","width":36.25,"height":34.5,"depth":24,"props":{"face":[{"type":"drawer"},{"type":"drawer","n":2}]}}"#).unwrap();
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            loaded: library.view(),
            library: library.view(),
        };
        let unit = CabinetUnit::read(lookup, item.view());
        assert_eq!(unit.label().as_c_str(), c"3DB36.5");
        assert_eq!(unit.hardware_count(false), 3);
        assert_eq!(unit.hardware_count(true), 4);
        let name = CString::new("y".repeat(200)).unwrap();
        item.edit().set_text(c"label", &name);
        let unit = CabinetUnit::read(lookup, item.view());
        assert_eq!(unit.label().as_bytes(), &[b'y'; 127]);
        assert_eq!(unit.automatic_label(), "3DB36.5");
        assert!(CabinetUnit::read(lookup, PlanRef::empty())
            .label()
            .is_empty());
    }

    #[test]
    fn basin_profiles_own_only_the_requested_vertices() {
        let c = Cabinet {
            u: v(1., 0.),
            d: v(0., 1.),
            ..Default::default()
        };
        let mut b = Basin {
            w: 24.,
            d: 14.,
            ..Default::default()
        };
        assert_eq!(basin_ring(c, b, 0.).view().count(), 4);
        b.r = 1.;
        assert_eq!(basin_ring(c, b, 0.).view().count(), 16);
        b.oval = true;
        assert_eq!(basin_ring(c, b, 0.).view().count(), 24);
        assert_eq!(basin_ring(c, b, -7.).view().count(), 0);
    }

    #[test]
    fn custom_island_fronts_bound_rows_cells_and_side_copies() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"case":{"type":"island","family":"island"}}}}"#,
        )
        .unwrap();
        let mut item=json::Owned::from_bytes(br#"{"catalogId":"case","width":600,"height":96,"depth":30,"props":{"doorStyle":"shaker","face":[],"sides":{"back":"match-front","left":"match-front","right":"match-front"}}}"#).unwrap();
        for _ in 0..40 {
            item.edit().field(c"props").field(c"face").append_owned(
                json::Owned::from_bytes(br#"{"type":"double-door","n":120,"style":"raised"}"#)
                    .unwrap(),
            );
        }
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            loaded: library.view(),
            library: library.view(),
        };
        let unit = CabinetUnit::read(lookup, item.view());
        let faces = unit.panels();
        let front = 32 * 36 * 2;
        assert_eq!(faces.len(), 4 * front);
        assert!(faces[..front].iter().all(|face| !face.outside));
        assert!(faces[front..].iter().all(|face| face.outside));
        assert!(faces
            .iter()
            .all(|face| face.style == c"raised" && face.row < 32 && face.kind == c"door"));
        for cap in [0, 1, 2, 7, front - 1, front + 1, 2 * front + 1] {
            let limited = unit.panels_up_to(cap);
            assert_eq!(limited.len(), cap);
            for (a, b) in limited.iter().zip(&faces) {
                assert_eq!(
                    (a.a.x, a.a.y, a.left, a.outside),
                    (b.a.x, b.a.y, b.left, b.outside)
                );
            }
        }
    }

    #[test]
    fn native_cabinet_faces_respect_writable_capacity() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"case":{"type":"base","family":"base"}}}}"#,
        )
        .unwrap();
        let item=json::Owned::from_bytes(br#"{"catalogId":"case","width":42,"depth":24,"height":36,"props":{"face":[{"type":"double-door","style":"glass"}]}}"#).unwrap();
        let lookup = SurfaceLookup {
            plan: PlanRef::empty(),
            loaded: library.view(),
            library: library.view(),
        };
        let c = cabinet_data(lookup, item.view());
        let mut out = [CabinetFace {
            row: 99,
            ..Default::default()
        }; 2];
        // SAFETY: the two trees outlive the face data. Only one of the
        // two initialized records is made available for writing.
        assert_eq!(
            unsafe { cabinet_faces(null_mut(), c, out.as_mut_ptr(), 1) },
            1
        );
        assert_eq!((out[0].row, out[1].row), (0, 99));
        assert!(out[0].left);
        assert_eq!(
            unsafe { cabinet_faces(null_mut(), c, out.as_mut_ptr(), -1) },
            0
        );
        assert_eq!(unsafe { cabinet_faces(null_mut(), c, null_mut(), 0) }, 0);
    }

    fn fit_body() -> Cabinet {
        Cabinet {
            width: 30.,
            depth: 24.,
            height: 36.,
            u: v(1., 0.),
            d: v(0., 1.),
            ..Default::default()
        }
    }

    #[test]
    fn cabinet_gaps_use_increments_and_respect_the_nearest_end() {
        let c = fit_body();
        let left = Contact::measure(c, &[v(-50., -12.), v(-10., 12.)], None, false);
        let right = Contact::measure(c, &[v(10., -12.), v(60., 12.)], None, false);
        let prefs = PlanRef::empty();
        assert_eq!(
            fit_gap(c, &[left, right], v(-2., 0.), prefs),
            Some((18., -1.))
        );
        assert_eq!(
            fit_gap(c, &[left, right], v(3., 0.), prefs),
            Some((18., 1.))
        );
        assert!(fit_gap(c, &[left], V::default(), prefs).is_none());
        assert!(fit_gap(c, &[left, right], v(20., 0.), prefs).is_none());
        let narrow = Contact { left: -9., ..right };
        assert!(fit_gap(c, &[left, narrow], v(-9.5, 0.), prefs).is_none());
        assert_eq!(
            fit_gap(
                Cabinet { filler: true, ..c },
                &[left, narrow],
                v(-9.5, 0.),
                prefs
            ),
            Some((1., -9.5))
        );
    }

    #[test]
    fn mirrored_neighbor_projection_observes_overlap_tolerance() {
        let c = Cabinet {
            u: v(0., -1.),
            d: v(-1., 0.),
            center: v(40., 10.),
            ..fit_body()
        };
        let touch = Contact::measure(c, &[v(32., -4.75), v(45., -20.)], None, false);
        assert_eq!(
            (touch.left, touch.right, touch.back, touch.front),
            (14.75, 30., -5., 8.)
        );
        assert!(!overlaps(c, &[touch], 0.));
        assert!(overlaps(c, &[touch], 0.001));
        assert!(!overlaps(c, &[], 3.));
    }

    #[test]
    fn a_cabinet_draft_skips_its_source_other_levels_and_upper_units() {
        let plan=json::Owned::from_bytes(br#"{"objects":[
          {"levelId":"A","id":"me","catalogId":"base","width":30,"height":36,"depth":24},
          {"levelId":"A","id":"side","catalogId":"base","width":30,"height":36,"depth":24,"x":30},
          {"levelId":"A","id":"upper","catalogId":"base","width":30,"height":36,"depth":24,"elevation":48},
          {"levelId":"B","id":"other","catalogId":"base","width":30,"height":36,"depth":24}
        ]}"#).unwrap();
        let lib = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"base":{"type":"base","family":"base"}}}}"#,
        )
        .unwrap();
        let lookup = SurfaceLookup {
            plan: plan.view(),
            loaded: lib.view(),
            library: lib.view(),
        };
        let draft = plan.view().field(c"objects").at(0).duplicate().unwrap();
        let unit = CabinetUnit::read(lookup, draft.view());
        let neighbors = unit.contacts();
        assert_eq!(neighbors.len(), 1);
        assert_eq!(neighbors[0].item.unwrap().id(), c"side");
        let ends = unit.exposed();
        assert!(ends.left && !ends.right);
    }

    #[test]
    fn undersized_cooktop_reports_zero_with_the_attempted_native_dimensions() {
        let mut props = json::Owned::from_bytes(br#"{"fixture":"cooktop"}"#).unwrap();
        let c = Cabinet {
            top: true,
            island: true,
            width: 80.,
            depth: 2.125,
            props: props.as_mut_ptr(),
            ..Cabinet::default()
        };
        let mut out = [Basin::default(); 2];
        out[1].w = 123.;
        // SAFETY: the property tree is live and the result holds two slots.
        assert_eq!(unsafe { cabinet_basins(c, out.as_mut_ptr()) }, 0);
        assert!(out[0].cooktop);
        assert_eq!((out[0].w, out[0].d, out[1].w), (30., 0.125, 123.));
        assert!(lay_out_basins(c, props.view(), c"").as_slice().is_empty());
    }

    #[test]
    fn double_vanity_bowls_own_their_points_and_each_has_a_faucet() {
        let spec =
            json::Owned::from_bytes(br#"{"family":"vanity","type":"vanity-double"}"#).unwrap();
        let mut item =
            json::Owned::from_bytes(br#"{"width":60,"depth":24,"props":{"vanitySink":"vessel"}}"#)
                .unwrap();
        let layout = fixture_basins(spec.view(), item.view());
        item.edit().field(c"props").set_text(c"vanitySink", c"none");
        assert!(fixture_basins(spec.view(), item.view())
            .as_slice()
            .is_empty());
        let bowls = layout.as_slice();
        assert_eq!(bowls.len(), 2);
        assert_eq!(bowls[0].center.x, -16.);
        assert_eq!(bowls[1].center.x, 16.);
        assert!(bowls
            .iter()
            .all(|b| b.show_faucet && b.vessel && b.w == b.d));
    }

    #[test]
    fn island_sink_seating_and_cooktop_use_the_available_depth() {
        let spec = json::Owned::from_bytes(br#"{"family":"island"}"#).unwrap();
        let mut item = json::Owned::from_bytes(
            br#"{"width":60,"depth":30,"props":{"seating":100,"fixture":"cooktop"}}"#,
        )
        .unwrap();
        let cooktop = fixture_basins(spec.view(), item.view());
        assert_eq!(cooktop.as_slice().len(), 1);
        assert!(cooktop.as_slice()[0].cooktop);
        assert_eq!(cooktop.as_slice()[0].d, 10.);
        let mut props = item.edit().into_field(c"props");
        props.set_text(c"fixture", c"sink");
        props.set_text(c"sink", c"double");
        let sink = fixture_basins(spec.view(), item.view());
        assert_eq!(sink.as_slice().len(), 2);
        assert!(sink.as_slice()[0].show_faucet);
        assert!(!sink.as_slice()[1].show_faucet);
        assert_eq!(sink.as_slice()[0].d, 4.);
    }

    #[test]
    fn sort_by_width_then_suffix() {
        assert!(compare_codes(c"B9", c"B12").is_lt());
        assert!(compare_codes(c"B09", c"B9").is_eq());
        assert!(compare_codes(c"W24.5D2", c"W24.5D10").is_lt());
        assert!(compare_codes(c"W0x10", c"W16").is_eq());
        assert!(compare_codes(c"W1e2", c"W99").is_gt());
        assert!(compare_codes(c"W", c"W1").is_lt());
    }
}
