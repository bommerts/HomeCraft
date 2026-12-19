use crate::gl::{self, fixed::*};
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

unsafe fn active_set(p: *mut Json) -> *mut Json {
    // SAFETY: the caller keeps the document live.
    current_light_set(unsafe { PlanRef::from_raw(p) })
        .as_ptr()
        .cast_mut()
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

unsafe fn light_prefs() -> *mut Json {
    return get(app().prefs.get(), c"lighting".as_ptr().cast_mut());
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
        let prefs = PlanRef::from_raw(light_prefs());
        Self {
            mode: app().lights_mode.get(),
            automatic: prefs.option(c"autoOn", true),
            limit: clamp(prefs.number(c"maxLights", 12.0), 0.0, 64.0) as i32,
            brightness: clamp(prefs.number(c"brightness", 1.0), 0.0, 10.0),
        }
    }

    unsafe fn current() -> Self {
        scene_lighting().unwrap_or_else(|| Self::capture())
    }
}

#[no_mangle]
pub unsafe extern "C" fn interior_lights(p: *mut Json, view: i32) -> bool {
    let lights = LightSettings::current();
    if lights.mode != 0 {
        return lights.mode > 0;
    }
    if !lights.automatic {
        return false;
    }
    if view == WALK_VIEW {
        return true;
    }
    if !option(
        get(p, c"rendering".as_ptr().cast_mut()),
        c"nightLights".as_ptr().cast_mut(),
        option(
            get(settings(p), c"sun".as_ptr().cast_mut()),
            c"nightLights".as_ptr().cast_mut(),
            true,
        ),
    ) {
        return false;
    }
    if rendering_copy() || p != plan() {
        return solar_angles(settings(p)).y <= 0.0f64;
    }
    let options: *mut Json = render_options(p, app().lens.get());
    let mut dir: V3 = V3::default();
    let mut tint: V3 = V3::default();
    let night: bool = render_sun(
        options,
        p,
        V3 {
            x: -sin(app().yaw.get()),
            y: 0.0f64,
            z: -cos(app().yaw.get()),
        },
        &raw mut dir,
        &raw mut tint,
    ) <= 0;
    drop(options);
    return night;
}

