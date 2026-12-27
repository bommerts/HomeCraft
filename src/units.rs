//! Measurement parsing and display. Lengths are stored in inches. The plan picks
//! the unit that people type and read.
use crate::{Json, PlanRef, StaticText, FEET, MM};
use std::{borrow::Cow, ffi::CStr};

const UNIT_NAMES: [&CStr; 5] = [c"ft-in", c"in", c"mm", c"cm", c"m"];

/// Read-only table of string pointers for the native host.
#[no_mangle]
static unit_names: [StaticText; 5] = [
    StaticText::new(UNIT_NAMES[0]),
    StaticText::new(UNIT_NAMES[1]),
    StaticText::new(UNIT_NAMES[2]),
    StaticText::new(UNIT_NAMES[3]),
    StaticText::new(UNIT_NAMES[4]),
];

pub(crate) fn unit_name(index: i32) -> &'static CStr {
    UNIT_NAMES.get(index as usize).copied().unwrap_or(c"?")
}

/// Discriminants match the C constants `FEET` through `METERS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    FeetInches,
    Inches,
    Millimeters,
    Centimeters,
    Meters,
}

impl Unit {
    const ALL: [Self; 5] = [
        Self::FeetInches,
        Self::Inches,
        Self::Millimeters,
        Self::Centimeters,
        Self::Meters,
    ];

    fn from_id(id: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(id).ok()?).copied()
    }

    fn from_name(name: &CStr) -> Option<Self> {
        let index = UNIT_NAMES.iter().position(|&known| known == name)?;
        Some(Self::ALL[index])
    }

    fn from_suffix(suffix: &str) -> Option<Self> {
        match suffix {
            "\"" | "in" | "inch" | "inches" => Some(Self::Inches),
            "mm" => Some(Self::Millimeters),
            "cm" => Some(Self::Centimeters),
            "m" => Some(Self::Meters),
            _ => None,
        }
    }

    /// How many of this unit make one inch. Feet and inches count in inches.
    fn per_inch(self) -> f64 {
        match self {
            Self::FeetInches | Self::Inches => 1.0,
            Self::Millimeters => 25.4,
            Self::Centimeters => 2.54,
            Self::Meters => 0.0254,
        }
    }
}

/// The characters `isspace` accepts. Rust's ASCII test leaves out vertical tab.
fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ')
}

fn skip_space(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

/// Lower the case, drop thousands separators and straighten typographic quotes.
/// Only ASCII can appear in a valid length, so reject everything else.
fn normalize(input: &str) -> Option<String> {
    const LIMIT: usize = 127;
    let mut out = String::with_capacity(input.len().min(LIMIT));
    for c in input.chars() {
        if out.len() >= LIMIT {
            return None;
        }
        match c {
            ',' => {}
            '\u{2019}' | '\u{2032}' => out.push('\''),
            '\u{201d}' | '\u{2033}' => out.push('"'),
            c if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            _ => return None,
        }
    }
    Some(out)
}

/// Read plain digits with an optional point and return the remaining text.
/// Exponents and hexadecimal stay in the remainder, where no unit matches them.
fn decimal(s: &str) -> Option<(f64, &str)> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let s = skip_space(s);
    let mut end = digits(s);
    if s[end..].starts_with('.') {
        end += 1;
        end += digits(&s[end..]);
    }
    let (value, rest) = s.split_at(end);
    let value: f64 = value.parse().ok()?;
    value.is_finite().then_some((value, rest))
}

/// Read `6`, `11/16` or `6 11/16` and return the text after trailing space.
fn mixed(s: &str) -> Option<(f64, &str)> {
    let (first, after) = decimal(s)?;
    let rest = skip_space(after);
    let spaced = rest.len() < after.len();
    let (whole, numerator, rest) = if let Some(rest) = rest.strip_prefix('/') {
        (0.0, first, rest)
    } else if spaced && rest.starts_with(|c: char| c.is_ascii_digit()) {
        let (numerator, rest) = decimal(rest)?;
        (first, numerator, rest.strip_prefix('/')?)
    } else {
        return Some((first, rest));
    };
    let (denominator, rest) = decimal(rest)?;
    (denominator != 0.0).then(|| (whole + numerator / denominator, skip_space(rest)))
}

