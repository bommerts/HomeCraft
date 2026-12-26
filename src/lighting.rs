use crate::gl;
use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};
pub(crate) fn current_light_set(plan: PlanRef<'_>) -> PlanRef<'_> {
    plan.field(c"lightSets")
        .find_id(plan.settings().field(c"electrical").text(c"lightSet"))
}

pub(crate) fn provides_light(lib: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    catalog_definition(lib, item).field(c"lights").count() > 0
        || item.field(c"props").field(c"lightSources").count() > 0
}

/// # Safety
/// The item and active catalog are readable.
#[no_mangle]
pub unsafe extern "C" fn has_lights(o: *mut Json) -> bool {
    unsafe {
        provides_light(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LightState {
    pub(crate) on: bool,
    pub(crate) brightness: f64,
}

impl LightState {
    pub(crate) fn read(set: PlanRef<'_>, item: PlanRef<'_>) -> Self {
        let (on, percent) = if set.is_null() {
            let props = item.field(c"props");
            let id = item.text(c"catalogId");
            let fire = id == c"fx-wood-stove"
                || (id.to_bytes().starts_with(b"x18-") && props.has(c"fire"))
                || id
                    .to_bytes()
                    .windows(b"fx-fireplace-".len())
                    .any(|s| s == b"fx-fireplace-");
            (
                (!fire || props.option(c"fire", true)) && props.option(c"on", true),
                props.number(c"brightness", 100.),
            )
        } else {
            (
                set.field(c"on").flag(item.id()),
                set.field(c"brightness").number(item.id(), 100.),
            )
        };
        Self {
            on,
            brightness: clamp(percent, 0., 1000.) * 0.01,
        }
    }
}

#[test]
fn indexed_fireplaces_obey_the_fire_switch() {
    let mut item = json::Owned::from_bytes(
        br#"{"catalogId":"x18-test","props":{"on":true,"fire":false}}"#,
    ).unwrap();
    let set = PlanRef::empty();
    assert!(!LightState::read(set, item.view()).on);
    item.edit().field(c"props").set_flag(c"fire", true);
    assert!(LightState::read(set, item.view()).on);
    item.edit().field(c"props").set_flag(c"on", false);
    assert!(!LightState::read(set, item.view()).on);
}

/// # Safety
/// The drawing and item are readable. Optional brightness has one
/// writable double and is independent of both trees.
#[no_mangle]
pub unsafe extern "C" fn light_state(p: *mut Json, o: *mut Json, brightness: *mut f64) -> bool {
    // SAFETY: copy both scalar values before writing to the caller.
    let state = unsafe {
        LightState::read(
            current_light_set(PlanRef::from_raw(p)),
            PlanRef::from_raw(o),
        )
    };
    if !brightness.is_null() {
        unsafe { brightness.write(state.brightness) };
    }
    state.on
}

pub(crate) fn change_light(
    mut owner: PlanEdit<'_>,
    key: Option<&std::ffi::CStr>,
    on: i32,
    percent: f64,
) {
    let value = round(clamp(percent, 0., 1000.));
    if let Some(key) = key {
        if on >= 0 {
            owner.ensure_object(c"on").set_flag(key, on != 0);
        }
        if percent >= 0. {
            owner.ensure_object(c"brightness").set_number(key, value);
        }
    } else {
        let mut props = owner.ensure_object(c"props");
        if on >= 0 {
            props.set_flag(c"on", on != 0);
        }
        if percent >= 0. {
            props.set_number(c"brightness", value);
        }
    }
}

/// # Safety
/// The drawing and device are live. The caller can edit the active
/// light set or, if none is selected, the device itself.
#[no_mangle]
pub unsafe extern "C" fn set_light_state(p: *mut Json, o: *mut Json, on: i32, percent: f64) {
    // SAFETY: the device may be a detached inspector draft. Do not create
    // overlapping mutable views of the drawing and one of its children.
    let set = unsafe { current_light_set(PlanRef::from_raw(p)) }
        .as_ptr()
        .cast_mut();
    if set.is_null() {
        change_light(unsafe { PlanEdit::from_raw(o) }, None, on, percent);
    } else {
        let key = unsafe { PlanRef::from_raw(o) }.id().to_owned();
        change_light(unsafe { PlanEdit::from_raw(set) }, Some(&key), on, percent);
    }
}

fn active_index(plan: PlanRef<'_>) -> Option<i32> {
    let sets = plan.field(c"lightSets");
    let id = plan.settings().field(c"electrical").text(c"lightSet");
    (0..sets.count()).find(|&i| sets.at(i).is(c"id", id))
}

fn select_set(mut plan: PlanEdit<'_>, index: Option<i32>) {
    let id = index.map(|i| plan.view().field(c"lightSets").at(i).id().to_owned());
    let mut settings = plan.field(c"settings");
    let mut cfg = settings.ensure_object(c"electrical");
    if let Some(id) = id {
        cfg.set_text(c"lightSet", &id)
    } else {
        cfg.unset(c"lightSet")
    }
}

fn update_light(mut plan: PlanEdit<'_>, index: i32, on: Option<bool>, percent: Option<f64>) {
    let item = plan.view().field(c"objects").at(index);
    if item.is_null() {
        return;
    }
    let on = on.map_or(-1, i32::from);
    let percent = percent.unwrap_or(-1.);
    if let Some(set) = active_index(plan.view()) {
        let key = item.id().to_owned();
        change_light(plan.field(c"lightSets").at(set), Some(&key), on, percent);
    } else {
        change_light(plan.field(c"objects").at(index), None, on, percent)
    }
}

// The source can be a set in the very list being extended. Finish the
// entire copy, including the name, before changing the destination.
struct NewSet {
    name: CString,
    on: json::Owned,
    brightness: json::Owned,
}

impl NewSet {
    fn blank(name: &CStr) -> Self {
        Self {
            name: if name.is_empty() { c"Light Set" } else { name }.to_owned(),
            on: json::Owned::empty_object(),
            brightness: json::Owned::empty_object(),
        }
    }

    fn copy(
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        name: &CStr,
        from: PlanRef<'_>,
        selection: bool,
    ) -> Self {
        let current = current_light_set(plan);
        let mut draft = Self::blank(name);
        for item in plan
            .field(c"objects")
            .children()
            .filter(|&item| provides_light(lib, item))
        {
            let state = if from.is_null() {
                LightState::read(current, item)
            } else {
                LightState {
                    on: from.field(c"on").flag(item.id()),
                    brightness: from.field(c"brightness").number(item.id(), 100.) * 0.01,
                }
            };
            let enabled = if selection {
                selected(item.as_ptr().cast_mut())
            } else {
                state.on
            };
            if enabled {
                draft.on.edit().set_flag(item.id(), true)
            }
            if fabs(state.brightness - 1.) > 1e-6 {
                draft
                    .brightness
                    .edit()
                    .set_number(item.id(), round(state.brightness * 100.));
            }
        }
        draft
    }

    fn insert(self, mut plan: PlanEdit<'_>) -> Option<i32> {
        let n = plan.view().field(c"lightSets").count();
        if n >= 128 {
            return None;
        }
        let mut set = json::Owned::empty_object();
        let mut row = set.edit();
        row.set_text(c"id", &entity_name(b'l'));
        row.set_text(c"name", &self.name);
        row.replace(c"on", self.on);
        row.replace(c"brightness", self.brightness);
        plan.default_array(c"lightSets");
        if !plan.field(c"lightSets").append_owned(set) {
            return None;
        }
        select_set(plan, Some(n));
        Some(n)
    }
}

/// # Safety
/// The plan is editable, the catalog and source are readable, and the
/// optional name is terminated. The returned row is owned by the plan.
#[no_mangle]
pub unsafe extern "C" fn create_light_set(
    p: *mut Json,
    name: *mut i8,
    from: *mut Json,
    selection: bool,
) -> *mut Json {
    let drawing = unsafe { PlanRef::from_raw(p) };
    if drawing.field(c"lightSets").count() >= 128 {
        return null_mut();
    }
    let name = if name.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(name) }
    };
    let draft = unsafe {
        NewSet::copy(
            PlanRef::from_raw(scene_library().data),
            drawing,
            name,
            PlanRef::from_raw(from),
            selection,
        )
    };
    let mut plan = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = draft.insert(plan.reborrow()) else {
        return null_mut();
    };
    plan.field(c"lightSets").at(index).as_mut_ptr()
}

fn source_total(list: PlanRef<'_>) -> f64 {
    list.children()
        .fold(0., |n, source| n + source_lumens(source))
}

fn source_lumens(source: PlanRef<'_>) -> f64 {
    clamp(source.number(c"lumens", 800.), 0., 100000.)
}

// Cap outliers first. Carry the rounding remainder to the next lamp so
// the total remains exact, even for a fixture with unequal lamp weights.
fn distribute_power(list: &mut PlanEdit<'_>, desired: f64) {
    let mut weights: Vec<_> = list
        .view()
        .children()
        .enumerate()
        .filter(|(_, item)| item.kind() == OBJECT)
        .take(64)
        .map(|(i, item)| (i as i32, source_lumens(item)))
        .collect();
    let mut total: f64 = weights.iter().map(|&(_, amount)| amount).sum();
    let mut open = weights.len();
    let mut remaining = round(clamp(desired, 0., open as f64 * 100000.));
    loop {
        let before = open;
        for (index, weight) in &mut weights {
            if total <= 1e-8 {
                break;
            }
            if *weight >= 0. && remaining * *weight >= 100000. * total {
                list.at(*index).set_number(c"lumens", 100000.);
                remaining -= 100000.;
                total -= *weight;
                *weight = -1.;
                open -= 1;
            }
        }
        if open == before {
            break;
        }
    }
    for (index, weight) in weights {
        if weight < 0. {
            continue;
        }
        let part = if total > 1e-8 {
            remaining * weight / total
        } else {
            remaining / open as f64
        };
        let value = clamp(
            round(part),
            fmax(0., remaining - (open - 1) as f64 * 100000.),
            fmin(100000., remaining),
        );
        list.at(index).set_number(c"lumens", value);
        remaining -= value;
        total -= weight;
        open -= 1;
    }
}

fn size_source(mut source: PlanEdit<'_>, spec: PlanRef<'_>, fixture: PlanRef<'_>) {
    let kelvin = fixture.field(c"props").num(c"kelvin");
    if kelvin >= 1000. {
        source.set_number(c"kelvin", kelvin);
        source.unset(c"color");
    }
    let (y, base) = if spec.is(c"mount", c"wall") {
        (c"height", c"depth")
    } else {
        (c"depth", c"height")
    };
    for (axis, dimension) in [(c"x", c"width"), (c"y", y), (c"fromBase", base)] {
        let before = spec.num(dimension);
        let mut amount = source.view().num(axis);
        if before > 1e-6 {
            amount = amount * fixture.num(dimension) / before;
        }
        source.set_number(axis, amount);
    }
    let mut angle = source.view().num(c"direction") * std::f64::consts::PI / 180.;
    if fixture.flag(c"mirrored") {
        angle = std::f64::consts::PI - angle;
    }
    source.set_number(
        c"direction",
        fmod(
            (angle - fixture.num(c"rotation")) * 180. / std::f64::consts::PI + 720.,
            360.,
        ),
    );
}

fn clean_source(mut src: PlanEdit<'_>, index: usize) {
    if src.view().text(c"name").is_empty() {
        let label = std::ffi::CString::new(format!("Light {}", index + 1)).unwrap();
        src.set_text(c"name", &label);
    }
    if !src.view().is(c"type", c"spot") {
        src.set_text(c"type", c"point");
    }
    let output = source_lumens(src.view());
    src.set_number(c"lumens", output);
    let k = src.view().field(c"kelvin");
    // Explicit null temperature selects a custom six-digit color.
    if k.is_null()
        || k.kind() != NIL
        || parse_color(src.view().text(c"color").to_bytes(), false).is_none()
    {
        src.set_number(
            c"kelvin",
            clamp(src.view().number(c"kelvin", 2700.), 1000., 12000.),
        );
    }
    src.set_number(
        c"cutoff",
        clamp(src.view().number(c"cutoff", 90.), 1., 180.),
    );
    src.set_number(c"tilt", clamp(src.view().number(c"tilt", -90.), -90., 90.));
    src.set_number(
        c"direction",
        fmod(fmod(src.view().num(c"direction"), 360.) + 360., 360.),
    );
    src.set_number(
        c"dropoff",
        clamp(src.view().number(c"dropoff", 0.65), 0., 1.),
    );
    for key in [c"x", c"y", c"fromBase"] {
        src.set_number(key, clamp(src.view().num(key), -240., 240.));
    }
    src.set_flag(c"on", src.view().option(c"on", true));
}

pub(crate) fn fixture_sources(lib: PlanRef<'_>, item: PlanRef<'_>) -> json::Owned {
    let spec = catalog_definition(lib, item);
    let props = item.field(c"props");
    let own = props.field(c"lightSources");
    let custom = own.kind() == ARRAY && own.count() > 0;
    let sources = if custom { own } else { spec.field(c"lights") };
    let mut result = json::Owned::empty_array();
    for (i, source) in sources
        .children()
        .enumerate()
        .filter(|(_, s)| s.kind() == OBJECT)
        .take(64)
    {
        let Some(mut draft) = source.duplicate() else {
            continue;
        };
        if !custom {
            size_source(draft.edit(), spec, item);
        }
        clean_source(draft.edit(), i);
        result.edit().append_owned(draft);
    }
    let desired = props.number(c"lumens", -1.);
    if !custom && desired >= 0. {
        distribute_power(&mut result.edit(), desired);
    }
    result
}

pub(crate) fn fixture_output(lib: PlanRef<'_>, item: PlanRef<'_>) -> f64 {
    if !provides_light(lib, item) {
        return 0.;
    }
    source_total(fixture_sources(lib, item).view())
}

/// # Safety
/// The fixture and catalog are readable. The caller owns the new list.
#[no_mangle]
pub unsafe extern "C" fn light_sources(o: *mut Json) -> *mut Json {
    unsafe {
        fixture_sources(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .into_raw()
}

/// # Safety
/// The fixture and catalog are readable during this call.
#[no_mangle]
pub unsafe extern "C" fn fixture_lumens(o: *mut Json) -> f64 {
    unsafe {
        fixture_output(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
}

pub(crate) fn adjust_fixture(mut item: PlanEdit<'_>, lumens: f64, kelvin: f64) {
    let mut props = item.ensure_object(c"props");
    let mut own = props.field(c"lightSources");
    if own.view().count() != 0 {
        if lumens >= 0. {
            distribute_power(&mut own, lumens);
        }
        if kelvin >= 1000. {
            for i in 0..own.view().count() {
                let mut src = own.at(i);
                src.set_number(c"kelvin", clamp(kelvin, 1000., 12000.));
                src.unset(c"color");
            }
        }
        props.unset(c"lumens");
        props.unset(c"kelvin");
    } else {
        if lumens >= 0. {
            props.set_number(c"lumens", round(clamp(lumens, 0., 6400000.)));
        }
        if kelvin >= 1000. {
            props.set_number(c"kelvin", clamp(kelvin, 1000., 12000.));
        }
    }
}

/// # Safety
/// The caller owns this editable fixture for the duration of the edit.
#[no_mangle]
pub unsafe extern "C" fn set_light_power(o: *mut Json, lumens: f64, kelvin: f64) {
    adjust_fixture(unsafe { PlanEdit::from_raw(o) }, lumens, kelvin)
}

#[no_mangle]
pub extern "C" fn kelvin_rgb(kelvin: f64) -> u32 {
    let t: f64 = clamp(kelvin, 1000.0f64, 40000.0f64) / 100.0f64;
    let r: f64 = if t <= 66.0f64 {
        255.0f64
    } else {
        (329.698727446f64 * pow(t - 60.0f64, -0.1332047592f64))
    };
    let g: f64 = if t <= 66.0f64 {
        (99.4708025861f64 * log(t) - 161.1195681661f64)
    } else {
        (288.1221695283f64 * pow(t - 60.0f64, -0.0755148492f64))
    };
    let b: f64 = if t > 66.0f64 {
        255.0f64
    } else {
        (if t <= 19.0f64 {
            0.0f64
        } else {
            (138.5177312231f64 * log(t - 10.0f64) - 305.0447927307f64)
        })
    };
    return ((((round(clamp(r, 0.0f64, 255.0f64)) as u32) << 16)
        | ((round(clamp(g, 0.0f64, 255.0f64)) as u32) << 8))
        | (round(clamp(b, 0.0f64, 255.0f64)) as u32));
}

fn linear_channel(code: u32, adapt: bool) -> f64 {
    let mut c: f64 = ((code & 255u32) as f64) / 255.0f64;
    if adapt {
        c += 0.45f64 * (1.0f64 - c);
    }
    return if c <= 0.04045f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

fn light_tint(src: PlanRef<'_>) -> V3 {
    let kelvin = src.num(c"kelvin");
    let adapt = kelvin >= 1000.;
    let rgb = if adapt {
        kelvin_rgb(kelvin)
    } else {
        parse_color(src.text(c"color").to_bytes(), true).unwrap_or(16768964)
    };
    let c = V3 {
        x: linear_channel(rgb >> 16, adapt),
        y: linear_channel(rgb >> 8, adapt),
        z: linear_channel(rgb, adapt),
    };
    if adapt {
        times(
            c,
            1. / fmax(1e-6, 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z),
        )
    } else {
        c
    }
}

#[no_mangle]
pub extern "C" fn light_gain(lumens: f64, spot: bool, half_angle: f64) -> f64 {
    let cd: f64 = fmax(0.0f64, lumens)
        / (if (spot as i32) != 0 {
            (2.0f64
                * 3.141592653589793f64
                * (1.0f64
                    - cos((clamp(half_angle, 5.0f64, 89.0f64) * 3.141592653589793f64) / 180.0f64)))
        } else {
            (4.0f64 * 3.141592653589793f64)
        });
    return cd * 39.37f64 * 39.37f64 * 0.035f64;
}

fn lamp_of(
    item: PlanRef<'_>,
    spec: PlanRef<'_>,
    src: PlanRef<'_>,
    z: f64,
    power: f64,
    range: f64,
) -> Lamp {
    let h = item.num(c"height");
    let x = src.num(c"x");
    let y = src.num(c"y");
    let depth = src.num(c"fromBase");
    let wall = spec.is(c"mount", c"wall");
    let local = v(
        if item.flag(c"mirrored") { -x } else { x },
        if wall {
            depth - item.num(c"depth") * 0.5
        } else {
            y
        },
    );
    let q = add(item.xy(), rotate(local, item.num(c"rotation")));
    let up = if wall {
        h * 0.5 + y
    } else if spec.is(c"mount", c"ceiling") {
        h - depth
    } else {
        depth
    };
    let radians = |degrees: f64| degrees * std::f64::consts::PI / 180.;
    let tilt = radians(src.num(c"tilt"));
    let dir = radians(src.num(c"direction"));
    let half = clamp(src.num(c"cutoff") * 0.5, 1., 89.);
    let spot = src.is(c"type", c"spot");
    Lamp {
        point: V3 {
            x: q.x,
            y: z + up,
            z: q.y,
        },
        dir: V3 {
            x: cos(tilt) * cos(dir),
            y: sin(tilt),
            z: -cos(tilt) * sin(dir),
        },
        rgb: light_tint(src),
        gain: light_gain(src.num(c"lumens") * power, spot, half),
        range,
        cosine: cos(radians(half)),
        dropoff: src.num(c"dropoff"),
        spot,
        shadows: src.flag(c"shadows"),
    }
}

fn rank_lamp(l: Lamp, eye: V3) -> f64 {
    let v0: V3 = plus(l.point, times(eye, -1i32 as f64));
    return l.gain / (dot3(v0, v0) + 144.0f64);
}

impl Lamps {
    pub(crate) fn items(&self) -> &[Lamp] {
        &self.lamps[..self.count.clamp(0, self.lamps.len() as i32) as usize]
    }

    // Rank stably. Two fixtures with the same score retain their plan order.
    fn insert(&mut self, lamp: Lamp, eye: V3, cap: usize) {
        let cap = cap.min(self.lamps.len());
        if cap == 0 || lamp.gain <= 0.0 {
            return;
        }
        let score = rank_lamp(lamp, eye);
        let n = self.items().len().min(cap);
        let mut at = n;
        while at > 0 && score > rank_lamp(self.lamps[at - 1], eye) {
            at -= 1;
        }
        if at < cap {
            let end = (n + 1).min(cap);
            self.lamps.copy_within(at..end - 1, at + 1);
            self.lamps[at] = lamp;
            self.count = end as i32;
        }
    }
}

#[derive(Default)]
struct RankedLights {
    point: Lamps,
    spot: Lamps,
}

impl RankedLights {
    fn insert(&mut self, lamp: Lamp, eye: V3, cap: usize) {
        let list = if lamp.spot {
            &mut self.spot
        } else {
            &mut self.point
        };
        list.insert(lamp, eye, cap);
    }

    // Reserve one quarter for each type and distribute spare slots in
    // proportion to the remaining candidates.
    fn choose(&self, cap: usize) -> Lamps {
        let mut result = Lamps::default();
        let cap = cap.min(result.lamps.len());
        let points = self.point.items();
        let spots = self.spot.items();
        let (p, s) = (points.len(), spots.len());
        let (mut a, mut b) = (p, s);
        if p + s > cap {
            a = p.min(cap / 4);
            b = s.min(cap / 4);
            let free = cap - a - b;
            let extra =
                (free as f64 * (p - a) as f64 / ((p - a) + (s - b)) as f64).round() as usize;
            a += extra.min(p - a);
            b += (s - b).min(cap - a - b);
            a += (p - a).min(cap - a - b);
        }
        result.lamps[..a].copy_from_slice(&points[..a]);
        result.lamps[a..a + b].copy_from_slice(&spots[..b]);
        result.count = (a + b) as i32;
        result
    }
}

#[test]
fn source_limit_counts_only_lamps_and_respects_temperature_and_color() {
    let mut item = json::Owned::from_bytes(
        br##"{"props":{"lightSources":[
        null,{"color":"#123456","kelvin":null,"direction":-450,"fromBase":300},
        {"color":"#fff","kelvin":null}]}}"##,
    )
    .unwrap();
    for _ in 0..80 {
        item.edit()
            .field(c"props")
            .field(c"lightSources")
            .append_object();
    }
    let stamp = item.view().stamp(0);
    let list = fixture_sources(PlanRef::empty(), item.view());
    assert_eq!(item.view().stamp(0), stamp);
    assert_eq!(list.view().count(), 64);
    let first = list.view().at(0);
    assert_eq!(first.text(c"name"), c"Light 2");
    assert_eq!(first.num(c"direction"), 270.);
    assert_eq!(first.num(c"fromBase"), 240.);
    assert_eq!(first.field(c"kelvin").kind(), NIL);
    assert_eq!(list.view().at(1).num(c"kelvin"), 2700.);
    adjust_fixture(item.edit(), 6400001., 13000.);
    let sources = item.view().field(c"props").field(c"lightSources");
    assert_eq!(sources.at(1).num(c"kelvin"), 12000.);
    assert!(sources.at(1).field(c"color").is_null());
    assert_eq!(sources.at(64).num(c"lumens"), 100000.);
    assert!(sources.at(65).field(c"lumens").is_null());
}

#[test]
fn lamp_distribution_caps_outliers_and_assigns_the_exact_remainder() {
    let mut list =
        json::Owned::from_bytes(br#"[{"lumens":1},{"lumens":100000},{"lumens":0},{"lumens":1}]"#)
            .unwrap();
    distribute_power(&mut list.edit(), 100003.);
    assert_eq!(source_total(list.view()), 100003.);
    assert_eq!(list.view().at(1).num(c"lumens"), 100000.);
    assert_eq!(list.view().at(0).num(c"lumens"), 2.);
    assert_eq!(list.view().at(3).num(c"lumens"), 1.);
    distribute_power(&mut list.edit(), 0.);
    distribute_power(&mut list.edit(), 101.);
    assert_eq!(source_total(list.view()), 101.);
    assert_eq!(list.view().at(0).num(c"lumens"), 25.);
}

#[test]
fn collected_lamps_follow_layer_overrides_and_independent_mark_limits() {
    let mut plan=json::Owned::from_bytes(br#"{
        "levels":[{"id":"L","elevation":10}],
        "objects":[{"id":"lamp","catalogId":"el","levelId":"L","x":10,"y":5,"elevation":6,
            "props":{"lightSources":[{"fromBase":1,"showPosition":true},{"fromBase":2,"showPosition":true}]}}],
        "layers3d":{"electrical":false}}"#).unwrap();
    let lib = json::Owned::from_bytes(br#"{"items":{"el":{"layer":"electrical"}}}"#).unwrap();
    let collect = |plan: PlanRef<'_>| emission(lib.view(), plan, 1., V3::default(), Some(10), 1);
    assert!(collect(plan.view()).marks.is_empty());
    plan.edit().field(c"layers3d").set_flag(c"electrical", true);
    let out = collect(plan.view());
    assert_eq!(out.lamps.count, 2);
    assert_eq!(out.marks.len(), 1);
    assert_eq!(out.marks[0].y, 17.);
    let mut props = plan
        .edit()
        .into_field(c"objects")
        .into_at(0)
        .into_field(c"props");
    props.set_flag(c"on", false);
    assert_eq!(collect(plan.view()).lamps.count, 0);
}

#[test]
fn lamp_ranking_respects_capacity_and_source_order() {
    let eye = V3::default();
    let mut ranked = RankedLights::default();
    for i in 0..100 {
        ranked.insert(
            Lamp {
                gain: 1.0,
                range: i as f64,
                ..Default::default()
            },
            eye,
            usize::MAX,
        );
        ranked.insert(
            Lamp {
                gain: i as f64,
                spot: true,
                ..Default::default()
            },
            eye,
            usize::MAX,
        );
    }
    assert!(ranked.choose(0).items().is_empty());
    assert_eq!(ranked.choose(usize::MAX).items().len(), 64);
    let mut previous = 0;
    for limit in 1..=64 {
        let lamps = ranked.choose(limit);
        let selected = lamps.items();
        assert_eq!(selected.len(), limit);
        let points = selected.iter().take_while(|lamp| !lamp.spot).count();
        assert!(points >= previous && points >= limit / 4 && limit - points >= limit / 4);
        previous = points;
        for (index, lamp) in selected[..points].iter().enumerate() {
            assert_eq!(lamp.range, index as f64);
        }
        for (index, lamp) in selected[points..].iter().enumerate() {
            assert_eq!(lamp.gain, (99 - index) as f64);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LightSettings {
    mode: i32,
    automatic: bool,
    limit: i32,
    brightness: f64,
}

impl LightSettings {
    /// # Safety
    /// Capture on the editor thread with live preferences before spawning.
    pub(crate) unsafe fn capture() -> Self {
        Self::read(
            unsafe { PlanRef::from_raw(app().prefs.get()) },
            app().lights_mode.get(),
        )
    }

    pub(crate) fn read(preferences: PlanRef<'_>, mode: i32) -> Self {
        let prefs = preferences.field(c"lighting");
        Self {
            mode,
            automatic: prefs.option(c"autoOn", true),
            limit: clamp(prefs.number(c"maxLights", 12.0), 0.0, 64.0) as i32,
            brightness: clamp(prefs.number(c"brightness", 1.0), 0.0, 10.0),
        }
    }

    unsafe fn current() -> Self {
        scene_lighting().unwrap_or_else(|| Self::capture())
    }
}

impl LightSettings {
    /// Resolve the active view's render options lazily. A background render
    /// has its own copy of the site and must never access the editor.
    pub(crate) fn enabled(
        self,
        drawing: PlanRef<'_>,
        view: i32,
        active: Option<impl FnOnce() -> (json::Owned, f64)>,
    ) -> bool {
        if self.mode != 0 {
            return self.mode > 0;
        }
        if !self.automatic {
            return false;
        }
        if view == WALK_VIEW {
            return true;
        }
        let site = drawing.settings();
        let clock = site.field(c"sun");
        if !drawing
            .field(c"rendering")
            .option(c"nightLights", clock.option(c"nightLights", true))
        {
            return false;
        }
        let Some(active) = active else {
            return solar_position(site, clock).y <= 0.;
        };
        let (options, yaw) = active();
        let forward = V3 {
            x: -sin(yaw),
            y: 0.,
            z: -cos(yaw),
        };
        if options.view().has(c"_location") {
            sunlight(drawing, options.view(), forward, PlanRef::empty()).state <= 0
        } else {
            study_sun(drawing, options.view(), forward).state <= 0
        }
    }
}

/// # Safety
/// The drawing is readable for the call and either the active editor or
/// the current render job supplies the lighting settings.
#[no_mangle]
pub unsafe extern "C" fn interior_lights(p: *mut Json, view: i32) -> bool {
    let lights = unsafe { LightSettings::current() };
    let drawing = unsafe { PlanRef::from_raw(p) };
    let active = (!rendering_copy() && editor_available() && p == plan())
        .then_some(|| (unsafe { active_render_settings() }, app().yaw.get()));
    lights.enabled(drawing, view, active)
}

/// # Safety
/// The active render job must keep its settings and drawing readable.
#[no_mangle]
pub unsafe extern "C" fn light_limit(p: *mut Json) -> i32 {
    // SAFETY: the active scene and settings belong to the current render job.
    unsafe { LightSettings::current().limit_for(PlanRef::from_raw(p)) }
}
impl LightSettings {
    fn limit_for(self, drawing: PlanRef<'_>) -> i32 {
        if !current_light_set(drawing).is_null() {
            self.limit.max(32)
        } else {
            self.limit
        }
    }
}

#[derive(Default)]
struct Emission {
    lamps: Lamps,
    marks: Vec<V3>,
}

/// # Safety
/// The caller supplies a live drawing and the matching library or worker snapshot.
unsafe fn collect_emission(
    p: *mut Json,
    eye: V3,
    capacity: Option<i32>,
    max_marks: usize,
) -> Emission {
    // SAFETY: capture the scene and brightness before collecting lamps.
    // All room lists, light sources and ranked lamps are Rust-owned.
    unsafe {
        emission(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            LightSettings::current().brightness,
            eye,
            capacity,
            max_marks,
        )
    }
}

fn emission(
    lib: PlanRef<'_>,
    plan: PlanRef<'_>,
    brightness: f64,
    eye: V3,
    capacity: Option<i32>,
    max_marks: usize,
) -> Emission {
    let mut ranked = RankedLights::default();
    let mut marks = Vec::new();
    let cap = capacity.unwrap_or(0).clamp(0, 64) as usize;
    let items = plan.field(c"objects");
    let set = current_light_set(plan);
    for level in plan.field(c"levels").children() {
        let mut faces = None;
        for item in items.children() {
            if !item.is(c"levelId", level.id()) || !provides_light(lib, item) {
                continue;
            }
            if capacity.is_none() && item.field(c"props").field(c"lightSources").is_null() {
                continue;
            }
            let spec = catalog_definition(lib, item);
            let state = LightState::read(set, item);
            if !state.on
                || state.brightness <= 0.
                || !item_visible(plan, c"objects", item, spec.text(c"layer"), true)
            {
                continue;
            }
            let faces = faces.get_or_insert_with(|| DetectedFaces::new(plan, level.id()));
            let (range, offset) = if let Some(i) = faces.room_at(item.xy()) {
                let size = ring_dimensions(faces.corners(i));
                let tag = plan.field(c"roomTags").resolve_child(faces.rooms()[i].tag);
                (
                    clamp(length(size) * 1.3, 120., 480.),
                    room_base_offset(lib, plan, level, tag),
                )
            } else {
                (360., 0.)
            };
            let base = level.num(c"elevation") + offset + item.num(c"elevation");
            let sources = fixture_sources(lib, item);
            for light in sources.view().children() {
                if !light.flag(c"on") || light.num(c"lumens") <= 0. {
                    continue;
                }
                let lamp = lamp_of(
                    item,
                    spec,
                    light,
                    base,
                    state.brightness * brightness,
                    range,
                );
                if marks.len() < max_marks && light.flag(c"showPosition") {
                    marks.push(lamp.point);
                }
                if cap != 0 {
                    ranked.insert(lamp, eye, cap);
                }
            }
        }
    }
    Emission {
        lamps: ranked.choose(cap),
        marks,
    }
}

pub(crate) unsafe fn scene_lamps(p: *mut Json, eye: V3, limit: i32) -> Lamps {
    collect_emission(p, eye, Some(limit), 0).lamps
}

/// # Safety
/// Use a live scene and one writable output object, which may be uninitialized.
#[no_mangle]
pub unsafe extern "C" fn collect_lamps(p: *mut Json, eye: V3, out: *mut Lamps, cap: i32) {
    if !out.is_null() {
        unsafe {
            out.write(scene_lamps(p, eye, cap));
        }
    }
}

/// # Safety
/// Supply a live drawing and writable storage for size positions.
#[no_mangle]
pub unsafe extern "C" fn light_positions(p: *mut Json, out: *mut V3, size: i32) -> i32 {
    if out.is_null() || size <= 0 || !visible(p, c"electrical".as_ptr().cast_mut(), true) {
        return 0;
    }
    let marks = collect_emission(p, V3::default(), None, size as usize).marks;
    // The collector only appends while below the caller's capacity.
    unsafe {
        out.copy_from_nonoverlapping(marks.as_ptr(), marks.len());
    }
    marks.len() as i32
}

#[derive(Default)]
struct LightCache {
    data: std::rc::Rc<Emission>,
    eye: V3,
    enabled: bool,
}

thread_local! {
    static SCENE_LIGHTS:std::cell::RefCell<LightCache>=std::cell::RefCell::default();
}

#[no_mangle]
pub extern "C" fn draw_light_positions() {
    let data = SCENE_LIGHTS.with_borrow(|cache| std::rc::Rc::clone(&cache.data));
    if data.marks.is_empty() {
        return;
    }
    gl::draw_layer(gl::Layer::Lines, |pass| {
        pass.lamp_markers();
        pass.vertices(gl::Primitive::Lines, |vertices| {
            for &q in &data.marks {
                vertices.position(q.x - 3., q.y, q.z);
                vertices.position(q.x + 3., q.y, q.z);
                vertices.position(q.x, q.y - 3., q.z);
                vertices.position(q.x, q.y + 3., q.z);
                vertices.position(q.x, q.y, q.z - 3.);
                vertices.position(q.x, q.y, q.z + 3.);
            }
        });
    });
}

fn frame_lamps(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    settings: LightSettings,
    eye: V3,
    enabled: bool,
    rebuild: bool,
) -> Lamps {
    let refresh = rebuild
        || SCENE_LIGHTS.with_borrow(|cache| {
            let delta = plus(cache.eye, times(eye, -1.));
            enabled
                && (!cache.enabled
                    || (cache.data.lamps.count == 64 && dot3(delta, delta) > 24. * 24.))
        });
    if refresh {
        let visible = layer_visible(drawing, c"electrical", true);
        let data = if enabled || visible {
            emission(
                library,
                drawing,
                settings.brightness,
                eye,
                enabled.then_some(64),
                if visible { 4096 } else { 0 },
            )
        } else {
            Emission::default()
        };
        SCENE_LIGHTS.set(LightCache {
            enabled,
            eye,
            data: std::rc::Rc::new(data),
        });
    }
    let pool = SCENE_LIGHTS.with_borrow_mut(|cache| {
        cache.enabled = enabled;
        std::rc::Rc::clone(&cache.data)
    });
    let cap = settings.limit_for(drawing).clamp(0, 7) as usize;
    let mut ranked = RankedLights::default();
    if enabled {
        for &lamp in pool.lamps.items() {
            ranked.insert(lamp, eye, cap);
        }
    }
    ranked.choose(cap)
}

/// # Safety
/// The drawing, library and lighting preferences are pinned by this view.
pub(crate) unsafe fn illuminate_view(frame: &gl::Frame, eye: V3) {
    // SAFETY: read all editor data before entering the driver. The cache
    // holds copied lamp values and positions only.
    let lamps = {
        let (library, drawing, settings) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                LightSettings::current(),
            )
        };
        let view = app().view.get();
        let enabled = settings.enabled(
            drawing,
            view,
            (!rendering_copy())
                .then_some(|| (unsafe { active_render_settings() }, app().yaw.get())),
        ) && view != FRAME_VIEW;
        frame_lamps(
            library,
            drawing,
            settings,
            eye,
            enabled,
            app().rebuild.get(),
        )
    };
    frame.interior_lamps(lamps.items());
}

/// # Safety
/// Use a live editor and a current scene on its owning thread.
#[no_mangle]
pub unsafe extern "C" fn light_gl(eye: V3) {
    if let Some(frame) = gl::Frame::begin() {
        unsafe { illuminate_view(&frame, eye) };
    }
}

const BULB_OPTIONS:&CStr=c"other=Other|100=100 lm (accent)|300=300 lm (25 W eq.)|450=450 lm (40 W eq.)|650=650 lm (LED downlight)|800=800 lm (60 W eq.)|1100=1100 lm (75 W eq.)|1600=1600 lm (100 W eq.)|2600=2600 lm (150 W eq.)|3500=3500 lm (LED panel)";
const TEMPERATURE_OPTIONS:&CStr=c"other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|6500=6500 K (cool daylight)|custom=Custom Color";
const STOCK_TEMPERATURES:&CStr=c"other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|6500=6500 K (cool daylight)";

fn select_preset(values: &mut PlanEdit<'_>, path: &CStr, options: &CStr, value: f64) {
    let key = decimal_key(value);
    let known = options
        .to_bytes()
        .split(|&b| b == b'|')
        .any(|part| part.split(|&b| b == b'=').next() == Some(key.to_bytes()));
    values.set_text(path, if known { &key } else { c"other" });
}

fn adjust_preset(
    edits: &mut PlanEdit<'_>,
    preset: &'static CStr,
    field: &'static CStr,
    choices: &CStr,
    previous: &mut f64,
    custom: bool,
) -> Option<&'static CStr> {
    let mut value = edits.view().number(field, *previous);
    let mut refresh = None;
    if value != *previous && !custom {
        select_preset(edits, preset, choices, value);
        refresh = Some(preset);
    } else if let Some(selected) = edits
        .view()
        .text(preset)
        .to_str()
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0. && *v != value)
    {
        value = selected;
        edits.set_number(field, value);
        refresh = Some(field);
    }
    *previous = value;
    refresh
}

#[derive(Clone, Copy)]
struct SourceEdit {
    lumens: f64,
    temp: f64,
    custom: bool,
    original_spot: bool,
    had_color: bool,
}

impl SourceEdit {
    fn new(item: PlanRef<'_>, lumens: f64, temp: f64, custom: bool) -> Self {
        Self {
            lumens,
            temp,
            custom,
            original_spot: item.is(c"type", c"spot"),
            had_color: !item.field(c"color").is_null(),
        }
    }

    fn initialize(&self, mut draft: PlanEdit<'_>) {
        select_preset(&mut draft, c"_bulb", BULB_OPTIONS, self.lumens);
        if self.custom {
            draft.set_text(c"_temperature", c"custom")
        } else {
            select_preset(&mut draft, c"_temperature", TEMPERATURE_OPTIONS, self.temp)
        }
    }

    fn update(&mut self, mut edits: PlanEdit<'_>) -> (bool, [Option<&'static CStr>; 3]) {
        let custom = if edits.view().field(c"_temperature").is_null() {
            self.custom
        } else {
            edits.view().is(c"_temperature", c"custom")
        };
        let spot = if edits.view().field(c"type").is_null() {
            self.original_spot
        } else {
            edits.view().is(c"type", c"spot")
        };
        let bulb = adjust_preset(
            &mut edits,
            c"_bulb",
            c"lumens",
            BULB_OPTIONS,
            &mut self.lumens,
            false,
        );
        let temp = adjust_preset(
            &mut edits,
            c"_temperature",
            c"kelvin",
            TEMPERATURE_OPTIONS,
            &mut self.temp,
            custom,
        );
        let color = if custom
            && !self.custom
            && !self.had_color
            && edits.view().field(c"color").is_null()
        {
            let hex = CString::new(format!("#{:06X}", kelvin_rgb(self.temp))).unwrap();
            edits.set_text(c"color", &hex);
            Some(c"color")
        } else {
            None
        };
        self.custom = custom;
        (spot, [bulb, temp, color])
    }

    fn finish(self, mut src: PlanEdit<'_>) {
        if self.custom {
            src.set_null(c"kelvin");
            if src.view().text(c"color").is_empty() {
                src.set_text(c"color", c"#FFF1DC")
            }
        } else {
            src.set_number(c"kelvin", self.temp);
            src.unset(c"color");
        }
        src.set_number(
            c"direction",
            fmod(src.view().num(c"direction") + 360., 360.),
        );
        src.set_number(c"dropoff", src.view().num(c"_drop") * 0.01);
        for key in [c"_bulb", c"_temperature", c"_drop"] {
            src.unset(key);
        }
    }

    /// # Safety
    /// The owner is a live editor window or null and only the inspector
    /// can change this independent draft during the call.
    unsafe fn show(
        self,
        owner: *mut c_void,
        title: &[u16],
        mut fields: InspectorFields,
        draft: &mut json::Owned,
    ) -> Option<Self> {
        let edit = Rc::new(Cell::new(self));
        let context = InspectorContext::register(edit.clone())?;
        let ui = Inspector {
            owner,
            context: context.token(),
            on_edit: Some(source_changed),
            ..Default::default()
        };
        unsafe { fields.edit_using(title, draft, ui) }.then(|| edit.get())
    }
}

// The two native addresses are identity checks only. Obtain the editable
// tree from the registered inspector, never from the callback argument.
extern "C" fn source_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(state) = InspectorContext::<Cell<SourceEdit>>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let mut edit = state.get();
    let Some((spot, refresh)) = ui.edit(|changes| edit.update(changes)) else {
        return;
    };
    state.set(edit);
    // Release the edits borrow before any window message.
    for name in refresh.into_iter().flatten() {
        ui.refresh(name)
    }
    ui.enable(c"color", edit.custom);
    ui.enable(c"kelvin", !edit.custom);
    for key in [c"tilt", c"direction", c"cutoff", c"_drop"] {
        ui.enable(key, spot)
    }
}

fn bulb_fields(
    fields: &mut InspectorFields,
    page: &[u16],
    initial: f64,
    limit: f64,
    temp: f64,
    custom: bool,
) {
    fields
        .add(page, c"_bulb", wide_str!("Max intensity"), CHOICE)
        .options(BULB_OPTIONS);
    fields
        .add(page, c"lumens", wide_str!("Intensity (lm)"), REAL_VALUE)
        .range(initial, 0., limit);
    fields
        .add(page, c"_temperature", wide_str!("Temperature"), CHOICE)
        .options(if custom {
            TEMPERATURE_OPTIONS
        } else {
            STOCK_TEMPERATURES
        });
    fields
        .add(
            page,
            c"kelvin",
            wide_str!("Color temperature (K)"),
            REAL_VALUE,
        )
        .range(temp, 1000., 12000.);
}

/// # Safety
/// Supply a private device draft and a valid editor window or null. The
/// active catalog is accessed only before the modal message loop starts.
pub(crate) unsafe fn edit_light_defaults(owner: *mut c_void, mut device: PlanEdit<'_>) -> bool {
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let item = device.view();
    let list = fixture_sources(lib, item);
    let output = source_total(list.view());
    let temp = list.view().at(0).number(c"kelvin", 2700.);
    let edit = SourceEdit::new(item, output, temp, false);
    let mut values = json::Owned::empty_object();
    edit.initialize(values.edit());
    let mut fields = InspectorFields::default();
    let page = wide_str!("Default device");
    fields
        .add(page, c"_item", wide_str!("Library object"), READ_FIELD)
        .options(catalog_definition(lib, item).text(c"name"));
    bulb_fields(
        &mut fields,
        page,
        output,
        f64::from(list.view().count()) * 100000.,
        temp,
        false,
    );
    let props = device.ensure_object(c"props");
    fields
        .add(page, c"brightness", wide_str!("Brightness (%)"), REAL_VALUE)
        .range(props.view().number(c"brightness", 100.), 0., 1000.);
    if unsafe {
        edit.show(
            owner,
            wide_str!("Electrical Device Defaults"),
            fields,
            &mut values,
        )
    }
    .is_none()
    {
        return false;
    }
    let values = values.view();
    adjust_fixture(
        device.reborrow(),
        values.number(c"lumens", -1.),
        values.number(c"kelvin", -1.),
    );
    if !values.field(c"brightness").is_null() {
        device
            .ensure_object(c"props")
            .set_number(c"brightness", round(values.num(c"brightness")));
    }
    true
}

/// # Safety
/// The device is a detached editable draft kept live exclusively through
/// the modal dialog. The owner is a valid editor window or null.
#[no_mangle]
pub unsafe extern "C" fn light_device_defaults(owner: *mut c_void, device: *mut Json) -> bool {
    if !on_editor_thread() || device.is_null() {
        return false;
    }
    unsafe { edit_light_defaults(owner, PlanEdit::from_raw(device)) }
}

/// # Safety
/// The parent dialog owns this detached lamp and the owner window.
unsafe fn edit_source(owner: *mut c_void, src: &mut json::Owned) -> bool {
    let item = src.view();
    let k = item.field(c"kelvin");
    let edit = SourceEdit::new(
        item,
        item.number(c"lumens", 800.),
        item.number(c"kelvin", 2700.),
        !k.is_null() && k.kind() == NIL,
    );
    let dropoff = item.number(c"dropoff", 0.65) * 100.;
    edit.initialize(src.edit());
    src.edit().set_number(c"_drop", dropoff);
    let mut fields = InspectorFields::default();
    let source = wide_str!("Source");
    fields.add(source, c"name", wide_str!("Name"), LABEL);
    fields
        .add(source, c"on", wide_str!("On (this light)"), CHECK_BOX)
        .initial(1.);
    fields
        .add(source, c"type", wide_str!("Source type"), CHOICE)
        .options(c"point=Point Light|spot=Spot Light");
    bulb_fields(&mut fields, source, 800., 100000., 2700., true);
    fields
        .add(source, c"color", wide_str!("Custom color"), HEX_COLOR)
        .options(c"#FFF1DC");
    fields.add(
        source,
        c"shadows",
        wide_str!("Cast shadows in renders"),
        CHECK_BOX,
    );
    let pos = wide_str!("Position and aim");
    fields
        .add(pos, c"fromBase", wide_str!("From base"), DISTANCE)
        .range(2., -240., 240.);
    fields
        .add(pos, c"x", wide_str!("X position"), DISTANCE)
        .range(0., -240., 240.);
    fields
        .add(pos, c"y", wide_str!("Y position"), DISTANCE)
        .range(0., -240., 240.);
    fields
        .add(pos, c"tilt", wide_str!("Tilt (degrees)"), REAL_VALUE)
        .range(-90., -90., 90.);
    fields
        .add(
            pos,
            c"direction",
            wide_str!("Direction (degrees)"),
            REAL_VALUE,
        )
        .range(0., -360., 360.);
    fields
        .add(pos, c"cutoff", wide_str!("Cut off (degrees)"), REAL_VALUE)
        .range(90., 1., 180.);
    fields
        .add(pos, c"_drop", wide_str!("Drop off rate (%)"), REAL_VALUE)
        .range(65., 0., 100.);
    fields.add(
        pos,
        c"showPosition",
        wide_str!("Show position in camera view"),
        CHECK_BOX,
    );
    let Some(edit) = (unsafe { edit.show(owner, wide_str!("Light Source"), fields, src) }) else {
        return false;
    };
    edit.finish(src.edit());
    true
}

struct SourceRows {
    list: json::Owned,
    catalog: json::Owned,
    generation: u32,
    reset: bool,
    modified: bool,
}

fn new_source(number: i32) -> json::Owned {
    let mut source = json::Owned::empty_object();
    let mut row = source.edit();
    row.set_text(c"name", &CString::new(format!("Light {number}")).unwrap());
    row.set_text(c"type", c"point");
    for (key, value) in [
        (c"lumens", 800.),
        (c"kelvin", 2700.),
        (c"fromBase", 2.),
        (c"tilt", -90.),
        (c"direction", 0.),
        (c"cutoff", 90.),
        (c"dropoff", 0.65),
        (c"x", 0.),
        (c"y", 0.),
    ] {
        row.set_number(key, value);
    }
    row.set_flag(c"on", true);
    row.set_flag(c"shadows", false);
    row.set_flag(c"showPosition", false);
    source
}

fn source_cells(source: PlanRef<'_>) -> [Vec<u16>; 7] {
    let mut name = [0; 256];
    let mut color = [0; 32];
    let mut lumens = [0; 48];
    write_wide(&mut name, source.text(c"name"));
    append_wide(&mut lumens, &format!("{:.0} lm", source.num(c"lumens")));
    let temp = source.num(c"kelvin");
    if temp > 0. {
        append_wide(&mut color, &format!("{temp:.0} K"));
    } else {
        write_wide(&mut color, source.text(c"color"));
    }
    let yes = |on| {
        if on {
            wide_str!("Yes").to_vec()
        } else {
            wide_str!("No").to_vec()
        }
    };
    [
        name.to_vec(),
        if source.is(c"type", c"spot") {
            wide_str!("Spot").to_vec()
        } else {
            wide_str!("Point").to_vec()
        },
        lumens.to_vec(),
        color.to_vec(),
        yes(source.option(c"on", true)),
        yes(source.flag(c"shadows")),
        if source.flag(c"showPosition") {
            wide_str!("Show").to_vec()
        } else {
            wide_str!("Hide").to_vec()
        },
    ]
}

impl SourceRows {
    fn new(lib: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        let mut base = item.duplicate()?;
        base.edit().unset(c"props");
        Some(Self {
            list: fixture_sources(lib, item),
            catalog: fixture_sources(lib, base.view()),
            generation: 1,
            reset: false,
            modified: false,
        })
    }
    fn len(&self) -> i32 {
        self.list.view().count()
    }
    fn index(&self, tag: i64) -> Option<i32> {
        control_index(tag, self.generation, self.len() as usize).map(|n| n as i32)
    }
    fn edit_copy(&self, tag: i64) -> Option<json::Owned> {
        self.list.view().at(self.index(tag)?).duplicate()
    }
    fn apply(&mut self, cmd: i32, tag: Option<i64>, edited: Option<json::Owned>) -> Option<i32> {
        let n = self.len();
        let next = self.generation.checked_add(1)?;
        let focus = match cmd {
            16 if self.catalog.view().count() > 0 => {
                self.list = self.catalog.view().duplicate()?;
                0
            }
            12 if n < 64 => self
                .list
                .edit()
                .append_owned(new_source(n + 1))
                .then_some(n)?,
            13 => {
                let index = self.index(tag?)?;
                self.list.edit().exchange(index, edited?)?;
                index
            }
            14 if n < 64 => {
                let mut copy = self.edit_copy(tag?)?;
                let label = bounded_label(&[copy.view().text(c"name"), c" copy"], 4199);
                copy.edit().set_text(c"name", &label);
                self.list.edit().append_owned(copy).then_some(n)?
            }
            15 if n > 1 => {
                let index = self.index(tag?)?;
                self.list.edit().take_slot(index)?;
                index.min(n - 2)
            }
            18..=20 => {
                let index = self.index(tag?)?;
                let key = match cmd {
                    18 => c"on",
                    19 => c"shadows",
                    _ => c"showPosition",
                };
                let mut src = self.list.edit().into_at(index);
                let state = src.view().option(key, cmd == 18);
                src.set_flag(key, !state);
                index
            }
            _ => return None,
        };
        self.generation = next;
        self.modified = true;
        self.reset = cmd == 16;
        Some(focus)
    }
    fn snapshot(&self) -> (u32, Vec<[Vec<u16>; 7]>, [u16; 160]) {
        let list = self.list.view();
        let lit = list
            .children()
            .filter(|s| s.option(c"on", true))
            .map(|s| s.num(c"lumens"))
            .sum::<f64>();
        let mut text = [0; 160];
        append_wide(
            &mut text,
            &format!(
                "{} of 64 sources. {lit:.0} lm enabled out of {:.0} lm.",
                list.count(),
                source_total(list)
            ),
        );
        (
            self.generation,
            list.children().map(source_cells).collect(),
            text,
        )
    }
    fn finish(self) -> Option<json::Owned> {
        if !self.modified {
            None
        } else if self.reset {
            Some(json::Owned::empty_array())
        } else {
            Some(self.list)
        }
    }
}

struct SourceTable {
    rows: RefCell<SourceRows>,
    layout: Cell<DialogFrame>,
    dispatching: Cell<bool>,
}

impl SourceTable {
    fn columns(list: ReportList<'_>) {
        list.columns(
            [
                wide_str!("Name"),
                wide_str!("Type"),
                wide_str!("Intensity"),
                wide_str!("Color"),
                wide_str!("On"),
                wide_str!("Shadows"),
                wide_str!("Position"),
            ],
            [26, 11, 15, 15, 8, 13, 12],
        );
    }
    fn buttons(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let tag = list.selected().and_then(|i| list.tag(i));
        let (n, selected, reset) = {
            let rows = self.rows.borrow();
            (
                rows.len(),
                tag.and_then(|t| rows.index(t)).is_some(),
                !rows.reset && rows.catalog.view().count() > 0,
            )
        };
        window.enable_child(12, n < 64);
        window.enable_child(13, selected);
        window.enable_child(14, n < 64 && selected);
        window.enable_child(15, n > 1 && selected);
        window.enable_child(16, reset);
    }
    fn fill(&self, window: DialogWindow<'_>, list: ReportList<'_>, focus: i32) {
        let (generation, rows, text) = self.rows.borrow().snapshot();
        {
            let Some(_redraw) = list.refill() else { return };
            for (i, row) in rows.iter().enumerate() {
                let Some(tag) = control_tag(generation, i) else {
                    return;
                };
                if list
                    .insert(row.each_ref().map(Vec::as_slice), tag)
                    .is_none()
                {
                    window.end(false);
                    return;
                }
            }
            window.child_text(17, &text);
            if !rows.is_empty() {
                list.select(focus.min(rows.len() as i32 - 1))
            }
        }
        self.buttons(window, list);
    }
    /// # Safety
    /// The current registration owns both the list and its modal inspector.
    unsafe fn action(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        cmd: i32,
        row: Option<i32>,
    ) {
        let tag = row.and_then(|i| list.tag(i));
        if !window.is_live() {
            return;
        }
        let edited = if cmd == 13 {
            let Some(mut draft) = tag.and_then(|t| self.rows.borrow().edit_copy(t)) else {
                return;
            };
            // SAFETY: only a detached row enters the nested modal loop.
            if !unsafe { edit_source(window.handle, &mut draft) }
                || !list.live()
                || row.and_then(|i| list.tag(i)) != tag
            {
                return;
            }
            Some(draft)
        } else {
            None
        };
        let focus = self.rows.borrow_mut().apply(cmd, tag, edited);
        if let Some(i) = focus {
            self.fill(window, list, i)
        }
    }
    /// # Safety
    /// Called only by the Light Sources dialog with native message data.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        if self.dispatching.get() {
            return i64::from(msg == 273);
        }
        let _busy = TemporaryCell::new(&self.dispatching, true);
        if msg == 273 && matches!(wp & 65535, 1 | 2) {
            window.end(wp & 65535 == 1);
            return 1;
        }
        let Some(list) = (unsafe { ReportList::attach(window, 10) }) else {
            if msg == 272 {
                window.end(false)
            }
            return 0;
        };
        if msg == 272 {
            static ANCHORS: [DialogAnchor; 9] = [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 17,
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
            self.layout
                .set(unsafe { dialog_layout(window.handle, &ANCHORS) });
            list.configure();
            Self::columns(list);
            self.fill(window, list, 0);
            list.focus();
            return 0;
        }
        if unsafe { resize_dialog(window.handle, self.layout.get(), msg, wp, lp) } {
            if msg == 5 {
                Self::columns(list)
            }
            return 1;
        }
        if msg == 78 {
            // SAFETY: the list validates the sender before decoding the payload.
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => self.buttons(window, list),
                Some(ReportEvent::EndEdit | ReportEvent::Column(_) | ReportEvent::Return) => {}
                Some(ReportEvent::Click { row, column, twice }) => {
                    let cmd = match (column, twice) {
                        (4..=6, false) => 14 + column,
                        (4..=6, true) => return 0,
                        (_, true) => 13,
                        _ => return 0,
                    };
                    unsafe { self.action(window, list, cmd, Some(row)) }
                }
                Some(ReportEvent::Key(key)) => {
                    let cmd = match key {
                        113 => 13,
                        45 => 12,
                        46 => 15,
                        32 => 18,
                        _ => return 0,
                    };
                    unsafe { self.action(window, list, cmd, list.selected()) }
                }
                None => {}
            }
        }
        if msg == 273 {
            let cmd = (wp & 65535) as i32;
            if (12..=16).contains(&cmd) {
                unsafe { self.action(window, list, cmd, list.selected()) }
                return 1;
            }
        }
        0
    }
}

/// # Safety
/// The parent window is a live inspector. No references to the drawing,
/// catalog or the parent changes tree enter the nested dialog.
unsafe fn edit_sources(owner: *mut c_void, rows: SourceRows) -> Option<json::Owned> {
    let table = Rc::new(SourceTable {
        rows: RefCell::new(rows),
        layout: Cell::default(),
        dispatching: Cell::new(false),
    });
    let callback = table.clone();
    // SAFETY: the callback owns its state and releases it upon unregistering.
    let accepted = unsafe {
        run_dialog(owner, 229, move |window, msg, wp, lp| {
            callback.message(window, msg, wp, lp)
        })
    };
    if accepted != 1 {
        return None;
    }
    Rc::try_unwrap(table).ok()?.rows.into_inner().finish()
}

/// The source list is optional. An explicitly empty list restores the
/// original catalog sources, which differs from leaving the list alone.
pub(crate) struct FixtureChange {
    sources: Option<json::Owned>,
    power: Option<(f64, f64)>,
    state: Option<(i32, f64)>,
}

impl FixtureChange {
    pub(crate) fn read(values: PlanRef<'_>) -> Self {
        let sources = values.field(c"_fixtureSources");
        let on = values.field(c"_fixtureOn");
        let state = (!on.is_null() || !values.field(c"_fixturePercent").is_null()).then(|| {
            (
                if on.is_null() {
                    -1
                } else {
                    i32::from(values.flag(c"_fixtureOn"))
                },
                values.number(c"_fixturePercent", -1.),
            )
        });
        let power = (!values.field(c"_fixtureLumens").is_null()
            || !values.field(c"_fixtureTemp").is_null())
        .then(|| {
            (
                values.number(c"_fixtureLumens", -1.),
                values.number(c"_fixtureTemp", -1.),
            )
        });
        Self {
            sources: if sources.kind() == ARRAY {
                sources.duplicate()
            } else {
                None
            },
            power,
            state,
        }
    }
    pub(crate) fn consume(mut values: PlanEdit<'_>) -> Self {
        let change = Self::read(values.view());
        for key in [
            c"_fixtureOn",
            c"_fixturePercent",
            c"_fixtureLumens",
            c"_fixtureTemp",
            c"_fixtureSources",
        ] {
            values.unset(key);
        }
        change
    }
    pub(crate) fn apply_sources(self, mut item: PlanEdit<'_>) {
        if let Some(rows) = self.sources {
            let mut props = item.ensure_object(c"props");
            if rows.view().count() > 0 {
                props.replace(c"lightSources", rows);
            } else {
                props.unset(c"lightSources");
            }
            props.unset(c"lumens");
            props.unset(c"kelvin");
        }
        if let Some((lumens, temp)) = self.power {
            adjust_fixture(item, lumens, temp)
        }
    }
    pub(crate) fn apply(self, mut plan: PlanEdit<'_>, index: i32) {
        let item = plan.view().field(c"objects").at(index);
        if item.is_null() {
            return;
        }
        if let Some((on, percent)) = self.state {
            update_light(
                plan.reborrow(),
                index,
                (on >= 0).then_some(on != 0),
                (percent >= 0.).then_some(percent),
            );
        }
        self.apply_sources(plan.field(c"objects").at(index));
    }
}

/// # Safety
/// Values are readable and the fixture is editable after the snapshot.
#[no_mangle]
pub unsafe extern "C" fn apply_source_data(o: *mut Json, values: *mut Json) {
    let change = FixtureChange::read(unsafe { PlanRef::from_raw(values) });
    change.apply_sources(unsafe { PlanEdit::from_raw(o) });
}

/// # Safety
/// The editor has exclusive access to the active drawing, fixture and
/// separate values tree. The fixture may be a detached native draft.
#[no_mangle]
pub unsafe extern "C" fn apply_light_fields(o: *mut Json, values: *mut Json) {
    if !on_editor_thread() || o.is_null() {
        return;
    }
    let change = FixtureChange::consume(unsafe { PlanEdit::from_raw(values) });
    if let Some((on, percent)) = change.state {
        unsafe { set_light_state(plan(), o, on, percent) }
    }
    change.apply_sources(unsafe { PlanEdit::from_raw(o) });
}

struct LampField<'a> {
    key: &'static CStr,
    label: &'static [u16],
    kind: i32,
    range: [f64; 3],
    options: Option<&'a CStr>,
}

