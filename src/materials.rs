use crate::*;
use std::cmp::Ordering;
use std::ffi::CStr;
/// Whether `key` names an entry of a `key=Label|key|...` option list.
fn option_listed(options: &[u8], key: &[u8]) -> bool {
    if key.is_empty() {
        return false;
    }
    let mut rest = options;
    while !rest.is_empty() {
        let ends = |tail: &[u8]| matches!(tail.first(), None | Some(b'=' | b'|'));
        if rest.strip_prefix(key).is_some_and(ends) {
            return true;
        }
        match rest.iter().position(|&c| c == b'|') {
            Some(bar) => rest = &rest[bar + 1..],
            None => break,
        }
    }
    false
}

unsafe fn allowed(options: *mut i8, key: *mut i8) -> bool {
    // SAFETY: callers pass terminated text. A field without options is null.
    let options = if options.is_null() {
        &[][..]
    } else {
        CStr::from_ptr(options).to_bytes()
    };
    option_listed(options, CStr::from_ptr(key).to_bytes())
}

unsafe fn read_pair(o: *mut Json, key: *mut i8, fallback: V) -> V {
    let pair: *mut Json = get(o, key);
    if pair.is_null()
        || (*pair).kind != ARRAY
        || count(pair) != 2
        || (*at(pair, 0)).kind != NUMBER
        || (*at(pair, 1)).kind != NUMBER
    {
        return fallback;
    }
    return v((*at(pair, 0)).number, (*at(pair, 1)).number);
}

unsafe fn pair_value(o: *mut Json, key: *mut i8, value: V) {
    let a: *mut Json = put(o, key, node(ARRAY));
    push_number(a, value.x);
    push_number(a, value.y);
}

unsafe fn number_range(o: *mut Json, key: *mut i8, lo: f64, hi: f64, fallback: f64) {
    setnum(o, key, clamp(number(o, key, fallback), lo, hi));
}

unsafe fn clean_pair(m: *mut Json, key: *mut i8, lo: f64, hi: f64) {
    if get(m, key).is_null() {
        return;
    }
    let x: V = read_pair(m, key, v(f32::NAN as f64, f32::NAN as f64));
    if !(fpclassify(2, 1, -1i32, -2i32, 0, (x.x + x.y) as f64) <= 0) {
        unset(m, key);
    } else {
        pair_value(m, key, v(clamp(x.x, lo, hi), clamp(x.y, lo, hi)));
    }
}

unsafe fn sanitize_material(m: *mut Json) {
    if (*text(m, c"name".as_ptr().cast_mut())) == 0
        || (*text(m, c"name".as_ptr().cast_mut()).offset(strspn(
            text(m, c"name".as_ptr().cast_mut()),
            c" \t\n\r".as_ptr().cast_mut(),
        ) as isize))
            == 0
    {
        setstr(
            m,
            c"name".as_ptr().cast_mut(),
            c"Custom Material".as_ptr().cast_mut(),
        );
    }
    if !valid_color(text(m, c"color".as_ptr().cast_mut())) {
        setstr(
            m,
            c"color".as_ptr().cast_mut(),
            c"#c8c4bc".as_ptr().cast_mut(),
        );
    }
    let mut colors: [*mut i8; 3] = [
        c"accent".as_ptr().cast_mut(),
        c"tint".as_ptr().cast_mut(),
        c"emissive".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            if !get(m, colors[i as usize]).is_null() && !valid_color(text(m, colors[i as usize])) {
                setstr(
                    m,
                    colors[i as usize],
                    if i == 1 {
                        c"#ffffff".as_ptr().cast_mut()
                    } else {
                        text(m, c"color".as_ptr().cast_mut())
                    },
                );
            }
            i += 1;
        }
    }
    number_range(m, c"roughness".as_ptr().cast_mut(), 0.0f64, 1.0f64, 0.8f64);
    number_range(m, c"metalness".as_ptr().cast_mut(), 0.0f64, 1.0f64, 0.0f64);
    number_range(m, c"opacity".as_ptr().cast_mut(), 0.02f64, 1.0f64, 1.0f64);
    if !get(m, c"glow".as_ptr().cast_mut()).is_null() {
        number_range(m, c"glow".as_ptr().cast_mut(), 0.0f64, 100.0f64, 0.0f64);
    }
    if !get(m, c"angle".as_ptr().cast_mut()).is_null() {
        number_range(
            m,
            c"angle".as_ptr().cast_mut(),
            -360i32 as f64,
            360.0f64,
            0.0f64,
        );
    }
    if !get(m, c"bump".as_ptr().cast_mut()).is_null() {
        number_range(m, c"bump".as_ptr().cast_mut(), 0.0f64, 10.0f64, 0.0f64);
    }
    if !get(m, c"transmission".as_ptr().cast_mut()).is_null() {
        number_range(
            m,
            c"transmission".as_ptr().cast_mut(),
            0.0f64,
            1.0f64,
            0.0f64,
        );
    }
    if !allowed(c"general=General Material|matte=Matte|plastic=Plastic|polished=Polished|mirror=Mirror|metal=Shiny Metal|translucent=Translucent|transparent=Transparent|water=Water".as_ptr().cast_mut(), text(m, c"materialClass".as_ptr().cast_mut())) {
unset(m, c"materialClass".as_ptr().cast_mut());
}
    clean_pair(m, c"tile".as_ptr().cast_mut(), 0.1f64, 100000.0f64);
    clean_pair(m, c"offset".as_ptr().cast_mut(), -100000.0f64, 100000.0f64);
    let pat: *mut Json = get(m, c"pattern".as_ptr().cast_mut());
    if !allowed(c"none=No pattern|lines=Parallel lines|crosshatch=Crosshatch|grid=Grid|grid-offset=Offset grid|grid-step=Step grid|brick=Brick|tile=Tile|shingles=Shingles|siding=Siding|herringbone=Herringbone|stone=Stone|concrete=Concrete|sand=Sand".as_ptr().cast_mut(), text(pat, c"type".as_ptr().cast_mut())) {
unset(m, c"pattern".as_ptr().cast_mut());
}
else {
number_range(pat, c"width".as_ptr().cast_mut(), 0.05f64, 10000.0f64, 12.0f64);
number_range(pat, c"height".as_ptr().cast_mut(), 0.05f64, 10000.0f64, 12.0f64);
if ! get(pat, c"angle".as_ptr().cast_mut()) .is_null() {
number_range(pat, c"angle".as_ptr().cast_mut(),   -360i32  as f64 , 360.0f64, 0.0f64);
}
if ! get(pat, c"rowOffset".as_ptr().cast_mut()) .is_null() {
number_range(pat, c"rowOffset".as_ptr().cast_mut(), 0.0f64, 1.0f64, 0.5f64);
}
if ! get(pat, c"shading".as_ptr().cast_mut()) .is_null() {
number_range(pat, c"shading".as_ptr().cast_mut(), 0.0f64, 100.0f64, 50.0f64);
}
if ! get(pat, c"lineWeight".as_ptr().cast_mut()) .is_null() {
number_range(pat, c"lineWeight".as_ptr().cast_mut(), 0.25f64, 20.0f64, 1.0f64);
}
if !valid_color(text(pat, c"lineColor".as_ptr().cast_mut())) {
unset(pat, c"lineColor".as_ptr().cast_mut());
}
clean_pair(pat, c"offset".as_ptr().cast_mut(),  -100000.0f64 , 100000.0f64);
}
}