/// Remove a feet mark or word, but leave the inches that may follow it.
fn strip_feet(s: &str) -> Option<&str> {
    ["'", "ft", "feet", "foot"]
        .iter()
        .find_map(|mark| s.strip_prefix(mark))
}

/// Convert typed text to inches. `unit` applies when the text names no unit.
/// The caller checks the range.
fn parse_length(input: &str, mut unit: Unit) -> Option<f64> {
    let input = normalize(input)?;
    let s = input.trim_matches(is_space);
    let (sign, s) = match s.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, s.strip_prefix('+').unwrap_or(s)),
    };
    let (mut value, mut rest) = mixed(s)?;
    if let Some(after) = strip_feet(rest) {
        // A hyphen may join feet and inches, as in 12'-6".
        let after = skip_space(after);
        let after = after.strip_prefix('-').map_or(after, skip_space);
        let (inches, after) = if after.is_empty() {
            (0.0, after)
        } else {
            mixed(after)?
        };
        // Metric units cannot follow feet.
        if after.starts_with(['m', 'c']) {
            return None;
        }
        value = value * 12.0 + inches;
        unit = Unit::Inches;
        rest = after;
    }
    if !rest.is_empty() {
        unit = Unit::from_suffix(rest)?;
    }
    Some(sign * value / unit.per_inch())
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn metric_text(inches: f64, unit: Unit, places: i32) -> String {
    let places = match (usize::try_from(places), unit) {
        (Ok(places @ 0..=6), _) => places,
        (_, Unit::Millimeters) => 0,
        (_, Unit::Centimeters) => 1,
        _ => 3,
    };
    let value = inches * unit.per_inch();
    // Whole units round halves away from zero, unlike the formatter.
    let digits = if places == 0 {
        format!("{:.0}", value.round())
    } else {
        format!("{value:.places$}")
    };
    let digits = if places == 0 {
        digits.as_str()
    } else {
        digits.trim_end_matches('0').trim_end_matches('.')
    };
    let digits = if digits == "-0" { "0" } else { digits };
    let name = UNIT_NAMES[unit as usize].to_string_lossy();
    format!("{digits} {name}")
}

fn imperial_text(inches: f64, show_feet: bool, fraction: i32) -> String {
    let fraction = match fraction {
        1..=64 => i64::from(fraction),
        _ => 8,
    };
    let total = (inches.abs() * fraction as f64).round() as i64;
    let (whole, part) = (total / fraction, total % fraction);
    let (feet, whole) = if show_feet {
        (whole / 12, whole % 12)
    } else {
        (0, whole)
    };
    let mut out = String::new();
    if inches < 0.0 {
        out.push('-');
    }
    if feet != 0 {
        out += &format!("{feet}' ");
    }
    if whole != 0 || feet != 0 || part == 0 {
        out += &whole.to_string();
        if part != 0 {
            out.push(' ');
        }
    }
    if part != 0 {
        let divisor = gcd(fraction, part);
        out += &format!("{}/{}", part / divisor, fraction / divisor);
    }
    out.push('"');
    out
}

pub(crate) fn measurement_text(
    inches: f64,
    unit: i32,
    fraction: i32,
    places: i32,
) -> Cow<'static, str> {
    if !inches.is_finite() || inches.abs() > 1e8 {
        return "?".into();
    }
    match Unit::from_id(unit) {
        Some(unit @ (Unit::Millimeters | Unit::Centimeters | Unit::Meters)) => {
            metric_text(inches, unit, places).into()
        }
        None if unit >= MM => "?".into(),
        unit => imperial_text(inches, unit == Some(Unit::FeetInches), fraction).into(),
    }
}

/// Read a decimal, exponent or hexadecimal prefix with Windows `strtod`.
/// Each caller decides whether the remaining bytes and nonfinite values
/// are valid for its file format.
pub(crate) fn numeric_prefix(input: &CStr) -> Option<(f64, &[u8])> {
    let mut end = std::ptr::null_mut();
    // SAFETY: input is terminated. The CRT only reads it and returns
    // an end pointer into that same buffer, possibly at its terminator.
    let number = unsafe { crate::strtod(input.as_ptr(), &raw mut end) };
    let used = (end as usize).checked_sub(input.as_ptr() as usize)?;
    if used == 0 {
        return None;
    }
    Some((number, input.to_bytes().get(used..)?))
}

