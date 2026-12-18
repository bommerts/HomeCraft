use crate::*;
unsafe fn positive_degrees(mut d: f64) -> f64 {
    d = fmod(d, 360.0f64);
    return if d < 0.0f64 { (d + 360.0f64) } else { d };
}

unsafe fn spaces(mut p: *mut i8) -> *mut i8 {
    while isspace((*p as u8) as i32) != 0 {
        p = p.add(1);
    }
    return p;
}

unsafe fn trimmed(mut p: *mut i8) -> *mut i8 {
    p = spaces(p);
    let mut n: usize = strlen(p);
    while n != 0 && isspace((*p.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        (*p.offset({
            let place = &raw mut n;
            *place -= 1;
            *place
        } as isize)) = 0 as i8;
    }
    return p;
}

unsafe fn unit_token(p: *mut *mut i8) -> i32 {
    let s: *mut i8 = *p;
    let mut names: [[*mut i8; 9]; 3] = [
        {
            let mut values = [null_mut::<i8>(); 9];
            values[0] = c"DEGREES".as_ptr().cast_mut();
            values[1] = c"DEGREE".as_ptr().cast_mut();
            values[2] = c"DEG".as_ptr().cast_mut();
            values[3] = c"D".as_ptr().cast_mut();
            values[4] = c"\xc2\xb0".as_ptr().cast_mut();
            values[5] = c"\xc2\xba".as_ptr().cast_mut();
            values[6] = null_mut::<i8>();
            values
        },
        [
            c"MINUTES".as_ptr().cast_mut(),
            c"MINUTE".as_ptr().cast_mut(),
            c"MIN".as_ptr().cast_mut(),
            c"M".as_ptr().cast_mut(),
            c"'".as_ptr().cast_mut(),
            c"\xe2\x80\xb2".as_ptr().cast_mut(),
            c"\xe2\x80\x99".as_ptr().cast_mut(),
            c"\xe2\x80\x98".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ],
        [
            c"SECONDS".as_ptr().cast_mut(),
            c"SECOND".as_ptr().cast_mut(),
            c"SEC".as_ptr().cast_mut(),
            c"S".as_ptr().cast_mut(),
            c"\"".as_ptr().cast_mut(),
            c"\xe2\x80\xb3".as_ptr().cast_mut(),
            c"\xe2\x80\x9d".as_ptr().cast_mut(),
            c"\xe2\x80\x9c".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ],
    ];
    if strncmp(s, c"''".as_ptr().cast_mut(), 2usize) == 0 {
        {
            let place = p;
            *place = (*place).offset(2isize);
            *place
        };
        return 2;
    }
    if (*s as i32) == 96 {
        {
            let place = p;
            let old = *place;
            *place = (*place).add(1);
            old
        };
        return 1;
    }
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let mut i: i32 = 0;
                while !(*((&raw mut names as *mut [*mut i8; 9]).offset(k as isize) as *mut *mut i8)
                    .offset(i as isize))
                .is_null()
                {
                    {
                        let len: usize = strlen(
                            *((&raw mut names as *mut [*mut i8; 9]).offset(k as isize)
                                as *mut *mut i8)
                                .offset(i as isize),
                        );
                        if strncmp(
                            s,
                            *((&raw mut names as *mut [*mut i8; 9]).offset(k as isize)
                                as *mut *mut i8)
                                .offset(i as isize),
                            len,
                        ) == 0
                        {
                            {
                                let place = p;
                                *place = (*place).offset(len as isize);
                                *place
                            };
                            return k;
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    return -1i32;
}

unsafe fn dms(mut p: *mut i8, out: *mut f64) -> bool {
    let mut next: i32 = 0;
    let mut vals: [f64; 3] = [0.0; 3];
    while (*p) != 0 {
        if next >= 3 || (isdigit((*p as u8) as i32) == 0 && (*p as i32) != 46) {
            return false;
        }
        let mut end: *mut i8 = null_mut::<i8>();
        let n: f64 = strtod(p, &raw mut end);
        if (end == p || !(fpclassify(2, 1, -1i32, -2i32, 0, n as f64) <= 0) || n < 0.0f64) {
            return false;
        }
        p = spaces(end);
        let mut unit0: i32 = unit_token(&raw mut p);
        if unit0 < 0 {
            unit0 = next;
        }
        if unit0 < next || (unit0 != 0 && n >= 60.0f64) {
            return false;
        }
        (*(&raw mut vals as *mut f64).offset(unit0 as isize)) = n;
        next = unit0 + 1;
        p = spaces(p);
        if (*p as i32) == 45 || (*p as i32) == 44 {
            p = spaces(p.offset(1isize));
            if (*p) == 0 {
                return false;
            }
        }
    }
    (*out) = (*(&raw mut vals as *mut f64).offset(0isize))
        + (*(&raw mut vals as *mut f64).offset(1isize)) / 60.0f64
        + (*(&raw mut vals as *mut f64).offset(2isize)) / 3600.0f64;
    return next > 0;
}

#[no_mangle]
pub unsafe extern "C" fn read_angle_degrees(s: *mut i8, angle: *mut f64) -> bool {
    let mut buffer: [i8; 256] = [0; 256];
    if s.is_null() || angle.is_null() || strlen(s) >= size_of::<[i8; 256]>() {
        return false;
    }
    strcpy(&raw mut buffer as *mut i8, s);
    {
        let mut q: *mut i8 = &raw mut buffer as *mut i8;
        while (*q) != 0 {
            (*q) = toupper((*q as u8) as i32) as i8;
            q = q.add(1);
        }
    }
    let mut p: *mut i8 = trimmed(&raw mut buffer as *mut i8);
    let sign: f64 = (if (*p as i32) == 45 { (-1i32) } else { 1 }) as f64;
    if (*p as i32) == 45 || (*p as i32) == 43 {
        p = spaces(p.offset(1isize));
    }
    if !strchr(p, 45).is_null() || !strchr(p, 44).is_null() || !dms(p, angle) {
        return false;
    }
    *angle *= sign;
    return (fpclassify(2, 1, -1i32, -2i32, 0, *angle as f64) <= 0
        && fabs(*angle) <= 10000000.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn format_dms(out: *mut i8, angle: f64) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, angle as f64) <= 0) || fabs(angle) > 10000000.0f64) {
        strcpy(out, c"?".as_ptr().cast_mut());
        return;
    }
    let seconds: i64 = llround(fabs(angle) * 3600.0f64);
    let sign: *mut i8 = if angle < 0.0f64 && seconds != 0 {
        c"-".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
    let d: i32 = (seconds / 3600i64) as i32;
    let m: i32 = ((seconds / 60i64) % 60i64) as i32;
    let s: i32 = (seconds % 60i64) as i32;
    if s != 0 {
        snprintf(
            out,
            64usize,
            c"%s%d\xc2\xb0%d'%d\"".as_ptr().cast_mut(),
            sign,
            d,
            m,
            s,
        );
    } else if m != 0 {
        snprintf(
            out,
            64usize,
            c"%s%d\xc2\xb0%d'".as_ptr().cast_mut(),
            sign,
            d,
            m,
        );
    } else {
        snprintf(out, 64usize, c"%s%d\xc2\xb0".as_ptr().cast_mut(), sign, d);
    }
}

#[no_mangle]
pub unsafe extern "C" fn read_bearing(s: *mut i8, angle: *mut f64) -> bool {
    let mut buffer: [i8; 256] = [0; 256];
    if s.is_null() || strlen(s) >= size_of::<[i8; 256]>() || angle.is_null() {
        return false;
    }
    strcpy(&raw mut buffer as *mut i8, s);
    {
        let mut q: *mut i8 = &raw mut buffer as *mut i8;
        while (*q) != 0 {
            (*q) = toupper((*q as u8) as i32) as i8;
            q = q.add(1);
        }
    }
    let mut p: *mut i8 = trimmed(&raw mut buffer as *mut i8);
    let n: usize = strlen(p);
    let mut due: [*mut i8; 8] = [
        c"N".as_ptr().cast_mut(),
        c"E".as_ptr().cast_mut(),
        c"S".as_ptr().cast_mut(),
        c"W".as_ptr().cast_mut(),
        c"NORTH".as_ptr().cast_mut(),
        c"EAST".as_ptr().cast_mut(),
        c"SOUTH".as_ptr().cast_mut(),
        c"WEST".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(p, *(&raw mut due as *mut *mut i8).offset(i as isize)) == 0 {
                (*angle) = ((i % 4) as f64) * 90.0f64;
                return true;
            }
            i += 1;
        }
    }
    let mut a: f64 = 0.0f64;
    if n >= 2usize
        && ((*p as i32) == 78 || (*p as i32) == 83)
        && ((*p.offset((n - 1usize) as isize) as i32) == 69
            || (*p.offset((n - 1usize) as isize) as i32) == 87)
    {
        let north: bool = (*p as i32) == 78;
        let east: bool = (*p.offset((n - 1usize) as isize) as i32) == 69;
        (*p.offset((n - 1usize) as isize)) = 0 as i8;
        p = trimmed(p.offset(1isize));
        if ((*p as i32) != 0 && !dms(p, &raw mut a)) || a > 90.0f64 {
            return false;
        }
        (*angle) = positive_degrees(if (north as i32) != 0 {
            (if (east as i32) != 0 { a } else { (-a) })
        } else {
            (if (east as i32) != 0 {
                (180.0f64 - a)
            } else {
                (180.0f64 + a)
            })
        });
        return true;
    }
    if strncmp(p, c"AZ".as_ptr().cast_mut(), 2usize) == 0 {
        p = spaces(p.offset(
            (if strncmp(p, c"AZIMUTH".as_ptr().cast_mut(), 7usize) == 0 {
                7
            } else {
                2
            }) as isize,
        ));
        if (*p as i32) == 46 || (*p as i32) == 61 || (*p as i32) == 58 {
            p = spaces(p.offset(1isize));
        }
    }
    if !dms(p, &raw mut a) || a > 360.0f64 {
        return false;
    }
    (*angle) = positive_degrees(a);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn survey_leg(bearing: f64, distance: f64, north: f64) -> V {
    let r: f64 = ((bearing + north) * 3.141592653589793f64) / 180.0f64;
    return mul(v(sin(r), -cos(r)), distance);
}

#[no_mangle]
pub unsafe extern "C" fn format_bearing(d: V, north: f64, out: *mut i8) {
    let deg: f64 = positive_degrees(
        round(
            positive_degrees((atan2(d.x, -d.y) * 180.0f64) / 3.141592653589793f64 - north)
                * 3600.0f64,
        ) / 3600.0f64,
    );
    let north0: bool = deg <= 90.0f64 || deg >= 270.0f64;
    let east: bool = deg <= 180.0f64;
    let sec: i32 = round(
        (if (north0 as i32) != 0 {
            (if (east as i32) != 0 {
                deg
            } else {
                (360.0f64 - deg)
            })
        } else {
            fabs(180.0f64 - deg)
        }) * 3600.0f64,
    ) as i32;
    snprintf(
        out,
        64usize,
        c"%c %d\xc2\xb0%02d'%02d\" %c".as_ptr().cast_mut(),
        if (north0 as i32) != 0 { 78 } else { 83 },
        sec / 3600,
        (sec / 60) % 60,
        sec % 60,
        if (east as i32) != 0 { 69 } else { 87 },
    );
}

#[no_mangle]
pub unsafe extern "C" fn survey_distance(s: *mut i8, metric: bool, length0: *mut f64) -> bool {
    if s.is_null() {
        return false;
    }
    let mut bare: bool = true;
    {
        let mut p: *mut i8 = s;
        while (*p) != 0 {
            if isdigit((*p as u8) as i32) == 0
                && isspace((*p as u8) as i32) == 0
                && (*p as i32) != 46
                && (*p as i32) != 44
            {
                bare = false;
            }
            p = p.add(1);
        }
    }
    if !read_length(
        s,
        if (metric as i32) != 0 { METERS } else { INCHES },
        length0,
    ) {
        return false;
    }
    if !metric && (bare as i32) != 0 {
        *length0 *= 12.0f64;
    }
    return (*length0) > 0.0f64 && (*length0) < 10000000.0f64;
}

const SURVEY_COLUMNS: i32 = 64;
const SURVEY_SAMPLES: i32 = 20;
const SURVEY_LIMIT: i32 = 50000;
#[repr(C)]
#[derive(Copy, Clone)]
struct SurveyFile {
    pub axis: [i32; 3],
    pub columns: i32,
    pub valid: i32,
    pub skipped: i32,
    pub samples: [[f64; 64]; 20],
    pub delimiter: i8,
    pub header: [[i8; 112]; 64],
    pub first_row: bool,
}
unsafe fn columns(mut s: *mut i8, delim: i8, values: *mut *mut i8) -> i32 {
    let mut n: i32 = 0;
    'cycle1: while n < SURVEY_COLUMNS {
        let mut p: *mut i8 = s;
        let mut quoted: bool = false;
        'cycle2: while (*p) != 0 {
            if (*p as i32) == 34 {
                quoted = !quoted;
            }
            if !quoted
                && (if (delim as i32) == 32 {
                    isspace((*p as u8) as i32)
                } else {
                    (((*p as i32) == (delim as i32)) as i32)
                }) != 0
            {
                break 'cycle2;
            }
            p = p.add(1);
        }
        let last: bool = (*p) == 0;
        if !last {
            (*{
                let place = &raw mut p;
                let old = *place;
                *place = (*place).add(1);
                old
            }) = 0 as i8;
        }
        let mut val: *mut i8 = trimmed(s);
        let len: usize = strlen(val);
        if len >= 2usize
            && (*val as i32) == 34
            && (*val.offset((len - 1usize) as isize) as i32) == 34
        {
            (*val.offset((len - 1usize) as isize)) = 0 as i8;
            val = val.add(1);
        }
        (*values.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = val;
        if last {
            break 'cycle1;
        }
        s = if (delim as i32) == 32 { spaces(p) } else { p };
    }
    return n;
}

unsafe fn header_axis(key: *mut i8) -> i32 {
    let mut name: [i8; 64] = [0; 64];
    let mut n: i32 = 0;
    {
        let mut p: *mut i8 = key;
        while ((*p as i32) != 0 && n < 63) {
            if isalpha((*p as u8) as i32) != 0 {
                (*(&raw mut name as *mut i8).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = tolower((*p as u8) as i32) as i8;
            }
            p = p.add(1);
        }
    }
    (*(&raw mut name as *mut i8).offset(n as isize)) = 0 as i8;
    let mut opts: [[*mut i8; 10]; 3] = [
        {
            let mut values = [null_mut::<i8>(); 10];
            values[0] = c"x".as_ptr().cast_mut();
            values[1] = c"easting".as_ptr().cast_mut();
            values[2] = c"east".as_ptr().cast_mut();
            values[3] = c"e".as_ptr().cast_mut();
            values[4] = c"lon".as_ptr().cast_mut();
            values[5] = c"longitude".as_ptr().cast_mut();
            values[6] = null_mut::<i8>();
            values
        },
        {
            let mut values = [null_mut::<i8>(); 10];
            values[0] = c"y".as_ptr().cast_mut();
            values[1] = c"northing".as_ptr().cast_mut();
            values[2] = c"north".as_ptr().cast_mut();
            values[3] = c"n".as_ptr().cast_mut();
            values[4] = c"lat".as_ptr().cast_mut();
            values[5] = c"latitude".as_ptr().cast_mut();
            values[6] = null_mut::<i8>();
            values
        },
        {
            let mut values = [null_mut::<i8>(); 10];
            values[0] = c"z".as_ptr().cast_mut();
            values[1] = c"elevation".as_ptr().cast_mut();
            values[2] = c"elev".as_ptr().cast_mut();
            values[3] = c"el".as_ptr().cast_mut();
            values[4] = c"height".as_ptr().cast_mut();
            values[5] = c"h".as_ptr().cast_mut();
            values[6] = c"alt".as_ptr().cast_mut();
            values[7] = c"altitude".as_ptr().cast_mut();
            values[8] = null_mut::<i8>();
            values
        },
    ];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let mut j: i32 = 0;
                while !(*((&raw mut opts as *mut [*mut i8; 10]).offset(i as isize) as *mut *mut i8)
                    .offset(j as isize))
                .is_null()
                {
                    if strcmp(
                        &raw mut name as *mut i8,
                        *((&raw mut opts as *mut [*mut i8; 10]).offset(i as isize) as *mut *mut i8)
                            .offset(j as isize),
                    ) == 0
                    {
                        return i;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn survey_delimiter(mut line: *mut i8) -> i8 {
    let mut tabs: i32 = 0;
    let mut commas: i32 = 0;
    let mut semicolons: i32 = 0;
    let mut quoted: bool = false;
    while (*line) != 0 {
        {
            if (*line as i32) == 34 {
                quoted = !quoted;
            }
            if !quoted {
                tabs += ((*line as i32) == 9) as i32;
                commas += ((*line as i32) == 44) as i32;
                semicolons += ((*line as i32) == 59) as i32;
            }
        }
        line = line.add(1);
    }
    if tabs != 0 && tabs >= commas && tabs >= semicolons {
        return 9 as i8;
    }
    if commas != 0 && commas >= semicolons {
        return 44 as i8;
    }
    return (if semicolons != 0 { 59 } else { 32 }) as i8;
}

unsafe fn survey_row(
    file: *mut c_void,
    state: *mut SurveyFile,
    values: *mut f64,
    detect: bool,
) -> i32 {
    let mut line: [i8; 8192] = [0; 8192];
    'cycle1: while !fgets(
        &raw mut line as *mut i8,
        (size_of::<[i8; 8192]>() as i32),
        file,
    )
    .is_null()
    {
        if strchr(&raw mut line as *mut i8, 10).is_null() && feof(file) == 0 {
            let mut ch: i32 = 0;
            loop {
                {
                    ch = fgetc(file);
                }
                if !(ch != (-1i32) && ch != 10) {
                    break;
                }
            }
            (*state).skipped += 1;
            {
                continue 'cycle1;
            }
        }
        let mut p: *mut i8 = trimmed(&raw mut line as *mut i8);
        if strncmp(p, c"\xef\xbb\xbf".as_ptr().cast_mut(), 3usize) == 0 {
            p = spaces(p.offset(3isize));
        }
        if (*p) == 0 || (*p as i32) == 35 || strncmp(p, c"//".as_ptr().cast_mut(), 2usize) == 0 {
            {
                continue 'cycle1;
            }
        }
        if (*state).delimiter == 0 {
            (*state).delimiter = survey_delimiter(p);
        }
        let mut cells: [*mut i8; 64] = [null_mut::<i8>(); 64];
        let n: i32 = columns(p, (*state).delimiter, &raw mut cells as *mut *mut i8);
        let mut valid: i32 = 0;
        if n > (*state).columns {
            (*state).columns = n;
        }
        {
            let mut k: i32 = 0;
            'cycle3: while k < SURVEY_COLUMNS {
                {
                    (*values.offset(k as isize)) = f32::NAN as f64;
                    if k >= n || (*(*(&raw mut cells as *mut *mut i8).offset(k as isize))) == 0 {
                        {
                            k += 1;
                            continue 'cycle3;
                        }
                    }
                    let mut end: *mut i8 = null_mut::<i8>();
                    let start: *mut i8 =
                        spaces(*(&raw mut cells as *mut *mut i8).offset(k as isize));
                    let x: f64 = strtod(start, &raw mut end);
                    if (end > start
                        && (*spaces(end)) == 0
                        && fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0
                        && (end.offset_from(start) as usize)
                            == strspn(start, c"0123456789.+-eE".as_ptr().cast_mut()))
                    {
                        (*values.offset(k as isize)) = x;
                        valid += 1;
                    }
                }
                k += 1;
            }
        }
        let first: bool = !(*state).first_row;
        (*state).first_row = true;
        if valid < 3 {
            if ((first as i32) != 0 && valid < (if 3 < n { 3 } else { n })) {
                if detect {
                    {
                        let mut k: i32 = 0;
                        while k < n {
                            {
                                snprintf(
                                    (&raw mut (*state).header as *mut [i8; 112]).offset(k as isize)
                                        as *mut i8,
                                    size_of::<[i8; 112]>(),
                                    c"%s".as_ptr().cast_mut(),
                                    *(&raw mut cells as *mut *mut i8).offset(k as isize),
                                );
                                let axis: i32 = header_axis(
                                    *(&raw mut cells as *mut *mut i8).offset(k as isize),
                                );
                                if (axis >= 0
                                    && (*(&raw mut (*state).axis as *mut i32)
                                        .offset(axis as isize))
                                        < 0)
                                {
                                    (*(&raw mut (*state).axis as *mut i32).offset(axis as isize)) =
                                        k;
                                }
                            }
                            k += 1;
                        }
                    }
                }
            } else {
                (*state).skipped += 1;
            }
            {
                continue 'cycle1;
            }
        }
        (*state).valid += 1;
        return n;
    }
    return 0;
}

unsafe fn survey_guess(file: *mut c_void, info: *mut SurveyFile) -> bool {
    {
        let mut j: i32 = 0;
        while j < 3 {
            (*(&raw mut (*info).axis as *mut i32).offset(j as isize)) = -1i32;
            j += 1;
        }
    }
    while ((*info).valid < SURVEY_SAMPLES
        && survey_row(
            file,
            info,
            (&raw mut (*info).samples as *mut [f64; 64]).offset((*info).valid as isize) as *mut f64,
            true,
        ) != 0)
    {}
    if (*info).valid == 0 || fseek(file, 0, 0) != 0 {
        return false;
    }
    if ((*(&raw mut (*info).axis as *mut i32).offset(0isize)) < 0
        || (*(&raw mut (*info).axis as *mut i32).offset(1isize)) < 0
        || (*(&raw mut (*info).axis as *mut i32).offset(2isize)) < 0)
    {
        let mut indexes: [i32; 64] = {
            let mut values = [0; 64];
            values[0] = 0;
            values[1] = 1;
            values[2] = 2;
            values
        };
        let mut n: i32 = 0;
        let mut ids: bool = true;
        {
            let mut k: i32 = 0;
            while k < (*info).columns {
                {
                    let mut good: bool = true;
                    {
                        let mut j: i32 = 0;
                        while j < (*info).valid {
                            {
                                let value: f64 = *((&raw mut (*info).samples as *mut [f64; 64])
                                    .offset(j as isize)
                                    as *mut f64)
                                    .offset(k as isize);
                                if !(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0) {
                                    good = false;
                                }
                                if k == 0 && value != floor(value) {
                                    ids = false;
                                }
                            }
                            j += 1;
                        }
                    }
                    if good {
                        (*(&raw mut indexes as *mut i32).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = k;
                    }
                }
                k += 1;
            }
        }
        let pnez: bool =
            n >= 4 && (ids as i32) != 0 && (*(&raw mut indexes as *mut i32).offset(0isize)) == 0;
        (*(&raw mut (*info).axis as *mut i32).offset(0isize)) = *(&raw mut indexes as *mut i32)
            .offset((if (pnez as i32) != 0 { 2 } else { 0 }) as isize);
        (*(&raw mut (*info).axis as *mut i32).offset(1isize)) =
            *(&raw mut indexes as *mut i32).offset(1isize);
        (*(&raw mut (*info).axis as *mut i32).offset(2isize)) = *(&raw mut indexes as *mut i32)
            .offset((if (pnez as i32) != 0 { 3 } else { 2 }) as isize);
    }
    (*info).first_row = false;
    (*info).valid = {
        let value = 0;
        (*info).skipped = value;
        value
    };
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SurveyPoint {
    pub p: V,
    pub z: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SurveyCloud {
    pub data: *mut SurveyPoint,
    pub bounds: Bounds,
    pub low: f64,
    pub high: f64,
    pub n: i32,
    pub capacity: i32,
    pub skipped: i32,
    pub limited: bool,
    pub outside: bool,
    pub distant: bool,
    pub error: *mut u16,
}
unsafe fn survey_scale(options: *mut Json) -> f64 {
    return if (is(
        options,
        c"unit".as_ptr().cast_mut(),
        c"usft".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        12.000024000048f64
    } else {
        (if (is(
            options,
            c"unit".as_ptr().cast_mut(),
            c"m".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (1.0f64 / 0.0254f64)
        } else {
            (if (is(
                options,
                c"unit".as_ptr().cast_mut(),
                c"mm".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                (1.0f64 / 25.4f64)
            } else {
                ((if (is(
                    options,
                    c"unit".as_ptr().cast_mut(),
                    c"in".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    1
                } else {
                    12
                }) as f64)
            })
        })
    };
}

unsafe fn survey_axis(opts: *mut Json, axis: *mut i8, fallback: i32) -> i32 {
    let value: *mut Json = get(opts, axis);
    let mut x: f64 = number(opts, axis, (fallback + 1) as f64);
    if !value.is_null() && (*value).kind == STRING {
        let s: *mut i8 = str(value);
        if (*s) == 0
            || (*s.offset(strspn(s, c"0123456789".as_ptr().cast_mut()) as isize) as i32) != 0
        {
            return -1i32;
        }
        x = strtod(s, null_mut::<*mut i8>());
    }
    return (if (x >= 1.0f64 && x <= (SURVEY_COLUMNS as f64) && floor(x) == x) {
        ((x as i32) - 1)
    } else {
        (-1i32)
    });
}

unsafe fn scan_cloud(
    file: *mut c_void,
    source: *mut SurveyFile,
    options: *mut Json,
    out: *mut SurveyCloud,
    summary: *mut Json,
) -> *mut u16 {
    let mut info: SurveyFile = *source;
    if fseek(file, 0, 0) != 0 {
        return wide_ptr!("Cannot reread this survey file.");
    }
    let mut axes: [*mut i8; 3] = [
        c"x".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
        c"z".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                (*(&raw mut info.axis as *mut i32).offset(i as isize)) = survey_axis(
                    options,
                    *(&raw mut axes as *mut *mut i8).offset(i as isize),
                    *(&raw mut (*source).axis as *mut i32).offset(i as isize),
                );
                if ((*(&raw mut info.axis as *mut i32).offset(i as isize)) < 0
                    || (*(&raw mut info.axis as *mut i32).offset(i as isize)) >= info.columns)
                {
                    return wide_ptr!("Choose a valid column for each coordinate.");
                }
                if !summary.is_null() {
                    setnum(
                        summary,
                        *(&raw mut axes as *mut *mut i8).offset(i as isize),
                        ((*(&raw mut info.axis as *mut i32).offset(i as isize)) + 1) as f64,
                    );
                }
            }
            i += 1;
        }
    }
    if (*(&raw mut info.axis as *mut i32).offset(0isize))
        == (*(&raw mut info.axis as *mut i32).offset(1isize))
        || (*(&raw mut info.axis as *mut i32).offset(1isize))
            == (*(&raw mut info.axis as *mut i32).offset(2isize))
        || (*(&raw mut info.axis as *mut i32).offset(2isize))
            == (*(&raw mut info.axis as *mut i32).offset(0isize))
    {
        return wide_ptr!("Choose separate columns for easting, northing and elevation.");
    }
    let scale: f64 = survey_scale(options);
    let north: bool = option(options, c"northUp".as_ptr().cast_mut(), true);
    let center: bool = (if !get(options, c"place".as_ptr().cast_mut()).is_null() {
        (!is(
            options,
            c"place".as_ptr().cast_mut(),
            c"keep".as_ptr().cast_mut(),
        ) as i32)
    } else {
        (flag(options, c"center".as_ptr().cast_mut()) as i32)
    }) != 0;
    let mut row: [f64; 64] = [0.0; 64];
    let mut raw: Bounds = zeroed::<Bounds>();
    'cycle2: while survey_row(file, &raw mut info, &raw mut row as *mut f64, false) != 0 {
        let x: f64 = *(&raw mut row as *mut f64)
            .offset(*(&raw mut info.axis as *mut i32).offset(0isize) as isize);
        let y: f64 = *(&raw mut row as *mut f64)
            .offset(*(&raw mut info.axis as *mut i32).offset(1isize) as isize);
        let z: f64 = (*(&raw mut row as *mut f64)
            .offset(*(&raw mut info.axis as *mut i32).offset(2isize) as isize))
            * scale;
        let q: V = v(
            x * scale,
            y * (if (north as i32) != 0 { (-scale) } else { scale }),
        );
        if (!(fpclassify(2, 1, -1i32, -2i32, 0, (q.x + q.y + z) as f64) <= 0)
            || fabs(z) > 10000000.0f64
            || fabs(q.x) > 1000000000000.0f64
            || fabs(q.y) > 1000000000000.0f64)
        {
            info.skipped += 1;
            {
                continue 'cycle2;
            }
        }
        if (*out).n < 50 && (fabs(x) > 20000.0f64 || fabs(y) > 20000.0f64) {
            (*out).distant = true;
        }
        if (*out).n >= SURVEY_LIMIT {
            (*out).limited = true;
            if !summary.is_null() {
                setbool(summary, c"limited".as_ptr().cast_mut(), true);
            }
            return wide_ptr!("More than 50,000 elevation points. Choose a smaller survey.");
        }
        if (*out).n == (*out).capacity {
            (*out).capacity = if SURVEY_LIMIT
                < (if (*out).capacity != 0 {
                    ((*out).capacity * 2)
                } else {
                    256
                }) {
                SURVEY_LIMIT
            } else {
                (if (*out).capacity != 0 {
                    ((*out).capacity * 2)
                } else {
                    256
                })
            };
            (*out).data = (resize(
                (*out).data as *mut c_void,
                (((*out).capacity as usize) * size_of::<SurveyPoint>()),
            ) as *mut SurveyPoint);
        }
        if (*out).n == 0 {
            raw.lo = {
                let value = q;
                raw.hi = value;
                value
            };
        } else {
            raw.lo = v(fmin(raw.lo.x, q.x), fmin(raw.lo.y, q.y));
            raw.hi = v(fmax(raw.hi.x, q.x), fmax(raw.hi.y, q.y));
        }
        (*(*out).data.offset({
            let place = &raw mut (*out).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = SurveyPoint { p: q, z: z };
    }
    (*out).skipped = info.skipped;
    if !summary.is_null() {
        setnum(summary, c"skipped".as_ptr().cast_mut(), info.skipped as f64);
        setnum(summary, c"columns".as_ptr().cast_mut(), info.columns as f64);
    }
    if ferror(file) != 0 {
        return wide_ptr!("Unable to read the survey file.");
    }
    if (*out).n == 0 {
        return wide_ptr!("No complete rows with these columns.");
    }
    let origin: V = pt(
        options,
        if (is(
            options,
            c"place".as_ptr().cast_mut(),
            c"view".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"view".as_ptr().cast_mut()
        } else {
            c"origin".as_ptr().cast_mut()
        },
    );
    let shift: V = if (center as i32) != 0 {
        sub(origin, mul(add(raw.lo, raw.hi), 0.5f64))
    } else {
        v(0.0f64, 0.0f64)
    };
    {
        let mut i: i32 = 0;
        while i < (*out).n {
            {
                let point0: *mut SurveyPoint = (*out).data.offset(i as isize);
                let q: V = add((*point0).p, shift);
                if fabs(q.x) > 10000000.0f64 || fabs(q.y) > 10000000.0f64 {
                    (*out).outside = true;
                }
                if center {
                    (*point0).p = v(
                        floor(q.x * 100.0f64 + 0.5f64) / 100.0f64,
                        floor(q.y * 100.0f64 + 0.5f64) / 100.0f64,
                    );
                    (*point0).z = floor((*point0).z * 100.0f64 + 0.5f64) / 100.0f64;
                }
                include(&raw mut (*out).bounds, (*point0).p);
                if i == 0 || (*point0).z < (*out).low {
                    (*out).low = (*point0).z;
                }
                if i == 0 || (*point0).z > (*out).high {
                    (*out).high = (*point0).z;
                }
            }
            i += 1;
        }
    }
    return (if ((*out).outside as i32) != 0 {
        wide_ptr!("Survey coordinates are outside the plan. Choose a centered placement.")
    } else {
        null_mut::<u16>()
    });
}

unsafe fn append_survey(terrain: *mut Json, cloud: *mut SurveyCloud) {
    {
        let mut i: i32 = 0;
        while i < (*cloud).n {
            {
                let o: *mut Json = create(terrain, c"points".as_ptr().cast_mut(), null_mut::<i8>());
                setpt(
                    o,
                    c"p".as_ptr().cast_mut(),
                    (*(*cloud).data.offset(i as isize)).p,
                );
                setnum(
                    o,
                    c"z".as_ptr().cast_mut(),
                    (*(*cloud).data.offset(i as isize)).z,
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn survey_points(
    file: *mut c_void,
    options: *mut Json,
    summary: *mut Json,
) -> *mut Json {
    let mut info: SurveyFile = zeroed::<SurveyFile>();
    if !summary.is_null() {
        let mut keys: [*mut i8; 6] = [
            c"x".as_ptr().cast_mut(),
            c"y".as_ptr().cast_mut(),
            c"z".as_ptr().cast_mut(),
            c"skipped".as_ptr().cast_mut(),
            c"columns".as_ptr().cast_mut(),
            c"limited".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                unset(summary, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                i += 1;
            }
        }
    }
    if file.is_null() || !survey_guess(file, &raw mut info) {
        return null_mut::<Json>();
    }
    let mut cloud: SurveyCloud = zeroed::<SurveyCloud>();
    let error: *mut u16 = scan_cloud(file, &raw mut info, options, &raw mut cloud, summary);
    let mut points: *mut Json = null_mut::<Json>();
    if error.is_null() {
        let owner: *mut Json = node(OBJECT);
        append_survey(owner, &raw mut cloud);
        points = get(owner, c"points".as_ptr().cast_mut());
        (*owner).n = 0;
        drop(owner);
    }
    free(cloud.data as *mut c_void);
    return points;
}

#[no_mangle]
pub unsafe extern "C" fn show_site() {
    if app.view != PLAN_VIEW {
        show_view(PLAN_VIEW);
    }
    let l: *mut Json = site_floor(plan());
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    if l != floor_data() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                if at(levels, i) == l {
                    change_floor(i);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SurveyImport {
    pub file: *mut c_void,
    pub info: SurveyFile,
    pub cloud: SurveyCloud,
    pub stamp: u64,
    pub existing: i32,
}
unsafe fn survey_update(d: *mut SurveyImport, options: *mut Json) -> *mut u16 {
    static mut keys: [*mut i8; 8] = unsafe {
        [
            c"x".as_ptr().cast_mut(),
            c"y".as_ptr().cast_mut(),
            c"z".as_ptr().cast_mut(),
            c"unit".as_ptr().cast_mut(),
            c"place".as_ptr().cast_mut(),
            c"northUp".as_ptr().cast_mut(),
            c"origin".as_ptr().cast_mut(),
            c"view".as_ptr().cast_mut(),
        ]
    };
    let mut stamp: u64 = 0u64;
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            stamp = json_stamp(
                stamp,
                get(options, *(&raw mut keys as *mut *mut i8).offset(k as isize)),
            );
            k += 1;
        }
    }
    if stamp != (*d).stamp || ((*d).cloud.n == 0 && (*d).cloud.error.is_null()) {
        (*d).stamp = stamp;
        free((*d).cloud.data as *mut c_void);
        (*d).cloud = zeroed::<SurveyCloud>();
        (*d).cloud.error = scan_cloud(
            (*d).file,
            &raw mut (*d).info,
            options,
            &raw mut (*d).cloud,
            null_mut::<Json>(),
        );
    }
    if !(*d).cloud.error.is_null() {
        return (*d).cloud.error;
    }
    if !flag(options, c"replace".as_ptr().cast_mut()) && (*d).existing + (*d).cloud.n > SURVEY_LIMIT
    {
        return wide_ptr!("More than 50,000 points in total. Choose Replace elevation points or use a smaller survey.");
    }
    return null_mut::<u16>();
}

unsafe extern "C" fn survey_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let d: *mut SurveyImport = context as *mut SurveyImport;
    let error: *mut u16 = survey_update(d, draft);
    let cloud: *mut SurveyCloud = &raw mut (*d).cloud;
    theme_fill(dc, &raw mut r, ui_palette.field);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_palette.text);
    InflateRect(&raw mut r, -8i32, -8i32);
    if !error.is_null() {
        DrawTextW(dc, error, -1i32, &raw mut r, ((1 | 16) | 2048) as u32);
        return;
    }
    let box_: Bounds = (*cloud).bounds;
    let size: V = sub(box_.hi, box_.lo);
    let center: V = mul(add(box_.hi, box_.lo), 0.5f64);
    let mut values: [[i8; 64]; 5] = [[0; 64]; 5];
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(0isize) as *mut i8,
        size.x,
        plan(),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(1isize) as *mut i8,
        size.y,
        plan(),
    );
    format_area(
        (&raw mut values as *mut [i8; 64]).offset(2isize) as *mut i8,
        size.x * size.y,
        units(plan()),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(3isize) as *mut i8,
        (*cloud).low,
        plan(),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(4isize) as *mut i8,
        (*cloud).high,
        plan(),
    );
    let mut parts: [[u16; 96]; 5] = [[0; 96]; 5];
    let mut label: [u16; 720] = [0; 720];
    {
        let mut i: i32 = 0;
        while i < 5 {
            wide(
                (&raw mut parts as *mut [u16; 96]).offset(i as isize) as *mut u16,
                ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
                (&raw mut values as *mut [i8; 64]).offset(i as isize) as *mut i8,
            );
            i += 1;
        }
    }
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 720]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d elevation points, %d skipped\r\n%ls x %ls (%ls)\r\nElevation %ls to %ls"),
        (*cloud).n,
        (*cloud).skipped,
        (&raw mut parts as *mut [u16; 96]).offset(0isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(1isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(2isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(3isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(4isize) as *mut u16,
    );
    let mut body: tagRECT = r;
    let mut info: tagRECT = r;
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut info,
        (((1 | 16) | 2048) | 1024) as u32,
    );
    info.top = r.bottom
        - (if r.bottom - r.top < info.bottom - info.top {
            (r.bottom - r.top)
        } else {
            (info.bottom - info.top)
        });
    info.right = r.right;
    info.bottom = r.bottom;
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut info,
        ((1 | 16) | 2048) as u32,
    );
    body.bottom = info.top - 12;
    if body.bottom < body.top + 20 || r.right <= r.left + 20 {
        return;
    }
    let at0: V = v(
        ((body.left + body.right) as f64) * 0.5f64,
        ((body.top + body.bottom) as f64) * 0.5f64,
    );
    let zoom: f64 = fmin(
        ((body.right - body.left - 14) as f64) / fmax(1.0f64, size.x),
        ((body.bottom - body.top - 14) as f64) / fmax(1.0f64, size.y),
    );
    let state: i32 = SaveDC(dc);
    SelectObject(dc, GetStockObject(19));
    SelectObject(dc, GetStockObject(5));
    SetDCPenColor(dc, ui_palette.border);
    let half: V = mul(size, zoom * 0.5f64);
    if flag(draft, c"fit".as_ptr().cast_mut()) {
        Rectangle(
            dc,
            round(at0.x - half.x) as i32,
            round(at0.y - half.y) as i32,
            (round(at0.x + half.x) as i32) + 1,
            (round(at0.y + half.y) as i32) + 1,
        );
    }
    SelectObject(dc, GetStockObject(18));
    SelectObject(dc, GetStockObject(8));
    let step: i32 = ((*cloud).n + 4095) / 4096;
    {
        let mut k: i32 = 0;
        while k < (*cloud).n {
            {
                let sample: SurveyPoint = *(*cloud).data.offset(k as isize);
                let q: V = add(at0, mul(sub(sample.p, center), zoom));
                let x: i32 = round(q.x) as i32;
                let y: i32 = round(q.y) as i32;
                let radius: i32 = if (*cloud).n > 1000 {
                    1
                } else {
                    (if (*cloud).n > 100 { 2 } else { 3 })
                };
                SetDCBrushColor(
                    dc,
                    if sample.z >= ((*cloud).low + (*cloud).high) * 0.5f64 {
                        ui_palette.accent
                    } else {
                        ui_palette.text
                    },
                );
                Ellipse(dc, x - radius, y - radius, x + radius + 1, y + radius + 1);
            }
            k += step;
        }
    }
    RestoreDC(dc, state);
}

unsafe fn set_survey_extent(terrain: *mut Json, mut box_: Bounds) {
    if box_.hi.x - box_.lo.x <= 0.5f64 {
        box_.lo.x -= 60.0f64;
        box_.hi.x += 60.0f64;
    }
    if box_.hi.y - box_.lo.y <= 0.5f64 {
        box_.lo.y -= 60.0f64;
        box_.hi.y += 60.0f64;
    }
    let per: *mut Json = put(terrain, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
    push(per, point(box_.lo));
    push(per, point(v(box_.hi.x, box_.lo.y)));
    push(per, point(box_.hi));
    push(per, point(v(box_.lo.x, box_.hi.y)));
}

unsafe fn import_data() {
    let path: *mut u16 = select_path(false, wide_ptr!("csv"), wide_ptr!("Elevation data (*.csv, *.txt, *.xyz, *.tsv)\0*.csv;*.txt;*.xyz;*.tsv\0All files\0*.*\0\0"));
    if path.is_null() {
        return;
    }
    let mut d: SurveyImport = SurveyImport {
        file: _wfopen(path, wide_ptr!("rb")),
        ..zeroed()
    };
    if d.file.is_null() || !survey_guess(d.file, &raw mut d.info) {
        free(path as *mut c_void);
        if !d.file.is_null() {
            fclose(d.file);
        }
        notice(wide_ptr!(
            "Select a text file with at least three numeric columns for east, north and elevation."
        ));
        return;
    }
    let opts: *mut Json = node(OBJECT);
    let names: *mut Json = node(ARRAY);
    let terrain: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
    d.existing = count(get(terrain, c"points".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while i < d.info.columns {
            {
                let mut index: [i8; 12] = [0; 12];
                let mut label: [i8; 192] = [0; 192];
                snprintf(
                    &raw mut index as *mut i8,
                    size_of::<[i8; 12]>(),
                    c"%d".as_ptr().cast_mut(),
                    i + 1,
                );
                if (*((&raw mut d.info.header as *mut [i8; 112]).offset(i as isize) as *mut i8))
                    != 0
                {
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 192]>(),
                        c"%d. %s".as_ptr().cast_mut(),
                        i + 1,
                        (&raw mut d.info.header as *mut [i8; 112]).offset(i as isize) as *mut i8,
                    );
                } else {
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 192]>(),
                        c"Column %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                }
                setstr(
                    list_row(names, &raw mut label as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    &raw mut index as *mut i8,
                );
            }
            i += 1;
        }
    }
    let mut axes: [*mut i8; 3] = [
        c"x".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
        c"z".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < 3 {
            setstr(
                opts,
                *(&raw mut axes as *mut *mut i8).offset(i as isize),
                id(at(
                    names,
                    *(&raw mut d.info.axis as *mut i32).offset(i as isize),
                )),
            );
            i += 1;
        }
    }
    setstr(
        opts,
        c"unit".as_ptr().cast_mut(),
        if units(plan()) >= MM {
            c"m".as_ptr().cast_mut()
        } else {
            c"ft".as_ptr().cast_mut()
        },
    );
    setbool(opts, c"northUp".as_ptr().cast_mut(), true);
    setbool(
        opts,
        c"fit".as_ptr().cast_mut(),
        count(get(terrain, c"perimeter".as_ptr().cast_mut())) < 3,
    );
    setbool(opts, c"replace".as_ptr().cast_mut(), false);
    let home: Bounds = site_building_bounds(plan());
    setpt(
        opts,
        c"origin".as_ptr().cast_mut(),
        if (home.valid as i32) != 0 {
            mul(add(home.lo, home.hi), 0.5f64)
        } else {
            v(0.0f64, 0.0f64)
        },
    );
    setpt(opts, c"view".as_ptr().cast_mut(), app.center);
    setstr(
        opts,
        c"place".as_ptr().cast_mut(),
        if (home.valid as i32) != 0 {
            c"house".as_ptr().cast_mut()
        } else {
            c"keep".as_ptr().cast_mut()
        },
    );
    survey_update(&raw mut d, opts);
    if (d.cloud.distant as i32) != 0 || (d.cloud.outside as i32) != 0 {
        setstr(
            opts,
            c"place".as_ptr().cast_mut(),
            c"house".as_ptr().cast_mut(),
        );
    }
    setbool(opts, c"linear".as_ptr().cast_mut(), d.cloud.n > 300);
    let mut fields: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Easting column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Northing column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"z".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"unit".as_ptr().cast_mut(),
            label: wide_ptr!("File units"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"ft=Feet|usft=US survey feet|in=Inches|m=Meters|mm=Millimeters"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"place".as_ptr().cast_mut(),
            label: wide_ptr!("Place points"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (home.valid as i32) != 0 {
                c"house=Center on house|keep=Keep coordinates|view=Center on current view"
                    .as_ptr()
                    .cast_mut()
            } else {
                c"house=Center on plan origin|keep=Keep coordinates|view=Center on current view"
                    .as_ptr()
                    .cast_mut()
            },
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"northUp".as_ptr().cast_mut(),
            label: wide_ptr!("North is up"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"fit".as_ptr().cast_mut(),
            label: wide_ptr!("Fit perimeter to imported points"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"replace".as_ptr().cast_mut(),
            label: wide_ptr!("Replace elevation points"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"linear".as_ptr().cast_mut(),
            label: wide_ptr!("Use linear smoothing"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut caption: [u16; 512] = [0; 512];
    let base: *mut u16 = wcsrchr(path, 92u16);
    swprintf(
        &raw mut caption as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Import Terrain Data (%d columns)   %.460ls"),
        d.info.columns,
        if !base.is_null() {
            base.offset(1isize)
        } else {
            path
        },
    );
    free(path as *mut c_void);
    let mut ui: Inspector = Inspector {
        title: &raw mut caption as *mut u16,
        target: opts,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        diagram: survey_diagram as *mut c_void,
        context: &raw mut d as *mut c_void,
        ..zeroed()
    };
    'cycle3: while inspect_settings(&raw mut ui) {
        let error: *mut u16 = survey_update(&raw mut d, opts);
        if !error.is_null() {
            notice(error);
            {
                continue 'cycle3;
            }
        }
        let t: *mut Json = terrain_edit();
        if flag(opts, c"replace".as_ptr().cast_mut()) {
            put(t, c"points".as_ptr().cast_mut(), node(ARRAY));
        }
        append_survey(t, &raw mut d.cloud);
        if flag(opts, c"linear".as_ptr().cast_mut()) {
            setstr(
                t,
                c"smoothing".as_ptr().cast_mut(),
                c"linear".as_ptr().cast_mut(),
            );
        }
        if flag(opts, c"fit".as_ptr().cast_mut()) {
            set_survey_extent(t, d.cloud.bounds);
        }
        select_one(t);
        changed(true);
        if get(plan(), c"terrain".as_ptr().cast_mut()) == t {
            fit_plan();
            swprintf(
                &raw mut caption as *mut u16,
                (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Imported %d elevation point%ls. Skipped %d row%ls."),
                d.cloud.n,
                if d.cloud.n == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
                d.cloud.skipped,
                if d.cloud.skipped == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
            );
            notice(&raw mut caption as *mut u16);
        }
        break 'cycle3;
    }
    drop(names);
    drop(opts);
    free(d.cloud.data as *mut c_void);
    fclose(d.file);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ParcelLeg {
    pub labels: [[u16; 56]; 2],
    pub page: [u16; 48],
    pub keys: [[i8; 28]; 2],
    pub bearing: [i8; 64],
    pub length: [i8; 64],
    pub delta: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Traverse {
    pub legs: *mut ParcelLeg,
    pub slots: i32,
    pub metric: bool,
    pub north: f64,
}
#[no_mangle]
pub unsafe extern "C" fn parcel_area(out: *mut i8, area: f64, u: i32) {
    if u >= MM {
        snprintf(
            out,
            64usize,
            c"%.3f ha".as_ptr().cast_mut(),
            (fabs(area) * 0.0254f64 * 0.0254f64) / 10000.0f64,
        );
    } else {
        snprintf(
            out,
            64usize,
            c"%.3f ac".as_ptr().cast_mut(),
            fabs(area) / 144.0f64 / 43560.0f64,
        );
    }
}

unsafe fn traverse_points(
    tr: *mut Traverse,
    draft: *mut Json,
    closure: *mut f64,
    error: *mut i32,
) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let mut q: V = xy(draft);
    push(out, point(q));
    (*error) = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*tr).slots {
            {
                let leg: *mut ParcelLeg = (*tr).legs.offset(i as isize);
                let az: *mut i8 = text(
                    draft,
                    (&raw mut (*leg).keys as *mut [i8; 28]).offset(0isize) as *mut i8,
                );
                let len: *mut i8 = text(
                    draft,
                    (&raw mut (*leg).keys as *mut [i8; 28]).offset(1isize) as *mut i8,
                );
                if (*az) == 0 && (*len) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut delta: V = zeroed::<V>();
                if strcmp(az, &raw mut (*leg).bearing as *mut i8) == 0
                    && strcmp(len, &raw mut (*leg).length as *mut i8) == 0
                {
                    delta = (*leg).delta;
                } else {
                    let mut angle: f64 = 0.0;
                    let mut d: f64 = 0.0;
                    if !read_bearing(az, &raw mut angle)
                        || !survey_distance(len, (*tr).metric, &raw mut d)
                    {
                        (*error) = i;
                        break 'cycle1;
                    }
                    if (*(&raw mut (*leg).length as *mut i8) as i32) != 0
                        && strcmp(len, &raw mut (*leg).length as *mut i8) == 0
                    {
                        d = length((*leg).delta);
                    }
                    delta = if (*(&raw mut (*leg).bearing as *mut i8) as i32) != 0
                        && strcmp(az, &raw mut (*leg).bearing as *mut i8) == 0
                    {
                        mul(unit((*leg).delta), d)
                    } else {
                        survey_leg(angle, d, (*tr).north)
                    };
                }
                q = add(q, delta);
                if (!(fpclassify(2, 1, -1i32, -2i32, 0, (q.x + q.y) as f64) <= 0)
                    || fabs(q.x) > 10000000.0f64
                    || fabs(q.y) > 10000000.0f64
                    || length(delta) < 0.5f64)
                {
                    (*error) = i;
                    break 'cycle1;
                }
                push(out, point(q));
            }
            i += 1;
        }
    }
    (*closure) = dist(q, xy(draft));
    if ((flag(draft, c"closed".as_ptr().cast_mut()) as i32) != 0
        && count(out) > 1
        && (*closure) < 0.5f64)
    {
        remove_at(out, count(out) - 1);
    }
    return out;
}

unsafe extern "C" fn parcel_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let tr: *mut Traverse = context as *mut Traverse;
    let mut closure: f64 = 0.0;
    let mut error: i32 = 0;
    let pts: *mut Json = traverse_points(tr, draft, &raw mut closure, &raw mut error);
    let n: i32 = count(pts);
    let closed: bool = (flag(draft, c"closed".as_ptr().cast_mut()) as i32) != 0 && n >= 3;
    FillRect(dc, &raw mut r, GetSysColorBrush(5));
    SetBkMode(dc, 1);
    SetTextColor(dc, GetSysColor(8));
    let mut metrics: tagTEXTMETRICW = zeroed::<tagTEXTMETRICW>();
    GetTextMetricsW(dc, &raw mut metrics);
    let line: i32 = metrics.tmHeight + 3;
    let mut summary: tagRECT = tagRECT {
        left: 4,
        top: r.bottom - 3 * line - 5,
        right: r.right - 4,
        bottom: r.bottom - 2,
    };
    let mut label: [u16; 256] = [0; 256];
    let length0: f64 = site_path_length(pts, closed);
    let scale: f64 = if ((*tr).metric as i32) != 0 {
        0.0254f64
    } else {
        (1.0f64 / 12.0f64)
    };
    let unit0: *mut u16 = if ((*tr).metric as i32) != 0 {
        wide_ptr!("m")
    } else {
        wide_ptr!("ft")
    };
    if error >= 0 {
        SetTextColor(
            dc,
            ((((167u8 as i32) | (((51u8 as u16) as i32) << 8)) as u32) | ((40u8 as u32) << 16)),
        );
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Check the bearing and distance for leg %d."),
            error + 1,
        );
    } else if n < 2 {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("Enter a bearing and distance."),
        );
    } else if closed {
        let mut area: [i8; 64] = [0; 64];
        let mut land: [i8; 64] = [0; 64];
        let mut buf: [i8; 256] = [0; 256];
        let total: f64 = fabs(polygon_signed_area(pts));
        format_area(&raw mut area as *mut i8, total, units(plan()));
        parcel_area(&raw mut land as *mut i8, total, units(plan()));
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 256]>(),
            c"Perimeter %.2f %s\n%s (%s)\n".as_ptr().cast_mut(),
            length0 * scale,
            if ((*tr).metric as i32) != 0 {
                c"m".as_ptr().cast_mut()
            } else {
                c"ft".as_ptr().cast_mut()
            },
            &raw mut area as *mut i8,
            &raw mut land as *mut i8,
        );
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            &raw mut buf as *mut i8,
        );
        let l: usize = wcslen(&raw mut label as *mut u16);
        if closure < 0.5f64 {
            wcscat(
                &raw mut label as *mut u16,
                wide_ptr!("Closes at the starting point."),
            );
        } else {
            swprintf(
                (&raw mut label as *mut u16).offset(l as isize),
                ((((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize) - l),
                wide_ptr!("Closing segment %.3f %ls"),
                closure * scale,
                unit0,
            );
        }
    } else {
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Length %.2f %ls"),
            length0 * scale,
            unit0,
        );
    }
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut summary,
        (((1 | 0) | 2048) | 16) as u32,
    );
    if n >= 2 && summary.top > 36 && r.right >= 50 {
        let mut box_: Bounds = zeroed::<Bounds>();
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                include(&raw mut box_, xy(at(pts, i)));
                i += 1;
            }
        }
        let center: V = mul(add(box_.lo, box_.hi), 0.5f64);
        let span: V = sub(box_.hi, box_.lo);
        let zoom: f64 = fmin(
            ((r.right - 42) as f64) / fmax(1.0f64, span.x),
            ((summary.top - 34) as f64) / fmax(1.0f64, span.y),
        );
        let q: *mut tagPOINT = (resize(
            null_mut::<c_void>(),
            (((n as usize) + 1usize) * size_of::<tagPOINT>()),
        ) as *mut tagPOINT);
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                {
                    let at0: V = add(
                        v((r.right as f64) * 0.5f64, (summary.top as f64) * 0.5f64),
                        mul(sub(xy(at(pts, i)), center), zoom),
                    );
                    (*q.offset(i as isize)) = tagPOINT {
                        x: round(at0.x) as i32,
                        y: round(at0.y) as i32,
                    };
                }
                i += 1;
            }
        }
        (*q.offset(n as isize)) = *q.offset(0isize);
        let ink: u32 =
            ((((140u8 as i32) | (((59u8 as u16) as i32) << 8)) as u32) | ((42u8 as u32) << 16));
        let pen: *mut c_void = CreatePen(0, 2, ink);
        let dash: *mut c_void = CreatePen(1, 1, ink);
        let fill: *mut c_void = CreateSolidBrush(
            ((((246u8 as i32) | (((239u8 as u16) as i32) << 8)) as u32) | ((235u8 as u32) << 16)),
        );
        let old: *mut c_void = SelectObject(dc, GetStockObject(8));
        let brush: *mut c_void = SelectObject(dc, fill);
        if closed {
            Polygon(dc, q, n);
        }
        SelectObject(dc, pen);
        Polyline(dc, q, n);
        if closed {
            if closure >= 0.5f64 {
                SelectObject(dc, dash);
            }
            Polyline(dc, q.offset(n as isize).offset(-1isize), 2);
            SelectObject(dc, pen);
        }
        SelectObject(dc, GetSysColorBrush(5));
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let radius: i32 = if i != 0 { 3 } else { 5 };
                    Ellipse(
                        dc,
                        (*q.offset(i as isize)).x - radius,
                        (*q.offset(i as isize)).y - radius,
                        (*q.offset(i as isize)).x + radius + 1,
                        (*q.offset(i as isize)).y + radius + 1,
                    );
                }
                i += 1;
            }
        }
        SetTextColor(dc, ink);
        TextOutW(
            dc,
            (*q.offset(0isize)).x + 5,
            (*q.offset(0isize)).y - line,
            wide_ptr!("1"),
            1,
        );
        let north: V = survey_leg(0.0f64, 14.0f64, (*tr).north);
        let x: i32 = r.right - 20;
        let y: i32 = 23;
        MoveToEx(
            dc,
            x - (round(north.x) as i32),
            y - (round(north.y) as i32),
            null_mut::<tagPOINT>(),
        );
        LineTo(dc, x + (round(north.x) as i32), y + (round(north.y) as i32));
        TextOutW(
            dc,
            (x + (round(north.x) as i32)) - 4,
            (y + (round(north.y) as i32)) - line / 2,
            wide_ptr!("N"),
            1,
        );
        SelectObject(dc, old);
        SelectObject(dc, brush);
        DeleteObject(pen);
        DeleteObject(dash);
        DeleteObject(fill);
        free(q as *mut c_void);
    }
    drop(pts);
}

unsafe fn bearings(start: V, mut o: *mut Json, details: bool) {
    let draft: *mut Json = node(OBJECT);
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let metric: bool = units(plan()) >= MM;
    let north: f64 = num(settings(plan()), c"northAngle".as_ptr().cast_mut());
    let mut legs: i32 = count(pts)
        - (if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
            0
        } else {
            1
        });
    if legs < 0 {
        legs = 0;
    }
    if legs > 1024 {
        drop(draft);
        notice(wide_ptr!(
            "This boundary has too many survey legs to edit as a table."
        ));
        return;
    }
    let slots: i32 = legs + 16;
    let info: *mut ParcelLeg = (resize(
        null_mut::<c_void>(),
        ((slots as usize) * size_of::<ParcelLeg>()),
    ) as *mut ParcelLeg);
    memset(
        info as *mut c_void,
        0,
        ((slots as usize) * size_of::<ParcelLeg>()),
    );
    let fields: *mut Setting = (resize(
        null_mut::<c_void>(),
        (((slots as usize) * 2usize + 6usize) * size_of::<Setting>()),
    ) as *mut Setting);
    let mut n: i32 = 0;
    setxy(draft, start);
    setbool(
        draft,
        c"closed".as_ptr().cast_mut(),
        option(o, c"closed".as_ptr().cast_mut(), true),
    );
    setstr(
        draft,
        c"label".as_ptr().cast_mut(),
        text(o, c"label".as_ptr().cast_mut()),
    );
    setbool(
        draft,
        c"showBearings".as_ptr().cast_mut(),
        option(o, c"showBearings".as_ptr().cast_mut(), true),
    );
    setnum(
        draft,
        c"setback".as_ptr().cast_mut(),
        num(o, c"setback".as_ptr().cast_mut()),
    );
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"x".as_ptr().cast_mut(),
        label: wide_ptr!("Starting X"),
        type_: DISTANCE,
        initial: start.x,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"y".as_ptr().cast_mut(),
        label: wide_ptr!("Starting Y"),
        type_: DISTANCE,
        initial: start.y,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"closed".as_ptr().cast_mut(),
        label: wide_ptr!("Close parcel"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..zeroed()
    };
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"setback".as_ptr().cast_mut(),
        label: wide_ptr!("Setback"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 2400.0f64,
        ..zeroed()
    };
    (*fields.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"showBearings".as_ptr().cast_mut(),
        label: wide_ptr!("Show bearings"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < slots {
            {
                let leg: *mut ParcelLeg = info.offset(i as isize);
                let page: i32 = (i / 4) * 4;
                swprintf(
                    &raw mut (*leg).page as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Legs %d to %d"),
                    page + 1,
                    page + 4,
                );
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            snprintf(
                                (&raw mut (*leg).keys as *mut [i8; 28]).offset(j as isize)
                                    as *mut i8,
                                size_of::<[i8; 28]>(),
                                c"%s%d".as_ptr().cast_mut(),
                                if j != 0 {
                                    c"distance".as_ptr().cast_mut()
                                } else {
                                    c"bearing".as_ptr().cast_mut()
                                },
                                i,
                            );
                            swprintf(
                                (&raw mut (*leg).labels as *mut [u16; 56]).offset(j as isize)
                                    as *mut u16,
                                (((size_of::<[u16; 56]>() / size_of::<u16>()) as i32) as usize),
                                wide_ptr!("%d. %ls"),
                                i + 1,
                                if j == 0 {
                                    wide_ptr!("Bearing or azimuth")
                                } else {
                                    (if (metric as i32) != 0 {
                                        wide_ptr!("Distance (m)")
                                    } else {
                                        wide_ptr!("Distance (ft)")
                                    })
                                },
                            );
                            (*fields.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Setting {
                                page: &raw mut (*leg).page as *mut u16,
                                path: (&raw mut (*leg).keys as *mut [i8; 28]).offset(j as isize)
                                    as *mut i8,
                                label: (&raw mut (*leg).labels as *mut [u16; 56]).offset(j as isize)
                                    as *mut u16,
                                type_: LABEL,
                                ..zeroed()
                            };
                        }
                        j += 1;
                    }
                }
                if i < legs {
                    let d: V = sub(xy(at(pts, (i + 1) % count(pts))), xy(at(pts, i)));
                    (*leg).delta = d;
                    format_bearing(d, north, &raw mut (*leg).bearing as *mut i8);
                    setstr(
                        draft,
                        (&raw mut (*leg).keys as *mut [i8; 28]).offset(0isize) as *mut i8,
                        &raw mut (*leg).bearing as *mut i8,
                    );
                    snprintf(
                        &raw mut (*leg).length as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%.9g".as_ptr().cast_mut(),
                        length(d)
                            * (if (metric as i32) != 0 {
                                0.0254f64
                            } else {
                                (1.0f64 / 12.0f64)
                            }),
                    );
                    setstr(
                        draft,
                        (&raw mut (*leg).keys as *mut [i8; 28]).offset(1isize) as *mut i8,
                        &raw mut (*leg).length as *mut i8,
                    );
                }
            }
            i += 1;
        }
    }
    let mut tr: Traverse = Traverse {
        legs: info,
        slots: slots,
        metric: metric,
        north: north,
    };
    let mut ui: Inspector = Inspector {
        title: if (details as i32) != 0 {
            wide_ptr!("Property Line Specification")
        } else {
            wide_ptr!("Property Line by Bearings")
        },
        target: draft,
        fields: fields,
        count: n,
        owner: null_mut::<c_void>(),
        initial_page: if (details as i32) != 0 {
            wide_ptr!("Parcel")
        } else {
            (&raw mut (*info.offset(0isize)).page as *mut u16)
        },
        ..zeroed()
    };
    ui.diagram = parcel_diagram as *mut c_void;
    ui.context = &raw mut tr as *mut c_void;
    'cycle3: while inspect_settings(&raw mut ui) {
        let mut error: i32 = 0;
        let mut closure: f64 = 0.0;
        let out: *mut Json = traverse_points(&raw mut tr, draft, &raw mut closure, &raw mut error);
        let closed: bool = flag(draft, c"closed".as_ptr().cast_mut());
        if error >= 0 {
            let mut msg: [u16; 256] = [0; 256];
            swprintf(  &raw mut msg  as *mut u16 , (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Check leg %d. Use a bearing like N 35 20 10 E or an azimuth like 125.5, plus a positive distance."),  error + 1 );
            notice(&raw mut msg as *mut u16);
            ui.initial_page = &raw mut (*info.offset(error as isize)).page as *mut u16;
            drop(out);
            {
                continue 'cycle3;
            }
        }
        if (count(out) < (if (closed as i32) != 0 { 3 } else { 2 })) {
            notice(wide_ptr!(
                "Enter at least two legs for a closed parcel or one leg for an open boundary."
            ));
            drop(out);
            {
                continue 'cycle3;
            }
        }
        if o.is_null() {
            o = create(
                plan(),
                c"propertyLines".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
        let mut unchanged: bool = !pts.is_null() && count(out) == count(pts);
        {
            let mut i: i32 = 0;
            while ((unchanged as i32) != 0 && i < count(out)) {
                if dist(xy(at(out, i)), xy(at(pts, i))) > 1e-08f64 {
                    unchanged = false;
                }
                i += 1;
            }
        }
        if unchanged {
            drop(out);
        } else {
            put(o, c"pts".as_ptr().cast_mut(), out);
        }
        setbool(o, c"closed".as_ptr().cast_mut(), closed);
        setbool(
            o,
            c"showBearings".as_ptr().cast_mut(),
            flag(draft, c"showBearings".as_ptr().cast_mut()),
        );
        setstr(
            o,
            c"label".as_ptr().cast_mut(),
            text(draft, c"label".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"setback".as_ptr().cast_mut(),
            num(draft, c"setback".as_ptr().cast_mut()),
        );
        select_one(o);
        changed(true);
        if (closed as i32) != 0 && closure >= 0.5f64 {
            let mut msg: [u16; 180] = [0; 180];
            swprintf(
                &raw mut msg as *mut u16,
                (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!(
                    "The final point was %.2f %ls from the start. A closing segment was added."
                ),
                closure
                    * (if (metric as i32) != 0 {
                        0.0254f64
                    } else {
                        (1.0f64 / 12.0f64)
                    }),
                if (metric as i32) != 0 {
                    wide_ptr!("m")
                } else {
                    wide_ptr!("ft")
                },
            );
            notice(&raw mut msg as *mut u16);
        }
        break 'cycle3;
    }
    drop(draft);
    free(info as *mut c_void);
    free(fields as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn survey_parcel(o: *mut Json) {
    bearings(xy(at(get(o, c"pts".as_ptr().cast_mut()), 0)), o, true);
}

#[no_mangle]
pub unsafe extern "C" fn survey_click(p: V) -> bool {
    if app.variant != SITE_BEARINGS {
        return false;
    }
    set_tool(SELECT_TOOL);
    bearings(
        snap_position(p, false, false, false, false),
        null_mut::<Json>(),
        false,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn survey_command(cmd: i32) -> bool {
    if cmd == SITE_IMPORT {
        show_site();
        import_data();
        return true;
    }
    if cmd != SITE_BEARINGS {
        return false;
    }
    show_site();
    if strcmp(
        entity_group(plan(), app.sel),
        c"propertyLines".as_ptr().cast_mut(),
    ) == 0
    {
        bearings(
            xy(at(get(app.sel, c"pts".as_ptr().cast_mut()), 0)),
            app.sel,
            false,
        );
    } else {
        start_variant(SITE_POINT, SITE_BEARINGS, null_mut::<Json>());
    }
    return true;
}
