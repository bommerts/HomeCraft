use crate::*;
const MAX_RECORDS: i32 = 250000;
const MAX_WALLS: i32 = 5000;
const MAX_ITEMS: i32 = 16000;
const MAX_VERTICES: i32 = 100000;
#[repr(C)]
#[derive(Copy, Clone)]
struct Record {
    pub p: *mut u8,
    pub len: i32,
    pub type_: i32,
    pub parent: *mut Record,
    pub first: *mut Record,
    pub last: *mut Record,
    pub next: *mut Record,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Span {
    pub lo: i32,
    pub hi: i32,
    pub next: *mut Record,
}
unsafe fn offset(c: *mut Record, child: *mut Record) -> i32 {
    return if !child.is_null() {
        ((*child).p.offset_from((*c).p) as i32)
    } else {
        (*c).len
    };
}

unsafe fn span(c: *mut Record, prior: *mut Record) -> Span {
    let next: *mut Record = if !prior.is_null() {
        (*prior).next
    } else {
        (*c).first
    };
    return Span {
        lo: if !prior.is_null() {
            (offset(c, prior) + (*prior).len)
        } else {
            8
        },
        hi: offset(c, next),
        next: next,
    };
}

unsafe fn child_of(c: *mut Record, type_: i32) -> *mut Record {
    {
        let mut r: *mut Record = (*c).first;
        while !r.is_null() {
            if (*r).type_ == type_ {
                return r;
            }
            r = (*r).next;
        }
    }
    return null_mut::<Record>();
}

unsafe fn word_at(c: *mut Record, pos: i32) -> u32 {
    if pos < 0 || pos > (*c).len - 2 {
        return 0u32;
    }
    return ((*(*c).p.offset(pos as isize) as u32)
        | ((*(*c).p.offset((pos + 1) as isize) as u32) << 8));
}

unsafe fn u32(c: *mut Record, pos: i32) -> u32 {
    let mut x: u32 = 0u32;
    if pos >= 0 && pos <= (*c).len - 4 {
        memcpy(
            &raw mut x as *mut c_void,
            (*c).p.offset(pos as isize) as *mut c_void,
            4usize,
        );
    }
    return x;
}

unsafe fn real_at(c: *mut Record, pos: i32) -> f64 {
    let mut x: f64 = f32::NAN as f64;
    if pos >= 0 && pos <= (*c).len - 8 {
        memcpy(
            &raw mut x as *mut c_void,
            (*c).p.offset(pos as isize) as *mut c_void,
            8usize,
        );
    }
    return x;
}

unsafe fn pair_at(c: *mut Record, pos: i32) -> V {
    return v(real_at(c, pos), -real_at(c, pos + 8));
}

unsafe fn within(p: V, range: f64) -> bool {
    return fabs(p.x) <= range && fabs(p.y) <= range;
}

unsafe fn between(n: f64, lo: f64, hi: f64) -> bool {
    return n >= lo && n <= hi;
}

unsafe fn fraction(x: f64, denom: i32, tolerance: f64) -> bool {
    return (fabs(x * (denom as f64) - round(x * (denom as f64))) < tolerance);
}

unsafe fn string_at(r: *mut Record, p: i32, limit: u32) -> *mut i8 {
    let n: u32 = u32(r, p);
    if n == 0
        || n > limit
        || p + 5 + (n as i32) > (*r).len
        || (*(*r).p.offset((((p + 4) as u32) + n) as isize) as i32) != 0
    {
        return null_mut::<i8>();
    }
    let s: *mut u8 = (*r).p.offset(p as isize).offset(4isize);
    {
        let mut i: u32 = 0u32;
        while i < n {
            if ((*s.offset(i as isize) as i32) < 9
                || ((*s.offset(i as isize) as i32) > 13 && (*s.offset(i as isize) as i32) < 32)
                || (*s.offset(i as isize) as i32) > 126)
            {
                return null_mut::<i8>();
            }
            i += 1;
        }
    }
    return s as *mut i8;
}

unsafe fn contains(mut s: *mut i8, part: *mut i8) -> bool {
    let n: usize = strlen(part);
    while (*s) != 0 {
        if _strnicmp(s, part, n) == 0 {
            return true;
        }
        s = s.add(1);
    }
    return false;
}

unsafe fn matches(s: *mut i8, mut choices: *mut i8) -> bool {
    let mut pattern: [i8; 64] = [0; 64];
    while (*choices) != 0 {
        let len: usize = strcspn(choices, c"|".as_ptr().cast_mut());
        if len > 0usize && len < size_of::<[i8; 64]>() {
            memcpy(
                (&raw mut pattern as *mut i8) as *mut c_void,
                choices as *mut c_void,
                len,
            );
            (*(&raw mut pattern as *mut i8).offset(len as isize)) = 0 as i8;
            let mut single: *mut i8 = strchr(&raw mut pattern as *mut i8, 63);
            let mut tail: *mut i8 = strchr(&raw mut pattern as *mut i8, 42);
            if !single.is_null() {
                (*{
                    let place = &raw mut single;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = 0 as i8;
                let prefix: usize = strlen(&raw mut pattern as *mut i8);
                {
                    let mut p: *mut i8 = s;
                    while (*p) != 0 {
                        if _strnicmp(p, &raw mut pattern as *mut i8, prefix) == 0
                            && (*p.offset(prefix as isize) as i32) != 0
                            && _strnicmp(
                                p.offset(prefix as isize).offset(1isize),
                                single,
                                strlen(single),
                            ) == 0
                        {
                            return true;
                        }
                        p = p.add(1);
                    }
                }
            } else if !tail.is_null() {
                (*{
                    let place = &raw mut tail;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = 0 as i8;
                let prefix: usize = strlen(&raw mut pattern as *mut i8);
                {
                    let mut p: *mut i8 = s;
                    while (*p) != 0 {
                        if _strnicmp(p, &raw mut pattern as *mut i8, prefix) == 0
                            && (contains(p.offset(prefix as isize), tail) as i32) != 0
                        {
                            return true;
                        }
                        p = p.add(1);
                    }
                }
            } else if (*(&raw mut pattern as *mut i8).offset(0isize) as i32) == 126
                && len >= 3usize
                && (*(&raw mut pattern as *mut i8).offset((len - 1usize) as isize) as i32) == 126
            {
                (*(&raw mut pattern as *mut i8).offset((len - 1usize) as isize)) = 0 as i8;
                {
                    let mut p: *mut i8 = s;
                    while (*p) != 0 {
                        if (p == s || isalnum((*p.offset(-1i32 as isize) as u8) as i32) == 0)
                            && _strnicmp(
                                p,
                                (&raw mut pattern as *mut i8).offset(1isize),
                                len - 2usize,
                            ) == 0
                            && isalnum((*p.offset((len - 2usize) as isize) as u8) as i32) == 0
                        {
                            return true;
                        }
                        p = p.add(1);
                    }
                }
            } else if contains(s, &raw mut pattern as *mut i8) {
                return true;
            }
        }
        {
            let place = &raw mut choices;
            *place = (*place).offset(len as isize);
            *place
        };
        if (*choices) != 0 {
            choices = choices.add(1);
        }
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Match {
    pub pattern: *mut i8,
    pub name: *mut i8,
}
unsafe fn classify(s: *mut i8, mut rules: *mut Match, fallback: *mut i8) -> *mut i8 {
    while !(*rules).pattern.is_null() {
        if matches(s, (*rules).pattern) {
            return (*rules).name;
        }
        rules = rules.add(1);
    }
    return fallback;
}

unsafe fn boilerplate(s: *mut i8) -> bool {
    let mut skip: [*mut i8; 15] = [
        c"description".as_ptr().cast_mut(),
        c"%automatic_description%".as_ptr().cast_mut(),
        c"Default".as_ptr().cast_mut(),
        c"Default Base Molding".as_ptr().cast_mut(),
        c"Arial".as_ptr().cast_mut(),
        c"Chief Blueprint".as_ptr().cast_mut(),
        c"Tahoma".as_ptr().cast_mut(),
        c"Calibri".as_ptr().cast_mut(),
        c"Times New Roman".as_ptr().cast_mut(),
        c"Copyright".as_ptr().cast_mut(),
        c"Chief Architect, Inc.".as_ptr().cast_mut(),
        c"Windows-1252".as_ptr().cast_mut(),
        c"--N/A--".as_ptr().cast_mut(),
        c"PADDLE".as_ptr().cast_mut(),
        c"HARDWARE".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 15]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(s, *(&raw mut skip as *mut *mut i8).offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn labels(r: *mut Record, start: i32, out: *mut i8) -> *mut i8 {
    let mut last: *mut i8 = null_mut::<i8>();
    let mut used: usize = 0usize;
    (*out.offset(0isize)) = 0 as i8;
    {
        let mut i: i32 = start;
        'cycle1: while i <= (*r).len - 6 && used < 1900usize {
            {
                let s: *mut i8 = string_at(r, i, 120u32);
                if s.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: usize = strlen(s);
                i += (n as i32) + 4;
                if (n < 2usize || (*s as i32) == 61 || (boilerplate(s) as i32) != 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if used != 0 {
                    (*out.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 32 as i8;
                }
                memcpy(
                    out.offset(used as isize) as *mut c_void,
                    s as *mut c_void,
                    n + 1usize,
                );
                used += n;
                if (*r).type_ == 123 {
                    if last.is_null()
                        && n >= 3usize
                        && isdigit((*s.offset(0isize) as u8) as i32) == 0
                        && strchr(s, 37).is_null()
                    {
                        last = s;
                    }
                } else if !matches(s, c"Living Area|Standard Area".as_ptr().cast_mut())
                    && strspn(s, c"0123456789 \t'\".,xX/-".as_ptr().cast_mut()) != n
                {
                    last = s;
                }
            }
            i += 1;
        }
    }
    return last;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallType {
    pub ref_: u32,
    pub count: u32,
    pub name: *mut i8,
    pub kind: *mut i8,
    pub type_: *mut i8,
    pub width: f64,
    pub record: *mut Record,
    pub data: i32,
    pub stride: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Wall {
    pub record: *mut Record,
    pub a: V,
    pub b: V,
    pub start: V,
    pub dir: V,
    pub len: f64,
    pub type_: *mut WallType,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Storey {
    pub record: *mut Record,
    pub level: *mut Json,
    pub z: f64,
    pub height: f64,
    pub begin: i32,
    pub end: i32,
    pub start_wall: i32,
    pub end_wall: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Chief {
    pub report: *mut ChiefReport,
    pub records: *mut Record,
    pub count: i32,
    pub types: i32,
    pub nfloors: i32,
    pub nwalls: i32,
    pub vertices: i32,
    pub items: i32,
    pub image_bytes: u32,
    pub definitions: *mut WallType,
    pub custom: *mut *mut WallType,
    pub uses: *mut Json,
    pub walls: *mut Wall,
    pub floors: [Storey; 256],
    pub p: *mut Json,
    pub shift: V,
    pub pitch: f64,
    pub bounds: *mut Bounds,
    pub sheet: bool,
}
static mut too_large: *mut u16 =
    unsafe { wide_ptr!("This plan exceeds the import limits. Use a smaller .plan file.") };
unsafe fn index_records(c: *mut Chief, file: *mut Record, start: i32) -> bool {
    let mut capacity: i32 = (*file).len / 8 + 1;
    if capacity > MAX_RECORDS {
        capacity = MAX_RECORDS;
    }
    (*c).records = (resize(
        null_mut::<c_void>(),
        ((capacity as usize) * size_of::<Record>()),
    ) as *mut Record);
    let mut parent: *mut Record = file;
    {
        let mut i: i32 = start;
        'cycle1: while i <= (*file).len - 8 {
            {
                if (*(*file).p.offset(i as isize) as i32) != 205
                    || (*(*file).p.offset((i + 1) as isize) as i32) != 171
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                while parent != file
                    && (*file).p.offset(i as isize) >= (*parent).p.offset((*parent).len as isize)
                {
                    parent = (*parent).parent;
                }
                let type_: i32 = word_at(file, i + 2) as i32;
                let length0: u32 = u32(file, i + 4);
                if (length0 < 4u32 || length0 > (((*file).len - i - 4) as u32)) {
                    if parent == file && type_ == 30 {
                        (*(*c).report).error =
                            wide_ptr!("The .plan file has a truncated floor record.");
                        return false;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let len: i32 = (length0 as i32) + 4;
                if (*file).p.offset(i as isize).offset(len as isize)
                    > (*parent).p.offset((*parent).len as isize)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*c).count >= capacity {
                    (*(*c).report).error = too_large;
                    return false;
                }
                let r: *mut Record = (*c).records.offset({
                    let place = &raw mut (*c).count;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*r) = Record {
                    p: (*file).p.offset(i as isize),
                    len: len,
                    type_: type_,
                    parent: parent,
                    ..zeroed()
                };
                if !(*parent).last.is_null() {
                    (*(*parent).last).next = r;
                } else {
                    (*parent).first = r;
                }
                (*parent).last = r;
                if type_ == 75 && (*parent).type_ == 30 && (*(*c).report).version == 2994u32 {
                    i += len - 1;
                } else {
                    parent = r;
                    i += 7;
                }
            }
            i += 1;
        }
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ChiefRecord251 {
    pub code: i32,
    pub label: *mut u16,
}
static mut categories: [ChiefRecord251; 23] = unsafe {
    [
        ChiefRecord251 {
            code: 6,
            label: wide_ptr!("walls"),
        },
        ChiefRecord251 {
            code: 9,
            label: wide_ptr!("doors"),
        },
        ChiefRecord251 {
            code: 10,
            label: wide_ptr!("windows"),
        },
        ChiefRecord251 {
            code: 15,
            label: wide_ptr!("cabinets"),
        },
        ChiefRecord251 {
            code: 21,
            label: wide_ptr!("electrical"),
        },
        ChiefRecord251 {
            code: 24,
            label: wide_ptr!("dimensions"),
        },
        ChiefRecord251 {
            code: 25,
            label: wide_ptr!("labels"),
        },
        ChiefRecord251 {
            code: 31,
            label: wide_ptr!("lines"),
        },
        ChiefRecord251 {
            code: 33,
            label: wide_ptr!("boxes"),
        },
        ChiefRecord251 {
            code: 38,
            label: wide_ptr!("page boundaries"),
        },
        ChiefRecord251 {
            code: 46,
            label: wide_ptr!("stair flights"),
        },
        ChiefRecord251 {
            code: 47,
            label: wide_ptr!("landings"),
        },
        ChiefRecord251 {
            code: 48,
            label: wide_ptr!("leaders"),
        },
        ChiefRecord251 {
            code: 50,
            label: wide_ptr!("roof planes"),
        },
        ChiefRecord251 {
            code: 52,
            label: wide_ptr!("CAD outlines"),
        },
        ChiefRecord251 {
            code: 55,
            label: wide_ptr!("mulled windows"),
        },
        ChiefRecord251 {
            code: 67,
            label: wide_ptr!("markers"),
        },
        ChiefRecord251 {
            code: 75,
            label: wide_ptr!("pictures"),
        },
        ChiefRecord251 {
            code: 79,
            label: wide_ptr!("sheet details"),
        },
        ChiefRecord251 {
            code: 93,
            label: wide_ptr!("moldings"),
        },
        ChiefRecord251 {
            code: 123,
            label: wide_ptr!("fixtures"),
        },
        ChiefRecord251 {
            code: 320,
            label: wide_ptr!("notes"),
        },
        ChiefRecord251 {
            code: -1i32,
            label: wide_ptr!("other records"),
        },
    ]
};
unsafe fn skipped(c: *mut Chief, code: i32) {
    let mut i: i32 = 0;
    while (i < ((size_of::<[ChiefRecord251; 23]>() / size_of::<ChiefRecord251>()) as i32) - 1
        && (*(&raw mut categories as *mut ChiefRecord251).offset(i as isize)).code != code)
    {
        i += 1;
    }
    *(&raw mut (*(*c).report).omitted as *mut i32).offset(i as isize) += 1;
    (*(*c).report).skipped += 1;
}

unsafe fn guess_width(name: *mut i8) -> f64 {
    if matches(name, c"divider|invisible".as_ptr().cast_mut()) {
        return 0.5f64;
    }
    if contains(name, c"glass".as_ptr().cast_mut()) {
        return 0.5f64;
    }
    if matches(name, c"railing|fence".as_ptr().cast_mut()) {
        return 3.5f64;
    }
    let mut sizes: [*mut i8; 5] = [
        c"brick".as_ptr().cast_mut(),
        c"siding".as_ptr().cast_mut(),
        c"stucco".as_ptr().cast_mut(),
        c"interior".as_ptr().cast_mut(),
        c"fire".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                {
                    let mut s: *mut i8 = name;
                    'cycle2: while (*s) != 0 {
                        {
                            if _strnicmp(
                                s,
                                *(&raw mut sizes as *mut *mut i8).offset(i as isize),
                                strlen(*(&raw mut sizes as *mut *mut i8).offset(i as isize)),
                            ) != 0
                            {
                                {
                                    s = s.add(1);
                                    continue 'cycle2;
                                }
                            }
                            if !strchr(s, 54).is_null() {
                                return if i != 0 { 6.5f64 } else { 10.4475f64 };
                            }
                            if !strchr(s, 52).is_null() {
                                return if i != 0 { 4.5f64 } else { 8.4475f64 };
                            }
                            break 'cycle2;
                        }
                        s = s.add(1);
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut s: *mut i8 = name;
        'cycle3: while (*s) != 0 {
            {
                if isdigit((*s as u8) as i32) == 0 {
                    {
                        s = s.add(1);
                        continue 'cycle3;
                    }
                }
                let mut end: *mut i8 = null_mut::<i8>();
                let width: f64 = strtod(s, &raw mut end);
                while isspace((*end as u8) as i32) != 0 {
                    end = end.add(1);
                }
                if (*end as i32) == 34 && (between(width, 0.1f64, 48.0f64) as i32) != 0 {
                    return width;
                }
                s = end.offset(-1isize);
            }
            s = s.add(1);
        }
    }
    return 4.5f64;
}

unsafe extern "C" fn by_ref(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: u32 = (*(a as *mut WallType)).ref_;
    let y: u32 = (*(b as *mut WallType)).ref_;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn wall_types(c: *mut Chief, file: *mut Record) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*c).count {
            {
                let r: *mut Record = (*c).records.offset(i as isize);
                if (*r).type_ != 215 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let off: i32 = offset(file, r);
                let name: *mut i8 = string_at(r, 8, 120u32);
                if name.is_null() || off < 8 || u32(file, off - 4) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pos: i32 = 13 + (strlen(name) as i32);
                let bytes: i32 = (*r).len - pos;
                let n: u32 = u32(r, pos);
                if bytes < 8 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut t: WallType = WallType {
                    ref_: u32(file, off - 8),
                    count: n,
                    name: name,
                    kind: c"wall".as_ptr().cast_mut(),
                    width: f32::NAN as f64,
                    record: r,
                    data: pos + 4,
                    ..zeroed()
                };
                if (n >= 2u32 && n <= 32u32 && ((bytes - 55) % (n as i32)) == 0) {
                    let stride: i32 = (bytes - 55) / (n as i32);
                    if stride >= 40 && stride <= 1024 {
                        let mut prev: f64 = real_at(r, t.data);
                        let mut valid: bool = prev == 0.0f64;
                        {
                            let mut k: i32 = 1;
                            while (k < (n as i32)) {
                                {
                                    let value: f64 = real_at(r, t.data + k * stride);
                                    valid = ((valid as i32) != 0
                                        && value - prev >= 5e-07f64
                                        && value <= 48.0f64);
                                    prev = value;
                                }
                                k += 1;
                            }
                        }
                        if valid {
                            t.stride = stride;
                        }
                        if between(prev, 0.0f64, 48.0f64) {
                            t.width = prev;
                        }
                    }
                }
                if !(fpclassify(2, 1, -1i32, -2i32, 0, t.width as f64) <= 0) {
                    t.width = guess_width(name);
                }
                if matches(name, c"divider|invisible".as_ptr().cast_mut()) {
                    t.kind = c"divider".as_ptr().cast_mut();
                    t.width = 0.5f64;
                } else if matches(name, c"railing|fence".as_ptr().cast_mut()) {
                    t.kind = c"railing".as_ptr().cast_mut();
                    t.type_ = c"railing".as_ptr().cast_mut();
                    if t.width <= 0.5f64 {
                        t.width = 3.5f64;
                    }
                } else if contains(name, c"glass".as_ptr().cast_mut()) {
                    t.type_ = c"glass-wall".as_ptr().cast_mut();
                    if t.width <= 0.1f64 {
                        t.width = 0.5f64;
                    }
                } else if matches(
                    name,
                    c"foundation|concrete|cmu|block|footing|stem wall"
                        .as_ptr()
                        .cast_mut(),
                ) {
                    t.kind = c"foundation".as_ptr().cast_mut();
                }
                if ((*c).types % 64) == 0 {
                    (*c).definitions = (resize(
                        (*c).definitions as *mut c_void,
                        ((((*c).types as usize) + 64usize) * size_of::<WallType>()),
                    ) as *mut WallType);
                }
                (*(*c).definitions.offset({
                    let place = &raw mut (*c).types;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = t;
            }
            i += 1;
        }
    }
    if (*c).types != 0 {
        qsort(
            (*c).definitions as *mut c_void,
            (*c).types as usize,
            size_of::<WallType>(),
            by_ref as *mut c_void,
        );
    }
}

unsafe fn lookup(c: *mut Chief, ref_: u32) -> *mut WallType {
    let mut key: WallType = WallType {
        ref_: ref_,
        ..zeroed()
    };
    return ((if (*c).types != 0 {
        bsearch(
            &raw mut key as *mut c_void,
            (*c).definitions as *mut c_void,
            (*c).types as usize,
            size_of::<WallType>(),
            by_ref as *mut c_void,
        )
    } else {
        null_mut::<c_void>()
    }) as *mut WallType);
}

unsafe fn wall_type(c: *mut Chief, wall: *mut Record, line: *mut Record) -> *mut WallType {
    let surf: *mut Record = child_of(wall, 93);
    if surf.is_null() {
        return null_mut::<WallType>();
    }
    let begin: i32 = offset(wall, line) + (*line).len;
    let end: i32 = offset(wall, surf);
    {
        let mut n: u32 = 1u32;
        'cycle1: while n < 32u32 {
            {
                let p: i32 = end - 185 - 190 * (n as i32);
                if p <= begin {
                    break 'cycle1;
                }
                if (*(*wall).p.offset((p - 1) as isize) as i32) != 1 || u32(wall, p + 4) != 0 {
                    {
                        n += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut WallType = lookup(c, u32(wall, p));
                if !t.is_null() && (*t).count == n + 1u32 {
                    return t;
                }
            }
            n += 1;
        }
    }
    {
        let mut p: i32 = begin + 8;
        'cycle2: while p + 9 <= end {
            {
                if (*(*wall).p.offset(p as isize) as i32) != 1
                    || u32(wall, p - 8) != 0
                    || u32(wall, p - 4) != 0
                    || u32(wall, p + 5) != 0
                {
                    {
                        p += 1;
                        continue 'cycle2;
                    }
                }
                let t: *mut WallType = lookup(c, u32(wall, p + 1));
                if !t.is_null() {
                    return t;
                }
            }
            p += 1;
        }
    }
    return null_mut::<WallType>();
}

unsafe fn layer_width(t: *mut WallType, i: i32) -> f64 {
    let pos: i32 = (*t).data + i * (*t).stride;
    return round(
        (real_at((*t).record, pos + (*t).stride) - real_at((*t).record, pos)) * 1000000.0f64,
    ) / 1000000.0f64;
}

unsafe fn same_definition(a: *mut WallType, b: *mut WallType) -> bool {
    if !(strcmp((*a).name, (*b).name) == 0)
        || fabs((*a).width - (*b).width) > 1e-05f64
        || (((*a).stride != 0) as i32) != (((*b).stride != 0) as i32)
    {
        return false;
    }
    if (*a).stride == 0 {
        return true;
    }
    if (*a).count != (*b).count {
        return false;
    }
    {
        let mut k: i32 = 0;
        while (k < ((*a).count as i32) - 1) {
            if layer_width(a, k) != layer_width(b, k) {
                return false;
            }
            k += 1;
        }
    }
    return true;
}

unsafe fn chief_layer(
    layers: *mut Json,
    name: *mut i8,
    width: f64,
    material: *mut i8,
    role: *mut i8,
) -> *mut Json {
    let l: *mut Json = push(layers, node(OBJECT));
    setstr(l, c"name".as_ptr().cast_mut(), name);
    setstr(l, c"role".as_ptr().cast_mut(), role);
    setstr(l, c"material".as_ptr().cast_mut(), material);
    setnum(l, c"thickness".as_ptr().cast_mut(), width);
    return l;
}

unsafe fn define_type(c: *mut Chief, t: *mut WallType) {
    if t.is_null()
        || !(*t).type_.is_null()
        || strcmp((*t).kind, c"divider".as_ptr().cast_mut()) == 0
    {
        return;
    }
    static mut baseTypes: [Match; 5] = unsafe {
        [
            Match {
                pattern: c"brick".as_ptr().cast_mut(),
                name: c"brick-10".as_ptr().cast_mut(),
            },
            Match {
                pattern: c"stone".as_ptr().cast_mut(),
                name: c"stone-8".as_ptr().cast_mut(),
            },
            Match {
                pattern: c"stucco".as_ptr().cast_mut(),
                name: c"stucco-6".as_ptr().cast_mut(),
            },
            Match {
                pattern: c"siding|icf|sip|exterior|garage".as_ptr().cast_mut(),
                name: c"siding-6".as_ptr().cast_mut(),
            },
            zeroed::<Match>(),
        ]
    };
    let mut six: bool = (*t).width >= 5.75f64;
    {
        let mut s: *mut i8 = (*t).name;
        while (*s) != 0 {
            if (*s as i32) == 54
                && isalnum((*s.offset(1isize) as u8) as i32) == 0
                && (*s.offset(1isize) as i32) != 95
            {
                six = true;
            }
            s = s.add(1);
        }
    }
    let base: *mut i8 = if strcmp((*t).kind, c"foundation".as_ptr().cast_mut()) == 0 {
        c"foundation-8".as_ptr().cast_mut()
    } else {
        classify(
            (*t).name,
            &raw mut baseTypes as *mut Match,
            if (six as i32) != 0 {
                c"interior-6".as_ptr().cast_mut()
            } else {
                c"interior-4".as_ptr().cast_mut()
            },
        )
    };
    let types: *mut Json = get((*c).p, c"wallTypes".as_ptr().cast_mut());
    let example: *mut Json = find_id(types, base);
    let src: *mut Json = get(example, c"layers".as_ptr().cast_mut());
    let n: i32 = if (*t).stride != 0 {
        (((*t).count as i32) - 1)
    } else {
        0
    };
    if (*t).width < 0.5f64 {
        (*t).width = type_width(example);
    }
    let mut standard: bool =
        fabs((*t).width - type_width(example)) < 1e-06f64 && (n == 0 || n == count(src));
    {
        let mut i: i32 = 0;
        while (i < n && (standard as i32) != 0) {
            standard = fabs(layer_width(t, i) - num(at(src, i), c"thickness".as_ptr().cast_mut()))
                < 1e-06f64;
            i += 1;
        }
    }
    if standard {
        (*t).type_ = base;
        (*t).width = type_width(example);
        return;
    }
    {
        let mut k: i32 = 0;
        while k < (*(*c).report).custom_types {
            {
                let other: *mut WallType = *(*c).custom.offset(k as isize);
                if same_definition(t, other) {
                    (*t).type_ = (*other).type_;
                    (*t).width = (*other).width;
                    return;
                }
            }
            k += 1;
        }
    }
    (*(*c).custom.offset({
        let place = &raw mut (*(*c).report).custom_types;
        let old = *place;
        *place += 1;
        old
    } as isize)) = t;
    let mut buf: [i8; 48] = [0; 48];
    let type_: *mut Json = push(types, node(OBJECT));
    let layers: *mut Json = put(type_, c"layers".as_ptr().cast_mut(), node(ARRAY));
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 48]>(),
        c"chief-wt-%d".as_ptr().cast_mut(),
        (*(*c).report).custom_types,
    );
    setstr(type_, c"id".as_ptr().cast_mut(), &raw mut buf as *mut i8);
    (*t).type_ = id(type_);
    setstr(type_, c"name".as_ptr().cast_mut(), (*t).name);
    setstr(
        type_,
        c"use".as_ptr().cast_mut(),
        text(example, c"use".as_ptr().cast_mut()),
    );
    let mut main: i32 = 0;
    let mut wrap: i32 = -1i32;
    if n == count(src) + 1 {
        {
            let mut i: i32 = 0;
            'cycle4: while i < count(src) {
                if ((is(
                    at(src, i),
                    c"material".as_ptr().cast_mut(),
                    c"osb".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && layer_width(t, i) <= 0.1f64)
                {
                    wrap = i;
                    break 'cycle4;
                }
                i += 1;
            }
        }
    }
    if n != 0 && n == count(src) + ((wrap >= 0) as i32) {
        {
            let mut i: i32 = 0;
            'cycle5: while i < n {
                {
                    let width: f64 = layer_width(t, i);
                    if i == wrap {
                        chief_layer(
                            layers,
                            c"Housewrap".as_ptr().cast_mut(),
                            width,
                            c"default".as_ptr().cast_mut(),
                            c"standard".as_ptr().cast_mut(),
                        );
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    let index: i32 = i - ((wrap >= 0 && i > wrap) as i32);
                    let l: *mut Json = push(layers, copy(at(src, index)));
                    if index == (num(example, c"main".as_ptr().cast_mut()) as i32) {
                        main = i;
                        if (is(
                            l,
                            c"role".as_ptr().cast_mut(),
                            c"framing".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            && width != num(l, c"thickness".as_ptr().cast_mut())
                        {
                            setstr(
                                l,
                                c"name".as_ptr().cast_mut(),
                                c"Framing".as_ptr().cast_mut(),
                            );
                            setstr(
                                l,
                                c"stud".as_ptr().cast_mut(),
                                if width >= 7.0f64 {
                                    c"2x8".as_ptr().cast_mut()
                                } else {
                                    (if width >= 5.0f64 {
                                        c"2x6".as_ptr().cast_mut()
                                    } else {
                                        c"2x4".as_ptr().cast_mut()
                                    })
                                },
                            );
                        }
                    }
                    setnum(l, c"thickness".as_ptr().cast_mut(), width);
                }
                i += 1;
            }
        }
    } else if n != 0 {
        let mut widest: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let width: f64 = layer_width(t, i);
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 48]>(),
                        c"Layer %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    chief_layer(
                        layers,
                        &raw mut buf as *mut i8,
                        width,
                        c"default".as_ptr().cast_mut(),
                        c"standard".as_ptr().cast_mut(),
                    );
                    if width > widest {
                        widest = width;
                        main = i;
                    }
                }
                i += 1;
            }
        }
    } else {
        let exterior: bool = is(
            example,
            c"use".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        );
        let foundation: bool = is(
            example,
            c"use".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        );
        let mat: *mut i8 = text(at(src, 0), c"material".as_ptr().cast_mut());
        if ((foundation as i32) != 0 || (*t).width < 2.0f64) {
            chief_layer(
                layers,
                if (foundation as i32) != 0 {
                    c"Concrete".as_ptr().cast_mut()
                } else {
                    (*t).name
                },
                (*t).width,
                mat,
                c"standard".as_ptr().cast_mut(),
            );
        } else {
            chief_layer(
                layers,
                if (exterior as i32) != 0 {
                    c"Exterior Finish".as_ptr().cast_mut()
                } else {
                    c"Drywall".as_ptr().cast_mut()
                },
                0.5f64,
                mat,
                if (exterior as i32) != 0 {
                    c"cladding".as_ptr().cast_mut()
                } else {
                    c"standard".as_ptr().cast_mut()
                },
            );
            let core: *mut Json = chief_layer(
                layers,
                c"Framing".as_ptr().cast_mut(),
                (*t).width - 1.0f64,
                c"lumber-spf".as_ptr().cast_mut(),
                c"framing".as_ptr().cast_mut(),
            );
            setstr(
                core,
                c"stud".as_ptr().cast_mut(),
                if (*t).width >= 6.0f64 {
                    c"2x6".as_ptr().cast_mut()
                } else {
                    c"2x4".as_ptr().cast_mut()
                },
            );
            setnum(core, c"spacing".as_ptr().cast_mut(), 16.0f64);
            setbool(core, c"insulation".as_ptr().cast_mut(), exterior);
            chief_layer(
                layers,
                c"Drywall".as_ptr().cast_mut(),
                0.5f64,
                c"drywall".as_ptr().cast_mut(),
                c"standard".as_ptr().cast_mut(),
            );
            main = 1;
        }
    }
    setnum(type_, c"main".as_ptr().cast_mut(), main as f64);
    (*t).width = type_width(type_);
}

unsafe fn chief_defaults(c: *mut Chief) {
    let types: *mut Json = get((*c).p, c"wallTypes".as_ptr().cast_mut());
    let s: *mut Json = settings((*c).p);
    {
        let mut j: i32 = 0;
        while j < 2 {
            {
                let mut best: *mut Json = null_mut::<Json>();
                let mut uses: f64 = 0.0f64;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(types) {
                        {
                            let t: *mut Json = at(types, i);
                            if !is(
                                t,
                                c"use".as_ptr().cast_mut(),
                                if j != 0 {
                                    c"interior".as_ptr().cast_mut()
                                } else {
                                    c"exterior".as_ptr().cast_mut()
                                },
                            ) || num((*c).uses, id(t)) <= uses
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            uses = num((*c).uses, id(t));
                            best = t;
                        }
                        i += 1;
                    }
                }
                if !best.is_null() {
                    setstr(
                        s,
                        if j != 0 {
                            c"interiorWallType".as_ptr().cast_mut()
                        } else {
                            c"exteriorWallType".as_ptr().cast_mut()
                        },
                        id(best),
                    );
                    setnum(
                        s,
                        if j != 0 {
                            c"interiorWallThickness".as_ptr().cast_mut()
                        } else {
                            c"exteriorWallThickness".as_ptr().cast_mut()
                        },
                        type_width(best),
                    );
                }
            }
            j += 1;
        }
    }
}

unsafe fn segment(r: *mut Record, pos: i32, start: *mut V, dir: *mut V, len: *mut f64) -> bool {
    (*start) = pair_at(r, pos);
    (*dir) = pair_at(r, pos + 16);
    (*len) = real_at(r, pos + 32);
    return ((within(*start, 10000000.0f64) as i32) != 0
        && fabs(length(*dir) - 1.0f64) < 1e-06f64
        && (between(*len, 0.0f64, 100000.0f64) as i32) != 0);
}

unsafe fn wall_width(w: *mut Wall) -> f64 {
    return if !(*w).type_.is_null() {
        (*(*w).type_).width
    } else {
        4.5f64
    };
}

unsafe fn join_walls(c: *mut Chief, floor0: *mut Storey) {
    {
        let mut i: i32 = (*floor0).begin;
        while i < (*floor0).end {
            {
                let w: *mut Wall = (*c).walls.offset(i as isize);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            let p: V = if k != 0 { (*w).b } else { (*w).a };
                            let mut match_: *mut V = null_mut::<V>();
                            let mut best: f64 = f64::INFINITY;
                            {
                                let mut j: i32 = (*floor0).begin;
                                'cycle3: while j < (*floor0).end {
                                    {
                                        let other: *mut Wall = (*c).walls.offset(j as isize);
                                        if i == j {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let delta: V = sub(p, (*other).a);
                                        if fabs(cross(delta, (*other).dir)) > 0.001f64 {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let s: f64 = dot(delta, (*other).dir);
                                        let len: f64 = dist((*other).a, (*other).b);
                                        let gap: f64 = fmax(-s, s - len);
                                        if gap < 0.001f64 {
                                            match_ = null_mut::<V>();
                                            break 'cycle3;
                                        }
                                        if gap >= best
                                            || gap
                                                > fmax(wall_width(w), wall_width(other)) * 0.5f64
                                                    + 0.001f64
                                            || fabs(dot((*w).dir, (*other).dir)) > 0.9999f64
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        match_ = if s < 0.0f64 {
                                            (&raw mut (*other).a)
                                        } else {
                                            (&raw mut (*other).b)
                                        };
                                        best = gap;
                                    }
                                    j += 1;
                                }
                            }
                            if !match_.is_null() {
                                (*match_) = p;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn build_walls(c: *mut Chief, floor0: *mut Storey) -> bool {
    let walls: *mut Json = get((*c).p, c"walls".as_ptr().cast_mut());
    (*floor0).start_wall = count(walls);
    {
        let mut i: i32 = (*floor0).begin;
        while i < (*floor0).end {
            define_type(c, (*(*c).walls.offset(i as isize)).type_);
            i += 1;
        }
    }
    join_walls(c, floor0);
    {
        let mut i: i32 = (*floor0).begin;
        while i < (*floor0).end {
            {
                let w: *mut Wall = (*c).walls.offset(i as isize);
                let t: *mut WallType = (*w).type_;
                let type_: *mut i8 = if !t.is_null() {
                    (*t).type_
                } else {
                    c"interior-4".as_ptr().cast_mut()
                };
                let options: *mut Json = node(OBJECT);
                if t.is_null() {
                    (*(*c).report).unknown_types += 1;
                }
                if !type_.is_null() {
                    setstr(options, c"typeId".as_ptr().cast_mut(), type_);
                    setnum((*c).uses, type_, num((*c).uses, type_) + 1.0f64);
                }
                if !wall_insert(
                    (*c).p,
                    id((*floor0).level),
                    sub((*w).a, (*c).shift),
                    sub((*w).b, (*c).shift),
                    wall_width(w),
                    if !t.is_null() {
                        (*t).kind
                    } else {
                        c"wall".as_ptr().cast_mut()
                    },
                    options,
                    false,
                )
                .is_null()
                {
                    (*(*c).report).walls += 1;
                } else {
                    skipped(c, 6);
                }
                drop(options);
                if count(walls) > 8192 {
                    return false;
                }
            }
            i += 1;
        }
    }
    (*floor0).end_wall = count(walls);
    return true;
}

unsafe fn door_style(s: *mut i8, width: f64) -> *mut i8 {
    if matches(
        s,
        c"~doorway~|~cased opening~|pass?through|~passthrough~"
            .as_ptr()
            .cast_mut(),
    ) {
        return c"cased-opening".as_ptr().cast_mut();
    }
    if (contains(s, c"garage".as_ptr().cast_mut()) as i32) != 0
        || (width >= 96.0f64
            && !matches(
                s,
                c"sliding|slider|patio|glass|french|bifold|bi-fold"
                    .as_ptr()
                    .cast_mut(),
            ))
    {
        return if width >= 144.0f64 {
            c"door-garage-16".as_ptr().cast_mut()
        } else {
            c"door-garage-9".as_ptr().cast_mut()
        };
    }
    if contains(s, c"pocket".as_ptr().cast_mut()) {
        return c"door-pocket".as_ptr().cast_mut();
    }
    if matches(s, c"bifold|bi-fold".as_ptr().cast_mut()) {
        return if width >= 48.0f64 {
            c"door-bifold-4".as_ptr().cast_mut()
        } else {
            c"door-bifold-2".as_ptr().cast_mut()
        };
    }
    if contains(s, c"barn".as_ptr().cast_mut()) {
        return c"door-barn".as_ptr().cast_mut();
    }
    if contains(s, c"shower".as_ptr().cast_mut()) {
        return c"door-shower".as_ptr().cast_mut();
    }
    if contains(s, c"french".as_ptr().cast_mut()) {
        return c"door-double".as_ptr().cast_mut();
    }
    if matches(s, c"sliding|slider|patio".as_ptr().cast_mut()) {
        return if width >= 96.0f64 {
            c"door-sliding-3".as_ptr().cast_mut()
        } else {
            c"door-sliding-2".as_ptr().cast_mut()
        };
    }
    if contains(s, c"bypass".as_ptr().cast_mut()) {
        return c"door-bypass".as_ptr().cast_mut();
    }
    if contains(s, c"glass".as_ptr().cast_mut()) {
        return if width >= 54.0f64 {
            c"door-double".as_ptr().cast_mut()
        } else {
            c"door-full-lite".as_ptr().cast_mut()
        };
    }
    return if width >= 54.0f64 {
        c"door-double-panel".as_ptr().cast_mut()
    } else {
        c"hinged".as_ptr().cast_mut()
    };
}

unsafe fn window_style(s: *mut i8, r: *mut Record) -> *mut i8 {
    let mut n: i32 = 1;
    if (*r).type_ == 55 {
        n = 0;
        {
            let mut part: *mut Record = (*r).first;
            while !part.is_null() {
                if (*part).type_ == 10 || (*part).type_ == 55 {
                    n += 1;
                }
                part = (*part).next;
            }
        }
        if n < 2 {
            n = 2;
        }
    }
    if contains(s, c"bay".as_ptr().cast_mut()) {
        return c"window-bay".as_ptr().cast_mut();
    }
    if contains(s, c"bow".as_ptr().cast_mut()) {
        return c"window-bow".as_ptr().cast_mut();
    }
    if contains(s, c"awning".as_ptr().cast_mut()) {
        return c"window-awning".as_ptr().cast_mut();
    }
    if contains(s, c"hopper".as_ptr().cast_mut()) {
        return c"window-hopper".as_ptr().cast_mut();
    }
    if matches(s, c"sliding|slider|glider".as_ptr().cast_mut()) {
        return if n >= 3 {
            c"window-sliding-3".as_ptr().cast_mut()
        } else {
            c"window-sliding-2".as_ptr().cast_mut()
        };
    }
    if matches(s, c"fixed|picture".as_ptr().cast_mut()) {
        return c"window-fixed".as_ptr().cast_mut();
    }
    if n >= 3 {
        return c"window-casement-triple".as_ptr().cast_mut();
    }
    if n == 2 {
        return c"window-casement-double".as_ptr().cast_mut();
    }
    return if (contains(s, c"casement".as_ptr().cast_mut()) as i32) != 0 {
        c"window-casement".as_ptr().cast_mut()
    } else {
        c"double-hung".as_ptr().cast_mut()
    };
}

unsafe fn opening(c: *mut Chief, l: *mut Storey, src: *mut Wall, r: *mut Record) -> bool {
    {
        let mut attempt: i32 = 0;
        while attempt < 2 {
            {
                let dh: i32 =
                    if (((*(*c).report).version >= 3500u32) as i32) != ((attempt != 0) as i32) {
                        26
                    } else {
                        20
                    };
                {
                    let mut s: Span = span(r, null_mut::<Record>());
                    while s.lo < (*r).len {
                        {
                            {
                                let mut p: i32 = s.lo;
                                'cycle3: while p <= s.lo + 800 && p + dh + 16 <= s.hi {
                                    {
                                        let pos: f64 = real_at(r, p);
                                        let width: f64 = real_at(r, p + 8);
                                        if !between(pos, 0.25f64, (*src).len - 0.25f64)
                                            || !between(width, 6.0f64, 360.0f64)
                                            || !fraction(width, 16, 0.02f64)
                                        {
                                            {
                                                p += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let height: f64 = real_at(r, p + dh);
                                        let top: f64 = real_at(r, p + dh + 8);
                                        if !between(height, 6.0f64, 200.0f64)
                                            || !between(top, height - 2.0f64, 260.0f64)
                                            || !fraction(height, 16, 0.02f64)
                                            || !fraction(top, 16, 0.02f64)
                                        {
                                            {
                                                p += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let center: V = sub(
                                            add((*src).start, mul((*src).dir, pos)),
                                            (*c).shift,
                                        );
                                        let mut wall: *mut Json = null_mut::<Json>();
                                        let mut nearest: f64 = f64::INFINITY;
                                        let mut reversed: bool = false;
                                        {
                                            let mut k: i32 = (*l).start_wall;
                                            'cycle4: while k < (*l).end_wall {
                                                {
                                                    let candidate: *mut Json = at(
                                                        get((*c).p, c"walls".as_ptr().cast_mut()),
                                                        k,
                                                    );
                                                    if is(
                                                        candidate,
                                                        c"kind".as_ptr().cast_mut(),
                                                        c"divider".as_ptr().cast_mut(),
                                                    ) {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let a: V =
                                                        pt(candidate, c"a".as_ptr().cast_mut());
                                                    let b: V =
                                                        pt(candidate, c"b".as_ptr().cast_mut());
                                                    let alignment: f64 =
                                                        dot((*src).dir, unit(sub(b, a)));
                                                    if fabs(alignment) < 0.9999f64 {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let error: f64 =
                                                        dist(center, closest(center, a, b));
                                                    if error <= 0.01f64 && error < nearest {
                                                        nearest = error;
                                                        wall = candidate;
                                                        reversed = alignment < 0.0f64;
                                                    }
                                                }
                                                k += 1;
                                            }
                                        }
                                        if wall.is_null() {
                                            return false;
                                        }
                                        let mut title: [i8; 2048] = [0; 2048];
                                        labels(r, 8, &raw mut title as *mut i8);
                                        let door: bool = (*r).type_ == 9;
                                        let style: *mut i8 = if (door as i32) != 0 {
                                            door_style(&raw mut title as *mut i8, width)
                                        } else {
                                            window_style(&raw mut title as *mut i8, r)
                                        };
                                        let kind: *mut i8 = if !door {
                                            c"window".as_ptr().cast_mut()
                                        } else {
                                            (if strcmp(style, c"cased-opening".as_ptr().cast_mut())
                                                == 0
                                            {
                                                c"opening".as_ptr().cast_mut()
                                            } else {
                                                c"door".as_ptr().cast_mut()
                                            })
                                        };
                                        let mut lo: f64 = 0.0;
                                        let mut hi: f64 = 0.0;
                                        let off: f64 =
                                            dist(center, pt(wall, c"a".as_ptr().cast_mut()));
                                        let h: f64 = num(wall, c"height".as_ptr().cast_mut());
                                        opening_span((*c).p, wall, off, &raw mut lo, &raw mut hi);
                                        let sill: f64 =
                                            (if ((door as i32) != 0 && top - height < 3.0f64) {
                                                0.0f64
                                            } else {
                                                fmax(0.0f64, top - height)
                                            });
                                        let actual_width: f64 = fmin(width, hi - lo);
                                        let actual_offset: f64 = clamp(
                                            off,
                                            lo + actual_width / 2.0f64,
                                            hi - actual_width / 2.0f64,
                                        );
                                        let actual_sill: f64 = fmin(sill, h - 1.0f64);
                                        let actual_height: f64 = fmin(height, h - actual_sill);
                                        if fabs(actual_width - width)
                                            + fabs(actual_height - height)
                                            + fabs(actual_offset - off)
                                            + fabs(actual_sill - sill)
                                            > 0.001f64
                                        {
                                            (*(*c).report).fitted += 1;
                                        }
                                        let o: *mut Json = create(
                                            (*c).p,
                                            c"openings".as_ptr().cast_mut(),
                                            null_mut::<i8>(),
                                        );
                                        setstr(o, c"wallId".as_ptr().cast_mut(), id(wall));
                                        setstr(o, c"style".as_ptr().cast_mut(), style);
                                        setstr(o, c"kind".as_ptr().cast_mut(), kind);
                                        setnum(o, c"height".as_ptr().cast_mut(), actual_height);
                                        setnum(o, c"width".as_ptr().cast_mut(), actual_width);
                                        setnum(o, c"offset".as_ptr().cast_mut(), actual_offset);
                                        setnum(o, c"sill".as_ptr().cast_mut(), actual_sill);
                                        if (strcmp(kind, c"door".as_ptr().cast_mut()) == 0
                                            && (*(*c).report).version == 2994u32
                                            && p == 237
                                            && s.hi >= 660
                                            && (*(*r).p.offset(632isize) as i32) <= 1
                                            && (*(*r).p.offset(634isize) as i32) <= 1
                                            && u32(r, 636) == 2147385342u32)
                                        {
                                            setbool(
                                                o,
                                                c"hingeAtB".as_ptr().cast_mut(),
                                                (((*(*r).p.offset(632isize) as i32) == 1) as i32)
                                                    != (reversed as i32),
                                            );
                                            setbool(
                                                o,
                                                c"swingRight".as_ptr().cast_mut(),
                                                (((*(*r).p.offset(634isize) as i32) == 0) as i32)
                                                    != (reversed as i32),
                                            );
                                            let angle: f64 = real_at(r, 644);
                                            let pct: f64 = real_at(r, 652);
                                            if between(angle, 0.0f64, 180.0f64) {
                                                setnum(o, c"openAngle".as_ptr().cast_mut(), angle);
                                            }
                                            if between(pct, 0.0f64, 100.0f64) {
                                                setnum(o, c"openPct".as_ptr().cast_mut(), pct);
                                            }
                                        }
                                        return true;
                                    }
                                    p += 1;
                                }
                            }
                        }
                        s = if !s.next.is_null() {
                            span(r, s.next)
                        } else {
                            Span {
                                lo: (*r).len,
                                hi: 0,
                                next: null_mut::<Record>(),
                            }
                        };
                    }
                }
            }
            attempt += 1;
        }
    }
    return false;
}

unsafe fn chief_cabinet(s: *mut i8, w: f64, d: f64, h: f64, z: f64) -> *mut i8 {
    if z >= 36.0f64 {
        if contains(s, c"microwave".as_ptr().cast_mut()) {
            return c"cab-wall-microwave".as_ptr().cast_mut();
        }
        if contains(s, c"corner".as_ptr().cast_mut()) {
            return c"cab-wall-corner".as_ptr().cast_mut();
        }
        if contains(s, c"glass".as_ptr().cast_mut()) {
            return c"cab-wall-glass".as_ptr().cast_mut();
        }
        return if (matches(s, c"open|shelf".as_ptr().cast_mut()) as i32) != 0 {
            c"cab-wall-open".as_ptr().cast_mut()
        } else {
            c"cab-wall".as_ptr().cast_mut()
        };
    }
    if h >= 60.0f64 {
        if contains(s, c"oven".as_ptr().cast_mut()) {
            return c"cab-oven".as_ptr().cast_mut();
        }
        if matches(s, c"fridge|refrigerator".as_ptr().cast_mut()) {
            return c"cab-fridge".as_ptr().cast_mut();
        }
        return if (contains(s, c"linen".as_ptr().cast_mut()) as i32) != 0 {
            c"cab-linen".as_ptr().cast_mut()
        } else {
            c"cab-pantry".as_ptr().cast_mut()
        };
    }
    if matches(
        s,
        c"vanity|bathroom sink|oval sink|bathroom fixture"
            .as_ptr()
            .cast_mut(),
    ) {
        return if w >= 54.0f64 {
            c"cab-vanity-double".as_ptr().cast_mut()
        } else {
            c"cab-vanity".as_ptr().cast_mut()
        };
    }
    if (contains(s, c"island".as_ptr().cast_mut()) as i32) != 0 || (d >= 30.0f64 && w >= 48.0f64) {
        return c"cab-island".as_ptr().cast_mut();
    }
    if contains(s, c"sink".as_ptr().cast_mut()) {
        return c"cab-sink-base".as_ptr().cast_mut();
    }
    if contains(s, c"corner".as_ptr().cast_mut()) {
        return c"cab-corner-base".as_ptr().cast_mut();
    }
    if contains(s, c"drawer".as_ptr().cast_mut()) {
        return c"cab-drawer-base".as_ptr().cast_mut();
    }
    return if (contains(s, c"filler".as_ptr().cast_mut()) as i32) != 0 {
        c"cab-filler-base".as_ptr().cast_mut()
    } else {
        c"cab-base".as_ptr().cast_mut()
    };
}

static mut fixture_types: [Match; 50] = unsafe {
    [
        Match {
            pattern: c"floor register".as_ptr().cast_mut(),
            name: c"mep-floor-register".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"tub?shower".as_ptr().cast_mut(),
            name: c"fx-tub-alcove-60x30".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"fireplace|mantel|hearth".as_ptr().cast_mut(),
            name: c"fx-fireplace-zero-clearance".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"wood stove".as_ptr().cast_mut(),
            name: c"fx-wood-stove".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"refrigerator|fridge".as_ptr().cast_mut(),
            name: c"fx-fridge-french-36".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"wine|beverage".as_ptr().cast_mut(),
            name: c"fx-wine-cooler-24".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"dishwasher".as_ptr().cast_mut(),
            name: c"fx-dishwasher-24".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"microwave".as_ptr().cast_mut(),
            name: c"fx-microwave-otr-30".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"range hood|vent hood|hood".as_ptr().cast_mut(),
            name: c"fx-hood-wall-36".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"cooktop".as_ptr().cast_mut(),
            name: c"fx-cooktop-gas-36".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"wall oven|double oven".as_ptr().cast_mut(),
            name: c"fx-wall-oven-double-30".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"range|stove|oven".as_ptr().cast_mut(),
            name: c"fx-range-gas-36".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"washer*dryer|stacked".as_ptr().cast_mut(),
            name: c"fx-washer-dryer-stacked-27".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"washer|washing".as_ptr().cast_mut(),
            name: c"fx-washer-front-27".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"dryer".as_ptr().cast_mut(),
            name: c"fx-dryer-front-27".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"laundry sink|utility sink".as_ptr().cast_mut(),
            name: c"fx-laundry-sink-25".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"farmhouse|apron*sink".as_ptr().cast_mut(),
            name: c"fx-sink-farmhouse-33".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"pedestal*sink".as_ptr().cast_mut(),
            name: c"fx-sink-pedestal".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"toilet|water closet|~wc~".as_ptr().cast_mut(),
            name: c"fx-toilet-elongated".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bidet".as_ptr().cast_mut(),
            name: c"fx-bidet".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bathtub|garden tub|slipper|clawfoot|freestanding*tub|soaking|~tub~"
                .as_ptr()
                .cast_mut(),
            name: c"fx-tub-freestanding-66".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"shower".as_ptr().cast_mut(),
            name: c"fx-shower-walk-in-60x36".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"sink|lavatory".as_ptr().cast_mut(),
            name: c"fx-sink-undermount-bath".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"sectional".as_ptr().cast_mut(),
            name: c"furn-sectional".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"loveseat".as_ptr().cast_mut(),
            name: c"furn-loveseat".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"sofa|couch".as_ptr().cast_mut(),
            name: c"furn-sofa".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"recliner".as_ptr().cast_mut(),
            name: c"furn-recliner".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"office chair|desk chair|swivel".as_ptr().cast_mut(),
            name: c"furn-office-chair".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bar stool|counter stool|stool".as_ptr().cast_mut(),
            name: c"furn-counter-stool".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"armchair|chair".as_ptr().cast_mut(),
            name: c"furn-armchair".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"ottoman".as_ptr().cast_mut(),
            name: c"furn-ottoman".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"king*bed|queen*bed|~bed~|mattress".as_ptr().cast_mut(),
            name: c"furn-bed-queen".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"l-desk|l shaped desk|corner desk".as_ptr().cast_mut(),
            name: c"furn-l-desk".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"desk".as_ptr().cast_mut(),
            name: c"furn-desk".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"coffee table".as_ptr().cast_mut(),
            name: c"furn-coffee-table".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"end table|side table|nightstand".as_ptr().cast_mut(),
            name: c"furn-end-table".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"dining*table|table".as_ptr().cast_mut(),
            name: c"furn-console-table".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bookcase|bookshelf".as_ptr().cast_mut(),
            name: c"furn-bookcase".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"filing|file cabinet".as_ptr().cast_mut(),
            name: c"furn-filing-cabinet".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"shelf|shelving|closet rod|rack".as_ptr().cast_mut(),
            name: c"furn-shelving-unit".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"workbench".as_ptr().cast_mut(),
            name: c"furn-workbench".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"~tv~|television|monitor".as_ptr().cast_mut(),
            name: c"furn-tv-65".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"media|credenza|buffet|console".as_ptr().cast_mut(),
            name: c"furn-media-console".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"piano".as_ptr().cast_mut(),
            name: c"furn-piano".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"mirror".as_ptr().cast_mut(),
            name: c"furn-wall-mirror".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"rug|carpet".as_ptr().cast_mut(),
            name: c"furn-rug-5x8".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"grill|bbq".as_ptr().cast_mut(),
            name: c"furn-grill".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"hot tub|spa".as_ptr().cast_mut(),
            name: c"furn-hot-tub".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"plant|tree|ficus".as_ptr().cast_mut(),
            name: c"furn-plant-ficus".as_ptr().cast_mut(),
        },
        zeroed::<Match>(),
    ]
};
static mut electrical_types: [Match; 19] = unsafe {
    [
        Match {
            pattern: c"ceiling fan".as_ptr().cast_mut(),
            name: c"el-fan-light".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bath*fan|exhaust".as_ptr().cast_mut(),
            name: c"el-bath-fan".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"fan".as_ptr().cast_mut(),
            name: c"el-fan-light".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"recessed|can light|down light".as_ptr().cast_mut(),
            name: c"el-light-recessed-6".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"chandelier".as_ptr().cast_mut(),
            name: c"el-light-chandelier".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"pendant".as_ptr().cast_mut(),
            name: c"el-light-pendant".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"sconce".as_ptr().cast_mut(),
            name: c"el-light-sconce".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"vanity".as_ptr().cast_mut(),
            name: c"el-light-vanity".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"track".as_ptr().cast_mut(),
            name: c"el-light-track".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"flood|exterior".as_ptr().cast_mut(),
            name: c"el-light-flood".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"smoke".as_ptr().cast_mut(),
            name: c"el-smoke".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"thermostat".as_ptr().cast_mut(),
            name: c"el-thermostat".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"gfci|gfi".as_ptr().cast_mut(),
            name: c"el-outlet-gfci".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"220v|range|dryer".as_ptr().cast_mut(),
            name: c"el-outlet-dryer".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"duplex|outlet|receptacle".as_ptr().cast_mut(),
            name: c"el-outlet-duplex".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"dimmer".as_ptr().cast_mut(),
            name: c"el-switch-dimmer".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"3-way|3 way|three way".as_ptr().cast_mut(),
            name: c"el-switch-3way".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"switch".as_ptr().cast_mut(),
            name: c"el-switch".as_ptr().cast_mut(),
        },
        zeroed::<Match>(),
    ]
};
static mut import_room_types: [Match; 28] = unsafe {
    [
        Match {
            pattern: c"kitchen".as_ptr().cast_mut(),
            name: c"kitchen".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"pantry".as_ptr().cast_mut(),
            name: c"pantry".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"dining".as_ptr().cast_mut(),
            name: c"dining".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"nook|breakfast".as_ptr().cast_mut(),
            name: c"nook".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"master|primary|bedroom|~bed~|~br~".as_ptr().cast_mut(),
            name: c"bedroom".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bath|powder|toilet|~wc~|shower".as_ptr().cast_mut(),
            name: c"bath".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"closet|wardrobe|wic".as_ptr().cast_mut(),
            name: c"closet".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"laundry|utility".as_ptr().cast_mut(),
            name: c"laundry".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"mud room|mudroom".as_ptr().cast_mut(),
            name: c"mud-room".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"garage|carport".as_ptr().cast_mut(),
            name: c"garage".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"study".as_ptr().cast_mut(),
            name: c"study".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"office".as_ptr().cast_mut(),
            name: c"office".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"family".as_ptr().cast_mut(),
            name: c"family".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"great".as_ptr().cast_mut(),
            name: c"great-room".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"living".as_ptr().cast_mut(),
            name: c"living".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"foyer|entry|vestibule".as_ptr().cast_mut(),
            name: c"entry".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"hall|corridor".as_ptr().cast_mut(),
            name: c"hall".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"porch".as_ptr().cast_mut(),
            name: c"porch".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"patio".as_ptr().cast_mut(),
            name: c"patio".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"deck".as_ptr().cast_mut(),
            name: c"deck".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"basement|cellar".as_ptr().cast_mut(),
            name: c"basement".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"attic".as_ptr().cast_mut(),
            name: c"attic".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"bonus".as_ptr().cast_mut(),
            name: c"bonus".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"media|theater".as_ptr().cast_mut(),
            name: c"media".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"gym|exercise".as_ptr().cast_mut(),
            name: c"gym".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"den".as_ptr().cast_mut(),
            name: c"den".as_ptr().cast_mut(),
        },
        Match {
            pattern: c"storage|mech".as_ptr().cast_mut(),
            name: c"storage".as_ptr().cast_mut(),
        },
        zeroed::<Match>(),
    ]
};
unsafe fn box_item(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    {
        let mut s: Span = span(r, null_mut::<Record>());
        while s.lo < (*r).len {
            {
                {
                    let mut p: i32 = s.lo;
                    'cycle2: while p + 60 <= s.hi {
                        {
                            let pos: V = pair_at(r, p);
                            let dir: V = pair_at(r, p + 16);
                            let d: f64 = real_at(r, p + 32);
                            if !between(d, 0.5f64, 400.0f64)
                                || !within(pos, 50000.0f64)
                                || !(fabs(length(dir) - 1.0f64) < 0.0001f64)
                            {
                                {
                                    p += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut legacy: i32 = 0;
                                'cycle3: while legacy < 2 {
                                    {
                                        let hpos: i32 = p + (if legacy != 0 { 44 } else { 48 });
                                        if hpos + 16 > s.hi {
                                            {
                                                legacy += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let w: f64 = if legacy != 0 {
                                            ((u32(r, p + 40) as f64) / 16.0f64)
                                        } else {
                                            real_at(r, p + 40)
                                        };
                                        let h: f64 = real_at(r, hpos);
                                        let top: f64 = real_at(r, hpos + 8);
                                        if !between(w, 0.5f64, 500.0f64)
                                            || !between(h, 0.5f64, 300.0f64)
                                            || !between(top, h - 2.0f64, 400.0f64)
                                        {
                                            {
                                                legacy += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let z: f64 = fmax(0.0f64, top - h);
                                        let mut all: [i8; 2048] = [0; 2048];
                                        let name: *mut i8 = labels(r, 8, &raw mut all as *mut i8);
                                        let mut catalog: *mut i8 = if (*r).type_ == 15 {
                                            chief_cabinet(&raw mut all as *mut i8, w, d, h, z)
                                        } else {
                                            classify(
                                                &raw mut all as *mut i8,
                                                &raw mut fixture_types as *mut Match,
                                                c"shape-box".as_ptr().cast_mut(),
                                            )
                                        };
                                        if get(
                                            get(app.lib.data, c"items".as_ptr().cast_mut()),
                                            catalog,
                                        )
                                        .is_null()
                                        {
                                            catalog = c"shape-box".as_ptr().cast_mut();
                                        }
                                        let item: *mut Json = create(
                                            (*c).p,
                                            c"objects".as_ptr().cast_mut(),
                                            id((*floor0).level),
                                        );
                                        setstr(item, c"catalogId".as_ptr().cast_mut(), catalog);
                                        if !name.is_null() && (*r).type_ == 123 {
                                            setstr(item, c"label".as_ptr().cast_mut(), name);
                                        }
                                        setxy(
                                            item,
                                            sub(add(pos, mul(dir, d / 2.0f64)), (*c).shift),
                                        );
                                        setnum(
                                            item,
                                            c"rotation".as_ptr().cast_mut(),
                                            atan2(-dir.x, dir.y),
                                        );
                                        setnum(item, c"width".as_ptr().cast_mut(), w);
                                        setnum(item, c"depth".as_ptr().cast_mut(), d);
                                        setnum(item, c"height".as_ptr().cast_mut(), h);
                                        setnum(item, c"elevation".as_ptr().cast_mut(), z);
                                        return true;
                                    }
                                    legacy += 1;
                                }
                            }
                        }
                        p += 1;
                    }
                }
            }
            s = if !s.next.is_null() {
                span(r, s.next)
            } else {
                Span {
                    lo: (*r).len,
                    hi: 0,
                    next: null_mut::<Record>(),
                }
            };
        }
    }
    return false;
}

unsafe fn device_position(a: V) -> bool {
    return (within(a, 50000.0f64) as i32) != 0
        && (a.x == 0.0f64 || fabs(a.x) >= 1e-06f64)
        && (a.y == 0.0f64 || fabs(a.y) >= 1e-06f64)
        && (a.x != 0.0 || a.y != 0.0);
}

unsafe fn electrical(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let mut all: [i8; 2048] = [0; 2048];
    labels(r, 8, &raw mut all as *mut i8);
    if (*(&raw mut all as *mut i8)) == 0
        || (matches(
            &raw mut all as *mut i8,
            c"Construction Notes|Electrical Notes|Floor Plan Notes"
                .as_ptr()
                .cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let mut pos: V = zeroed::<V>();
    {
        let mut s: Span = span(r, null_mut::<Record>());
        'cycle1: while s.lo < (*r).len {
            {
                if ((*(*c).report).version == 2994u32
                    && s.lo <= 223
                    && s.hi >= 239
                    && (device_position(pair_at(r, 223)) as i32) != 0)
                {
                    pos = pair_at(r, 223);
                    break 'cycle1;
                }
                {
                    let mut i: i32 = s.lo + 140;
                    'cycle2: while i <= s.lo + 320 && i + 16 <= s.hi {
                        {
                            let q: V = pair_at(r, i);
                            if !device_position(q)
                                || (fabs(q.x) < 1.0f64 && fabs(q.y) < 1.0f64)
                                || !fraction(q.x, 16, 0.02f64)
                                || !fraction(q.y, 16, 0.02f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if q.x != 0.0 && q.y != 0.0 {
                                pos = q;
                                break 'cycle2;
                            }
                            if !device_position(pos) {
                                pos = q;
                            }
                        }
                        i += 1;
                    }
                }
                if device_position(pos) {
                    break 'cycle1;
                }
            }
            s = if !s.next.is_null() {
                span(r, s.next)
            } else {
                Span {
                    lo: (*r).len,
                    hi: 0,
                    next: null_mut::<Record>(),
                }
            };
        }
    }
    if !device_position(pos) {
        return false;
    }
    let catalog: *mut i8 = classify(
        &raw mut all as *mut i8,
        &raw mut electrical_types as *mut Match,
        c"el-light-flush".as_ptr().cast_mut(),
    );
    let def: *mut Json = get(get(app.lib.data, c"items".as_ptr().cast_mut()), catalog);
    let o: *mut Json = create((*c).p, c"objects".as_ptr().cast_mut(), id((*floor0).level));
    setstr(o, c"catalogId".as_ptr().cast_mut(), catalog);
    setxy(o, sub(pos, (*c).shift));
    setnum(o, c"rotation".as_ptr().cast_mut(), 0.0f64);
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        number(def, c"width".as_ptr().cast_mut(), 12.0f64),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        number(def, c"depth".as_ptr().cast_mut(), 12.0f64),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        number(def, c"height".as_ptr().cast_mut(), 6.0f64),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        if (matches(catalog, c"fan|light|smoke".as_ptr().cast_mut()) as i32) != 0 {
            fmax(
                0.0f64,
                (*floor0).height - num(o, c"height".as_ptr().cast_mut()),
            )
        } else {
            16.0f64
        },
    );
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoomInfo {
    pub name: *mut i8,
    pub center: V,
    pub height: f64,
}
unsafe fn room_info(r: *mut Record, x12: bool) -> RoomInfo {
    let mut info: RoomInfo = RoomInfo {
        center: V {
            x: f32::NAN as f64,
            y: f32::NAN as f64,
        },
        ..zeroed()
    };
    let mut name: *mut i8 = string_at(r, 50, 80u32);
    if name.is_null() {
        name = string_at(r, 85, 80u32);
    }
    {
        let mut i: i32 = 28;
        while name.is_null() && i < 148 && i + 5 < (*r).len {
            {
                name = string_at(r, i, 80u32);
                if !name.is_null() && (boilerplate(name) as i32) != 0 {
                    name = null_mut::<i8>();
                }
            }
            i += 1;
        }
    }
    let start: i32 = if !name.is_null() {
        ((((name as *mut u8).offset_from((*r).p) as usize) + strlen(name) + 1usize) as i32)
    } else {
        48
    };
    if !name.is_null() && !(strcmp(name, c"Default".as_ptr().cast_mut()) == 0) {
        info.name = name;
    }
    if ((x12 as i32) != 0
        && !name.is_null()
        && start + 19 <= (*r).len
        && (*(*r).p.offset((start + 18) as isize) as i32) <= 1)
    {
        let at0: i32 = start + 19 + (*(*r).p.offset((start + 18) as isize) as i32) * 16;
        if at0 + 192 <= (*r).len {
            if real_at(r, at0) < 0.0f64 && real_at(r, at0 + 8) < 0.0f64 {
                return zeroed::<RoomInfo>();
            }
            let q: V = pair_at(r, at0 + 32);
            if (between(real_at(r, at0 + 16), 0.001f64, 5000.0f64) as i32) != 0
                && (between(real_at(r, at0 + 24), 0.001f64, 5000.0f64) as i32) != 0
                && (within(q, 50000.0f64) as i32) != 0
            {
                info.center = q;
                let h: f64 = real_at(r, at0 + 184);
                if between(h, 36.0f64, 600.0f64) {
                    info.height = h;
                }
                return info;
            }
        }
    }
    {
        let mut i: i32 = start;
        'cycle2: while i <= start + 120 && i + 32 <= (*r).len {
            {
                let w: f64 = real_at(r, i);
                let d: f64 = real_at(r, i + 8);
                let q: V = pair_at(r, i + 16);
                if (between(w, 12.0f64, 5000.0f64) as i32) != 0
                    && (between(d, 12.0f64, 5000.0f64) as i32) != 0
                    && (within(q, 50000.0f64) as i32) != 0
                    && (fraction(w, 16, 0.05f64) as i32) != 0
                    && (fraction(d, 16, 0.05f64) as i32) != 0
                {
                    info.center = q;
                    break 'cycle2;
                }
            }
            i += 1;
        }
    }
    {
        let mut s: Span = span(r, null_mut::<Record>());
        while s.lo < (*r).len {
            {
                let mut i: i32 = s.lo + 120;
                while i + 8 <= s.hi {
                    {
                        let h: f64 = real_at(r, i);
                        if ((between(h, 84.0f64, 180.0f64) as i32) != 0
                            && (fraction(h, 8, 0.0001f64) as i32) != 0
                            && (fmod(h, 12.0f64) < 0.01f64
                                || fabs(fmod(h, 12.0f64) - 1.125f64) < 0.01f64))
                        {
                            info.height = h;
                            return info;
                        }
                    }
                    i += 1;
                }
            }
            s = if !s.next.is_null() {
                span(r, s.next)
            } else {
                Span {
                    lo: (*r).len,
                    hi: 0,
                    next: null_mut::<Record>(),
                }
            };
        }
    }
    return info;
}

unsafe fn note(c: *mut Chief, floor0: *mut Storey, pos: V, s: *mut i8, height: f64) {
    let mut lines: i32 = 1;
    {
        let mut p: *mut i8 = s;
        while (*p) != 0 {
            if (*p as i32) == 10 {
                lines += 1;
            }
            p = p.add(1);
        }
    }
    let size: f64 = if height != 0.0 {
        clamp(height / (1.5f64 * (lines as f64)), 1.0f64, 48.0f64)
    } else {
        8.0f64
    };
    let o: *mut Json = create(
        (*c).p,
        c"annotations".as_ptr().cast_mut(),
        id((*floor0).level),
    );
    setstr(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut());
    setstr(o, c"text".as_ptr().cast_mut(), s);
    setstr(
        o,
        c"align".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    );
    setnum(o, c"size".as_ptr().cast_mut(), size);
    setpt(
        o,
        c"at".as_ptr().cast_mut(),
        sub(
            pos,
            v(
                0.0f64,
                (if height != 0.0 {
                    height
                } else {
                    (size * (lines as f64))
                }) / 2.0f64,
            ),
        ),
    );
}

unsafe fn rich_text(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let pos: V = pair_at(r, 50);
    let h: f64 = real_at(r, 82);
    if !within(pos, 100000.0f64)
        || !between(h, 0.001f64, 5000.0f64)
        || !between(real_at(r, 90), 0.001f64, 5000.0f64)
    {
        return false;
    }
    let mut text0: [u16; 8194] = [0; 8194];
    let mut n: i32 = 0;
    {
        let mut part: *mut Record = (*r).first;
        'cycle1: while !part.is_null() {
            {
                if (*part).type_ != 329 && (*part).type_ != 330 {
                    {
                        part = (*part).next;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 12;
                    'cycle2: while i + 8 <= (*part).len {
                        {
                            if u32(part, i - 4) != 1u32 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let len: u32 = u32(part, i);
                            if (len == 0u32
                                || len > 4096u32
                                || i + 4 + 4 * (len as i32) > (*part).len
                                || ((n + 1) as u32) + 2u32 * len
                                    >= (((size_of::<[u16; 8194]>() / size_of::<u16>()) as i32)
                                        as u32))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let before: i32 = n;
                            if n != 0 {
                                (*(&raw mut text0 as *mut u16).offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = 10u16;
                            }
                            {
                                let mut j: u32 = 1u32;
                                'cycle3: while j <= len {
                                    {
                                        let mut cp: u32 = u32(part, i + (j as i32) * 4);
                                        if cp < 32u32
                                            || cp > 1114111u32
                                            || (cp >= 55296u32 && cp <= 57343u32)
                                        {
                                            n = before;
                                            break 'cycle3;
                                        }
                                        if cp > 65535u32 {
                                            cp -= 65536u32;
                                            (*(&raw mut text0 as *mut u16).offset({
                                                let place = &raw mut n;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = (55296u32 + (cp >> 10)) as u16;
                                            cp = 56320u32 + (cp & 1023u32);
                                        }
                                        (*(&raw mut text0 as *mut u16).offset({
                                            let place = &raw mut n;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) = cp as u16;
                                    }
                                    j += 1;
                                }
                            }
                            if n > before {
                                i += 4 * (len as i32) + 3;
                            }
                        }
                        i += 1;
                    }
                }
            }
            part = (*part).next;
        }
    }
    if n == 0 {
        return false;
    }
    (*(&raw mut text0 as *mut u16).offset(n as isize)) = 0u16;
    let mut buf: [i8; 32768] = [0; 32768];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut text0 as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        (size_of::<[i8; 32768]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        return false;
    }
    note(c, floor0, sub(pos, (*c).shift), &raw mut buf as *mut i8, h);
    return true;
}

unsafe fn dimension(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let n: u32 = u32(r, 442);
    if (n < 2u32 || n > 1024u32 || (*r).len < 446 + 120 * (n as i32)) {
        return false;
    }
    let axis: V = pair_at(r, 359);
    let start: V = pair_at(r, 383);
    let len: f64 = length(axis);
    if !between(len, 0.001f64, 100000.0f64) {
        return false;
    }
    let dir: V = unit(axis);
    let mut points: [V; 1024] = [zeroed::<V>(); 1024];
    let mut prev: f64 = -1i32 as f64;
    {
        let mut i: u32 = 0u32;
        while i < n {
            {
                let mut p: i32 = 446 + (i as i32) * 126;
                if i == n - 1u32 {
                    let mut adjust: [i32; 3] = [0, 2, 6];
                    let mut j: i32 = 0;
                    {
                        j = 0;
                        'cycle2: while j < 3 {
                            if (fabs(
                                real_at(r, p - (*(&raw mut adjust as *mut i32).offset(j as isize)))
                                    - len,
                            ) < 0.001f64)
                            {
                                p -= *(&raw mut adjust as *mut i32).offset(j as isize);
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                    if j == 3 {
                        return false;
                    }
                }
                let s: f64 = real_at(r, p);
                let d: f64 = real_at(r, p + 8);
                if !between(s, -0.001f64, len + 0.001f64)
                    || !(s > prev)
                    || !(fabs(d) <= 100000.0f64)
                {
                    return false;
                }
                (*(&raw mut points as *mut V).offset(i as isize)) =
                    sub(add(start, add(mul(dir, s), mul(perp(dir), d))), (*c).shift);
                if !within(
                    *(&raw mut points as *mut V).offset(i as isize),
                    10000000.0f64,
                ) {
                    return false;
                }
                prev = s;
            }
            i += 1;
        }
    }
    (*c).vertices += n as i32;
    if (*c).vertices > MAX_VERTICES {
        return false;
    }
    let o: *mut Json = create(
        (*c).p,
        c"dimensions".as_ptr().cast_mut(),
        id((*floor0).level),
    );
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        c"linear".as_ptr().cast_mut(),
    );
    setstr(
        o,
        c"tool".as_ptr().cast_mut(),
        c"manual".as_ptr().cast_mut(),
    );
    setnum(o, c"dir".as_ptr().cast_mut(), atan2(dir.y, dir.x));
    setnum(o, c"offset".as_ptr().cast_mut(), -real_at(r, 454));
    setpt(
        o,
        c"a".as_ptr().cast_mut(),
        *(&raw mut points as *mut V).offset(0isize),
    );
    setpt(
        o,
        c"b".as_ptr().cast_mut(),
        *(&raw mut points as *mut V).offset((n - 1u32) as isize),
    );
    let mid: *mut Json = put(o, c"mid".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: u32 = 1u32;
        while i < n - 1u32 {
            push(mid, point(*(&raw mut points as *mut V).offset(i as isize)));
            i += 1;
        }
    }
    return true;
}

unsafe fn big_word(p: *mut u8) -> u32 {
    return (((*p.offset(0isize) as u32) << 8) | (*p.offset(1isize) as u32));
}

unsafe fn chief_picture(c: *mut Chief, r: *mut Record, pts: *mut Json) -> *mut Json {
    if (*r).len < 242 || count(get((*c).p, c"textures".as_ptr().cast_mut())) >= 256 {
        return null_mut::<Json>();
    }
    let len: u32 = u32(r, 226);
    if (len < 12u32
        || len > ((8 * 1024 * 1024) as u32) - (*c).image_bytes
        || len > ((*r).len as u32) - 230u32)
    {
        return null_mut::<Json>();
    }
    let jpeg: *mut u8 = (*r).p.offset(230isize);
    if big_word(jpeg) != 65496u32 || big_word(jpeg.offset(len as isize).offset(-2isize)) != 65497u32
    {
        return null_mut::<Json>();
    }
    {
        let mut pos: u32 = 2u32;
        while (pos + 9u32 < len && (*jpeg.offset(pos as isize) as i32) == 255) {
            let marker: u32 = *jpeg.offset((pos + 1u32) as isize) as u32;
            let size: u32 = big_word(jpeg.offset(pos as isize).offset(2isize));
            if size < 2u32 || pos + 2u32 + size > len {
                return null_mut::<Json>();
            }
            if (marker == 192u32 || marker == 194u32) && size >= 8u32 {
                let pixels: u32 = big_word(jpeg.offset(pos as isize).offset(5isize))
                    * big_word(jpeg.offset(pos as isize).offset(7isize));
                if pixels == 0 || pixels > 16000000u32 {
                    return null_mut::<Json>();
                }
                let picture: *mut Json = node(OBJECT);
                if !set_picture_bytes(picture, jpeg, len, true) {
                    drop(picture);
                    return null_mut::<Json>();
                }
                let textures: *mut Json = ensure((*c).p, c"textures".as_ptr().cast_mut(), ARRAY);
                let mut code: [i8; 64] = [0; 64];
                let mut label: [i8; 80] = [0; 80];
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"chief-image-%d".as_ptr().cast_mut(),
                    count(textures) + 1,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 80]>(),
                    c"Imported picture %d".as_ptr().cast_mut(),
                    count(textures) + 1,
                );
                setstr(picture, c"id".as_ptr().cast_mut(), &raw mut code as *mut i8);
                setstr(
                    picture,
                    c"name".as_ptr().cast_mut(),
                    &raw mut label as *mut i8,
                );
                setnum(
                    picture,
                    c"width".as_ptr().cast_mut(),
                    dist(xy(at(pts, 0)), xy(at(pts, 1))),
                );
                setnum(
                    picture,
                    c"height".as_ptr().cast_mut(),
                    dist(xy(at(pts, 0)), xy(at(pts, 3))),
                );
                (*c).image_bytes += len;
                return push(textures, picture);
            }
            pos += 2u32 + size;
        }
    }
    return null_mut::<Json>();
}

unsafe fn cad(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let closed: bool = (*r).type_ == 52 || (*r).type_ == 33 || (*r).type_ == 75;
    let pts: *mut Json = node(ARRAY);
    'to_invalid: {
        if (*r).type_ == 67 {
            let q: V = pair_at(r, 95);
            if !within(q, 100000.0f64) {
                break 'to_invalid;
            }
            push(pts, point(sub(q, (*c).shift)));
        } else if (*r).type_ == 33 || (*r).type_ == 75 {
            let mut pos: V = zeroed::<V>();
            let mut dir: V = zeroed::<V>();
            let mut q: [V; 4] = [zeroed::<V>(); 4];
            let mut h: f64 = 0.0;
            let w: f64 = real_at(r, 90);
            if !segment(r, 50, &raw mut pos, &raw mut dir, &raw mut h)
                || !within(pos, 100000.0f64)
                || h <= 0.0f64
                || !between(w, 0.001f64, 100000.0f64)
            {
                break 'to_invalid;
            }
            footprint(
                sub(pos, (*c).shift),
                atan2(-dir.x, dir.y),
                w,
                h,
                &raw mut q as *mut V,
            );
            {
                let mut i: i32 = 0;
                while i < 4 {
                    push(pts, point(*(&raw mut q as *mut V).offset(i as isize)));
                    i += 1;
                }
            }
        } else {
            let n: u32 = if (*r).type_ == 31 { 1u32 } else { u32(r, 272) };
            if (n < 1u32 || n > 8192u32 || 276 + 84 * (n as i32) > (*r).len) {
                break 'to_invalid;
            }
            let mut start: i32 = 276;
            let mut last: V = zeroed::<V>();
            let mut style: *mut Record = (*r).first;
            {
                let mut i: u32 = 0u32;
                while i < n {
                    {
                        if start + 84 > (*r).len || ((*r).type_ != 31 && word_at(r, start) != 31u32)
                        {
                            break 'to_invalid;
                        }
                        let pos: i32 = if !style.is_null() && (*style).type_ == 131 {
                            (offset(r, style) + (*style).len + 25)
                        } else {
                            (start + 44)
                        };
                        let mut p: V = zeroed::<V>();
                        let mut u: V = zeroed::<V>();
                        let mut len: f64 = 0.0;
                        if !segment(r, pos, &raw mut p, &raw mut u, &raw mut len)
                            || len <= 0.0f64
                            || (i != 0 && dist(p, last) > 0.01f64)
                        {
                            break 'to_invalid;
                        }
                        push(pts, point(sub(p, (*c).shift)));
                        last = add(p, mul(u, len));
                        if i + 1u32 < n {
                            if !style.is_null() {
                                start = pos + 47;
                            } else {
                                let mut stride: i32 = 135;
                                'cycle3: while stride <= 183 {
                                    if (start + stride + 24 <= (*r).len
                                        && word_at(r, start + stride) == 31u32
                                        && (*(*r).p.offset((start + stride + 23) as isize) as i32)
                                            == 254)
                                    {
                                        break 'cycle3;
                                    }
                                    stride += 16;
                                }
                                if stride > 183 {
                                    break 'to_invalid;
                                }
                                start += stride;
                            }
                            if !style.is_null() {
                                style = (*style).next;
                            }
                        }
                    }
                    i += 1;
                }
            }
            if closed {
                if count(pts) < 3 || dist(sub(last, (*c).shift), xy(at(pts, 0))) > 0.01f64 {
                    break 'to_invalid;
                }
            } else {
                push(pts, point(sub(last, (*c).shift)));
            }
        }
        (*c).vertices += count(pts);
        if (*c).vertices > MAX_VERTICES {
            break 'to_invalid;
        }
        let mut pic: *mut Json = null_mut::<Json>();
        if (*r).type_ == 75
            && ({
                let value = chief_picture(c, r, pts);
                pic = value;
                value
            })
            .is_null()
        {
            break 'to_invalid;
        }
        let o: *mut Json = create(
            (*c).p,
            c"cadShapes".as_ptr().cast_mut(),
            id((*floor0).level),
        );
        if !pic.is_null() {
            setstr(o, c"imageId".as_ptr().cast_mut(), id(pic));
            setbool(o, c"box".as_ptr().cast_mut(), true);
        }
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            if count(pts) == 1 {
                c"point".as_ptr().cast_mut()
            } else {
                (if count(pts) == 2 {
                    c"line".as_ptr().cast_mut()
                } else {
                    c"polyline".as_ptr().cast_mut()
                })
            },
        );
        setbool(o, c"closed".as_ptr().cast_mut(), closed);
        put(o, c"pts".as_ptr().cast_mut(), pts);
        if (*r).type_ == 48 && !(*r).first.is_null() {
            setstr(
                o,
                c"arrowEnd".as_ptr().cast_mut(),
                c"arrow".as_ptr().cast_mut(),
            );
        }
        return true;
    }
    drop(pts);
    return false;
}

/* Inline segments are separate closed rings. A gap invalidates the profile. */

unsafe fn outlines(c: *mut Chief, r: *mut Record, end: i32) -> *mut Json {
    let rings: *mut Json = node(ARRAY);
    let mut ring: *mut Json = null_mut::<Json>();
    let mut child: *mut Record = (*r).first;
    let mut left: i32 = 0;
    let mut last: V = zeroed::<V>();
    'to_invalid: {
        {
            let mut i: i32 = 12;
            'cycle1: while i + 84 <= end {
                {
                    if word_at(r, i) != 31u32 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    while !child.is_null() && offset(r, child) + (*child).len <= i {
                        child = (*child).next;
                    }
                    if !child.is_null() && offset(r, child) <= i {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let pos: i32 = if !child.is_null()
                        && (*child).type_ == 131
                        && offset(r, child) == i + 19
                    {
                        (offset(r, child) + (*child).len + 25)
                    } else {
                        (i + (if (*(*r).p.offset((i + 18) as isize) as i32) == 1
                            && u32(r, i + 19) == 1u32
                        {
                            56
                        } else {
                            44
                        }))
                    };
                    let mut q: V = zeroed::<V>();
                    let mut d: V = zeroed::<V>();
                    let mut len: f64 = 0.0;
                    if pos + 40 > end
                        || (*(*r).p.offset((pos - 21) as isize) as i32) != 254
                        || !segment(r, pos, &raw mut q, &raw mut d, &raw mut len)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if left == 0 {
                        let n: u32 = u32(r, i - 4);
                        if n < 3u32 || n > 8192u32 {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        left = n as i32;
                        ring = push(rings, node(ARRAY));
                    } else if dist(last, q) > 0.01f64 {
                        break 'to_invalid;
                    }
                    last = add(q, mul(d, len));
                    if {
                        let place = &raw mut (*c).vertices;
                        *place += 1;
                        *place
                    } > MAX_VERTICES
                    {
                        break 'to_invalid;
                    }
                    if len > 0.001f64 {
                        push(ring, point(sub(q, (*c).shift)));
                    }
                    if {
                        let place = &raw mut left;
                        *place -= 1;
                        *place
                    } == 0
                        && (count(ring) < 3
                            || dist(sub(last, (*c).shift), xy(at(ring, 0))) > 0.01f64)
                    {
                        break 'to_invalid;
                    }
                    i = pos + 39;
                }
                i += 1;
            }
        }
        if left == 0 && count(rings) != 0 {
            return rings;
        }
    }
    drop(rings);
    return null_mut::<Json>();
}

unsafe fn roof(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let newer: bool = (*(*c).report).version >= 3500u32;
    let mut stop: i32 = (*r).len;
    let delta: i32 = if (newer as i32) != 0 { 76 } else { 68 };
    {
        let mut part: *mut Record = (*r).first;
        'cycle1: while !part.is_null() {
            if (*part).type_ == 50 || (*part).type_ == 93 {
                stop = offset(r, part);
                break 'cycle1;
            }
            part = (*part).next;
        }
    }
    {
        let mut pos: i32 = stop - delta - 8;
        'cycle2: while pos >= 33 && pos >= stop - 1024 {
            {
                if (*(*r).p.offset((pos - 21) as isize) as i32) != 254
                    || u32(r, pos - 20) != 4294967295u32
                    || !between(u32(r, pos + 64) as f64, 1.0f64, 2.0f64)
                {
                    {
                        pos -= 1;
                        continue 'cycle2;
                    }
                }
                let mut a: V = zeroed::<V>();
                let mut dir: V = zeroed::<V>();
                let mut len: f64 = 0.0;
                let angle: f64 = real_at(r, pos + delta);
                if !segment(r, pos, &raw mut a, &raw mut dir, &raw mut len)
                    || len < 0.01f64
                    || !between(angle, 0.0f64, atan(4.0f64))
                {
                    {
                        pos -= 1;
                        continue 'cycle2;
                    }
                }
                let pitch: f64 = round(tan(angle) * 12000000.0f64) / 1000000.0f64;
                if floor0.is_null() {
                    (*c).pitch = pitch;
                    return true;
                }
                let mut h: f64 = real_at(r, pos + 56)
                    + (if (newer as i32) != 0 {
                        real_at(r, pos + 68)
                    } else {
                        0.0f64
                    });
                if !(fabs(h) <= 100000.0f64) {
                    return false;
                }
                let rings: *mut Json = outlines(c, r, pos - 25);
                let outer: *mut Json = at(rings, 0);
                let mut area: f64 = 0.0f64;
                {
                    let mut i: i32 = 0;
                    while i < count(outer) {
                        area += cross(xy(at(outer, i)), xy(at(outer, (i + 1) % count(outer))));
                        i += 1;
                    }
                }
                if fabs(area) <= 0.02f64 {
                    drop(rings);
                    return false;
                }
                if !(*c).bounds.is_null() {
                    {
                        let mut i: i32 = 0;
                        while i < count(outer) {
                            include((*c).bounds, xy(at(outer, i)));
                            i += 1;
                        }
                    }
                    drop(rings);
                    return true;
                }
                if area < 0.0f64 {
                    {
                        let mut k: i32 = 0;
                        while k < count(outer) / 2 {
                            {
                                let z: i32 = count(outer) - k - 1;
                                let tmp: *mut Json = *(*outer).child.offset(k as isize);
                                (*(*outer).child.offset(k as isize)) =
                                    *(*outer).child.offset(z as isize);
                                (*(*outer).child.offset(z as isize)) = tmp;
                            }
                            k += 1;
                        }
                    }
                }
                let o: *mut Json = create(
                    (*c).p,
                    c"roofPlanes".as_ptr().cast_mut(),
                    id((*floor0).level),
                );
                let s: *mut Json = settings((*c).p);
                put(o, c"outline".as_ptr().cast_mut(), copy(outer));
                remove_at(rings, 0);
                if count(rings) != 0 {
                    put(o, c"cutouts".as_ptr().cast_mut(), rings);
                } else {
                    drop(rings);
                }
                a = sub(a, (*c).shift);
                setpt(o, c"baseA".as_ptr().cast_mut(), a);
                setpt(o, c"baseB".as_ptr().cast_mut(), add(a, mul(dir, len)));
                setpt(o, c"up".as_ptr().cast_mut(), perp(dir));
                if (fpclassify(2, 1, -1i32, -2i32, 0, (*floor0).z as f64) <= 0) {
                    h += num((*floor0).level, c"elevation".as_ptr().cast_mut()) - (*floor0).z;
                }
                setnum(o, c"baseHeight".as_ptr().cast_mut(), h);
                setnum(o, c"pitch".as_ptr().cast_mut(), pitch);
                setnum(
                    o,
                    c"thickness".as_ptr().cast_mut(),
                    number(s, c"roofThickness".as_ptr().cast_mut(), 8.0f64)
                        * hypot(1.0f64, pitch / 12.0f64),
                );
                setnum(
                    o,
                    c"rafterDepth".as_ptr().cast_mut(),
                    number(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
                );
                setstr(
                    o,
                    c"framing".as_ptr().cast_mut(),
                    c"rafters".as_ptr().cast_mut(),
                );
                setbool(o, c"auto".as_ptr().cast_mut(), false);
                setstr(
                    o,
                    c"material".as_ptr().cast_mut(),
                    text(
                        s,
                        if pitch < 2.0f64 {
                            c"lowSlopeMaterial".as_ptr().cast_mut()
                        } else {
                            c"roofMaterial".as_ptr().cast_mut()
                        },
                    ),
                );
                return true;
            }
            pos -= 1;
        }
    }
    return false;
}

unsafe fn stair(
    c: *mut Chief,
    floor0: *mut Storey,
    pos: V,
    dir: V,
    width: f64,
    rise: f64,
    landing: bool,
) -> *mut Json {
    let o: *mut Json = create((*c).p, c"stairs".as_ptr().cast_mut(), id((*floor0).level));
    setstr(
        o,
        c"type".as_ptr().cast_mut(),
        if (landing as i32) != 0 {
            c"landing".as_ptr().cast_mut()
        } else {
            c"straight".as_ptr().cast_mut()
        },
    );
    setnum(o, c"tread".as_ptr().cast_mut(), 0.0f64);
    setnum(
        o,
        c"nosing".as_ptr().cast_mut(),
        (if (landing as i32) != 0 { 0 } else { 1 }) as f64,
    );
    setbool(o, c"railLeft".as_ptr().cast_mut(), !landing);
    setbool(o, c"railRight".as_ptr().cast_mut(), !landing);
    setstr(
        o,
        c"railStyle".as_ptr().cast_mut(),
        c"balusters".as_ptr().cast_mut(),
    );
    setnum(o, c"railHeight".as_ptr().cast_mut(), 36.0f64);
    setstr(
        o,
        c"stringers".as_ptr().cast_mut(),
        c"closed".as_ptr().cast_mut(),
    );
    setxy(o, pos);
    setnum(o, c"rotation".as_ptr().cast_mut(), atan2(dir.x, -dir.y));
    setnum(o, c"width".as_ptr().cast_mut(), width);
    setnum(o, c"rise".as_ptr().cast_mut(), rise);
    return o;
}

unsafe fn landing(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let h: f64 = real_at(r, (*r).len - 26);
    if !between(h, 1.0f64, 600.0f64) {
        return false;
    }
    let rings: *mut Json = outlines(c, r, offset(r, child_of(r, 93)));
    let q: *mut Json = at(rings, 0);
    if count(q) != 4 {
        drop(rings);
        return false;
    }
    let a: V = xy(at(q, 0));
    let b: V = xy(at(q, 1));
    let d: V = xy(at(q, 2));
    let e: V = xy(at(q, 3));
    drop(rings);
    let w: f64 = dist(a, b);
    let len: f64 = dist(a, e);
    if !between(w, 12.0f64, 240.0f64)
        || !between(len, 12.0f64, 1200.0f64)
        || fabs(w - dist(d, e)) > 0.01f64
        || fabs(len - dist(b, d)) > 0.01f64
        || fabs(dist(a, d) - dist(b, e)) > 0.01f64
    {
        return false;
    }
    if !(*c).bounds.is_null() {
        include((*c).bounds, mul(add(a, d), 0.5f64));
        return true;
    }
    let o: *mut Json = stair(
        c,
        floor0,
        mul(add(a, d), 0.5f64),
        unit(sub(e, a)),
        w,
        h,
        true,
    );
    setnum(o, c"length".as_ptr().cast_mut(), len);
    return true;
}

unsafe fn flight(c: *mut Chief, floor0: *mut Storey, r: *mut Record) -> bool {
    let mut steps: i32 = 0;
    let mut a: V = zeroed::<V>();
    let mut dir: V = zeroed::<V>();
    let mut run: f64 = 0.0f64;
    {
        let mut s: Span = span(r, null_mut::<Record>());
        'cycle1: while s.lo < (*r).len {
            {
                if s.lo > 65536 {
                    break 'cycle1;
                }
                {
                    let mut i: i32 = s.lo + 25;
                    'cycle2: while i + 47 <= s.hi && i + 47 <= 65536 {
                        {
                            if (*(*r).p.offset((i - 21) as isize) as i32) != 254
                                || (*(*r).p.offset((i + 40) as isize) as i32) != 1
                                || u32(r, i + 41) != 4u32
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let n: i32 = word_at(r, i + 45) as i32;
                            let mut p: V = zeroed::<V>();
                            let mut u: V = zeroed::<V>();
                            let mut len: f64 = 0.0;
                            if (n < 1
                                || n > 79
                                || !segment(r, i, &raw mut p, &raw mut u, &raw mut len)
                                || !between(len, (4 * n) as f64, (30 * n) as f64))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if steps == 0 {
                                a = p;
                                dir = u;
                            } else if dist(p, add(a, mul(dir, run))) > 0.01f64
                                || dist(u, dir) > 1e-05f64
                            {
                                return false;
                            }
                            steps += n;
                            run += len;
                            i += 46;
                        }
                        i += 1;
                    }
                }
            }
            s = if !s.next.is_null() {
                span(r, s.next)
            } else {
                Span {
                    lo: (*r).len,
                    hi: 0,
                    next: null_mut::<Record>(),
                }
            };
        }
    }
    if steps == 0 || steps > 79 {
        return false;
    }
    {
        let mut s: Span = span(r, null_mut::<Record>());
        'cycle3: while s.lo < (*r).len {
            {
                if s.lo < 100 {
                    {
                        s = if !s.next.is_null() {
                            span(r, s.next)
                        } else {
                            Span {
                                lo: (*r).len,
                                hi: 0,
                                next: null_mut::<Record>(),
                            }
                        };
                        continue 'cycle3;
                    }
                }
                {
                    let mut p: i32 = s.lo + 4;
                    while p <= s.lo + 17 {
                        {
                            let mut delta: i32 = 149;
                            'cycle5: while delta <= 150 {
                                {
                                    let at0: i32 = p + delta;
                                    if at0 + 26 > s.hi || word_at(r, at0) != (steps as u32) {
                                        {
                                            delta += 1;
                                            continue 'cycle5;
                                        }
                                    }
                                    let w: f64 = real_at(r, p);
                                    let top: f64 = real_at(r, p + 8);
                                    let mut bottom: f64 = real_at(r, p + 16);
                                    let riser: f64 = real_at(r, at0 + 2);
                                    if (!between(w, 12.0f64, 240.0f64)
                                        || !between(riser, 1.0f64, 20.0f64)
                                        || ((steps + 1) as f64) * riser > 600.0f64
                                        || !(fabs(bottom) <= 100000.0f64)
                                        || !(fabs(run - real_at(r, at0 - 8) * (steps as f64))
                                            < 0.01f64)
                                        || !(fabs(top - bottom - (steps as f64) * riser) < 0.01f64))
                                    {
                                        {
                                            delta += 1;
                                            continue 'cycle5;
                                        }
                                    }
                                    if !(*c).bounds.is_null() {
                                        include((*c).bounds, a);
                                        return true;
                                    }
                                    let o: *mut Json = stair(
                                        c,
                                        floor0,
                                        sub(a, (*c).shift),
                                        dir,
                                        w,
                                        riser * ((steps + 1) as f64),
                                        false,
                                    );
                                    setnum(o, c"risers".as_ptr().cast_mut(), (steps + 1) as f64);
                                    setnum(o, c"tread".as_ptr().cast_mut(), run / (steps as f64));
                                    if (fpclassify(2, 1, -1i32, -2i32, 0, (*floor0).z as f64) <= 0)
                                    {
                                        bottom +=
                                            num((*floor0).level, c"elevation".as_ptr().cast_mut())
                                                - (*floor0).z;
                                    }
                                    setnum(o, c"bottom".as_ptr().cast_mut(), bottom);
                                    return true;
                                }
                                delta += 1;
                            }
                        }
                        p += 13;
                    }
                }
            }
            s = if !s.next.is_null() {
                span(r, s.next)
            } else {
                Span {
                    lo: (*r).len,
                    hi: 0,
                    next: null_mut::<Record>(),
                }
            };
        }
    }
    return false;
}

unsafe fn collect_floors(c: *mut Chief, file: *mut Record) -> bool {
    let x12: bool = (*(*c).report).version == 2994u32;
    let mut limits: Bounds = zeroed::<Bounds>();
    (*c).bounds = &raw mut limits;
    {
        let mut fl: *mut Record = (*file).first;
        'cycle1: while !fl.is_null() {
            {
                if ((*fl).type_ == 50
                    && !(fpclassify(2, 1, -1i32, -2i32, 0, (*c).pitch as f64) <= 0))
                {
                    roof(c, null_mut::<Storey>(), fl);
                }
                if (*fl).type_ != 30 {
                    {
                        fl = (*fl).next;
                        continue 'cycle1;
                    }
                }
                let mut floor0: Storey = Storey {
                    record: fl,
                    z: f32::NAN as f64,
                    begin: (*c).nwalls,
                    ..zeroed()
                };
                let header: i32 = if (x12 as i32) != 0 {
                    295
                } else {
                    (if (*(*c).report).version == 3589u32 {
                        477
                    } else {
                        0
                    })
                };
                if header != 0 && offset(fl, (*fl).first) >= header + 17 {
                    let z: f64 = real_at(fl, header);
                    let h: f64 = real_at(fl, header + 9);
                    if fabs(z) <= 100000.0f64 {
                        floor0.z = z;
                    }
                    if between(h, 36.0f64, 600.0f64) {
                        floor0.height = h;
                    }
                }
                let mut populated: bool = false;
                let mut heights: [i32; 4801] = [0; 4801];
                let mut best: i32 = 0;
                {
                    let mut r: *mut Record = (*fl).first;
                    'cycle2: while !r.is_null() {
                        {
                            if {
                                let place = &raw mut (*c).items;
                                *place += 1;
                                *place
                            } > MAX_ITEMS
                            {
                                return false;
                            }
                            if (*r).type_ == 6 {
                                let line: *mut Record = child_of(r, 31);
                                let mut w: Wall = Wall {
                                    record: r,
                                    ..zeroed()
                                };
                                if line.is_null()
                                    || !segment(
                                        line,
                                        50,
                                        &raw mut w.start,
                                        &raw mut w.dir,
                                        &raw mut w.len,
                                    )
                                    || w.len < 1.0f64
                                {
                                    skipped(c, (*r).type_);
                                    {
                                        r = (*r).next;
                                        continue 'cycle2;
                                    }
                                }
                                if (*c).nwalls >= MAX_WALLS {
                                    return false;
                                }
                                w.a = w.start;
                                w.b = add(w.start, mul(w.dir, w.len));
                                w.type_ = wall_type(c, r, line);
                                include(&raw mut limits, w.a);
                                include(&raw mut limits, w.b);
                                (*(*c).walls.offset({
                                    let place = &raw mut (*c).nwalls;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = w;
                                populated = true;
                            } else if (*r).type_ == 23 {
                                let h: i32 = round(8.0f64 * room_info(r, x12).height) as i32;
                                if (h > 0
                                    && h < ((size_of::<[i32; 4801]>() / size_of::<i32>()) as i32)
                                    && {
                                        let place =
                                            (&raw mut heights as *mut i32).offset(h as isize);
                                        *place += 1;
                                        *place
                                    } > (*(&raw mut heights as *mut i32).offset(best as isize)))
                                {
                                    best = h;
                                }
                            } else if (*r).type_ == 46 || (*r).type_ == 47 || (*r).type_ == 50 {
                                let ok: bool = (if (*r).type_ == 46 {
                                    (flight(c, &raw mut floor0, r) as i32)
                                } else {
                                    (if (*r).type_ == 47 {
                                        (landing(c, &raw mut floor0, r) as i32)
                                    } else {
                                        (roof(c, &raw mut floor0, r) as i32)
                                    })
                                }) != 0;
                                if (*c).vertices > MAX_VERTICES {
                                    return false;
                                }
                                if ok {
                                    populated = true;
                                } else {
                                    skipped(c, (*r).type_);
                                    (*r).type_ = -1i32;
                                }
                            } else if (*r).type_ == 15
                                || (*r).type_ == 123
                                || (*r).type_ == 21
                                || (*r).type_ == 25
                                || ((x12 as i32) != 0
                                    && ((*r).type_ == 24
                                        || (*r).type_ == 31
                                        || (*r).type_ == 33
                                        || (*r).type_ == 48
                                        || (*r).type_ == 52
                                        || (*r).type_ == 67
                                        || (*r).type_ == 75
                                        || (*r).type_ == 320))
                            {
                                populated = true;
                            }
                        }
                        r = (*r).next;
                    }
                }
                if !populated {
                    {
                        fl = (*fl).next;
                        continue 'cycle1;
                    }
                }
                if ((*c).nfloors >= ((size_of::<[Storey; 256]>() / size_of::<Storey>()) as i32)) {
                    return false;
                }
                floor0.end = (*c).nwalls;
                if floor0.height == 0.0 {
                    floor0.height = if best != 0 {
                        ((best as f64) / 8.0f64)
                    } else {
                        108.0f64
                    };
                }
                (*(&raw mut (*c).floors as *mut Storey).offset({
                    let place = &raw mut (*c).nfloors;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = floor0;
            }
            fl = (*fl).next;
        }
    }
    (*c).bounds = null_mut::<Bounds>();
    (*c).vertices = 0;
    if (*c).nfloors == 0 {
        (*(*c).report).error = if (*(*c).report).skipped != 0 {
            wide_ptr!("No supported drawing objects were found in this .plan file.")
        } else {
            wide_ptr!("No readable floors found. Choose a Chief Architect .plan file.")
        };
        return false;
    }
    if (limits.valid as i32) != 0 && !within(mul(add(limits.lo, limits.hi), 0.5f64), 12000.0f64) {
        (*c).shift = v(
            floor(limits.lo.x / 12.0f64 + 0.5f64) * 12.0f64,
            floor(limits.lo.y / 12.0f64 + 0.5f64) * 12.0f64,
        );
    }
    (*(*c).report).shifted = length((*c).shift) > 0.0f64;
    return true;
}

unsafe fn levels(c: *mut Chief) {
    let first: *mut Storey = &raw mut (*c).floors as *mut Storey;
    let mut foundations: i32 = 0;
    {
        let mut i: i32 = (*first).begin;
        while i < (*first).end {
            if !(*(*c).walls.offset(i as isize)).type_.is_null()
                && strcmp(
                    (*(*(*c).walls.offset(i as isize)).type_).kind,
                    c"foundation".as_ptr().cast_mut(),
                ) == 0
            {
                foundations += 1;
            }
            i += 1;
        }
    }
    let basement: bool = (*c).nfloors >= 2
        && (((*first).z < 0.0f64 && (*first.offset(1isize)).z == 0.0f64)
            || foundations * 2 > (*first).end - (*first).begin);
    {
        let mut i: i32 = 0;
        while i < (*c).nfloors {
            {
                let l: *mut Storey = (&raw mut (*c).floors as *mut Storey).offset(i as isize);
                let o: *mut Json = {
                    let value = create((*c).p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
                    (*l).level = value;
                    value
                };
                let mut name: [i8; 48] = [0; 48];
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"L%d".as_ptr().cast_mut(),
                    i + 1,
                );
                setstr(o, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"Floor %d".as_ptr().cast_mut(),
                    (i + 1) - (basement as i32),
                );
                setstr(
                    o,
                    c"name".as_ptr().cast_mut(),
                    if (basement as i32) != 0 && i == 0 {
                        c"Basement".as_ptr().cast_mut()
                    } else {
                        (&raw mut name as *mut i8)
                    },
                );
                setstr(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    if (basement as i32) != 0 && i == 0 {
                        c"basement".as_ptr().cast_mut()
                    } else {
                        c"floor".as_ptr().cast_mut()
                    },
                );
                let mut gap: f64 = if i != 0 {
                    ((*l).z - (*l.offset(-1i32 as isize)).z - (*l.offset(-1i32 as isize)).height)
                } else {
                    12.0f64
                };
                if !between(gap, 0.001f64, 100.0f64) {
                    gap = 12.0f64;
                }
                setnum(o, c"floorThickness".as_ptr().cast_mut(), gap);
                setnum(o, c"height".as_ptr().cast_mut(), (*l).height);
                setnum(
                    o,
                    c"elevation".as_ptr().cast_mut(),
                    if i != 0 {
                        (num(
                            (*l.offset(-1i32 as isize)).level,
                            c"elevation".as_ptr().cast_mut(),
                        ) + (*l.offset(-1i32 as isize)).height
                            + gap)
                    } else {
                        0.0f64
                    },
                );
            }
            i += 1;
        }
    }
    if basement {
        let offset0: f64 = num(
            (*first.offset(1isize)).level,
            c"elevation".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < (*c).nfloors {
                setnum(
                    (*first.offset(i as isize)).level,
                    c"elevation".as_ptr().cast_mut(),
                    num(
                        (*first.offset(i as isize)).level,
                        c"elevation".as_ptr().cast_mut(),
                    ) - offset0,
                );
                i += 1;
            }
        }
    }
    setnum(
        settings((*c).p),
        c"ceilingHeight".as_ptr().cast_mut(),
        (*first.offset((if (basement as i32) != 0 { 1 } else { 0 }) as isize)).height,
    );
}

unsafe fn stair_mark(mut s: *mut i8) -> i32 {
    let mut label: [i8; 6] = [0; 6];
    let mut n: i32 = 0;
    'cycle1: while (*s) != 0 {
        if strncmp(s, c"\xe2\x86\x91".as_ptr().cast_mut(), 3usize) == 0
            || strncmp(s, c"\xe2\x86\x93".as_ptr().cast_mut(), 3usize) == 0
        {
            {
                let place = &raw mut s;
                *place = (*place).offset(3isize);
                *place
            };
            {
                continue 'cycle1;
            }
        }
        if (isspace((*s as u8) as i32) == 0
            && strchr(c"/\\<>^".as_ptr().cast_mut(), *s as i32).is_null())
        {
            if n >= 4 {
                return 0;
            }
            (*(&raw mut label as *mut i8).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = toupper((*s as u8) as i32) as i8;
        }
        s = s.add(1);
    }
    return if strcmp(&raw mut label as *mut i8, c"UP".as_ptr().cast_mut()) == 0 {
        1
    } else {
        (if strcmp(&raw mut label as *mut i8, c"DN".as_ptr().cast_mut()) == 0
            || strcmp(&raw mut label as *mut i8, c"DOWN".as_ptr().cast_mut()) == 0
        {
            (-1i32)
        } else {
            0
        })
    };
}

unsafe fn room_name_type(name: *mut i8) -> *mut i8 {
    let rooms: *mut Json = get(app.lib.data, c"rooms".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(rooms) {
            {
                let room: *mut Json = at(rooms, i);
                if _stricmp(id(room), name) == 0
                    || _stricmp(text(room, c"label".as_ptr().cast_mut()), name) == 0
                {
                    return id(room);
                }
            }
            i += 1;
        }
    }
    return classify(
        name,
        &raw mut import_room_types as *mut Match,
        null_mut::<i8>(),
    );
}

unsafe fn room_labels(c: *mut Chief, l: *mut Storey, faces: *mut Faces) {
    {
        let mut priority: i32 = 2;
        while priority >= 0 {
            {
                let mut r: *mut Record = (*(*l).record).first;
                'cycle2: while !r.is_null() {
                    {
                        let mut name: *mut i8 = null_mut::<i8>();
                        let mut pos: V = zeroed::<V>();
                        let mut plain: bool = false;
                        if priority == 2 && (*r).type_ == 23 {
                            let info: RoomInfo = room_info(r, (*(*c).report).version == 2994u32);
                            name = info.name;
                            pos = info.center;
                        } else if priority < 2 && (*r).type_ == 25 {
                            let mut strings: [i8; 2048] = [0; 2048];
                            name = labels(r, 72, &raw mut strings as *mut i8);
                            pos = pair_at(r, 50);
                            let layer: i32 = u32(r, 42) as i32;
                            plain = layer != 0 && layer != (-3i32);
                        } else {
                            {
                                r = (*r).next;
                                continue 'cycle2;
                            }
                        }
                        if name.is_null() || !within(pos, 50000.0f64) {
                            {
                                r = (*r).next;
                                continue 'cycle2;
                            }
                        }
                        let type_: *mut i8 = room_name_type(name);
                        if (priority < 2
                            && priority != ((type_ != (null_mut::<c_void>() as *mut i8)) as i32))
                        {
                            {
                                r = (*r).next;
                                continue 'cycle2;
                            }
                        }
                        pos = sub(pos, (*c).shift);
                        let index: i32 = room_at(faces, pos);
                        let existing: *mut Json = (if index >= 0 {
                            (*(*faces).room.offset(index as isize)).tag
                        } else {
                            null_mut::<Json>()
                        });
                        if !plain
                            && !existing.is_null()
                            && (is(existing, c"name".as_ptr().cast_mut(), name) as i32) != 0
                        {
                            if priority < 2 {
                                setpt(existing, c"at".as_ptr().cast_mut(), pos);
                            }
                        } else if ((plain as i32) != 0
                            || index < 0
                            || !existing.is_null()
                            || (priority == 0 && strlen(name) > 22usize)
                            || stair_mark(name) != 0)
                        {
                            note(c, l, pos, name, 0.0f64);
                        } else {
                            let tag: *mut Json = {
                                let value =
                                    create((*c).p, c"roomTags".as_ptr().cast_mut(), id((*l).level));
                                (*(*faces).room.offset(index as isize)).tag = value;
                                value
                            };
                            setstr(tag, c"name".as_ptr().cast_mut(), name);
                            (*(*c).report).rooms += 1;
                            setpt(tag, c"at".as_ptr().cast_mut(), pos);
                            if !type_.is_null() {
                                setstr(tag, c"type".as_ptr().cast_mut(), type_);
                            }
                            if !type_.is_null()
                                && strcmp(type_, c"unspecified".as_ptr().cast_mut()) == 0
                            {
                                setstr(
                                    ensure(tag, c"typeApplied".as_ptr().cast_mut(), OBJECT),
                                    c"type".as_ptr().cast_mut(),
                                    type_,
                                );
                            }
                        }
                    }
                    r = (*r).next;
                }
            }
            priority -= 1;
        }
    }
}

unsafe fn base_molding(c: *mut Chief, r: *mut Record) -> bool {
    let profile: *mut Record = child_of(r, 122);
    let name: *mut i8 = if !profile.is_null() {
        string_at(profile, 12, 120u32)
    } else {
        null_mut::<i8>()
    };
    let width: f64 = real_at(r, 40);
    let height: f64 = real_at(r, 48);
    if name.is_null()
        || !(strcmp(name, c"Default Base Molding".as_ptr().cast_mut()) == 0)
        || !(width > 0.0f64 && width < 12.0f64 && height > 0.0f64 && height < 48.0f64)
    {
        return false;
    }
    let m: *mut Json = get(settings((*c).p), c"moldings".as_ptr().cast_mut());
    if !get(m, c"baseWidth".as_ptr().cast_mut()).is_null() {
        if num(m, c"baseWidth".as_ptr().cast_mut()) != width
            || num(m, c"baseHeight".as_ptr().cast_mut()) != height
        {
            (*(*c).report).molding_varies = true;
        }
        return true;
    }
    setstr(
        m,
        c"baseProfile".as_ptr().cast_mut(),
        c"base-flat".as_ptr().cast_mut(),
    );
    setnum(m, c"baseWidth".as_ptr().cast_mut(), width);
    setnum(m, c"baseHeight".as_ptr().cast_mut(), height);
    setstr(
        m,
        c"chairRailIn".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    );
    setstr(
        m,
        c"crownIn".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    );
    return true;
}

unsafe fn furnishings(c: *mut Chief, l: *mut Storey) -> bool {
    {
        let mut i: i32 = (*l).begin;
        while i < (*l).end {
            {
                let w: *mut Wall = (*c).walls.offset(i as isize);
                {
                    let mut r: *mut Record = (*(*w).record).first;
                    'cycle2: while !r.is_null() {
                        {
                            if (*r).type_ != 9 && (*r).type_ != 10 && (*r).type_ != 55 {
                                {
                                    r = (*r).next;
                                    continue 'cycle2;
                                }
                            }
                            if {
                                let place = &raw mut (*c).items;
                                *place += 1;
                                *place
                            } > MAX_ITEMS
                            {
                                return false;
                            }
                            if !opening(c, l, w, r) {
                                skipped(c, (*r).type_);
                            }
                        }
                        r = (*r).next;
                    }
                }
            }
            i += 1;
        }
    }
    let x12: bool = (*(*c).report).version == 2994u32;
    {
        let mut r: *mut Record = (*(*l).record).first;
        'cycle3: while !r.is_null() {
            {
                let mut ok: bool = false;
                'cases4: {
                    match (*r).type_ {
                        (-1i32) | 6 | 23 | 25 => {
                            r = (*r).next;
                            continue 'cycle3;
                        }
                        15 | 123 => {
                            ok = box_item(c, l, r);
                        }
                        21 => {
                            ok = electrical(c, l, r);
                        }
                        46 => {
                            ok = flight(c, l, r);
                        }
                        47 => {
                            ok = landing(c, l, r);
                        }
                        50 => {
                            ok = roof(c, l, r);
                        }
                        24 => {
                            ok = (x12 as i32) != 0 && (dimension(c, l, r) as i32) != 0;
                        }
                        31 | 33 | 48 | 52 | 67 | 75 => {
                            ok = (x12 as i32) != 0 && (cad(c, l, r) as i32) != 0;
                        }
                        93 => {
                            ok = (x12 as i32) != 0 && (base_molding(c, r) as i32) != 0;
                        }
                        320 => {
                            ok = (x12 as i32) != 0 && (rich_text(c, l, r) as i32) != 0;
                        }
                        _ => {
                            ok = false;
                        }
                    }
                }
                if !ok {
                    skipped(c, (*r).type_);
                } else if (*r).type_ == 15 {
                    (*(*c).report).cabinets += 1;
                } else if (*r).type_ == 123 {
                    (*(*c).report).fixtures += 1;
                } else if (*r).type_ == 21 {
                    (*(*c).report).electrical += 1;
                } else if (*r).type_ == 46 {
                    (*(*c).report).flights += 1;
                } else if (*r).type_ == 47 {
                    (*(*c).report).landings += 1;
                }
                if (*c).vertices > MAX_VERTICES {
                    return false;
                }
            }
            r = (*r).next;
        }
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ExitWall {
    pub wall: *mut Json,
    pub offset: f64,
    pub distance: f64,
    pub beyond: i32,
    pub filled: bool,
}
// Validate both sides of the landing before changing either wall.

unsafe fn passages(c: *mut Chief, upper: *mut Faces, room: i32, top: V, dir: V, width: f64) {
    let landingRoom: *mut Room = (*upper).room.offset(room as isize);
    if (*landingRoom).n != 4
        || (!(*landingRoom).tag.is_null()
            && !matches(
                text((*landingRoom).tag, c"name".as_ptr().cast_mut()),
                c"~stairs~|~stair~|~stairwell~|~landing~|~hall~|~hallway~|~corridor~|~bridge~"
                    .as_ptr()
                    .cast_mut(),
            ))
    {
        return;
    }
    let mut ends: [ExitWall; 2] = [zeroed::<ExitWall>(); 2];
    let mut n: i32 = 0;
    let mut clear: f64 = width;
    let ops: *mut Json = get((*c).p, c"openings".as_ptr().cast_mut());
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*upper).edges {
            {
                let e: Stretch = *(*upper).edge.offset(j as isize);
                if e.left != room && e.right != room {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let w: *mut Json = e.wall;
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let u: V = unit(vec(w));
                let alignment: f64 = fabs(dot(u, dir));
                let side: bool = alignment > 0.9999f64;
                if is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) {
                    return;
                }
                let mut s0: f64 = dist(a, e.a);
                let mut s1: f64 = dist(a, e.b);
                if s1 < s0 {
                    let t: f64 = s0;
                    s0 = s1;
                    s1 = t;
                }
                let mut existing: *mut Json = null_mut::<Json>();
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(ops) {
                        {
                            let o: *mut Json = at(ops, k);
                            if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let pos: f64 = num(o, c"offset".as_ptr().cast_mut());
                            let half: f64 = num(o, c"width".as_ptr().cast_mut()) / 2.0f64;
                            if pos + half <= s0 || pos - half >= s1 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (side as i32) != 0
                                && (is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"window".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if ((side as i32) != 0
                                || !existing.is_null()
                                || (is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"window".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || num(o, c"sill".as_ptr().cast_mut()) > 0.0f64
                                || num(o, c"height".as_ptr().cast_mut()) < 78.0f64)
                            {
                                return;
                            }
                            existing = o;
                        }
                        k += 1;
                    }
                }
                if side {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let type_: *mut Json = find_id(
                    get((*c).p, c"wallTypes".as_ptr().cast_mut()),
                    text(w, c"typeId".as_ptr().cast_mut()),
                );
                if alignment > 0.01f64
                    || n >= 2
                    || ((*text(w, c"kind".as_ptr().cast_mut()) as i32) != 0
                        && !is(w, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()))
                    || !is(
                        type_,
                        c"use".as_ptr().cast_mut(),
                        c"interior".as_ptr().cast_mut(),
                    )
                {
                    return;
                }
                let off: f64 = cross(sub(top, a), dir) / cross(u, dir);
                if fabs(s1 - s0 - width) > 12.0f64 || fabs(off - (s0 + s1) / 2.0f64) > 4.0f64 {
                    return;
                }
                if !existing.is_null() {
                    clear = fmin(
                        clear,
                        num(existing, c"width".as_ptr().cast_mut())
                            - 2.0f64 * fabs(num(existing, c"offset".as_ptr().cast_mut()) - off),
                    );
                } else {
                    if num(w, c"height".as_ptr().cast_mut()) < 80.0f64 {
                        return;
                    }
                    clear = fmin(
                        clear,
                        2.0f64 * fmin(off - s0, s1 - off)
                            - num(w, c"thickness".as_ptr().cast_mut())
                            - 2.0f64,
                    );
                }
                (*(&raw mut ends as *mut ExitWall).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = ExitWall {
                    wall: w,
                    offset: off,
                    distance: dot(sub(along(w, off), top), dir),
                    beyond: if e.left == room { e.right } else { e.left },
                    filled: (existing != (null_mut::<c_void>() as *mut Json)),
                };
            }
            j += 1;
        }
    }
    if n != 2 || clear < 32.0f64 - 1e-06f64 {
        return;
    }
    if (*(&raw mut ends as *mut ExitWall).offset(0isize)).distance
        > (*(&raw mut ends as *mut ExitWall).offset(1isize)).distance
    {
        let t: ExitWall = *(&raw mut ends as *mut ExitWall).offset(0isize);
        (*(&raw mut ends as *mut ExitWall).offset(0isize)) =
            *(&raw mut ends as *mut ExitWall).offset(1isize);
        (*(&raw mut ends as *mut ExitWall).offset(1isize)) = t;
    }
    let other: i32 = (*(&raw mut ends as *mut ExitWall).offset(1isize)).beyond;
    if (fabs((*(&raw mut ends as *mut ExitWall).offset(0isize)).distance)
        > num(
            (*(&raw mut ends as *mut ExitWall).offset(0isize)).wall,
            c"thickness".as_ptr().cast_mut(),
        ) / 2.0f64
            + 6.0f64
        || !between(
            (*(&raw mut ends as *mut ExitWall).offset(1isize)).distance,
            30.0f64,
            fmin(120.0f64, width * 2.5f64),
        )
        || other < 0
        || other == room
        || (is(
            (*(*upper).room.offset(other as isize)).tag,
            c"type".as_ptr().cast_mut(),
            c"open-below".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            if !(*(&raw mut ends as *mut ExitWall).offset(i as isize)).filled {
                let o: *mut Json =
                    create((*c).p, c"openings".as_ptr().cast_mut(), null_mut::<i8>());
                setstr(
                    o,
                    c"wallId".as_ptr().cast_mut(),
                    id((*(&raw mut ends as *mut ExitWall).offset(i as isize)).wall),
                );
                setstr(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"opening".as_ptr().cast_mut(),
                );
                setstr(
                    o,
                    c"style".as_ptr().cast_mut(),
                    c"opening-wrapped".as_ptr().cast_mut(),
                );
                setnum(
                    o,
                    c"offset".as_ptr().cast_mut(),
                    (*(&raw mut ends as *mut ExitWall).offset(i as isize)).offset,
                );
                setnum(o, c"width".as_ptr().cast_mut(), floor(clear + 1e-06f64));
                setnum(
                    o,
                    c"height".as_ptr().cast_mut(),
                    fmin(
                        84.0f64,
                        num(
                            (*(&raw mut ends as *mut ExitWall).offset(i as isize)).wall,
                            c"height".as_ptr().cast_mut(),
                        ),
                    ),
                );
                setnum(o, c"sill".as_ptr().cast_mut(), 0.0f64);
                (*(*c).report).passages += 1;
            }
            i += 1;
        }
    }
}

unsafe fn arrival_room(f: *mut Faces, p: V) -> i32 {
    let index: i32 = room_at(f, p);
    if index >= 0 {
        return index;
    }
    {
        let mut i: i32 = 0;
        while i < (*f).edges {
            {
                let e: *mut Stretch = (*f).edge.offset(i as isize);
                if dist(p, closest(p, (*e).a, (*e).b)) < 0.01f64
                    && ((*e).left >= 0 || (*e).right >= 0)
                {
                    return if (*e).left >= 0 {
                        (*e).left
                    } else {
                        (*e).right
                    };
                }
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn marked_stair(
    c: *mut Chief,
    l: *mut Storey,
    lower: *mut Faces,
    upper: *mut Faces,
    index: i32,
    up: V,
    down: V,
) {
    let r: *mut Room = (*lower).room.offset(index as isize);
    if (*r).n != 4 {
        return;
    }
    let mut axis: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let edge: V = sub(
                    *(*r).p.offset(((i + 1) % 4) as isize),
                    *(*r).p.offset(i as isize),
                );
                let next: V = sub(
                    *(*r).p.offset(((i + 2) % 4) as isize),
                    *(*r).p.offset(((i + 1) % 4) as isize),
                );
                if fabs(dot(unit(edge), unit(next))) > 0.01f64 {
                    return;
                }
                if length(edge) > length(axis) {
                    axis = edge;
                }
            }
            i += 1;
        }
    }
    axis = mul(
        unit(axis),
        ((if dot(axis, sub(down, up)) < 0.0f64 {
            (-1i32)
        } else {
            1
        }) as f64),
    );
    let across: V = perp(axis);
    let mut start: f64 = f64::INFINITY;
    let mut end: f64 = -(1e+300f64 as f32) as f64;
    let mut left: f64 = f64::INFINITY;
    let mut right: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let side: f64 = dot(*(*r).p.offset(i as isize), across);
                left = fmin(left, side);
                right = fmax(right, side);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*lower).edges {
            {
                let e: *mut Stretch = (*lower).edge.offset(i as isize);
                if (*e).left != index && (*e).right != index {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                start = fmin(start, fmin(dot((*e).a, axis), dot((*e).b, axis)));
                end = fmax(end, fmax(dot((*e).a, axis), dot((*e).b, axis)));
            }
            i += 1;
        }
    }
    let width: f64 = right - left;
    let run: f64 = end - start;
    if !between(width, 24.0f64, 96.0f64)
        || !between(run, 1.5f64 * width, 480.0f64)
        || dot(up, axis) > start + 0.4f64 * run
        || dot(down, axis) < start + 0.6f64 * run
        || fabs(dot(sub(up, down), across)) > width / 3.0f64
    {
        return;
    }
    let rise: f64 = num((*l.offset(1isize)).level, c"elevation".as_ptr().cast_mut())
        - num((*l).level, c"elevation".as_ptr().cast_mut());
    let minSteps: f64 = ceil(rise / 7.75f64);
    let steps: f64 = fmin(
        fmax(minSteps, round(rise / 6.75f64)),
        floor(run / 10.0f64) + 1.0f64,
    );
    if minSteps < 2.0f64 || steps < minSteps || run / (steps - 1.0f64) > 18.0f64 {
        return;
    }
    let base: V = add(mul(axis, start), mul(across, (left + right) / 2.0f64));
    let top: V = add(base, mul(axis, run));
    let arrival: i32 = arrival_room(upper, top);
    if arrival < 0 {
        return;
    }
    let o: *mut Json = stair(c, l, base, axis, width, rise, false);
    unset(o, c"rise".as_ptr().cast_mut());
    setnum(o, c"risers".as_ptr().cast_mut(), steps);
    setnum(o, c"tread".as_ptr().cast_mut(), run / (steps - 1.0f64));
    setbool(o, c"reconstructed".as_ptr().cast_mut(), true);
    setbool(o, c"autoStairwell".as_ptr().cast_mut(), true);
    setstr(
        o,
        c"displayAbove".as_ptr().cast_mut(),
        c"always".as_ptr().cast_mut(),
    );
    (*(*c).report).rebuilt_stairs += 1;
    passages(c, upper, arrival, top, axis, width);
    let walls: *mut Json = get((*c).p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get((*c).p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = (*l.offset(1isize)).start_wall;
        'cycle4: while i < (*l.offset(1isize)).end_wall {
            {
                let w: *mut Json = at(walls, i);
                if (is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || fabs(dot(unit(vec(w)), axis)) > 0.1f64
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let q: V = closest(top, a, pt(w, c"b".as_ptr().cast_mut()));
                if dist(top, q) > num(w, c"thickness".as_ptr().cast_mut()) / 2.0f64 + 6.0f64 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let off: f64 = dist(a, q);
                let mut exit_found: bool = false;
                {
                    let mut k: i32 = 0;
                    'cycle5: while k < count(ops) {
                        {
                            let pass: *mut Json = at(ops, k);
                            if ((is(pass, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                                && !is(
                                    pass,
                                    c"kind".as_ptr().cast_mut(),
                                    c"window".as_ptr().cast_mut(),
                                )
                                && num(pass, c"sill".as_ptr().cast_mut()) == 0.0f64
                                && fabs(num(pass, c"offset".as_ptr().cast_mut()) - off)
                                    < num(pass, c"width".as_ptr().cast_mut()) / 2.0f64)
                            {
                                exit_found = true;
                                break 'cycle5;
                            }
                        }
                        k += 1;
                    }
                }
                if !exit_found {
                    (*(*c).report).blocked += 1;
                    break 'cycle4;
                }
            }
            i += 1;
        }
    }
}

unsafe fn rebuild_stairs(c: *mut Chief, l: *mut Storey, lower: *mut Faces, upper: *mut Faces) {
    if ((*lower).limited as i32) != 0 || ((*upper).limited as i32) != 0 {
        return;
    }
    let stairs: *mut Json = get((*c).p, c"stairs".as_ptr().cast_mut());
    let notes: *mut Json = get((*c).p, c"annotations".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(stairs) {
            if (is(
                at(stairs, i),
                c"levelId".as_ptr().cast_mut(),
                id((*l).level),
            ) as i32)
                != 0
                && (is(
                    at(stairs, i),
                    c"type".as_ptr().cast_mut(),
                    c"straight".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                return;
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Marks {
        pub n: i32,
        pub sign: i32,
        pub up: V,
        pub down: V,
    }
    let before: i32 = (*(*c).report).rebuilt_stairs;
    let mut up: i32 = 0;
    let mut down: i32 = 0;
    let marks: *mut Marks = (resize(
        null_mut::<c_void>(),
        ((((*lower).n as usize) + 1usize) * size_of::<Marks>()),
    ) as *mut Marks);
    memset(
        marks as *mut c_void,
        0,
        (((*lower).n as usize) * size_of::<Marks>()),
    );
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(notes) {
            {
                let note0: *mut Json = at(notes, i);
                if !is(note0, c"levelId".as_ptr().cast_mut(), id((*l).level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let sign: i32 = stair_mark(text(note0, c"text".as_ptr().cast_mut()));
                if sign == 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if sign > 0 {
                    up += 1;
                } else {
                    down += 1;
                }
                let p: V = add(
                    pt(note0, c"at".as_ptr().cast_mut()),
                    v(0.0f64, num(note0, c"size".as_ptr().cast_mut()) / 2.0f64),
                );
                let j: i32 = room_at(lower, p);
                if j < 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*marks.offset(j as isize)).n += 1;
                (*marks.offset(j as isize)).sign += sign;
                if sign > 0 {
                    (*marks.offset(j as isize)).up = p;
                } else {
                    (*marks.offset(j as isize)).down = p;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*lower).n {
            if (*marks.offset(i as isize)).n == 2 && (*marks.offset(i as isize)).sign == 0 {
                marked_stair(
                    c,
                    l,
                    lower,
                    upper,
                    i,
                    (*marks.offset(i as isize)).up,
                    (*marks.offset(i as isize)).down,
                );
            }
            i += 1;
        }
    }
    if up != 0 && down != 0 {
        (*(*c).report).unresolved += (up + down) - 2 * ((*(*c).report).rebuilt_stairs - before);
    }
    free(marks as *mut c_void);
}

unsafe fn convert_plan(c: *mut Chief, file: *mut Record, start: i32) -> bool {
    if !index_records(c, file, start) {
        return false;
    }
    (*(*c).report).error = too_large;
    wall_types(c, file);
    (*c).walls = (resize(
        null_mut::<c_void>(),
        ((MAX_WALLS as usize) * size_of::<Wall>()),
    ) as *mut Wall);
    let found: bool = collect_floors(c, file);
    if (((*c).sheet as i32) != 0 && (*c).nfloors <= 1 && (*c).nwalls == 0) {
        (*(*c).report).error = wide_ptr!("Choose a .plan drawing instead of a .layout sheet.");
        return false;
    }
    if !found {
        return false;
    }
    (*c).p = copy(get(
        at(get(app.lib.data, c"templates".as_ptr().cast_mut()), 0),
        c"plan".as_ptr().cast_mut(),
    ));
    if (*c).p.is_null() {
        (*(*c).report).error = wide_ptr!("The blank drawing template is missing.");
        return false;
    }
    put((*c).p, c"levels".as_ptr().cast_mut(), node(ARRAY));
    setbool(settings((*c).p), c"autoRoof".as_ptr().cast_mut(), false);
    if (fpclassify(2, 1, -1i32, -2i32, 0, (*c).pitch as f64) <= 0) {
        setnum(
            settings((*c).p),
            c"roofPitch".as_ptr().cast_mut(),
            (*c).pitch,
        );
    }
    (*c).custom = (resize(
        null_mut::<c_void>(),
        ((((*c).nwalls as usize) + 1usize) * size_of::<*mut WallType>()),
    ) as *mut *mut WallType);
    (*c).uses = node(OBJECT);
    setnum(
        settings((*c).p),
        c"floorThickness".as_ptr().cast_mut(),
        12.0f64,
    );
    levels(c);
    {
        let mut i: i32 = 0;
        while i < (*c).nfloors {
            {
                let l: *mut Storey = (&raw mut (*c).floors as *mut Storey).offset(i as isize);
                if !build_walls(c, l) || !furnishings(c, l) {
                    return false;
                }
            }
            i += 1;
        }
    }
    chief_defaults(c);
    static mut contents: [*mut i8; 7] = unsafe {
        [
            c"walls".as_ptr().cast_mut(),
            c"objects".as_ptr().cast_mut(),
            c"stairs".as_ptr().cast_mut(),
            c"annotations".as_ptr().cast_mut(),
            c"cadShapes".as_ptr().cast_mut(),
            c"dimensions".as_ptr().cast_mut(),
            c"roofPlanes".as_ptr().cast_mut(),
        ]
    };
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            if count(get(
                (*c).p,
                *(&raw mut contents as *mut *mut i8).offset(i as isize),
            )) != 0
            {
                any = true;
            }
            i += 1;
        }
    }
    let mut previous: Faces = zeroed::<Faces>();
    {
        let mut i: i32 = 0;
        while i < (*c).nfloors {
            {
                let l: *mut Storey = (&raw mut (*c).floors as *mut Storey).offset(i as isize);
                let mut current: Faces = detect((*c).p, id((*l).level));
                room_labels(c, l, &raw mut current);
                if i != 0 {
                    rebuild_stairs(c, l.offset(-1isize), &raw mut previous, &raw mut current);
                }
                free_faces(&raw mut previous);
                previous = current;
            }
            i += 1;
        }
    }
    free_faces(&raw mut previous);
    if !any && count(get((*c).p, c"annotations".as_ptr().cast_mut())) == 0 {
        (*(*c).report).error =
            wide_ptr!("No supported drawing objects were found in this .plan file.");
        return false;
    }
    let planes: *mut Json = get((*c).p, c"roofPlanes".as_ptr().cast_mut());
    if (count(planes) == 0
        && fpclassify(2, 1, -1i32, -2i32, 0, (*c).pitch as f64) <= 0
        && (*c).nwalls != 0)
    {
        rebuild_roofs((*c).p, null_mut::<i8>(), null_mut::<bool>());
        (*(*c).report).rebuilt_roofs = count(planes);
    }
    (*(*c).report).error = null_mut::<u16>();
    return true;
}

unsafe fn header_value(mut s: *mut i8, out: *mut u16, size: i32) {
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    let mut i: i32 = 0;
    while ((*s.offset(i as isize) as i32) != 0 && i < size - 1) {
        (*out.offset(i as isize)) = ((if (((*s.offset(i as isize) as u8) as i32) < 32) {
            (32u16 as i32)
        } else {
            ((*s.offset(i as isize) as u16) as i32)
        }) as u16);
        i += 1;
    }
    while i != 0 && (*out.offset((i - 1) as isize) as i32) == (32u16 as i32) {
        i -= 1;
    }
    (*out.offset(i as isize)) = 0u16;
}

unsafe fn metadata(
    file: *mut Record,
    start: i32,
    report: *mut ChiefReport,
    sheet: *mut bool,
) -> i32 {
    let count0: u32 = u32(file, start);
    if count0 == 0u32 || count0 > 64u32 {
        return start;
    }
    let mut pos: i32 = start + 4;
    let mut values: [*mut i8; 3] = [null_mut::<i8>(); 3];
    let mut names: [*mut i8; 3] = [
        c"File Path".as_ptr().cast_mut(),
        c"Product".as_ptr().cast_mut(),
        c"Build".as_ptr().cast_mut(),
    ];
    {
        let mut i: u32 = 0u32;
        'cycle1: while i < count0 {
            {
                let mut key: *mut i8 = string_at(file, pos, 128u32);
                if key.is_null() {
                    return start;
                }
                pos += 5 + (strlen(key) as i32);
                let value: *mut i8 = string_at(file, pos, 512u32);
                if value.is_null() {
                    return start;
                }
                pos += 5 + (strlen(value) as i32);
                while isspace((*key as u8) as i32) != 0 {
                    key = key.add(1);
                }
                let last: bool = _strnicmp(key, c"Last Save ".as_ptr().cast_mut(), 10usize) == 0;
                if !last && _strnicmp(key, c"First Save ".as_ptr().cast_mut(), 11usize) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let place = &raw mut key;
                    *place = (*place).offset((if (last as i32) != 0 { 10 } else { 11 }) as isize);
                    *place
                };
                let mut n: usize = strlen(key);
                while n != 0
                    && ((*key.offset((n - 1usize) as isize) as i32) == 58
                        || isspace((*key.offset((n - 1usize) as isize) as u8) as i32) != 0)
                {
                    n -= 1;
                }
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                        if ((last as i32) != 0
                            || (*(&raw mut values as *mut *mut i8).offset(j as isize)).is_null())
                            && strlen(*(&raw mut names as *mut *mut i8).offset(j as isize)) == n
                            && _strnicmp(
                                *(&raw mut names as *mut *mut i8).offset(j as isize),
                                key,
                                n,
                            ) == 0
                        {
                            (*(&raw mut values as *mut *mut i8).offset(j as isize)) = value;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !(*(&raw mut values as *mut *mut i8).offset(0isize)).is_null() {
        let ext: *mut i8 = strrchr(*(&raw mut values as *mut *mut i8).offset(0isize), 46);
        (*sheet) = !ext.is_null()
            && _strnicmp(ext, c".layout".as_ptr().cast_mut(), 7usize) == 0
            && (*ext.offset(
                (7usize + strspn(ext.offset(7isize), c" \r\t\n".as_ptr().cast_mut())) as isize,
            )) == 0;
    }
    if !(*(&raw mut values as *mut *mut i8).offset(1isize)).is_null() {
        header_value(
            *(&raw mut values as *mut *mut i8).offset(1isize),
            &raw mut (*report).product as *mut u16,
            ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
        );
    }
    if !(*(&raw mut values as *mut *mut i8).offset(2isize)).is_null() {
        header_value(
            *(&raw mut values as *mut *mut i8).offset(2isize),
            &raw mut (*report).build as *mut u16,
            ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
        );
    }
    return pos;
}

#[no_mangle]
pub unsafe extern "C" fn parse_chief(
    bytes: *mut u8,
    size: usize,
    report: *mut ChiefReport,
) -> *mut Json {
    (*report) = ChiefReport {
        error: wide_ptr!("Choose a valid Chief Architect .plan file."),
        ..zeroed()
    };
    if (bytes.is_null()
        || size < 16usize
        || (*bytes.offset(0isize) as i32) != 1
        || (*bytes.offset(1isize) as i32) != 202)
    {
        return null_mut::<Json>();
    }
    if size > ((32u32 * 1024u32 * 1024u32) as usize) {
        (*report).error = too_large;
        return null_mut::<Json>();
    }
    let mut file: Record = Record {
        p: bytes,
        len: size as i32,
        ..zeroed()
    };
    (*report).version = u32(&raw mut file, 2);
    let thumbnail: u32 = u32(&raw mut file, 6);
    if (thumbnail as usize) > size - 10usize {
        (*report).error = wide_ptr!("This .plan file is truncated.");
        return null_mut::<Json>();
    }
    let mut c: Chief = Chief {
        report: report,
        pitch: f32::NAN as f64,
        ..zeroed()
    };
    let start: i32 = metadata(
        &raw mut file,
        10 + (thumbnail as i32),
        report,
        &raw mut c.sheet,
    );
    let ok: bool = convert_plan(&raw mut c, &raw mut file, start);
    free(c.records as *mut c_void);
    free(c.definitions as *mut c_void);
    free(c.walls as *mut c_void);
    free(c.custom as *mut c_void);
    drop(c.uses);
    if !ok {
        drop(c.p);
        return null_mut::<Json>();
    }
    return c.p;
}

#[no_mangle]
pub unsafe extern "C" fn read_chief(path: *mut u16, report: *mut ChiefReport) -> *mut Json {
    (*report) = ChiefReport {
        error: wide_ptr!("Unable to read the .plan file."),
        ..zeroed()
    };
    let f: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    if f.is_null() {
        return null_mut::<Json>();
    }
    let size: i64 = _filelengthi64(_fileno(f));
    let mut p: *mut Json = null_mut::<Json>();
    if size > ((32u32 * 1024u32 * 1024u32) as i64) {
        (*report).error = too_large;
    } else if size > 0i64 {
        let bytes: *mut u8 = (resize(null_mut::<c_void>(), size as usize) as *mut u8);
        if fread(bytes as *mut c_void, 1usize, size as usize, f) == (size as usize) {
            p = parse_chief(bytes, size as usize, report);
        }
        free(bytes as *mut c_void);
    }
    fclose(f);
    return p;
}

macro_rules! report_line {
    ($out:expr,$fmt:expr $(,$arg:expr)*) => {{
        let dst = $out;
        let len = wcslen(dst);
        _snwprintf_s(dst.add(len), 2048 - len, usize::MAX, $fmt $(,$arg)*);
    }}
}
#[no_mangle]
pub unsafe extern "C" fn chief_summary(r: *mut ChiefReport, p: *mut Json, out: *mut u16) {
    (*out.offset(0isize)) = 0u16;
    if p.is_null() {
        report_line!(
            out,
            wide_ptr!("%ls"),
            (if !((*r).error).is_null() {
                (*r).error
            } else {
                wide_ptr!("Unable to import this .plan drawing.")
            })
        );
    } else {
        let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
        let mut doors: i32 = 0;
        let mut windows: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count(ops) {
                {
                    doors += is(
                        at(ops, i),
                        c"kind".as_ptr().cast_mut(),
                        c"door".as_ptr().cast_mut(),
                    ) as i32;
                    windows += is(
                        at(ops, i),
                        c"kind".as_ptr().cast_mut(),
                        c"window".as_ptr().cast_mut(),
                    ) as i32;
                }
                i += 1;
            }
        }
        report_line!(
            out,
            wide_ptr!("Import as a new plan?\n\n%ls%ls%ls (format %u)\n"),
            (if (((*((&raw mut (*r).product) as *mut u16)) as i32) != 0) {
                ((&raw mut (*r).product) as *mut u16)
            } else {
                wide_ptr!("Chief Architect")
            }),
            (if (((*((&raw mut (*r).build) as *mut u16)) as i32) != 0) {
                wide_ptr!(", build ")
            } else {
                wide_ptr!("")
            }),
            ((&raw mut (*r).build) as *mut u16),
            (*r).version
        );
        report_line!(
            out,
            wide_ptr!("%d floors, %d walls, %d custom wall types, %d named rooms\n"),
            count(get(p, c"levels".as_ptr().cast_mut())),
            (*r).walls,
            (*r).custom_types,
            (*r).rooms
        );
        report_line!(
            out,
            wide_ptr!("%d doors, %d windows, %d other openings\n"),
            doors,
            windows,
            (((count(ops) - doors) - windows) - (*r).passages)
        );
        report_line!(
            out,
            wide_ptr!("%d cabinets, %d fixtures and furnishings, %d electrical items\n"),
            (*r).cabinets,
            (*r).fixtures,
            (*r).electrical
        );
        report_line!(
            out,
            wide_ptr!("%d roof planes, %d stair flights, %d landings\n"),
            (count(get(p, c"roofPlanes".as_ptr().cast_mut())) - (*r).rebuilt_roofs),
            (*r).flights,
            (*r).landings
        );
        report_line!(
            out,
            wide_ptr!("%d dimensions, %d notes, %d CAD items"),
            count(get(p, c"dimensions".as_ptr().cast_mut())),
            count(get(p, c"annotations".as_ptr().cast_mut())),
            count(get(p, c"cadShapes".as_ptr().cast_mut()))
        );
    }
    if (*r).skipped != 0 {
        report_line!(out, wide_ptr!("\n\nSkipped %d records"), (*r).skipped);
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[ChiefRecord251; 23]>() / size_of::<ChiefRecord251>()) as i32)) {
                if (*(&raw mut (*r).omitted as *mut i32).offset(i as isize)) != 0 {
                    report_line!(
                        out,
                        (if ((n % 4) != 0) {
                            wide_ptr!(", %ls (%d)")
                        } else {
                            wide_ptr!("\n%ls (%d)")
                        }),
                        (*((&raw mut categories) as *mut ChiefRecord251).offset(i as isize)).label,
                        (*((&raw mut (*r).omitted) as *mut i32).offset(i as isize))
                    );
                    n += 1;
                }
                i += 1;
            }
        }
    }
    if p.is_null() {
        return;
    }
    report_line!(out, wide_ptr!("\n"));
    if (*r).unknown_types != 0 {
        report_line!(
            out,
            wide_ptr!("\nUsed default construction for %d walls."),
            (*r).unknown_types
        );
    }
    if (*r).shifted {
        report_line!(out, wide_ptr!("\nMoved the drawing closer to the origin."));
    }
    if (*r).molding_varies {
        report_line!(
            out,
            wide_ptr!("\nBase sizes vary. The first floor with base molding sets the default.")
        );
    }
    if (*r).fitted != 0 {
        report_line!(
            out,
            wide_ptr!("\nAdjusted %d openings to fit. Check their sizes and positions."),
            (*r).fitted
        );
    }
    if (*r).rebuilt_roofs != 0 {
        report_line!(out, wide_ptr!("\nEstimated %d roof planes from wall outlines at %.4g in 12. Check overhangs and gables."), (*r).rebuilt_roofs, num(settings(p), c"roofPitch".as_ptr().cast_mut()));
    }
    if (*r).rebuilt_stairs != 0 {
        report_line!(
            out,
            wide_ptr!("\nEstimated %d stair flights and %d landing passages from UP and DN marks."),
            (*r).rebuilt_stairs,
            (*r).passages
        );
    }
    if (*r).blocked != 0 {
        report_line!(
            out,
            wide_ptr!("\nA wall crosses a stair exit. Check the upper landing.")
        );
    }
    if (*r).unresolved != 0 {
        report_line!(
            out,
            wide_ptr!("\nKept %d unmatched stair marks as notes."),
            (*r).unresolved
        );
    }
    report_line!(
        out,
        wide_ptr!("\nCheck styles, dimensions, door swings and materials. Terrain is omitted.")
    );
}
