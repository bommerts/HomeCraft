use crate::*;
/* Same calendar, regional clock rules and solar position as the plan editor. */

fn julian(mut y: i32, mut m: i32, d: i32) -> f64 {
    if m < 3 {
        y -= 1;
        m += 12;
    }
    let a: i32 = y / 100;
    return (((floor(365.25f64 * ((y + 4716) as f64))
        + floor(30.6001f64 * ((m + 1) as f64))
        + (d as f64)
        + 2.0f64)
        - (a as f64))
        + ((a / 4) as f64))
        - 1524.5f64;
}

fn sunday(y: i32, m: i32, n: i32) -> i32 {
    if n < 0 {
        return ((julian(y, m + 1, 1) - julian(y, m, 1)) as i32)
            - (fmod(julian(y, m + 1, 1) + 0.5f64, 7.0f64) as i32);
    }
    return 1 + ((7 - (fmod(julian(y, m, 1) + 1.5f64, 7.0f64) as i32)) % 7) + 7 * (n - 1);
}

fn summer(y: i32, m: i32, d: i32, lat: f64, lon: f64) -> bool {
    let md: i32 = m * 100 + d;
    if lat >= 0.0f64 {
        if (lon < (-30i32 as f64)) {
            return md >= 300 + sunday(y, 3, 2) && md < 1100 + sunday(y, 11, 1);
        }
        return md >= 300 + sunday(y, 3, -1i32) && md < 1000 + sunday(y, 10, -1i32);
    }
    if md < 400 + sunday(y, 4, 1) {
        return true;
    }
    if (lon > 165.0f64 || lon < (-170i32 as f64)) {
        return md >= 900 + sunday(y, 9, -1i32);
    }
    if (lon < (-30i32 as f64)) {
        return md >= 900 + sunday(y, 9, 1);
    }
    return md >= 1000 + sunday(y, 10, 1);
}

fn parse_day(date: &[u8]) -> Option<(i32, i32, i32)> {
    if date.len() != 10 || date[4] != b'-' || date[7] != b'-' {
        return None;
    }
    let digits = |s: &[u8]| {
        s.iter().try_fold(0, |n, &digit| {
            digit
                .is_ascii_digit()
                .then(|| n * 10 + i32::from(digit - b'0'))
        })
    };
    let y = digits(&date[..4])?;
    let m = digits(&date[5..7])?;
    let d = digits(&date[8..])?;
    (y > 0
        && (1..=12).contains(&m)
        && d > 0
        && f64::from(d) <= julian(y, m + 1, 1) - julian(y, m, 1))
    .then_some((y, m, d))
}

fn calendar(sun: PlanRef<'_>) -> Option<(i32, i32, i32)> {
    parse_day(sun.text(c"date").to_bytes())
}

/// # Safety
/// A non-null date must point to a terminated string.
#[no_mangle]
pub unsafe extern "C" fn solar_date_valid(date: *mut i8) -> bool {
    !date.is_null() && parse_day(unsafe { std::ffi::CStr::from_ptr(date) }.to_bytes()).is_some()
}

fn day_offset(lat: f64, lon: f64, sun: PlanRef<'_>, y: i32, m: i32, d: i32) -> i32 {
    return if (sun.flag(c"dst") as i32) != 0 && (summer(y, m, d, lat, lon) as i32) != 0 {
        60
    } else {
        0
    };
}

fn solar_geometry(jd: f64) -> V {
    let t: f64 = (jd - 2451545.0f64) / 36525.0f64;
    let l: f64 = (280.46646f64 + t * (36000.76983f64 + t * 0.0003032f64))
        * (3.141592653589793f64 / 180.0f64);
    let anomaly: f64 = (357.52911f64 + t * (35999.05029f64 - 0.0001537f64 * t))
        * (3.141592653589793f64 / 180.0f64);
    let e: f64 = 0.016708634f64 - t * (4.2037e-05f64 + 1.267e-07f64 * t);
    let c: f64 = sin(anomaly) * (1.914602f64 - t * (0.004817f64 + 1.4e-05f64 * t))
        + sin(2.0f64 * anomaly) * (0.019993f64 - 0.000101f64 * t)
        + sin(3.0f64 * anomaly) * 0.000289f64;
    let omega: f64 = (125.04f64 - 1934.136f64 * t) * (3.141592653589793f64 / 180.0f64);
    let lambda: f64 =
        l + (c - 0.00569f64 - 0.00478f64 * sin(omega)) * (3.141592653589793f64 / 180.0f64);
    let eps: f64 = (23.0f64
        + (26.0f64 + (21.448f64 - t * (46.815f64 + t * (0.00059f64 - t * 0.001813f64))) / 60.0f64)
            / 60.0f64
        + 0.00256f64 * cos(omega))
        * (3.141592653589793f64 / 180.0f64);
    let dec: f64 = asin(sin(eps) * sin(lambda));
    let k: f64 = tan(eps / 2.0f64) * tan(eps / 2.0f64);
    let eq: f64 = (4.0f64 / (3.141592653589793f64 / 180.0f64))
        * (((k * sin(2.0f64 * l) - 2.0f64 * e * sin(anomaly))
            + 4.0f64 * e * k * sin(anomaly) * cos(2.0f64 * l))
            - 0.5f64 * k * k * sin(4.0f64 * l)
            - 1.25f64 * e * e * sin(2.0f64 * anomaly));
    return v(dec, eq);
}

pub(crate) fn solar_position(site: PlanRef<'_>, sun: PlanRef<'_>) -> V {
    let Some((y, m, d)) = calendar(sun).filter(|_| sun.option(c"auto", true)) else {
        return v(
            sun.number(c"azimuth", 225.),
            clamp(sun.number(c"elevation", 45.), -90., 90.),
        );
    };
    let lat = clamp(site.num(c"latitude"), -89.9999, 89.9999);
    let lon = site.num(c"longitude");
    let clock = sun.num(c"minutes") - f64::from(day_offset(lat, lon, sun, y, m, d));
    sun_position(julian(y, m, d), lat, lon, clock, sun.num(c"utcOffset"))
}

/// # Safety
/// Both inputs must be readable trees or null.
#[no_mangle]
pub unsafe extern "C" fn solar_at(s: *mut Json, sun: *mut Json) -> V {
    solar_position(unsafe { PlanRef::from_raw(s) }, unsafe {
        PlanRef::from_raw(sun)
    })
}

fn sun_position(day: f64, mut lat: f64, lon: f64, clock0: f64, utc: f64) -> V {
    let g: V = solar_geometry((day + clock0 / 1440.0f64) - utc / 24.0f64);
    let dec: f64 = g.x;
    let eq: f64 = g.y;
    let hour: f64 = (((clock0 + eq + 4.0f64 * lon) - 60.0f64 * utc) / 4.0f64 - 180.0f64)
        * (3.141592653589793f64 / 180.0f64);
    lat *= 3.141592653589793f64 / 180.0f64;
    let az: f64 = atan2(sin(hour), cos(hour) * sin(lat) - tan(dec) * cos(lat))
        / (3.141592653589793f64 / 180.0f64)
        + 180.0f64;
    let el: f64 = asin(clamp(
        sin(lat) * sin(dec) + cos(lat) * cos(dec) * cos(hour),
        -1i32 as f64,
        1.0f64,
    )) / (3.141592653589793f64 / 180.0f64);
    let slope: f64 = tan(el * (3.141592653589793f64 / 180.0f64));
    let correction: f64 = if el > 85.0f64 {
        0.0f64
    } else {
        (if el > 5.0f64 {
            ((58.1f64 / slope - 0.07f64 / pow(slope, 3.0f64)) + 8.6e-05f64 / pow(slope, 5.0f64))
        } else {
            (if el > (-0.575f64) {
                (1735.0f64
                    + el * ((-518.2f64) + el * (103.4f64 + el * ((-12.79f64) + el * 0.711f64))))
            } else {
                ((-20.772f64) / slope)
            })
        })
    };
    return v(az, el + correction / 3600.0f64);
}

/// # Safety
/// The site settings must be readable or null.
#[no_mangle]
pub unsafe extern "C" fn solar_angles(s: *mut Json) -> V {
    let site = unsafe { PlanRef::from_raw(s) };
    solar_position(site, site.field(c"sun"))
}

#[no_mangle]
pub extern "C" fn sun_vector(angles: V, north: f64) -> V3 {
    let az: f64 = (north + angles.x) * (3.141592653589793f64 / 180.0f64);
    let el: f64 = angles.y * (3.141592653589793f64 / 180.0f64);
    return V3 {
        x: sin(az) * cos(el),
        y: sin(el),
        z: (-cos(az)) * cos(el),
    };
}

fn day_at(site: PlanRef<'_>, sun: PlanRef<'_>) -> SolarDay {
    let (y, m, d) = calendar(sun).unwrap_or((2000, 6, 21));
    let lat = clamp(site.num(c"latitude"), -89.9999, 89.9999);
    let lon = site.num(c"longitude");
    let utc = sun.num(c"utcOffset");
    let jd = julian(y, m, d) - utc / 24.;
    daylight(
        jd,
        lat,
        lon,
        utc,
        f64::from(day_offset(lat, lon, sun, y, m, d)),
    )
}

/// # Safety
/// Both inputs must be readable trees or null.
#[no_mangle]
pub unsafe extern "C" fn solar_day(s: *mut Json, sun: *mut Json) -> SolarDay {
    day_at(unsafe { PlanRef::from_raw(s) }, unsafe {
        PlanRef::from_raw(sun)
    })
}

fn daylight(jd: f64, lat: f64, lon: f64, utc: f64, dst: f64) -> SolarDay {
    let mid: f64 = (720.0f64 - 4.0f64 * lon) + utc * 60.0f64;
    let mut noon: f64 = 720.0f64;
    {
        let mut i: i32 = 0;
        while i < 2 {
            noon = mid - solar_geometry(jd + noon / 1440.0f64).y;
            i += 1;
        }
    }
    let mut day: SolarDay = SolarDay {
        noon: noon + dst,
        ..Default::default()
    };
    {
        let mut sign: i32 = -1i32;
        while sign <= 1 {
            {
                let mut t: f64 = noon;
                {
                    let mut i: i32 = 0;
                    while i < 4 {
                        {
                            let g: V = solar_geometry(jd + t / 1440.0f64);
                            let k: f64 = cos(90.833f64 * (3.141592653589793f64 / 180.0f64))
                                / (cos(lat * (3.141592653589793f64 / 180.0f64)) * cos(g.x))
                                - tan(lat * (3.141592653589793f64 / 180.0f64)) * tan(g.x);
                            if fabs(k) > 1.0f64 {
                                day.polar = if k > 1.0f64 { (-1i32) } else { 1 };
                                return day;
                            }
                            t = (mid - g.y)
                                + (((sign * 4) as f64) * acos(k))
                                    / (3.141592653589793f64 / 180.0f64);
                        }
                        i += 1;
                    }
                }
                if sign < 0 {
                    day.rise = t + dst;
                } else {
                    day.set = t + dst;
                }
            }
            sign += 2;
        }
    }
    return day;
}

/// Return whole daylight hours in local minutes. The polar night
/// convention uses one frame at noon.
fn daylight_frames(day: SolarDay, times: &mut [i32]) -> usize {
    let (first, last) = if day.polar > 0 {
        (0, 23)
    } else if day.polar < 0 {
        (12, 12)
    } else {
        (
            fmax(0., ceil(day.rise / 60.)) as i32,
            fmin(23., floor(day.set / 60.)) as i32,
        )
    };
    let mut written = 0;
    for (slot, hour) in times.iter_mut().zip(first..=last) {
        *slot = hour * 60;
        written += 1;
    }
    written
}

/// # Safety
/// The two trees are readable or null. As declared in desktop.h,
/// times must be null or point to a writable array of 24 integers.
#[no_mangle]
pub unsafe extern "C" fn solar_hours(s: *mut Json, sun: *mut Json, times: *mut i32) -> i32 {
    if times.is_null() {
        return 0;
    }
    let day = day_at(unsafe { PlanRef::from_raw(s) }, unsafe {
        PlanRef::from_raw(sun)
    });
    // The caller may supply uninitialized output storage. Only copy the used prefix.
    let mut values = [0; 24];
    let n = daylight_frames(day, &mut values);
    unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), times, n) };
    n as i32
}

fn date_value(mut sun: PlanEdit<'_>, year: i32, month: i32, day: i32) {
    let date =
        std::ffi::CString::new(format!("{year:04}-{month:02}-{day:02}")).expect("numeric date");
    sun.set_text(c"date", &date);
}

fn year_day(sun: PlanEdit<'_>, index: i32) -> bool {
    let Some((year, _, _)) = calendar(sun.view()) else {
        return false;
    };
    let first = julian(year, 1, 1);
    if index < 0 || f64::from(index) >= julian(year + 1, 1, 1) - first {
        return false;
    }
    let mut month = 1;
    while month < 12 && julian(year, month + 1, 1) <= first + f64::from(index) {
        month += 1;
    }
    date_value(
        sun,
        year,
        month,
        1 + index - (julian(year, month, 1) - first) as i32,
    );
    true
}

/// # Safety
/// The clock must be null or exclusively editable during the call.
#[no_mangle]
pub unsafe extern "C" fn solar_year_day(sun: *mut Json, index: i32) -> bool {
    year_day(unsafe { PlanEdit::from_raw(sun) }, index)
}

fn system_time(ticks: u64) -> Option<_SYSTEMTIME> {
    let mut local = _FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = _SYSTEMTIME::default();
    // SAFETY: Win32 reads and writes only these two live local records.
    (unsafe { FileTimeToSystemTime(&mut local, &mut time) } != 0).then_some(time)
}