#[no_mangle]
pub unsafe extern "C" fn light_limit(p: *mut Json) -> i32 {
    let max0 = LightSettings::current().limit;
    return if !active_set(p).is_null() && max0 < 32 {
        32
    } else {
        max0
    };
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
    glPushAttrib(8192 | 1 | 4);
    glDisable(2896);
    glDisable(2929);
    glDisable(3553);
    glColor3ub(255, 140, 0);
    glLineWidth(1.5);
    glBegin(1);
    for &q in &data.marks {
        glVertex3d(q.x - 3., q.y, q.z);
        glVertex3d(q.x + 3., q.y, q.z);
        glVertex3d(q.x, q.y - 3., q.z);
        glVertex3d(q.x, q.y + 3., q.z);
        glVertex3d(q.x, q.y, q.z - 3.);
        glVertex3d(q.x, q.y, q.z + 3.);
    }
    glEnd();
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn light_gl(eye: V3) {
    let view = app().view.get();
    let enabled = interior_lights(plan(), view) && view != FRAME_VIEW;
    let rebuild = app().rebuild.get()
        || SCENE_LIGHTS.with_borrow(|cache| {
            let d = plus(cache.eye, times(eye, -1.));
            enabled && (!cache.enabled || (cache.data.lamps.count == 64 && dot3(d, d) > 24. * 24.))
        });
    if rebuild {
        let visible = visible(plan(), c"electrical".as_ptr().cast_mut(), true);
        let emission = if enabled || visible {
            collect_emission(
                plan(),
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
            data: std::rc::Rc::new(emission),
        });
    }
    let pool = SCENE_LIGHTS.with_borrow_mut(|cache| {
        cache.enabled = enabled;
        std::rc::Rc::clone(&cache.data)
    });
    let cap = light_limit(plan()).clamp(0, 7) as usize;
    let mut ranked = RankedLights::default();
    if enabled {
        for &lamp in pool.lamps.items() {
            ranked.insert(lamp, eye, cap);
        }
    }
    apply_lamps(ranked.choose(cap).items());
}

fn apply_lamps(lamps: &[Lamp]) {
    for k in 0..7 {
        let id = 16385 + k as u32;
        let Some(l) = lamps.get(k) else {
            glDisable(id);
            continue;
        };
        let pos = [l.point.x as f32, l.point.y as f32, l.point.z as f32, 1.];
        let dir = [l.dir.x as f32, l.dir.y as f32, l.dir.z as f32];
        let rgb = [l.rgb.x as f32, l.rgb.y as f32, l.rgb.z as f32, 1.];
        glEnable(id);
        gl::light(id, gl::Light::Position, &pos);
        gl::spot_direction(id, &dir);
        glLightf(
            id,
            4614,
            if l.spot {
                (acos(l.cosine) * 180. / std::f64::consts::PI) as f32
            } else {
                180.
            },
        );
        glLightf(id, 4613, (l.dropoff * 6.) as f32);
        gl::light(id, gl::Light::Diffuse, &rgb);
        gl::light(id, gl::Light::Specular, &rgb);
        glLightf(id, 4615, 1.);
        glLightf(id, 4617, (1. / fmax(l.gain, 0.01)) as f32);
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
    layout: Cell<DialogLayout>,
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
                Some(ReportEvent::EndEdit) => {}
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

/// # Safety
/// The active editor owns the live drawing and the modal parent window.
/// The item is used as an identity only and is resolved after inspection.
unsafe fn inspect_light(owner: *mut c_void, o: *mut Json) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(target) = DrawingRow::capture(drawing, c"objects", o) else {
        return false;
    };
    let item = drawing.field(c"objects").resolve_child(o);
    let mut fields = InspectorFields::default();
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(page) = LightPage::add(&mut fields, lib, drawing, item, app().lights_mode.get())
    else {
        return false;
    };
    let mut draft = json::Owned::empty_object();
    if !unsafe {
        LightPage::show(
            Some(page),
            owner,
            wide_str!("Light Data"),
            fields,
            &mut draft,
            None,
        )
    } {
        return false;
    }
    let current = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = target.locate(current.view()) else {
        return false;
    };
    FixtureChange::read(draft.view()).apply(current, index);
    true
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

fn trimmed_name(value: &CStr) -> CString {
    let visible = |b: &u8| !matches!(*b, b' ' | b'\n' | b'\t' | b'\r');
    let bytes = value.to_bytes();
    let start = bytes.iter().position(visible).unwrap_or(bytes.len());
    let end = bytes.iter().rposition(visible).map_or(start, |i| i + 1);
    CString::new(&bytes[start..end]).unwrap_or_default()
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

#[repr(C)]
#[derive(Copy, Clone)]
struct LightRow {
    pub o: *mut Json,
    pub before: *mut Json,
    pub name: *mut i8,
    pub room: *mut i8,
    pub level: i32,
    pub show: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct LightEdit {
    pub sets: *mut Json,
    pub active: *mut Json,
    pub preferences: *mut Json,
    pub mode: i32,
    pub n: i32,
    pub updating: bool,
    pub dirty: bool,
    pub prefs_changed: bool,
    pub rows: *mut LightRow,
    pub edit: *mut c_void,
    pub row: i32,
    pub col: i32,
    pub initial: i32,
    pub maximum: i32,
    pub layout: DialogLayout,
}

// Back up just the editable fields. Rendering can use the live values without a second plan.

unsafe fn start_lights(e: *mut LightEdit) {
    let p: *mut Json = plan();
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    (*e).sets = copy(get(p, c"lightSets".as_ptr().cast_mut()));
    (*e).preferences = copy(light_prefs());
    (*e).active = copy(get(
        get(settings(p), c"electrical".as_ptr().cast_mut()),
        c"lightSet".as_ptr().cast_mut(),
    ));
    (*e).mode = app().lights_mode.get();
    {
        let mut i: i32 = 0;
        while i < count(items) {
            if has_lights(at(items, i)) {
                (*e).n += 1;
            }
            i += 1;
        }
    }
    (*e).rows = (resize(
        null_mut::<c_void>(),
        (((*e).n as usize) * size_of::<LightRow>()),
    ) as *mut LightRow);
    let mut k: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !has_lights(o) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut name: *mut i8 = text(o, c"label".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = text(definition(scene_library(), o), c"name".as_ptr().cast_mut());
                }
                (*(*e).rows.offset({
                    let old = k;
                    k += 1;
                    old
                } as isize)) = LightRow {
                    o: o,
                    before: copy(get(o, c"props".as_ptr().cast_mut())),
                    name: if (*name as i32) != 0 {
                        name
                    } else {
                        c"Light".as_ptr().cast_mut()
                    },
                    room: c"Outside".as_ptr().cast_mut(),
                    level: -1i32,
                    show: 0,
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let mut ready: bool = false;
                let mut f: Faces = Faces::default();
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < (*e).n {
                        {
                            let r: *mut LightRow = (*e).rows.offset(j as isize);
                            if (*r).level >= 0 || !is((*r).o, c"levelId".as_ptr().cast_mut(), id(l))
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if !ready {
                                f = detect(p, id(l));
                                ready = true;
                            }
                            let room: i32 = room_at(&raw mut f, xy((*r).o));
                            if room >= 0 {
                                (*r).room = room_name(
                                    scene_library(),
                                    p,
                                    (*f.room.offset(room as isize)).tag,
                                );
                            }
                            (*r).level = i;
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    if (*e).n > 1 {
        // SAFETY: the editor owns n initialized rows, with live labels and objects.
        let rows = std::slice::from_raw_parts_mut((*e).rows, (*e).n as usize);
        crt_sort(rows, |a, b| {
            a.level
                .cmp(&b.level)
                .then_with(|| _stricmp(a.room, b.room).cmp(&0))
                .then_with(|| _stricmp(a.name, b.name).cmp(&0))
                .then_with(|| PlanRef::from_raw(a.o).id().cmp(PlanRef::from_raw(b.o).id()))
        });
    }
}

unsafe fn restore_light_field(o: *mut Json, key: *mut i8, before: *mut Json, undo: bool) {
    if !undo {
        drop(before);
    } else if !before.is_null() {
        put(o, key, before);
    } else {
        unset(o, key);
    }
}

unsafe fn finish_lights(e: *mut LightEdit, ok: bool) {
    let p: *mut Json = plan();
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            restore_light_field(
                (*(*e).rows.offset(i as isize)).o,
                c"props".as_ptr().cast_mut(),
                (*(*e).rows.offset(i as isize)).before,
                !ok && ((*e).dirty as i32) != 0,
            );
            i += 1;
        }
    }
    free((*e).rows as *mut c_void);
    restore_light_field(
        p,
        c"lightSets".as_ptr().cast_mut(),
        (*e).sets,
        !ok && ((*e).dirty as i32) != 0,
    );
    restore_light_field(
        get(settings(p), c"electrical".as_ptr().cast_mut()),
        c"lightSet".as_ptr().cast_mut(),
        (*e).active,
        !ok && ((*e).dirty as i32) != 0,
    );
    restore_light_field(
        app().prefs.get(),
        c"lighting".as_ptr().cast_mut(),
        (*e).preferences,
        !ok && ((*e).prefs_changed as i32) != 0,
    );
    if !ok {
        app().lights_mode.set((*e).mode);
    }
    if (ok as i32) != 0 && ((*e).prefs_changed as i32) != 0 {
        preferences_save();
    }
    if (ok as i32) != 0 && ((*e).dirty as i32) != 0 {
        changed(true);
    }
    if ((*e).prefs_changed as i32) != 0 || ((*e).dirty as i32) != 0 {
        app().rebuild.set(true);
        redraw();
        update_ui();
    }
}

unsafe fn changed_lights(e: *mut LightEdit, prefs: bool) {
    if prefs {
        (*e).prefs_changed = true;
    } else {
        (*e).dirty = true;
    }
    app().rebuild.set(true);
    redraw();
}

unsafe fn light_on(h: *mut c_void, o: *mut Json, on: bool) {
    let p: *mut Json = plan();
    if IsDlgButtonChecked(h, 17) != 1u32 {
        set_light_state(p, o, on as i32, -1i32 as f64);
        return;
    }
    setbool(
        ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
        c"on".as_ptr().cast_mut(),
        on,
    );
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            setbool(
                ensure(at(sets, i), c"on".as_ptr().cast_mut(), OBJECT),
                id(o),
                on,
            );
            i += 1;
        }
    }
}

unsafe fn light_buttons(h: *mut c_void, e: *mut LightEdit) {
    let list: *mut c_void = GetDlgItem(h, 20);
    let n: u32 = SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32;
    EnableWindow(GetDlgItem(h, 23), (n == 1u32) as i32);
    EnableWindow(GetDlgItem(h, 24), (n > 0u32) as i32);
    EnableWindow(GetDlgItem(h, 25), (n > 0u32) as i32);
    let mut shown: bool = n > 0u32;
    {
        let mut i: i32 = -1i32;
        'cycle1: while ({
            let value = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            i = value;
            value
        } >= 0)
        {
            if (i < (*e).n && (*(*e).rows.offset(i as isize)).show != 1) {
                shown = false;
                break 'cycle1;
            }
        }
    }
    SetDlgItemTextW(
        h,
        25,
        if (shown as i32) != 0 {
            wide_ptr!("Hide position")
        } else {
            wide_ptr!("Show position")
        },
    );
}

const light_hint: &[u16; 97] = &[
    67u16, 108, 105, 99, 107, 32, 105, 110, 116, 101, 110, 115, 105, 116, 121, 44, 32, 99, 111,
    108, 111, 114, 44, 32, 98, 114, 105, 103, 104, 116, 110, 101, 115, 115, 32, 111, 114, 32, 112,
    111, 115, 105, 116, 105, 111, 110, 32, 116, 111, 32, 101, 100, 105, 116, 46, 32, 68, 111, 117,
    98, 108, 101, 45, 99, 108, 105, 99, 107, 32, 97, 32, 110, 97, 109, 101, 32, 116, 111, 32, 97,
    100, 106, 117, 115, 116, 32, 105, 116, 115, 32, 108, 105, 103, 104, 116, 46, 0,
];
unsafe fn fill_lights(h: *mut c_void, e: *mut LightEdit, initial: bool) {
    (*e).updating = true;
    let p: *mut Json = plan();
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    let set: *mut Json = active_set(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let list: *mut c_void = GetDlgItem(h, 20);
    let combo: *mut c_void = GetDlgItem(h, 10);
    let mut value: [u16; 512] = [0; 512];
    ((SendMessageW(combo, 331u32, 0u64, 0i64) as u32) as i32);
    ((SendMessageW(
        combo,
        323u32,
        0u64,
        wide_ptr!("Automatic (default set)") as i64,
    ) as u32) as i32);
    let mut active: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let s: *mut Json = at(sets, i);
                write_wide(&mut value, PlanRef::from_raw(s).text(c"name"));
                ((SendMessageW(combo, 323u32, 0u64, (&raw mut value as *mut u16) as i64) as u32)
                    as i32);
                if s == set {
                    active = i + 1;
                }
            }
            i += 1;
        }
    }
    ((SendMessageW(combo, 334u32, active as u64, 0i64) as u32) as i32);
    {
        let mut i: i32 = 11;
        while i <= 14 {
            EnableWindow(
                GetDlgItem(h, i),
                (if i < 13 {
                    ((count(sets) < 128) as i32)
                } else {
                    ((set != (null_mut::<c_void>() as *mut Json)) as i32)
                }),
            );
            i += 1;
        }
    }
    EnableWindow(
        GetDlgItem(h, 16),
        ((set == (null_mut::<c_void>() as *mut Json)) as i32),
    );
    SetDlgItemInt(
        h,
        16,
        clamp(
            number(light_prefs(), c"maxLights".as_ptr().cast_mut(), 12.0f64),
            0.0f64,
            64.0f64,
        ) as u32,
        0,
    );
    EnableWindow(GetDlgItem(h, 18), ((*e).n > 0) as i32);
    EnableWindow(GetDlgItem(h, 21), ((*e).n > 0) as i32);
    EnableWindow(GetDlgItem(h, 22), ((*e).n > 0) as i32);
    SetDlgItemTextW(
        h,
        26,
        if (*e).n != 0 {
            (light_hint.as_ptr().cast_mut())
        } else {
            wide_ptr!("Place lights with the Electrical tools to adjust them here.")
        },
    );
    let shown: bool = IsWindowVisible(list) != 0;
    if shown {
        SendMessageW(list, 11u32, 0u64, 0i64);
    }
    let mut sources: i32 = 0;
    let mut lit: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            {
                let r: *mut LightRow = (*e).rows.offset(i as isize);
                let o: *mut Json = (*r).o;
                let src: *mut Json = light_sources(o);
                let s: *mut Json = at(src, 0);
                let mut percent: f64 = 0.0f64;
                let on: bool = light_state(p, o, &raw mut percent);
                lit += on as i32;
                sources += count(src);
                if initial {
                    wide_source(&mut value, (*r).name);
                    let mut entry: tagLVITEMW = tagLVITEMW {
                        mask: 1u32,
                        iItem: i,
                        pszText: &raw mut value as *mut u16,
                        ..Default::default()
                    };
                    (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut entry as i64) as i32);
                    wide_source(&mut value, (*r).room);
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.iSubItem = 2;
                        _macro_lvi.pszText = &raw mut value as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    write_wide(
                        &mut value,
                        PlanRef::from_raw(at(levels, (*r).level)).text(c"name"),
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.iSubItem = 3;
                        _macro_lvi.pszText = &raw mut value as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    if selected(o) {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.stateMask = 2u32;
                        _macro_lvi.state = 2u32;
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if (on as i32) != 0 { 2 } else { 1 }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    count(src),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                let mut pos: i32 = 0;
                let mut spot: i32 = 0;
                let mut mixed: bool = false;
                {
                    let mut j: i32 = 0;
                    while j < count(src) {
                        {
                            let q: *mut Json = at(src, j);
                            pos += flag(q, c"showPosition".as_ptr().cast_mut()) as i32;
                            spot += is(q, c"type".as_ptr().cast_mut(), c"spot".as_ptr().cast_mut())
                                as i32;
                            {
                                let place = &raw mut mixed;
                                *place = ((*place as i32)
                                    | ((num(q, c"kelvin".as_ptr().cast_mut())
                                        != num(s, c"kelvin".as_ptr().cast_mut())
                                        || !(strcmp(
                                            text(q, c"color".as_ptr().cast_mut()),
                                            text(s, c"color".as_ptr().cast_mut()),
                                        ) == 0)) as i32))
                                    != 0;
                                *place
                            };
                        }
                        j += 1;
                    }
                }
                (*r).show = if pos == 0 {
                    0
                } else {
                    (if pos == count(src) { 1 } else { 2 })
                };
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 4;
                    _macro_lvi.pszText = if spot == 0 {
                        wide_ptr!("Point")
                    } else {
                        (if spot == count(src) {
                            wide_ptr!("Spot")
                        } else {
                            wide_ptr!("Point, spot")
                        })
                    };
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f lm"),
                    source_total(PlanRef::from_raw(src)),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 5;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                if mixed {
                    wcscpy(&raw mut value as *mut u16, wide_ptr!("Mixed"));
                } else if num(s, c"kelvin".as_ptr().cast_mut()) >= 1000.0f64 {
                    swprintf(
                        &raw mut value as *mut u16,
                        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%.0f K"),
                        num(s, c"kelvin".as_ptr().cast_mut()),
                    );
                } else {
                    write_wide(&mut value, PlanRef::from_raw(s).text(c"color"));
                }
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 6;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f%%"),
                    percent * 100.0f64,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 7;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 8;
                    _macro_lvi.pszText = if pos == 0 {
                        wide_ptr!("Off")
                    } else {
                        (if pos == count(src) {
                            wide_ptr!("On")
                        } else {
                            wide_ptr!("Mixed")
                        })
                    };
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                drop(src);
            }
            i += 1;
        }
    }
    if shown {
        SendMessageW(list, 11u32, 1u64, 0i64);
    }
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    swprintf(
        &raw mut value as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d fixtures, %d sources, %d on"),
        (*e).n,
        sources,
        lit,
    );
    SetDlgItemTextW(h, 19, &raw mut value as *mut u16);
    light_buttons(h, e);
    (*e).updating = false;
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

unsafe fn light_set_edit(h: *mut c_void, cmd: i32) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let selection = (cmd == 10).then(|| unsafe { SendDlgItemMessageW(h, 10, 327, 0, 0) } as i32);
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let stamp = set_stamp(drawing);
    let Some(edit) = SetChange::read(lib, drawing, cmd, selection) else {
        return false;
    };
    let Some(edit) = (unsafe { edit.prompt(h) }) else {
        return false;
    };
    let current = unsafe { PlanEdit::from_raw(plan()) };
    mark.matches(current.view()) && set_stamp(current.view()) == stamp && edit.apply(current)
}