fn lamp_fields<'a>(
    lib: PlanRef<'_>,
    plan: PlanRef<'a>,
    item: PlanRef<'_>,
    mode: i32,
) -> [LampField<'a>; 8] {
    let set = current_light_set(plan);
    let state = LightState::read(set, item);
    let sources = fixture_sources(lib, item);
    let total = source_total(sources.view());
    let capacity = f64::from(sources.view().count()) * 100000.;
    let temp = sources.view().at(0).number(c"kelvin", 2700.);
    let active = if set.is_null() {
        c"Default"
    } else {
        set.text(c"name")
    };
    let mode = if mode > 0 {
        c"On"
    } else if mode < 0 {
        c"Off"
    } else {
        c"Automatic"
    };
    [
        LampField {
            key: c"_fixtureOn",
            label: wide_str!("Fixture on"),
            kind: CHECK_BOX,
            range: [f64::from(u8::from(state.on)), 0., 0.],
            options: None,
        },
        LampField {
            key: c"_fixturePercent",
            label: wide_str!("Brightness (%)"),
            kind: REAL_VALUE,
            range: [round(state.brightness * 100.), 0., 1000.],
            options: None,
        },
        LampField {
            key: c"_fixtureLumens",
            label: wide_str!("Fixture lumens"),
            kind: REAL_VALUE,
            range: [total, 0., capacity],
            options: None,
        },
        LampField {
            key: c"_fixtureTemp",
            label: wide_str!("Set all temperatures (K)"),
            kind: REAL_VALUE,
            range: [temp, 1000., 12000.],
            options: None,
        },
        LampField {
            key: c"_editLights",
            label: wide_str!("Light sources"),
            kind: ACTION_FIELD,
            range: [0.; 3],
            options: Some(c"Edit Light Sources..."),
        },
        LampField {
            key: c"_fixtureOutput",
            label: wide_str!("Total output"),
            kind: READ_FIELD,
            range: [0.; 3],
            options: Some(c""),
        },
        LampField {
            key: c"_fixtureSet",
            label: wide_str!("Active light set"),
            kind: READ_FIELD,
            range: [0.; 3],
            options: Some(active),
        },
        LampField {
            key: c"_fixtureMode",
            label: wide_str!("Interior lights in 3D"),
            kind: READ_FIELD,
            range: [0.; 3],
            options: Some(mode),
        },
    ]
}