fn site_time(site: PlanRef<'_>, sun: PlanRef<'_>, utc: _FILETIME) -> Option<_SYSTEMTIME> {
    const HOUR: u64 = 36_000_000_000;
    let ticks = (u64::from(utc.dwHighDateTime) << 32) | u64::from(utc.dwLowDateTime);
    let delta = round(clamp(sun.num(c"utcOffset"), -12., 14.) * HOUR as f64) as i64;
    let local = ticks.checked_add_signed(delta)?;
    let t = system_time(local)?;
    if day_offset(
        site.num(c"latitude"),
        site.num(c"longitude"),
        sun,
        i32::from(t.wYear),
        i32::from(t.wMonth),
        i32::from(t.wDay),
    ) != 0
    {
        return system_time(local.checked_add(HOUR)?);
    }
    Some(t)
}

fn apply_time(mut sun: PlanEdit<'_>, t: _SYSTEMTIME) {
    date_value(
        sun.reborrow(),
        i32::from(t.wYear),
        i32::from(t.wMonth),
        i32::from(t.wDay),
    );
    sun.set_number(c"minutes", f64::from(t.wHour * 60 + t.wMinute));
    sun.set_flag(c"auto", true);
}

/// # Safety
/// The site and clock must be live or null. The clock may be a child
/// of the site and must be editable after reading the time zone.
#[no_mangle]
pub unsafe extern "C" fn solar_date(s: *mut Json, sun: *mut Json, utc: _FILETIME) {
    let Some(t) = site_time(
        unsafe { PlanRef::from_raw(s) },
        unsafe { PlanRef::from_raw(sun) },
        utc,
    ) else {
        return;
    };
    apply_time(unsafe { PlanEdit::from_raw(sun) }, t);
}

fn nearest_city<'a>(library: PlanRef<'a>, site: PlanRef<'_>) -> PlanRef<'a> {
    library
        .property(c"render.cities")
        .children()
        .find(|city| {
            fabs(city.num(c"latitude") - site.num(c"latitude")) < 0.02
                && fabs(city.num(c"longitude") - site.num(c"longitude")) < 0.02
        })
        .unwrap_or(PlanRef::empty())
}

unsafe fn preset(s: *mut Json) -> *mut Json {
    nearest_city(unsafe { PlanRef::from_raw(scene_library().data) }, unsafe {
        PlanRef::from_raw(s)
    })
    .as_ptr()
    .cast_mut()
}

fn clean_clock(clock: &mut PlanEdit<'_>, defaults: PlanRef<'_>) {
    if calendar(clock.view()).is_none() {
        if calendar(defaults).is_some() {
            clock.set_text(c"date", defaults.text(c"date"));
        } else {
            let mut t = _SYSTEMTIME::default();
            // SAFETY: GetLocalTime only initializes this local record.
            unsafe { GetLocalTime(&mut t) };
            date_value(
                clock.reborrow(),
                i32::from(t.wYear),
                i32::from(t.wMonth),
                i32::from(t.wDay),
            );
        }
    }
    let minutes = clock
        .view()
        .number(c"minutes", defaults.number(c"minutes", 840.));
    let offset = clock
        .view()
        .number(c"utcOffset", defaults.num(c"utcOffset"));
    let dst = clock.view().option(c"dst", defaults.option(c"dst", true));
    clock.set_number(c"minutes", round(clamp(minutes, 0., 1439.)));
    clock.set_number(c"utcOffset", clamp(round(offset * 4.) / 4., -12., 14.));
    clock.set_flag(c"dst", dst);
}

fn normalize_site(library: PlanRef<'_>, mut site: PlanEdit<'_>, loading: bool) {
    if site.view().field(c"sun").kind() != OBJECT {
        site.replace_object(c"sun");
    }
    let sun = site.view().field(c"sun");
    if !loading
        && calendar(sun).is_some()
        && (0.0..=1439.).contains(&sun.number(c"minutes", -1.))
        && (-12.0..=14.).contains(&sun.number(c"utcOffset", 15.))
    {
        return;
    }
    let city = nearest_city(library, site.view());
    let offset = city.number(c"utcOffset", round(site.view().num(c"longitude") / 15.));
    let mut sun = site.field(c"sun");
    if !sun.view().has(c"utcOffset") {
        sun.set_number(c"utcOffset", offset);
        if !city.is_null() {
            sun.set_text(c"city", city.text(c"name"));
        }
    }
    clean_clock(&mut sun, city);
    sun.set_flag(c"auto", sun.view().option(c"auto", true));
    let azimuth = sun.view().number(c"azimuth", 225.);
    sun.set_number(c"azimuth", fmod(360. + fmod(azimuth, 360.), 360.));
    sun.set_number(
        c"elevation",
        clamp(sun.view().number(c"elevation", 45.), -90., 90.),
    );
    if sun.view().text(c"city").is_empty() {
        sun.unset(c"city");
    }
}

pub(crate) fn repair_solar(library: PlanRef<'_>, mut drawing: PlanEdit<'_>, loading: bool) {
    normalize_site(library, drawing.field(c"settings"), loading);
    for (name, kind) in [(c"sunAngles", ARRAY), (c"sunShadows", OBJECT)] {
        if drawing.view().has(name) && drawing.view().field(name).kind() != kind {
            drawing.unset(name);
        }
    }
    let Some([site, levels, mut angles, mut shadows]) =
        drawing.split_fields([c"settings", c"levels", c"sunAngles", c"sunShadows"])
    else {
        return;
    };
    let sun = site.view().field(c"sun");
    let levels = levels.view();
    angles.retain_edits(|mut angle| {
        if angle.view().id().is_empty() {
            return false;
        }
        if levels.find_id(angle.view().text(c"levelId")).is_null() {
            angle.set_text(c"levelId", levels.at(0).id());
        }
        let pos = angle.view().field(c"at");
        if pos.kind() != OBJECT
            || !pos.number(c"x", f64::NAN).is_finite()
            || !pos.number(c"y", f64::NAN).is_finite()
        {
            angle.set_point(c"at", v(0., 0.));
        }
        angle.unset(c"auto");
        clean_clock(&mut angle, sun);
        angle.set_number(
            c"length",
            clamp(angle.view().number(c"length", 96.), 6., 1_000_000.),
        );
        angle.set_number(
            c"intensity",
            clamp(angle.view().number(c"intensity", 1.), 0., 4.),
        );
        for key in [c"showDate", c"alwaysUpdate", c"castsShadows"] {
            angle.set_flag(key, angle.view().option(key, true));
        }
        for (key, default) in [
            (c"color", c"#ffffff"),
            (c"lineColor", c"#c77d0a"),
            (c"fillColor", c"#6b7686"),
        ] {
            if parse_color(angle.view().text(key).to_bytes(), false).is_none() {
                angle.set_text(key, default);
            }
        }
        true
    });
    let angles = angles.view();
    for i in (0..shadows.view().count()).rev() {
        let row = shadows.view().at(i);
        if row.kind() != ARRAY || !row.key().is_some_and(|id| !angles.find_id(id).is_null()) {
            shadows.remove(i);
        } else if loading {
            shadows
                .at(i)
                .retain_rows(|ring| ring.kind() == ARRAY && (3..=65536).contains(&ring.count()));
        }
    }
}

/// # Safety
/// The drawing must be editable and separate from the live scene library.
#[no_mangle]
pub unsafe extern "C" fn normalize_solar(p: *mut Json, loading: bool) {
    repair_solar(
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { PlanEdit::from_raw(p) },
        loading,
    )
}

pub(crate) fn solar_floor(drawing: PlanRef<'_>, candidate: *mut Json) -> PlanRef<'_> {
    let levels = drawing.field(c"levels");
    let first = (0..levels.count())
        .find(|&i| levels.at(i).is(c"kind", c"floor"))
        .unwrap_or(0);
    let below = levels.at(first - 1);
    if !candidate.is_null() && below.as_ptr() == candidate {
        below
    } else {
        levels.at(first)
    }
}

/// # Safety
/// p must remain live while the returned floor ID is in use.
#[no_mangle]
pub unsafe extern "C" fn solar_level(p: *mut Json, l: *mut Json) -> *mut i8 {
    solar_floor(unsafe { PlanRef::from_raw(p) }, l)
        .id()
        .as_ptr()
        .cast_mut()
}

fn level_allowed(drawing: PlanRef<'_>, candidate: *mut Json) -> bool {
    !candidate.is_null() && solar_floor(drawing, candidate).as_ptr() == candidate
}

/// Resolve the identity before reading the angle or shadow data. A selection
/// from an earlier drawing can have an address that is no longer readable.
pub(crate) fn source_angle(drawing: PlanRef<'_>, candidate: *mut Json) -> PlanRef<'_> {
    let angles = drawing.field(c"sunAngles");
    let angle = angles.resolve_child(candidate);
    if angle.has(c"minutes") && angles.find_id(angle.id()).same_node(angle) {
        return angle;
    }
    let shadows = drawing.field(c"sunShadows");
    let shadow = shadows.resolve_child(candidate);
    if let Some(key) = shadow.key() {
        if shadow.kind() == ARRAY && shadows.field(key).same_node(shadow) {
            return angles.find_id(key);
        }
    }
    PlanRef::empty()
}

/// # Safety
/// The active editor drawing must be live and any returned row is borrowed from it.
#[no_mangle]
pub unsafe extern "C" fn solar_source(o: *mut Json) -> *mut Json {
    source_angle(unsafe { PlanRef::from_raw(plan()) }, o)
        .as_ptr()
        .cast_mut()
}

fn arrow_direction(site: PlanRef<'_>, angle: PlanRef<'_>) -> V {
    let a =
        (solar_position(site, angle).x + site.num(c"northAngle")) * (std::f64::consts::PI / 180.);
    v(sin(a), -cos(a))
}

pub(crate) fn sun_tip(site: PlanRef<'_>, angle: PlanRef<'_>) -> V {
    add(
        angle.point(c"at"),
        mul(arrow_direction(site, angle), angle.num(c"length")),
    )
}

/// # Safety
/// The angle and active site must be readable during this call.
#[no_mangle]
pub unsafe extern "C" fn solar_head(o: *mut Json) -> V {
    sun_tip(unsafe { PlanRef::from_raw(plan()) }.settings(), unsafe {
        PlanRef::from_raw(o)
    })
}

pub(crate) fn move_sun(site: PlanRef<'_>, mut angle: PlanEdit<'_>, a: V, b: V, handle: i32) {
    let pos = angle.view().point(c"at");
    if handle == 1 {
        let len = dot(sub(b, pos), arrow_direction(site, angle.view()));
        angle.set_number(c"length", clamp(round(len), 12., 1_000_000.));
    } else {
        angle.set_point(c"at", add(pos, sub(b, a)));
    }
}

/// # Safety
/// The angle must be editable and distinct from the active site settings.
#[no_mangle]
pub unsafe extern "C" fn solar_move(o: *mut Json, a: V, b: V, handle: i32) {
    move_sun(
        unsafe { PlanRef::from_raw(plan()) }.settings(),
        unsafe { PlanEdit::from_raw(o) },
        a,
        b,
        handle,
    );
}

#[no_mangle]
pub unsafe extern "C" fn solar_selection(shadows: bool) -> bool {
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = solar_source(selected_at(i));
                if o.is_null() {
                    return false;
                }
                if !shadows || !get(get(plan(), c"sunShadows".as_ptr().cast_mut()), id(o)).is_null()
                {
                    found = true;
                }
            }
            i += 1;
        }
    }
    return found;
}

/// # Safety
/// p must be an editable plan, separate from the library. The returned
/// angle belongs to its sunAngles array.
#[no_mangle]
pub unsafe extern "C" fn new_sun_angle(p: *mut Json, l: *mut Json, pos: V) -> *mut Json {
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    if !level_allowed(drawing.view(), l) {
        return null_mut();
    }
    let id = solar_floor(drawing.view(), l).id().to_owned();
    let index = drawing.view().field(c"sunAngles").count();
    let clock = drawing.view().settings().field(c"sun").num(c"minutes");
    let mut angle = drawing.append_entity(c"sunAngles", Some(&id));
    angle.set_point(c"at", v(round(pos.x), round(pos.y)));
    angle.set_number(c"minutes", fmod(clock + 120. * f64::from(index), 1440.));
    repair_solar(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing.reborrow(),
        false,
    );
    drawing.field(c"sunAngles").at(index).as_mut_ptr()
}

unsafe fn clock_field(o: *mut Json) {
    let t: i32 = num(o, c"minutes".as_ptr().cast_mut()) as i32;
    let mut label: [i8; 32] = [0; 32];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 32]>(),
        c"%02d:%02d".as_ptr().cast_mut(),
        t / 60,
        t % 60,
    );
    setstr(o, c"_time".as_ptr().cast_mut(), &raw mut label as *mut i8);
}

unsafe fn read_clock(o: *mut Json) -> bool {
    let mut h: i32 = 0;
    let mut m: i32 = 0;
    let mut tail: i8 = 0;
    if calendar(PlanRef::from_raw(o)).is_none()
        || sscanf(
            text(o, c"_time".as_ptr().cast_mut()),
            c"%2d:%2d%c".as_ptr().cast_mut(),
            &raw mut h,
            &raw mut m,
            &raw mut tail,
        ) != 2
        || h < 0
        || h > 23
        || m < 0
        || m > 59
    {
        return false;
    }
    unset(o, c"_time".as_ptr().cast_mut());
    setnum(o, c"minutes".as_ptr().cast_mut(), (60 * h + m) as f64);
    return true;
}

