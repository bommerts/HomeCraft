use crate::*;
#[no_mangle]
pub static mut unit_names: [*mut i8; 5] = unsafe {
    [
        c"ft-in".as_ptr().cast_mut(),
        c"in".as_ptr().cast_mut(),
        c"mm".as_ptr().cast_mut(),
        c"cm".as_ptr().cast_mut(),
        c"m".as_ptr().cast_mut(),
    ]
};
static mut factors: [f64; 5] = unsafe { [1.0f64, 1.0f64, 25.4f64, 2.54f64, 0.0254f64] };
#[no_mangle]
pub unsafe extern "C" fn units(p: *mut Json) -> i32 {
    let u: *mut i8 = text(
        get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
        c"units".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(u, *(&raw mut unit_names as *mut *mut i8).offset(i as isize)) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return if (is(
        p,
        c"units".as_ptr().cast_mut(),
        c"metric".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        MM
    } else {
        FEET
    };
}

unsafe fn skip(mut s: *mut i8) -> *mut i8 {
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    return s;
}

unsafe fn decimal(s: *mut *mut i8, x: *mut f64) -> bool {
    let p: *mut i8 = skip(*s);
    if isdigit((*p as u8) as i32) == 0 && (*p as i32) != 46 {
        return false;
    }
    let mut end: *mut i8 = p;
    while isdigit((*end as u8) as i32) != 0 {
        end = end.add(1);
    }
    if (*end as i32) == 46 {
        end = end.add(1);
        while isdigit((*end as u8) as i32) != 0 {
            end = end.add(1);
        }
    }
    (*x) = strtod(p, s);
    return ((*s) == end && (*s) != p && fpclassify(2, 1, -1i32, -2i32, 0, *x as f64) <= 0);
}

unsafe fn mixed(s: *mut *mut i8, x: *mut f64) -> bool {
    let mut a: f64 = 0.0;
    let mut b: f64 = 0.0f64;
    let mut d: f64 = 0.0;
    if !decimal(s, &raw mut a) {
        return false;
    }
    let end: *mut i8 = *s;
    (*s) = skip(*s);
    if (*(*s) as i32) == 47 {
        b = a;
        a = 0.0f64;
    } else if (*s) != end && isdigit((*(*s) as u8) as i32) != 0 {
        if !decimal(s, &raw mut b) || (*(*s) as i32) != 47 {
            return false;
        }
    } else {
        (*x) = a;
        return true;
    }
    {
        let place = s;
        *place = (*place).add(1);
        *place
    };
    if !decimal(s, &raw mut d) || d == 0.0f64 {
        return false;
    }
    (*x) = a + b / d;
    (*s) = skip(*s);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn read_length(mut s: *mut i8, mut u: i32, x: *mut f64) -> bool {
    if s.is_null() || x.is_null() || u < FEET || u > METERS {
        return false;
    }
    let mut buf: [i8; 128] = [0; 128];
    let mut n: usize = 0usize;
    'cycle1: while (*s) != 0 {
        if n >= size_of::<[i8; 128]>() - 1usize {
            return false;
        }
        if strncmp(s, c"\xe2\x80".as_ptr().cast_mut(), 2usize) == 0
            && ((*s.offset(2isize) as u8) as i32) >= 128
        {
            let end: u8 = *s.offset(2isize) as u8;
            if (end as i32) == 153 || (end as i32) == 178 {
                (*(&raw mut buf as *mut i8).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = 39 as i8;
            } else if (end as i32) == 157 || (end as i32) == 179 {
                (*(&raw mut buf as *mut i8).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = 34 as i8;
            } else {
                return false;
            }
            {
                let place = &raw mut s;
                *place = (*place).offset(3isize);
                *place
            };
            {
                continue 'cycle1;
            }
        }
        if (*s as i32) != 44 {
            (*(&raw mut buf as *mut i8).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = tolower((*s as u8) as i32) as i8;
        }
        s = s.add(1);
    }
    while n != 0
        && isspace((*(&raw mut buf as *mut i8).offset((n - 1usize) as isize) as u8) as i32) != 0
    {
        n -= 1;
    }
    (*(&raw mut buf as *mut i8).offset(n as isize)) = 0 as i8;
    let mut p: *mut i8 = skip(&raw mut buf as *mut i8);
    let sign: f64 = (if (*p as i32) == 45 { (-1i32) } else { 1 }) as f64;
    let mut a: f64 = 0.0;
    let mut b: f64 = 0.0f64;
    if (*p as i32) == 45 || (*p as i32) == 43 {
        p = p.add(1);
    }
    if !mixed(&raw mut p, &raw mut a) {
        return false;
    }
    if (*p as i32) == 39
        || strncmp(p, c"ft".as_ptr().cast_mut(), 2usize) == 0
        || strncmp(p, c"feet".as_ptr().cast_mut(), 4usize) == 0
        || strncmp(p, c"foot".as_ptr().cast_mut(), 4usize) == 0
    {
        p = skip(p.offset(
            (if (*p as i32) == 39 {
                1
            } else {
                (if (*p.offset(1isize) as i32) == 116 {
                    2
                } else {
                    4
                })
            }) as isize,
        ));
        if (*p as i32) == 45 {
            p = skip(p.offset(1isize));
        }
        if (*p as i32) != 0 && !mixed(&raw mut p, &raw mut b) {
            return false;
        }
        if (*p as i32) == 109 || (*p as i32) == 99 {
            return false;
        }
        a = a * 12.0f64 + b;
        u = INCHES;
    }
    if (*p) != 0 {
        if strcmp(p, c"\"".as_ptr().cast_mut()) == 0
            || strcmp(p, c"in".as_ptr().cast_mut()) == 0
            || strcmp(p, c"inch".as_ptr().cast_mut()) == 0
            || strcmp(p, c"inches".as_ptr().cast_mut()) == 0
        {
            u = INCHES;
        } else if strcmp(p, c"mm".as_ptr().cast_mut()) == 0 {
            u = MM;
        } else if strcmp(p, c"cm".as_ptr().cast_mut()) == 0 {
            u = CM;
        } else if strcmp(p, c"m".as_ptr().cast_mut()) == 0 {
            u = METERS;
        } else {
            return false;
        }
    }
    (*x) = (sign * a) / (*(&raw mut factors as *mut f64).offset(u as isize));
    return (fpclassify(2, 1, -1i32, -2i32, 0, *x as f64) <= 0 && fabs(*x) < 10000000.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn format_length(out: *mut i8, x: f64, u: i32, fraction: i32) {
    format_measurement(out, x, u, fraction, -1i32);
}

#[no_mangle]
pub unsafe extern "C" fn plan_fraction(p: *mut Json) -> i32 {
    let fraction: f64 = number(
        get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
        c"fraction".as_ptr().cast_mut(),
        8.0f64,
    );
    return (if fraction >= 1.0f64 && fraction <= 64.0f64 {
        (round(fraction) as i32)
    } else {
        8
    });
}

#[no_mangle]
pub unsafe extern "C" fn plan_decimals(p: *mut Json) -> i32 {
    return clamp(
        round(number(
            get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
            c"decimals".as_ptr().cast_mut(),
            -1i32 as f64,
        )),
        -1i32 as f64,
        6.0f64,
    ) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn plan_length(out: *mut i8, x: f64, p: *mut Json) {
    format_measurement(out, x, units(p), plan_fraction(p), plan_decimals(p));
}

#[no_mangle]
pub unsafe extern "C" fn format_measurement(
    out: *mut i8,
    x: f64,
    u: i32,
    fraction: i32,
    places: i32,
) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0) || fabs(x) > 100000000.0f64) {
        strcpy(out, c"?".as_ptr().cast_mut());
        return;
    }
    if u >= MM {
        let decimals: i32 = if places >= 0 && places <= 6 {
            places
        } else {
            (if u == MM {
                0
            } else {
                (if u == CM { 1 } else { 3 })
            })
        };
        let mut t: [i8; 48] = [0; 48];
        snprintf(
            &raw mut t as *mut i8,
            size_of::<[i8; 48]>(),
            c"%.*f".as_ptr().cast_mut(),
            decimals,
            if decimals != 0 {
                (x * (*(&raw mut factors as *mut f64).offset(u as isize)))
            } else {
                round(x * (*(&raw mut factors as *mut f64).offset(u as isize)))
            },
        );
        if decimals != 0 {
            let mut n: usize = strlen(&raw mut t as *mut i8);
            while n != 0 && (*(&raw mut t as *mut i8).offset((n - 1usize) as isize) as i32) == 48 {
                (*(&raw mut t as *mut i8).offset({
                    let place = &raw mut n;
                    *place -= 1;
                    *place
                } as isize)) = 0 as i8;
            }
            if n != 0 && (*(&raw mut t as *mut i8).offset((n - 1usize) as isize) as i32) == 46 {
                (*(&raw mut t as *mut i8).offset((n - 1usize) as isize)) = 0 as i8;
            }
        }
        snprintf(
            out,
            64usize,
            c"%s %s".as_ptr().cast_mut(),
            if strcmp(&raw mut t as *mut i8, c"-0".as_ptr().cast_mut()) == 0 {
                c"0".as_ptr().cast_mut()
            } else {
                (&raw mut t as *mut i8)
            },
            *(&raw mut unit_names as *mut *mut i8).offset(u as isize),
        );
        return;
    }
    let f: i32 = if fraction > 0 && fraction <= 64 {
        fraction
    } else {
        8
    };
    let total: i64 = llround(fabs(x) * (f as f64));
    let mut whole: i32 = (total / (f as i64)) as i32;
    let r: i32 = (total % (f as i64)) as i32;
    let ft: i32 = if u == FEET { (whole / 12) } else { 0 };
    whole -= ft * 12;
    let mut g: i32 = f;
    let mut t: i32 = r;
    while t != 0 {
        let k: i32 = g % t;
        g = t;
        t = k;
    }
    let mut a: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut b: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut c: [i8; 16] = [0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    if ft != 0 {
        snprintf(
            &raw mut a as *mut i8,
            size_of::<[i8; 24]>(),
            c"%d' ".as_ptr().cast_mut(),
            ft,
        );
    }
    if whole != 0 || ft != 0 || r == 0 {
        snprintf(
            &raw mut b as *mut i8,
            size_of::<[i8; 24]>(),
            c"%d%s".as_ptr().cast_mut(),
            whole,
            if r != 0 {
                c" ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    if r != 0 {
        snprintf(
            &raw mut c as *mut i8,
            size_of::<[i8; 16]>(),
            c"%d/%d".as_ptr().cast_mut(),
            r / g,
            f / g,
        );
    }
    snprintf(
        out,
        64usize,
        c"%s%s%s%s\"".as_ptr().cast_mut(),
        if x < 0.0f64 {
            c"-".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut a as *mut i8,
        &raw mut b as *mut i8,
        &raw mut c as *mut i8,
    );
}

#[no_mangle]
pub unsafe extern "C" fn format_area(out: *mut i8, area: f64, u: i32) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, area as f64) <= 0) || fabs(area) > 1e+25f64) {
        strcpy(out, c"?".as_ptr().cast_mut());
        return;
    }
    let metric: bool = u >= MM;
    let number0: f64 = if (metric as i32) != 0 {
        (round(area * 0.0254f64 * 0.0254f64 * 10.0f64) / 10.0f64)
    } else {
        round(area / 144.0f64)
    };
    let mut text0: [i8; 40] = [0; 40];
    snprintf(
        &raw mut text0 as *mut i8,
        size_of::<[i8; 40]>(),
        c"%.*f".as_ptr().cast_mut(),
        if (metric as i32) != 0 && number0 != trunc(number0) {
            1
        } else {
            0
        },
        if number0 == 0.0f64 { 0.0f64 } else { number0 },
    );
    let n: usize = strcspn(&raw mut text0 as *mut i8, c".".as_ptr().cast_mut());
    let mut k: usize = 0usize;
    {
        let mut i: usize = 0usize;
        while i < n {
            {
                if i != 0
                    && (*(&raw mut text0 as *mut i8).offset((i - 1usize) as isize) as i32) != 45
                    && ((n - i) % 3usize) == 0usize
                {
                    (*out.offset({
                        let place = &raw mut k;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 44 as i8;
                }
                (*out.offset({
                    let place = &raw mut k;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *(&raw mut text0 as *mut i8).offset(i as isize);
            }
            i += 1;
        }
    }
    snprintf(
        out.offset(k as isize),
        64usize - k,
        c"%s %s".as_ptr().cast_mut(),
        (&raw mut text0 as *mut i8).offset(n as isize),
        if (metric as i32) != 0 {
            c"m\xc2\xb2".as_ptr().cast_mut()
        } else {
            c"sq ft".as_ptr().cast_mut()
        },
    );
}