pub(crate) struct LightPage(json::Owned);
impl LightPage {
    pub(crate) fn add(
        fields: &mut InspectorFields,
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        item: PlanRef<'_>,
        mode: i32,
    ) -> Option<Self> {
        if !provides_light(lib, item) {
            return None;
        }
        let source = item.duplicate()?;
        for field in lamp_fields(lib, plan, item, mode) {
            let [initial, min, max] = field.range;
            let setting = fields
                .add(wide_str!("Light Data"), field.key, field.label, field.kind)
                .range(initial, min, max);
            if let Some(label) = field.options {
                setting.options(label);
            }
        }
        Some(Self(source))
    }

    /// # Safety
    /// Supply a live owner window or null, valid inspector fields and
    /// independent drafts. Only the modal inspector can access these trees.
    pub(crate) unsafe fn show(
        page: Option<Self>,
        owner: *mut c_void,
        title: &[u16],
        mut fields: InspectorFields,
        draft: &mut json::Owned,
        defaults: Option<&mut json::Owned>,
    ) -> bool {
        let mut ui = Inspector {
            owner,
            defaults: defaults.map_or(null_mut(), json::Owned::as_mut_ptr),
            ..Default::default()
        };
        let context;
        if let Some(page) = page {
            let Some(registered) = InspectorContext::register(Rc::new(page)) else {
                return false;
            };
            context = registered;
            ui.context = context.token();
            ui.on_edit = Some(update_light_page);
        }
        unsafe { fields.edit_using(title, draft, ui) }
    }
}

