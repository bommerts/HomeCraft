use crate::*;
/* Matching array slots refer to the same measured feature, even when the display is sorted. */

pub(crate) fn dimension_count(d: PlanRef<'_>) -> i32 {
    if d.is(c"kind", c"angular") {
        3
    } else {
        2i32.saturating_add(d.field(c"mid").count())
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_count(d: *mut Json) -> i32 {
    dimension_count(PlanRef::from_raw(d))
}

enum Position {
    Named(&'static std::ffi::CStr),
    Middle(i32),
}

fn position(d: PlanRef<'_>, i: i32) -> Position {
    if i == 0 {
        return Position::Named(c"a");
    }
    if d.is(c"kind", c"angular") {
        return Position::Named(if i == 2 { c"c" } else { c"b" });
    }
    if i == dimension_count(d) - 1 {
        Position::Named(c"b")
    } else {
        Position::Middle(i.saturating_sub(1))
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_point(d: *mut Json, i: i32) -> V {
    dimension_point(PlanRef::from_raw(d), i)
}

pub(crate) fn dimension_point(d: PlanRef<'_>, i: i32) -> V {
    match position(d, i) {
        Position::Named(key) => d.point(key),
        Position::Middle(index) => d.field(c"mid").at(index).xy(),
    }
}

pub(crate) fn set_dimension_position(d: &mut PlanEdit<'_>, i: i32, p: V) {
    if !(0..dimension_count(d.view())).contains(&i) {
        return;
    }
    match position(d.view(), i) {
        Position::Named(key) => d.set_point(key, p),
        Position::Middle(index) => d.field(c"mid").at(index).set_xy(p),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_set_point(d: *mut Json, i: i32, p: V) {
    set_dimension_position(&mut PlanEdit::from_raw(d), i, p)
}

/// The first and last slots follow the endpoints. A new middle point goes
/// just before the last slot in every parallel array.
fn fit_slots<'a>(d: &'a mut PlanEdit<'_>, key: &std::ffi::CStr, n: i32) -> Option<PlanEdit<'a>> {
    if !(2..=DIM_MAX_POINTS).contains(&n) || d.view().kind() != OBJECT {
        return None;
    }
    let mut list = d.require_array(key);
    while list.view().count() < n {
        if !list.append_owned(json::Owned::nil()) {
            return None;
        }
    }
    while list.view().count() > n {
        list.remove(list.view().count() - 1);
    }
    Some(list)
}

pub(crate) fn set_dimension_option(
    d: &mut PlanEdit<'_>,
    key: &std::ffi::CStr,
    index: i32,
    value: Option<json::Owned>,
) {
    let count = dimension_count(d.view());
    let clearing = value.is_none();
    if !(0..count).contains(&index) || (clearing && d.view().field(key).is_null()) {
        return;
    }
    let Some(mut list) = fit_slots(d, key, count) else {
        return;
    };
    list.exchange(index, value.unwrap_or_else(json::Owned::nil));
    if clearing && !list.view().children().any(|v| v.kind() == OBJECT) {
        d.unset(key);
    }
}

/// # Safety
/// The caller lends a writable dimension and a terminated option name.
/// A non-null value is a detached tree, consumed even on invalid input.
#[no_mangle]
pub unsafe extern "C" fn dim_set_option(d: *mut Json, key: *mut i8, i: i32, owned: *mut Json) {
    let value = unsafe { json::Owned::take_root(owned) };
    if key.is_null() {
        return;
    }
    // SAFETY: copy the key before replacing a field which may own the name.
    let key = unsafe { std::ffi::CStr::from_ptr(key) }.to_owned();
    set_dimension_option(&mut unsafe { PlanEdit::from_raw(d) }, &key, i, value);
}

pub(crate) fn dimension_extension<'a>(d: &'a mut PlanEdit<'_>, i: i32) -> PlanEdit<'a> {
    if d.view().field(c"exts").at(i).kind() != OBJECT {
        set_dimension_option(d, c"exts", i, Some(json::Owned::empty_object()));
    }
    d.field(c"exts").into_at(i)
}

/// # Safety
/// Supply an editable dimension. The returned extension is borrowed from
/// it and is invalid after a replacement or removal.
#[no_mangle]
pub unsafe extern "C" fn dim_extension(d: *mut Json, i: i32) -> *mut Json {
    dimension_extension(&mut unsafe { PlanEdit::from_raw(d) }, i).as_mut_ptr()
}

pub(crate) fn dimension_axis(d: PlanRef<'_>) -> V {
    match d.text(c"kind").to_bytes() {
        b"horizontal" => v(1., 0.),
        b"vertical" => v(0., 1.),
        b"linear" => rotate(v(1., 0.), d.num(c"dir")),
        _ => unit(d.direction()),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_axis(d: *mut Json) -> V {
    dimension_axis(PlanRef::from_raw(d))
}

pub(crate) fn fix_dimension_axis(d: &mut PlanEdit<'_>) {
    let kind = d.view().field(c"kind");
    if !kind.is_null() && kind.as_text() != c"aligned" {
        return;
    }
    let u = dimension_axis(d.view());
    if fabs(u.y) < 1e-9 {
        d.set_text(c"kind", c"horizontal");
    } else if fabs(u.x) < 1e-9 {
        d.set_text(c"kind", c"vertical");
    } else {
        d.set_text(c"kind", c"linear");
        d.set_number(c"dir", atan2(u.y, u.x));
    }
    if dot(u, dimension_axis(d.view())) < 0. {
        d.set_number(c"offset", -d.view().num(c"offset"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_fix_axis(d: *mut Json) {
    fix_dimension_axis(&mut PlanEdit::from_raw(d))
}

pub(crate) fn insert_dimension_point(
    d: &mut PlanEdit<'_>,
    q: V,
    mut anchor: Option<json::Owned>,
) -> Option<i32> {
    let n = dimension_count(d.view());
    if n >= DIM_MAX_POINTS
        || d.view().kind() != OBJECT
        || d.view().is(c"kind", c"angular")
        || !matches!(d.view().field(c"mid").kind(), NIL | ARRAY)
    {
        return None;
    }
    fix_dimension_axis(d);
    for key in [c"anchors", c"exts"] {
        let value = if key == c"anchors" {
            anchor.take()
        } else {
            None
        };
        if value.is_none() && d.view().field(key).is_null() {
            continue;
        }
        let mut list = fit_slots(d, key, n)?;
        if !list.insert_owned(n - 1, value.unwrap_or_else(json::Owned::nil)) {
            return None;
        }
    }
    d.require_array(c"mid").append_object().set_xy(q);
    Some(n - 1)
}

/// # Safety
/// The dimension is exclusively editable. The optional anchor is borrowed
/// only long enough to make a detached copy, even if it belongs to d.
#[no_mangle]
pub unsafe extern "C" fn dim_insert(d: *mut Json, q: V, anchor: *mut Json) -> i32 {
    let value = unsafe { PlanRef::from_raw(anchor) }.duplicate();
    insert_dimension_point(&mut unsafe { PlanEdit::from_raw(d) }, q, value).unwrap_or(-1)
}

pub(crate) fn remove_dimension_position(d: &mut PlanEdit<'_>, index: i32) -> bool {
    let n = dimension_count(d.view());
    if n <= 2 || !(0..n).contains(&index) || d.view().is(c"kind", c"angular") {
        return false;
    }
    fix_dimension_axis(d);
    let normal = perp(dimension_axis(d.view()));
    let prev = d.view().point(c"a");
    let middle = (index - 1).clamp(0, n - 3);
    if index == 0 || index == n - 1 {
        let next = d.view().field(c"mid").at(middle).xy();
        d.set_point(if index == 0 { c"a" } else { c"b" }, next);
    }
    d.field(c"mid").remove(middle);
    if d.view().field(c"mid").count() == 0 {
        d.unset(c"mid");
    }
    for key in [c"anchors", c"exts"] {
        d.field(key).remove(index);
        if !d
            .view()
            .field(key)
            .children()
            .any(|child| child.kind() == OBJECT)
        {
            d.unset(key);
        }
    }
    let shift = dot(sub(prev, d.view().point(c"a")), normal);
    d.set_number(c"offset", d.view().num(c"offset") + shift);
    true
}

#[no_mangle]
pub unsafe extern "C" fn dim_remove(d: *mut Json, index: i32) -> bool {
    remove_dimension_position(&mut PlanEdit::from_raw(d), index)
}

pub(crate) fn dimension_layer<'a>(drawing: PlanRef<'a>, dim: PlanRef<'a>) -> &'a std::ffi::CStr {
    let layer = dim.text(c"layer");
    if !layer.is_empty() {
        return layer;
    }
    if dim.flag(c"auto") {
        return c"dimensions-auto";
    }
    let fallback = drawing.settings().field(c"dimStyle").text(c"layer");
    if fallback.is_empty() {
        c"dimensions"
    } else {
        fallback
    }
}

/// # Safety
/// Both inputs stay readable until the caller has finished with the name.
#[no_mangle]
pub unsafe extern "C" fn dim_layer(p: *mut Json, d: *mut Json) -> *mut i8 {
    unsafe { dimension_layer(PlanRef::from_raw(p), PlanRef::from_raw(d)) }
        .as_ptr()
        .cast_mut()
}

pub(crate) fn dimension_defaults(lib: PlanRef<'_>, plan: PlanRef<'_>) -> json::Owned {
    let mut result = lib
        .property(c"annotation.dims")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    result.edit().merge_from(plan.settings().field(c"dimStyle"));
    result
}

/// # Safety
/// The active catalog and optional drawing must be readable until copied.
/// The native caller owns the returned defaults.
#[no_mangle]
pub unsafe extern "C" fn dim_defaults(p: *mut Json) -> *mut Json {
    unsafe {
        dimension_defaults(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    }
    .into_raw()
}

/// A resolved dimension format. Explicit feet are decimal. The plan's
/// feet-and-inches setting uses fractions, even when the units are hidden.
struct DimensionFormat {
    unit: DimensionUnit,
    plan_default: bool,
    decimals: i32,
    fraction: i32,
    indicators: bool,
    trailing: bool,
    leading: bool,
    inches_below: Option<f64>,
}

#[derive(Clone, Copy, PartialEq)]
enum DimensionUnit {
    FeetInches,
    Inches,
    Feet,
    Millimeters,
    Centimeters,
    Meters,
}

impl DimensionUnit {
    fn decimal(self) -> Option<(f64, &'static str)> {
        match self {
            Self::Feet => Some((1. / 12., "'")),
            Self::Millimeters => Some((25.4, " mm")),
            Self::Centimeters => Some((2.54, " cm")),
            Self::Meters => Some((0.0254, " m")),
            Self::FeetInches | Self::Inches => None,
        }
    }
}
impl DimensionFormat {
    fn resolve(plan: PlanRef<'_>, fmt: PlanRef<'_>) -> Self {
        let specified = fmt.text(c"units");
        let plan_default = specified.is_empty() || specified == c"default";
        let unit = if plan_default {
            unit_name(plan_units(plan))
        } else {
            specified
        };
        let unit = match unit.to_bytes() {
            b"ft-in" => DimensionUnit::FeetInches,
            b"ft" => DimensionUnit::Feet,
            b"mm" => DimensionUnit::Millimeters,
            b"cm" => DimensionUnit::Centimeters,
            b"m" => DimensionUnit::Meters,
            _ => DimensionUnit::Inches,
        };
        let (plan_fraction, plan_decimals) = display_precision(plan);
        let decimals = if !plan_default {
            clamp(round(fmt.num(c"decimals")), 0., 8.) as i32
        } else if plan_decimals >= 0 {
            plan_decimals
        } else {
            match unit {
                DimensionUnit::Millimeters => 0,
                DimensionUnit::Centimeters => 1,
                _ => 3,
            }
        };
        let f = fmt.num(c"fraction");
        let fraction = if f > 0. {
            clamp(round(f), 1., 256.) as i32
        } else {
            plan_fraction
        };
        Self {
            unit,
            plan_default,
            decimals,
            fraction,
            indicators: fmt.option(c"indicators", true),
            trailing: fmt.option(c"trailingZeros", true),
            leading: fmt.flag(c"leadingZeros"),
            inches_below: fmt
                .flag(c"asInches")
                .then(|| fmt.number(c"asInchesBelow", 12.)),
        }
    }
    fn step(&self) -> f64 {
        match self.unit.decimal() {
            None => 1. / f64::from(self.fraction),
            Some((factor, _)) => 1. / (factor * pow(10., f64::from(self.decimals))),
        }
    }
    fn text(&self, plan: PlanRef<'_>, value: f64) -> String {
        if !value.is_finite() || value.abs() > 100_000_000. {
            return "?".to_owned();
        }
        let mut result = String::new();
        if value < -1e-9 {
            result.push('-');
        }
        let x = value.abs();
        if let Some((factor, suffix)) = self.unit.decimal() {
            if self.plan_default {
                return plan_length_text(plan, value).into_owned();
            }
            let scale = pow(10., f64::from(self.decimals));
            let rounded = round(x * factor * scale) / scale;
            let places = self.decimals as usize;
            let digits = format!("{rounded:.places$}");
            if places != 0 && !self.trailing {
                result.push_str(digits.trim_end_matches('0').trim_end_matches('.'));
            } else {
                result.push_str(&digits);
            }
            if self.indicators {
                result.push_str(suffix);
            }
            return result;
        }
        let steps = i64::from(self.fraction);
        let ticks = round(x * f64::from(self.fraction)) as i64;
        let mut whole = ticks / steps;
        let numerator = ticks % steps;
        let feet = whole / 12;
        if self.unit == DimensionUnit::FeetInches
            && (feet != 0 || self.leading)
            && !self.inches_below.is_some_and(|limit| x <= limit + 1e-9)
        {
            whole -= 12 * feet;
            result.push_str(&feet.to_string());
            if self.indicators {
                result.push('\'');
            }
            if whole == 0 && numerator == 0 && !self.trailing {
                return result;
            }
            result.push('-');
        }
        if whole != 0 || numerator == 0 {
            result.push_str(&whole.to_string());
        }
        if numerator != 0 {
            let (mut divisor, mut remainder) = (steps, numerator);
            while remainder != 0 {
                (divisor, remainder) = (remainder, divisor % remainder);
            }
            if whole != 0 {
                result.push(' ');
            }
            result.push_str(&format!("{}/{}", numerator / divisor, steps / divisor));
        }
        if self.indicators {
            result.push('"');
        }
        result
    }
}

pub(crate) fn dimension_text(plan: PlanRef<'_>, fmt: PlanRef<'_>, value: f64) -> String {
    DimensionFormat::resolve(plan, fmt).text(plan, value)
}

pub(crate) fn dimension_value(
    plan: PlanRef<'_>,
    fmt: PlanRef<'_>,
    value: f64,
) -> std::ffi::CString {
    std::ffi::CString::new(dimension_text(plan, fmt, value)).unwrap_or_default()
}

/// # Safety
/// The optional drawing and format trees must be readable for this call.
#[no_mangle]
pub unsafe extern "C" fn dim_step(p: *mut Json, fmt: *mut Json) -> f64 {
    DimensionFormat::resolve(unsafe { PlanRef::from_raw(p) }, unsafe {
        PlanRef::from_raw(fmt)
    })
    .step()
}

/// # Safety
/// The input trees must be readable. A non-null output accepts the
/// documented 64-byte buffer. Complete the label before writing to it.
#[no_mangle]
pub unsafe extern "C" fn dim_number(p: *mut Json, fmt: *mut Json, value: f64, out: *mut i8) {
    if out.is_null() {
        return;
    }
    let result = dimension_text(
        unsafe { PlanRef::from_raw(p) },
        unsafe { PlanRef::from_raw(fmt) },
        value,
    );
    unsafe {
        crate::units::write_label(out, &result);
    }
}

fn upright(angle: f64) -> f64 {
    let mut r: f64 = atan2(sin(angle), cos(angle));
    if r >= 3.141592653589793f64 / 2.0f64 - 1e-09f64 {
        r -= 3.141592653589793f64;
    }
    if r < (-3.141592653589793f64) / 2.0f64 - 1e-09f64 {
        r += 3.141592653589793f64;
    }
    return r;
}

const LABEL_BYTES: usize = 511;

/// Trim a legacy label and clip to the field size on a UTF-8 boundary.
/// Preserve the original bytes, including imported non-UTF-8 text.
fn label_part(bytes: &[u8]) -> &[u8] {
    let visible = |b: &u8| !matches!(*b, b' ' | 9..=13);
    let Some(start) = bytes.iter().position(visible) else {
        return &[];
    };
    let bytes = &bytes[start..];
    let mut n = bytes.len().min(LABEL_BYTES);
    while n > 0 && bytes.get(n).is_some_and(|byte| byte & 192 == 128) {
        n -= 1;
    }
    let end = bytes[..n].iter().rposition(visible).map_or(0, |i| i + 1);
    &bytes[..end]
}

fn override_text(mut template: &[u8], marked: &[u8]) -> Vec<u8> {
    if template.is_empty() {
        return marked.to_vec();
    }
    let mut result = Vec::with_capacity(template.len().min(LABEL_BYTES));
    while let Some((&first, rest)) = template.split_first() {
        if result.len() >= LABEL_BYTES {
            break;
        }
        if let Some(after) = template.strip_prefix(b"<>") {
            if result.len() + marked.len() > LABEL_BYTES {
                break;
            }
            result.extend_from_slice(marked);
            template = after;
        } else {
            result.push(first);
            template = rest;
        }
    }
    result
}

fn label_dimension(
    plan: PlanRef<'_>,
    style: PlanRef<'_>,
    drawing: PlanRef<'_>,
    segment: PlanRef<'_>,
    angular: bool,
    text: &mut DimText,
) {
    let fmt = style.field(if text.secondary { c"fmt2" } else { c"fmt" });
    let mut marked = if angular {
        let places = clamp(round(fmt.number(c"angleDecimals", 1.)), 0., 8.) as usize;
        let scale = pow(10., places as f64);
        let degrees = round(text.value * scale) / scale;
        let places = if degrees == floor(degrees) { 0 } else { places };
        format!("{degrees:.places$}°")
    } else {
        dimension_text(plan, fmt, text.value)
    };
    if !angular && !text.secondary && fabs(text.value - text.raw) >= 0.0001 {
        if style.flag(c"roundTilde") {
            marked.insert(0, '~');
        }
        if style.flag(c"roundPlus") {
            marked.push(if text.raw > text.value { '+' } else { '-' });
        }
    }
    let label = if text.secondary {
        marked.into_bytes()
    } else {
        let value = if segment.flag(c"suppress") {
            Vec::new()
        } else {
            override_text(
                label_part(drawing.text(c"textOverride").to_bytes()),
                marked.as_bytes(),
            )
        };
        let parts = [
            label_part(segment.text(c"lead").to_bytes()),
            &value,
            label_part(segment.text(c"trail").to_bytes()),
        ];
        let mut buf = Vec::new();
        for part in parts.into_iter().filter(|v| !v.is_empty()) {
            if !buf.is_empty() {
                buf.push(b' ');
            }
            buf.extend_from_slice(part);
        }
        label_part(&buf).to_vec()
    };
    text.value_text = fixed_text(&std::ffi::CString::new(label).unwrap_or_default());
}

fn width_pair(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    let wall = a.text(c"w");
    !wall.is_empty()
        && b.is(c"w", wall)
        && a.num(c"side") != 0.
        && a.num(c"side") == -b.num(c"side")
}

impl DimText {
    pub(crate) fn caption(&self) -> &std::ffi::CStr {
        fixed_cstr(&self.value_text)
    }
    pub(crate) fn width(&self, size: f64) -> f64 {
        windows_units(self.caption()).count() as f64 * size * 0.6
    }
}

impl Default for DimText {
    fn default() -> Self {
        Self {
            center: V::default(),
            home: V::default(),
            a: V::default(),
            b: V::default(),
            line_start: V::default(),
            line_end: V::default(),
            angle: 0.,
            value: 0.,
            raw: 0.,
            from: 0,
            to: 0,
            seg: 0,
            secondary: false,
            leader: false,
            value_text: [0; 512],
        }
    }
}

/// Rendering needs the display options, never the potentially large
/// feature-location settings. Merge the two unit formats independently.
fn resolved_style(lib: PlanRef<'_>, plan: PlanRef<'_>, dimension: PlanRef<'_>) -> json::Owned {
    let sets = [
        lib.property(c"annotation.dims"),
        plan.settings().field(c"dimStyle"),
        dimension,
    ];
    let mut style = json::Owned::empty_object();
    let mut result = style.edit();
    let keys = [
        c"textSize",
        c"textPos",
        c"arrow",
        c"arrowSize",
        c"extGap",
        c"extOver",
        c"extMode",
        c"extToward",
        c"color",
        c"weight",
        c"rounding",
        c"roundPlus",
        c"roundTilde",
        c"leader",
        c"leaderArrow",
        c"centerOffset",
        c"centerSameAngle",
        c"textBold",
        c"textItalic",
        c"textColor",
        c"textFill",
    ];
    for key in keys {
        if let Some(item) = sets.iter().rev().find_map(|s| s.field(key).duplicate()) {
            result.replace(key, item);
        }
    }
    for key in [c"fmt", c"fmt2"] {
        result.replace_object(key);
        let mut format = result.field(key);
        for set in sets {
            format.merge_from(set.field(key));
        }
    }
    if result.view().text(c"arrow").is_empty() {
        result.set_text(c"arrow", c"tick");
    }
    style
}

fn linear_feet(d: PlanRef<'_>, style: PlanRef<'_>, u: V, normal: V, feet: &mut [DimFoot]) -> usize {
    let line = dot(d.point(c"a"), normal) + d.num(c"offset");
    for (i, f) in feet.iter_mut().enumerate() {
        f.index = i as i32;
        f.p = dimension_point(d, f.index);
        f.s = dot(f.p, u);
        f.foot = add(mul(u, f.s), mul(normal, line));
    }
    crt_sort(feet, |a, b| {
        compare_measure(a.s, b.s).then_with(|| a.index.cmp(&b.index))
    });
    let mut used = 0;
    for i in 0..feet.len() {
        let f = feet[i];
        if used > 0 && (f.s - feet[used - 1].s).abs() < 0.001 {
            let prev = &mut feet[used - 1];
            if dist(f.p, f.foot) < dist(prev.p, prev.foot) {
                *prev = f;
            }
        } else {
            feet[used] = f;
            used += 1;
        }
    }
    let exts = d.field(c"exts");
    let default_gap = style.number(c"extGap", 3.0);
    let default_over = style.number(c"extOver", 3.0);
    let toward = if style.is(c"extMode", c"toward") {
        style.num(c"extToward")
    } else {
        0.0
    };
    for f in &mut feet[..used] {
        let e = exts.at(f.index);
        let gap = e.number(c"gap", default_gap);
        let over = e.number(c"over", default_over);
        let dd = line - dot(f.p, normal);
        f.center = e.flag(c"center");
        if dd.abs() <= gap + 0.25 && !f.center {
            continue;
        }
        let dir = mul(normal, if dd < 0.0 { -1.0 } else { 1.0 });
        f.start = if toward > 0.0 && dd.abs() - gap > toward {
            sub(f.foot, mul(dir, toward))
        } else {
            add(f.p, mul(dir, gap))
        };
        f.end = add(f.foot, mul(dir, over));
        f.extension = true;
    }
    used
}

fn snap_dist(value: f64, step: f64) -> f64 {
    return if step > 0.0f64 {
        (floor(value / step + 0.5f64) * step)
    } else {
        value
    };
}

/// Own the exact set of extension lines, text runs and style values used
/// by the drawing, bounds, hit-test and editing passes.
#[derive(Default)]
pub(crate) struct DimensionLayout {
    pub(crate) feet: Vec<DimFoot>,
    pub(crate) texts: Vec<DimText>,
    pub(crate) u: V,
    pub(crate) normal: V,
    pub(crate) center: V,
    pub(crate) total: f64,
    pub(crate) angle: f64,
    pub(crate) radius: f64,
    pub(crate) start: f64,
    pub(crate) sweep: f64,
    pub(crate) size: f64,
    pub(crate) mark: f64,
    pub(crate) angular: bool,
    pub(crate) running: bool,
    style: Option<json::Owned>,
}

impl DimensionLayout {
    pub(crate) fn style(&self) -> PlanRef<'_> {
        self.style
            .as_ref()
            .map_or(PlanRef::empty(), json::Owned::view)
    }

    pub(crate) fn new(lib: PlanRef<'_>, plan: PlanRef<'_>, dim: PlanRef<'_>) -> Self {
        let count = dimension_count(dim);
        if !(2..=DIM_MAX_POINTS).contains(&count)
            || dim.field(c"a").is_null()
            || dim.field(c"b").is_null()
        {
            return Self::default();
        }
        let style = resolved_style(lib, plan, dim);
        let settings = style.view();
        let angular = dim.is(c"kind", c"angular");
        let size = clamp(settings.number(c"textSize", 6.), 0.05, 10000.);
        let mut mark = settings.num(c"arrowSize");
        if mark <= 0. {
            mark = size
                * if settings.is(c"arrow", c"tick") {
                    1.
                } else {
                    0.75
                };
        }
        let mut layout = Self {
            angular,
            running: !angular && dim.flag(c"running"),
            size,
            mark,
            ..Self::default()
        };
        if angular {
            layout.arc(plan, dim, settings);
        } else {
            layout.u = dimension_axis(dim);
            layout.normal = perp(layout.u);
            layout.angle = upright(atan2(layout.u.y, layout.u.x));
            layout.feet.resize(count as usize, DimFoot::default());
            let n = linear_feet(dim, settings, layout.u, layout.normal, &mut layout.feet);
            layout.feet.truncate(n);
            if n >= 2 {
                layout.labels(plan, dim, settings);
            }
        }
        layout.style = Some(style);
        layout
    }

    fn arc(&mut self, plan: PlanRef<'_>, dim: PlanRef<'_>, style: PlanRef<'_>) {
        let c = dim.point(c"c");
        let a = sub(dim.point(c"a"), c);
        let b = sub(dim.point(c"b"), c);
        let start = atan2(a.y, a.x);
        let mut delta = atan2(cross(a, b), dot(a, b));
        if delta <= -std::f64::consts::PI {
            delta += 2. * std::f64::consts::PI;
        }
        let mut radius = fabs(dim.num(c"offset"));
        if radius == 0. {
            radius = fmin(length(a), length(b)) * 0.6;
        }
        radius = if radius != 0. { fmax(1., radius) } else { 24. };
        self.center = c;
        self.radius = radius;
        self.start = start;
        self.sweep = delta;
        self.angle = upright(start + delta * 0.5 + std::f64::consts::PI / 2.);
        self.u = rotate(v(1., 0.), self.angle);
        self.normal = perp(self.u);
        self.total = fabs(delta) * 180. / std::f64::consts::PI;
        let gap = style.number(c"extGap", 3.);
        for i in 0..2 {
            let u = rotate(v(1., 0.), start + f64::from(i) * delta);
            let mut foot = DimFoot {
                index: i,
                p: dimension_point(dim, i),
                foot: add(c, mul(u, radius)),
                dir: mul(perp(u), if (delta > 0.) == (i != 0) { 1. } else { -1. }),
                ..Default::default()
            };
            if dist(c, foot.p) + gap < radius {
                foot.extension = true;
                foot.start = add(foot.p, mul(u, gap));
                foot.end = add(foot.foot, mul(u, style.number(c"extOver", 3.)));
            }
            self.feet.push(foot);
        }
        let home = add(
            c,
            rotate(v(radius + self.size * 0.9, 0.), start + delta * 0.5),
        );
        let mut text = DimText {
            to: 1,
            angle: self.angle,
            value: self.total,
            raw: self.total,
            center: home,
            home,
            a: self.feet[0].foot,
            b: self.feet[1].foot,
            ..Default::default()
        };
        label_dimension(plan, style, dim, PlanRef::empty(), true, &mut text);
        self.texts.push(text);
    }

    fn labels(&mut self, plan: PlanRef<'_>, dim: PlanRef<'_>, style: PlanRef<'_>) {
        let exts = dim.field(c"exts");
        let anchors = dim.field(c"anchors");
        let by_distance = style.is(c"rounding", c"distance");
        let dual = style.field(c"fmt2").flag(c"on");
        let below = style.is(c"textPos", c"below");
        let centered = style.is(c"textPos", c"centered");
        let direction = if below { -1. } else { 1. };
        let step = DimensionFormat::resolve(plan, style.field(c"fmt")).step();
        let size = self.size;
        let mut last = 0.;
        let mut lo = 0.;
        let mut hi = 0.;
        let mut tier = 0;
        let up = rotate(v(0., -1.), self.angle);
        let Some(first) = self.feet.first() else {
            return;
        };
        self.texts
            .reserve((self.feet.len() - 1) * if dual { 2 } else { 1 });
        for (k, pair) in self.feet.windows(2).enumerate() {
            let (a, b) = (&pair[0], &pair[1]);
            let raw = b.s - a.s;
            let grid = snap_dist(b.s - first.s, step);
            let shown = if by_distance {
                snap_dist(raw, step)
            } else {
                fmax(0., grid - last)
            };
            last = grid;
            self.total += shown;
            let start = if self.running { first } else { a };
            let index = if self.running { b.index } else { a.index };
            let ext = exts.at(index);
            let seg = ext.field(c"seg");
            if seg.flag(c"blank")
                || (!self.running
                    && !dim.option(c"wallWidths", true)
                    && width_pair(anchors.at(a.index), anchors.at(b.index)))
            {
                continue;
            }
            let mut text = DimText {
                from: start.index,
                to: b.index,
                seg: index,
                a: start.foot,
                b: b.foot,
                value: if self.running { self.total } else { shown },
                raw: if self.running { b.s - first.s } else { raw },
                angle: seg.number(c"angle", self.angle),
                ..Default::default()
            };
            label_dimension(plan, style, dim, seg, false, &mut text);
            let mut second = (dual && !seg.flag(c"suppress")).then(|| {
                let mut other = DimText {
                    secondary: true,
                    ..text
                };
                label_dimension(plan, style, dim, PlanRef::empty(), false, &mut other);
                other
            });
            let width = fmax(
                text.width(size),
                second.as_ref().map_or(0., |t| t.width(size)),
            );
            let mut shift = v(seg.num(c"dx"), seg.num(c"dy"));
            let mid = if self.running {
                b.foot
            } else {
                mul(add(a.foot, b.foot), 0.5)
            };
            let manual = !seg.field(c"dx").is_null() || !seg.field(c"dy").is_null();
            if !self.running && !manual && width + size * 0.6 > raw {
                if k == 0 || k == self.feet.len() - 2 {
                    let sign = if k == 0 { -1. } else { 1. };
                    shift = mul(self.u, sign * (raw * 0.5 + width * 0.5 + size * 0.9));
                } else {
                    let center = dot(mid, self.u);
                    let half = width * 0.5 + size * 0.3;
                    tier = if tier != 0 && center - half < hi && center + half > lo {
                        tier + 1
                    } else {
                        1
                    };
                    lo = center - half;
                    hi = center + half;
                    shift = mul(
                        up,
                        direction
                            * (size * 1.35 * f64::from(tier) + if dual { size * 1.3 } else { 0. }),
                    );
                    text.leader = !style.is(c"leader", c"none");
                    text.line_start = add(mid, mul(up, direction * size * 0.15));
                    text.line_end = add(
                        mid,
                        mul(up, direction * size * (0.6 + 1.35 * f64::from(tier - 1))),
                    );
                }
            } else if !self.running
                && manual
                && length(shift) > size * 1.6
                && !style.is(c"leader", c"none")
            {
                text.leader = true;
                text.line_start = mid;
                text.line_end = add(mid, mul(unit(shift), length(shift) - size * 0.9));
            }
            let lift = if self.running {
                direction * (ext.number(c"over", style.number(c"extOver", 3.)) + 0.9 * size)
            } else if below {
                -0.9 * size
            } else if centered && second.is_none() {
                0.
            } else {
                0.9 * size
            };
            text.home = add(mid, mul(up, lift));
            text.center = add(text.home, shift);
            self.texts.push(text);
            if let Some(mut other) = second.take() {
                let lift = if below {
                    lift - 1.3 * size
                } else if self.running {
                    -lift
                } else {
                    -0.9 * size
                };
                other.home = add(mid, mul(up, lift));
                other.center = add(other.home, shift);
                self.texts.push(other);
            }
        }
    }

    pub(crate) fn bounds(&self) -> Bounds {
        let mut bounds = Bounds::default();
        for f in &self.feet {
            grow(&mut bounds, f.p);
            grow(&mut bounds, f.foot);
            if f.extension {
                grow(&mut bounds, f.start);
                grow(&mut bounds, f.end);
            }
        }
        if self.angular {
            for i in 0..=32 {
                grow(
                    &mut bounds,
                    add(
                        self.center,
                        rotate(
                            v(self.radius, 0.),
                            self.start + self.sweep * f64::from(i) / 32.,
                        ),
                    ),
                );
            }
        }
        for text in &self.texts {
            let half = text.width(self.size) * 0.5;
            for y in [self.size * 0.6, -self.size * 0.6] {
                for x in [-half, half] {
                    grow(&mut bounds, add(text.center, rotate(v(x, y), text.angle)));
                }
            }
        }
        bounds
    }

    /// Only native consumers receive CRT arrays. Ownership transfers to
    /// free_dim_layout together with the independent style tree.
    fn into_native(self) -> DimLayout {
        DimLayout {
            n: self.feet.len() as i32,
            labels: self.texts.len() as i32,
            feet: json::crt_copy(&self.feet),
            texts: json::crt_copy(&self.texts),
            u: self.u,
            normal: self.normal,
            center: self.center,
            total: self.total,
            angle: self.angle,
            radius: self.radius,
            start: self.start,
            sweep: self.sweep,
            size: self.size,
            mark: self.mark,
            style: self.style.map_or(null_mut(), json::Owned::into_raw),
            angular: self.angular,
            running: self.running,
        }
    }
}

/// # Safety
/// The editor or render thread lends its current catalog and both input
/// trees until all geometry and style values have been copied.
#[no_mangle]
pub unsafe extern "C" fn dim_layout(p: *mut Json, d: *mut Json) -> DimLayout {
    let layout = unsafe {
        DimensionLayout::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(d),
        )
    };
    layout.into_native()
}

/// # Safety
/// The optional pointer must exclusively own an initialized native layout
/// returned by dim_layout or a previously cleared layout.
#[no_mangle]
pub unsafe extern "C" fn free_dim_layout(layout: *mut DimLayout) {
    let Some(out) = (unsafe { layout.as_mut() }) else {
        return;
    };
    let data = std::mem::take(out);
    // SAFETY: the arrays use CRT storage and the style is a detached tree.
    unsafe {
        free(data.feet.cast());
        free(data.texts.cast());
        drop(data.style);
    }
}

/// # Safety
/// The catalog and both input trees must be readable during measurement.
#[no_mangle]
pub unsafe extern "C" fn dim_bounds(p: *mut Json, d: *mut Json) -> Bounds {
    unsafe {
        DimensionLayout::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(d),
        )
    }
    .bounds()
}

#[cfg(test)]
mod point_tests {
    use super::*;
    #[test]
    fn dimension_geometry_and_overrides_outlive_the_source() {
        let layout = {
            let d = json::Owned::from_bytes(
                br#"{
                "kind":"horizontal","a":{"x":0},"b":{"x":120},"offset":10,
                "mid":[{"x":35},{"x":35.00001}],"textOverride":"  [<>]  ",
                "fmt":{"units":"in"},"fmt2":{"units":"mm","on":true},
                "exts":[{"seg":{"lead":"  MIN ","trail":" CLR "}}]
            }"#,
            )
            .unwrap();
            DimensionLayout::new(PlanRef::empty(), PlanRef::empty(), d.view())
        };
        assert_eq!(layout.feet.len(), 3);
        assert_eq!(layout.texts.len(), 4);
        assert_eq!(layout.texts[0].caption(), c"MIN [35\"] CLR");
        assert_eq!(layout.texts[1].caption(), c"889 mm");
        assert!(layout.texts[1].secondary);
        assert_eq!(layout.total, 120.);
        assert!(layout.bounds().valid);
        assert!(layout.style().is(c"arrow", c"tick"));
    }

    #[test]
    fn dimension_label_truncation_keeps_measurements_whole() {
        let marked = b"124 mm";
        let mut template = vec![b'x'; 508];
        template.extend_from_slice(b"<>");
        assert_eq!(override_text(&template, marked), vec![b'x'; 508]);
        let mut base = vec![b'a'; 510];
        base.extend_from_slice("🌐".as_bytes());
        assert_eq!(label_part(&base).len(), 510);
        assert_eq!(label_part(b"\t \r\x0b  \x0cTitle\n "), b"Title");
        assert!(override_text(&b"<>".repeat(255), marked).len() <= LABEL_BYTES);
    }

    #[test]
    fn dimension_layout_bounds_the_geometry_and_releases_transferred_buffers() {
        let mut d = json::Owned::from_bytes(br#"{"a":{"x":0},"b":{"x":42},"mid":[]}"#).unwrap();
        let mut mid = d.edit().into_field(c"mid");
        for i in 0..DIM_MAX_POINTS - 1 {
            mid.append_owned(owned_point(v(f64::from(i), 0.)));
        }
        let layout = DimensionLayout::new(PlanRef::empty(), PlanRef::empty(), d.view());
        assert!(layout.feet.is_empty() && layout.texts.is_empty() && layout.style().is_null());
        d.edit().unset(c"mid");
        let layout = DimensionLayout::new(PlanRef::empty(), PlanRef::empty(), d.view());
        let mut native = layout.into_native();
        assert_eq!((native.n, native.labels), (2, 1));
        assert!(!native.style.is_null() && !native.feet.is_null() && !native.texts.is_null());
        // SAFETY: this test exclusively owns the exported layout. The
        // second call must operate on the cleared descriptor.
        unsafe {
            free_dim_layout(&mut native);
            free_dim_layout(&mut native);
        }
        assert!(native.style.is_null() && native.feet.is_null() && native.texts.is_null());
        assert_eq!((native.n, native.labels), (0, 0));
    }

    #[test]
    fn dimension_fractions_keep_the_original_feet_and_zero_rules() {
        let mut fmt =
            json::Owned::from_bytes(br#"{"units":"ft-in","fraction":16,"leadingZeros":true}"#)
                .unwrap();
        let plan = PlanRef::empty();
        assert_eq!(dimension_text(plan, fmt.view(), 0.375), "0'-3/8\"");
        assert_eq!(dimension_text(plan, fmt.view(), -12.0), "-1'-0\"");
        fmt.edit().set_flag(c"trailingZeros", false);
        assert_eq!(dimension_text(plan, fmt.view(), -12.0), "-1'");
        fmt.edit().set_flag(c"asInches", true);
        assert_eq!(dimension_text(plan, fmt.view(), 12.0), "12\"");
        assert_eq!(dimension_text(plan, fmt.view(), 12.03125), "1'-1/16\"");
        fmt.edit().set_flag(c"indicators", false);
        assert_eq!(dimension_text(plan, fmt.view(), 15.5), "1-3 1/2");
    }

    #[test]
    fn dimension_units_round_before_trimming_or_appending_indicators() {
        let plan =
            json::Owned::from_bytes(br#"{"settings":{"unitDisplay":{"units":"cm","decimals":2}}}"#)
                .unwrap();
        let mut fmt =
            json::Owned::from_bytes(br#"{"units":"ft","decimals":1,"trailingZeros":false}"#)
                .unwrap();
        assert_eq!(dimension_text(plan.view(), fmt.view(), 30.), "2.5'");
        assert_eq!(dimension_text(plan.view(), fmt.view(), 120.), "10'");
        fmt.edit().set_text(c"units", c"mm");
        assert_eq!(dimension_text(plan.view(), fmt.view(), 1.), "25.4 mm");
        fmt.edit().set_text(c"units", c"default");
        assert_eq!(
            dimension_text(plan.view(), fmt.view(), 1.),
            plan_length_text(plan.view(), 1.)
        );
        assert_eq!(
            DimensionFormat::resolve(plan.view(), fmt.view()).step(),
            1. / (2.54 * 100.)
        );
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e8 + 1.,
            -1e8 - 1.,
        ] {
            assert_eq!(dimension_text(plan.view(), fmt.view(), value), "?");
        }
        for unit in [c"mm", c"ft-in", c"in", c"m", c"cm", c"ft"] {
            fmt.edit().set_text(c"units", unit);
            fmt.edit().set_number(c"decimals", 8.);
            assert!(dimension_text(plan.view(), fmt.view(), -1e8).len() < 64);
        }
    }

    #[test]
    fn inserting_a_middle_point_keeps_the_last_anchor_and_extension_together() {
        let mut d = json::Owned::from_bytes(
            br#"{"a":{"x":0,"y":0},"b":{"x":20,"y":0},
            "anchors":[{"id":"left"},{"id":"right"}],"exts":[null,{"center":true}]}"#,
        )
        .unwrap();
        let last = d.view().field(c"anchors").at(1).as_ptr();
        let anchor = json::Owned::from_bytes(br#"{"id":"middle"}"#);
        assert_eq!(
            insert_dimension_point(&mut d.edit(), v(10., 0.), anchor),
            Some(1)
        );
        assert_eq!(dimension_count(d.view()), 3);
        assert_eq!(d.view().field(c"anchors").at(1).id(), c"middle");
        assert_eq!(d.view().field(c"anchors").at(2).as_ptr(), last);
        assert_eq!(d.view().field(c"exts").at(1).kind(), NIL);
        assert!(d.view().field(c"exts").at(2).flag(c"center"));
        assert!(remove_dimension_position(&mut d.edit(), 1));
        assert_eq!(d.view().field(c"anchors").at(1).as_ptr(), last);
        assert!(d.view().field(c"exts").at(1).flag(c"center"));
        set_dimension_option(&mut d.edit(), c"exts", 1, None);
        assert!(d.view().field(c"exts").is_null());
    }

    #[test]
    fn invalid_indices_and_angular_edits_leave_the_drawing_unchanged() {
        let mut d =
            json::Owned::from_bytes(br#"{"kind":"angular","anchors":[{},null,{}]}"#).unwrap();
        let before = d.view().stamp(0);
        assert_eq!(
            insert_dimension_point(&mut d.edit(), v(1., 2.), Some(json::Owned::empty_object())),
            None
        );
        for i in [-1, 3, i32::MAX] {
            set_dimension_option(
                &mut d.edit(),
                c"anchors",
                i,
                Some(json::Owned::empty_object()),
            );
        }
        assert_eq!(d.view().stamp(0), before);
        let mut bad = json::Owned::from_bytes(br#"{"mid":{},"exts":true}"#).unwrap();
        assert_eq!(
            insert_dimension_point(&mut bad.edit(), v(1., 2.), None),
            None
        );
        dimension_extension(&mut bad.edit(), 0).set_flag(c"center", true);
        assert_eq!(bad.view().field(c"exts").count(), 2);
        assert!(bad.view().field(c"exts").at(0).flag(c"center"));
    }

    #[test]
    fn removing_the_first_point_preserves_the_dimension_line_and_slots() {
        let source=br#"{"a":{"x":20,"y":5,"custom":1},"b":{"x":0,"y":5},"offset":3,"mid":[{"x":10,"y":6}],"anchors":[null,{"k":"wpt"},null],"exts":[{},null,null]}"#;
        // SAFETY: this is a private editable tree. All views end before release.
        unsafe {
            let p = parse(source.as_ptr().cast_mut().cast(), source.len());
            assert!(!p.is_null());
            assert!(!dim_remove(p, 3));
            assert!(dim_remove(p, 0));
            assert!(!dim_remove(p, 0));
            let d = PlanRef::from_raw(p);
            assert_eq!(d.num(c"offset"), -4.);
            assert_eq!(d.field(c"a").num(c"custom"), 1.);
            assert_eq!(d.point(c"a").x, 10.);
            assert!(d.field(c"anchors").at(0).is(c"k", c"wpt"));
            assert!(d.field(c"mid").is_null() && d.field(c"exts").is_null());
            drop(p);
        }
    }
}
