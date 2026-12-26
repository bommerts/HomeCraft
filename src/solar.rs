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
    city_for_site(library.property(c"render.cities"), site)
}

fn city_for_site<'a>(cities: PlanRef<'a>, site: PlanRef<'_>) -> PlanRef<'a> {
    cities
        .children()
        .find(|city| {
            fabs(city.num(c"latitude") - site.num(c"latitude")) < 0.02
                && fabs(city.num(c"longitude") - site.num(c"longitude")) < 0.02
        })
        .unwrap_or(PlanRef::empty())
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

/// Keep the order of the first occurrence when both a shadow and its
/// source arrow are selected. A foreign row invalidates the whole batch.
fn angle_indices(
    drawing: PlanRef<'_>,
    selection: impl IntoIterator<Item = *mut Json>,
) -> Option<Vec<i32>> {
    let angles = drawing.field(c"sunAngles");
    let mut seen = std::collections::HashSet::new();
    let mut rows = Vec::new();
    for candidate in selection {
        let source = source_angle(drawing, candidate);
        let index = angles.child_index(source.as_ptr().cast_mut())?;
        if seen.insert(index) {
            rows.push(index);
        }
    }
    (!rows.is_empty()).then_some(rows)
}

fn selected_angles(drawing: PlanRef<'_>) -> Option<Vec<i32>> {
    let editor = app();
    angle_indices(
        drawing,
        (0..editor.selection_len()).map(|i| editor.selection_at(i as i32)),
    )
}

pub(crate) fn solar_actions(drawing: PlanRef<'_>) -> (bool, bool) {
    let Some(rows) = selected_angles(drawing) else {
        return (false, false);
    };
    let angles = drawing.field(c"sunAngles");
    let outlines = drawing.field(c"sunShadows");
    let has_shadows = rows.into_iter().any(|i| outlines.has(angles.at(i).id()));
    (true, has_shadows)
}

/// # Safety
/// The active drawing must remain readable during this editor query.
#[no_mangle]
pub unsafe extern "C" fn solar_selection(shadows: bool) -> bool {
    if !editor_available() {
        return false;
    }
    let (arrow, outline) = solar_actions(unsafe { PlanRef::from_raw(plan()) });
    if shadows {
        outline
    } else {
        arrow
    }
}

#[test]
fn shadow_and_angle_selection_deduplicates_before_projection() {
    let plan=json::Owned::from_bytes(br#"{"sunAngles":[{"id":"a","minutes":0},{"id":"b","minutes":300}],"sunShadows":{"a":[],"b":[]}}"#).unwrap();
    let drawing = plan.view();
    let [a, b] = [0, 1].map(|i| drawing.field(c"sunAngles").at(i).as_ptr().cast_mut());
    let [one, two] =
        [c"a", c"b"].map(|k| drawing.field(c"sunShadows").field(k).as_ptr().cast_mut());
    assert_eq!(angle_indices(drawing, [two, a, b, one]), Some(vec![1, 0]));
    assert_eq!(angle_indices(drawing, []), None);
    assert_eq!(
        angle_indices(drawing, [b, std::ptr::without_provenance_mut(1)]),
        None
    );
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

fn clock_text(t: i32) -> std::ffi::CString {
    std::ffi::CString::new(format!("{:02}:{:02}", t / 60, t % 60)).expect("numeric time")
}

fn clock_field(mut clock: PlanEdit<'_>) {
    clock.set_text(c"_time", &clock_text(clock.view().num(c"minutes") as i32));
}

// Match the two width-limited decimal fields accepted by the old time
// control. Leading spaces and one-digit components are allowed. Reject
// trailing characters, extra digits, out-of-range times and partial input.
fn clock_minutes(text: &[u8]) -> Option<i32> {
    fn part(bytes: &[u8]) -> Option<(i32, &[u8])> {
        let mut rest = bytes;
        while rest
            .first()
            .is_some_and(|c| c.is_ascii_whitespace() || *c == 11)
        {
            rest = &rest[1..];
        }
        let signed = matches!(rest.first(), Some(b'+' | b'-'));
        let digits = rest.get(usize::from(signed)..)?;
        if !digits.first()?.is_ascii_digit() {
            return None;
        }
        let len = if !signed && digits.get(1).is_some_and(u8::is_ascii_digit) {
            2
        } else {
            1
        };
        let n = digits[..len]
            .iter()
            .fold(0, |n, &ch| n * 10 + i32::from(ch - b'0'));
        Some((
            if rest.first() == Some(&b'-') { -n } else { n },
            &digits[len..],
        ))
    }
    let (h, rest) = part(text)?;
    let (m, rest) = part(rest.strip_prefix(b":")?)?;
    (rest.is_empty() && (0..24).contains(&h) && (0..60).contains(&m)).then_some(60 * h + m)
}

fn read_clock(mut clock: PlanEdit<'_>) -> bool {
    if calendar(clock.view()).is_none() {
        return false;
    }
    let Some(minutes) = clock_minutes(clock.view().text(c"_time").to_bytes()) else {
        return false;
    };
    clock.unset(c"_time");
    clock.set_number(c"minutes", f64::from(minutes));
    true
}

fn day_description(site: PlanRef<'_>, sun: PlanRef<'_>) -> std::ffi::CString {
    let day = day_at(site, sun);
    let angles = solar_position(site, sun);
    let daylight = if day.polar > 0 {
        "24 hours of daylight".to_owned()
    } else if day.polar < 0 {
        "Polar night".to_owned()
    } else {
        let rise = (day.rise.round() as i32).rem_euclid(1440);
        let set = (day.set.round() as i32).rem_euclid(1440);
        format!(
            "Sunrise {:02}:{:02}, sunset {:02}:{:02}",
            rise / 60,
            rise % 60,
            set / 60,
            set % 60
        )
    };
    std::ffi::CString::new(format!(
        "{daylight}. Azimuth {:.1}, altitude {:.1}",
        angles.x, angles.y
    ))
    .expect("numeric sun description")
}

fn day_details(site: PlanRef<'_>, clock: PlanRef<'_>, day: SolarDay) -> std::ffi::CString {
    let noon = (day.noon.round() as i32).rem_euclid(1440);
    let minutes = if day.polar > 0 {
        1440
    } else if day.polar < 0 {
        0
    } else {
        clamp((day.set - day.rise).round(), 0., 1440.) as i32
    };
    let summer = calendar(clock).is_some_and(|(y, m, d)| {
        day_offset(
            site.num(c"latitude"),
            site.num(c"longitude"),
            clock,
            y,
            m,
            d,
        ) != 0
    });
    let zone = if summer {
        "daylight saving"
    } else {
        "standard time"
    };
    std::ffi::CString::new(format!(
        "Noon {:02}:{:02}, daylight {} h {:02} min, {zone}",
        noon / 60,
        noon % 60,
        minutes / 60,
        minutes % 60
    ))
    .expect("numeric daylight description")
}

fn clock_site(mut site: PlanEdit<'_>, clock: PlanRef<'_>) {
    site.set_number(c"latitude", clock.num(c"_lat"));
    site.set_number(c"longitude", clock.num(c"_lon"));
    site.set_number(c"northAngle", fmod(360. + clock.num(c"_north"), 360.));
}

fn sun_time_mode() -> json::Owned {
    let mut patch = json::Owned::empty_object();
    patch.edit().set_text(c"sunSource", c"generic");
    patch.edit().set_text(c"sunMode", c"time");
    patch.edit().set_flag(c"sunFollowsCamera", false);
    patch
}

fn utc_now() -> _FILETIME {
    let mut utc = _FILETIME::default();
    // SAFETY: Windows fills a single local FILETIME before returning.
    unsafe {
        GetSystemTimeAsFileTime(&mut utc);
    }
    utc
}

struct SiteClock {
    city: std::ffi::CString,
    lat: f64,
    lon: f64,
}

struct ClockUpdate {
    fields: Vec<&'static std::ffi::CStr>,
    hint: Option<&'static [u16]>,
    preview: Option<json::Owned>,
}

fn city_name<'a>(cities: PlanRef<'a>, site: PlanRef<'_>) -> &'a std::ffi::CStr {
    let city = city_for_site(cities, site);
    if city.is_null() {
        c"Custom"
    } else {
        city.text(c"name")
    }
}

impl SiteClock {
    fn new(initial: PlanRef<'_>) -> Self {
        Self {
            city: initial.text(c"_city").to_owned(),
            lat: initial.num(c"_lat"),
            lon: initial.num(c"_lon"),
        }
    }

    fn update(
        &mut self,
        initial: PlanRef<'_>,
        cities: PlanRef<'_>,
        mut changes: PlanEdit<'_>,
        now: impl FnOnce() -> _FILETIME,
    ) -> Option<ClockUpdate> {
        let mut clock = initial.duplicate()?;
        clock.edit().merge_from(changes.view());
        let mut fields = Vec::new();
        if !clock.view().is(c"_city", &self.city) {
            self.city = clock.view().text(c"_city").to_owned();
            if let Some(city) = cities.children().find(|row| row.is(c"name", &self.city)) {
                for (key, field) in [
                    (c"_lat", c"latitude"),
                    (c"_lon", c"longitude"),
                    (c"utcOffset", c"utcOffset"),
                ] {
                    changes.set_number(key, city.num(field));
                }
                changes.set_flag(c"dst", city.flag(c"dst"));
                clock.edit().merge_from(changes.view());
                fields.extend([c"_lat", c"_lon", c"utcOffset", c"dst"]);
            }
        }
        let mut site = json::Owned::empty_object();
        clock_site(site.edit(), clock.view());
        let lat = site.view().num(c"latitude");
        let lon = site.view().num(c"longitude");
        if lat != self.lat || lon != self.lon {
            self.lat = lat;
            self.lon = lon;
            self.city = city_name(cities, site.view()).to_owned();
            changes.set_text(c"_city", &self.city);
            fields.push(c"_city");
        }
        let season = clock.view().text(c"_season").to_owned();
        let time = clock.view().text(c"_hour").to_owned();
        let quick_date = !season.is_empty() && season.as_c_str() != c"custom";
        let current = time.as_c_str() == c"now";
        if current || season.as_c_str() == c"today" {
            let auto = clock.view().option(c"auto", true);
            if let Some(t) = site_time(site.view(), clock.view(), now()) {
                apply_time(clock.edit(), t);
            }
            if current {
                clock_field(clock.edit());
            } else {
                clock.edit().set_flag(c"auto", auto);
            }
        } else if quick_date {
            if let Some((year, _, _)) = calendar(clock.view()) {
                let md = season.to_str().ok()?.parse::<i32>().ok()?;
                date_value(clock.edit(), year, md / 100, md % 100);
            }
        }
        if current || quick_date {
            changes.set_text(c"date", clock.view().text(c"date"));
            changes.set_text(c"_season", c"custom");
            fields.extend([c"date", c"_season"]);
        }
        let day = day_at(site.view(), clock.view());
        let mut hint: Option<&'static [u16]> = None;
        if !time.is_empty() && time.as_c_str() != c"custom" {
            if day.polar != 0 && matches!(time.to_bytes(), b"rise" | b"set") {
                hint = Some(wide_str!(
                    "There is no sunrise or sunset here on this date."
                ));
            } else {
                if !current {
                    let minutes = match time.to_bytes() {
                        b"rise" => day.rise,
                        b"noon" => day.noon,
                        b"set" => day.set,
                        _ => f64::from(time.to_str().ok()?.parse::<i32>().ok()?),
                    };
                    clock
                        .edit()
                        .set_number(c"minutes", clamp(minutes.round(), 0., 1439.));
                    clock_field(clock.edit());
                }
                changes.set_text(c"_time", clock.view().text(c"_time"));
                changes.set_flag(c"auto", true);
                clock.edit().set_flag(c"auto", true);
                fields.extend([c"_time", c"auto"]);
            }
            changes.set_text(c"_hour", c"custom");
            fields.push(c"_hour");
        }
        if !read_clock(clock.edit()) {
            return Some(ClockUpdate {
                fields,
                hint: Some(wide_str!(
                    "Enter a real date (YYYY-MM-DD) and a time from 00:00 to 23:59."
                )),
                preview: None,
            });
        }
        changes.set_text(c"_day", &day_description(site.view(), clock.view()));
        changes.set_text(c"_details", &day_details(site.view(), clock.view(), day));
        fields.extend([c"_day", c"_details"]);
        let mut patch = sun_time_mode();
        site.edit().replace(c"sun", clock);
        patch.edit().replace(c"_location", site);
        Some(ClockUpdate {
            fields,
            hint,
            preview: Some(patch),
        })
    }
}

struct ClockForm {
    initial: RefCell<json::Owned>,
    cities: json::Owned,
    state: RefCell<SiteClock>,
    preview: RenderPreview,
    refreshing: Cell<bool>,
}

unsafe extern "C" fn clock_preview(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(form) = InspectorContext::<ClockForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    if !form.preview.current() || form.refreshing.get() {
        return;
    }
    let _guard = TemporaryCell::new(&form.refreshing, true);
    let Some(update) = ui
        .edit(|edits| {
            form.state.borrow_mut().update(
                form.initial.borrow().view(),
                form.cities.view(),
                edits,
                utc_now,
            )
        })
        .flatten()
    else {
        return;
    };
    // Every borrow is released before any control can send a message.
    for key in update.fields {
        if !form.preview.current() || !ui.active() {
            return;
        }
        ui.refresh(key);
    }
    if let Some(hint) = update.hint {
        if form.preview.current() {
            ui.hint(hint);
        }
    }
    if ui.active()
        && update
            .preview
            .is_some_and(|patch| form.preview.update(patch))
    {
        app().rebuild.set(true);
        // SAFETY: only the registered preview can request a redraw here.
        unsafe {
            redraw();
        }
    }
}

fn clock_fields(site: PlanRef<'_>, cities: PlanRef<'_>) -> Option<(json::Owned, InspectorFields)> {
    let mut draft = site.field(c"sun").duplicate()?;
    let mut items = json::Owned::empty_array();
    items.edit().append_owned(json::Owned::text(c"Custom"));
    for city in cities.children() {
        items
            .edit()
            .append_owned(json::Owned::text(city.text(c"name")));
    }
    draft.edit().set_text(c"_city", city_name(cities, site));
    draft.edit().set_number(c"_lat", site.num(c"latitude"));
    draft.edit().set_number(c"_lon", site.num(c"longitude"));
    draft.edit().set_number(c"_north", site.num(c"northAngle"));
    clock_field(draft.edit());
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Sun"),
            c"_city",
            wide_str!("Location preset"),
            CHOICE,
        )
        .items(items);
    fields.add(
        wide_str!("Sun"),
        c"date",
        wide_str!("Date (YYYY-MM-DD)"),
        LABEL,
    );
    fields.add(wide_str!("Sun"), c"_time", wide_str!("Time (HH:MM)"), LABEL);
    fields
        .add(
            wide_str!("Sun"),
            c"utcOffset",
            wide_str!("Standard UTC offset (hours)"),
            REAL_VALUE,
        )
        .range(0., -12., 14.);
    fields.add(
        wide_str!("Sun"),
        c"dst",
        wide_str!("Observe daylight saving time"),
        CHECK_BOX,
    );
    fields.add(wide_str!("Sun"),c"_season",wide_str!("Quick date"),CHOICE).options(c"custom=Choose a date|today=Today|320=March 20|621=June 21|922=September 22|1221=December 21");
    fields.add(wide_str!("Sun"),c"_hour",wide_str!("Quick time"),CHOICE).options(c"custom=Choose a time|rise=Sunrise|540=9 AM|noon=Solar noon|900=3 PM|set=Sunset|now=Now");
    fields.add(
        wide_str!("Sun"),
        c"_day",
        wide_str!("Current sun"),
        READ_FIELD,
    );
    fields.add(
        wide_str!("Sun"),
        c"_details",
        wide_str!("Daylight"),
        READ_FIELD,
    );
    fields
        .add(
            wide_str!("Site"),
            c"_lat",
            wide_str!("Latitude (north positive)"),
            REAL_VALUE,
        )
        .range(0., -90., 90.);
    fields
        .add(
            wide_str!("Site"),
            c"_lon",
            wide_str!("Longitude (east positive)"),
            REAL_VALUE,
        )
        .range(0., -180., 180.);
    fields
        .add(
            wide_str!("Site"),
            c"_north",
            wide_str!("True north (degrees clockwise)"),
            REAL_VALUE,
        )
        .range(0., -360., 360.);
    fields
        .add(
            wide_str!("Site"),
            c"auto",
            wide_str!("Calculate sunlight from date and time"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Site"),
            c"azimuth",
            wide_str!("Manual azimuth (degrees)"),
            REAL_VALUE,
        )
        .range(225., 0., 360.);
    fields
        .add(
            wide_str!("Site"),
            c"elevation",
            wide_str!("Manual altitude (degrees)"),
            REAL_VALUE,
        )
        .range(45., -90., 90.);
    Some((draft, fields))
}

fn commit_clock(mut site: PlanEdit<'_>, cities: PlanRef<'_>, mut clock: json::Owned) {
    clock_site(site.reborrow(), clock.view());
    let city = city_for_site(cities, site.view());
    if city.is_null() {
        clock.edit().unset(c"city");
    } else {
        clock.edit().set_text(c"city", city.text(c"name"));
    }
    for key in [
        c"_lat",
        c"_lon",
        c"_north",
        c"_city",
        c"_season",
        c"_hour",
        c"_day",
        c"_details",
    ] {
        clock.edit().unset(key);
    }
    site.replace(c"sun", clock);
}

/// # Safety
/// Called on the editor thread. An inspector retry may dispatch changes
/// to the current view, drawing or floor before the user accepts.
unsafe fn location_dialog() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let cities = unsafe { PlanRef::from_raw(scene_library().data) }
        .property(c"render.cities")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_array);
    let site = unsafe { PlanRef::from_raw(plan()) }.settings();
    let Some((mut draft, mut fields)) = clock_fields(site, cities.view()) else {
        return;
    };
    let form = Rc::new(ClockForm {
        state: RefCell::new(SiteClock::new(draft.view())),
        initial: RefCell::new(draft.view().duplicate().expect("owned clock")),
        cities,
        preview: unsafe { RenderPreview::begin() },
        refreshing: Cell::new(false),
    });
    let Some(ticket) = InspectorContext::register(Rc::clone(&form)) else {
        return;
    };
    let accepted = loop {
        let options = Inspector {
            context: ticket.token(),
            on_edit: Some(clock_preview),
            ..Default::default()
        };
        if !form.preview.current() {
            break false;
        }
        // SAFETY: the form and storage for the controls are retained
        // throughout the modal call, including nested window messages.
        if !unsafe {
            fields.edit_using(
                wide_str!("Sun Date, Time and Location"),
                &mut draft,
                options,
            )
        } || !form.preview.current()
        {
            break false;
        }
        if read_clock(draft.edit()) {
            break true;
        }
        form.initial
            .replace(draft.view().duplicate().expect("owned clock"));
        unsafe {
            notice(wide_ptr!(
                "Enter a valid date and a 24-hour time, such as 14:30."
            ));
        }
    };
    std::mem::drop(ticket);
    if accepted && form.preview.current() {
        // SAFETY: reacquire the same site and finish the edit before
        // restoring the old preview or updating the window.
        commit_clock(
            unsafe { PlanEdit::from_raw(plan()) }.field(c"settings"),
            form.cities.view(),
            draft,
        );
    }
    std::mem::drop(form);
    app().rebuild.set(true);
    if accepted && mark.current() && view.current() {
        unsafe {
            change_render_settings(sun_time_mode());
        }
        if mark.same_drawing() {
            unsafe {
                changed(true);
            }
        }
    } else {
        unsafe {
            redraw();
        }
    }
}

#[test]
fn clock_input_matches_whole_minutes_and_never_accepts_a_truncated_field() {
    for t in 0..1440 {
        assert_eq!(clock_minutes(clock_text(t).to_bytes()), Some(t));
    }
    for (value, minutes) in [
        (c"1:2", 62),
        (c" 7: 09", 429),
        (c"+8:10", 490),
        (c"23:59", 1439),
    ] {
        assert_eq!(clock_minutes(value.to_bytes()), Some(minutes));
    }
    for text in [
        c"24:00", c"15:60", c"-1:23", c"9:0 ", c"9:", c"123:44", c"12:123", c"9:41pm", c"\xff:33",
    ] {
        assert_eq!(clock_minutes(text.to_bytes()), None);
    }
}

#[test]
fn clock_preview_can_select_a_city_and_reject_an_invalid_date_without_changing_the_site() {
    let cities = json::Owned::from_bytes(
        br#"[{"name":"Tokyo","latitude":35.68,"longitude":139.69,"utcOffset":9,"dst":false}]"#,
    )
    .unwrap();
    let mut site = json::Owned::from_bytes(
        br#"{"latitude":38,"longitude":-80,"sun":{"date":"2028-02-29","minutes":400}}"#,
    )
    .unwrap();
    let (initial, _) = clock_fields(site.view(), cities.view()).unwrap();
    let mut clock = SiteClock::new(initial.view());
    let mut changes = json::Owned::from_bytes(
        br#"{"_city":"Tokyo","_season":"621","_hour":"noon","_north":-20}"#,
    )
    .unwrap();
    let update = clock
        .update(
            initial.view(),
            cities.view(),
            changes.edit(),
            || unreachable!(),
        )
        .unwrap();
    let patch = update.preview.unwrap();
    let local = patch.view().field(c"_location");
    let sun = local.field(c"sun");
    assert_eq!(sun.num(c"utcOffset"), 9.);
    assert!(sun.is(c"date", c"2028-06-21"));
    assert_eq!(sun.num(c"minutes"), day_at(local, sun).noon.round());
    assert_eq!(site.view().num(c"latitude"), 38.);
    let value = sun.duplicate().unwrap();
    changes.edit().set_text(c"date", c"2027-02-29");
    let invalid = clock
        .update(
            initial.view(),
            cities.view(),
            changes.edit(),
            || unreachable!(),
        )
        .unwrap();
    assert!(invalid.preview.is_none() && invalid.hint.is_some());
    commit_clock(site.edit(), cities.view(), value);
    assert_eq!(site.view().num(c"northAngle"), 340.);
    let saved = site.view().field(c"sun");
    assert!(saved.is(c"city", c"Tokyo") && !saved.has(c"_city") && !saved.has(c"_hour"));
}

fn shadow_locked(library: PlanRef<'_>, drawing: PlanRef<'_>, key: &std::ffi::CStr) -> bool {
    group_locked(
        library,
        drawing,
        c"sunShadows",
        drawing.field(c"sunShadows").field(key),
    )
}

/// # Safety
/// Called on the editor thread. The candidate is an identity only. A
/// dialog may replace the entire drawing before returning.
#[no_mangle]
pub unsafe extern "C" fn solar_specification(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let angle = source_angle(drawing, o);
    let original = angle.as_ptr().cast_mut();
    let Some(target) = DrawingRow::capture(drawing, c"sunAngles", original) else {
        return false;
    };
    let view = ViewMark::capture();
    let mut fields = InspectorFields::default();
    if original != o {
        let Some(shadow) = DrawingRow::capture(drawing, c"sunShadows", o) else {
            return false;
        };
        let minutes = clock_text(angle.num(c"minutes") as i32);
        let label = bounded_label(&[angle.text(c"date"), c" ", &minutes], 95);
        fields
            .add(
                wide_str!("Shadow"),
                c"_angle",
                wide_str!("Sun Angle"),
                READ_FIELD,
            )
            .options(&label);
        fields
            .add(wide_str!("Shadow"), c"_action", wide_str!("Action"), CHOICE)
            .options(c"keep=Keep shadow|update=Make Shadow|delete=Delete Shadow");
        let mut draft = json::Owned::empty_object();
        if unsafe { fields.edit(wide_str!("Sun Shadow"), &mut draft) } && view.current() {
            let command = match draft.view().text(c"_action").to_bytes() {
                b"update" => SUN_SHAPE,
                b"delete" => SUN_CLEAR,
                _ => return true,
            };
            let current = unsafe { PlanRef::from_raw(plan()) };
            if target.locate(current).is_some()
                && shadow.locate(current).is_some()
                && source_angle(current, o).as_ptr() == original
            {
                unsafe {
                    select_one(original);
                    solar_command(command);
                }
            }
        }
        return true;
    }
    let Some(mut draft) = angle.duplicate() else {
        return false;
    };
    clock_field(draft.edit());
    let info = day_description(drawing.settings(), draft.view());
    fields.add(
        wide_str!("Sun Angle"),
        c"date",
        wide_str!("Date (YYYY-MM-DD)"),
        LABEL,
    );
    fields.add(
        wide_str!("Sun Angle"),
        c"_time",
        wide_str!("Time (HH:MM)"),
        LABEL,
    );
    fields
        .add(
            wide_str!("Sun Angle"),
            c"utcOffset",
            wide_str!("Standard UTC offset (hours)"),
            REAL_VALUE,
        )
        .range(0., -12., 14.);
    fields.add(
        wide_str!("Sun Angle"),
        c"dst",
        wide_str!("Observe daylight saving time"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Sun Angle"),
            c"_day",
            wide_str!("Current sun"),
            READ_FIELD,
        )
        .options(&info);
    fields
        .add(
            wide_str!("Sun Angle"),
            c"length",
            wide_str!("Arrow length"),
            POSITIVE,
        )
        .range(96., 6., 100000.);
    fields
        .add(
            wide_str!("Sun Angle"),
            c"showDate",
            wide_str!("Show date and time"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Sun Angle"),
        c"lineColor",
        wide_str!("Line color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("Sun Angle"),
        c"fillColor",
        wide_str!("Shadow color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Lighting"),
            c"alwaysUpdate",
            wide_str!("Update shadow when the plan changes"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Lighting"),
            c"castsShadows",
            wide_str!("Cast shadows in 3D"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Lighting"),
        c"color",
        wide_str!("Sunlight color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Lighting"),
            c"intensity",
            wide_str!("Intensity"),
            REAL_VALUE,
        )
        .range(1., 0., 4.);
    fields.add(
        wide_str!("Lighting"),
        c"at.x",
        wide_str!("X position"),
        DISTANCE,
    );
    fields.add(
        wide_str!("Lighting"),
        c"at.y",
        wide_str!("Y position"),
        DISTANCE,
    );
    fields
        .add(
            wide_str!("Lighting"),
            c"_shadow",
            wide_str!("Plan shadow"),
            CHOICE,
        )
        .options(c"keep=Keep current|make=Make Shadow|clear=Delete Shadow");
    while view.current()
        && target
            .locate(unsafe { PlanRef::from_raw(plan()) })
            .is_some()
    {
        if !unsafe { fields.edit(wide_str!("Sun Angle"), &mut draft) } || !view.current() {
            break;
        }
        let current = unsafe { PlanRef::from_raw(plan()) };
        let Some(index) = target.locate(current) else {
            break;
        };
        if source_angle(current, o).as_ptr() != original {
            break;
        }
        if !read_clock(draft.edit()) {
            unsafe {
                notice(wide_ptr!("Enter a valid date and 24-hour time."));
            }
            continue;
        }
        let make = draft.view().is(c"_shadow", c"make");
        let clear = draft.view().is(c"_shadow", c"clear");
        draft.edit().unset(c"_shadow");
        if make || clear {
            let source = ShadowSource::read(current, draft.view());
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            if shadow_locked(library, current, source.key()) {
                clock_field(draft.edit());
                unsafe {
                    notice(wide_ptr!(
                        "Unlock the shadow's layer before changing its outline."
                    ));
                }
                continue;
            }
            let change = {
                let _guard = EditorGuard::enter();
                unsafe { source.prepare(plan(), make) }
            };
            let Some(change) = change else {
                clock_field(draft.edit());
                unsafe {
                    notice(wide_ptr!(
                        "The projected shadow is too complex for the plan."
                    ));
                }
                continue;
            };
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            if !view.current() || target.locate(drawing) != Some(index) {
                break;
            }
            if clear {
                let removed = drawing
                    .field(c"sunShadows")
                    .field(draft.view().id())
                    .as_ptr()
                    .cast_mut();
                if !removed.is_null() && selected(removed) {
                    unsafe {
                        toggle_selection(removed);
                    }
                }
            }
            change.apply(unsafe { PlanEdit::from_raw(plan()) });
        }
        unsafe { PlanEdit::from_raw(plan()) }
            .field(c"sunAngles")
            .at(index)
            .merge(draft);
        unsafe {
            changed(true);
        }
        break;
    }
    true
}

fn sun_angle_choices(angles: PlanRef<'_>) -> json::Owned {
    let mut list = json::Owned::empty_array();
    for (index, angle) in angles.children().enumerate() {
        let t = angle.num(c"minutes") as i32;
        let mut label = format!("{}. ", index + 1).into_bytes();
        label.extend_from_slice(angle.text(c"date").to_bytes());
        label.extend_from_slice(format!(" {:02}:{:02}", t / 60, t % 60).as_bytes());
        label.truncate(127);
        let Ok(label) = std::ffi::CString::new(label) else {
            continue;
        };
        let mut row = json::Owned::empty_object();
        row.edit().set_text(c"id", angle.id());
        row.edit().set_text(c"name", &label);
        list.edit().append_owned(row);
    }
    list
}

/// # Safety
/// Called on the editor thread with the live drawing and catalog.
unsafe fn sunlight_dialog() {
    let mut options = unsafe { active_render_settings() };
    let list = sun_angle_choices(unsafe { PlanRef::from_raw(plan()) }.field(c"sunAngles"));
    let has_angles = list.view().count() > 0;
    if has_angles && options.view().text(c"sunAngleId").is_empty() {
        options
            .edit()
            .set_text(c"sunAngleId", list.view().at(0).id());
    }
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Light"),
            c"sunlight",
            wide_str!("Sunlight"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Light"),
            c"sunSource",
            wide_str!("Source"),
            CHOICE,
        )
        .options(if has_angles {
            c"generic=General|angle=Sun Angle arrow"
        } else {
            c"generic=General"
        });
    fields
        .add(
            wide_str!("Light"),
            c"sunMode",
            wide_str!("General sunlight"),
            CHOICE,
        )
        .options(c"time=Date and time|fixed=Fixed direction");
    fields.add(
        wide_str!("Light"),
        c"sunFollowsCamera",
        wide_str!("Follow camera"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Light"),
            c"sunDirection",
            wide_str!("Direction (degrees)"),
            REAL_VALUE,
        )
        .range(45., -360., 360.);
    fields
        .add(
            wide_str!("Light"),
            c"sunTilt",
            wide_str!("Tilt (negative shines down)"),
            REAL_VALUE,
        )
        .range(-45., -90., 90.);
    fields
        .add(
            wide_str!("Light"),
            c"sunIntensity",
            wide_str!("Intensity"),
            REAL_VALUE,
        )
        .range(1., 0., 4.);
    fields.add(
        wide_str!("Light"),
        c"sunColor",
        wide_str!("Sunlight color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Light"),
            c"shadows",
            wide_str!("Cast shadows"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Sky"),
            c"shadowIntensity",
            wide_str!("Shadow intensity"),
            REAL_VALUE,
        )
        .range(0.55f64, 0., 1.);
    fields
        .add(
            wide_str!("Sky"),
            c"moonAzimuth",
            wide_str!("Moon azimuth (-1 for auto)"),
            REAL_VALUE,
        )
        .range(-1., -1., 360.);
    fields
        .add(
            wide_str!("Sky"),
            c"moonElevation",
            wide_str!("Moon elevation"),
            REAL_VALUE,
        )
        .range(38., 1., 90.);
    fields
        .add(
            wide_str!("Sky"),
            c"nightLights",
            wide_str!("Interior lights after sunset"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Sky"),
            c"clouds",
            wide_str!("Cloud coverage"),
            REAL_VALUE,
        )
        .range(0.25f64, 0., 1.);
    fields
        .add(
            wide_str!("Sky"),
            c"_resetSun",
            wide_str!("General sunlight"),
            ACTION_FIELD,
        )
        .options(c"Reset to Defaults");
    if has_angles {
        fields
            .add(
                wide_str!("Sun Angle"),
                c"sunAngleId",
                wide_str!("Sun Angle arrow"),
                CHOICE,
            )
            .items(list);
    }
    if let Some(draft) = unsafe {
        edit_render_settings(
            wide_str!("Adjust Sunlight"),
            &mut fields,
            &mut options,
            None,
        )
    } {
        unsafe {
            change_render_settings(draft);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn solar_click(pos: V) -> bool {
    if !editor_available() || app().variant.get() != SUN_ANGLE {
        return false;
    }
    let o: *mut Json = new_sun_angle(plan(), floor_data(), pos);
    let row = DrawingRow::capture(PlanRef::from_raw(plan()), c"sunAngles", o);
    set_tool(SELECT_TOOL);
    if o.is_null() {
        notice(wide_ptr!(
            "Place a sun angle on the first floor or the level directly below it."
        ));
        return true;
    }
    if row
        .and_then(|r| r.locate(PlanRef::from_raw(plan())))
        .is_some()
    {
        select_one(o);
        changed(true);
    }
    return true;
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// The calendar pickers retain the starting date and wall time as the
/// slider moves. Changing period always starts from those values.
#[derive(Clone, Copy)]
struct StudyClock {
    date: (i32, i32, i32),
    minutes: i32,
    first: f64,
    last: f64,
    position: f64,
    year: bool,
    speed: f64,
    repeat: bool,
    previous: u64,
}

impl StudyClock {
    fn start(sun: PlanRef<'_>) -> Option<Self> {
        Some(Self {
            date: calendar(sun)?,
            minutes: clamp(sun.num(c"minutes"), 0., 1439.) as i32,
            first: 0.,
            last: 1439.,
            position: 0.,
            year: false,
            speed: 60.,
            repeat: true,
            previous: 0,
        })
    }

    fn period(&mut self, mut clock: PlanEdit<'_>, site: PlanRef<'_>, year: bool, use_date: bool) {
        let (y, m, d) = self.date;
        date_value(clock.reborrow(), y, m, d);
        clock.set_number(c"minutes", f64::from(self.minutes));
        self.first = 0.;
        self.last = 1439.;
        self.year = year;
        if year {
            self.last = julian(y + 1, 1, 1) - julian(y, 1, 1) - 1.;
        } else {
            let day = day_at(site, clock.view());
            if day.polar == 0 {
                self.first = clamp(((day.rise - 20.) / 5.).floor() * 5., 0., 1438.);
                self.last = clamp(((day.set + 20.) / 5.).ceil() * 5., self.first + 1., 1439.);
            }
        }
        self.position = if year && use_date {
            julian(y, m, d) - julian(y, 1, 1)
        } else {
            self.first
        };
    }

    fn advance(&mut self, now: u64, printing: bool) -> Tick {
        let elapsed = now.saturating_sub(self.previous) as f64 * 0.001;
        self.previous = now;
        if printing {
            return Tick::Wait;
        }
        let mut t = self.position + elapsed * self.speed;
        if !t.is_finite() {
            return Tick::End;
        }
        if t > self.last {
            if self.repeat {
                t = self.first + (t - self.first) % (self.last - self.first).max(1.);
            } else {
                self.position = self.last;
                return Tick::End;
            }
        }
        self.position = t;
        Tick::Show
    }

    fn step(self) -> i32 {
        (if self.year {
            self.position.floor()
        } else {
            self.position.round()
        }) as i32
    }

    fn publish(self, mut clock: PlanEdit<'_>) {
        if self.year {
            year_day(clock, self.step());
        } else {
            clock.set_number(c"minutes", f64::from(self.step()));
        }
    }

    fn pick(&mut self, control: u64, time: _SYSTEMTIME) -> bool {
        if control == 11 && !self.year {
            let date = (
                i32::from(time.wYear),
                i32::from(time.wMonth),
                i32::from(time.wDay),
            );
            let (y, m, d) = date;
            if !(1..=9999).contains(&y)
                || !(1..=12).contains(&m)
                || d < 1
                || f64::from(d) > julian(y, m + 1, 1) - julian(y, m, 1)
            {
                return false;
            }
            self.date = date;
        } else if control == 12 && self.year && time.wHour < 24 && time.wMinute < 60 {
            self.minutes = i32::from(time.wHour) * 60 + i32::from(time.wMinute);
        } else {
            return false;
        }
        true
    }
}

#[derive(PartialEq, Debug)]
enum Tick {
    Wait,
    Show,
    End,
}

fn hour_text(minutes: i32, metric: bool) -> String {
    let hour = minutes / 60;
    let minute = minutes % 60;
    if metric {
        return format!("{hour:02}:{minute:02}");
    }
    let period = if hour >= 12 { "PM" } else { "AM" };
    let hour = if hour % 12 != 0 { hour % 12 } else { 12 };
    format!("{hour}:{minute:02} {period}")
}

fn study_caption(drawing: PlanRef<'_>, clock: PlanRef<'_>) -> Vec<u16> {
    let minutes = clock.num(c"minutes") as i32;
    let when = hour_text(minutes, plan_units(drawing) >= MM);
    let a = solar_position(drawing.settings(), clock);
    let light = if a.y > -1. {
        format!("Sun {:.0}°  Azimuth {:.0}°", a.y, a.x)
    } else {
        "Sun below the horizon".to_owned()
    };
    let mut label: Vec<_> = windows_units(clock.text(c"date")).take(10).collect();
    label.extend(format!("   {when}    {light}").encode_utf16());
    let mut place = [0; 128];
    write_wide(&mut place, clock.text(c"city"));
    if place[0] != 0 {
        label.extend_from_slice(&[32; 4]);
        label.extend_from_slice(wide_content(&place));
    }
    label.push(0);
    label
}

struct StudyTimer(*mut c_void);

impl StudyTimer {
    /// # Safety
    /// The editor owns the main window and reserves timer 6 for this study.
    unsafe fn start() -> Option<Self> {
        let main = app().main.get();
        if !main.is_null() && unsafe { SetTimer(main, 6, 40, None) } == 0 {
            return None;
        }
        Some(Self(main))
    }
}

impl Drop for StudyTimer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the timer is released on the same thread, before the
            // next study can claim this timer number.
            unsafe {
                KillTimer(self.0, 6);
            }
        }
    }
}

struct Study {
    clock: RefCell<json::Owned>,
    timing: Cell<StudyClock>,
    timer: Cell<Option<StudyTimer>>,
    bar: std::cell::OnceCell<ModelessDialog>,
    dispatching: Cell<bool>,
    arranging: Cell<bool>,
}

impl Study {
    fn from_sun(sun: PlanRef<'_>) -> Option<Self> {
        let timing = StudyClock::start(sun)?;
        let mut clock = sun.duplicate()?;
        clock.edit().set_flag(c"auto", true);
        Some(Self {
            clock: RefCell::new(clock),
            timing: Cell::new(timing),
            timer: Cell::default(),
            bar: std::cell::OnceCell::new(),
            dispatching: Cell::new(false),
            arranging: Cell::new(false),
        })
    }

    fn current(&self) -> bool {
        STUDY.with_borrow(|active| active.as_deref().is_some_and(|s| std::ptr::eq(self, s)))
    }
    fn window(&self) -> Option<DialogWindow<'_>> {
        self.bar.get()?.window()
    }
    fn playing(&self) -> bool {
        let timer = self.timer.take();
        let playing = timer.is_some();
        self.timer.set(timer);
        playing
    }
    fn pause(&self) {
        self.timer.set(None);
    }
    /// # Safety
    /// Only start a timer for the active study on the editor thread.
    unsafe fn play(&self, now: u64) -> bool {
        if !self.current() {
            return false;
        }
        if self.playing() {
            return true;
        }
        let Some(timer) = (unsafe { StudyTimer::start() }) else {
            return false;
        };
        let mut timing = self.timing.get();
        if timing.position >= timing.last && !timing.repeat {
            timing.position = timing.first;
        }
        timing.previous = now;
        self.timing.set(timing);
        self.timer.set(Some(timer));
        true
    }
    fn snapshot(&self) -> Option<json::Owned> {
        self.clock.try_borrow().ok()?.view().duplicate()
    }

    fn set_minutes(&self, minutes: i32) -> bool {
        let Ok(mut owner) = self.clock.try_borrow_mut() else {
            return false;
        };
        owner.edit().set_number(c"minutes", f64::from(minutes));
        true
    }
    fn set_period(&self, site: PlanRef<'_>, year: bool, use_date: bool) {
        let mut time = self.timing.get();
        time.period(self.clock.borrow_mut().edit(), site, year, use_date);
        self.timing.set(time);
    }
    fn caption(&self, drawing: PlanRef<'_>) -> Vec<u16> {
        let mut clock = self.clock.borrow_mut();
        self.timing.get().publish(clock.edit());
        study_caption(drawing, clock.view())
    }
}

thread_local! {
    static STUDY:RefCell<Option<Rc<Study>>>=const{RefCell::new(None)};
}

fn active_study() -> Option<Rc<Study>> {
    STUDY.with_borrow(Clone::clone)
}

pub(crate) fn study_sun(drawing: PlanRef<'_>, options: PlanRef<'_>, forward: V3) -> Sunlight {
    let study = active_study();
    let clock = study.as_ref().and_then(|s| s.clock.try_borrow().ok());
    let preview = clock
        .as_ref()
        .map_or(PlanRef::empty(), |owner| owner.view());
    sunlight(drawing, options, forward, preview)
}

#[no_mangle]
pub extern "C" fn study_running() -> bool {
    STUDY.with_borrow(Option::is_some)
}

/// Native read-only borrow, valid on the editor thread until the next
/// study command, tick or window message. Rust callers use scoped views.
#[no_mangle]
pub extern "C" fn study_time() -> *mut Json {
    active_study()
        .and_then(|s| {
            s.clock
                .try_borrow()
                .ok()
                .map(|owner| owner.view().as_ptr().cast_mut())
        })
        .unwrap_or(null_mut())
}

const DAY_SPEED: [(i32, &[u16]); 5] = [
    (15, wide_str!("15 min / second")),
    (30, wide_str!("30 min / second")),
    (60, wide_str!("1 hour / second")),
    (120, wide_str!("2 hours / second")),
    (240, wide_str!("4 hours / second")),
];
const YEAR_SPEED: [(i32, &[u16]); 4] = [
    (7, wide_str!("1 week / second")),
    (15, wide_str!("2 weeks / second")),
    (30, wide_str!("1 month / second")),
    (61, wide_str!("2 months / second")),
];
fn speeds(year: bool) -> &'static [(i32, &'static [u16])] {
    if year {
        &YEAR_SPEED
    } else {
        &DAY_SPEED
    }
}

/// Wrap the controls in dialog units. The status label and slider
/// absorb the remaining width on their respective rows.
fn study_layout(span: i32, year: bool) -> ([(i32, tagRECT); 10], i32) {
    let ids = [
        10,
        if year { 12 } else { 11 },
        13,
        14,
        15,
        16,
        17,
        18,
        19,
        2,
    ];
    let widths = [94, 87, 93, 39, 128, 70, 40, 68, 77, 40];
    let mut controls = ids.map(|id| (id, tagRECT::default()));
    let mut y = 3;
    let mut i = 0;
    let span = span.max(1);
    while i < widths.len() {
        let start = i;
        let mut used = 4;
        let mut flex = None;
        loop {
            if i == 4 || i == 5 {
                flex = Some(i);
            }
            used += widths[i] + 3;
            i += 1;
            if i == widths.len() || i == 5 || used + widths[i] + 3 > span {
                break;
            }
        }
        let mut left = 4;
        for j in start..i {
            let w = (widths[j] + if flex == Some(j) { span - used } else { 0 })
                .min(span - left - 3)
                .max(1);
            controls[j].1 = tagRECT {
                left,
                top: y,
                right: left + w,
                bottom: y + if j == 0 || j == 2 { 120 } else { 17 },
            };
            left += w + 3;
        }
        y += 20;
    }
    (controls, y)
}

/// # Safety
/// Called on the editor thread during layout of the live main window.
#[no_mangle]
pub unsafe extern "C" fn solar_arrange(view: tagRECT) -> i32 {
    let Some(study) = active_study() else {
        return 0;
    };
    let Some(window) = study.window() else {
        return 0;
    };
    if study.arranging.get() {
        return 0;
    }
    let _layout = TemporaryCell::new(&study.arranging, true);
    let h = window.handle;
    let mut scale = tagRECT {
        left: 0,
        top: 0,
        right: 400,
        bottom: 400,
    };
    if unsafe { MapDialogRect(h, &mut scale) } == 0 || scale.right <= 0 {
        return 0;
    }
    let width = view.right.saturating_sub(view.left).max(1);
    let span = MulDiv(width, 400, scale.right);
    let (controls, y) = study_layout(span, study.timing.get().year);
    for (id, mut r) in controls {
        if !window.is_live() {
            return 0;
        }
        if unsafe { MapDialogRect(h, &mut r) } == 0 {
            continue;
        }
        let child = unsafe { GetDlgItem(h, id) };
        if !child.is_null() {
            let (width, height) = (
                r.right.saturating_sub(r.left),
                r.bottom.saturating_sub(r.top),
            );
            let mut top = r.top;
            if id == 10 || id == 13 {
                let mut row = tagRECT {
                    bottom: 17,
                    ..Default::default()
                };
                let mut actual = tagRECT::default();
                // SAFETY: both controls live on the editor thread; only sizes are read.
                if unsafe { MapDialogRect(h, &mut row) } != 0
                    && unsafe { GetWindowRect(child, &mut actual) } != 0
                {
                    let combo_h = actual.bottom.saturating_sub(actual.top);
                    top = top.saturating_add((row.bottom - combo_h) / 2);
                }
            }
            // SAFETY: a synchronous resize may close the parent, so check
            // the original binding again before using it.
            unsafe {
                MoveWindow(child, r.left, top, width, height, 1);
            }
        }
    }
    if !window.is_live() {
        return 0;
    }
    let height = MulDiv(y, scale.bottom, 400).max(0);
    unsafe {
        MoveWindow(
            h,
            view.left,
            view.bottom.saturating_sub(height),
            width,
            height,
            1,
        );
    }
    if !window.is_live() {
        return 0;
    }
    height.min(
        view.bottom
            .saturating_sub(view.top)
            .saturating_sub(1)
            .max(0),
    )
}

impl Study {
    /// Detach before calling Windows. A callback is free to start a new
    /// study, which must keep its window and timer after this one closes.
    fn detach(&self) -> bool {
        if !self.current() {
            return false;
        }
        self.pause();
        let _old = STUDY.take();
        true
    }
    /// # Safety
    /// Editor windows must be available to restore focus and layout.
    unsafe fn close(&self) {
        if !self.detach() {
            return;
        }
        if let Some(window) = self.window() {
            let focus = unsafe { GetFocus() };
            let restore = focus == window.handle || unsafe { IsChild(window.handle, focus) } != 0;
            if let Some(bar) = self.bar.get() {
                bar.close();
            }
            if restore && !study_running() {
                let target = if app().view.get() == PLAN_VIEW {
                    app().canvas.get()
                } else {
                    app().gl.get()
                };
                unsafe {
                    SetFocus(target);
                }
            }
            unsafe {
                arrange_windows();
            }
        }
    }
    /// # Safety
    /// Only the live editor study can update the status and redraw.
    unsafe fn show(&self) {
        if !self.current() {
            return;
        }
        let _busy = TemporaryCell::new(&self.dispatching, true);
        let mut caption = self.caption(unsafe { PlanRef::from_raw(plan()) });
        if let Some(window) = self.window() {
            window.child_text(15, &caption);
            window.child_text(
                17,
                if self.playing() {
                    wide_str!("Pause")
                } else {
                    wide_str!("Play")
                },
            );
            if let Some(slider) = Self::slider(window) {
                slider.set(self.timing.get().step());
            }
        } else if !app().status.get().is_null() {
            unsafe {
                SetWindowTextW(app().status.get(), caption.as_mut_ptr());
            }
        }
        if self.current() {
            unsafe {
                redraw();
            }
        }
    }
    fn slider(window: DialogWindow<'_>) -> Option<DialogSlider<'_>> {
        // SAFETY: study dialog resource 234 declares a trackbar at ID 16.
        unsafe { DialogSlider::attach(window, 16) }
    }
    fn adjust_slider(&self, window: DialogWindow<'_>) {
        let t = self.timing.get();
        if let Some(slider) = Self::slider(window) {
            slider.range(t.first as i16, t.last as i16, if t.year { 30 } else { 60 });
            slider.page_size(if t.year { 7 } else { 30 });
        }
    }
}

/// # Safety
/// Stop playback on the editor thread while its windows are live.
#[no_mangle]
pub unsafe extern "C" fn solar_stop() -> bool {
    let Some(study) = active_study() else {
        return false;
    };
    unsafe {
        study.close();
        update_ui();
        redraw();
    }
    true
}

/// # Safety
/// Called by the editor timer. Control notifications may close the study.
#[no_mangle]
pub unsafe extern "C" fn solar_tick(now: u64) {
    let Some(study) = active_study() else {
        return;
    };
    if study.dispatching.get() || !study.playing() {
        return;
    }
    let mut timing = study.timing.get();
    let tick = timing.advance(now, app().printing.get());
    study.timing.set(timing);
    match tick {
        Tick::Wait => return,
        Tick::End if study.window().is_none() => {
            unsafe {
                solar_stop();
            }
            return;
        }
        Tick::End => study.pause(),
        Tick::Show => {}
    }
    unsafe {
        study.show();
    }
}

/// # Safety
/// The editor owns the main window and its timer. The source clock must
/// be readable until copied. It can belong to a study being replaced.
#[no_mangle]
pub unsafe extern "C" fn solar_begin(
    sun: *mut Json,
    year: bool,
    speed: f64,
    loop_: bool,
    now: u64,
) -> bool {
    if !speed.is_finite() || speed <= 0. {
        return false;
    }
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let Some(next) = Study::from_sun(unsafe { PlanRef::from_raw(sun) }) else {
        return false;
    };
    unsafe {
        solar_stop();
    }
    if !mark.current() || study_running() {
        return false;
    }
    let next = Rc::new(next);
    let mut t = next.timing.get();
    t.speed = speed;
    t.repeat = loop_;
    next.timing.set(t);
    next.set_period(unsafe { PlanRef::from_raw(plan()) }.settings(), year, false);
    STUDY.set(Some(next.clone()));
    if !unsafe { next.play(now) } {
        unsafe {
            next.close();
        }
        return false;
    }
    unsafe {
        update_ui();
        next.show();
    }
    next.current()
}

/// Resource 234 contains two date/time picker controls. Only pass a
/// SYSTEMTIME or a format string to that class, and only synchronously.
fn study_picker(window: DialogWindow<'_>, id: i32) -> Option<*mut c_void> {
    if !window.is_live() || !matches!(id, 11 | 12) {
        return None;
    }
    let child = unsafe { GetDlgItem(window.handle, id) };
    if child.is_null() {
        return None;
    }
    let mut name = [0; 32];
    let n = unsafe { GetClassNameW(child, name.as_mut_ptr(), name.len() as i32) };
    (n > 0 && wide_content(&name) == wide_content(wide_str!("SysDateTimePick32"))).then_some(child)
}

fn configure_picker(window: DialogWindow<'_>, id: i32, format: &[u16], time: _SYSTEMTIME) -> bool {
    let Some(picker) = study_picker(window, id) else {
        return false;
    };
    if !format.contains(&0) {
        return false;
    }
    // SAFETY: the picker consumes the terminated format and SYSTEMTIME
    // during these calls. The first message can trigger nested layout.
    unsafe {
        SendMessageW(picker, 4096 + 50, 0, format.as_ptr() as i64);
    }
    if study_picker(window, id) != Some(picker) {
        return false;
    }
    unsafe {
        SendMessageW(picker, 4096 + 2, 0, std::ptr::from_ref(&time) as i64);
    }
    window.is_live()
}

/// # Safety
/// For a WM_NOTIFY from a standard picker, lp must point to the
/// notification Windows supplied for the duration of this message.
unsafe fn picker_change(window: DialogWindow<'_>, wp: u64, lp: i64) -> Option<_SYSTEMTIME> {
    let picker = study_picker(window, i32::try_from(wp).ok()?)?;
    let header = unsafe { (lp as *const tagNMHDR).as_ref() }?;
    if header.hwndFrom != picker || header.idFrom != wp || header.code != (-759i32 as u32) {
        return None;
    }
    // SAFETY: only DTN_DATETIMECHANGE from the matching control includes
    // this payload. Copy the value before any further message can run.
    let change = unsafe { (lp as *const tagNMDATETIMECHANGE).read() };
    (change.dwFlags == 0).then_some(change.st)
}

impl Study {
    /// # Safety
    /// Called with the live drawing and this study's bound control strip.
    unsafe fn switch_period(&self, window: DialogWindow<'_>, year: bool) {
        let choices = speeds(year);
        if window
            .combo(13, choices.iter().map(|&(_, label)| label), 2)
            .is_none()
        {
            return;
        }
        let mut t = self.timing.get();
        t.speed = f64::from(choices[2].0);
        self.timing.set(t);
        for (id, visible) in [(11, !year), (12, year)] {
            if let Some(control) = study_picker(window, id) {
                unsafe {
                    ShowWindow(control, if visible { 5 } else { 0 });
                }
            }
        }
        if !window.is_live() || !self.current() {
            return;
        }
        self.set_period(unsafe { PlanRef::from_raw(plan()) }.settings(), year, true);
        self.adjust_slider(window);
        unsafe {
            self.show();
        }
    }
    /// # Safety
    /// Only during initialization of a live study window.
    unsafe fn initialize(&self, window: DialogWindow<'_>) {
        unsafe {
            SetWindowLongPtrW(window.handle, -12, i64::from(SUN_STUDY));
        }
        if window
            .combo(
                10,
                [
                    wide_str!("Sunrise to sunset").as_slice(),
                    wide_str!("Year").as_slice(),
                ],
                0,
            )
            .is_none()
        {
            return;
        }
        let t = self.timing.get();
        let (y, m, d) = t.date;
        let time = _SYSTEMTIME {
            wYear: y as u16,
            wMonth: m as u16,
            wDay: d as u16,
            wHour: (t.minutes / 60) as u16,
            wMinute: (t.minutes % 60) as u16,
            ..Default::default()
        };
        let metric = plan_units(unsafe { PlanRef::from_raw(plan()) }) >= MM;
        if !configure_picker(window, 11, wide_str!("yyyy-MM-dd"), time)
            || !configure_picker(
                window,
                12,
                if metric {
                    wide_str!("HH:mm")
                } else {
                    wide_str!("h:mm tt")
                },
                time,
            )
        {
            return;
        }
        window.check(14, t.repeat);
        unsafe {
            self.switch_period(window, false);
        }
    }

    /// # Safety
    /// Apply to the active drawing. Release the clock and drawing borrows
    /// before committing, since the commit can open another window.
    unsafe fn keep_time(&self) {
        if !self.current() {
            return;
        }
        self.pause();
        {
            let held = self.clock.borrow();
            let clock = held.view();
            let mut sun = unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"settings")
                .into_field(c"sun");
            sun.set_text(c"date", clock.text(c"date"));
            sun.set_number(c"minutes", clock.num(c"minutes"));
            sun.set_flag(c"auto", true);
        }
        unsafe {
            changed(true);
            self.show();
        }
    }

    /// # Safety
    /// The registered modeless dialog supplies the message and data.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if msg == 130 {
            self.detach();
            return 0;
        }
        if !self.current() || !window.is_live() {
            return 0;
        }
        let cmd = (wp & 0xffff) as i32;
        let event = ((wp >> 16) & 0xffff) as i32;
        if msg == 16 || (msg == 273 && cmd == 2) {
            unsafe {
                solar_stop();
            }
            return 1;
        }
        if self.dispatching.get() {
            return 0;
        }
        let _dispatch = TemporaryCell::new(&self.dispatching, true);
        match msg {
            272 => {
                unsafe {
                    self.initialize(window);
                }
                return 0;
            }
            276 => {
                let Some(position) =
                    Self::slider(window).and_then(|slider| slider.position_from(lp))
                else {
                    return 0;
                };
                self.pause();
                let mut t = self.timing.get();
                t.position = clamp(f64::from(position), t.first, t.last);
                self.timing.set(t);
                unsafe {
                    self.show();
                }
            }
            78 => {
                let Some(time) = (unsafe { picker_change(window, wp, lp) }) else {
                    return 0;
                };
                let mut t = self.timing.get();
                if !t.pick(wp, time) {
                    return 0;
                }
                self.timing.set(t);
                if t.year {
                    self.set_minutes(t.minutes);
                } else {
                    self.set_period(
                        unsafe { PlanRef::from_raw(plan()) }.settings(),
                        false,
                        false,
                    );
                    self.adjust_slider(window);
                }
                unsafe {
                    self.show();
                }
            }
            273 => match (cmd, event) {
                (10, 1) => {
                    let Some(selected) = window.combo_index(10) else {
                        return 0;
                    };
                    unsafe {
                        self.switch_period(window, selected == 1);
                    }
                    if self.current() {
                        unsafe {
                            arrange_windows();
                        }
                    }
                }
                (13, 1) => {
                    let mut t = self.timing.get();
                    let speed = window
                        .combo_index(13)
                        .and_then(|i| speeds(t.year).get(i as usize));
                    if let Some(&(value, _)) = speed {
                        t.speed = f64::from(value);
                        self.timing.set(t);
                    }
                }
                (14, 0) => {
                    let mut t = self.timing.get();
                    t.repeat = window.checked(14);
                    self.timing.set(t);
                }
                (17, 0) => {
                    if self.playing() {
                        self.pause();
                    } else if !unsafe { self.play(GetTickCount64()) } && self.current() {
                        unsafe {
                            notice(wide_ptr!("Could not resume the sun study."));
                        }
                    }
                    unsafe {
                        self.show();
                    }
                }
                (18, 0) => unsafe { self.keep_time() },
                (19, 0) => unsafe { export_study() },
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Requires the live main window and the active editor drawing.
unsafe fn study_dialog() {
    if unsafe { solar_stop() } {
        return;
    }
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
    }
    if !mark.current() || study_running() {
        return;
    }
    let source = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"sun")
        .as_ptr()
        .cast_mut();
    if app().view.get() == PLAN_VIEW
        || !unsafe { solar_begin(source, false, 60., true, GetTickCount64()) }
    {
        if !study_running() && mark.current() {
            unsafe {
                notice(wide_ptr!("Could not start the sun study."));
            }
        }
        return;
    }
    let Some(study) = active_study() else {
        return;
    };
    let weak = Rc::downgrade(&study);
    let dialog = ModelessDialog::new(234, move |window, msg, wp, lp| {
        let Some(target) = weak.upgrade() else {
            return 0;
        };
        // SAFETY: only the registered window can dispatch here.
        unsafe { target.message(window, msg, wp, lp) }
    });
    let opened = dialog.is_some_and(|bar| study.bar.set(bar).is_ok())
        && study
            .bar
            .get()
            .is_some_and(|bar| unsafe { bar.open(app().main.get()) });
    if !study.current() {
        return;
    }
    if !opened {
        unsafe {
            solar_stop();
            notice(wide_ptr!("Could not open the sun study controls."));
        }
        return;
    }
    unsafe {
        arrange_windows();
    }
    if let Some(window) = study.window() {
        unsafe {
            ShowWindow(window.handle, 4);
            update_ui();
        }
    }
}

const STUDY_PADDING: i32 = 12;
const STUDY_HEADER: i32 = 44;
const SEQUENCE_LIMIT: usize = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
struct StudySize {
    frame_width: i32,
    frame_height: i32,
    columns: i32,
    width: i32,
    height: i32,
    count: usize,
}

impl StudySize {
    fn new(width: i32, height: i32, count: usize, separate: bool) -> Option<Self> {
        if !(1..=24).contains(&count)
            || !(1..=4096).contains(&width)
            || !(1..=4096).contains(&height)
        {
            return None;
        }
        let mut size = Self {
            frame_width: width,
            frame_height: height,
            columns: 1,
            width,
            height,
            count,
        };
        if !separate {
            if !(160..=1920).contains(&width) || height < 40 {
                return None;
            }
            // At most four columns and six rows. All products here fit i32.
            size.columns = (1..=4).find(|&n| n * n >= count as i32).unwrap_or(4);
            let rows = (count as i32 + size.columns - 1) / size.columns;
            size.width = size.columns * (width + STUDY_PADDING) + STUDY_PADDING;
            size.height = STUDY_HEADER + rows * (height + STUDY_PADDING) + STUDY_PADDING;
            if size.height > 16384 || size.width * size.height > 64_000_000 {
                return None;
            }
        }
        Some(size)
    }

    fn frame(self, index: usize, separate: bool) -> Option<tagRECT> {
        if index >= self.count {
            return None;
        }
        let i = index as i32;
        let (left, top) = if separate {
            (0, 0)
        } else {
            (
                STUDY_PADDING + i % self.columns * (self.frame_width + STUDY_PADDING),
                STUDY_HEADER
                    + STUDY_PADDING
                    + i / self.columns * (self.frame_height + STUDY_PADDING),
            )
        };
        let r = tagRECT {
            left,
            top,
            right: left + self.frame_width,
            bottom: top + self.frame_height,
        };
        (r.right <= self.width && r.bottom <= self.height).then_some(r)
    }
}

fn hourly_path(base: &DrawingPath, day: (i32, i32, i32), minutes: i32) -> Option<DrawingPath> {
    if base.is_empty() || !(0..1440).contains(&minutes) {
        return None;
    }
    let mut units = base.units().to_vec();
    let (y, m, d) = day;
    units.extend(
        format!(
            "-{y:04}-{m:02}-{d:02}-{:02}{:02}.png",
            minutes / 60,
            minutes % 60
        )
        .encode_utf16(),
    );
    DrawingPath::new(&units)
}

/// Reserve every filename exclusively before the first frame. Only handles
/// opened by this transaction can be rolled back, including a partial commit.
struct FrameSequence {
    files: Vec<std::fs::File>,
    remaining: usize,
    committed: bool,
}

impl FrameSequence {
    fn disposition(file: &std::fs::File, delete: bool) -> bool {
        use std::os::windows::io::AsRawHandle;
        let mut info = _FILE_DISPOSITION_INFO {
            DeleteFileW: u8::from(delete),
        };
        // SAFETY: File owns an exclusive Windows handle with DELETE access.
        // The typed disposition is copied for this request, never retained.
        unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<_FILE_DISPOSITION_INFO>() as u32,
            ) != 0
        }
    }

    fn reserve(base: &DrawingPath, day: (i32, i32, i32), times: &[i32]) -> Option<Self> {
        use std::os::windows::{ffi::OsStringExt, fs::OpenOptionsExt};
        if !(1..=24).contains(&times.len()) {
            return None;
        }
        let mut sequence = Self {
            files: Vec::with_capacity(times.len()),
            remaining: SEQUENCE_LIMIT,
            committed: false,
        };
        for &time in times {
            let path = hourly_path(base, day, time)?;
            let name = std::ffi::OsString::from_wide(path.units());
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(0)
                .access_mode(0x4000_0000 | 0x1_0000)
                .open(name)
                .ok()?;
            sequence.files.push(file);
            if !Self::disposition(sequence.files.last()?, true) {
                return None;
            }
        }
        Some(sequence)
    }

    fn write(&mut self, index: usize, size: StudySize, pixels: &[u32]) -> bool {
        use std::io::Write;
        let Some(file) = self.files.get_mut(index) else {
            return false;
        };
        let Some(_apartment) = ComApartment::try_single_threaded() else {
            return false;
        };
        // SAFETY: the factory and all encoder references drop before COM.
        let Some(factory) = (unsafe { imaging_factory() }) else {
            return false;
        };
        with_rgb_png(
            &factory,
            size.width,
            size.height,
            bgra_bytes(pixels),
            |bytes| {
                let Some(left) = self.remaining.checked_sub(bytes.len()) else {
                    return false;
                };
                if bytes.is_empty() || file.write_all(bytes).is_err() || file.sync_all().is_err() {
                    return false;
                }
                self.remaining = left;
                true
            },
        ) == Some(true)
    }

    fn finish(mut self) -> bool {
        self.committed = self.files.iter().all(|file| Self::disposition(file, false));
        self.committed
    }
}

impl Drop for FrameSequence {
    fn drop(&mut self) {
        if !self.committed {
            for file in &self.files {
                Self::disposition(file, true);
            }
        }
    }
}

fn study_heading(site: PlanRef<'_>, clock: PlanRef<'_>) -> Vec<u16> {
    let mut text: Vec<_> = "Shadow study - ".encode_utf16().collect();
    text.extend(windows_units(clock.text(c"date")).take(10));
    text.extend(" - ".encode_utf16());
    if clock.text(c"city").is_empty() {
        text.extend(
            format!(
                "{:.2}°, {:.2}°",
                site.num(c"latitude"),
                site.num(c"longitude")
            )
            .encode_utf16(),
        );
    } else {
        let mut place = [0; 256];
        write_wide(&mut place, clock.text(c"city"));
        text.extend_from_slice(wide_content(&place));
    }
    text
}

struct StudySurface {
    image: MemorySurface,
    label: Option<UiFont>,
}

impl StudySurface {
    fn new(size: StudySize, heading: Option<&[u16]>, labels: bool) -> Option<Self> {
        let mut image = MemorySurface::initialized(size.width, -size.height, |pixels| {
            pixels.fill(0x00ff_ffff)
        })?;
        if let Some(heading) = heading {
            let title = UiFont::new(-18, 0, 600, false, false, 4)?;
            let mut surface = image.drawing()?;
            let bounds = tagRECT {
                left: STUDY_PADDING,
                top: 4,
                right: size.width - STUDY_PADDING,
                bottom: STUDY_HEADER + 4,
            };
            if !surface.text(&title)?.line_label(bounds, 0x25292a, heading) {
                return None;
            }
        }
        let label = if labels {
            Some(UiFont::new(-14, 0, 600, false, false, 4)?)
        } else {
            None
        };
        Some(Self { image, label })
    }

    fn annotate(&mut self, r: tagRECT, time: i32, metric: bool) -> Option<()> {
        let mut surface = self.image.drawing()?;
        surface.frame(r, 0xcad3d6);
        if let Some(font) = &self.label {
            let text: Vec<_> = hour_text(time, metric).encode_utf16().collect();
            let mut label = surface.text(font)?;
            let size = label.measure(&text)?;
            let background = tagRECT {
                left: r.left + 8,
                top: r.top + 8,
                right: r.left + 24 + size.cx,
                bottom: r.top + 32,
            };
            label.style(0xffffff, 0, Some(0x2c2522));
            let at = tagPOINT {
                x: r.left + 16,
                y: r.top + 8 + (24 - size.cy) / 2,
            };
            if !label.opaque(at, background, &text) {
                return None;
            }
        }
        Some(())
    }
}

struct ShadowSheet {
    times: Vec<i32>,
    size: StudySize,
    done: usize,
    metric: bool,
    surface: StudySurface,
    files: Option<FrameSequence>,
    study: Rc<Study>,
    mark: DrawingMark,
    view: ViewMark,
}

impl ShadowSheet {
    fn prepare(
        path: &DrawingPath,
        drawing: PlanRef<'_>,
        sun: PlanRef<'_>,
        width: i32,
        height: i32,
        labels: bool,
        separate: bool,
    ) -> Option<Self> {
        let mark = DrawingMark::capture()?;
        if path.is_empty() || !mark.matches(drawing) {
            return None;
        }
        let study = Rc::new(Study::from_sun(sun)?);
        let site = drawing.settings();
        let mut hours = [0; 24];
        let n = daylight_frames(day_at(site, sun), &mut hours);
        let size = StudySize::new(width, height, n, separate)?;
        let times = hours[..n].to_vec();
        let metric = plan_units(drawing) >= MM;
        let heading = (!separate).then(|| study_heading(site, sun));
        let view = ViewMark::capture();
        let files = if separate {
            Some(FrameSequence::reserve(
                path,
                study.timing.get().date,
                &times,
            )?)
        } else {
            None
        };
        let surface = StudySurface::new(size, heading.as_deref(), labels && !separate)?;
        Some(Self {
            times,
            size,
            done: 0,
            metric,
            surface,
            files,
            study,
            mark,
            view,
        })
    }

    fn current(&self) -> bool {
        self.study.current() && self.mark.current() && self.view.current()
    }
    fn complete(&self) -> bool {
        self.done == self.times.len()
    }

    /// # Safety
    /// The editor is rendering the active drawing. No other code may use
    /// this surface or its DC during the synchronous render and encode.
    unsafe fn next(&mut self, cancel: &Cell<bool>) -> bool {
        if cancel.get() || !self.current() {
            return false;
        }
        let Some(&time) = self.times.get(self.done) else {
            return false;
        };
        let Some(rect) = self.size.frame(self.done, self.files.is_some()) else {
            return false;
        };
        let _drawing = EditorGuard::enter();
        if !self.study.set_minutes(time)
            || !unsafe { CameraRequest::default().paint(self.surface.image.dc(), rect) }
            || cancel.get()
            || !self.current()
        {
            return false;
        }
        if let Some(files) = &mut self.files {
            // SAFETY: the guard excludes recursive draws. The owned DIB
            // synchronizes GDI writes before exposing its checked slice.
            let Some(pixels) = (unsafe { self.surface.image.pixels_mut() }) else {
                return false;
            };
            if !files.write(self.done, self.size, pixels) {
                return false;
            }
        } else if self.surface.annotate(rect, time, self.metric).is_none() {
            return false;
        }
        if cancel.get() || !self.current() {
            return false;
        }
        self.done += 1;
        true
    }

    fn save(self, path: &DrawingPath) -> bool {
        if !self.complete() || !self.current() {
            return false;
        }
        if let Some(files) = self.files {
            return files.finish();
        }
        let Some(spec) = ImageSpec::new(self.size.width, self.size.height, PlanRef::empty()) else {
            return false;
        };
        let mut bitmap = self.surface.image.finish();
        // SAFETY: finish detached the bitmap and deleted the only DC.
        let Some(pixels) = (unsafe { bitmap.pixels_mut() }) else {
            return false;
        };
        save_pixels(path, spec, pixels, || {
            !self.study.current() || !self.mark.current() || !self.view.current()
        })
    }
}

/// Only one timer tick can own the sheet. A nested close can cancel it,
/// even when the current frame is inside a driver or the PNG encoder.
struct StudyProgress {
    job: Cell<Option<ShadowSheet>>,
    cancelled: Cell<bool>,
    ended: Cell<bool>,
}

impl StudyProgress {
    fn end(&self, window: DialogWindow<'_>, result: i64) {
        if self.ended.replace(true) {
            return;
        }
        window.stop_timer(1);
        window.end_with(result);
    }

    /// # Safety
    /// Dispatch for the editor's modal progress dialog, resource 204.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64) -> i64 {
        if self.ended.get() {
            return 0;
        }
        match msg {
            272 => {
                window.title(wide_str!("Rendering Shadow Study"));
                if !self.ended.get() && !window.restart_timer(1, 10) {
                    self.end(window, 0);
                }
                1
            }
            16 | 273 if msg == 16 || wp & 0xffff == 2 => {
                self.cancelled.set(true);
                self.end(window, 2);
                1
            }
            275 if wp == 1 => {
                let Some(mut sheet) = self.job.take() else {
                    return 0;
                };
                let Some(&time) = sheet.times.get(sheet.done) else {
                    self.job.set(Some(sheet));
                    return 0;
                };
                let count = sheet.times.len();
                let when = hour_text(time, sheet.metric);
                let caption: Vec<_> = format!("{when}   ({} of {count})\0", sheet.done + 1)
                    .encode_utf16()
                    .collect();
                window.child_text(10, &caption);
                if !self.ended.get() && window.is_live() {
                    // SAFETY: the progress control takes a scalar percentage.
                    unsafe {
                        SendDlgItemMessageW(
                            window.handle,
                            11,
                            1024 + 2,
                            (sheet.done * 100 / count) as u64,
                            0,
                        );
                    }
                }
                if !self.ended.get() && window.is_live() {
                    unsafe {
                        UpdateWindow(window.handle);
                    }
                }
                let ok =
                    !self.ended.get() && window.is_live() && unsafe { sheet.next(&self.cancelled) };
                let complete = sheet.complete();
                self.job.set(Some(sheet));
                if !ok || complete {
                    self.end(window, i64::from(ok));
                }
                1
            }
            _ => 0,
        }
    }
}

/// # Safety
/// Use the current editor drawing and camera on the UI thread. The clock
/// and output path have independent owners throughout the modal operation.
unsafe fn render_study(
    path: &DrawingPath,
    sun: PlanRef<'_>,
    width: i32,
    height: i32,
    labels: bool,
    separate: bool,
) -> bool {
    if !on_editor_thread() || study_running() || app().view.get() == PLAN_VIEW {
        return false;
    }
    let Some(mut sheet) = ShadowSheet::prepare(
        path,
        unsafe { PlanRef::from_raw(plan()) },
        sun,
        width,
        height,
        labels,
        separate,
    ) else {
        return false;
    };
    if study_running() || !sheet.mark.current() || !sheet.view.current() {
        return false;
    }
    let study = sheet.study.clone();
    STUDY.set(Some(study.clone()));
    let main = app().main.get();
    let ok = if main.is_null() {
        let cancel = Cell::new(false);
        while !sheet.complete() && unsafe { sheet.next(&cancel) } {}
        sheet.save(path)
    } else {
        let progress = Rc::new(StudyProgress {
            job: Cell::new(Some(sheet)),
            cancelled: Cell::new(false),
            ended: Cell::new(false),
        });
        let callback = progress.clone();
        let result = unsafe {
            run_dialog(main, 204, move |window, msg, wp, _| {
                callback.message(window, msg, wp)
            })
        };
        progress.cancelled.get()
            || (result == 1 && progress.job.take().is_some_and(|job| job.save(path)))
    };
    if study.current() {
        unsafe {
            solar_stop();
        }
    }
    ok
}

/// # Safety
/// The path must be terminated and the clock readable until copied.
/// Run on the editor thread with a live drawing and render context.
#[no_mangle]
pub unsafe extern "C" fn study_sheet(
    path: *mut u16,
    sun: *mut Json,
    w: i32,
    h: i32,
    labels: bool,
) -> bool {
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let Some(clock) = unsafe { PlanRef::from_raw(sun) }.duplicate() else {
        return false;
    };
    unsafe { render_study(&path, clock.view(), w, h, labels, false) }
}

/// # Safety
/// The base name must be terminated and the clock readable until copied.
/// Run on the editor thread with a live drawing and render context.
#[no_mangle]
pub unsafe extern "C" fn study_images(base: *mut u16, sun: *mut Json, w: i32, h: i32) -> bool {
    let Some(base) = (unsafe { DrawingPath::from_native(base) }) else {
        return false;
    };
    let Some(clock) = unsafe { PlanRef::from_raw(sun) }.duplicate() else {
        return false;
    };
    unsafe { render_study(&base, clock.view(), w, h, false, true) }
}

unsafe extern "C" fn study_output_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    if let Some(labels) = ui.edit(|edits| !edits.view().is(c"output", c"sequence")) {
        ui.enable(c"labels", labels);
    }
}

fn study_dimensions(sun: PlanRef<'_>, view_width: i32, view_height: i32) -> (i32, i32) {
    let width = sun.number(c"width", 640.) as i32;
    let mut height = sun.num(c"height") as i32;
    if height == 0 {
        let ratio = if view_width > 0 && view_height > 0 {
            f64::from(view_height) / f64::from(view_width)
        } else {
            9. / 16.
        };
        height = clamp((f64::from(width) * ratio).round(), 40., 4096.) as i32;
    }
    (width, height)
}

/// # Safety
/// Called on the UI thread. Prompt using an independent copy of the
/// original study time, never a pointer into playback or the live drawing.
unsafe fn save_study_images(current: Option<json::Owned>) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    if mode_command(unsafe { active_render_settings() }.view()) == R_PBR {
        unsafe {
            notice(wide_ptr!(
                "Choose a rendering technique other than Physically Based for a shadow study."
            ));
        }
        return;
    }
    let Some(mut sun) = current.or_else(|| {
        unsafe { PlanRef::from_raw(plan()) }
            .settings()
            .field(c"sun")
            .duplicate()
    }) else {
        return;
    };
    for name in [c"output", c"width", c"height", c"labels"] {
        sun.edit().unset(name);
    }
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Study"),
        c"date",
        wide_str!("Date (YYYY-MM-DD)"),
        LABEL,
    );
    fields
        .add(wide_str!("Study"), c"output", wide_str!("Output"), CHOICE)
        .options(c"sheet=Single PNG sheet|sequence=Separate PNG images");
    fields
        .add(
            wide_str!("Study"),
            c"width",
            wide_str!("Frame width (pixels)"),
            INTEGER,
        )
        .range(640., 160., 4096.);
    fields
        .add(
            wide_str!("Study"),
            c"height",
            wide_str!("Height (0 for view ratio)"),
            INTEGER,
        )
        .range(0., 0., 4096.);
    fields
        .add(
            wide_str!("Study"),
            c"labels",
            wide_str!("Label each frame on the sheet"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Study"),
            c"info",
            wide_str!("Sheet limit"),
            READ_FIELD,
        )
        .options(c"1920 px per frame, 64 megapixels total");
    fields
        .add(
            wide_str!("Study"),
            c"sequenceInfo",
            wide_str!("Separate image limits"),
            READ_FIELD,
        )
        .options(c"4096 px per side, 512 MiB total");
    let active = || mark.current() && view.current() && !study_running();
    while active() {
        let options = Inspector {
            on_edit: Some(study_output_fields),
            ..Default::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Save Shadow Study Images"), &mut sun, options) }
            || !active()
        {
            return;
        }
        let sun = sun.view();
        let separate = sun.is(c"output", c"sequence");
        let (w, h) = study_dimensions(sun, app().width.get(), app().height.get());
        if calendar(sun).is_none() || h < 40 || (!separate && w > 1920) {
            unsafe {
                notice(wide_ptr!("Enter a valid date. Use a frame height of 40 pixels or more, and up to 1920 pixels wide for a sheet."));
            }
            continue;
        }
        let Some(mut path) = (unsafe {
            choose_file(
                wide_content(wide_str!("Shadow study")),
                true,
                "png",
                "PNG images\0*.png\0",
            )
        }) else {
            return;
        };
        if !active() {
            return;
        }
        if separate && path.has_extension(".png") {
            let Some(base) = DrawingPath::new(&path.units()[..path.units().len() - 4]) else {
                return;
            };
            path = base;
        }
        if app().view.get() == PLAN_VIEW {
            unsafe {
                show_view(ORBIT_VIEW);
            }
        }
        if !mark.current() || app().view.get() == PLAN_VIEW || study_running() {
            return;
        }
        if !unsafe { render_study(&path, sun, w, h, sun.option(c"labels", true), separate) }
            && mark.current()
        {
            unsafe {
                notice(wide_ptr!("Could not finish the shadow study. Check the location and image size. For separate images use a new filename."));
            }
        }
        break;
    }
}

/// # Safety
/// Export on the editor thread. A save dialog can replace the drawing,
/// close the control strip or start playback with a new clock.
unsafe fn export_study() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let Some(study) = active_study().filter(|s| s.window().is_some()) else {
        unsafe {
            solar_stop();
        }
        if mark.current() && !study_running() {
            unsafe {
                save_study_images(None);
            }
        }
        return;
    };
    let Some(clock) = study.snapshot() else {
        return;
    };
    let resume = study.playing();
    if !study.detach() {
        return;
    }
    unsafe {
        save_study_images(Some(clock));
    }
    if !mark.current() || study_running() || study.window().is_none() {
        return;
    }
    STUDY.set(Some(study.clone()));
    if resume {
        unsafe {
            study.play(GetTickCount64());
        }
    }
    unsafe {
        study.show();
        update_ui();
    }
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
    change_render_settings(patch);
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
    if !solar_drag(cmd) || !on_editor_thread() || preview_in_use() || editor_busy() {
        return false;
    }
    thread_local! {static DRAG:Cell<SkyDrag>=Cell::default();}
    // SAFETY: no modal owner or output is borrowing this slot. Work on
    // a detached patch and return ownership before notifying the editor.
    let previous = unsafe { exchange_render_preview(None) };
    if commit0 {
        DRAG.set(SkyDrag::default());
        if let Some(patch) = previous {
            unsafe {
                change_render_settings(patch);
            }
        }
    } else {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let (mut drag, mut patch) = if let Some(patch) = previous {
            (DRAG.get(), patch)
        } else {
            let mut options = unsafe { active_render_settings() };
            let start = if cmd == R_ROTATE {
                v(options.view().num(c"backdropRotation"), 0.)
            } else {
                sky_control(drawing, options.edit(), cmd, app().yaw.get())
            };
            (
                SkyDrag {
                    start,
                    motion: V::default(),
                },
                json::Owned::empty_object(),
            )
        };
        drag.apply(
            patch.edit(),
            cmd,
            diff,
            drawing.settings().num(c"northAngle"),
        );
        DRAG.set(drag);
        unsafe {
            exchange_render_preview(Some(patch));
            redraw();
        }
    }
    true
}

/// # Safety
/// Only the UI thread may project the live editor scene or publish changes.
unsafe fn selected_shadows(make: bool) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(rows) = selected_angles(drawing) else {
        unsafe {
            notice(wide_ptr!("Select one or more Sun Angle arrows first."));
        }
        return;
    };
    let angles = drawing.field(c"sunAngles");
    let sources: Vec<_> = rows
        .iter()
        .map(|&i| ShadowSource::read(drawing, angles.at(i)))
        .collect();
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    if sources
        .iter()
        .any(|s| shadow_locked(library, drawing, s.key()))
    {
        unsafe {
            notice(wide_ptr!(
                "Unlock the shadow's layer before changing its outline."
            ));
        }
        return;
    }
    let batch: Option<Vec<_>> = {
        let _guard = EditorGuard::enter();
        let mut remaining = 250_000;
        sources
            .into_iter()
            .map(|s| {
                unsafe { s.prepare(plan(), make) }.filter(|change| change.within(&mut remaining))
            })
            .collect()
    };
    if !mark.current() {
        return;
    }
    let Some(batch) = batch else {
        unsafe {
            notice(wide_ptr!(
                "The projected shadows are too complex. Select fewer sun angles."
            ));
        }
        return;
    };
    // Clear all borrowed shadow identities before removing any rows. No
    // callbacks occur between this point and restoring the arrow selection.
    unsafe {
        select_one(null_mut());
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let mut any = false;
    for change in batch {
        any |= change.apply(drawing.reborrow()) > 0;
    }
    let angles = drawing.view().field(c"sunAngles");
    for index in rows {
        unsafe {
            toggle_selection(angles.at(index).as_ptr().cast_mut());
        }
    }
    unsafe {
        changed(true);
    }
    if make && !any && mark.same_drawing() {
        unsafe {
            notice(wide_ptr!(
                "No shadow was found. Check the sun altitude and visible model."
            ));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn solar_command(cmd: i32) -> bool {
    if cmd == SUN_ANGLE {
        if !level_allowed(PlanRef::from_raw(plan()), floor_data()) {
            notice(wide_ptr!(
                "Place a sun angle on the first floor or the level directly below it."
            ));
        } else {
            begin_variant(LINE_TOOL, SUN_ANGLE, None);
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
        let Some(mark) = DrawingMark::capture() else {
            return true;
        };
        unsafe {
            solar_stop();
        }
        if !mark.current() {
            return true;
        }
        let site = unsafe { PlanRef::from_raw(plan()) }.settings();
        if let Some(time) = site_time(site, site.field(c"sun"), utc_now()) {
            let clock = unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"settings")
                .into_field(c"sun");
            apply_time(clock, time);
        }
        unsafe {
            change_render_settings(sun_time_mode());
        }
        if mark.same_drawing() {
            unsafe {
                changed(true);
            }
        }
    } else if solar_drag(cmd) {
        solar_stop();
        if app().view.get() == PLAN_VIEW {
            show_view(ORBIT_VIEW);
        }
        if app().mouse_nav.get() == cmd {
            return nav_escape();
        }
        let options = active_render_settings();
        let o = options.view();
        let following = cmd == SUN_MOVE && o.flag(c"sunFollowsCamera");
        let sphere = o.is(c"backdrop", c"image")
            && (o.flag(c"backdropSpherical")
                || PlanRef::from_raw(plan())
                    .field(c"renderBackdrops")
                    .find_id(o.text(c"backdropImage"))
                    .flag(c"spherical"));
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
    fn study_sizes_bound_every_frame_before_allocating_a_bitmap() {
        for count in 1..=24 {
            let size = StudySize::new(160, 92, count, false).unwrap();
            for i in 0..count {
                let r = size.frame(i, false).unwrap();
                assert!(
                    r.left >= 12
                        && r.top >= 56
                        && r.right <= size.width - 12
                        && r.bottom <= size.height - 12
                );
                assert_eq!((r.right - r.left, r.bottom - r.top), (160, 92));
            }
            assert!(size.frame(count, false).is_none());
        }
        for (w, h, n) in [
            (160, 92, 0),
            (160, 92, 25),
            (1920, 4096, 24),
            (1921, 40, 1),
            (160, 39, 1),
        ] {
            assert!(StudySize::new(w, h, n, false).is_none());
        }
        assert!(StudySize::new(4096, 4096, 24, true).is_some());
        assert!(StudySize::new(4097, 1, 1, true).is_none());
        assert!(StudySize::new(i32::MAX, i32::MAX, 24, true).is_none());
    }

    #[test]
    fn study_filenames_preserve_utf16_and_reject_overlong_paths() {
        let base = DrawingPath::new(&[65, 0xd801]).unwrap();
        let day = (2024, 2, 29);
        let path = hourly_path(&base, day, 65).unwrap();
        assert_eq!(&path.units()[..2], base.units());
        assert_eq!(
            String::from_utf16(&path.units()[2..]).unwrap(),
            "-2024-02-29-0105.png"
        );
        assert!(hourly_path(&base, day, 1440).is_none());
        let long = DrawingPath::new(&vec![65; DRAWING_PATH_UNITS - 1]).unwrap();
        assert!(hourly_path(&long, day, 0).is_none());
    }

    #[test]
    fn study_clock_keeps_typed_picker_state_and_handles_leap_years() {
        let original = json::Owned::from_bytes(br#"{"date":"2024-02-29","minutes":801}"#).unwrap();
        let study = Study::from_sun(original.view()).unwrap();
        study.set_period(PlanRef::empty(), true, true);
        let mut timing = study.timing.get();
        assert_eq!(
            (timing.first, timing.position, timing.last),
            (0., 59., 365.)
        );
        assert!(!timing.pick(
            12,
            _SYSTEMTIME {
                wHour: 24,
                ..Default::default()
            }
        ));
        assert!(!timing.pick(11, _SYSTEMTIME::default()));
        assert_eq!(timing.minutes, 801);
        timing.repeat = false;
        timing.speed = 7.;
        timing.previous = 100;
        assert_eq!(timing.advance(600_000, true), Tick::Wait);
        assert_eq!(timing.advance(600_000, false), Tick::Show);
        assert_eq!(timing.position, 59.);
        assert_eq!(timing.advance(700_000, false), Tick::End);
        assert_eq!(timing.position, 365.);
        study.timing.set(timing);
        study.caption(PlanRef::empty());
        let mut snapshot = study.snapshot().unwrap();
        assert!(snapshot.view().is(c"date", c"2024-12-31"));
        snapshot.edit().set_number(c"minutes", 5.);
        assert_eq!(study.snapshot().unwrap().view().num(c"minutes"), 801.);
        assert!(original.view().is(c"date", c"2024-02-29"));
        assert!(!original.view().has(c"auto"));
        timing.year = false;
        assert!(!timing.pick(
            11,
            _SYSTEMTIME {
                wYear: 2025,
                wMonth: 2,
                wDay: 29,
                ..Default::default()
            }
        ));
        assert_eq!(timing.date, (2024, 2, 29));
    }

    #[test]
    fn closing_an_old_study_cannot_detach_its_replacement() {
        let sun = json::Owned::from_bytes(br#"{"date":"2024-02-29","minutes":801}"#).unwrap();
        let old = Rc::new(Study::from_sun(sun.view()).unwrap());
        let new = Rc::new(Study::from_sun(sun.view()).unwrap());
        STUDY.set(Some(old.clone()));
        assert!(old.detach());
        STUDY.set(Some(new.clone()));
        assert!(!old.detach());
        assert!(new.current());
        {
            let _edit = new.clock.borrow_mut();
            assert!(study_time().is_null());
            assert!(new.snapshot().is_none());
        }
        assert!(!study_time().is_null());
        assert!(
            std::thread::spawn(|| study_time().is_null() && !study_running())
                .join()
                .unwrap()
        );
        assert!(new.detach());
        assert!(study_time().is_null());
    }

    #[test]
    fn study_strip_wraps_and_time_uses_the_drawing_units() {
        let (controls, short) = study_layout(800, false);
        let (narrow, tall) = study_layout(240, true);
        assert!(tall > short);
        assert_eq!((controls[1].0, narrow[1].0), (11, 12));
        assert_eq!((controls[0].1.top, controls[5].1.top), (3, 23));
        for span in [1, 5, 400, 1000, i32::MAX] {
            assert!(study_layout(span, false)
                .0
                .iter()
                .all(|(_, r)| r.right > r.left && r.bottom > r.top));
        }
        assert_eq!(hour_text(0, false), "12:00 AM");
        assert_eq!(hour_text(720, false), "12:00 PM");
        assert_eq!(hour_text(1439, true), "23:59");
    }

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