fn preview_source(mut item: PlanEdit<'_>, changes: PlanRef<'_>) {
    for key in [
        c"width",
        c"depth",
        c"height",
        c"rotation",
        c"mirrored",
        c"catalogId",
    ] {
        if let Some(value) = changes.field(key).duplicate() {
            item.replace(key, value)
        }
    }
    FixtureChange::read(changes).apply_sources(item);
}

fn enabled_output(list: PlanRef<'_>, power: f64) -> CString {
    let (mut enabled, mut count) = (0., 0);
    for source in list.children().filter(|source| source.option(c"on", true)) {
        enabled += source.num(c"lumens");
        count += 1;
    }
    CString::new(format!(
        "{:.0} lm ({} of {} sources enabled)",
        enabled * power * 0.01,
        count,
        list.count()
    ))
    .unwrap()
}

/// # Safety
/// The active editor catalog is readable between callbacks. The preview
/// is a private copy and no tree borrow crosses the source dialog.
unsafe fn light_output(
    ui: &InspectorUpdate,
    h: *mut c_void,
    mut preview: json::Owned,
) -> Option<CString> {
    let request = ui.edit(|changes| {
        preview_source(preview.edit(), changes.view());
        changes.view().flag(c"_editLights")
    })?;
    if request {
        let rows = SourceRows::new(
            unsafe { PlanRef::from_raw(scene_library().data) },
            preview.view(),
        )?;
        if let Some(rows) = unsafe { edit_sources(h, rows) } {
            // Reacquire changes after the dialog. If its parent closed in
            // the meantime, the accepted list is simply dropped.
            ui.edit(|mut changes| {
                changes.replace(c"_fixtureSources", rows);
                changes.unset(c"_fixtureLumens");
                changes.unset(c"_fixtureTemp");
                FixtureChange::read(changes.view()).apply_sources(preview.edit());
            })?;
            let new = fixture_sources(
                unsafe { PlanRef::from_raw(scene_library().data) },
                preview.view(),
            );
            let sources = new.view();
            inspector_number_default(
                h,
                c"_fixtureLumens",
                source_total(sources),
                Some(f64::from(sources.count()) * 100000.),
            );
            inspector_number_default(
                h,
                c"_fixtureTemp",
                sources.at(0).number(c"kelvin", 2700.),
                None,
            );
            ui.refresh(c"_fixtureLumens");
            ui.refresh(c"_fixtureTemp");
        }
    }
    if !ui.active() {
        return None;
    }
    let list = fixture_sources(
        unsafe { PlanRef::from_raw(scene_library().data) },
        preview.view(),
    );
    let on = inspector_initial(h, c"_fixtureOn").unwrap_or(1.) != 0.;
    let power = inspector_initial(h, c"_fixturePercent").unwrap_or(100.);
    ui.edit(|changes| {
        let edits = changes.view();
        enabled_output(
            list.view(),
            if edits.option(c"_fixtureOn", on) {
                edits.number(c"_fixturePercent", power)
            } else {
                0.
            },
        )
    })
}