/// Ten significant digits, with the same exponent thresholds as %.10g.
/// Material codes and other saved keys depend on the exact spelling.
pub(crate) fn decimal_key(x: f64) -> std::ffi::CString {
    significant_decimal(x, 10)
}

/// Keep distinct prices from merging when a plant has a manual unit cost.
pub(crate) fn exact_price_key(x: f64) -> std::ffi::CString {
    significant_decimal(x, 17)
}

/// Four significant digits for compact labels.
pub(crate) fn four_digits(x: f64) -> std::ffi::CString {
    significant_decimal(x, 4)
}

/// Six significant digits for legacy size labels and dimension names.
pub(crate) fn six_digits(x: f64) -> std::ffi::CString {
    significant_decimal(x, 6)
}

fn significant_decimal(x: f64, precision: u8) -> std::ffi::CString {
    std::ffi::CString::new(significant_text(x, precision)).expect("ASCII decimal")
}

/// Decimal notation with the file format's requested significant digits.
pub(crate) fn significant_text(x: f64, precision: u8) -> String {
    let precision = i32::from(precision.clamp(1, 17));
    if !x.is_finite() {
        return match (x.is_nan(), x.is_sign_negative()) {
            (true, _) => "nan".to_owned(),
            (false, true) => "-inf".to_owned(),
            (false, false) => "inf".to_owned(),
        };
    }
    let rounded = format!("{:.*e}", (precision - 1) as usize, x.abs());
    // Finite Rust exponential formatting always includes a decimal exponent.
    let (digits, exp) = rounded.split_once('e').expect("finite exponent");
    let exponent: i32 = exp.parse().expect("binary64 exponent");
    let mut out = String::with_capacity(18);
    if x.is_sign_negative() {
        out.push('-');
    }
    if !(-4..precision).contains(&exponent) {
        out.push_str(digits.trim_end_matches('0').trim_end_matches('.'));
        out.push_str(&format!("e{exponent:+03}"));
    } else {
        let places = (precision - 1 - exponent) as usize;
        let fixed = format!("{:.*}", places, x.abs());
        out.push_str(if places == 0 {
            &fixed
        } else {
            fixed.trim_end_matches('0').trim_end_matches('.')
        });
    }
    out
}

/// Group the whole digits in threes. Leave the sign and any fraction alone.
fn group_thousands(number: &str) -> String {
    let (whole, tail) = number.split_at(number.find('.').unwrap_or(number.len()));
    let (sign, digits) = whole.split_at(usize::from(whole.starts_with('-')));
    let mut out = String::with_capacity(number.len() + digits.len() / 3);
    out += sign;
    for (i, digit) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out += tail;
    out
}

pub(crate) fn area_text(square_inches: f64, metric: bool) -> Cow<'static, str> {
    if !square_inches.is_finite() || square_inches.abs() > 1e25 {
        return "?".into();
    }
    let (value, name) = if metric {
        let tenths = (square_inches * 0.0254 * 0.0254 * 10.0).round();
        (tenths / 10.0, "m\u{b2}")
    } else {
        ((square_inches / 144.0).round(), "sq ft")
    };
    let value = if value == 0.0 { 0.0 } else { value }; // Drop the sign of -0.
    let places = usize::from(metric && value != value.trunc());
    let digits = group_thousands(&format!("{value:.places$}"));
    format!("{digits} {name}").into()
}

fn fraction_setting(value: f64) -> i32 {
    if (1.0..=64.0).contains(&value) {
        value.round() as i32
    } else {
        8
    }
}

fn decimals_setting(value: f64) -> i32 {
    value.round().clamp(-1.0, 6.0) as i32
}

/// Copy a label and its NUL into a C buffer.
///
/// # Safety
/// `out` must be writable for 64 bytes, the size every caller declares.
pub(crate) unsafe fn write_label(out: *mut i8, label: &str) {
    const CAPACITY: usize = 64;
    debug_assert!(label.len() < CAPACITY);
    let n = label.len().min(CAPACITY - 1);
    // SAFETY: at most 64 bytes are written. The label is a separate Rust string.
    unsafe {
        out.copy_from_nonoverlapping(label.as_ptr().cast(), n);
        out.add(n).write(0);
    }
}

