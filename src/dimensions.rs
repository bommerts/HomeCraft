use crate::*;
/* Matching array slots refer to the same measured feature, even when the display is sorted. */

fn point_count(d: PlanRef<'_>) -> i32 {
    if d.is(c"kind", c"angular") {
        3
    } else {
        2 + d.field(c"mid").count()
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_count(d: *mut Json) -> i32 {
    point_count(PlanRef::from_raw(d))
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
    if i == point_count(d) - 1 {
        Position::Named(c"b")
    } else {
        Position::Middle(i.saturating_sub(1))
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_point(d: *mut Json, i: i32) -> V {
    dimension_point(PlanRef::from_raw(d), i)
}

fn dimension_point(d: PlanRef<'_>, i: i32) -> V {
    match position(d, i) {
        Position::Named(key) => d.point(key),
        Position::Middle(index) => d.field(c"mid").at(index).xy(),
    }
}

fn set_position(d: &mut PlanEdit<'_>, i: i32, p: V) {
    if !(0..point_count(d.view())).contains(&i) {
        return;
    }
    match position(d.view(), i) {
        Position::Named(key) => d.set_point(key, p),
        Position::Middle(index) => d.field(c"mid").at(index).set_xy(p),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_set_point(d: *mut Json, i: i32, p: V) {
    set_position(&mut PlanEdit::from_raw(d), i, p)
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
    let count = point_count(d.view());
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

fn fix_axis(d: &mut PlanEdit<'_>) {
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
    fix_axis(&mut PlanEdit::from_raw(d))
}

pub(crate) fn insert_dimension_point(
    d: &mut PlanEdit<'_>,
    q: V,
    mut anchor: Option<json::Owned>,
) -> Option<i32> {
    let n = point_count(d.view());
    if n >= DIM_MAX_POINTS
        || d.view().kind() != OBJECT
        || d.view().is(c"kind", c"angular")
        || !matches!(d.view().field(c"mid").kind(), NIL | ARRAY)
    {
        return None;
    }
    fix_axis(d);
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

fn remove_position(d: &mut PlanEdit<'_>, index: i32) -> bool {
    let n = point_count(d.view());
    if n <= 2 || !(0..n).contains(&index) || d.view().is(c"kind", c"angular") {
        return false;
    }
    fix_axis(d);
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
    remove_position(&mut PlanEdit::from_raw(d), index)
}

#[no_mangle]
pub unsafe extern "C" fn dim_layer(p: *mut Json, d: *mut Json) -> *mut i8 {
    if (*text(d, c"layer".as_ptr().cast_mut())) != 0 {
        return text(d, c"layer".as_ptr().cast_mut());
    }
    if flag(d, c"auto".as_ptr().cast_mut()) {
        return c"dimensions-auto".as_ptr().cast_mut();
    }
    let layer: *mut i8 = text(
        get(settings(p), c"dimStyle".as_ptr().cast_mut()),
        c"layer".as_ptr().cast_mut(),
    );
    return if (*layer as i32) != 0 {
        layer
    } else {
        c"dimensions".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn dim_defaults(p: *mut Json) -> *mut Json {
    let base: *mut Json = property(scene_library().data, c"annotation.dims".as_ptr().cast_mut());
    let s: *mut Json = if !base.is_null() {
        copy(base)
    } else {
        node(OBJECT)
    };
    merge_fields(s, get(settings(p), c"dimStyle".as_ptr().cast_mut()));
    return s;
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

unsafe fn trim_copy(out: *mut i8, mut src: *mut i8, cap: usize) -> usize {
    while isspace((*src as u8) as i32) != 0 {
        src = src.add(1);
    }
    let mut n: usize = strlen(src);
    if n >= cap {
        n = cap - 1usize;
        while n != 0 && (((*src.offset(n as isize) as u8) as i32) & 192) == 128 {
            n -= 1;
        }
    }
    while n != 0 && isspace((*src.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        n -= 1;
    }
    memcpy(out as *mut c_void, src as *mut c_void, n);
    (*out.offset(n as isize)) = 0 as i8;
    return n;
}

unsafe fn dim_label(
    p: *mut Json,
    l: *mut DimLayout,
    d: *mut Json,
    seg: *mut Json,
    t: *mut DimText,
) {
    let cfg: *mut Json = (*l).style;
    let fmt: *mut Json = get(
        cfg,
        if ((*t).secondary as i32) != 0 {
            c"fmt2".as_ptr().cast_mut()
        } else {
            c"fmt".as_ptr().cast_mut()
        },
    );
    let mut val: [i8; 64] = [0; 64];
    let mut marked: [i8; 72] = [0; 72];
    let mut label: [i8; 512] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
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
        0, 0,
    ];
    let mut lead: [i8; 512] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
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
        0, 0,
    ];
    let mut trail: [i8; 512] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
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
        0, 0,
    ];
    let mut src: [i8; 512] = [0; 512];
    if (*l).angular {
        let places: i32 = clamp(
            round(number(fmt, c"angleDecimals".as_ptr().cast_mut(), 1.0f64)),
            0.0f64,
            8.0f64,
        ) as i32;
        let k: f64 = pow(10.0f64, places as f64);
        let angle: f64 = round((*t).value * k) / k;
        snprintf(
            &raw mut val as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.*f\xc2\xb0".as_ptr().cast_mut(),
            if angle == floor(angle) { 0 } else { places },
            angle,
        );
    } else {
        val = fixed_text(&dimension_value(
            PlanRef::from_raw(p),
            PlanRef::from_raw(fmt),
            (*t).value,
        ));
    }
    let rounded: bool =
        !(*l).angular && !(*t).secondary && fabs((*t).value - (*t).raw) >= 0.0001f64;
    snprintf(
        &raw mut marked as *mut i8,
        size_of::<[i8; 72]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        if (rounded as i32) != 0 && (flag(cfg, c"roundTilde".as_ptr().cast_mut()) as i32) != 0 {
            c"~".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut val as *mut i8,
        if (rounded as i32) != 0 && (flag(cfg, c"roundPlus".as_ptr().cast_mut()) as i32) != 0 {
            (if (*t).raw > (*t).value {
                c"+".as_ptr().cast_mut()
            } else {
                c"-".as_ptr().cast_mut()
            })
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    if (*t).secondary {
        strcpy(
            &raw mut (*t).value_text as *mut i8,
            &raw mut marked as *mut i8,
        );
        return;
    }
    if !flag(seg, c"suppress".as_ptr().cast_mut()) {
        if (trim_copy(
            &raw mut src as *mut i8,
            text(d, c"textOverride".as_ptr().cast_mut()),
            size_of::<[i8; 512]>(),
        ) != 0)
        {
            let mut n: usize = 0usize;
            {
                let mut q: *mut i8 = &raw mut src as *mut i8;
                'cycle1: while ((*q as i32) != 0 && n + 1usize < size_of::<[i8; 512]>()) {
                    {
                        if (*q.offset(0isize) as i32) == 60 && (*q.offset(1isize) as i32) == 62 {
                            let len: usize = strlen(&raw mut marked as *mut i8);
                            if n + len >= size_of::<[i8; 512]>() {
                                break 'cycle1;
                            }
                            memcpy(
                                (&raw mut label as *mut i8).offset(n as isize) as *mut c_void,
                                (&raw mut marked as *mut i8) as *mut c_void,
                                len,
                            );
                            n += len;
                            q = q.add(1);
                        } else {
                            label[{
                                let old = n;
                                n += 1;
                                old
                            } as usize] = *q;
                        }
                    }
                    q = q.add(1);
                }
            }
            label[n as usize] = 0 as i8;
        } else {
            strcpy(&raw mut label as *mut i8, &raw mut marked as *mut i8);
        }
    }
    trim_copy(
        &raw mut lead as *mut i8,
        text(seg, c"lead".as_ptr().cast_mut()),
        size_of::<[i8; 512]>(),
    );
    trim_copy(
        &raw mut trail as *mut i8,
        text(seg, c"trail".as_ptr().cast_mut()),
        size_of::<[i8; 512]>(),
    );
    let mut text0: [i8; 1540] = [0; 1540];
    snprintf(
        &raw mut text0 as *mut i8,
        size_of::<[i8; 1540]>(),
        c"%s%s%s%s%s".as_ptr().cast_mut(),
        &raw mut lead as *mut i8,
        if (*(&raw mut lead as *mut i8) as i32) != 0 && (*(&raw mut label as *mut i8) as i32) != 0 {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut label as *mut i8,
        if ((*(&raw mut lead as *mut i8) as i32) != 0 || (*(&raw mut label as *mut i8) as i32) != 0)
            && (*(&raw mut trail as *mut i8) as i32) != 0
        {
            c" ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut trail as *mut i8,
    );
    trim_copy(
        &raw mut (*t).value_text as *mut i8,
        &raw mut text0 as *mut i8,
        size_of::<[i8; 512]>(),
    );
}

unsafe fn width_pair(a: *mut Json, b: *mut Json) -> bool {
    return (*text(a, c"w".as_ptr().cast_mut()) as i32) != 0
        && (is(
            b,
            c"w".as_ptr().cast_mut(),
            text(a, c"w".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && num(a, c"side".as_ptr().cast_mut()) != 0.0f64
        && num(a, c"side".as_ptr().cast_mut()) == (-num(b, c"side".as_ptr().cast_mut()));
}

unsafe fn label_width(s: *mut i8, size: f64) -> f64 {
    let n: i32 = MultiByteToWideChar(65001u32, 0u32, s, -1i32, null_mut::<u16>(), 0);
    return ((if n > 1 { (n - 1) } else { 0 }) as f64) * size * 0.6f64;
}

unsafe fn dim_arc(p: *mut Json, d: *mut Json, l: *mut DimLayout) {
    let c: V = pt(d, c"c".as_ptr().cast_mut());
    let a: V = sub(pt(d, c"a".as_ptr().cast_mut()), c);
    let b: V = sub(pt(d, c"b".as_ptr().cast_mut()), c);
    let start: f64 = atan2(a.y, a.x);
    let mut delta: f64 = atan2(cross(a, b), dot(a, b));
    if delta <= (-3.141592653589793f64) {
        delta += 2.0f64 * 3.141592653589793f64;
    }
    let mut r: f64 = fabs(num(d, c"offset".as_ptr().cast_mut()));
    if r == 0.0 {
        r = fmin(length(a), length(b)) * 0.6f64;
    }
    r = if r != 0.0 { fmax(1.0f64, r) } else { 24.0f64 };
    (*l).center = c;
    (*l).radius = r;
    (*l).start = start;
    (*l).sweep = delta;
    (*l).n = 2;
    (*l).angle = upright(start + delta * 0.5f64 + 3.141592653589793f64 / 2.0f64);
    (*l).u = rotate(v(1.0f64, 0.0f64), (*l).angle);
    (*l).normal = perp((*l).u);
    (*l).total = (fabs(delta) * 180.0f64) / 3.141592653589793f64;
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let f: *mut DimFoot = (*l).feet.offset(i as isize);
                let u: V = rotate(v(1.0f64, 0.0f64), start + (i as f64) * delta);
                (*f).index = i;
                (*f).p = dim_point(d, i);
                (*f).foot = add(c, mul(u, r));
                (*f).dir = mul(
                    perp(u),
                    (if ((delta > 0.0f64) as i32) == ((i != 0) as i32) {
                        1
                    } else {
                        (-1i32)
                    }) as f64,
                );
                let gap: f64 = number((*l).style, c"extGap".as_ptr().cast_mut(), 3.0f64);
                if dist(c, (*f).p) + gap < r {
                    (*f).extension = true;
                    (*f).start = add((*f).p, mul(u, gap));
                    (*f).end = add(
                        (*f).foot,
                        mul(
                            u,
                            number((*l).style, c"extOver".as_ptr().cast_mut(), 3.0f64),
                        ),
                    );
                }
            }
            i += 1;
        }
    }
    let t: *mut DimText = (*l).texts;
    (*l).labels = 1;
    (*t).to = 1;
    (*t).angle = (*l).angle;
    (*t).value = {
        let value = (*l).total;
        (*t).raw = value;
        value
    };
    (*t).home = {
        let value = add(
            c,
            rotate(v(r + (*l).size * 0.9f64, 0.0f64), start + delta * 0.5f64),
        );
        (*t).center = value;
        value
    };
    (*t).a = (*(*l).feet.offset(0isize)).foot;
    (*t).b = (*(*l).feet.offset(1isize)).foot;
    dim_label(p, l, d, null_mut::<Json>(), t);
}

/* Use plan defaults, then the local overrides. Keep locate settings out of the rendering loop. */

unsafe fn resolved_style(p: *mut Json, d: *mut Json) -> *mut Json {
    let s: *mut Json = node(OBJECT);
    let mut sets: [*mut Json; 3] = [
        property(scene_library().data, c"annotation.dims".as_ptr().cast_mut()),
        get(settings(p), c"dimStyle".as_ptr().cast_mut()),
        d,
    ];
    const KEYS: [*mut i8; 21] = [
        c"textSize".as_ptr().cast_mut(),
        c"textPos".as_ptr().cast_mut(),
        c"arrow".as_ptr().cast_mut(),
        c"arrowSize".as_ptr().cast_mut(),
        c"extGap".as_ptr().cast_mut(),
        c"extOver".as_ptr().cast_mut(),
        c"extMode".as_ptr().cast_mut(),
        c"extToward".as_ptr().cast_mut(),
        c"color".as_ptr().cast_mut(),
        c"weight".as_ptr().cast_mut(),
        c"rounding".as_ptr().cast_mut(),
        c"roundPlus".as_ptr().cast_mut(),
        c"roundTilde".as_ptr().cast_mut(),
        c"leader".as_ptr().cast_mut(),
        c"leaderArrow".as_ptr().cast_mut(),
        c"centerOffset".as_ptr().cast_mut(),
        c"centerSameAngle".as_ptr().cast_mut(),
        c"textBold".as_ptr().cast_mut(),
        c"textItalic".as_ptr().cast_mut(),
        c"textColor".as_ptr().cast_mut(),
        c"textFill".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 21]>() / size_of::<*mut i8>()) as i32)) {
            {
                {
                    let mut i: i32 = 2;
                    'cycle2: while i >= 0 {
                        {
                            let e: *mut Json = get(sets[i as usize], KEYS[k as usize]);
                            if !e.is_null() {
                                put(s, KEYS[k as usize], copy(e));
                                break 'cycle2;
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"fmt2".as_ptr().cast_mut()
                } else {
                    c"fmt".as_ptr().cast_mut()
                };
                let fmt: *mut Json = put(s, key, node(OBJECT));
                {
                    let mut j: i32 = 0;
                    while j < 3 {
                        merge_fields(fmt, get(sets[j as usize], key));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (*text(s, c"arrow".as_ptr().cast_mut())) == 0 {
        setstr(s, c"arrow".as_ptr().cast_mut(), c"tick".as_ptr().cast_mut());
    }
    return s;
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

#[no_mangle]
pub unsafe extern "C" fn dim_layout(p: *mut Json, d: *mut Json) -> DimLayout {
    let mut l: DimLayout = DimLayout::default();
    let n: i32 = dim_count(d);
    if n < 2
        || n > DIM_MAX_POINTS
        || get(d, c"a".as_ptr().cast_mut()).is_null()
        || get(d, c"b".as_ptr().cast_mut()).is_null()
    {
        return l;
    }
    l.angular = is(
        d,
        c"kind".as_ptr().cast_mut(),
        c"angular".as_ptr().cast_mut(),
    );
    l.running = !l.angular && (flag(d, c"running".as_ptr().cast_mut()) as i32) != 0;
    l.feet = (calloc(n as usize, size_of::<DimFoot>()) as *mut DimFoot);
    l.texts = (calloc((2 * (n - 1)) as usize, size_of::<DimText>()) as *mut DimText);
    if l.feet.is_null() || l.texts.is_null() {
        free_dim_layout(&raw mut l);
        return l;
    }
    let s: *mut Json = {
        let value = resolved_style(p, d);
        l.style = value;
        value
    };
    let exts: *mut Json = get(d, c"exts".as_ptr().cast_mut());
    let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
    l.size = clamp(
        number(s, c"textSize".as_ptr().cast_mut(), 6.0f64),
        0.05f64,
        10000.0f64,
    );
    l.mark = num(s, c"arrowSize".as_ptr().cast_mut());
    if l.mark <= 0.0f64 {
        l.mark = l.size
            * (if (is(s, c"arrow".as_ptr().cast_mut(), c"tick".as_ptr().cast_mut()) as i32) != 0 {
                1.0f64
            } else {
                0.75f64
            });
    }
    if l.angular {
        dim_arc(p, d, &raw mut l);
        return l;
    }
    let view = PlanRef::from_raw(d);
    l.u = dimension_axis(view);
    l.normal = perp(l.u);
    l.angle = upright(atan2(l.u.y, l.u.x));
    // SAFETY: calloc above returned n zeroed, valid DimFoot values.
    let feet = std::slice::from_raw_parts_mut(l.feet, n as usize);
    l.n = linear_feet(view, PlanRef::from_raw(l.style), l.u, l.normal, feet) as i32;
    if l.n < 2 {
        return l;
    }
    let by_distance: bool = is(
        s,
        c"rounding".as_ptr().cast_mut(),
        c"distance".as_ptr().cast_mut(),
    );
    let dual: bool = flag(
        get(s, c"fmt2".as_ptr().cast_mut()),
        c"on".as_ptr().cast_mut(),
    );
    let below: bool = is(
        s,
        c"textPos".as_ptr().cast_mut(),
        c"below".as_ptr().cast_mut(),
    );
    let centered: bool = is(
        s,
        c"textPos".as_ptr().cast_mut(),
        c"centered".as_ptr().cast_mut(),
    );
    let step =
        DimensionFormat::resolve(PlanRef::from_raw(p), PlanRef::from_raw(s).field(c"fmt")).step();
    let size: f64 = l.size;
    let mut last: f64 = 0.0f64;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = 0.0f64;
    let mut tier: i32 = 0;
    let up: V = rotate(v(0.0f64, -1i32 as f64), l.angle);
    {
        let mut k: i32 = 0;
        'cycle1: while k + 1 < l.n {
            {
                let a: *mut DimFoot = l.feet.offset(k as isize);
                let b: *mut DimFoot = a.offset(1isize);
                let raw: f64 = (*b).s - (*a).s;
                let grid: f64 = snap_dist((*b).s - (*l.feet.offset(0isize)).s, step);
                let shown: f64 = if (by_distance as i32) != 0 {
                    snap_dist(raw, step)
                } else {
                    fmax(0.0f64, grid - last)
                };
                last = grid;
                l.total += shown;
                let start: i32 = if (l.running as i32) != 0 { 0 } else { k };
                let ix: i32 = if (l.running as i32) != 0 {
                    (*b).index
                } else {
                    (*a).index
                };
                let ext: *mut Json = at(exts, ix);
                let seg: *mut Json = get(ext, c"seg".as_ptr().cast_mut());
                if (flag(seg, c"blank".as_ptr().cast_mut()) as i32) != 0
                    || (!l.running
                        && !option(d, c"wallWidths".as_ptr().cast_mut(), true)
                        && (width_pair(at(anchors, (*a).index), at(anchors, (*b).index)) as i32)
                            != 0)
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut DimText = l.texts.offset(l.labels as isize);
                (*t).from = (*l.feet.offset(start as isize)).index;
                (*t).to = (*b).index;
                (*t).seg = ix;
                (*t).a = (*l.feet.offset(start as isize)).foot;
                (*t).b = (*b).foot;
                (*t).value = if (l.running as i32) != 0 {
                    l.total
                } else {
                    shown
                };
                (*t).raw = if (l.running as i32) != 0 {
                    ((*b).s - (*l.feet.offset(0isize)).s)
                } else {
                    raw
                };
                (*t).angle = number(seg, c"angle".as_ptr().cast_mut(), l.angle);
                dim_label(p, &raw mut l, d, seg, t);
                let two: bool = (dual as i32) != 0 && !flag(seg, c"suppress".as_ptr().cast_mut());
                if two {
                    (*t.offset(1isize)) = *t;
                    (*t.offset(1isize)).secondary = true;
                    dim_label(p, &raw mut l, d, null_mut::<Json>(), t.offset(1isize));
                }
                let width: f64 = fmax(
                    label_width(&raw mut (*t).value_text as *mut i8, size),
                    if (two as i32) != 0 {
                        label_width(&raw mut (*t.offset(1isize)).value_text as *mut i8, size)
                    } else {
                        0.0f64
                    },
                );
                let mut shift: V = v(
                    num(seg, c"dx".as_ptr().cast_mut()),
                    num(seg, c"dy".as_ptr().cast_mut()),
                );
                let mid: V = if (l.running as i32) != 0 {
                    (*b).foot
                } else {
                    mul(add((*a).foot, (*b).foot), 0.5f64)
                };
                let manual: bool = !get(seg, c"dx".as_ptr().cast_mut()).is_null()
                    || !get(seg, c"dy".as_ptr().cast_mut()).is_null();
                if !l.running && !manual && width + size * 0.6f64 > raw {
                    if k == 0 || k == l.n - 2 {
                        let sign: f64 = (if k == 0 { (-1i32) } else { 1 }) as f64;
                        shift = mul(l.u, sign * (raw * 0.5f64 + width * 0.5f64 + size * 0.9f64));
                    } else {
                        let center: f64 = dot(mid, l.u);
                        let half: f64 = width * 0.5f64 + size * 0.3f64;
                        tier = if tier != 0 && center - half < hi && center + half > lo {
                            (tier + 1)
                        } else {
                            1
                        };
                        lo = center - half;
                        hi = center + half;
                        shift = mul(
                            up,
                            ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                * (size * 1.35f64 * (tier as f64)
                                    + (if (dual as i32) != 0 {
                                        (size * 1.3f64)
                                    } else {
                                        0.0f64
                                    })),
                        );
                        (*t).leader = !is(
                            s,
                            c"leader".as_ptr().cast_mut(),
                            c"none".as_ptr().cast_mut(),
                        );
                        (*t).line_start = add(
                            mid,
                            mul(
                                up,
                                ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                    * size
                                    * 0.15f64,
                            ),
                        );
                        (*t).line_end = add(
                            mid,
                            mul(
                                up,
                                ((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                    * size
                                    * (0.6f64 + 1.35f64 * ((tier - 1) as f64)),
                            ),
                        );
                    }
                } else if !l.running
                    && (manual as i32) != 0
                    && length(shift) > size * 1.6f64
                    && !is(
                        s,
                        c"leader".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    )
                {
                    (*t).leader = true;
                    (*t).line_start = mid;
                    (*t).line_end = add(mid, mul(unit(shift), length(shift) - size * 0.9f64));
                }
                let lift: f64 = if (l.running as i32) != 0 {
                    (((if (below as i32) != 0 { (-1i32) } else { 1 }) as f64)
                        * (number(
                            ext,
                            c"over".as_ptr().cast_mut(),
                            number(s, c"extOver".as_ptr().cast_mut(), 3.0f64),
                        ) + 0.9f64 * size))
                } else {
                    (if (below as i32) != 0 {
                        ((-0.9f64) * size)
                    } else {
                        (if (centered as i32) != 0 && !two {
                            0.0f64
                        } else {
                            (0.9f64 * size)
                        })
                    })
                };
                (*t).home = add(mid, mul(up, lift));
                (*t).center = add((*t).home, shift);
                if two {
                    let second: f64 = if (below as i32) != 0 {
                        (lift - 1.3f64 * size)
                    } else {
                        (if (l.running as i32) != 0 {
                            (-lift)
                        } else {
                            ((-0.9f64) * size)
                        })
                    };
                    (*t.offset(1isize)).home = add(mid, mul(up, second));
                    (*t.offset(1isize)).center = add((*t.offset(1isize)).home, shift);
                }
                l.labels += if (two as i32) != 0 { 2 } else { 1 };
            }
            k += 1;
        }
    }
    return l;
}

#[no_mangle]
pub unsafe extern "C" fn free_dim_layout(l: *mut DimLayout) {
    free((*l).feet as *mut c_void);
    free((*l).texts as *mut c_void);
    drop((*l).style);
    (*l) = DimLayout::default();
}

#[no_mangle]
pub unsafe extern "C" fn dim_bounds(p: *mut Json, d: *mut Json) -> Bounds {
    let mut l: DimLayout = dim_layout(p, d);
    let mut b: Bounds = Bounds::default();
    {
        let mut i: i32 = 0;
        while i < l.n {
            {
                let f: *mut DimFoot = l.feet.offset(i as isize);
                include(&raw mut b, (*f).p);
                include(&raw mut b, (*f).foot);
                if (*f).extension {
                    include(&raw mut b, (*f).start);
                    include(&raw mut b, (*f).end);
                }
            }
            i += 1;
        }
    }
    if l.angular {
        {
            let mut i: i32 = 0;
            while i <= 32 {
                include(
                    &raw mut b,
                    add(
                        l.center,
                        rotate(
                            v(l.radius, 0.0f64),
                            l.start + (l.sweep * (i as f64)) / 32.0f64,
                        ),
                    ),
                );
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < l.labels {
            {
                let t: *mut DimText = l.texts.offset(i as isize);
                let w: f64 = label_width(&raw mut (*t).value_text as *mut i8, l.size) * 0.5f64;
                {
                    let mut j: i32 = 0;
                    while j < 4 {
                        include(
                            &raw mut b,
                            add(
                                (*t).center,
                                rotate(
                                    v(
                                        if (j % 2) != 0 { w } else { (-w) },
                                        if j < 2 {
                                            (l.size * 0.6f64)
                                        } else {
                                            ((-l.size) * 0.6f64)
                                        },
                                    ),
                                    (*t).angle,
                                ),
                            ),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_dim_layout(&raw mut l);
    return b;
}

#[cfg(test)]
mod point_tests {
    use super::*;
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
        assert_eq!(point_count(d.view()), 3);
        assert_eq!(d.view().field(c"anchors").at(1).id(), c"middle");
        assert_eq!(d.view().field(c"anchors").at(2).as_ptr(), last);
        assert_eq!(d.view().field(c"exts").at(1).kind(), NIL);
        assert!(d.view().field(c"exts").at(2).flag(c"center"));
        assert!(remove_position(&mut d.edit(), 1));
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
