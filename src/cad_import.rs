use crate::*;

/// Build the AutoCAD Color Index palette: ten fixed colors, 240 hue ramps and
/// six greys. Computed at compile time, so lookups need no lazy setup.
const fn build_palette() -> [u32; 256] {
    const PRIMARY: [u32; 10] = [
        0, 16711680, 16776960, 65280, 65535, 255, 16711935, 16777215, 8421504, 12632256,
    ];
    const LEVELS: [i32; 5] = [255, 204, 153, 127, 76];
    const GREY: [i32; 6] = [51, 91, 132, 173, 214, 255];
    let mut palette = [0u32; 256];
    let mut i = 0;
    while i < 10 {
        palette[i] = PRIMARY[i];
        i += 1;
    }
    let mut i: i32 = 10;
    while i < 250 {
        let hue = (i - 10) / 10;
        let value = LEVELS[((i % 10) / 2) as usize];
        let ramp = if hue % 8 <= 4 { hue % 8 } else { 8 - hue % 8 };
        let mid = if i % 2 != 0 {
            value * (4 + ramp) / 8
        } else {
            value * ramp / 4
        };
        let lo = if i % 2 != 0 { value / 2 } else { 0 };
        let parts = [value, mid, lo, lo, mid, value];
        let j = (hue / 4) as usize;
        palette[i as usize] =
            ((parts[j] << 16) | (parts[(j + 4) % 6] << 8) | parts[(j + 2) % 6]) as u32;
        i += 1;
    }
    let mut i = 0;
    while i < 6 {
        palette[250 + i] = (GREY[i] as u32) * 65793;
        i += 1;
    }
    palette
}

static PALETTE: [u32; 256] = build_palette();

#[no_mangle]
pub extern "C" fn cad_aci(index: i32) -> u32 {
    if index <= -256 || index >= 256 || index == 0 || index == 7 || index == -7 {
        return 2039583;
    }
    PALETTE[index.unsigned_abs() as usize]
}

/// Channel extremes of a packed RGB color as (lowest, highest).
fn spread(c: u32) -> (i32, i32) {
    let r = ((c >> 16) & 255) as i32;
    let g = ((c >> 8) & 255) as i32;
    let b = (c & 255) as i32;
    (r.min(g).min(b), r.max(g).max(b))
}

#[no_mangle]
pub extern "C" fn cad_nearest(c: u32, fill: bool) -> i32 {
    let (lo, hi) = spread(c);
    if hi <= 72 && hi - lo <= 24 {
        return 7;
    }
    if lo >= 245 {
        return if fill { 255 } else { 7 };
    }
    let r = ((c >> 16) & 255) as i32;
    let g = ((c >> 8) & 255) as i32;
    let b = (c & 255) as i32;
    let mut best = 7;
    let mut score = 1e20f64;
    for (i, &x) in PALETTE.iter().enumerate().skip(1) {
        if i == 7 {
            continue;
        }
        let rx = ((x >> 16) & 255) as i32;
        let rm = (rx + r) as f64 * 0.5;
        let dr = (rx - r) as f64;
        let dg = (((x >> 8) & 255) as i32 - g) as f64;
        let db = ((x & 255) as i32 - b) as f64;
        let d =
            (2.0 + rm / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - rm) / 256.0) * db * db;
        if d < score {
            score = d;
            best = i as i32;
        }
    }
    best
}