fn display_settings(plan: PlanRef<'_>) -> PlanRef<'_> {
    plan.settings().field(c"unitDisplay")
}

fn display_unit(plan: PlanRef<'_>, display: PlanRef<'_>) -> i32 {
    if let Some(unit) = Unit::from_name(display.text(c"units")) {
        unit as i32
    } else if plan.is(c"units", c"metric") {
        MM
    } else {
        FEET
    }
}

fn display_fraction(display: PlanRef<'_>) -> i32 {
    fraction_setting(display.number(c"fraction", 8.0))
}

fn display_decimals(display: PlanRef<'_>) -> i32 {
    decimals_setting(display.number(c"decimals", -1.0))
}

pub(crate) fn display_precision(plan: PlanRef<'_>) -> (i32, i32) {
    let display = display_settings(plan);
    (display_fraction(display), display_decimals(display))
}

pub(crate) fn plan_units(plan: PlanRef<'_>) -> i32 {
    display_unit(plan, display_settings(plan))
}

/// # Safety
/// The plan must be null or remain readable during the call.
#[no_mangle]
pub unsafe extern "C" fn units(p: *mut Json) -> i32 {
    plan_units(unsafe { PlanRef::from_raw(p) })
}

pub(crate) fn length_inches(text: &[u8], unit: i32) -> Option<f64> {
    parse_length(std::str::from_utf8(text).ok()?, Unit::from_id(unit)?)
}

/// # Safety
/// The input is null or terminated. A non-null output must be writable.
#[no_mangle]
pub unsafe extern "C" fn read_length(s: *mut i8, u: i32, x: *mut f64) -> bool {
    if s.is_null() || x.is_null() {
        return false;
    }
    // SAFETY: the supplied string stays valid through conversion.
    let Some(inches) = length_inches(unsafe { CStr::from_ptr(s) }.to_bytes(), u) else {
        return false;
    };
    // SAFETY: `x` is not null, and callers pass a valid number. As before, it
    // also receives a well-formed length that is out of range.
    unsafe { x.write(inches) };
    inches.is_finite() && inches.abs() < 1e7
}

#[no_mangle]
pub unsafe extern "C" fn format_length(out: *mut i8, x: f64, u: i32, fraction: i32) {
    // SAFETY: the caller provides the 64-byte buffer.
    unsafe { format_measurement(out, x, u, fraction, -1) }
}

#[no_mangle]
pub unsafe extern "C" fn plan_fraction(p: *mut Json) -> i32 {
    // SAFETY: the caller provides a live plan or null.
    display_fraction(display_settings(unsafe { PlanRef::from_raw(p) }))
}

#[no_mangle]
pub unsafe extern "C" fn plan_decimals(p: *mut Json) -> i32 {
    // SAFETY: the caller provides a live plan or null.
    display_decimals(display_settings(unsafe { PlanRef::from_raw(p) }))
}

#[no_mangle]
pub unsafe extern "C" fn plan_length(out: *mut i8, x: f64, p: *mut Json) {
    // SAFETY: the caller provides the 64-byte buffer and a live plan or null.
    let label = plan_length_text(unsafe { PlanRef::from_raw(p) }, x);
    unsafe { write_label(out, &label) }
}

/// Display settings copied before a dialog or renderer can dispatch any
/// messages. Length formatting never needs to borrow a live drawing.
#[derive(Clone, Copy)]
pub(crate) struct LengthFormat {
    unit: i32,
    fraction: i32,
    places: i32,
}

impl LengthFormat {
    pub(crate) fn of(plan: PlanRef) -> Self {
        let display = display_settings(plan);
        Self {
            unit: display_unit(plan, display),
            fraction: display_fraction(display),
            places: display_decimals(display),
        }
    }

    pub(crate) fn text(self, x: f64) -> Cow<'static, str> {
        measurement_text(x, self.unit, self.fraction, self.places)
    }

    // Do not report a measurable gap as zero at the plan's display precision.
    pub(crate) fn difference(self, inches: f64) -> Cow<'static, str> {
        let text = self.text(inches);
        if inches == 0. || self.text(inches.abs()) != self.text(0.) {
            text
        } else if self.unit >= MM {
            format!("{} mm", significant_text(inches * 25.4, 3)).into()
        } else {
            format!("{} in", significant_text(inches, 3)).into()
        }
    }
}

