use crate::*;
use std::ffi::CStr;
/* Keep the entity section on disk until the layer table and extents are known.
Closing the handle removes the spool, including on a failed export. */

#[no_mangle]
pub unsafe extern "C" fn scratch_stream() -> *mut c_void {
    let mut key: _GUID = _GUID::default();
    let mut temp: [u16; 260] = [0; 260];
    let mut guid: [u16; 48] = [0; 48];
    let mut path: [u16; 260] = [0; 260];
    let n: u32 = GetTempPathW(
        (((size_of::<[u16; 260]>() / size_of::<u16>()) as i32) as u32),
        &raw mut temp as *mut u16,
    );
    if (n == 0
        || n >= (((size_of::<[u16; 260]>() / size_of::<u16>()) as i32) as u32)
        || CoCreateGuid(&raw mut key) < 0
        || StringFromGUID2(
            &raw mut key,
            &raw mut guid as *mut u16,
            ((size_of::<[u16; 48]>() / size_of::<u16>()) as i32),
        ) == 0
        || swprintf(
            &raw mut path as *mut u16,
            (((size_of::<[u16; 260]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%lsOpenArchitect-%ls.tmp"),
            &raw mut temp as *mut u16,
            &raw mut guid as *mut u16,
        ) < 0)
    {
        return null_mut::<c_void>();
    }
    let h: *mut c_void = CreateFileW(
        &raw mut path as *mut u16,
        1073741824u32 | 2147483648u32,
        0u32,
        null_mut::<_SECURITY_ATTRIBUTES>(),
        1u32,
        (256 | 67108864) as u32,
        null_mut::<c_void>(),
    );
    if h == ((-1i32 as i64) as *mut c_void) {
        return null_mut::<c_void>();
    }
    let fd: i32 = _open_osfhandle(h as isize, (2 | 32768) | 128);
    if fd < 0 {
        CloseHandle(h);
        return null_mut::<c_void>();
    }
    let f: *mut c_void = _fdopen(fd, c"w+b".as_ptr().cast_mut());
    if f.is_null() {
        _close(fd);
    }
    return f;
}

const MAX_OUTPUT_LAYERS: i32 = 8192;
const FIRST_LAYER: i32 = 256;
const FIRST_HANDLE: i32 = 65536;
const MAX_ENTITIES: i32 = 2000000;
const MAX_BYTES: i64 = 512 * 1024 * 1024;
#[repr(C)]
#[derive(Copy, Clone)]
struct OutLayer {
    pub name: [i8; 256],
    pub counts: [i32; 256],
    pub aci: i32,
}
impl Default for OutLayer {
    fn default() -> Self {
        Self {
            name: [0; 256],
            counts: [0; 256],
            aci: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DxfWriter {
    pub file: *mut c_void,
    unit_code: i32,
    pub box_: Bounds,
    pub zmin: f64,
    pub zmax: f64,
    pub zoom: f64,
    pub scale: f64,
    pub options: *mut Json,
    pub n: i32,
    pub allocated: i32,
    pub count: i32,
    pub layer: i32,
    pub hash: *mut i32,
    layers: *mut OutLayer,
    pub prefix: [i8; 512],
    pub name: [i8; 256],
    pub rgb: bool,
    pub fills: bool,
    pub patterns: bool,
    pub centerlines: bool,
    pub failed: bool,
}
fn to_rgb(c: u32) -> u32 {
    return (((((((c as u64) & 255u64) as u8) as u32) << 16)
        | ((((((((c as u16) as i32) >> 8) as u64) & 255u64) as u8) as u32) << 8))
        | (((((c >> 16) as u64) & 255u64) as u8) as u32));
}

fn from_rgb(c: u32) -> u32 {
    return ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8)) as u32)
        | (((c as u8) as u32) << 16));
}

unsafe fn ascii_layer(out: *mut i8, name: *mut i8) {
    let mut wide0: [u16; 1536] = [0; 1536];
    wide(
        &raw mut wide0 as *mut u16,
        ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
        name,
    );
    let mut p: i32 = 0;
    let mut space: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while ((wide0[i as usize] as i32) != 0 && p < 250) {
            {
                let c: u16 = wide0[i as usize];
                if ((c as i32) <= 32) {
                    space = p > 0;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((space as i32) != 0 && p < 249) {
                    (*out.offset({
                        let old = p;
                        p += 1;
                        old
                    } as isize)) = 32 as i8;
                }
                space = false;
                if (c as i32) >= 127 {
                    let pair: bool = ((c as i32) >= 55296 && (c as i32) <= 56319);
                    if p + (if (pair as i32) != 0 { 14 } else { 7 }) > 250 {
                        break 'cycle1;
                    }
                    p += snprintf(
                        out.offset(p as isize),
                        256usize - (p as usize),
                        c"\\U+%04X".as_ptr().cast_mut(),
                        c as u32,
                    );
                    if ((pair as i32) != 0
                        && (wide0[(i + 1) as usize] as i32) >= 56320
                        && (wide0[(i + 1) as usize] as i32) <= 57343)
                    {
                        p += snprintf(
                            out.offset(p as isize),
                            256usize - (p as usize),
                            c"\\U+%04X".as_ptr().cast_mut(),
                            wide0[{
                                i += 1;
                                i
                            } as usize] as u32,
                        );
                    }
                } else {
                    (*out.offset({
                        let old = p;
                        p += 1;
                        old
                    } as isize)) =
                        ((if !strchr(c"<>/\\\":;?*|=,`".as_ptr().cast_mut(), c as i32).is_null() {
                            95
                        } else {
                            ((c as i8) as i32)
                        }) as i8);
                }
            }
            i += 1;
        }
    }
    if p == 0 {
        (*out.offset({
            let old = p;
            p += 1;
            old
        } as isize)) = 48 as i8;
    }
    (*out.offset(p as isize)) = 0 as i8;
}

unsafe fn output_layer(w: *mut DxfWriter) -> i32 {
    if (*w).layer >= 0 {
        return (*w).layer;
    }
    let mut key: u32 = 2166136261u32;
    {
        let mut p: *mut i8 = &raw mut (*w).name as *mut i8;
        while (*p) != 0 {
            key = (key ^ (toupper((*p as u8) as i32) as u32)).wrapping_mul(16777619);
            p = p.add(1);
        }
    }
    key %= (2 * MAX_OUTPUT_LAYERS) as u32;
    while (*(*w).hash.offset(key as isize)) != 0 {
        let i: i32 = (*(*w).hash.offset(key as isize)) - 1;
        if _stricmp(
            &raw mut (*(*w).layers.offset(i as isize)).name as *mut i8,
            &raw mut (*w).name as *mut i8,
        ) == 0
        {
            return {
                let value = i;
                (*w).layer = value;
                value
            };
        }
        key = (key + 1u32) % ((2 * MAX_OUTPUT_LAYERS) as u32);
    }
    if (*w).n >= MAX_OUTPUT_LAYERS {
        (*w).failed = true;
        return 0;
    }
    if (*w).n == (*w).allocated {
        (*w).allocated = if (*w).allocated != 0 {
            (2 * (*w).allocated)
        } else {
            16
        };
        (*w).layers = (resize(
            (*w).layers as *mut c_void,
            (((*w).allocated as usize) * size_of::<OutLayer>()),
        ) as *mut OutLayer);
    }
    let layer: *mut OutLayer = (*w).layers.offset((*w).n as isize);
    (*layer) = OutLayer {
        aci: 7,
        ..Default::default()
    };
    strcpy(
        &raw mut (*layer).name as *mut i8,
        &raw mut (*w).name as *mut i8,
    );
    (*(*w).hash.offset(key as isize)) = (*w).n + 1;
    return {
        let value = {
            let old = (*w).n;
            (*w).n += 1;
            old
        };
        (*w).layer = value;
        value
    };
}

#[no_mangle]
pub unsafe extern "C" fn dxf_layer(w: *mut DxfWriter, mut name: *mut i8, source: bool) {
    if w.is_null() || ((*w).failed as i32) != 0 {
        return;
    }
    if name.is_null() || (*name) == 0 {
        name = c"0".as_ptr().cast_mut();
    }
    if !source && !(*w).centerlines {
        if strncmp(name, c"cad:".as_ptr().cast_mut(), 4usize) == 0 {
            {
                let place = &raw mut name;
                *place = (*place).offset(4isize);
                *place
            };
        } else {
            let mut l: *mut Json = find_id(
                get(scene_library().data, c"layers".as_ptr().cast_mut()),
                name,
            );
            if l.is_null() {
                l = find_id(
                    get(plan(), c"userLayers".as_ptr().cast_mut()),
                    if strncmp(name, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
                        name.offset(5isize)
                    } else {
                        name
                    },
                );
            }
            if (*text(l, c"name".as_ptr().cast_mut())) != 0 {
                name = text(l, c"name".as_ptr().cast_mut());
            }
        }
    }
    let mut full: [i8; 1440] = [0; 1440];
    format_utf8!(
        ((&raw mut full) as *mut i8),
        size_of::<[i8; 1440]>(),
        c"%s%.900s".as_ptr().cast_mut(),
        ((&raw mut (*w).prefix) as *mut i8),
        name
    );
    ascii_layer(&raw mut (*w).name as *mut i8, &raw mut full as *mut i8);
    (*w).layer = -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_begin(options: *mut Json) -> *mut DxfWriter {
    let file: *mut c_void = scratch_stream();
    if file.is_null() {
        return null_mut::<DxfWriter>();
    }
    let w: *mut DxfWriter = (calloc(1usize, size_of::<DxfWriter>()) as *mut DxfWriter);
    if w.is_null() {
        fclose(file);
        return null_mut::<DxfWriter>();
    }
    (*w).hash = (calloc((2 * MAX_OUTPUT_LAYERS) as usize, size_of::<i32>()) as *mut i32);
    if (*w).hash.is_null() {
        fclose(file);
        free(w as *mut c_void);
        return null_mut::<DxfWriter>();
    }
    (*w).file = file;
    let unit = drawing_unit(PlanRef::from_raw(options).text(c"units"));
    (*w).unit_code = unit.code;
    (*w).scale = unit.scale.recip();
    (*w).zoom = clamp(
        number(options, c"zoom".as_ptr().cast_mut(), 2.0f64),
        0.01f64,
        256.0f64,
    );
    (*w).options = options;
    (*w).rgb = !option(options, c"aci".as_ptr().cast_mut(), true);
    (*w).fills = option(options, c"fills".as_ptr().cast_mut(), true);
    (*w).patterns = option(options, c"patterns".as_ptr().cast_mut(), true);
    (*w).centerlines = flag(options, c"centerlines".as_ptr().cast_mut());
    dxf_layer(w, c"0".as_ptr().cast_mut(), true);
    output_layer(w);
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_ready(w: *mut DxfWriter) -> bool {
    return !w.is_null() && !(*w).failed;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_centerlines(w: *mut DxfWriter) -> bool {
    return !w.is_null() && ((*w).centerlines as i32) != 0;
}

fn weight_code(px: f64) -> i32 {
    const values: &[i32; 24] = &[
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];
    let mut best: i32 = 0;
    {
        let mut i: i32 = 1;
        while (i < ((size_of::<[i32; 24]>() / size_of::<i32>()) as i32)) {
            if (fabs(px * 25.0f64 - (values[i as usize] as f64))
                < fabs(px * 25.0f64 - (best as f64)))
            {
                best = values[i as usize];
            }
            i += 1;
        }
    }
    return best;
}

unsafe fn begin(
    w: *mut DxfWriter,
    type_: *mut i8,
    color0: u32,
    width: f64,
    dash: i32,
    fill: bool,
) -> bool {
    if !dxf_ready(w) {
        return false;
    }
    if (*w).count >= MAX_ENTITIES || (((*w).count & 127) == 0 && _ftelli64((*w).file) > MAX_BYTES) {
        (*w).failed = true;
        return false;
    }
    let i: i32 = output_layer(w);
    if (*w).failed {
        return false;
    }
    let layer: *mut OutLayer = (*w).layers.offset(i as isize);
    let aci: i32 = cad_nearest(color0, fill);
    (*layer).counts[aci as usize] += 1;
    if (*layer).counts[aci as usize] > (*layer).counts[(*layer).aci as usize] {
        (*layer).aci = aci;
    }
    let f: *mut c_void = (*w).file;
    fprintf(
        f,
        c"0\n%s\n5\n%X\n330\n20\n100\nAcDbEntity\n8\n%s\n62\n%d\n"
            .as_ptr()
            .cast_mut(),
        type_,
        FIRST_HANDLE + {
            let old = (*w).count;
            (*w).count += 1;
            old
        },
        &raw mut (*w).name as *mut i8,
        aci,
    );
    if ((*w).rgb as i32) != 0 && aci != 7 {
        fprintf(f, c"420\n%u\n".as_ptr().cast_mut(), color0 & 16777215u32);
    }
    if width >= 0.0f64 {
        fprintf(f, c"370\n%d\n".as_ptr().cast_mut(), weight_code(width));
    }
    if dash >= 1 && dash <= 4 {
        const STYLES: [*mut i8; 5] = [
            c"".as_ptr().cast_mut(),
            c"DASHED".as_ptr().cast_mut(),
            c"DOT".as_ptr().cast_mut(),
            c"CENTER".as_ptr().cast_mut(),
            c"HIDDEN".as_ptr().cast_mut(),
        ];
        fprintf(f, c"6\n%s\n".as_ptr().cast_mut(), STYLES[dash as usize]);
    }
    if ferror(f) != 0 {
        (*w).failed = true;
    }
    return !(*w).failed;
}

unsafe fn track(w: *mut DxfWriter, p: V) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (p.x + p.y) as f64) <= 0)
        || fabs(p.x) > 1000000000000.0f64
        || fabs(p.y) > 1000000000000.0f64)
    {
        (*w).failed = true;
    } else {
        include(&raw mut (*w).box_, p);
    }
}

unsafe fn dxf_xy(w: *mut DxfWriter, p: V) -> V {
    return v((*w).scale * p.x, (-(*w).scale) * p.y);
}

unsafe fn write_xy(w: *mut DxfWriter, index: i32, mut p: V, z: bool) {
    if (*w).failed {
        return;
    }
    p = dxf_xy(w, p);
    track(w, p);
    fprintf(
        (*w).file,
        c"%d\n%.13g\n%d\n%.13g\n".as_ptr().cast_mut(),
        10 + index,
        p.x,
        20 + index,
        p.y,
    );
    if z {
        fprintf((*w).file, c"%d\n0\n".as_ptr().cast_mut(), 30 + index);
    }
}

fn degrees_of(rad: f64) -> f64 {
    let a: f64 = fmod((rad * 180.0f64) / 3.141592653589793f64, 360.0f64);
    return if a < 0.0f64 { (a + 360.0f64) } else { a };
}

unsafe fn hatch(
    w: *mut DxfWriter,
    points: &[V],
    ink: u32,
    angle: f64,
    mut spacing: f64,
    crossed: bool,
    circle: bool,
) {
    let Ok(n) = i32::try_from(points.len()) else {
        return;
    };
    let patterned = spacing > 0.0;
    if (n < 2
        || (if (patterned as i32) != 0 {
            (!(*w).patterns as i32)
        } else {
            (!(*w).fills as i32)
        }) != 0
        || !begin(
            w,
            c"HATCH".as_ptr().cast_mut(),
            to_rgb(ink),
            -1i32 as f64,
            0,
            !patterned,
        ))
    {
        return;
    }
    let f: *mut c_void = (*w).file;
    fprintf(f, c"100\nAcDbHatch\n10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\n%s\n70\n%d\n71\n0\n91\n1\n92\n3\n72\n%d\n73\n1\n93\n%d\n".as_ptr().cast_mut(),  if  (patterned as i32) != 0  { c"_USER".as_ptr().cast_mut() } else { c"SOLID".as_ptr().cast_mut() } ,  !patterned as i32 ,  circle as i32 , n);
    let mut sum = V::default();
    for &p in points {
        write_xy(w, 0, p, false);
        if circle {
            fputs(c"42\n1\n".as_ptr().cast_mut(), f);
        }
        sum = add(sum, p);
    }
    fprintf(
        f,
        c"97\n0\n75\n1\n76\n%d\n".as_ptr().cast_mut(),
        !patterned as i32,
    );
    if patterned {
        spacing *= (*w).scale;
        fprintf(
            f,
            c"52\n%.12g\n41\n%.12g\n77\n%d\n78\n%d\n"
                .as_ptr()
                .cast_mut(),
            degrees_of(-angle),
            spacing,
            crossed as i32,
            1 + (crossed as i32),
        );
        {
            let mut i: i32 = 0;
            while (i <= (crossed as i32)) {
                {
                    let a: f64 = (-angle) + ((i as f64) * 3.141592653589793f64) / 2.0f64;
                    fprintf(
                        f,
                        c"53\n%.12g\n43\n0\n44\n0\n45\n%.12g\n46\n%.12g\n79\n0\n"
                            .as_ptr()
                            .cast_mut(),
                        degrees_of(a),
                        (-sin(a)) * spacing,
                        cos(a) * spacing,
                    );
                }
                i += 1;
            }
        }
    }
    fputs(c"98\n1\n".as_ptr().cast_mut(), f);
    write_xy(w, 0, mul(sum, 1.0f64 / (n as f64)), false);
}

/// # Safety
/// The input is null or contains n initialized, read-only points for the call.
unsafe fn native_points<'a>(p: *const V, n: i32) -> &'a [V] {
    if n <= 0 || p.is_null() {
        return &[];
    }
    // SAFETY: the host keeps all n points live until export returns.
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

/// # Safety
/// The writer is null or a live export. The caller supplies n readable points.
#[no_mangle]
pub unsafe extern "C" fn dxf_pattern(
    w: *mut DxfWriter,
    p: *const V,
    n: i32,
    ink: u32,
    angle: f64,
    spacing: f64,
    crossed: bool,
) {
    if !w.is_null() {
        // SAFETY: the points are borrowed only while the writer consumes them.
        unsafe { write_pattern(w, native_points(p, n), ink, angle, spacing, crossed) };
    }
}

pub(crate) unsafe fn write_pattern(
    w: *mut DxfWriter,
    points: &[V],
    ink: u32,
    angle: f64,
    spacing: f64,
    crossed: bool,
) {
    if spacing > 0.0 && points.len() >= 3 {
        hatch(w, points, ink, angle, spacing, crossed, false);
    }
}

/// # Safety
/// The writer is null or a live export. The caller supplies n readable points.
#[no_mangle]
pub unsafe extern "C" fn dxf_path(
    w: *mut DxfWriter,
    p: *const V,
    n: i32,
    closed: bool,
    stroke: u32,
    fill: u32,
    width: f64,
    dash: i32,
) {
    if !w.is_null() {
        // SAFETY: the points are borrowed only while the writer consumes them.
        unsafe { write_dxf_path(w, native_points(p, n), closed, stroke, fill, width, dash) };
    }
}

pub(crate) unsafe fn write_dxf_path(
    w: *mut DxfWriter,
    points: &[V],
    closed: bool,
    stroke: u32,
    fill: u32,
    width: f64,
    dash: i32,
) {
    let Ok(n) = i32::try_from(points.len()) else {
        return;
    };
    if !dxf_ready(w) || n < 2 {
        return;
    }
    if (closed as i32) != 0 && n >= 3 && fill != 4294967295u32 {
        hatch(w, points, fill, 0.0f64, 0.0f64, false, false);
    }
    if stroke == 4294967295u32 && fill == 4294967295u32 {
        return;
    }
    let line: bool = n == 2 && !closed;
    let outline: bool = stroke == 4294967295u32;
    let color0: u32 = to_rgb(if (outline as i32) != 0 { fill } else { stroke });
    if !begin(
        w,
        if (line as i32) != 0 {
            c"LINE".as_ptr().cast_mut()
        } else {
            c"LWPOLYLINE".as_ptr().cast_mut()
        },
        color0,
        if (outline as i32) != 0 { 0.5f64 } else { width },
        dash,
        outline,
    ) {
        return;
    }
    if line {
        fputs(c"100\nAcDbLine\n".as_ptr().cast_mut(), (*w).file);
        write_xy(w, 0, points[0], true);
        write_xy(w, 1, points[1], true);
    } else {
        fprintf(
            (*w).file,
            c"100\nAcDbPolyline\n90\n%d\n70\n%d\n43\n0\n"
                .as_ptr()
                .cast_mut(),
            n,
            closed as i32,
        );
        for &point in points {
            write_xy(w, 0, point, false);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dxf_circle(
    w: *mut DxfWriter,
    c: V,
    radius: f64,
    angle: f64,
    sweep: f64,
    ink: u32,
    fill: u32,
    width: f64,
    dash: i32,
) {
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (radius + angle + sweep) as f64) <= 0)
        || radius <= 0.0f64
        || !dxf_ready(w))
    {
        return;
    }
    let full: bool = fabs(sweep) >= 2.0f64 * 3.141592653589793f64 - 1e-06f64;
    if (full as i32) != 0 && fill != 4294967295u32 {
        let mut q: [V; 2] = [sub(c, v(radius, 0.0f64)), add(c, v(radius, 0.0f64))];
        hatch(w, &q, fill, 0.0f64, 0.0f64, false, true);
    }
    let outline: bool = ink == 4294967295u32;
    if ((outline as i32) != 0 && fill == 4294967295u32)
        || !begin(
            w,
            if (full as i32) != 0 {
                c"CIRCLE".as_ptr().cast_mut()
            } else {
                c"ARC".as_ptr().cast_mut()
            },
            to_rgb(if (outline as i32) != 0 { fill } else { ink }),
            if (outline as i32) != 0 { 0.5f64 } else { width },
            if (outline as i32) != 0 { 0 } else { dash },
            outline,
        )
    {
        return;
    }
    fputs(c"100\nAcDbCircle\n".as_ptr().cast_mut(), (*w).file);
    write_xy(w, 0, c, true);
    fprintf(
        (*w).file,
        c"40\n%.13g\n".as_ptr().cast_mut(),
        radius * (*w).scale,
    );
    let start: f64 = if sweep > 0.0f64 {
        ((-angle) - sweep)
    } else {
        (-angle)
    };
    if !full {
        fprintf(
            (*w).file,
            c"100\nAcDbArc\n50\n%.13g\n51\n%.13g\n".as_ptr().cast_mut(),
            degrees_of(start),
            degrees_of(start + fabs(sweep)),
        );
    }
    let mut item: DxfItem = DxfItem {
        kind: if (full as i32) != 0 {
            IMPORT_CIRCLE
        } else {
            IMPORT_ARC
        },
        anchor: dxf_xy(w, c),
        radius: radius * (*w).scale,
        angle: start,
        sweep: fabs(sweep),
        ..Default::default()
    };
    dxf_bounds(&raw mut (*w).box_, &raw mut item);
}

unsafe fn spot(w: *mut DxfWriter, pos: V, ink: u32) {
    if begin(
        w,
        c"POINT".as_ptr().cast_mut(),
        to_rgb(ink),
        -1i32 as f64,
        0,
        false,
    ) {
        fputs(c"100\nAcDbPoint\n".as_ptr().cast_mut(), (*w).file);
        write_xy(w, 0, pos, true);
    }
}

pub(crate) fn cad_stroke(style: &CStr) -> i32 {
    match style.to_bytes() {
        b"dashed" => 1,
        b"dot" => 2,
        b"center" => 3,
        b"hidden" => 4,
        _ => 0,
    }
}

fn stroke_code(style: &CStr) -> i32 {
    if style == c"dotted" {
        2
    } else {
        cad_stroke(style)
    }
}

#[no_mangle]
pub unsafe extern "C" fn dxf_shape(w: *mut DxfWriter, o: *mut Json) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if count(pts) == 0 || (flag(o, c"oval".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let c: V = xy(at(pts, 0));
    let ink: u32 = from_rgb(color(text(o, c"color".as_ptr().cast_mut()), 2828838u32));
    let fill: u32 = if (*text(o, c"fill".as_ptr().cast_mut()) as i32) != 0 {
        from_rgb(color(text(o, c"fill".as_ptr().cast_mut()), 16777215u32))
    } else {
        4294967295u32
    };
    let dash: i32 = stroke_code(PlanRef::from_raw(o).text(c"dash"));
    let weight: f64 = number(o, c"weight".as_ptr().cast_mut(), 1.0f64);
    if is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) {
        spot(w, c, ink);
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        dxf_circle(
            w,
            c,
            num(o, c"r".as_ptr().cast_mut()),
            0.0f64,
            2.0f64 * 3.141592653589793f64,
            ink,
            fill,
            weight,
            dash,
        );
    } else if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        && count(pts) == 3
    {
        let mut center: V = V::default();
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            c,
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut center,
            &raw mut sweep,
        ) {
            return false;
        }
        dxf_circle(
            w,
            center,
            dist(c, center),
            atan2(c.y - center.y, c.x - center.x),
            sweep,
            ink,
            fill,
            weight,
            dash,
        );
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        let rx: f64 = num(o, c"rx".as_ptr().cast_mut());
        let ry: f64 = num(o, c"ry".as_ptr().cast_mut());
        let angle: f64 = num(o, c"rot".as_ptr().cast_mut());
        if rx <= 0.0f64 || ry <= 0.0f64 {
            return true;
        }
        let major: V = rotate(
            v(fmax(rx, ry), 0.0f64),
            angle
                + (if ry > rx {
                    (3.141592653589793f64 / 2.0f64)
                } else {
                    0.0f64
                }),
        );
        if fill != 4294967295u32 && ((*w).fills as i32) != 0 {
            let path = cad_polyline(PlanRef::from_raw(o), 128);
            hatch(w, &path.points, fill, 0.0, 0.0, false, false);
        }
        if !begin(
            w,
            c"ELLIPSE".as_ptr().cast_mut(),
            to_rgb(ink),
            weight,
            dash,
            false,
        ) {
            return true;
        }
        fputs(c"100\nAcDbEllipse\n".as_ptr().cast_mut(), (*w).file);
        write_xy(w, 0, c, true);
        let axis: V = dxf_xy(w, major);
        let a: V = rotate(v(rx, 0.0f64), angle);
        let b: V = rotate(v(0.0f64, ry), angle);
        let span: V = v(hypot(a.x, b.x), hypot(a.y, b.y));
        track(w, dxf_xy(w, sub(c, span)));
        track(w, dxf_xy(w, add(c, span)));
        fprintf(
            (*w).file,
            c"11\n%.13g\n21\n%.13g\n31\n0\n40\n%.13g\n41\n0\n42\n6.283185307179586\n"
                .as_ptr()
                .cast_mut(),
            axis.x,
            axis.y,
            fmin(rx, ry) / fmax(rx, ry),
        );
    } else {
        return false;
    }
    return true;
}

/* DXF versions before 2007 use Unicode escapes. Encode each UTF-16 word so
characters outside the basic plane survive the return trip as well. */

unsafe fn escaped_label(s: *mut i8, multi: *mut bool) -> *mut i8 {
    let n: i32 = MultiByteToWideChar(65001u32, 8u32, s, -1i32, null_mut::<u16>(), 0);
    if n <= 1 || n > 262144 {
        return null_mut::<i8>();
    }
    let wide0: *mut u16 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<u16>())) as *mut u16);
    wide(wide0, n, s);
    (*multi) = (wcspbrk(wide0, wide_ptr!("\r\n")) != (null_mut::<c_void>() as *mut u16));
    let mut length0: usize = 0usize;
    {
        let mut i: i32 = 0;
        while i < n - 1 {
            length0 += (if (*wide0.offset(i as isize) as i32) >= 127
                || (*wide0.offset(i as isize) as i32) == 37
            {
                7
            } else {
                1
            }) as usize;
            i += 1;
        }
    }
    if length0 > 249usize {
        (*multi) = true;
    }
    let out: *mut i8 = (resize(null_mut::<c_void>(), (n as usize) * 7usize + 1usize) as *mut i8);
    let mut p: *mut i8 = out;
    {
        let mut i: i32 = 0;
        while i < n - 1 {
            {
                let c: u16 = *wide0.offset(i as isize);
                if (c as i32) == 10 || (c as i32) == 13 {
                    if (c as i32) == 13 && (*wide0.offset((i + 1) as isize) as i32) == 10 {
                        i += 1;
                    }
                    (*{
                        let place = &raw mut p;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = 92 as i8;
                    (*{
                        let place = &raw mut p;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = 80 as i8;
                } else if (c as i32) >= 127
                    || (c as i32) == 37
                    || ((c as i32) == 92 && (*wide0.offset((i + 1) as isize) as i32) == 85)
                {
                    {
                        let place = &raw mut p;
                        *place = (*place).offset(snprintf(
                            p,
                            8usize,
                            c"\\U+%04X".as_ptr().cast_mut(),
                            c as u32,
                        ) as isize);
                        *place
                    };
                } else if (c as i32) >= 32 || (c as i32) == 9 {
                    if (*multi as i32) != 0
                        && ((c as i32) == 92 || (c as i32) == 123 || (c as i32) == 125)
                    {
                        (*{
                            let place = &raw mut p;
                            let old = *place;
                            *place = (*place).add(1);
                            old
                        }) = 92 as i8;
                    }
                    (*{
                        let place = &raw mut p;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = (if (c as i32) == 9 {
                        32
                    } else {
                        ((c as i8) as i32)
                    }) as i8;
                }
            }
            i += 1;
        }
    }
    (*p) = 0 as i8;
    free(wide0 as *mut c_void);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_caption(
    w: *mut DxfWriter,
    p: V,
    s: *mut i8,
    size: f64,
    angle: f64,
    ink: u32,
    align: u32,
    baseline: i32,
) {
    if (!dxf_ready(w)
        || s.is_null()
        || (*s.offset(strspn(s, c" \t\r\n".as_ptr().cast_mut()) as isize)) == 0
        || size <= 0.0f64)
    {
        return;
    }
    let mut multi: bool = false;
    let encoded: *mut i8 = escaped_label(s, &raw mut multi);
    if encoded.is_null() {
        (*w).failed = true;
        return;
    }
    if !begin(
        w,
        if (multi as i32) != 0 {
            c"MTEXT".as_ptr().cast_mut()
        } else {
            c"TEXT".as_ptr().cast_mut()
        },
        to_rgb(ink),
        -1i32 as f64,
        0,
        false,
    ) {
        free(encoded as *mut c_void);
        return;
    }
    let f: *mut c_void = (*w).file;
    let col: i32 = if align == 6u32 {
        1
    } else {
        (if align == 2u32 { 2 } else { 0 })
    };
    fprintf(
        f,
        c"100\n%s\n".as_ptr().cast_mut(),
        if (multi as i32) != 0 {
            c"AcDbMText".as_ptr().cast_mut()
        } else {
            c"AcDbText".as_ptr().cast_mut()
        },
    );
    write_xy(w, 0, p, true);
    fprintf(f, c"40\n%.13g\n".as_ptr().cast_mut(), size * (*w).scale);
    if multi {
        let row: i32 = if baseline == 2 {
            0
        } else {
            (if baseline == 1 { 1 } else { 2 })
        };
        fprintf(
            f,
            c"41\n0\n71\n%d\n72\n1\n".as_ptr().cast_mut(),
            1 + row * 3 + col,
        );
        let mut t: *mut i8 = encoded;
        let mut left: usize = strlen(t);
        while left > 250usize {
            let mut chunk: usize = 250usize;
            {
                let mut j: usize = 244usize;
                'cycle2: while j < 250usize {
                    if (*t.offset(j as isize) as i32) == 92
                        && (*t.offset((j + 1usize) as isize) as i32) == 85
                        && (*t.offset((j + 2usize) as isize) as i32) == 43
                    {
                        chunk = j;
                        break 'cycle2;
                    }
                    j += 1;
                }
            }
            fprintf(f, c"3\n%.*s\n".as_ptr().cast_mut(), chunk as i32, t);
            left -= chunk;
            {
                let place = &raw mut t;
                *place = (*place).offset(chunk as isize);
                *place
            };
        }
        fprintf(
            f,
            c"1\n%s\n7\nStandard\n11\n%.13g\n21\n%.13g\n31\n0\n"
                .as_ptr()
                .cast_mut(),
            t,
            cos(angle),
            -sin(angle),
        );
    } else {
        fprintf(
            f,
            c"1\n%s\n50\n%.13g\n7\nStandard\n72\n%d\n"
                .as_ptr()
                .cast_mut(),
            encoded,
            degrees_of(-angle),
            col,
        );
        write_xy(w, 1, p, true);
        fprintf(
            f,
            c"100\nAcDbText\n73\n%d\n".as_ptr().cast_mut(),
            baseline + 1,
        );
    }
    free(encoded as *mut c_void);
}

/// # Safety
/// The writer must be a live export. The element and its non-null text,
/// trees and vertex array remain readable for the call.
#[no_mangle]
pub unsafe extern "C" fn dxf_primitive(w: *mut DxfWriter, e: *const ImportElement) -> bool {
    if w.is_null() || e.is_null() {
        return false;
    }
    // SAFETY: all borrowed fields are read synchronously and none are retained.
    unsafe {
        let e = &*e;
        let shape = ImportedShape {
            element: e,
            points: if e.kind == IMPORT_PATH {
                native_points(e.points, e.n)
            } else {
                &[]
            },
            source: PlanRef::from_raw(e.source),
            owner: PlanRef::from_raw(e.owner),
            layer: if e.layer.is_null() {
                c""
            } else {
                CStr::from_ptr(e.layer)
            },
            dash: if e.dash.is_null() {
                c""
            } else {
                CStr::from_ptr(e.dash)
            },
            mapped: c"",
        };
        write_primitive(w, shape)
    }
}

pub(crate) unsafe fn write_primitive(w: *mut DxfWriter, shape: ImportedShape<'_>) -> bool {
    let e = shape.element;
    dxf_layer(w, shape.layer.as_ptr().cast_mut(), true);
    let dash = stroke_code(shape.dash);
    let width = if e.weight < 0.0 {
        0.75
    } else {
        e.weight / 25.0
    };
    let ink = from_rgb(if shape.owner.flag(c"mono") {
        cad_paper_color(e.color, e.fill, true)
    } else {
        e.color
    });
    let (stroke, fill) = if e.fill {
        (u32::MAX, ink)
    } else {
        (ink, u32::MAX)
    };
    match e.kind {
        IMPORT_PATH if e.hatch => write_pattern(w, shape.points, ink, e.angle, e.spacing, false),
        IMPORT_PATH => write_dxf_path(
            w,
            shape.points,
            e.closed || e.fill,
            stroke,
            fill,
            width,
            if e.fill { 0 } else { dash },
        ),
        IMPORT_CIRCLE | IMPORT_ARC => {
            let sweep = if e.kind == IMPORT_CIRCLE {
                std::f64::consts::TAU
            } else {
                e.sweep
            };
            dxf_circle(
                w, e.anchor, e.radius, e.angle, sweep, stroke, fill, width, dash,
            );
        }
        IMPORT_POINT => spot(w, e.anchor, ink),
        IMPORT_LABEL => {
            let (align, base) = cad_alignment(shape.source);
            dxf_caption(
                w,
                e.anchor,
                shape.source.text(c"s").as_ptr().cast_mut(),
                e.height,
                e.angle,
                ink,
                align,
                base,
            );
        }
        _ => {}
    }
    dxf_ready(w)
}

/* Input axes are the native 3D scene's X, height, plan Y, in inches. */

/// # Safety
/// The writer is a live export. The input points to three readable vertices.
#[no_mangle]
pub unsafe extern "C" fn dxf_face(w: *mut DxfWriter, q: *const V3, color0: u32) -> bool {
    if w.is_null() || q.is_null() {
        return false;
    }
    // SAFETY: the native face format supplies exactly three vertices.
    unsafe { write_triangle(w, &*q.cast::<[V3; 3]>(), color0) }
}

pub(crate) unsafe fn write_triangle(w: *mut DxfWriter, q: &[V3; 3], color0: u32) -> bool {
    if !begin(
        w,
        c"3DFACE".as_ptr().cast_mut(),
        color0,
        -1i32 as f64,
        0,
        true,
    ) {
        return false;
    }
    fputs(c"100\nAcDbFace\n".as_ptr().cast_mut(), (*w).file);
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let p = q[i.min(2) as usize];
                let pos: V = dxf_xy(w, v(p.x, p.z));
                let z: f64 = p.y * (*w).scale;
                if !(fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
                    return false;
                }
                track(w, pos);
                (*w).zmin = fmin((*w).zmin, z);
                (*w).zmax = fmax((*w).zmax, z);
                fprintf(
                    (*w).file,
                    c"%d\n%.13g\n%d\n%.13g\n%d\n%.13g\n".as_ptr().cast_mut(),
                    10 + i,
                    pos.x,
                    20 + i,
                    pos.y,
                    30 + i,
                    z,
                );
            }
            i += 1;
        }
    }
    return dxf_ready(w);
}

/* Stable handles below 0x100 for built-in records, then layers. Geometry
starts at 0x10000 so names and counts can be discovered while streaming. */

unsafe fn table(f: *mut c_void, name: *mut i8, handle: i32, n: i32) {
    fprintf(
        f,
        c"0\nTABLE\n2\n%s\n5\n%X\n330\n0\n100\nAcDbSymbolTable\n70\n%d\n"
            .as_ptr()
            .cast_mut(),
        name,
        handle,
        n,
    );
}

unsafe fn record(f: *mut c_void, type_: *mut i8, h: i32, owner0: i32, subtype: *mut i8) {
    fprintf(
        f,
        c"0\n%s\n5\n%X\n330\n%X\n100\nAcDbSymbolTableRecord\n100\nAcDb%sTableRecord\n"
            .as_ptr()
            .cast_mut(),
        type_,
        h,
        owner0,
        subtype,
    );
}

unsafe fn line_type(f: *mut c_void, h: i32, name: *mut i8, n: i32, pattern: *mut f64, scale: f64) {
    record(
        f,
        c"LTYPE".as_ptr().cast_mut(),
        h,
        3,
        c"Linetype".as_ptr().cast_mut(),
    );
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            total += fabs(*pattern.offset(i as isize));
            i += 1;
        }
    }
    fprintf(
        f,
        c"2\n%s\n70\n0\n3\n%s\n72\n65\n73\n%d\n40\n%.10g\n"
            .as_ptr()
            .cast_mut(),
        name,
        name,
        n,
        total * scale,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            fprintf(
                f,
                c"49\n%.10g\n74\n0\n".as_ptr().cast_mut(),
                (*pattern.offset(i as isize)) * scale,
            );
            i += 1;
        }
    }
}