unsafe fn light_preferences(owner: *mut c_void) -> bool {
    let previous = app().prefs.get();
    let lighting = unsafe { PlanRef::from_raw(previous) }.field(c"lighting");
    let stamp = lighting.stamp(0);
    let draft = lighting
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mode = app().lights_mode.get();
    let Some((new, settings)) = (unsafe { lighting_options(owner, draft, mode) }) else {
        return false;
    };
    if previous != app().prefs.get() || mode != app().lights_mode.get() {
        return false;
    }
    let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
    if prefs.view().field(c"lighting").stamp(0) != stamp {
        return false;
    }
    app().lights_mode.set(new);
    prefs.replace(c"lighting", settings);
    true
}

unsafe fn show_sources(o: *mut Json, show: bool) {
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    let sources: *mut Json = light_sources(o);
    {
        let mut j: i32 = 0;
        while j < count(sources) {
            setbool(at(sources, j), c"showPosition".as_ptr().cast_mut(), show);
            j += 1;
        }
    }
    put(props, c"lightSources".as_ptr().cast_mut(), sources);
    unset(props, c"lumens".as_ptr().cast_mut());
    unset(props, c"kelvin".as_ptr().cast_mut());
}

unsafe fn finish_output(h: *mut c_void, e: *mut LightEdit, key: i32) {
    let edit: *mut c_void = (*e).edit;
    if edit.is_null() {
        return;
    }
    (*e).edit = null_mut::<c_void>();
    let mut row: i32 = (*e).row;
    let mut col: i32 = (*e).col;
    let apply: bool = key != 27;
    let mut valid: bool = true;
    let mut modified: bool = false;
    let o: *mut Json = (*(*e).rows.offset(row as isize)).o;
    if (apply as i32) != 0 && col == 6 {
        let i: i32 = (SendMessageW(edit, 327u32, 0u64, 0i64) as u32) as i32;
        if i >= 0 && i != (*e).initial {
            let temp: i64 = (SendMessageW(edit, 336u32, i as u64, 0i64) as u64) as i64;
            if temp >= 1000i64 && temp <= 12000i64 {
                set_light_power(o, -1i32 as f64, temp as f64);
                modified = true;
            }
        }
    } else if apply {
        let mut buf: [u16; 40] = [0; 40];
        let mut end: *mut u16 = null_mut::<u16>();
        GetWindowTextW(
            edit,
            &raw mut buf as *mut u16,
            ((size_of::<[u16; 40]>() / size_of::<u16>()) as i32),
        );
        let value: f64 = wcstod(&raw mut buf as *mut u16, &raw mut end);
        valid = (end != (&raw mut buf as *mut u16)
            && (*end.offset(wcsspn(end, wide_ptr!(" \t")) as isize)) == 0
            && fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0
            && value >= 0.0f64
            && value <= ((*e).maximum as f64));
        if (valid as i32) != 0 && round(value) != ((*e).initial as f64) {
            if col == 5 {
                set_light_power(o, round(value), -1i32 as f64);
            } else {
                set_light_state(plan(), o, -1i32, value);
            }
            modified = true;
        }
    }
    DestroyWindow(edit);
    if modified {
        changed_lights(e, false);
        fill_lights(h, e, false);
    }
    SetDlgItemTextW(
        h,
        26,
        if !valid {
            wide_ptr!("Invalid number. The original value was kept.")
        } else {
            (light_hint.as_ptr().cast_mut())
        },
    );
    if key == 0 {
        return;
    }
    let list: *mut c_void = GetDlgItem(h, 20);
    SetFocus(list);
    if !apply || !valid {
        return;
    }
    let direction: i32 = if (keydown(16) as i32) != 0 {
        (-1i32)
    } else {
        1
    };
    if key == 9 {
        col += direction;
        if col < 5 {
            col = 7;
            row -= 1;
        }
        if col > 7 {
            col = 5;
            row += 1;
        }
    } else if key == 13 {
        row += direction;
    }
    if row >= 0 && row < (*e).n {
        edit_output(h, e, row, col);
    }
}

