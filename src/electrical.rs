use crate::*;
unsafe fn electrical(p: *mut Json) -> *mut Json {
    return get(settings(p), c"electrical".as_ptr().cast_mut());
}

unsafe fn devices() -> *mut Json {
    return get(scene_library().data, c"items".as_ptr().cast_mut());
}

/// # Safety
/// The device and active catalog must be readable. The result is borrowed.
#[no_mangle]
pub unsafe extern "C" fn device_meta(o: *mut Json) -> *mut Json {
    unsafe {
        catalog_definition(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .field(c"electrical")
    .as_ptr()
    .cast_mut()
}

pub(crate) fn connectable(lib: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    !item.is(c"catalogId", c"el-added-light")
        && (!catalog_definition(lib, item).field(c"electrical").is_null()
            || provides_light(lib, item))
}

/// # Safety
/// The device and active catalog must be readable.
#[no_mangle]
pub unsafe extern "C" fn device_connectable(o: *mut Json) -> bool {
    unsafe {
        connectable(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

#[no_mangle]
pub unsafe extern "C" fn electrical_slot(p: *mut Json, key: *mut i8) -> *mut Json {
    let mut it: *mut Json = get(
        devices(),
        text(get(electrical(p), c"library".as_ptr().cast_mut()), key),
    );
    if it.is_null() {
        it = get(
            devices(),
            text(
                property(
                    scene_library().data,
                    c"electrical.defaults.library".as_ptr().cast_mut(),
                ),
                key,
            ),
        );
    }
    return it;
}

#[no_mangle]
pub unsafe extern "C" fn device_defaults(p: *mut Json, o: *mut Json, key: *mut i8) {
    let props: *mut Json = get(get(electrical(p), c"libraryProps".as_ptr().cast_mut()), key);
    if !props.is_null() && count(props) != 0 {
        merge_fields(ensure(o, c"props".as_ptr().cast_mut(), OBJECT), props);
    }
}

use std::ffi::{CStr, CString};

pub(crate) fn compatible_device(item: PlanRef<'_>, slot: &CStr) -> bool {
    if item.is_null() || slot.is_empty() || item.is(c"id", c"el-added-light") {
        return false;
    }
    let meta = item.field(c"electrical");
    let wall = item.is(c"mount", c"wall");
    let ceiling = item.is(c"mount", c"ceiling");
    let slot = slot.to_bytes();
    if slot.starts_with(b"light") {
        let lighting = item
            .text(c"category")
            .to_bytes()
            .get(..8)
            .is_some_and(|name| name.eq_ignore_ascii_case(b"lighting"));
        if item.field(c"lights").count() == 0 || (meta.is_null() && !lighting) {
            return false;
        }
        return match slot {
            b"lightCeiling" | b"lightSink" => ceiling,
            b"lightWall" | b"lightExterior" => wall,
            b"lightPath" => !wall && !ceiling,
            _ => false,
        };
    }
    if slot.starts_with(b"switch") {
        return meta.is(c"kind", c"switch")
            || (wall
                && meta.is(c"kind", c"device")
                && matches!(item.id().to_bytes(), b"el-thermostat" | b"el-doorbell"));
    }
    if slot == b"outletFloor" {
        return meta.is(c"kind", c"outlet") && item.is(c"mount", c"floor");
    }
    slot.starts_with(b"outlet")
        && wall
        && matches!(meta.text(c"kind").to_bytes(), b"outlet" | b"jack")
}

/// # Safety
/// Supply a readable item and a terminated slot key, or null.
#[no_mangle]
pub unsafe extern "C" fn device_fits_slot(item: *mut Json, slot: *mut i8) -> bool {
    !slot.is_null() && unsafe { compatible_device(PlanRef::from_raw(item), CStr::from_ptr(slot)) }
}

/// Copy the allowed properties before changing any part of a configuration.
/// Native callers may have supplied the old `libraryProps` entry as input.
pub(crate) struct DeviceDefault {
    slot: CString,
    id: CString,
    props: Option<json::Owned>,
}

impl DeviceDefault {
    pub(crate) fn new(slot: &CStr, item: PlanRef<'_>, props: PlanRef<'_>) -> Option<Self> {
        if !compatible_device(item, slot) {
            return None;
        }
        let props = if props.is_null() {
            None
        } else {
            let mut saved = json::Owned::empty_object();
            for name in [
                c"lumens",
                c"kelvin",
                c"autoType",
                c"lightSources",
                c"brightness",
            ] {
                saved.edit().copy_field(props, name);
            }
            Some(saved)
        };
        Some(Self {
            slot: slot.into(),
            id: item.id().into(),
            props,
        })
    }

    pub(crate) fn apply(self, mut cfg: PlanEdit<'_>) -> bool {
        if cfg.view().kind() != OBJECT {
            return false;
        }
        let fields = [c"library", c"libraryProps"];
        if !fields
            .iter()
            .all(|key| matches!(cfg.view().field(key).kind(), NIL | OBJECT))
        {
            return false;
        }
        for key in fields {
            if cfg.view().field(key).kind() == NIL {
                cfg.replace_object(key);
            }
        }
        let mut library = cfg.field(c"library");
        let changed = !library.view().is(&self.slot, &self.id);
        library.set_text(&self.slot, &self.id);
        let mut properties = cfg.field(c"libraryProps");
        match self.props {
            Some(saved) if saved.view().count() > 0 => properties.replace(&self.slot, saved),
            Some(_) => properties.unset(&self.slot),
            None if changed => properties.unset(&self.slot),
            None => {}
        }
        true
    }
}

/// # Safety
/// The configuration must be editable. The key is terminated, and the
/// item and optional properties must be readable until copied.
#[no_mangle]
pub unsafe extern "C" fn select_device_default(
    cfg: *mut Json,
    key: *mut i8,
    item: *mut Json,
    props: *mut Json,
) -> bool {
    if cfg.is_null() || key.is_null() {
        return false;
    }
    // SAFETY: the snapshot releases all input borrows before the edit.
    let choice = unsafe {
        DeviceDefault::new(
            CStr::from_ptr(key),
            PlanRef::from_raw(item),
            PlanRef::from_raw(props),
        )
    };
    choice.is_some_and(|selection| selection.apply(unsafe { PlanEdit::from_raw(cfg) }))
}

fn device_role(item: PlanRef<'_>, exterior: bool) -> Option<&'static CStr> {
    let meta = item.field(c"electrical");
    if item.is_null() || item.is(c"id", c"el-added-light") {
        return None;
    }
    match meta.text(c"kind").to_bytes() {
        b"switch" => Some(if exterior {
            c"switchExterior"
        } else {
            c"switch"
        }),
        b"outlet" | b"jack" => {
            if item.is(c"mount", c"floor") {
                return Some(c"outletFloor");
            }
            if !item.is(c"mount", c"wall") {
                return None;
            }
            if !meta.field(c"circuit").is_null() {
                return Some(c"outlet220");
            }
            if exterior {
                return Some(c"outletExterior");
            }
            let id = item.id().to_bytes();
            let gfci = id.windows(4).any(|p| p == b"gfci") || id.windows(3).any(|p| p == b"gfi");
            Some(if gfci { c"outletGfci" } else { c"outlet110" })
        }
        _ => {
            let key = match item.text(c"mount").to_bytes() {
                b"ceiling" => c"lightCeiling",
                b"wall" if exterior => c"lightExterior",
                b"wall" => c"lightWall",
                _ => c"lightPath",
            };
            compatible_device(item, key).then_some(key)
        }
    }
}

/// # Safety
/// On the editor thread supply a readable object or null. A non-null
/// result is a constant slot name and must never be written or freed.
#[no_mangle]
pub unsafe extern "C" fn device_slot(o: *mut Json, exterior: bool) -> *mut i8 {
    let object = unsafe { PlanRef::from_raw(o) };
    if object.is(c"catalogId", c"el-added-light") {
        return null_mut();
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    device_role(catalog_definition(library, object), exterior)
        .map_or(null_mut(), |key| key.as_ptr().cast_mut())
}

#[no_mangle]
pub unsafe extern "C" fn electrical_set_default(
    p: *mut Json,
    o: *mut Json,
    exterior: bool,
) -> bool {
    if o.is_null() {
        return false;
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
    {
        let cfg: *mut Json = ensure(settings(p), c"electrical".as_ptr().cast_mut(), OBJECT);
        setnum(
            cfg,
            c"curvature".as_ptr().cast_mut(),
            clamp(
                fabs(number(
                    o,
                    c"bow".as_ptr().cast_mut(),
                    number(cfg, c"curvature".as_ptr().cast_mut(), 0.2f64),
                )),
                0.0f64,
                1.0f64,
            ),
        );
        return true;
    }
    let Some(choice) = DeviceChoice::read(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(o),
        exterior,
    ) else {
        return false;
    };
    choice.store(
        PlanEdit::from_raw(p)
            .field(c"settings")
            .ensure_object(c"electrical"),
    )
}

struct DeviceChoice {
    key: &'static CStr,
    clear: bool,
    selection: DeviceDefault,
}

impl DeviceChoice {
    fn read(lib: PlanRef<'_>, item: PlanRef<'_>, outside: bool) -> Option<Self> {
        if item.is(c"catalogId", c"el-added-light") {
            return None;
        }
        let def = catalog_definition(lib, item);
        let key = device_role(def, outside)?;
        let props = item.field(c"props");
        Some(Self {
            key,
            clear: props.is_null(),
            selection: DeviceDefault::new(key, def, props)?,
        })
    }

    fn store(self, mut cfg: PlanEdit<'_>) -> bool {
        if self.clear {
            cfg.field(c"libraryProps").unset(self.key)
        }
        self.selection.apply(cfg)
    }
}

fn outside_device(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    faces: FaceView<'_>,
    item: PlanRef<'_>,
) -> bool {
    let Some(room) = faces.room(faces.room_at(connection_anchor(lib, item))) else {
        return true;
    };
    let tag = drawing.field(c"roomTags").resolve_child(room.tag);
    matches!(
        RoomProfiles::new(lib, lib, drawing).kind(tag).to_bytes(),
        b"exterior" | b"porch"
    )
}

/// # Safety
/// The current faces, catalog and drawing stay live through the lookup.
unsafe fn exterior_device(o: *mut Json) -> bool {
    unsafe {
        outside_device(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
            PlanRef::from_raw(o),
        )
    }
}

#[no_mangle]
pub unsafe extern "C" fn convertible_outlet(o: *mut Json, to_gfci: bool) -> bool {
    let m: *mut Json = device_meta(o);
    if !is(
        m,
        c"kind".as_ptr().cast_mut(),
        c"outlet".as_ptr().cast_mut(),
    ) || !is(m, c"mount".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut())
        || !get(m, c"circuit".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let gfci: bool = ((is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"el-outlet-wp".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || strstr(
            text(o, c"catalogId".as_ptr().cast_mut()),
            c"gfci".as_ptr().cast_mut(),
        ) != (null_mut::<c_void>() as *mut i8));
    return (gfci as i32) != (to_gfci as i32);
}

fn front(o: PlanRef<'_>) -> V {
    return rotate(v(0.0f64, 1.0f64), o.num(c"rotation"));
}

fn device_back(o: PlanRef<'_>) -> V {
    sub(o.xy(), mul(front(o), o.num(c"depth") * 0.5))
}

pub(crate) fn connection_anchor(lib: PlanRef<'_>, item: PlanRef<'_>) -> V {
    if catalog_definition(lib, item).is(c"mount", c"wall") {
        add(device_back(item), mul(front(item), 5.8))
    } else {
        item.xy()
    }
}

/// # Safety
/// The device and active catalog are readable for the lookup.
#[no_mangle]
pub unsafe extern "C" fn device_anchor(o: *mut Json) -> V {
    unsafe {
        connection_anchor(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

fn wall_device_host(w: PlanRef<'_>) -> bool {
    return !w.is_null()
        && length(w.direction()) >= 1.0f64
        && !w.is(c"kind", c"divider")
        && !w.is(c"kind", c"slab-footing")
        && !w.is(c"kind", c"railing")
        && !w.is(c"kind", c"deck-railing");
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Socket {
    pub wall: *mut Json,
    pub side: f64,
    pub x: f64,
    pub distance: f64,
}
unsafe fn on_face(o: *mut Json, w: *mut Json, thickness: f64, tolerance: f64) -> Socket {
    let u: V = unit(vec(w));
    let delta: V = sub(
        device_back(PlanRef::from_raw(o)),
        pt(w, c"a".as_ptr().cast_mut()),
    );
    let d: f64 = cross(u, delta);
    let side: f64 = (if (if fabs(d) > 1e-06f64 {
        d
    } else {
        cross(u, front(PlanRef::from_raw(o)))
    }) >= 0.0f64
    {
        1
    } else {
        (-1i32)
    }) as f64;
    let gap: f64 = fabs(fabs(d) - thickness * 0.5f64);
    let x: f64 = dot(delta, u);
    if w.is_null()
        || length(vec(w)) < 1.0f64
        || gap > tolerance
        || cross(u, front(PlanRef::from_raw(o))) * side < 0.9f64
        || x < (-0.5f64)
        || x > length(vec(w)) + 0.5f64
    {
        return Socket::default();
    }
    return Socket {
        wall: w,
        side: side,
        x: x,
        distance: gap,
    };
}

unsafe fn find_face(p: *mut Json, o: *mut Json, tolerance: f64) -> Socket {
    let mut best: Socket = Socket::default();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(
                    w,
                    c"levelId".as_ptr().cast_mut(),
                    text(o, c"levelId".as_ptr().cast_mut()),
                ) || !wall_device_host(PlanRef::from_raw(w))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let s: Socket = on_face(o, w, num(w, c"thickness".as_ptr().cast_mut()), tolerance);
                if !s.wall.is_null() && (best.wall.is_null() || s.distance < best.distance) {
                    best = s;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn attach_device(o: *mut Json, w: *mut Json, side: f64, x: f64) {
    let len: f64 = length(vec(w));
    let half: f64 = fmin(
        0.5f64 * num(o, c"width".as_ptr().cast_mut()) + 0.5f64,
        len * 0.5f64,
    );
    let n: V = mul(perp(unit(vec(w))), side);
    let q: V = add(
        along(w, clamp(x, half, len - half)),
        mul(
            n,
            0.5f64
                * (num(w, c"thickness".as_ptr().cast_mut()) + num(o, c"depth".as_ptr().cast_mut())),
        ),
    );
    setxy(
        o,
        v(
            round(q.x * 1000.0f64) / 1000.0f64,
            round(q.y * 1000.0f64) / 1000.0f64,
        ),
    );
    setnum(o, c"rotation".as_ptr().cast_mut(), atan2(-n.x, n.y));
    let ref_: *mut Json = ensure(o, c"elecWall".as_ptr().cast_mut(), OBJECT);
    setstr(ref_, c"wall".as_ptr().cast_mut(), id(w));
    setpt(
        ref_,
        c"a".as_ptr().cast_mut(),
        pt(w, c"a".as_ptr().cast_mut()),
    );
    setpt(
        ref_,
        c"b".as_ptr().cast_mut(),
        pt(w, c"b".as_ptr().cast_mut()),
    );
    setnum(
        ref_,
        c"t".as_ptr().cast_mut(),
        num(w, c"thickness".as_ptr().cast_mut()),
    );
}

unsafe fn follow(p: *mut Json, o: *mut Json, migration: bool) -> bool {
    if !is(
        device_meta(o),
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) {
        unset(o, c"elecWall".as_ptr().cast_mut());
        return true;
    }
    let ref_: *mut Json = get(o, c"elecWall".as_ptr().cast_mut());
    let w: *mut Json = find_id(
        get(p, c"walls".as_ptr().cast_mut()),
        text(ref_, c"wall".as_ptr().cast_mut()),
    );
    let mut placed: Socket = on_face(o, ref_, num(ref_, c"t".as_ptr().cast_mut()), 0.75f64);
    let attached: bool = !placed.wall.is_null()
        && (w.is_null()
            || (is(
                w,
                c"levelId".as_ptr().cast_mut(),
                text(o, c"levelId".as_ptr().cast_mut()),
            ) as i32)
                != 0);
    if (attached as i32) != 0 && (wall_device_host(PlanRef::from_raw(w)) as i32) != 0 {
        let a: V = pt(w, c"a".as_ptr().cast_mut());
        let b: V = pt(w, c"b".as_ptr().cast_mut());
        let old_a: V = pt(ref_, c"a".as_ptr().cast_mut());
        let old_b: V = pt(ref_, c"b".as_ptr().cast_mut());
        let same_a: bool = dist(a, old_a) < 0.01f64;
        let same_b: bool = dist(b, old_b) < 0.01f64;
        if ((same_a as i32) != 0
            && (same_b as i32) != 0
            && fabs(num(ref_, c"t".as_ptr().cast_mut()) - num(w, c"thickness".as_ptr().cast_mut()))
                < 0.01f64)
        {
            return true;
        }
        let len: f64 = dist(a, b);
        let old_len: f64 = dist(old_a, old_b);
        if dist(a, old_b) < 0.01f64 && dist(b, old_a) < 0.01f64 {
            placed.x = len - placed.x;
            placed.side *= -1i32 as f64;
        } else if (same_b as i32) != 0 && !same_a {
            placed.x += len - old_len;
        } else if !same_a && fabs(len - old_len) >= 0.01f64 {
            placed.x = dot(sub(device_back(PlanRef::from_raw(o)), a), unit(vec(w)));
        }
        if placed.x >= (-0.5f64) && placed.x <= len + 0.5f64 {
            attach_device(o, w, placed.side, placed.x);
            return true;
        }
    }
    let fit: Socket = find_face(
        p,
        o,
        if (attached as i32) != 0 && w.is_null() {
            12.0f64
        } else {
            1.5f64
        },
    );
    if !fit.wall.is_null() {
        attach_device(o, fit.wall, fit.side, fit.x);
    } else if (attached as i32) != 0 && w.is_null() && !migration {
        return false;
    } else if (attached as i32) != 0 && (wall_device_host(PlanRef::from_raw(w)) as i32) != 0 {
        attach_device(o, w, placed.side, placed.x);
    } else {
        unset(o, c"elecWall".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn remove_device(p: *mut Json, o: *mut Json) {
    if p == plan() {
        if selected(o) {
            toggle_selection(o);
        }
        if app().wire.get() == o || app().wire_press.get() == o || app().wire_first.get() == o {
            reset_wiring();
        }
    }
    erase(p, o);
}

unsafe fn unique_pair(wires: *mut Json, count0: i32, a: *mut i8, b: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let w: *mut Json = at(wires, i);
                if ((is(w, c"from".as_ptr().cast_mut(), a) as i32) != 0
                    && (is(w, c"to".as_ptr().cast_mut(), b) as i32) != 0)
                    || ((is(w, c"from".as_ptr().cast_mut(), b) as i32) != 0
                        && (is(w, c"to".as_ptr().cast_mut(), a) as i32) != 0)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn migrate_electrical(p: *mut Json) {
    let d: *mut Json = property(
        scene_library().data,
        c"electrical.defaults".as_ptr().cast_mut(),
    );
    let s: *mut Json = settings(p);
    if d.is_null() || s.is_null() {
        return;
    }
    let mut cfg: *mut Json = get(s, c"electrical".as_ptr().cast_mut());
    if cfg.is_null() || (*cfg).kind != OBJECT {
        cfg = put(s, c"electrical".as_ptr().cast_mut(), node(OBJECT));
    }
    if !get(cfg, c"counterHeight".as_ptr().cast_mut()).is_null()
        && get(cfg, c"aboveCabinet".as_ptr().cast_mut()).is_null()
    {
        setnum(
            cfg,
            c"aboveCabinet".as_ptr().cast_mut(),
            clamp(
                number(cfg, c"counterHeight".as_ptr().cast_mut(), 42.0f64) - 36.0f64,
                0.0f64,
                60.0f64,
            ),
        );
    }
    unset(cfg, c"counterHeight".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(d) {
            {
                let v0: *mut Json = at(d, i);
                let value: *mut Json = get(cfg, (*v0).key);
                if value.is_null() || ((*v0).kind != NIL && (*value).kind != (*v0).kind) {
                    put(cfg, (*v0).key, copy(v0));
                }
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct ElectricalRecord245 {
        pub key: *mut i8,
        pub lo: f64,
        pub hi: f64,
    }
    let mut ranges: [ElectricalRecord245; 6] = [
        ElectricalRecord245 {
            key: c"outletHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"switchHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"aboveCabinet".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 60.0f64,
        },
        ElectricalRecord245 {
            key: c"cabinetSide".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 96.0f64,
        },
        ElectricalRecord245 {
            key: c"garageHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"curvature".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 1.0f64,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[ElectricalRecord245; 6]>() / size_of::<ElectricalRecord245>()) as i32))
        {
            {
                let key: *mut i8 = ranges[i as usize].key;
                setnum(
                    cfg,
                    key,
                    clamp(
                        number(cfg, key, num(d, key)),
                        ranges[i as usize].lo,
                        ranges[i as usize].hi,
                    ),
                );
            }
            i += 1;
        }
    }
    if !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"solid".as_ptr().cast_mut(),
    ) && !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"dashed".as_ptr().cast_mut(),
    ) && !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"dotted".as_ptr().cast_mut(),
    ) {
        setstr(
            cfg,
            c"lineStyle".as_ptr().cast_mut(),
            text(d, c"lineStyle".as_ptr().cast_mut()),
        );
    }
    let color = PlanRef::from_raw(cfg).text(c"lineColor").to_bytes();
    if !matches!(color,[b'#',digits @ ..] if (3..=8).contains(&digits.len()) && digits.iter().all(u8::is_ascii_hexdigit))
    {
        setstr(
            cfg,
            c"lineColor".as_ptr().cast_mut(),
            text(d, c"lineColor".as_ptr().cast_mut()),
        );
    }
    let lib: *mut Json = get(cfg, c"library".as_ptr().cast_mut());
    let props: *mut Json = get(cfg, c"libraryProps".as_ptr().cast_mut());
    let defs: *mut Json = get(d, c"library".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            {
                let key: *mut i8 = (*at(defs, i)).key;
                if (*text(lib, key)) == 0 {
                    setstr(lib, key, text(defs, key));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = count(props) - 1;
        while i >= 0 {
            if (*at(props, i)).kind != OBJECT || get(defs, (*at(props, i)).key).is_null() {
                remove_at(props, i);
            }
            i -= 1;
        }
    }
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if find_id(sets, c"electrical-plan".as_ptr().cast_mut()).is_null() {
        let template0: *mut Json = get(
            at(
                get(scene_library().data, c"templates".as_ptr().cast_mut()),
                0,
            ),
            c"plan".as_ptr().cast_mut(),
        );
        let original: *mut Json = find_id(
            get(template0, c"layerSets".as_ptr().cast_mut()),
            c"electrical-plan".as_ptr().cast_mut(),
        );
        if !original.is_null() {
            push(sets, copy(original));
        }
    }
    let lights: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    if lights.is_null() || (*lights).kind != ARRAY {
        put(p, c"lightSets".as_ptr().cast_mut(), node(ARRAY));
    }
}

struct DeviceIndex<'a>(Vec<(&'a CStr, usize)>);

impl<'a> DeviceIndex<'a> {
    fn new(ids: impl Iterator<Item = &'a CStr>, skip_empty: bool) -> Self {
        let mut index: Vec<_> = ids
            .enumerate()
            .filter_map(|(i, key)| (!skip_empty || !key.is_empty()).then_some((key, i)))
            .collect();
        crt_sort(&mut index, |a, b| a.0.cmp(b.0));
        Self(index)
    }

    fn find(&self, key: &CStr) -> Option<usize> {
        // The original search picks the lower midpoint on even-length ranges.
        let mut entries = &self.0[..];
        while !entries.is_empty() {
            let mid = (entries.len() - 1) / 2;
            match key.cmp(entries[mid].0) {
                std::cmp::Ordering::Equal => return Some(entries[mid].1),
                std::cmp::Ordering::Less => entries = &entries[..mid],
                std::cmp::Ordering::Greater => entries = &entries[mid + 1..],
            }
        }
        None
    }

    fn endpoints(&self, wire: PlanRef<'_>) -> Option<(usize, usize)> {
        let a = self.find(wire.text(c"from"))?;
        let b = self.find(wire.text(c"to"))?;
        (a != b).then_some((a, b))
    }
}

#[no_mangle]
pub unsafe extern "C" fn clip_devices(clip: *mut Json, p: *mut Json, cutting: bool) {
    let items: *mut Json = get(clip, c"objects".as_ptr().cast_mut());
    if count(items) == 0 {
        return;
    }
    let index = DeviceIndex::new(PlanRef::from_raw(items).children().map(PlanRef::id), true);
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let out: *mut Json = get(clip, c"wires".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(wires) {
            {
                let wire: *mut Json = at(wires, i);
                let a: bool = index.find(PlanRef::from_raw(wire).text(c"from")).is_some();
                let b: bool = index.find(PlanRef::from_raw(wire).text(c"to")).is_some();
                if (if (cutting as i32) != 0 {
                    (((a as i32) != 0 || (b as i32) != 0) as i32)
                } else {
                    (((a as i32) != 0 && (b as i32) != 0) as i32)
                }) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                push(out, copy(wire));
                clip_appearance(clip, c"wires".as_ptr().cast_mut(), wire, wire);
                if !a || !b {
                    setbool(
                        ensure(clip, c"externalDevices".as_ptr().cast_mut(), OBJECT),
                        text(
                            wire,
                            if (a as i32) != 0 {
                                c"to".as_ptr().cast_mut()
                            } else {
                                c"from".as_ptr().cast_mut()
                            },
                        ),
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let set: *mut Json = at(sets, i);
                let mut saved: *mut Json = null_mut::<Json>();
                {
                    let mut field0: i32 = 0;
                    while field0 < 2 {
                        {
                            let key: *mut i8 = if field0 != 0 {
                                c"brightness".as_ptr().cast_mut()
                            } else {
                                c"on".as_ptr().cast_mut()
                            };
                            let list: *mut Json = get(set, key);
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < count(list) {
                                    {
                                        let state: *mut Json = at(list, j);
                                        if (*state).key.is_null()
                                            || index.find(CStr::from_ptr((*state).key)).is_none()
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        if saved.is_null() {
                                            saved = ensure(
                                                ensure(
                                                    clip,
                                                    c"lightStates".as_ptr().cast_mut(),
                                                    OBJECT,
                                                ),
                                                id(set),
                                                OBJECT,
                                            );
                                        }
                                        push(ensure(saved, key, OBJECT), copy(state));
                                    }
                                    j += 1;
                                }
                            }
                        }
                        field0 += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn paste_light_states(p: *mut Json, clip: *mut Json, ids: *mut Json) {
    let states: *mut Json = get(clip, c"lightStates".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(states) {
            {
                let state: *mut Json = at(states, i);
                let set: *mut Json =
                    find_id(get(p, c"lightSets".as_ptr().cast_mut()), (*state).key);
                if set.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut field0: i32 = 0;
                    while field0 < 2 {
                        {
                            let key: *mut i8 = if field0 != 0 {
                                c"brightness".as_ptr().cast_mut()
                            } else {
                                c"on".as_ptr().cast_mut()
                            };
                            let list: *mut Json = get(state, key);
                            {
                                let mut j: i32 = 0;
                                while j < count(list) {
                                    {
                                        let entry: *mut Json = at(list, j);
                                        let to: *mut i8 = text(ids, (*entry).key);
                                        if (*to) != 0 {
                                            put(ensure(set, key, OBJECT), to, copy(entry));
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        field0 += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

fn compact_connections(mut drawing: PlanEdit<'_>, keep: &[bool], removed: bool) {
    let wires = drawing.view().field(c"wires");
    if keep.is_empty() || wires.kind() != ARRAY || keep.len() != wires.count() as usize {
        return;
    }
    let active = editor_available() && drawing.view().as_ptr() == plan();
    let clear = removed || drawing.view().field(c"objectLayers").count() != 0;
    for (i, &retain) in keep.iter().enumerate() {
        if retain {
            continue;
        }
        let wire = drawing.view().field(c"wires").at(i as i32);
        let identity = wire.as_ptr().cast_mut();
        if clear && !wire.id().is_empty() {
            if removed {
                clear_row_bindings(&mut drawing, c"wires", i as i32)
            } else {
                clear_row_layer(&mut drawing, c"wires", i as i32)
            }
        }
        if active && app().contains_item(identity) {
            let editor = app();
            editor.context_selection.set(false);
            editor.dim_extensions.set(false);
            editor.toggle_item(identity);
        }
    }
    drawing.field(c"wires").retain_slots(keep);
}

fn unique_wires(
    wires: PlanRef<'_>,
    items: PlanRef<'_>,
    index: &DeviceIndex<'_>,
) -> Vec<(usize, usize, usize)> {
    let mut pairs: Vec<_> = wires
        .children()
        .enumerate()
        .filter_map(|(i, w)| {
            let (a, b) = index.endpoints(w)?;
            items
                .at(a as i32)
                .is(c"levelId", items.at(b as i32).text(c"levelId"))
                .then_some((a.min(b), a.max(b), i))
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup_by_key(|pair| (pair.0, pair.1));
    pairs
}

fn clean_connections(
    mut wires: PlanEdit<'_>,
    items: PlanRef<'_>,
    index: &DeviceIndex<'_>,
) -> Vec<bool> {
    let mut keep = vec![false; wires.view().count() as usize];
    for (a, _, i) in unique_wires(wires.view(), items, index) {
        keep[i] = true;
        let mut edit = wires.at(i as i32);
        if edit.view().id().is_empty() {
            edit.set_text(c"id", &entity_name(b'w'));
        }
        let level = items.at(a as i32).text(c"levelId");
        if !edit.view().is(c"levelId", level) {
            edit.set_text(c"levelId", level)
        }
        if !edit.view().field(c"bow").is_null() {
            edit.set_number(c"bow", clamp(edit.view().num(c"bow"), -1., 1.))
        }
    }
    keep
}

fn clean_light_sets(mut sets: PlanEdit<'_>, index: &DeviceIndex<'_>) {
    for i in (0..sets.view().count()).rev() {
        let mut set = sets.at(i);
        if set.view().id().is_empty() {
            sets.remove(i);
            continue;
        }
        if set.view().text(c"name").is_empty() {
            set.set_text(c"name", c"Light Set")
        }
        for (key, kind) in [(c"on", J_BOOL), (c"brightness", NUMBER)] {
            if set.view().field(key).kind() != OBJECT {
                set.replace_object(key)
            }
            let mut list = set.field(key);
            for j in (0..list.view().count()).rev() {
                let entry = list.view().at(j);
                if entry.kind() != kind || entry.key().and_then(|key| index.find(key)).is_none() {
                    list.remove(j);
                }
            }
        }
    }
}

fn normalize_circuits(mut plan: PlanEdit<'_>) {
    let Some([wires, sets, objects]) = plan.split_fields([c"wires", c"lightSets", c"objects"])
    else {
        return;
    };
    let items = objects.view();
    let index = DeviceIndex::new(items.children().map(PlanRef::id), true);
    let keep = clean_connections(wires, items, &index);
    clean_light_sets(sets, &index);
    compact_connections(plan.reborrow(), &keep, false);
    let active = plan
        .view()
        .settings()
        .field(c"electrical")
        .text(c"lightSet");
    if !active.is_empty() && plan.view().field(c"lightSets").find_id(active).is_null() {
        plan.field(c"settings")
            .field(c"electrical")
            .unset(c"lightSet");
    }
}

/// # Safety
/// The drawing is exclusively editable, with the current catalog and
/// editor selection available while importing device attachments.
#[no_mangle]
pub unsafe extern "C" fn normalize_electrical(p: *mut Json, migration: bool) {
    if migration {
        migrate_electrical(p);
    }
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let cfg: *mut Json = electrical(p);
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    if !get(scene_library().data, c"electrical".as_ptr().cast_mut()).is_null() {
        {
            let mut i: i32 = count(items) - 1;
            while i >= 0 {
                {
                    let o: *mut Json = at(items, i);
                    if strncmp(
                        text(o, c"catalogId".as_ptr().cast_mut()),
                        c"el-".as_ptr().cast_mut(),
                        3usize,
                    ) == 0
                        || !get(o, c"elecWall".as_ptr().cast_mut()).is_null()
                    {
                        if !follow(p, o, migration) {
                            remove_device(p, o);
                        }
                    }
                }
                i -= 1;
            }
        }
    }
    if count(wires) == 0 && count(sets) == 0 && (*text(cfg, c"lightSet".as_ptr().cast_mut())) == 0 {
        return;
    }
    normalize_circuits(unsafe { PlanEdit::from_raw(p) });
}

#[no_mangle]
pub unsafe extern "C" fn connect_wire(p: *mut Json, a: *mut Json, b: *mut Json) -> *mut Json {
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    if (flag(
        get(p, c"layerLocks".as_ptr().cast_mut()),
        c"electrical-wiring".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || a.is_null()
        || b.is_null()
        || a == b
        || !device_connectable(a)
        || !device_connectable(b)
        || !is(
            a,
            c"levelId".as_ptr().cast_mut(),
            text(b, c"levelId".as_ptr().cast_mut()),
        )
        || !unique_pair(wires, count(wires), id(a), id(b))
    {
        return null_mut::<Json>();
    }
    let w: *mut Json = create(
        p,
        c"wires".as_ptr().cast_mut(),
        text(a, c"levelId".as_ptr().cast_mut()),
    );
    setstr(w, c"from".as_ptr().cast_mut(), id(a));
    setstr(w, c"to".as_ptr().cast_mut(), id(b));
    return w;
}

/// Resolve the two endpoints independently so an incomplete wire can
/// still report its surviving device in the connection inspector.
pub(crate) fn wire_endpoints<'a>(plan: PlanRef<'a>, wire: PlanRef<'_>) -> [PlanRef<'a>; 2] {
    let objects = plan.field(c"objects");
    [c"from", c"to"].map(|key| objects.find_id(wire.text(key)))
}

pub(crate) fn symbol_radius(lib: PlanRef<'_>, item: PlanRef<'_>) -> f64 {
    let spec = catalog_definition(lib, item);
    if spec.is(c"mount", c"wall") {
        4.4
    } else if spec.field(c"electrical").is(c"kind", c"fan") {
        5.4
    } else {
        clamp(fmin(item.num(c"width"), item.num(c"depth")) * 0.5, 3., 10.) + 0.8
    }
}

/// # Safety
/// The device and active catalog are readable for the lookup.
#[no_mangle]
pub unsafe extern "C" fn wire_radius(o: *mut Json) -> f64 {
    unsafe {
        symbol_radius(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

fn wire_anchors(lib: PlanRef<'_>, plan: PlanRef<'_>, wire: PlanRef<'_>) -> Option<[V; 2]> {
    let pair = wire_endpoints(plan, wire);
    if pair.iter().any(|item| item.is_null()) {
        return None;
    }
    Some(pair.map(|item| connection_anchor(lib, item)))
}

pub(crate) struct WireShape {
    samples: [V; 25],
    radii: [f64; 2],
    ends: [V; 2],
}

impl WireShape {
    pub(crate) fn read(lib: PlanRef<'_>, plan: PlanRef<'_>, wire: PlanRef<'_>) -> Option<Self> {
        Self::between(lib, plan, wire, wire_endpoints(plan, wire))
    }

    pub(crate) fn between(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        wire: PlanRef<'_>,
        pair: [PlanRef<'_>; 2],
    ) -> Option<Self> {
        if pair.iter().any(|item| item.is_null()) {
            return None;
        }
        let [a, b] = pair.map(|item| connection_anchor(lib, item));
        let default = plan
            .settings()
            .field(c"electrical")
            .number(c"curvature", 0.2);
        Some(Self {
            samples: wire_path(a, b, wire.number(c"bow", default)),
            ends: [a, b],
            radii: pair.map(|item| symbol_radius(lib, item)),
        })
    }

    pub(crate) fn midpoint(&self) -> V {
        self.samples[12]
    }

    pub(crate) fn length(&self) -> f64 {
        self.samples
            .windows(2)
            .fold(0., |total, pair| total + dist(pair[1], pair[0]))
    }

    pub(crate) fn trimmed(&self) -> &[V] {
        &self.samples[visible_samples(&self.samples, self.ends, self.radii)]
    }

    fn output(mut self, trim: bool) -> ([V; 25], usize) {
        if !trim {
            return (self.samples, 25);
        }
        let range = visible_samples(&self.samples, self.ends, self.radii);
        let len = range.len();
        // The ABI copies all 25 initialized samples even for short wires.
        self.samples.copy_within(range, 0);
        (self.samples, len)
    }
}

fn curve_axis(a: V, b: V) -> V {
    perp(if a.x < b.x || (a.x == b.x && a.y <= b.y) {
        sub(b, a)
    } else {
        sub(a, b)
    })
}

pub(crate) fn wire_path(a: V, b: V, bow: f64) -> [V; 25] {
    let axis = mul(curve_axis(a, b), clamp(bow, -1.0, 1.0));
    let delta = sub(b, a);
    std::array::from_fn(|i| {
        let t = i as f64 / 24.0;
        add(add(a, mul(delta, t)), mul(axis, 4.0 * t * (1.0 - t)))
    })
}

fn visible_samples(q: &[V; 25], [a, b]: [V; 2], radii: [f64; 2]) -> std::ops::Range<usize> {
    let mut first = 0;
    let mut last = q.len() - 1;
    while first < q.len() - 1 && dist(q[first], a) < radii[0] {
        first += 1;
    }
    while last > 0 && dist(q[last], b) < radii[1] {
        last -= 1;
    }
    if first >= last {
        0..q.len()
    } else {
        first..last + 1
    }
}

/// # Safety
/// A non-null output must hold 25 writable points.
#[no_mangle]
pub unsafe extern "C" fn wire_points(a: V, b: V, bow: f64, q: *mut V) {
    if !q.is_null() {
        // SAFETY: the destination has exactly the native array shape.
        unsafe { q.cast::<[V; 25]>().write(wire_path(a, b, bow)) };
    }
}

/// # Safety
/// The plan, catalog and wire must be readable. Any non-null output has
/// space for the 25 samples required by the native contract.
#[no_mangle]
pub unsafe extern "C" fn wire_curve(p: *mut Json, o: *mut Json, q: *mut V, trim: bool) -> i32 {
    if q.is_null() {
        return 0;
    }
    // SAFETY: all scene and tree borrows finish before touching the output.
    let shape = unsafe {
        WireShape::read(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    let Some(shape) = shape else { return 0 };
    let (points, n) = shape.output(trim);
    unsafe { q.cast::<[V; 25]>().write(points) };
    n as i32
}

/// # Safety
/// The drawing, wire and active catalog must be readable.
#[no_mangle]
pub unsafe extern "C" fn wire_length(p: *mut Json, o: *mut Json) -> f64 {
    let shape = unsafe {
        WireShape::read(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    shape.map_or(0., |shape| shape.length())
}

fn wire_curvature([a, b]: [V; 2], q: V) -> Option<f64> {
    let axis = curve_axis(a, b);
    let d = dot(axis, axis);
    if d < 1e-6 {
        return None;
    }
    Some(clamp(
        round((1000. * dot(sub(q, mul(add(a, b), 0.5)), axis)) / d) * 0.001,
        -1.,
        1.,
    ))
}

/// # Safety
/// The plan and catalog must be readable and the caller must have
/// exclusive access to the wire during the final edit.
#[no_mangle]
pub unsafe extern "C" fn wire_bend(p: *mut Json, o: *mut Json, q: V) -> bool {
    if o.is_null() {
        return false;
    }
    let anchors = unsafe {
        wire_anchors(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    let Some(bow) = anchors.and_then(|ends| wire_curvature(ends, q)) else {
        return false;
    };
    // SAFETY: no drawing or endpoint borrows survive this write.
    unsafe { PlanEdit::from_raw(o) }.set_number(c"bow", bow);
    true
}

#[no_mangle]
pub unsafe extern "C" fn reset_wiring() {
    app().wire.set({
        let value = {
            let value = null_mut::<Json>();
            app().wire_press.set(value);
            value
        };
        app().wire_first.set(value);
        value
    });
    app().wire_chained.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn wire_target(q: V) -> *mut Json {
    let p: *mut Json = plan();
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut target: *mut Json = null_mut::<Json>();
    let mut best: f64 = fmax(8.0f64, 12.0f64 / fmax(tool_zoom(), 0.05f64));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !here(o)
                    || !device_connectable(o)
                    || !object_visible(p, o, default_layer(o), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: f64 = fmin(dist(q, device_anchor(o)), dist(q, xy(o)));
                if d <= best {
                    best = d;
                    target = o;
                }
            }
            i += 1;
        }
    }
    return target;
}

/// # Safety
/// The current plan stays readable. The item is used for identity only.
unsafe fn live_device(o: *mut Json) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let item = drawing.field(c"objects").resolve_child(o);
    !item.is_null()
        && item.is(
            c"levelId",
            drawing.field(c"levels").at(app().level.get()).id(),
        )
}

unsafe fn next_wire(target: *mut Json, mut star: bool, keep: bool) {
    star = (star as i32) != 0 || (app().wire_star.get() as i32) != 0;
    let first: *mut Json = if (live_device(app().wire_first.get()) as i32) != 0 {
        app().wire_first.get()
    } else {
        app().wire.get()
    };
    let start: *mut Json = if (star as i32) != 0 {
        first
    } else {
        app().wire.get()
    };
    if !live_device(start)
        || target.is_null()
        || start == target
        || (layer_locked(c"electrical-wiring".as_ptr().cast_mut()) as i32) != 0
    {
        return;
    }
    let wire: *mut Json = connect_wire(plan(), start, target);
    if wire.is_null() {
        if !star {
            app().wire.set(target);
        }
        return;
    }
    let a: *mut Json = string_value(id(first));
    let b: *mut Json = string_value(id(if (star as i32) != 0 {
        app().wire.get()
    } else {
        target
    }));
    let link: *mut Json = string_value(id(wire));
    if keep {
        select_one(wire);
    }
    changed(true);
    reset_wiring();
    if (keep as i32) != 0
        && !find_id(get(plan(), c"wires".as_ptr().cast_mut()), str(link)).is_null()
    {
        app()
            .wire_first
            .set(find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(a)));
        app()
            .wire
            .set(find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(b)));
    }
    drop(a);
    drop(b);
    drop(link);
}

#[no_mangle]
pub unsafe extern "C" fn wire_click(q: V, star: bool) {
    let target: *mut Json = wire_target(q);
    if !live_device(app().wire.get()) {
        reset_wiring();
    }
    if target.is_null() || (layer_locked(c"electrical-wiring".as_ptr().cast_mut()) as i32) != 0 {
        reset_wiring();
        browser_refresh(P_PROPERTIES, false);
        redraw();
        return;
    }
    let chain: bool = (app().wire.get() != (null_mut::<c_void>() as *mut Json));
    if !chain {
        app().wire_first.set({
            let value = target;
            app().wire.set(value);
            value
        });
        select_one(target);
    } else if target != app().wire.get() {
        next_wire(target, star, true);
    }
    if live_device(target) {
        app().wire_press.set(target);
        app().wire_chained.set(chain);
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn wire_release(q: V, star: bool, grip: bool) {
    let press: *mut Json = app().wire_press.get();
    let chain: bool = app().wire_chained.get();
    app().wire_press.set(null_mut::<Json>());
    if (live_device(press) as i32) != 0
        && ((grip as i32) != 0 || dist(q, world(app().press_pixel.get())) * tool_zoom() >= 5.0f64)
    {
        let target: *mut Json = wire_target(q);
        if !target.is_null() && target != press {
            app().wire.set(press);
            if app().wire_first.get().is_null() {
                app().wire_first.set(press);
            }
            next_wire(target, star, !grip);
            if !chain {
                reset_wiring();
            }
        }
    }
    if grip {
        reset_wiring();
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

struct Circuit {
    switches: Vec<bool>,
    groups: Vec<usize>,
    loads: Vec<usize>,
    // Each entry is a switch and the load it controls.
    links: Vec<(usize, usize)>,
}

fn root(group: &mut [usize], mut i: usize) -> usize {
    while group[i] != i {
        group[i] = group[group[i]];
        i = group[i];
    }
    i
}

impl Circuit {
    fn build(switches: Vec<bool>, edges: impl Iterator<Item = (usize, usize)>) -> Self {
        let mut groups: Vec<_> = (0..switches.len()).collect();
        let mut loads = groups.clone();
        let mut links = Vec::new();
        for (a, b) in edges {
            let x = root(&mut groups, a);
            let y = root(&mut groups, b);
            groups[y] = x;
            match (switches[a], switches[b]) {
                (false, false) => {
                    let x = root(&mut loads, a);
                    let y = root(&mut loads, b);
                    loads[y] = x;
                }
                (true, false) => links.push((a, b)),
                (false, true) => links.push((b, a)),
                (true, true) => {}
            }
        }
        for i in 0..switches.len() {
            groups[i] = root(&mut groups, i);
            loads[i] = root(&mut loads, i);
        }
        Self {
            switches,
            groups,
            loads,
            links,
        }
    }

    fn targets(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        let switch = self.switches[k];
        let mut seen = vec![false; self.switches.len()];
        for &(s, load) in &self.links {
            if switch && s == k {
                seen[self.loads[load]] = true;
            }
            if !switch && self.loads[load] == self.loads[k] {
                seen[s] = true;
            }
        }
        (0..self.switches.len()).filter(move |&i| {
            self.switches[i] != switch && seen[if switch { self.loads[i] } else { i }]
        })
    }

    /// End switches in each connected group are the farthest pair.
    fn ways(&self, positions: &[V]) -> Vec<Option<i32>> {
        #[derive(Clone, Default)]
        struct Pair {
            first: usize,
            last: usize,
            d: f64,
            n: usize,
        }
        let mut pairs = vec![Pair::default(); self.switches.len()];
        for (i, &pos) in positions.iter().enumerate() {
            if !self.switches[i] {
                continue;
            }
            let pair = &mut pairs[self.groups[i]];
            pair.n += 1;
            for (j, &other) in positions[..i].iter().enumerate() {
                if self.switches[j] && self.groups[i] == self.groups[j] {
                    let distance = dist(pos, other);
                    if distance > pair.d + 1e-9 || pair.first == pair.last {
                        pair.d = distance;
                        pair.first = j;
                        pair.last = i;
                    }
                }
            }
        }
        self.groups
            .iter()
            .enumerate()
            .map(|(i, &group)| {
                let pair = &pairs[group];
                (self.switches[i] && pair.n >= 2).then_some(if i == pair.first || i == pair.last {
                    3
                } else {
                    4
                })
            })
            .collect()
    }
}

fn circuit<'a>(
    lib: PlanRef<'_>,
    plan: PlanRef<'a>,
    level: Option<&CStr>,
    key: Option<&CStr>,
) -> (Circuit, Vec<PlanRef<'a>>, Option<usize>) {
    let mut objects = Vec::new();
    let mut switches = Vec::new();
    for item in plan.field(c"objects").children() {
        if level.is_some_and(|id| !item.is(c"levelId", id))
            || item.is(c"catalogId", c"el-added-light")
        {
            continue;
        }
        let meta = catalog_definition(lib, item).field(c"electrical");
        let switch = meta.is(c"kind", c"switch");
        if !switch && !meta.flag(c"load") && !provides_light(lib, item) {
            continue;
        }
        objects.push(item);
        switches.push(switch);
    }
    let index = DeviceIndex::new(objects.iter().map(|item| item.id()), false);
    let edges = plan
        .field(c"wires")
        .children()
        .filter_map(|w| index.endpoints(w));
    (
        Circuit::build(switches, edges),
        objects,
        key.and_then(|k| index.find(k)),
    )
}

pub(crate) fn labels_for_switches(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
) -> json::Owned {
    let (c, objects, _) = circuit(lib, plan, level, None);
    let positions: Vec<_> = objects.iter().map(|item| item.xy()).collect();
    let mut out = json::Owned::empty_object();
    for (i, auto) in c.ways(&positions).into_iter().enumerate() {
        if !c.switches[i] {
            continue;
        }
        let obj = objects[i];
        let meta = catalog_definition(lib, obj).field(c"electrical");
        let ways = auto
            .filter(|_| obj.field(c"props").option(c"autoType", true))
            .unwrap_or_else(|| meta.number(c"ways", 1.) as i32);
        let code = match ways {
            3 => c"S3",
            4 => c"S4",
            _ => c"S",
        };
        let label = bounded_label(&[code, meta.text(c"mod")], 15);
        out.edit().set_text(obj.id(), &label);
    }
    out
}

/// # Safety
/// The plan and active catalog are readable. Level is null or a terminated
/// string. The resulting object belongs to the caller.
#[no_mangle]
pub unsafe extern "C" fn switch_labels(p: *mut Json, level: *mut i8) -> *mut Json {
    // SAFETY: the output contains copies of all strings and keys.
    unsafe {
        labels_for_switches(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
        )
    }
    .into_raw()
}

pub(crate) fn related_devices<'a>(
    lib: PlanRef<'_>,
    plan: PlanRef<'a>,
    item: PlanRef<'_>,
) -> Vec<PlanRef<'a>> {
    let wires = plan.field(c"wires");
    if item.is_null() || wires.count() == 0 {
        return Vec::new();
    }
    if !item.field(c"from").is_null()
        && !item.field(c"to").is_null()
        && wires.child_index(item.as_ptr().cast_mut()).is_some()
    {
        let pair = wire_endpoints(plan, item);
        if pair.iter().any(|item| item.is_null()) {
            return Vec::new();
        }
        return pair.to_vec();
    }
    if !connectable(lib, item) {
        return Vec::new();
    }
    let (c, objects, k) = circuit(lib, plan, Some(item.text(c"levelId")), Some(item.id()));
    let Some(k) = k else { return Vec::new() };
    c.targets(k).map(|i| objects[i]).collect()
}

/// # Safety
/// The drawing, item and catalog are readable. Targets has one writable
/// pointer. The caller frees the array but never its borrowed devices.
#[no_mangle]
pub unsafe extern "C" fn circuit_targets(
    p: *mut Json,
    o: *mut Json,
    targets: *mut *mut *mut Json,
) -> i32 {
    if targets.is_null() {
        return 0;
    }
    // SAFETY: copy identities, leaving device ownership with the drawing.
    let items: Vec<_> = unsafe {
        related_devices(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    }
    .into_iter()
    .map(|item| item.as_ptr().cast_mut())
    .collect();
    // SAFETY: the count comes from the plan's i32-sized collection
    // or a pair of endpoints. Native code releases the array via free.
    unsafe {
        targets.write(null_mut());
        if items.is_empty() {
            return 0;
        }
        let data = resize(null_mut(), size_of_val(items.as_slice())).cast::<*mut Json>();
        if data.is_null() {
            return 0;
        }
        data.copy_from_nonoverlapping(items.as_ptr(), items.len());
        targets.write(data);
    }
    items.len() as i32
}

struct SwitchChange {
    lights: Vec<i32>,
    set: Option<i32>,
    on: bool,
}

impl SwitchChange {
    fn new(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        if !catalog_definition(lib, item)
            .field(c"electrical")
            .is(c"kind", c"switch")
        {
            return None;
        }
        let peers: std::collections::HashSet<_> = related_devices(lib, plan, item)
            .into_iter()
            .filter(|&target| provides_light(lib, target))
            .map(PlanRef::as_ptr)
            .collect();
        if peers.is_empty() {
            return None;
        }
        let set = current_light_set(plan);
        let mut lights = Vec::with_capacity(peers.len());
        // Any lit target makes the next switch action turn the group off.
        let mut on = true;
        for (index, light) in plan.field(c"objects").children().enumerate() {
            if peers.contains(&light.as_ptr()) {
                on &= !LightState::read(set, light).on;
                lights.push(index as i32);
            }
        }
        let set = plan
            .field(c"lightSets")
            .child_index(set.as_ptr().cast_mut());
        Some(Self { lights, set, on })
    }

    fn apply(self, mut plan: PlanEdit<'_>) {
        if let Some(index) = self.set {
            let (mut sets, objects) = plan.field_with(c"lightSets", c"objects");
            for i in self.lights {
                change_light(
                    sets.at(index),
                    Some(objects.at(i).id()),
                    i32::from(self.on),
                    -1.,
                );
            }
        } else {
            let mut objects = plan.field(c"objects");
            for i in self.lights {
                change_light(objects.at(i), None, i32::from(self.on), -1.);
            }
        }
    }
}

/// # Safety
/// The caller owns the editable drawing. The item and active catalog
/// must be readable for the initial query.
#[no_mangle]
pub unsafe extern "C" fn flip_switch(p: *mut Json, o: *mut Json) -> bool {
    let change = unsafe {
        SwitchChange::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
        )
    };
    let Some(change) = change else { return false };
    // SAFETY: only indices remain. No callbacks occur between planning
    // and applying this edit.
    change.apply(unsafe { PlanEdit::from_raw(p) });
    true
}

fn schedule_device_kind(o: PlanRef<'_>) -> i32 {
    let names = [c"outlet", c"jack", c"switch", c"light", c"fan"];
    let kind = o.text(c"kind");
    names
        .iter()
        .position(|&name| kind == name)
        .unwrap_or(names.len()) as i32
}

fn switch_description(code: &CStr, meta: PlanRef<'_>, weatherproof: bool) -> std::ffi::CString {
    let ways = match code.to_bytes().get(1) {
        Some(b'4') => c"4-way switch",
        Some(b'3') => c"3-way switch",
        _ => c"Single-pole switch",
    };
    let suffix = match meta.text(c"mod").to_bytes() {
        b"D" => c", dimmer",
        b"T" => c", timer",
        _ if weatherproof => c", weatherproof",
        _ => c"",
    };
    bounded_label(&[ways, suffix], 319)
}

pub(crate) fn electrical_table(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    level: Option<&CStr>,
) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let labels = labels_for_switches(lib, plan, level);
    let levels = plan.field(c"levels");
    for item in plan.field(c"objects").children() {
        if level.is_some_and(|id| !item.is(c"levelId", id)) || !connectable(lib, item) {
            continue;
        }
        let spec = catalog_definition(lib, item);
        let meta = spec.field(c"electrical");
        let label = labels.view().text(item.id());
        let is_switch = !label.is_empty();
        let weatherproof = spec.is(c"id", c"el-switch-wp");
        let code = if is_switch {
            label
        } else if meta.is_null() {
            c"L"
        } else {
            meta.text(c"code")
        };
        let key = if is_switch {
            bounded_label(
                &[c"switch:", code, if weatherproof { c":wp" } else { c"" }],
                255,
            )
        } else {
            bounded_label(&[spec.id()], 255)
        };
        let index = rows.view().children().position(|row| row.is(c"id", &key));
        let mut schedule = rows.edit();
        let mut row = if let Some(i) = index {
            schedule.at(i as i32)
        } else {
            let mut row = schedule.append_object();
            let switch;
            let description = if is_switch {
                switch = switch_description(code, meta, weatherproof);
                switch.as_c_str()
            } else if !meta.is_null() {
                meta.text(c"description")
            } else {
                spec.text(c"name")
            };
            let symbol = bounded_label(&[code, if weatherproof { c" WP" } else { c"" }], 127);
            let title = bounded_label(&[&symbol, c"   ", description], 511);
            row.set_text(c"label", &title);
            row.set_text(c"id", &key);
            row.set_text(c"catalogId", spec.id());
            row.set_text(c"symbol", &symbol);
            row.set_text(c"description", description);
            row.set_text(
                c"kind",
                if meta.is_null() {
                    c"light"
                } else {
                    meta.text(c"kind")
                },
            );
            row
        };
        let floor = item.text(c"levelId");
        let mut tally = row.ensure_object(c"levels");
        tally.set_number(floor, tally.view().num(floor) + 1.);
        row.set_number(c"total", row.view().num(c"total") + 1.);
        row.set_number(
            c"lumens",
            row.view().num(c"lumens") + fixture_output(lib, item),
        );
    }
    let mut schedule = rows.edit();
    for i in 0..schedule.view().count() {
        let mut row = schedule.at(i);
        let hint = schedule_hint(row.view(), levels);
        row.set_text(
            c"hint",
            CStr::from_bytes_until_nul(&hint).expect("reserved terminator"),
        );
    }
    schedule.sort_rows(|a, b| {
        schedule_device_kind(a)
            .cmp(&schedule_device_kind(b))
            .then_with(|| compare_names(a.text(c"description"), b.text(c"description")))
    });
    rows
}

/// # Safety
/// The plan and catalog are readable. Level is null or terminated.
/// The caller receives the complete, independently owned schedule.
#[no_mangle]
pub unsafe extern "C" fn electrical_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    unsafe {
        electrical_table(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
        )
    }
    .into_raw()
}

fn unlocked_connection(plan: PlanRef<'_>, wire: PlanRef<'_>) -> bool {
    let locks = plan.field(c"layerLocks");
    if locks.count() == 0 {
        return true;
    }
    let layer = assigned_layer(plan, c"wires", wire, Some(c"electrical-wiring"))
        .unwrap_or(c"electrical-wiring");
    !locks.flag(layer)
}

fn wire_has_device(wire: PlanRef<'_>, id: &CStr) -> bool {
    wire.is(c"from", id) || wire.is(c"to", id)
}

/// # Safety
/// The current drawing remains readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn wiring_available() -> bool {
    if !on_editor_thread() {
        return false;
    }
    let plan = unsafe { PlanRef::from_raw(plan()) };
    let floor = plan.field(c"levels").at(app().level.get());
    plan.field(c"wires")
        .children()
        .any(|wire| wire.is(c"levelId", floor.id()) && unlocked_connection(plan, wire))
}

fn disconnect_device(drawing: PlanEdit<'_>, index: i32) {
    let plan = drawing.view();
    let item = plan.field(c"objects").at(index);
    if item.is_null() {
        return;
    }
    let keep: Vec<_> = plan
        .field(c"wires")
        .children()
        .map(|wire| !wire_has_device(wire, item.id()) || !unlocked_connection(plan, wire))
        .collect();
    if keep.contains(&false) {
        compact_connections(drawing, &keep, true)
    }
}

#[derive(PartialEq, Eq)]
struct WiringDeletion {
    floor: std::ffi::CString,
    name: [u16; 256],
    wires: u64,
    keep: Vec<bool>,
    available: usize,
    locked: usize,
}

impl WiringDeletion {
    fn read(plan: PlanRef<'_>, level: i32) -> Option<Self> {
        let floor = plan.field(c"levels").at(level);
        if floor.is_null() {
            return None;
        }
        let wires = plan.field(c"wires");
        let mut locked = 0;
        let mut available = 0;
        let keep = wires
            .children()
            .map(|wire| {
                if !wire.is(c"levelId", floor.id()) {
                    return true;
                }
                if unlocked_connection(plan, wire) {
                    available += 1;
                    false
                } else {
                    locked += 1;
                    true
                }
            })
            .collect();
        if available == 0 {
            return None;
        }
        let mut name = [0; 256];
        write_wide(&mut name, floor.text(c"name"));
        Some(Self {
            floor: floor.id().to_owned(),
            name,
            wires: wires.stamp(0),
            keep,
            available,
            locked,
        })
    }
    fn prompt(&self) -> [u16; 512] {
        let mut message = [0; 512];
        let suffix = if self.available == 1 { "" } else { "s" };
        let name = if self.name[0] == 0 {
            String::from("this floor")
        } else {
            String::from_utf16_lossy(wide_content(&self.name))
        };
        let locked = if self.locked > 0 {
            " Connections on locked layers will be kept."
        } else {
            ""
        };
        append_wide(
            &mut message,
            &format!(
                "Delete {} electrical connection{suffix} on {name}?{locked}",
                self.available
            ),
        );
        message
    }
}

/// # Safety
/// The editor owns the main window and active plan. The native question
/// pumps messages, including possible document or floor changes.
unsafe fn delete_floor_wiring() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let level = app().level.get();
    let Some(request) = WiringDeletion::read(unsafe { PlanRef::from_raw(plan()) }, level) else {
        return;
    };
    let mut text = request.prompt();
    // SAFETY: only a local, terminated question is lent to Windows.
    if unsafe {
        native_prompt(
            app().main.get(),
            text.as_mut_ptr(),
            wide_ptr!("Delete Wiring"),
            4 | 256 | 32,
        )
    } != 6
        || !mark.current()
    {
        return;
    }
    let current = unsafe { PlanEdit::from_raw(plan()) };
    if WiringDeletion::read(current.view(), level).as_ref() != Some(&request) {
        return;
    }
    unsafe { reset_wiring() };
    compact_connections(current, &request.keep, true);
    unsafe { changed(true) };
}

unsafe fn convert_outlet(p: *mut Json, o: *mut Json, gfci: bool) -> bool {
    if !convertible_outlet(o, gfci) {
        return false;
    }
    let slot: *mut i8 = if (gfci as i32) != 0 {
        c"outletGfci".as_ptr().cast_mut()
    } else {
        c"outlet110".as_ptr().cast_mut()
    };
    let it: *mut Json = electrical_slot(p, slot);
    if it.is_null() || (is(o, c"catalogId".as_ptr().cast_mut(), id(it)) as i32) != 0 {
        return false;
    }
    let ref_: V = device_back(PlanRef::from_raw(o));
    let center: f64 =
        num(o, c"elevation".as_ptr().cast_mut()) + num(o, c"height".as_ptr().cast_mut()) * 0.5f64;
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(it));
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        num(it, c"width".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(it, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(it, c"height".as_ptr().cast_mut()),
    );
    setxy(
        o,
        add(
            ref_,
            mul(
                front(PlanRef::from_raw(o)),
                num(o, c"depth".as_ptr().cast_mut()) * 0.5f64,
            ),
        ),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        fmax(
            0.0f64,
            center - num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
    let auto_type: *mut Json = copy(property(o, c"props.autoType".as_ptr().cast_mut()));
    unset(o, c"props".as_ptr().cast_mut());
    if !get(it, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(it, c"defaultProps".as_ptr().cast_mut())),
        );
    }
    device_defaults(p, o, slot);
    if !auto_type.is_null() {
        put(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"autoType".as_ptr().cast_mut(),
            auto_type,
        );
    }
    return true;
}

// Keep the dialog's fixed byte limits, including the final zero.
fn append_label(buffer: &mut [i8], part: &[u8]) {
    let Some(terminator) = buffer.iter().position(|&b| b == 0) else {
        return;
    };
    let n = part.len().min(buffer.len() - terminator - 1);
    for (to, &from) in buffer[terminator..].iter_mut().zip(&part[..n]) {
        *to = from as i8;
    }
    buffer[terminator + n] = 0;
}

fn schedule_hint(row: PlanRef<'_>, levels: PlanRef<'_>) -> [u8; 640] {
    let mut buf = [0; 640];
    append_label(
        &mut buf,
        format!("Total {:.0}", row.num(c"total")).as_bytes(),
    );
    let counts = row.field(c"levels");
    for level in levels.children() {
        let count = counts.num(level.id());
        if count > 0.0 {
            append_label(&mut buf, b"    ");
            append_label(&mut buf, level.text(c"name").to_bytes());
            append_label(&mut buf, format!(" {count:.0}").as_bytes());
        }
    }
    let lumens = row.num(c"lumens");
    if lumens > 0.0 {
        append_label(&mut buf, format!("    {lumens:.0} lm").as_bytes());
    }
    buf.map(|b| b as u8)
}

fn device_name(lib: PlanRef<'_>, item: PlanRef<'_>, labels: PlanRef<'_>) -> CString {
    let label = item.text(c"label");
    if !label.is_empty() {
        return label.to_owned();
    }
    let code = labels.text(item.id());
    if !code.is_empty() {
        return bounded_label(&[c"Switch (", code, c")"], 63);
    }
    catalog_definition(lib, item).text(c"name").to_owned()
}

struct CircuitDescription {
    targets: [i8; 512],
    connections: CString,
    kind: [i8; 96],
}

impl CircuitDescription {
    fn read(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> Self {
        let labels = labels_for_switches(lib, plan, Some(item.text(c"levelId")));
        let n = plan
            .field(c"wires")
            .children()
            .filter(|&wire| wire_has_device(wire, item.id()))
            .count();
        let connections = CString::new(n.to_string()).unwrap();
        let code = labels.view().text(item.id()).to_bytes();
        let mut kind = [0; 96];
        append_label(&mut kind, code);
        append_label(
            &mut kind,
            match code.get(1) {
                Some(b'3') => b" (3-way)",
                Some(b'4') => b" (4-way)",
                _ => b" (Single-pole)",
            },
        );
        let list = related_devices(lib, plan, item);
        let mut targets = [0; 512];
        if list.is_empty() {
            append_label(&mut targets, b"None")
        } else {
            append_label(&mut targets, format!("{}: ", list.len()).as_bytes())
        }
        for (i, &peer) in list.iter().take(6).enumerate() {
            if i != 0 {
                append_label(&mut targets, b", ")
            }
            let name = device_name(lib, peer, labels.view());
            append_label(&mut targets, name.to_bytes());
        }
        if list.len() > 6 {
            append_label(
                &mut targets,
                format!(" and {} more", list.len() - 6).as_bytes(),
            )
        }
        Self {
            targets,
            connections,
            kind,
        }
    }
}

fn connection_fields(lib: PlanRef<'_>, plan: PlanRef<'_>, wire: PlanRef<'_>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Connection");
    let labels = labels_for_switches(lib, plan, Some(wire.text(c"levelId")));
    let [a, b] = wire_endpoints(plan, wire).map(|item| device_name(lib, item, labels.view()));
    let length = WireShape::read(lib, plan, wire).map_or(0., |shape| shape.length());
    let value = CString::new(plan_length_text(plan, length).as_bytes()).unwrap_or_default();
    let settings = plan.settings().field(c"electrical");
    fields
        .add(page, c"_from", wide_str!("From"), READ_FIELD)
        .options(&a);
    fields
        .add(page, c"_to", wide_str!("To"), READ_FIELD)
        .options(&b);
    fields
        .add(page, c"_length", wide_str!("Length in plan"), READ_FIELD)
        .options(&value);
    fields.add(page, c"label", wide_str!("Label"), LABEL);
    fields
        .add(page, c"_shown", wide_str!("Label display"), READ_FIELD)
        .options(if settings.option(c"showLabels", true) {
            c"At the midpoint"
        } else {
            c"Hidden in Electrical Defaults"
        });
    fields
        .add(page, c"bow", wide_str!("Curvature (-1 to 1)"), REAL_VALUE)
        .range(settings.number(c"curvature", 0.2), -1., 1.);
    fields.add(
        page,
        c"reset",
        wide_str!("Use default curvature"),
        CHECK_BOX,
    );
    fields
}

fn device_fields(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    item: PlanRef<'_>,
    center: f64,
) -> Option<InspectorFields> {
    let spec = catalog_definition(lib, item);
    let meta = spec.field(c"electrical");
    if meta.is_null() {
        return None;
    }
    let mut fields = InspectorFields::default();
    let device = wide_str!("Device");
    fields
        .add(device, c"_device", wide_str!("Device"), READ_FIELD)
        .options(meta.text(c"description"));
    let mount = match meta.text(c"mount").to_bytes() {
        b"wall" => c"Wall",
        b"ceiling" => c"Ceiling",
        _ => c"Floor",
    };
    fields
        .add(device, c"_mount", wide_str!("Mounted on"), READ_FIELD)
        .options(mount);
    fields.add(device, c"label", wide_str!("Label"), LABEL);
    fields
        .add(device, c"center", wide_str!("Height to center"), DISTANCE)
        .range(center, -1200., 2400.);
    fields
        .add(device, c"rotation", wide_str!("Rotation"), DEGREES)
        .range(0., -360., 360.);
    for (key, label) in [
        (c"width", wide_str!("Width").as_slice()),
        (c"depth", wide_str!("Depth")),
        (c"height", wide_str!("Height")),
    ] {
        fields
            .add(device, key, label, POSITIVE)
            .range(spec.num(key), 0.01, 600.);
    }
    let switch = meta.is(c"kind", c"switch");
    let connected = connectable(lib, item);
    if !switch && !connected {
        return Some(fields);
    }
    let info = CircuitDescription::read(lib, plan, item);
    let tab = wide_str!("Connection");
    if switch {
        fields
            .add(tab, c"_type", wide_str!("Switch type"), READ_FIELD)
            .options(fixed_cstr(&info.kind));
        fields
            .add(tab, c"_loads", wide_str!("Controls"), READ_FIELD)
            .options(fixed_cstr(&info.targets));
        fields
            .add(
                tab,
                c"props.autoType",
                wide_str!("Automatic switch type"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            tab,
            c"toggle",
            wide_str!("Toggle connected lights"),
            CHECK_BOX,
        );
    }
    if connected {
        if !switch && (meta.flag(c"load") || provides_light(lib, item)) {
            fields
                .add(tab, c"_switches", wide_str!("Switched by"), READ_FIELD)
                .options(fixed_cstr(&info.targets));
        }
        fields
            .add(tab, c"_links", wide_str!("Connections"), READ_FIELD)
            .options(&info.connections);
        fields.add(
            tab,
            c"wire",
            wide_str!("Start wiring from device"),
            CHECK_BOX,
        );
        let remove: &[u16] = if plan.field(c"layerLocks").count() != 0 {
            wide_str!("Remove unlocked connections")
        } else {
            wide_str!("Remove connections")
        };
        fields.add(tab, c"remove", remove, CHECK_BOX);
        fields.add(tab, c"saveDefault", wide_str!("Set as default"), CHECK_BOX);
    }
    Some(fields)
}

fn apply_connection(mut wire: PlanEdit<'_>, mut draft: json::Owned) {
    let reset = draft.view().flag(c"reset");
    draft.edit().unset(c"reset");
    wire.merge_from(draft.view());
    if reset {
        wire.unset(c"bow")
    }
}

fn apply_device(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    index: i32,
    draft: PlanRef<'_>,
    light: bool,
    faces: FaceView<'_>,
) {
    let mut item = drawing.field(c"objects").into_at(index);
    item.set_number(
        c"elevation",
        draft.num(c"center") - draft.num(c"height") * 0.5,
    );
    for key in [
        c"label",
        c"width",
        c"height",
        c"depth",
        c"rotation",
        c"props",
    ] {
        item.copy_field(draft, key);
    }
    if draft.flag(c"toggle") {
        let view = drawing.view();
        if let Some(change) = SwitchChange::new(lib, view, view.field(c"objects").at(index)) {
            change.apply(drawing.reborrow());
        }
    }
    if draft.flag(c"remove") {
        disconnect_device(drawing.reborrow(), index)
    }
    if light {
        FixtureChange::read(draft).apply(drawing.reborrow(), index)
    }
    if draft.flag(c"saveDefault") {
        let view = drawing.view();
        let item = view.field(c"objects").at(index);
        let outside = outside_device(lib, view, faces, item);
        if let Some(default) = DeviceChoice::read(lib, item, outside) {
            default.store(drawing.field(c"settings").ensure_object(c"electrical"));
        }
    }
}

/// # Safety
/// Only the editor thread may activate a tool. Both an edit notification
/// and a tool change may run another command before returning.
unsafe fn start_wiring(mark: DrawingMark, id: &CStr) {
    if visiting_specs() || !mark.same_drawing() {
        return;
    }
    let plan_now = unsafe { PlanRef::from_raw(plan()) };
    if plan_now.field(c"layerLocks").flag(c"electrical-wiring") {
        return;
    }
    let item = plan_now.field(c"objects").find_id(id);
    if item.is_null()
        || !item.is(
            c"levelId",
            plan_now.field(c"levels").at(app().level.get()).id(),
        )
    {
        return;
    }
    let Some(target) = DrawingRow::capture(plan_now, c"objects", item.as_ptr().cast_mut()) else {
        return;
    };
    unsafe { set_tool(WIRE) };
    let current = unsafe { PlanRef::from_raw(plan()) };
    let Some(i) = target.locate(current) else {
        return;
    };
    if current.field(c"layerLocks").flag(c"electrical-wiring") || app().tool.get() != WIRE {
        return;
    }
    let start = current.field(c"objects").at(i).as_ptr().cast_mut();
    app().wire_first.set(start);
    app().wire.set(start);
    unsafe { select_one(start) }
}

/// # Safety
/// The editor thread owns the active document, catalog and face graph.
/// No tree borrow is held over inspection. The argument is an identity
/// and may have disappeared before this command runs.
#[no_mangle]
pub unsafe extern "C" fn electrical_specification(o: *mut Json) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    if o.is_null() {
        return false;
    }
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    if let Some(target) = DrawingRow::capture(drawing, c"wires", o) {
        let wire = drawing.field(c"wires").resolve_child(o);
        if wire.field(c"from").is_null() || wire.field(c"to").is_null() {
            return false;
        }
        let Some(mut draft) = wire.duplicate() else {
            return false;
        };
        let mut fields = connection_fields(lib, drawing, wire);
        if unsafe { fields.edit(wide_str!("Electrical Connection"), &mut draft) } {
            let mut current = unsafe { PlanEdit::from_raw(plan()) };
            let Some(index) = target.locate(current.view()) else {
                return true;
            };
            apply_connection(current.field(c"wires").at(index), draft);
            unsafe { changed(true) };
        }
        return true;
    }
    let Some(target) = DrawingRow::capture(drawing, c"objects", o) else {
        return false;
    };
    let item = drawing.field(c"objects").resolve_child(o);
    let center = item.num(c"elevation") + item.num(c"height") * 0.5;
    let Some(mut fields) = device_fields(lib, drawing, item, center) else {
        return false;
    };
    let Some(mut draft) = item.duplicate() else {
        return false;
    };
    draft.edit().set_number(c"center", center);
    let page = LightPage::add(&mut fields, lib, drawing, item, app().lights_mode.get());
    let light = page.is_some();
    let accepted = unsafe {
        LightPage::show(
            page,
            null_mut(),
            wide_str!("Electrical Specification"),
            fields,
            &mut draft,
            None,
        )
    };
    if accepted {
        // SAFETY: re-resolve the active trees and the selection only
        // after the nested message loop has finished.
        let current = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = target.locate(current.view()) else {
            return true;
        };
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        let faces = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
        apply_device(lib, current, index, draft.view(), light, faces);
        unsafe { changed(true) };
        if draft.view().flag(c"wire") {
            unsafe { start_wiring(mark, draft.view().id()) }
        }
    }
    true
}

fn device_tool(cmd: i32) -> bool {
    return cmd >= EL_OUTLET && cmd <= EL_ADD_LIGHT;
}

unsafe fn device_for_tool(cmd: i32) -> *mut Json {
    let mut keys: [*mut i8; 6] = [
        c"outlet110".as_ptr().cast_mut(),
        c"outletGfci".as_ptr().cast_mut(),
        c"outlet220".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
        c"lightCeiling".as_ptr().cast_mut(),
        null_mut::<i8>(),
    ];
    let key: *mut i8 = keys[(cmd - EL_OUTLET) as usize];
    return if !key.is_null() {
        electrical_slot(plan(), key)
    } else {
        get(devices(), c"el-added-light".as_ptr().cast_mut())
    };
}

#[no_mangle]
pub unsafe extern "C" fn sync_device_placement() {
    if app().tool.get() == PLACE && (device_tool(app().variant.get()) as i32) != 0 {
        choose_placement_item(device_for_tool(app().variant.get()));
    }
}

#[no_mangle]
pub unsafe extern "C" fn electrical_place(pos: V) -> bool {
    if !device_tool(app().variant.get())
        && get(app().item.get(), c"electrical".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if layer_locked(text(app().item.get(), c"layer".as_ptr().cast_mut())) {
        status();
        return true;
    }
    let o: *mut Json = device_at(
        plan(),
        floor_data(),
        app().faces.as_ptr(),
        pos,
        app().variant.get(),
        app().item.get(),
        false,
    );
    if o.is_null() {
        notice(wide_ptr!("Choose an open wall face or a cabinet side."));
    } else {
        select_one(o);
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_click(q: V) -> bool {
    if app().variant.get() != EL_AUTO_OUTLET {
        return false;
    }
    if layer_locked(c"electrical".as_ptr().cast_mut()) {
        status();
        return true;
    }
    let index: i32 = room_at(app().faces.as_ptr(), q);
    if index < 0 {
        notice(wide_ptr!(
            "Click inside a room. Use the Outlet tool to place outlets outside."
        ));
        return true;
    }
    if auto_devices(
        plan(),
        floor_data(),
        app().faces.as_ptr(),
        index,
        false,
        false,
    ) > 0
    {
        changed(true);
    } else {
        notice(wide_ptr!("No additional outlets fit here."));
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_command(cmd: i32) -> bool {
    let p: *mut Json = plan();
    if device_tool(cmd) {
        app().item.set(device_for_tool(cmd));
        start_variant(PLACE, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == EL_AUTO_OUTLET {
        if app().view.get() != PLAN_VIEW {
            show_view(PLAN_VIEW);
        }
        start_variant(SELECT_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == EL_AUTO_LIGHT || cmd == EL_FLOOR_OUTLETS {
        if layer_locked(c"electrical".as_ptr().cast_mut()) {
            return true;
        }
        let mut room: i32 = -1i32;
        {
            let mut j: i32 = 0;
            'cycle1: while j < app().faces.get().n {
                if room_selected(j) {
                    room = -2i32;
                    break 'cycle1;
                }
                j += 1;
            }
        }
        let n: i32 = auto_devices(
            p,
            floor_data(),
            app().faces.as_ptr(),
            room,
            cmd == EL_AUTO_LIGHT,
            cmd == EL_FLOOR_OUTLETS && room == (-1i32),
        );
        if n != 0 {
            changed(true);
        } else {
            notice(if cmd == EL_AUTO_LIGHT {
                wide_ptr!("No rooms need more lights.")
            } else {
                wide_ptr!("No additional outlets fit on this floor.")
            });
        }
        return true;
    }
    if cmd == EL_DELETE {
        delete_floor_wiring();
        return true;
    }
    if cmd == EL_SCHEDULE {
        return open_schedule_key(c"electrical-schedule".as_ptr().cast_mut());
    }
    if cmd == EL_RESET_BOW || cmd == EL_TO_GFCI || cmd == EL_TO_110 || cmd == EL_SET_DEFAULT {
        let mut ok: bool = false;
        {
            let mut i: i32 = 0;
            'cycle3: while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if item_locked(o) {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    if cmd == EL_RESET_BOW {
                        if !get(o, c"bow".as_ptr().cast_mut()).is_null()
                            && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
                        {
                            unset(o, c"bow".as_ptr().cast_mut());
                            ok = true;
                        }
                    } else if cmd == EL_SET_DEFAULT {
                        if selection_count() == 1 {
                            ok = electrical_set_default(p, o, exterior_device(o));
                        }
                    } else {
                        {
                            let place = &raw mut ok;
                            *place = ((*place as i32)
                                | (convert_outlet(p, o, cmd == EL_TO_GFCI) as i32))
                                != 0;
                            *place
                        };
                    }
                }
                i += 1;
            }
        }
        if ok {
            changed(true);
        } else {
            notice(wide_ptr!("Select a matching device or connection first."));
        }
        return true;
    }
    return false;
}

#[cfg(test)]
mod circuit_tests {
    use super::*;
    #[test]
    fn loads_share_switches_without_bridging_other_loads() {
        let c = Circuit::build(
            vec![true, false, false, true, false],
            [(0, 1), (1, 2), (2, 3), (3, 4), (1, 0)].into_iter(),
        );
        assert_eq!(c.targets(0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(c.targets(2).collect::<Vec<_>>(), [0, 3]);
        assert_eq!(c.targets(3).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(c.targets(4).collect::<Vec<_>>(), [3]);
    }
    #[test]
    fn three_way_switches_are_the_distant_pair() {
        let c = Circuit::build(
            vec![true, true, false, true, true],
            [(1, 2), (2, 0), (0, 3)].into_iter(),
        );
        let positions = [0., 4., 3., 1., 9.].map(|x| v(x, 0.));
        assert_eq!(c.ways(&positions), [Some(3), Some(3), None, Some(4), None]);
        assert_eq!(c.targets(4).count(), 0);
    }
    #[test]
    fn keep_first_wire_on_the_same_level() {
        let src = br#"{
            "objects":[{"id":"b"},{"id":"a"},{"id":"c","levelId":"up"}],
            "wires":[{"id":"wire1","from":"a","to":"b"},{"from":"b","to":"a"},
                     {"from":"a","to":"a"},{"from":"a","to":"c"},{"from":"a","to":"missing"}]
        }"#;
        let mut drawing = json::Owned::from_bytes(src).unwrap();
        let items = drawing.view().field(c"objects");
        let index = DeviceIndex::new(items.children().map(PlanRef::id), true);
        assert_eq!(
            unique_wires(drawing.view().field(c"wires"), items, &index),
            [(0, 1, 0)]
        );
        normalize_circuits(drawing.edit());
        let wires = drawing.view().field(c"wires");
        assert_eq!(wires.count(), 1);
        assert!(wires.at(0).is(c"from", c"a"));
    }

    #[test]
    fn switch_targets_are_resolved_before_editing_light_sets_or_devices() {
        let lib = json::Owned::from_bytes(
            br#"{"items":{
          "switch":{"electrical":{"kind":"switch","mod":"D"}},
          "lamp":{"lights":[{}]}}}"#,
        )
        .unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"objects":[
          {"id":"a","catalogId":"switch","levelId":"L","x":0},
          {"id":"b","catalogId":"lamp","levelId":"L","x":24,"props":{"on":false}},
          {"id":"c","catalogId":"lamp","levelId":"U","x":10}
        ],"wires":[{"from":"a","to":"b"},{"from":"a","to":"c"}],
        "settings":{"electrical":{"lightSet":"set"}},"lightSets":[{"id":"set"}]}"#,
        )
        .unwrap();
        let edit = |plan: PlanRef<'_>| {
            SwitchChange::new(lib.view(), plan, plan.field(c"objects").at(0)).unwrap()
        };
        let labels = labels_for_switches(lib.view(), plan.view(), Some(c"L"));
        assert_eq!(labels.view().text(c"a"), c"SD");
        let original = plan.view().field(c"objects").stamp(0);
        edit(plan.view()).apply(plan.edit());
        assert!(current_light_set(plan.view()).field(c"on").flag(c"b"));
        assert!(current_light_set(plan.view())
            .field(c"on")
            .field(c"c")
            .is_null());
        assert_eq!(original, plan.view().field(c"objects").stamp(0));
        edit(plan.view()).apply(plan.edit());
        assert!(!current_light_set(plan.view()).field(c"on").flag(c"b"));
        plan.edit().unset(c"lightSets");
        edit(plan.view()).apply(plan.edit());
        let lights = plan.view().field(c"objects");
        assert!(lights.at(1).field(c"props").flag(c"on"));
        assert!(lights.at(2).field(c"props").is_null());
    }

    #[test]
    fn mixed_switch_group_turns_off_then_on() {
        let lib = json::Owned::from_bytes(
            br#"{"items":{"sw":{"electrical":{"kind":"switch"}},"lamp":{"lights":[{}]}}}"#,
        )
        .unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"objects":[
          {"id":"s","catalogId":"sw","levelId":"L"},
          {"id":"a","catalogId":"lamp","levelId":"L","props":{"on":true}},
          {"id":"b","catalogId":"lamp","levelId":"L","props":{"on":false}}
        ],"wires":[{"from":"s","to":"a"},{"from":"s","to":"b"}]}"#,
        )
        .unwrap();
        for expected in [false, true] {
            let switch = plan.view().field(c"objects").at(0);
            let action = SwitchChange::new(lib.view(), plan.view(), switch).unwrap();
            action.apply(plan.edit());
            for item in plan.view().field(c"objects").children().skip(1) {
                assert_eq!(item.field(c"props").flag(c"on"), expected);
            }
        }
    }

    #[test]
    fn wire_trimming_keeps_endpoints_when_symbols_overlap() {
        let (a, b) = (v(0.0, 0.0), v(24.0, 0.0));
        let shape = WireShape {
            samples: wire_path(a, b, 0.),
            radii: [2., 3.],
            ends: [a, b],
        };
        let line = shape.trimmed();
        assert_eq!(line.len(), 20);
        assert_eq!((line[0].x, line[19].x), (2.0, 21.0));
        let mut curve = wire_path(a, b, 2.0);
        assert_eq!(curve[12].y, 24.0);
        assert_eq!(visible_samples(&curve, [a, b], [100., 100.]), 0..25);
        assert_eq!((curve[0].x, curve[24].x), (0.0, 24.0));
    }

    #[test]
    fn wiring_removal_rechecks_locks_and_preserves_other_floors() {
        let mut p=json::Owned::from_bytes(br#"{
            "levels":[{"id":"low","name":"Main"},{"id":"high"}],
            "wires":[{"id":"a","levelId":"low"},{"id":"b","levelId":"low"},{"id":"c","levelId":"high"}],
            "layerLocks":{"locked":true},"objectLayers":{"wires:b":"locked"}
        }"#).unwrap();
        let original = WiringDeletion::read(p.view(), 0).unwrap();
        assert_eq!((original.available, original.locked), (1, 1));
        assert_eq!(
            String::from_utf16_lossy(wide_content(&original.prompt())),
            "Delete 1 electrical connection on Main? Connections on locked layers will be kept."
        );
        p.edit().field(c"wires").at(0).set_number(c"bow", 0.2);
        assert!(WiringDeletion::read(p.view(), 0).as_ref() != Some(&original));
        p.edit().field(c"layerLocks").set_flag(c"locked", false);
        assert_eq!(WiringDeletion::read(p.view(), 0).unwrap().available, 2);
        p.edit().field(c"layerLocks").set_flag(c"locked", true);
        let current = WiringDeletion::read(p.view(), 0).unwrap();
        compact_connections(p.edit(), &current.keep, true);
        let wires = p.view().field(c"wires");
        assert_eq!(wires.count(), 2);
        assert_eq!(wires.at(0).id(), c"b");
        assert_eq!(wires.at(1).id(), c"c");
        assert!(WiringDeletion::read(p.view(), 0).is_none());
    }

    #[test]
    fn normalized_sets_drop_unknown_devices_and_keep_valid_overrides() {
        let mut p=json::Owned::from_bytes(br#"{
            "settings":{"electrical":{"lightSet":"old"}},
            "objects":[{"id":"lamp"}],
            "lightSets":[{"id":"new","on":{"lamp":false,"other":true},"brightness":{"lamp":36,"other":20}},{"name":"missing"}]
        }"#).unwrap();
        normalize_circuits(p.edit());
        let sets = p.view().field(c"lightSets");
        assert_eq!(sets.count(), 1);
        assert_eq!(sets.at(0).text(c"name"), c"Light Set");
        assert_eq!(sets.at(0).field(c"on").count(), 1);
        assert!(!sets.at(0).field(c"on").option(c"lamp", true));
        assert_eq!(sets.at(0).field(c"brightness").num(c"lamp"), 36.);
        assert!(sets.at(0).field(c"brightness").field(c"other").is_null());
        assert!(p
            .view()
            .settings()
            .field(c"electrical")
            .field(c"lightSet")
            .is_null());
    }

    #[test]
    fn full_circuit_label_stays_terminated() {
        let mut label = [0; 6];
        append_label(&mut label, b"1: ");
        append_label(&mut label, b"Light");
        append_label(&mut label, b" more");
        assert_eq!(label, [49, 58, 32, 76, 105, 0]);
    }
}