/// # Safety
/// The editor catalog remains available while this callback runs.
unsafe extern "C" fn update_light_page(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(page) = InspectorContext::<LightPage>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(preview) = page.0.view().duplicate() else {
        return;
    };
    if let Some(text) = unsafe { light_output(&ui, h, preview) } {
        ui.readout(c"_fixtureOutput", &text);
    }
}

/// # Safety
/// A native caller retains its panel and original object for the entire
/// modal call. The Rust editors use registered LightPage values instead.
unsafe extern "C" fn native_light_page(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let panel = context.cast::<LightPanel>();
    if panel.is_null() {
        return;
    }
    let Some(preview) = unsafe { PlanRef::from_raw((*panel).item) }.duplicate() else {
        return;
    };
    if let Some(text) = unsafe { light_output(&ui, h, preview) } {
        // SAFETY: write the fixed native output before notifying controls.
        copy_label(unsafe { &mut (*panel).output }, &text);
        ui.refresh(c"_fixtureOutput");
    }
}

/// # Safety
/// The native inspector owns a writable descriptor array with room for
/// eight additional fields and a separate writable panel. It retains both
/// buffers, the source object and active set name through inspection.
#[no_mangle]
pub unsafe extern "C" fn append_light_fields(
    ui: *mut Inspector,
    fields: *mut Setting,
    panel: *mut LightPanel,
    o: *mut Json,
) {
    if !on_editor_thread() || fields.is_null() || panel.is_null() {
        return;
    }
    let Some(ui) = (unsafe { ui.as_mut() }) else {
        return;
    };
    let Ok(start) = usize::try_from(ui.count) else {
        return;
    };
    let Some(total) = ui.count.checked_add(8) else {
        return;
    };
    let specs = unsafe {
        lamp_fields(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
            app().lights_mode.get(),
        )
    };
    // SAFETY: the caller reserves the complete tail. The descriptors and
    // panel are written as full records without reading uninitialized slots.
    let dest = unsafe { fields.add(start).cast::<[Setting; 8]>() };
    unsafe {
        panel.write(LightPanel {
            item: o,
            fields: dest.cast(),
            ..Default::default()
        })
    }
    let descriptors = specs.map(|field| {
        let [initial, min, max] = field.range;
        Setting {
            page: wide_ptr!("Light Data"),
            path: field.key.as_ptr().cast_mut(),
            label: field.label.as_ptr().cast_mut(),
            type_: field.kind,
            initial,
            min,
            max,
            options: if field.key == c"_fixtureOutput" {
                unsafe { &raw mut (*panel).output }.cast()
            } else {
                field
                    .options
                    .map_or(null_mut(), |text| text.as_ptr().cast_mut())
            },
            ..Default::default()
        }
    });
    unsafe {
        dest.write(descriptors);
    }
    ui.count = total;
    ui.context = panel.cast();
    ui.on_edit = Some(native_light_page);
}

fn unique_set_name(sets: PlanRef<'_>, base: &CStr, capacity: usize) -> CString {
    let mut name = bounded_label(&[base], capacity.saturating_sub(1));
    let truncated = bounded_label(&[base], capacity.saturating_sub(16));
    for suffix in 2..=sets.count().saturating_add(1) {
        if !sets.children().any(|s| s.is(c"name", &name)) {
            break;
        }
        let n = CString::new(format!(" {suffix}")).unwrap_or_default();
        name = bounded_label(&[&truncated, &n], capacity.saturating_sub(1));
    }
    name
}

extern "C" fn selection_set_fields(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some(existing) = ui.edit(|changes| {
        let set = changes.view().field(c"set");
        !set.is_null() && set.as_text() != c"new"
    }) else {
        return;
    };
    ui.enable(c"name", !existing);
    ui.enable(c"off", existing)
}

fn set_selection_fields(sets: PlanRef<'_>) -> InspectorFields {
    let mut choices = json::Owned::empty_array();
    let mut rows = choices.edit();
    let mut new = rows.append_object();
    new.set_text(c"label", c"New light set");
    new.set_text(c"id", c"new");
    for set in sets.children() {
        let mut row = rows.append_object();
        row.set_text(c"label", set.text(c"name"));
        row.set_text(c"id", set.id());
    }
    let mut fields = InspectorFields::default();
    let page = wide_str!("Selection");
    fields
        .add(page, c"set", wide_str!("Light set"), CHOICE)
        .items(choices);
    fields.add(page, c"name", wide_str!("New set name"), LABEL);
    fields.add(
        page,
        c"off",
        wide_str!("Turn off in existing set"),
        CHECK_BOX,
    );
    fields
}

fn unlocked_light(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    if !provides_light(lib, item) {
        return false;
    }
    let locks = plan.field(c"layerLocks");
    if locks.count() == 0 {
        return true;
    }
    let layer = catalog_definition(lib, item).text(c"layer");
    let fallback = if layer.is_empty() { c"objects" } else { layer };
    let layer = assigned_layer(plan, c"objects", item, Some(fallback)).unwrap_or(fallback);
    !locks.flag(layer)
}

#[derive(PartialEq, Eq)]
struct LightTarget {
    index: i32,
    id: CString,
    stamp: u64,
}

impl LightTarget {
    fn capture(index: i32, item: PlanRef<'_>) -> Self {
        Self {
            index,
            id: item.id().to_owned(),
            stamp: item.stamp(0),
        }
    }
    fn matches(&self, objects: PlanRef<'_>) -> bool {
        let row = objects.at(self.index);
        !row.is_null() && row.id() == self.id.as_c_str() && row.stamp(0) == self.stamp
    }
}

#[derive(PartialEq, Eq)]
struct LightSelection {
    drawing: DrawingMark,
    sets: u64,
    targets: Vec<LightTarget>,
}

fn set_stamp(plan: PlanRef<'_>) -> u64 {
    let h = plan.field(c"lightSets").stamp(0);
    plan.settings()
        .field(c"electrical")
        .field(c"lightSet")
        .stamp(h)
}

impl LightSelection {
    fn read(lib: PlanRef<'_>, plan: PlanRef<'_>, floor: bool) -> Option<Self> {
        let drawing = DrawingMark::capture()?;
        if !drawing.matches(plan) {
            return None;
        }
        let level = plan.field(c"levels").at(app().level.get()).id();
        let objects = plan.field(c"objects");
        let targets = (0..objects.count())
            .filter_map(|index| {
                let item = objects.at(index);
                let include = if floor {
                    item.is(c"levelId", level)
                } else {
                    selected(item.as_ptr().cast_mut())
                };
                (include && unlocked_light(lib, plan, item))
                    .then(|| LightTarget::capture(index, item))
            })
            .collect();
        Some(Self {
            drawing,
            sets: set_stamp(plan),
            targets,
        })
    }

    fn current(&self, lib: PlanRef<'_>, plan: PlanRef<'_>) -> bool {
        self.drawing.current() && Self::read(lib, plan, false).as_ref() == Some(self)
    }

    fn write_set(&self, mut plan: PlanEdit<'_>, draft: PlanRef<'_>, fallback: &CStr) -> Option<()> {
        let sets = plan.view().field(c"lightSets");
        let existing = (0..sets.count()).find(|&i| sets.at(i).is(c"id", draft.text(c"set")));
        let on = existing.is_none() || !draft.flag(c"off");
        let i = if let Some(i) = existing {
            i
        } else {
            let name = trimmed_name(draft.text(c"name"));
            NewSet::blank(if name.is_empty() { fallback } else { &name }).insert(plan.reborrow())?
        };
        // Preserve the selection order of newly created keys. The editor
        // gives us identities only, resolved against this drawing.
        let objects = plan.view().field(c"objects");
        let by_identity = self
            .targets
            .iter()
            .map(|t| (objects.at(t.index).as_ptr().cast_mut(), &t.id))
            .collect::<std::collections::HashMap<_, _>>();
        let mut sets = plan.field(c"lightSets");
        let mut set = sets.at(i);
        let mut states = set.ensure_object(c"on");
        for row in 0..selection_count() {
            if let Some(key) = by_identity.get(&selected_at(row)) {
                states.set_flag(key, on)
            }
        }
        select_set(plan, Some(i));
        Some(())
    }

    fn apply(&self, mut plan: PlanEdit<'_>, on: bool, percent: Option<f64>) -> bool {
        let mut modified = false;
        for target in &self.targets {
            let item = plan.view().field(c"objects").at(target.index);
            let current = LightState::read(current_light_set(plan.view()), item);
            if percent.is_some() || current.on != on {
                update_light(plan.reborrow(), target.index, Some(on), percent);
                modified = true;
            }
        }
        modified
    }
}

/// # Safety
/// Called on the editor thread with live preferences and a loaded plan.
unsafe fn set_from_selection(selected: LightSelection) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let sets = drawing.field(c"lightSets");
    let base =
        CString::new(format!("Light Set {}", sets.count().saturating_add(1))).unwrap_or_default();
    let name = unique_set_name(sets, &base, 256);
    let mut draft = json::Owned::empty_object();
    draft.edit().set_text(c"name", &name);
    draft.edit().set_text(c"set", c"new");
    let mut fields = set_selection_fields(sets);
    let options = Inspector {
        on_edit: Some(selection_set_fields),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Light Set from Selection"), &mut draft, options) } {
        return;
    }
    // SAFETY: reacquire both trees after the modal call. The old selection
    // owns only keys and indices, never the previous drawing's storage.
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let current = unsafe { PlanEdit::from_raw(plan()) };
    if !selected.current(lib, current.view()) {
        return;
    }
    if selected.write_set(current, draft.view(), &name).is_some() {
        unsafe { changed(true) }
    } else {
        unsafe {
            notice(wide_ptr!(
                "Remove an unused light set to make room for a new one."
            ))
        }
    }
}

fn brightness_value(text: &[u16]) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    text.iter().try_fold(0u32, |n, &ch| {
        let digit = u32::from(ch).checked_sub(u32::from(b'0'))?;
        let next = n * 10 + digit;
        (digit < 10 && next <= 1000).then_some(next)
    })
}

struct Brightness {
    initial: LightState,
    fixtures: usize,
    result: Cell<Option<LightState>>,
}