unsafe extern "C" fn light_keys(
    edit: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let e: *mut LightEdit = data as *mut LightEdit;
    if msg == 130u32 {
        RemoveWindowSubclass(edit, light_keys, sid);
    }
    if (*e).edit == edit && (wp == 27u64 || wp == 13u64 || wp == 9u64) {
        if msg == 135u32 {
            return 4i64;
        }
        if msg == 256u32 {
            if (*e).col == 6
                && wp != 9u64
                && ((SendMessageW(edit, 343u32, 0u64, 0i64) as u32) as i32) != 0
            {
                return DefSubclassProc(edit, msg, wp, lp);
            }
            finish_output(GetParent(edit), e, wp as i32);
            return 0i64;
        }
    }
    return DefSubclassProc(edit, msg, wp, lp);
}

unsafe fn edit_output(h: *mut c_void, e: *mut LightEdit, row: i32, col: i32) -> bool {
    finish_output(h, e, 0);
    if row < 0 || row >= (*e).n || col < 5 || col > 8 {
        return false;
    }
    let r: *mut LightRow = (*e).rows.offset(row as isize);
    if col == 8 {
        show_sources((*r).o, (*r).show != 1);
        changed_lights(e, false);
        fill_lights(h, e, false);
        return true;
    }
    let list: *mut c_void = GetDlgItem(h, 20);
    if (SendMessageW(list, (4096 + 44) as u32, row as u64, 2i64) as u32) == 0 {
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                row as u64,
                &raw mut _macro_lvi as i64,
            );
        }
    }
    let edit: *mut c_void = report_editor(list, row, col, col == 6);
    if edit.is_null() {
        return false;
    }
    let mut value: [u16; 256] = [0; 256];
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.iSubItem = col;
        _macro_lvi.cchTextMax = ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32);
        _macro_lvi.pszText = &raw mut value as *mut u16;
        SendMessageW(
            list,
            (4096 + 115) as u32,
            row as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    value[(((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) - 1) as usize] = 0u16;
    if col == 6 {
        let mut temps: Setting = Setting { options: c"other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|6500=6500 K (cool daylight)".as_ptr().cast_mut(), ..Default::default() };
        let mut title: [u16; 256] = [0; 256];
        let mut raw: [i8; 32] = [0; 32];
        let mut active: i32 = -1i32;
        {
            let mut i: i32 = 1;
            while Choices::for_setting(&temps).write(i, &mut raw, &mut title) {
                {
                    let kelvin: i32 = atoi(&raw mut raw as *mut i8);
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d K"),
                        kelvin,
                    );
                    let index: i32 =
                        (SendMessageW(edit, 323u32, 0u64, (&raw mut title as *mut u16) as i64)
                            as u32) as i32;
                    ((SendMessageW(edit, 337u32, index as u64, kelvin as i64) as u32) as i32);
                    if wcscmp(&raw mut value as *mut u16, &raw mut title as *mut u16) == 0 {
                        active = index;
                    }
                }
                i += 1;
            }
        }
        if active < 0 {
            active = (SendMessageW(edit, 330u32, 0u64, (&raw mut value as *mut u16) as i64) as u32)
                as i32;
            ((SendMessageW(edit, 337u32, active as u64, 0i64) as u32) as i32);
        }
        ((SendMessageW(edit, 334u32, active as u64, 0i64) as u32) as i32);
        (*e).initial = active;
    } else {
        let sources: *mut Json = if col == 5 {
            light_sources((*r).o)
        } else {
            null_mut::<Json>()
        };
        (*e).maximum = if col == 5 {
            (count(sources) * 100000)
        } else {
            1000
        };
        drop(sources);
        (*e).initial = wcstol(&raw mut value as *mut u16, null_mut::<*mut u16>(), 10);
        SetDlgItemInt(h, 32, (*e).initial as u32, 0);
        SendMessageW(edit, 197u32, 16u64, 0i64);
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
    }
    if SetWindowSubclass(edit, light_keys, 1u64, e as u64) == 0 {
        DestroyWindow(edit);
        return false;
    }
    (*e).edit = edit;
    (*e).row = row;
    (*e).col = col;
    SetWindowPos(
        edit,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        (((2 | 1) | 64) | 16) as u32,
    );
    SetFocus(edit);
    return true;
}