pub(crate) fn plan_length_text(plan: PlanRef<'_>, x: f64) -> Cow<'static, str> {
    LengthFormat::of(plan).text(x)
}

#[no_mangle]
pub unsafe extern "C" fn format_measurement(
    out: *mut i8,
    x: f64,
    u: i32,
    fraction: i32,
    places: i32,
) {
    // SAFETY: the caller provides the 64-byte buffer.
    unsafe { write_label(out, &measurement_text(x, u, fraction, places)) }
}

#[no_mangle]
pub unsafe extern "C" fn format_area(out: *mut i8, area: f64, u: i32) {
    // SAFETY: the caller provides the 64-byte buffer.
    unsafe { write_label(out, &area_text(area, u >= MM)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CM, INCHES, METERS};

    #[test]
    fn price_keys_and_duct_sizes_match_native_number_formats() {
        fn check(x: f64) {
            for (format, text) in [
                (c"%.10g", decimal_key(x)),
                (c"%.17g", exact_price_key(x)),
                (c"%g", six_digits(x)),
                (c"%.4g", four_digits(x)),
            ] {
                let mut native = [0i8; 64];
                // SAFETY: fixed double formats and a bounded local destination.
                unsafe {
                    crate::snprintf(
                        native.as_mut_ptr(),
                        native.len(),
                        format.as_ptr().cast_mut(),
                        x,
                    );
                }
                assert_eq!(
                    text.as_c_str(),
                    crate::fixed_cstr(&native),
                    "{x:?} {format:?}"
                );
            }
        }
        for x in [
            0.0,
            -0.0,
            0.0001,
            9.9999999998e-5,
            9.9999999998e9,
            0.125,
            125.0,
            1.0e-5,
            1.0e10,
            f64::MIN_POSITIVE,
            f64::MAX,
            f64::MIN,
        ] {
            check(x);
        }
        let mut bits = 7u64;
        for _ in 0..8192 {
            bits = bits.wrapping_mul(6364136223846793005).wrapping_add(1);
            let x = f64::from_bits(bits);
            if x.is_finite() {
                check(x);
            }
        }
    }

    #[track_caller]
    fn check_length(input: &str, unit: Unit, expected: f64) {
        let inches = parse_length(input, unit).unwrap_or_else(|| panic!("rejected {input:?}"));
        assert!(
            (inches - expected).abs() < 1e-9,
            "{input:?} gave {inches}, expected {expected}"
        );
    }

    #[test]
    fn reads_the_lengths_in_the_native_suite() {
        check_length("12'-6 11/16\"", Unit::Millimeters, 150.6875);
        check_length("3.2m", Unit::FeetInches, 3200.0 / 25.4);
        check_length("10 ft", Unit::FeetInches, 120.0);
        check_length("254", Unit::Millimeters, 10.0);
    }

    #[test]
    fn reads_every_unit_alias() {
        for input in ["2\"", "2in", "2 INCH", "2 Inches", "1/6 ft"] {
            check_length(input, Unit::Meters, 2.0);
        }
        for input in ["3'", "3ft", "3 FEET", "3 foot", "3\u{2019}", "3\u{2032}"] {
            check_length(input, Unit::Meters, 36.0);
        }
        check_length("50.8 mm", Unit::Inches, 2.0);
        check_length("5.08cm", Unit::Inches, 2.0);
        check_length("0.0508 M", Unit::Inches, 2.0);
        check_length("5' 6\u{201d}", Unit::Meters, 66.0);
        check_length("5\u{2032}6\u{2033}", Unit::Meters, 66.0);
    }

    #[test]
    fn unnamed_lengths_use_the_current_unit() {
        check_length("6", Unit::FeetInches, 6.0);
        check_length("6", Unit::Inches, 6.0);
        check_length("2.54", Unit::Centimeters, 1.0);
        check_length("2.54", Unit::Meters, 100.0);
    }

    #[test]
    fn reads_signs_spacing_fractions_and_separators() {
        for (input, expected) in [
            ("1,234.5", 1234.5),
            (" \t\u{b}+7\r\n", 7.0),
            ("- 5' 3\"", -63.0),
            ("5'-", 60.0),
            ("5' - 3", 63.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("3 / 4", 0.75),
            ("1 3/ 4", 1.75),
            ("1 1/2' 1 1/2", 19.5),
        ] {
            check_length(input, Unit::Inches, expected);
        }
        assert!(parse_length("-0", Unit::Inches).unwrap().is_sign_negative());
    }

    #[test]
    fn rejects_malformed_lengths() {
        for input in [
            "",
            " ",
            "-",
            ".",
            "abc",
            "1/0",
            "1/",
            "1 2",
            "1 .5/2",
            "1 3 /4",
            "--5",
            "5'--3",
            "0xff",
            "0x1p+3in",
            "1e3",
            "2.3e-4 feet",
            "1/1e2",
            "2' 0x1",
            "nan",
            "inf",
            "5 yd",
            "5' 3mm",
            "5' 3 cm",
            "5' in",
            "5 in 3",
            "5\u{201c}",
            "5\u{a0}",
            "\u{665}",
        ] {
            assert_eq!(parse_length(input, Unit::Inches), None, "{input:?}");
        }
    }

    #[test]
    fn limits_text_after_removing_separators() {
        let digits = |n| "0".repeat(n);
        assert!(parse_length(&digits(127), Unit::Inches).is_some());
        assert!(parse_length(&digits(128), Unit::Inches).is_none());
        assert!(parse_length(&(",".repeat(200) + "5"), Unit::Inches).is_some());
        // Trailing text still counts once the limit is reached.
        assert!(parse_length(&(digits(127) + ","), Unit::Inches).is_none());
    }

    #[test]
    fn formats_feet_inches_and_fractions() {
        for (inches, unit, fraction, expected) in [
            (552.625, FEET, 8, "46' 0 5/8\""),
            (552.625, INCHES, 8, "552 5/8\""),
            (0.0, FEET, 8, "0\""),
            (0.75, FEET, 8, "3/4\""),
            (-0.75, FEET, 8, "-3/4\""),
            (12.0, FEET, 8, "1' 0\""),
            (11.999, FEET, 8, "1' 0\""),
            (0.0625, FEET, 8, "1/8\""),
            (0.0625, FEET, 64, "1/16\""),
            (0.5, INCHES, 1, "1\""),
            (0.125, INCHES, 0, "1/8\""),
            (0.125, INCHES, 65, "1/8\""),
            (-0.001, FEET, 8, "-0\""),
            (1e8, FEET, 64, "8333333' 4\""),
        ] {
            assert_eq!(measurement_text(inches, unit, fraction, -1), expected);
        }
    }

    #[test]
    fn tiny_gaps_do_not_display_as_zero() {
        let imperial = LengthFormat {
            unit: FEET,
            fraction: 8,
            places: -1,
        };
        let metric = LengthFormat {
            unit: MM,
            ..imperial
        };
        assert_eq!(imperial.difference(0.01), "0.01 in");
        assert_eq!(metric.difference(0.01), "0.254 mm");
        for units in [imperial, metric] {
            for gap in [0., 0.25, 11., 17.5] {
                assert_eq!(units.difference(gap), units.text(gap));
            }
        }
    }

    #[test]
    fn formats_metric_lengths() {
        for (inches, unit, places, expected) in [
            (10.0, MM, -1, "254 mm"),
            (10.0, CM, -1, "25.4 cm"),
            (10.0, METERS, -1, "0.254 m"),
            (20.0, CM, 0, "51 cm"),
            (7.5, MM, 0, "191 mm"),
            (100.0, CM, 2, "254 cm"),
            (1000.0 / 25.4, MM, 0, "1000 mm"),
            (1.0, MM, 7, "25 mm"),
            (1.0 / 3.0, MM, 6, "8.466667 mm"),
            (-0.001, MM, 0, "0 mm"),
            (-0.00001, MM, 2, "0 mm"),
        ] {
            assert_eq!(measurement_text(inches, unit, 8, places), expected);
        }
        let close = measurement_text(1.125, MM, 8, 2);
        assert!(close == "28.57 mm" || close == "28.58 mm");
    }

    #[test]
    fn formats_areas() {
        for (area, metric, expected) in [
            (144.0, false, "1 sq ft"),
            (144.0 * 999.0, false, "999 sq ft"),
            (144.0 * 1234567.0, false, "1,234,567 sq ft"),
            (144.0 * -123456.0, false, "-123,456 sq ft"),
            (-1.0, false, "0 sq ft"),
            (-1.0, true, "0 m\u{b2}"),
            (15500.031, true, "10 m\u{b2}"),
            (1234.5 / 0.0254 / 0.0254, true, "1,234.5 m\u{b2}"),
        ] {
            assert_eq!(area_text(area, metric), expected);
        }
    }

    #[test]
    fn marks_unusable_numbers() {
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.1e25] {
            assert_eq!(measurement_text(x, FEET, 8, -1), "?");
            assert_eq!(measurement_text(x, MM, 8, -1), "?");
            assert_eq!(area_text(x, false), "?");
        }
        assert_eq!(measurement_text(1.0, METERS + 1, 8, -1), "?");
    }

    #[test]
    fn clamps_display_settings() {
        for (value, expected) in [(0.9, 8), (1.0, 1), (15.5, 16), (64.0, 64), (64.1, 8)] {
            assert_eq!(fraction_setting(value), expected);
        }
        for (value, expected) in [(-9.0, -1), (-1.0, -1), (0.0, 0), (2.5, 3), (99.0, 6)] {
            assert_eq!(decimals_setting(value), expected);
        }
    }

    #[test]
    fn units_and_precision_follow_the_plan() {
        let input = c"{\"units\":\"metric\",\"settings\":{\"unitDisplay\":{\"units\":\"in\",\"decimals\":2,\"fraction\":16}}}";
        unsafe {
            let plan = crate::parse(input.as_ptr().cast_mut(), input.to_bytes().len());
            assert!(!plan.is_null());
            assert_eq!(units(plan), INCHES);
            assert_eq!(plan_fraction(plan), 16);
            assert_eq!(plan_decimals(plan), 2);
            let mut out = [0i8; 64];
            plan_length(out.as_mut_ptr(), 1.125, plan);
            assert_eq!(
                CStr::from_ptr(out.as_ptr()).to_bytes(),
                measurement_text(1.125, INCHES, 16, 2).as_bytes()
            );
            crate::drop(plan);
        }
        assert_eq!(unit_name(-1), c"?");
        assert_eq!(unit_name(METERS + 1), c"?");
    }

    #[test]
    fn c_interface_round_trips_and_keeps_its_contract() {
        unsafe {
            let mut out = [0x55i8; 64];
            let mut x = 0.0;
            for n in -64..64 {
                let inches = f64::from(n) / 32.0;
                format_length(out.as_mut_ptr(), inches, FEET, 32);
                assert!(read_length(out.as_mut_ptr(), FEET, &mut x));
                assert_eq!(x, inches);
            }
            let read = |s: &CStr, unit| {
                let mut x = 7.0;
                let ok = read_length(s.as_ptr().cast_mut(), unit, &mut x);
                (ok, x)
            };
            assert_eq!(read(c"1/0", FEET), (false, 7.0));
            assert_eq!(read(c"5\xff", FEET), (false, 7.0));
            assert_eq!(read(c"5", FEET - 1), (false, 7.0));
            assert_eq!(read(c"5", METERS + 1), (false, 7.0));
            assert_eq!(read(c"9999999", INCHES), (true, 9999999.0));
            assert_eq!(read(c"10000000", INCHES), (false, 1e7));
            assert!(!read_length(std::ptr::null_mut(), FEET, &mut x));
            assert!(!read_length(
                c"5".as_ptr().cast_mut(),
                FEET,
                std::ptr::null_mut()
            ));
            assert_eq!(units(std::ptr::null_mut()), FEET);
            assert_eq!(plan_fraction(std::ptr::null_mut()), 8);
            assert_eq!(plan_decimals(std::ptr::null_mut()), -1);
        }
    }
}