#[no_mangle]
pub unsafe extern "C" fn normalize_materials(p: *mut Json) {
    let list: *mut Json = get(p, c"customMaterials".as_ptr().cast_mut());
    if !list.is_null() && (*list).kind != ARRAY {
        unset(p, c"customMaterials".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let m: *mut Json = at(list, i);
                if (*id(m)) == 0 || find_id(list, id(m)) != m {
                    remove_at(list, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                sanitize_material(m);
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn material_def(lib: Library, p: *mut Json, name: *mut i8) -> *mut Json {
    if name.is_null() || (*name) == 0 {
        return null_mut::<Json>();
    }
    let m: *mut Json = find_id(get(p, c"customMaterials".as_ptr().cast_mut()), name);
    return if !m.is_null() {
        m
    } else {
        get(get(lib.data, c"materials".as_ptr().cast_mut()), name)
    };
}

#[no_mangle]
pub unsafe extern "C" fn catalog_material(p: *mut Json, name: *mut i8) -> *mut Json {
    let def: *mut Json = material_def(scene_library(), p, name);
    return if !def.is_null() {
        def
    } else {
        (if !name.is_null() {
            find_id(
                get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
                name,
            )
        } else {
            null_mut::<Json>()
        })
    };
}

#[no_mangle]
pub extern "C" fn rgb_times(rgb: u32, tint: u32) -> u32 {
    let mut out: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while i < 24 {
            out |= ((((rgb >> i) & 255u32) * ((tint >> i) & 255u32) + 127u32) / 255u32) << i;
            i += 8;
        }
    }
    return out;
}

unsafe fn base_color(m: *mut Json, fallback: u32) -> u32 {
    let rgb: u32 = color(text(m, c"color".as_ptr().cast_mut()), fallback);
    return if (*text(m, c"texture".as_ptr().cast_mut()) as i32) != 0 {
        rgb_times(
            rgb,
            color(text(m, c"tint".as_ptr().cast_mut()), 16777215u32),
        )
    } else {
        rgb
    };
}

#[no_mangle]
pub unsafe extern "C" fn plan_color(
    lib: Library,
    p: *mut Json,
    name: *mut i8,
    fallback: u32,
) -> u32 {
    return base_color(material_def(lib, p, name), fallback);
}

unsafe fn generator(name: *mut i8) -> *mut Json {
    return get(
        get(scene_library().data, c"generators".as_ptr().cast_mut()),
        name,
    );
}

#[no_mangle]
pub unsafe extern "C" fn material_properties(map: *mut MaterialMap, p: *mut Json, def: *mut Json) {
    p;
    let g: *mut Json = generator(text(def, c"texture".as_ptr().cast_mut()));
    (*map) = MaterialMap {
        def: def,
        rough: clamp(
            number(def, c"roughness".as_ptr().cast_mut(), 0.85f64),
            0.0f64,
            1.0f64,
        ),
        metal: clamp(num(def, c"metalness".as_ptr().cast_mut()), 0.0f64, 1.0f64),
        opacity: clamp(
            number(def, c"opacity".as_ptr().cast_mut(), 1.0f64),
            0.02f64,
            1.0f64,
        ),
        transmission: clamp(
            num(def, c"transmission".as_ptr().cast_mut()),
            0.0f64,
            1.0f64,
        ),
        glow: clamp(
            number(
                def,
                c"glow".as_ptr().cast_mut(),
                num(def, c"emissiveIntensity".as_ptr().cast_mut()),
            ),
            0.0f64,
            100.0f64,
        ),
        bump: clamp(num(def, c"bump".as_ptr().cast_mut()), 0.0f64, 10.0f64),
        angle: (clamp(
            num(def, c"angle".as_ptr().cast_mut()),
            -360i32 as f64,
            360.0f64,
        ) * 3.141592653589793f64)
            / 180.0f64,
        color: base_color(def, 13157564u32),
        tint: color(text(def, c"tint".as_ptr().cast_mut()), 16777215u32),
        tile: read_pair(
            def,
            c"tile".as_ptr().cast_mut(),
            read_pair(g, c"tile".as_ptr().cast_mut(), v(48.0f64, 48.0f64)),
        ),
        offset: read_pair(def, c"offset".as_ptr().cast_mut(), v(0.0f64, 0.0f64)),
        ..Default::default()
    };
    (*map).tile.x = clamp((*map).tile.x, 0.1f64, 100000.0f64);
    (*map).tile.y = clamp((*map).tile.y, 0.1f64, 100000.0f64);
    (*map).light = color(text(def, c"emissive".as_ptr().cast_mut()), (*map).color);
    (*map).flame = is(
        def,
        c"texture".as_ptr().cast_mut(),
        c"fx-flame".as_ptr().cast_mut(),
    );
    let kind: *mut i8 = text(def, c"materialClass".as_ptr().cast_mut());
    if (*kind) == 0 || strcmp(kind, c"general".as_ptr().cast_mut()) == 0 {
        return;
    }
    let metal: bool = strcmp(kind, c"metal".as_ptr().cast_mut()) == 0;
    let mirror: bool = strcmp(kind, c"mirror".as_ptr().cast_mut()) == 0;
    let water: bool = strcmp(kind, c"water".as_ptr().cast_mut()) == 0;
    let glass: bool = strcmp(kind, c"transparent".as_ptr().cast_mut()) == 0;
    (*map).metal = (if (metal as i32) != 0 || (mirror as i32) != 0 {
        1
    } else {
        0
    }) as f64;
    if !glass && !water && !(strcmp(kind, c"translucent".as_ptr().cast_mut()) == 0) {
        (*map).opacity = 1.0f64;
    }
    if !glass && !(strcmp(kind, c"translucent".as_ptr().cast_mut()) == 0) {
        (*map).glow = 0.0f64;
    }
    if !glass && !water {
        (*map).transmission = 0.0f64;
    }
    if mirror {
        (*map).rough = 0.02f64;
    } else if strcmp(kind, c"matte".as_ptr().cast_mut()) == 0 {
        (*map).rough = fmax((*map).rough, 0.6f64);
    } else if strcmp(kind, c"polished".as_ptr().cast_mut()) == 0 {
        (*map).rough = 0.12f64;
    } else if (water as i32) != 0 || (glass as i32) != 0 {
        (*map).rough = if (water as i32) != 0 {
            0.06f64
        } else {
            0.04f64
        };
        (*map).opacity = fmin(
            (*map).opacity,
            if (water as i32) != 0 { 0.9f64 } else { 0.95f64 },
        );
        (*map).transmission = clamp(
            number(
                def,
                c"transmission".as_ptr().cast_mut(),
                if (water as i32) != 0 { 0.6f64 } else { 0.9f64 },
            ),
            0.0f64,
            1.0f64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn free_material_map(map: *mut MaterialMap) {
    free((*map).pixels as *mut c_void);
    free((*map).relief as *mut c_void);
    (*map) = MaterialMap::default();
}

#[no_mangle]
pub unsafe extern "C" fn free_material_book(book: *mut MaterialBook) {
    {
        let mut i: i32 = 0;
        while i < (*book).n {
            free_material_map((*book).maps.offset(i as isize));
            i += 1;
        }
    }
    free((*book).maps as *mut c_void);
    free((*book).refs as *mut c_void);
    (*book) = MaterialBook::default();
}

/// The map already prepared for a finish. A lamp shade also has to glow as
/// brightly, since each fixture may be dimmed separately.
fn prepared_map(maps: &[MaterialMap], def: *mut Json, glow: Option<f64>) -> Option<usize> {
    maps.iter()
        .position(|map| map.def == def && glow.map_or(true, |glow| (map.glow - glow).abs() < 1e-06))
}

unsafe fn map_index(
    book: *mut MaterialBook,
    p: *mut Json,
    def: *mut Json,
    owner: *mut Json,
) -> i32 {
    if def.is_null() {
        return -1i32;
    }
    let shade: bool = is(
        def,
        c"id".as_ptr().cast_mut(),
        c"furn-lampshade".as_ptr().cast_mut(),
    );
    let mut glow: f64 = 0.0f64;
    let mut brightness: f64 = 1.0f64;
    if (shade as i32) != 0
        && (interior_lights(p, scene_view()) as i32) != 0
        && (light_state(p, owner, &raw mut brightness) as i32) != 0
    {
        glow = 0.9f64 * brightness;
    }
    // SAFETY: the book owns `n` prepared maps.
    let maps: &[MaterialMap] = match usize::try_from((*book).n) {
        Ok(n) if n != 0 => std::slice::from_raw_parts((*book).maps, n),
        _ => &[],
    };
    if let Some(i) = prepared_map(maps, def, shade.then_some(glow)) {
        return i as i32;
    }
    if (*book).n >= 2048 {
        (*book).limited = true;
        return -1i32;
    }
    if (*book).n == (*book).cap {
        (*book).cap = if (*book).cap != 0 {
            (2 * (*book).cap)
        } else {
            32
        };
        (*book).maps = (resize(
            (*book).maps as *mut c_void,
            (((*book).cap as usize) * size_of::<MaterialMap>()),
        ) as *mut MaterialMap);
    }
    material_properties((*book).maps.offset((*book).n as isize), p, def);
    if shade {
        (*(*book).maps.offset((*book).n as isize)).glow = glow;
    }
    return {
        let old = (*book).n;
        (*book).n += 1;
        old
    };
}

fn adjacent(e: Stretch, left: bool) -> i32 {
    return if (left as i32) != 0 { e.left } else { e.right };
}

/// The room boundary stretches of a floor. A missing floor has none.
///
/// # Safety
/// `faces` must be null or live, with `edges` initialized stretches which
/// stay unchanged during the borrow.
unsafe fn wall_edges<'a>(faces: *mut Faces) -> &'a [Stretch] {
    if faces.is_null() || (*faces).edge.is_null() {
        return &[];
    }
    match usize::try_from((*faces).edges) {
        Ok(n) => std::slice::from_raw_parts((*faces).edge, n),
        Err(_) => &[],
    }
}

/// The room beside the stretch of `wall` nearest to `position`, or -1.
/// The first of equally near stretches wins.
fn nearest_room(edges: &[Stretch], wall: *mut Json, left: bool, position: V) -> i32 {
    let mut d: f64 = f64::INFINITY;
    let mut room: i32 = -1;
    for e in edges.iter().filter(|e| e.wall == wall) {
        let t: f64 = dist(closest(position, e.a, e.b), position);
        if t < d {
            d = t;
            room = adjacent(*e, left);
        }
    }
    room
}

/// Whether one side of a wall faces more than one room.
fn several_rooms(edges: &[Stretch], wall: *mut Json, left: bool) -> bool {
    let mut rooms = edges
        .iter()
        .filter(|e| e.wall == wall)
        .map(|e| adjacent(*e, left));
    match rooms.next() {
        Some(first) => rooms.any(|room| room != first),
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn side_room(
    faces: *mut Faces,
    wall: *mut Json,
    left: bool,
    position: V,
) -> i32 {
    nearest_room(wall_edges(faces), wall, left, position)
}

#[no_mangle]
pub unsafe extern "C" fn shared_side(faces: *mut Faces, wall: *mut Json, left: bool) -> bool {
    several_rooms(wall_edges(faces), wall, left)
}

#[no_mangle]
pub unsafe extern "C" fn face_slot(
    faces: *mut Faces,
    wall: *mut Json,
    left: bool,
    room: i32,
    slot: *mut i8,
) -> bool {
    let side: *mut i8 = if (left as i32) != 0 {
        c"left".as_ptr().cast_mut()
    } else {
        c"right".as_ptr().cast_mut()
    };
    strcpy(slot, side);
    if !shared_side(faces, wall, left) {
        return true;
    }
    let name: *mut i8 = (if room >= 0 && room < (*faces).n {
        id((*(*faces).room.offset(room as isize)).tag)
    } else {
        c"outside".as_ptr().cast_mut()
    });
    if (*name) == 0 || strlen(name) > 118usize {
        return false;
    }
    snprintf(slot, 128usize, c"%s@%s".as_ptr().cast_mut(), side, name);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn exterior_finish(lib: Library, p: *mut Json, faces: *mut Faces) -> *mut i8 {
    {
        let mut i: i32 = 0;
        'cycle1: while !faces.is_null() && i < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(i as isize);
                if (((e.left < 0) as i32) == ((e.right < 0) as i32) || dist(e.a, e.b) < 1.0f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut slot: [i8; 128] = [0; 128];
                face_slot(faces, e.wall, e.left < 0, -1i32, &raw mut slot as *mut i8);
                let mut name: *mut i8 = surface_override(p, e.wall, &raw mut slot as *mut i8);
                if (*name) == 0 {
                    name = surface_default(lib, p, e.wall, &raw mut slot as *mut i8);
                }
                if (*name) != 0 {
                    return name;
                }
            }
            i += 1;
        }
    }
    return c"paint-white".as_ptr().cast_mut();
}

#[no_mangle]
pub unsafe extern "C" fn surface_default(
    lib: Library,
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
) -> *mut i8 {
    if !o.is_null() && o == get(p, c"foundation".as_ptr().cast_mut()) {
        return if strcmp(slot, c"beam".as_ptr().cast_mut()) == 0
            || strcmp(slot, c"post".as_ptr().cast_mut()) == 0
        {
            c"wood-oak".as_ptr().cast_mut()
        } else {
            c"concrete".as_ptr().cast_mut()
        };
    }
    if strcmp(slot, c"face".as_ptr().cast_mut()) == 0
        && !get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(o, c"s0".as_ptr().cast_mut()).is_null()
    {
        return c"stone-ledgestone".as_ptr().cast_mut();
    }
    if strcmp(slot, c"floor".as_ptr().cast_mut()) == 0 {
        if is_platform(p, o) {
            return if strcmp(room_function(lib, p, o), c"deck".as_ptr().cast_mut()) == 0 {
                c"decking-cedar".as_ptr().cast_mut()
            } else {
                c"concrete-broom".as_ptr().cast_mut()
            };
        }
        return if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"garage".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"concrete".as_ptr().cast_mut()
        } else {
            c"floor-oak".as_ptr().cast_mut()
        };
    }
    if strcmp(slot, c"ceiling".as_ptr().cast_mut()) == 0 {
        return c"paint-ceiling".as_ptr().cast_mut();
    }
    if o.is_null() {
        return c"".as_ptr().cast_mut();
    }
    if (strcmp(slot, c"pipe".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"duct".as_ptr().cast_mut()) == 0)
        && !run_info(o).is_null()
    {
        let m: *mut Json = run_material(o);
        let key: *mut i8 = text(
            get(m, c"matByKind".as_ptr().cast_mut()),
            text(o, c"kind".as_ptr().cast_mut()),
        );
        return if (*key as i32) != 0 {
            key
        } else {
            text(m, c"mat".as_ptr().cast_mut())
        };
    }
    if strncmp(slot, c"molding".as_ptr().cast_mut(), 7usize) == 0 {
        let mut m: *mut i8 = text(o, c"material".as_ptr().cast_mut());
        if (*m) == 0 {
            m = text(
                get(settings(p), c"moldings".as_ptr().cast_mut()),
                c"material".as_ptr().cast_mut(),
            );
        }
        return if (*m as i32) != 0 {
            m
        } else {
            c"trim-white".as_ptr().cast_mut()
        };
    }
    if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && ((is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"window".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"opening".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        let base: *mut i8 = opening_material(lib, p, o, slot);
        if (*base) != 0 {
            return base;
        }
    }
    if !cabinet_type(o).is_null() {
        return cabinet_material(p, o, slot);
    }
    if strcmp(slot, c"countertop".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"backsplash".as_ptr().cast_mut()) == 0
    {
        return if (*text(o, c"material".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"material".as_ptr().cast_mut())
        } else {
            cabinet_material(p, o, slot)
        };
    }
    if strcmp(slot, c"cap".as_ptr().cast_mut()) == 0
        && !get(o, c"pony".as_ptr().cast_mut()).is_null()
    {
        let type_: *mut Json = find_id(
            get(p, c"wallTypes".as_ptr().cast_mut()),
            text(
                get(o, c"pony".as_ptr().cast_mut()),
                c"lowerTypeId".as_ptr().cast_mut(),
            ),
        );
        let face: *mut i8 = text(
            at(get(type_, c"layers".as_ptr().cast_mut()), 0),
            c"material".as_ptr().cast_mut(),
        );
        return if strncmp(face, c"stone".as_ptr().cast_mut(), 5usize) == 0
            || strcmp(face, c"flagstone".as_ptr().cast_mut()) == 0
            || strncmp(face, c"brick".as_ptr().cast_mut(), 5usize) == 0
            || strncmp(face, c"block".as_ptr().cast_mut(), 5usize) == 0
            || strncmp(face, c"concrete".as_ptr().cast_mut(), 8usize) == 0
        {
            c"concrete".as_ptr().cast_mut()
        } else {
            c"trim-white".as_ptr().cast_mut()
        };
    }
    if !get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
        let base: *mut i8 = text(get(definition(lib, o), c"slots".as_ptr().cast_mut()), slot);
        if (*base) != 0 {
            return base;
        }
    }
    if strncmp(slot, c"left".as_ptr().cast_mut(), 4usize) == 0
        || strncmp(slot, c"right".as_ptr().cast_mut(), 5usize) == 0
        || strncmp(slot, c"lower-".as_ptr().cast_mut(), 6usize) == 0
    {
        let pony: bool = strncmp(slot, c"lower-".as_ptr().cast_mut(), 6usize) == 0;
        let left: bool = (*(if (pony as i32) != 0 {
            slot.offset(6isize)
        } else {
            slot
        })
        .offset(0isize) as i32)
            == 108;
        let type_: *mut i8 = if (pony as i32) != 0 {
            text(
                get(o, c"pony".as_ptr().cast_mut()),
                c"lowerTypeId".as_ptr().cast_mut(),
            )
        } else {
            text(o, c"typeId".as_ptr().cast_mut())
        };
        let layers: *mut Json = get(
            find_id(get(p, c"wallTypes".as_ptr().cast_mut()), type_),
            c"layers".as_ptr().cast_mut(),
        );
        let layer: *mut Json = at(
            layers,
            if (left as i32) != (flag(o, c"reverseLayers".as_ptr().cast_mut()) as i32) {
                0
            } else {
                (count(layers) - 1)
            },
        );
        if (*text(layer, c"material".as_ptr().cast_mut())) != 0 {
            return if (is(
                layer,
                c"material".as_ptr().cast_mut(),
                c"drywall".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"paint-white".as_ptr().cast_mut()
            } else {
                text(layer, c"material".as_ptr().cast_mut())
            };
        }
        if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"slab-footing".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return c"concrete".as_ptr().cast_mut();
        }
        return if (is(
            o,
            c"typeId".as_ptr().cast_mut(),
            c"glass-wall".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"glass-clear".as_ptr().cast_mut()
        } else {
            c"paint-white".as_ptr().cast_mut()
        };
    }
    if strcmp(slot, c"railing".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"balusters".as_ptr().cast_mut()) == 0
    {
        let style: *mut i8 = if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            text(
                get(o, c"deckRail".as_ptr().cast_mut()),
                c"style".as_ptr().cast_mut(),
            )
        } else {
            text(o, c"railingStyle".as_ptr().cast_mut())
        };
        return if strcmp(slot, c"balusters".as_ptr().cast_mut()) == 0
            && strcmp(style, c"metal".as_ptr().cast_mut()) == 0
        {
            c"metal-black".as_ptr().cast_mut()
        } else {
            deck_rail_material(o, style)
        };
    }
    if strcmp(slot, c"rail".as_ptr().cast_mut()) == 0 {
        return c"wood-oak".as_ptr().cast_mut();
    }
    if strcmp(slot, c"stringer".as_ptr().cast_mut()) == 0
        && (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        return c"concrete".as_ptr().cast_mut();
    }
    if strcmp(slot, c"tread".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"treads".as_ptr().cast_mut()) == 0
    {
        return if (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0 {
            c"concrete".as_ptr().cast_mut()
        } else {
            c"wood-oak".as_ptr().cast_mut()
        };
    }
    if strcmp(slot, c"panel".as_ptr().cast_mut()) == 0 {
        return if (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"glass".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"glass-clear".as_ptr().cast_mut()
        } else {
            c"paint-white".as_ptr().cast_mut()
        };
    }
    if strcmp(slot, c"runner".as_ptr().cast_mut()) == 0 {
        return c"carpet-gray".as_ptr().cast_mut();
    }
    if strcmp(slot, c"baluster".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"newel".as_ptr().cast_mut()) == 0
    {
        if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) {
            return c"metal-black".as_ptr().cast_mut();
        }
        if strcmp(slot, c"baluster".as_ptr().cast_mut()) == 0
            && (is(
                o,
                c"railStyle".as_ptr().cast_mut(),
                c"cable".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            return c"metal-stainless".as_ptr().cast_mut();
        }
        if (*text(o, c"railingMaterial".as_ptr().cast_mut())) != 0 {
            return text(o, c"railingMaterial".as_ptr().cast_mut());
        }
        return c"trim-white".as_ptr().cast_mut();
    }
    if strcmp(slot, c"framing".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"sill".as_ptr().cast_mut()) == 0
    {
        return c"lumber-spf".as_ptr().cast_mut();
    }
    if strcmp(slot, c"leaf".as_ptr().cast_mut()) == 0 {
        return c"door-white".as_ptr().cast_mut();
    }
    if strcmp(slot, c"hardware".as_ptr().cast_mut()) == 0 {
        return c"metal-brushed".as_ptr().cast_mut();
    }
    if !get(o, c"planeId".as_ptr().cast_mut()).is_null()
        && !get(o, c"center".as_ptr().cast_mut()).is_null()
    {
        if strcmp(slot, c"frame".as_ptr().cast_mut()) == 0 {
            return c"window-frame-bronze".as_ptr().cast_mut();
        }
        if strcmp(slot, c"glass".as_ptr().cast_mut()) == 0 {
            return c"glass-tinted".as_ptr().cast_mut();
        }
    }
    if strcmp(slot, c"glass".as_ptr().cast_mut()) == 0 {
        return c"glass-clear".as_ptr().cast_mut();
    }
    if strcmp(slot, c"frame".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"casing".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"trim".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"riser".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"risers".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"stringer".as_ptr().cast_mut()) == 0
    {
        return c"trim-white".as_ptr().cast_mut();
    }
    if strcmp(slot, c"walls".as_ptr().cast_mut()) == 0 {
        return c"paint-white".as_ptr().cast_mut();
    }
    if strcmp(slot, c"soffit".as_ptr().cast_mut()) == 0 {
        return text(settings(p), c"roofSoffitMaterial".as_ptr().cast_mut());
    }
    if strcmp(slot, c"gutter".as_ptr().cast_mut()) == 0 {
        return text(settings(p), c"roofGutterMaterial".as_ptr().cast_mut());
    }
    if strcmp(slot, c"fascia".as_ptr().cast_mut()) == 0 {
        return text(settings(p), c"roofFasciaMaterial".as_ptr().cast_mut());
    }
    if strcmp(slot, c"shaft".as_ptr().cast_mut()) == 0 {
        return text(settings(p), c"roofCeilingMaterial".as_ptr().cast_mut());
    }
    if strcmp(slot, c"surface".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"decking".as_ptr().cast_mut()) == 0
        || strcmp(slot, c"body".as_ptr().cast_mut()) == 0
    {
        if (*text(o, c"material".as_ptr().cast_mut())) != 0 {
            return text(o, c"material".as_ptr().cast_mut());
        }
        if strcmp(slot, c"decking".as_ptr().cast_mut()) == 0
            || ((is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut()) as i32) != 0
                && !get(o, c"pts".as_ptr().cast_mut()).is_null())
        {
            return deck_base_material(o);
        }
        if get(o, c"outline".as_ptr().cast_mut()).is_null()
            && (!get(o, c"thickness".as_ptr().cast_mut()).is_null()
                || !get(o, c"top".as_ptr().cast_mut()).is_null())
        {
            return c"concrete".as_ptr().cast_mut();
        }
    }
    return if !get(get(lib.data, c"materials".as_ptr().cast_mut()), slot).is_null() {
        slot
    } else {
        c"".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn assign_surface(
    p: *mut Json,
    owner: *mut Json,
    slot: *mut i8,
    name: *mut i8,
) -> bool {
    let mut key: [i8; 768] = [0; 768];
    if (*id(owner)) == 0 || slot.is_null() || (*slot) == 0 {
        return false;
    }
    let n: i32 = snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(owner),
        slot,
    );
    if (n <= 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
        return false;
    }
    if !name.is_null() && (*name as i32) != 0 {
        let mats: *mut Json = ensure(p, c"materials".as_ptr().cast_mut(), OBJECT);
        if mats.is_null() {
            return false;
        }
        setstr(mats, &raw mut key as *mut i8, name);
    } else {
        unset(
            get(p, c"materials".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn surface_override(
    p: *mut Json,
    owner: *mut Json,
    slot: *mut i8,
) -> *mut i8 {
    if owner.is_null() && strcmp(slot, c"ground".as_ptr().cast_mut()) == 0 {
        return text(
            get(p, c"materials".as_ptr().cast_mut()),
            c"ground".as_ptr().cast_mut(),
        );
    }
    if (*id(owner)) == 0 {
        return c"".as_ptr().cast_mut();
    }
    let mut key: [i8; 768] = [0; 768];
    let n: i32 = snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(owner),
        slot,
    );
    if (n < 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
        return c"".as_ptr().cast_mut();
    }
    let mut name: *mut i8 = text(
        get(p, c"materials".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    if (*name) == 0
        && owner == get(p, c"terrain".as_ptr().cast_mut())
        && strcmp(slot, c"surface".as_ptr().cast_mut()) == 0
    {
        name = text(
            get(p, c"materials".as_ptr().cast_mut()),
            c"terrain:terrain".as_ptr().cast_mut(),
        );
    }
    if (*name) == 0 && strcmp(slot, c"duct".as_ptr().cast_mut()) == 0 && !run_info(owner).is_null()
    {
        return surface_override(p, owner, c"pipe".as_ptr().cast_mut());
    }
    let at0: *mut i8 = strchr(slot, 64);
    if (*name) == 0 && !at0.is_null() {
        key[((n as usize) - strlen(at0)) as usize] = 0 as i8;
        name = text(
            get(p, c"materials".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        );
    }
    return name;
}

#[no_mangle]
pub unsafe extern "C" fn surface_finish(
    s: *mut Scene,
    mut o: *mut Json,
    slot: *mut i8,
    base: *mut i8,
    mut fallback: u32,
) -> u32 {
    if !(*s).proxy.is_null() {
        o = (*s).proxy;
    }
    let mut name: *mut i8 = surface_override((*s).plan, o, slot);
    if (*name) == 0 && !base.is_null() && (*base as i32) != 0 {
        name = base;
    }
    if (!(*s).book.is_null()
        && (fallback & 1073741824u32) != 0
        && ((fallback & 16777215u32) as i32) < (*(*s).book).count)
    {
        let ref_: *mut FinishRef = (*(*s).book)
            .refs
            .offset(((fallback & 16777215u32) as i32) as isize);
        if (*name) == 0 && (*ref_).map >= 0 {
            name = id((*(*(*s).book).maps.offset((*ref_).map as isize)).def);
        }
        fallback = (*ref_).rgb;
    }
    if (*name) == 0 {
        name = surface_default((*s).lib, (*s).plan, o, slot);
    }
    let def: *mut Json = material_def((*s).lib, (*s).plan, name);
    let rgb: u32 = base_color(def, fallback);
    let book: *mut MaterialBook = (*s).book;
    if book.is_null()
        || ((*id(o)) == 0 && (*s).room < 0 && !(strcmp(slot, c"ground".as_ptr().cast_mut()) == 0))
    {
        return rgb;
    }
    if (*book).count >= 65536 {
        (*book).limited = true;
        return rgb;
    }
    let index: i32 = map_index(book, (*s).plan, def, o);
    {
        let mut i: i32 = (*book).count - 1;
        while i >= 0 && i >= (*book).count - 24 {
            {
                let r: *mut FinishRef = (*book).refs.offset(i as isize);
                if (*r).owner == o
                    && (*r).room == (*s).room
                    && (*r).level == (*s).level
                    && (*r).map == index
                    && (*r).rgb == rgb
                    && (*r).molding == (*s).molding
                    && strcmp(&raw mut (*r).slot as *mut i8, slot) == 0
                {
                    return 1073741824u32 | (i as u32);
                }
            }
            i -= 1;
        }
    }
    if (*book).capacity == (*book).count {
        (*book).capacity = if (*book).capacity != 0 {
            ((*book).capacity * 2)
        } else {
            128
        };
        (*book).refs = (resize(
            (*book).refs as *mut c_void,
            (((*book).capacity as usize) * size_of::<FinishRef>()),
        ) as *mut FinishRef);
    }
    let ref_: *mut FinishRef = (*book).refs.offset((*book).count as isize);
    (*ref_) = FinishRef {
        owner: o,
        level: (*s).level,
        map: index,
        room: (*s).room,
        rgb: rgb,
        molding: (*s).molding,
        ..Default::default()
    };
    snprintf(
        &raw mut (*ref_).slot as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        slot,
    );
    return 1073741824u32
        | ({
            let old = (*book).count;
            (*book).count += 1;
            old
        } as u32);
}

unsafe fn fresh_id(m: *mut Json, prefix: *mut i8) {
    let temp: *mut Json = node(OBJECT);
    let t: *mut Json = create(temp, c"materials".as_ptr().cast_mut(), null_mut::<i8>());
    let mut key: [i8; 128] = [0; 128];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s:%s".as_ptr().cast_mut(),
        prefix,
        id(t),
    );
    setstr(m, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
    drop(temp);
}

#[no_mangle]
pub unsafe extern "C" fn material_draft(source: *mut Json, keep_id: bool) -> *mut Json {
    let m: *mut Json = if !source.is_null() {
        copy(source)
    } else {
        node(OBJECT)
    };
    if source.is_null() {
        setstr(
            m,
            c"name".as_ptr().cast_mut(),
            c"Custom Material".as_ptr().cast_mut(),
        );
        setstr(
            m,
            c"color".as_ptr().cast_mut(),
            c"#c8c4bc".as_ptr().cast_mut(),
        );
    } else {
        let g: *mut Json = generator(text(source, c"texture".as_ptr().cast_mut()));
        let params: *mut Json = get(source, c"textureParams".as_ptr().cast_mut());
        let accent: *mut i8 = text(g, c"accent".as_ptr().cast_mut());
        let main_color: *mut i8 = text(params, text(g, c"primary".as_ptr().cast_mut()));
        if source
            == get(
                get(scene_library().data, c"materials".as_ptr().cast_mut()),
                id(source),
            )
            && (valid_color(main_color) as i32) != 0
        {
            setstr(m, c"color".as_ptr().cast_mut(), main_color);
        }
        if get(m, c"accent".as_ptr().cast_mut()).is_null()
            && (*accent as i32) != 0
            && (valid_color(text(params, accent)) as i32) != 0
        {
            setstr(m, c"accent".as_ptr().cast_mut(), text(params, accent));
        }
        if get(m, c"glow".as_ptr().cast_mut()).is_null()
            && !get(m, c"emissiveIntensity".as_ptr().cast_mut()).is_null()
        {
            setnum(
                m,
                c"glow".as_ptr().cast_mut(),
                num(m, c"emissiveIntensity".as_ptr().cast_mut()),
            );
        }
        if !keep_id {
            let mut name: [i8; 4096] = [0; 4096];
            let mut base: [u16; 1024] = [0; 1024];
            wide_label(
                &raw mut base as *mut u16,
                (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) - 7),
                text(m, c"name".as_ptr().cast_mut()),
            );
            wcscat(&raw mut base as *mut u16, wide_ptr!(" (copy)"));
            if (WideCharToMultiByte(
                65001u32,
                0u32,
                &raw mut base as *mut u16,
                -1i32,
                &raw mut name as *mut i8,
                (size_of::<[i8; 4096]>() as i32),
                null_mut::<i8>(),
                null_mut::<i32>(),
            ) != 0)
            {
                setstr(m, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
            }
            unset(m, c"category".as_ptr().cast_mut());
            setstr(m, c"basedOn".as_ptr().cast_mut(), id(source));
        }
    }
    if !keep_id || (*id(m)) == 0 {
        fresh_id(m, c"custom".as_ptr().cast_mut());
    }
    sanitize_material(m);
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn save_material(p: *mut Json, draft: *mut Json) -> *mut Json {
    if draft.is_null() || (*id(draft)) == 0 {
        return null_mut::<Json>();
    }
    let list: *mut Json = ensure(p, c"customMaterials".as_ptr().cast_mut(), ARRAY);
    if list.is_null() {
        return null_mut::<Json>();
    }
    let m: *mut Json = copy(draft);
    sanitize_material(m);
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if is(at(list, i), c"id".as_ptr().cast_mut(), id(m)) {
                drop(at(list, i));
                (*(*list).child.offset(i as isize)) = m;
                return m;
            }
            i += 1;
        }
    }
    if count(list) >= 2048 {
        drop(m);
        return null_mut::<Json>();
    }
    return push(list, m);
}

#[no_mangle]
pub unsafe extern "C" fn blend_material(
    p: *mut Json,
    mut base: *mut Json,
    paint: *mut Json,
) -> *mut Json {
    if base.is_null()
        || (*text(base, c"texture".as_ptr().cast_mut())) == 0
        || paint.is_null()
        || (*text(paint, c"texture".as_ptr().cast_mut()) as i32) != 0
    {
        return null_mut::<Json>();
    }
    let mark: *mut i8 = c"--PAINTED: ".as_ptr().cast_mut();
    if !strstr(text(base, c"name".as_ptr().cast_mut()), mark).is_null() {
        let original: *mut Json = catalog_material(p, text(base, c"basedOn".as_ptr().cast_mut()));
        if !original.is_null() {
            base = original;
        }
    }
    let mut name: [i8; 540] = [0; 540];
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 540]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(base, c"name".as_ptr().cast_mut()),
        mark,
        text(paint, c"name".as_ptr().cast_mut()),
    );
    let list: *mut Json = get(p, c"customMaterials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let m: *mut Json = at(list, i);
                if (is(m, c"basedOn".as_ptr().cast_mut(), id(base)) as i32) != 0
                    && (is(m, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8) as i32) != 0
                    && _stricmp(
                        text(m, c"tint".as_ptr().cast_mut()),
                        text(paint, c"color".as_ptr().cast_mut()),
                    ) == 0
                {
                    return m;
                }
            }
            i += 1;
        }
    }
    let m: *mut Json = material_draft(base, false);
    setstr(m, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    setstr(
        m,
        c"category".as_ptr().cast_mut(),
        c"Blended".as_ptr().cast_mut(),
    );
    setstr(
        m,
        c"tint".as_ptr().cast_mut(),
        text(paint, c"color".as_ptr().cast_mut()),
    );
    let result: *mut Json = save_material(p, m);
    drop(m);
    return result;
}

/// The stored size of every embedded image, which the plan limits to 16 MiB.
fn texture_bytes(p: PlanRef<'_>) -> usize {
    p.field(c"textures")
        .children()
        .map(|image| image.text(c"dataUrl").to_bytes().len())
        .sum()
}

unsafe fn copy_texture(p: *mut Json, picture: *mut Json) -> bool {
    if picture.is_null() || (*id(picture)) == 0 {
        return false;
    }
    let items: *mut Json = ensure(p, c"textures".as_ptr().cast_mut(), ARRAY);
    let present: *mut Json = find_id(items, id(picture));
    if !present.is_null() {
        return is(
            present,
            c"dataUrl".as_ptr().cast_mut(),
            text(picture, c"dataUrl".as_ptr().cast_mut()),
        );
    }
    if items.is_null()
        || count(items) >= 256
        || texture_bytes(PlanRef::from_raw(p))
            + strlen(text(picture, c"dataUrl".as_ptr().cast_mut()))
            > (((16u32 * 1024u32 * 1024u32) as u64) as usize)
    {
        return false;
    }
    let image0: *mut Json = copy(picture);
    free((*image0).key as *mut c_void);
    (*image0).key = null_mut::<i8>();
    push(items, image0);
    return true;
}

// Each finish has its own repeat dimensions. Identical image bytes need
// only one texture entry, even when imported or filed under a second name.

unsafe fn reuse_texture(data: *mut Json, material: *mut Json, photo: *mut Json) -> *mut Json {
    let url: *mut i8 = text(photo, c"dataUrl".as_ptr().cast_mut());
    if (*url) == 0 {
        return photo;
    }
    let images: *mut Json = get(data, c"textures".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(images) {
            {
                let old: *mut Json = at(images, i);
                if old == photo {
                    return old;
                }
                if (*id(old)) == 0
                    || strlen(id(old)) > 240usize
                    || !is(old, c"dataUrl".as_ptr().cast_mut(), url)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut key: [i8; 256] = [0; 256];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"asset:%s".as_ptr().cast_mut(),
                    id(old),
                );
                setstr(
                    material,
                    c"texture".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
                return old;
            }
            i += 1;
        }
    }
    return photo;
}

/// Whether a traced image is placed on the plan or inside a CAD block.
fn drawing_uses(p: PlanRef<'_>, key: &CStr) -> bool {
    let placed = |shapes: PlanRef<'_>| shapes.children().any(|s| s.is(c"imageId", key));
    placed(p.field(c"cadShapes"))
        || p.field(c"cadBlockDefs")
            .children()
            .any(|block| placed(block.field(c"shapes")))
}

// The same photo can appear both as a tracing overlay and on one or more finishes.

#[no_mangle]
pub unsafe extern "C" fn transfer_texture(
    dest: *mut Json,
    source: *mut Json,
    external: bool,
) -> *mut Json {
    let items: *mut Json = get(dest, c"textures".as_ptr().cast_mut());
    let same: *mut Json = find_id(items, id(source));
    if !same.is_null()
        && (!external
            || (is(
                same,
                c"dataUrl".as_ptr().cast_mut(),
                text(source, c"dataUrl".as_ptr().cast_mut()),
            ) as i32)
                != 0)
    {
        return same;
    }
    if (external as i32) != 0 && (*text(source, c"dataUrl".as_ptr().cast_mut()) as i32) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(items) {
                {
                    let old: *mut Json = at(items, i);
                    if ((*id(old) as i32) != 0
                        && strlen(id(old)) <= 240usize
                        && (is(
                            old,
                            c"dataUrl".as_ptr().cast_mut(),
                            text(source, c"dataUrl".as_ptr().cast_mut()),
                        ) as i32)
                            != 0)
                    {
                        return old;
                    }
                }
                i += 1;
            }
        }
    }
    if !same.is_null() {
        let image: *mut Json = copy(source);
        loop {
            {
                fresh_id(image, c"img".as_ptr().cast_mut());
            }
            if find_id(items, id(image)).is_null() {
                break;
            }
        }
        let ok: bool = copy_texture(dest, image);
        drop(image);
        return (if (ok as i32) != 0 {
            at(items, count(items) - 1)
        } else {
            null_mut::<Json>()
        });
    }
    return (if (copy_texture(dest, source) as i32) != 0 {
        find_id(get(dest, c"textures".as_ptr().cast_mut()), id(source))
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn discard_textures(p: *mut Json, erase0: bool) -> i32 {
    let textures: *mut Json = get(p, c"textures".as_ptr().cast_mut());
    let list: *mut Json = get(p, c"customMaterials".as_ptr().cast_mut());
    let bindings: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut count0: i32 = 0;
    {
        let mut i: i32 = count(textures) - 1;
        while i >= 0 {
            {
                let key: *mut i8 = id(at(textures, i));
                let mut used: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(list) {
                        {
                            let texture: *mut i8 =
                                text(at(list, j), c"texture".as_ptr().cast_mut());
                            if strncmp(texture, c"asset:".as_ptr().cast_mut(), 6usize) == 0
                                && strcmp(texture.offset(6isize), key) == 0
                            {
                                used = true;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(bindings) {
                        {
                            let m: *mut i8 = str(at(bindings, j));
                            if strncmp(m, c"asset:".as_ptr().cast_mut(), 6usize) == 0
                                && strcmp(m.offset(6isize), key) == 0
                            {
                                used = true;
                                break 'cycle3;
                            }
                        }
                        j += 1;
                    }
                }
                if !used && !drawing_uses(PlanRef::from_raw(p), CStr::from_ptr(key)) {
                    count0 += 1;
                    if erase0 {
                        remove_at(textures, i);
                    }
                }
            }
            i -= 1;
        }
    }
    return count0;
}

#[no_mangle]
pub unsafe extern "C" fn catalog_install(p: *mut Json, m: *mut Json) -> bool {
    if m.is_null() {
        return false;
    }
    if strncmp(id(m), c"user:".as_ptr().cast_mut(), 5usize) != 0
        || !find_id(get(p, c"customMaterials".as_ptr().cast_mut()), id(m)).is_null()
    {
        return true;
    }
    let list: *mut Json = get(p, c"customMaterials".as_ptr().cast_mut());
    if (!list.is_null() && (*list).kind != ARRAY) || count(list) >= 2048 {
        return false;
    }
    let name: *mut i8 = text(m, c"texture".as_ptr().cast_mut());
    if strncmp(name, c"asset:".as_ptr().cast_mut(), 6usize) == 0
        && !copy_texture(
            p,
            find_id(
                get(app().catalog.get(), c"textures".as_ptr().cast_mut()),
                name.offset(6isize),
            ),
        )
    {
        return false;
    }
    return (save_material(p, m) != (null_mut::<c_void>() as *mut Json));
}

// Specifications can select a catalog material without using the painter. Keep
// its definition and image in the same undo step as the first such assignment.

unsafe fn adopt_fields(p: *mut Json, parent: *mut Json, finish_group: bool) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(parent) {
            {
                let part: *mut Json = at(parent, i);
                let name: *mut i8 = if !(*part).key.is_null() {
                    (*part).key
                } else {
                    c"".as_ptr().cast_mut()
                };
                if (*part).kind == ARRAY || (*part).kind == OBJECT {
                    if parent == p
                        && (strcmp(name, c"customMaterials".as_ptr().cast_mut()) == 0
                            || strcmp(name, c"textures".as_ptr().cast_mut()) == 0)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !adopt_fields(
                        p,
                        part,
                        strcmp(name, c"materials".as_ptr().cast_mut()) == 0
                            || strcmp(name, c"mat".as_ptr().cast_mut()) == 0,
                    ) {
                        return false;
                    }
                } else if (*part).kind == STRING
                    && strncmp(str(part), c"user:".as_ptr().cast_mut(), 5usize) == 0
                {
                    if !finish_group
                        && strstr(name, c"Material".as_ptr().cast_mut()).is_null()
                        && !allowed(c"material|finish|ceiling|floor".as_ptr().cast_mut(), name)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !find_id(get(p, c"customMaterials".as_ptr().cast_mut()), str(part)).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let m: *mut Json = find_id(
                        get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
                        str(part),
                    );
                    if !m.is_null() && !catalog_install(p, m) {
                        return false;
                    }
                }
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn adopt_finishes(p: *mut Json) -> bool {
    return count(get(
        app().catalog.get(),
        c"customMaterials".as_ptr().cast_mut(),
    )) == 0
        || (adopt_fields(p, p, false) as i32) != 0;
}

unsafe fn equivalent_finish(a: *mut Json, b: *mut Json, root: bool) -> bool {
    if a.is_null() || b.is_null() || (*a).kind != (*b).kind {
        return a == b;
    }
    if (*a).kind == STRING {
        return strcmp(str(a), str(b)) == 0;
    }
    if (*a).kind == NUMBER || (*a).kind == J_BOOL {
        return (*a).number == (*b).number;
    }
    if (*a).kind == ARRAY {
        if count(a) != count(b) {
            return false;
        }
        {
            let mut i: i32 = 0;
            while i < count(a) {
                if !equivalent_finish(at(a, i), at(b, i), false) {
                    return false;
                }
                i += 1;
            }
        }
    }
    if (*a).kind == OBJECT {
        {
            let mut k: i32 = 0;
            while k < 2 {
                {
                    let x: *mut Json = if k != 0 { b } else { a };
                    let y: *mut Json = if k != 0 { a } else { b };
                    {
                        let mut i: i32 = 0;
                        'cycle3: while i < count(x) {
                            {
                                let part: *mut Json = at(x, i);
                                if (root as i32) != 0
                                    && (allowed(
                                        c"id|category|basedOn".as_ptr().cast_mut(),
                                        (*part).key,
                                    ) as i32)
                                        != 0
                                {
                                    {
                                        i += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let other: *mut Json = get(y, (*part).key);
                                if other.is_null()
                                    || (k == 0 && !equivalent_finish(part, other, false))
                                {
                                    return false;
                                }
                            }
                            i += 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn transfer_finish(
    dest: *mut Json,
    draft: *mut Json,
    external: bool,
) -> *mut Json {
    let list: *mut Json = get(dest, c"customMaterials".as_ptr().cast_mut());
    let same: *mut Json = find_id(list, id(draft));
    if !same.is_null() && (!external || (equivalent_finish(same, draft, true) as i32) != 0) {
        return same;
    }
    if !same.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(list) {
                if equivalent_finish(at(list, i), draft, true) {
                    return at(list, i);
                }
                i += 1;
            }
        }
        loop {
            {
                fresh_id(draft, c"custom".as_ptr().cast_mut());
            }
            if find_id(list, id(draft)).is_null() {
                break;
            }
        }
    }
    return save_material(dest, draft);
}

unsafe fn take_finish(
    dest: *mut Json,
    p: *mut Json,
    m: *mut Json,
    folder: *mut i8,
    pending: *mut Json,
) -> bool {
    if m.is_null() || dest.is_null() {
        return false;
    }
    let list: *mut Json = get(dest, c"customMaterials".as_ptr().cast_mut());
    let draft: *mut Json = material_draft(m, true);
    let name: *mut i8 = text(draft, c"texture".as_ptr().cast_mut());
    let asset: bool = strncmp(name, c"asset:".as_ptr().cast_mut(), 6usize) == 0;
    let mut image0: *mut Json = null_mut::<Json>();
    if asset {
        image0 = if !pending.is_null() {
            pending
        } else {
            find_id(get(p, c"textures".as_ptr().cast_mut()), name.offset(6isize))
        };
        if image0.is_null() {
            image0 = find_id(
                get(app().catalog.get(), c"textures".as_ptr().cast_mut()),
                name.offset(6isize),
            );
        }
        image0 = reuse_texture(dest, draft, image0);
    }
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let old: *mut Json = at(list, i);
                if equivalent_finish(old, draft, true) {
                    drop(draft);
                    return true;
                }
            }
            i += 1;
        }
    }
    if count(list) >= 2048 || (!list.is_null() && (*list).kind != ARRAY) {
        drop(draft);
        return false;
    }
    let base: *mut i8 = if (*text(m, c"basedOn".as_ptr().cast_mut()) as i32) != 0 {
        text(m, c"basedOn".as_ptr().cast_mut())
    } else {
        id(m)
    };
    setstr(draft, c"basedOn".as_ptr().cast_mut(), base);
    setstr(draft, c"category".as_ptr().cast_mut(), folder);
    fresh_id(draft, c"user".as_ptr().cast_mut());
    let mut ok: bool = !asset || (copy_texture(dest, image0) as i32) != 0;
    if ok {
        ok = (save_material(dest, draft) != (null_mut::<c_void>() as *mut Json));
    }
    drop(draft);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn catalog_take(p: *mut Json, m: *mut Json, folder: *mut i8) -> bool {
    return take_finish(app().catalog.get(), p, m, folder, null_mut::<Json>());
}

unsafe fn texture_options(draft: *mut Json) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    setstr(
        list_row(rows, c"Solid color".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    let items: *mut Json = get(scene_library().data, c"generators".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(items) {
            {
                let g: *mut Json = at(items, i);
                setstr(
                    list_row(
                        rows,
                        text(g, c"label".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(g),
                );
            }
            i += 1;
        }
    }
    let mut sources: [*mut Json; 2] = [
        get(plan(), c"textures".as_ptr().cast_mut()),
        get(app().catalog.get(), c"textures".as_ptr().cast_mut()),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut Json; 2]>() / size_of::<*mut Json>()) as i32)) {
            {
                let mut i: i32 = 0;
                while (i < count(sources[j as usize])) {
                    {
                        let asset: *mut Json = at(sources[j as usize], i);
                        let mut key: [i8; 256] = [0; 256];
                        snprintf(
                            &raw mut key as *mut i8,
                            size_of::<[i8; 256]>(),
                            c"asset:%s".as_ptr().cast_mut(),
                            id(asset),
                        );
                        if find_id(rows, &raw mut key as *mut i8).is_null()
                            && (j == 0
                                || (is(
                                    draft,
                                    c"texture".as_ptr().cast_mut(),
                                    &raw mut key as *mut i8,
                                ) as i32)
                                    != 0)
                        {
                            setstr(
                                list_row(
                                    rows,
                                    text(asset, c"name".as_ptr().cast_mut()),
                                    null_mut::<i8>(),
                                ),
                                c"id".as_ptr().cast_mut(),
                                &raw mut key as *mut i8,
                            );
                        }
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
    let texture: *mut i8 = text(draft, c"texture".as_ptr().cast_mut());
    if (*texture as i32) != 0 && find_id(rows, texture).is_null() {
        setstr(
            list_row(
                rows,
                text(draft, c"name".as_ptr().cast_mut()),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            texture,
        );
    }
    return rows;
}

unsafe fn apply_colors(m: *mut Json) {
    let g: *mut Json = generator(text(m, c"texture".as_ptr().cast_mut()));
    if g.is_null() {
        return;
    }
    let mut par: *mut Json = ensure(m, c"textureParams".as_ptr().cast_mut(), OBJECT);
    if par.is_null() {
        par = put(m, c"textureParams".as_ptr().cast_mut(), node(OBJECT));
    }
    setstr(
        par,
        text(g, c"primary".as_ptr().cast_mut()),
        text(m, c"color".as_ptr().cast_mut()),
    );
    if (*text(g, c"accent".as_ptr().cast_mut()) as i32) != 0
        && (valid_color(text(m, c"accent".as_ptr().cast_mut())) as i32) != 0
    {
        setstr(
            par,
            text(g, c"accent".as_ptr().cast_mut()),
            text(m, c"accent".as_ptr().cast_mut()),
        );
    }
}

unsafe fn pattern_height(p: *mut Json) -> bool {
    return allowed(
        c"grid|grid-offset|grid-step|brick|tile|shingles|herringbone"
            .as_ptr()
            .cast_mut(),
        text(p, c"type".as_ptr().cast_mut()),
    );
}

fn finish_size(x: V, min: f64, max: f64) -> V {
    return v(
        clamp(round(x.x * 1000.0f64) / 1000.0f64, min, max),
        clamp(round(x.y * 1000.0f64) / 1000.0f64, min, max),
    );
}

unsafe fn change_pattern_type(p: *mut Json) {
    let k: *mut i8 = text(p, c"type".as_ptr().cast_mut());
    let mut size: V = v(12.0f64, 12.0f64);
    unset(p, c"rowOffset".as_ptr().cast_mut());
    if allowed(c"lines|crosshatch|siding|concrete".as_ptr().cast_mut(), k) {
        size = v(6.0f64, 6.0f64);
    } else if allowed(c"grid-offset|grid-step".as_ptr().cast_mut(), k) {
        size.y = 6.0f64;
        setnum(p, c"rowOffset".as_ptr().cast_mut(), 0.25f64);
    } else if strcmp(k, c"brick".as_ptr().cast_mut()) == 0 {
        size = v(8.0f64, 2.667f64);
    } else if strcmp(k, c"shingles".as_ptr().cast_mut()) == 0 {
        size.y = 5.0f64;
    } else if strcmp(k, c"herringbone".as_ptr().cast_mut()) == 0 {
        size.y = 3.0f64;
    } else if strcmp(k, c"sand".as_ptr().cast_mut()) == 0 {
        size = v(3.0f64, 3.0f64);
    }
    setnum(p, c"width".as_ptr().cast_mut(), size.x);
    setnum(p, c"height".as_ptr().cast_mut(), size.y);
}

unsafe fn change_class(m: *mut Json) {
    let c: *mut i8 = text(m, c"materialClass".as_ptr().cast_mut());
    if num(m, c"opacity".as_ptr().cast_mut()) > 0.8f64
        && (allowed(c"transparent|water".as_ptr().cast_mut(), c) as i32) != 0
    {
        setnum(
            m,
            c"opacity".as_ptr().cast_mut(),
            if strcmp(c, c"water".as_ptr().cast_mut()) == 0 {
                0.7f64
            } else {
                0.3f64
            },
        );
    }
    if num(m, c"opacity".as_ptr().cast_mut()) > 0.95f64
        && strcmp(c, c"translucent".as_ptr().cast_mut()) == 0
    {
        setnum(m, c"opacity".as_ptr().cast_mut(), 0.75f64);
    }
    if num(m, c"roughness".as_ptr().cast_mut()) > 0.6f64
        && (allowed(c"plastic|metal".as_ptr().cast_mut(), c) as i32) != 0
    {
        setnum(
            m,
            c"roughness".as_ptr().cast_mut(),
            if strcmp(c, c"plastic".as_ptr().cast_mut()) == 0 {
                0.4f64
            } else {
                0.3f64
            },
        );
    }
}

unsafe fn init_texture(m: *mut Json, edit: *mut Json) {
    let g: *mut Json = generator(text(m, c"texture".as_ptr().cast_mut()));
    let params: *mut Json = get(g, c"defaults".as_ptr().cast_mut());
    unset(m, c"textureParams".as_ptr().cast_mut());
    if (*text(m, c"texture".as_ptr().cast_mut())) == 0 {
        let mut clear: [*mut i8; 6] = [
            c"texture".as_ptr().cast_mut(),
            c"tile".as_ptr().cast_mut(),
            c"offset".as_ptr().cast_mut(),
            c"angle".as_ptr().cast_mut(),
            c"bump".as_ptr().cast_mut(),
            c"tint".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                unset(m, clear[i as usize]);
                i += 1;
            }
        }
        setbool(edit, c"blend".as_ptr().cast_mut(), false);
        return;
    }
    if !g.is_null() {
        put(
            m,
            c"textureParams".as_ptr().cast_mut(),
            if !params.is_null() {
                copy(params)
            } else {
                node(OBJECT)
            },
        );
        if !flag(edit, c"touched".as_ptr().cast_mut())
            && (valid_color(text(params, text(g, c"primary".as_ptr().cast_mut()))) as i32) != 0
        {
            setstr(
                m,
                c"color".as_ptr().cast_mut(),
                text(params, text(g, c"primary".as_ptr().cast_mut())),
            );
        }
        if (*text(m, c"accent".as_ptr().cast_mut())) == 0
            && (valid_color(text(params, text(g, c"accent".as_ptr().cast_mut()))) as i32) != 0
        {
            setstr(
                m,
                c"accent".as_ptr().cast_mut(),
                text(params, text(g, c"accent".as_ptr().cast_mut())),
            );
        }
        setnum(
            m,
            c"bump".as_ptr().cast_mut(),
            num(g, c"bump".as_ptr().cast_mut()),
        );
        pair_value(
            m,
            c"tile".as_ptr().cast_mut(),
            read_pair(g, c"tile".as_ptr().cast_mut(), v(48.0f64, 48.0f64)),
        );
    } else if strncmp(
        text(m, c"texture".as_ptr().cast_mut()),
        c"asset:".as_ptr().cast_mut(),
        6usize,
    ) == 0
    {
        let id0: *mut i8 = text(m, c"texture".as_ptr().cast_mut()).offset(6isize);
        let mut image0: *mut Json = get(edit, c"photo".as_ptr().cast_mut());
        if !is(image0, c"id".as_ptr().cast_mut(), id0) {
            image0 = find_id(get(plan(), c"textures".as_ptr().cast_mut()), id0);
        }
        if image0.is_null() {
            image0 = find_id(
                get(app().catalog.get(), c"textures".as_ptr().cast_mut()),
                id0,
            );
        }
        if !image0.is_null() {
            pair_value(
                m,
                c"tile".as_ptr().cast_mut(),
                v(
                    number(image0, c"width".as_ptr().cast_mut(), 48.0f64),
                    number(image0, c"height".as_ptr().cast_mut(), 48.0f64),
                ),
            );
        }
        if get(m, c"tint".as_ptr().cast_mut()).is_null() {
            setstr(
                m,
                c"tint".as_ptr().cast_mut(),
                c"#ffffff".as_ptr().cast_mut(),
            );
        }
    }
}

unsafe fn update_finish_fields(m: *mut Json) {
    let edit: *mut Json = get(m, c"_edit".as_ptr().cast_mut());
    let pat: *mut Json = material_pattern(m);
    let tile: V = read_pair(
        m,
        c"tile".as_ptr().cast_mut(),
        read_pair(
            generator(text(m, c"texture".as_ptr().cast_mut())),
            c"tile".as_ptr().cast_mut(),
            v(48.0f64, 48.0f64),
        ),
    );
    let offset0: V = read_pair(m, c"offset".as_ptr().cast_mut(), v(0.0f64, 0.0f64));
    let shift: V = read_pair(pat, c"offset".as_ptr().cast_mut(), v(0.0f64, 0.0f64));
    setnum(edit, c"width".as_ptr().cast_mut(), tile.x);
    setnum(edit, c"height".as_ptr().cast_mut(), tile.y);
    setnum(edit, c"x".as_ptr().cast_mut(), offset0.x);
    setnum(edit, c"y".as_ptr().cast_mut(), offset0.y);
    setnum(edit, c"patternX".as_ptr().cast_mut(), shift.x);
    setnum(edit, c"patternY".as_ptr().cast_mut(), shift.y);
    setbool(
        edit,
        c"automatic".as_ptr().cast_mut(),
        get(m, c"pattern".as_ptr().cast_mut()).is_null(),
    );
    put(edit, c"pattern".as_ptr().cast_mut(), pat);
}

unsafe fn place_finish(m: *mut Json, pos: V, mut angle: f64) {
    if pos.x != 0.0 || pos.y != 0.0 {
        pair_value(m, c"offset".as_ptr().cast_mut(), pos);
    } else {
        unset(m, c"offset".as_ptr().cast_mut());
    }
    angle = fmod(fmod(angle, 360.0f64) + 360.0f64, 360.0f64);
    if angle != 0.0 {
        setnum(m, c"angle".as_ptr().cast_mut(), angle);
    } else {
        unset(m, c"angle".as_ptr().cast_mut());
    }
}

// Apply one control change to the isolated dialog copy. All dependent values are
// updated together, so switching pages, previewing and accepting see the same data.

#[no_mangle]
pub unsafe extern "C" fn change_finish(m: *mut Json, key: *mut i8, value: *mut Json) {
    let edit: *mut Json = get(m, c"_edit".as_ptr().cast_mut());
    let pat: *mut Json = get(edit, c"pattern".as_ptr().cast_mut());
    let tile: V = v(
        num(edit, c"width".as_ptr().cast_mut()),
        num(edit, c"height".as_ptr().cast_mut()),
    );
    let size: V = v(
        num(pat, c"width".as_ptr().cast_mut()),
        num(pat, c"height".as_ptr().cast_mut()),
    );
    let offset0: V = v(
        num(edit, c"x".as_ptr().cast_mut()),
        num(edit, c"y".as_ptr().cast_mut()),
    );
    let origin: V = v(
        num(edit, c"patternX".as_ptr().cast_mut()),
        num(edit, c"patternY".as_ptr().cast_mut()),
    );
    let angle: f64 = num(m, c"angle".as_ptr().cast_mut());
    let turn: f64 = num(pat, c"angle".as_ptr().cast_mut());
    let sync: bool = (flag(m, c"patternSync".as_ptr().cast_mut()) as i32) != 0
        && (*text(m, c"texture".as_ptr().cast_mut()) as i32) != 0;
    let type_: bool = strcmp(key, c"_edit.pattern.type".as_ptr().cast_mut()) == 0
        && !is(pat, c"type".as_ptr().cast_mut(), str(value));
    assign_property(m, key, value);
    if strcmp(key, c"texture".as_ptr().cast_mut()) == 0 {
        init_texture(m, edit);
    }
    if strcmp(key, c"materialClass".as_ptr().cast_mut()) == 0 {
        change_class(m);
    }
    if strcmp(key, c"color".as_ptr().cast_mut()) == 0 {
        setbool(edit, c"touched".as_ptr().cast_mut(), true);
    }
    if strcmp(key, c"tint".as_ptr().cast_mut()) == 0 {
        setbool(edit, c"blend".as_ptr().cast_mut(), true);
    }
    if strcmp(key, c"_edit.blend".as_ptr().cast_mut()) == 0 {
        if (flag(edit, c"blend".as_ptr().cast_mut()) as i32) != 0
            || strncmp(
                text(m, c"texture".as_ptr().cast_mut()),
                c"asset:".as_ptr().cast_mut(),
                6usize,
            ) == 0
        {
            setstr(
                m,
                c"tint".as_ptr().cast_mut(),
                c"#ffffff".as_ptr().cast_mut(),
            );
        } else {
            unset(m, c"tint".as_ptr().cast_mut());
        }
    }
    if strcmp(key, c"_edit.useImage".as_ptr().cast_mut()) == 0
        && (flag(edit, c"useImage".as_ptr().cast_mut()) as i32) != 0
        && (valid_color(text(m, c"imageColor".as_ptr().cast_mut())) as i32) != 0
    {
        setstr(
            m,
            c"color".as_ptr().cast_mut(),
            text(m, c"imageColor".as_ptr().cast_mut()),
        );
    }
    if strcmp(key, c"_edit.automatic".as_ptr().cast_mut()) == 0 {
        if flag(edit, c"automatic".as_ptr().cast_mut()) {
            unset(m, c"pattern".as_ptr().cast_mut());
        } else {
            put(m, c"pattern".as_ptr().cast_mut(), copy(pat));
        }
    } else if strncmp(key, c"_edit.pattern".as_ptr().cast_mut(), 13usize) == 0 {
        if type_ {
            change_pattern_type(pat);
        }
        if strcmp(key, c"_edit.pattern.width".as_ptr().cast_mut()) == 0
            || strcmp(key, c"_edit.pattern.height".as_ptr().cast_mut()) == 0
        {
            let x: bool = strcmp(key, c"_edit.pattern.width".as_ptr().cast_mut()) == 0;
            let mut cur: V = v(
                num(pat, c"width".as_ptr().cast_mut()),
                num(pat, c"height".as_ptr().cast_mut()),
            );
            if !pattern_height(pat) {
                cur.x = {
                    let value = if (x as i32) != 0 { cur.x } else { cur.y };
                    cur.y = value;
                    value
                };
            } else if flag(edit, c"retainPattern".as_ptr().cast_mut()) {
                cur = mul(
                    size,
                    if (x as i32) != 0 {
                        (cur.x / fmax(0.05f64, size.x))
                    } else {
                        (cur.y / fmax(0.05f64, size.y))
                    },
                );
            }
            cur = finish_size(cur, 0.05f64, 10000.0f64);
            setnum(pat, c"width".as_ptr().cast_mut(), cur.x);
            setnum(pat, c"height".as_ptr().cast_mut(), cur.y);
            if sync {
                pair_value(
                    m,
                    c"tile".as_ptr().cast_mut(),
                    finish_size(
                        v(
                            (tile.x * cur.x) / fmax(0.05f64, size.x),
                            (tile.y * cur.y) / fmax(0.05f64, size.y),
                        ),
                        0.1f64,
                        100000.0f64,
                    ),
                );
            }
        }
        let next: V = v(
            num(edit, c"patternX".as_ptr().cast_mut()),
            num(edit, c"patternY".as_ptr().cast_mut()),
        );
        let next_turn: f64 = num(pat, c"angle".as_ptr().cast_mut());
        if (sync as i32) != 0 && (dist(next, origin) > 0.0f64 || next_turn != turn) {
            place_finish(
                m,
                add(offset0, sub(next, origin)),
                (angle + next_turn) - turn,
            );
        }
        place_finish(pat, next, next_turn);
        put(m, c"pattern".as_ptr().cast_mut(), copy(pat));
    } else if strcmp(key, c"_edit.width".as_ptr().cast_mut()) == 0
        || strcmp(key, c"_edit.height".as_ptr().cast_mut()) == 0
    {
        let mut next: V = v(
            num(edit, c"width".as_ptr().cast_mut()),
            num(edit, c"height".as_ptr().cast_mut()),
        );
        if flag(edit, c"retain".as_ptr().cast_mut()) {
            next = mul(
                tile,
                if strcmp(key, c"_edit.width".as_ptr().cast_mut()) == 0 {
                    (next.x / fmax(0.1f64, tile.x))
                } else {
                    (next.y / fmax(0.1f64, tile.y))
                },
            );
        }
        next = finish_size(next, 0.1f64, 100000.0f64);
        pair_value(m, c"tile".as_ptr().cast_mut(), next);
        if (sync as i32) != 0 && !get(m, c"pattern".as_ptr().cast_mut()).is_null() {
            let sx: f64 = next.x / fmax(tile.x, 0.1f64);
            let sy: f64 = if (pattern_height(pat) as i32) != 0 {
                (next.y / fmax(tile.y, 0.1f64))
            } else {
                sx
            };
            let shape: V = finish_size(v(size.x * sx, size.y * sy), 0.05f64, 10000.0f64);
            setnum(
                get(m, c"pattern".as_ptr().cast_mut()),
                c"width".as_ptr().cast_mut(),
                shape.x,
            );
            setnum(
                get(m, c"pattern".as_ptr().cast_mut()),
                c"height".as_ptr().cast_mut(),
                shape.y,
            );
        }
    } else if strcmp(key, c"angle".as_ptr().cast_mut()) == 0
        || strcmp(key, c"_edit.x".as_ptr().cast_mut()) == 0
        || strcmp(key, c"_edit.y".as_ptr().cast_mut()) == 0
    {
        let next: V = v(
            num(edit, c"x".as_ptr().cast_mut()),
            num(edit, c"y".as_ptr().cast_mut()),
        );
        let next_angle: f64 = num(m, c"angle".as_ptr().cast_mut());
        if (sync as i32) != 0 && !get(m, c"pattern".as_ptr().cast_mut()).is_null() {
            place_finish(
                get(m, c"pattern".as_ptr().cast_mut()),
                add(origin, sub(next, offset0)),
                (turn + next_angle) - angle,
            );
        }
        place_finish(m, next, next_angle);
    }
    if strcmp(key, c"texture".as_ptr().cast_mut()) == 0
        || strcmp(key, c"color".as_ptr().cast_mut()) == 0
        || strcmp(key, c"accent".as_ptr().cast_mut()) == 0
    {
        apply_colors(m);
    }
    sanitize_material(m);
    update_finish_fields(m);
}

// Defaults mirror the selected generator. Leave absent parameters absent until
// a control is edited, including values inherited from a catalog finish.

#[no_mangle]
pub unsafe extern "C" fn texture_fields(work: *mut Json, fields: *mut Setting) -> i32 {
    let key: *mut i8 = text(work, c"texture".as_ptr().cast_mut());
    let seed: i32 = generator_seed(key);
    let mut n: i32 = 0;
    if seed == 0 {
        return 0;
    }
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Texture details"),
        path: c"textureParams.seed".as_ptr().cast_mut(),
        label: wide_ptr!("Variation seed"),
        type_: INTEGER,
        initial: seed as f64,
        min: 1.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MaterialsRecord996 {
        pub kinds: *mut i8,
        pub field: Setting,
    }
    const params: &[MaterialsRecord996; 133] = &[MaterialsRecord996 { kinds: c"wood-grain".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.vertical".as_ptr().cast_mut(), label: wide_ptr!("Vertical grain"), type_: CHECK_BOX, initial: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Plank rows"), type_: INTEGER, initial: 16.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.boards".as_ptr().cast_mut(), label: wide_ptr!("Average boards per row"), type_: REAL_VALUE, initial: 1.6f64, min: 0.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.bevel".as_ptr().cast_mut(), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 1.5f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-grain".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rings".as_ptr().cast_mut(), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 34.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rings".as_ptr().cast_mut(), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-grain".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.figure".as_ptr().cast_mut(), label: wide_ptr!("Grain variation"), type_: REAL_VALUE, initial: 1.2f64, min: 0.0f64, max: 12.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.figure".as_ptr().cast_mut(), label: wide_ptr!("Grain variation"), type_: REAL_VALUE, initial: 1.4f64, min: 0.0f64, max: 12.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-grain".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cathedral".as_ptr().cast_mut(), label: wide_ptr!("Grain arches"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cathedral".as_ptr().cast_mut(), label: wide_ptr!("Grain arches"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"herringbone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.chevron".as_ptr().cast_mut(), label: wide_ptr!("Chevron"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"herringbone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.ratio".as_ptr().cast_mut(), label: wide_ptr!("Length to width ratio"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 32.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"herringbone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rings".as_ptr().cast_mut(), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 60.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"herringbone|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cols".as_ptr().cast_mut(), label: wide_ptr!("Columns"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick|tile-grid|subway|slate|pavers".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cols".as_ptr().cast_mut(), label: wide_ptr!("Columns"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"barrel-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cols".as_ptr().cast_mut(), label: wide_ptr!("Columns"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"herringbone|subway|shingles|slate|cedar-shake|pavers".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"barrel-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Rows"), type_: INTEGER, initial: 5.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.courses".as_ptr().cast_mut(), label: wide_ptr!("Courses"), type_: INTEGER, initial: 12.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.bond".as_ptr().cast_mut(), label: wide_ptr!("Brick bond"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"running=Running|stack=Stack".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.surface".as_ptr().cast_mut(), label: wide_ptr!("Surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"brick=Brick|cmu=Concrete block".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.painted".as_ptr().cast_mut(), label: wide_ptr!("Painted"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.flash".as_ptr().cast_mut(), label: wide_ptr!("Color flashes"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick|ashlar|tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.color2".as_ptr().cast_mut(), label: wide_ptr!("Second color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#3a3a3a".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks|herringbone|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.joint".as_ptr().cast_mut(), label: wide_ptr!("Joint color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#3b2a1d".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks|herringbone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 1.6f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brick".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 5.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 6.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fieldstone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 9.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ledgestone|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 3.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 4.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 2.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"pavers".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.jointWidth".as_ptr().cast_mut(), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 3.5f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"pavers".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pattern".as_ptr().cast_mut(), label: wide_ptr!("Paver pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"herringbone=Herringbone|basket=Basket weave|running=Running|random=Random|stack=Stack".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|subway|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.checker".as_ptr().cast_mut(), label: wide_ptr!("Alternate colors"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.offset".as_ptr().cast_mut(), label: wide_ptr!("Row offset (fraction)"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"subway".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.offset".as_ptr().cast_mut(), label: wide_ptr!("Row offset (fraction)"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"subway".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.bevel".as_ptr().cast_mut(), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 4.0f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.bevel".as_ptr().cast_mut(), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 2.0f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|subway|checker".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.glaze".as_ptr().cast_mut(), label: wide_ptr!("Glazed edges"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pairs".as_ptr().cast_mut(), label: wide_ptr!("Column pairs"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"hex-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pairs".as_ptr().cast_mut(), label: wide_ptr!("Column pairs"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.size".as_ptr().cast_mut(), label: wide_ptr!("Diameter fraction"), type_: REAL_VALUE, initial: 0.84f64, min: 0.05f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.mix".as_ptr().cast_mut(), label: wide_ptr!("Second color mix"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.surface".as_ptr().cast_mut(), label: wide_ptr!("Tile finish"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|glazed=Glazed|stone=Stone|travertine=Travertine|marble=Marble|slate=Slate|terracotta=Terracotta|concrete=Concrete|wood=Wood|zellige=Zellige".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.vein".as_ptr().cast_mut(), label: wide_ptr!("Vein or grain color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#8c8c8a".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rings".as_ptr().cast_mut(), label: wide_ptr!("Wood grain rings"), type_: INTEGER, initial: 40.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile|marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.veins".as_ptr().cast_mut(), label: wide_ptr!("Marble veins"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile|marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.warp".as_ptr().cast_mut(), label: wide_ptr!("Vein variation"), type_: REAL_VALUE, initial: 2.2f64, min: 0.0f64, max: 30.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.sharp".as_ptr().cast_mut(), label: wide_ptr!("Vein sharpness"), type_: REAL_VALUE, initial: 7.0f64, min: 0.01f64, max: 100.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.sharp".as_ptr().cast_mut(), label: wide_ptr!("Vein sharpness"), type_: REAL_VALUE, initial: 8.0f64, min: 0.01f64, max: 100.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.secondary".as_ptr().cast_mut(), label: wide_ptr!("Fine veins"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cloud".as_ptr().cast_mut(), label: wide_ptr!("Clouding"), type_: REAL_VALUE, initial: 0.06f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"marble".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.color3".as_ptr().cast_mut(), label: wide_ptr!("Accent veins"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#b49a6a".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.courses".as_ptr().cast_mut(), label: wide_ptr!("Courses"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ledgestone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.courses".as_ptr().cast_mut(), label: wide_ptr!("Courses"), type_: INTEGER, initial: 20.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.heightVar".as_ptr().cast_mut(), label: wide_ptr!("Height variation"), type_: REAL_VALUE, initial: 0.35f64, min: 0.0f64, max: 0.95f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.widthVar".as_ptr().cast_mut(), label: wide_ptr!("Width variation"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 0.95f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.aspect".as_ptr().cast_mut(), label: wide_ptr!("Stone width to height"), type_: REAL_VALUE, initial: 2.2f64, min: 0.05f64, max: 50.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ledgestone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.aspect".as_ptr().cast_mut(), label: wide_ptr!("Stone width to height"), type_: REAL_VALUE, initial: 7.0f64, min: 0.05f64, max: 50.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar|ledgestone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rough".as_ptr().cast_mut(), label: wide_ptr!("Roughness"), type_: REAL_VALUE, initial: 1.0f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"ashlar|ledgestone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pillow".as_ptr().cast_mut(), label: wide_ptr!("Rounded edges"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fieldstone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pillow".as_ptr().cast_mut(), label: wide_ptr!("Rounded edges"), type_: REAL_VALUE, initial: 0.8f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fieldstone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Stone count"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fieldstone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.stretch".as_ptr().cast_mut(), label: wide_ptr!("Horizontal stretch"), type_: REAL_VALUE, initial: 1.25f64, min: 0.1f64, max: 10.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"shingles".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.style".as_ptr().cast_mut(), label: wide_ptr!("Shingle style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"architectural=Architectural|3tab=Three tab".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"shingles".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.tabs".as_ptr().cast_mut(), label: wide_ptr!("Shingle tabs"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"shingles".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.shadow".as_ptr().cast_mut(), label: wide_ptr!("Shadow"), type_: REAL_VALUE, initial: 0.55f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"standing-seam".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.panels".as_ptr().cast_mut(), label: wide_ptr!("Panels"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"standing-seam".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.ribs".as_ptr().cast_mut(), label: wide_ptr!("Ribs per panel"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"standing-seam".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.seam".as_ptr().cast_mut(), label: wide_ptr!("Seam width"), type_: REAL_VALUE, initial: 6.0f64, min: 0.1f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"cedar-shake".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.weathered".as_ptr().cast_mut(), label: wide_ptr!("Weathering"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"cedar-shake".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.gap".as_ptr().cast_mut(), label: wide_ptr!("Gap"), type_: REAL_VALUE, initial: 2.5f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"cedar-shake".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.aspect".as_ptr().cast_mut(), label: wide_ptr!("Shake width to height"), type_: REAL_VALUE, initial: 0.85f64, min: 0.1f64, max: 10.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"lap-siding".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.profile".as_ptr().cast_mut(), label: wide_ptr!("Profile"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"lap=Lap|dutch=Dutch|vinyl=Vinyl".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"lap-siding".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.boards".as_ptr().cast_mut(), label: wide_ptr!("Boards"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"lap-siding".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.grain".as_ptr().cast_mut(), label: wide_ptr!("Wood grain"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"lap-siding".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.shadow".as_ptr().cast_mut(), label: wide_ptr!("Shadow"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"board-batten".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.battens".as_ptr().cast_mut(), label: wide_ptr!("Battens"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"board-batten".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.width".as_ptr().cast_mut(), label: wide_ptr!("Batten width fraction"), type_: REAL_VALUE, initial: 0.18f64, min: 0.01f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"board-batten".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.grain".as_ptr().cast_mut(), label: wide_ptr!("Wood grain"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"stucco".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Grain count"), type_: INTEGER, initial: 22.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"stucco".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.roughness".as_ptr().cast_mut(), label: wide_ptr!("Roughness"), type_: REAL_VALUE, initial: 0.6f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"log".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.rows".as_ptr().cast_mut(), label: wide_ptr!("Log courses"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"log".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.chink".as_ptr().cast_mut(), label: wide_ptr!("Chinking fraction"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 0.9f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"concrete|broom".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.joints".as_ptr().cast_mut(), label: wide_ptr!("Slab joints"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"concrete|broom".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pits".as_ptr().cast_mut(), label: wide_ptr!("Pits"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"concrete".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.stain".as_ptr().cast_mut(), label: wide_ptr!("Staining"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"broom".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.stain".as_ptr().cast_mut(), label: wide_ptr!("Staining"), type_: REAL_VALUE, initial: 0.07f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"concrete|broom".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.broom".as_ptr().cast_mut(), label: wide_ptr!("Broom finish"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"asphalt".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.density".as_ptr().cast_mut(), label: wide_ptr!("Aggregate density"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"gravel".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Stone count"), type_: INTEGER, initial: 60.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"mulch".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Chip count"), type_: INTEGER, initial: 36.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"soil".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pebbles".as_ptr().cast_mut(), label: wide_ptr!("Pebbles"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"soil".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.grain".as_ptr().cast_mut(), label: wide_ptr!("Grain"), type_: REAL_VALUE, initial: 0.14f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"soil".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.ripples".as_ptr().cast_mut(), label: wide_ptr!("Ripples"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"granite".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Crystal count"), type_: INTEGER, initial: 110.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"granite".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.flecks".as_ptr().cast_mut(), label: wide_ptr!("Flecks"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"granite".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.big".as_ptr().cast_mut(), label: wide_ptr!("Large crystals"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"terrazzo".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Chip count"), type_: INTEGER, initial: 44.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"terrazzo".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.density".as_ptr().cast_mut(), label: wide_ptr!("Chip density"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"terrazzo".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.big".as_ptr().cast_mut(), label: wide_ptr!("Large chips"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"speckle".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.density".as_ptr().cast_mut(), label: wide_ptr!("Speck density"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"speckle".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Speck count"), type_: INTEGER, initial: 150.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"speckle".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cloud".as_ptr().cast_mut(), label: wide_ptr!("Clouding"), type_: REAL_VALUE, initial: 0.04f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"carpet".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pattern".as_ptr().cast_mut(), label: wide_ptr!("Carpet pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|berber=Berber".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"carpet".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pile".as_ptr().cast_mut(), label: wide_ptr!("Pile"), type_: REAL_VALUE, initial: 0.14f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fabric".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.threads".as_ptr().cast_mut(), label: wide_ptr!("Thread count"), type_: INTEGER, initial: 96.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fabric".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.weave".as_ptr().cast_mut(), label: wide_ptr!("Weave"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|basket=Basket|twill=Twill".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fabric".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.slub".as_ptr().cast_mut(), label: wide_ptr!("Thread thickness variation"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"velvet".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.sheen".as_ptr().cast_mut(), label: wide_ptr!("Sheen"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"leather".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Grain count"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"leather".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.crease".as_ptr().cast_mut(), label: wide_ptr!("Creases"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wallpaper-stripes".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.stripes".as_ptr().cast_mut(), label: wide_ptr!("Stripes"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wallpaper-stripes".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.ratio".as_ptr().cast_mut(), label: wide_ptr!("Stripe width fraction"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wallpaper-stripes".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.pinstripe".as_ptr().cast_mut(), label: wide_ptr!("Pinstripes"), type_: CHECK_BOX, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"grasscloth".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.seams".as_ptr().cast_mut(), label: wide_ptr!("Seams"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"brushed".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.streak".as_ptr().cast_mut(), label: wide_ptr!("Streaks"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"spangle".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Flakes"), type_: INTEGER, initial: 9.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"spangle".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.contrast".as_ptr().cast_mut(), label: wide_ptr!("Contrast"), type_: REAL_VALUE, initial: 0.05f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"foliage".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.cells".as_ptr().cast_mut(), label: wide_ptr!("Leaves"), type_: INTEGER, initial: 34.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"foliage".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.density".as_ptr().cast_mut(), label: wide_ptr!("Flower density"), type_: REAL_VALUE, initial: 0.35f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"bark".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.style".as_ptr().cast_mut(), label: wide_ptr!("Bark style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"furrowed=Furrowed|birch=Birch".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fiber".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.style".as_ptr().cast_mut(), label: wide_ptr!("Fiber type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"batt=Batt|wrap=Wrap|paper=Paper".as_ptr().cast_mut(), ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"wood-planks|herringbone|brick|fieldstone|slate|pavers".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.12f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"shingles|barrel-tile|ashlar|ledgestone".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"tile-grid|checker|subway|penny-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.04f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"hex-tile".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.03f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"cedar-shake".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"carpet".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.06f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, MaterialsRecord996 { kinds: c"fabric".as_ptr().cast_mut(), field: Setting { page: wide_ptr!("Texture details"), path: c"textureParams.variation".as_ptr().cast_mut(), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.05f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }];
    let par: *mut Json = get(work, c"textureParams".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while (i
            < ((size_of::<[MaterialsRecord996; 133]>() / size_of::<MaterialsRecord996>()) as i32)
            && n < MAX_TEXTURE_FIELDS)
        {
            if allowed(params[i as usize].kinds, key) {
                let mut f: Setting = params[i as usize].field;
                if strcmp(key, c"checker".as_ptr().cast_mut()) == 0
                    && strcmp(f.path, c"textureParams.color2".as_ptr().cast_mut()) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(key, c"checker".as_ptr().cast_mut()) == 0
                    && strcmp(f.path, c"textureParams.checker".as_ptr().cast_mut()) == 0
                {
                    f.initial = 1.0f64;
                }
                if strcmp(key, c"subway".as_ptr().cast_mut()) == 0
                    && strcmp(f.path, c"textureParams.surface".as_ptr().cast_mut()) == 0
                {
                    f.initial = 1.0f64;
                }
                if strcmp(key, c"broom".as_ptr().cast_mut()) == 0
                    && strcmp(f.path, c"textureParams.broom".as_ptr().cast_mut()) == 0
                {
                    f.initial = 1.0f64;
                }
                if strcmp(key, c"wood-planks".as_ptr().cast_mut()) == 0 {
                    if strcmp(f.path, c"textureParams.rows".as_ptr().cast_mut()) == 0 {
                        f.initial = number(par, c"planks".as_ptr().cast_mut(), 16.0f64);
                    }
                    if strcmp(f.path, c"textureParams.rings".as_ptr().cast_mut()) == 0 {
                        f.initial = number(
                            par,
                            c"rows".as_ptr().cast_mut(),
                            number(par, c"planks".as_ptr().cast_mut(), 16.0f64),
                        ) * 4.0f64;
                    }
                }
                if strcmp(f.path, c"textureParams.density".as_ptr().cast_mut()) == 0
                    && strcmp(key, c"foliage".as_ptr().cast_mut()) == 0
                    && count(get(par, c"flowers".as_ptr().cast_mut())) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*fields.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = f;
            }
            i += 1;
        }
    }
    return n;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FinishEdit {
    pub work: *mut Json,
    pub textures: *mut Json,
    pub data: *mut Json,
    pub catalog: *mut *mut Json,
    pub saved: bool,
}
unsafe fn pending_picture(work: *mut Json) -> *mut Json {
    let asset: *mut Json = property(work, c"_edit.photo".as_ptr().cast_mut());
    let key: *mut i8 = text(work, c"texture".as_ptr().cast_mut());
    if asset.is_null()
        || strncmp(key, c"asset:".as_ptr().cast_mut(), 6usize) != 0
        || !is(asset, c"id".as_ptr().cast_mut(), key.offset(6isize))
    {
        return null_mut::<Json>();
    }
    let tile: V = read_pair(work, c"tile".as_ptr().cast_mut(), v(48.0f64, 48.0f64));
    setnum(asset, c"width".as_ptr().cast_mut(), tile.x);
    setnum(asset, c"height".as_ptr().cast_mut(), tile.y);
    return asset;
}

unsafe fn texture_name(image0: *mut Json) {
    let mut buf: [u16; 1024] = [0; 1024];
    wide(
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        text(image0, c"name".as_ptr().cast_mut()),
    );
    let ext: *mut u16 = wcsrchr(&raw mut buf as *mut u16, 46u16);
    if !ext.is_null() {
        (*ext) = 0u16;
    }
    let mut out: *mut u16 = &raw mut buf as *mut u16;
    {
        let mut s: *mut u16 = &raw mut buf as *mut u16;
        'cycle1: while (*s) != 0 {
            {
                let separator: bool =
                    (*s as i32) == (95u16 as i32) || (*s as i32) == (45u16 as i32);
                if (separator as i32) != 0
                    && (out == (&raw mut buf as *mut u16)
                        || (*out.offset(-1i32 as isize) as i32) == (32u16 as i32))
                {
                    {
                        s = s.add(1);
                        continue 'cycle1;
                    }
                }
                (*{
                    let place = &raw mut out;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = (if (separator as i32) != 0 {
                    (32u16 as i32)
                } else {
                    (*s as i32)
                }) as u16;
            }
            s = s.add(1);
        }
    }
    (*out) = 0u16;
    let mut start: *mut u16 = &raw mut buf as *mut u16;
    while (*start as i32) != 0 && iswctype(*start, 8u16) != 0 {
        start = start.add(1);
    }
    while out > start && iswctype(*out.offset(-1i32 as isize), 8u16) != 0 {
        (*{
            let place = &raw mut out;
            *place = (*place).sub(1);
            *place
        }) = 0u16;
    }
    if (*start) != 0 {
        CharUpperBuffW(start, 1u32);
    }
    let mut name: [i8; 4096] = [0; 4096];
    if ((*start) == 0
        || WideCharToMultiByte(
            65001u32,
            0u32,
            start,
            -1i32,
            &raw mut name as *mut i8,
            (size_of::<[i8; 4096]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
    {
        strcpy(
            &raw mut name as *mut i8,
            c"Imported Texture".as_ptr().cast_mut(),
        );
    }
    setstr(
        image0,
        c"name".as_ptr().cast_mut(),
        &raw mut name as *mut i8,
    );
}

unsafe fn browse_finish(ctx: *mut FinishEdit) -> bool {
    let path: *mut u16 = select_path(false, wide_ptr!("png"), picture_filter());
    if path.is_null() {
        return false;
    }
    let asset: *mut Json = node(OBJECT);
    let mut rgb: u32 = 0;
    let imported: bool = import_picture(path, asset, 1024, &raw mut rgb);
    free(path as *mut c_void);
    if !imported {
        drop(asset);
        notice(wide_ptr!(
            "Could not read this image. Choose a supported image under 64 MiB and 100 megapixels."
        ));
        return false;
    }
    texture_name(asset);
    fresh_id(asset, c"tx".as_ptr().cast_mut());
    let work: *mut Json = (*ctx).work;
    let edit: *mut Json = get(work, c"_edit".as_ptr().cast_mut());
    let old: *mut Json = get(edit, c"photo".as_ptr().cast_mut());
    let rows: *mut Json = (*ctx).textures;
    let mut key: [i8; 256] = [0; 256];
    let mut hex: [i8; 16] = [0; 16];
    if !old.is_null() {
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 256]>(),
            c"asset:%s".as_ptr().cast_mut(),
            id(old),
        );
        {
            let mut i: i32 = count(rows) - 1;
            while i >= 0 {
                if is(
                    at(rows, i),
                    c"id".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                ) {
                    remove_at(rows, i);
                }
                i -= 1;
            }
        }
    }
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 256]>(),
        c"asset:%s".as_ptr().cast_mut(),
        id(asset),
    );
    snprintf(
        &raw mut hex as *mut i8,
        size_of::<[i8; 16]>(),
        c"#%06x".as_ptr().cast_mut(),
        rgb,
    );
    let name: *mut i8 = text(asset, c"name".as_ptr().cast_mut());
    setstr(
        list_row(rows, name, null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    if (is(
        work,
        c"name".as_ptr().cast_mut(),
        c"Custom Material".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            work,
            c"name".as_ptr().cast_mut(),
            c"New Material".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (!old.is_null()
            && (is(
                work,
                c"name".as_ptr().cast_mut(),
                text(old, c"name".as_ptr().cast_mut()),
            ) as i32)
                != 0)
    {
        setstr(work, c"name".as_ptr().cast_mut(), name);
    }
    put(edit, c"photo".as_ptr().cast_mut(), asset);
    setstr(
        work,
        c"texture".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    unset(work, c"textureParams".as_ptr().cast_mut());
    setstr(work, c"color".as_ptr().cast_mut(), &raw mut hex as *mut i8);
    setstr(
        work,
        c"imageColor".as_ptr().cast_mut(),
        &raw mut hex as *mut i8,
    );
    if !flag(edit, c"blend".as_ptr().cast_mut()) || get(work, c"tint".as_ptr().cast_mut()).is_null()
    {
        setstr(
            work,
            c"tint".as_ptr().cast_mut(),
            c"#ffffff".as_ptr().cast_mut(),
        );
    }
    if get(work, c"bump".as_ptr().cast_mut()).is_null() {
        setnum(work, c"bump".as_ptr().cast_mut(), 0.3f64);
    }
    let tile: V = v(
        48.0f64,
        clamp(
            round(
                (4800.0f64 * num(asset, c"height".as_ptr().cast_mut()))
                    / fmax(1.0f64, num(asset, c"width".as_ptr().cast_mut())),
            ) / 100.0f64,
            0.1f64,
            100000.0f64,
        ),
    );
    pair_value(work, c"tile".as_ptr().cast_mut(), tile);
    setnum(asset, c"width".as_ptr().cast_mut(), tile.x);
    setnum(asset, c"height".as_ptr().cast_mut(), tile.y);
    setbool(edit, c"touched".as_ptr().cast_mut(), true);
    update_finish_fields(work);
    return true;
}

unsafe fn clean_finish_draft(work: *mut Json) {
    unset(work, c"_edit".as_ptr().cast_mut());
    if strncmp(
        text(work, c"texture".as_ptr().cast_mut()),
        c"asset:".as_ptr().cast_mut(),
        6usize,
    ) != 0
    {
        unset(work, c"imageColor".as_ptr().cast_mut());
    }
    trim_field(work, c"name".as_ptr().cast_mut());
    trim_field(work, c"category".as_ptr().cast_mut());
    sanitize_material(work);
}

unsafe extern "C" fn finish_action(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut FinishEdit = context as *mut FinishEdit;
    if flag(changes, c"_browse".as_ptr().cast_mut()) {
        if browse_finish(e) {
            SetDlgItemTextW(
                h,
                13,
                wide_ptr!("Choose OK to keep this image with the material."),
            );
        }
    } else if flag(changes, c"_library".as_ptr().cast_mut()) {
        let photo: *mut Json = pending_picture((*e).work);
        let draft: *mut Json = copy((*e).work);
        clean_finish_draft(draft);
        let mut next: *mut Json = copy(if !(*e).catalog.is_null() && !(*(*e).catalog).is_null() {
            (*(*e).catalog)
        } else {
            app().catalog.get()
        });
        let before: i32 = count(get(next, c"customMaterials".as_ptr().cast_mut()));
        let folder: *mut i8 = if (*text(draft, c"category".as_ptr().cast_mut()) as i32) != 0 {
            text(draft, c"category".as_ptr().cast_mut())
        } else {
            c"My materials".as_ptr().cast_mut()
        };
        let mut ok: bool = take_finish(next, (*e).data, draft, folder, photo);
        drop(draft);
        let added: bool = count(get(next, c"customMaterials".as_ptr().cast_mut())) != before;
        if (ok as i32) != 0 && (added as i32) != 0 {
            if !(*e).catalog.is_null() {
                drop(*(*e).catalog);
                (*(*e).catalog) = next;
            } else {
                ok = commit_catalog(next);
                if ok {
                    (*e).saved = true;
                }
            }
            if ok {
                next = null_mut::<Json>();
            }
        }
        drop(next);
        SetDlgItemTextW(
            h,
            13,
            if !ok {
                wide_ptr!("Could not save this material. Check the catalog folder and size limit.")
            } else {
                (if !added {
                    wide_ptr!("This material is already in your User Catalog.")
                } else {
                    (if !(*e).catalog.is_null() {
                        wide_ptr!("Click OK in Plan Materials to keep this catalog entry.")
                    } else {
                        wide_ptr!("Added to the User Catalog.")
                    })
                })
            },
        );
    }
}

unsafe fn edit_finish(
    owner: *mut c_void,
    draft: *mut Json,
    data: *mut Json,
    user: bool,
    importing: bool,
    catalog: *mut *mut Json,
) -> bool {
    let textures: *mut Json = texture_options(draft);
    let work: *mut Json = copy(draft);
    let edit: *mut Json = put(work, c"_edit".as_ptr().cast_mut(), node(OBJECT));
    setbool(
        edit,
        c"touched".as_ptr().cast_mut(),
        !is(
            draft,
            c"name".as_ptr().cast_mut(),
            c"Custom Material".as_ptr().cast_mut(),
        ) || (*text(draft, c"basedOn".as_ptr().cast_mut()) as i32) != 0
            || !is(
                draft,
                c"color".as_ptr().cast_mut(),
                c"#c8c4bc".as_ptr().cast_mut(),
            ),
    );
    setbool(
        edit,
        c"blend".as_ptr().cast_mut(),
        (*text(draft, c"tint".as_ptr().cast_mut()) as i32) != 0
            && _stricmp(
                text(draft, c"tint".as_ptr().cast_mut()),
                c"#ffffff".as_ptr().cast_mut(),
            ) != 0,
    );
    setbool(edit, c"retain".as_ptr().cast_mut(), true);
    setbool(edit, c"retainPattern".as_ptr().cast_mut(), true);
    update_finish_fields(work);
    let mut context: FinishEdit = FinishEdit {
        work: work,
        textures: textures,
        data: data,
        catalog: catalog,
        ..Default::default()
    };
    if (importing as i32) != 0 && !browse_finish(&raw mut context) {
        drop(work);
        drop(textures);
        return false;
    }
    let mut f: [Setting; 39] = [Setting { page: wide_ptr!("General"), path: c"name".as_ptr().cast_mut(), label: wide_ptr!("Name"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"category".as_ptr().cast_mut(), label: wide_ptr!("Category"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"color".as_ptr().cast_mut(), label: wide_ptr!("Main color"), type_: HEX_COLOR, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"accent".as_ptr().cast_mut(), label: wide_ptr!("Accent or joint color"), type_: HEX_COLOR, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"_edit.blend".as_ptr().cast_mut(), label: wide_ptr!("Blend with texture"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"tint".as_ptr().cast_mut(), label: wide_ptr!("Texture tint"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#ffffff".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"materialClass".as_ptr().cast_mut(), label: wide_ptr!("Material class"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"general=General Material|matte=Matte|plastic=Plastic|polished=Polished|mirror=Mirror|metal=Shiny Metal|translucent=Translucent|transparent=Transparent|water=Water".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"doubleSided".as_ptr().cast_mut(), label: wide_ptr!("Show both sides"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"texture".as_ptr().cast_mut(), label: wide_ptr!("Texture"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: textures }, Setting { page: wide_ptr!("Texture"), path: c"_edit.width".as_ptr().cast_mut(), label: wide_ptr!("Repeat width"), type_: POSITIVE, initial: 48.0f64, min: 0.1f64, max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"_edit.height".as_ptr().cast_mut(), label: wide_ptr!("Repeat height"), type_: POSITIVE, initial: 48.0f64, min: 0.1f64, max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"_edit.retain".as_ptr().cast_mut(), label: wide_ptr!("Retain aspect ratio"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"patternSync".as_ptr().cast_mut(), label: wide_ptr!("Sync pattern and texture"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"_edit.x".as_ptr().cast_mut(), label: wide_ptr!("Horizontal offset"), type_: DISTANCE, initial: 0.0f64, min:  -100000.0f64 , max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"_edit.y".as_ptr().cast_mut(), label: wide_ptr!("Vertical offset"), type_: DISTANCE, initial: 0.0f64, min:  -100000.0f64 , max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"angle".as_ptr().cast_mut(), label: wide_ptr!("Angle (degrees)"), type_: REAL_VALUE, initial: 0.0f64, min:   -360i32  as f64 , max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Texture"), path: c"bump".as_ptr().cast_mut(), label: wide_ptr!("Relief"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 10.0f64, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"roughness".as_ptr().cast_mut(), label: wide_ptr!("Roughness"), type_: REAL_VALUE, initial: 0.8f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"metalness".as_ptr().cast_mut(), label: wide_ptr!("Metallic"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"opacity".as_ptr().cast_mut(), label: wide_ptr!("Opacity"), type_: REAL_VALUE, initial: 1.0f64, min: 0.02f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"transmission".as_ptr().cast_mut(), label: wide_ptr!("Light transmission"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"emissive".as_ptr().cast_mut(), label: wide_ptr!("Emitted light color"), type_: HEX_COLOR, ..Default::default() }, Setting { page: wide_ptr!("Finish"), path: c"glow".as_ptr().cast_mut(), label: wide_ptr!("Glow"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.automatic".as_ptr().cast_mut(), label: wide_ptr!("Follow texture layout"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.pattern.type".as_ptr().cast_mut(), label: wide_ptr!("Line pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=No pattern|lines=Parallel lines|crosshatch=Crosshatch|grid=Grid|grid-offset=Offset grid|grid-step=Step grid|brick=Brick|tile=Tile|shingles=Shingles|siding=Siding|herringbone=Herringbone|stone=Stone|concrete=Concrete|sand=Sand".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.pattern.width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 12.0f64, min: 0.05f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.pattern.height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 12.0f64, min: 0.05f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.retainPattern".as_ptr().cast_mut(), label: wide_ptr!("Retain aspect ratio"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.pattern.rowOffset".as_ptr().cast_mut(), label: wide_ptr!("Row offset (fraction)"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.pattern.angle".as_ptr().cast_mut(), label: wide_ptr!("Angle (degrees)"), type_: REAL_VALUE, initial: 0.0f64, min:   -360i32  as f64 , max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.patternX".as_ptr().cast_mut(), label: wide_ptr!("Horizontal offset"), type_: DISTANCE, initial: 0.0f64, min:  -100000.0f64 , max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern"), path: c"_edit.patternY".as_ptr().cast_mut(), label: wide_ptr!("Vertical offset"), type_: DISTANCE, initial: 0.0f64, min:  -100000.0f64 , max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern lines"), path: c"_edit.pattern.lineColor".as_ptr().cast_mut(), label: wide_ptr!("Line color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#000000".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Pattern lines"), path: c"_edit.pattern.lineWeight".as_ptr().cast_mut(), label: wide_ptr!("Line weight"), type_: REAL_VALUE, initial: 1.0f64, min: 0.25f64, max: 20.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern lines"), path: c"_edit.pattern.shading".as_ptr().cast_mut(), label: wide_ptr!("Shading (%)"), type_: REAL_VALUE, initial: 50.0f64, min: 0.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pattern lines"), path: c"patternSync".as_ptr().cast_mut(), label: wide_ptr!("Sync pattern and texture"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Image"), path: c"_browse".as_ptr().cast_mut(), label: wide_ptr!("Texture image"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Browse...".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Image"), path: c"_edit.useImage".as_ptr().cast_mut(), label: wide_ptr!("Restore image color"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Image"), path: c"_library".as_ptr().cast_mut(), label: wide_ptr!("User Catalog"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Add to Library".as_ptr().cast_mut(), ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Define Material"),
        target: work,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 39]>() / size_of::<Setting>()) as i32)
            - (if (user as i32) != 0 { 1 } else { 0 })),
        owner: owner,
        material: true,
        image: finish_picture(data, draft),
        context: &raw mut context as *mut c_void,
        on_edit: Some(finish_action),
        ..Default::default()
    };
    let mut ok: bool = inspect_settings(&raw mut ui);
    if context.saved {
        refresh();
    }
    let photo: *mut Json = (if (ok as i32) != 0 {
        pending_picture(work)
    } else {
        null_mut::<Json>()
    });
    if !photo.is_null() {
        let list: *mut Json = get(data, c"customMaterials".as_ptr().cast_mut());
        if (!list.is_null() && (*list).kind != ARRAY)
            || (find_id(list, id(work)).is_null() && count(list) >= 2048)
            || !copy_texture(data, reuse_texture(data, work, photo))
        {
            notice(wide_ptr!("Could not add this image. Check the 2,048 materials, 256 textures and 16 MiB image limits."));
            ok = false;
        }
    }
    if ok {
        clean_finish_draft(work);
        let prev: Json = *draft;
        (*draft) = *work;
        (*work) = prev;
    }
    drop(work);
    drop(textures);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn define_material(draft: *mut Json) -> bool {
    return edit_finish(
        null_mut::<c_void>(),
        draft,
        plan(),
        false,
        false,
        null_mut::<*mut Json>(),
    );
}

/// The text of a fixed buffer. One without a terminator ends at its size.
fn fixed_text(text: &[i8]) -> Vec<u8> {
    text.iter()
        .map(|&c| c as u8)
        .take_while(|&c| c != 0)
        .collect()
}

/// One painted surface: the owner and slot it is filed under, and its finish.
struct MaterialUse {
    key: Vec<u8>,
    definition: *mut Json,
}

/// The key a surface has in the plan's paint table: `owner` or `owner:slot`.
fn usage_key(owner: &[u8], slot: &[u8]) -> Vec<u8> {
    let mut key = Vec::with_capacity(owner.len() + slot.len() + 1);
    key.extend_from_slice(owner);
    if !slot.is_empty() {
        key.push(b':');
        key.extend_from_slice(slot);
    }
    key
}

/// A room has no id of its own. Its level and index name it within one index
/// of the plan, written the way the CRT prints `#room:%p:%d`.
fn room_key(level: usize, room: i32) -> Vec<u8> {
    format!("#room:{level:016X}:{room}").into_bytes()
}

/// Sort the surfaces by key and return the position of the first of each key.
fn distinct_uses(uses: &mut [MaterialUse]) -> Vec<usize> {
    crt_sort(uses, |a, b| a.key.cmp(&b.key));
    (0..uses.len())
        .filter(|&i| i == 0 || uses[i - 1].key != uses[i].key)
        .collect()
}

fn surface_listed(uses: &[MaterialUse], key: &[u8]) -> bool {
    crt_search(uses, |item| key.cmp(item.key.as_slice())).is_some()
}

unsafe fn material_entry(rows: *mut Json, m: *mut Json) -> *mut Json {
    let mut r: *mut Json = find_id(rows, id(m));
    if r.is_null() {
        r = list_row(
            rows,
            text(m, c"name".as_ptr().cast_mut()),
            text(m, c"category".as_ptr().cast_mut()),
        );
        setstr(r, c"id".as_ptr().cast_mut(), id(m));
    }
    return r;
}

// Preserve saved finishes used by defaults and embedded component specifications,
// including objects that currently have no visible geometry.

/// Mark each finish which any text below `item` names. `ids` is sorted.
fn direct_uses(item: PlanRef<'_>, ids: &[&CStr], linked: &mut [bool]) {
    let name = item.as_text();
    if !name.is_empty() {
        if let Some(row) = crt_search(ids, |&id| name.cmp(id)) {
            linked[row] = true;
        }
    } else {
        for part in item.children() {
            direct_uses(part, ids, linked);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn used_materials(p: *mut Json) -> *mut Json {
    let mut book: MaterialBook = surface_index(p, null_mut::<Json>());
    let rows: *mut Json = node(ARRAY);
    let paint: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let list: *mut Json = get(p, c"customMaterials".as_ptr().cast_mut());
    let mut items: Vec<MaterialUse> = Vec::with_capacity(book.count.max(0) as usize + 1);
    for i in 0..book.count {
        // SAFETY: the index owns `count` surfaces and `n` maps, and a used
        // surface refers to one of its maps.
        let r: &FinishRef = &*book.refs.offset(i as isize);
        let slot: Vec<u8> = fixed_text(&r.slot);
        let slot = slot.as_slice();
        if !r.used || r.map < 0 || slot == b"ground" {
            continue;
        }
        let owner = CStr::from_ptr(id(r.owner)).to_bytes();
        let key = if owner.is_empty() {
            usage_key(&room_key(r.level as usize, r.room), slot)
        } else if owner.len() > 768 {
            book.limited = true;
            continue;
        } else {
            usage_key(owner, slot)
        };
        items.push(MaterialUse {
            key,
            definition: (*book.maps.offset(r.map as isize)).def,
        });
    }
    let ground: *mut i8 = if (*text(paint, c"ground".as_ptr().cast_mut()) as i32) != 0 {
        text(paint, c"ground".as_ptr().cast_mut())
    } else {
        c"ground-grass".as_ptr().cast_mut()
    };
    let gm: *mut Json = material_def(scene_library(), p, ground);
    if !gm.is_null() {
        items.push(MaterialUse {
            key: usage_key(b"ground", b""),
            definition: gm,
        });
    }
    for i in distinct_uses(&mut items) {
        let entry: *mut Json = material_entry(rows, items[i].definition);
        setnum(
            entry,
            c"uses".as_ptr().cast_mut(),
            num(entry, c"uses".as_ptr().cast_mut()) + 1.0f64,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(paint) {
            {
                let item: *mut Json = at(paint, i);
                let m: *mut Json = material_def(scene_library(), p, str(item));
                if m.is_null() || (*item).key.is_null() {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let entry: *mut Json = material_entry(rows, m);
                setbool(entry, c"assigned".as_ptr().cast_mut(), true);
                if !surface_listed(&items, CStr::from_ptr((*item).key).to_bytes()) {
                    setnum(
                        entry,
                        c"uses".as_ptr().cast_mut(),
                        num(entry, c"uses".as_ptr().cast_mut()) + 1.0f64,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let m: *mut Json = at(list, i);
                let entry: *mut Json = material_entry(rows, m);
                setbool(entry, c"custom".as_ptr().cast_mut(), true);
                if book.limited {
                    setbool(entry, c"limited".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    free_material_book(&raw mut book);
    if count(rows) != 0 {
        // SAFETY: `rows` is a new array which nothing else refers to yet.
        PlanEdit::from_raw(rows).sort_rows(|a, b| a.id().cmp(b.id()));
        let linked = {
            // SAFETY: the plan and the rows stay unchanged while the search
            // borrows them. The marks are applied once it has finished.
            let plan = PlanRef::from_raw(p);
            let ids: Vec<&CStr> = PlanRef::from_raw(rows).children().map(|r| r.id()).collect();
            let mut linked = vec![false; ids.len()];
            let (list, paint) = (plan.field(c"customMaterials"), plan.field(c"materials"));
            for part in plan.children() {
                if !part.same_node(list)
                    && !part.same_node(paint)
                    && part.key() != Some(c"textures")
                {
                    direct_uses(part, &ids, &mut linked);
                }
            }
            linked
        };
        for (i, _) in linked.iter().enumerate().filter(|(_, &linked)| linked) {
            let row: *mut Json = at(rows, i as i32);
            if !flag(row, c"linked".as_ptr().cast_mut()) {
                setbool(row, c"linked".as_ptr().cast_mut(), true);
            }
        }
    }
    return rows;
}

unsafe fn plan_folder(buf: *mut i8) -> *mut i8 {
    let mut name: *mut u16 = app().path.as_ptr().cast::<u16>();
    {
        let mut q: *mut u16 = name;
        while (*q) != 0 {
            if (*q as i32) == (92u16 as i32) || (*q as i32) == (47u16 as i32) {
                name = q.offset(1isize);
            }
            q = q.add(1);
        }
    }
    if (*name) == 0
        || WideCharToMultiByte(
            65001u32,
            0u32,
            name,
            -1i32,
            buf,
            1024,
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0
    {
        return c"Untitled".as_ptr().cast_mut();
    }
    let ext: *mut i8 = strrchr(buf, 46);
    if !ext.is_null() {
        (*ext) = 0 as i8;
    }
    return if (*buf as i32) != 0 {
        buf
    } else {
        c"Untitled".as_ptr().cast_mut()
    };
}

unsafe fn save_to_catalog(m: *mut Json, all: bool) {
    let values: *mut Json = node(OBJECT);
    let mut folder: [i8; 1024] = [0; 1024];
    setstr(
        values,
        c"folder".as_ptr().cast_mut(),
        if (all as i32) != 0 {
            plan_folder(&raw mut folder as *mut i8)
        } else {
            c"My materials".as_ptr().cast_mut()
        },
    );
    let mut f: [Setting; 1] = [Setting {
        page: wide_ptr!("Materials"),
        path: c"folder".as_ptr().cast_mut(),
        label: wide_ptr!("Catalog folder"),
        type_: LABEL,
        ..Default::default()
    }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Add to User Catalog"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 1]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let backup: *mut Json = copy(app().catalog.get());
        let rows: *mut Json = (if (all as i32) != 0 {
            used_materials(plan())
        } else {
            null_mut::<Json>()
        });
        let mut ok: bool = true;
        if all {
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(rows) {
                    {
                        let row: *mut Json = at(rows, i);
                        let source: *mut Json = material_def(scene_library(), plan(), id(row));
                        if source.is_null()
                            || (num(row, c"uses".as_ptr().cast_mut()) == 0.0
                                && !flag(row, c"assigned".as_ptr().cast_mut()))
                        {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        if !catalog_take(
                            plan(),
                            source,
                            text(values, c"folder".as_ptr().cast_mut()),
                        ) {
                            ok = false;
                            break 'cycle1;
                        }
                    }
                    i += 1;
                }
            }
        } else {
            ok = catalog_take(plan(), m, text(values, c"folder".as_ptr().cast_mut()));
        }
        if !ok || !catalog_save() {
            drop(app().catalog.get());
            app().catalog.set(backup);
            notice(wide_ptr!(
                "Could not save these materials. Check the catalog location and 16 MiB limit."
            ));
        } else {
            drop(backup);
        }
        drop(rows);
        refresh();
    }
    drop(values);
}

unsafe fn materials_for(p: *mut Json) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let mut sources: [*mut Json; 3] = [
        get(p, c"customMaterials".as_ptr().cast_mut()),
        get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
        get(scene_library().data, c"materials".as_ptr().cast_mut()),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            {
                let mut i: i32 = 0;
                'cycle2: while (i < count(sources[k as usize])) {
                    {
                        let o: *mut Json = at(sources[k as usize], i);
                        if k != 0 && !find_id(sources[0], id(o)).is_null() {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let r: *mut Json = list_row(
                            out,
                            text(o, c"name".as_ptr().cast_mut()),
                            if k == 0 {
                                c"Plan materials".as_ptr().cast_mut()
                            } else {
                                (if k == 1 {
                                    c"User catalog".as_ptr().cast_mut()
                                } else {
                                    text(o, c"category".as_ptr().cast_mut())
                                })
                            },
                        );
                        setstr(r, c"id".as_ptr().cast_mut(), id(o));
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn material_list() -> *mut Json {
    return materials_for(plan());
}

unsafe fn choose_replacement(h: *mut c_void, p: *mut Json, m: *mut Json) -> i32 {
    let rows: *mut Json = materials_for(p);
    setstr(
        list_row(
            rows,
            c"Default finish".as_ptr().cast_mut(),
            c"Remove matching overrides".as_ptr().cast_mut(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    let i: i32 = choose_item(
        h,
        wide_ptr!("Replace Material Throughout Plan"),
        rows,
        0,
        wide_ptr!("Replace"),
    );
    let mut n: i32 = 0;
    if i >= 0 {
        let key: *mut i8 = id(at(rows, i));
        let to: *mut Json = catalog_material(p, key);
        n = if (*key as i32) != 0 && to.is_null() {
            (-1i32)
        } else {
            replace_material(p, id(m), to)
        };
    }
    drop(rows);
    return n;
}

unsafe fn edit_definition(m: *mut Json, duplicate: bool) {
    let draft: *mut Json = material_draft(m, !duplicate);
    let source: *mut Json =
        if !m.is_null() && strncmp(id(m), c"user:".as_ptr().cast_mut(), 5usize) == 0 {
            copy(m)
        } else {
            null_mut::<Json>()
        };
    if define_material(draft) {
        let mut result: *mut Json = null_mut::<Json>();
        if ((source.is_null() || (catalog_install(plan(), source) as i32) != 0) && {
            let value = save_material(plan(), draft);
            result = value;
            value
        } != (null_mut::<
            c_void,
        >()
            as *mut Json))
        {
            paint_activate(result);
            changed(true);
        } else {
            changed(false);
        }
    }
    drop(source);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn edit_paint_material() {
    let m: *mut Json = paint_current();
    if !m.is_null() {
        edit_definition(
            m,
            find_id(get(plan(), c"customMaterials".as_ptr().cast_mut()), id(m)).is_null(),
        );
    }
}

unsafe fn import_definition() {
    let m: *mut Json = material_draft(null_mut::<Json>(), false);
    setstr(
        m,
        c"category".as_ptr().cast_mut(),
        c"Imported".as_ptr().cast_mut(),
    );
    if edit_finish(
        null_mut::<c_void>(),
        m,
        plan(),
        false,
        true,
        null_mut::<*mut Json>(),
    ) {
        let result: *mut Json = save_material(plan(), m);
        if !result.is_null() {
            paint_activate(result);
        }
        changed((result != (null_mut::<c_void>() as *mut Json)));
    }
    drop(m);
}

#[no_mangle]
pub unsafe extern "C" fn material_command(cmd: i32) -> bool {
    if cmd < MAT_PLAN || cmd > MAT_KEEP {
        return false;
    }
    let m: *mut Json = paint_current();
    'cases1: {
        match cmd {
            MAT_NEW => {
                edit_definition(null_mut::<Json>(), false);
            }
            MAT_IMPORT => {
                import_definition();
            }
            MAT_PLAN | MAT_CATALOG => {
                show_materials(cmd == MAT_CATALOG);
            }
            MAT_LIBRARY => {
                save_to_catalog(null_mut::<Json>(), true);
            }
            MAT_EDIT => {
                start_variant(PAINT_TOOL, PAINT_EDIT, null_mut::<Json>());
            }
            MAT_KEEP | MAT_REPLACE | MAT_DUPLICATE => {
                if m.is_null() {
                    notice(wide_ptr!("Select a material first."));
                } else if cmd == MAT_KEEP {
                    save_to_catalog(m, false);
                } else if cmd == MAT_REPLACE {
                    let n: i32 = choose_replacement(null_mut::<c_void>(), plan(), m);
                    if n != 0 {
                        changed(n > 0);
                    }
                } else {
                    edit_definition(m, true);
                }
            }
            MAT_PURGE => {
                let n: i32 = discard_textures(plan(), false);
                if n == 0 {
                    notice(wide_ptr!("No unused textures were found."));
                } else {
                    let mut msg: [u16; 140] = [0; 140];
                    swprintf(
                        &raw mut msg as *mut u16,
                        (((size_of::<[u16; 140]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("Remove %d unused texture image%ls from this plan?"),
                        n,
                        if n > 1 { wide_ptr!("s") } else { wide_ptr!("") },
                    );
                    if native_prompt(
                        app().main.get(),
                        &raw mut msg as *mut u16,
                        wide_ptr!("Plan Materials"),
                        (1 | 32) as u32,
                    ) == 1
                    {
                        discard_textures(plan(), true);
                        changed(true);
                    }
                }
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FinishManager {
    pub data: *mut Json,
    pub catalog: *mut Json,
    pub rows: *mut Json,
    pub paint: *mut Json,
    pub layout: DialogLayout,
    pub pane: *mut MaterialPane,
    pub user: bool,
    pub updating: bool,
    pub dirty: bool,
    pub descending: bool,
    pub sort: i32,
}
unsafe fn managed_finish(e: *mut FinishManager, name: *mut i8) -> *mut Json {
    return if ((*e).user as i32) != 0 {
        find_id(get((*e).data, c"customMaterials".as_ptr().cast_mut()), name)
    } else {
        material_def(scene_library(), (*e).data, name)
    };
}

unsafe fn finish_origin(e: *mut FinishManager, row: *mut Json) -> *mut i8 {
    return if ((*e).user as i32) != 0 {
        c"User Catalog".as_ptr().cast_mut()
    } else {
        (if (flag(row, c"custom".as_ptr().cast_mut()) as i32) != 0 {
            (if !get(
                get(scene_library().data, c"materials".as_ptr().cast_mut()),
                id(row),
            )
            .is_null()
            {
                c"Edited library".as_ptr().cast_mut()
            } else {
                c"Plan".as_ptr().cast_mut()
            })
        } else {
            c"Library".as_ptr().cast_mut()
        })
    };
}

unsafe fn row_item(list: *mut c_void, index: i32) -> *mut Json {
    let mut item: tagLVITEMW = tagLVITEMW {
        mask: 4u32,
        iItem: index,
        ..Default::default()
    };
    if (index < 0
        || (SendMessageW(list, (4096 + 75) as u32, 0u64, &raw mut item as i64) as i32) == 0)
    {
        return null_mut::<Json>();
    }
    return item.lParam as *mut Json;
}

fn in_use(row: PlanRef<'_>) -> bool {
    return row.num(c"uses") > 0.0f64
        || (row.flag(c"assigned") as i32) != 0
        || (row.flag(c"linked") as i32) != 0
        || (row.flag(c"limited") as i32) != 0;
}

unsafe fn removable(e: *mut FinishManager, row: *mut Json) -> bool {
    return !row.is_null()
        && (((*e).user as i32) != 0
            || ((flag(row, c"custom".as_ptr().cast_mut()) as i32) != 0
                && !in_use(PlanRef::from_raw(row))));
}

unsafe fn material_search(name: *mut u16, words: *mut u16) -> bool {
    let mut w: *mut u16 = words;
    'cycle1: while (*w) != 0 {
        {
            let place = &raw mut w;
            *place = (*place).offset(wcsspn(w, wide_ptr!(" \t")) as isize);
            *place
        };
        let n: i32 = wcscspn(w, wide_ptr!(" \t")) as i32;
        if n == 0 {
            break 'cycle1;
        }
        if (FindNLSStringEx(
            null_mut::<u16>(),
            (4194304 | 1) as u32,
            name,
            -1i32,
            w,
            n,
            null_mut::<i32>(),
            null_mut::<_nlsversioninfo>(),
            null_mut::<c_void>(),
            0i64,
        ) < 0)
        {
            return false;
        }
        {
            let place = &raw mut w;
            *place = (*place).offset(n as isize);
            *place
        };
    }
    return true;
}

unsafe extern "C" fn sort_finishes(a: i64, b: i64, state: i64) -> i32 {
    let e: *mut FinishManager = state as *mut FinishManager;
    let x: *mut Json = a as *mut Json;
    let y: *mut Json = b as *mut Json;
    let mut c: i32 = if (*e).sort == 1 {
        ((num(x, c"uses".as_ptr().cast_mut()) - num(y, c"uses".as_ptr().cast_mut())) as i32)
    } else {
        (if (*e).sort == 2 {
            _stricmp(finish_origin(e, x), finish_origin(e, y))
        } else {
            (if (*e).sort == 3 {
                _stricmp(
                    text(x, c"hint".as_ptr().cast_mut()),
                    text(y, c"hint".as_ptr().cast_mut()),
                )
            } else {
                0
            })
        })
    };
    if c == 0 {
        c = _stricmp(
            text(x, c"label".as_ptr().cast_mut()),
            text(y, c"label".as_ptr().cast_mut()),
        );
    }
    if c == 0 {
        c = strcmp(id(x), id(y));
    }
    return if ((*e).descending as i32) != 0 {
        (-c)
    } else {
        c
    };
}

unsafe fn finish_picture(p: *mut Json, m: *mut Json) -> *mut Json {
    let key: *mut i8 = text(m, c"texture".as_ptr().cast_mut());
    return if strncmp(key, c"asset:".as_ptr().cast_mut(), 6usize) == 0 {
        find_id(get(p, c"textures".as_ptr().cast_mut()), key.offset(6isize))
    } else {
        null_mut::<Json>()
    };
}

unsafe fn manager_buttons(h: *mut c_void, e: *mut FinishManager) {
    let list: *mut c_void = GetDlgItem(h, 12);
    let first: i32 = (SendMessageW(
        list,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let row: *mut Json = row_item(list, first);
    let m: *mut Json = managed_finish(e, id(row));
    let n: i32 = (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) as i32;
    let one: bool = n == 1 && !m.is_null();
    let mut erase0: bool = n > 0;
    let mut merge: bool = n > 1;
    {
        let mut i: i32 = first;
        while i >= 0 {
            {
                let item: *mut Json = row_item(list, i);
                if !removable(e, item) {
                    erase0 = false;
                }
                if flag(item, c"limited".as_ptr().cast_mut()) {
                    merge = false;
                }
            }
            i = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
        }
    }
    EnableWindow(GetDlgItem(h, 14), one as i32);
    EnableWindow(GetDlgItem(h, 16), one as i32);
    EnableWindow(GetDlgItem(h, 17), erase0 as i32);
    EnableWindow(
        GetDlgItem(h, 19),
        ((merge as i32) != 0 && !(*e).user) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 20),
        ((one as i32) != 0 && !(*e).user && !flag(row, c"limited".as_ptr().cast_mut())) as i32,
    );
    EnableWindow(GetDlgItem(h, 21), (n > 0 && !(*e).user) as i32);
    EnableWindow(GetDlgItem(h, 22), one as i32);
    EnableWindow(
        GetDlgItem(h, 23),
        ((one as i32) != 0
            && !(*e).user
            && (flag(row, c"custom".as_ptr().cast_mut()) as i32) != 0
            && !get(
                get(scene_library().data, c"materials".as_ptr().cast_mut()),
                id(row),
            )
            .is_null()) as i32,
    );
    show_sample((*e).pane, m, finish_picture((*e).data, m));
    let mut details: [u16; 512] = [0; 512];
    let mut name: [u16; 256] = [0; 256];
    let mut category: [u16; 160] = [0; 160];
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(m, c"name".as_ptr().cast_mut()),
    );
    wide(
        &raw mut category as *mut u16,
        ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
        text(m, c"category".as_ptr().cast_mut()),
    );
    if n > 1 {
        swprintf(
            &raw mut details as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d selected. Merge keeps %.125ls."),
            n,
            &raw mut name as *mut u16,
        );
    } else if !m.is_null() {
        swprintf(
            &raw mut details as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%.120ls\r\n%.96ls  %ls"),
            &raw mut name as *mut u16,
            &raw mut category as *mut u16,
            if (flag(row, c"linked".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Used in settings")
            } else {
                (if (flag(row, c"limited".as_ptr().cast_mut()) as i32) != 0 {
                    wide_ptr!("Usage incomplete")
                } else {
                    wide_ptr!("")
                })
            },
        );
    }
    SetDlgItemTextW(h, 13, &raw mut details as *mut u16);
}

unsafe fn list_finishes(h: *mut c_void, e: *mut FinishManager, select: *mut i8, rebuild: bool) {
    let list: *mut c_void = GetDlgItem(h, 12);
    (*e).updating = true;
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    if rebuild {
        drop((*e).rows);
        (*e).rows = if ((*e).user as i32) != 0 {
            node(ARRAY)
        } else {
            used_materials((*e).data)
        };
        if (*e).user {
            let items: *mut Json = get((*e).data, c"customMaterials".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(items) {
                    material_entry((*e).rows, at(items, i));
                    i += 1;
                }
            }
        }
    }
    let mut active: i32 = 0;
    let mut words: [u16; 256] = [0; 256];
    let mut title: [u16; 384] = [0; 384];
    let mut hint: [u16; 256] = [0; 256];
    let mut source: [u16; 64] = [0; 64];
    let mut line: [u16; 700] = [0; 700];
    let mut uses: [u16; 48] = [0; 48];
    GetDlgItemTextW(
        h,
        10,
        &raw mut words as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let mut purge: bool = discard_textures((*e).data, false) > 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count((*e).rows) {
            {
                let row: *mut Json = at((*e).rows, i);
                if in_use(PlanRef::from_raw(row)) {
                    active += 1;
                }
                if removable(e, row) {
                    purge = true;
                }
                wide_label(
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 384]>() / size_of::<u16>()) as i32),
                    text(row, c"label".as_ptr().cast_mut()),
                );
                wide_label(
                    &raw mut hint as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(row, c"hint".as_ptr().cast_mut()),
                );
                wide(
                    &raw mut source as *mut u16,
                    ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                    finish_origin(e, row),
                );
                swprintf(
                    &raw mut line as *mut u16,
                    (((size_of::<[u16; 700]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls %ls %ls"),
                    &raw mut title as *mut u16,
                    &raw mut hint as *mut u16,
                    &raw mut source as *mut u16,
                );
                if !material_search(&raw mut line as *mut u16, &raw mut words as *mut u16) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: (1 | 4) as u32,
                    iItem: SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32,
                    pszText: &raw mut title as *mut u16,
                    lParam: row as i64,
                    ..Default::default()
                };
                let j: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                if j < 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                swprintf(
                    &raw mut uses as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    num(row, c"uses".as_ptr().cast_mut()) as i32,
                );
                if !(*e).user {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut uses as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        j as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut source as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        j as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 3;
                    _macro_lvi.pszText = &raw mut hint as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        j as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                if !select.is_null() && (is(row, c"id".as_ptr().cast_mut(), select) as i32) != 0 {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = (2 | 1) as u32;
                    _macro_lvi.state = (2 | 1) as u32;
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        j as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    (SendMessageW(
        list,
        (4096 + 48) as u32,
        (e as i64) as u64,
        (sort_finishes as *mut c_void) as i64,
    ) as i32);
    let mut j: i32 = (SendMessageW(
        list,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    if (j < 0 && (SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32) > 0) {
        j = 0;
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                j as u64,
                &raw mut _macro_lvi as i64,
            );
        }
    }
    if j >= 0 {
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            j as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    if (*e).user {
        swprintf(
            &raw mut line as *mut u16,
            (((size_of::<[u16; 700]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d materials"),
            count((*e).rows),
        );
    } else {
        swprintf(
            &raw mut line as *mut u16,
            (((size_of::<[u16; 700]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d materials, %d in use"),
            count((*e).rows),
            active,
        );
    }
    SetDlgItemTextW(h, 11, &raw mut line as *mut u16);
    EnableWindow(
        GetDlgItem(h, 18),
        ((purge as i32) != 0 && !(*e).user) as i32,
    );
    (*e).updating = false;
    manager_buttons(h, e);
}

unsafe fn manager_delete(
    e: *mut FinishManager,
    names: *mut Json,
    purge: bool,
    restore: bool,
) -> bool {
    let list: *mut Json = get((*e).data, c"customMaterials".as_ptr().cast_mut());
    let mut changed_any: bool = false;
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let m: *mut Json = at(list, i);
                let row: *mut Json = find_id((*e).rows, id(m));
                if !purge && get(names, id(m)).is_null() {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (if (restore as i32) != 0 {
                    (get(
                        get(scene_library().data, c"materials".as_ptr().cast_mut()),
                        id(m),
                    )
                    .is_null() as i32)
                } else {
                    (!removable(e, row) as i32)
                }) != 0
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                remove_at(list, i);
                changed_any = true;
            }
            i -= 1;
        }
    }
    if (purge as i32) != 0 || ((*e).user as i32) != 0 {
        {
            let place = &raw mut changed_any;
            *place = ((*place as i32) | ((discard_textures((*e).data, true) > 0) as i32)) != 0;
            *place
        };
    }
    return changed_any;
}

unsafe fn manager_library(e: *mut FinishManager, names: *mut Json) -> bool {
    let next: *mut Json = copy(if !(*e).catalog.is_null() {
        (*e).catalog
    } else {
        app().catalog.get()
    });
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(names) {
            {
                let m: *mut Json = managed_finish(e, (*at(names, i)).key);
                if !take_finish(
                    next,
                    (*e).data,
                    m,
                    if (*text(m, c"category".as_ptr().cast_mut()) as i32) != 0 {
                        text(m, c"category".as_ptr().cast_mut())
                    } else {
                        c"My materials".as_ptr().cast_mut()
                    },
                    null_mut::<Json>(),
                ) {
                    ok = false;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if ok {
        drop((*e).catalog);
        (*e).catalog = next;
    } else {
        drop(next);
    }
    return ok;
}

unsafe fn manager_edit(h: *mut c_void, e: *mut FinishManager, m: *mut Json, cmd: i32) -> *mut Json {
    let draft: *mut Json = material_draft(m, cmd == 14);
    if ((*e).user as i32) != 0 && cmd != 14 {
        fresh_id(draft, c"user".as_ptr().cast_mut());
    }
    if !edit_finish(
        h,
        draft,
        (*e).data,
        (*e).user,
        false,
        (if ((*e).user as i32) != 0 {
            null_mut::<*mut Json>()
        } else {
            (&raw mut (*e).catalog)
        }),
    ) {
        drop(draft);
        return null_mut::<Json>();
    }
    let mut ok: bool = true;
    if strncmp(
        text(draft, c"texture".as_ptr().cast_mut()),
        c"asset:".as_ptr().cast_mut(),
        6usize,
    ) == 0
        && finish_picture((*e).data, draft).is_null()
    {
        let photo: *mut Json = finish_picture(
            if ((*e).user as i32) != 0 {
                plan()
            } else {
                app().catalog.get()
            },
            draft,
        );
        ok = !photo.is_null() && (copy_texture((*e).data, photo) as i32) != 0;
    }
    let saved: *mut Json = (if (ok as i32) != 0 {
        save_material((*e).data, draft)
    } else {
        null_mut::<Json>()
    });
    if saved.is_null() {
        let error: *mut u16 =
            wide_ptr!("Could not save the material. Check the image and material limits.");
        if h == app().main.get() {
            notice(error);
        } else {
            SetDlgItemTextW(h, 24, error);
        }
    }
    drop(draft);
    return saved;
}

unsafe fn manager_action(h: *mut c_void, e: *mut FinishManager, cmd: i32) {
    let list: *mut c_void = GetDlgItem(h, 12);
    if IsWindowEnabled(GetDlgItem(h, cmd)) == 0 {
        return;
    }
    let first: i32 = (SendMessageW(
        list,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let row: *mut Json = row_item(list, first);
    let m: *mut Json = managed_finish(e, id(row));
    let names: *mut Json = node(OBJECT);
    let mut selection: *mut Json = string_value(id(row));
    {
        let mut j: i32 = first;
        while j >= 0 {
            setbool(names, id(row_item(list, j)), true);
            j = (SendMessageW(
                list,
                (4096 + 12) as u32,
                j as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
        }
    }
    let mut dirty: bool = false;
    if cmd == 14 || cmd == 15 || cmd == 16 {
        let saved: *mut Json =
            manager_edit(h, e, if cmd == 15 { null_mut::<Json>() } else { m }, cmd);
        if !saved.is_null() {
            drop(selection);
            selection = string_value(id(saved));
            dirty = true;
        }
    } else if cmd == 17 || cmd == 18 || cmd == 23 {
        dirty = manager_delete(e, names, cmd == 18, cmd == 23);
    } else if cmd == 19 && !m.is_null() {
        unset(names, id(m));
        let n: i32 = merge_finishes((*e).data, names, m);
        if n < 0 {
            SetDlgItemTextW(
                h,
                24,
                wide_ptr!("The plan exceeds the material or surface limit. Merge canceled."),
            );
        } else {
            let rows: *mut Json = (*e).rows;
            (*e).rows = used_materials((*e).data);
            dirty = (manager_delete(e, names, false, false) as i32) != 0 || n > 0;
            drop((*e).rows);
            (*e).rows = rows;
        }
    } else if cmd == 20 && !m.is_null() {
        let n: i32 = choose_replacement(h, (*e).data, m);
        dirty = n > 0;
        if n < 0 {
            SetDlgItemTextW(
                h,
                24,
                wide_ptr!(
                    "The plan exceeds the material, image or surface limit. Replacement canceled."
                ),
            );
        }
    } else if cmd == 21 {
        SetDlgItemTextW(
            h,
            24,
            if (manager_library(e, names) as i32) != 0 {
                wide_ptr!("Click OK to save the selected materials to the User Catalog.")
            } else {
                wide_ptr!(
                    "Could not add the selection. Check the User Catalog and its 16 MiB limit."
                )
            },
        );
    }
    if dirty {
        (*e).dirty = true;
        (*e).updating = true;
        SetDlgItemTextW(h, 10, wide_ptr!(""));
        (*e).updating = false;
        list_finishes(h, e, str(selection), true);
        SetDlgItemTextW(
            h,
            24,
            wide_ptr!("Click OK to keep your changes or Cancel to discard them."),
        );
    }
    drop(names);
    drop(selection);
}

unsafe extern "C" fn manager_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut FinishManager = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut FinishManager);
    if msg == 272u32 {
        e = lp as *mut FinishManager;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*e).updating = true;
        if (*e).user {
            SetWindowTextW(h, wide_ptr!("User Catalog Materials"));
            let mut hide: [i32; 5] = [18, 19, 20, 21, 23];
            {
                let mut j: i32 = 0;
                while (j < ((size_of::<[i32; 5]>() / size_of::<i32>()) as i32)) {
                    {
                        EnableWindow(GetDlgItem(h, hide[j as usize]), 0);
                        ShowWindow(GetDlgItem(h, hide[j as usize]), 0);
                    }
                    j += 1;
                }
            }
            SetDlgItemTextW(
                h,
                24,
                wide_ptr!(
                    "Edits to the User Catalog leave copies already saved in plans unchanged."
                ),
            );
        } else {
            SetDlgItemTextW(h, 24, wide_ptr!("Select several materials with Ctrl or Shift. Merge keeps the first one listed. Purge removes unused definitions and images."));
        }
        (*e).pane = attach_sample(h, 402, 8, 196, 177);
        static anchors: [DialogAnchor; 23] = [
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
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 23,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 24,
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
            DialogAnchor {
                id: 30,
                flags: MOVE_X | GROW_Y,
            },
            DialogAnchor {
                id: 31,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 32,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 33,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 34,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 35,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        (*e).layout = dialog_layout(h, &anchors);
        SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
        let list: *mut c_void = GetDlgItem(h, 12);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 65536) | 16384) | 1) as i64,
        ) as u32);
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct MaterialsRecord1975 {
            pub label: *mut u16,
            pub width: i32,
        }
        const COLS: [MaterialsRecord1975; 4] = [
            MaterialsRecord1975 {
                label: wide_ptr!("Material"),
                width: 153,
            },
            MaterialsRecord1975 {
                label: wide_ptr!("Uses"),
                width: 38,
            },
            MaterialsRecord1975 {
                label: wide_ptr!("Source"),
                width: 73,
            },
            MaterialsRecord1975 {
                label: wide_ptr!("Category"),
                width: 109,
            },
        ];
        {
            let mut j: i32 = 0;
            while (j
                < ((size_of::<[MaterialsRecord1975; 4]>() / size_of::<MaterialsRecord1975>())
                    as i32))
            {
                {
                    let mut r: tagRECT = tagRECT {
                        left: 0,
                        top: 0,
                        right: COLS[j as usize].width,
                        bottom: 0,
                    };
                    if ((*e).user as i32) != 0 && j == 1 {
                        r.right = 0;
                    }
                    if ((*e).user as i32) != 0 && j == 0 {
                        r.right += 38;
                    }
                    MapDialogRect(h, &raw mut r);
                    let mut c: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: ((4 | 2) | 1) as u32,
                        fmt: if j == 1 { 1 } else { 0 },
                        cx: r.right,
                        pszText: COLS[j as usize].label,
                        ..Default::default()
                    };
                    (SendMessageW(list, (4096 + 97) as u32, j as u64, &raw mut c as i64) as i32);
                }
                j += 1;
            }
        }
        list_finishes(h, e, id(paint_current()), true);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*e).layout, msg, wp, lp) {
        return 1i64;
    }
    if (*e).updating {
        return 0i64;
    }
    let list: *mut c_void = GetDlgItem(h, 12);
    if msg == 78u32 && (*(lp as *mut tagNMHDR)).idFrom == 12u64 {
        let header: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*header).code == (-101i32 as u32) {
            manager_buttons(h, e);
        } else if (*header).code == (-3i32 as u32) {
            manager_action(h, e, 14);
        } else if (*header).code == (-108i32 as u32) {
            let col: i32 = (*(lp as *mut tagNMLISTVIEW)).iSubItem;
            (*e).descending = (*e).sort == col && !(*e).descending;
            (*e).sort = col;
            (SendMessageW(
                list,
                (4096 + 48) as u32,
                (e as i64) as u64,
                (sort_finishes as *mut c_void) as i64,
            ) as i32);
            manager_buttons(h, e);
        } else if (*header).code == (-155i32 as u32) {
            let key: i32 = (*(lp as *mut tagLVKEYDOWN)).wVKey as i32;
            if key == 46 {
                manager_action(h, e, 17);
            }
            if key == 65 && (keydown(17) as i32) != 0 {
                (*e).updating = true;
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 2u32;
                    _macro_lvi.state = 2u32;
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        -1i32 as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                (*e).updating = false;
                manager_buttons(h, e);
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    if sample_command(h, (*e).pane, wp) {
        return 1i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 10 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
        let i: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        list_finishes(h, e, id(row_item(list, i)), false);
    } else if cmd == 2 {
        EndDialog(h, 0i64);
    } else if cmd == 1 || cmd == 22 {
        if cmd == 22 {
            let i: i32 = (SendMessageW(
                list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            if (i < 0 || (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) != 1u32) {
                return 1i64;
            }
            (*e).paint = string_value(id(row_item(list, i)));
        }
        EndDialog(h, 1i64);
    } else if (cmd >= 14 && cmd <= 23 && ((((wp >> 16) & 65535u64) as u16) as i32) == 0) {
        manager_action(h, e, cmd);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn commit_catalog(next: *mut Json) -> bool {
    let before: *mut Json = app().catalog.get();
    app().catalog.set(next);
    if !catalog_save() {
        app().catalog.set(before);
        return false;
    }
    drop(before);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn catalog_item_action(id0: *mut i8, remove: bool) {
    let saved: *mut Json = find_id(
        get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
        id0,
    );
    if saved.is_null() {
        return;
    }
    if (remove as i32) != 0
        && native_prompt(
            app().main.get(),
            wide_ptr!(
                "Delete this material from the User Catalog? Copies in saved plans will be kept."
            ),
            wide_ptr!("Delete Material"),
            (4 | 32) as u32,
        ) != 6
    {
        return;
    }
    let mut e: FinishManager = FinishManager {
        data: copy(app().catalog.get()),
        user: true,
        ..Default::default()
    };
    let items: *mut Json = get(e.data, c"customMaterials".as_ptr().cast_mut());
    let mut ok: bool = false;
    if remove {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(items) {
                if is(at(items, i), c"id".as_ptr().cast_mut(), id0) {
                    remove_at(items, i);
                    ok = true;
                    break 'cycle1;
                }
                i += 1;
            }
        }
    } else {
        ok = (manager_edit(app().main.get(), &raw mut e, find_id(items, id0), 14)
            != (null_mut::<c_void>() as *mut Json));
    }
    if ok {
        discard_textures(e.data, true);
        if commit_catalog(e.data) {
            refresh();
            return;
        }
        notice(wide_ptr!(
            "Could not save the User Catalog. Check the catalog location and its 16 MiB limit."
        ));
    }
    drop(e.data);
}

#[no_mangle]
pub unsafe extern "C" fn show_materials(user: bool) {
    let mut e: FinishManager = FinishManager {
        data: copy(if (user as i32) != 0 {
            app().catalog.get()
        } else {
            plan()
        }),
        user: user,
        ..Default::default()
    };
    let mut ok: bool = native_dialog(
        app().instance.get(),
        (215u16 as u64) as *mut u16,
        app().main.get(),
        manager_proc,
        &raw mut e as i64,
    ) == 1i64;
    dispose_sample(e.pane);
    if (ok as i32) != 0 && (user as i32) != 0 && (e.dirty as i32) != 0 {
        discard_textures(e.data, true);
        e.catalog = e.data;
        e.data = null_mut::<Json>();
    }
    if (ok as i32) != 0 && !e.catalog.is_null() {
        ok = commit_catalog(e.catalog);
        if ok {
            e.catalog = null_mut::<Json>();
            refresh();
        } else {
            notice(wide_ptr!(
                "Could not save the User Catalog. Check the catalog location and its 16 MiB limit."
            ));
        }
    }
    if (ok as i32) != 0 && !user && (e.dirty as i32) != 0 {
        let p: *mut Json = plan();
        let mut parts: [*mut i8; 3] = [
            c"customMaterials".as_ptr().cast_mut(),
            c"textures".as_ptr().cast_mut(),
            c"materials".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let value: *mut Json = get(e.data, parts[k as usize]);
                    if !value.is_null() {
                        put(p, parts[k as usize], copy(value));
                    }
                }
                k += 1;
            }
        }
        let tags: *mut Json = get(e.data, c"roomTags".as_ptr().cast_mut());
        {
            let mut i: i32 = count(get(p, c"roomTags".as_ptr().cast_mut()));
            while i < count(tags) {
                push(
                    ensure(p, c"roomTags".as_ptr().cast_mut(), ARRAY),
                    copy(at(tags, i)),
                );
                i += 1;
            }
        }
        changed(true);
    }
    if (ok as i32) != 0 && !e.paint.is_null() {
        let m: *mut Json = catalog_material(plan(), str(e.paint));
        if !m.is_null() {
            paint_activate(m);
        }
    }
    drop(e.paint);
    drop(e.data);
    drop(e.catalog);
    drop(e.rows);
}

#[cfg(test)]
mod material_tests {
    use super::*;

    fn wall(n: usize) -> *mut Json {
        // Only compared, never read.
        (n * 64) as *mut Json
    }

    fn stretch(a: (f64, f64), b: (f64, f64), w: usize, left: i32, right: i32) -> Stretch {
        Stretch {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            wall: wall(w),
            left,
            right,
        }
    }

    #[test]
    fn search_follows_the_crt_probe_order_among_equal_keys() {
        let find = |items: &[i32], key: i32| crt_search(items, |item| key.cmp(item));
        assert_eq!(find(&[], 1), None);
        assert_eq!(find(&[1], 1), Some(0));
        assert_eq!(find(&[1, 1], 1), Some(0));
        assert_eq!(find(&[0, 1, 1], 1), Some(1));
        assert_eq!(find(&[1, 1, 1, 1], 1), Some(1));
        assert_eq!(find(&[1, 1, 1, 1, 1], 1), Some(2));
        assert_eq!(find(&[0, 0, 0, 0, 0, 1, 1], 1), Some(5));
        for n in 0..40 {
            let items: Vec<i32> = (0..n).map(|i| i * 2).collect();
            for (i, &key) in items.iter().enumerate() {
                assert_eq!(find(&items, key), Some(i));
                assert_eq!(find(&items, key + 1), None);
            }
            assert_eq!(find(&items, -1), None);
        }
    }

    #[test]
    fn options_match_whole_keys_only() {
        let kinds = b"none=No pattern|grid=Grid|grid-offset=Offset grid|sand=Sand";
        assert!(option_listed(kinds, b"none"));
        assert!(option_listed(kinds, b"grid"));
        assert!(option_listed(kinds, b"grid-offset"));
        assert!(option_listed(kinds, b"sand"));
        assert!(!option_listed(kinds, b"grid-"));
        assert!(!option_listed(kinds, b"Grid"));
        assert!(!option_listed(kinds, b"offset"));
        assert!(!option_listed(kinds, b""));
        assert!(!option_listed(b"", b"none"));
        let bare = b"material|finish|ceiling|floor";
        assert!(option_listed(bare, b"material"));
        assert!(option_listed(bare, b"floor"));
        assert!(!option_listed(bare, b"finis"));
        assert!(!option_listed(bare, b"floors"));
        // The original compared text across a separator.
        assert!(option_listed(bare, b"finish|ceiling"));
    }

    #[test]
    fn usage_keys_match_the_paint_table() {
        assert_eq!(usage_key(b"wall-1", b"left@room-2"), b"wall-1:left@room-2");
        assert_eq!(usage_key(b"ground", b""), b"ground");
        assert_eq!(room_key(0x12ab, 3), b"#room:00000000000012AB:3");
        assert_eq!(room_key(usize::MAX, -1), b"#room:FFFFFFFFFFFFFFFF:-1");
        assert_eq!(fixed_text(&[102, 108, 0, 120]), b"fl");
        assert_eq!(fixed_text(&[102, 108]), b"fl");
    }

    #[test]
    fn each_surface_counts_once() {
        let mut uses: Vec<MaterialUse> = ["w2:left", "w1", "w2:left", "ground", "w1:right", "w1"]
            .iter()
            .enumerate()
            .map(|(i, key)| MaterialUse {
                key: key.as_bytes().to_vec(),
                definition: wall(i + 1),
            })
            .collect();
        let first = distinct_uses(&mut uses);
        let keys: Vec<&[u8]> = first.iter().map(|&i| uses[i].key.as_slice()).collect();
        let expected: [&[u8]; 4] = [b"ground", b"w1", b"w1:right", b"w2:left"];
        assert_eq!(keys, expected);
        assert_eq!(uses.len(), 6);
        assert!(uses.windows(2).all(|pair| pair[0].key <= pair[1].key));
        for key in expected {
            assert!(surface_listed(&uses, key));
        }
        assert!(!surface_listed(&uses, b"w1:left"));
        assert!(!surface_listed(&uses, b"w"));
        assert!(!surface_listed(&[], b"w1"));
        assert!(distinct_uses(&mut []).is_empty());
    }

    #[test]
    fn wall_faces_find_their_rooms() {
        let edges = [
            stretch((0., 0.), (10., 0.), 1, 4, -1),
            stretch((10., 0.), (20., 0.), 1, 7, -1),
            stretch((0., 5.), (10., 5.), 2, 4, 4),
        ];
        assert_eq!(nearest_room(&edges, wall(1), true, v(2., 1.)), 4);
        assert_eq!(nearest_room(&edges, wall(1), true, v(18., 1.)), 7);
        assert_eq!(nearest_room(&edges, wall(1), false, v(18., 1.)), -1);
        // The first of two equally near stretches wins.
        assert_eq!(nearest_room(&edges, wall(1), true, v(10., 3.)), 4);
        assert_eq!(nearest_room(&edges, wall(3), true, v(2., 1.)), -1);
        assert_eq!(nearest_room(&[], wall(1), true, v(2., 1.)), -1);
        assert!(several_rooms(&edges, wall(1), true));
        assert!(!several_rooms(&edges, wall(1), false));
        assert!(!several_rooms(&edges, wall(2), true));
        assert!(!several_rooms(&edges, wall(3), true));
        // SAFETY: a missing floor is never read.
        assert!(unsafe { wall_edges(null_mut()) }.is_empty());
    }

    #[test]
    fn lamp_shades_keep_a_map_for_each_brightness() {
        let map = |def: usize, glow: f64| MaterialMap {
            def: wall(def),
            glow,
            ..Default::default()
        };
        let maps = [map(1, 0.0), map(2, 0.9), map(2, 0.45)];
        assert_eq!(prepared_map(&maps, wall(1), None), Some(0));
        assert_eq!(prepared_map(&maps, wall(2), None), Some(1));
        assert_eq!(prepared_map(&maps, wall(2), Some(0.45)), Some(2));
        assert_eq!(prepared_map(&maps, wall(2), Some(0.2)), None);
        assert_eq!(prepared_map(&maps, wall(3), None), None);
        assert_eq!(prepared_map(&[], wall(1), None), None);
    }

    #[test]
    fn plan_searches_read_the_whole_tree() {
        let src = br#"{
            "textures":[{"id":"t1","dataUrl":"12345"},{"id":"t2"},{"id":"t3","dataUrl":"123"}],
            "cadShapes":[{"imageId":"t1"}],
            "cadBlockDefs":[{"shapes":[{"id":"s"},{"imageId":"t3"}]}],
            "customMaterials":[{"id":"oak"}],
            "defaults":{"door":{"finish":"oak","parts":["pine",{"trim":"walnut"}]}},
            "walls":[{"id":"w","material":"brick"}]
        }"#;
        // SAFETY: all views borrow this private tree until the explicit drop.
        unsafe {
            let p = parse(src.as_ptr().cast_mut().cast(), src.len());
            let plan = PlanRef::from_raw(p);
            assert_eq!(texture_bytes(plan), 8);
            assert_eq!(texture_bytes(plan.field(c"walls")), 0);
            assert!(drawing_uses(plan, c"t1"));
            assert!(!drawing_uses(plan, c"t2"));
            assert!(drawing_uses(plan, c"t3"));
            let ids = [c"brick", c"oak", c"pine", c"teak", c"walnut"];
            let mut linked = [false; 5];
            direct_uses(plan.field(c"defaults"), &ids, &mut linked);
            assert_eq!(linked, [false, true, true, false, true]);
            direct_uses(plan.field(c"walls"), &ids, &mut linked);
            assert_eq!(linked, [true, true, true, false, true]);
            drop(p);
        }
    }
}
