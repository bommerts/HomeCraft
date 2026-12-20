use crate::*;
use std::ffi::CStr;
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

fn cabinet_data<'a>(lookup: SurfaceLookup<'a>, item: PlanRef<'a>) -> Cabinet {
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
pub unsafe extern "C" fn basin_outline(c: Cabinet, b: Basin, grow: f64) -> *mut Json {
    let ring: *mut Json = node(ARRAY);
    let hw: f64 = b.w * 0.5f64 + grow;
    let hd: f64 = b.d * 0.5f64 + grow;
    if hw <= 0.0f64 || hd <= 0.0f64 {
        return ring;
    }
    let radius: f64 = clamp(b.r + grow, 0.0f64, fmin(hw, hd) - 0.001f64);
    let steps: i32 = if radius > 0.05f64 { 4 } else { 1 };
    {
        let mut i: i32 = 0;
        while (i
            < (if (b.oval as i32) != 0 {
                24
            } else {
                (4 * steps)
            }))
        {
            {
                let k: i32 = i / steps;
                let a: f64 = if (b.oval as i32) != 0 {
                    (((i as f64) * 3.141592653589793f64) / 12.0f64)
                } else {
                    ((((k as f64) - 1.0f64)
                        + ((i % steps) as f64)
                            / ((if steps > 1 { (steps - 1) } else { 1 }) as f64))
                        * 3.141592653589793f64
                        * 0.5f64)
                };
                let x: f64 = (if (b.oval as i32) != 0 {
                    (hw * cos(a))
                } else {
                    (((if k < 2 { 1 } else { (-1i32) }) as f64) * (hw - radius) + radius * cos(a))
                });
                let y: f64 = if (b.oval as i32) != 0 {
                    (hd * sin(a))
                } else {
                    (((if k == 0 || k == 3 { (-1i32) } else { 1 }) as f64) * (hd - radius)
                        + radius * sin(a))
                };
                push(ring, point(cabinet_xy(c, b.center.x + x, b.center.y + y)));
            }
            i += 1;
        }
    }
    normalize_outline(ring);
    return ring;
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

unsafe fn preview_at(item: *mut Json, cursor: V, w: *mut Json, ok: *mut bool) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(item));
    if !get(item, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(item, c"defaultProps".as_ptr().cast_mut())),
        );
    }
    unset(
        get(o, c"props".as_ptr().cast_mut()),
        c"_place".as_ptr().cast_mut(),
    );
    if let Some(size) = ObjectDimensions::for_item(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
        PlanRef::from_raw(o),
    ) {
        size.apply(PlanEdit::from_raw(o));
    }
    if !get(app().tool_options.get(), c"width".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            clamp(
                num(app().tool_options.get(), c"width".as_ptr().cast_mut()),
                0.25f64,
                600.0f64,
            ),
        );
    }
    let island: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"cab-island".as_ptr().cast_mut(),
    );
    let free0: bool = keydown(17);
    let mut angle: f64 = app().placement_angle.get();
    let mut q: V = cursor;
    if !w.is_null() && !island && !free0 {
        let mut normal: V = perp(unit(vec(w)));
        let on: V = closest(
            cursor,
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        );
        if dot(normal, sub(cursor, on)) < 0.0f64 {
            normal = mul(normal, -1i32 as f64);
        }
        let d: f64 = fabs(cos(angle)) * num(o, c"depth".as_ptr().cast_mut())
            + fabs(sin(angle)) * num(o, c"width".as_ptr().cast_mut());
        q = add(
            on,
            mul(
                normal,
                (num(w, c"thickness".as_ptr().cast_mut()) + d) * 0.5f64,
            ),
        );
        angle += atan2(-normal.x, normal.y);
    } else if !free0 {
        q = v(round(q.x), round(q.y));
    }
    setxy(o, q);
    setnum(o, c"rotation".as_ptr().cast_mut(), angle);
    let tol: f64 = clamp(12.0f64 / fmax(0.05f64, tool_zoom()), 3.0f64, 10.0f64);
    (*ok) = (free0 as i32) != 0 || (cabinet_fit(plan(), o, cursor, tol, true) as i32) != 0;
    if (*ok as i32) != 0
        && ((is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"cab-corner-base".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-wall-corner".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-end-base".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-shelf-end".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        // SAFETY: the draft is separate from the active drawing.
        let unit =
            unsafe { CabinetUnit::read(SurfaceLookup::active(plan()), PlanRef::from_raw(o)) };
        let corner = unit.kind.to_bytes().windows(6).any(|s| s == b"corner");
        let c = unit.body;
        if unit
            .contacts()
            .iter()
            .any(|b| b.in_band(c) && corner == b.wall() && fabs(b.left - c.width * 0.5) < 0.5)
        {
            setbool(o, c"mirrored".as_ptr().cast_mut(), true);
        }
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_preview(item: *mut Json, cursor: V, ok: *mut bool) -> *mut Json {
    (*ok) = false;
    if cabinet_type(item).is_null() {
        return null_mut::<Json>();
    }
    let w: *mut Json = nearest_wall(
        cursor,
        fmax(
            num(item, c"depth".as_ptr().cast_mut()) * 0.5f64 + 6.0f64,
            if app().view.get() == PLAN_VIEW {
                (14.0f64 / fmax(tool_zoom(), 0.05f64))
            } else {
                8.0f64
            },
        ),
        null_mut::<Json>(),
    );
    let o: *mut Json = preview_at(item, cursor, w, ok);
    let wall: bool = is(
        item,
        c"id".as_ptr().cast_mut(),
        c"cab-wall".as_ptr().cast_mut(),
    );
    if w.is_null()
        || (!wall
            && !is(
                item,
                c"id".as_ptr().cast_mut(),
                c"cab-base".as_ptr().cast_mut(),
            ))
        || !get(app().tool_options.get(), c"width".as_ptr().cast_mut()).is_null()
        || (keydown(17) as i32) != 0
    {
        return o;
    }
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if w == other
                    || !here(other)
                    || (is(
                        other,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || fabs(dot(u, unit(vec(other)))) > 0.02f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if dist(
                    cursor,
                    closest(
                        cursor,
                        pt(other, c"a".as_ptr().cast_mut()),
                        pt(other, c"b".as_ptr().cast_mut()),
                    ),
                ) > ((if (wall as i32) != 0 { 16 } else { 23 }) as f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fits: bool = false;
                let corner: *mut Json = preview_at(
                    item_by_id(if (wall as i32) != 0 {
                        c"cab-wall-corner".as_ptr().cast_mut()
                    } else {
                        c"cab-corner-base".as_ptr().cast_mut()
                    }),
                    cursor,
                    w,
                    &raw mut fits,
                );
                if fits {
                    let c: Cabinet = cabinet(plan(), corner);
                    let mut pts: [V; 4] = [V::default(); 4];
                    outline(walls, other, &raw mut pts as *mut V);
                    let edge = Contact::measure(c, &pts, None, false);
                    if fabs(edge.left - c.width * 0.5f64) < 0.5f64
                        || fabs(edge.right + c.width * 0.5f64) < 0.5f64
                    {
                        drop(o);
                        (*ok) = true;
                        return corner;
                    }
                }
                drop(corner);
            }
            i += 1;
        }
    }
    return o;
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

unsafe fn doors_for(p: *mut Json, c: Cabinet, width: f64) -> i32 {
    let n: i32 = clamp(num(c.props, c"doors".as_ptr().cast_mut()), 0.0f64, 2.0f64) as i32;
    return if n != 0 {
        n
    } else {
        (if width - 1.5f64
            <= number(cfg(p), c"autoDoorThreshold".as_ptr().cast_mut(), 24.0f64) + 1e-06f64
        {
            1
        } else {
            2
        })
    };
}

unsafe fn drawers(c: Cabinet) -> i32 {
    let initial: i32 = if strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0 {
        3
    } else {
        (if strcmp(c.type_, c"base".as_ptr().cast_mut()) == 0
            || (c.island as i32) != 0
            || strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        {
            1
        } else {
            0
        })
    };
    return clamp(
        round(number(
            c.props,
            c"drawers".as_ptr().cast_mut(),
            initial as f64,
        )),
        0.0f64,
        4.0f64,
    ) as i32;
}

unsafe fn add_row(rows: *mut Json, type_: *mut i8, h: f64, n: i32) {
    let r: *mut Json = push(rows, node(OBJECT));
    setstr(r, c"type".as_ptr().cast_mut(), type_);
    if h > 0.0f64 {
        setnum(r, c"h".as_ptr().cast_mut(), h);
    }
    if n > 1 {
        setnum(r, c"n".as_ptr().cast_mut(), n as f64);
    }
}

unsafe fn editable_front(c: Cabinet) -> bool {
    const KINDS: [*mut i8; 11] = [
        c"base".as_ptr().cast_mut(),
        c"drawer".as_ptr().cast_mut(),
        c"sink".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
        c"wall-glass".as_ptr().cast_mut(),
        c"pantry".as_ptr().cast_mut(),
        c"linen".as_ptr().cast_mut(),
        c"vanity".as_ptr().cast_mut(),
        c"vanity-double".as_ptr().cast_mut(),
        c"island".as_ptr().cast_mut(),
        c"oven".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 11]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(c.type_, KINDS[i as usize]) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn drawer_stack(rows: *mut Json, mut n: i32, height: f64) {
    n = if n > 0 { n } else { 1 };
    let top: f64 = fmin(6.5f64, height / (n as f64));
    let rest: f64 = height - top;
    if n == 2 {
        add_row(rows, c"drawer".as_ptr().cast_mut(), height * 0.5f64, 1);
    }
    if n == 3 || n == 4 {
        add_row(rows, c"drawer".as_ptr().cast_mut(), top, 1);
        if n == 3 {
            add_row(
                rows,
                c"drawer".as_ptr().cast_mut(),
                fmin(11.0f64, rest * 0.5f64),
                1,
            );
        } else {
            add_row(rows, c"drawer".as_ptr().cast_mut(), rest * 0.28f64, 1);
            add_row(rows, c"drawer".as_ptr().cast_mut(), rest * 0.33f64, 1);
        }
    }
    add_row(rows, c"drawer".as_ptr().cast_mut(), 0.0f64, 1);
}

unsafe fn default_rows(p: *mut Json, c: Cabinet, w: f64, type_: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let h: f64 = c.height - c.toe;
    if c.filler {
        add_row(rows, c"blank".as_ptr().cast_mut(), 0.0f64, 1);
        return rows;
    }
    if strcmp(type_, c"drawer".as_ptr().cast_mut()) == 0 {
        drawer_stack(
            rows,
            if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 || (c.island as i32) != 0
            {
                3
            } else {
                drawers(c)
            },
            h,
        );
        return rows;
    }
    if strcmp(type_, c"wall-open".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"shelf-end".as_ptr().cast_mut()) == 0
        || (!(strcmp(type_, c"oven".as_ptr().cast_mut()) == 0)
            && !is(
                c.props,
                c"sink".as_ptr().cast_mut(),
                c"farmhouse".as_ptr().cast_mut(),
            )
            && strcmp(
                str(cabinet_setting(
                    p,
                    c.owner,
                    c"doorStyle".as_ptr().cast_mut(),
                )),
                c"open".as_ptr().cast_mut(),
            ) == 0)
    {
        return rows;
    }
    if strcmp(type_, c"pantry".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"linen".as_ptr().cast_mut()) == 0
    {
        let linen: bool = strcmp(type_, c"linen".as_ptr().cast_mut()) == 0;
        add_row(
            rows,
            c"door".as_ptr().cast_mut(),
            if (linen as i32) != 0 {
                (h - fmin(h * 0.4f64, 30.0f64) - 6.0f64)
            } else {
                (h - round(h * 0.56f64))
            },
            1,
        );
        if linen {
            add_row(rows, c"drawer".as_ptr().cast_mut(), 6.0f64, 1);
        }
    } else if strcmp(type_, c"oven".as_ptr().cast_mut()) == 0 {
        let drawer: f64 = fmin(10.0f64, h * 0.12f64);
        let oven: f64 = clamp((h - drawer - 12.0f64) / 2.0f64, 12.0f64, 28.5f64);
        if h - drawer - 2.0f64 * oven > 4.0f64 {
            add_row(
                rows,
                c"door".as_ptr().cast_mut(),
                h - drawer - 2.0f64 * oven,
                1,
            );
        }
        add_row(rows, c"appliance".as_ptr().cast_mut(), oven, 1);
        add_row(rows, c"appliance".as_ptr().cast_mut(), oven, 1);
        add_row(rows, c"drawer".as_ptr().cast_mut(), 0.0f64, 1);
        return rows;
    } else if strcmp(type_, c"sink".as_ptr().cast_mut()) == 0 || (c.vanity as i32) != 0 {
        if !is(
            c.props,
            c"sink".as_ptr().cast_mut(),
            c"farmhouse".as_ptr().cast_mut(),
        ) {
            add_row(
                rows,
                c"false-drawer".as_ptr().cast_mut(),
                fmin(6.0f64, h / 3.0f64),
                1,
            );
        }
    } else if strcmp(type_, c"base".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"corner".as_ptr().cast_mut()) == 0
        || (c.island as i32) != 0
    {
        let n: i32 = drawers(c);
        if n == 1 {
            add_row(
                rows,
                c"drawer".as_ptr().cast_mut(),
                fmin(6.0f64, h / 3.0f64),
                if w >= 30.0f64 && doors_for(p, c, w) == 2 {
                    2
                } else {
                    1
                },
            );
        } else if n > 1 {
            if (h - 6.5f64 * (n as f64) < 12.0f64) {
                drawer_stack(rows, n, h);
                return rows;
            }
            {
                let mut i: i32 = 0;
                while i < n {
                    add_row(rows, c"drawer".as_ptr().cast_mut(), 6.5f64, 1);
                    i += 1;
                }
            }
        }
    }
    add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
    return rows;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Fronts {
    pub plan: *mut Json,
    pub c: Cabinet,
    pub items: *mut CabinetFace,
    pub n: i32,
    pub cap: i32,
    pub door: *mut i8,
    pub drawer: *mut i8,
}
unsafe fn face_item(
    f: *mut Fronts,
    kind: *mut i8,
    a: V,
    b: V,
    bottom: f64,
    top: f64,
    row: i32,
    left: bool,
    mut style: *mut i8,
) {
    if (*f).n >= (*f).cap || dist(a, b) < 0.01f64 || top <= bottom + 0.01f64 {
        return;
    }
    let drawer: bool = strcmp(kind, c"drawer".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"false-drawer".as_ptr().cast_mut()) == 0;
    if style.is_null() || (*style) == 0 || strcmp(style, c"open".as_ptr().cast_mut()) == 0 {
        style = if (drawer as i32) != 0 {
            (*f).drawer
        } else {
            (*f).door
        };
    }
    (*(*f).items.offset({
        let old = (*f).n;
        (*f).n += 1;
        old
    } as isize)) = CabinetFace {
        kind: kind,
        style: style,
        a: a,
        b: b,
        bottom: bottom,
        top: top,
        row: row,
        left: left,
        low_pull: ((*f).c.wall as i32) != 0 || bottom > 40.0f64,
        ..Default::default()
    };
}

unsafe fn row_heights(rows: *mut Json, span: f64, h: *mut f64) -> i32 {
    let n: i32 = fmin(count(rows) as f64, 32.0f64) as i32;
    if n <= 0 {
        return 0;
    }
    let mut fixed: f64 = 0.0f64;
    let mut flexible: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*h.offset(i as isize)) = clamp(
                    num(at(rows, i), c"h".as_ptr().cast_mut()),
                    0.0f64,
                    10000.0f64,
                );
                if i == n - 1 && flexible == 0 {
                    (*h.offset(i as isize)) = 0.0f64;
                }
                if (*h.offset(i as isize)) != 0.0 {
                    fixed += *h.offset(i as isize);
                } else {
                    flexible += 1;
                }
            }
            i += 1;
        }
    }
    let minimum: f64 = fmin(1.0f64, span / (n as f64));
    let fit: f64 = if fixed > 0.0f64 {
        clamp((span - minimum * (flexible as f64)) / fixed, 0.0f64, 1.0f64)
    } else {
        1.0f64
    };
    let remaining: f64 = (span - fixed * fit) / (flexible as f64);
    {
        let mut i: i32 = 0;
        while i < n {
            (*h.offset(i as isize)) = if (*h.offset(i as isize)) != 0.0 {
                ((*h.offset(i as isize)) * fit)
            } else {
                remaining
            };
            i += 1;
        }
    }
    return n;
}

// A 600 inch island can have 17 sections, each with two top drawers.

fn face_cells(c: Cabinet, r: PlanRef<'_>) -> i32 {
    return clamp(
        round(r.number(c"n", 1.0f64)),
        1.0f64,
        (if (c.island as i32) != 0 { 36 } else { 6 }) as f64,
    ) as i32;
}

unsafe fn face_rows(f: *mut Fronts, rows: *mut Json, a: V, b: V, bottom: f64, mut top: f64) {
    let mut h: [f64; 32] = [0.0; 32];
    let n: i32 = row_heights(rows, top - bottom, &raw mut h as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let row: *mut Json = at(rows, i);
                let key: *mut i8 = text(row, c"type".as_ptr().cast_mut());
                let style: *mut i8 = text(row, c"style".as_ptr().cast_mut());
                let cells: i32 = face_cells((*f).c, PlanRef::from_raw(row));
                let low: f64 = top - h[i as usize];
                let step: V = mul(sub(b, a), 1.0f64 / (cells as f64));
                {
                    let mut j: i32 = 0;
                    while j < cells {
                        {
                            let x: V = add(a, mul(step, j as f64));
                            let y: V = add(x, step);
                            let auto0: bool = strcmp(key, c"door".as_ptr().cast_mut()) == 0;
                            let two: bool = strcmp(key, c"double-door".as_ptr().cast_mut()) == 0
                                || ((auto0 as i32) != 0
                                    && doors_for((*f).plan, (*f).c, length(step)) == 2);
                            if two {
                                let mid: V = mul(add(x, y), 0.5f64);
                                face_item(
                                    f,
                                    c"door".as_ptr().cast_mut(),
                                    x,
                                    mid,
                                    low,
                                    top,
                                    i,
                                    true,
                                    style,
                                );
                                face_item(
                                    f,
                                    c"door".as_ptr().cast_mut(),
                                    mid,
                                    y,
                                    low,
                                    top,
                                    i,
                                    false,
                                    style,
                                );
                            } else {
                                let left: bool = strcmp(key, c"door-left".as_ptr().cast_mut()) == 0
                                    || ((auto0 as i32) != 0
                                        && (if cells > 1 && (j == 0 || j == cells - 1) {
                                            ((j == 0) as i32)
                                        } else {
                                            (is(
                                                if !get(row, c"hinge".as_ptr().cast_mut()).is_null()
                                                {
                                                    row
                                                } else {
                                                    (*f).c.props
                                                },
                                                c"hinge".as_ptr().cast_mut(),
                                                c"left".as_ptr().cast_mut(),
                                            ) as i32)
                                        }) != 0);
                                let kind: *mut i8 = if (auto0 as i32) != 0
                                    || strcmp(key, c"door-left".as_ptr().cast_mut()) == 0
                                    || strcmp(key, c"door-right".as_ptr().cast_mut()) == 0
                                {
                                    c"door".as_ptr().cast_mut()
                                } else {
                                    (if strcmp(key, c"drawer".as_ptr().cast_mut()) == 0 {
                                        c"drawer".as_ptr().cast_mut()
                                    } else {
                                        (if strcmp(key, c"false-drawer".as_ptr().cast_mut()) == 0 {
                                            c"false-drawer".as_ptr().cast_mut()
                                        } else {
                                            (if strcmp(key, c"opening".as_ptr().cast_mut()) == 0 {
                                                c"opening".as_ptr().cast_mut()
                                            } else {
                                                (if strcmp(key, c"appliance".as_ptr().cast_mut())
                                                    == 0
                                                {
                                                    c"appliance".as_ptr().cast_mut()
                                                } else {
                                                    c"panel".as_ptr().cast_mut()
                                                })
                                            })
                                        })
                                    })
                                };
                                face_item(f, kind, x, y, low, top, i, left, style);
                            }
                        }
                        j += 1;
                    }
                }
                top = low;
            }
            i += 1;
        }
    }
}