unsafe fn selected_lights(h: *mut c_void, e: *mut LightEdit, cmd: i32, mut index: i32) -> bool {
    let list: *mut c_void = GetDlgItem(h, 20);
    let p: *mut Json = plan();
    let set: *mut Json = active_set(p);
    if cmd == 18 {
        if !set.is_null() {
            put(set, c"brightness".as_ptr().cast_mut(), node(OBJECT));
        } else {
            {
                let mut i: i32 = 0;
                while i < (*e).n {
                    unset(
                        get(
                            (*(*e).rows.offset(i as isize)).o,
                            c"props".as_ptr().cast_mut(),
                        ),
                        c"brightness".as_ptr().cast_mut(),
                    );
                    i += 1;
                }
            }
        }
        return true;
    }
    if cmd == 21 || cmd == 22 {
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                light_on(h, (*(*e).rows.offset(i as isize)).o, cmd == 21);
                i += 1;
            }
        }
        return true;
    }
    if index < 0 {
        index = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    if index < 0 || index >= (*e).n {
        return false;
    }
    let mut o: *mut Json = (*(*e).rows.offset(index as isize)).o;
    if cmd == 23 {
        let on: bool = light_state(p, o, null_mut::<f64>());
        if !inspect_light(h, o) {
            return false;
        }
        let current: bool = light_state(p, o, null_mut::<f64>());
        if (current as i32) != (on as i32) {
            light_on(h, o, current);
        }
        return true;
    }
    if cmd != 24 && cmd != 25 {
        return false;
    }
    let mut power: f64 = 0.0f64;
    let mut on: bool = light_state(p, o, &raw mut power);
    let mut show: bool = false;
    if cmd == 24 {
        let count = unsafe { SendMessageW(list, 4096 + 50, 0, 0) };
        let Some(state) = (unsafe {
            brightness_dialog(
                h,
                LightState {
                    on,
                    brightness: power,
                },
                count as usize,
            )
        }) else {
            return false;
        };
        on = state.on;
        power = state.brightness;
    }
    if cmd == 25 {
        {
            let mut i: i32 = -1i32;
            'cycle3: while ({
                let value = (SendMessageW(
                    list,
                    (4096 + 12) as u32,
                    i as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
                i = value;
                value
            } >= 0)
            {
                if (i < (*e).n && (*(*e).rows.offset(i as isize)).show != 1) {
                    show = true;
                    break 'cycle3;
                }
            }
        }
    }
    {
        let mut i: i32 = -1i32;
        'cycle4: while ({
            let value = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            i = value;
            value
        } >= 0)
        {
            if i >= (*e).n {
                {
                    continue 'cycle4;
                }
            }
            o = (*(*e).rows.offset(i as isize)).o;
            if cmd == 24 {
                light_on(h, o, on);
                set_light_state(p, o, -1i32, power * 100.0f64);
            } else {
                show_sources(o, show);
            }
        }
    }
    return true;
}