fn intensity(mut c: f64) -> f64 {
    c /= 255.0f64;
    return if c <= 0.03928f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

#[no_mangle]
pub extern "C" fn cad_paper_color(c: u32, fill: bool, mono: bool) -> u32 {
    let r = ((c >> 16) & 255) as f64;
    let g = ((c >> 8) & 255) as f64;
    let b = (c & 255) as f64;
    if mono {
        return if fill {
            (round(0.299 * r + 0.587 * g + 0.114 * b) as u32) * 65793
        } else {
            4013373
        };
    }
    if fill {
        return c;
    }
    let mut k = 1.0f64;
    for i in 0..12 {
        let lum = 0.2126 * intensity(r * k) + 0.7152 * intensity(g * k) + 0.0722 * intensity(b * k);
        if lum <= 0.45 {
            break;
        }
        if i == 0 {
            let (lo, hi) = spread(c);
            if hi - lo < 24 {
                return if lum > 0.75 { 2500134 } else { 5921370 };
            }
        }
        k *= 0.85;
    }
    ((round(r * k) as u32) << 16) | ((round(g * k) as u32) << 8) | (round(b * k) as u32)
}

#[no_mangle]
pub unsafe extern "C" fn cad_source_data(p: *mut Json, o: *mut Json) -> *mut Json {
    return get(
        get(p, c"cadData".as_ptr().cast_mut()),
        text(o, c"src".as_ptr().cast_mut()),
    );
}

fn imported_point(imp: PlanRef<'_>, mut local: V) -> V {
    if imp.flag(c"mirrorY") {
        local.y = -local.y;
    }
    return add(
        imp.xy(),
        rotate(
            mul(local, imp.number(c"scale", 1.0f64)),
            imp.num(c"rotation"),
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn import_outline(p: *mut Json, o: *mut Json, q: *mut V) -> bool {
    let d: *mut Json = cad_source_data(p, o);
    if d.is_null() {
        return false;
    }
    let size: V = v(
        num(d, c"w".as_ptr().cast_mut()),
        num(d, c"h".as_ptr().cast_mut()),
    );
    (*q.offset(0isize)) = xy(o);
    (*q.offset(1isize)) = imported_point(PlanRef::from_raw(o), v(size.x, 0.0f64));
    (*q.offset(2isize)) = imported_point(PlanRef::from_raw(o), size);
    (*q.offset(3isize)) = imported_point(PlanRef::from_raw(o), v(0.0f64, size.y));
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn imported_bounds(p: *mut Json, o: *mut Json) -> Bounds {
    let mut b: Bounds = Bounds::default();
    let mut q: [V; 4] = [V::default(); 4];
    if import_outline(p, o, &raw mut q as *mut V) {
        {
            let mut i: i32 = 0;
            while i < 4 {
                include(&raw mut b, q[i as usize]);
                i += 1;
            }
        }
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn resize_import(
    o: *mut Json,
    grip: i32,
    start: V,
    dest: V,
    shift: bool,
) -> bool {
    let mut q: [V; 4] = [V::default(); 4];
    if !import_outline(plan(), o, &raw mut q as *mut V) {
        return false;
    }
    if grip == GRIP_ROTATE {
        let center: V = mul(add(q[0], q[2]), 0.5f64);
        let a: V = sub(start, center);
        let b: V = sub(dest, center);
        if length(a) < 1e-08f64 || length(b) < 1e-08f64 {
            return false;
        }
        let initial: f64 = num(o, c"rotation".as_ptr().cast_mut());
        let mut angle: f64 = initial + atan2(cross(a, b), dot(a, b));
        if !shift {
            angle = (floor((angle * 12.0f64) / 3.141592653589793f64 + 0.5f64)
                * 3.141592653589793f64)
                / 12.0f64;
        }
        setxy(o, add(center, rotate(sub(q[0], center), angle - initial)));
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            remainder(angle, 2.0f64 * 3.141592653589793f64),
        );
        return true;
    }
    if grip == GRIP_EDGE {
        let axis: V = sub(q[2], q[0]);
        if dot(axis, axis) < 1e-10f64 {
            return false;
        }
        let ratio: f64 = dot(sub(dest, q[0]), axis) / dot(axis, axis);
        setnum(
            o,
            c"scale".as_ptr().cast_mut(),
            clamp(
                num(o, c"scale".as_ptr().cast_mut()) * ratio,
                0.0001f64,
                100000.0f64,
            ),
        );
        return true;
    }
    return false;
}

unsafe fn upgrade_colors(data: *mut Json) {
    if num(data, c"v".as_ptr().cast_mut()) >= 2.0f64 {
        return;
    }
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let items: *mut Json = get(
                    data,
                    if k != 0 {
                        c"shapes".as_ptr().cast_mut()
                    } else {
                        c"layers".as_ptr().cast_mut()
                    },
                );
                let field: *mut i8 = if k != 0 {
                    c"c".as_ptr().cast_mut()
                } else {
                    c"color".as_ptr().cast_mut()
                };
                {
                    let mut i: i32 = 0;
                    while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if (k == 0 && (*text(o, field)) == 0)
                                || _stricmp(text(o, field), c"#ffffff".as_ptr().cast_mut()) == 0
                            {
                                setstr(o, field, c"#1f1f1f".as_ptr().cast_mut());
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    setnum(data, c"v".as_ptr().cast_mut(), 2.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn normalize_imports(p: *mut Json, loading: bool) {
    let items: *mut Json = get(p, c"cadImports".as_ptr().cast_mut());
    let files: *mut Json = get(p, c"cadData".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if items.is_null() && files.is_null() {
        return;
    }
    let mut base: *mut Json = at(levels, 0);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                base = at(levels, i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    let used: *mut Json = node(OBJECT);
    {
        let mut i: i32 = count(items) - 1;
        'cycle2: while i >= 0 {
            {
                let o: *mut Json = at(items, i);
                let d: *mut Json = cad_source_data(p, o);
                let shapes: *mut Json = get(d, c"shapes".as_ptr().cast_mut());
                let layers: *mut Json = get(d, c"layers".as_ptr().cast_mut());
                let valid_level: bool = (find_id(levels, text(o, c"levelId".as_ptr().cast_mut()))
                    != (null_mut::<c_void>() as *mut Json));
                if d.is_null()
                    || (*d).kind != OBJECT
                    || shapes.is_null()
                    || (*shapes).kind != ARRAY
                    || layers.is_null()
                    || (*layers).kind != ARRAY
                    || (*text(o, c"src".as_ptr().cast_mut())) == 0
                    || (!valid_level && !loading)
                {
                    remove_at(items, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if get(used, text(o, c"src".as_ptr().cast_mut())).is_null() {
                    if loading {
                        upgrade_colors(d);
                    }
                    setbool(used, text(o, c"src".as_ptr().cast_mut()), true);
                }
                if (*id(o)) == 0 {
                    assign_entity_id(o, c"cadImports".as_ptr().cast_mut());
                }
                if !valid_level {
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(base));
                }
                if (*text(o, c"name".as_ptr().cast_mut())) == 0 {
                    setstr(
                        o,
                        c"name".as_ptr().cast_mut(),
                        if (*text(d, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(d, c"name".as_ptr().cast_mut())
                        } else {
                            c"Drawing".as_ptr().cast_mut()
                        },
                    );
                }
                if num(o, c"scale".as_ptr().cast_mut()) <= 0.0f64
                    || num(o, c"scale".as_ptr().cast_mut()) > 100000.0f64
                {
                    setnum(o, c"scale".as_ptr().cast_mut(), 1.0f64);
                }
                let mut keys: [*mut i8; 3] = [
                    c"x".as_ptr().cast_mut(),
                    c"y".as_ptr().cast_mut(),
                    c"rotation".as_ptr().cast_mut(),
                ];
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            let field: *mut Json = get(o, keys[k as usize]);
                            if field.is_null()
                                || (*field).kind != NUMBER
                                || fabs((*field).number) > 10000000000.0f64
                            {
                                setnum(o, keys[k as usize], 0.0f64);
                            }
                        }
                        k += 1;
                    }
                }
                let map: *mut Json = get(o, c"layerMap".as_ptr().cast_mut());
                if !map.is_null() && (*map).kind == OBJECT {
                    {
                        let mut j: i32 = count(map) - 1;
                        while j >= 0 {
                            if (*str(at(map, j))) == 0
                                || (strncmp(str(at(map, j)), c"user:".as_ptr().cast_mut(), 5usize)
                                    == 0
                                    && find_id(
                                        get(p, c"userLayers".as_ptr().cast_mut()),
                                        str(at(map, j)).offset(5isize),
                                    )
                                    .is_null())
                            {
                                remove_at(map, j);
                            }
                            j -= 1;
                        }
                    }
                }
                if !map.is_null() && (count(map) == 0 || (*map).kind != OBJECT) {
                    unset(o, c"layerMap".as_ptr().cast_mut());
                }
            }
            i -= 1;
        }
    }
    if !files.is_null() && (*files).kind == OBJECT {
        {
            let mut j: i32 = count(files) - 1;
            while j >= 0 {
                if get(used, (*at(files, j)).key).is_null() {
                    remove_at(files, j);
                }
                j -= 1;
            }
        }
    }
    if files.is_null() || (*files).kind != OBJECT || count(files) == 0 {
        unset(p, c"cadData".as_ptr().cast_mut());
    }
    if count(items) == 0 {
        unset(p, c"cadImports".as_ptr().cast_mut());
    }
    drop(used);
}

#[no_mangle]
pub unsafe extern "C" fn place_import(
    p: *mut Json,
    data: *mut Json,
    level: *mut i8,
    pos: V,
    mapping: *mut Json,
) -> *mut Json {
    if data.is_null()
        || (*id(data)) == 0
        || find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null()
        || count(get(data, c"shapes".as_ptr().cast_mut())) == 0
        || count(get(data, c"layers".as_ptr().cast_mut())) == 0
        || count(get(p, c"cadImports".as_ptr().cast_mut())) >= 1024
    {
        return null_mut::<Json>();
    }
    let files: *mut Json = ensure(p, c"cadData".as_ptr().cast_mut(), OBJECT);
    if files.is_null() {
        return null_mut::<Json>();
    }
    let old: *mut Json = get(files, id(data));
    if !old.is_null() && old != data {
        let mut compare: Json = *old;
        compare.key = (*data).key;
        if json_stamp(0u64, &raw mut compare) != json_stamp(0u64, data) {
            return null_mut::<Json>();
        }
    }
    if old.is_null() {
        put(files, id(data), copy(data));
    }
    let o: *mut Json = create(p, c"cadImports".as_ptr().cast_mut(), level);
    setstr(o, c"src".as_ptr().cast_mut(), id(data));
    setstr(
        o,
        c"name".as_ptr().cast_mut(),
        if (*text(data, c"name".as_ptr().cast_mut()) as i32) != 0 {
            text(data, c"name".as_ptr().cast_mut())
        } else {
            c"Drawing".as_ptr().cast_mut()
        },
    );
    setxy(o, pos);
    setnum(o, c"rotation".as_ptr().cast_mut(), 0.0f64);
    setnum(o, c"scale".as_ptr().cast_mut(), 1.0f64);
    if count(mapping) != 0 {
        put(o, c"layerMap".as_ptr().cast_mut(), copy(mapping));
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn cad_layer_hidden(o: *mut Json, name: *mut i8) -> bool {
    let hidden: *mut Json = get(o, c"hidden".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            if strcmp(str(at(hidden, i)), name) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn mapped_layer(o: *mut Json, name: *mut i8) -> *mut i8 {
    let mapped: *mut i8 = text(get(o, c"layerMap".as_ptr().cast_mut()), name);
    return if (*mapped as i32) != 0 {
        mapped
    } else {
        c"cad-import".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn import_layers(p: *mut Json) -> *mut Json {
    let items: *mut Json = get(p, c"cadImports".as_ptr().cast_mut());
    let result: *mut Json = node(ARRAY);
    let used: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let map: *mut Json = get(at(items, i), c"layerMap".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(map) {
                        {
                            let key: *mut i8 = str(at(map, j));
                            if strncmp(key, c"cad:".as_ptr().cast_mut(), 4usize) != 0
                                || (*key.offset(4isize)) == 0
                                || (flag(used, key) as i32) != 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            setbool(used, key, true);
                            let r: *mut Json = push(result, node(OBJECT));
                            setstr(r, c"id".as_ptr().cast_mut(), key);
                            setstr(r, c"name".as_ptr().cast_mut(), key.offset(4isize));
                            setstr(
                                r,
                                c"group".as_ptr().cast_mut(),
                                c"Imported CAD".as_ptr().cast_mut(),
                            );
                            if count(result) >= IMPORT_LAYER_LIMIT {
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                if count(result) >= IMPORT_LAYER_LIMIT {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    drop(used);
    return result;
}

unsafe fn numeric(values: *mut Json, i: i32) -> f64 {
    let value: *mut Json = at(values, i);
    return if !value.is_null() && (*value).kind == NUMBER {
        clamp((*value).number, -10000000000.0f64, 10000000000.0f64)
    } else {
        0.0f64
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CadDisplay {
    pub name: *mut i8,
    pub mapped: *mut i8,
    pub dash: *mut i8,
    pub rgb: u32,
    pub weight: f64,
    pub on: bool,
}
#[no_mangle]
pub unsafe extern "C" fn visit_import(
    p: *mut Json,
    imp: *mut Json,
    displayed: bool,
    remaining: *mut i32,
    visit: Option<ImportVisitor>,
    ctx: *mut c_void,
) -> bool {
    let d: *mut Json = cad_source_data(p, imp);
    let layers: *mut Json = get(d, c"layers".as_ptr().cast_mut());
    let shapes: *mut Json = get(d, c"shapes".as_ptr().cast_mut());
    if count(layers) == 0 || count(shapes) == 0 {
        return true;
    }
    let Some(visit) = visit else {
        return true;
    };
    let style: *mut CadDisplay =
        (calloc(count(layers) as usize, size_of::<CadDisplay>()) as *mut CadDisplay);
    if style.is_null() {
        return false;
    }
    let override_: *mut i8 = object_layer(p, imp, c"".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(layers) {
            {
                let l: *mut Json = at(layers, k);
                let name: *mut i8 = text(l, c"name".as_ptr().cast_mut());
                let key: *mut i8 = if (*override_ as i32) != 0 {
                    override_
                } else {
                    mapped_layer(imp, name)
                };
                (*style.offset(k as isize)) = CadDisplay {
                    name: name,
                    mapped: key,
                    dash: text(l, c"dash".as_ptr().cast_mut()),
                    rgb: color(text(l, c"color".as_ptr().cast_mut()), 2039583u32),
                    weight: number(l, c"lw".as_ptr().cast_mut(), -1i32 as f64),
                    on: !displayed
                        || (!cad_layer_hidden(imp, name) && (visible(p, key, false) as i32) != 0),
                };
            }
            k += 1;
        }
    }
    let mut ok: bool = true;
    let rot: f64 = num(imp, c"rotation".as_ptr().cast_mut());
    let scale: f64 = number(imp, c"scale".as_ptr().cast_mut(), 1.0f64);
    let sign: f64 = if (flag(imp, c"mirrorY".as_ptr().cast_mut()) as i32) != 0 {
        (-1.0f64)
    } else {
        1.0f64
    };
    let origin: V = xy(imp);
    let x: V = rotate(v(scale, 0.0f64), rot);
    let y: V = mul(perp(x), sign);
    let mut pts: *mut V = null_mut::<V>();
    let mut cap: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(shapes) {
            {
                let s: *mut Json = at(shapes, i);
                let index: f64 = num(s, c"l".as_ptr().cast_mut());
                if (index < 0.0f64 || index >= (count(layers) as f64) || floor(index) != index) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let l: CadDisplay = *style.offset((index as i32) as isize);
                if !l.on {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !remaining.is_null() && (*remaining) <= 0 {
                    ok = false;
                    break 'cycle2;
                }
                let mut e: ImportElement = ImportElement {
                    source: s,
                    owner: imp,
                    layer: l.name,
                    mapped: l.mapped,
                    dash: if !get(s, c"dash".as_ptr().cast_mut()).is_null() {
                        text(s, c"dash".as_ptr().cast_mut())
                    } else {
                        l.dash
                    },
                    color: color(text(s, c"c".as_ptr().cast_mut()), l.rgb),
                    weight: number(s, c"lw".as_ptr().cast_mut(), l.weight),
                    fill: num(s, c"fill".as_ptr().cast_mut()) == 1.0f64
                        || (flag(s, c"fill".as_ptr().cast_mut()) as i32) != 0,
                    closed: num(s, c"closed".as_ptr().cast_mut()) == 1.0f64
                        || (flag(s, c"closed".as_ptr().cast_mut()) as i32) != 0,
                    ..Default::default()
                };
                if is(s, c"t".as_ptr().cast_mut(), c"pl".as_ptr().cast_mut()) {
                    let a: *mut Json = get(s, c"p".as_ptr().cast_mut());
                    let h: *mut Json = get(s, c"h".as_ptr().cast_mut());
                    e.kind = IMPORT_PATH;
                    e.n = count(a) / 2;
                    if e.n < 2 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if e.n > cap {
                        cap = e.n + 64;
                        pts = (resize(pts as *mut c_void, ((cap as usize) * size_of::<V>()))
                            as *mut V);
                    }
                    {
                        let mut k: i32 = 0;
                        while k < e.n {
                            (*pts.offset(k as isize)) = add(
                                origin,
                                add(mul(x, numeric(a, 2 * k)), mul(y, numeric(a, 2 * k + 1))),
                            );
                            k += 1;
                        }
                    }
                    e.points = pts;
                    e.hatch = !e.fill && count(h) >= 2;
                    if e.hatch {
                        e.angle = rot - (sign * numeric(h, 0) * 3.141592653589793f64) / 180.0f64;
                        e.spacing = fmax(0.01f64, scale * numeric(h, 1));
                    }
                } else {
                    e.anchor = imported_point(PlanRef::from_raw(imp), xy(s));
                    if is(s, c"t".as_ptr().cast_mut(), c"pt".as_ptr().cast_mut()) {
                        e.kind = IMPORT_POINT;
                        e.radius = 1.25f64 * fmin(scale, 1.0f64) + 0.25f64;
                    } else if is(s, c"t".as_ptr().cast_mut(), c"tx".as_ptr().cast_mut()) {
                        e.kind = IMPORT_LABEL;
                        e.angle = rot + sign * num(s, c"r".as_ptr().cast_mut());
                        e.height = num(s, c"h".as_ptr().cast_mut()) * scale;
                    } else if (is(s, c"t".as_ptr().cast_mut(), c"ci".as_ptr().cast_mut()) as i32)
                        != 0
                        || (is(s, c"t".as_ptr().cast_mut(), c"ar".as_ptr().cast_mut()) as i32) != 0
                    {
                        e.radius = num(s, c"r".as_ptr().cast_mut()) * scale;
                        if !(e.radius > 0.0f64 && e.radius < 1000000000000.0f64) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        e.kind = if (is(s, c"t".as_ptr().cast_mut(), c"ci".as_ptr().cast_mut())
                            as i32)
                            != 0
                        {
                            IMPORT_CIRCLE
                        } else {
                            IMPORT_ARC
                        };
                        e.angle = rot + sign * num(s, c"a0".as_ptr().cast_mut());
                        let mut span0: f64 =
                            num(s, c"a1".as_ptr().cast_mut()) - num(s, c"a0".as_ptr().cast_mut());
                        if span0 <= 0.0f64 {
                            span0 = fmod(span0, 2.0f64 * 3.141592653589793f64)
                                + 2.0f64 * 3.141592653589793f64;
                        }
                        e.sweep = sign * fmin(2.0f64 * 3.141592653589793f64, span0);
                    } else {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if (!(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        (e.anchor.x + e.anchor.y + e.angle + e.height + e.sweep) as f64,
                    ) <= 0)
                        || fabs(e.anchor.x) > 100000000000000.0f64
                        || fabs(e.anchor.y) > 100000000000000.0f64)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                }
                if !remaining.is_null() {
                    *remaining -= 1;
                }
                if !visit(ctx, &raw mut e) {
                    ok = false;
                    break 'cycle2;
                }
            }
            i += 1;
        }
    }
    free(pts as *mut c_void);
    free(style as *mut c_void);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ImportLayers {
    pub layout: DialogLayout,
    pub layers: *mut Json,
    pub shapes: *mut Json,
    pub draft: *mut Json,
    pub targets: *mut Json,
    pub mode: i32,
    pub updating: bool,
}
unsafe extern "C" fn order_targets(a: *mut c_void, b: *mut c_void) -> i32 {
    return _stricmp(
        text(*(a as *mut *mut Json), c"name".as_ptr().cast_mut()),
        text(*(b as *mut *mut Json), c"name".as_ptr().cast_mut()),
    );
}

unsafe fn plan_targets() -> *mut Json {
    let items: *mut Json = node(ARRAY);
    let built: *mut Json = get(app.lib.data, c"layers".as_ptr().cast_mut());
    let custom: *mut Json = get(plan(), c"userLayers".as_ptr().cast_mut());
    let extra: *mut Json = import_layers(plan());
    let first: *mut Json = push(items, node(OBJECT));
    setstr(
        first,
        c"name".as_ptr().cast_mut(),
        c"Imported CAD".as_ptr().cast_mut(),
    );
    setstr(
        first,
        c"id".as_ptr().cast_mut(),
        c"cad-import".as_ptr().cast_mut(),
    );
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let a: *mut Json = if k == 0 {
                    built
                } else {
                    (if k == 1 { custom } else { extra })
                };
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            if (is(
                                o,
                                c"id".as_ptr().cast_mut(),
                                c"cad-import".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(
                                    o,
                                    c"id".as_ptr().cast_mut(),
                                    c"walls-ghost".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let r: *mut Json = push(items, node(OBJECT));
                            let mut key: [i8; 512] = [0; 512];
                            snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%s%s".as_ptr().cast_mut(),
                                if k == 1 {
                                    c"user:".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                id(o),
                            );
                            setstr(r, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                            setstr(
                                r,
                                c"name".as_ptr().cast_mut(),
                                text(o, c"name".as_ptr().cast_mut()),
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    drop(extra);
    if count(items) > 2 {
        qsort(
            (*items).child.offset(1isize) as *mut c_void,
            (count(items) as usize) - 1usize,
            size_of::<*mut Json>(),
            order_targets as *mut c_void,
        );
    }
    return items;
}

unsafe fn map_one(o: *mut Json, name: *mut i8, key: *mut i8) {
    let map: *mut Json = get(o, c"layerMap".as_ptr().cast_mut());
    if strcmp(key, c"cad-import".as_ptr().cast_mut()) == 0 {
        unset(map, name);
        if count(map) == 0 {
            unset(o, c"layerMap".as_ptr().cast_mut());
        }
    } else {
        setstr(
            ensure(o, c"layerMap".as_ptr().cast_mut(), OBJECT),
            name,
            key,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn map_cad_layers(o: *mut Json, layers: *mut Json, key: *mut i8) {
    let targets: *mut Json = if !key.is_null() {
        null_mut::<Json>()
    } else {
        plan_targets()
    };
    unset(o, c"layerMap".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            {
                let name: *mut i8 = text(at(layers, i), c"name".as_ptr().cast_mut());
                let mut dest: *mut i8 = key;
                if dest.is_null() {
                    let s: *mut i8 =
                        name.offset(strspn(name, c" \t\r\n".as_ptr().cast_mut()) as isize);
                    let mut n: usize = strlen(s);
                    while n != 0
                        && !strchr(
                            c" \t\r\n".as_ptr().cast_mut(),
                            *s.offset((n - 1usize) as isize) as i32,
                        )
                        .is_null()
                    {
                        n -= 1;
                    }
                    {
                        let mut k: i32 = 0;
                        'cycle3: while k < count(targets) {
                            {
                                let r: *mut Json = at(targets, k);
                                if strlen(text(r, c"name".as_ptr().cast_mut())) == n
                                    && _strnicmp(s, text(r, c"name".as_ptr().cast_mut()), n) == 0
                                {
                                    dest = id(r);
                                    break 'cycle3;
                                }
                            }
                            k += 1;
                        }
                    }
                }
                let mut custom: [i8; 512] = [0; 512];
                if dest.is_null() {
                    format_utf8!(
                        ((&raw mut custom) as *mut i8),
                        size_of::<[i8; 512]>(),
                        c"cad:%.506s".as_ptr().cast_mut(),
                        name
                    );
                    dest = &raw mut custom as *mut i8;
                }
                map_one(o, name, dest);
            }
            i += 1;
        }
    }
    drop(targets);
}

static mut convert_titles: [*mut u16; 3] = [
    wide_ptr!("CAD objects"),
    wide_ptr!("Terrain perimeter"),
    wide_ptr!("Elevation data"),
];
const CONVERT_KEYS: [*mut i8; 3] = [
    c"".as_ptr().cast_mut(),
    c"perimeter".as_ptr().cast_mut(),
    c"elevation".as_ptr().cast_mut(),
];
unsafe fn conversion(opts: *mut Json, name: *mut i8) -> i32 {
    let m: *mut Json = get(opts, c"convert".as_ptr().cast_mut());
    return if (is(m, name, c"perimeter".as_ptr().cast_mut()) as i32) != 0 {
        1
    } else {
        (if (is(m, name, c"elevation".as_ptr().cast_mut()) as i32) != 0 {
            2
        } else {
            0
        })
    };
}

unsafe fn layer_columns(h: *mut c_void, state: *mut ImportLayers) {
    let mut r: tagRECT = tagRECT::default();
    let l: *mut c_void = GetDlgItem(h, 13);
    GetClientRect(l, &raw mut r);
    let width: i32 = fmax(320.0f64, (r.right - 4) as f64) as i32;
    let extra: i32 = if (*state).mode == CAD_MAP_NEW {
        (width / 5)
    } else {
        0
    };
    if (*state).mode != CAD_MAP_WALLS {
        (SendMessageW(
            l,
            (4096 + 30) as u32,
            3u64,
            ((((((((((width - extra) / 3) as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        ) as i32);
    }
    if extra != 0 {
        (SendMessageW(
            l,
            (4096 + 30) as u32,
            4u64,
            ((((((((extra as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        ) as i32);
    }
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        0u64,
        (((((((((width
            - width / 8
            - width / 7
            - extra
            - (if (*state).mode != CAD_MAP_WALLS {
                ((width - extra) / 3)
            } else {
                0
            })) as u64)
            & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        1u64,
        (((((((((width / 8) as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        2u64,
        (((((((((width / 7) as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
}

unsafe fn layer_controls(h: *mut c_void, s: *mut ImportLayers) {
    let l: *mut c_void = GetDlgItem(h, 13);
    let i: i32 = (SendMessageW(
        l,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let mut count0: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < count((*s).layers) {
            if ((SendMessageW(l, (4096 + 44) as u32, k as u64, 61440i64) as u32) >> 12) - 1u32 != 0
            {
                count0 += 1;
            }
            k += 1;
        }
    }
    let mut label: [u16; 96] = [0; 96];
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of %d layers checked"),
        count0,
        count((*s).layers),
    );
    SetDlgItemTextW(h, 22, &raw mut label as *mut u16);
    EnableWindow(GetDlgItem(h, 16), (i >= 0) as i32);
    EnableWindow(GetDlgItem(h, 21), (i >= 0) as i32);
    if (*s).mode != CAD_MAP_PLACED {
        EnableWindow(GetDlgItem(h, 1), (count0 > 0) as i32);
    }
    if i < 0 || (*s).mode == CAD_MAP_WALLS {
        return;
    }
    let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
    let key: *mut i8 = mapped_layer((*s).draft, name);
    let mut n: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle2: while j < count((*s).targets) {
            if is(at((*s).targets, j), c"id".as_ptr().cast_mut(), key) {
                n = j;
                break 'cycle2;
            }
            j += 1;
        }
    }
    ((SendMessageW(GetDlgItem(h, 15), 334u32, n as u64, 0i64) as u32) as i32);
    ((SendMessageW(
        GetDlgItem(h, 20),
        334u32,
        conversion((*s).draft, name) as u64,
        0i64,
    ) as u32) as i32);
}

unsafe fn layer_cells(h: *mut c_void, s: *mut ImportLayers) {
    let l: *mut c_void = GetDlgItem(h, 13);
    (*s).updating = true;
    {
        let mut i: i32 = 0;
        while i < count((*s).layers) {
            {
                let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
                let key: *mut i8 = mapped_layer((*s).draft, name);
                let target: *mut Json = find_id((*s).targets, key);
                let mut value: [u16; 512] = [0; 512];
                wide(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    if !target.is_null() {
                        text(target, c"name".as_ptr().cast_mut())
                    } else {
                        (if strncmp(key, c"cad:".as_ptr().cast_mut(), 4usize) == 0 {
                            key.offset(4isize)
                        } else {
                            key
                        })
                    },
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 3;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(l, (4096 + 116) as u32, i as u64, &raw mut _macro_lvi as i64);
                }
                if (*s).mode == CAD_MAP_NEW {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 4;
                    _macro_lvi.pszText = convert_titles[conversion((*s).draft, name) as usize];
                    SendMessageW(l, (4096 + 116) as u32, i as u64, &raw mut _macro_lvi as i64);
                }
            }
            i += 1;
        }
    }
    (*s).updating = false;
    layer_controls(h, s);
}

unsafe fn fill_layer_list(h: *mut c_void, s: *mut ImportLayers) {
    let list: *mut c_void = GetDlgItem(h, 13);
    (*s).updating = true;
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((32 | 16384) | 65536) | 4) as i64,
    ) as u32);
    let mut titles: [*mut u16; 5] = [
        wide_ptr!("DXF layer"),
        wide_ptr!("Entities"),
        wide_ptr!("Color"),
        wide_ptr!("Plan layer"),
        wide_ptr!("Convert to"),
    ];
    let nc: i32 = if (*s).mode == CAD_MAP_NEW {
        5
    } else {
        (if (*s).mode == CAD_MAP_WALLS { 3 } else { 4 })
    };
    {
        let mut i: i32 = 0;
        while i < nc {
            {
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: ((4 | 2) | 1) as u32,
                    fmt: if i == 1 { 1 } else { 0 },
                    cx: 75,
                    pszText: titles[i as usize],
                    ..Default::default()
                };
                (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
            }
            i += 1;
        }
    }
    if (*s).mode == CAD_MAP_WALLS {
        SetWindowTextW(h, wide_ptr!("CAD to Walls"));
        SetDlgItemTextW(
            h,
            10,
            wide_ptr!("Check the layers that contain wall lines."),
        );
        {
            let mut i: i32 = 14;
            while i <= 18 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
    } else if (*s).mode == CAD_MAP_NEW {
        SetWindowTextW(h, wide_ptr!("Import CAD Layers"));
        SetDlgItemTextW(
            h,
            10,
            wide_ptr!("Check layers to import. Select rows to map or convert them."),
        );
    }
    if (*s).mode != CAD_MAP_NEW {
        {
            let mut i: i32 = 19;
            while i <= 21 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
    }
    let counts: *mut i32 = (calloc(count((*s).layers) as usize, size_of::<i32>()) as *mut i32);
    if counts.is_null() {
        EndDialog(h, 2i64);
        return;
    }
    {
        let mut k: i32 = 0;
        while k < count((*s).shapes) {
            {
                let index: f64 = num(at((*s).shapes, k), c"l".as_ptr().cast_mut());
                if (index >= 0.0f64 && index < (count((*s).layers) as f64)) {
                    *counts.offset((index as i32) as isize) += 1;
                }
            }
            k += 1;
        }
    }
    let mut value: [u16; 512] = [0; 512];
    {
        let mut i: i32 = 0;
        while i < count((*s).layers) {
            {
                let source: *mut Json = at((*s).layers, i);
                let name: *mut i8 = text(source, c"name".as_ptr().cast_mut());
                wide(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    name,
                );
                let mut row: tagLVITEMW = tagLVITEMW {
                    mask: 1u32,
                    iItem: i,
                    pszText: &raw mut value as *mut u16,
                    ..Default::default()
                };
                (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut row as i64) as i32);
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if !cad_layer_hidden((*s).draft, name) {
                        2
                    } else {
                        1
                    }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    if !get(source, c"count".as_ptr().cast_mut()).is_null() {
                        (clamp(
                            num(source, c"count".as_ptr().cast_mut()),
                            0.0f64,
                            10000000.0f64,
                        ) as i32)
                    } else {
                        (*counts.offset(i as isize))
                    },
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                wide(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(source, c"color".as_ptr().cast_mut()),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    free(counts as *mut c_void);
    {
        let mut i: i32 = 0;
        while i < count((*s).targets) {
            {
                wide(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(at((*s).targets, i), c"name".as_ptr().cast_mut()),
                );
                ((SendMessageW(
                    GetDlgItem(h, 15),
                    323u32,
                    0u64,
                    (&raw mut value as *mut u16) as i64,
                ) as u32) as i32);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut u16; 3]>() / size_of::<*mut u16>()) as i32)) {
            ((SendMessageW(
                GetDlgItem(h, 20),
                323u32,
                0u64,
                convert_titles[i as usize] as i64,
            ) as u32) as i32);
            i += 1;
        }
    }
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
    }
    layer_columns(h, s);
    (*s).updating = false;
    if (*s).mode != CAD_MAP_WALLS {
        layer_cells(h, s);
    } else {
        layer_controls(h, s);
    }
}

unsafe extern "C" fn layer_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut ImportLayers = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ImportLayers);
    if msg == 272u32 {
        s = lp as *mut ImportLayers;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static mut anchors: [DialogAnchor; 15] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 11,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 13,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        init_dialog_layout(
            h,
            &raw mut (*s).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 15]>() / size_of::<DialogAnchor>()) as i32),
        );
        fill_layer_list(h, s);
        return 1i64;
    }
    if s.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*s).layout, msg, wp, lp) {
        if msg == 5u32 {
            layer_columns(h, s);
        }
        return 1i64;
    }
    if (*s).updating {
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom == 13u64
            && (*n).code == (-101i32 as u32)
            && ((*(lp as *mut tagNMLISTVIEW)).uChanged & 8u32) != 0
        {
            layer_controls(h, s);
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let list: *mut c_void = GetDlgItem(h, 13);
    if cmd == 1 || cmd == 2 {
        if cmd == 1 {
            if IsWindowEnabled(GetDlgItem(h, 1)) == 0 {
                return 1i64;
            }
            let hidden: *mut Json = node(ARRAY);
            {
                let mut i: i32 = 0;
                while i < count((*s).layers) {
                    if ((SendMessageW(list, (4096 + 44) as u32, i as u64, 61440i64) as u32) >> 12)
                        - 1u32
                        == 0
                    {
                        push(
                            hidden,
                            string_value(text(at((*s).layers, i), c"name".as_ptr().cast_mut())),
                        );
                    }
                    i += 1;
                }
            }
            put((*s).draft, c"hidden".as_ptr().cast_mut(), hidden);
        }
        EndDialog(h, cmd as i64);
    } else if cmd == 11 || cmd == 12 {
        (*s).updating = true;
        {
            let mut i: i32 = 0;
            while i < count((*s).layers) {
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if cmd == 11 { 2 } else { 1 }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                i += 1;
            }
        }
        (*s).updating = false;
        layer_controls(h, s);
    } else if cmd == 16 || cmd == 17 || cmd == 18 || cmd == 21 {
        let plan_index: i32 = (SendMessageW(GetDlgItem(h, 15), 327u32, 0u64, 0i64) as u32) as i32;
        let cv: i32 = (SendMessageW(GetDlgItem(h, 20), 327u32, 0u64, 0i64) as u32) as i32;
        let key: *mut i8 = id(at((*s).targets, plan_index));
        if cmd == 17 || cmd == 18 {
            map_cad_layers(
                (*s).draft,
                (*s).layers,
                if cmd == 17 { key } else { null_mut::<i8>() },
            );
        } else {
            {
                let mut i: i32 = (SendMessageW(
                    list,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
                while i >= 0 {
                    {
                        let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
                        if cmd == 16 && (*key as i32) != 0 {
                            map_one((*s).draft, name, key);
                        }
                        if (cmd == 21
                            && cv >= 0
                            && cv < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32))
                        {
                            if cv != 0 {
                                setstr(
                                    ensure((*s).draft, c"convert".as_ptr().cast_mut(), OBJECT),
                                    name,
                                    CONVERT_KEYS[cv as usize],
                                );
                                {
                                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                                    _macro_lvi.stateMask = 61440u32;
                                    _macro_lvi.state = (((if true { 2 } else { 1 }) << 12) as u32);
                                    SendMessageW(
                                        list,
                                        (4096 + 43) as u32,
                                        i as u64,
                                        &raw mut _macro_lvi as i64,
                                    );
                                }
                            } else {
                                unset(get((*s).draft, c"convert".as_ptr().cast_mut()), name);
                            }
                        }
                    }
                    i = (SendMessageW(
                        list,
                        (4096 + 12) as u32,
                        i as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32);
                }
            }
        }
        layer_cells(h, s);
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn edit_import_layers(
    owner: *mut c_void,
    layers: *mut Json,
    shapes: *mut Json,
    options: *mut Json,
    mode: i32,
) -> bool {
    if count(layers) == 0 {
        return false;
    }
    if count(layers) > IMPORT_LAYER_LIMIT {
        notice(wide_ptr!("This drawing exceeds the 4,096 layer limit."));
        return false;
    }
    let draft: *mut Json = copy(options);
    let mut s: ImportLayers = ImportLayers {
        layers: layers,
        shapes: shapes,
        draft: draft,
        targets: plan_targets(),
        mode: mode,
        ..Default::default()
    };
    let ok: bool = native_dialog(
        app.instance,
        (218u16 as u64) as *mut u16,
        owner,
        layer_dialog,
        &raw mut s as i64,
    ) == 1i64;
    if ok {
        let mut fields: [*mut i8; 3] = [
            c"hidden".as_ptr().cast_mut(),
            c"layerMap".as_ptr().cast_mut(),
            c"convert".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while i
                < (if mode == CAD_MAP_NEW {
                    3
                } else {
                    (if mode == CAD_MAP_PLACED { 2 } else { 1 })
                })
            {
                {
                    let v0: *mut Json = get(draft, fields[i as usize]);
                    if count(v0) != 0 {
                        put(options, fields[i as usize], copy(v0));
                    } else {
                        unset(options, fields[i as usize]);
                    }
                }
                i += 1;
            }
        }
    }
    drop(s.targets);
    drop(draft);
    return ok;
}

unsafe extern "C" fn drawing_options(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let draft: *mut Json = ctx as *mut Json;
    if flag(changes, c"_layers".as_ptr().cast_mut()) {
        let d: *mut Json = cad_source_data(plan(), draft);
        edit_import_layers(
            h,
            get(d, c"layers".as_ptr().cast_mut()),
            get(d, c"shapes".as_ptr().cast_mut()),
            draft,
            CAD_MAP_PLACED,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn import_specification(o: *mut Json) -> bool {
    if o.is_null() || get(o, c"src".as_ptr().cast_mut()).is_null() {
        return false;
    }
    let d: *mut Json = cad_source_data(plan(), o);
    if d.is_null() {
        return false;
    }
    let draft: *mut Json = copy(o);
    let mut details: [i8; 160] = [0; 160];
    let mut w: [i8; 64] = [0; 64];
    let mut h: [i8; 64] = [0; 64];
    let mut size: [i8; 148] = [0; 148];
    let mut source: [i8; 512] = [0; 512];
    plan_length(
        &raw mut w as *mut i8,
        num(d, c"w".as_ptr().cast_mut()) * num(o, c"scale".as_ptr().cast_mut()),
        plan(),
    );
    plan_length(
        &raw mut h as *mut i8,
        num(d, c"h".as_ptr().cast_mut()) * num(o, c"scale".as_ptr().cast_mut()),
        plan(),
    );
    snprintf(
        &raw mut size as *mut i8,
        size_of::<[i8; 148]>(),
        c"%s x %s".as_ptr().cast_mut(),
        &raw mut w as *mut i8,
        &raw mut h as *mut i8,
    );
    format_utf8!(
        ((&raw mut source) as *mut i8),
        size_of::<[i8; 512]>(),
        c"%.465s (%.32s)".as_ptr().cast_mut(),
        text(d, c"name".as_ptr().cast_mut()),
        text(d, c"units".as_ptr().cast_mut())
    );
    snprintf(
        &raw mut details as *mut i8,
        size_of::<[i8; 160]>(),
        c"%.0f entities on %d layers".as_ptr().cast_mut(),
        number(
            d,
            c"count".as_ptr().cast_mut(),
            count(get(d, c"shapes".as_ptr().cast_mut())) as f64,
        ),
        count(get(d, c"layers".as_ptr().cast_mut())),
    );
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"levelId".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"levels".as_ptr().cast_mut()),
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Left"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -100000000.0f64,
            max: 100000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -100000000.0f64,
            max: 100000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -36000i32 as f64,
            max: 36000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"scale".as_ptr().cast_mut(),
            label: wide_ptr!("Scale"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0001f64,
            max: 10000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"mono".as_ptr().cast_mut(),
            label: wide_ptr!("Monochrome"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"_layers".as_ptr().cast_mut(),
            label: wide_ptr!("DXF layers"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Layer Mapping...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"_walls".as_ptr().cast_mut(),
            label: wide_ptr!("Convert to walls after OK"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_source".as_ptr().cast_mut(),
            label: wide_ptr!("Source"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut source as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_size".as_ptr().cast_mut(),
            label: wide_ptr!("Placed size"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut size as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Contents"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut details as *mut i8,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("CAD Drawing"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app.main,
        ..Default::default()
    };
    ui.on_edit = Some(drawing_options);
    ui.context = draft as *mut c_void;
    if inspect_settings(&raw mut ui) {
        let convert: bool = flag(draft, c"_walls".as_ptr().cast_mut());
        unset(draft, c"_walls".as_ptr().cast_mut());
        if (*text(draft, c"name".as_ptr().cast_mut())) == 0 {
            setstr(
                draft,
                c"name".as_ptr().cast_mut(),
                text(o, c"name".as_ptr().cast_mut()),
            );
        }
        let angle: f64 =
            num(draft, c"rotation".as_ptr().cast_mut()) - num(o, c"rotation".as_ptr().cast_mut());
        if fabs(angle) > 1e-10f64 {
            let mut q: [V; 4] = [V::default(); 4];
            if import_outline(plan(), o, &raw mut q as *mut V) {
                let arm: V = mul(sub(q[2], q[0]), 0.5f64);
                setxy(draft, add(xy(draft), sub(arm, rotate(arm, angle))));
            }
        }
        let mut index: i32 = app.level;
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if is(draft, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    index = i;
                }
                i += 1;
            }
        }
        if json_stamp(0u64, draft) != json_stamp(0u64, o) {
            unset(o, c"layerMap".as_ptr().cast_mut());
            unset(o, c"hidden".as_ptr().cast_mut());
            merge_fields(o, draft);
            changed(true);
        }
        if index != app.level {
            change_floor(index);
            select_one(find_id(
                get(plan(), c"cadImports".as_ptr().cast_mut()),
                id(draft),
            ));
            update_ui();
        }
        if (convert as i32) != 0 && !app.sel.is_null() {
            edit_command(CAD_WALLS);
        }
    }
    drop(draft);
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_known_colors() {
        assert_eq!(cad_aci(1), 0xff0000);
        assert_eq!(cad_aci(-5), 0x0000ff);
        assert_eq!(cad_aci(10), 0xff0000);
        assert_eq!(cad_aci(250), 51 * 65793);
        assert_eq!(cad_aci(255), 0xffffff);
        for bad in [0, 7, -7, 256, -256] {
            assert_eq!(cad_aci(bad), 2039583);
        }
    }

    #[test]
    fn nearest_color_round_trips_primaries() {
        assert_eq!(cad_nearest(0xff0000, false), 1);
        assert_eq!(cad_nearest(0x0000ff, false), 5);
        assert_eq!(cad_nearest(0x101010, false), 7);
        assert_eq!(cad_nearest(0xffffff, true), 255);
        assert_eq!(cad_nearest(0xffffff, false), 7);
    }

    #[test]
    fn paper_color_darkens_light_ink() {
        assert_eq!(cad_paper_color(0x123456, true, false), 0x123456);
        assert_eq!(cad_paper_color(0xffffff, false, true), 4013373);
        assert_eq!(cad_paper_color(0xffffff, true, true), 0xffffff);
        assert_eq!(cad_paper_color(0xffffff, false, false), 2500134);
        assert_eq!(cad_paper_color(0x000080, false, false), 0x000080);
        let dark = cad_paper_color(0xffff00, false, false);
        assert!(dark != 0xffff00 && (dark & 0xff) == 0);
    }
}