impl Brightness {
    fn read(window: DialogWindow<'_>) -> Option<u32> {
        let mut buf = [0u16; 16];
        brightness_value(window.read_child(11, &mut buf)?)
    }
    fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        let h = window.handle;
        let cmd = (wp & 65535) as i32;
        match msg {
            272 => {
                let plural = if self.fixtures == 1 { "" } else { "s" };
                let label: Vec<u16> = format!("&On ({} fixture{plural})\0", self.fixtures)
                    .encode_utf16()
                    .collect();
                window.child_text(12, &label);
                window.check(12, self.initial.on);
                // SAFETY: the range, tick interval and page size messages
                // for trackbar 10 use only integer parameters.
                for (code, w, l) in [(6, 1, 40 << 16), (20, 5, 0), (21, 0, 5)] {
                    if window.is_live() {
                        unsafe {
                            SendDlgItemMessageW(h, 10, 1024 + code, w, l);
                        }
                    }
                }
                window.edit_limit(11, 4);
                window.set_integer(11, round(self.initial.brightness * 100.) as u32);
            }
            276 if lp != 0 && lp as *mut c_void == unsafe { GetDlgItem(h, 10) } => {
                // SAFETY: TBM_GETPOS returns an integer in trackbar units.
                let pos = unsafe { SendDlgItemMessageW(h, 10, 1024, 0, 0) }.clamp(0, 40);
                window.set_integer(11, pos as u32 * 5)
            }
            273 if cmd == 11 && (wp >> 16) & 65535 == 768 => {
                let value = Self::read(window);
                if let Some(pct) = value.filter(|_| window.is_live()) {
                    let tick = ((pct + 2) / 5).min(40);
                    // SAFETY: TBM_SETPOS takes a redraw flag and a tick.
                    unsafe {
                        SendDlgItemMessageW(h, 10, 1024 + 5, 1, i64::from(tick));
                    }
                }
                window.enable_child(1, value.is_some())
            }
            273 if cmd == 1 => {
                if let Some(percent) = Self::read(window) {
                    let on = window.checked(12);
                    if window.is_live() {
                        self.result.set(Some(LightState {
                            on,
                            brightness: f64::from(percent) * 0.01,
                        }));
                        window.end(true);
                    }
                }
            }
            273 if cmd == 2 => window.end(false),
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Owner is a live window on the current editor thread.
unsafe fn brightness_dialog(
    owner: *mut c_void,
    initial: LightState,
    fixtures: usize,
) -> Option<LightState> {
    let edit = Rc::new(Brightness {
        initial,
        fixtures,
        result: Cell::new(None),
    });
    let callback = edit.clone();
    // SAFETY: this registered dialog owns its values through nested messages.
    let result = unsafe {
        run_dialog(owner, 237, move |window, msg, wp, lp| {
            callback.message(window, msg, wp, lp)
        })
    };
    if result == 1 {
        edit.result.get()
    } else {
        None
    }
}

/// # Safety
/// Owner is the active light table. The result is a private draft. The
/// caller revalidates the preferences before installing it.
unsafe fn lighting_options(
    owner: *mut c_void,
    mut draft: json::Owned,
    mode: i32,
) -> Option<(i32, json::Owned)> {
    draft.edit().set_text(
        c"mode",
        match mode {
            0 => c"auto",
            1.. => c"on",
            _ => c"off",
        },
    );
    let page = wide_str!("3D lighting");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"mode", wide_str!("Interior lights"), CHOICE)
        .options(c"auto=Automatic|on=On|off=Off");
    fields
        .add(
            page,
            c"autoOn",
            wide_str!("Turn on in walk view and at night"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            page,
            c"brightness",
            wide_str!("Brightness multiplier"),
            REAL_VALUE,
        )
        .range(1., 0., 10.);
    fields
        .add(
            page,
            c"maxLights",
            wide_str!("Automatic light limit"),
            INTEGER,
        )
        .range(12., 0., 64.);
    let options = Inspector {
        owner,
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Interior Lighting"), &mut draft, options) } {
        return None;
    }
    let mode = match draft.view().text(c"mode").to_bytes() {
        b"auto" => 0,
        b"on" => 1,
        _ => -1,
    };
    draft.edit().unset(c"mode");
    Some((mode, draft))
}

struct LightRow {
    target: LightTarget,
    before: Option<json::Owned>,
    name: CString,
    room: CString,
    floor: CString,
    level: i32,
}

fn light_rows(lib: PlanRef<'_>, plan: PlanRef<'_>) -> Vec<LightRow> {
    let items = plan.field(c"objects");
    let mut rows: Vec<_> = (0..items.count())
        .filter_map(|index| {
            let item = items.at(index);
            if !provides_light(lib, item) {
                return None;
            }
            let name = [
                item.text(c"label"),
                catalog_definition(lib, item).text(c"name"),
            ]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or(c"Light");
            Some(LightRow {
                target: LightTarget::capture(index, item),
                before: item.field(c"props").duplicate(),
                name: name.to_owned(),
                room: c"Outside".to_owned(),
                floor: CString::default(),
                level: -1,
            })
        })
        .collect();
    let profiles = RoomProfiles::new(lib, lib, plan);
    let tags = plan.field(c"roomTags");
    for (i, level) in plan.field(c"levels").children().enumerate() {
        let mut rooms = None;
        for row in &mut rows {
            let item = items.at(row.target.index);
            if row.level >= 0 || !item.is(c"levelId", level.id()) {
                continue;
            }
            let rooms = rooms.get_or_insert_with(|| DetectedFaces::new(plan, level.id()));
            if let Some(room) = rooms
                .room_at(item.xy())
                .and_then(|index| rooms.rooms().get(index))
            {
                row.room = profiles.room_name(tags.resolve_child(room.tag)).to_owned()
            }
            row.floor = level.text(c"name").to_owned();
            row.level = i as i32;
        }
    }
    crt_sort(&mut rows, |a, b| {
        a.level
            .cmp(&b.level)
            .then_with(|| compare_names(&a.room, &b.room))
            .then_with(|| compare_names(&a.name, &b.name))
            .then_with(|| a.target.id.cmp(&b.target.id))
    });
    rows
}

#[derive(Clone, Copy)]
struct LightCell {
    state: LightState,
    sources: i32,
    lumens: u32,
    shown: bool,
}

struct LightLine {
    data: LightCell,
    selected: bool,
    labels: [Vec<u16>; 9],
}

fn light_text(value: &CStr) -> Vec<u16> {
    let mut buf = [0; 512];
    write_wide(&mut buf, value);
    buf[..=wide_content(&buf).len()].to_vec()
}

fn light_label(label: &str) -> Vec<u16> {
    label.encode_utf16().chain([0]).collect()
}

impl LightLine {
    fn read(lib: PlanRef<'_>, set: PlanRef<'_>, row: &LightRow, item: PlanRef<'_>) -> Self {
        let sources = fixture_sources(lib, item);
        let list = sources.view();
        let state = LightState::read(set, item);
        let count = list.count();
        let first = list.at(0);
        let temp = first.num(c"kelvin");
        let color = first.text(c"color");
        let mut positions = 0;
        let mut spots = 0;
        let mut mixed = false;
        for src in list.children() {
            positions += i32::from(src.flag(c"showPosition"));
            spots += i32::from(src.is(c"type", c"spot"));
            mixed |= src.num(c"kelvin") != temp || src.text(c"color") != color;
        }
        let kind = if spots == 0 {
            "Point"
        } else if spots == count {
            "Spot"
        } else {
            "Point, spot"
        };
        let position = if positions == 0 {
            "Off"
        } else if positions == count {
            "On"
        } else {
            "Mixed"
        };
        let color = if mixed {
            light_label("Mixed")
        } else if temp >= 1000. {
            light_label(&format!("{temp:.0} K"))
        } else {
            light_text(color)
        };
        let lumens = source_total(list).round_ties_even() as u32;
        Self {
            data: LightCell {
                state,
                sources: count,
                lumens,
                shown: positions > 0 && positions == count,
            },
            selected: selected(item.as_ptr().cast_mut()),
            labels: [
                light_text(&row.name),
                light_label(&count.to_string()),
                light_text(&row.room),
                light_text(&row.floor),
                light_label(kind),
                light_label(&format!("{lumens} lm")),
                color,
                light_label(&format!("{:.0}%", state.brightness * 100.)),
                light_label(position),
            ],
        }
    }
}

struct LightView {
    lines: Vec<LightLine>,
    sets: Vec<Vec<u16>>,
    active: Option<i32>,
    limit: u32,
}

impl LightView {
    fn status(&self) -> Vec<u16> {
        let lit = self.lines.iter().filter(|line| line.data.state.on).count();
        let sources = self
            .lines
            .iter()
            .map(|line| i64::from(line.data.sources))
            .sum::<i64>();
        light_label(&format!(
            "{} fixtures, {sources} sources, {lit} on",
            self.lines.len()
        ))
    }
}

fn restore_field(mut owner: PlanEdit<'_>, key: &CStr, before: Option<json::Owned>) {
    if let Some(value) = before {
        owner.replace(key, value)
    } else {
        owner.unset(key)
    }
}

fn show_positions(library: PlanRef<'_>, mut item: PlanEdit<'_>, show: bool) {
    let mut sources = fixture_sources(library, item.view());
    for i in 0..sources.view().count() {
        sources.edit().at(i).set_flag(c"showPosition", show)
    }
    let mut props = item.ensure_object(c"props");
    props.replace(c"lightSources", sources);
    props.unset(c"lumens");
    props.unset(c"kelvin");
}

fn switch_light(mut plan: PlanEdit<'_>, index: i32, on: bool, all: bool) {
    if !all {
        update_light(plan, index, Some(on), None);
        return;
    }
    let id = plan.view().field(c"objects").at(index).id().to_owned();
    plan.field(c"objects")
        .at(index)
        .ensure_object(c"props")
        .set_flag(c"on", on);
    let mut sets = plan.field(c"lightSets");
    for i in 0..sets.view().count() {
        sets.at(i).ensure_object(c"on").set_flag(&id, on)
    }
}

enum LightOperation {
    Set(SetChange),
    Reset,
    Switch(Vec<usize>, bool, bool),
    Power(Vec<usize>, LightState, bool),
    Positions(Vec<usize>, bool),
    Fixture(usize, FixtureChange, bool),
    Level(usize, f64),
    Color(usize, f64),
    Output(usize, f64),
    Options(i32, json::Owned),
    Limit(u32),
}

// Native controls can change an active set's on and brightness maps
// between commands. Keep its identity, selection and other fields separate
// from those live values. Never follow a saved address after a callback.
#[derive(PartialEq, Eq)]
struct SetLayout {
    active: u64,
    rows: Vec<(*const Json, u64)>,
}
impl SetLayout {
    fn read(plan: PlanRef<'_>) -> Self {
        let active = plan
            .settings()
            .field(c"electrical")
            .field(c"lightSet")
            .stamp(0);
        let rows = plan
            .field(c"lightSets")
            .children()
            .map(|set| {
                let meta = set
                    .children()
                    .filter(|field| {
                        !matches!(field.key().map(CStr::to_bytes), Some(b"on" | b"brightness"))
                    })
                    .fold(0, |stamp, field| field.stamp(stamp));
                (set.as_ptr(), meta)
            })
            .collect();
        Self { active, rows }
    }
}

// Back up only what Adjust Lights can change. Rendering continues to
// use the live plan. Each successful edit updates the expected stamps.
struct LightEdit {
    drawing: DrawingMark,
    rows: Vec<LightRow>,
    sets: Option<json::Owned>,
    active: Option<json::Owned>,
    had_electrical: bool,
    expected_sets: u64,
    set_layout: SetLayout,
    preferences: Option<json::Owned>,
    prefs_root: *const Json,
    expected_prefs: u64,
    mode: i32,
    expected_mode: i32,
    dirty: bool,
    prefs_changed: bool,
}

impl LightEdit {
    fn read(
        drawing: DrawingMark,
        lib: PlanRef<'_>,
        plan: PlanRef<'_>,
        prefs: PlanRef<'_>,
        mode: i32,
    ) -> Self {
        let electrical = plan.settings().field(c"electrical");
        let lighting = prefs.field(c"lighting");
        Self {
            drawing,
            rows: light_rows(lib, plan),
            sets: plan.field(c"lightSets").duplicate(),
            active: electrical.field(c"lightSet").duplicate(),
            had_electrical: !electrical.is_null(),
            expected_sets: set_stamp(plan),
            set_layout: SetLayout::read(plan),
            preferences: lighting.duplicate(),
            prefs_root: prefs.as_ptr(),
            expected_prefs: lighting.stamp(0),
            mode,
            expected_mode: mode,
            dirty: false,
            prefs_changed: false,
        }
    }
    fn accept_live_values(&mut self, plan: PlanRef<'_>) {
        if !self.drawing.matches(plan) {
            return;
        }
        let stamp = set_stamp(plan);
        if self.expected_sets != stamp && self.set_layout == SetLayout::read(plan) {
            self.expected_sets = stamp;
        }
    }
    fn valid_plan(&self, plan: PlanRef<'_>) -> bool {
        let objects = plan.field(c"objects");
        self.drawing.matches(plan)
            && self.expected_sets == set_stamp(plan)
            && self.set_layout == SetLayout::read(plan)
            && self.rows.iter().all(|r| r.target.matches(objects))
    }
    fn valid_prefs(&self, prefs: PlanRef<'_>, mode: i32) -> bool {
        prefs.as_ptr() == self.prefs_root
            && mode == self.expected_mode
            && self.expected_prefs == prefs.field(c"lighting").stamp(0)
    }

    fn snapshot(&self, lib: PlanRef<'_>, plan: PlanRef<'_>, prefs: PlanRef<'_>) -> LightView {
        let set = current_light_set(plan);
        let objects = plan.field(c"objects");
        let lines = self
            .rows
            .iter()
            .map(|r| LightLine::read(lib, set, r, objects.at(r.target.index)))
            .collect();
        LightView {
            lines,
            sets: plan
                .field(c"lightSets")
                .children()
                .map(|s| light_text(s.text(c"name")))
                .collect(),
            active: active_index(plan),
            limit: clamp(prefs.field(c"lighting").number(c"maxLights", 12.), 0., 64.) as u32,
        }
    }

    fn apply(
        &mut self,
        lib: PlanRef<'_>,
        mut plan: PlanEdit<'_>,
        mut prefs: PlanEdit<'_>,
        mode: i32,
        op: LightOperation,
    ) -> Option<()> {
        if !self.valid_plan(plan.view()) || !self.valid_prefs(prefs.view(), mode) {
            return None;
        }
        let index = |row: usize| self.rows.get(row).map(|r| r.target.index);
        let indices = |rows: Vec<usize>| rows.into_iter().map(index).collect::<Option<Vec<_>>>();
        let preference = matches!(op, LightOperation::Options(..) | LightOperation::Limit(_));
        match op {
            LightOperation::Set(change) => {
                if !change.apply(plan.reborrow()) {
                    return None;
                }
            }
            LightOperation::Reset => {
                if let Some(set) = active_index(plan.view()) {
                    plan.field(c"lightSets")
                        .at(set)
                        .replace_object(c"brightness");
                } else {
                    let mut items = plan.field(c"objects");
                    for r in &self.rows {
                        items
                            .at(r.target.index)
                            .field(c"props")
                            .unset(c"brightness")
                    }
                }
            }
            LightOperation::Switch(rows, on, all) => {
                for i in indices(rows)? {
                    switch_light(plan.reborrow(), i, on, all)
                }
            }
            LightOperation::Power(rows, state, all) => {
                for i in indices(rows)? {
                    switch_light(plan.reborrow(), i, state.on, all);
                    update_light(plan.reborrow(), i, None, Some(state.brightness * 100.));
                }
            }
            LightOperation::Positions(rows, show) => {
                for i in indices(rows)? {
                    show_positions(lib, plan.field(c"objects").at(i), show)
                }
            }
            LightOperation::Fixture(row, change, all) => {
                let i = index(row)?;
                let state = |p: PlanRef<'_>| {
                    LightState::read(current_light_set(p), p.field(c"objects").at(i)).on
                };
                let before = state(plan.view());
                change.apply(plan.reborrow(), i);
                let after = state(plan.view());
                if after != before {
                    switch_light(plan.reborrow(), i, after, all)
                }
            }
            LightOperation::Output(row, lumens) => {
                adjust_fixture(plan.field(c"objects").at(index(row)?), lumens, -1.)
            }
            LightOperation::Color(row, temp) => {
                adjust_fixture(plan.field(c"objects").at(index(row)?), -1., temp)
            }
            LightOperation::Level(row, percent) => {
                update_light(plan.reborrow(), index(row)?, None, Some(percent))
            }
            LightOperation::Options(mode, settings) => {
                self.expected_mode = mode;
                prefs.replace(c"lighting", settings)
            }
            LightOperation::Limit(limit) => {
                let value = f64::from(limit);
                if limit > 64
                    || active_index(plan.view()).is_some()
                    || prefs.view().field(c"lighting").number(c"maxLights", 12.) == value
                {
                    return None;
                }
                prefs
                    .ensure_object(c"lighting")
                    .set_number(c"maxLights", value)
            }
        }
        if preference {
            self.prefs_changed = true;
            self.expected_prefs = prefs.view().field(c"lighting").stamp(0)
        } else {
            self.dirty = true;
            self.expected_sets = set_stamp(plan.view());
            self.set_layout = SetLayout::read(plan.view());
            let objects = plan.view().field(c"objects");
            for r in &mut self.rows {
                r.target.stamp = objects.at(r.target.index).stamp(0);
            }
        }
        Some(())
    }

    fn restore_plan(&mut self, mut plan: PlanEdit<'_>) {
        if !self.dirty || !self.drawing.matches(plan.view()) {
            return;
        }
        // If an unrelated callback replaced a row without recording an undo
        // step, do not overwrite it with the old object's properties.
        for row in &mut self.rows {
            if row.target.matches(plan.view().field(c"objects")) {
                restore_field(
                    plan.field(c"objects").at(row.target.index),
                    c"props",
                    row.before.take(),
                );
            }
        }
        if self.expected_sets == set_stamp(plan.view())
            && self.set_layout == SetLayout::read(plan.view())
        {
            restore_field(plan.reborrow(), c"lightSets", self.sets.take());
            let mut settings = plan.field(c"settings");
            restore_field(
                settings.field(c"electrical"),
                c"lightSet",
                self.active.take(),
            );
            if !self.had_electrical && settings.view().field(c"electrical").count() == 0 {
                settings.unset(c"electrical")
            }
        }
    }
    fn restore_prefs(&mut self, prefs: PlanEdit<'_>, mode: i32) -> i32 {
        if self.prefs_changed && self.valid_prefs(prefs.view(), mode) {
            restore_field(prefs, c"lighting", self.preferences.take());
            self.mode
        } else {
            mode
        }
    }
}

const LIGHT_HINT:&[u16]=wide_str!("Click intensity, color, brightness or position to edit. Double-click a name to adjust its light.");

fn cell_number(text: &[u16], max: u32) -> Option<f64> {
    if text.is_empty() || text.len() >= 40 || text.contains(&0) {
        return None;
    }
    let mut value = [0u16; 40];
    value[..text.len()].copy_from_slice(text);
    let mut end = null_mut();
    // SAFETY: preserve the CRT's decimal and exponent rules. A fixed
    // local buffer includes a terminator and the end pointer is only
    // compared with addresses inside it, never dereferenced.
    let n = unsafe { wcstod(value.as_mut_ptr(), &mut end) };
    let used = value.iter().position(|u| std::ptr::eq(u, end))?;
    (used > 0
        && text.get(used..)?.iter().all(|&c| c == 32 || c == 9)
        && (0.0..=f64::from(max)).contains(&n))
    .then_some(n)
}

fn next_cell(row: i32, col: i32, key: i32, back: bool) -> Option<(i32, i32)> {
    let step = if back { -1 } else { 1 };
    let (row, col) = match key {
        9 => match col + step {
            4 => (row.checked_sub(1)?, 7),
            8 => (row.checked_add(1)?, 5),
            next => (row, next),
        },
        13 => (row.checked_add(step)?, col),
        _ => return None,
    };
    (row >= 0 && (5..=7).contains(&col)).then_some((row, col))
}

struct CellEditor {
    input: ReportInput,
    row: i32,
    target: usize,
    column: i32,
    initial: i32,
    maximum: u32,
}

impl CellEditor {
    fn open(
        list: ReportList<'_>,
        row: i32,
        column: i32,
        target: usize,
        line: &LightLine,
    ) -> Option<Self> {
        if !(5..=7).contains(&column) {
            return None;
        }
        list.focus_row(row);
        let input = list.input(row, column, column == 6)?;
        let data = line.data;
        let (initial, maximum) = if column == 6 {
            let value = &line.labels[6];
            let mut found = None;
            for option in STOCK_TEMPERATURES.to_bytes().split(|&b| b == b'|').skip(1) {
                let num = option.split(|&b| b == b'=').next()?;
                let kelvin = std::str::from_utf8(num).ok()?.parse::<i32>().ok()?;
                let label = light_label(&format!("{kelvin} K"));
                let i = input.choice(&label, i64::from(kelvin), false)?;
                if value == &label {
                    found = Some(i)
                }
            }
            let active = match found {
                Some(i) => i,
                None => input.choice(value, 0, true)?,
            };
            input.pick(active);
            (active, 0)
        } else {
            let (value, maximum) = if column == 5 {
                (
                    data.lumens,
                    u32::try_from(data.sources).ok()?.checked_mul(100000)?,
                )
            } else {
                (
                    (data.state.brightness * 100.).round_ties_even() as u32,
                    1000,
                )
            };
            input.number(value);
            (value as i32, maximum)
        };
        if !input.live() {
            return None;
        }
        Some(Self {
            input,
            row,
            target,
            column,
            initial,
            maximum,
        })
    }
    fn change(&self) -> Result<Option<LightOperation>, ()> {
        if self.column == 6 {
            let Some((index, temp)) = self.input.selection() else {
                return Ok(None);
            };
            return Ok((index != self.initial && (1000..=12000).contains(&temp))
                .then_some(LightOperation::Color(self.target, temp as f64)));
        }
        let text = self.input.text().ok_or(())?;
        let n = cell_number(&text, self.maximum).ok_or(())?;
        Ok(if round(n) == f64::from(self.initial) {
            None
        } else if self.column == 5 {
            Some(LightOperation::Output(self.target, round(n)))
        } else {
            Some(LightOperation::Level(self.target, n))
        })
    }
}

impl LightView {
    fn index(&self, list: ReportList<'_>, row: i32) -> Option<usize> {
        let index = control_index(list.tag(row)?, 1, self.lines.len())?;
        // Rows are sorted once before insertion. Reject foreign or moved
        // tags, including notifications from a row that no longer exists.
        (index == usize::try_from(row).ok()?).then_some(index)
    }