unsafe extern "C" fn adjust_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut LightEdit = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut LightEdit);
    if msg == 272u32 {
        e = lp as *mut LightEdit;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static anchors: [DialogAnchor; 12] = [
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
        (*e).layout = dialog_layout(h, &anchors);
        let list: *mut c_void = GetDlgItem(h, 20);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            ((((32 | 4) | 65536) | 16384) | 1) as i64,
        ) as u32);
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct LightingRecord1507 {
            pub title: *mut u16,
            pub width: i32,
        }
        const COLS: [LightingRecord1507; 9] = [
            LightingRecord1507 {
                title: wide_ptr!("On / Name"),
                width: 130,
            },
            LightingRecord1507 {
                title: wide_ptr!("Count"),
                width: 40,
            },
            LightingRecord1507 {
                title: wide_ptr!("Room"),
                width: 84,
            },
            LightingRecord1507 {
                title: wide_ptr!("Floor"),
                width: 65,
            },
            LightingRecord1507 {
                title: wide_ptr!("Type"),
                width: 57,
            },
            LightingRecord1507 {
                title: wide_ptr!("Intensity"),
                width: 54,
            },
            LightingRecord1507 {
                title: wide_ptr!("Color"),
                width: 49,
            },
            LightingRecord1507 {
                title: wide_ptr!("Brightness"),
                width: 58,
            },
            LightingRecord1507 {
                title: wide_ptr!("Position"),
                width: 49,
            },
        ];
        {
            let mut i: i32 = 0;
            while (i
                < ((size_of::<[LightingRecord1507; 9]>() / size_of::<LightingRecord1507>()) as i32))
            {
                {
                    let mut r: tagRECT = tagRECT {
                        left: 0,
                        top: 0,
                        right: COLS[i as usize].width,
                        bottom: 0,
                    };
                    MapDialogRect(h, &raw mut r);
                    let mut c: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: ((4 | 2) | 1) as u32,
                        fmt: if i == 1 || i == 5 || i == 7 { 1 } else { 0 },
                        cx: r.right,
                        pszText: COLS[i as usize].title,
                        ..Default::default()
                    };
                    (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut c as i64) as i32);
                }
                i += 1;
            }
        }
        SendDlgItemMessageW(h, 16, 197u32, 2u64, 0i64);
        fill_lights(h, e, true);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 32 {
        if !(*e).edit.is_null()
            && (*e).edit == (lp as *mut c_void)
            && (((((wp >> 16) & 65535u64) as u16) as i32) == 512
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 4
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 9)
        {
            PostMessageW(h, (32768 + 54) as u32, 0u64, lp);
        }
        return 1i64;
    }
    if msg == ((32768 + 54) as u32) {
        if !(*e).edit.is_null() && (*e).edit == (lp as *mut c_void) {
            finish_output(h, e, 0);
        }
        return 1i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 9 {
        native_prompt(h, wide_ptr!("Each fixture has its own intensity and color. The selected light set controls whether each fixture is on and how bright it appears. In Automatic mode, the closest lights that are on in the default set are used up to the maximum. Choose a named set for specific lights."), wide_ptr!("Help for Adjust Lights"),  (0 | 64) as u32 );
        return 1i64;
    }
    if msg == 5u32 && !(*e).edit.is_null() {
        finish_output(h, e, 0);
    }
    if resize_dialog(h, (*e).layout, msg, wp, lp) {
        return 1i64;
    }
    if (*e).updating {
        return 0i64;
    }
    let mut cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let mut index: i32 = -1i32;
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom != 20u64 {
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
            let cell: *mut tagNMITEMACTIVATE = lp as *mut tagNMITEMACTIVATE;
            if (*n).code == (-2i32 as u32) {
                return edit_output(h, e, (*cell).iItem, (*cell).iSubItem) as i64;
            }
            if (*cell).iSubItem >= 5 {
                return 1i64;
            }
        }
        if (*n).code == (-180i32 as u32) || (*n).code == (-108i32 as u32) {
            finish_output(h, e, 0);
        }
        if (*n).code == (-155i32 as u32) && ((*(lp as *mut tagLVKEYDOWN)).wVKey as i32) == 113 {
            return (edit_output(
                h,
                e,
                (SendMessageW(
                    (*n).hwndFrom,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((1u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32),
                5,
            ) as i64);
        }
        if (*n).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            if (*lv).iItem < 0 || (*lv).iItem >= (*e).n {
                return 0i64;
            }
            if (((*lv).uNewState ^ (*lv).uOldState) & 61440u32) == 0 {
                if (((*lv).uNewState ^ (*lv).uOldState) & 2u32) != 0 {
                    light_buttons(h, e);
                }
                return 0i64;
            }
            light_on(
                h,
                (*(*e).rows.offset((*lv).iItem as isize)).o,
                ((SendMessageW(
                    (*n).hwndFrom,
                    (4096 + 44) as u32,
                    (*lv).iItem as u64,
                    61440i64,
                ) as u32)
                    >> 12)
                    - 1u32
                    != 0u32,
            );
            changed_lights(e, false);
            fill_lights(h, e, false);
            return 1i64;
        }
        if (*n).code != (-3i32 as u32) {
            return 0i64;
        }
        index = (*(lp as *mut tagNMITEMACTIVATE)).iItem;
        if index < 0 {
            return 0i64;
        }
        cmd = 23;
    } else if msg != 273u32 {
        return 0i64;
    }
    if !(*e).edit.is_null() {
        finish_output(h, e, if cmd == 2 { 27 } else { 0 });
    }
    if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
        return 1i64;
    }
    if cmd == 16 {
        if ((((wp >> 16) & 65535u64) as u16) as i32) != 768
            && ((((wp >> 16) & 65535u64) as u16) as i32) != 512
        {
            return 0i64;
        }
        let mut ok: i32 = 0;
        let value: u32 = GetDlgItemInt(h, 16, &raw mut ok, 0);
        if ((((wp >> 16) & 65535u64) as u16) as i32) == 512 && (ok == 0 || value > 64u32) {
            SetDlgItemInt(
                h,
                16,
                (if ok != 0 { 64 } else { light_limit(plan()) }) as u32,
                0,
            );
            return 1i64;
        }
        if (ok != 0
            && value <= 64u32
            && active_set(plan()).is_null()
            && (value as f64) != number(light_prefs(), c"maxLights".as_ptr().cast_mut(), 12.0f64))
        {
            setnum(
                ensure(app().prefs.get(), c"lighting".as_ptr().cast_mut(), OBJECT),
                c"maxLights".as_ptr().cast_mut(),
                value as f64,
            );
            changed_lights(e, true);
        }
        return 1i64;
    }
    if cmd == 10 && ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
        return 0i64;
    }
    let ok: bool = ((if cmd == 15 {
        (light_preferences(h) as i32)
    } else {
        (if cmd >= 10 && cmd <= 14 {
            (light_set_edit(h, cmd) as i32)
        } else {
            (selected_lights(h, e, cmd, index) as i32)
        })
    }) != 0);
    if ok {
        changed_lights(e, cmd == 15);
        fill_lights(h, e, false);
    }
    return ok as i64;
}

unsafe fn adjust() {
    let mut e: LightEdit = LightEdit::default();
    start_lights(&raw mut e);
    let result: i64 = native_dialog(
        app().instance.get(),
        (214u16 as u64) as *mut u16,
        app().main.get(),
        adjust_dialog,
        &raw mut e as i64,
    );
    finish_lights(&raw mut e, result == 1i64);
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