unsafe fn end_dxf_table(f: *mut c_void) {
    fputs(c"0\nENDTAB\n".as_ptr().cast_mut(), f);
}

unsafe fn space_block(f: *mut c_void, name: *mut i8, paper_local: bool) {
    let h: i32 = 34 + (paper_local as i32) * 2;
    let owner0: i32 = 32 + (paper_local as i32);
    let flag0: *mut i8 = if (paper_local as i32) != 0 {
        c"67\n1\n".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
    fprintf(f, c"0\nBLOCK\n5\n%X\n330\n%X\n100\nAcDbEntity\n%s8\n0\n100\nAcDbBlockBegin\n2\n%s\n70\n0\n10\n0\n20\n0\n30\n0\n3\n%s\n1\n\n0\nENDBLK\n5\n%X\n330\n%X\n100\nAcDbEntity\n%s8\n0\n100\nAcDbBlockEnd\n".as_ptr().cast_mut(), h, owner0, flag0, name, name,  h + 1 , owner0, flag0);
}

unsafe fn write_header(w: *mut DxfWriter, f: *mut c_void) {
    let lo: V = (*w).box_.lo;
    let hi: V = (*w).box_.hi;
    let version: *mut i8 = if ((*w).rgb as i32) != 0
        || (is(
            (*w).options,
            c"version".as_ptr().cast_mut(),
            c"AC1018".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        c"AC1018".as_ptr().cast_mut()
    } else {
        c"AC1015".as_ptr().cast_mut()
    };
    let metric: bool = (*w).unit_code >= 4 && (*w).unit_code <= 6;
    fprintf(f, c"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n%s\n9\n$DWGCODEPAGE\n3\nANSI_1252\n9\n$INSBASE\n10\n0\n20\n0\n30\n0\n9\n$EXTMIN\n10\n%.13g\n20\n%.13g\n30\n%.13g\n9\n$EXTMAX\n10\n%.13g\n20\n%.13g\n30\n%.13g\n9\n$LIMMIN\n10\n%.13g\n20\n%.13g\n9\n$LIMMAX\n10\n%.13g\n20\n%.13g\n9\n$LTSCALE\n40\n1\n9\n$TEXTSTYLE\n7\nStandard\n9\n$CLAYER\n8\n0\n9\n$LUNITS\n70\n%d\n9\n$INSUNITS\n70\n%d\n9\n$MEASUREMENT\n70\n%d\n9\n$HANDSEED\n5\n%X\n0\nENDSEC\n0\nSECTION\n2\nCLASSES\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n".as_ptr().cast_mut(), version,  lo .x,  lo .y, (*w).zmin,  hi .x,  hi .y, (*w).zmax,  lo .x,  lo .y,  hi .x,  hi .y,  if  (metric as i32) != 0  { 2 } else { 4 } , (*w).unit_code,  metric as i32 ,  FIRST_HANDLE + (*w).count );
    table(f, c"VPORT".as_ptr().cast_mut(), 1, 1);
    record(
        f,
        c"VPORT".as_ptr().cast_mut(),
        2,
        1,
        c"Viewport".as_ptr().cast_mut(),
    );
    fprintf(f, c"2\n*Active\n70\n0\n10\n0\n20\n0\n11\n1\n21\n1\n12\n%.13g\n22\n%.13g\n13\n0\n23\n0\n14\n1\n24\n1\n15\n1\n25\n1\n16\n0\n26\n0\n36\n1\n17\n0\n27\n0\n37\n0\n40\n%.13g\n41\n1.6\n42\n50\n43\n0\n44\n0\n50\n0\n51\n0\n71\n0\n72\n100\n73\n1\n74\n3\n75\n0\n76\n0\n77\n0\n78\n0\n".as_ptr().cast_mut(),  ( lo .x +  hi .x) * 0.5f64 ,  ( lo .y +  hi .y) * 0.5f64 ,  1.1f64 * fmax(1.0f64, fmax(  hi .y -  lo .y ,  ( hi .x -  lo .x) / 1.6f64 )) );
    end_dxf_table(f);
    table(f, c"LTYPE".as_ptr().cast_mut(), 3, 7);
    let mut dashed: [f64; 2] = [12.0f64, -6i32 as f64];
    let mut hidden: [f64; 2] = [6.0f64, -3i32 as f64];
    let mut dot0: [f64; 2] = [0.0f64, -4i32 as f64];
    let mut center: [f64; 4] = [16.0f64, -4i32 as f64, 3.0f64, -4i32 as f64];
    let scale: f64 = (2.0f64 * (*w).scale) / (*w).zoom;
    line_type(
        f,
        4,
        c"ByBlock".as_ptr().cast_mut(),
        0,
        null_mut::<f64>(),
        scale,
    );
    line_type(
        f,
        5,
        c"ByLayer".as_ptr().cast_mut(),
        0,
        null_mut::<f64>(),
        scale,
    );
    line_type(
        f,
        6,
        c"Continuous".as_ptr().cast_mut(),
        0,
        null_mut::<f64>(),
        scale,
    );
    line_type(
        f,
        7,
        c"DASHED".as_ptr().cast_mut(),
        2,
        &raw mut dashed as *mut f64,
        scale,
    );
    line_type(
        f,
        8,
        c"HIDDEN".as_ptr().cast_mut(),
        2,
        &raw mut hidden as *mut f64,
        scale,
    );
    line_type(
        f,
        9,
        c"DOT".as_ptr().cast_mut(),
        2,
        &raw mut dot0 as *mut f64,
        scale,
    );
    line_type(
        f,
        10,
        c"CENTER".as_ptr().cast_mut(),
        4,
        &raw mut center as *mut f64,
        scale,
    );
    end_dxf_table(f);
    table(f, c"LAYER".as_ptr().cast_mut(), 11, (*w).n);
    {
        let mut i: i32 = 0;
        while i < (*w).n {
            {
                let l: *mut OutLayer = (*w).layers.offset(i as isize);
                record(
                    f,
                    c"LAYER".as_ptr().cast_mut(),
                    FIRST_LAYER + i,
                    11,
                    c"Layer".as_ptr().cast_mut(),
                );
                fprintf(
                    f,
                    c"2\n%s\n70\n0\n62\n%d\n6\nContinuous\n370\n-3\n"
                        .as_ptr()
                        .cast_mut(),
                    &raw mut (*l).name as *mut i8,
                    (*l).aci,
                );
            }
            i += 1;
        }
    }
    end_dxf_table(f);
    table(f, c"STYLE".as_ptr().cast_mut(), 12, 1);
    record(
        f,
        c"STYLE".as_ptr().cast_mut(),
        13,
        12,
        c"TextStyle".as_ptr().cast_mut(),
    );
    fputs(
        c"2\nStandard\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n2.5\n3\narial.ttf\n4\n\n"
            .as_ptr()
            .cast_mut(),
        f,
    );
    end_dxf_table(f);
    table(f, c"VIEW".as_ptr().cast_mut(), 14, 0);
    end_dxf_table(f);
    table(f, c"UCS".as_ptr().cast_mut(), 15, 0);
    end_dxf_table(f);
    table(f, c"APPID".as_ptr().cast_mut(), 16, 1);
    record(
        f,
        c"APPID".as_ptr().cast_mut(),
        17,
        16,
        c"RegApp".as_ptr().cast_mut(),
    );
    fputs(c"2\nACAD\n70\n0\n".as_ptr().cast_mut(), f);
    end_dxf_table(f);
    table(f, c"DIMSTYLE".as_ptr().cast_mut(), 18, 1);
    fputs(c"100\nAcDbDimStyleTable\n71\n1\n340\n13\n0\nDIMSTYLE\n105\n13\n330\n12\n100\nAcDbSymbolTableRecord\n100\nAcDbDimStyleTableRecord\n2\nStandard\n70\n0\n".as_ptr().cast_mut(), f);
    end_dxf_table(f);
    table(f, c"BLOCK_RECORD".as_ptr().cast_mut(), 31, 2);
    record(
        f,
        c"BLOCK_RECORD".as_ptr().cast_mut(),
        32,
        31,
        c"Block".as_ptr().cast_mut(),
    );
    fputs(c"2\n*Model_Space\n".as_ptr().cast_mut(), f);
    record(
        f,
        c"BLOCK_RECORD".as_ptr().cast_mut(),
        33,
        31,
        c"Block".as_ptr().cast_mut(),
    );
    fputs(c"2\n*Paper_Space\n".as_ptr().cast_mut(), f);
    end_dxf_table(f);
    fputs(c"0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n".as_ptr().cast_mut(), f);
    space_block(f, c"*Model_Space".as_ptr().cast_mut(), false);
    space_block(f, c"*Paper_Space".as_ptr().cast_mut(), true);
    fputs(
        c"0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".as_ptr().cast_mut(),
        f,
    );
}

#[no_mangle]
pub unsafe extern "C" fn dxf_finish(w: *mut DxfWriter, out: *mut c_void) -> bool {
    if w.is_null() {
        return false;
    }
    let mut ok: bool = !out.is_null()
        && !(*w).failed
        && (*w).count != 0
        && ferror((*w).file) == 0
        && _ftelli64((*w).file) <= MAX_BYTES
        && _fseeki64((*w).file, 0i64, 0) == 0;
    if ok {
        write_header(w, out);
        let mut data: [i8; 32768] = [0; 32768];
        let mut n: usize = 0;
        'cycle1: while ({
            let value = fread(
                (&raw mut data as *mut i8) as *mut c_void,
                1usize,
                size_of::<[i8; 32768]>(),
                (*w).file,
            );
            n = value;
            value
        } > 0usize)
        {
            if fwrite((&raw mut data as *mut i8) as *mut c_void, 1usize, n, out) != n {
                ok = false;
                break 'cycle1;
            }
        }
        fputs(c"0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\n26\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nACAD_GROUP\n350\n27\n0\nDICTIONARY\n5\n27\n330\n26\n100\nAcDbDictionary\n281\n1\n0\nENDSEC\n0\nEOF\n".as_ptr().cast_mut(), out);
        ok = ((ok as i32) != 0
            && ferror(out) == 0
            && ferror((*w).file) == 0
            && _ftelli64(out) <= MAX_BYTES);
    }
    fclose((*w).file);
    free((*w).hash as *mut c_void);
    free((*w).layers as *mut c_void);
    free(w as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn dxf_write(out: *mut c_void, options: *mut Json) -> bool {
    let w: *mut DxfWriter = dxf_begin(options);
    if w.is_null() {
        return false;
    }
    let all: bool = flag(options, c"all".as_ptr().cast_mut());
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                if !all && i != app().level.get() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if all {
                    if (*w).centerlines {
                        snprintf(
                            &raw mut (*w).prefix as *mut i8,
                            size_of::<[i8; 512]>(),
                            c"Floor_%d_".as_ptr().cast_mut(),
                            i + 1,
                        );
                    } else {
                        format_utf8!(
                            ((&raw mut (*w).prefix) as *mut i8),
                            size_of::<[i8; 512]>(),
                            c"%.480s - ".as_ptr().cast_mut(),
                            text(at(levels, i), c"name".as_ptr().cast_mut())
                        );
                    }
                }
                dxf_layer(w, c"0".as_ptr().cast_mut(), true);
                if !dxf_floor_plan(w, i, options) {
                    (*w).failed = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    return dxf_finish(w, out);
}

#[no_mangle]
pub unsafe extern "C" fn save_dxf(path: *mut u16, options: *mut Json) -> bool {
    let mut out: FileOutput = FileOutput::default();
    let stream: *mut c_void = begin_output(&raw mut out, path);
    return !stream.is_null() && (end_output(&raw mut out, dxf_write(stream, options)) as i32) != 0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DrawingChoice {
    pub unit: [i8; 8],
    pub scale: [i8; 8],
    pub version: [i8; 10],
    pub dwg_version: [i8; 12],
    pub fills: bool,
    pub patterns: bool,
    pub aci: bool,
}
thread_local! {
    static DRAWING_CHOICE: std::cell::Cell<DrawingChoice> = const { std::cell::Cell::new(DrawingChoice {
    unit: [0i8, 0, 0, 0, 0, 0, 0, 0],
    scale: [52i8, 56, 0, 0, 0, 0, 0, 0],
    version: [65i8, 67, 49, 48, 49, 53, 0, 0, 0, 0],
    dwg_version: [65i8, 67, 65, 68, 50, 48, 49, 56, 0, 0, 0, 0],
    fills: true,
    patterns: true,
    aci: true,
}) };
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ExportFields {
    pub options: *mut Json,
    pub indexed_version: [i8; 10],
    pub indexed: bool,
}
unsafe extern "C" fn drawing_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let fields: *mut ExportFields = context as *mut ExportFields;
    let draft: *mut Json = inspector_draft((*fields).options, changes);
    let aci: bool = flag(draft, c"aci".as_ptr().cast_mut());
    let dwg: bool = is(
        draft,
        c"format".as_ptr().cast_mut(),
        c"dwg".as_ptr().cast_mut(),
    );
    if aci {
        if ((*fields).indexed as i32) != 0
            && !get(changes, c"version".as_ptr().cast_mut()).is_null()
        {
            snprintf(
                &raw mut (*fields).indexed_version as *mut i8,
                size_of::<[i8; 10]>(),
                c"%s".as_ptr().cast_mut(),
                text(changes, c"version".as_ptr().cast_mut()),
            );
        }
        setstr(
            draft,
            c"version".as_ptr().cast_mut(),
            &raw mut (*fields).indexed_version as *mut i8,
        );
    } else {
        setstr(
            draft,
            c"version".as_ptr().cast_mut(),
            c"AC1018".as_ptr().cast_mut(),
        );
    }
    (*fields).indexed = aci;
    sync_inspector_field(
        h,
        (*fields).options,
        changes,
        draft,
        c"version".as_ptr().cast_mut(),
    );
    enable_inspector_field(h, c"version".as_ptr().cast_mut(), (aci as i32) != 0 && !dwg);
    enable_inspector_field(h, c"dwgVersion".as_ptr().cast_mut(), dwg);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn export_drawing(command: i32) -> bool {
    let mut dwg: bool = command == DWG_FILE || command == DWG_ALL_FILE;
    let mut all: bool = command == DXF_ALL_FILE || command == DWG_ALL_FILE;
    let mut converter: [u16; 260] = [0; 260];
    let available: bool = find_converter(&raw mut converter as *mut u16);
    let options: *mut Json = node(OBJECT);
    let mut choice = DRAWING_CHOICE.get();
    setstr(
        options,
        c"format".as_ptr().cast_mut(),
        if (dwg as i32) != 0 {
            c"dwg".as_ptr().cast_mut()
        } else {
            c"dxf".as_ptr().cast_mut()
        },
    );
    setstr(
        options,
        c"scope".as_ptr().cast_mut(),
        if (all as i32) != 0 {
            c"all".as_ptr().cast_mut()
        } else {
            c"current".as_ptr().cast_mut()
        },
    );
    setstr(
        options,
        c"layerSetId".as_ptr().cast_mut(),
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
    );
    setstr(
        options,
        c"units".as_ptr().cast_mut(),
        if (choice.unit[0] as i32) != 0 {
            (&raw mut choice.unit as *mut i8)
        } else {
            (if units(plan()) >= MM {
                c"mm".as_ptr().cast_mut()
            } else {
                c"in".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        options,
        c"scale".as_ptr().cast_mut(),
        &raw mut choice.scale as *mut i8,
    );
    setstr(
        options,
        c"version".as_ptr().cast_mut(),
        &raw mut choice.version as *mut i8,
    );
    setstr(
        options,
        c"dwgVersion".as_ptr().cast_mut(),
        &raw mut choice.dwg_version as *mut i8,
    );
    setbool(options, c"fills".as_ptr().cast_mut(), choice.fills);
    setbool(options, c"patterns".as_ptr().cast_mut(), choice.patterns);
    setbool(options, c"aci".as_ptr().cast_mut(), choice.aci);
    let mut fields: [Setting; 12] = [Setting { page: wide_ptr!("Drawing"), path: c"scope".as_ptr().cast_mut(), label: wide_ptr!("Floors"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"current=Current floor|all=All floors (prefix layers with floor name)".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"layerSetId".as_ptr().cast_mut(), label: wide_ptr!("Layer set"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: get(plan(), c"layerSets".as_ptr().cast_mut()) }, Setting { page: wide_ptr!("Drawing"), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Drawing units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"in=Inches|ft=Feet|mm=Millimeters|cm=Centimeters|m=Meters".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"scale".as_ptr().cast_mut(), label: wide_ptr!("Text and symbol scale"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"96=1/8\" to 1 foot (1:96)|64=3/16\" to 1 foot (1:64)|48=1/4\" to 1 foot (1:48)|24=1/2\" to 1 foot (1:24)|50=1:50|100=1:100|200=1:200".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"fills".as_ptr().cast_mut(), label: wide_ptr!("Export filled areas"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"patterns".as_ptr().cast_mut(), label: wide_ptr!("Export pattern lines"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"aci".as_ptr().cast_mut(), label: wide_ptr!("Use AutoCAD index colors"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Drawing"), path: c"_size".as_ptr().cast_mut(), label: wide_ptr!("Dimensions"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"All objects are exported at full size.".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("File"), path: c"format".as_ptr().cast_mut(), label: wide_ptr!("File format"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:  if  (available as i32) != 0  { c"dxf=DXF (ASCII)|dwg=DWG (ODA File Converter)".as_ptr().cast_mut() } else { c"dxf=DXF (ASCII)|dwg=DWG (requires ODA File Converter)".as_ptr().cast_mut() } , ..Default::default() }, Setting { page: wide_ptr!("File"), path: c"version".as_ptr().cast_mut(), label: wide_ptr!("DXF version"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"AC1015=AutoCAD 2000|AC1018=AutoCAD 2004".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("File"), path: c"dwgVersion".as_ptr().cast_mut(), label: wide_ptr!("DWG version"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD 2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("File"), path: c"_rgb".as_ptr().cast_mut(), label: wide_ptr!("RGB colors"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"True color uses DXF 2004.".as_ptr().cast_mut(), ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export Drawing"),
        target: options,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app().main.get(),
        ..Default::default()
    };
    let mut context: ExportFields = ExportFields {
        options: options,
        ..Default::default()
    };
    snprintf(
        &raw mut context.indexed_version as *mut i8,
        size_of::<[i8; 10]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut choice.version as *mut i8,
    );
    ui.context = &raw mut context as *mut c_void;
    ui.on_edit = Some(drawing_fields);
    let mut ok: bool = true;
    if inspect_settings(&raw mut ui) {
        dwg = is(
            options,
            c"format".as_ptr().cast_mut(),
            c"dwg".as_ptr().cast_mut(),
        );
        all = is(
            options,
            c"scope".as_ptr().cast_mut(),
            c"all".as_ptr().cast_mut(),
        );
        choice.aci = flag(options, c"aci".as_ptr().cast_mut());
        choice.fills = flag(options, c"fills".as_ptr().cast_mut());
        choice.patterns = flag(options, c"patterns".as_ptr().cast_mut());
        snprintf(
            &raw mut choice.unit as *mut i8,
            size_of::<[i8; 8]>(),
            c"%s".as_ptr().cast_mut(),
            text(options, c"units".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut choice.scale as *mut i8,
            size_of::<[i8; 8]>(),
            c"%s".as_ptr().cast_mut(),
            text(options, c"scale".as_ptr().cast_mut()),
        );
        snprintf(
            &raw mut choice.version as *mut i8,
            size_of::<[i8; 10]>(),
            c"%s".as_ptr().cast_mut(),
            &raw mut context.indexed_version as *mut i8,
        );
        snprintf(
            &raw mut choice.dwg_version as *mut i8,
            size_of::<[i8; 12]>(),
            c"%s".as_ptr().cast_mut(),
            text(options, c"dwgVersion".as_ptr().cast_mut()),
        );
        DRAWING_CHOICE.set(choice);
        setbool(options, c"all".as_ptr().cast_mut(), all);
        setnum(
            options,
            c"zoom".as_ptr().cast_mut(),
            96.0f64 / fmax(1.0f64, atof(&raw mut choice.scale as *mut i8)),
        );
        if (dwg as i32) != 0 || !choice.aci {
            setstr(
                options,
                c"version".as_ptr().cast_mut(),
                c"AC1018".as_ptr().cast_mut(),
            );
        }
        if (dwg as i32) != 0 && !available {
            notice(wide_ptr!("DWG requires ODA File Converter. Install it in Program Files or export a DXF drawing."));
        } else {
            let path: *mut u16 = file_buffer();
            export_filename(
                path,
                null_mut::<i8>(),
                (if (all as i32) != 0 {
                    null_mut::<i8>()
                } else {
                    text(floor_data(), c"name".as_ptr().cast_mut())
                }),
                if (dwg as i32) != 0 {
                    wide_ptr!(".dwg")
                } else {
                    wide_ptr!(".dxf")
                },
            );
            if select_file(
                path,
                true,
                if (dwg as i32) != 0 {
                    wide_ptr!("dwg")
                } else {
                    wide_ptr!("dxf")
                },
                if (dwg as i32) != 0 {
                    wide_ptr!("AutoCAD drawing (*.dwg)\0*.dwg\0")
                } else {
                    wide_ptr!("AutoCAD DXF (*.dxf)\0*.dxf\0")
                },
            ) {
                let previous: *mut c_void = SetCursor(LoadCursorW(
                    null_mut::<c_void>(),
                    (32514u16 as u64) as *mut u16,
                ));
                ok = (if (dwg as i32) != 0 {
                    (save_dwg(&raw mut converter as *mut u16, path, options) as i32)
                } else {
                    (save_dxf(path, options) as i32)
                }) != 0;
                SetCursor(previous);
            }
            free(path as *mut c_void);
        }
    }
    drop(options);
    return ok;
}