    fn selected(&self, list: ReportList<'_>) -> Vec<usize> {
        list.selections()
            .take(self.lines.len())
            .filter_map(|i| self.index(list, i))
            .collect()
    }

    fn buttons(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let selected = self.selected(list);
        let shown = !selected.is_empty() && selected.iter().all(|&i| self.lines[i].data.shown);
        window.enable_child(23, selected.len() == 1);
        window.enable_child(24, !selected.is_empty());
        window.enable_child(25, !selected.is_empty());
        window.child_text(
            25,
            if shown {
                wide_str!("Hide position")
            } else {
                wide_str!("Show position")
            },
        );
    }

    fn fill(&self, window: DialogWindow<'_>, list: ReportList<'_>, initial: bool) -> Option<()> {
        let labels = std::iter::once(wide_str!("Automatic (default set)") as &[u16])
            .chain(self.sets.iter().map(Vec::as_slice));
        window.combo(10, labels, self.active.map_or(0, |i| i + 1))?;
        for id in 11..=14 {
            window.enable_child(
                id,
                if id < 13 {
                    self.sets.len() < 128
                } else {
                    self.active.is_some()
                },
            );
        }
        window.enable_child(16, self.active.is_none());
        window.set_integer(16, self.limit);
        for id in [18, 21, 22] {
            window.enable_child(id, !self.lines.is_empty())
        }
        window.child_text(
            26,
            if self.lines.is_empty() {
                wide_str!("Place lights with the Electrical tools to adjust them here.")
            } else {
                LIGHT_HINT
            },
        );
        {
            let _drawing = list.pause_drawing();
            for (i, line) in self.lines.iter().enumerate() {
                let row = i32::try_from(i).ok()?;
                let values = line.labels.each_ref().map(Vec::as_slice);
                if initial {
                    if list.insert(values, control_tag(1, i)?)? != row {
                        return None;
                    }
                    if line.selected {
                        list.mark(row)
                    }
                } else {
                    self.index(list, row)?;
                    for col in [1, 4, 5, 6, 7, 8] {
                        list.set_cell(row, col, values[col as usize])
                    }
                }
                list.check_row(row, line.data.state.on);
            }
        }
        window.child_text(19, &self.status());
        self.buttons(window, list);
        Some(())
    }
}

enum SetChange {
    Select(Option<i32>),
    Add(NewSet),
    Rename(i32, CString),
    Delete(i32),
}

impl SetChange {
    fn read(lib: PlanRef<'_>, plan: PlanRef<'_>, cmd: i32, selection: Option<i32>) -> Option<Self> {
        let sets = plan.field(c"lightSets");
        let current = active_index(plan);
        match cmd {
            10 => {
                let index = selection.filter(|i| (0..=sets.count()).contains(i))?;
                let next = (index != 0).then_some(index - 1);
                (next != current).then_some(Self::Select(next))
            }
            11 | 12 if sets.count() < 128 => {
                let set = current_light_set(plan);
                let base = if cmd == 11 {
                    c"Light Set".to_owned()
                } else {
                    let name = if set.is_null() {
                        c"Default Set"
                    } else {
                        set.text(c"name")
                    };
                    bounded_label(&[name, c" copy"], 511)
                };
                let name = unique_set_name(sets, &base, 544);
                let fresh = if cmd == 11 {
                    NewSet::blank(&name)
                } else {
                    NewSet::copy(lib, plan, &name, set, false)
                };
                Some(Self::Add(fresh))
            }
            13 => Some(Self::Rename(
                current?,
                sets.at(current?).text(c"name").to_owned(),
            )),
            14 => Some(Self::Delete(current?)),
            _ => None,
        }
    }

    /// # Safety
    /// The owner is a live Adjust Lights dialog on this thread.
    unsafe fn prompt(self, owner: *mut c_void) -> Option<Self> {
        let Self::Rename(index, old) = self else {
            return Some(self);
        };
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"name", &old);
        let mut fields = InspectorFields::default();
        fields.add(
            wide_str!("Light set"),
            c"name",
            wide_str!("Set name"),
            LABEL,
        );
        let options = Inspector {
            owner,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Rename Light Set"), &mut draft, options) } {
            return None;
        }
        let new = trimmed_name(draft.view().text(c"name"));
        (!new.is_empty() && old != new).then_some(Self::Rename(index, new))
    }

    fn apply(self, mut plan: PlanEdit<'_>) -> bool {
        match self {
            Self::Select(index) => select_set(plan, index),
            Self::Add(set) => return set.insert(plan).is_some(),
            Self::Rename(index, name) => {
                plan.field(c"lightSets").at(index).set_text(c"name", &name)
            }
            Self::Delete(index) => {
                select_set(plan.reborrow(), None);
                plan.field(c"lightSets").remove(index)
            }
        }
        true
    }
}

struct LightTable {
    changes: RefCell<LightEdit>,
    view: RefCell<Option<Rc<LightView>>>,
    layout: Cell<DialogFrame>,
    editing: RefCell<Option<Rc<CellEditor>>>,
    dispatching: Cell<bool>,
}

impl LightTable {
    fn displayed(&self) -> Option<Rc<LightView>> {
        self.view.borrow().clone()
    }

    /// # Safety
    /// Called on the editor thread with the current drawing, library and
    /// preferences live. The snapshot owns all text before controls update.
    unsafe fn refresh(&self, window: DialogWindow<'_>, list: ReportList<'_>, initial: bool) {
        if !list.live() {
            return;
        }
        let view = {
            let state = self.changes.borrow();
            let (drawing, prefs, lib) = unsafe {
                (
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(app().prefs.get()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            if !state.valid_plan(drawing) || !state.valid_prefs(prefs, app().lights_mode.get()) {
                return;
            }
            Rc::new(state.snapshot(lib, drawing, prefs))
        };
        *self.view.borrow_mut() = Some(view.clone());
        if view.fill(window, list, initial).is_none() {
            window.end(false)
        }
    }

    /// # Safety
    /// Called from this dialog with exclusive access to the editor until
    /// redraw. Do not retain plan views through redraw or any window call.
    unsafe fn change(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        op: LightOperation,
    ) -> bool {
        if !list.live() {
            return false;
        }
        let refresh = !matches!(op, LightOperation::Limit(_));
        {
            let mut state = self.changes.borrow_mut();
            let (drawing, prefs, lib) = unsafe {
                (
                    PlanEdit::from_raw(plan()),
                    PlanEdit::from_raw(app().prefs.get()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            if state
                .apply(lib, drawing, prefs, app().lights_mode.get(), op)
                .is_none()
            {
                return false;
            }
            app().lights_mode.set(state.expected_mode);
        }
        app().rebuild.set(true);
        unsafe {
            redraw();
        }
        if refresh {
            unsafe { self.refresh(window, list, false) }
        }
        true
    }

    /// # Safety
    /// Called only during a registered report message on the editor thread.
    unsafe fn begin(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        row: i32,
        col: i32,
    ) -> bool {
        if !(5..=8).contains(&col) {
            return false;
        }
        let Some(view) = self.displayed() else {
            return false;
        };
        let Some(target) = view.index(list, row) else {
            return false;
        };
        let line = &view.lines[target];
        if col == 8 {
            return unsafe {
                self.change(
                    window,
                    list,
                    LightOperation::Positions(vec![target], !line.data.shown),
                )
            };
        }
        let Some(edit) = CellEditor::open(list, row, col, target, line) else {
            return false;
        };
        let edit = Rc::new(edit);
        *self.editing.borrow_mut() = Some(edit.clone());
        edit.input.show();
        true
    }

    /// # Safety
    /// Invoked by the active light table, with a live editor thread.
    unsafe fn finish(&self, window: DialogWindow<'_>, list: ReportList<'_>, key: i32) {
        let Some(edit) = self.editing.borrow_mut().take() else {
            return;
        };
        let next = next_cell(edit.row, edit.column, key, keydown(16));
        let result = if key == 27 || !edit.input.live() {
            Ok(None)
        } else {
            edit.change()
        };
        // Detach before destruction. Focus and close events may reenter.
        std::mem::drop(edit);
        let valid = result.is_ok();
        if let Ok(Some(change)) = result {
            unsafe {
                self.change(window, list, change);
            }
        }
        window.child_text(
            26,
            if valid {
                LIGHT_HINT
            } else {
                wide_str!("Invalid number. The original value was kept.")
            },
        );
        if key == 0 {
            return;
        }
        list.focus();
        if let Some((row, col)) = next.filter(|_| valid) {
            unsafe {
                self.begin(window, list, row, col);
            }
        }
    }

    /// # Safety
    /// The owner is live and an edit is being dispatched on the editor
    /// thread. Only owned drafts enter the nested dialogs.
    unsafe fn action(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        cmd: i32,
        clicked: Option<i32>,
    ) -> Option<LightOperation> {
        let view = self.displayed()?;
        if cmd == 15 {
            let mode = app().lights_mode.get();
            let draft = unsafe { PlanRef::from_raw(app().prefs.get()) }
                .field(c"lighting")
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object);
            let (mode, lighting) = unsafe { lighting_options(window.handle, draft, mode) }?;
            return Some(LightOperation::Options(mode, lighting));
        }
        if (10..=14).contains(&cmd) {
            let selected = if cmd == 10 {
                Some(window.combo_index(10)?)
            } else {
                None
            };
            let edit = unsafe {
                SetChange::read(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(plan()),
                    cmd,
                    selected,
                )
            }?;
            return unsafe { edit.prompt(window.handle) }.map(LightOperation::Set);
        }
        if cmd == 18 {
            return Some(LightOperation::Reset);
        }
        let all = window.checked(17);
        if cmd == 21 || cmd == 22 {
            return Some(LightOperation::Switch(
                (0..view.lines.len()).collect(),
                cmd == 21,
                all,
            ));
        }
        if !(23..=25).contains(&cmd) {
            return None;
        }
        let rows = if let Some(i) = clicked {
            vec![view.index(list, i)?]
        } else {
            view.selected(list)
        };
        let row = *rows.first()?;
        if !window.is_live() {
            return None;
        }
        match cmd {
            23 => {
                let mut fields = InspectorFields::default();
                let page = {
                    let state = self.changes.borrow();
                    let (drawing, lib) = unsafe {
                        (
                            PlanRef::from_raw(plan()),
                            PlanRef::from_raw(scene_library().data),
                        )
                    };
                    if !state.valid_plan(drawing) {
                        return None;
                    }
                    let item = drawing
                        .field(c"objects")
                        .at(state.rows.get(row)?.target.index);
                    LightPage::add(&mut fields, lib, drawing, item, app().lights_mode.get())?
                };
                let mut draft = json::Owned::empty_object();
                if !unsafe {
                    LightPage::show(
                        Some(page),
                        window.handle,
                        wide_str!("Light Data"),
                        fields,
                        &mut draft,
                        None,
                    )
                } {
                    return None;
                }
                Some(LightOperation::Fixture(
                    row,
                    FixtureChange::read(draft.view()),
                    all,
                ))
            }
            24 => {
                let initial = view.lines[row].data.state;
                let value = unsafe { brightness_dialog(window.handle, initial, rows.len()) }?;
                Some(LightOperation::Power(rows, value, all))
            }
            25 => {
                let show = rows.iter().any(|&i| !view.lines[i].data.shown);
                Some(LightOperation::Positions(rows, show))
            }
            _ => None,
        }
    }

    /// # Safety
    /// Original Windows arguments delivered to the Adjust Lights resource.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        let mut cmd = (wp & 65535) as i32;
        let code = ((wp >> 16) & 65535) as i32;
        if msg == 273 && cmd == 32 {
            let editor = self.editing.borrow().clone();
            if let Some(active) = editor {
                active.input.on_command(code, lp)
            }
            return 1;
        }
        if self.dispatching.get() {
            return i64::from(msg == 273);
        }
        let _busy = TemporaryCell::new(&self.dispatching, true);
        if matches!(msg, 273 | 78) && self.editing.borrow().is_none() {
            // Read live native values at the start of a fresh action. Any
            // change during a prompt must still invalidate its result.
            self.changes
                .borrow_mut()
                .accept_live_values(unsafe { PlanRef::from_raw(plan()) });
        }
        let Some(list) = (unsafe { ReportList::attach(window, 20) }) else {
            if msg == 272 {
                window.end(false)
            }
            return 0;
        };
        if msg == 272 {
            static ANCHORS: [DialogAnchor; 12] = [
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 19,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 20,
                    flags: GROW_X | GROW_Y,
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
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 9,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 26,
                    flags: MOVE_Y | GROW_X,
                },
            ];

            self.layout
                .set(unsafe { dialog_layout(window.handle, &ANCHORS) });
            if !list.checked_columns(
                [
                    wide_str!("On / Name"),
                    wide_str!("Count"),
                    wide_str!("Room"),
                    wide_str!("Floor"),
                    wide_str!("Type"),
                    wide_str!("Intensity"),
                    wide_str!("Color"),
                    wide_str!("Brightness"),
                    wide_str!("Position"),
                ],
                [130, 40, 84, 65, 57, 54, 49, 58, 49],
                &[1, 5, 7],
            ) {
                window.end(false);
                return 1;
            }
            window.edit_limit(16, 2);
            unsafe { self.refresh(window, list, true) }
            return 1;
        }
        if msg == REPORT_FINISH || msg == 32768 + 54 {
            // Keep the native synchronous handle request for callers of
            // the original interface. Posted messages use only tickets.
            let matches = self.editing.borrow().as_ref().is_some_and(|e| {
                if msg == REPORT_FINISH {
                    e.input.ticket() == lp
                } else {
                    wp == 0 && e.input.is_control(lp)
                }
            });
            if matches {
                unsafe { self.finish(window, list, wp as i32) }
            }
            return 1;
        }
        if msg == 273 && cmd == 9 {
            unsafe {
                native_prompt(window.handle,wide_ptr!("Each fixture has its own intensity and color. The selected light set controls whether each fixture is on and how bright it appears. In Automatic mode, the closest lights that are on in the default set are used up to the maximum. Choose a named set for specific lights."),wide_ptr!("Help for Adjust Lights"),64);
            }
            return 1;
        }
        if msg == 5 {
            unsafe { self.finish(window, list, 0) }
        }
        if !window.is_live() {
            return 0;
        }
        if unsafe { resize_dialog(window.handle, self.layout.get(), msg, wp, lp) } {
            return 1;
        }
        let mut clicked = None;
        if msg == 78 {
            let Some(view) = self.displayed() else {
                return 0;
            };
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Click {
                    row,
                    column,
                    twice: false,
                }) => {
                    unsafe {
                        self.finish(window, list, 0);
                    }
                    return i64::from(unsafe { self.begin(window, list, row, column) });
                }
                Some(ReportEvent::Click {
                    row,
                    column,
                    twice: true,
                }) => {
                    if column >= 5 {
                        return 1;
                    }
                    clicked = Some(row);
                    cmd = 23;
                }
                Some(ReportEvent::EndEdit | ReportEvent::Column(_)) => {
                    unsafe {
                        self.finish(window, list, 0);
                    }
                    return 0;
                }
                Some(ReportEvent::Key(113)) => {
                    unsafe {
                        self.finish(window, list, 0);
                    }
                    return i64::from(
                        list.focused()
                            .is_some_and(|i| unsafe { self.begin(window, list, i, 5) }),
                    );
                }
                Some(ReportEvent::Changed) => {
                    // SAFETY: the sender and LVN_ITEMCHANGED code were checked.
                    let Some((row, selection, on)) = (unsafe { list.state_change(lp) }) else {
                        return 0;
                    };
                    let Some(target) = view.index(list, row) else {
                        return 0;
                    };
                    if let Some(on) = on {
                        let op = LightOperation::Switch(vec![target], on, window.checked(17));
                        return i64::from(unsafe { self.change(window, list, op) });
                    }
                    if selection {
                        view.buttons(window, list)
                    }
                    return 0;
                }
                _ => return 0,
            }
        } else if msg != 273 {
            return 0;
        }
        unsafe { self.finish(window, list, if cmd == 2 { 27 } else { 0 }) }
        if !window.is_live() {
            return 0;
        }
        if cmd == 1 || cmd == 2 {
            window.end(cmd == 1);
            return 1;
        }
        if cmd == 16 {
            if code != 768 && code != 512 {
                return 0;
            }
            let value = window.integer(16);
            let value = match value {
                Some(n) if n <= 64 => n,
                Some(_) if code == 512 => {
                    window.set_integer(16, 64);
                    64
                }
                None if code == 512 => {
                    let current = unsafe { light_limit(plan()) };
                    window.set_integer(16, current as u32);
                    return 1;
                }
                _ => return 1,
            };
            unsafe {
                self.change(window, list, LightOperation::Limit(value));
            }
            return 1;
        }
        if cmd == 10 && code != 1 {
            return 0;
        }
        let Some(op) = (unsafe { self.action(window, list, cmd, clicked) }) else {
            return 0;
        };
        i64::from(unsafe { self.change(window, list, op) })
    }
}

/// # Safety
/// The caller owns the editor thread and its active document.
unsafe fn adjust() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let changes = unsafe {
        LightEdit::read(
            mark,
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            app().lights_mode.get(),
        )
    };
    let table = Rc::new(LightTable {
        changes: RefCell::new(changes),
        view: RefCell::new(None),
        layout: Cell::default(),
        editing: RefCell::new(None),
        dispatching: Cell::new(false),
    });
    let callback = table.clone();
    // SAFETY: the registration pins the table through all nested callbacks.
    let accepted = unsafe {
        run_dialog(app().main.get(), 214, move |window, msg, wp, lp| {
            callback.message(window, msg, wp, lp)
        })
    } == 1;
    let Ok(table) = Rc::try_unwrap(table) else {
        return;
    };
    std::mem::drop(table.editing.into_inner());
    let mut state = table.changes.into_inner();
    if !state.dirty && !state.prefs_changed {
        return;
    }
    let accepted = {
        // SAFETY: after the dialog, reacquire both roots on the editor
        // thread. Neither a saved row nor a previous address is followed.
        let (drawing, prefs) = unsafe {
            (
                PlanEdit::from_raw(plan()),
                PlanEdit::from_raw(app().prefs.get()),
            )
        };
        let mode = app().lights_mode.get();
        let valid = state.valid_plan(drawing.view()) && state.valid_prefs(prefs.view(), mode);
        if !accepted || !valid {
            state.restore_plan(drawing);
            app().lights_mode.set(state.restore_prefs(prefs, mode));
        }
        accepted && valid
    };
    if accepted && state.prefs_changed {
        unsafe {
            preferences_save();
        }
    }
    if accepted && state.dirty && mark.current() {
        unsafe {
            changed(true);
        }
    }
    app().rebuild.set(true);
    unsafe {
        redraw();
        update_ui();
    }
}

