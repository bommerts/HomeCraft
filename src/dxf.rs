use crate::*;
const MAX_PAIRS: i32 = 2000000;
const MAX_RECORDS: i32 = 500000;
const MAX_ITEMS: i32 = 400000;
const MAX_VERTICES: i32 = 1000000;
const MAX_BLOCKS: i32 = 16384;
const MAX_VISITS: i32 = 3200000;
const MAX_NESTING: i32 = 16;
const MAX_LABEL: i32 = 1048576;
const MAX_LABEL_BYTES: i32 = 8388608;
#[no_mangle]
pub static mut dxf_units: [DxfUnit; 6] = unsafe {
    [
        DxfUnit {
            id: c"in".as_ptr().cast_mut(),
            code: 1,
            scale: 1.0f64,
        },
        DxfUnit {
            id: c"ft".as_ptr().cast_mut(),
            code: 2,
            scale: 12.0f64,
        },
        DxfUnit {
            id: c"mm".as_ptr().cast_mut(),
            code: 4,
            scale: 1.0f64 / 25.4f64,
        },
        DxfUnit {
            id: c"cm".as_ptr().cast_mut(),
            code: 5,
            scale: 1.0f64 / 2.54f64,
        },
        DxfUnit {
            id: c"m".as_ptr().cast_mut(),
            code: 6,
            scale: 1.0f64 / 0.0254f64,
        },
        DxfUnit {
            id: c"yd".as_ptr().cast_mut(),
            code: 10,
            scale: 36.0f64,
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn dxf_unit(name: *mut i8) -> *mut DxfUnit {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DxfUnit; 6]>() / size_of::<DxfUnit>()) as i32)) {
            if !name.is_null()
                && strcmp(
                    name,
                    (*(&raw mut dxf_units as *mut DxfUnit).offset(i as isize)).id,
                ) == 0
            {
                return (&raw mut dxf_units as *mut DxfUnit).offset(i as isize);
            }
            i += 1;
        }
    }
    return &raw mut dxf_units as *mut DxfUnit;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_guess(d: *mut DxfFile) -> *mut DxfUnit {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[DxfUnit; 6]>() / size_of::<DxfUnit>()) as i32)) {
            if (*d).units == (*(&raw mut dxf_units as *mut DxfUnit).offset(i as isize)).code {
                return (&raw mut dxf_units as *mut DxfUnit).offset(i as isize);
            }
            i += 1;
        }
    }
    let size: V = sub((*d).extent.hi, (*d).extent.lo);
    let span0: f64 = fmax(size.x, size.y);
    if span0 <= 0.0f64 {
        return (&raw mut dxf_units as *mut DxfUnit)
            .offset((if (*d).measurement == 1 { 2 } else { 0 }) as isize);
    }
    if (*d).measurement == 1 {
        return (&raw mut dxf_units as *mut DxfUnit).offset(
            ((if span0 < 200.0f64 {
                4
            } else {
                (if span0 < 5000.0f64 { 3 } else { 2 })
            }) as isize),
        );
    }
    return (&raw mut dxf_units as *mut DxfUnit).offset(
        ((if span0 < 200.0f64 {
            1
        } else {
            (if span0 < 5000.0f64 { 0 } else { 2 })
        }) as isize),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Pair {
    pub code: i32,
    pub value: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Rec {
    pub name: *mut i8,
    pub p: *mut Pair,
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Block {
    pub name: *mut i8,
    pub base: V,
    pub first: i32,
    pub end: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Map2 {
    pub u: V,
    pub v: V,
    pub origin: V,
}
static mut identity: Map2 = unsafe {
    Map2 {
        u: V {
            x: 1.0f64,
            y: 0.0f64,
        },
        v: V {
            x: 0.0f64,
            y: 1.0f64,
        },
        origin: zeroed::<V>(),
    }
};
#[repr(C)]
#[derive(Copy, Clone)]
struct Instance {
    pub map: Map2,
    pub layer: i32,
    pub weight: i32,
    pub depth: i32,
    pub color: u32,
    pub dash: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Decoder {
    pub file: *mut DxfFile,
    pub pairs: *mut Pair,
    pub np: i32,
    pub rec: *mut Rec,
    pub nr: i32,
    pub blocks: *mut Block,
    pub nb: i32,
    pub visits: i32,
    pub budget: i32,
    pub chain: [*mut Block; 16],
    pub linetypes: *mut Json,
    pub layer_hash: [i32; 8192],
    pub failed: bool,
}
unsafe fn decode_name(s: *mut i8) {
    if strstr(s, c"\\U+".as_ptr().cast_mut()).is_null() {
        return;
    }
    let capacity: i32 = (strlen(s) as i32) + 1;
    if capacity > 65536 {
        return;
    }
    let w: *mut u16 = (resize(
        null_mut::<c_void>(),
        ((capacity as usize) * size_of::<u16>()),
    ) as *mut u16);
    if MultiByteToWideChar(65001u32, 8u32, s, -1i32, w, capacity) != 0 {
        decode_codes(w, false);
        WideCharToMultiByte(
            65001u32,
            0u32,
            w,
            -1i32,
            s,
            capacity,
            null_mut::<i8>(),
            null_mut::<i32>(),
        );
    }
    free(w as *mut c_void);
}

unsafe fn line_text(next: *mut *mut i8, trim: bool) -> *mut i8 {
    if (*(*next)) == 0 {
        return null_mut::<i8>();
    }
    let s: *mut i8 = *next;
    let mut end: *mut i8 = s.offset(strcspn(s, c"\r\n".as_ptr().cast_mut()) as isize);
    (*next) = end;
    if (*end) != 0 {
        let c: i8 = *end;
        (*end) = 0 as i8;
        {
            let place = next;
            let old = *place;
            *place = (*place).add(1);
            old
        };
        if (c as i32) == 13 && (*(*next) as i32) == 10 {
            {
                let place = next;
                let old = *place;
                *place = (*place).add(1);
                old
            };
        }
    }
    while (trim as i32) != 0 && end > s && isspace((*end.offset(-1i32 as isize) as u8) as i32) != 0
    {
        (*{
            let place = &raw mut end;
            *place = (*place).sub(1);
            *place
        }) = 0 as i8;
    }
    return s;
}

/* Older drawings may contain local text in both labels and layer names.
Read only the ASCII header tags before converting the drawing as a unit. */

unsafe fn drawing_codepage(s: *mut i8, size: usize) -> u32 {
    let n: usize = if size < 65536usize { size } else { 65536usize };
    let sample: *mut i8 = (resize(null_mut::<c_void>(), n + 1usize) as *mut i8);
    let mut p: *mut i8 = sample;
    memcpy(sample as *mut c_void, s as *mut c_void, n);
    (*sample.offset(n as isize)) = 0 as i8;
    let mut header: bool = false;
    let mut pending: i32 = 0;
    let mut version: i32 = 0;
    let mut page: u32 = 0u32;
    'cycle1: while (*p) != 0 {
        let key: *mut i8 = line_text(&raw mut p, true);
        let mut end: *mut i8 = null_mut::<i8>();
        if key.is_null() || (*key) == 0 {
            {
                continue 'cycle1;
            }
        }
        let code: i32 = strtol(key, &raw mut end, 10);
        let mut value: *mut i8 = line_text(&raw mut p, true);
        if (*end as i32) != 0 || value.is_null() {
            break 'cycle1;
        }
        {
            let place = &raw mut value;
            *place = (*place).offset(strspn(value, c" \t".as_ptr().cast_mut()) as isize);
            *place
        };
        if code == 999 {
            {
                continue 'cycle1;
            }
        }
        if code == 0 && (header as i32) != 0 {
            break 'cycle1;
        }
        if code == 2 && _stricmp(value, c"HEADER".as_ptr().cast_mut()) == 0 {
            header = true;
        }
        if !header {
            {
                continue 'cycle1;
            }
        }
        if code == 9 {
            pending = if _stricmp(value, c"$DWGCODEPAGE".as_ptr().cast_mut()) == 0 {
                3
            } else {
                (if _stricmp(value, c"$ACADVER".as_ptr().cast_mut()) == 0 {
                    1
                } else {
                    0
                })
            };
            {
                continue 'cycle1;
            }
        }
        if code == 1 && pending == 1 && _strnicmp(value, c"AC".as_ptr().cast_mut(), 2usize) == 0 {
            let rev: i32 = strtol(value.offset(2isize), &raw mut end, 10);
            if (*end) == 0 && rev > 0 && rev <= 9999 {
                version = rev;
            }
        }
        if code == 3 && pending == 3 {
            let digits: *mut i8 = if _strnicmp(value, c"ANSI_".as_ptr().cast_mut(), 5usize) == 0 {
                value.offset(5isize)
            } else {
                (if _strnicmp(value, c"DOS".as_ptr().cast_mut(), 3usize) == 0 {
                    value.offset(3isize)
                } else {
                    null_mut::<i8>()
                })
            };
            if _stricmp(value, c"BIG5".as_ptr().cast_mut()) == 0 {
                page = 950u32;
            } else if _stricmp(value, c"GB2312".as_ptr().cast_mut()) == 0 {
                page = 936u32;
            } else if _stricmp(value, c"KSC5601".as_ptr().cast_mut()) == 0 {
                page = 949u32;
            } else if _stricmp(value, c"JOHAB".as_ptr().cast_mut()) == 0 {
                page = 1361u32;
            } else if _stricmp(value, c"MAC-ROMAN".as_ptr().cast_mut()) == 0 {
                page = 10000u32;
            } else if !digits.is_null() {
                let cp: u32 = strtoul(digits, &raw mut end, 10);
                if (*end) == 0
                    && ((cp >= 1250u32 && cp <= 1258u32)
                        || cp == 874u32
                        || cp == 932u32
                        || cp == 936u32
                        || cp == 949u32
                        || cp == 950u32
                        || cp == 1361u32
                        || cp == 437u32
                        || (cp >= 850u32 && cp <= 869u32))
                    && IsValidCodePage(cp) != 0
                {
                    page = cp;
                }
            }
        }
        pending = 0;
        if version != 0 && page != 0 {
            break 'cycle1;
        }
    }
    free(sample as *mut c_void);
    return if version >= 1021 { 0u32 } else { page };
}

unsafe fn drawing_utf8(mut s: *mut i8, mut size: usize) -> *mut i8 {
    if s.is_null()
        || size == 0
        || size > ((32u32 * 1024u32 * 1024u32) as usize)
        || !memchr(s as *mut c_void, 0, size).is_null()
    {
        return null_mut::<i8>();
    }
    let marked: bool = size >= 3usize
        && memcmp(
            s as *mut c_void,
            c"\xef\xbb\xbf".as_ptr().cast_mut() as *mut c_void,
            3usize,
        ) == 0;
    if marked {
        {
            let place = &raw mut s;
            *place = (*place).offset(3isize);
            *place
        };
        size -= 3usize;
    }
    if size == 0
        || (size >= 18usize
            && memcmp(
                s as *mut c_void,
                c"AutoCAD Binary DXF".as_ptr().cast_mut() as *mut c_void,
                18usize,
            ) == 0)
    {
        return null_mut::<i8>();
    }
    let chars: i32 = MultiByteToWideChar(65001u32, 8u32, s, size as i32, null_mut::<u16>(), 0);
    let codepage: u32 = if (marked as i32) != 0 || (chars as usize) == size {
        0u32
    } else {
        drawing_codepage(s, size)
    };
    if codepage == 0 && chars != 0 {
        let copy0: *mut i8 = malloc(size + 1usize) as *mut i8;
        if !copy0.is_null() {
            memcpy(copy0 as *mut c_void, s as *mut c_void, size);
            (*copy0.offset(size as isize)) = 0 as i8;
        }
        return copy0;
    }
    let wide0: *mut u16 = (malloc(size * size_of::<u16>()) as *mut u16);
    if wide0.is_null() {
        return null_mut::<i8>();
    }
    let n: i32 = MultiByteToWideChar(
        if codepage != 0 { codepage } else { 1252u32 },
        0u32,
        s,
        size as i32,
        wide0,
        size as i32,
    );
    let length0: i32 = if n > 0 {
        WideCharToMultiByte(
            65001u32,
            0u32,
            wide0,
            n,
            null_mut::<i8>(),
            0,
            null_mut::<i8>(),
            null_mut::<i32>(),
        )
    } else {
        0
    };
    let out: *mut i8 = ((if (length0 > 0 && length0 <= ((32u32 * 1024u32 * 1024u32) as i32)) {
        malloc((length0 as usize) + 1usize)
    } else {
        null_mut::<c_void>()
    }) as *mut i8);
    if !out.is_null() {
        WideCharToMultiByte(
            65001u32,
            0u32,
            wide0,
            n,
            out,
            length0,
            null_mut::<i8>(),
            null_mut::<i32>(),
        );
        (*out.offset(length0 as isize)) = 0 as i8;
    }
    free(wide0 as *mut c_void);
    return out;
}

unsafe fn real_value(value: *mut i8, fallback: f64) -> f64 {
    if value.is_null() {
        return fallback;
    }
    let mut end: *mut i8 = null_mut::<i8>();
    let val: f64 = strtod(value, &raw mut end);
    return (if (end != value
        && (*end) == 0
        && fpclassify(2, 1, -1i32, -2i32, 0, val as f64) <= 0
        && fabs(val) <= 1000000000000.0f64)
    {
        val
    } else {
        fallback
    });
}

unsafe fn read_records(d: *mut Decoder, source: *mut i8) -> bool {
    let mut next: *mut i8 = source;
    let mut cap: i32 = 0;
    let mut records: i32 = 0;
    'cycle1: while (*next) != 0 {
        let code: *mut i8 = line_text(&raw mut next, true);
        let mut end: *mut i8 = null_mut::<i8>();
        if code.is_null() || (*code) == 0 {
            {
                continue 'cycle1;
            }
        }
        let key: i32 = strtol(code, &raw mut end, 10);
        if (end == code || (*end as i32) != 0 || key < 0 || key > 1071) {
            return false;
        }
        let mut value: *mut i8 = line_text(&raw mut next, key != 1 && key != 3);
        if value.is_null() {
            return false;
        }
        if key != 1 && key != 3 {
            {
                let place = &raw mut value;
                *place = (*place).offset(strspn(value, c" \t".as_ptr().cast_mut()) as isize);
                *place
            };
        }
        if key == 2 || key == 6 || key == 8 {
            decode_name(value);
        }
        if key == 999 {
            {
                continue 'cycle1;
            }
        }
        if (*d).np >= MAX_PAIRS {
            return false;
        }
        if (*d).np == cap {
            cap = if cap != 0 { (cap * 2) } else { 512 };
            (*d).pairs = (resize(
                (*d).pairs as *mut c_void,
                ((cap as usize) * size_of::<Pair>()),
            ) as *mut Pair);
        }
        (*(*d).pairs.offset({
            let place = &raw mut (*d).np;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Pair {
            code: key,
            value: value,
        };
        if key == 0 {
            if {
                let place = &raw mut records;
                *place += 1;
                *place
            } > MAX_RECORDS
            {
                return false;
            }
            if _stricmp(value, c"EOF".as_ptr().cast_mut()) == 0 {
                break 'cycle1;
            }
        }
    }
    if records == 0 {
        return false;
    }
    (*d).rec = (calloc(records as usize, size_of::<Rec>()) as *mut Rec);
    if (*d).rec.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < (*d).np {
            {
                let pair: *mut Pair = (*d).pairs.offset(i as isize);
                if (*pair).code == 0 {
                    (*(*d).rec.offset({
                        let place = &raw mut (*d).nr;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Rec {
                        name: (*pair).value,
                        p: pair.offset(1isize),
                        n: 0,
                    };
                } else if (*d).nr != 0 {
                    (*(*d).rec.offset(((*d).nr - 1) as isize)).n += 1;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn field_value(r: Rec, key: i32) -> *mut i8 {
    {
        let mut i: i32 = 0;
        while i < r.n {
            if (*r.p.offset(i as isize)).code == key {
                return (*r.p.offset(i as isize)).value;
            }
            i += 1;
        }
    }
    return null_mut::<i8>();
}

unsafe fn token(r: Rec, key: i32) -> *mut i8 {
    let s: *mut i8 = field_value(r, key);
    return if !s.is_null() {
        s
    } else {
        c"".as_ptr().cast_mut()
    };
}

unsafe fn value_or(r: Rec, key: i32, fallback: f64) -> f64 {
    return real_value(field_value(r, key), fallback);
}

unsafe fn value_at(r: Rec, key: i32) -> f64 {
    return value_or(r, key, 0.0f64);
}

unsafe fn integer(r: Rec, key: i32, fallback: i32) -> i32 {
    return clamp(
        value_or(r, key, fallback as f64),
        -1000000000i32 as f64,
        1000000000.0f64,
    ) as i32;
}

unsafe fn position(r: Rec, key: i32) -> V {
    return v(value_at(r, key), value_at(r, key + 10));
}

unsafe fn entity(r: Rec, name: *mut i8) -> bool {
    return _stricmp(r.name, name) == 0;
}

unsafe fn map_dir(m: Map2, p: V) -> V {
    return add(mul(m.u, p.x), mul(m.v, p.y));
}

unsafe fn map_pos(m: Map2, p: V) -> V {
    return add(m.origin, map_dir(m, p));
}

unsafe fn composition(outer: Map2, inner: Map2) -> Map2 {
    return Map2 {
        u: map_dir(outer, inner.u),
        v: map_dir(outer, inner.v),
        origin: map_pos(outer, inner.origin),
    };
}

unsafe fn similarity(m: Map2) -> f64 {
    let x: f64 = length(m.u);
    let y: f64 = length(m.v);
    return if x >= 1e-12f64
        && y >= 1e-12f64
        && fabs(x - y) <= 1e-06f64 * fmax(x, y)
        && fabs(dot(m.u, m.v)) <= 1e-06f64 * x * y
    {
        x
    } else {
        0.0f64
    };
}

unsafe fn extrusion(r: Rec) -> Map2 {
    let mut x: f64 = value_at(r, 210);
    let mut y: f64 = value_at(r, 220);
    let mut z: f64 = value_or(r, 230, 1.0f64);
    let len: f64 = sqrt(x * x + y * y + z * z);
    if len < 1e-12f64 || (fabs(x) < 1e-12f64 && fabs(y) < 1e-12f64 && z > 0.0f64) {
        return identity;
    }
    x /= len;
    y /= len;
    z /= len;
    let vertical: bool = fabs(x) < 1.0f64 / 64.0f64 && fabs(y) < 1.0f64 / 64.0f64;
    let mut ax: f64 = if (vertical as i32) != 0 { z } else { (-y) };
    let mut ay: f64 = if (vertical as i32) != 0 { 0.0f64 } else { x };
    let mut az: f64 = if (vertical as i32) != 0 { (-x) } else { 0.0f64 };
    let size: f64 = sqrt(ax * ax + ay * ay + az * az);
    ax /= size;
    ay /= size;
    az /= size;
    return Map2 {
        u: v(ax, ay),
        v: v(y * az - z * ay, z * ax - x * az),
        origin: zeroed::<V>(),
    };
}

unsafe fn positive_sweep(mut d: f64) -> f64 {
    d = fmod(d, 2.0f64 * 3.141592653589793f64);
    if d < 0.0f64 {
        d += 2.0f64 * 3.141592653589793f64;
    }
    return if d <= 1e-12f64 {
        (2.0f64 * 3.141592653589793f64)
    } else {
        d
    };
}

#[no_mangle]
pub unsafe extern "C" fn dxf_bulge(
    a: V,
    b: V,
    bulge: f64,
    center: *mut V,
    radius: *mut f64,
    start: *mut f64,
    sweep: *mut f64,
) -> bool {
    let span0: V = sub(b, a);
    if fabs(bulge) < 1e-09f64 || length(span0) < 1e-09f64 {
        return false;
    }
    (*center) = add(
        mul(add(a, b), 0.5f64),
        mul(perp(span0), (1.0f64 / bulge - bulge) * 0.25f64),
    );
    (*radius) = dist(a, *center);
    let arm: V = sub(a, *center);
    (*start) = atan2(arm.y, arm.x);
    (*sweep) = 4.0f64 * atan(bulge);
    return true;
}

unsafe fn arc_bounds(out: *mut Bounds, c: V, radius: f64, mut angle: f64, mut sweep: f64) {
    if sweep < 0.0f64 {
        angle += sweep;
        sweep = -sweep;
    }
    include(out, add(c, rotate(v(radius, 0.0f64), angle)));
    include(out, add(c, rotate(v(radius, 0.0f64), angle + sweep)));
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let a: f64 = (i as f64) * 3.141592653589793f64 * 0.5f64;
                if positive_sweep(a - angle) <= sweep + 1e-10f64 {
                    include(out, add(c, rotate(v(radius, 0.0f64), a)));
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dxf_bounds(out: *mut Bounds, item: *mut DxfItem) {
    if (*item).kind == IMPORT_CIRCLE || (*item).kind == IMPORT_ARC {
        arc_bounds(
            out,
            (*item).anchor,
            (*item).radius,
            (*item).angle,
            if (*item).kind == IMPORT_CIRCLE {
                (2.0f64 * 3.141592653589793f64)
            } else {
                (*item).sweep
            },
        );
    } else if (*item).kind == IMPORT_PATH {
        {
            let mut i: i32 = 0;
            while i < (*item).n {
                {
                    let vertex: DxfVertex = *(*item).v.offset(i as isize);
                    include(out, vertex.pos);
                    if (vertex.bulge != 0.0 && (((*item).closed as i32) != 0 || i + 1 < (*item).n))
                    {
                        let mut c: V = zeroed::<V>();
                        let mut r: f64 = 0.0;
                        let mut a: f64 = 0.0;
                        let mut s: f64 = 0.0;
                        if dxf_bulge(
                            vertex.pos,
                            (*(*item).v.offset(((i + 1) % (*item).n) as isize)).pos,
                            vertex.bulge,
                            &raw mut c,
                            &raw mut r,
                            &raw mut a,
                            &raw mut s,
                        ) {
                            arc_bounds(out, c, r, a, s);
                        }
                    }
                }
                i += 1;
            }
        }
    } else {
        include(out, (*item).anchor);
    }
}

unsafe fn store_color(o: *mut Json, key: *mut i8, rgb: u32) {
    let mut value: [i8; 8] = [0; 8];
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 8]>(),
        c"#%06x".as_ptr().cast_mut(),
        rgb & 16777215u32,
    );
    setstr(o, key, &raw mut value as *mut i8);
}

unsafe fn layer_index(d: *mut Decoder, mut name: *mut i8) -> i32 {
    let a: *mut Json = (*(*d).file).layers;
    let mut h: u32 = 0u32;
    if (*name) == 0 {
        name = c"0".as_ptr().cast_mut();
    }
    if strlen(name) > 480usize {
        (*d).failed = true;
        return 0;
    }
    {
        let mut s: *mut i8 = name;
        while (*s) != 0 {
            h = (h ^ ((*s as u8) as u32)) * 16777619u32;
            s = s.add(1);
        }
    }
    h %= (((size_of::<[i32; 8192]>() / size_of::<i32>()) as i32) as u32);
    while (*(&raw mut (*d).layer_hash as *mut i32).offset(h as isize)) != 0 {
        let index: i32 = (*(&raw mut (*d).layer_hash as *mut i32).offset(h as isize)) - 1;
        if is(at(a, index), c"name".as_ptr().cast_mut(), name) {
            return index;
        }
        h = ((h + 1u32) % (((size_of::<[i32; 8192]>() / size_of::<i32>()) as i32) as u32));
    }
    if count(a) >= IMPORT_LAYER_LIMIT {
        (*d).failed = true;
        return 0;
    }
    let l: *mut Json = push(a, node(OBJECT));
    setstr(l, c"name".as_ptr().cast_mut(), name);
    setstr(
        l,
        c"color".as_ptr().cast_mut(),
        c"#1f1f1f".as_ptr().cast_mut(),
    );
    setbool(l, c"on".as_ptr().cast_mut(), true);
    (*(&raw mut (*d).layer_hash as *mut i32).offset(h as isize)) = count(a);
    return count(a) - 1;
}

unsafe fn dash_style(d: *mut Decoder, name: *mut i8) -> *mut i8 {
    let mut key: [i8; 256] = [0; 256];
    let mut n: i32 = 0;
    while ((*name.offset(n as isize) as i32) != 0
        && n < ((size_of::<[i8; 256]>() / size_of::<i8>()) as i32) - 1)
    {
        (*(&raw mut key as *mut i8).offset(n as isize)) =
            toupper((*name.offset(n as isize) as u8) as i32) as i8;
        n += 1;
    }
    (*(&raw mut key as *mut i8).offset(n as isize)) = 0 as i8;
    if n == 0
        || strcmp(&raw mut key as *mut i8, c"CONTINUOUS".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut key as *mut i8, c"BYLAYER".as_ptr().cast_mut()) == 0
        || strcmp(&raw mut key as *mut i8, c"BYBLOCK".as_ptr().cast_mut()) == 0
    {
        return c"".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"HIDDEN".as_ptr().cast_mut()).is_null() {
        return c"hidden".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"CENTER".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"CENTRE".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"PHANTOM".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"DASHDOT".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut key as *mut i8, c"DIVIDE".as_ptr().cast_mut()).is_null()
    {
        return c"center".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"DOT".as_ptr().cast_mut()).is_null() {
        return c"dot".as_ptr().cast_mut();
    }
    if !strstr(&raw mut key as *mut i8, c"DASH".as_ptr().cast_mut()).is_null()
        || (flag((*d).linetypes, &raw mut key as *mut i8) as i32) != 0
    {
        return c"dashed".as_ptr().cast_mut();
    }
    return c"".as_ptr().cast_mut();
}

unsafe fn true_rgb(r: Rec) -> u32 {
    return clamp(value_at(r, 420), 0.0f64, 16777215.0f64) as u32;
}

unsafe fn table_entry(d: *mut Decoder, r: Rec) {
    let name: *mut i8 = token(r, 2);
    if (*name) == 0 {
        return;
    }
    if entity(r, c"LAYER".as_ptr().cast_mut()) {
        let index: i32 = layer_index(d, name);
        if (*d).failed {
            return;
        }
        let l: *mut Json = at((*(*d).file).layers, index);
        let aci: i32 = integer(r, 62, 7);
        let lw: i32 = integer(r, 370, -3i32);
        store_color(
            l,
            c"color".as_ptr().cast_mut(),
            if !field_value(r, 420).is_null() {
                true_rgb(r)
            } else {
                cad_aci(aci)
            },
        );
        setbool(l, c"on".as_ptr().cast_mut(), aci >= 0);
        setbool(
            l,
            c"frozen".as_ptr().cast_mut(),
            (integer(r, 70, 0) & 1) != 0,
        );
        setstr(l, c"ltype".as_ptr().cast_mut(), token(r, 6));
        if lw >= 0 {
            setnum(l, c"lw".as_ptr().cast_mut(), lw as f64);
        }
    } else if entity(r, c"LTYPE".as_ptr().cast_mut()) {
        if count((*d).linetypes) >= IMPORT_LAYER_LIMIT || strlen(name) > 255usize {
            return;
        }
        {
            let mut i: i32 = 0;
            'cycle1: while i < r.n {
                if ((*r.p.offset(i as isize)).code == 49
                    && real_value((*r.p.offset(i as isize)).value, 0.0f64) < 0.0f64)
                {
                    let mut key: [i8; 256] = [0; 256];
                    {
                        let mut j: i32 = 0;
                        'cycle2: loop {
                            {
                                (*(&raw mut key as *mut i8).offset(j as isize)) =
                                    toupper((*name.offset(j as isize) as u8) as i32) as i8;
                                if (*(&raw mut key as *mut i8).offset(j as isize)) == 0 {
                                    break 'cycle2;
                                }
                            }
                            j += 1;
                        }
                    }
                    setbool((*d).linetypes, &raw mut key as *mut i8, true);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
}

unsafe fn read_header(d: *mut Decoder, r: Rec) {
    let mut key: *mut i8 = c"".as_ptr().cast_mut();
    {
        let mut i: i32 = 0;
        while i < r.n {
            {
                let item: Pair = *r.p.offset(i as isize);
                if item.code == 9 {
                    key = item.value;
                } else if item.code == 70 {
                    let x: i32 = clamp(real_value(item.value, 0.0f64), 0.0f64, 10000.0f64) as i32;
                    if _stricmp(key, c"$INSUNITS".as_ptr().cast_mut()) == 0 {
                        (*(*d).file).units = x;
                    } else if _stricmp(key, c"$MEASUREMENT".as_ptr().cast_mut()) == 0 {
                        (*(*d).file).measurement = x;
                    }
                } else if item.code == 1 && _stricmp(key, c"$ACADVER".as_ptr().cast_mut()) == 0 {
                    snprintf(
                        &raw mut (*(*d).file).version as *mut i8,
                        size_of::<[i8; 48]>(),
                        c"%s".as_ptr().cast_mut(),
                        item.value,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn by_block(a: *mut c_void, b: *mut c_void) -> i32 {
    return _stricmp((*(a as *mut Block)).name, (*(b as *mut Block)).name);
}

unsafe fn scan_file(d: *mut Decoder, first: *mut i32, end: *mut i32) -> bool {
    (*first) = {
        let value = 0;
        (*end) = value;
        value
    };
    let mut section: bool = false;
    let mut cap: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).nr && !(*d).failed {
            {
                let r: Rec = *(*d).rec.offset(i as isize);
                if !entity(r, c"SECTION".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                section = true;
                let name: *mut i8 = token(r, 2);
                let from: i32 = i + 1;
                while (i + 1 < (*d).nr
                    && !entity(
                        *(*d).rec.offset((i + 1) as isize),
                        c"ENDSEC".as_ptr().cast_mut(),
                    )
                    && !entity(
                        *(*d).rec.offset((i + 1) as isize),
                        c"SECTION".as_ptr().cast_mut(),
                    )
                    && !entity(
                        *(*d).rec.offset((i + 1) as isize),
                        c"EOF".as_ptr().cast_mut(),
                    ))
                {
                    i += 1;
                }
                if _stricmp(name, c"ENTITIES".as_ptr().cast_mut()) == 0
                    || _stricmp(name, c"BLOCKS".as_ptr().cast_mut()) == 0
                {
                    {
                        let mut k: i32 = from;
                        while k <= i {
                            {
                                let item: Rec = *(*d).rec.offset(k as isize);
                                {
                                    let mut j: i32 = 0;
                                    while j < item.n {
                                        {
                                            let key: i32 = (*item.p.offset(j as isize)).code;
                                            if (((key >= 10 && key <= 59)
                                                || (key >= 110 && key <= 149)
                                                || (key >= 210 && key <= 239))
                                                && !(fpclassify(
                                                    2,
                                                    1,
                                                    -1i32,
                                                    -2i32,
                                                    0,
                                                    real_value(
                                                        (*item.p.offset(j as isize)).value,
                                                        f32::NAN as f64,
                                                    )
                                                        as f64,
                                                ) <= 0))
                                            {
                                                return false;
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            k += 1;
                        }
                    }
                }
                if _stricmp(name, c"HEADER".as_ptr().cast_mut()) == 0 {
                    read_header(d, r);
                } else if _stricmp(name, c"TABLES".as_ptr().cast_mut()) == 0 {
                    {
                        let mut k: i32 = from;
                        while k <= i && !(*d).failed {
                            table_entry(d, *(*d).rec.offset(k as isize));
                            k += 1;
                        }
                    }
                } else if _stricmp(name, c"BLOCKS".as_ptr().cast_mut()) == 0 {
                    {
                        let mut k: i32 = from;
                        'cycle6: while k <= i {
                            {
                                let head: Rec = *(*d).rec.offset(k as isize);
                                if !entity(head, c"BLOCK".as_ptr().cast_mut()) {
                                    {
                                        k += 1;
                                        continue 'cycle6;
                                    }
                                }
                                let start: i32 = k + 1;
                                while (k <= i
                                    && !entity(
                                        *(*d).rec.offset(k as isize),
                                        c"ENDBLK".as_ptr().cast_mut(),
                                    ))
                                {
                                    k += 1;
                                }
                                let mut key: *mut i8 = token(head, 2);
                                if (*key) == 0 {
                                    key = token(head, 3);
                                }
                                if (*key) == 0 || (integer(head, 70, 0) & 4) != 0 {
                                    {
                                        k += 1;
                                        continue 'cycle6;
                                    }
                                }
                                if (*d).nb >= MAX_BLOCKS {
                                    return false;
                                }
                                if (*d).nb == cap {
                                    cap = if cap != 0 { (cap * 2) } else { 16 };
                                    (*d).blocks = (resize(
                                        (*d).blocks as *mut c_void,
                                        ((cap as usize) * size_of::<Block>()),
                                    )
                                        as *mut Block);
                                }
                                (*(*d).blocks.offset({
                                    let place = &raw mut (*d).nb;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = Block {
                                    name: key,
                                    base: position(head, 10),
                                    first: start,
                                    end: k,
                                };
                            }
                            k += 1;
                        }
                    }
                } else if _stricmp(name, c"ENTITIES".as_ptr().cast_mut()) == 0 {
                    (*first) = from;
                    (*end) = i + 1;
                }
            }
            i += 1;
        }
    }
    if (*d).nb > 1 {
        qsort(
            (*d).blocks as *mut c_void,
            (*d).nb as usize,
            size_of::<Block>(),
            by_block as *mut c_void,
        );
    }
    let layers: *mut Json = (*(*d).file).layers;
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            {
                let l: *mut Json = at(layers, i);
                let dash: *mut i8 = dash_style(d, text(l, c"ltype".as_ptr().cast_mut()));
                if (*dash) != 0 {
                    setstr(l, c"dash".as_ptr().cast_mut(), dash);
                }
            }
            i += 1;
        }
    }
    return (section as i32) != 0 && !(*d).failed;
}

unsafe fn style_item(d: *mut Decoder, r: Rec, ctx: Instance) -> DxfItem {
    let name: *mut i8 = token(r, 8);
    let line: *mut i8 = token(r, 6);
    let layer: i32 =
        if ctx.depth != 0 && ((*name) == 0 || strcmp(name, c"0".as_ptr().cast_mut()) == 0) {
            ctx.layer
        } else {
            layer_index(d, name)
        };
    let l: *mut Json = at((*(*d).file).layers, layer);
    let aci: i32 = integer(r, 62, 256);
    let lw: i32 = integer(r, 370, -1i32);
    let mut rgb: u32 = color(text(l, c"color".as_ptr().cast_mut()), 2039583u32);
    if !field_value(r, 420).is_null() {
        rgb = true_rgb(r);
    } else if aci == 0 && ctx.depth != 0 {
        rgb = ctx.color;
    } else if aci != 0 && aci != 256 {
        rgb = cad_aci(aci);
    }
    let dash: *mut i8 = if _stricmp(line, c"BYBLOCK".as_ptr().cast_mut()) == 0 {
        ctx.dash
    } else {
        dash_style(d, line)
    };
    return DxfItem {
        layer: layer,
        weight: if lw == (-2i32) { ctx.weight } else { lw },
        rgb: rgb,
        dash: if !dash.is_null() {
            dash
        } else {
            c"".as_ptr().cast_mut()
        },
        ..zeroed()
    };
}

unsafe fn dispose_item(e: *mut DxfItem) {
    free((*e).v as *mut c_void);
    (*e).v = null_mut::<DxfVertex>();
    free((*e).label as *mut c_void);
    (*e).label = null_mut::<i8>();
}

#[no_mangle]
pub unsafe extern "C" fn free_dxf(f: *mut DxfFile) {
    if f.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*f).count {
            dispose_item((*f).items.offset(i as isize));
            i += 1;
        }
    }
    free((*f).items as *mut c_void);
    drop((*f).layers);
    free(f as *mut c_void);
}

unsafe fn emit_item(d: *mut Decoder, mut e: DxfItem) {
    let f: *mut DxfFile = (*d).file;
    let bytes: usize = if !e.label.is_null() {
        strlen(e.label)
    } else {
        0usize
    };
    if e.kind == IMPORT_PATH && e.n < 2 {
        dispose_item(&raw mut e);
        return;
    }
    let mut box_: Bounds = zeroed::<Bounds>();
    dxf_bounds(&raw mut box_, &raw mut e);
    if (((*d).failed as i32) != 0
        || !box_.valid
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (box_.hi.x + box_.hi.y + box_.lo.x + box_.lo.y + e.radius + e.angle + e.height) as f64,
        ) <= 0)
        || length(box_.hi) > 1000000000000.0f64
        || length(box_.lo) > 1000000000000.0f64
        || (*f).count >= MAX_ITEMS
        || (e.n as usize) > (MAX_VERTICES as usize) - (*f).points
        || bytes > (MAX_LABEL_BYTES as usize) - (*f).text_bytes)
    {
        (*d).failed = true;
        dispose_item(&raw mut e);
        return;
    }
    if (*f).count == (*f).capacity {
        (*f).capacity = if (*f).capacity != 0 {
            ((*f).capacity * 2)
        } else {
            256
        };
        if (*f).capacity > MAX_ITEMS {
            (*f).capacity = MAX_ITEMS;
        }
        (*f).items = (resize(
            (*f).items as *mut c_void,
            (((*f).capacity as usize) * size_of::<DxfItem>()),
        ) as *mut DxfItem);
    }
    (*(*f).items.offset({
        let place = &raw mut (*f).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = e;
    (*f).points += e.n as usize;
    (*f).text_bytes += bytes;
    include(&raw mut (*f).extent, box_.lo);
    include(&raw mut (*f).extent, box_.hi);
    let l: *mut Json = at((*f).layers, e.layer);
    let n: *mut Json = get(l, c"count".as_ptr().cast_mut());
    if n.is_null() {
        setnum(l, c"count".as_ptr().cast_mut(), 1.0f64);
    } else {
        update_number(n, (*n).number + 1.0f64);
    }
}

unsafe fn spend(d: *mut Decoder, n: i32) -> bool {
    if n > (*d).budget {
        (*d).failed = true;
    } else {
        (*d).budget -= n;
    }
    return !(*d).failed;
}

unsafe fn norm_angle(mut a: f64) -> f64 {
    a = fmod(a, 2.0f64 * 3.141592653589793f64);
    if a < 0.0f64 {
        a += 2.0f64 * 3.141592653589793f64;
    }
    return if a >= 2.0f64 * 3.141592653589793f64 - 1e-12f64 {
        0.0f64
    } else {
        a
    };
}

unsafe fn direction_of(p: V) -> f64 {
    return norm_angle(atan2(p.y, p.x));
}

unsafe fn same_pos(a: V, b: V) -> bool {
    return fabs(a.x - b.x) < 1e-09f64 && fabs(a.y - b.y) < 1e-09f64;
}

unsafe fn append_vertex(d: *mut Decoder, e: *mut DxfItem, vertex: DxfVertex, unique: bool) {
    if (*d).failed {
        return;
    }
    if (unique as i32) != 0
        && (*e).n != 0
        && (same_pos((*(*e).v.offset(((*e).n - 1) as isize)).pos, vertex.pos) as i32) != 0
    {
        (*(*e).v.offset(((*e).n - 1) as isize)).bulge = vertex.bulge;
        return;
    }
    if (*e).n >= MAX_VERTICES || !spend(d, 1) {
        (*d).failed = true;
        return;
    }
    if (*e).n == 0 || ((*e).n & ((*e).n - 1)) == 0 {
        (*e).v = (resize(
            (*e).v as *mut c_void,
            (((if (*e).n != 0 { ((*e).n * 2) } else { 1 }) as usize) * size_of::<DxfVertex>()),
        ) as *mut DxfVertex);
    }
    (*(*e).v.offset({
        let place = &raw mut (*e).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = vertex;
}

unsafe fn add_pos(d: *mut Decoder, e: *mut DxfItem, pos: V) {
    append_vertex(
        d,
        e,
        DxfVertex {
            pos: pos,
            ..zeroed()
        },
        true,
    );
}

unsafe fn flatten_path(d: *mut Decoder, e: *mut DxfItem) {
    let mut flat: DxfItem = zeroed::<DxfItem>();
    {
        let mut i: i32 = 0;
        while i < (*e).n && !(*d).failed {
            {
                let a: DxfVertex = *(*e).v.offset(i as isize);
                let b: DxfVertex = *(*e).v.offset(((i + 1) % (*e).n) as isize);
                append_vertex(
                    d,
                    &raw mut flat,
                    DxfVertex {
                        pos: a.pos,
                        z: a.z,
                        bulge: 0.0f64,
                    },
                    false,
                );
                let mut c: V = zeroed::<V>();
                let mut rad: f64 = 0.0;
                let mut start: f64 = 0.0;
                let mut sweep: f64 = 0.0;
                if ((i + 1 < (*e).n || ((*e).closed as i32) != 0)
                    && (dxf_bulge(
                        a.pos,
                        b.pos,
                        a.bulge,
                        &raw mut c,
                        &raw mut rad,
                        &raw mut start,
                        &raw mut sweep,
                    ) as i32)
                        != 0)
                {
                    let n: i32 =
                        fmax(2.0f64, ceil((fabs(sweep) * 24.0f64) / 3.141592653589793f64)) as i32;
                    {
                        let mut k: i32 = 1;
                        while k < n {
                            {
                                let pt0: V = add(
                                    c,
                                    rotate(
                                        v(rad, 0.0f64),
                                        start + (sweep * (k as f64)) / (n as f64),
                                    ),
                                );
                                append_vertex(
                                    d,
                                    &raw mut flat,
                                    DxfVertex {
                                        pos: pt0,
                                        z: a.z + ((b.z - a.z) * (k as f64)) / (n as f64),
                                        bulge: 0.0f64,
                                    },
                                    false,
                                );
                            }
                            k += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    free((*e).v as *mut c_void);
    (*e).v = flat.v;
    (*e).n = flat.n;
}

unsafe fn transform_path(d: *mut Decoder, e: *mut DxfItem, m: Map2) {
    if similarity(m) == 0.0 {
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*e).n {
                if (*(*e).v.offset(i as isize)).bulge != 0.0 {
                    flatten_path(d, e);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let reversed: bool = cross(m.u, m.v) < 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            {
                (*(*e).v.offset(i as isize)).pos = map_pos(m, (*(*e).v.offset(i as isize)).pos);
                if reversed {
                    (*(*e).v.offset(i as isize)).bulge = -(*(*e).v.offset(i as isize)).bulge;
                }
            }
            i += 1;
        }
    }
}

unsafe fn conic(d: *mut Decoder, mut e: DxfItem, r: Rec, m: Map2) {
    let ellipse: bool = entity(r, c"ELLIPSE".as_ptr().cast_mut());
    let arc: bool = entity(r, c"ARC".as_ptr().cast_mut());
    let c: V = position(r, 10);
    let major: V = if (ellipse as i32) != 0 {
        position(r, 11)
    } else {
        v(value_at(r, 40), 0.0f64)
    };
    let ratio: f64 = if (ellipse as i32) != 0 {
        value_or(r, 40, 1.0f64)
    } else {
        1.0f64
    };
    let scale: f64 = similarity(m);
    if length(major) < 1e-12f64 || ratio <= 0.0f64 || (!ellipse && major.x <= 0.0f64) {
        (*(*d).file).skipped += 1;
        return;
    }
    let minor: V = mul(
        perp(major),
        (if ((ellipse as i32) != 0 && value_or(r, 230, 1.0f64) < 0.0f64) {
            (-ratio)
        } else {
            ratio
        }),
    );
    let mut start: f64 = if (ellipse as i32) != 0 {
        value_at(r, 41)
    } else {
        (if (arc as i32) != 0 {
            ((value_at(r, 50) * 3.141592653589793f64) / 180.0f64)
        } else {
            0.0f64
        })
    };
    let end: f64 = if (ellipse as i32) != 0 {
        value_or(r, 42, 2.0f64 * 3.141592653589793f64)
    } else {
        (if (arc as i32) != 0 {
            ((value_at(r, 51) * 3.141592653589793f64) / 180.0f64)
        } else {
            (2.0f64 * 3.141592653589793f64)
        })
    };
    let mut sweep: f64 = positive_sweep(end - start);
    e.anchor = map_pos(m, c);
    e.radius = length(map_dir(m, major));
    if !ellipse && scale > 0.0f64 {
        e.kind = if (arc as i32) != 0 {
            IMPORT_ARC
        } else {
            IMPORT_CIRCLE
        };
        if arc {
            e.sweep = sweep;
            e.angle = direction_of(map_dir(
                m,
                rotate(major, if cross(m.u, m.v) < 0.0f64 { end } else { start }),
            ));
        }
    } else {
        e.closed = !arc && sweep >= 2.0f64 * 3.141592653589793f64 - 1e-06f64;
        if e.closed {
            start = 0.0f64;
            sweep = 2.0f64 * 3.141592653589793f64;
            if scale > 0.0f64 {
                e.ellipse = true;
                e.angle = direction_of(map_dir(m, major));
                e.height = length(map_dir(m, minor));
            }
        }
        let n: i32 = fmax(
            (if (ellipse as i32) != 0 { 8 } else { 4 }) as f64,
            ceil((sweep * 36.0f64) / 3.141592653589793f64 - 1e-12f64),
        ) as i32;
        e.n = n + (!e.closed as i32);
        e.v = (resize(
            null_mut::<c_void>(),
            ((e.n as usize) * size_of::<DxfVertex>()),
        ) as *mut DxfVertex);
        {
            let mut k: i32 = 0;
            while k < e.n {
                {
                    let a: f64 = start + (sweep * (k as f64)) / (n as f64);
                    let point: V = add(c, add(mul(major, cos(a)), mul(minor, sin(a))));
                    (*e.v.offset(k as isize)) = DxfVertex {
                        pos: map_pos(m, point),
                        ..zeroed()
                    };
                }
                k += 1;
            }
        }
    }
    emit_item(d, e);
}

unsafe fn upright(r: Rec) -> bool {
    return value_or(r, 230, 1.0f64) > 0.0f64
        && fabs(value_at(r, 210)) < 1e-09f64
        && fabs(value_at(r, 220)) < 1e-09f64;
}

unsafe fn lightweight_path(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance, leader: bool) {
    e.closed = !leader && (integer(r, 70, 0) & 1) != 0;
    let mut a: DxfVertex = zeroed::<DxfVertex>();
    let mut pending: bool = false;
    let z: f64 = if ctx.depth == 0 && !leader && (upright(r) as i32) != 0 {
        value_at(r, 38)
    } else {
        0.0f64
    };
    {
        let mut i: i32 = 0;
        while i < r.n && !(*d).failed {
            {
                let p: Pair = *r.p.offset(i as isize);
                if p.code == 10 {
                    if pending {
                        append_vertex(d, &raw mut e, a, !leader);
                    }
                    a = DxfVertex {
                        pos: v(real_value(p.value, 0.0f64), 0.0f64),
                        z: z,
                        bulge: 0.0f64,
                    };
                    pending = true;
                } else if p.code == 20 {
                    a.pos.y = real_value(p.value, 0.0f64);
                } else if !leader && p.code == 42 {
                    a.bulge = real_value(p.value, 0.0f64);
                }
            }
            i += 1;
        }
    }
    if pending {
        append_vertex(d, &raw mut e, a, !leader);
    }
    transform_path(
        d,
        &raw mut e,
        if (leader as i32) != 0 {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        },
    );
    emit_item(d, e);
}

unsafe fn mesh_face(r: Rec) -> bool {
    let vf: i32 = integer(r, 70, 0);
    return (vf & 128) != 0 && (vf & 64) == 0;
}

unsafe fn poly_mesh(
    d: *mut Decoder,
    mut style: DxfItem,
    r: Rec,
    ctx: Instance,
    flags: i32,
    start: i32,
    end: i32,
) {
    let mut verts: DxfItem = zeroed::<DxfItem>();
    style.mesh = ctx.depth == 0;
    {
        let mut i: i32 = start;
        while i < end && !(*d).failed {
            {
                let vtx: Rec = *(*d).rec.offset(i as isize);
                if !((flags & 64) != 0 && (mesh_face(vtx) as i32) != 0) {
                    append_vertex(
                        d,
                        &raw mut verts,
                        DxfVertex {
                            pos: map_pos(ctx.map, position(vtx, 10)),
                            z: if ctx.depth != 0 {
                                0.0f64
                            } else {
                                value_at(vtx, 30)
                            },
                            ..zeroed()
                        },
                        false,
                    );
                }
            }
            i += 1;
        }
    }
    if (flags & 64) != 0 {
        {
            let mut i: i32 = start;
            'cycle2: while i < end && !(*d).failed {
                {
                    let face: Rec = *(*d).rec.offset(i as isize);
                    if !mesh_face(face) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let mut e: DxfItem = style;
                    e.closed = true;
                    {
                        let mut j: i32 = 71;
                        while j <= 74 {
                            {
                                let index: i32 = abs(integer(face, j, 0)) - 1;
                                if index >= 0 && index < verts.n {
                                    append_vertex(
                                        d,
                                        &raw mut e,
                                        *verts.v.offset(index as isize),
                                        false,
                                    );
                                }
                            }
                            j += 1;
                        }
                    }
                    emit_item(d, e);
                }
                i += 1;
            }
        }
    } else if verts.n != 0 {
        let cols: i32 = clamp(integer(r, 72, 1) as f64, 1.0f64, verts.n as f64) as i32;
        let rows: i32 = clamp(
            integer(r, 71, 1) as f64,
            1.0f64,
            (((verts.n + cols) - 1) / cols) as f64,
        ) as i32;
        {
            let mut k: i32 = 0;
            while k < rows + cols && !(*d).failed {
                {
                    let row: bool = k < rows;
                    let mut e: DxfItem = style;
                    e.closed = (flags & (if (row as i32) != 0 { 32 } else { 1 })) != 0;
                    {
                        let mut i: i32 = 0;
                        'cycle5: while (i < (if (row as i32) != 0 { cols } else { rows })) {
                            {
                                let j: i32 = if (row as i32) != 0 {
                                    (k * cols + i)
                                } else {
                                    (i * cols + (k - rows))
                                };
                                if j >= verts.n {
                                    break 'cycle5;
                                }
                                append_vertex(d, &raw mut e, *verts.v.offset(j as isize), false);
                            }
                            i += 1;
                        }
                    }
                    emit_item(d, e);
                }
                k += 1;
            }
        }
    }
    dispose_item(&raw mut verts);
}

unsafe fn polyline(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance, start: i32, end: i32) {
    let flags: i32 = integer(r, 70, 0);
    if (flags & (16 | 64)) != 0 {
        poly_mesh(d, e, r, ctx, flags, start, end);
        return;
    }
    let poly3d: bool = (flags & 8) != 0;
    let elev: f64 = if ctx.depth == 0 && (upright(r) as i32) != 0 {
        value_at(r, 30)
    } else {
        0.0f64
    };
    e.closed = (flags & 1) != 0;
    {
        let mut i: i32 = start;
        'cycle1: while i < end && !(*d).failed {
            {
                let vr: Rec = *(*d).rec.offset(i as isize);
                if (integer(vr, 70, 0) & 16) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = if ctx.depth == 0 && (poly3d as i32) != 0 {
                    value_at(vr, 30)
                } else {
                    elev
                };
                append_vertex(
                    d,
                    &raw mut e,
                    DxfVertex {
                        pos: position(vr, 10),
                        z: z,
                        bulge: if (poly3d as i32) != 0 {
                            0.0f64
                        } else {
                            value_at(vr, 42)
                        },
                    },
                    true,
                );
            }
            i += 1;
        }
    }
    transform_path(
        d,
        &raw mut e,
        if (poly3d as i32) != 0 {
            ctx.map
        } else {
            composition(ctx.map, extrusion(r))
        },
    );
    emit_item(d, e);
}

unsafe fn solid_face(d: *mut Decoder, mut e: DxfItem, r: Rec, ctx: Instance) {
    let m: Map2 = ctx.map;
    e.fill = !entity(r, c"3DFACE".as_ptr().cast_mut());
    e.mesh = ctx.depth == 0 && !e.fill;
    e.closed = true;
    let fourth: bool = !field_value(r, 13).is_null()
        && (!same_pos(position(r, 12), position(r, 13))
            || ((e.mesh as i32) != 0
                && !field_value(r, 33).is_null()
                && value_at(r, 32) != value_at(r, 33)));
    let mut keys: [i32; 4] = [
        10,
        11,
        if (e.fill as i32) != 0 && (fourth as i32) != 0 {
            13
        } else {
            12
        },
        if (e.fill as i32) != 0 { 12 } else { 13 },
    ];
    {
        let mut i: i32 = 0;
        while (i < 3 + (fourth as i32)) {
            append_vertex(
                d,
                &raw mut e,
                DxfVertex {
                    pos: position(r, *(&raw mut keys as *mut i32).offset(i as isize)),
                    z: if (e.mesh as i32) != 0 {
                        value_at(r, (*(&raw mut keys as *mut i32).offset(i as isize)) + 20)
                    } else {
                        0.0f64
                    },
                    ..zeroed()
                },
                false,
            );
            i += 1;
        }
    }
    transform_path(
        d,
        &raw mut e,
        if (e.fill as i32) != 0 {
            composition(m, extrusion(r))
        } else {
            m
        },
    );
    emit_item(d, e);
}

/* Work in UTF-16 so pairs of DXF Unicode escapes survive as one character. */

unsafe fn hex_digit(c: u16) -> i32 {
    if ((c as i32) >= (48u16 as i32) && (c as i32) <= (57u16 as i32)) {
        return (c as i32) - (48u16 as i32);
    }
    if ((c as i32) >= (65u16 as i32) && (c as i32) <= (70u16 as i32)) {
        return ((c as i32) - (65u16 as i32)) + 10;
    }
    if ((c as i32) >= (97u16 as i32) && (c as i32) <= (102u16 as i32)) {
        return ((c as i32) - (97u16 as i32)) + 10;
    }
    return -1i32;
}

unsafe fn decode_codes(mut s: *mut u16, label: bool) {
    let mut out: *mut u16 = s;
    'cycle1: while (*s) != 0 {
        if (*s as i32) == (92u16 as i32)
            && (*s.offset(1isize) as i32) == 85
            && (*s.offset(2isize) as i32) == 43
        {
            let mut code: i32 = 0;
            let mut i: i32 = 3;
            'cycle2: while i <= 6 {
                {
                    let x: i32 = hex_digit(*s.offset(i as isize));
                    if x < 0 {
                        break 'cycle2;
                    }
                    code = code * 16 + x;
                }
                i += 1;
            }
            if i == 7 {
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = (if code != 0 { code } else { 65533 }) as u16;
                {
                    let place = &raw mut s;
                    *place = (*place).offset(7isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
        }
        if (label as i32) != 0
            && (*s as i32) == 37
            && (*s.offset(1isize) as i32) == 37
            && (*s.offset(2isize) as i32) != 0
        {
            let c: u16 = *s.offset(2isize);
            if !wcschr(wide_ptr!("dDpPcC%"), c).is_null() {
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = (if (c as i32) == 37 {
                    (37u16 as i32)
                } else {
                    (if (c as i32) == 112 || (c as i32) == 80 {
                        (177u16 as i32)
                    } else {
                        (if (c as i32) == 100 || (c as i32) == 68 {
                            (176u16 as i32)
                        } else {
                            (8960u16 as i32)
                        })
                    })
                }) as u16;
                {
                    let place = &raw mut s;
                    *place = (*place).offset(3isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
            if !wcschr(wide_ptr!("uUoOkK"), c).is_null() {
                {
                    let place = &raw mut s;
                    *place = (*place).offset(3isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
            if ((c as i32) >= 48
                && (c as i32) <= 57
                && (*s.offset(3isize) as i32) >= 48
                && (*s.offset(3isize) as i32) <= 57
                && (*s.offset(4isize) as i32) >= 48
                && (*s.offset(4isize) as i32) <= 57)
            {
                let code: i32 = (100 * ((c as i32) - 48)
                    + 10 * ((*s.offset(3isize) as i32) - 48)
                    + (*s.offset(4isize) as i32))
                    - 48;
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = (if code != 0 { code } else { 65533 }) as u16;
                {
                    let place = &raw mut s;
                    *place = (*place).offset(5isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
        }
        (*{
            let place = &raw mut out;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = *{
            let place = &raw mut s;
            let old = *place;
            *place = (*place).add(1);
            old
        };
    }
    (*out) = 0u16;
}

unsafe fn white(c: u16) -> bool {
    return (c as i32) == 32 || (c as i32) == 9 || (c as i32) == 13;
}

unsafe fn strip_mtext(mut s: *mut u16) {
    let start: *mut u16 = s;
    let mut out: *mut u16 = s;
    let mut end: *mut u16 = null_mut::<u16>();
    'cycle1: while (*s) != 0 {
        if (*s as i32) == 123 || (*s as i32) == 125 {
            s = s.add(1);
            {
                continue 'cycle1;
            }
        }
        if (*s as i32) == 92 && (*s.offset(1isize) as i32) != 0 {
            let key: u16 = *s.offset(1isize);
            if !wcschr(wide_ptr!("\\{}~"), key).is_null() {
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = (if (key as i32) == 126 {
                    32
                } else {
                    (key as i32)
                }) as u16;
                {
                    let place = &raw mut s;
                    *place = (*place).offset(2isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
            if !wcschr(wide_ptr!("PNX"), key).is_null() {
                while out > start && (white(*out.offset(-1i32 as isize)) as i32) != 0 {
                    out = out.sub(1);
                }
                if out > start {
                    (*{
                        let place = &raw mut out;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = 10u16;
                }
                {
                    let place = &raw mut s;
                    *place = (*place).offset(2isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
            if !wcschr(wide_ptr!("LlOoKk"), key).is_null() {
                {
                    let place = &raw mut s;
                    *place = (*place).offset(2isize);
                    *place
                };
                {
                    continue 'cycle1;
                }
            }
            if !wcschr(wide_ptr!("ACcFfHQTWpS"), key).is_null() {
                if end.is_null() || end < s {
                    end = wcschr(s, 59u16);
                }
                if !end.is_null() && end > s {
                    if (key as i32) == 83 {
                        {
                            let place = &raw mut s;
                            *place = (*place).offset(2isize);
                            *place
                        };
                        while (s < end && (white(*s) as i32) != 0) {
                            s = s.add(1);
                        }
                        while s < end && wcschr(wide_ptr!("^/#"), *s).is_null() {
                            (*{
                                let place = &raw mut out;
                                let old = *place;
                                *place = (*place).add(1);
                                old
                            }) = *{
                                let place = &raw mut s;
                                let old = *place;
                                *place = (*place).add(1);
                                old
                            };
                        }
                        if s < end {
                            while out > start && (white(*out.offset(-1i32 as isize)) as i32) != 0 {
                                out = out.sub(1);
                            }
                            (*{
                                let place = &raw mut out;
                                let old = *place;
                                *place = (*place).add(1);
                                old
                            }) = 47u16;
                            s = s.add(1);
                            while (s < end && (white(*s) as i32) != 0) {
                                s = s.add(1);
                            }
                            while s < end {
                                (*{
                                    let place = &raw mut out;
                                    let old = *place;
                                    *place = (*place).add(1);
                                    old
                                }) = *{
                                    let place = &raw mut s;
                                    let old = *place;
                                    *place = (*place).add(1);
                                    old
                                };
                            }
                            while out > start && (white(*out.offset(-1i32 as isize)) as i32) != 0 {
                                out = out.sub(1);
                            }
                        }
                    }
                    s = end.offset(1isize);
                    end = null_mut::<u16>();
                    {
                        continue 'cycle1;
                    }
                }
                end = s.offset(wcslen(s) as isize);
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = *{
                    let place = &raw mut s;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                };
                while (*s) != 0 {
                    (*{
                        let place = &raw mut out;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = *{
                        let place = &raw mut s;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    };
                }
                break 'cycle1;
            }
        }
        (*{
            let place = &raw mut out;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = *{
            let place = &raw mut s;
            let old = *place;
            *place = (*place).add(1);
            old
        };
    }
    while out > start
        && ((white(*out.offset(-1i32 as isize)) as i32) != 0
            || (*out.offset(-1i32 as isize) as i32) == 10)
    {
        out = out.sub(1);
    }
    (*out) = 0u16;
}

unsafe fn wrap_label(mut s: *mut u16, limit: i32) {
    if limit < 4 {
        return;
    }
    let mut line: *mut u16 = s;
    let mut space: *mut u16 = null_mut::<u16>();
    while (*s) != 0 {
        {
            if (*s as i32) == 10 {
                line = s.offset(1isize);
                space = null_mut::<u16>();
            } else if (*s as i32) == 32 {
                space = s;
            } else if !space.is_null() && space > line && s.offset_from(line) >= (limit as isize) {
                (*space) = 10u16;
                line = space.offset(1isize);
                space = null_mut::<u16>();
            }
        }
        s = s.add(1);
    }
}

unsafe fn label_value(d: *mut Decoder, r: Rec, multi: bool, height: f64) -> *mut i8 {
    let last: *mut i8 = token(r, 1);
    let mut bytes: usize = strlen(last);
    if multi {
        {
            let mut i: i32 = 0;
            while i < r.n {
                if (*r.p.offset(i as isize)).code == 3 {
                    bytes += strlen((*r.p.offset(i as isize)).value);
                }
                i += 1;
            }
        }
    }
    if bytes == 0 {
        return null_mut::<i8>();
    }
    if bytes > (MAX_LABEL as usize) || !spend(d, bytes as i32) {
        (*d).failed = true;
        return null_mut::<i8>();
    }
    let raw: *mut i8 = (resize(null_mut::<c_void>(), bytes + 1usize) as *mut i8);
    let mut q: *mut i8 = raw;
    if multi {
        {
            let mut i: i32 = 0;
            while i < r.n {
                if (*r.p.offset(i as isize)).code == 3 {
                    let n: usize = strlen((*r.p.offset(i as isize)).value);
                    memcpy(
                        q as *mut c_void,
                        (*r.p.offset(i as isize)).value as *mut c_void,
                        n,
                    );
                    {
                        let place = &raw mut q;
                        *place = (*place).offset(n as isize);
                        *place
                    };
                }
                i += 1;
            }
        }
    }
    memcpy(q as *mut c_void, last as *mut c_void, strlen(last) + 1usize);
    let w: *mut u16 =
        (resize(null_mut::<c_void>(), (bytes + 1usize) * size_of::<u16>()) as *mut u16);
    wide(w, (bytes as i32) + 1, raw);
    free(raw as *mut c_void);
    decode_codes(w, true);
    if multi {
        strip_mtext(w);
        if height > 0.0f64 {
            wrap_label(
                w,
                clamp(
                    value_at(r, 41) / (height * 0.62f64),
                    0.0f64,
                    MAX_LABEL as f64,
                ) as i32,
            );
        }
    }
    let size: i32 = WideCharToMultiByte(
        65001u32,
        0u32,
        w,
        -1i32,
        null_mut::<i8>(),
        0,
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    let mut value: *mut i8 = null_mut::<i8>();
    if size > 1 && (*w.offset(wcsspn(w, wide_ptr!(" \r\n\t")) as isize) as i32) != 0 {
        value = (resize(null_mut::<c_void>(), size as usize) as *mut i8);
        WideCharToMultiByte(
            65001u32,
            0u32,
            w,
            -1i32,
            value,
            size,
            null_mut::<i8>(),
            null_mut::<i32>(),
        );
    }
    free(w as *mut c_void);
    return value;
}

unsafe fn text_entity(d: *mut Decoder, mut e: DxfItem, r: Rec, mut m: Map2) {
    let multi: bool = entity(r, c"MTEXT".as_ptr().cast_mut());
    if (entity(r, c"ATTRIB".as_ptr().cast_mut()) as i32) != 0 && (integer(r, 70, 0) & 1) != 0 {
        return;
    }
    let h: f64 = value_or(r, 40, 1.0f64);
    let mut a: f64 = (value_at(r, 50) * 3.141592653589793f64) / 180.0f64;
    e.label = label_value(d, r, multi, h);
    if e.label.is_null() {
        return;
    }
    e.kind = IMPORT_LABEL;
    let mut pivot: V = position(r, 10);
    if multi {
        let attachment: i32 = (clamp(integer(r, 71, 1) as f64, 1.0f64, 9.0f64) as i32) - 1;
        e.align = attachment % 3;
        e.baseline = 2 - attachment / 3;
        if !field_value(r, 11).is_null() {
            a = atan2(value_at(r, 21), value_at(r, 11));
        }
    } else {
        let horizontal: i32 = integer(r, 72, 0);
        let vertical: i32 = integer(r, 73, 0);
        if (horizontal != 0 || vertical != 0)
            && horizontal != 3
            && horizontal != 5
            && !field_value(r, 11).is_null()
        {
            pivot = position(r, 11);
        }
        e.align = if horizontal == 1 || horizontal == 4 {
            1
        } else {
            (if horizontal == 2 { 2 } else { 0 })
        };
        e.baseline = if horizontal == 4 || vertical == 2 {
            1
        } else {
            (if vertical == 3 { 2 } else { 0 })
        };
        m = composition(m, extrusion(r));
    }
    let dir: V = v(cos(a), sin(a));
    e.anchor = map_pos(m, pivot);
    e.angle = direction_of(map_dir(m, dir));
    let scale: f64 = length(map_dir(m, perp(dir)));
    e.height = if h > 0.0f64 {
        (h * (if scale > 0.0f64 { scale } else { 1.0f64 }))
    } else {
        1.0f64
    };
    emit_item(d, e);
}

/* Evaluate rational splines in homogeneous coordinates with de Boor's algorithm.
Control vertices here use z as the weight, not a survey elevation. */

unsafe fn sample_spline(
    d: *mut Decoder,
    out: *mut DxfItem,
    ctrl: DxfItem,
    degree: i32,
    knots: *mut f64,
    nk: i32,
    limit: i32,
    unique: bool,
) {
    if (degree < 1
        || degree > 32
        || ctrl.n <= degree
        || nk != ctrl.n + degree + 1
        || (*knots.offset(ctrl.n as isize)) <= (*knots.offset(degree as isize)))
    {
        {
            let mut i: i32 = 0;
            while i < ctrl.n {
                append_vertex(
                    d,
                    out,
                    DxfVertex {
                        pos: (*ctrl.v.offset(i as isize)).pos,
                        ..zeroed()
                    },
                    unique,
                );
                i += 1;
            }
        }
        return;
    }
    let n: i32 = clamp((ctrl.n * 8) as f64, 16.0f64, limit as f64) as i32;
    if !spend(d, ((n + 1) * degree * (degree + 1)) / 2) {
        return;
    }
    let start: f64 = *knots.offset(degree as isize);
    let dt: f64 = (*knots.offset(ctrl.n as isize)) - start;
    let mut k: i32 = degree;
    {
        let mut s: i32 = 0;
        while s <= n && !(*d).failed {
            {
                let t: f64 = if s == n {
                    (*knots.offset(ctrl.n as isize))
                } else {
                    (start + (dt * (s as f64)) / (n as f64))
                };
                while (k < ctrl.n - 1
                    && (*knots.offset((k + 1) as isize)) <= t
                    && (*knots.offset((k + 1) as isize)) < (*knots.offset(ctrl.n as isize)))
                {
                    k += 1;
                }
                let mut coords: [V; 33] = [zeroed::<V>(); 33];
                let mut w: [f64; 33] = [0.0; 33];
                {
                    let mut j: i32 = 0;
                    while j <= degree {
                        {
                            let vertex: DxfVertex = *ctrl.v.offset(((k - degree) + j) as isize);
                            (*(&raw mut w as *mut f64).offset(j as isize)) = vertex.z;
                            (*(&raw mut coords as *mut V).offset(j as isize)) =
                                mul(vertex.pos, *(&raw mut w as *mut f64).offset(j as isize));
                        }
                        j += 1;
                    }
                }
                {
                    let mut step: i32 = 1;
                    while step <= degree {
                        {
                            {
                                let mut j: i32 = degree;
                                while j >= step {
                                    {
                                        let i: i32 = (k - degree) + j;
                                        let delta: f64 = (*knots
                                            .offset((((i + degree) - step) + 1) as isize))
                                            - (*knots.offset(i as isize));
                                        let u: f64 = if delta != 0.0 {
                                            ((t - (*knots.offset(i as isize))) / delta)
                                        } else {
                                            0.0f64
                                        };
                                        (*(&raw mut coords as *mut V).offset(j as isize)) = add(
                                            mul(
                                                *(&raw mut coords as *mut V)
                                                    .offset((j - 1) as isize),
                                                1.0f64 - u,
                                            ),
                                            mul(*(&raw mut coords as *mut V).offset(j as isize), u),
                                        );
                                        (*(&raw mut w as *mut f64).offset(j as isize)) = (1.0f64
                                            - u)
                                            * (*(&raw mut w as *mut f64).offset((j - 1) as isize))
                                            + u * (*(&raw mut w as *mut f64).offset(j as isize));
                                    }
                                    j -= 1;
                                }
                            }
                        }
                        step += 1;
                    }
                }
                let point: V = mul(
                    *(&raw mut coords as *mut V).offset(degree as isize),
                    if (*(&raw mut w as *mut f64).offset(degree as isize)) != 0.0 {
                        (1.0f64 / (*(&raw mut w as *mut f64).offset(degree as isize)))
                    } else {
                        1.0f64
                    },
                );
                append_vertex(
                    d,
                    out,
                    DxfVertex {
                        pos: point,
                        ..zeroed()
                    },
                    unique,
                );
            }
            s += 1;
        }
    }
}

unsafe fn sample_fit_points(d: *mut Decoder, out: *mut DxfItem, fit: DxfItem) {
    if fit.n < 3 {
        {
            let mut i: i32 = 0;
            while i < fit.n {
                add_pos(d, out, (*fit.v.offset(i as isize)).pos);
                i += 1;
            }
        }
        return;
    }
    add_pos(d, out, (*fit.v.offset(0isize)).pos);
    {
        let mut i: i32 = 0;
        while i + 1 < fit.n && !(*d).failed {
            {
                let a: V = (*fit.v.offset((if i != 0 { (i - 1) } else { 0 }) as isize)).pos;
                let b: V = (*fit.v.offset(i as isize)).pos;
                let c: V = (*fit.v.offset((i + 1) as isize)).pos;
                let end: V = (*fit
                    .v
                    .offset((if i + 2 < fit.n { (i + 2) } else { (i + 1) }) as isize))
                .pos;
                {
                    let mut s: i32 = 1;
                    while s <= 8 {
                        {
                            let t: f64 = (s as f64) / 8.0f64;
                            let t2: f64 = t * t;
                            let t3: f64 = t2 * t;
                            let pos: V = add(
                                add(
                                    mul(a, ((-t) + 2.0f64 * t2) - t3),
                                    mul(b, (2.0f64 - 5.0f64 * t2) + 3.0f64 * t3),
                                ),
                                add(
                                    mul(c, (t + 4.0f64 * t2) - 3.0f64 * t3),
                                    mul(end, (-t2) + t3),
                                ),
                            );
                            append_vertex(
                                d,
                                out,
                                DxfVertex {
                                    pos: mul(pos, 0.5f64),
                                    ..zeroed()
                                },
                                false,
                            );
                        }
                        s += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn spline_entity(d: *mut Decoder, mut e: DxfItem, r: Rec, m: Map2) {
    let mut ctrl: DxfItem = zeroed::<DxfItem>();
    let mut fit: DxfItem = zeroed::<DxfItem>();
    let degree: i32 = integer(r, 71, 3);
    let mut nk: i32 = 0;
    let mut nw: i32 = 0;
    let values: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((r.n + 1) as usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < r.n && !(*d).failed {
            {
                let p: Pair = *r.p.offset(i as isize);
                if p.code == 10 || p.code == 11 {
                    append_vertex(
                        d,
                        if p.code == 10 {
                            (&raw mut ctrl)
                        } else {
                            (&raw mut fit)
                        },
                        DxfVertex {
                            pos: v(real_value(p.value, 0.0f64), 0.0f64),
                            z: 1.0f64,
                            bulge: 0.0f64,
                        },
                        false,
                    );
                } else if p.code == 20 && ctrl.n != 0 {
                    (*ctrl.v.offset((ctrl.n - 1) as isize)).pos.y = real_value(p.value, 0.0f64);
                } else if p.code == 21 && fit.n != 0 {
                    (*fit.v.offset((fit.n - 1) as isize)).pos.y = real_value(p.value, 0.0f64);
                } else if p.code == 40 {
                    (*values.offset({
                        let place = &raw mut nk;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = real_value(p.value, 0.0f64);
                } else if p.code == 41 {
                    (*values.offset(
                        (r.n - 1 - {
                            let place = &raw mut nw;
                            let old = *place;
                            *place += 1;
                            old
                        }) as isize,
                    )) = real_value(p.value, 1.0f64);
                }
            }
            i += 1;
        }
    }
    if nw == ctrl.n {
        {
            let mut i: i32 = 0;
            while i < ctrl.n {
                (*ctrl.v.offset(i as isize)).z = *values.offset((r.n - 1 - i) as isize);
                i += 1;
            }
        }
    }
    e.closed = (integer(r, 70, 0) & 1) != 0;
    if fit.n >= 2 && (degree < 1 || degree > 32 || ctrl.n <= degree || nk != ctrl.n + degree + 1) {
        sample_fit_points(d, &raw mut e, fit);
    } else {
        sample_spline(d, &raw mut e, ctrl, degree, values, nk, 512, false);
    }
    free(values as *mut c_void);
    dispose_item(&raw mut fit);
    dispose_item(&raw mut ctrl);
    transform_path(d, &raw mut e, m);
    emit_item(d, e);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Cursor {
    pub p: *mut Pair,
    pub n: i32,
}
unsafe fn next_key(s: *mut Cursor, key: i32) -> bool {
    return (*s).n != 0 && (*(*s).p).code == key;
}

unsafe fn seek_key(s: *mut Cursor, key: i32) -> bool {
    while (*s).n != 0 && !next_key(s, key) {
        {
            let place = &raw mut (*s).p;
            let old = *place;
            *place = (*place).add(1);
            old
        };
        (*s).n -= 1;
    }
    return (*s).n > 0;
}

unsafe fn consume(s: *mut Cursor, key: i32, fallback: f64) -> f64 {
    if !next_key(s, key) {
        return fallback;
    }
    (*s).n -= 1;
    return real_value(
        (*{
            let place = &raw mut (*s).p;
            let old = *place;
            *place = (*place).add(1);
            old
        })
        .value,
        fallback,
    );
}

unsafe fn qty(s: *mut Cursor, key: i32) -> i32 {
    let val: f64 = consume(s, key, 0.0f64);
    return clamp(val, 0.0f64, (*s).n as f64) as i32;
}

unsafe fn pair_pos(s: *mut Cursor, key: i32) -> V {
    let x: f64 = consume(s, key, 0.0f64);
    return v(x, consume(s, key + 10, 0.0f64));
}

unsafe fn boundary_spline(d: *mut Decoder, s: *mut Cursor, e: *mut DxfItem) {
    let degree: i32 = clamp(consume(s, 94, 3.0f64), 1.0f64, 33.0f64) as i32;
    let rational: bool = consume(s, 73, 0.0f64) != 0.0f64;
    consume(s, 74, 0.0f64);
    let nk: i32 = qty(s, 95);
    let nc: i32 = qty(s, 96);
    let mut used: i32 = 0;
    let mut knots: *mut f64 = null_mut::<f64>();
    let mut ctrl: DxfItem = zeroed::<DxfItem>();
    while (used < nk && (next_key(s, 40) as i32) != 0) {
        if used == 0 || (used & (used - 1)) == 0 {
            knots = (resize(
                knots as *mut c_void,
                (((if used != 0 { (2 * used) } else { 1 }) as usize) * size_of::<f64>()),
            ) as *mut f64);
        }
        (*knots.offset({
            let place = &raw mut used;
            let old = *place;
            *place += 1;
            old
        } as isize)) = consume(s, 40, 0.0f64);
    }
    {
        let mut i: i32 = 0;
        while (i < nc && (next_key(s, 10) as i32) != 0 && !(*d).failed) {
            {
                let c: V = pair_pos(s, 10);
                append_vertex(
                    d,
                    &raw mut ctrl,
                    DxfVertex {
                        pos: c,
                        z: if (rational as i32) != 0 {
                            consume(s, 42, 1.0f64)
                        } else {
                            1.0f64
                        },
                        bulge: 0.0f64,
                    },
                    false,
                );
            }
            i += 1;
        }
    }
    let mut fit: DxfItem = zeroed::<DxfItem>();
    if (next_key(s, 97) as i32) != 0
        && (real_value((*(*s).p).value, -1i32 as f64) == 0.0f64
            || ((*s).n > 1 && (*(*s).p.offset(1isize)).code == 11))
    {
        let nf: i32 = qty(s, 97);
        {
            let mut i: i32 = 0;
            while (i < nf && (next_key(s, 11) as i32) != 0 && !(*d).failed) {
                append_vertex(
                    d,
                    &raw mut fit,
                    DxfVertex {
                        pos: pair_pos(s, 11),
                        ..zeroed()
                    },
                    false,
                );
                i += 1;
            }
        }
    }
    if next_key(s, 12) {
        pair_pos(s, 12);
    }
    if next_key(s, 13) {
        pair_pos(s, 13);
    }
    if fit.n >= 2 && (degree > 32 || ctrl.n <= degree || used != ctrl.n + degree + 1) {
        sample_fit_points(d, e, fit);
    } else {
        sample_spline(d, e, ctrl, degree, knots, used, 256, true);
    }
    dispose_item(&raw mut fit);
    free(knots as *mut c_void);
    dispose_item(&raw mut ctrl);
}

unsafe fn boundary_arc(d: *mut Decoder, s: *mut Cursor, e: *mut DxfItem, ellipse: bool) {
    let c: V = pair_pos(s, 10);
    let major: V = if (ellipse as i32) != 0 {
        pair_pos(s, 11)
    } else {
        v(consume(s, 40, 0.0f64), 0.0f64)
    };
    let ratio: f64 = if (ellipse as i32) != 0 {
        consume(s, 40, 1.0f64)
    } else {
        1.0f64
    };
    let minor: V = mul(perp(major), ratio);
    let mut a: f64 = (consume(s, 50, 0.0f64) * 3.141592653589793f64) / 180.0f64;
    let mut end: f64 = (consume(s, 51, 0.0f64) * 3.141592653589793f64) / 180.0f64;
    if (ellipse as i32) != 0 && ratio > 0.0f64 {
        a = atan2(sin(a), ratio * cos(a));
        end = atan2(sin(end), ratio * cos(end));
    }
    let dir: f64 = (if consume(s, 73, 1.0f64) != 0.0 {
        1
    } else {
        (-1i32)
    }) as f64;
    let sweep: f64 = positive_sweep(end - a);
    let count0: i32 = fmax(
        (if (ellipse as i32) != 0 { 6 } else { 4 }) as f64,
        ceil((sweep * 30.0f64) / 3.141592653589793f64 - 1e-12f64),
    ) as i32;
    {
        let mut i: i32 = 0;
        while i <= count0 {
            {
                let t: f64 = dir * (a + (sweep * (i as f64)) / (count0 as f64));
                add_pos(d, e, add(c, add(mul(major, cos(t)), mul(minor, sin(t)))));
            }
            i += 1;
        }
    }
}

unsafe fn boundary(d: *mut Decoder, s: *mut Cursor, e: *mut DxfItem) {
    let flags: i32 = clamp(consume(s, 92, 0.0f64), 0.0f64, 65535.0f64) as i32;
    (*e).closed = true;
    if (flags & 2) != 0 {
        let bulges: bool = consume(s, 72, 0.0f64) != 0.0f64;
        consume(s, 73, 0.0f64);
        let n: i32 = qty(s, 93);
        {
            let mut i: i32 = 0;
            while (i < n && (next_key(s, 10) as i32) != 0 && !(*d).failed) {
                {
                    let pos: V = pair_pos(s, 10);
                    let b: f64 = if (bulges as i32) != 0 {
                        consume(s, 42, 0.0f64)
                    } else {
                        0.0f64
                    };
                    append_vertex(
                        d,
                        e,
                        DxfVertex {
                            pos: pos,
                            z: 0.0f64,
                            bulge: b,
                        },
                        false,
                    );
                }
                i += 1;
            }
        }
        if bulges {
            flatten_path(d, e);
        }
    } else {
        let n: i32 = qty(s, 93);
        {
            let mut i: i32 = 0;
            'cycle2: while (i < n && (next_key(s, 72) as i32) != 0 && !(*d).failed) {
                {
                    let type_: f64 = consume(s, 72, 0.0f64);
                    if type_ == 1.0f64 {
                        add_pos(d, e, pair_pos(s, 10));
                        add_pos(d, e, pair_pos(s, 11));
                    } else if type_ == 2.0f64 || type_ == 3.0f64 {
                        boundary_arc(d, s, e, type_ == 3.0f64);
                    } else if type_ == 4.0f64 {
                        boundary_spline(d, s, e);
                    } else {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    if (*e).n > 1
        && (same_pos(
            (*(*e).v.offset(0isize)).pos,
            (*(*e).v.offset(((*e).n - 1) as isize)).pos,
        ) as i32)
            != 0
    {
        (*e).n -= 1;
    }
    if next_key(s, 97) {
        let n: i32 = qty(s, 97);
        {
            let mut i: i32 = 0;
            while (i < n && (next_key(s, 330) as i32) != 0) {
                consume(s, 330, 0.0f64);
                i += 1;
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DxfLoop {
    pub path: DxfItem,
    pub box_: Bounds,
    pub area: f64,
    pub parent: i32,
    pub depth: i32,
}
unsafe fn in_loop(p: V, loop_: *mut DxfLoop) -> bool {
    let e: *mut DxfItem = &raw mut (*loop_).path;
    let mut inside: bool = false;
    {
        let mut i: i32 = 0;
        let mut j: i32 = (*e).n - 1;
        while i < (*e).n {
            {
                let a: V = (*(*e).v.offset(i as isize)).pos;
                let b: V = (*(*e).v.offset(j as isize)).pos;
                if (((a.y > p.y) as i32) != ((b.y > p.y) as i32)
                    && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x)
                {
                    inside = !inside;
                }
            }
            j = {
                let place = &raw mut i;
                let old = *place;
                *place += 1;
                old
            };
        }
    }
    return inside;
}

unsafe fn reverse_path(e: *mut DxfItem) {
    {
        let mut i: i32 = 0;
        let mut j: i32 = (*e).n - 1;
        while i < j {
            {
                let temp: DxfVertex = *(*e).v.offset(i as isize);
                (*(*e).v.offset(i as isize)) = *(*e).v.offset(j as isize);
                (*(*e).v.offset(j as isize)) = temp;
            }
            {
                i += 1;
                j -= 1
            };
        }
    }
}

/* Join holes to the nearest outer vertex with a doubled, zero-area edge.
The resulting contour retains islands under even-odd and winding fills. */

unsafe fn bridge_hole(d: *mut Decoder, outer: *mut DxfItem, hole: *mut DxfItem) {
    let n: i32 = (*outer).n + (*hole).n + 2;
    if n > MAX_VERTICES || !spend(d, n) {
        (*d).failed = true;
        return;
    }
    let mut best: i32 = 0;
    let mut bestD: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < (*outer).n {
            {
                let distance: f64 = dist(
                    (*(*outer).v.offset(i as isize)).pos,
                    (*(*hole).v.offset(0isize)).pos,
                );
                if distance < bestD {
                    bestD = distance;
                    best = i;
                }
            }
            i += 1;
        }
    }
    let vtx: *mut DxfVertex = (resize(
        (*outer).v as *mut c_void,
        ((n as usize) * size_of::<DxfVertex>()),
    ) as *mut DxfVertex);
    memmove(
        vtx.offset(best as isize)
            .offset((*hole).n as isize)
            .offset(2isize) as *mut c_void,
        vtx.offset(best as isize) as *mut c_void,
        ((((*outer).n - best) as usize) * size_of::<DxfVertex>()),
    );
    memcpy(
        vtx.offset(best as isize).offset(1isize) as *mut c_void,
        (*hole).v as *mut c_void,
        (((*hole).n as usize) * size_of::<DxfVertex>()),
    );
    (*vtx.offset((best + (*hole).n + 1) as isize)) = *(*hole).v.offset(0isize);
    (*outer).v = vtx;
    (*outer).n = n;
}

unsafe fn emit_hatches(d: *mut Decoder, loops: *mut DxfLoop, n: i32) {
    if n > 8192 || !spend(d, n * n) {
        (*d).failed = true;
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: *mut DxfLoop = loops.offset(i as isize);
                let probe: V = (*(*a).path.v.offset(0isize)).pos;
                (*a).parent = -1i32;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < n {
                        {
                            let b: *mut DxfLoop = loops.offset(j as isize);
                            if fabs((*b).area) <= fabs((*a).area)
                                || probe.x < (*b).box_.lo.x
                                || probe.x > (*b).box_.hi.x
                                || probe.y < (*b).box_.lo.y
                                || probe.y > (*b).box_.hi.y
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !spend(d, (*b).path.n) {
                                return;
                            }
                            if !in_loop(probe, b) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*a).depth += 1;
                            if ((*a).parent < 0
                                || fabs((*b).area)
                                    < fabs((*loops.offset((*a).parent as isize)).area))
                            {
                                (*a).parent = j;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < n && !(*d).failed {
            {
                if ((*loops.offset(i as isize)).depth % 2) != 0 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let outer: *mut DxfItem = &raw mut (*loops.offset(i as isize)).path;
                let mut has_holes: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < n && !(*d).failed {
                        {
                            if (*loops.offset(j as isize)).parent != i
                                || ((*loops.offset(j as isize)).depth % 2) == 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if (!has_holes && (*loops.offset(i as isize)).area < 0.0f64) {
                                reverse_path(outer);
                            }
                            has_holes = true;
                            if (*loops.offset(j as isize)).area >= 0.0f64 {
                                reverse_path(&raw mut (*loops.offset(j as isize)).path);
                            }
                            bridge_hole(d, outer, &raw mut (*loops.offset(j as isize)).path);
                        }
                        j += 1;
                    }
                }
                emit_item(d, *outer);
                (*outer).v = null_mut::<DxfVertex>();
            }
            i += 1;
        }
    }
}

unsafe fn hatch_entity(d: *mut Decoder, style: DxfItem, r: Rec, m: Map2) {
    let mut s: Cursor = Cursor { p: r.p, n: r.n };
    if !seek_key(&raw mut s, 91) {
        return;
    }
    let paths: i32 = qty(&raw mut s, 91);
    let mut n: i32 = 0;
    let mut loops: *mut DxfLoop = null_mut::<DxfLoop>();
    let mut total: usize = 0usize;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < paths && !(*d).failed && (seek_key(&raw mut s, 92) as i32) != 0) {
            {
                let mut path: DxfItem = style;
                boundary(d, &raw mut s, &raw mut path);
                if (path.n < 3 || ((*d).failed as i32) != 0) {
                    dispose_item(&raw mut path);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                total += path.n as usize;
                if total > (MAX_VERTICES as usize) || n >= 8192 {
                    dispose_item(&raw mut path);
                    (*d).failed = true;
                    break 'cycle1;
                }
                transform_path(d, &raw mut path, m);
                if n == 0 || (n & (n - 1)) == 0 {
                    loops = (resize(
                        loops as *mut c_void,
                        (((if n != 0 { (2 * n) } else { 1 }) as usize) * size_of::<DxfLoop>()),
                    ) as *mut DxfLoop);
                }
                let loop_: *mut DxfLoop = loops.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*loop_) = DxfLoop {
                    path: path,
                    ..zeroed()
                };
                {
                    let mut j: i32 = 0;
                    while j < path.n {
                        {
                            include(&raw mut (*loop_).box_, (*path.v.offset(j as isize)).pos);
                            (*loop_).area += cross(
                                (*path.v.offset(j as isize)).pos,
                                (*path.v.offset(((j + 1) % path.n) as isize)).pos,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let lines: Rec = Rec {
        name: c"".as_ptr().cast_mut(),
        p: s.p,
        n: s.n,
    };
    let solid: bool = integer(r, 70, 0) == 1
        || _stricmp(token(r, 2), c"SOLID".as_ptr().cast_mut()) == 0
        || integer(lines, 450, 0) == 1;
    let angle: f64 =
        (value_or(lines, 53, value_or(lines, 52, 45.0f64)) * 3.141592653589793f64) / 180.0f64;
    let dir: V = v(cos(angle), sin(angle));
    let mut spacing: f64 = fabs(cross(dir, v(value_at(lines, 45), value_at(lines, 46))));
    if !(spacing > 0.0f64) {
        spacing = fmax(value_or(lines, 41, 1.0f64), 1e-06f64);
    }
    let scale: f64 = sqrt(fabs(cross(m.u, m.v)));
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let e: *mut DxfItem = &raw mut (*loops.offset(i as isize)).path;
                (*e).fill = solid;
                if !solid {
                    (*e).hatch = true;
                    (*e).angle = direction_of(map_dir(m, dir));
                    (*e).spacing = spacing * (if scale != 0.0 { scale } else { 1.0f64 });
                }
            }
            i += 1;
        }
    }
    if !(*d).failed {
        emit_hatches(d, loops, n);
    }
    {
        let mut i: i32 = 0;
        while i < n {
            dispose_item(&raw mut (*loops.offset(i as isize)).path);
            i += 1;
        }
    }
    free(loops as *mut c_void);
}

unsafe fn insert_block(d: *mut Decoder, e: DxfItem, r: Rec, ctx: Instance) {
    let mut key: Block = Block {
        name: token(r, 2),
        ..zeroed()
    };
    let block: *mut Block = ((if (*d).nb != 0 {
        bsearch(
            &raw mut key as *mut c_void,
            (*d).blocks as *mut c_void,
            (*d).nb as usize,
            size_of::<Block>(),
            by_block as *mut c_void,
        )
    } else {
        null_mut::<c_void>()
    }) as *mut Block);
    if block.is_null() || ctx.depth >= MAX_NESTING {
        (*(*d).file).skipped += 1;
        return;
    }
    {
        let mut i: i32 = 0;
        while i < ctx.depth {
            if (*(&raw mut (*d).chain as *mut *mut Block).offset(i as isize)) == block {
                (*(*d).file).skipped += 1;
                return;
            }
            i += 1;
        }
    }
    (*(&raw mut (*d).chain as *mut *mut Block).offset(ctx.depth as isize)) = block;
    let mut child: Instance = Instance {
        map: ctx.map,
        layer: e.layer,
        weight: e.weight,
        depth: ctx.depth + 1,
        color: e.rgb,
        dash: e.dash,
    };
    if entity(r, c"DIMENSION".as_ptr().cast_mut()) {
        expand(d, (*block).first, (*block).end, child);
        return;
    }
    let angle: f64 = (value_at(r, 50) * 3.141592653589793f64) / 180.0f64;
    let mut sx: f64 = value_or(r, 41, 1.0f64);
    let mut sy: f64 = value_or(r, 42, 1.0f64);
    if sx == 0.0 {
        sx = 1.0f64;
    }
    if sy == 0.0 {
        sy = 1.0f64;
    }
    let dir: V = v(cos(angle), sin(angle));
    let base: Map2 = composition(
        composition(ctx.map, extrusion(r)),
        Map2 {
            u: dir,
            v: perp(dir),
            origin: position(r, 10),
        },
    );
    let cols: i32 = clamp(integer(r, 70, 1) as f64, 1.0f64, 100.0f64) as i32;
    let rows: i32 = clamp(integer(r, 71, 1) as f64, 1.0f64, 100.0f64) as i32;
    let dx: f64 = value_at(r, 44);
    let dy: f64 = value_at(r, 45);
    if !spend(d, rows * cols) {
        return;
    }
    {
        let mut j: i32 = 0;
        while j < rows && !(*d).failed {
            {
                {
                    let mut k: i32 = 0;
                    while k < cols && !(*d).failed {
                        {
                            let offset: V = v(
                                (k as f64) * dx - sx * (*block).base.x,
                                (j as f64) * dy - sy * (*block).base.y,
                            );
                            child.map = composition(
                                base,
                                Map2 {
                                    u: v(sx, 0.0f64),
                                    v: v(0.0f64, sy),
                                    origin: offset,
                                },
                            );
                            expand(d, (*block).first, (*block).end, child);
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn expand(d: *mut Decoder, first: i32, end: i32, ctx: Instance) {
    {
        let mut i: i32 = first;
        'cycle1: while i < end && !(*d).failed {
            {
                let r: Rec = *(*d).rec.offset(i as isize);
                if {
                    let place = &raw mut (*d).visits;
                    *place += 1;
                    *place
                } > MAX_VISITS
                    || !spend(d, r.n + 1)
                {
                    (*d).failed = true;
                    return;
                }
                let poly: bool = entity(r, c"POLYLINE".as_ptr().cast_mut());
                let start: i32 = i + 1;
                if poly {
                    while (i + 1 < end
                        && (entity(
                            *(*d).rec.offset((i + 1) as isize),
                            c"VERTEX".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                    {
                        if !spend(
                            d,
                            (*(*d).rec.offset({
                                let place = &raw mut i;
                                *place += 1;
                                *place
                            } as isize))
                            .n + 1,
                        ) {
                            return;
                        }
                    }
                }
                if (entity(r, c"SEQEND".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"ATTDEF".as_ptr().cast_mut()) as i32) != 0
                    || integer(r, 60, 0) == 1
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ctx.depth == 0 && integer(r, 67, 0) == 1 {
                    (*(*d).file).skipped += 1;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut e: DxfItem = style_item(d, r, ctx);
                if (*d).failed {
                    return;
                }
                let m: Map2 = ctx.map;
                if entity(r, c"LINE".as_ptr().cast_mut()) {
                    e.v = (resize(null_mut::<c_void>(), 2usize * size_of::<DxfVertex>())
                        as *mut DxfVertex);
                    e.n = 2;
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            (*e.v.offset(k as isize)) = DxfVertex {
                                pos: map_pos(m, position(r, 10 + k)),
                                z: if ctx.depth != 0 {
                                    0.0f64
                                } else {
                                    value_at(r, 30 + k)
                                },
                                bulge: 0.0f64,
                            };
                            k += 1;
                        }
                    }
                    emit_item(d, e);
                } else if entity(r, c"POINT".as_ptr().cast_mut()) {
                    e.kind = IMPORT_POINT;
                    e.anchor = map_pos(m, position(r, 10));
                    e.z = if ctx.depth != 0 {
                        0.0f64
                    } else {
                        value_at(r, 30)
                    };
                    emit_item(d, e);
                } else if poly {
                    polyline(d, e, r, ctx, start, i + 1);
                } else if (entity(r, c"LWPOLYLINE".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"LEADER".as_ptr().cast_mut()) as i32) != 0
                {
                    lightweight_path(d, e, r, ctx, entity(r, c"LEADER".as_ptr().cast_mut()));
                } else if (entity(r, c"CIRCLE".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"ARC".as_ptr().cast_mut()) as i32) != 0
                {
                    conic(d, e, r, composition(m, extrusion(r)));
                } else if entity(r, c"ELLIPSE".as_ptr().cast_mut()) {
                    conic(d, e, r, m);
                } else if (entity(r, c"TEXT".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"MTEXT".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"ATTRIB".as_ptr().cast_mut()) as i32) != 0
                {
                    text_entity(d, e, r, m);
                } else if (entity(r, c"3DFACE".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"SOLID".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"TRACE".as_ptr().cast_mut()) as i32) != 0
                {
                    solid_face(d, e, r, ctx);
                } else if entity(r, c"SPLINE".as_ptr().cast_mut()) {
                    spline_entity(d, e, r, m);
                } else if entity(r, c"HATCH".as_ptr().cast_mut()) {
                    hatch_entity(d, e, r, composition(m, extrusion(r)));
                } else if (entity(r, c"INSERT".as_ptr().cast_mut()) as i32) != 0
                    || (entity(r, c"DIMENSION".as_ptr().cast_mut()) as i32) != 0
                {
                    insert_block(d, e, r, ctx);
                } else {
                    (*(*d).file).skipped += 1;
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn parse_dxf(data: *mut i8, size: usize) -> *mut DxfFile {
    let source: *mut i8 = drawing_utf8(data, size);
    if source.is_null() {
        return null_mut::<DxfFile>();
    }
    let d: *mut Decoder = (calloc(1usize, size_of::<Decoder>()) as *mut Decoder);
    let mut file: *mut DxfFile = (calloc(1usize, size_of::<DxfFile>()) as *mut DxfFile);
    if d.is_null() || file.is_null() {
        free(file as *mut c_void);
        free(source as *mut c_void);
        free(d as *mut c_void);
        return null_mut::<DxfFile>();
    }
    (*file).layers = node(ARRAY);
    (*file).measurement = -1i32;
    (*d).linetypes = node(OBJECT);
    (*d).file = file;
    (*d).budget = 64000000;
    let mut first: i32 = 0;
    let mut end: i32 = 0;
    if (read_records(d, source) as i32) != 0
        && (scan_file(d, &raw mut first, &raw mut end) as i32) != 0
    {
        let base: i32 = layer_index(d, c"0".as_ptr().cast_mut());
        expand(
            d,
            first,
            end,
            Instance {
                map: identity,
                layer: base,
                weight: -1i32,
                ..zeroed()
            },
        );
    } else {
        (*d).failed = true;
    }
    if ((*d).failed as i32) != 0 || (*file).count == 0 {
        free_dxf(file);
        file = null_mut::<DxfFile>();
    }
    free((*d).rec as *mut c_void);
    free((*d).pairs as *mut c_void);
    free((*d).blocks as *mut c_void);
    drop((*d).linetypes);
    free(d as *mut c_void);
    free(source as *mut c_void);
    return file;
}

#[no_mangle]
pub unsafe extern "C" fn read_dxf(path: *mut u16) -> *mut DxfFile {
    let stream: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    if stream.is_null() {
        return null_mut::<DxfFile>();
    }
    let len: i64 = _filelengthi64(_fileno(stream));
    let bytes: *mut i8 = ((if (len > 0i64 && len <= ((32u32 * 1024u32 * 1024u32) as i64)) {
        malloc(len as usize)
    } else {
        null_mut::<c_void>()
    }) as *mut i8);
    let mut result: *mut DxfFile = null_mut::<DxfFile>();
    if !bytes.is_null()
        && fread(bytes as *mut c_void, 1usize, len as usize, stream) == (len as usize)
    {
        result = parse_dxf(bytes, len as usize);
    }
    free(bytes as *mut c_void);
    fclose(stream);
    return result;
}