unsafe fn describe_day(out: *mut i8, s: *mut Json, sun: *mut Json) {
    let day: SolarDay = day_at(PlanRef::from_raw(s), PlanRef::from_raw(sun));
    let a: V = solar_position(PlanRef::from_raw(s), PlanRef::from_raw(sun));
    let mut daylight: [i8; 80] = [0; 80];
    let rise: i32 = (((round(day.rise) as i32) % 1440) + 1440) % 1440;
    let set: i32 = (((round(day.set) as i32) % 1440) + 1440) % 1440;
    if day.polar != 0 {
        strcpy(
            &raw mut daylight as *mut i8,
            if day.polar > 0 {
                c"24 hours of daylight".as_ptr().cast_mut()
            } else {
                c"Polar night".as_ptr().cast_mut()
            },
        );
    } else {
        snprintf(
            &raw mut daylight as *mut i8,
            size_of::<[i8; 80]>(),
            c"Sunrise %02d:%02d, sunset %02d:%02d".as_ptr().cast_mut(),
            rise / 60,
            rise % 60,
            set / 60,
            set % 60,
        );
    }
    snprintf(
        out,
        160usize,
        c"%s. Azimuth %.1f, altitude %.1f".as_ptr().cast_mut(),
        &raw mut daylight as *mut i8,
        a.x,
        a.y,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SiteClock {
    pub initial: *mut Json,
    pub city: [i8; 128],
    pub lat: f64,
    pub lon: f64,
}
impl Default for SiteClock {
    fn default() -> Self {
        Self {
            initial: null_mut(),
            city: [0; 128],
            lat: 0.0,
            lon: 0.0,
        }
    }
}

unsafe fn clock_site(s: *mut Json, o: *mut Json) {
    setnum(
        s,
        c"latitude".as_ptr().cast_mut(),
        num(o, c"_lat".as_ptr().cast_mut()),
    );
    setnum(
        s,
        c"longitude".as_ptr().cast_mut(),
        num(o, c"_lon".as_ptr().cast_mut()),
    );
    setnum(
        s,
        c"northAngle".as_ptr().cast_mut(),
        fmod(360.0f64 + num(o, c"_north".as_ptr().cast_mut()), 360.0f64),
    );
}

unsafe fn sun_time_mode(patch: *mut Json) {
    setstr(
        patch,
        c"sunSource".as_ptr().cast_mut(),
        c"generic".as_ptr().cast_mut(),
    );
    setstr(
        patch,
        c"sunMode".as_ptr().cast_mut(),
        c"time".as_ptr().cast_mut(),
    );
    setbool(patch, c"sunFollowsCamera".as_ptr().cast_mut(), false);
}

unsafe extern "C" fn clock_preview(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let form: *mut SiteClock = context as *mut SiteClock;
    let o: *mut Json = copy((*form).initial);
    merge_fields(o, changes);
    if !is(
        o,
        c"_city".as_ptr().cast_mut(),
        &raw mut (*form).city as *mut i8,
    ) {
        snprintf(
            &raw mut (*form).city as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            text(o, c"_city".as_ptr().cast_mut()),
        );
        let cities: *mut Json =
            property(scene_library().data, c"render.cities".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(cities) {
                {
                    let c: *mut Json = at(cities, i);
                    if !is(
                        c,
                        c"name".as_ptr().cast_mut(),
                        &raw mut (*form).city as *mut i8,
                    ) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setnum(
                        changes,
                        c"_lat".as_ptr().cast_mut(),
                        num(c, c"latitude".as_ptr().cast_mut()),
                    );
                    setnum(
                        changes,
                        c"_lon".as_ptr().cast_mut(),
                        num(c, c"longitude".as_ptr().cast_mut()),
                    );
                    setnum(
                        changes,
                        c"utcOffset".as_ptr().cast_mut(),
                        num(c, c"utcOffset".as_ptr().cast_mut()),
                    );
                    setbool(
                        changes,
                        c"dst".as_ptr().cast_mut(),
                        flag(c, c"dst".as_ptr().cast_mut()),
                    );
                    merge_fields(o, changes);
                    refresh_inspector_field(h, c"_lat".as_ptr().cast_mut());
                    refresh_inspector_field(h, c"_lon".as_ptr().cast_mut());
                    refresh_inspector_field(h, c"utcOffset".as_ptr().cast_mut());
                    refresh_inspector_field(h, c"dst".as_ptr().cast_mut());
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let s: *mut Json = node(OBJECT);
    clock_site(s, o);
    if num(s, c"latitude".as_ptr().cast_mut()) != (*form).lat
        || num(s, c"longitude".as_ptr().cast_mut()) != (*form).lon
    {
        let city: *mut Json = preset(s);
        (*form).lat = num(s, c"latitude".as_ptr().cast_mut());
        (*form).lon = num(s, c"longitude".as_ptr().cast_mut());
        snprintf(
            &raw mut (*form).city as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            if !city.is_null() {
                text(city, c"name".as_ptr().cast_mut())
            } else {
                c"Custom".as_ptr().cast_mut()
            },
        );
        setstr(
            changes,
            c"_city".as_ptr().cast_mut(),
            &raw mut (*form).city as *mut i8,
        );
        refresh_inspector_field(h, c"_city".as_ptr().cast_mut());
    }
    let season: *mut i8 = text(o, c"_season".as_ptr().cast_mut());
    let time: *mut i8 = text(o, c"_hour".as_ptr().cast_mut());
    let today: bool = strcmp(season, c"today".as_ptr().cast_mut()) == 0;
    let now: bool = strcmp(time, c"now".as_ptr().cast_mut()) == 0;
    if (today as i32) != 0 || (now as i32) != 0 {
        let mut utc: _FILETIME = _FILETIME::default();
        GetSystemTimeAsFileTime(&raw mut utc);
        let automatic: bool = option(o, c"auto".as_ptr().cast_mut(), true);
        solar_date(s, o, utc);
        if now {
            clock_field(o);
        } else {
            setbool(o, c"auto".as_ptr().cast_mut(), automatic);
        }
    } else if (*season as i32) != 0 && !(strcmp(season, c"custom".as_ptr().cast_mut()) == 0) {
        if let Some((y, _, _)) = calendar(PlanRef::from_raw(o)) {
            let md: i32 = atoi(season);
            date_value(PlanEdit::from_raw(o), y, md / 100, md % 100);
        }
    }
    if (now as i32) != 0
        || ((*season as i32) != 0 && !(strcmp(season, c"custom".as_ptr().cast_mut()) == 0))
    {
        setstr(
            changes,
            c"date".as_ptr().cast_mut(),
            text(o, c"date".as_ptr().cast_mut()),
        );
        setstr(
            changes,
            c"_season".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        );
        refresh_inspector_field(h, c"date".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_season".as_ptr().cast_mut());
    }
    let mut polar_message: bool = false;
    let day: SolarDay = day_at(PlanRef::from_raw(s), PlanRef::from_raw(o));
    if (*time as i32) != 0 && !(strcmp(time, c"custom".as_ptr().cast_mut()) == 0) {
        if day.polar != 0
            && (strcmp(time, c"rise".as_ptr().cast_mut()) == 0
                || strcmp(time, c"set".as_ptr().cast_mut()) == 0)
        {
            polar_message = true;
        } else {
            if !now {
                let minutes: f64 = if strcmp(time, c"rise".as_ptr().cast_mut()) == 0 {
                    day.rise
                } else {
                    (if strcmp(time, c"noon".as_ptr().cast_mut()) == 0 {
                        day.noon
                    } else {
                        (if strcmp(time, c"set".as_ptr().cast_mut()) == 0 {
                            day.set
                        } else {
                            (atoi(time) as f64)
                        })
                    })
                };
                setnum(
                    o,
                    c"minutes".as_ptr().cast_mut(),
                    clamp(round(minutes), 0.0f64, 1439.0f64),
                );
                clock_field(o);
            }
            setstr(
                changes,
                c"_time".as_ptr().cast_mut(),
                text(o, c"_time".as_ptr().cast_mut()),
            );
            setbool(changes, c"auto".as_ptr().cast_mut(), true);
            setbool(o, c"auto".as_ptr().cast_mut(), true);
            refresh_inspector_field(h, c"_time".as_ptr().cast_mut());
            refresh_inspector_field(h, c"auto".as_ptr().cast_mut());
        }
        setstr(
            changes,
            c"_hour".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        );
        refresh_inspector_field(h, c"_hour".as_ptr().cast_mut());
    }
    if !read_clock(o) {
        SetDlgItemTextW(
            h,
            13,
            wide_ptr!("Enter a real date (YYYY-MM-DD) and a time from 00:00 to 23:59."),
        );
        drop(s);
        drop(o);
        return;
    }
    let mut daylight: [i8; 160] = [0; 160];
    let mut details: [i8; 160] = [0; 160];
    describe_day(&raw mut daylight as *mut i8, s, o);
    let noon: i32 = (((round(day.noon) as i32) % 1440) + 1440) % 1440;
    let minutes: i32 = if day.polar != 0 {
        (if day.polar > 0 { 1440 } else { 0 })
    } else {
        (clamp(round(day.set - day.rise), 0.0f64, 1440.0f64) as i32)
    };
    let clock = PlanRef::from_raw(o);
    let dst = calendar(clock)
        .is_some_and(|(y, m, d)| day_offset((*form).lat, (*form).lon, clock, y, m, d) != 0);
    snprintf(
        &raw mut details as *mut i8,
        size_of::<[i8; 160]>(),
        c"Noon %02d:%02d, daylight %d h %02d min, %s"
            .as_ptr()
            .cast_mut(),
        noon / 60,
        noon % 60,
        minutes / 60,
        minutes % 60,
        if (dst as i32) != 0 {
            c"daylight saving".as_ptr().cast_mut()
        } else {
            c"standard time".as_ptr().cast_mut()
        },
    );
    setstr(
        changes,
        c"_day".as_ptr().cast_mut(),
        &raw mut daylight as *mut i8,
    );
    setstr(
        changes,
        c"_details".as_ptr().cast_mut(),
        &raw mut details as *mut i8,
    );
    refresh_inspector_field(h, c"_day".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_details".as_ptr().cast_mut());
    if polar_message {
        SetDlgItemTextW(
            h,
            13,
            wide_ptr!("There is no sunrise or sunset here on this date."),
        );
    }
    let preview: *mut Json = node(OBJECT);
    sun_time_mode(preview);
    put(s, c"sun".as_ptr().cast_mut(), o);
    put(preview, c"_location".as_ptr().cast_mut(), s);
    if json_stamp(0u64, app().render_preview.get()) == json_stamp(0u64, preview) {
        drop(preview);
        return;
    }
    drop(app().render_preview.get());
    app().render_preview.set(preview);
    app().rebuild.set(true);
    redraw();
}

unsafe fn location_dialog() {
    let s: *mut Json = settings(plan());
    let sun: *mut Json = get(s, c"sun".as_ptr().cast_mut());
    let cities: *mut Json = property(scene_library().data, c"render.cities".as_ptr().cast_mut());
    let o: *mut Json = copy(sun);
    let items: *mut Json = node(ARRAY);
    push(items, string_value(c"Custom".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while i < count(cities) {
            push(
                items,
                string_value(text(at(cities, i), c"name".as_ptr().cast_mut())),
            );
            i += 1;
        }
    }
    let mut city: *mut Json = preset(s);
    setstr(
        o,
        c"_city".as_ptr().cast_mut(),
        if !city.is_null() {
            text(city, c"name".as_ptr().cast_mut())
        } else {
            c"Custom".as_ptr().cast_mut()
        },
    );
    setnum(
        o,
        c"_lat".as_ptr().cast_mut(),
        num(s, c"latitude".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"_lon".as_ptr().cast_mut(),
        num(s, c"longitude".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"_north".as_ptr().cast_mut(),
        num(s, c"northAngle".as_ptr().cast_mut()),
    );
    clock_field(o);
    let mut fields: [Setting; 15] = [Setting { page: wide_ptr!("Sun"), path: c"_city".as_ptr().cast_mut(), label: wide_ptr!("Location preset"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: items }, Setting { page: wide_ptr!("Sun"), path: c"date".as_ptr().cast_mut(), label: wide_ptr!("Date (YYYY-MM-DD)"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"_time".as_ptr().cast_mut(), label: wide_ptr!("Time (HH:MM)"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"utcOffset".as_ptr().cast_mut(), label: wide_ptr!("Standard UTC offset (hours)"), type_: REAL_VALUE, initial: 0.0f64, min:   -12i32  as f64 , max: 14.0f64, ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"dst".as_ptr().cast_mut(), label: wide_ptr!("Observe daylight saving time"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"_season".as_ptr().cast_mut(), label: wide_ptr!("Quick date"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"custom=Choose a date|today=Today|320=March 20|621=June 21|922=September 22|1221=December 21".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"_hour".as_ptr().cast_mut(), label: wide_ptr!("Quick time"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"custom=Choose a time|rise=Sunrise|540=9 AM|noon=Solar noon|900=3 PM|set=Sunset|now=Now".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"_day".as_ptr().cast_mut(), label: wide_ptr!("Current sun"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Sun"), path: c"_details".as_ptr().cast_mut(), label: wide_ptr!("Daylight"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"_lat".as_ptr().cast_mut(), label: wide_ptr!("Latitude (north positive)"), type_: REAL_VALUE, initial: 0.0f64, min:   -90i32  as f64 , max: 90.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"_lon".as_ptr().cast_mut(), label: wide_ptr!("Longitude (east positive)"), type_: REAL_VALUE, initial: 0.0f64, min:   -180i32  as f64 , max: 180.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"_north".as_ptr().cast_mut(), label: wide_ptr!("True north (degrees clockwise)"), type_: REAL_VALUE, initial: 0.0f64, min:   -360i32  as f64 , max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"auto".as_ptr().cast_mut(), label: wide_ptr!("Calculate sunlight from date and time"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"azimuth".as_ptr().cast_mut(), label: wide_ptr!("Manual azimuth (degrees)"), type_: REAL_VALUE, initial: 225.0f64, min: 0.0f64, max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"elevation".as_ptr().cast_mut(), label: wide_ptr!("Manual altitude (degrees)"), type_: REAL_VALUE, initial: 45.0f64, min:   -90i32  as f64 , max: 90.0f64, ..Default::default() }];
    let mut form: SiteClock = SiteClock {
        initial: o,
        lat: num(s, c"latitude".as_ptr().cast_mut()),
        lon: num(s, c"longitude".as_ptr().cast_mut()),
        ..Default::default()
    };
    snprintf(
        &raw mut form.city as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        text(o, c"_city".as_ptr().cast_mut()),
    );
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Sun Date, Time and Location"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 15]>() / size_of::<Setting>()) as i32),
        context: &raw mut form as *mut c_void,
        on_edit: Some(clock_preview),
        ..Default::default()
    };
    let before: *mut Json = app().render_preview.get();
    app().render_preview.set(null_mut::<Json>());
    let mut apply: bool = false;
    'cycle2: while inspect_settings(&raw mut ui) {
        if !read_clock(o) {
            notice(wide_ptr!(
                "Enter a valid date and a 24-hour time, such as 14:30."
            ));
            {
                continue 'cycle2;
            }
        }
        apply = true;
        break 'cycle2;
    }
    drop(app().render_preview.get());
    app().render_preview.set(before);
    app().rebuild.set(true);
    if apply {
        clock_site(s, o);
        city = preset(s);
        if !city.is_null() {
            setstr(
                o,
                c"city".as_ptr().cast_mut(),
                text(city, c"name".as_ptr().cast_mut()),
            );
        } else {
            unset(o, c"city".as_ptr().cast_mut());
        }
        let mut keys: [*mut i8; 8] = [
            c"_lat".as_ptr().cast_mut(),
            c"_lon".as_ptr().cast_mut(),
            c"_north".as_ptr().cast_mut(),
            c"_city".as_ptr().cast_mut(),
            c"_season".as_ptr().cast_mut(),
            c"_hour".as_ptr().cast_mut(),
            c"_day".as_ptr().cast_mut(),
            c"_details".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                unset(o, keys[i as usize]);
                i += 1;
            }
        }
        put(s, c"sun".as_ptr().cast_mut(), copy(o));
        let patch: *mut Json = node(OBJECT);
        sun_time_mode(patch);
        render_change(patch);
        drop(patch);
        changed(true);
    } else {
        redraw();
    }
    drop(items);
    drop(o);
}

#[no_mangle]
pub unsafe extern "C" fn solar_specification(o: *mut Json) -> bool {
    let angle: *mut Json = solar_source(o);
    if angle.is_null() {
        return false;
    }
    if angle != o {
        let mut label: [i8; 96] = [0; 96];
        let m: i32 = num(angle, c"minutes".as_ptr().cast_mut()) as i32;
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 96]>(),
            c"%s %02d:%02d".as_ptr().cast_mut(),
            text(angle, c"date".as_ptr().cast_mut()),
            m / 60,
            m % 60,
        );
        let mut fields: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Shadow"),
                path: c"_angle".as_ptr().cast_mut(),
                label: wide_ptr!("Sun Angle"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut label as *mut i8,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Shadow"),
                path: c"_action".as_ptr().cast_mut(),
                label: wide_ptr!("Action"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"keep=Keep shadow|update=Make Shadow|delete=Delete Shadow"
                    .as_ptr()
                    .cast_mut(),
                ..Default::default()
            },
        ];
        let edit: *mut Json = node(OBJECT);
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Sun Shadow"),
            target: edit,
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            ..Default::default()
        };
        if (inspect_settings(&raw mut ui) as i32) != 0
            && ((is(
                edit,
                c"_action".as_ptr().cast_mut(),
                c"update".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || (is(
                    edit,
                    c"_action".as_ptr().cast_mut(),
                    c"delete".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
        {
            select_one(angle);
            solar_command(
                if (is(
                    edit,
                    c"_action".as_ptr().cast_mut(),
                    c"update".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    SUN_SHAPE
                } else {
                    SUN_CLEAR
                },
            );
        }
        drop(edit);
        return true;
    }
    let draft: *mut Json = copy(o);
    clock_field(draft);
    let mut info: [i8; 160] = [0; 160];
    describe_day(&raw mut info as *mut i8, settings(plan()), draft);
    let mut fields: [Setting; 16] = [
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"date".as_ptr().cast_mut(),
            label: wide_ptr!("Date (YYYY-MM-DD)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"_time".as_ptr().cast_mut(),
            label: wide_ptr!("Time (HH:MM)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"utcOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Standard UTC offset (hours)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -12i32 as f64,
            max: 14.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"dst".as_ptr().cast_mut(),
            label: wide_ptr!("Observe daylight saving time"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"_day".as_ptr().cast_mut(),
            label: wide_ptr!("Current sun"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Arrow length"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 6.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"showDate".as_ptr().cast_mut(),
            label: wide_ptr!("Show date and time"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"lineColor".as_ptr().cast_mut(),
            label: wide_ptr!("Line color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"fillColor".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"alwaysUpdate".as_ptr().cast_mut(),
            label: wide_ptr!("Update shadow when the plan changes"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"castsShadows".as_ptr().cast_mut(),
            label: wide_ptr!("Cast shadows in 3D"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Sunlight color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"intensity".as_ptr().cast_mut(),
            label: wide_ptr!("Intensity"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 4.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"at.x".as_ptr().cast_mut(),
            label: wide_ptr!("X position"),
            type_: DISTANCE,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"at.y".as_ptr().cast_mut(),
            label: wide_ptr!("Y position"),
            type_: DISTANCE,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"_shadow".as_ptr().cast_mut(),
            label: wide_ptr!("Plan shadow"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"keep=Keep current|make=Make Shadow|clear=Delete Shadow"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Sun Angle"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 16]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    'cycle1: while inspect_settings(&raw mut ui) {
        if !read_clock(draft) {
            notice(wide_ptr!("Enter a valid date and 24-hour time."));
            {
                continue 'cycle1;
            }
        }
        let make: bool = is(
            draft,
            c"_shadow".as_ptr().cast_mut(),
            c"make".as_ptr().cast_mut(),
        );
        let clear: bool = is(
            draft,
            c"_shadow".as_ptr().cast_mut(),
            c"clear".as_ptr().cast_mut(),
        );
        unset(draft, c"_shadow".as_ptr().cast_mut());
        if ((make as i32) != 0 || (clear as i32) != 0)
            && (item_locked(get(get(plan(), c"sunShadows".as_ptr().cast_mut()), id(o))) as i32) != 0
        {
            notice(wide_ptr!(
                "Unlock the shadow's layer before changing its outline."
            ));
            {
                continue 'cycle1;
            }
        }
        if (((make as i32) != 0 || (clear as i32) != 0) && shadow_set(plan(), draft, make) < 0) {
            clock_field(draft);
            notice(wide_ptr!(
                "The projected shadow is too complex for the plan."
            ));
            {
                continue 'cycle1;
            }
        }
        merge_fields(o, draft);
        changed(true);
        break 'cycle1;
    }
    drop(draft);
    return true;
}

unsafe fn sunlight_dialog() {
    let opts: *mut Json = render_options(plan(), app().lens.get());
    let draft: *mut Json = node(OBJECT);
    let list: *mut Json = node(ARRAY);
    let angles: *mut Json = get(plan(), c"sunAngles".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(angles) {
            {
                let a: *mut Json = at(angles, i);
                let row: *mut Json = push(list, node(OBJECT));
                let t: i32 = num(a, c"minutes".as_ptr().cast_mut()) as i32;
                let mut name: [i8; 128] = [0; 128];
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 128]>(),
                    c"%d. %s %02d:%02d".as_ptr().cast_mut(),
                    i + 1,
                    text(a, c"date".as_ptr().cast_mut()),
                    t / 60,
                    t % 60,
                );
                setstr(row, c"id".as_ptr().cast_mut(), id(a));
                setstr(row, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
            }
            i += 1;
        }
    }
    if count(list) != 0 && (*text(opts, c"sunAngleId".as_ptr().cast_mut())) == 0 {
        setstr(opts, c"sunAngleId".as_ptr().cast_mut(), id(at(list, 0)));
    }
    let mut fields: [Setting; 16] = [
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunlight".as_ptr().cast_mut(),
            label: wide_ptr!("Sunlight"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunSource".as_ptr().cast_mut(),
            label: wide_ptr!("Source"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if count(list) != 0 {
                c"generic=General|angle=Sun Angle arrow".as_ptr().cast_mut()
            } else {
                c"generic=General".as_ptr().cast_mut()
            },
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunMode".as_ptr().cast_mut(),
            label: wide_ptr!("General sunlight"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"time=Date and time|fixed=Fixed direction"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunFollowsCamera".as_ptr().cast_mut(),
            label: wide_ptr!("Follow camera"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunDirection".as_ptr().cast_mut(),
            label: wide_ptr!("Direction (degrees)"),
            type_: REAL_VALUE,
            initial: 45.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunTilt".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt (negative shines down)"),
            type_: REAL_VALUE,
            initial: -45i32 as f64,
            min: -90i32 as f64,
            max: 90.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Intensity"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 4.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"sunColor".as_ptr().cast_mut(),
            label: wide_ptr!("Sunlight color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Light"),
            path: c"shadows".as_ptr().cast_mut(),
            label: wide_ptr!("Cast shadows"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"shadowIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow intensity"),
            type_: REAL_VALUE,
            initial: 0.55f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"moonAzimuth".as_ptr().cast_mut(),
            label: wide_ptr!("Moon azimuth (-1 for auto)"),
            type_: REAL_VALUE,
            initial: -1i32 as f64,
            min: -1i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"moonElevation".as_ptr().cast_mut(),
            label: wide_ptr!("Moon elevation"),
            type_: REAL_VALUE,
            initial: 38.0f64,
            min: 1.0f64,
            max: 90.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"nightLights".as_ptr().cast_mut(),
            label: wide_ptr!("Interior lights after sunset"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"clouds".as_ptr().cast_mut(),
            label: wide_ptr!("Cloud coverage"),
            type_: REAL_VALUE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sky"),
            path: c"_resetSun".as_ptr().cast_mut(),
            label: wide_ptr!("General sunlight"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Reset to Defaults".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Sun Angle"),
            path: c"sunAngleId".as_ptr().cast_mut(),
            label: wide_ptr!("Sun Angle arrow"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: list,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Adjust Sunlight"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: (((size_of::<[Setting; 16]>() / size_of::<Setting>()) as i32)
            - (if count(list) != 0 { 0 } else { 1 })),
        defaults: opts,
        ..Default::default()
    };
    if inspect_render(&raw mut ui) {
        render_change(draft);
    }
    drop(opts);
    drop(list);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn solar_click(pos: V) -> bool {
    if app().variant.get() != SUN_ANGLE {
        return false;
    }
    let o: *mut Json = new_sun_angle(plan(), floor_data(), pos);
    set_tool(SELECT_TOOL);
    if o.is_null() {
        notice(wide_ptr!(
            "Place a sun angle on the first floor or the level directly below it."
        ));
        return true;
    }
    select_one(o);
    changed(true);
    return true;
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
struct Study {
    clock: Option<RefCell<json::Owned>>,
    first: Cell<f64>,
    last: Cell<f64>,
    speed: Cell<f64>,
    position: Cell<f64>,
    year: Cell<bool>,
    loop_: Cell<bool>,
    playing: Cell<bool>,
    filling: Cell<bool>,
    previous: Cell<u64>,
    bar: Cell<*mut c_void>,
    minutes: Cell<i32>,
    date: Cell<[i8; 16]>,
}

impl Study {
    fn calendar(&self) -> Option<(i32, i32, i32)> {
        parse_day(fixed_cstr(&self.date.get()).to_bytes())
    }

    fn from_sun(sun: PlanRef<'_>) -> Option<Self> {
        Some(Self {
            clock: Some(RefCell::new(sun.duplicate()?)),
            minutes: Cell::new(clamp(sun.num(c"minutes"), 0., 1439.) as i32),
            date: Cell::new(fixed_text(sun.text(c"date"))),
            ..Default::default()
        })
    }

    fn sun(&self) -> *mut Json {
        self.clock
            .as_ref()
            .map_or(null_mut(), |clock| clock.borrow_mut().as_mut_ptr())
    }
}

thread_local! {
    // A callback keeps the old clock alive even if it dismisses the study.
    static STUDY:RefCell<Rc<Study>>=RefCell::default();
}

fn active_study() -> Rc<Study> {
    STUDY.with_borrow(Rc::clone)
}

pub(crate) fn study_sun(drawing: PlanRef<'_>, options: PlanRef<'_>, forward: V3) -> Sunlight {
    let study = active_study();
    let clock = study
        .clock
        .as_ref()
        .and_then(|clock| clock.try_borrow().ok());
    let preview = clock
        .as_ref()
        .map_or(PlanRef::empty(), |owner| owner.view());
    sunlight(drawing, options, forward, preview)
}

struct SuspendedStudy(Rc<Study>);

impl Drop for SuspendedStudy {
    fn drop(&mut self) {
        STUDY.set(Rc::clone(&self.0));
    }
}

static DAY_SPEED: [i32; 5] = [15, 30, 60, 120, 240];
static YEAR_SPEED: [i32; 4] = [7, 15, 30, 61];
const DAY_NAMES: [*mut u16; 5] = [
    wide_ptr!("15 min / second"),
    wide_ptr!("30 min / second"),
    wide_ptr!("1 hour / second"),
    wide_ptr!("2 hours / second"),
    wide_ptr!("4 hours / second"),
];
const YEAR_NAMES: [*mut u16; 4] = [
    wide_ptr!("1 week / second"),
    wide_ptr!("2 weeks / second"),
    wide_ptr!("1 month / second"),
    wide_ptr!("2 months / second"),
];
#[no_mangle]
pub extern "C" fn study_running() -> bool {
    active_study().clock.is_some()
}

#[no_mangle]
pub extern "C" fn study_time() -> *mut Json {
    let study = active_study();
    return study.sun();
}

// Wrap the strip onto additional rows in a narrow view, allowing the clock
// and the time slider to take any remaining space on their rows.

#[no_mangle]
pub unsafe extern "C" fn solar_arrange(view: tagRECT) -> i32 {
    let study = active_study();
    let h: *mut c_void = study.bar.get();
    if h.is_null() {
        return 0;
    }
    let mut scale: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: 400,
        bottom: 400,
    };
    MapDialogRect(h, &raw mut scale);
    let width: i32 = fmax(1.0f64, (view.right - view.left) as f64) as i32;
    let span: i32 = MulDiv(width, 400, scale.right);
    let mut id0: [i32; 10] = [
        10,
        if (study.year.get() as i32) != 0 {
            12
        } else {
            11
        },
        13,
        14,
        15,
        16,
        17,
        18,
        19,
        2,
    ];
    let mut size: [i32; 10] = [94, 87, 93, 39, 128, 70, 40, 68, 77, 40];
    let mut y: i32 = 3;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 10]>() / size_of::<i32>()) as i32)) {
            let start: i32 = i;
            let mut used: i32 = 4;
            let mut flex: i32 = -1i32;
            loop {
                {
                    if i == 4 || i == 5 {
                        flex = i;
                    }
                    used += size[{
                        let old = i;
                        i += 1;
                        old
                    } as usize]
                        + 3;
                }
                if !(i < ((size_of::<[i32; 10]>() / size_of::<i32>()) as i32)
                    && i != 5
                    && used + size[i as usize] + 3 <= span)
                {
                    break;
                }
            }
            let mut left: i32 = 4;
            {
                let mut j: i32 = start;
                while j < i {
                    {
                        let w: i32 = fmax(
                            1.0f64,
                            fmin(
                                (span - left - 3) as f64,
                                (size[j as usize] + (if j == flex { (span - used) } else { 0 }))
                                    as f64,
                            ),
                        ) as i32;
                        let mut r: tagRECT = tagRECT {
                            left: left,
                            top: y,
                            right: left + w,
                            bottom: y + (if j == 0 || j == 2 { 120 } else { 17 }),
                        };
                        MapDialogRect(h, &raw mut r);
                        MoveWindow(
                            GetDlgItem(h, id0[j as usize]),
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            1,
                        );
                        left += w + 3;
                    }
                    j += 1;
                }
            }
            y += 20;
        }
    }
    let height: i32 = MulDiv(y, scale.bottom, 400);
    MoveWindow(h, view.left, view.bottom - height, width, height, 1);
    return clamp(
        height as f64,
        0.0f64,
        fmax(0.0f64, (view.bottom - view.top - 1) as f64),
    ) as i32;
}

unsafe fn study_close() {
    let study = active_study();
    if study.sun().is_null() {
        return;
    }
    if !app().main.get().is_null() {
        KillTimer(app().main.get(), 6u64);
    }
    let bar: *mut c_void = study.bar.get();
    let focus: bool = !bar.is_null() && (GetFocus() == bar || IsChild(bar, GetFocus()) != 0);
    STUDY.take();
    if !bar.is_null() {
        DestroyWindow(bar);
        if focus {
            SetFocus(if app().view.get() == PLAN_VIEW {
                app().canvas.get()
            } else {
                app().gl.get()
            });
        }
        arrange_windows();
    }
}

#[no_mangle]
pub unsafe extern "C" fn solar_stop() -> bool {
    let study = active_study();
    if study.sun().is_null() {
        return false;
    }
    study_close();
    update_ui();
    redraw();
    return true;
}

unsafe fn show_time() {
    let study = active_study();
    if study.year.get() {
        solar_year_day(study.sun(), study.position.get() as i32);
    } else {
        setnum(
            study.sun(),
            c"minutes".as_ptr().cast_mut(),
            round(study.position.get()),
        );
    }
    let minutes: i32 = num(study.sun(), c"minutes".as_ptr().cast_mut()) as i32;
    let a: V = solar_at(settings(plan()), study.sun());
    let mut when: [u16; 32] = [0; 32];
    let mut label: [u16; 320] = [0; 320];
    let mut place: [u16; 128] = [0; 128];
    let mut sun: [u16; 64] = [0; 64];
    hour_label(minutes, &raw mut when as *mut u16);
    write_wide(&mut place, PlanRef::from_raw(study.sun()).text(c"city"));
    if a.y > (-1i32 as f64) {
        swprintf(
            &raw mut sun as *mut u16,
            (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Sun %.0f°  Azimuth %.0f°"),
            a.y,
            a.x,
        );
    } else {
        wcscpy(&raw mut sun as *mut u16, wide_ptr!("Sun below the horizon"));
    }
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 320]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%hs   %ls    %ls%ls%ls"),
        text(study.sun(), c"date".as_ptr().cast_mut()),
        &raw mut when as *mut u16,
        &raw mut sun as *mut u16,
        if (*(&raw mut place as *mut u16) as i32) != 0 {
            wide_ptr!("    ")
        } else {
            wide_ptr!("")
        },
        &raw mut place as *mut u16,
    );
    let h: *mut c_void = study.bar.get();
    if !h.is_null() {
        SetDlgItemTextW(h, 15, &raw mut label as *mut u16);
        SetDlgItemTextW(
            h,
            17,
            if (study.playing.get() as i32) != 0 {
                wide_ptr!("Pause")
            } else {
                wide_ptr!("Play")
            },
        );
        SendDlgItemMessageW(
            h,
            16,
            (1024 + 5) as u32,
            1u64,
            (if (study.year.get() as i32) != 0 {
                floor(study.position.get())
            } else {
                round(study.position.get())
            }) as i64,
        );
    } else if !app().status.get().is_null() {
        SetWindowTextW(app().status.get(), &raw mut label as *mut u16);
    }
    redraw();
}

unsafe fn pause_study() {
    let study = active_study();
    if !app().main.get().is_null() {
        KillTimer(app().main.get(), 6u64);
    }
    study.playing.set(false);
}

unsafe fn play_study(now: u64) -> bool {
    let study = active_study();
    if !app().main.get().is_null() && SetTimer(app().main.get(), 6u64, 40u32, None) == 0 {
        return false;
    }
    if study.position.get() >= study.last.get() && !study.loop_.get() {
        study.position.set(study.first.get());
    }
    study.playing.set(true);
    study.previous.set(now);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn solar_tick(now: u64) {
    let study = active_study();
    if study.sun().is_null() || !study.playing.get() {
        return;
    }
    let elapsed: f64 = if now > study.previous.get() {
        (((now - study.previous.get()) as f64) * 0.001f64)
    } else {
        0.0f64
    };
    study.previous.set(now);
    if app().printing.get() {
        return;
    }
    let mut t: f64 = study.position.get() + elapsed * study.speed.get();
    if t > study.last.get() {
        if study.loop_.get() {
            t = study.first.get()
                + fmod(
                    t - study.first.get(),
                    fmax(1.0f64, study.last.get() - study.first.get()),
                );
        } else if !study.bar.get().is_null() {
            pause_study();
            t = study.last.get();
        } else {
            solar_stop();
            return;
        }
    }
    study.position.set(t);
    show_time();
}

unsafe fn study_range(year: bool, use_date: bool) {
    let study = active_study();
    let Some((y, m, d)) = study.calendar() else {
        return;
    };
    setstr(
        study.sun(),
        c"date".as_ptr().cast_mut(),
        study.date.get().as_mut_ptr(),
    );
    setnum(
        study.sun(),
        c"minutes".as_ptr().cast_mut(),
        study.minutes.get() as f64,
    );
    study.first.set(0.0f64);
    study.last.set(1439.0f64);
    study.year.set(year);
    if year {
        study
            .last
            .set(julian(y + 1, 1, 1) - julian(y, 1, 1) - 1.0f64);
    } else {
        let day: SolarDay = solar_day(settings(plan()), study.sun());
        if day.polar == 0 {
            study.first.set(clamp(
                floor((day.rise - 20.0f64) / 5.0f64) * 5.0f64,
                0.0f64,
                1438.0f64,
            ));
            study.last.set(clamp(
                ceil((day.set + 20.0f64) / 5.0f64) * 5.0f64,
                study.first.get() + 1.0f64,
                1439.0f64,
            ));
        }
    }
    study
        .position
        .set(if (year as i32) != 0 && (use_date as i32) != 0 {
            (julian(y, m, d) - julian(y, 1, 1))
        } else {
            study.first.get()
        });
    if !study.bar.get().is_null() {
        SendDlgItemMessageW(
            study.bar.get(),
            16,
            (1024 + 6) as u32,
            1u64,
            ((((((((study.first.get() as i32) as u64) & 65535u64) as u16) as u32)
                | ((((((study.last.get() as i32) as u64) & 65535u64) as u16) as u32) << 16))
                as i32) as i64),
        );
        SendDlgItemMessageW(
            study.bar.get(),
            16,
            (1024 + 20) as u32,
            (if (year as i32) != 0 { 30 } else { 60 }) as u64,
            0i64,
        );
        SendDlgItemMessageW(
            study.bar.get(),
            16,
            (1024 + 21) as u32,
            0u64,
            (if (year as i32) != 0 { 7 } else { 30 }) as i64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn solar_begin(
    sun: *mut Json,
    year: bool,
    speed: f64,
    loop_: bool,
    now: u64,
) -> bool {
    if (calendar(PlanRef::from_raw(sun)).is_none()
        || !(fpclassify(2, 1, -1i32, -2i32, 0, speed as f64) <= 0)
        || speed <= 0.0f64)
    {
        return false;
    }
    let Some(next) = Study::from_sun(PlanRef::from_raw(sun)) else {
        return false;
    };
    solar_stop();
    next.speed.set(speed);
    next.loop_.set(loop_);
    setbool(next.sun(), c"auto".as_ptr().cast_mut(), true);
    STUDY.set(Rc::new(next));
    study_range(year, false);
    if !play_study(now) {
        study_close();
        return false;
    }
    update_ui();
    show_time();
    return true;
}

unsafe fn switch_period(h: *mut c_void, year: bool) {
    let study = active_study();
    study.filling.set(true);
    let speed: *mut c_void = GetDlgItem(h, 13);
    ((SendMessageW(speed, 331u32, 0u64, 0i64) as u32) as i32);
    if year {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                ((SendMessageW(speed, 323u32, 0u64, YEAR_NAMES[i as usize] as i64) as u32) as i32);
                i += 1;
            }
        }
    } else {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
                ((SendMessageW(speed, 323u32, 0u64, DAY_NAMES[i as usize] as i64) as u32) as i32);
                i += 1;
            }
        }
    }
    ((SendMessageW(speed, 334u32, 2u64, 0i64) as u32) as i32);
    study.speed.set(
        (if (year as i32) != 0 {
            YEAR_SPEED[2]
        } else {
            DAY_SPEED[2]
        }) as f64,
    );
    ShowWindow(GetDlgItem(h, 11), if (year as i32) != 0 { 0 } else { 5 });
    ShowWindow(GetDlgItem(h, 12), if (year as i32) != 0 { 5 } else { 0 });
    study_range(year, true);
    study.filling.set(false);
    show_time();
}

unsafe fn keep_study_time() {
    let study = active_study();
    pause_study();
    let sun: *mut Json = get(settings(plan()), c"sun".as_ptr().cast_mut());
    setstr(
        sun,
        c"date".as_ptr().cast_mut(),
        text(study.sun(), c"date".as_ptr().cast_mut()),
    );
    setnum(
        sun,
        c"minutes".as_ptr().cast_mut(),
        num(study.sun(), c"minutes".as_ptr().cast_mut()),
    );
    setbool(sun, c"auto".as_ptr().cast_mut(), true);
    changed(true);
    if study_running() {
        show_time();
    }
}

unsafe extern "C" fn study_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let study = active_study();
    lp;
    if msg == 272u32 {
        study.bar.set(h);
        study.filling.set(true);
        SetWindowLongPtrW(h, -12i32, SUN_STUDY as i64);
        let mode: *mut c_void = GetDlgItem(h, 10);
        ((SendMessageW(mode, 323u32, 0u64, wide_ptr!("Sunrise to sunset") as i64) as u32) as i32);
        ((SendMessageW(mode, 323u32, 0u64, wide_ptr!("Year") as i64) as u32) as i32);
        ((SendMessageW(mode, 334u32, 0u64, 0i64) as u32) as i32);
        let mut t: _SYSTEMTIME = _SYSTEMTIME::default();
        if let Some((y, m, d)) = study.calendar() {
            t.wYear = y as u16;
            t.wMonth = m as u16;
            t.wDay = d as u16;
        } else {
            GetLocalTime(&raw mut t);
        }
        t.wHour = (study.minutes.get() / 60) as u16;
        t.wMinute = (study.minutes.get() % 60) as u16;
        SendDlgItemMessageW(
            h,
            11,
            (4096 + 50) as u32,
            0u64,
            wide_ptr!("yyyy-MM-dd") as i64,
        );
        SendDlgItemMessageW(
            h,
            12,
            (4096 + 50) as u32,
            0u64,
            (if units(plan()) >= MM {
                wide_ptr!("HH:mm")
            } else {
                wide_ptr!("h:mm tt")
            }) as i64,
        );
        SendDlgItemMessageW(h, 11, (4096 + 2) as u32, 0u64, &raw mut t as i64);
        SendDlgItemMessageW(h, 12, (4096 + 2) as u32, 0u64, &raw mut t as i64);
        CheckDlgButton(
            h,
            14,
            (if (study.loop_.get() as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
        switch_period(h, false);
        return 0i64;
    }
    if msg == 130u32 && h == study.bar.get() {
        if !app().main.get().is_null() {
            KillTimer(app().main.get(), 6u64);
        }
        STUDY.take();
        return 0i64;
    }
    if (study.filling.get() as i32) != 0 || study.bar.get() != h || study.sun().is_null() {
        return 0i64;
    }
    if msg == 276u32 && (lp as *mut c_void) == GetDlgItem(h, 16) {
        pause_study();
        study.position.set(clamp(
            SendDlgItemMessageW(h, 16, 1024u32, 0u64, 0i64) as f64,
            study.first.get(),
            study.last.get(),
        ));
        show_time();
        return 1i64;
    }
    if msg == 78u32 && lp != 0 && (*(lp as *mut tagNMHDR)).code == (-759i32 as u32) {
        let e: *mut tagNMDATETIMECHANGE = lp as *mut tagNMDATETIMECHANGE;
        if (*e).dwFlags != 0u32 {
            return 0i64;
        }
        if wp == 11u64 && !study.year.get() {
            let time = (*e).st;
            let date = format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay);
            let mut bytes = [0i8; 16];
            for (slot, byte) in bytes[..15].iter_mut().zip(date.bytes()) {
                *slot = byte as i8;
            }
            study.date.set(bytes);
            study_range(false, false);
        } else if wp == 12u64 && (study.year.get() as i32) != 0 {
            study
                .minutes
                .set(((*e).st.wHour as i32) * 60 + ((*e).st.wMinute as i32));
            setnum(
                study.sun(),
                c"minutes".as_ptr().cast_mut(),
                study.minutes.get() as f64,
            );
        }
        show_time();
        return 1i64;
    }
    if msg == 16u32 || (msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 2) {
        solar_stop();
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 10 && event == 1 {
        switch_period(
            h,
            ((SendMessageW(GetDlgItem(h, 10), 327u32, 0u64, 0i64) as u32) as i32) == 1,
        );
        arrange_windows();
    } else if cmd == 13 && event == 1 {
        let i: i32 = (SendMessageW(GetDlgItem(h, 13), 327u32, 0u64, 0i64) as u32) as i32;
        if (i >= 0
            && i < (if (study.year.get() as i32) != 0 {
                ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)
            } else {
                ((size_of::<[i32; 5]>() / size_of::<i32>()) as i32)
            }))
        {
            study.speed.set(
                (if (study.year.get() as i32) != 0 {
                    YEAR_SPEED[i as usize]
                } else {
                    DAY_SPEED[i as usize]
                }) as f64,
            );
        }
    } else if cmd == 14 && event == 0 {
        study.loop_.set(IsDlgButtonChecked(h, 14) == 1u32);
    } else if cmd == 17 && event == 0 {
        if study.playing.get() {
            pause_study();
        } else if !play_study(GetTickCount64()) {
            notice(wide_ptr!("Could not resume the sun study."));
        }
        show_time();
    } else if cmd == 18 && event == 0 {
        keep_study_time();
    } else if cmd == 19 && event == 0 {
        export_study();
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn study_dialog() {
    if solar_stop() {
        return;
    }
    if app().view.get() == PLAN_VIEW {
        show_view(ORBIT_VIEW);
    }
    if app().view.get() == PLAN_VIEW
        || !solar_begin(
            get(settings(plan()), c"sun".as_ptr().cast_mut()),
            false,
            60.0f64,
            true,
            GetTickCount64(),
        )
    {
        notice(wide_ptr!("Could not start the sun study."));
        return;
    }
    let h: *mut c_void = CreateDialogParamW(
        app().instance.get(),
        (234u16 as u64) as *mut u16,
        app().main.get(),
        study_proc,
        0i64,
    );
    if h.is_null() {
        solar_stop();
        notice(wide_ptr!("Could not open the sun study controls."));
        return;
    }
    arrange_windows();
    ShowWindow(h, 4);
    update_ui();
}

unsafe fn hourly_path(
    out: *mut u16,
    capacity: usize,
    base: *mut u16,
    sun: *mut Json,
    time: i32,
) -> bool {
    let n: i32 = swprintf(
        out,
        capacity,
        wide_ptr!("%ls-%hs-%02d%02d.png"),
        base,
        text(sun, c"date".as_ptr().cast_mut()),
        time / 60,
        time % 60,
    );
    return (n > 0 && (n as usize) < capacity);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ShadowSheet {
    pub times: [i32; 24],
    pub count: i32,
    pub done: i32,
    pub columns: i32,
    pub fw: i32,
    pub fh: i32,
    pub width: i32,
    pub height: i32,
    pub labels: bool,
    pub cancelled: bool,
    pub dc: *mut c_void,
    pub old: *mut c_void,
    pub bitmap: *mut c_void,
    pub title: *mut c_void,
    pub label: *mut c_void,
    pub border: *mut c_void,
    pub pixels: *mut u8,
    pub files: [*mut c_void; 24],
    pub bytes: i64,
}
// Open each new output exclusively and mark it for deletion until the whole
// sequence is ready. Rollback uses the original handles, never a second
// lookup by filename, so a collision cannot remove somebody else's file.

unsafe fn keep_frame(file: *mut c_void, keep: bool) -> bool {
    let mut info: _FILE_DISPOSITION_INFO = _FILE_DISPOSITION_INFO {
        DeleteFileW: (if (keep as i32) != 0 { 0 } else { 1 }) as u8,
    };
    return (SetFileInformationByHandle(
        file,
        FileDispositionInfo,
        &raw mut info as *mut c_void,
        (size_of::<_FILE_DISPOSITION_INFO>() as u32),
    ) != 0);
}

unsafe fn reserve_frames(
    s: *mut ShadowSheet,
    base: *mut u16,
    sun: *mut Json,
    name: *mut u16,
) -> bool {
    {
        let mut i: i32 = 0;
        while i < (*s).count {
            {
                if !hourly_path(name, PATH_CHARS as usize, base, sun, (*s).times[i as usize]) {
                    return false;
                }
                let file: *mut c_void = CreateFileW(
                    name,
                    (1073741824 | 65536) as u32,
                    0u32,
                    null_mut::<_SECURITY_ATTRIBUTES>(),
                    1u32,
                    128u32,
                    null_mut::<c_void>(),
                );
                if file == ((-1i32 as i64) as *mut c_void) {
                    return false;
                }
                if !keep_frame(file, false) {
                    CloseHandle(file);
                    DeleteFileW(name);
                    return false;
                }
                let fd: i32 = _open_osfhandle(file as isize, (1 | 32768) | 128);
                if fd < 0 {
                    CloseHandle(file);
                    return false;
                }
                if ({
                    let value = _fdopen(fd, c"wb".as_ptr().cast_mut());
                    (*s).files[i as usize] = value;
                    value
                })
                .is_null()
                {
                    _close(fd);
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn prepare_sequence(s: *mut ShadowSheet, base: *mut u16, sun: *mut Json) -> bool {
    let name: *mut u16 = file_buffer();
    let ok: bool = reserve_frames(s, base, sun, name);
    free(name as *mut c_void);
    return ok;
}

unsafe fn finish_sequence(s: *mut ShadowSheet, mut ok: bool) -> bool {
    {
        let mut i: i32 = 0;
        while ((ok as i32) != 0 && i < (*s).count) {
            {
                let file: *mut c_void = (*s).files[i as usize];
                ok = !file.is_null()
                    && (keep_frame(_get_osfhandle(_fileno(file)) as *mut c_void, true) as i32) != 0;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*s).count {
            {
                let file: *mut c_void = (*s).files[i as usize];
                if file.is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !ok {
                    keep_frame(_get_osfhandle(_fileno(file)) as *mut c_void, false);
                }
                fclose(file);
            }
            i += 1;
        }
    }
    return ok;
}

unsafe fn save_frame(s: *mut ShadowSheet) -> bool {
    let file: *mut c_void = (*s).files[(*s).done as usize];
    if !draw_camera(
        (*s).dc,
        tagRECT {
            left: 0,
            top: 0,
            right: (*s).width,
            bottom: (*s).height,
        },
        null_mut::<Json>(),
    ) || GdiFlush() == 0
        || !encode_pixels(
            file,
            (*s).pixels,
            (*s).width,
            (*s).height,
            null_mut::<Json>(),
        )
        || ferror(file) != 0
        || fflush(file) != 0
        || _commit(_fileno(file)) != 0
    {
        return false;
    }
    let bytes: i64 = _ftelli64(file);
    if bytes <= 0i64 {
        return false;
    }
    (*s).bytes += bytes;
    (*s).done += 1;
    return (*s).bytes <= 512i64 * 1024i64 * 1024i64;
}

const STUDY_PADDING: i32 = 12;
const STUDY_HEADER: i32 = 44;
unsafe fn label_font(size: i32) -> *mut c_void {
    return CreateFontW(
        -size,
        0,
        0,
        0,
        600,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        4u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
}

unsafe fn sheet_header(s: *mut ShadowSheet, sun: *mut Json) -> bool {
    let setting: *mut Json = settings(plan());
    (*s).dc = CreateCompatibleDC(null_mut::<c_void>());
    if (*s).dc.is_null() {
        return false;
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO::default();
    bi.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
    bi.bmiHeader.biWidth = (*s).width;
    bi.bmiHeader.biHeight = -(*s).height;
    bi.bmiHeader.biPlanes = 1u16;
    bi.bmiHeader.biBitCount = 32u16;
    (*s).bitmap = CreateDIBSection(
        (*s).dc,
        &raw mut bi,
        0u32,
        &raw mut (*s).pixels as *mut *mut c_void,
        null_mut::<c_void>(),
        0u32,
    );
    (*s).title = label_font(18);
    (*s).label = label_font(14);
    (*s).border = CreateSolidBrush(
        ((((214u8 as i32) | (((211u8 as u16) as i32) << 8)) as u32) | ((202u8 as u32) << 16)),
    );
    if (*s).bitmap.is_null()
        || (*s).title.is_null()
        || (*s).label.is_null()
        || (*s).border.is_null()
        || (*s).pixels.is_null()
    {
        return false;
    }
    (*s).old = SelectObject((*s).dc, (*s).bitmap);
    if (*s).old.is_null() || PatBlt((*s).dc, 0, 0, (*s).width, (*s).height, 16711778u32) == 0 {
        return false;
    }
    if !(*s).files[0].is_null() {
        return true;
    }
    let old: *mut c_void = SelectObject((*s).dc, (*s).title);
    SetBkMode((*s).dc, 1);
    SetTextColor(
        (*s).dc,
        ((((42u8 as i32) | (((41u8 as u16) as i32) << 8)) as u32) | ((37u8 as u32) << 16)),
    );
    let mut location: [u16; 256] = [0; 256];
    let mut heading: [u16; 420] = [0; 420];
    if (*text(sun, c"city".as_ptr().cast_mut())) != 0 {
        write_wide(&mut location, PlanRef::from_raw(sun).text(c"city"));
    } else {
        swprintf(
            &raw mut location as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%.2f°, %.2f°"),
            num(setting, c"latitude".as_ptr().cast_mut()),
            num(setting, c"longitude".as_ptr().cast_mut()),
        );
    }
    swprintf(
        &raw mut heading as *mut u16,
        (((size_of::<[u16; 420]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Shadow study - %hs - %ls"),
        text(sun, c"date".as_ptr().cast_mut()),
        &raw mut location as *mut u16,
    );
    let mut title: tagRECT = tagRECT {
        left: STUDY_PADDING,
        top: 4,
        right: (*s).width - STUDY_PADDING,
        bottom: STUDY_HEADER + 4,
    };
    DrawTextW(
        (*s).dc,
        &raw mut heading as *mut u16,
        -1i32,
        &raw mut title,
        (((4 | 32) | 2048) | 32768) as u32,
    );
    SelectObject((*s).dc, old);
    return true;
}

unsafe fn hour_label(time: i32, out: *mut u16) {
    let hour: i32 = time / 60;
    if units(plan()) >= MM {
        swprintf(out, 32usize, wide_ptr!("%02d:%02d"), hour, time % 60);
    } else {
        swprintf(
            out,
            32usize,
            wide_ptr!("%d:%02d %ls"),
            if (hour % 12) != 0 { (hour % 12) } else { 12 },
            time % 60,
            if hour >= 12 {
                wide_ptr!("PM")
            } else {
                wide_ptr!("AM")
            },
        );
    }
}

unsafe fn sheet_frame(s: *mut ShadowSheet) -> bool {
    let study = active_study();
    let i: i32 = (*s).done;
    let time: i32 = (*s).times[i as usize];
    setnum(study.sun(), c"minutes".as_ptr().cast_mut(), time as f64);
    if !(*s).files[0].is_null() {
        return save_frame(s);
    }
    let x: i32 = STUDY_PADDING + (i % (*s).columns) * ((*s).fw + STUDY_PADDING);
    let y: i32 = STUDY_HEADER + STUDY_PADDING + (i / (*s).columns) * ((*s).fh + STUDY_PADDING);
    let mut r: tagRECT = tagRECT {
        left: x,
        top: y,
        right: x + (*s).fw,
        bottom: y + (*s).fh,
    };
    if !draw_camera((*s).dc, r, null_mut::<Json>()) {
        return false;
    }
    FrameRect((*s).dc, &raw mut r, (*s).border);
    if (*s).labels {
        let mut label: [u16; 32] = [0; 32];
        hour_label(time, &raw mut label as *mut u16);
        let previous: *mut c_void = SelectObject((*s).dc, (*s).label);
        let mut size: tagSIZE = tagSIZE::default();
        GetTextExtentPoint32W(
            (*s).dc,
            &raw mut label as *mut u16,
            wcslen(&raw mut label as *mut u16) as i32,
            &raw mut size,
        );
        let mut box_: tagRECT = tagRECT {
            left: x + 8,
            top: y + 8,
            right: x + 24 + size.cx,
            bottom: y + 32,
        };
        SetBkColor(
            (*s).dc,
            ((((34u8 as i32) | (((37u8 as u16) as i32) << 8)) as u32) | ((44u8 as u32) << 16)),
        );
        SetTextColor(
            (*s).dc,
            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)),
        );
        ExtTextOutW(
            (*s).dc,
            x + 16,
            y + 8 + (24 - size.cy) / 2,
            2u32,
            &raw mut box_,
            &raw mut label as *mut u16,
            wcslen(&raw mut label as *mut u16) as u32,
            null_mut::<i32>(),
        );
        SelectObject((*s).dc, previous);
    }
    (*s).done += 1;
    return true;
}

unsafe extern "C" fn sheet_progress(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let s: *mut ShadowSheet = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ShadowSheet);
    if msg == 272u32 {
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SetWindowTextW(h, wide_ptr!("Rendering Shadow Study"));
        if SetTimer(h, 1u64, 10u32, None) == 0 {
            EndDialog(h, 0i64);
        }
        return 1i64;
    }
    if s.is_null() {
        return 0i64;
    }
    if msg == 16u32 || (msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 2) {
        (*s).cancelled = true;
        KillTimer(h, 1u64);
        EndDialog(h, 2i64);
        return 1i64;
    }
    if msg == 275u32 && wp == 1u64 && (*s).done < (*s).count {
        let mut label: [u16; 32] = [0; 32];
        let mut title: [u16; 96] = [0; 96];
        hour_label((*s).times[(*s).done as usize], &raw mut label as *mut u16);
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls   (%d of %d)"),
            &raw mut label as *mut u16,
            (*s).done + 1,
            (*s).count,
        );
        SetDlgItemTextW(h, 10, &raw mut title as *mut u16);
        SendDlgItemMessageW(
            h,
            11,
            (1024 + 2) as u32,
            (((*s).done * 100) / (*s).count) as u64,
            0i64,
        );
        UpdateWindow(h);
        let ok: bool = sheet_frame(s);
        if !ok || (*s).done == (*s).count {
            KillTimer(h, 1u64);
            EndDialog(h, (if (ok as i32) != 0 { 1 } else { 0 }) as i64);
        }
        return 1i64;
    }
    return 0i64;
}

unsafe fn render_study(
    path: *mut u16,
    sun: *mut Json,
    width: i32,
    height: i32,
    labels: bool,
    separate: bool,
) -> bool {
    let study = active_study();
    if (!study.sun().is_null()
        || path.is_null()
        || (*path) == 0
        || calendar(PlanRef::from_raw(sun)).is_none()
        || width < (if (separate as i32) != 0 { 1 } else { 160 })
        || width > (if (separate as i32) != 0 { 4096 } else { 1920 })
        || height < (if (separate as i32) != 0 { 1 } else { 40 })
        || height > 4096
        || app().view.get() == PLAN_VIEW)
    {
        return false;
    }
    let mut s: ShadowSheet = ShadowSheet {
        fw: width,
        fh: height,
        labels: labels,
        ..Default::default()
    };
    s.count = daylight_frames(
        day_at(PlanRef::from_raw(plan()).settings(), PlanRef::from_raw(sun)),
        &mut s.times,
    ) as i32;
    if s.count < 1 {
        return false;
    }
    if separate {
        s.width = width;
        s.height = height;
        if !prepare_sequence(&raw mut s, path, sun) {
            return finish_sequence(&raw mut s, false);
        }
    } else {
        s.columns = fmin(4.0f64, ceil(sqrt(s.count as f64))) as i32;
        let rows: i32 = ((s.count + s.columns) - 1) / s.columns;
        s.width = s.columns * (s.fw + STUDY_PADDING) + STUDY_PADDING;
        s.height = STUDY_HEADER + rows * (s.fh + STUDY_PADDING) + STUDY_PADDING;
        if (s.width as usize) * (s.height as usize) > 64000000usize || s.height > 16384 {
            return false;
        }
    }
    let Some(next) = Study::from_sun(PlanRef::from_raw(sun)) else {
        return false;
    };
    setbool(next.sun(), c"auto".as_ptr().cast_mut(), true);
    STUDY.set(Rc::new(next));
    let mut ok: bool = sheet_header(&raw mut s, sun);
    if (ok as i32) != 0 && !app().main.get().is_null() {
        ok = native_dialog(
            app().instance.get(),
            (204u16 as u64) as *mut u16,
            app().main.get(),
            sheet_progress,
            &raw mut s as i64,
        ) == 1i64;
    } else {
        while ((ok as i32) != 0 && s.done < s.count) {
            ok = sheet_frame(&raw mut s);
        }
    }
    if separate {
        ok = finish_sequence(
            &raw mut s,
            (ok as i32) != 0 && s.done == s.count && !s.cancelled,
        );
    } else if ok {
        ok = (s.done == s.count
            && GdiFlush() != 0
            && (save_picture(path, s.pixels, s.width, s.height, null_mut::<Json>()) as i32) != 0);
    }
    if !s.old.is_null() {
        SelectObject(s.dc, s.old);
    }
    if !s.dc.is_null() {
        DeleteDC(s.dc);
    }
    if !s.bitmap.is_null() {
        DeleteObject(s.bitmap);
    }
    if !s.title.is_null() {
        DeleteObject(s.title);
    }
    if !s.label.is_null() {
        DeleteObject(s.label);
    }
    if !s.border.is_null() {
        DeleteObject(s.border);
    }
    solar_stop();
    return (ok as i32) != 0 || (s.cancelled as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn study_sheet(
    path: *mut u16,
    sun: *mut Json,
    w: i32,
    h: i32,
    labels: bool,
) -> bool {
    return render_study(path, sun, w, h, labels, false);
}

#[no_mangle]
pub unsafe extern "C" fn study_images(base: *mut u16, sun: *mut Json, w: i32, h: i32) -> bool {
    return render_study(base, sun, w, h, false, true);
}

unsafe extern "C" fn study_output_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    context;
    enable_inspector_field(
        h,
        c"labels".as_ptr().cast_mut(),
        !is(
            changes,
            c"output".as_ptr().cast_mut(),
            c"sequence".as_ptr().cast_mut(),
        ),
    );
}

unsafe fn save_study_images(current: *mut Json) {
    let r: *mut Json = render_options(plan(), app().lens.get());
    let tracing: bool = render_mode(r) == R_PBR;
    drop(r);
    if tracing {
        notice(wide_ptr!(
            "Choose a rendering technique other than Physically Based for a shadow study."
        ));
        return;
    }
    let sun: *mut Json = copy(if !current.is_null() {
        current
    } else {
        get(settings(plan()), c"sun".as_ptr().cast_mut())
    });
    unset(sun, c"output".as_ptr().cast_mut());
    unset(sun, c"width".as_ptr().cast_mut());
    unset(sun, c"height".as_ptr().cast_mut());
    unset(sun, c"labels".as_ptr().cast_mut());
    let mut fields: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Study"),
            path: c"date".as_ptr().cast_mut(),
            label: wide_ptr!("Date (YYYY-MM-DD)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"output".as_ptr().cast_mut(),
            label: wide_ptr!("Output"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"sheet=Single PNG sheet|sequence=Separate PNG images"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Frame width (pixels)"),
            type_: INTEGER,
            initial: 640.0f64,
            min: 160.0f64,
            max: 4096.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height (0 for view ratio)"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 4096.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"labels".as_ptr().cast_mut(),
            label: wide_ptr!("Label each frame on the sheet"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"info".as_ptr().cast_mut(),
            label: wide_ptr!("Sheet limit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"1920 px per frame, 64 megapixels total"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Study"),
            path: c"sequenceInfo".as_ptr().cast_mut(),
            label: wide_ptr!("Separate image limits"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"4096 px per side, 512 MiB total".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Save Shadow Study Images"),
        target: sun,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
        on_edit: Some(study_output_fields),
        ..Default::default()
    };
    let path: *mut u16 = file_buffer();
    wcscpy(path, wide_ptr!("Shadow study"));
    'cycle1: while inspect_settings(&raw mut ui) {
        let separate: bool = is(
            sun,
            c"output".as_ptr().cast_mut(),
            c"sequence".as_ptr().cast_mut(),
        );
        let w: i32 = number(sun, c"width".as_ptr().cast_mut(), 640.0f64) as i32;
        let mut h: i32 = num(sun, c"height".as_ptr().cast_mut()) as i32;
        if h == 0 {
            h = clamp(
                round(
                    (w as f64)
                        * (if app().width.get() > 0 && app().height.get() > 0 {
                            ((app().height.get() as f64) / (app().width.get() as f64))
                        } else {
                            (9.0f64 / 16.0f64)
                        }),
                ),
                40.0f64,
                4096.0f64,
            ) as i32;
        }
        if calendar(PlanRef::from_raw(sun)).is_none() || h < 40 || (!separate && w > 1920) {
            notice(wide_ptr!("Enter a valid date. Use a frame height of 40 pixels or more, and up to 1920 pixels wide for a sheet."));
            {
                continue 'cycle1;
            }
        }
        if !select_file(
            path,
            true,
            wide_ptr!("png"),
            wide_ptr!("PNG images\0*.png\0\0"),
        ) {
            break 'cycle1;
        }
        if app().view.get() == PLAN_VIEW {
            show_view(ORBIT_VIEW);
        }
        if app().view.get() == PLAN_VIEW {
            break 'cycle1;
        }
        let mut ok: bool = false;
        if separate {
            let ext: *mut u16 = wcsrchr(path, 46u16);
            if !ext.is_null() && _wcsicmp(ext, wide_ptr!(".png")) == 0 {
                (*ext) = 0u16;
            }
            ok = study_images(path, sun, w, h);
        } else {
            ok = study_sheet(
                path,
                sun,
                w,
                h,
                option(sun, c"labels".as_ptr().cast_mut(), true),
            );
        }
        if !ok {
            notice(wide_ptr!("Could not finish the shadow study. Check the location and image size. For separate images use a new filename."));
        }
        break 'cycle1;
    }
    free(path as *mut c_void);
    drop(sun);
}

unsafe fn export_study() {
    let study = active_study();
    if study.bar.get().is_null() {
        solar_stop();
        save_study_images(null_mut::<Json>());
        return;
    }
    let resume: bool = study.playing.get();
    pause_study();
    {
        let held = SuspendedStudy(STUDY.take());
        save_study_images(held.0.sun());
    }
    if resume {
        play_study(GetTickCount64());
    }
    show_time();
    update_ui();
}

#[no_mangle]
pub extern "C" fn solar_drag(cmd: i32) -> bool {
    return cmd == SUN_MOVE || cmd == MOON_MOVE || cmd == R_ROTATE;
}

// Use world azimuth clockwise from the plan's up direction for both controls.
fn sky_position(options: PlanRef<'_>, cmd: i32, dir: V3, north: f64) -> V {
    const RAD: f64 = std::f64::consts::PI / 180.;
    let az = atan2(dir.x, -dir.z) / RAD;
    if cmd == MOON_MOVE {
        let moon = options.number(c"moonAzimuth", -1.);
        return v(
            degrees360(if moon < 0. { az + 180. } else { moon + north }),
            options.number(c"moonElevation", 38.),
        );
    }
    v(degrees360(az), asin(clamp(dir.y, -1., 1.)) / RAD)
}

pub(crate) fn sky_control(
    drawing: PlanRef<'_>,
    mut options: PlanEdit<'_>,
    cmd: i32,
    yaw: f64,
) -> V {
    let forward = V3 {
        x: -sin(yaw),
        y: 0.,
        z: -cos(yaw),
    };
    let sun = if options.view().has(c"_location") {
        sunlight(drawing, options.view(), forward, PlanRef::empty())
    } else {
        study_sun(drawing, options.view(), forward)
    };
    sun.apply(options.reborrow());
    sky_position(
        options.view(),
        cmd,
        sun.direction,
        drawing.settings().num(c"northAngle"),
    )
}

/// # Safety
/// The active plan must be readable, the separate render options editable.
#[no_mangle]
pub unsafe extern "C" fn sky_angles(o: *mut Json, cmd: i32) -> V {
    sky_control(
        unsafe { PlanRef::from_raw(plan()) },
        unsafe { PlanEdit::from_raw(o) },
        cmd,
        app().yaw.get(),
    )
}

fn tenth(angle: f64) -> f64 {
    floor(angle * 10. + 0.5) / 10.
}

fn sky_direction(mut patch: PlanEdit<'_>, cmd: i32, angles: V, north: f64) {
    if cmd == MOON_MOVE {
        patch.set_number(c"moonAzimuth", degrees360(tenth(angles.x - north)));
        patch.set_number(c"moonElevation", tenth(angles.y));
    } else {
        patch.set_text(c"sunSource", c"generic");
        patch.set_text(c"sunMode", c"fixed");
        patch.set_flag(c"sunFollowsCamera", false);
        patch.set_number(c"sunDirection", tenth(degrees360(90. - angles.x) - 180.));
        patch.set_number(c"sunTilt", tenth(-angles.y));
    }
}

#[no_mangle]
pub unsafe extern "C" fn place_sky_body(pixel: V) {
    let cmd = app().mouse_nav.get();
    if !matches!(cmd, SUN_MOVE | MOON_MOVE) {
        return;
    }
    let Some((_, dir)) = camera_ray(pixel) else {
        return;
    };
    const RAD: f64 = std::f64::consts::PI / 180.;
    let az = atan2(dir.x, -dir.z) / RAD;
    let el = atan2(fmax(sin(2. * RAD), dir.y), hypot(dir.x, dir.z)) / RAD;
    let mut patch = json::Owned::empty_object();
    sky_direction(
        patch.edit(),
        cmd,
        v(az, el),
        PlanRef::from_raw(plan()).settings().num(c"northAngle"),
    );
    render_change(patch.as_mut_ptr());
}

#[derive(Clone, Copy, Default)]
struct SkyDrag {
    start: V,
    motion: V,
}

impl SkyDrag {
    fn apply(&mut self, mut patch: PlanEdit<'_>, cmd: i32, diff: V, north: f64) {
        self.motion = add(self.motion, diff);
        if cmd == R_ROTATE {
            patch.set_number(
                c"backdropRotation",
                degrees360(self.start.x - self.motion.x * 0.25),
            );
        } else {
            const RAD: f64 = std::f64::consts::PI / 180.;
            let az = self.start.x + self.motion.x * 0.006 / RAD;
            let el = clamp(self.start.y - self.motion.y * 0.005 / RAD, 2., 89.);
            sky_direction(patch, cmd, v(az, el), north);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sun_interact(cmd: i32, diff: V, commit0: bool) -> bool {
    if !solar_drag(cmd) {
        return false;
    }
    thread_local! {static DRAG:Cell<SkyDrag>=Cell::default();}
    if commit0 {
        // Detach the patch before render_change sends notifications. A
        // nested drag can start a new preview without freeing this one.
        let patch = app().render_preview.replace(null_mut());
        DRAG.set(SkyDrag::default());
        if let Some(mut patch) = json::Owned::take_root(patch) {
            render_change(patch.as_mut_ptr());
        }
    } else {
        let mut drag = DRAG.get();
        let drawing = PlanRef::from_raw(plan());
        if app().render_preview.get().is_null() {
            let Some(mut options) =
                json::Owned::take_root(render_options(plan(), app().lens.get()))
            else {
                return false;
            };
            let start = if cmd == R_ROTATE {
                v(options.view().num(c"backdropRotation"), 0.)
            } else {
                sky_control(drawing, options.edit(), cmd, app().yaw.get())
            };
            drag = SkyDrag {
                start,
                motion: V::default(),
            };
            app()
                .render_preview
                .set(json::Owned::empty_object().into_raw());
        }
        let north = drawing.settings().num(c"northAngle");
        drag.apply(
            PlanEdit::from_raw(app().render_preview.get()),
            cmd,
            diff,
            north,
        );
        DRAG.set(drag);
        redraw();
    }
    true
}

unsafe fn selected_shadows(make: bool) {
    if !solar_selection(false) {
        notice(wide_ptr!("Select one or more Sun Angle arrows first."));
        return;
    }
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let source: *mut Json = solar_source(selected_at(i));
                if item_locked(get(
                    get(plan(), c"sunShadows".as_ptr().cast_mut()),
                    id(source),
                )) {
                    notice(wide_ptr!(
                        "Unlock the shadow's layer before changing its outline."
                    ));
                    return;
                }
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Pending {
        pub source: *mut Json,
        pub loops: *mut Json,
    }
    let items: *mut Pending = (resize(
        null_mut::<c_void>(),
        ((selection_count() as usize) * size_of::<Pending>()),
    ) as *mut Pending);
    let mut n: i32 = 0;
    let mut ok: bool = true;
    let mut any: bool = false;
    let mut total: usize = 0usize;
    {
        let mut i: i32 = 0;
        'cycle2: while (i < selection_count() && (ok as i32) != 0) {
            {
                let o: *mut Json = solar_source(selected_at(i));
                let mut k: i32 = 0;
                while (k < n && (*items.offset(k as isize)).source != o) {
                    k += 1;
                }
                if k < n {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let loops: *mut Json = (if (make as i32) != 0 {
                    shadow_loops(plan(), o)
                } else {
                    null_mut::<Json>()
                });
                (*items.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = Pending {
                    source: o,
                    loops: loops,
                };
                {
                    let mut j: i32 = 0;
                    while j < count(loops) {
                        total += count(at(loops, j)) as usize;
                        j += 1;
                    }
                }
                {
                    let place = &raw mut any;
                    *place = ((*place as i32) | ((count(loops) > 0) as i32)) != 0;
                    *place
                };
                ok = !make || (!loops.is_null() && total <= 250000usize);
            }
            i += 1;
        }
    }
    if ok {
        let p: *mut Json = plan();
        let shadows: *mut Json = if (make as i32) != 0 {
            ensure(p, c"sunShadows".as_ptr().cast_mut(), OBJECT)
        } else {
            get(p, c"sunShadows".as_ptr().cast_mut())
        };
        select_one(null_mut::<Json>());
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let o: *mut Json = (*items.offset(i as isize)).source;
                    if make {
                        put(shadows, id(o), (*items.offset(i as isize)).loops);
                    } else {
                        unset(shadows, id(o));
                    }
                    toggle_selection(o);
                }
                i += 1;
            }
        }
        changed(true);
        if (make as i32) != 0 && !any {
            notice(wide_ptr!(
                "No shadow was found. Check the sun altitude and visible model."
            ));
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < n {
                drop((*items.offset(i as isize)).loops);
                i += 1;
            }
        }
        notice(wide_ptr!(
            "The projected shadows are too complex. Select fewer sun angles."
        ));
    }
    free(items as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn solar_command(cmd: i32) -> bool {
    if cmd == SUN_ANGLE {
        if !level_allowed(PlanRef::from_raw(plan()), floor_data()) {
            notice(wide_ptr!(
                "Place a sun angle on the first floor or the level directly below it."
            ));
        } else {
            start_variant(LINE_TOOL, SUN_ANGLE, null_mut::<Json>());
        }
    } else if cmd == SUN_CLEAR || cmd == SUN_SHAPE {
        selected_shadows(cmd == SUN_SHAPE);
    } else if cmd == SUN_SPEC {
        sunlight_dialog();
    } else if cmd == SUN_DATE {
        location_dialog();
    } else if cmd == SUN_STUDY {
        study_dialog();
    } else if cmd == SUN_IMAGES {
        export_study();
    } else if cmd == SUN_NOW {
        solar_stop();
        let s: *mut Json = settings(plan());
        let mut utc: _FILETIME = _FILETIME::default();
        GetSystemTimeAsFileTime(&raw mut utc);
        solar_date(s, get(s, c"sun".as_ptr().cast_mut()), utc);
        let patch: *mut Json = node(OBJECT);
        sun_time_mode(patch);
        render_change(patch);
        drop(patch);
        changed(true);
    } else if solar_drag(cmd) {
        solar_stop();
        if app().view.get() == PLAN_VIEW {
            show_view(ORBIT_VIEW);
        }
        if app().mouse_nav.get() == cmd {
            return nav_escape();
        }
        let o: *mut Json = render_options(plan(), app().lens.get());
        let following: bool =
            cmd == SUN_MOVE && (flag(o, c"sunFollowsCamera".as_ptr().cast_mut()) as i32) != 0;
        let sphere: bool = (is(
            o,
            c"backdrop".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && ((flag(o, c"backdropSpherical".as_ptr().cast_mut()) as i32) != 0
                || (flag(
                    find_id(
                        get(plan(), c"renderBackdrops".as_ptr().cast_mut()),
                        text(o, c"backdropImage".as_ptr().cast_mut()),
                    ),
                    c"spherical".as_ptr().cast_mut(),
                ) as i32)
                    != 0);
        drop(o);
        if (following as i32) != 0 || (cmd == R_ROTATE && !sphere) {
            notice(if (following as i32) != 0 {
                wide_ptr!("Turn off Sun Follows Camera in Adjust Sunlight before moving the sun.")
            } else {
                wide_ptr!("Choose a spherical backdrop image before rotating the backdrop.")
            });
            return true;
        }
        set_tool(SELECT_TOOL);
        section_reset();
        nav_reset();
        app().mouse_nav.set(cmd);
        update_ui();
        redraw();
    } else {
        return false;
    }
    return true;
}

#[cfg(test)]
mod calendar_tests {
    use super::*;
    #[test]
    fn dates_are_complete_and_include_only_real_days() {
        assert_eq!(parse_day(b"2000-02-29"), Some((2000, 2, 29)));
        for s in [
            b"1900-02-29",
            b"2024-04-31",
            b"2025-00-01",
            b"0000-01-01",
            b"2023-0--12",
        ] {
            assert_eq!(parse_day(s), None);
        }
    }

    #[test]
    fn daylight_frames_only_write_whole_hours_that_fit() {
        let day = SolarDay {
            rise: 360.01,
            set: 1140.,
            ..Default::default()
        };
        let mut values = [-1; 26];
        assert_eq!(daylight_frames(day, &mut []), 0);
        assert_eq!(daylight_frames(day, &mut values[1..3]), 2);
        assert_eq!(values[..4], [-1, 420, 480, -1]);
        assert_eq!(daylight_frames(day, &mut values[1..]), 13);
        assert_eq!(values[13..15], [1140, -1]);
        assert_eq!(
            daylight_frames(SolarDay { polar: 1, ..day }, &mut values[1..]),
            24
        );
        assert_eq!(
            (values[0], values[1], values[24], values[25]),
            (-1, 0, 1380, -1)
        );
        assert_eq!(
            daylight_frames(SolarDay { polar: -1, ..day }, &mut values),
            1
        );
        assert_eq!(values[0], 720);
        // The native caller can abandon output without supplying a buffer.
        assert_eq!(
            unsafe { solar_hours(null_mut(), null_mut(), null_mut()) },
            0
        );
    }

    #[test]
    fn time_zone_conversion_rejects_overflow_and_crosses_midnight() {
        let mut clock =
            json::Owned::from_bytes(br##"{"utcOffset":-12,"date":"2020-03-01"}"##).unwrap();
        let time = |ticks: u64| _FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let site = PlanRef::empty();
        assert!(site_time(site, clock.view(), time(0)).is_none());
        let t = site_time(site, clock.view(), time(116_444_736_000_000_000)).unwrap();
        apply_time(clock.edit(), t);
        assert_eq!(clock.view().text(c"date"), c"1969-12-31");
        assert_eq!(clock.view().num(c"minutes"), 720.);
        clock.edit().set_number(c"utcOffset", 14.);
        assert!(site_time(site, clock.view(), time(u64::MAX)).is_none());
        assert!(!year_day(clock.edit(), 365));
        assert_eq!(clock.view().text(c"date"), c"1969-12-31");
    }

    #[test]
    fn invalid_angles_and_orphaned_shadows_cannot_authorize_an_edit() {
        let mut drawing=json::Owned::from_bytes(br##"{
            "settings":{"sun":{"date":"2024-10-01","minutes":720,"utcOffset":-4}},
            "levels":[{"id":"b"},{"id":"f","kind":"floor"},{"id":"up","kind":"floor"}],
            "sunAngles":[{},{"id":"a","levelId":"gone","at":{"x":"bad","z":2},"color":"#a","length":1,"intensity":12}],
            "sunShadows":{"gone":[[1,2,3]],"a":[[],[1,2],{"a":0},[1,2,3]]}
        }"##).unwrap();
        let stale = drawing.view().field(c"sunAngles").at(0).as_ptr().cast_mut();
        repair_solar(PlanRef::empty(), drawing.edit(), true);
        let drawing = drawing.view();
        assert!(source_angle(drawing, stale).is_null());
        let angles = drawing.field(c"sunAngles");
        assert_eq!(angles.count(), 1);
        let angle = angles.at(0);
        assert_eq!(angle.text(c"date"), c"2024-10-01");
        assert_eq!(angle.text(c"color"), c"#ffffff");
        assert_eq!(angle.num(c"length"), 6.);
        assert_eq!(angle.num(c"intensity"), 4.);
        assert_eq!(angle.field(c"at").num(c"z"), 2.);
        let shadows = drawing.field(c"sunShadows");
        assert_eq!(shadows.count(), 1);
        let rings = shadows.field(c"a");
        assert_eq!(rings.count(), 1);
        assert!(source_angle(drawing, rings.as_ptr().cast_mut()).same_node(angle));
        let levels = drawing.field(c"levels");
        assert_eq!(
            solar_floor(drawing, levels.at(0).as_ptr().cast_mut()).id(),
            c"b"
        );
        assert_eq!(
            solar_floor(drawing, levels.at(2).as_ptr().cast_mut()).id(),
            c"f"
        );
    }

    #[test]
    fn named_angles_and_study_previews_use_distinct_light_settings() {
        let drawing=json::Owned::from_bytes(br##"{"sunAngles":[{"id":"a","castsShadows":false,"color":"#aBc","intensity":0.25,"auto":false,"elevation":-10}]}"##).unwrap();
        let mut options=json::Owned::from_bytes(br##"{"sunlight":false,"sunSource":"angle","sunAngleId":"a","sunColor":"#ff0000","shadows":true}"##).unwrap();
        let clock = json::Owned::from_bytes(br##"{"auto":false,"elevation":45}"##).unwrap();
        let forward = V3::default();
        let source = sunlight(drawing.view(), options.view(), forward, PlanRef::empty());
        assert_eq!(source.state, -1);
        assert!(source.direction.y < 0.);
        assert!((source.tint.z - 204. * 0.25 / 255.).abs() < 1e-12);
        let preview = sunlight(drawing.view(), options.view(), forward, clock.view());
        assert_eq!(preview.state, 1);
        assert_eq!(
            (preview.tint.x, preview.tint.y, preview.tint.z),
            (1., 0., 0.)
        );
        preview.apply(options.edit());
        assert!(options.view().flag(c"shadows"));
        source.apply(options.edit());
        assert!(!options.view().flag(c"shadows"));
    }

    #[test]
    fn sky_drag_clamps_elevation_and_accounts_for_plan_north() {
        let mut patch = json::Owned::empty_object();
        let mut drag = SkyDrag {
            start: v(20., 26.),
            motion: v(0., 0.),
        };
        drag.apply(patch.edit(), MOON_MOVE, v(0., 1000.), 45.);
        assert_eq!(patch.view().num(c"moonAzimuth"), 335.);
        assert_eq!(patch.view().num(c"moonElevation"), 2.);
        drag.apply(patch.edit(), MOON_MOVE, v(0., -2000.), 45.);
        assert_eq!(patch.view().num(c"moonElevation"), 89.);
        drag.apply(patch.edit(), SUN_MOVE, v(0., 1000.), 45.);
        assert_eq!(patch.view().num(c"sunTilt"), -26.);
        assert_eq!(patch.view().text(c"sunMode"), c"fixed");
    }
}