#[no_mangle]
pub unsafe extern "C" fn lighting_command(cmd: i32) -> bool {
    if cmd == EL_MASTER {
        app()
            .lights_mode
            .set(if (interior_lights(plan(), app().view.get()) as i32) != 0 {
                (-1i32)
            } else {
                1
            });
        update_ui();
        app().rebuild.set(true);
        redraw();
        return true;
    }
    if cmd == EL_ADJUST {
        adjust();
        return true;
    }
    let each: bool = cmd == EL_ON || cmd == EL_OFF;
    if !each
        && cmd != EL_SELECTION_ON
        && cmd != EL_SELECTION_OFF
        && cmd != EL_BRIGHTNESS
        && cmd != EL_LIGHT_SET
    {
        return false;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(selection) = LightSelection::read(lib, drawing, each) else {
        return true;
    };
    let Some(first) = selection.targets.first() else {
        unsafe {
            notice(if each {
                wide_ptr!("No unlocked lights on this floor.")
            } else {
                wide_ptr!("Select one or more unlocked lights.")
            })
        };
        return true;
    };
    if cmd == EL_LIGHT_SET {
        unsafe { set_from_selection(selection) };
        return true;
    }
    let (on, percent) = if cmd == EL_BRIGHTNESS {
        let initial = LightState::read(
            current_light_set(drawing),
            drawing.field(c"objects").at(first.index),
        );
        let Some(state) =
            (unsafe { brightness_dialog(app().main.get(), initial, selection.targets.len()) })
        else {
            return true;
        };
        (state.on, Some(state.brightness * 100.))
    } else {
        (cmd == EL_ON || cmd == EL_SELECTION_ON, None)
    };
    // SAFETY: discard the old borrows and revalidate the entire selection
    // before changing even the first light after a nested dialog.
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let current = unsafe { PlanEdit::from_raw(plan()) };
    if cmd == EL_BRIGHTNESS && !selection.current(lib, current.view()) {
        return true;
    }
    let modified = selection.apply(current, on, percent);
    if on && cmd != EL_BRIGHTNESS && !unsafe { interior_lights(plan(), app().view.get()) } {
        app().lights_mode.set(1);
        app().rebuild.set(true);
        unsafe {
            redraw();
            update_ui();
        }
    }
    if modified && selection.drawing.current() {
        unsafe { changed(true) }
    }
    true
}

#[cfg(test)]
mod source_table_tests {
    use super::*;

    fn rows() -> SourceRows {
        let mut list = json::Owned::empty_array();
        list.edit().append_owned(new_source(1));
        SourceRows {
            catalog: list.view().duplicate().unwrap(),
            list,
            generation: 1,
            modified: false,
            reset: false,
        }
    }

    #[test]
    fn late_lamp_edits_cannot_replace_a_different_row() {
        let mut data = rows();
        let old = control_tag(data.generation, 0).unwrap();
        let mut draft = data.edit_copy(old).unwrap();
        draft.edit().set_number(c"lumens", 901.);
        assert_eq!(data.apply(14, Some(old), None), Some(1));
        assert_eq!(data.apply(13, Some(old), Some(draft)), None);
        assert_eq!(data.apply(15, Some(old), None), None);
        assert_eq!(data.list.view().at(0).num(c"lumens"), 800.);
        assert_eq!(data.list.view().at(1).text(c"name"), c"Light 1 copy");
        let current = control_tag(data.generation, 0).unwrap();
        assert_eq!(data.apply(18, Some(current), None), Some(0));
        assert!(!data.list.view().at(0).flag(c"on"));
        assert!(data.list.view().at(1).flag(c"on"));
    }

    #[test]
    fn source_changes_respect_both_limits_and_catalog_reset() {
        assert!(rows().finish().is_none());
        let mut data = rows();
        assert_eq!(data.apply(15, control_tag(1, 0), None), None);
        for expected in 1..64 {
            assert_eq!(data.apply(12, None, None), Some(expected));
        }
        let latest = control_tag(data.generation, 63);
        assert_eq!(data.apply(12, None, None), None);
        assert_eq!(data.apply(14, latest, None), None);
        assert_eq!(data.apply(15, latest, None), Some(62));
        assert_eq!(data.apply(16, None, None), Some(0));
        assert_eq!(data.len(), 1);
        assert!(data.reset);
        assert_eq!(data.finish().unwrap().view().count(), 0);
    }

    #[test]
    fn custom_colors_and_numeric_temperatures_preserve_the_active_choice() {
        let mut changes = json::Owned::empty_object();
        let mut state = SourceEdit::new(PlanRef::empty(), 800., 2700., false);
        state.initialize(changes.edit());
        changes.edit().set_text(c"_temperature", c"custom");
        state.update(changes.edit());
        assert!(state.custom);
        assert!(changes.view().text(c"color").to_bytes().starts_with(b"#"));
        changes.edit().set_text(c"_temperature", c"5000");
        state.update(changes.edit());
        assert_eq!(changes.view().num(c"kelvin"), 5000.);
        changes.edit().set_number(c"lumens", 777.);
        state.update(changes.edit());
        assert_eq!(changes.view().text(c"_bulb"), c"other");
        state.finish(changes.edit());
        assert!(changes.view().field(c"color").is_null());
        assert!(changes.view().field(c"_temperature").is_null());
    }
}

#[test]
fn copied_set_owns_its_name_and_brightness_and_respects_the_limit() {
    let lib = json::Owned::from_bytes(br#"{"items":{"lamp":{"lights":[{}]}}}"#).unwrap();
    let mut plan = json::Owned::from_bytes(
        br#"{"settings":{"electrical":{"lightSet":"a"}},
      "objects":[{"id":"L","catalogId":"lamp"},{"id":"x","catalogId":"table"}],
      "lightSets":[{"id":"a","name":"Desk","on":{"L":true,"x":true},"brightness":{"L":42}},
        {"id":"b","name":"Desk copy"}]}"#,
    )
    .unwrap();
    let duplicate = SetChange::read(lib.view(), plan.view(), 12, None).unwrap();
    assert!(duplicate.apply(plan.edit()));
    let set = current_light_set(plan.view());
    assert_eq!(set.text(c"name"), c"Desk copy 2");
    assert_eq!(set.field(c"on").count(), 1);
    assert_eq!(set.field(c"brightness").num(c"L"), 42.);
    update_light(plan.edit(), 0, Some(false), Some(51.));
    let sets = plan.view().field(c"lightSets");
    assert!(sets.at(0).field(c"on").flag(c"L"));
    assert!(!sets.at(2).field(c"on").flag(c"L"));
    assert_eq!(sets.at(0).field(c"brightness").num(c"L"), 42.);
    assert_eq!(sets.at(2).field(c"brightness").num(c"L"), 51.);
    for _ in 3..128 {
        assert!(NewSet::blank(c"name").insert(plan.edit()).is_some())
    }
    let before = plan.view().stamp(0);
    assert!(NewSet::blank(c"one too many").insert(plan.edit()).is_none());
    assert_eq!(plan.view().stamp(0), before);
}

#[test]
fn fixture_selection_checks_locks_and_rejects_replaced_or_changed_rows() {
    let lib = json::Owned::from_bytes(br#"{"items":{"lamp":{"lights":[{}],"layer":"lighting"}}}"#)
        .unwrap();
    let mut plan = json::Owned::from_bytes(
        br#"{"layerLocks":{"lighting":true},"objects":[
        {"catalogId":"lamp","id":"a"},{"catalogId":"lamp","id":"b"}]}"#,
    )
    .unwrap();
    let items = plan.view().field(c"objects");
    assert!(!unlocked_light(lib.view(), plan.view(), items.at(0)));
    let target = LightTarget::capture(0, items.at(0));
    assert!(target.matches(items));
    plan.edit().unset(c"layerLocks");
    assert!(unlocked_light(
        lib.view(),
        plan.view(),
        plan.view().field(c"objects").at(0)
    ));
    plan.edit().field(c"objects").at(0).set_number(c"width", 2.);
    assert!(!target.matches(plan.view().field(c"objects")));
    plan.edit().field(c"objects").remove(0);
    assert!(!target.matches(plan.view().field(c"objects")));
}

#[test]
fn brightness_requires_a_whole_percentage_in_range() {
    let parse = |s: &str| brightness_value(&s.encode_utf16().collect::<Vec<_>>());
    for bad in ["", "-1", " 4", "1.0", "1001", "9x", "999999999999999999"] {
        assert_eq!(parse(bad), None);
    }
    assert_eq!(parse("0000"), Some(0));
    assert_eq!(parse("067"), Some(67));
    assert_eq!(parse("1000"), Some(1000));
}

#[test]
fn grid_keeps_inline_values_in_range_and_moves_through_columns() {
    let parse = |s: &str| cell_number(&s.encode_utf16().collect::<Vec<_>>(), 1000);
    assert_eq!(parse(" 7e1\t"), Some(70.));
    assert_eq!(parse("1000"), Some(1000.));
    for s in [
        "", " ", "-1", "1001", "7x", "1\0bad", "NaN", "Inf", "1e9999",
    ] {
        assert!(parse(s).is_none());
    }
    assert_eq!(next_cell(4, 7, 9, false), Some((5, 5)));
    assert_eq!(next_cell(4, 5, 9, true), Some((3, 7)));
    assert_eq!(next_cell(0, 5, 9, true), None);
    assert_eq!(next_cell(2, 6, 13, true), Some((1, 6)));
    assert_eq!(next_cell(i32::MAX, 7, 9, false), None);
    assert_eq!(next_cell(0, 5, 27, false), None);
}

#[test]
fn cancelled_light_preview_restores_only_rows_it_still_owns() {
    with_test_editor(|| {
        let lib =
            json::Owned::from_bytes(br#"{"items":{"lamp":{"lights":[{"lumens":500}]}}}"#).unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"settings":{},"objects":[
          {"id":"A","catalogId":"lamp","label":"Desk","props":{"on":true}},
          {"id":"B","catalogId":"lamp","label":"Hall"}]}"#,
        )
        .unwrap();
        let mut prefs = json::Owned::empty_object();
        let doc = Document {
            plan: plan.as_mut_ptr(),
            ..app().doc.get()
        };
        let editor = app();
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let mark = DrawingMark::capture().unwrap();
        let mut state = LightEdit::read(mark, lib.view(), plan.view(), prefs.view(), 0);
        let expected = plan.view().field(c"objects").at(0).stamp(0);
        let switch = LightOperation::Switch(vec![0, 1], false, false);
        assert!(state
            .apply(lib.view(), plan.edit(), prefs.edit(), 0, switch)
            .is_some());
        let current = plan.view().stamp(0);
        let bad = LightOperation::Switch(vec![0, 3], true, false);
        assert!(state
            .apply(lib.view(), plan.edit(), prefs.edit(), 0, bad)
            .is_none());
        assert_eq!(plan.view().stamp(0), current);
        let mut other = json::Owned::empty_object();
        other.edit().set_text(c"id", c"C");
        other.edit().set_text(c"label", c"Replacement");
        let stamp = other.view().stamp(0);
        plan.edit().field(c"objects").exchange(1, other).unwrap();
        assert!(!state.valid_plan(plan.view()));
        state.restore_plan(plan.edit());
        assert_eq!(plan.view().field(c"objects").at(0).stamp(0), expected);
        assert_eq!(plan.view().field(c"objects").at(1).stamp(0), stamp);
    })
}

#[test]
fn changed_document_or_preferences_invalidates_late_lighting_results() {
    with_test_editor(|| {
        let mut plan = json::Owned::from_bytes(br#"{"settings":{},"objects":[]}"#).unwrap();
        let mut prefs = json::Owned::empty_object();
        let doc = Document {
            plan: plan.as_mut_ptr(),
            ..app().doc.get()
        };
        let editor = app();
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let lib = PlanRef::empty();
        let mut state = LightEdit::read(
            DrawingMark::capture().unwrap(),
            lib,
            plan.view(),
            prefs.view(),
            0,
        );
        let blank = LightOperation::Set(SetChange::Add(NewSet::blank(c"new")));
        let before = plan.view().stamp(0);
        state
            .apply(lib, plan.edit(), prefs.edit(), 0, blank)
            .unwrap();
        let edited = plan.view().stamp(0);
        assert_ne!(edited, before);
        app().doc.set(Document {
            instance: doc.instance + 1,
            ..doc
        });
        state.restore_plan(plan.edit());
        assert_eq!(plan.view().stamp(0), edited);
        assert!(state
            .apply(lib, plan.edit(), prefs.edit(), 0, LightOperation::Reset)
            .is_none());
        app().doc.set(doc);
        state.restore_plan(plan.edit());
        assert_eq!(plan.view().stamp(0), before);
        let mut edit = LightEdit::read(
            DrawingMark::capture().unwrap(),
            lib,
            plan.view(),
            prefs.view(),
            0,
        );
        edit.apply(lib, plan.edit(), prefs.edit(), 0, LightOperation::Limit(20))
            .unwrap();
        prefs.edit().field(c"lighting").set_number(c"maxLights", 7.);
        assert_eq!(edit.restore_prefs(prefs.edit(), 0), 0);
        assert_eq!(prefs.view().field(c"lighting").num(c"maxLights"), 7.);
    })
}

#[test]
fn light_sets_accept_native_value_edits_between_commands_only() {
    with_test_editor(|| {
        let mut drawing=json::Owned::from_bytes(br#"{"settings":{"electrical":{"lightSet":"one"}},
            "lightSets":[{"id":"one","name":"A","on":{},"brightness":{}},{"id":"two","name":"B"}]}"#).unwrap();
        let editor = app();
        let doc = Document {
            plan: drawing.as_mut_ptr(),
            ..editor.doc.get()
        };
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let mut state = LightEdit::read(
            DrawingMark::capture().unwrap(),
            PlanRef::empty(),
            drawing.view(),
            PlanRef::empty(),
            0,
        );
        drawing
            .edit()
            .field(c"lightSets")
            .at(0)
            .field(c"brightness")
            .set_number(c"a", 63.);
        assert!(!state.valid_plan(drawing.view()));
        state.accept_live_values(drawing.view());
        assert!(state.valid_plan(drawing.view()));
        select_set(drawing.edit(), Some(1));
        state.accept_live_values(drawing.view());
        assert!(!state.valid_plan(drawing.view()));
        select_set(drawing.edit(), Some(0));
        let mut copy = drawing
            .view()
            .field(c"lightSets")
            .at(0)
            .duplicate()
            .unwrap();
        copy.edit().field(c"on").set_flag(c"a", true);
        drawing
            .edit()
            .field(c"lightSets")
            .exchange(0, copy)
            .unwrap();
        state.accept_live_values(drawing.view());
        assert!(!state.valid_plan(drawing.view()));
    })
}