unsafe fn face_span(f: *mut Fronts, start: f64, end: f64, kind: *mut i8) {
    let c: Cabinet = (*f).c;
    if end <= start + 0.1f64 {
        return;
    }
    let rows: *mut Json = default_rows((*f).plan, c, end - start, kind);
    face_rows(
        f,
        rows,
        cabinet_xy(c, start, c.depth * 0.5f64),
        cabinet_xy(c, end, c.depth * 0.5f64),
        c.toe,
        c.height,
    );
    drop(rows);
}

unsafe fn island_modules(f: *mut Fronts, start: f64, end: f64) {
    let n: i32 = clamp(ceil((end - start) / 36.0f64 - 1e-06f64), 1.0f64, 64.0f64) as i32;
    let dx: f64 = (end - start) / (n as f64);
    {
        let mut i: i32 = 0;
        while i < n {
            face_span(
                f,
                start + dx * (i as f64),
                start + dx * ((i + 1) as f64),
                c"base".as_ptr().cast_mut(),
            );
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    out: *mut CabinetFace,
    cap: i32,
) -> i32 {
    if c.kind.is_null()
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0
    {
        return 0;
    }
    let door: *mut i8 = str(cabinet_setting(
        p,
        c.owner,
        c"doorStyle".as_ptr().cast_mut(),
    ));
    let mut drawer: *mut i8 = str(cabinet_setting(
        p,
        c.owner,
        c"drawerStyle".as_ptr().cast_mut(),
    ));
    if (*drawer) == 0 || strcmp(drawer, c"open".as_ptr().cast_mut()) == 0 {
        drawer = if strcmp(door, c"open".as_ptr().cast_mut()) == 0
            || strcmp(door, c"glass".as_ptr().cast_mut()) == 0
        {
            c"shaker".as_ptr().cast_mut()
        } else {
            door
        };
    }
    let mut f: Fronts = Fronts {
        plan: p,
        c: c,
        items: out,
        n: 0,
        cap: cap,
        door: door,
        drawer: drawer,
    };
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let mut h: f64 = c.height;
    let mut a: V = cabinet_xy(c, -w, d);
    let mut b: V = cabinet_xy(c, w, d);
    if (strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && !is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        ))
        || strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
    {
        let fp: Footprint = cabinet_outline(c, false);
        let mirrored: bool = cross(c.u, c.d) < 0.0f64;
        {
            let mut e: i32 = 0;
            'cycle1: while e < fp.n {
                {
                    let i: i32 = if (mirrored as i32) != 0 {
                        ((2 * fp.n - 2 - e) % fp.n)
                    } else {
                        e
                    };
                    if fp.edge[i as usize] != CAB_FRONT {
                        {
                            e += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut x: V = fp.pt[((i + 1) % fp.n) as usize];
                    let mut y: V = fp.pt[i as usize];
                    let row: i32 = if f.n != 0 { (-1i32) } else { 0 };
                    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
                        let leg: f64 = fmin(24.0f64, fmin(c.width, c.depth) - 6.0f64);
                        let inner: V = cabinet_xy(c, leg - w, leg - d);
                        face_item(
                            &raw mut f,
                            c"door".as_ptr().cast_mut(),
                            x,
                            y,
                            c.toe,
                            h,
                            row,
                            dist(y, inner) < dist(x, inner),
                            null_mut::<i8>(),
                        );
                    } else if !(strcmp(door, c"open".as_ptr().cast_mut()) == 0)
                        && strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
                    {
                        if doors_for(p, c, dist(x, y)) == 2 {
                            let mid: V = mul(add(x, y), 0.5f64);
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                x,
                                mid,
                                c.toe,
                                h,
                                row,
                                true,
                                null_mut::<i8>(),
                            );
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                mid,
                                y,
                                c.toe,
                                h,
                                row,
                                false,
                                null_mut::<i8>(),
                            );
                        } else {
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                x,
                                y,
                                c.toe,
                                h,
                                row,
                                (is(
                                    c.props,
                                    c"hinge".as_ptr().cast_mut(),
                                    c"left".as_ptr().cast_mut(),
                                ) as i32)
                                    != (mirrored as i32),
                                null_mut::<i8>(),
                            );
                        }
                    } else if !(strcmp(door, c"open".as_ptr().cast_mut()) == 0)
                        && dist(x, y) > 0.5f64
                    {
                        let panel: bool = fabs(dot(sub(x, y), c.d)) < 0.01f64;
                        if !panel && fp.n == 4 {
                            if mirrored {
                                y = add(y, mul(unit(sub(x, y)), 0.75f64));
                            } else {
                                x = add(x, mul(unit(sub(y, x)), 0.75f64));
                            }
                        }
                        face_item(
                            &raw mut f,
                            if (panel as i32) != 0 {
                                c"panel".as_ptr().cast_mut()
                            } else {
                                c"door".as_ptr().cast_mut()
                            },
                            x,
                            y,
                            c.toe,
                            h,
                            row,
                            !mirrored,
                            null_mut::<i8>(),
                        );
                    }
                }
                e += 1;
            }
        }
        return f.n;
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
        let leg: f64 = fmin(24.0f64, fmin(c.width, c.depth) - 6.0f64);
        let panel: f64 = clamp(leg, 0.0f64, fmax(0.0f64, c.width - 9.0f64));
        let span: f64 = c.width - panel;
        let split: V = add(a, mul(c.u, panel));
        face_item(
            &raw mut f,
            c"panel".as_ptr().cast_mut(),
            a,
            split,
            c.toe,
            h,
            0,
            false,
            c"slab".as_ptr().cast_mut(),
        );
        let rows: *mut Json = node(ARRAY);
        add_row(
            rows,
            c"drawer".as_ptr().cast_mut(),
            fmin(6.0f64, (h - c.toe) / 3.0f64),
            if span >= 30.0f64 && doors_for(p, c, span) == 2 {
                2
            } else {
                1
            },
        );
        add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
        setstr(
            at(rows, 1),
            c"hinge".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        );
        face_rows(&raw mut f, rows, split, b, c.toe, h);
        drop(rows);
        return f.n;
    }
    let custom: *mut Json = (if (editable_front(c) as i32) != 0 {
        get(c.props, c"face".as_ptr().cast_mut())
    } else {
        null_mut::<Json>()
    });
    if ((c.island as i32) != 0 || strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0)
        && count(custom) == 0
        && strcmp(door, c"open".as_ptr().cast_mut()) == 0
    {
    } else if (c.island as i32) != 0 && count(custom) == 0 {
        if (is(
            c.props,
            c"fixture".as_ptr().cast_mut(),
            c"sink".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                c.props,
                c"fixture".as_ptr().cast_mut(),
                c"cooktop".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let half: f64 = fmin(18.0f64, w);
            island_modules(&raw mut f, -w, -half);
            face_span(
                &raw mut f,
                -half,
                half,
                if (is(
                    c.props,
                    c"fixture".as_ptr().cast_mut(),
                    c"sink".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"sink".as_ptr().cast_mut()
                } else {
                    c"drawer".as_ptr().cast_mut()
                },
            );
            island_modules(&raw mut f, half, w);
        } else {
            island_modules(&raw mut f, -w, w);
        }
    } else if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 && count(custom) == 0 {
        let bank: f64 = fmin(w, clamp(c.width * 0.22f64, 12.0f64, 18.0f64) * 0.5f64);
        face_span(&raw mut f, -w, -bank, c"vanity".as_ptr().cast_mut());
        face_span(&raw mut f, -bank, bank, c"drawer".as_ptr().cast_mut());
        face_span(&raw mut f, bank, w, c"vanity".as_ptr().cast_mut());
    } else {
        let blind: V = blind_widths(p, c);
        if blind.x > 0.1f64 {
            let x: V = add(a, mul(c.u, blind.x));
            face_item(
                &raw mut f,
                c"panel".as_ptr().cast_mut(),
                a,
                x,
                c.toe,
                h,
                -1i32,
                false,
                c"slab".as_ptr().cast_mut(),
            );
            a = x;
        }
        if blind.y > 0.1f64 {
            let x: V = sub(b, mul(c.u, blind.y));
            face_item(
                &raw mut f,
                c"panel".as_ptr().cast_mut(),
                x,
                b,
                c.toe,
                h,
                -1i32,
                false,
                c"slab".as_ptr().cast_mut(),
            );
            b = x;
        }
        if let Some(bowl) = cabinet_bowls(c).as_slice().first().filter(|b| b.apron) {
            let half: f64 = bowl.w * 0.5f64;
            let x: V = cabinet_xy(c, -half, d);
            let y: V = cabinet_xy(c, half, d);
            face_item(
                &raw mut f,
                c"apron".as_ptr().cast_mut(),
                x,
                y,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            face_item(
                &raw mut f,
                c"false-drawer".as_ptr().cast_mut(),
                a,
                x,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            face_item(
                &raw mut f,
                c"false-drawer".as_ptr().cast_mut(),
                y,
                b,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            h -= 9.0f64;
        }
        let mut bottom: f64 = c.toe;
        if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
            let side: f64 = clamp(
                number(c.props, c"panel".as_ptr().cast_mut(), 1.5f64),
                0.5f64,
                fmin(3.0f64, w * 0.5f64),
            );
            bottom = fmax(0.0f64, h - clamp(h - 66.0f64, 12.0f64, 18.0f64));
            a = add(a, mul(c.u, side));
            b = sub(b, mul(c.u, side));
        }
        let rows: *mut Json = if count(custom) != 0 {
            custom
        } else {
            default_rows(p, c, dist(a, b), c.type_)
        };
        face_rows(&raw mut f, rows, a, b, bottom, h);
        if rows != custom {
            drop(rows);
        }
    }
    let sides: *mut Json = get(c.props, c"sides".as_ptr().cast_mut());
    if !sides.is_null() && (editable_front(c) as i32) != 0 {
        let keys: [*mut i8; 3] = [
            c"back".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ];
        let backL: V = cabinet_xy(c, -w, (-d) + c.seat);
        let backR: V = cabinet_xy(c, w, (-d) + c.seat);
        let left: V = cabinet_xy(c, -w, d);
        let right: V = cabinet_xy(c, w, d);
        let starts: [V; 3] = [backR, backL, right];
        let ends: [V; 3] = [backL, left, backR];
        let front: i32 = f.n;
        let ends_visible: CabinetEnds = exposed_ends(p, c);
        {
            let mut i: i32 = 0;
            'cycle2: while i < 3 {
                {
                    let kind: *mut i8 = text(sides, keys[i as usize]);
                    if strcmp(kind, c"match-front".as_ptr().cast_mut()) == 0 {
                        {
                            let mut j: i32 = 0;
                            while j < front && f.n < cap {
                                {
                                    let mut item: CabinetFace = *out.offset(j as isize);
                                    let step: V = mul(
                                        sub(ends[i as usize], starts[i as usize]),
                                        1.0f64 / c.width,
                                    );
                                    item.a = add(
                                        starts[i as usize],
                                        mul(step, dot(sub(item.a, left), c.u)),
                                    );
                                    item.b = add(
                                        starts[i as usize],
                                        mul(step, dot(sub(item.b, left), c.u)),
                                    );
                                    (*out.offset({
                                        let old = f.n;
                                        f.n += 1;
                                        old
                                    } as isize)) = item;
                                }
                                j += 1;
                            }
                        }
                    } else if strcmp(kind, c"paneled".as_ptr().cast_mut()) == 0
                        || strcmp(kind, c"auto-paneled".as_ptr().cast_mut()) == 0
                    {
                        if strcmp(kind, c"auto-paneled".as_ptr().cast_mut()) == 0
                            && (if i == 0 {
                                (c.island as i32)
                            } else {
                                (if i == 1 {
                                    (ends_visible.left as i32)
                                } else {
                                    (ends_visible.right as i32)
                                })
                            }) == 0
                        {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        face_item(
                            &raw mut f,
                            c"panel".as_ptr().cast_mut(),
                            starts[i as usize],
                            ends[i as usize],
                            c.toe,
                            c.height,
                            -1i32,
                            false,
                            door,
                        );
                    }
                }
                i += 1;
            }
        }
        {
            let mut j: i32 = front;
            while j < f.n {
                (*out.offset(j as isize)).outside = true;
                j += 1;
            }
        }
    }
    return f.n;
}

#[no_mangle]
pub unsafe extern "C" fn all_cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    n: *mut i32,
) -> *mut CabinetFace {
    let face: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
    let rows: i32 = fmin(32.0f64, count(face) as f64) as i32;
    let mut cap: i32 = if (c.island as i32) != 0 {
        (6 * (clamp(ceil(c.width / 36.0f64) + 3.0f64, 4.0f64, 132.0f64) as i32))
    } else {
        16
    };
    if rows != 0 && (editable_front(c) as i32) != 0 {
        cap = 6;
        {
            let mut i: i32 = 0;
            while i < rows {
                cap += 2 * face_cells(c, PlanRef::from_raw(at(face, i)));
                i += 1;
            }
        }
    }
    let sides: *mut Json = get(c.props, c"sides".as_ptr().cast_mut());
    let copies: i32 = 1
        + (is(
            sides,
            c"back".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32)
        + (is(
            sides,
            c"left".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32)
        + (is(
            sides,
            c"right".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32);
    cap = cap * copies + 3;
    let items: *mut CabinetFace = (resize(
        null_mut::<c_void>(),
        ((cap as usize) * size_of::<CabinetFace>()),
    ) as *mut CabinetFace);
    (*n) = cabinet_faces(p, c, items, cap);
    return items;
}

unsafe fn label_num(out: *mut i8, value: f64) {
    snprintf(
        out,
        24usize,
        c"%.12g".as_ptr().cast_mut(),
        round(value * 2.0f64) * 0.5f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_label(p: *mut Json, o: *mut Json, label: *mut i8) {
    let c: Cabinet = cabinet(p, o);
    (*label) = 0 as i8;
    if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        snprintf(
            label,
            128usize,
            c"%s".as_ptr().cast_mut(),
            text(o, c"label".as_ptr().cast_mut()),
        );
        return;
    }
    if c.kind.is_null()
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
    {
        return;
    }
    let mut width: [i8; 24] = [0; 24];
    let mut depth: [i8; 24] = [0; 24];
    let mut height: [i8; 24] = [0; 24];
    let mut code: [i8; 32] = [0; 32];
    label_num(&raw mut width as *mut i8, c.width);
    label_num(&raw mut depth as *mut i8, c.depth);
    label_num(&raw mut height as *mut i8, c.height);
    let blind: V = blind_widths(p, c);
    let prefix: *mut i8 = if blind.x + blind.y > 0.5f64 {
        c"BC".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
    let mut swing: bool = false;
    let mut suffix: *mut i8 = c"".as_ptr().cast_mut();
    if c.island {
        snprintf(
            label,
            128usize,
            c"ISL%s%s".as_ptr().cast_mut(),
            &raw mut width as *mut i8,
            &raw mut depth as *mut i8,
        );
        return;
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && !is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        )
    {
        snprintf(
            label,
            128usize,
            c"LSB%s".as_ptr().cast_mut(),
            &raw mut width as *mut i8,
        );
        return;
    }
    if c.wall {
        let corner: bool = strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0;
        strcpy(
            &raw mut code as *mut i8,
            if (c.filler as i32) != 0 {
                c"WF".as_ptr().cast_mut()
            } else {
                (if (corner as i32) != 0 {
                    c"DCW".as_ptr().cast_mut()
                } else {
                    (if strcmp(c.type_, c"wall-open".as_ptr().cast_mut()) == 0 {
                        c"OSW".as_ptr().cast_mut()
                    } else {
                        c"W".as_ptr().cast_mut()
                    })
                })
            },
        );
        swing = strcmp(c.type_, c"wall".as_ptr().cast_mut()) == 0
            || strcmp(c.type_, c"wall-glass".as_ptr().cast_mut()) == 0;
        if (fabs(
            c.depth
                - (if (corner as i32) != 0 {
                    c.width
                } else {
                    12.0f64
                }),
        ) < 0.05f64)
        {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
    } else if strcmp(c.family, c"tall".as_ptr().cast_mut()) == 0 {
        strcpy(
            &raw mut code as *mut i8,
            if (c.filler as i32) != 0 {
                c"UF".as_ptr().cast_mut()
            } else {
                (if strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0 {
                    c"OTC".as_ptr().cast_mut()
                } else {
                    (if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
                        c"RTC".as_ptr().cast_mut()
                    } else {
                        c"U".as_ptr().cast_mut()
                    })
                })
            },
        );
        if fabs(c.depth - 24.0f64) < 0.05f64 {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
    } else {
        let standard_h: bool = (fabs(
            c.height
                - (if (c.vanity as i32) != 0 {
                    32.5f64
                } else {
                    34.5f64
                }),
        ) < 0.05f64);
        if standard_h {
            (*(&raw mut height as *mut i8)) = 0 as i8;
        }
        if ((standard_h as i32) != 0
            && fabs(c.depth - ((if (c.vanity as i32) != 0 { 21 } else { 24 }) as f64)) < 0.05f64)
        {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
        if c.filler {
            strcpy(&raw mut code as *mut i8, c"BF".as_ptr().cast_mut());
        } else if c.vanity {
            strcpy(&raw mut code as *mut i8, c"V".as_ptr().cast_mut());
        } else if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
            strcpy(&raw mut code as *mut i8, c"BCB".as_ptr().cast_mut());
        } else if strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0
            || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
        {
            strcpy(
                &raw mut code as *mut i8,
                if strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0 {
                    c"EB".as_ptr().cast_mut()
                } else {
                    c"RB".as_ptr().cast_mut()
                },
            );
            suffix = if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                c"L".as_ptr().cast_mut()
            } else {
                c"R".as_ptr().cast_mut()
            };
        } else if strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0 {
            strcpy(&raw mut code as *mut i8, c"SB".as_ptr().cast_mut());
            swing = true;
        } else {
            let custom: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
            let mut bank: i32 = 0;
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(custom) {
                    {
                        let row: *mut Json = at(custom, i);
                        if !is(
                            row,
                            c"type".as_ptr().cast_mut(),
                            c"drawer".as_ptr().cast_mut(),
                        ) {
                            bank = 0;
                            break 'cycle1;
                        }
                        bank += clamp(
                            number(row, c"n".as_ptr().cast_mut(), 1.0f64),
                            1.0f64,
                            6.0f64,
                        ) as i32;
                    }
                    i += 1;
                }
            }
            if count(custom) == 0 && strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0 {
                bank = drawers(c);
            }
            if bank > 0 {
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%dDB".as_ptr().cast_mut(),
                    bank,
                );
            } else {
                strcpy(&raw mut code as *mut i8, c"B".as_ptr().cast_mut());
                swing = true;
            }
        }
    }
    if swing {
        let mut n: i32 = 0;
        let faces: *mut CabinetFace = all_cabinet_faces(p, c, &raw mut n);
        let mut hinges: u32 = 0u32;
        {
            let mut j: i32 = 0;
            while j < n {
                if strcmp(
                    (*faces.offset(j as isize)).kind,
                    c"door".as_ptr().cast_mut(),
                ) == 0
                    && dot(
                        sub((*faces.offset(j as isize)).b, (*faces.offset(j as isize)).a),
                        c.u,
                    ) > 0.1f64
                {
                    hinges |= (if ((*faces.offset(j as isize)).left as i32) != 0 {
                        1
                    } else {
                        2
                    }) as u32;
                }
                j += 1;
            }
        }
        free(faces as *mut c_void);
        suffix = if hinges == 1u32 {
            c"L".as_ptr().cast_mut()
        } else {
            (if hinges == 2u32 {
                c"R".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        };
        if strcmp(c.type_, c"base".as_ptr().cast_mut()) == 0
            && count(get(c.props, c"face".as_ptr().cast_mut())) == 0
            && drawers(c) == 0
            && (*suffix as i32) != 0
        {
            strcpy(&raw mut code as *mut i8, c"FHB".as_ptr().cast_mut());
        }
    }
    snprintf(
        label,
        128usize,
        c"%s%s%s%s%s%s".as_ptr().cast_mut(),
        prefix,
        &raw mut code as *mut i8,
        &raw mut width as *mut i8,
        if (c.wall as i32) != 0 {
            (&raw mut height as *mut i8)
        } else {
            (&raw mut depth as *mut i8)
        },
        if (c.wall as i32) != 0 {
            (&raw mut depth as *mut i8)
        } else {
            (&raw mut height as *mut i8)
        },
        suffix,
    );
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
    let draft: *mut Json = node(OBJECT);
    let initial: *mut Json = copy(o);
    let mats: *mut Json = finish_choices(
        c"Use family default".as_ptr().cast_mut(),
        c"$default".as_ptr().cast_mut(),
    );
    let mut own: [Setting; 22] = [Setting { page: wide_ptr!("General"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label (blank for automatic)"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial:  c .width, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"depth".as_ptr().cast_mut(), label: wide_ptr!("Depth"), type_: POSITIVE, initial:  c .depth, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial:  c .height, min: 0.25f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"elevation".as_ptr().cast_mut(), label: wide_ptr!("Bottom above floor"), type_: DISTANCE, initial:  c .z, min:   -600i32  as f64 , max: 6000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"rotation".as_ptr().cast_mut(), label: wide_ptr!("Rotation in degrees"), type_: DEGREES, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"mirrored".as_ptr().cast_mut(), label: wide_ptr!("Mirror cabinet"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"x".as_ptr().cast_mut(), label: wide_ptr!("Center X"), type_: DISTANCE, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"y".as_ptr().cast_mut(), label: wide_ptr!("Center Y"), type_: DISTANCE, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.doors".as_ptr().cast_mut(), label: wide_ptr!("Doors (0 for automatic)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.hinge".as_ptr().cast_mut(), label: wide_ptr!("Hinge side"), type_: CHOICE, initial: 1.0f64, min: 0.0f64, max: 0.0f64, options: c"left=Left|right=Right".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.drawers".as_ptr().cast_mut(), label: wide_ptr!("Drawers"), type_: INTEGER, initial:  drawers(c) as f64 , min: 0.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.openDoors".as_ptr().cast_mut(), label: wide_ptr!("Open doors"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.openDrawers".as_ptr().cast_mut(), label: wide_ptr!("Open drawers"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.swingAngle".as_ptr().cast_mut(), label: wide_ptr!("Door swing in degrees"), type_: REAL_VALUE, initial: 90.0f64, min: 0.0f64, max: 180.0f64, ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.left".as_ptr().cast_mut(), label: wide_ptr!("Left side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.right".as_ptr().cast_mut(), label: wide_ptr!("Right side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.back".as_ptr().cast_mut(), label: wide_ptr!("Back"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Face Items"), path: c"_editFace".as_ptr().cast_mut(), label: wide_ptr!("Doors, drawers and sides"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Edit face items...".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.flatSides".as_ptr().cast_mut(), label: wide_ptr!("Flat sides"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.noAutoFillers".as_ptr().cast_mut(), label: wide_ptr!("Disable automatic fillers"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Options"), path: c"props.suppressRoomMoldings".as_ptr().cast_mut(), label: wide_ptr!("Stop room molding"), type_: CHECK_BOX, initial:  (! c .wall as i32) as f64 , ..Default::default() }];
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
    let mut total: [i8; 64] = [0; 64];
    let mut label: [i8; 128] = [0; 128];
    plan_length(&raw mut total as *mut i8, c.height + c.thick, p);
    let auto_label: *mut Json = copy(o);
    unset(auto_label, c"label".as_ptr().cast_mut());
    cabinet_label(p, auto_label, &raw mut label as *mut i8);
    drop(auto_label);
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
            options: &raw mut total as *mut i8,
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
        options: &raw mut label as *mut i8,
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
        context: o as *mut c_void,
        on_edit: Some(cabinet_face_action),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        apply_cabinet_options(p, c, draft);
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

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FaceBand {
    pub bottom: f64,
    pub top: f64,
    pub width: f64,
    pub cells: i32,
    pub kind: *mut i8,
    pub left: bool,
    pub doors: bool,
}
unsafe fn automatic_bands(faces: *mut CabinetFace, n: i32, bands: *mut FaceBand) -> i32 {
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let f: CabinetFace = *faces.offset(i as isize);
                if ((f.outside as i32) != 0 || f.row < 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < used
                    && (fabs((*bands.offset(k as isize)).top - f.top) > 0.005f64
                        || fabs((*bands.offset(k as isize)).bottom - f.bottom) > 0.005f64))
                {
                    k += 1;
                }
                if k == used {
                    if used >= 32 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*bands.offset({
                        let old = used;
                        used += 1;
                        old
                    } as isize)) = FaceBand {
                        bottom: f.bottom,
                        top: f.top,
                        kind: f.kind,
                        left: f.left,
                        doors: true,
                        ..Default::default()
                    };
                }
                {
                    let place = &raw mut (*bands.offset(k as isize)).doors;
                    *place = ((*place as i32)
                        & ((strcmp(f.kind, c"door".as_ptr().cast_mut()) == 0) as i32))
                        != 0;
                    *place
                };
                (*bands.offset(k as isize)).width += dist(f.a, f.b);
                (*bands.offset(k as isize)).cells += 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 1;
        while i < used {
            {
                let band0: FaceBand = *bands.offset(i as isize);
                let mut k: i32 = i;
                while (k != 0 && (*bands.offset((k - 1) as isize)).top < band0.top) {
                    (*bands.offset(k as isize)) = *bands.offset((k - 1) as isize);
                    k -= 1;
                }
                (*bands.offset(k as isize)) = band0;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < n {
            {
                let f: *mut CabinetFace = faces.offset(i as isize);
                if (*f).row < 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle6: while k < used {
                        if (fabs((*bands.offset(k as isize)).top - (*f).top) <= 0.005f64
                            && fabs((*bands.offset(k as isize)).bottom - (*f).bottom) <= 0.005f64)
                        {
                            (*f).row = k;
                            break 'cycle6;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return used;
}

unsafe fn face_layout(p: *mut Json, c: Cabinet, faces: *mut CabinetFace, n: i32) -> *mut Json {
    let custom: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
    if count(custom) != 0 && (*custom).kind == ARRAY {
        return copy(custom);
    }
    let mut bands: [FaceBand; 32] = [FaceBand::default(); 32];
    let used: i32 = automatic_bands(faces, n, &raw mut bands as *mut FaceBand);
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < used {
            {
                let mut a: FaceBand = bands[i as usize];
                if cross(c.u, c.d) < 0.0f64
                    && (strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
                        || (strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
                            && !is(
                                c.props,
                                c"cornerType".as_ptr().cast_mut(),
                                c"blind".as_ptr().cast_mut(),
                            )))
                {
                    a.left = !a.left;
                }
                let h: f64 = if i + 1 < used {
                    (round((a.top - a.bottom) * 16.0f64) / 16.0f64)
                } else {
                    0.0f64
                };
                if a.doors {
                    if a.cells == doors_for(p, c, a.width) {
                        add_row(rows, c"door".as_ptr().cast_mut(), h, 1);
                        if a.cells == 1 {
                            setstr(
                                at(rows, i),
                                c"hinge".as_ptr().cast_mut(),
                                if (a.left as i32) != 0 {
                                    c"left".as_ptr().cast_mut()
                                } else {
                                    c"right".as_ptr().cast_mut()
                                },
                            );
                        }
                    } else if a.cells == 2 {
                        add_row(rows, c"double-door".as_ptr().cast_mut(), h, 1);
                    } else {
                        add_row(rows, c"door".as_ptr().cast_mut(), h, 1);
                        setnum(
                            at(rows, i),
                            c"n".as_ptr().cast_mut(),
                            fmax(1.0f64, round((a.cells as f64) * 0.5f64)),
                        );
                    }
                } else {
                    add_row(
                        rows,
                        if strcmp(a.kind, c"panel".as_ptr().cast_mut()) == 0 {
                            c"blank".as_ptr().cast_mut()
                        } else {
                            a.kind
                        },
                        h,
                        a.cells,
                    );
                }
            }
            i += 1;
        }
    }
    if count(rows) == 0 {
        add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_rows(p: *mut Json, o: *mut Json) -> *mut Json {
    let c: Cabinet = cabinet(p, o);
    let mut n: i32 = 0;
    let faces: *mut CabinetFace = all_cabinet_faces(p, c, &raw mut n);
    let rows: *mut Json = face_layout(p, c, faces, n);
    free(faces as *mut c_void);
    return rows;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FaceEditor {
    pub host: *mut c_void,
    pub list: *mut c_void,
    pub layout: DialogFrame,
    pub draft: *mut Json,
    pub rows: *mut Json,
    pub c: Cabinet,
    pub selected: i32,
    pub side: i32,
    pub n: i32,
    pub faces: *mut CabinetFace,
    pub heights: [f64; 32],
    pub span: f64,
    pub filling: bool,
    pub editable: bool,
    pub custom: bool,
}
const cabinet_sides: &[*mut i8; 4] = &[
    c"front".as_ptr().cast_mut(),
    c"back".as_ptr().cast_mut(),
    c"left".as_ptr().cast_mut(),
    c"right".as_ptr().cast_mut(),
];
fn face_door(r: PlanRef<'_>) -> bool {
    return (r.is(c"type", c"door") as i32) != 0
        || (r.is(c"type", c"double-door") as i32) != 0
        || (r.is(c"type", c"door-left") as i32) != 0
        || (r.is(c"type", c"door-right") as i32) != 0;
}

unsafe fn face_option(
    combo: *mut c_void,
    options: *mut i8,
    current: *mut i8,
    label: *mut u16,
) -> bool {
    let f: Setting = Setting {
        options: options,
        ..Default::default()
    };
    let mut value: [i8; 512] = [0; 512];
    let mut name: [u16; 256] = [0; 256];
    let mut sel: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while Choices::for_setting(&f).write(i, &mut value, &mut name) {
            {
                if !combo.is_null() {
                    ((SendMessageW(combo, 323u32, 0u64, (&raw mut name as *mut u16) as i64) as u32)
                        as i32);
                }
                if !current.is_null() && strcmp(&raw mut value as *mut i8, current) == 0 {
                    sel = i;
                    if !label.is_null() {
                        wcscpy(label, &raw mut name as *mut u16);
                    }
                }
            }
            i += 1;
        }
    }
    if !combo.is_null() {
        ((SendMessageW(combo, 334u32, (if sel >= 0 { sel } else { 0 }) as u64, 0i64) as u32)
            as i32);
    }
    return sel >= 0;
}

unsafe fn face_name(r: *mut Json, label: *mut u16) {
    let n: i32 = clamp(
        number(r, c"n".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        512.0f64,
    ) as i32;
    let mut type_: [u16; 256] = [
        80u16, 97, 110, 101, 108, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    face_option(null_mut::<c_void>(), c"drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance".as_ptr().cast_mut(), text(r, c"type".as_ptr().cast_mut()),   &raw mut type_  as *mut u16 );
    if n == 2
        && (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        wcscpy(label, wide_ptr!("Double drawer"));
    } else if n == 2
        && (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        wcscpy(label, wide_ptr!("False double drawer"));
    } else if n > 1 {
        swprintf(
            label,
            320usize,
            wide_ptr!("%d x %ls"),
            n,
            &raw mut type_ as *mut u16,
        );
    } else if (is(r, c"type".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
        && (*text(r, c"hinge".as_ptr().cast_mut()) as i32) != 0
    {
        wcscpy(
            label,
            if (is(r, c"hinge".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Auto left door")
            } else {
                wide_ptr!("Auto right door")
            },
        );
    } else {
        wcscpy(label, &raw mut type_ as *mut u16);
    }
}

unsafe fn face_enable(d: *mut FaceEditor) {
    let k: i32 = (*d).selected;
    let n: i32 = count((*d).rows);
    let can: bool = ((*d).side == 0 && ((*d).editable as i32) != 0 && k >= 0 && k < n && n <= 32);
    let r: *mut Json = at((*d).rows, k);
    let divide: bool = (can as i32) != 0
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"appliance".as_ptr().cast_mut(),
        );
    let cells: f64 = clamp(number(r, c"n".as_ptr().cast_mut(), 1.0f64), 1.0f64, 6.0f64);
    let enabled: [bool; 9] = [
        ((can as i32) != 0 && n < 32),
        (can as i32) != 0 && n > 1,
        (can as i32) != 0 && k > 0,
        ((can as i32) != 0 && k + 1 < n),
        ((divide as i32) != 0 && cells < 6.0f64 && (*d).c.width / cells > 3.0f64),
        ((divide as i32) != 0 && n < 32 && (*d).heights[k as usize] > 3.0f64),
        (can as i32) != 0 && n > 1,
        can,
        (*d).side == 0 && ((*d).custom as i32) != 0,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[bool; 9]>() / size_of::<bool>()) as i32)) {
            EnableWindow(GetDlgItem((*d).host, 15 + i), enabled[i as usize] as i32);
            i += 1;
        }
    }
    let mut label: [u16; 512] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ];
    if can {
        let mut name: [u16; 320] = [0; 320];
        let mut style: [u16; 256] = [
            68u16, 101, 102, 97, 117, 108, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        face_name(r, &raw mut name as *mut u16);
        face_option(
            null_mut::<c_void>(),
            c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass"
                .as_ptr()
                .cast_mut(),
            text(r, c"style".as_ptr().cast_mut()),
            &raw mut style as *mut u16,
        );
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls    /    %ls%ls"),
            &raw mut name as *mut u16,
            &raw mut style as *mut u16,
            if num(r, c"h".as_ptr().cast_mut()) <= 0.0f64 {
                wide_ptr!("    /    Flexible height")
            } else {
                wide_ptr!("")
            },
        );
    }
    SetDlgItemTextW((*d).host, 24, &raw mut label as *mut u16);
    InvalidateRect(GetDlgItem((*d).host, 14), null_mut::<tagRECT>(), 0);
}

unsafe fn face_show(d: *mut FaceEditor) {
    (*d).filling = true;
    let h: *mut c_void = (*d).host;
    (*d).c = cabinet(plan(), (*d).draft);
    (*d).custom = count(get((*d).c.props, c"face".as_ptr().cast_mut())) > 0;
    (*d).editable = editable_front((*d).c);
    (*d).span = (*d).c.height - (*d).c.toe;
    if cabinet_bowls((*d).c)
        .as_slice()
        .first()
        .is_some_and(|b| b.apron)
    {
        (*d).span = fmax(0.0f64, (*d).span - 9.0f64);
    }
    free((*d).faces as *mut c_void);
    (*d).faces = all_cabinet_faces(plan(), (*d).c, &raw mut (*d).n);
    drop((*d).rows);
    (*d).rows = face_layout(plan(), (*d).c, (*d).faces, (*d).n);
    let n: i32 = row_heights((*d).rows, (*d).span, &raw mut (*d).heights as *mut f64);
    (*d).selected = clamp((*d).selected as f64, 0.0f64, (n - 1) as f64) as i32;
    let type_: *mut c_void = GetDlgItem(h, 12);
    ((SendMessageW(type_, 331u32, 0u64, 0i64) as u32) as i32);
    face_option(type_, c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), text(get( (*d).c .props, c"sides".as_ptr().cast_mut()),  cabinet_sides[(*d).side as usize] ), null_mut::<u16>());
    EnableWindow(
        type_,
        ((*d).side != 0 && ((*d).editable as i32) != 0) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 27),
        ((*d).side != 0 && ((*d).editable as i32) != 0) as i32,
    );
    let show_rows: bool = (*d).side == 0 && ((*d).editable as i32) != 0;
    EnableWindow((*d).list, show_rows as i32);
    SetDlgItemTextW(
        h,
        13,
        if !(*d).editable {
            wide_ptr!("Layout follows the cabinet type")
        } else {
            (if (*d).side != 0 {
                wide_ptr!("Side finish")
            } else {
                (if ((*d).custom as i32) != 0 {
                    wide_ptr!("Vertical layout (custom)")
                } else {
                    wide_ptr!("Vertical layout (automatic)")
                })
            })
        },
    );
    SendMessageW((*d).list, 11u32, 0u64, 0i64);
    ((SendMessageW((*d).list, 388u32, 0u64, 0i64) as u32) as i32);
    if show_rows {
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let r: *mut Json = at((*d).rows, i);
                    let mut length0: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut length0 as *mut i8,
                        (*d).heights[i as usize],
                        plan(),
                    );
                    let mut label: [u16; 520] = [0; 520];
                    let mut name: [u16; 320] = [0; 320];
                    let mut size: [u16; 96] = [0; 96];
                    write_wide(&mut size, fixed_cstr(&length0));
                    face_name(r, &raw mut name as *mut u16);
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 520]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d.   %ls     %ls%ls"),
                        i + 1,
                        &raw mut name as *mut u16,
                        &raw mut size as *mut u16,
                        if num(r, c"h".as_ptr().cast_mut()) > 0.0f64 {
                            wide_ptr!("")
                        } else {
                            wide_ptr!("   *")
                        },
                    );
                    ((SendMessageW((*d).list, 384u32, 0u64, (&raw mut label as *mut u16) as i64)
                        as u32) as i32);
                }
                i += 1;
            }
        }
    }
    if show_rows {
        ((SendMessageW((*d).list, 390u32, (*d).selected as u64, 0i64) as u32) as i32);
    }
    SendMessageW((*d).list, 11u32, 1u64, 0i64);
    InvalidateRect((*d).list, null_mut::<tagRECT>(), 1);
    SetDlgItemTextW(
        h,
        25,
        if !(*d).editable {
            wide_ptr!(
                "This cabinet follows its shape. Set doors and drawers in Cabinet Specification."
            )
        } else {
            (if count((*d).rows) > 32 {
                wide_ptr!(
                    "This front exceeds 32 rows. Choose Use Automatic to replace this layout."
                )
            } else {
                (if (*d).side != 0 {
                    wide_ptr!("Match front repeats the layout on this side. Auto paneled adds a panel only when the side is exposed.")
                } else {
                    wide_ptr!("Double-click a row or a face to edit it. Rows marked * share the remaining height. Deleting a door leaves an opening.")
                })
            })
        },
    );
    face_enable(d);
    (*d).filling = false;
}

unsafe fn flexible_last(rows: *mut Json, keep: i32) {
    let n: i32 = count(rows);
    if n < 2 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            if num(at(rows, i), c"h".as_ptr().cast_mut()) <= 0.0f64 {
                return;
            }
            i += 1;
        }
    }
    unset(
        at(rows, if keep == n - 1 { (n - 2) } else { (n - 1) }),
        c"h".as_ptr().cast_mut(),
    );
}

unsafe extern "C" fn front_row_controls(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let r: *mut Json = context as *mut Json;
    let value: *mut Json = if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
        edits
    } else {
        r
    };
    let door: bool = face_door(PlanRef::from_raw(value));
    let drawer: bool = (is(
        value,
        c"type".as_ptr().cast_mut(),
        c"drawer".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            value,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    enable_inspector_field(
        h,
        c"style".as_ptr().cast_mut(),
        (door as i32) != 0 || (drawer as i32) != 0,
    );
    enable_inspector_field(
        h,
        c"hinge".as_ptr().cast_mut(),
        (is(
            value,
            c"type".as_ptr().cast_mut(),
            c"door".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && number(
                edits,
                c"n".as_ptr().cast_mut(),
                number(r, c"n".as_ptr().cast_mut(), 1.0f64),
            ) == 1.0f64,
    );
    if (drawer as i32) != 0
        && (is(
            if !get(edits, c"style".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                r
            },
            c"style".as_ptr().cast_mut(),
            c"glass".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            edits,
            c"style".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
        refresh_inspector_field(h, c"style".as_ptr().cast_mut());
    }
}

unsafe fn front_row(d: *mut FaceEditor) -> bool {
    let k: i32 = (*d).selected;
    let r: *mut Json = at((*d).rows, k);
    if r.is_null() {
        return false;
    }
    let mut f: [Setting; 5] = [Setting { page: wide_ptr!("Face item"), path: c"type".as_ptr().cast_mut(), label: wide_ptr!("Item type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Face item"), path: c"h".as_ptr().cast_mut(), label: wide_ptr!("Height (0 to fill)"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: fmax(1.0f64, (*d).span), ..Default::default() }, Setting { page: wide_ptr!("Face item"), path: c"n".as_ptr().cast_mut(), label: wide_ptr!("Items across"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max: fmax(6.0f64,  face_cells((*d).c, PlanRef::from_raw(r)) as f64 ), ..Default::default() }, Setting { page: wide_ptr!("Face item"), path: c"hinge".as_ptr().cast_mut(), label: wide_ptr!("Hinge (single door)"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|left=Left|right=Right".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Face item"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Front style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Use cabinet style|slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass".as_ptr().cast_mut(), ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Face Item"),
        target: r,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
        owner: (*d).host,
        context: r as *mut c_void,
        on_edit: Some(front_row_controls),
        ..Default::default()
    };
    let old: f64 = num(r, c"h".as_ptr().cast_mut());
    let stamp: u64 = json_stamp(0u64, (*d).rows);
    if !inspect_settings(&raw mut ui) {
        return false;
    }
    if !is(r, c"type".as_ptr().cast_mut(), c"door".as_ptr().cast_mut())
        || num(r, c"n".as_ptr().cast_mut()) > 1.0f64
        || (is(r, c"hinge".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut()) as i32) != 0
    {
        unset(r, c"hinge".as_ptr().cast_mut());
    }
    if (!face_door(PlanRef::from_raw(r))
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"drawer".as_ptr().cast_mut(),
        )
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ))
        || (is(r, c"style".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut()) as i32) != 0
    {
        unset(r, c"style".as_ptr().cast_mut());
    }
    if num(r, c"n".as_ptr().cast_mut()) <= 1.0f64 {
        unset(r, c"n".as_ptr().cast_mut());
    }
    if num(r, c"h".as_ptr().cast_mut()) <= 0.0f64 {
        unset(r, c"h".as_ptr().cast_mut());
    } else if num(r, c"h".as_ptr().cast_mut()) != old {
        flexible_last((*d).rows, k);
    }
    return stamp != json_stamp(0u64, (*d).rows);
}

unsafe fn insert_face_row(rows: *mut Json, at0: i32, item: *mut Json) {
    let n: i32 = count(rows);
    push(rows, item);
    if at0 < n {
        memmove(
            (*rows).child.offset(at0 as isize).offset(1isize) as *mut c_void,
            (*rows).child.offset(at0 as isize) as *mut c_void,
            (((n - at0) as usize) * size_of::<*mut Json>()),
        );
    }
    (*(*rows).child.offset(at0 as isize)) = item;
}

unsafe fn face_action(d: *mut FaceEditor, cmd: i32) {
    if IsWindowEnabled(GetDlgItem((*d).host, cmd)) == 0 {
        return;
    }
    let rows: *mut Json = (*d).rows;
    let props: *mut Json = get((*d).draft, c"props".as_ptr().cast_mut());
    let k: i32 = (*d).selected;
    let n: i32 = count(rows);
    let r: *mut Json = at(rows, k);
    if r.is_null() || (*d).side != 0 || !(*d).editable {
        return;
    }
    'cases1: {
        match cmd {
            15 => {
                let item: *mut Json = node(OBJECT);
                setstr(
                    item,
                    c"type".as_ptr().cast_mut(),
                    c"drawer".as_ptr().cast_mut(),
                );
                setnum(item, c"h".as_ptr().cast_mut(), 6.0f64);
                insert_face_row(rows, k + 1, item);
                flexible_last(rows, -1i32);
                (*d).selected += 1;
                break 'cases1;
            }
            16 => {
                if face_door(PlanRef::from_raw(r)) {
                    setstr(
                        r,
                        c"type".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    );
                    unset(r, c"hinge".as_ptr().cast_mut());
                    unset(r, c"style".as_ptr().cast_mut());
                } else {
                    remove_at(rows, k);
                    (*d).selected = if k > 0 { (k - 1) } else { 0 };
                }
            }
            17 | 18 => {
                let dst: i32 = k + (if cmd == 17 { (-1i32) } else { 1 });
                if at(rows, dst).is_null() {
                    return;
                }
                (*(*rows).child.offset(k as isize)) = *(*rows).child.offset(dst as isize);
                (*(*rows).child.offset(dst as isize)) = r;
                (*d).selected = dst;
                break 'cases1;
            }
            19 => {
                setnum(
                    r,
                    c"n".as_ptr().cast_mut(),
                    clamp(
                        number(r, c"n".as_ptr().cast_mut(), 1.0f64) + 1.0f64,
                        2.0f64,
                        6.0f64,
                    ),
                );
                unset(r, c"hinge".as_ptr().cast_mut());
            }
            20 => {
                let item: *mut Json = copy(r);
                let full: f64 = (*d).heights[k as usize];
                let half: f64 = round(full * 8.0f64) / 16.0f64;
                if num(r, c"h".as_ptr().cast_mut()) > 0.0f64 {
                    setnum(item, c"h".as_ptr().cast_mut(), full - half);
                }
                setnum(r, c"h".as_ptr().cast_mut(), half);
                insert_face_row(rows, k + 1, item);
                break 'cases1;
            }
            21 => {
                let mut i: i32 = 0;
                while i < n {
                    {
                        if i == n - 1 {
                            unset(at(rows, i), c"h".as_ptr().cast_mut());
                        } else {
                            setnum(
                                at(rows, i),
                                c"h".as_ptr().cast_mut(),
                                round(((*d).span * 16.0f64) / (n as f64)) / 16.0f64,
                            );
                        }
                    }
                    i += 1;
                }
            }
            22 => {
                if !front_row(d) {
                    return;
                }
            }
            23 => {
                unset(props, c"face".as_ptr().cast_mut());
                (*d).selected = 0;
                face_show(d);
                return;
            }
            _ => {
                return;
            }
        }
    }
    put(
        ensure((*d).draft, c"props".as_ptr().cast_mut(), OBJECT),
        c"face".as_ptr().cast_mut(),
        rows,
    );
    (*d).rows = null_mut::<Json>();
    face_show(d);
}

unsafe fn face_select(d: *mut FaceEditor, k: i32) {
    if k < 0 || k >= count((*d).rows) || k >= 32 || (*d).side != 0 || !(*d).editable {
        return;
    }
    (*d).selected = k;
    ((SendMessageW((*d).list, 390u32, k as u64, 0i64) as u32) as i32);
    face_enable(d);
}

unsafe fn face_finish(d: *mut FaceEditor) {
    let sel: i32 = (SendMessageW(GetDlgItem((*d).host, 12), 327u32, 0u64, 0i64) as u32) as i32;
    if (*d).side == 0 || !(*d).editable || sel < 0 {
        return;
    }
    let f: Setting = Setting { options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..Default::default() };
    let mut label: [u16; 256] = [0; 256];
    let mut value: [i8; 512] = [0; 512];
    if !Choices::for_setting(&f).write(sel, &mut value, &mut label) {
        return;
    }
    let props: *mut Json = ensure((*d).draft, c"props".as_ptr().cast_mut(), OBJECT);
    let sides: *mut Json = ensure(props, c"sides".as_ptr().cast_mut(), OBJECT);
    if sel == 0 {
        unset(sides, cabinet_sides[(*d).side as usize]);
    } else {
        setstr(
            sides,
            cabinet_sides[(*d).side as usize],
            &raw mut value as *mut i8,
        );
    }
    if count(sides) == 0 {
        unset(props, c"sides".as_ptr().cast_mut());
    }
    face_show(d);
}

unsafe fn outline_face(dc: *mut c_void, r: tagRECT, line: u32, fill: u32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    SetDCPenColor(dc, line);
    SetDCBrushColor(dc, fill);
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
}

unsafe fn draw_front(
    d: *mut FaceEditor,
    mut box_: tagRECT,
    dc: *mut c_void,
    click: tagPOINT,
) -> i32 {
    let c: Cabinet = (*d).c;
    let flank: bool = (*d).side >= 2;
    let width: f64 = if (flank as i32) != 0 {
        (c.depth - c.seat)
    } else {
        c.width
    };
    let scale: f64 = fmin(
        (((box_.right - box_.left) as f64) - 24.0f64) / width,
        (((box_.bottom - box_.top) as f64) - 24.0f64) / c.height,
    );
    if (scale <= 0.0f64 || !(fpclassify(2, 1, -1i32, -2i32, 0, scale as f64) <= 0)) {
        return -1i32;
    }
    let x: f64 = (((box_.right + box_.left) as f64) - width * scale) * 0.5f64;
    let y: f64 = (((box_.bottom + box_.top) as f64) + c.height * scale) * 0.5f64;
    let base: tagRECT = tagRECT {
        left: round(x) as i32,
        top: round(y - c.height * scale) as i32,
        right: round(x + width * scale) as i32,
        bottom: round(y) as i32,
    };
    let mut saved: i32 = 0;
    if !dc.is_null() {
        saved = SaveDC(dc);
        theme_fill(dc, &raw mut box_, ui_colors().raised);
        SelectObject(dc, GetStockObject(18));
        SelectObject(dc, GetStockObject(19));
        outline_face(dc, base, ui_colors().muted, ui_colors().field);
        if c.toe > 0.0f64 {
            let mut toe: tagRECT = base;
            toe.top = round(y - c.toe * scale) as i32;
            outline_face(dc, toe, ui_colors().muted, ui_colors().border);
        }
    }
    let start: V = cabinet_xy(
        c,
        if (*d).side == 1 || (*d).side == 3 {
            (c.width * 0.5f64)
        } else {
            ((-c.width) * 0.5f64)
        },
        if (*d).side == 0 || (*d).side == 3 {
            (c.depth * 0.5f64)
        } else {
            ((-c.depth) * 0.5f64 + c.seat)
        },
    );
    let mut u: V = if (flank as i32) != 0 { c.d } else { c.u };
    if (*d).side == 1 || (*d).side == 3 {
        u = mul(u, -1i32 as f64);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).n {
            {
                let f: CabinetFace = *(*d).faces.offset(i as isize);
                if ((f.outside as i32) != (((*d).side != 0) as i32)
                    || dot(unit(sub(f.b, f.a)), u) < 0.999f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = tagRECT {
                    left: round(x + dot(sub(f.a, start), u) * scale) as i32,
                    top: round(y - f.top * scale) as i32,
                    right: round(x + dot(sub(f.b, start), u) * scale) as i32,
                    bottom: round(y - f.bottom * scale) as i32,
                };
                if dc.is_null() {
                    if PtInRect(&raw mut r, click) != 0 {
                        return f.row;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pad: i32 = fmax(1.0f64, round(0.2f64 * scale)) as i32;
                if r.right - r.left > 2 * pad + 1 && r.bottom - r.top > 2 * pad + 1 {
                    InflateRect(&raw mut r, -pad, -pad);
                }
                let chosen: bool =
                    (*d).side == 0 && ((*d).editable as i32) != 0 && (*d).selected == f.row;
                let ink: u32 = if (chosen as i32) != 0 {
                    ui_colors().accent
                } else {
                    ui_colors().muted
                };
                let open: bool = strcmp(f.kind, c"opening".as_ptr().cast_mut()) == 0;
                let glass: bool = strcmp(f.style, c"glass".as_ptr().cast_mut()) == 0;
                let mut fill: u32 = if (open as i32) != 0 {
                    ui_colors().field
                } else {
                    (if (glass as i32) != 0 {
                        blend_color(ui_colors().field, ui_colors().accent, 0.2f64)
                    } else {
                        ui_colors().chrome
                    })
                };
                if strcmp(f.kind, c"appliance".as_ptr().cast_mut()) == 0 {
                    fill = ui_colors().border;
                }
                if chosen {
                    fill = blend_color(fill, ui_colors().accent, 0.23f64);
                }
                outline_face(dc, r, ink, fill);
                let cx: i32 = (r.left + r.right) / 2;
                let cy: i32 = (r.top + r.bottom) / 2;
                if !open
                    && (strcmp(f.style, c"shaker".as_ptr().cast_mut()) == 0
                        || strcmp(f.style, c"raised".as_ptr().cast_mut()) == 0
                        || (glass as i32) != 0)
                {
                    let inset: i32 = round(fmin(
                        2.0f64 * scale,
                        0.18f64 * fmin((r.right - r.left) as f64, (r.bottom - r.top) as f64),
                    )) as i32;
                    let mut panel0: tagRECT = r;
                    InflateRect(&raw mut panel0, -inset, -inset);
                    outline_face(dc, panel0, blend_color(fill, ink, 0.5f64), fill);
                }
                SetDCPenColor(dc, ink);
                if strcmp(f.kind, c"door".as_ptr().cast_mut()) == 0 {
                    let hinge: i32 = if (f.left as i32) != 0 {
                        (r.left + 1)
                    } else {
                        (r.right - 2)
                    };
                    let other: i32 = if (f.left as i32) != 0 {
                        (r.right - 2)
                    } else {
                        (r.left + 1)
                    };
                    let mut points: [tagPOINT; 3] = [
                        tagPOINT {
                            x: other,
                            y: r.top + 1,
                        },
                        tagPOINT { x: hinge, y: cy },
                        tagPOINT {
                            x: other,
                            y: r.bottom - 2,
                        },
                    ];
                    Polyline(
                        dc,
                        &raw mut points as *mut tagPOINT,
                        ((size_of::<[tagPOINT; 3]>() / size_of::<tagPOINT>()) as i32),
                    );
                } else if strcmp(f.kind, c"drawer".as_ptr().cast_mut()) == 0 {
                    let reach: i32 =
                        fmin(4.0f64 * scale, ((r.right - r.left) as f64) * 0.2f64) as i32;
                    let mut pull: tagRECT = tagRECT {
                        left: cx - reach,
                        top: cy - 1,
                        right: cx + reach,
                        bottom: cy + 2,
                    };
                    theme_fill(dc, &raw mut pull, ink);
                }
            }
            i += 1;
        }
    }
    if !dc.is_null() {
        RestoreDC(dc, saved);
    }
    return -1i32;
}

unsafe extern "C" fn face_input(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    ref_: u64,
    data: u64,
) -> i64 {
    let d: *mut FaceEditor = data as *mut FaceEditor;
    if ref_ == 10u64 && msg == 256u32 && wp == 46u64 {
        face_action(d, 16);
        return 0i64;
    }
    if ref_ == 14u64
        && (*d).side == 0
        && ((*d).editable as i32) != 0
        && (msg == 513u32 || msg == 515u32)
    {
        let mut box_: tagRECT = tagRECT::default();
        GetClientRect(child, &raw mut box_);
        let k: i32 = draw_front(
            d,
            box_,
            null_mut::<c_void>(),
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        if k >= 0 {
            face_select(d, k);
            SetFocus((*d).list);
            if msg == 515u32 {
                face_action(d, 22);
            }
        }
        return 0i64;
    }
    return DefSubclassProc(child, msg, wp, lp);
}

unsafe extern "C" fn face_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut FaceEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut FaceEditor);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 15] = [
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
        d = lp as *mut FaceEditor;
        (*d).host = h;
        (*d).list = GetDlgItem(h, 10);
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).layout = dialog_layout(h, &anchors);
        let titles: [*mut u16; 4] = [
            wide_ptr!("Front"),
            wide_ptr!("Back"),
            wide_ptr!("Left"),
            wide_ptr!("Right"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                ((SendMessageW(GetDlgItem(h, 11), 323u32, 0u64, titles[i as usize] as i64) as u32)
                    as i32);
                i += 1;
            }
        }
        ((SendMessageW(GetDlgItem(h, 11), 334u32, 0u64, 0i64) as u32) as i32);
        SetWindowSubclass((*d).list, face_input, 10u64, d as u64);
        SetWindowSubclass(GetDlgItem(h, 14), face_input, 14u64, d as u64);
        face_show(d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 43u32 && wp == 14u64 {
        let item: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_front(d, (*item).rcItem, (*item).hDC, tagPOINT::default());
        return 1i64;
    }
    if msg != 273u32 || ((*d).filling as i32) != 0 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
    } else if cmd == 10 && (event == 1 || event == 2) {
        face_select(
            d,
            (SendMessageW((*d).list, 392u32, 0u64, 0i64) as u32) as i32,
        );
        if event == 2 {
            face_action(d, 22);
        }
    } else if cmd == 11 && event == 1 {
        let i: i32 = (SendMessageW(GetDlgItem(h, 11), 327u32, 0u64, 0i64) as u32) as i32;
        if (i >= 0 && i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            (*d).side = i;
            face_show(d);
        }
    } else if cmd == 12 && event == 1 {
        face_finish(d);
    } else if cmd >= 15 && cmd <= 23 && event == 0 {
        face_action(d, cmd);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn edit_faces(owner: *mut c_void, draft: *mut Json) -> bool {
    let mut d: FaceEditor = FaceEditor {
        draft: draft,
        ..Default::default()
    };
    let stamp: u64 = json_stamp(0u64, get(draft, c"props".as_ptr().cast_mut()));
    let ok: bool = native_dialog(
        app().instance.get(),
        (224u16 as u64) as *mut u16,
        owner,
        face_proc,
        &raw mut d as i64,
    ) == 1i64;
    free(d.faces as *mut c_void);
    drop(d.rows);
    return (ok as i32) != 0 && stamp != json_stamp(0u64, get(draft, c"props".as_ptr().cast_mut()));
}

unsafe fn front_editor(o: *mut Json) {
    if !cabinet_has_fronts(o) || (item_locked(o) as i32) != 0 {
        notice(wide_ptr!("Select an unlocked cabinet with a front first."));
        return;
    }
    let draft: *mut Json = copy(o);
    if edit_faces(app().main.get(), draft) {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(draft, c"props".as_ptr().cast_mut())),
        );
        changed(true);
    }
    drop(draft);
}

unsafe extern "C" fn cabinet_face_action(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    if !flag(edits, c"_editFace".as_ptr().cast_mut()) {
        return;
    }
    let o: *mut Json = context as *mut Json;
    let draft: *mut Json = copy(o);
    if !get(edits, c"catalogId".as_ptr().cast_mut()).is_null() {
        change_type(
            draft,
            get(
                get(specs(), c"types".as_ptr().cast_mut()),
                text(edits, c"catalogId".as_ptr().cast_mut()),
            ),
            false,
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(edits) {
            {
                let v0: *mut Json = at(edits, i);
                if (*(*v0).key as i32) != 95
                    && !(strcmp((*v0).key, c"catalogId".as_ptr().cast_mut()) == 0)
                {
                    assign_property(draft, (*v0).key, copy(v0));
                }
            }
            i += 1;
        }
    }
    if !get(edits, c"_width".as_ptr().cast_mut()).is_null()
        && get(edits, c"width".as_ptr().cast_mut()).is_null()
    {
        setnum(
            draft,
            c"width".as_ptr().cast_mut(),
            strtod(
                text(edits, c"_width".as_ptr().cast_mut()),
                null_mut::<*mut i8>(),
            ),
        );
    }
    if !get(edits, c"_height".as_ptr().cast_mut()).is_null()
        && get(edits, c"height".as_ptr().cast_mut()).is_null()
    {
        setnum(
            draft,
            c"height".as_ptr().cast_mut(),
            strtod(
                text(edits, c"_height".as_ptr().cast_mut()),
                null_mut::<*mut i8>(),
            ),
        );
    }
    let before: *mut Json = copy(get(draft, c"props".as_ptr().cast_mut()));
    if edit_faces(h, draft) {
        let props: *mut Json = get(draft, c"props".as_ptr().cast_mut());
        let face: *mut Json = get(props, c"face".as_ptr().cast_mut());
        let sides: *mut Json = get(props, c"sides".as_ptr().cast_mut());
        if json_stamp(0u64, get(before, c"face".as_ptr().cast_mut())) != json_stamp(0u64, face) {
            put(
                edits,
                c"props.face".as_ptr().cast_mut(),
                if !face.is_null() {
                    copy(face)
                } else {
                    node(ARRAY)
                },
            );
        }
        {
            let mut i: i32 = 1;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let side: *mut i8 = cabinet_sides[i as usize];
                    if !(strcmp(
                        text(get(before, c"sides".as_ptr().cast_mut()), side),
                        text(sides, side),
                    ) == 0)
                    {
                        let mut key: [i8; 32] = [0; 32];
                        snprintf(
                            &raw mut key as *mut i8,
                            size_of::<[i8; 32]>(),
                            c"props.sides.%s".as_ptr().cast_mut(),
                            side,
                        );
                        setstr(
                            edits,
                            &raw mut key as *mut i8,
                            if (*text(sides, side) as i32) != 0 {
                                text(sides, side)
                            } else {
                                c"default".as_ptr().cast_mut()
                            },
                        );
                        refresh_inspector_field(h, &raw mut key as *mut i8);
                    }
                }
                i += 1;
            }
        }
    }
    drop(before);
    drop(draft);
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
                let c: Cabinet = cabinet(p, o);
                let mut label: [i8; 128] = [0; 128];
                let mut size: [i8; 256] = [0; 256];
                let mut width: [i8; 64] = [0; 64];
                let mut height: [i8; 64] = [0; 64];
                let mut depth: [i8; 64] = [0; 64];
                let mut name: [i8; 512] = [0; 512];
                let mut hint: [i8; 512] = [0; 512];
                cabinet_label(p, o, &raw mut label as *mut i8);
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
                            if (is(r, c"code".as_ptr().cast_mut(), &raw mut label as *mut i8)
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
                    setstr(row, c"code".as_ptr().cast_mut(), &raw mut label as *mut i8);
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
                    &raw mut label as *mut i8,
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
